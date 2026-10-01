use anyhow::{Context, Result};
use serde::Deserialize;
use std::fs;
use std::path::{Path, PathBuf};
use std::io::Write;
use std::collections::HashSet;
use sha2::{Sha256, Digest};

/// Configuration for a single podcast feed.
#[derive(Debug, Deserialize, PartialEq)]
pub struct PodcastConfig {
    /// The URL of the RSS feed.
    pub url: String,
    /// A unique alias for the podcast, used as the subdirectory name.
    pub alias: String,
    /// Optional maximum number of episodes to download.
    pub max_episodes: Option<usize>,
    /// Whether to remove episodes from the local directory that are no longer in the feed.
    pub cleanup: bool,
    /// Whether to prefix episode filenames with their publish date ("MM-DD").
    #[serde(default)]
    pub date_prefix: bool,
}

impl PodcastConfig {
    /// Validates that the alias does not contain path traversal elements or start with a root slash.
    pub fn validate_alias(&self) -> Result<()> {
        let path = Path::new(&self.alias);
        if path.components().any(|c| matches!(c, std::path::Component::ParentDir | std::path::Component::RootDir)) {
            return Err(anyhow::anyhow!("Invalid alias: cannot contain '..' or be an absolute path"));
        }
        Ok(())
    }
}

/// Global configuration for the podcast downloader.
#[derive(Debug, Deserialize, PartialEq)]
pub struct Config {
    /// The base directory where podcasts will be stored.
    pub target_dir: PathBuf,
    /// A list of podcasts to sync.
    pub podcasts: Vec<PodcastConfig>,
}

impl Config {
    /// Loads the configuration from a TOML file.
    ///
    /// # Errors
    /// Returns an error if the file cannot be read, parsed, or if any podcast alias is invalid.
    pub fn load<P: AsRef<std::path::Path>>(path: P) -> Result<Self> {
        let content = fs::read_to_string(&path)
            .with_context(|| format!("Failed to read config file at {:?}", path.as_ref()))?;
        let config: Config = toml::from_str(&content)
            .with_context(|| "Failed to parse TOML config")?;
        
        for pod in &config.podcasts {
            pod.validate_alias().with_context(|| format!("Invalid alias for podcast: {}", pod.alias))?;
        }
        
        Ok(config)
    }
}

async fn download_episode(client: &reqwest::Client, url: &str, path: &Path) -> Result<()> {
    if path.exists() {
        return Ok(());
    }

    let mut response = client.get(url).send().await?.error_for_status()?;
    let mut file = fs::File::create(path)?;
    
    while let Some(chunk) = response.chunk().await? {
        file.write_all(&chunk)?;
    }

    Ok(())
}

fn hash_url(url: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(url.as_bytes());
    hex::encode(hasher.finalize())
}

fn sanitize_filename(name: &str) -> String {
    name.chars()
        .map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' || c == '_' || c == '.' || c == '(' || c == ')' { c } else { '_' })
        .collect()
}

async fn sync_podcast(client: &reqwest::Client, config: &Config, pod: &PodcastConfig) -> Result<()> {
    let target_dir = config.target_dir.join(&pod.alias);
    fs::create_dir_all(&target_dir).with_context(|| format!("Failed to create directory {:?}", target_dir))?;

    let response = client.get(&pod.url).send().await?;
    
    // Limit feed size to 10MB to prevent memory exhaustion
    if let Some(len) = response.content_length() {
        if len > 10 * 1024 * 1024 {
            return Err(anyhow::anyhow!("Feed is too large: {} bytes", len));
        }
    }

    let content = response.bytes().await?;
    let feed = feed_rs::parser::parse(&content[..])
        .with_context(|| format!("Failed to parse feed for {}", pod.url))?;

    let mut entries = feed.entries;
    // Sort entries by date descending (newest first)
    entries.sort_by(|a, b| b.published.cmp(&a.published));

    let limit = pod.max_episodes.unwrap_or(entries.len());
    let latest_entries = &entries[..limit.min(entries.len())];

    let mut tasks = Vec::new();

    for entry in latest_entries {
        // Use media objects for audio URLs in podcasts (enclosures)
        let audio_url = entry.media.first()
            .and_then(|m| m.content.first())
            .and_then(|c| c.url.clone())
            .map(|u| u.to_string());
        
        if let Some(url) = audio_url {
            let mut title = entry.title.as_ref().map(|t| t.content.clone()).unwrap_or_else(|| "untitled".to_string());
            if pod.date_prefix {
                if let Some(published) = entry.published {
                    // Filenames can't contain '/', so "MM/DD" is written as "MM-DD"
                    title = format!("{} {}", published.format("%m-%d"), title);
                }
            }
            let sanitized_title = sanitize_filename(&title);
            let url_hash = hash_url(&url);
            // Use first 8 chars of SHA256 hash for uniqueness, safely
            let hash_prefix = if url_hash.len() >= 8 { &url_hash[..8] } else { &url_hash };
            let filename = format!("{}_{}.mp3", sanitized_title, hash_prefix);
            let path = target_dir.join(filename);
            
            let client = client.clone();
            let url = url.clone();
            let path = path.clone();
            tasks.push(async move {
                download_episode(&client, &url, &path).await.map(|_| path)
            });
        }
    }

    let results = futures::future::join_all(tasks).await;
    let mut downloaded_files = HashSet::new();
    for res in results {
        if let Ok(path) = res {
            downloaded_files.insert(path);
        }
    }

    if pod.cleanup {
        let current_files = fs::read_dir(&target_dir)?
            .filter_map(|res| res.ok())
            .map(|e| e.path())
            .collect::<Vec<_>>();

        for file in current_files {
            if !downloaded_files.contains(&file) {
                fs::remove_file(file)?;
            }
        }
    }

    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    let config_path = std::env::args().nth(1).unwrap_or_else(|| "config.toml".to_string());
    let config = Config::load(&config_path)?;
    
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .context("Failed to build reqwest client")?;

    let futures = config.podcasts.iter().map(|pod| {
        let client_ref = &client;
        let config_ref = &config;
        async move {
            println!("Syncing {}...", pod.alias);
            if let Err(e) = sync_podcast(client_ref, config_ref, pod).await {
                eprintln!("Error syncing {}: {:?}", pod.alias, e);
            }
        }
    });

    futures::future::join_all(futures).await;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_config_load() {
        let file_path = "test_config.toml";
        fs::write(
            file_path,
            r#"
            target_dir = "/tmp/pdl"
            [[podcasts]]
            url = "http://example.com/feed.xml"
            alias = "example"
            max_episodes = 5
            cleanup = true
            "#
        ).unwrap();

        let config = Config::load(file_path).unwrap();
        assert_eq!(config.target_dir, PathBuf::from("/tmp/pdl"));
        assert_eq!(config.podcasts.len(), 1);
        assert_eq!(config.podcasts[0].alias, "example");
        assert_eq!(config.podcasts[0].max_episodes, Some(5));
        assert!(config.podcasts[0].cleanup);
        assert!(!config.podcasts[0].date_prefix);

        let _ = fs::remove_file(file_path);
    }

    #[test]
    fn test_sanitize_filename() {
        assert_eq!(sanitize_filename("Hello World!"), "Hello World_");
        assert_eq!(sanitize_filename("Podcast #1: The Beginning"), "Podcast _1_ The Beginning");
    }

    #[test]
    fn test_alias_path_traversal_vulnerability() {
        let file_path = "test_traversal_config.toml";
        fs::write(
            file_path,
            r#"
            target_dir = "/tmp/pdl"
            [[podcasts]]
            url = "http://example.com"
            alias = "../traversal"
            cleanup = false
            "#
        ).unwrap();

        let result = Config::load(file_path);
        let err_msg = result.as_ref().err().map(|e| e.to_string()).unwrap_or_default();
        
        let _ = fs::remove_file(file_path);
        
        assert!(result.is_err(), "Expected error for traversal alias, got {:?}", result);
        assert!(err_msg.contains("Invalid alias"));
    }

    #[tokio::test]
    async fn test_sync_podcast_full_cycle() {
        let mut server = mockito::Server::new_async().await;
        let url = server.url();
        
        let rss_content = format!(r#"<?xml version="1.0" encoding="UTF-8"?>
        <rss version="2.0">
            <channel>
                <title>Test Pod</title>
                <link>{}</link>
                <description>Test Description</description>
                <item>
                    <title>Episode 2</title>
                    <link>{}</link>
                    <pubDate>Tue, 02 Jan 2024 00:00:00 GMT</pubDate>
                    <enclosure url="{} " length="123" type="audio/mpeg" />
                </item>
                <item>
                    <title>Episode 1</title>
                    <link>{}</link>
                    <pubDate>Mon, 01 Jan 2024 00:00:00 GMT</pubDate>
                    <enclosure url="{} " length="123" type="audio/mpeg" />
                </item>
            </channel>
        </rss>"#, url, url, format!("{}/ep2.mp3", url), url, format!("{}/ep1.mp3", url));

        let _m_feed = server.mock("GET", "/feed.xml")
            .with_status(200)
            .with_body(rss_content)
            .create_async().await;

        let _m_ep1 = server.mock("GET", "/ep1.mp3")
            .with_status(200)
            .with_body("audio 1")
            .create_async().await;
        let _m_ep2 = server.mock("GET", "/ep2.mp3")
            .with_status(200)
            .with_body("audio 2")
            .create_async().await;

        let target_dir = PathBuf::from("test_sync_podcasts");
        fs::create_dir_all(&target_dir).unwrap();
        
        let config = Config {
            target_dir: target_dir.clone(),
            podcasts: vec![PodcastConfig {
                url: format!("{}/feed.xml", url),
                alias: "test_pod".to_string(),
                max_episodes: Some(1),
                cleanup: true,
                date_prefix: true,
            }],
        };

        let client = reqwest::Client::new();
        
        // First sync: should only download the latest episode (Episode 2)
        sync_podcast(&client, &config, &config.podcasts[0]).await.unwrap();
        
        let pod_dir = target_dir.join("test_pod");
        let files: Vec<_> = fs::read_dir(&pod_dir).unwrap().map(|r| r.unwrap().path()).collect();
        assert_eq!(files.len(), 1, "Should only have 1 file due to max_episodes=1");
        assert!(files[0].to_str().unwrap().contains("01-02 Episode 2"));

        // Simulate Episode 3 released, and old one (Episode 2) should be cleaned up
        let rss_content_v3 = format!(r#"<?xml version="1.0" encoding="UTF-8"?>
        <rss version="2.0">
            <channel>
                <title>Test Pod</title>
                <item>
                    <title>Episode 3</title>
                    <pubDate>Wed, 03 Jan 2024 00:00:00 GMT</pubDate>
                    <enclosure url="{} " length="123" type="audio/mpeg" />
                </item>
            </channel>
        </rss>"#, format!("{}/ep3.mp3", url));

        let _m_feed_v2 = server.mock("GET", "/feed.xml")
            .with_status(200)
            .with_body(rss_content_v3)
            .create_async().await;

        let _m_ep3 = server.mock("GET", "/ep3.mp3")
            .with_status(200)
            .with_body("audio 3")
            .create_async().await;

        // Second sync: should download Episode 3 and cleanup Episode 2
        sync_podcast(&client, &config, &config.podcasts[0]).await.unwrap();
        
        let files_v2: Vec<_> = fs::read_dir(&pod_dir).unwrap().map(|r| r.unwrap().path()).collect();
        assert_eq!(files_v2.len(), 1, "Should still have only 1 file");
        assert!(files_v2[0].to_str().unwrap().contains("01-03 Episode 3"));
        assert!(!files_v2.iter().any(|f| f.to_str().unwrap().contains("Episode 2")), "Episode 2 should have been cleaned up");

        // Cleanup after test
        let _ = fs::remove_dir_all(&target_dir);
    }

    #[tokio::test]
    async fn test_feed_size_limit() {
        let mut server = mockito::Server::new_async().await;
        let url = server.url();
        
        // Create a body larger than 10MB
        let large_body = "a".repeat(11 * 1024 * 1024);
        let _m = server.mock("GET", "/large.xml")
            .with_status(200)
            .with_body(large_body)
            .create_async().await;

        let target_dir = PathBuf::from("test_feed_limit");
        fs::create_dir_all(&target_dir).unwrap();
        let config = Config {
            target_dir: target_dir.clone(),
            podcasts: vec![PodcastConfig {
                url: format!("{}/large.xml", url),
                alias: "large_pod".to_string(),
                max_episodes: None,
                cleanup: false,
                date_prefix: false,
            }],
        };

        let client = reqwest::Client::new();
        let result = sync_podcast(&client, &config, &config.podcasts[0]).await;
        
        let _ = fs::remove_dir_all(&target_dir);
        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("Feed is too large"));
    }
}

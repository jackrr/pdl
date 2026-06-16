# Technical Specification: `pdl` (Podcast Downloader)

## Goal
Develop a simple CLI tool in Rust that automates the downloading of the most recent episodes from configured RSS podcast feeds into a structured local directory.

## Requirements
- **Configuration**:
    - Use a TOML file for configuration.
    - Define a global `target_dir` where all podcasts will be stored.
    - Define a list of podcasts, each with:
        - `url`: The RSS feed URL.
        - `alias`: A unique name used for the subdirectory.
        - `max_episodes`: (Optional) The number of most recent episodes to maintain.
        - `cleanup`: (Boolean) Whether to delete episodes that fall outside the `max_episodes` window.
- **Functionality**:
    - Download episodes to `{target_dir}/{alias}/`.
    - Avoid re-downloading files that already exist.
    - Respect the `max_episodes` limit during the download process.
    - If `cleanup` is enabled, remove local files in the podcast directory that are no longer among the latest `N` episodes.
- **Execution**:
    - On invocation, `pdl` should synchronize all configured feeds.

## Technical Guide

### Data Model
```rust
struct Config {
    target_dir: PathBuf,
    podcasts: Vec<PodcastConfig>,
}

struct PodcastConfig {
    url: String,
    alias: String,
    max_episodes: Option<usize>,
    cleanup: bool,
}
```

### Implementation Details
- **Language**: Rust
- **Dependencies**:
    - `tokio`: Async runtime for concurrent downloads.
    - `reqwest`: For HTTP requests (RSS feed and file downloads).
    - `serde` & `toml`: For config parsing.
    - `feed-rs`: For robust RSS/Atom feed parsing.
    - `anyhow`: For ergonomic error handling.
- **Control Flow**:
    1. **Config Load**: Read `config.toml` from a standard location (e.g., current dir or `~/.config/pdl/config.toml`).
    2. **Sync Loop**: Iterate through each podcast configuration.
    3. **Feed Processing**:
        - Fetch the feed content.
        - Extract the list of episodes (sorted by date, descending).
        - Slice the list to the first `max_episodes` (if specified).
    4. **Download Phase**:
        - Create the directory `{target_dir}/{alias}/`.
        - For each episode in the sliced list:
            - Determine a filename based on the episode title/guid.
            - Download the file if it does not already exist.
    5. **Cleanup Phase**:
        - If `cleanup == true`, identify files in `{target_dir}/{alias}/` that are not in the current sliced list of episodes and delete them.

### Validation Plan
- **Test Case 1 (Basic Download)**: Configure one feed, run `pdl`, and verify files appear in the target directory.
- **Test Case 2 (Limit & Cleanup)**: Configure `max_episodes = 2` and `cleanup = true`. Run `pdl` initially to get 2 files. When a new episode is released, run `pdl` again and verify that 2 files still exist (the newest 2) and the oldest was removed.
- **Test Case 3 (Alias Separation)**: Configure two different feeds with different aliases; verify they are stored in separate subdirectories.

## Acceptance Criteria
- [ ] `config.toml` is correctly parsed.
- [ ] Podcasts are downloaded to the correct directory structure.
- [ ] `max_episodes` correctly limits the number of files downloaded.
- [ ] `cleanup` successfully removes obsolete episodes.
- [ ] No duplicate downloads of the same file occur.

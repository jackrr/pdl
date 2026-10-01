# pdl (Podcast Downloader)

`pdl` is a lightweight CLI tool written in Rust that automates the synchronization of podcast episodes from RSS feeds to your local filesystem.

## Features

- **Concurrent Downloads**: Uses `tokio` and `reqwest` for efficient, parallel episode fetching.
- **Custom Directory Structure**: Organizes podcasts into subdirectories based on a configurable alias.
- **Smart Synchronization**: 
  - avoids re-downloading existing files.
  - Limits the number of episodes to maintain (`max_episodes`).
  - Optional cleanup of obsolete episodes (`cleanup`).
- **Security Minded**: Includes validation for podcast aliases to prevent path traversal attacks.
- **Resource Efficient**: Enforces a 10MB limit on RSS feed size to prevent memory exhaustion.

## Installation

Ensure you have the [Rust toolchain](https://rustup.rs/) installed.

```bash
git clone https://github.com/your-username/pdl.git
cd pdl
cargo build --release
```

The binary will be located at `target/release/pdl`.

## Configuration

`pdl` requires a `config.toml` file to define where to save podcasts and which feeds to track.

### Example `config.toml`

```toml
target_dir = "/home/user/podcasts"

[[podcasts]]
url = "https://example.com/rss/pod1.xml"
alias = "my-favorite-pod"
max_episodes = 5
cleanup = true

[[podcasts]]
url = "https://another-site.com/feed"
alias = "tech-news"
# max_episodes is optional; if omitted, all episodes are downloaded
cleanup = false
```

### Configuration Options:
- `target_dir`: The base directory where all podcasts will be stored.
- `podcasts`: A list of podcast configurations.
    - `url`: The URL of the RSS feed.
    - `alias`: A unique identifier used as the folder name.
    - `max_episodes`: (Optional) Only the most recent N episodes will be kept.
    - `cleanup`: If `true`, files no longer in the latest N episodes will be deleted from disk.
    - `date_prefix`: (Optional, default `false`) If `true`, episode filenames are prefixed with their publish date as `MM-DD` (e.g. `09-30 Episode Title`).

## Usage

Run the tool by specifying the path to your configuration file:

```bash
./target/release/pdl /path/to/config.toml
```

If no path is provided, it defaults to looking for `config.toml` in the current working directory.

## Development

### Running Tests

```bash
cargo test
```

### Build

```bash
cargo build --release
```

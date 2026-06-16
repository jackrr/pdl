# Code Review Findings: `pdl`

## Summary
The current implementation of `pdl` is **not safe for use** due to a critical security vulnerability (Path Traversal) and several performance/reliability issues.

## Findings

### 🔴 P0: Critical
- **Path Traversal**: `pod.alias` is used directly in path joining, allowing arbitrary file writes via `..` in the config.

### 🟠 P1: High
- **Sequential Execution**: Syncs podcasts one-by-one; lacks concurrency despite using `tokio`.
- **Missing Timeouts**: Network requests lack timeouts, risking indefinite hangs on slow servers.

### 🟡 P2: Medium
- **Memory Exhaustion**: Entire RSS feeds are loaded into memory at once.
- **Filename Collisions**: `sanitize_filename` is too aggressive, risking filename collisions.
- **Test Coverage**: Core network logic (`sync_podcast`, `download_episode`) is untested.

### 🔵 P3: Low
- **Documentation**: Lack of Rustdoc comments for public structs and functions.

## Verdict
`DO NOT MERGE` / `FIX REQUIRED`

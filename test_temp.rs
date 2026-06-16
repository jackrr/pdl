use std::fs;
use tempfile::NamedTempFile;

fn main() {
    let file = NamedTempFile::new().expect("Failed to create temp file");
    let path = file.path().to_path_buf();
    println\!("Path: {:?}", path);
    fs::write(&path, "hello").expect("Failed to write");
    let content = fs::read_to_string(&path).expect("Failed to read");
    println\!("Content: {}", content);
}

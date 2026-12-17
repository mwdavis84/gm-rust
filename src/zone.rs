//! Mark-of-the-Web for files saved from chat content. Windows tags downloads
//! with an NTFS `Zone.Identifier` stream so SmartScreen, Office Protected View
//! and script hosts treat them as Internet content. CrabMe writes the same tag
//! after it saves an attachment or image. The tag carries no URLs, so no token
//! or private link reaches the file system.
use std::path::Path;

#[cfg(windows)]
const INTERNET: &str = "[ZoneTransfer]\r\nZoneId=3\r\n";

/// Tag a fully written file as Internet content. Best effort: volumes without
/// alternate data streams, such as FAT and exFAT, keep the file untagged.
#[cfg(windows)]
pub fn mark(path: &Path) {
    let mut stream = path.as_os_str().to_owned();
    stream.push(":Zone.Identifier");
    let _ = std::fs::write(stream, INTERNET);
}

/// Other platforms have no equivalent the app can rely on.
#[cfg(not(windows))]
pub fn mark(_: &Path) {}

/// Tag a file off the async executor's worker threads.
pub async fn mark_async(path: std::path::PathBuf) {
    let _ = tokio::task::spawn_blocking(move || mark(&path)).await;
}

#[cfg(all(test, windows))]
mod tests {
    #[test]
    fn saved_files_carry_the_internet_zone() {
        let file = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(file.path(), b"attachment").unwrap();
        super::mark(file.path());
        let mut stream = file.path().as_os_str().to_owned();
        stream.push(":Zone.Identifier");
        let tag = std::fs::read_to_string(stream).unwrap();
        assert_eq!(tag, "[ZoneTransfer]\r\nZoneId=3\r\n");
        assert_eq!(std::fs::read(file.path()).unwrap(), b"attachment");
    }
}

//! Small helpers.

use std::path::Path;

/// Cover URL in the form souvlaki's Windows backend expects: it strips the
/// `file://` prefix and opens the rest with `StorageFile::GetFileFromPathAsync`,
/// so this is `file://` + the native absolute path, not an RFC 8089 URL.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn smtc_cover_url(path: &Path) -> Option<String> {
    path.is_absolute().then(|| format!("file://{}", path.display()))
}

/// Seconds since the Unix epoch.
pub fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cover_urls() {
        assert_eq!(smtc_cover_url(Path::new("relative.jpg")), None);
        #[cfg(unix)]
        assert_eq!(smtc_cover_url(Path::new("/tmp/a b.jpg")).as_deref(), Some("file:///tmp/a b.jpg"));
        #[cfg(windows)]
        assert_eq!(
            smtc_cover_url(Path::new(r"C:\covers\a b.jpg")).as_deref(),
            Some(r"file://C:\covers\a b.jpg")
        );
    }
}

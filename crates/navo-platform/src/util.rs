//! Small helpers.

use std::path::Path;

/// Cover URL for souvlaki.
///
/// Windows: the backend strips the `file://` prefix and opens the rest with
/// `StorageFile::GetFileFromPathAsync`, so this is `file://` + the native
/// absolute path, not an RFC 8089 URL.
///
/// macOS: the backend hands the string to `NSURL URLWithString:`, which
/// rejects spaces and non-ASCII, so the path is percent-encoded.
#[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
pub fn smtc_cover_url(path: &Path) -> Option<String> {
    if !path.is_absolute() {
        return None;
    }
    if cfg!(target_os = "macos") {
        Some(format!("file://{}", percent_encode_path(&path.to_string_lossy())))
    } else {
        Some(format!("file://{}", path.display()))
    }
}

/// Percent-encode a Unix path for a `file://` URL: everything but unreserved
/// characters and `/`.
#[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
fn percent_encode_path(p: &str) -> String {
    let mut out = String::with_capacity(p.len());
    for b in p.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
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
        #[cfg(all(unix, not(target_os = "macos")))]
        assert_eq!(smtc_cover_url(Path::new("/tmp/a b.jpg")).as_deref(), Some("file:///tmp/a b.jpg"));
        #[cfg(target_os = "macos")]
        assert_eq!(
            smtc_cover_url(Path::new("/Users/Ёж/a b.jpg")).as_deref(),
            Some("file:///Users/%D0%81%D0%B6/a%20b.jpg")
        );
        #[cfg(windows)]
        assert_eq!(
            smtc_cover_url(Path::new(r"C:\covers\a b.jpg")).as_deref(),
            Some(r"file://C:\covers\a b.jpg")
        );
    }
}

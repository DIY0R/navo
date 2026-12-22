//! "Now playing" notifications on macOS through `osascript`.
//!
//! An ad-hoc signed, unbundled binary cannot post `UNUserNotification`s of its
//! own (the centre needs a bundle identifier), and `mac-notification-sys`
//! gets around that by borrowing another app's identity, which breaks after
//! every update. `osascript -e 'display notification …'` is shipped with
//! macOS and needs nothing from us; the notification is attributed to
//! "Script Editor" and the user allows it once in System Settings →
//! Notifications. No cover image: `display notification` has no icon
//! parameter.

use navo_core::Track;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// How long `osascript` may take before it is killed.
const TIMEOUT: Duration = Duration::from_secs(5);

/// The AppleScript: the strings come in as `argv`, so no quoting issues.
const SCRIPT: &str = "on run argv\n\
    display notification (item 1 of argv) with title (item 2 of argv) subtitle (item 3 of argv)\n\
    end run";

pub fn show(track: &Track) {
    let title = track.full_title();
    let artist = track.artist_line();
    let album = track.album.as_ref().map(|a| a.title.as_str()).unwrap_or("");
    let (body, subtitle) =
        if album.is_empty() { (artist.clone(), String::new()) } else { (album.to_string(), artist) };
    match Command::new("osascript")
        .arg("-e")
        .arg(SCRIPT)
        .arg("--")
        .arg(&body)
        .arg(&title)
        .arg(&subtitle)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(mut child) => {
            let t0 = Instant::now();
            loop {
                match child.try_wait() {
                    Ok(Some(status)) => {
                        if !status.success() {
                            tracing::debug!(?status, "osascript notification failed");
                        }
                        break;
                    }
                    Ok(None) if t0.elapsed() < TIMEOUT => std::thread::sleep(Duration::from_millis(50)),
                    Ok(None) => {
                        tracing::debug!("osascript notification timed out");
                        let _ = child.kill();
                        let _ = child.wait();
                        break;
                    }
                    Err(e) => {
                        tracing::debug!(error = %e, "osascript wait failed");
                        break;
                    }
                }
            }
        }
        Err(e) => tracing::debug!(error = %e, "cannot run osascript"),
    }
}

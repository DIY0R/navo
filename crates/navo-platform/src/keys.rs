//! Media-key queue and the mapping from OS media-control events.

use navo_core::MediaKey;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Step for "seek forward/backward" buttons without an explicit offset.
pub const SEEK_STEP_SECS: i64 = 10;
/// Keep at most this many unread key presses.
#[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
const MAX_QUEUED: usize = 64;

/// OS-neutral media-control event (mirrors souvlaki's `MediaControlEvent`).
#[derive(Debug, Clone, PartialEq)]
pub enum Control {
    Play,
    Pause,
    Toggle,
    Next,
    Previous,
    Stop,
    SeekForward,
    SeekBackward,
    SeekBy {
        forward: bool,
        by: Duration,
    },
    SetPosition(Duration),
    /// Volume, raise, open URI, quit… – not handled.
    Other,
}

pub fn map_control(c: Control) -> Option<MediaKey> {
    Some(match c {
        Control::Play => MediaKey::Play,
        Control::Pause => MediaKey::Pause,
        Control::Toggle => MediaKey::Toggle,
        Control::Next => MediaKey::Next,
        Control::Previous => MediaKey::Previous,
        Control::Stop => MediaKey::Stop,
        Control::SeekForward => MediaKey::SeekBy(SEEK_STEP_SECS),
        Control::SeekBackward => MediaKey::SeekBy(-SEEK_STEP_SECS),
        Control::SeekBy { forward, by } => {
            let secs = by.as_secs_f64().round().max(1.0) as i64;
            MediaKey::SeekBy(if forward { secs } else { -secs })
        }
        Control::SetPosition(p) => MediaKey::SeekTo(p),
        Control::Other => return None,
    })
}

/// Thread-safe queue drained by `poll_keys()`.
#[derive(Clone, Default)]
pub struct KeyQueue(Arc<Mutex<VecDeque<MediaKey>>>);

// Only the Windows / macOS souvlaki backend pushes keys.
#[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
impl KeyQueue {
    pub fn push(&self, key: MediaKey) {
        let mut q = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if q.len() >= MAX_QUEUED {
            q.pop_front();
        }
        q.push_back(key);
    }

    pub fn push_control(&self, c: Control) {
        if let Some(k) = map_control(c) {
            self.push(k);
        }
    }

    pub fn drain(&self) -> Vec<MediaKey> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).drain(..).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_controls() {
        assert_eq!(map_control(Control::Toggle), Some(MediaKey::Toggle));
        assert_eq!(map_control(Control::Next), Some(MediaKey::Next));
        assert_eq!(map_control(Control::SeekBackward), Some(MediaKey::SeekBy(-10)));
        assert_eq!(
            map_control(Control::SeekBy { forward: true, by: Duration::from_millis(4600) }),
            Some(MediaKey::SeekBy(5))
        );
        assert_eq!(
            map_control(Control::SeekBy { forward: false, by: Duration::from_millis(100) }),
            Some(MediaKey::SeekBy(-1))
        );
        assert_eq!(
            map_control(Control::SetPosition(Duration::from_secs(42))),
            Some(MediaKey::SeekTo(Duration::from_secs(42)))
        );
        assert_eq!(map_control(Control::Other), None);
    }

    #[test]
    fn queue_drains_in_order_and_is_bounded() {
        let q = KeyQueue::default();
        q.push_control(Control::Play);
        q.push_control(Control::Other);
        q.push(MediaKey::Next);
        assert_eq!(q.drain(), vec![MediaKey::Play, MediaKey::Next]);
        assert!(q.drain().is_empty());
        for _ in 0..100 {
            q.push(MediaKey::Next);
        }
        assert_eq!(q.drain().len(), MAX_QUEUED);
    }
}

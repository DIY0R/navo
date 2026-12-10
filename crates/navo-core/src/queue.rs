//! Play queue with shuffle and repeat.

use crate::model::Track;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RepeatMode {
    #[default]
    Off,
    All,
    One,
}

impl RepeatMode {
    pub fn cycle(self) -> Self {
        match self {
            Self::Off => Self::All,
            Self::All => Self::One,
            Self::One => Self::Off,
        }
    }
}

/// Where the queue came from (shown in the UI header).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum QueueOrigin {
    #[default]
    Manual,
    Liked,
    Playlist(String),
    Album(String),
    Artist(String),
    Search(String),
    /// Endless radio – the UI fetches more tracks when few remain.
    Wave,
}

#[derive(Debug, Clone, Default)]
pub struct Queue {
    tracks: Vec<Track>,
    /// Play order: indices into `tracks`.
    order: Vec<usize>,
    /// Position in `order`.
    cursor: Option<usize>,
    shuffle: bool,
    repeat: RepeatMode,
    origin: QueueOrigin,
    rng: u64,
}

impl Queue {
    pub fn new() -> Self {
        Self { rng: seed(), ..Self::default() }
    }

    /// Replace everything and start at `start` (index into `tracks`).
    pub fn replace(&mut self, tracks: Vec<Track>, start: usize, origin: QueueOrigin) {
        self.tracks = tracks;
        self.origin = origin;
        self.order = (0..self.tracks.len()).collect();
        if self.tracks.is_empty() {
            self.cursor = None;
            return;
        }
        let start = start.min(self.tracks.len() - 1);
        if self.shuffle {
            self.shuffle_order(start);
            self.cursor = Some(0);
        } else {
            self.cursor = Some(start);
        }
    }

    pub fn tracks(&self) -> &[Track] {
        &self.tracks
    }
    /// Mutable access, e.g. to update `liked` flags. Don't add/remove here.
    pub fn tracks_mut(&mut self) -> &mut [Track] {
        &mut self.tracks
    }
    pub fn len(&self) -> usize {
        self.tracks.len()
    }
    pub fn is_empty(&self) -> bool {
        self.tracks.is_empty()
    }
    pub fn origin(&self) -> &QueueOrigin {
        &self.origin
    }
    pub fn is_wave(&self) -> bool {
        self.origin == QueueOrigin::Wave
    }
    pub fn shuffle(&self) -> bool {
        self.shuffle
    }
    pub fn repeat(&self) -> RepeatMode {
        self.repeat
    }

    /// Index into [`Queue::tracks`] of the current track.
    pub fn current_index(&self) -> Option<usize> {
        self.cursor.map(|c| self.order[c])
    }
    pub fn current(&self) -> Option<&Track> {
        self.current_index().map(|i| &self.tracks[i])
    }

    /// Tracks in play order after the current one.
    pub fn upcoming(&self) -> Vec<&Track> {
        let from = self.cursor.map_or(0, |c| c + 1);
        self.order[from.min(self.order.len())..].iter().map(|&i| &self.tracks[i]).collect()
    }
    /// Number of tracks left after the current one (ignoring repeat).
    pub fn remaining(&self) -> usize {
        match self.cursor {
            Some(c) => self.order.len() - c - 1,
            None => self.order.len(),
        }
    }
    /// What [`Queue::advance`] would return, without moving.
    pub fn peek_next(&self) -> Option<&Track> {
        let c = self.cursor?;
        match self.repeat {
            RepeatMode::One => self.current(),
            _ if c + 1 < self.order.len() => Some(&self.tracks[self.order[c + 1]]),
            RepeatMode::All => self.order.first().map(|&i| &self.tracks[i]),
            RepeatMode::Off => None,
        }
    }

    /// Track ended naturally: honours repeat-one.
    pub fn advance(&mut self) -> Option<&Track> {
        if self.repeat == RepeatMode::One {
            return self.current();
        }
        self.step_forward()
    }

    /// User pressed "next": always moves (wraps if repeat is on).
    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> Option<&Track> {
        self.step_forward()
    }

    fn step_forward(&mut self) -> Option<&Track> {
        let c = self.cursor?;
        if c + 1 < self.order.len() {
            self.cursor = Some(c + 1);
        } else if self.repeat != RepeatMode::Off && !self.order.is_empty() {
            self.cursor = Some(0);
        } else {
            return None;
        }
        self.current()
    }

    /// User pressed "previous".
    pub fn prev(&mut self) -> Option<&Track> {
        let c = self.cursor?;
        if c > 0 {
            self.cursor = Some(c - 1);
        } else if self.repeat != RepeatMode::Off && !self.order.is_empty() {
            self.cursor = Some(self.order.len() - 1);
        }
        self.current()
    }

    /// Jump to a track by its index in [`Queue::tracks`].
    pub fn jump_to(&mut self, track_index: usize) -> Option<&Track> {
        let pos = self.order.iter().position(|&i| i == track_index)?;
        self.cursor = Some(pos);
        self.current()
    }

    /// Add tracks to the end (radio batches, "add to queue").
    pub fn append(&mut self, tracks: Vec<Track>) {
        let start = self.tracks.len();
        self.tracks.extend(tracks);
        self.order.extend(start..self.tracks.len());
        if self.cursor.is_none() && !self.tracks.is_empty() {
            self.cursor = Some(0);
        }
    }

    /// Insert a track right after the current one.
    pub fn play_next(&mut self, track: Track) {
        let idx = self.tracks.len();
        self.tracks.push(track);
        match self.cursor {
            Some(c) => self.order.insert(c + 1, idx),
            None => {
                self.order.push(idx);
                self.cursor = Some(self.order.len() - 1);
            }
        }
    }

    /// Remove a track by its index in [`Queue::tracks`].
    pub fn remove(&mut self, track_index: usize) {
        if track_index >= self.tracks.len() {
            return;
        }
        let Some(p) = self.order.iter().position(|&i| i == track_index) else {
            return;
        };
        self.tracks.remove(track_index);
        self.order.remove(p);
        for i in &mut self.order {
            if *i > track_index {
                *i -= 1;
            }
        }
        self.cursor = match self.cursor {
            _ if self.order.is_empty() => None,
            Some(c) if p < c => Some(c - 1),
            // current track removed: the next one takes its place
            Some(c) if p == c => Some(c.min(self.order.len() - 1)),
            c => c,
        };
    }

    pub fn clear(&mut self) {
        self.tracks.clear();
        self.order.clear();
        self.cursor = None;
        self.origin = QueueOrigin::Manual;
    }

    pub fn set_shuffle(&mut self, on: bool) {
        if on == self.shuffle {
            return;
        }
        self.shuffle = on;
        let current = self.current_index();
        if on {
            if let Some(cur) = current {
                self.shuffle_order(cur);
                self.cursor = Some(0);
            } else {
                self.order = (0..self.tracks.len()).collect();
                self.shuffle_tail(0);
            }
        } else {
            self.order = (0..self.tracks.len()).collect();
            self.cursor = current;
        }
    }
    pub fn toggle_shuffle(&mut self) -> bool {
        self.set_shuffle(!self.shuffle);
        self.shuffle
    }
    pub fn set_repeat(&mut self, mode: RepeatMode) {
        self.repeat = mode;
    }
    pub fn cycle_repeat(&mut self) -> RepeatMode {
        self.repeat = self.repeat.cycle();
        self.repeat
    }

    /// Order = [first, shuffled rest…]
    fn shuffle_order(&mut self, first: usize) {
        self.order = std::iter::once(first).chain((0..self.tracks.len()).filter(|&i| i != first)).collect();
        self.shuffle_tail(1);
    }
    fn shuffle_tail(&mut self, from: usize) {
        let n = self.order.len();
        if n <= from + 1 {
            return;
        }
        for i in (from + 1..n).rev() {
            let j = from + (self.next_rand() % (i - from + 1) as u64) as usize;
            self.order.swap(i, j);
        }
    }
    fn next_rand(&mut self) -> u64 {
        if self.rng == 0 {
            self.rng = seed();
        }
        // xorshift64*
        let mut x = self.rng;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.rng = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
}

fn seed() -> u64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    let t = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(0x9E37_79B9);
    t | 1
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::ProviderKind;

    fn t(id: &str) -> Track {
        Track {
            provider: ProviderKind::Demo,
            id: id.into(),
            title: id.into(),
            version: None,
            artists: vec![],
            album: None,
            duration_ms: 1000,
            cover_url: None,
            explicit: false,
            available: true,
            liked: None,
            has_lyrics: false,
            has_synced_lyrics: false,
            extra: None,
        }
    }
    fn ids(q: &Queue) -> Vec<String> {
        q.upcoming().iter().map(|t| t.id.clone()).collect()
    }

    #[test]
    fn linear_and_repeat() {
        let mut q = Queue::new();
        q.replace(vec![t("a"), t("b"), t("c")], 1, QueueOrigin::Liked);
        assert_eq!(q.current().unwrap().id, "b");
        assert_eq!(q.advance().unwrap().id, "c");
        assert!(q.advance().is_none());
        q.set_repeat(RepeatMode::All);
        assert_eq!(q.next().unwrap().id, "a");
        assert_eq!(q.prev().unwrap().id, "c");
        q.set_repeat(RepeatMode::One);
        assert_eq!(q.advance().unwrap().id, "c");
        assert_eq!(q.next().unwrap().id, "a");
    }

    #[test]
    fn shuffle_keeps_current_and_all_tracks() {
        let mut q = Queue::new();
        let tracks: Vec<_> = (0..20).map(|i| t(&i.to_string())).collect();
        q.replace(tracks, 5, QueueOrigin::Manual);
        q.set_shuffle(true);
        assert_eq!(q.current().unwrap().id, "5");
        let mut all = ids(&q);
        all.push("5".into());
        all.sort();
        let mut expect: Vec<String> = (0..20).map(|i| i.to_string()).collect();
        expect.sort();
        assert_eq!(all, expect);
        q.set_shuffle(false);
        assert_eq!(q.current().unwrap().id, "5");
        assert_eq!(ids(&q)[0], "6");
    }

    #[test]
    fn append_play_next_remove() {
        let mut q = Queue::new();
        q.append(vec![t("a"), t("b")]);
        assert_eq!(q.current().unwrap().id, "a");
        q.play_next(t("x"));
        assert_eq!(ids(&q), vec!["x", "b"]);
        q.next();
        assert_eq!(q.current().unwrap().id, "x");
        q.remove(0); // remove "a" (before cursor)
        assert_eq!(q.current().unwrap().id, "x");
        assert_eq!(ids(&q), vec!["b"]);
        assert_eq!(q.remaining(), 1);
    }
}

//! Trailing-edge debouncer: an item fires only after it has been the newest
//! one for `quiet` (so skipping through tracks quickly shows no toasts).

use std::time::{Duration, Instant};

pub struct Debouncer<T> {
    quiet: Duration,
    pending: Option<(T, Instant)>,
}

impl<T> Debouncer<T> {
    pub fn new(quiet: Duration) -> Self {
        Self { quiet, pending: None }
    }

    /// Replace the pending item; restarts the quiet period.
    pub fn push(&mut self, item: T, now: Instant) {
        self.pending = Some((item, now + self.quiet));
    }

    pub fn cancel(&mut self) {
        self.pending = None;
    }

    /// When the pending item becomes due, if any.
    pub fn deadline(&self) -> Option<Instant> {
        self.pending.as_ref().map(|(_, d)| *d)
    }

    /// Take the item if its quiet period is over.
    pub fn poll(&mut self, now: Instant) -> Option<T> {
        match &self.pending {
            Some((_, due)) if *due <= now => self.pending.take().map(|(t, _)| t),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fires_after_quiet_period() {
        let t0 = Instant::now();
        let q = Duration::from_millis(1000);
        let mut d = Debouncer::new(q);
        assert_eq!(d.poll(t0), None);
        d.push(1, t0);
        assert_eq!(d.deadline(), Some(t0 + q));
        assert_eq!(d.poll(t0 + Duration::from_millis(999)), None);
        assert_eq!(d.poll(t0 + q), Some(1));
        assert_eq!(d.poll(t0 + q * 2), None);
    }

    #[test]
    fn quick_skips_only_fire_last() {
        let t0 = Instant::now();
        let ms = Duration::from_millis;
        let mut d = Debouncer::new(ms(1000));
        d.push("a", t0);
        d.push("b", t0 + ms(300));
        d.push("c", t0 + ms(600));
        assert_eq!(d.poll(t0 + ms(1200)), None);
        assert_eq!(d.poll(t0 + ms(1600)), Some("c"));
        d.push("d", t0 + ms(2000));
        d.cancel();
        assert_eq!(d.poll(t0 + ms(5000)), None);
    }
}

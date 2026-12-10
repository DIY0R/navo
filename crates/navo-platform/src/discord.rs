//! Discord Rich Presence over local IPC. Runs on the integrations worker
//! thread: connects lazily, reconnects quietly with back-off, and rate-limits
//! updates (Discord accepts ~5 activity updates per 20 s).

use crate::activity::ActivitySpec;
use discord_rich_presence::activity::{Activity, ActivityType, Assets, StatusDisplayType, Timestamps};
use discord_rich_presence::{DiscordIpc, DiscordIpcClient};
use std::time::{Duration, Instant};

const RETRY_AFTER: Duration = Duration::from_secs(20);
const MIN_INTERVAL: Duration = Duration::from_secs(4);
/// Timestamp drift below this is not worth an update.
const DRIFT_SECS: i64 = 2;

pub struct Discord {
    app_id: String,
    client: Option<DiscordIpcClient>,
    retry_at: Option<Instant>,
    last_send: Option<Instant>,
    /// What Discord currently shows (`Some(None)` = cleared).
    shown: Option<Option<ActivitySpec>>,
    wanted: Option<ActivitySpec>,
}

impl Discord {
    pub fn new(app_id: String) -> Self {
        Self { app_id, client: None, retry_at: None, last_send: None, shown: None, wanted: None }
    }

    pub fn set(&mut self, spec: Option<ActivitySpec>) {
        self.wanted = spec;
    }

    fn dirty(&self) -> bool {
        match (&self.shown, &self.wanted) {
            (None, None) => false,
            (None, Some(_)) => true,
            (Some(shown), wanted) => match (shown, wanted) {
                (Some(a), Some(b)) => !a.roughly_eq(b, DRIFT_SECS),
                (None, None) => false,
                _ => true,
            },
        }
    }

    /// When `poll` should run next, if there is pending work.
    pub fn next_wakeup(&self) -> Option<Instant> {
        if !self.dirty() {
            return None;
        }
        let rate = self.last_send.map(|t| t + MIN_INTERVAL);
        match (rate, self.retry_at) {
            (Some(a), Some(b)) => Some(a.max(b)),
            (a, b) => a.or(b).or(Some(Instant::now())),
        }
    }

    /// Push the wanted activity if it changed and we're allowed to.
    pub fn poll(&mut self, now: Instant) {
        if !self.dirty() {
            return;
        }
        if self.last_send.is_some_and(|t| now < t + MIN_INTERVAL) {
            return;
        }
        if self.client.is_none() {
            if self.retry_at.is_some_and(|t| now < t) {
                return;
            }
            if self.wanted.is_none() {
                // Nothing to show and not connected: nothing to clear either.
                self.shown = Some(None);
                return;
            }
            let mut c = DiscordIpcClient::new(&self.app_id);
            match c.connect() {
                Ok(()) => {
                    tracing::info!("connected to Discord");
                    self.client = Some(c);
                    self.retry_at = None;
                }
                Err(e) => {
                    tracing::debug!("Discord not available: {e}");
                    self.retry_at = Some(now + RETRY_AFTER);
                    return;
                }
            }
        }
        let Some(client) = self.client.as_mut() else { return };
        let res = match &self.wanted {
            Some(spec) => client.set_activity(to_activity(spec)),
            None => client.clear_activity(),
        };
        self.last_send = Some(now);
        match res {
            Ok(()) => self.shown = Some(self.wanted.clone()),
            Err(e) => {
                tracing::debug!("Discord update failed, reconnecting later: {e}");
                if let Some(mut c) = self.client.take() {
                    let _ = c.close();
                }
                self.shown = None;
                self.retry_at = Some(now + RETRY_AFTER);
            }
        }
    }

    pub fn shutdown(&mut self) {
        if let Some(mut c) = self.client.take() {
            let _ = c.clear_activity();
            let _ = c.close();
        }
    }
}

fn to_activity(spec: &ActivitySpec) -> Activity<'_> {
    let mut a = Activity::new()
        .activity_type(ActivityType::Listening)
        .status_display_type(StatusDisplayType::Details)
        .details(spec.details.as_str())
        .state(spec.state.as_str());
    if spec.start.is_some() || spec.end.is_some() {
        // Discord expects milliseconds.
        let mut ts = Timestamps::new();
        if let Some(s) = spec.start {
            ts = ts.start(s * 1000);
        }
        if let Some(e) = spec.end {
            ts = ts.end(e * 1000);
        }
        a = a.timestamps(ts);
    }
    if let Some(img) = &spec.large_image {
        let mut assets = Assets::new().large_image(img.as_str());
        if let Some(t) = &spec.large_text {
            assets = assets.large_text(t.as_str());
        }
        a = a.assets(assets);
    }
    a
}

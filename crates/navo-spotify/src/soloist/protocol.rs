//! Soloist WebSocket API messages
//! (<https://developer.spotify.com/documentation/soloist/reference/websocket-api>).
//!
//! Client → server: flat JSON `{"type":"command","command":"seek","position_ms":0}`.
//! Server → client: JSON objects with a `type` field. There are no request ids;
//! `command_result` only means "dispatched" – state comes from events.

use serde_json::{Value, json};

#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    GetAuthState,
    GetState,
    /// `uri` = track / album / playlist / episode; `None` resumes.
    Play(Option<String>),
    Pause,
    Seek(u64),
    /// 0..=100
    SetVolume(u8),
    AddToQueue(String),
    SkipNext,
    SkipPrev,
    SetShuffle(bool),
    SetRepeatContext(bool),
    SetRepeatTrack(bool),
    Activate,
    Deactivate,
}

impl Command {
    pub fn to_json(&self) -> String {
        let mut m = json!({ "type": "command" });
        let (name, field): (&str, Option<(&str, Value)>) = match self {
            Command::GetAuthState => ("get_auth_state", None),
            Command::GetState => ("get_state", None),
            Command::Play(None) => ("play", None),
            Command::Play(Some(uri)) => ("play", Some(("uri", json!(uri)))),
            Command::Pause => ("pause", None),
            Command::Seek(ms) => ("seek", Some(("position_ms", json!(ms)))),
            Command::SetVolume(v) => ("set_volume", Some(("volume", json!((*v).min(100))))),
            Command::AddToQueue(uri) => ("add_to_queue", Some(("uri", json!(uri)))),
            Command::SkipNext => ("skip_next", None),
            Command::SkipPrev => ("skip_prev", None),
            Command::SetShuffle(on) => ("set_shuffle", Some(("enabled", json!(on)))),
            Command::SetRepeatContext(on) => ("set_repeat_context", Some(("enabled", json!(on)))),
            Command::SetRepeatTrack(on) => ("set_repeat_track", Some(("enabled", json!(on)))),
            Command::Activate => ("activate", None),
            Command::Deactivate => ("deactivate", None),
        };
        m["command"] = json!(name);
        if let Some((k, v)) = field {
            m[k] = v;
        }
        m.to_string()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Status {
    #[default]
    Idle,
    Playing,
    Paused,
    Buffering,
}

impl Status {
    fn parse(v: &Value) -> Option<Self> {
        Some(match v.as_str()? {
            "idle" => Self::Idle,
            "playing" => Self::Playing,
            "paused" => Self::Paused,
            "buffering" => Self::Buffering,
            _ => return None,
        })
    }
}

/// `position_ms` at `timestamp_ms` (Unix ms), advancing at `speed`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Anchor {
    pub position_ms: u64,
    pub timestamp_ms: i64,
    pub speed: f64,
}

impl Anchor {
    fn parse(v: &Value) -> Option<Self> {
        Some(Self {
            position_ms: v.get("position_ms")?.as_u64()?,
            timestamp_ms: v.get("timestamp_ms").and_then(Value::as_i64).unwrap_or_else(now_ms),
            speed: v.get("speed").and_then(Value::as_f64).unwrap_or(1.0),
        })
    }
    pub fn at(&self, now_ms: i64) -> u64 {
        let elapsed = (now_ms - self.timestamp_ms).max(0) as f64 * self.speed.max(0.0);
        self.position_ms.saturating_add(elapsed as u64)
    }
}

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// The subset of an Entity navo cares about.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Entity {
    pub uri: String,
    pub entity_type: String,
    pub name: Option<String>,
    pub duration_ms: Option<u64>,
    /// Largest cover URL.
    pub cover_url: Option<String>,
}

impl Entity {
    fn parse(v: &Value) -> Option<Self> {
        if !v.is_object() {
            return None;
        }
        let deco = &v["decorations"];
        let covers = deco["visual_identity"]["cover"].as_array();
        let rank = |s: &str| match s {
            "xlarge" => 4,
            "large" => 3,
            "default" => 2,
            "small" => 1,
            _ => 0,
        };
        let cover_url = covers.and_then(|c| {
            c.iter()
                .filter_map(|c| Some((rank(c["size"].as_str().unwrap_or("")), c["url"].as_str()?)))
                // ~300–640 px is plenty for a terminal; prefer "large".
                .max_by_key(|(r, _)| if *r == 3 { 10 } else { *r })
                .map(|(_, u)| u.to_string())
        });
        Some(Self {
            uri: v["uri"].as_str().unwrap_or_default().to_string(),
            entity_type: v["entity_type"].as_str().unwrap_or_default().to_string(),
            name: deco["identity"]["name"].as_str().map(str::to_string),
            duration_ms: deco["playback"]["duration_ms"].as_u64(),
            cover_url,
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    AuthState {
        logged_in: bool,
        is_active: bool,
    },
    PlaybackState {
        status: Status,
        item: Option<Entity>,
        position: Option<Anchor>,
        volume: Option<u8>,
        is_active: bool,
    },
    PositionSync(Anchor),
    TrackChanged(Option<Entity>),
    PlaybackChanged(Status),
    VolumeChanged(u8),
    DeviceChanged {
        is_active: bool,
    },
    CommandResult(String),
    Error(String),
    /// queue_changed, context_changed, options_changed, unknown types.
    Other(String),
}

pub fn parse_event(text: &str) -> Option<Event> {
    let v: Value = serde_json::from_str(text).ok()?;
    let ty = v.get("type")?.as_str()?;
    Some(match ty {
        "auth_state" => Event::AuthState {
            logged_in: v["logged_in"].as_bool().unwrap_or(false),
            is_active: v["is_active"].as_bool().unwrap_or(false),
        },
        "playback_state" => Event::PlaybackState {
            status: Status::parse(&v["status"]).unwrap_or_default(),
            item: Entity::parse(&v["item"]),
            position: Anchor::parse(&v["position"]),
            volume: v["volume"].as_u64().map(|x| x.min(100) as u8),
            is_active: v["is_active"].as_bool().unwrap_or(false),
        },
        "position_sync" => Event::PositionSync(Anchor::parse(&v["position"])?),
        "track_changed" => Event::TrackChanged(Entity::parse(&v["item"])),
        "playback_changed" => Event::PlaybackChanged(Status::parse(&v["status"])?),
        "volume_changed" => Event::VolumeChanged(v["volume"].as_u64()?.min(100) as u8),
        "device_changed" => Event::DeviceChanged { is_active: v["is_active"].as_bool().unwrap_or(false) },
        "command_result" => Event::CommandResult(v["command"].as_str().unwrap_or_default().to_string()),
        "error" => Event::Error(v["message"].as_str().unwrap_or("unknown error").to_string()),
        other => Event::Other(other.to_string()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_are_flat() {
        assert_eq!(Command::Pause.to_json(), r#"{"command":"pause","type":"command"}"#);
        let v: Value = serde_json::from_str(&Command::Seek(30000).to_json()).unwrap();
        assert_eq!(v, json!({"type":"command","command":"seek","position_ms":30000}));
        let v: Value =
            serde_json::from_str(&Command::Play(Some("spotify:track:x".into())).to_json()).unwrap();
        assert_eq!(v, json!({"type":"command","command":"play","uri":"spotify:track:x"}));
        let v: Value = serde_json::from_str(&Command::SetVolume(250).to_json()).unwrap();
        assert_eq!(v["volume"], 100);
        let v: Value = serde_json::from_str(&Command::SetShuffle(true).to_json()).unwrap();
        assert_eq!(v, json!({"type":"command","command":"set_shuffle","enabled":true}));
    }

    #[test]
    fn playback_state_fixture() {
        let text = r#"{"type":"playback_state","status":"playing","item":{"uri":"spotify:track:35pbQNMzooB4Qg6mRPt37b","entity_type":"track","decorations":{"identity":{"name":"This Dream Of You"},"visual_identity":{"cover":[{"url":"https://i.scdn.co/image/small","size":"small"},{"url":"https://i.scdn.co/image/large","size":"large"},{"url":"https://i.scdn.co/image/xl","size":"xlarge"}]},"playback":{"duration_ms":286406,"content_ratings":[]}}},"context":{"uri":"spotify:playlist:0N9wg7UZwjb6UO0MBzUscR","entity_type":"playlist"},"position":{"position_ms":21344,"timestamp_ms":1792921722717,"speed":1},"volume":80,"is_active":true,"options":{"shuffle":true,"repeat":"off","playback_speed":1,"modes":{"context_enhancement":"NONE"}},"available_actions":{"pause":{},"seek":{}}}"#;
        let Some(Event::PlaybackState { status, item, position, volume, is_active }) = parse_event(text)
        else {
            panic!("bad parse")
        };
        assert_eq!(status, Status::Playing);
        let item = item.unwrap();
        assert_eq!(item.uri, "spotify:track:35pbQNMzooB4Qg6mRPt37b");
        assert_eq!(item.duration_ms, Some(286406));
        assert_eq!(item.name.as_deref(), Some("This Dream Of You"));
        assert_eq!(item.cover_url.as_deref(), Some("https://i.scdn.co/image/large"));
        let p = position.unwrap();
        assert_eq!(p.position_ms, 21344);
        assert_eq!(p.at(1792921722717 + 1000), 22344);
        assert_eq!(volume, Some(80));
        assert!(is_active);
    }

    #[test]
    fn granular_events() {
        assert_eq!(
            parse_event(r#"{"type":"auth_state","logged_in":true,"is_active":false,"device_name":"navo"}"#),
            Some(Event::AuthState { logged_in: true, is_active: false })
        );
        assert_eq!(
            parse_event(
                r#"{ "type": "position_sync", "position": { "position_ms": 45000, "timestamp_ms": 1747654321000, "speed": 0.0 } }"#
            ),
            Some(Event::PositionSync(Anchor { position_ms: 45000, timestamp_ms: 1747654321000, speed: 0.0 }))
        );
        assert_eq!(
            parse_event(r#"{"type":"playback_changed","status":"paused"}"#),
            Some(Event::PlaybackChanged(Status::Paused))
        );
        assert_eq!(parse_event(r#"{"type":"volume_changed","volume":42}"#), Some(Event::VolumeChanged(42)));
        assert_eq!(
            parse_event(r#"{"type":"error","message":"command requires authentication"}"#),
            Some(Event::Error("command requires authentication".into()))
        );
        assert_eq!(
            parse_event(r#"{"type":"command_result","command":"pause"}"#),
            Some(Event::CommandResult("pause".into()))
        );
        assert_eq!(
            parse_event(r#"{"type":"queue_changed","previous":[],"upcoming":[]}"#),
            Some(Event::Other("queue_changed".into()))
        );
        let Some(Event::TrackChanged(Some(e))) =
            parse_event(r#"{"type":"track_changed","item":{"uri":"spotify:track:a","entity_type":"track"}}"#)
        else {
            panic!()
        };
        assert_eq!(e.uri, "spotify:track:a");
        assert_eq!(parse_event("not json"), None);
    }
}

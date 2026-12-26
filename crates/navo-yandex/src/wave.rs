//! "Моя волна" through rotor sessions.

use crate::api::RotorSessionDto;
use crate::client::{Client, Req};
use crate::convert;
use navo_core::tr;
use navo_core::{Result, Track};
use serde_json::{Map, Value, json};

pub const WAVE_SEED: &str = "user:onyourwave";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WaveSession {
    pub id: String,
    pub batch_id: Option<String>,
}

/// Tracks of a rotor response; each carries its batch id in `extra`.
pub fn batch_tracks(dto: &RotorSessionDto) -> Vec<Track> {
    dto.sequence
        .iter()
        .filter_map(|item| {
            let mut t = convert::track(item.track.clone()?, None)?;
            t.liked = item.liked;
            t.extra = dto.batch_id.clone();
            Some(t)
        })
        .collect()
}

pub async fn new_session(client: &Client, queue: &[String]) -> Result<(WaveSession, Vec<Track>)> {
    let mut body = json!({ "seeds": [WAVE_SEED], "includeTracksInResponse": true });
    if !queue.is_empty() {
        body["queue"] = json!(queue);
    }
    let dto: RotorSessionDto = client.send(Req::post("/rotor/session/new").json(body)).await?;
    let id = dto.radio_session_id.clone().ok_or_else(|| {
        navo_core::Error::api(tr!("волна: нет id сессии", "wave: no session id", "tölqin: sessiya idsi yöq"))
    })?;
    let tracks = batch_tracks(&dto);
    Ok((WaveSession { id, batch_id: dto.batch_id.clone() }, tracks))
}

/// Next batch; `Ok(None)` when the server forgot the session.
pub async fn next_batch(
    client: &Client,
    session: &WaveSession,
    queue: &[String],
) -> Result<Option<(String, Vec<Track>)>> {
    let dto: RotorSessionDto = client
        .send(Req::post(&format!("/rotor/session/{}/tracks", session.id)).json(json!({ "queue": queue })))
        .await?;
    if dto.unknown_session.unwrap_or(false) {
        return Ok(None);
    }
    let batch = dto.batch_id.clone().or_else(|| session.batch_id.clone()).unwrap_or_default();
    Ok(Some((batch, batch_tracks(&dto))))
}

/// Body of `/rotor/session/{id}/feedback` (MarshalX `SessionFeedback`).
pub fn feedback_body(
    event_type: &str,
    timestamp: &str,
    track_id: Option<&str>,
    played_secs: Option<f64>,
    batch_id: Option<&str>,
) -> Value {
    let mut event = Map::new();
    event.insert("type".into(), json!(event_type));
    event.insert("timestamp".into(), json!(timestamp));
    if let Some(t) = track_id {
        event.insert("trackId".into(), json!(t));
    }
    if let Some(s) = played_secs {
        event.insert("totalPlayedSeconds".into(), json!((s * 10.0).round() / 10.0));
    }
    let mut body = Map::new();
    body.insert("event".into(), Value::Object(event));
    if let Some(b) = batch_id.filter(|b| !b.is_empty()) {
        body.insert("batchId".into(), json!(b));
    }
    Value::Object(body)
}

pub async fn send_feedback(client: &Client, session: &WaveSession, body: Value) -> Result<()> {
    client.send_value(Req::post(&format!("/rotor/session/{}/feedback", session.id)).json(body)).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn feedback_shape() {
        let b =
            feedback_body("trackFinished", "2026-01-01T00:00:00.000Z", Some("1:2"), Some(61.234), Some("b"));
        assert_eq!(
            b,
            json!({"event": {"type": "trackFinished", "timestamp": "2026-01-01T00:00:00.000Z", "trackId": "1:2", "totalPlayedSeconds": 61.2}, "batchId": "b"})
        );
        let b = feedback_body("radioStarted", "t", None, None, None);
        assert_eq!(b, json!({"event": {"type": "radioStarted", "timestamp": "t"}}));
    }

    #[test]
    fn batch_ids_on_tracks() {
        let dto: RotorSessionDto = serde_json::from_value(json!({
            "radioSessionId": "s", "batchId": "b7",
            "sequence": [{"track": {"id": "1", "title": "A", "albums": [{"id": "9"}]}, "liked": true}, {"track": null}]
        }))
        .unwrap();
        let t = batch_tracks(&dto);
        assert_eq!(t.len(), 1);
        assert_eq!(t[0].extra.as_deref(), Some("b7"));
        assert_eq!(t[0].liked, Some(true));
        assert_eq!(convert::full_id(&t[0]), "1:9");
    }
}

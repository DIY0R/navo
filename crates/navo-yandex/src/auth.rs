//! OAuth device-code login (`oauth.yandex.ru`).

use crate::api::{DeviceCodeDto, TokenDto};
use crate::client::{CLIENT_ID, CLIENT_SECRET, Client, OAUTH_BASE, Tokens, net_err};
use navo_core::{Error, Result};
use navo_core::{tr, trf};
use std::time::{Duration, Instant};

pub const DEVICE_NAME: &str = "navo";

#[derive(Debug, Clone)]
pub struct PendingLogin {
    pub device_code: String,
    pub expires: Instant,
    pub interval: Duration,
    pub next_poll: Instant,
}

#[derive(Debug, Clone)]
pub struct DeviceCode {
    pub pending: PendingLogin,
    pub user_code: String,
    pub verification_url: String,
    pub expires_in: Duration,
}

/// 32 random hex chars.
pub fn random_hex(bytes: usize) -> String {
    let mut buf = vec![0u8; bytes];
    rand::fill(&mut buf[..]);
    hex::encode(buf)
}

pub async fn request_device_code(client: &Client) -> Result<DeviceCode> {
    let resp = client
        .http
        .post(format!("{OAUTH_BASE}/device/code"))
        .form(&[
            ("client_id", CLIENT_ID),
            ("device_id", client.device_id.as_str()),
            ("device_name", DEVICE_NAME),
        ])
        .send()
        .await
        .map_err(net_err)?;
    let status = resp.status();
    if status.as_u16() == 429 {
        return Err(Error::RateLimited);
    }
    let dto: DeviceCodeDto = resp.json().await.map_err(|_| {
        Error::api(trf!("вход: HTTP {status}", "sign-in: HTTP {status}", "kiriş: HTTP {status}"))
    })?;
    let (Some(device_code), Some(user_code)) = (dto.device_code, dto.user_code) else {
        return Err(Error::api(trf!(
            "вход: {}",
            "sign-in: {}",
            "kiriş: {}",
            dto.error_description.or(dto.error).unwrap_or_else(|| format!("HTTP {status}"))
        )));
    };
    let expires_in = Duration::from_secs(dto.expires_in.unwrap_or(300));
    let interval = Duration::from_secs(dto.interval.unwrap_or(5).max(1));
    let now = Instant::now();
    Ok(DeviceCode {
        pending: PendingLogin { device_code, expires: now + expires_in, interval, next_poll: now },
        user_code,
        verification_url: dto.verification_url.unwrap_or_else(|| "https://ya.ru/device".to_string()),
        expires_in,
    })
}

#[derive(Debug)]
pub enum PollResult {
    Pending,
    /// Server asked to poll slower.
    SlowDown,
    Done(Tokens),
    Expired,
    Denied(String),
}

pub fn classify(status: u16, dto: TokenDto) -> PollResult {
    if (200..300).contains(&status)
        && let Some(t) = Tokens::from_dto(dto.clone())
    {
        return PollResult::Done(t);
    }
    let desc = dto.error_description.clone().unwrap_or_default();
    match dto.error.as_deref() {
        Some("authorization_pending") => PollResult::Pending,
        Some("slow_down") => PollResult::SlowDown,
        Some("expired_token") => PollResult::Expired,
        Some("invalid_grant") if desc.to_lowercase().contains("expired") => PollResult::Expired,
        Some("access_denied") => {
            PollResult::Denied(tr!("доступ отклонён", "access denied", "ruxsat rad etildi").to_string())
        }
        Some(other) => PollResult::Denied(if desc.is_empty() { other.to_string() } else { desc }),
        None => PollResult::Denied(format!("HTTP {status}")),
    }
}

pub async fn poll_token(client: &Client, device_code: &str) -> Result<PollResult> {
    let resp = client
        .http
        .post(format!("{OAUTH_BASE}/token"))
        .form(&[
            ("grant_type", "device_code"),
            ("code", device_code),
            ("client_id", CLIENT_ID),
            ("client_secret", CLIENT_SECRET),
        ])
        .send()
        .await
        .map_err(net_err)?;
    let status = resp.status().as_u16();
    if status == 429 {
        return Ok(PollResult::SlowDown);
    }
    let dto: TokenDto = resp.json().await.unwrap_or_default();
    Ok(classify(status, dto))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dto(json: &str) -> TokenDto {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn classifies_poll_responses() {
        assert!(matches!(
            classify(
                400,
                dto(
                    r#"{"error": "authorization_pending", "error_description": "User has not yet authorized your application"}"#
                )
            ),
            PollResult::Pending
        ));
        assert!(matches!(
            classify(400, dto(r#"{"error": "invalid_grant", "error_description": "Code has expired"}"#)),
            PollResult::Expired
        ));
        assert!(matches!(classify(400, dto(r#"{"error": "access_denied"}"#)), PollResult::Denied(_)));
        match classify(200, dto(r#"{"access_token": "a", "refresh_token": "r", "expires_in": 31536000}"#)) {
            PollResult::Done(t) => {
                assert_eq!(t.access, "a");
                assert_eq!(t.refresh.as_deref(), Some("r"));
                assert!(t.expires_at.unwrap() > crate::client::unix_now());
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn hex_ids() {
        let a = random_hex(16);
        assert_eq!(a.len(), 32);
        assert_ne!(a, random_hex(16));
    }
}

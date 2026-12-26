//! Streaming: request signing, `get-file-info`, the legacy `download-info`
//! fallback and the decrypting progressive downloader.

use crate::api::{DownloadInfoDto, DownloadXml, FileInfoDto, LegacyDownloadInfoDto};
use crate::client::{Client, DESKTOP_CLIENT, Req, net_err, unix_now};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as B64;
use ctr::cipher::{KeyIvInit, StreamCipher, StreamCipherSeek};
use futures_util::StreamExt;
use hmac::{Hmac, KeyInit, Mac};
use md5::{Digest, Md5};
use navo_core::{BufferWriter, Error, Quality, Result, StreamInfo, StreamSource, progressive};
use navo_core::{tr, trf};
use sha2::Sha256;
use std::time::Duration;

/// Signing key of the Windows desktop app (bound to [`DESKTOP_CLIENT`]).
pub const DESKTOP_SIGN_KEY: &[u8] = b"kzqU4XhfCaY6B6JTHODeq5";
/// Signing key of the Android app (used for lyrics).
pub const ANDROID_SIGN_KEY: &[u8] = b"p93jhgh689SBReK6ghtw62";
/// Salt of the legacy `get-mp3` links.
const LEGACY_SALT: &str = "XGRlBW9FXlekgbPrRHuSiA";

/// Every codec the API knows, in MarshalX order.
pub const ALL_CODECS: [&str; 7] = ["flac", "flac-mp4", "aac-mp4", "he-aac-mp4", "aac", "he-aac", "mp3"];
/// Codecs without HE-AAC (symphonia support for SBR is uncertain).
pub const PREFERRED_CODECS: [&str; 5] = ["flac", "flac-mp4", "aac-mp4", "aac", "mp3"];
pub const TRANSPORT: &str = "encraw";

type HmacSha256 = Hmac<Sha256>;
type Aes128Ctr = ctr::Ctr128BE<aes::Aes128>;

fn hmac_b64(key: &[u8], msg: &str) -> String {
    // HMAC accepts keys of any length; this cannot fail.
    let mut mac = match <HmacSha256 as KeyInit>::new_from_slice(key) {
        Ok(m) => m,
        Err(_) => return String::new(),
    };
    mac.update(msg.as_bytes());
    B64.encode(mac.finalize().into_bytes())
}

/// `sign` for `/get-file-info`: base64(HMAC-SHA256(key, ts + trackId + quality +
/// codecs joined without commas + transports)) with the last char (the `=`
/// padding) cut off, exactly like MarshalX `get_file_info_sign`.
pub fn file_info_sign(ts: u64, track_id: &str, quality: &str, codecs: &[&str], transport: &str) -> String {
    let msg = format!("{ts}{track_id}{quality}{}{transport}", codecs.concat());
    let mut s = hmac_b64(DESKTOP_SIGN_KEY, &msg);
    s.pop();
    s
}

/// `sign` for `/tracks/{id}/lyrics`: base64(HMAC-SHA256(android key, numericId + ts)).
pub fn lyrics_sign(track_id: &str, ts: u64) -> String {
    let numeric = track_id.split(':').next().unwrap_or(track_id);
    hmac_b64(ANDROID_SIGN_KEY, &format!("{numeric}{ts}"))
}

/// Direct link for a legacy download-info XML.
pub fn legacy_url(x: &DownloadXml) -> String {
    let path_tail = x.path.strip_prefix('/').unwrap_or(&x.path);
    let sign = hex::encode(Md5::digest(format!("{LEGACY_SALT}{path_tail}{}", x.s).as_bytes()));
    format!("https://{}/get-mp3/{sign}/{}{}", x.host, x.ts, x.path)
}

/// AES-128-CTR over the whole file, counter block starting at zero; can
/// start at any byte offset.
pub struct Decryptor(Aes128Ctr);

impl Decryptor {
    pub fn new(key_hex: &str, offset: u64) -> Result<Self> {
        let key = hex::decode(key_hex.trim())
            .map_err(|_| Error::api(tr!("неверный ключ трека", "bad track key", "trek kaliti notöğri")))?;
        let mut c = Aes128Ctr::new_from_slices(&key, &[0u8; 16])
            .map_err(|_| Error::api(tr!("неверный ключ трека", "bad track key", "trek kaliti notöğri")))?;
        c.seek(offset);
        Ok(Self(c))
    }
    pub fn seek(&mut self, offset: u64) {
        self.0.seek(offset);
    }
    pub fn apply(&mut self, buf: &mut [u8]) {
        self.0.apply_keystream(buf);
    }
}

/// Decoder hint for a codec name.
pub fn format_hint(codec: &str) -> &'static str {
    match codec {
        "flac" => "flac",
        "flac-mp4" | "aac-mp4" | "he-aac-mp4" => "mp4",
        "aac" | "he-aac" => "aac",
        _ => "mp3",
    }
}

pub fn codec_label(codec: &str) -> &'static str {
    match codec {
        c if c.starts_with("flac") => "FLAC",
        c if c.contains("aac") => "AAC",
        _ => "MP3",
    }
}

fn quality_ladder(q: Quality) -> &'static [&'static str] {
    match q {
        Quality::Lossless => &["lossless", "hq", "nq"],
        Quality::High => &["hq", "nq"],
        Quality::Low => &["nq", "hq"],
    }
}

/// A resolved audio file.
#[derive(Debug, Clone)]
pub struct Resolved {
    pub urls: Vec<String>,
    /// Hex AES key for `encraw`, None for plain files.
    pub key: Option<String>,
    pub codec: String,
    pub bitrate_kbps: Option<u32>,
    /// API quality label (`lossless`, `hq`, `nq`, `preview`).
    pub quality: String,
}

impl Resolved {
    fn from_file_info(d: DownloadInfoDto) -> Option<Self> {
        let mut urls = d.urls;
        if let Some(u) = d.url
            && !urls.contains(&u)
        {
            urls.insert(0, u);
        }
        if urls.is_empty() {
            return None;
        }
        let key = match d.transport.as_deref() {
            Some("encraw") => Some(d.key.filter(|k| !k.is_empty())?),
            _ => None,
        };
        Some(Self {
            urls,
            key,
            codec: d.codec.unwrap_or_else(|| "mp3".into()),
            bitrate_kbps: d.bitrate.filter(|b| *b > 0).and_then(|b| u32::try_from(b).ok()),
            quality: d.quality.unwrap_or_default(),
        })
    }
}

/// Query `/get-file-info` for one quality and codec list.
pub async fn file_info(client: &Client, track_id: &str, quality: &str, codecs: &[&str]) -> Result<Resolved> {
    let ts = unix_now();
    let sign = file_info_sign(ts, track_id, quality, codecs, TRANSPORT);
    let req = Req::get("/get-file-info")
        .client_header(DESKTOP_CLIENT)
        .query("ts", ts)
        .query("trackId", track_id)
        .query("quality", quality)
        .query("codecs", codecs.join(","))
        .query("transports", TRANSPORT)
        .query("sign", sign);
    let dto: FileInfoDto = client.send(req).await?;
    dto.download_info
        .and_then(Resolved::from_file_info)
        .ok_or_else(|| Error::api(tr!("нет ссылки на файл", "no file link", "fayl havolasi yöq")))
}

/// Pick a legacy download-info entry.
pub fn pick_legacy(mut list: Vec<LegacyDownloadInfoDto>, q: Quality) -> Option<LegacyDownloadInfoDto> {
    list.retain(|d| d.download_info_url.is_some());
    // Full tracks first, then by bitrate (highest, or lowest for Low), MP3 first.
    list.sort_by_key(|d| {
        let br = d.bitrate_in_kbps.unwrap_or(0) as i64;
        (
            d.preview.unwrap_or(false),
            if q == Quality::Low { br } else { -br },
            d.codec.as_deref() != Some("mp3"),
        )
    });
    list.into_iter().next()
}

/// Legacy `/tracks/{id}/download-info` → XML → signed `get-mp3` link.
pub async fn legacy(client: &Client, track_id: &str, q: Quality) -> Result<Resolved> {
    let list: Vec<LegacyDownloadInfoDto> =
        client.send(Req::get(&format!("/tracks/{track_id}/download-info"))).await?;
    let pick = pick_legacy(list, q).ok_or(Error::Unavailable)?;
    let info_url = pick.download_info_url.clone().ok_or(Error::Unavailable)?;
    let xml = client.get_text(&info_url).await?;
    let x = DownloadXml::parse(&xml).ok_or_else(|| {
        Error::api(tr!(
            "неожиданный ответ download-info",
            "unexpected download-info response",
            "download-info kutilmagan javobi"
        ))
    })?;
    Ok(Resolved {
        urls: vec![legacy_url(&x)],
        key: None,
        codec: pick.codec.unwrap_or_else(|| "mp3".into()),
        bitrate_kbps: pick.bitrate_in_kbps.and_then(|b| u32::try_from(b).ok()),
        quality: if pick.preview.unwrap_or(false) { "preview".into() } else { "legacy".into() },
    })
}

fn fatal(e: &Error) -> bool {
    matches!(e, Error::NotLoggedIn | Error::RateLimited | Error::Network(_))
}

/// Find a playable file, falling back through qualities, codec lists and
/// finally the legacy API.
pub async fn resolve(client: &Client, track_id: &str, q: Quality) -> Result<Resolved> {
    let mut last = Error::Unavailable;
    for quality in quality_ladder(q) {
        for codecs in [&PREFERRED_CODECS[..], &ALL_CODECS[..]] {
            match file_info(client, track_id, quality, codecs).await {
                Ok(r) => return Ok(r),
                Err(e) if fatal(&e) => return Err(e),
                Err(e) => {
                    tracing::debug!("yandex: get-file-info {track_id} {quality}: {e}");
                    last = e;
                }
            }
        }
    }
    tracing::info!("yandex: get-file-info failed for {track_id} ({last}), trying download-info");
    match legacy(client, track_id, q).await {
        Ok(r) => Ok(r),
        Err(e) if fatal(&e) => Err(e),
        Err(e) => {
            tracing::warn!("yandex: legacy download-info failed for {track_id}: {e}");
            Err(last)
        }
    }
}

async fn get_range(http: &reqwest::Client, url: &str, offset: u64) -> Result<reqwest::Response> {
    let mut req = http.get(url);
    if offset > 0 {
        req = req.header("Range", format!("bytes={offset}-"));
    }
    let resp = req.send().await.map_err(net_err)?;
    let status = resp.status();
    if !status.is_success() {
        return Err(crate::client::map_status(status, &serde_json::Value::Null));
    }
    Ok(resp)
}

/// Open the first working URL.
async fn first_response(http: &reqwest::Client, urls: &[String]) -> Result<(usize, reqwest::Response)> {
    let mut last = Error::Unavailable;
    for (i, url) in urls.iter().enumerate() {
        match get_range(http, url, 0).await {
            Ok(r) => return Ok((i, r)),
            Err(e) => {
                tracing::debug!("yandex: stream url #{i} failed: {e}");
                last = e;
            }
        }
    }
    Err(last)
}

/// Start downloading `r` in the background and return a stream source as
/// soon as the response headers arrive.
pub async fn start(http: &reqwest::Client, r: Resolved) -> Result<StreamSource> {
    let mut dec = match &r.key {
        Some(k) => Some(Decryptor::new(k, 0)?),
        None => None,
    };
    let (idx, resp) = first_response(http, &r.urls).await?;
    let total = resp.content_length().filter(|n| *n > 0);
    let (writer, reader) = progressive(total);
    let info = StreamInfo {
        codec: codec_label(&r.codec).to_string(),
        bitrate_kbps: r.bitrate_kbps,
        sample_rate: None,
        lossless: r.codec.starts_with("flac"),
    };
    if r.quality == "preview" {
        tracing::warn!("yandex: only a 30 s preview is available for this track");
    }
    let http = http.clone();
    let urls = r.urls.clone();
    tokio::spawn(async move {
        pump(&http, &urls, idx, resp, &writer, dec.as_mut(), total).await;
    });
    Ok(StreamSource { reader: Box::new(reader), format_hint: Some(format_hint(&r.codec).to_string()), info })
}

const MAX_RETRIES: u32 = 4;

/// Copy the body into the buffer, decrypting on the fly; resumes with a
/// Range request when the connection drops.
async fn pump(
    http: &reqwest::Client,
    urls: &[String],
    mut idx: usize,
    first: reqwest::Response,
    writer: &BufferWriter,
    mut dec: Option<&mut Decryptor>,
    total: Option<u64>,
) {
    let mut offset: u64 = 0;
    let mut resp = Some(first);
    let mut retries = 0u32;
    loop {
        let r = match resp.take() {
            Some(r) => r,
            None => match get_range(http, &urls[idx % urls.len()], offset).await {
                Ok(r) => r,
                Err(e) => {
                    retries += 1;
                    if retries > MAX_RETRIES || writer.is_abandoned() {
                        writer.fail(trf!(
                            "загрузка не удалась: {e}",
                            "download failed: {e}",
                            "yuklab bölmadi: {e}"
                        ));
                        return;
                    }
                    idx += 1;
                    tokio::time::sleep(Duration::from_secs(u64::from(retries))).await;
                    continue;
                }
            },
        };
        // A server that ignores Range answers 200 with the whole file.
        let mut skip = if offset > 0 && r.status().as_u16() == 200 { offset } else { 0 };
        if let Some(d) = dec.as_deref_mut() {
            d.seek(offset);
        }
        let mut body = r.bytes_stream();
        let mut failed = false;
        while let Some(chunk) = body.next().await {
            let chunk = match chunk {
                Ok(c) => c,
                Err(e) => {
                    tracing::debug!("yandex: stream interrupted at {offset}: {e}");
                    failed = true;
                    break;
                }
            };
            let mut data = &chunk[..];
            if skip > 0 {
                let n = skip.min(data.len() as u64) as usize;
                data = &data[n..];
                skip -= n as u64;
                if data.is_empty() {
                    continue;
                }
            }
            let mut buf = data.to_vec();
            if let Some(d) = dec.as_deref_mut() {
                d.apply(&mut buf);
            }
            if !writer.write(&buf) {
                return; // reader dropped
            }
            offset += buf.len() as u64;
            retries = 0;
        }
        if !failed && total.is_none_or(|t| offset >= t) {
            writer.finish();
            return;
        }
        retries += 1;
        if retries > MAX_RETRIES || writer.is_abandoned() {
            writer.fail(tr!("соединение прервано", "connection lost", "aloqa uzildi"));
            return;
        }
        tokio::time::sleep(Duration::from_millis(500 * u64::from(retries))).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Expected values computed with python3 (hmac/hashlib/base64), see NOTES.md.
    #[test]
    fn signs_file_info() {
        assert_eq!(
            file_info_sign(1_700_000_000, "12345", "lossless", &ALL_CODECS, "encraw"),
            "ldTWNQuyZT1VGr65FcGCqeoTZGmm1E3dUzNfLzUUN3Q"
        );
        assert_eq!(
            file_info_sign(1_700_000_000, "12345", "hq", &PREFERRED_CODECS, "encraw"),
            "OeW7yl7+3MBW/CfmLq3YWSMDtidCfXgIwgV5kAKbjh0"
        );
    }

    #[test]
    fn signs_lyrics() {
        assert_eq!(lyrics_sign("12345", 1_700_000_000), "Ucx7ny+5EZuyvj1G6+agFdud6MV8nQXkvdrNs95cyEM=");
        assert_eq!(lyrics_sign("12345:678", 1_700_000_000), lyrics_sign("12345", 1_700_000_000));
    }

    #[test]
    fn legacy_link() {
        let x = DownloadXml {
            host: "h.example".into(),
            path: "/abc/def".into(),
            ts: "77".into(),
            s: "xyz".into(),
        };
        assert_eq!(legacy_url(&x), "https://h.example/get-mp3/d669f08d97e285698d57eb04a509c1ff/77/abc/def");
    }

    // Ciphertext from `openssl enc -aes-128-ctr -K 000102…0f -iv 0` of bytes 0..100.
    const CT: &str = "c6a03934838a5d8567468b69adc5d6766357018681d5a2095162a7f879e9331569f7a570bdbe80abcba050434cac9eb2899c191d005ff40f68640c65a08ac2697022f49c4e699df7cd5b1b998a249ff0cbd3cbda3027d71618077986c3408e44b43f9e31";
    const KEY: &str = "000102030405060708090a0b0c0d0e0f";

    #[test]
    fn decrypts_whole_and_chunked() {
        let plain: Vec<u8> = (0..100u8).collect();
        let mut buf = hex::decode(CT).unwrap();
        Decryptor::new(KEY, 0).unwrap().apply(&mut buf);
        assert_eq!(buf, plain);

        let mut buf = hex::decode(CT).unwrap();
        let mut d = Decryptor::new(KEY, 0).unwrap();
        for chunk in buf.chunks_mut(7) {
            d.apply(chunk);
        }
        assert_eq!(buf, plain);
    }

    #[test]
    fn decrypts_from_middle() {
        let plain: Vec<u8> = (0..100u8).collect();
        let ct = hex::decode(CT).unwrap();
        for start in [1usize, 15, 16, 17, 50, 99] {
            let mut buf = ct[start..].to_vec();
            Decryptor::new(KEY, start as u64).unwrap().apply(&mut buf);
            assert_eq!(buf, plain[start..], "offset {start}");
        }
        let mut d = Decryptor::new(KEY, 0).unwrap();
        d.seek(33);
        let mut buf = ct[33..40].to_vec();
        d.apply(&mut buf);
        assert_eq!(buf, plain[33..40]);
        assert!(Decryptor::new("zz", 0).is_err());
        assert!(Decryptor::new("0011", 0).is_err());
    }

    #[test]
    fn codecs() {
        assert_eq!(format_hint("flac"), "flac");
        assert_eq!(format_hint("flac-mp4"), "mp4");
        assert_eq!(format_hint("he-aac-mp4"), "mp4");
        assert_eq!(format_hint("aac"), "aac");
        assert_eq!(format_hint("mp3"), "mp3");
        assert_eq!(codec_label("flac-mp4"), "FLAC");
        assert_eq!(codec_label("he-aac"), "AAC");
        assert_eq!(codec_label("mp3"), "MP3");
    }

    #[test]
    fn resolved_from_fixture() {
        let path = format!("{}/tests/fixtures/file_info_preview.json", env!("CARGO_MANIFEST_DIR"));
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let f: FileInfoDto = serde_json::from_value(v["result"].clone()).unwrap();
        let r = Resolved::from_file_info(f.download_info.unwrap()).unwrap();
        assert_eq!(r.codec, "mp3");
        assert_eq!(r.quality, "preview");
        assert_eq!(r.bitrate_kbps, Some(128));
        assert!(r.key.is_some());
        assert_eq!(r.urls.iter().filter(|u| u.contains("uztas01")).count(), 1, "url not duplicated");
    }

    #[test]
    fn legacy_pick() {
        let mk = |codec: &str, br, preview| LegacyDownloadInfoDto {
            codec: Some(codec.into()),
            bitrate_in_kbps: Some(br),
            download_info_url: Some("u".into()),
            preview: Some(preview),
        };
        let list =
            vec![mk("mp3", 128, true), mk("mp3", 192, false), mk("aac", 320, false), mk("mp3", 320, false)];
        let best = pick_legacy(list.clone(), Quality::High).unwrap();
        assert_eq!((best.codec.as_deref(), best.bitrate_in_kbps), (Some("mp3"), Some(320)));
        let low = pick_legacy(list, Quality::Low).unwrap();
        assert_eq!(low.bitrate_in_kbps, Some(192));
    }
}

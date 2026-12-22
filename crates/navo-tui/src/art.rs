//! Album covers: fetch → disk cache → decode off-thread → LRU, plus the
//! half-block renderer and Sixel protocol cache.

use crate::theme::{self, Rgb};
use image::{DynamicImage, RgbImage};
use ratatui::buffer::Buffer;
use ratatui::layout::{Rect, Size};
use ratatui::style::Color;
use ratatui_image::Resize;
use ratatui_image::picker::Picker;
use ratatui_image::protocol::Protocol;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

/// Longest side of a decoded cover kept in memory.
const MAX_SIDE: u32 = 512;
/// Decoded covers kept in the LRU.
const LRU_CAP: usize = 48;
/// Encoded Sixel protocols kept (player cover + full-screen cover + a few
/// screens of list thumbnails; a thumbnail is a couple of KB).
const SIXEL_CAP: usize = 160;

/// A decoded cover.
#[derive(Debug)]
pub struct Cover {
    pub img: RgbImage,
    /// File on disk (for SMTC / toasts), if any.
    pub path: Option<PathBuf>,
    /// Accent extracted from the cover (`None` for greyscale art).
    pub accent: Option<Rgb>,
}

pub fn cache_name(url: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in url.bytes() {
        h = (h ^ b as u64).wrapping_mul(0x0100_0000_01b3);
    }
    format!("{h:016x}.img")
}

/// Turn any decoded image into a [`Cover`] (resize, accent).
pub fn finish(img: DynamicImage, path: Option<PathBuf>) -> Cover {
    let img = if img.width() > MAX_SIDE || img.height() > MAX_SIDE {
        img.thumbnail(MAX_SIDE, MAX_SIDE)
    } else {
        img
    };
    let img = img.to_rgb8();
    let small = image::imageops::thumbnail(&img, 40, 40);
    let px: Vec<Rgb> = small.pixels().map(|p| Rgb(p.0[0], p.0[1], p.0[2])).collect();
    let accent = theme::extract_accent(&px, theme::BG_ASSUMED);
    Cover { img, path, accent }
}

/// Synchronous demo cover (used by snapshots and the demo loader).
pub fn demo_cover(url: &str) -> Option<Cover> {
    let id = url.strip_prefix("demo://cover/")?;
    Some(finish(DynamicImage::ImageRgb8(crate::demo::covers::render(id, 256)), None))
}

/// Load a cover: demo scheme, disk cache or network. Runs on a tokio task;
/// decoding happens on the blocking pool.
pub async fn load(url: String, http: reqwest::Client) -> Result<Cover, String> {
    if url.starts_with("demo://") {
        let u = url.clone();
        let cover = tokio::task::spawn_blocking(move || {
            let mut c = demo_cover(&u).ok_or_else(|| "bad demo url".to_string())?;
            // write a PNG so platform hooks (toasts, SMTC) have a file
            let path = navo_core::paths::covers_dir().join(cache_name(&u)).with_extension("png");
            if path.exists() || c.img.save(&path).is_ok() {
                c.path = Some(path);
            }
            Ok::<_, String>(c)
        })
        .await
        .map_err(|e| e.to_string())??;
        return Ok(cover);
    }
    let path = navo_core::paths::covers_dir().join(cache_name(&url));
    let bytes = match tokio::fs::read(&path).await {
        Ok(b) if !b.is_empty() => b,
        _ => {
            let resp = http.get(&url).send().await.map_err(|e| e.to_string())?;
            if !resp.status().is_success() {
                return Err(format!("HTTP {}", resp.status()));
            }
            let b = resp.bytes().await.map_err(|e| e.to_string())?.to_vec();
            let tmp = path.with_extension("tmp");
            if tokio::fs::write(&tmp, &b).await.is_ok() {
                let _ = tokio::fs::rename(&tmp, &path).await;
            }
            b
        }
    };
    tokio::task::spawn_blocking(move || {
        let img = image::load_from_memory(&bytes).map_err(|e| e.to_string())?;
        Ok(finish(img, Some(path)))
    })
    .await
    .map_err(|e| e.to_string())?
}

pub enum Entry {
    Loading,
    Ready(Arc<Cover>),
    Failed,
}

/// Half-block pixels for one cover at one size.
pub struct Pixels {
    pub w: u16,
    pub h_px: u16,
    pub px: Vec<Rgb>,
}

/// A cache slot: the entry plus the last frame-tick it was asked for (the
/// eviction order). A counter instead of a `VecDeque` keeps `want` O(1) —
/// it is called for every visible thumbnail on every frame.
struct Slot {
    entry: Entry,
    stamp: u64,
}

#[derive(Default)]
pub struct CoverStore {
    entries: HashMap<String, Slot>,
    clock: u64,
    scaled: HashMap<(String, u16, u16), Arc<Pixels>>,
    /// Encoded Sixel protocols with the frame-tick they were last drawn at.
    sixel: HashMap<(String, u16, u16), (Protocol, u64)>,
    sixel_pending: std::collections::HashSet<(String, u16, u16)>,
}

impl CoverStore {
    pub fn ready(&self, url: &str) -> Option<Arc<Cover>> {
        match self.entries.get(url) {
            Some(Slot { entry: Entry::Ready(c), .. }) => Some(c.clone()),
            _ => None,
        }
    }
    /// True when the caller should start loading `url`.
    pub fn want(&mut self, url: &str) -> bool {
        self.clock += 1;
        let stamp = self.clock;
        if let Some(slot) = self.entries.get_mut(url) {
            slot.stamp = stamp;
            return false;
        }
        self.entries.insert(url.to_string(), Slot { entry: Entry::Loading, stamp });
        true
    }
    pub fn insert(&mut self, url: String, res: Result<Cover, String>) {
        self.clock += 1;
        let stamp = self.clock;
        match res {
            Ok(c) => {
                self.entries.insert(url, Slot { entry: Entry::Ready(Arc::new(c)), stamp });
                while self.entries.len() > LRU_CAP {
                    // evict the least recently wanted cover
                    let Some(old) = self.entries.iter().min_by_key(|(_, s)| s.stamp).map(|(u, _)| u.clone())
                    else {
                        break;
                    };
                    self.entries.remove(&old);
                    self.scaled.retain(|k, _| k.0 != old);
                    self.sixel.retain(|k, _| k.0 != old);
                }
            }
            Err(e) => {
                tracing::debug!(%url, error = %e, "cover failed");
                self.entries.insert(url, Slot { entry: Entry::Failed, stamp });
            }
        }
    }

    /// Pixels for a `w`×`h_px` half-block rendering (cached).
    pub fn pixels(&mut self, url: &str, w: u16, h_px: u16) -> Option<Arc<Pixels>> {
        let key = (url.to_string(), w, h_px);
        if let Some(p) = self.scaled.get(&key) {
            return Some(p.clone());
        }
        let cover = self.ready(url)?;
        let small = image::imageops::thumbnail(&cover.img, w as u32, h_px as u32);
        let px = small.pixels().map(|p| Rgb(p.0[0], p.0[1], p.0[2])).collect();
        let p = Arc::new(Pixels { w, h_px, px });
        if self.scaled.len() > 64 {
            self.scaled.clear();
        }
        self.scaled.insert(key, p.clone());
        Some(p)
    }

    /// A ready Sixel protocol for this cover at this cell size, if encoded.
    /// Marks it as recently used.
    pub fn sixel(&mut self, url: &str, w: u16, h: u16) -> Option<&Protocol> {
        self.clock += 1;
        let stamp = self.clock;
        let (p, s) = self.sixel.get_mut(&(url.to_string(), w, h))?;
        *s = stamp;
        Some(p)
    }
    /// Mark a Sixel encode as started; returns false if already pending/done.
    pub fn sixel_begin(&mut self, url: &str, w: u16, h: u16) -> bool {
        let key = (url.to_string(), w, h);
        if self.sixel.contains_key(&key) {
            return false;
        }
        self.sixel_pending.insert(key)
    }
    pub fn sixel_done(&mut self, url: String, w: u16, h: u16, p: Option<Protocol>) {
        let key = (url, w, h);
        self.sixel_pending.remove(&key);
        if let Some(p) = p {
            self.clock += 1;
            let stamp = self.clock;
            self.sixel.insert(key, (p, stamp));
            // evict the least recently drawn protocols one at a time: clearing
            // everything would flip every visible image back to half blocks
            while self.sixel.len() > SIXEL_CAP {
                let Some(old) = self.sixel.iter().min_by_key(|(_, (_, s))| *s).map(|(k, _)| k.clone()) else {
                    break;
                };
                self.sixel.remove(&old);
            }
        }
    }
}

/// Encode a cover with the picker's image protocol — Sixel, kitty or iTerm2
/// (blocking; run on the blocking pool). The name is historical: Sixel was
/// the first and, in Windows Terminal, the only protocol.
pub fn encode_sixel(picker: &Picker, cover: &Cover, w: u16, h: u16) -> Option<Protocol> {
    picker
        .new_protocol(
            DynamicImage::ImageRgb8(cover.img.clone()),
            Size::new(w, h),
            Resize::Scale(Some(ratatui_image::FilterType::Triangle)),
        )
        .map_err(|e| tracing::debug!(error = %e, "sixel encode failed"))
        .ok()
}

/// Is pixel (x, y) of a `w`×`h` image outside a rounded rectangle of radius `r`?
fn outside_round(x: u16, y: u16, w: u16, h: u16, r: f32) -> bool {
    if r <= 0.0 {
        return false;
    }
    let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
    let cx = if fx < r {
        r
    } else if fx > w as f32 - r {
        w as f32 - r
    } else {
        return false;
    };
    let cy = if fy < r {
        r
    } else if fy > h as f32 - r {
        h as f32 - r
    } else {
        return false;
    };
    (fx - cx).powi(2) + (fy - cy).powi(2) > r * r
}

/// Draw pixels as half blocks (`▀` top = fg, bottom = bg). `radius` rounds the
/// corners (in pixels); masked pixels become `bg`.
pub fn draw_halfblocks(buf: &mut Buffer, area: Rect, pixels: &Pixels, radius: f32, bg: Color) {
    let rows = pixels.h_px.div_ceil(2);
    for row in 0..rows.min(area.height) {
        for col in 0..pixels.w.min(area.width) {
            let get = |y: u16| -> Option<Color> {
                if y >= pixels.h_px || outside_round(col, y, pixels.w, pixels.h_px, radius) {
                    None
                } else {
                    pixels.px.get(y as usize * pixels.w as usize + col as usize).map(|c| c.color())
                }
            };
            let (top, bot) = (get(row * 2), get(row * 2 + 1));
            let Some(cell) = buf.cell_mut((area.x + col, area.y + row)) else { continue };
            match (top, bot) {
                (Some(t), Some(b)) => {
                    cell.set_char('▀').set_fg(t).set_bg(b);
                }
                (Some(t), None) => {
                    cell.set_char('▀').set_fg(t).set_bg(bg);
                }
                (None, Some(b)) => {
                    cell.set_char('▄').set_fg(b).set_bg(bg);
                }
                (None, None) => {
                    cell.set_char(' ').set_bg(bg);
                }
            }
        }
    }
}

/// Faint rounded square shown while a cover loads (and for tracks without art).
pub fn draw_placeholder(buf: &mut Buffer, area: Rect, radius: f32, bg: Color, tone: Rgb) {
    let px = Pixels {
        w: area.width,
        h_px: area.height * 2,
        px: vec![tone; area.width as usize * area.height as usize * 2],
    };
    draw_halfblocks(buf, area, &px, radius, bg);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rounded_mask() {
        assert!(outside_round(0, 0, 10, 10, 2.0));
        assert!(!outside_round(5, 5, 10, 10, 2.0));
        assert!(!outside_round(1, 1, 10, 10, 2.0));
        assert!(!outside_round(0, 0, 10, 10, 0.0));
    }

    #[test]
    fn demo_cover_decodes_with_accent() {
        let c = demo_cover("demo://cover/a1").expect("cover");
        assert_eq!(c.img.width(), 256);
        assert!(c.accent.is_some());
    }
}

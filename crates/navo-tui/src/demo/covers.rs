//! Procedural abstract album covers for the demo: smooth gradients and soft
//! shapes, so screenshots look rich without shipping any artwork.

use crate::theme::{Oklab, lch_to_rgb_clipped};
use image::{Rgb as Px, RgbImage};

#[derive(Clone, Copy)]
enum Style {
    Sun,
    Aurora,
    Rings,
    Dunes,
    Orb,
}

fn spec(id: &str) -> (Style, f32) {
    // (style, base hue in degrees)
    match id {
        "a1" => (Style::Sun, 300.0),
        "a2" => (Style::Orb, 35.0),
        "a3" => (Style::Aurora, 200.0),
        "a4" => (Style::Rings, 160.0),
        "a5" => (Style::Dunes, 25.0),
        "a6" => (Style::Sun, 230.0),
        "a7" => (Style::Aurora, 340.0),
        "a8" => (Style::Rings, 265.0),
        "a9" => (Style::Aurora, 150.0),
        "a10" => (Style::Dunes, 285.0),
        _ => {
            let h = id.bytes().fold(7u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32));
            (Style::Orb, (h % 360) as f32)
        }
    }
}

#[derive(Clone, Copy)]
struct C([f32; 3]);

impl C {
    fn lch(l: f32, c: f32, h_deg: f32) -> C {
        let p = lch_to_rgb_clipped(l, c, h_deg.to_radians());
        C([p.0 as f32, p.1 as f32, p.2 as f32])
    }
    fn mix(self, o: C, t: f32) -> C {
        let t = t.clamp(0.0, 1.0);
        C([0, 1, 2].map(|i| self.0[i] + (o.0[i] - self.0[i]) * t))
    }
    fn px(self) -> Px<u8> {
        Px(self.0.map(|v| v.round().clamp(0.0, 255.0) as u8))
    }
}

fn smooth(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Render the cover for a demo id (`a1` … `a10`, anything else gets a hashed orb).
pub fn render(id: &str, size: u32) -> RgbImage {
    let (style, h) = spec(id);
    let s = size as f32;
    let mut img = RgbImage::new(size, size);
    for y in 0..size {
        for x in 0..size {
            let (u, v) = ((x as f32 + 0.5) / s, (y as f32 + 0.5) / s);
            let c = match style {
                Style::Sun => sun(u, v, h),
                Style::Aurora => aurora(u, v, h),
                Style::Rings => rings(u, v, h),
                Style::Dunes => dunes(u, v, h),
                Style::Orb => orb(u, v, h),
            };
            img.put_pixel(x, y, c.px());
        }
    }
    img
}

fn sun(u: f32, v: f32, h: f32) -> C {
    let sky_top = C::lch(0.28, 0.08, h);
    let sky_low = C::lch(0.62, 0.14, h + 50.0);
    let mut c = sky_top.mix(sky_low, smooth(0.0, 0.7, v));
    // sun disc
    let (cx, cy, r) = (0.5, 0.56, 0.24);
    let d = ((u - cx).powi(2) + (v - cy).powi(2)).sqrt();
    let sun_c = C::lch(0.86, 0.12, h + 90.0).mix(C::lch(0.72, 0.16, h + 60.0), smooth(cy - r, cy + r, v));
    // glow
    c = c.mix(C::lch(0.75, 0.13, h + 70.0), (1.0 - smooth(r, r + 0.25, d)) * 0.35);
    if d < r {
        // horizontal cuts through the lower half of the sun
        let band = ((v - cy) * 38.0).sin();
        let cut = v > cy + 0.02 && band > 0.55 - (v - cy) * 2.0;
        if !cut {
            c = sun_c.mix(c, smooth(r - 0.006, r, d));
        }
    }
    // horizon water
    if v > 0.72 {
        let water = C::lch(0.22, 0.06, h - 10.0);
        let shimmer = ((u * 9.0 + v * 60.0).sin() * 0.5 + 0.5) * (1.0 - smooth(0.0, 0.18, (u - 0.5).abs()));
        c = water.mix(C::lch(0.7, 0.12, h + 70.0), shimmer * 0.45 * (1.0 - smooth(0.72, 1.0, v)));
    }
    c
}

fn blob(u: f32, v: f32, cx: f32, cy: f32, r: f32) -> f32 {
    let d2 = ((u - cx).powi(2) + (v - cy).powi(2)) / (r * r);
    (-d2 * 2.0).exp()
}

fn aurora(u: f32, v: f32, h: f32) -> C {
    let base = C::lch(0.16, 0.035, h + 40.0);
    let mut c = base.mix(C::lch(0.24, 0.05, h + 70.0), v);
    // curtains: sinuous vertical ribbons
    let wave = (u * 5.0 + (v * 3.0).sin() * 0.8).sin();
    let ribbon = smooth(0.2, 1.0, wave) * (1.0 - smooth(0.15, 0.85, v)) * smooth(-0.05, 0.25, v);
    c = c.mix(C::lch(0.74, 0.15, h), ribbon * 0.85);
    c = c.mix(C::lch(0.66, 0.15, h + 55.0), blob(u, v, 0.78, 0.28, 0.3) * 0.6);
    c = c.mix(C::lch(0.58, 0.14, h - 45.0), blob(u, v, 0.18, 0.62, 0.33) * 0.55);
    // a low horizon of hills
    let hill = 0.82 + (u * 7.0).sin() * 0.025 + (u * 2.3).cos() * 0.03;
    if v > hill {
        c = C::lch(0.12, 0.02, h + 40.0);
    }
    c
}

fn rings(u: f32, v: f32, h: f32) -> C {
    let (cx, cy) = (0.38, 0.62);
    let d = ((u - cx).powi(2) + (v - cy).powi(2)).sqrt();
    let k = (d * 9.0).floor();
    let t = (k / 9.0).min(1.0);
    let ring = C::lch(0.82 - t * 0.55, 0.15 - t * 0.06, h + k * 9.0);
    let bg = C::lch(0.2, 0.05, h + 80.0);
    let edge = smooth(0.0, 0.012, (d * 9.0).fract() / 9.0);
    let c = ring.mix(bg, smooth(0.62, 0.9, d));
    c.mix(c.mix(bg, 0.35), 1.0 - edge)
}

fn dunes(u: f32, v: f32, h: f32) -> C {
    let sky = C::lch(0.9, 0.05, h + 60.0).mix(C::lch(0.75, 0.1, h + 20.0), v / 0.5);
    let mut c = sky;
    // small sun
    let d = ((u - 0.7).powi(2) + (v - 0.24).powi(2)).sqrt();
    c = c.mix(C::lch(0.95, 0.06, h + 80.0), 1.0 - smooth(0.085, 0.095, d));
    for i in 0..5 {
        let fi = i as f32;
        let base = 0.42 + fi * 0.12;
        let y = base + ((u * (3.0 + fi)) + fi * 1.7).sin() * 0.035 + ((u * 1.3) + fi).cos() * 0.03;
        if v > y {
            c = C::lch(0.72 - fi * 0.12, 0.1 + fi * 0.012, h - fi * 8.0);
            // soft shading toward the crest
            c = c.mix(C::lch(0.8 - fi * 0.1, 0.08, h + 30.0), (1.0 - smooth(0.0, 0.05, v - y)) * 0.5);
        }
    }
    c
}

fn orb(u: f32, v: f32, h: f32) -> C {
    let bg = C::lch(0.2, 0.04, h + 200.0).mix(C::lch(0.3, 0.06, h + 170.0), u * 0.6 + v * 0.4);
    let (cx, cy, r) = (0.5, 0.5, 0.32);
    let d = ((u - cx).powi(2) + (v - cy).powi(2)).sqrt();
    // light from the upper left
    let light = 1.0 - (((u - 0.38).powi(2) + (v - 0.36).powi(2)).sqrt() / (r * 1.8)).clamp(0.0, 1.0);
    let sphere = C::lch(0.42, 0.13, h).mix(C::lch(0.86, 0.12, h + 25.0), light);
    let shadow = blob(u, v, 0.56, 0.86, 0.22) * 0.5;
    let c = bg.mix(C::lch(0.1, 0.02, h), shadow);
    let c = c.mix(C::lch(0.6, 0.12, h + 15.0), (1.0 - smooth(r, r + 0.18, d)) * 0.25);
    sphere.mix(c, smooth(r - 0.005, r + 0.005, d))
}

/// Mean OKLab lightness, used by tests to make sure covers aren't flat.
#[allow(dead_code)]
pub fn variance(img: &RgbImage) -> f32 {
    let ls: Vec<f32> =
        img.pixels().map(|p| Oklab::from_rgb(crate::theme::Rgb(p.0[0], p.0[1], p.0[2])).l).collect();
    let mean = ls.iter().sum::<f32>() / ls.len() as f32;
    ls.iter().map(|l| (l - mean).powi(2)).sum::<f32>() / ls.len() as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn covers_have_contrast() {
        for i in 1..=10 {
            let img = render(&format!("a{i}"), 48);
            assert!(variance(&img) > 0.003, "a{i} too flat");
        }
    }
}

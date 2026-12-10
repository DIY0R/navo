//! Run with `cargo run -p navo-tui --example glyphs_preview -- /tmp/glyphs.svg`.

use navo_core::ProviderKind;
use navo_tui::glyphs::{Glyph, Size, Sprite, brand, glyph, sextant, wordmark};
use navo_tui::theme::Rgb;
use std::fmt::{self, Write};
use std::{env, fs};

const CELL_W: u32 = 10;
const CELL_H: u32 = 20;
const LEFT: u32 = 36;
const RIGHT: u32 = 964;
const CYAN: Rgb = Rgb(0x00, 0xE5, 0xFF);
const MAGENTA: Rgb = Rgb(0xFF, 0x2B, 0xD6);

fn rect(svg: &mut String, x: u32, y: u32, width: u32, height: u32, Rgb(r, g, b): Rgb) -> fmt::Result {
    writeln!(
        svg,
        r##"<rect x="{x}" y="{y}" width="{width}" height="{height}" fill="#{r:02X}{g:02X}{b:02X}"/>"##
    )
}

fn label(svg: &mut String, x: u32, y: u32, class: &str, text: &str) -> fmt::Result {
    let text = text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    writeln!(svg, r#"<text x="{x}" y="{y}" class="{class}">{text}</text>"#)
}

fn draw(svg: &mut String, sprite: &Sprite, x: u32, y: u32, ink: Rgb) -> fmt::Result {
    for row in 0..sprite.h() {
        for col in 0..sprite.w() {
            let Some(cell) = sprite.cell(col, row) else { continue };
            let x = x + u32::from(col) * CELL_W;
            let y = y + u32::from(row) * CELL_H;
            let fg = cell.fg.unwrap_or(ink);
            if let Some(bg) = cell.bg {
                rect(svg, x, y, CELL_W, CELL_H, bg)?;
            }

            let symbol = cell.symbol.chars().next().expect("a sprite cell has a symbol");
            match symbol {
                '▀' => rect(svg, x, y, CELL_W, CELL_H / 2, fg)?,
                '▄' => rect(svg, x, y + CELL_H / 2, CELL_W, CELL_H / 2, fg)?,
                '█' => rect(svg, x, y, CELL_W, CELL_H, fg)?,
                _ => {
                    if let Some(mask) = (1..63).find(|&mask| sextant(mask) == Some(symbol)) {
                        for bit in (0..6).filter(|&bit| mask & (1 << bit) != 0) {
                            let top = (bit / 2 * CELL_H + 1) / 3;
                            let bottom = ((bit / 2 + 1) * CELL_H + 1) / 3;
                            rect(svg, x + bit % 2 * CELL_W / 2, y + top, CELL_W / 2, bottom - top, fg)?;
                        }
                    } else {
                        let Rgb(r, g, b) = fg;
                        let x = x + CELL_W / 2;
                        let y = y + 15;
                        writeln!(
                            svg,
                            r##"<text class="symbol" x="{x}" y="{y}" fill="#{r:02X}{g:02X}{b:02X}">{symbol}</text>"##
                        )?;
                    }
                }
            }
        }
    }
    Ok(())
}

fn section(svg: &mut String, y: u32, name: &str) -> fmt::Result {
    rect(svg, LEFT, y, RIGHT - LEFT, 1, Rgb(0x29, 0x29, 0x3B))?;
    label(svg, LEFT, y + 26, "heading", name)
}

fn inline(svg: &mut String, sprite: &Sprite, x: u32, y: u32, ink: Rgb, name: &str) -> fmt::Result {
    draw(svg, sprite, x, y, ink)?;
    label(svg, x + (u32::from(sprite.w()) + 1) * CELL_W, y + 15, "caption", name)
}

fn main() -> anyhow::Result<()> {
    use Glyph::*;

    let path = env::args_os().nth(1).ok_or_else(|| anyhow::anyhow!("provide an output SVG path"))?;
    let mut svg = String::from(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="1000" height="674" viewBox="0 0 1000 674">
<style>
rect { shape-rendering: crispEdges; }
text { font: 15px "Cascadia Mono", Consolas, "DejaVu Sans Mono", monospace; }
.heading { fill: #B4B4CB; font-size: 12px; letter-spacing: 2px; }
.caption { fill: #E0E0EC; }
.measure { fill: #A4A4BB; font-size: 13px; text-anchor: end; }
.symbol { text-anchor: middle; }
</style>
<rect width="1000" height="674" fill="#07070D"/>
"##,
    );
    draw(&mut svg, wordmark(), LEFT, 28, CYAN)?;
    label(&mut svg, RIGHT, 53, "measure", "10 × 20 px per cell")?;

    section(&mut svg, 90, "TRANSPORT")?;
    for (index, (icon, name)) in [
        (Prev, "Назад"),
        (Play, "Пуск"),
        (Pause, "Пауза"),
        (Next, "Дальше"),
        (Shuffle, "Случайно"),
        (Repeat, "Повтор"),
        (RepeatOne, "Повтор 1"),
    ]
    .into_iter()
    .enumerate()
    {
        let x = LEFT + index as u32 * 134;
        draw(&mut svg, glyph(icon, Size::Large), x, 134, CYAN)?;
        inline(&mut svg, glyph(icon, Size::Small), x, 186, CYAN, name)?;
    }

    section(&mut svg, 226, "LIBRARY AND TRACKS")?;
    for (index, (icon, name)) in [
        (Heart, "Нравится"),
        (HeartOutline, "В избранное"),
        (Search, "Поиск"),
        (Volume, "Звук"),
        (VolumeMute, "Без звука"),
        (Wave, "Моя волна"),
        (Playlist, "Плейлист"),
        (Queue, "Очередь"),
        (Lyrics, "Текст песни"),
        (Explicit, "18+"),
        (Lossless, "Без потерь"),
    ]
    .into_iter()
    .enumerate()
    {
        let x = LEFT + (index % 6) as u32 * 156;
        let y = 270 + (index / 6) as u32 * 102;
        draw(&mut svg, glyph(icon, Size::Large), x, y, MAGENTA)?;
        inline(&mut svg, glyph(icon, Size::Small), x, y + 54, MAGENTA, name)?;
    }

    section(&mut svg, 478, "SERVICES")?;
    for (index, provider) in
        [ProviderKind::Yandex, ProviderKind::Spotify, ProviderKind::Demo].into_iter().enumerate()
    {
        let x = LEFT + index as u32 * 312;
        draw(&mut svg, brand(provider, Size::Large), x, 526, CYAN)?;
        inline(&mut svg, brand(provider, Size::Small), x, 624, CYAN, provider.name())?;
    }

    svg.push_str("</svg>\n");
    fs::write(path, svg)?;
    Ok(())
}

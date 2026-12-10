//! QR codes drawn with half blocks: dark modules on a light quiet zone so
//! every phone camera reads them.

use crate::theme::Rgb;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

pub struct Qr {
    pub modules: Vec<bool>,
    pub width: usize,
}

const QUIET: usize = 2;

impl Qr {
    pub fn new(data: &str) -> Option<Self> {
        let code = qrcode::QrCode::with_error_correction_level(data.as_bytes(), qrcode::EcLevel::L).ok()?;
        let width = code.width();
        let modules = code.to_colors().into_iter().map(|c| c == qrcode::Color::Dark).collect();
        Some(Self { modules, width })
    }
    /// Size in cells (columns, rows) including the quiet zone.
    pub fn size(&self) -> (u16, u16) {
        let n = self.width + QUIET * 2;
        (n as u16, n.div_ceil(2) as u16)
    }
    fn dark(&self, x: usize, y: usize) -> bool {
        if x < QUIET || y < QUIET || x >= self.width + QUIET || y >= self.width + QUIET {
            return false;
        }
        self.modules[(y - QUIET) * self.width + (x - QUIET)]
    }
    pub fn draw(&self, buf: &mut Buffer, area: Rect, dark: Rgb, light: Rgb) {
        let (w, h) = self.size();
        let n = self.width + QUIET * 2;
        for row in 0..h.min(area.height) {
            for col in 0..w.min(area.width) {
                let (x, y) = (col as usize, row as usize * 2);
                let top = self.dark(x, y);
                let bot = if y + 1 < n { Some(self.dark(x, y + 1)) } else { None };
                let pick = |d: bool| if d { dark } else { light };
                if let Some(c) = buf.cell_mut((area.x + col, area.y + row)) {
                    match bot {
                        Some(b) => {
                            c.set_char('▀').set_fg(pick(top).color()).set_bg(pick(b).color());
                        }
                        None => {
                            c.set_char('▀').set_fg(pick(top).color());
                        }
                    }
                }
            }
        }
    }
}

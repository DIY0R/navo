//! What the terminal can do: which program it is, whether it has 24-bit
//! colour and which image protocol it is likely to speak.
//!
//! Everything is decided from environment variables (plus the macOS version
//! for Terminal.app), so it is cheap and testable; the image protocol is only a
//! *hint* — the real answer comes from ratatui-image's capability query at
//! start-up, the hint decides whether that query is worth sending at all.

use crate::theme::{self, Rgb};
use navo_core::tr;
use ratatui::buffer::Buffer;
use ratatui::style::Color;

/// The terminal emulator navo is running in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TermProgram {
    WindowsTerminal,
    /// Terminal.app. 256 colours before macOS 26, no images.
    AppleTerminal,
    ITerm2,
    WezTerm,
    Kitty,
    Ghostty,
    Alacritty,
    Vscode,
    Tmux,
    Other,
}

impl TermProgram {
    pub fn name(self) -> &'static str {
        match self {
            Self::WindowsTerminal => "Windows Terminal",
            Self::AppleTerminal => "Terminal.app",
            Self::ITerm2 => "iTerm2",
            Self::WezTerm => "WezTerm",
            Self::Kitty => "kitty",
            Self::Ghostty => "Ghostty",
            Self::Alacritty => "Alacritty",
            Self::Vscode => "VS Code",
            Self::Tmux => "tmux",
            Self::Other => tr!("терминал", "terminal", "terminal"),
        }
    }
}

/// Which image protocol the terminal is expected to support.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageHint {
    Sixel,
    Kitty,
    Iterm2,
    /// Known to have none (Terminal.app, Alacritty): draw blocks, skip the query.
    None,
    /// No idea: ask the terminal.
    Unknown,
}

/// Terminal capabilities.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TermCaps {
    pub program: TermProgram,
    /// 24-bit colour. When false every RGB colour is mapped to xterm-256.
    pub truecolor: bool,
    pub images: ImageHint,
}

impl Default for TermCaps {
    /// What snapshots and tests assume: a modern terminal with truecolor.
    fn default() -> Self {
        Self { program: TermProgram::Other, truecolor: true, images: ImageHint::Unknown }
    }
}

impl TermCaps {
    /// Decide from environment variables. `macos_major` is the macOS version
    /// (26 for Tahoe), used only for Terminal.app; `None` elsewhere.
    pub fn from_env(get: impl Fn(&str) -> Option<String>, macos_major: Option<u32>) -> Self {
        let has = |k: &str| get(k).is_some_and(|v| !v.is_empty());
        let term = get("TERM").unwrap_or_default();
        let term_program = get("TERM_PROGRAM").unwrap_or_default();
        let program = if has("WT_SESSION") {
            TermProgram::WindowsTerminal
        } else if term_program == "Apple_Terminal" {
            TermProgram::AppleTerminal
        } else if term_program.contains("iTerm") || get("LC_TERMINAL").is_some_and(|v| v.contains("iTerm")) {
            TermProgram::ITerm2
        } else if term_program.contains("WezTerm") || has("WEZTERM_EXECUTABLE") {
            TermProgram::WezTerm
        } else if term_program.eq_ignore_ascii_case("ghostty") || term == "xterm-ghostty" {
            TermProgram::Ghostty
        } else if has("KITTY_WINDOW_ID") || term.starts_with("xterm-kitty") {
            TermProgram::Kitty
        } else if term_program == "tmux" || term.starts_with("tmux") || term.starts_with("screen") {
            TermProgram::Tmux
        } else if term_program.contains("vscode") {
            TermProgram::Vscode
        } else if term == "alacritty" || has("ALACRITTY_WINDOW_ID") {
            TermProgram::Alacritty
        } else {
            TermProgram::Other
        };

        let colorterm = get("COLORTERM").unwrap_or_default().to_ascii_lowercase();
        let truecolor = match get("NAVO_COLORS").map(|v| v.trim().to_ascii_lowercase()).as_deref() {
            Some("256") => false,
            Some("truecolor" | "24bit" | "rgb") => true,
            _ if colorterm == "truecolor" || colorterm == "24bit" => true,
            // Terminal.app learnt 24-bit colour in macOS 26 (Tahoe).
            _ if program == TermProgram::AppleTerminal => macos_major.is_some_and(|v| v >= 26),
            _ => true,
        };

        let images = match program {
            TermProgram::WindowsTerminal => ImageHint::Sixel,
            TermProgram::Kitty | TermProgram::Ghostty => ImageHint::Kitty,
            TermProgram::ITerm2 | TermProgram::WezTerm => ImageHint::Iterm2,
            TermProgram::AppleTerminal | TermProgram::Alacritty | TermProgram::Vscode => ImageHint::None,
            TermProgram::Tmux | TermProgram::Other => ImageHint::Unknown,
        };
        Self { program, truecolor, images }
    }

    /// Detect the real terminal from the process environment.
    pub fn detect() -> Self {
        let get = |k: &str| std::env::var(k).ok();
        let needs_version = get("TERM_PROGRAM").as_deref() == Some("Apple_Terminal");
        let macos_major = if needs_version { macos_major() } else { None };
        Self::from_env(get, macos_major)
    }

    /// Colours have to be reduced to the xterm-256 palette.
    pub fn quantize(&self) -> bool {
        !self.truecolor
    }
}

/// Major version of macOS (`sw_vers -productVersion`), `None` elsewhere.
pub fn macos_major() -> Option<u32> {
    if !cfg!(target_os = "macos") {
        return None;
    }
    let out = std::process::Command::new("sw_vers")
        .arg("-productVersion")
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    let s = String::from_utf8_lossy(&out.stdout);
    s.trim().split('.').next()?.parse().ok()
}

/// The character kitty reserves for image placeholders.
const KITTY_PLACEHOLDER: char = '\u{10EEEE}';

/// Replace every RGB colour in the buffer by its nearest xterm-256 index.
/// Called once per frame, after drawing, on terminals without truecolor, so
/// the rest of the UI never has to know.
pub fn quantize_buffer(buf: &mut Buffer) {
    for cell in buf.content.iter_mut() {
        // kitty image placeholders carry the image id in the foreground colour
        if cell.symbol().contains(KITTY_PLACEHOLDER) {
            continue;
        }
        if let Color::Rgb(r, g, b) = cell.fg {
            cell.fg = Color::Indexed(theme::xterm256(Rgb(r, g, b)));
        }
        if let Color::Rgb(r, g, b) = cell.bg {
            cell.bg = Color::Indexed(theme::xterm256(Rgb(r, g, b)));
        }
        if let Color::Rgb(r, g, b) = cell.underline_color {
            cell.underline_color = Color::Indexed(theme::xterm256(Rgb(r, g, b)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn caps(vars: &[(&str, &str)], macos: Option<u32>) -> TermCaps {
        let m: HashMap<String, String> = vars.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        TermCaps::from_env(|k| m.get(k).cloned(), macos)
    }

    #[test]
    fn apple_terminal_before_tahoe_is_256_colours_without_images() {
        let c = caps(&[("TERM_PROGRAM", "Apple_Terminal"), ("TERM", "xterm-256color")], Some(15));
        assert_eq!(c.program, TermProgram::AppleTerminal);
        assert!(!c.truecolor);
        assert!(c.quantize());
        assert_eq!(c.images, ImageHint::None);
    }

    #[test]
    fn apple_terminal_on_tahoe_has_truecolor() {
        let c = caps(&[("TERM_PROGRAM", "Apple_Terminal")], Some(26));
        assert!(c.truecolor);
        // and COLORTERM wins whatever the version says
        let c = caps(&[("TERM_PROGRAM", "Apple_Terminal"), ("COLORTERM", "truecolor")], Some(14));
        assert!(c.truecolor);
    }

    #[test]
    fn mac_terminals_map_to_their_protocols() {
        assert_eq!(caps(&[("TERM_PROGRAM", "iTerm.app")], None).images, ImageHint::Iterm2);
        assert_eq!(caps(&[("TERM_PROGRAM", "WezTerm")], None).images, ImageHint::Iterm2);
        assert_eq!(
            caps(&[("TERM_PROGRAM", "ghostty"), ("TERM", "xterm-ghostty")], None).images,
            ImageHint::Kitty
        );
        let k = caps(&[("TERM", "xterm-kitty"), ("KITTY_WINDOW_ID", "1")], None);
        assert_eq!(k.program, TermProgram::Kitty);
        assert_eq!(k.images, ImageHint::Kitty);
        assert_eq!(caps(&[("TERM", "alacritty")], None).images, ImageHint::None);
        assert_eq!(caps(&[("TERM", "xterm-256color")], None).images, ImageHint::Unknown);
        let wt = caps(&[("WT_SESSION", "abc"), ("TERM_PROGRAM", "vscode")], None);
        assert_eq!(wt.program, TermProgram::WindowsTerminal);
        assert_eq!(wt.images, ImageHint::Sixel);
    }

    #[test]
    fn unknown_terminals_keep_truecolor_and_the_override_works() {
        assert!(caps(&[("TERM", "xterm-256color")], None).truecolor);
        assert!(!caps(&[("TERM", "xterm-256color"), ("NAVO_COLORS", "256")], None).truecolor);
        assert!(
            caps(&[("TERM_PROGRAM", "Apple_Terminal"), ("NAVO_COLORS", "truecolor")], Some(13)).truecolor
        );
    }

    #[test]
    fn quantize_touches_only_rgb() {
        let mut buf = Buffer::empty(ratatui::layout::Rect::new(0, 0, 2, 1));
        buf.cell_mut((0, 0)).unwrap().set_fg(Color::Rgb(255, 0, 0)).set_bg(Color::Reset);
        buf.cell_mut((1, 0)).unwrap().set_fg(Color::Indexed(3)).set_bg(Color::Rgb(128, 128, 128));
        quantize_buffer(&mut buf);
        assert_eq!(buf.cell((0, 0)).unwrap().fg, Color::Indexed(196));
        assert_eq!(buf.cell((0, 0)).unwrap().bg, Color::Reset);
        assert_eq!(buf.cell((1, 0)).unwrap().fg, Color::Indexed(3));
        assert_eq!(buf.cell((1, 0)).unwrap().bg, Color::Indexed(244));
    }
}

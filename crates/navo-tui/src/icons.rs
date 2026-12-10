//! Icon sets: Unicode (default), Nerd Font, ASCII. Never emoji.

use navo_core::config::IconSet;

#[derive(Debug, Clone, Copy)]
pub struct Icons {
    pub prev: &'static str,
    pub play: &'static str,
    pub pause: &'static str,
    pub next: &'static str,
    pub shuffle: &'static str,
    pub repeat: &'static str,
    pub repeat_one: &'static str,
    pub heart: &'static str,
    pub search: &'static str,
    pub dot: &'static str,
    pub playing: &'static str,
}

impl Icons {
    pub fn for_set(set: IconSet) -> Self {
        match set {
            IconSet::Unicode => Self {
                prev: "⏮",
                play: "▶",
                pause: "⏸",
                next: "⏭",
                shuffle: "⇄",
                repeat: "↻",
                repeat_one: "↻¹",
                heart: "♥",
                search: "⌕",
                dot: "●",
                playing: "▶",
            },
            IconSet::Nerd => Self {
                prev: "\u{f04ae}",
                play: "\u{f040a}",
                pause: "\u{f03e4}",
                next: "\u{f04ad}",
                shuffle: "\u{f049d}",
                repeat: "\u{f0456}",
                repeat_one: "\u{f0458}",
                heart: "\u{f02d1}",
                search: "\u{f0349}",
                dot: "●",
                playing: "\u{f040a}",
            },
            IconSet::Ascii => Self {
                prev: "|<",
                play: ">",
                pause: "||",
                next: ">|",
                shuffle: "~",
                repeat: "@",
                repeat_one: "@1",
                heart: "*",
                search: "/",
                dot: "*",
                playing: ">",
            },
        }
    }
}

# Interface languages

navo speaks Russian, English and Uzbek (since 0.4.0).

## How it works

- `language` in `config.toml`: `ru`, `en` or `uz`. The settings screen (`o`)
  has it as the first row, under a header written in all three languages
  (`язык · language · til`), so it can be found in any of them.
- A first start without `config.toml` takes the system language
  (`Language::system` in `navo-core/src/i18n.rs`). Windows: the display
  language, or the region format when the display language is English, since
  English Windows with a Russian or Uzbek region is common. Elsewhere:
  `LANGUAGE`, `LC_ALL`, `LC_MESSAGES`, `LANG`. Uzbek → `uz`; Russian,
  Belarusian, Kazakh, Kyrgyz, Tajik → `ru`; anything else → `en`. A file
  without the key keeps Russian, as before 0.4.
- The language is one process-wide value (`navo_core::i18n::set` / `get`).
  `navo` sets it before parsing the command line, so `--help`, `doctor` and
  `update` follow it too; the TUI sets it again from its config and on every
  change in the settings. The next frame is drawn in the new language.
- Texts sit next to their use, all three at once:
  `tr!("пауза", "pause", "pauza")` for a `&'static str` (any three
  expressions of one type, in fact), and
  `trf!("Тема: {name}", "Theme: {name}", "Mavzu: {name}")` for `format!`.
  Error messages are built when the error happens, so they come out in the
  language of that moment.
- What stays as it is: music data from the services (titles, playlist names),
  the demo catalogue's tracks and lyrics, the hidden `play-test` command.
  Yandex gets `Accept-Language` from the config at start-up, so its own
  texts change language after a restart.

## Writing texts

- Russian first, then English, then Uzbek.
- Uzbek in the project's Latin spelling: ö ğ ş ç and ʼ (`Özbekça`,
  `işga tuşiş`, `nomaʼlum`), as on the site. Words used so far: sozlamalar,
  mavzu, muqova, urğu, zichlik, navbat, matn, qidiruv, sevimlilar,
  tölqinim (my wave), kiriş / çiqiş, yoniq / öçiq.
- Keep the length close to the Russian one. Places with a fixed width: the
  settings labels (22 columns), the help card descriptions (23), the
  sidebar items (about 12). `tests/lang.rs` renders every scene in every
  language and checks the main texts; it is the only test that switches the
  language, in its own process, because the language is global.
- To look at a scene in another language:
  `navo screenshot --scene settings --lang uz --out s.svg`.

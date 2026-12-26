<p align="center"><a href="README.md">English</a> · <a href="README.ru.md">Русский</a> · Özbekça</p>

<p align="center">
  <img src="assets/logo.svg" width="88" height="88" alt="navo">
</p>

<h1 align="center">navo</h1>

<p align="center">Yandex Music va Spotify terminalda — Windows, macOS va Linuxda. Muqovalar va jonli spektr bilan qoronği neon interfeys.</p>

<p align="center">
  <a href="https://github.com/DIY0R/navo/releases/latest"><img alt="Reliz" src="https://img.shields.io/github/v/release/DIY0R/navo?style=flat-square&label=reliz&labelColor=0b0d12&color=2ef0ff"></a>
  <a href="https://github.com/DIY0R/navo/releases"><img alt="Yuklab olişlar" src="https://img.shields.io/github/downloads/DIY0R/navo/total?style=flat-square&label=yuklab%20oli%C5%9Flar&labelColor=0b0d12&color=5c6272"></a>
  <a href="LICENSE"><img alt="MIT litsenziyasi" src="https://img.shields.io/github/license/DIY0R/navo?style=flat-square&label=litsenziya&labelColor=0b0d12&color=5c6272"></a>
  <img alt="Windows, macOS va Linux" src="https://img.shields.io/badge/Windows%20%C2%B7%20macOS%20%C2%B7%20Linux-5c6272?style=flat-square&labelColor=0b0d12">
</p>

<p align="center">
  <a href="https://diy0r.github.io/navo/uz/">Sayt va qöllanma</a> ·
  <a href="https://github.com/DIY0R/navo/releases/latest">Yuklab oliş</a>
</p>

<p align="center">
  <img src="docs/screenshots/demo.gif" alt="navo işlayotgan payti: işga tuşiş ekrani, muqovali treklar röyxati, sinxron matn, töliq ekranli pleyer" width="960">
</p>

<p align="center"><sub>Demo rejim: treklar, ijroçilar va muqovalar töqima.</sub></p>

<table align="center">
  <tr>
    <td><img src="docs/screenshots/boot.svg" alt="Işga tuşiş ekrani: navo logotipi, versiya, audio qurilma va akkauntlar" width="300"></td>
    <td><img src="docs/screenshots/now-playing.svg" alt="Hozir ijro etilmoqda: muqova, sinxron qöşiq matni va spektr" width="300"></td>
    <td><img src="docs/screenshots/login.svg" alt="Yandex Musicga kiriş: QR-kod va ya.ru/device uçun kod" width="300"></td>
  </tr>
  <tr>
    <td align="center"><sub>Işga tuşiş</sub></td>
    <td align="center"><sub>Hozir ijro etilmoqda</sub></td>
    <td align="center"><sub>QR-kod orqali kiriş</sub></td>
  </tr>
</table>

## Imkoniyatlar

- **Neon köriniş** — havorang va puşti ranglardagi qoronği HUD: burçakli ingiçka ramkalar, `// bölim` yozuvlari, tugma körsatmalari, Unicode bloklaridan çizilgan piksel ikonkalar va Yandex hamda Spotify belgilari. Emoji va bayroqli nomlar endi maketni buzmaydi. Sakkizta rang mavzusi, uçtasi oçiq («Бумага», «День», «Пастель»), töğridan-töğri dasturda <kbd>o</kbd> tugmasi bilan almaştiriladi; 0.1 dagi osoyişta köriniş ulardan biri: `theme = "calm"`.
- **Harakat** — haqiqiy audio qurilmangiz va akkauntlaringiz bilan qisqa işga tuşiş ekrani, trek almaşganda nomi «şifrdan oçiladi», ijro etilayotgan qatorda jonli mini ekvalayzer, musiqa bilan birga puls uradigan progress çiziği, tuşuvçi çöqqilar bilan spektr. `animations = false` — hammasi harakatsiz.
- **Yandex Music** — telefondan kod yoki QR orqali kiriş, «Моя волна» (Mening tölqinim), FLAC formatida lossless, sinxron qöşiq matni.
- **Spotify** — rasmiy Spotify Soloist dvijogi (tovuş navoning özidan çiqadi) yoki Spotify ilovasini masofadan boşqariş rejimi.
- **Muqovalar** — Windows Terminalda pleyer va töliq ekranda Sixel, boşqa terminallarda rangli bloklar, treklar röyxatining har bir qatorida esa kiçik muqova. Qatorlar odatda ikki satrli, <kbd>d</kbd> bilan bir satrli. Urğu rangi muqovadan olinadi.
- **Spektr** pleyer ostida va sinxron qöşiq matni bilan töliq ekranli «Hozir ijro etilmoqda» rejimi.
- **Windowsning bir qismi** — media tugmalar, trek nomi va muqovasi bilan ovoz paneli, bildirişlar, Discordda status.
- **Bitta kiçik fayl**, Rustda yozilgan: heç narsa harakatlanmayotganda protsessorning 0,5 % atrofida (0.1 da 5 % atrofida edi). Tokenlar Windows Credential Managerda saqlanadi.

Interfeys rus, ingliz va özbek tillarida: til sozlamalarda (`o`) tanlanadi.

## Örnatiş

navo Windows 10 va 11 da, macOS 11 va undan yangisida (Apple Silicon va Intel) hamda Linuxda işlaydi. Barça fayllar [reliz sahifasida](https://github.com/DIY0R/navo/releases/latest), u yerdagi `SHA256SUMS.txt` esa har bir faylning xeşini saqlaydi.

### Windows

Windows 10 yoki 11 (x64) va [Windows Terminal](https://aka.ms/terminal) 1.22 yoki yangiroği kerak — unda muqovalar haqiqiy rasm sifatida çiziladi.

**Örnatuvçi.** [Sönggi relizdan](https://github.com/DIY0R/navo/releases/latest) `navo-setup-0.3.1-x64.exe` ni yuklab oling. navo faqat sizning foydalanuvçingiz uçun, `%LOCALAPPDATA%\Programs\navo` papkasiga örnatiladi — administrator huquqlari kerak emas. Örnatuvçi «Pusk» menyusiga yorliq qöşadi va uçta bandni taklif qiladi: PATHga `navo`, Windows Terminalga «navo» profili va iş stolida yorliq (odatda öçiq).

**Bitta buyruq bilan** PowerShellda:

```powershell
irm https://raw.githubusercontent.com/DIY0R/navo/main/install.ps1 | iex
```

Buyruq sönggi relizdan ZIPni yuklab oladi, uni `SHA256SUMS.txt` bilan soliştiradi va xuddi şu papkaga örnatadi: «Pusk» menyusida yorliq, PATHda `navo` va Windows Terminal profili bilan.

**ZIP.** `navo-0.3.1-x86_64-pc-windows-msvc.zip` — arxivdan çiqaring va `navo.exe` ni Windows Terminaldan işga tuşiring. Fayllarni relizdagi `SHA256SUMS.txt` orqali tekşiriş mumkin: `Get-FileHash <fayl> -Algorithm SHA256`.

### macOS

macOS 11 yoki yangiroği, Apple Silicon yoki Intel. **Bitta buyruq bilan** terminalda:

```sh
curl -fsSL https://raw.githubusercontent.com/DIY0R/navo/main/install.sh | sh
```

Buyruq sönggi relizni topadi, Macingiz uçun arxivni yuklab oladi, uni `SHA256SUMS.txt` bilan soliştiradi, `navo` ni `~/.local/bin` papkasiga qöyadi va karantin belgisini olib taşlaydi. Bu papka PATHda bölmasa, qöşiş kerak bölgan qatorni körsatadi. `NAVO_INSTALL_DIR=<papka>` boşqa joyga örnatadi.

**Arxiv.** Macingizga mos faylni tanlang: Apple Silicon (M1 va yangiroq) uçun `navo-0.3.1-aarch64-apple-darwin.tar.gz`, Intel uçun `navo-0.3.1-x86_64-apple-darwin.tar.gz`. Uni `shasum -a 256 <fayl>` buyruği bilan `SHA256SUMS.txt` ga soliştiring, arxivdan çiqaring va `navo` ni `~/.local/bin` ga köçiring:

```sh
tar -xzf navo-0.3.1-aarch64-apple-darwin.tar.gz
mkdir -p ~/.local/bin && mv navo-0.3.1-aarch64-apple-darwin/navo ~/.local/bin/
xattr -d com.apple.quarantine ~/.local/bin/navo
```

Oxirgi qator muhim: brauzerda yuklab olingan fayl karantinga tuşadi va Gatekeeper uni işga tuşirişga ruxsat bermaydi, çunki navo faqat ad hoc imzolangan. Örnatiş buyruği buni özi qiladi.

`~/.local/bin` PATHda bölmasa, şu qatorni `~/.zprofile` (zsh, odatiy qobiq) yoki `~/.bash_profile` ga qöşing va terminalning yangi oynasini oçing:

```sh
export PATH="$HOME/.local/bin:$PATH"
```

Terminallar: iTerm2, WezTerm, kitty va Ghostty muqovalarni rasm sifatida körsatadi. Terminal.app va Alacritty muqovalarni bloklar bilan çizadi. macOS 26 gaça Terminal.appda faqat 256 rang bor, navo mavzuni ularga ötkazadi.

`navo update` macOSda ham navo ni öz joyida yangilaydi.

### Linux

`navo-0.3.1-x86_64-unknown-linux-gnu.tar.gz` (x64, ALSA). Öşa örnatiş buyruği Linuxda ham işlaydi: u `navo` ni `~/.local/bin` ga qöyadi va yiğindini `sha256sum` bilan tekşiradi.

**Manba koddan** — Rust 1.85 yoki yangiroği kerak:

```powershell
git clone https://github.com/DIY0R/navo
cd navo
cargo build --release -p navo   # tayyor fayl: target\release\navo.exe
```

Linuxda yiğiş uçun `pkg-config`, `libasound2-dev` va `libssl-dev` kerak. macOSda — Xcode buyruq qatori vositalari (`xcode-select --install`); tayyor fayl — `target/release/navo`.

Interfeysni akkauntsiz sinab köriş: `navo --demo`.

## Birinçi işga tuşiriş

navoni oçing, <kbd>P</kbd> bilan servisni tanlang, <kbd>L</kbd> bilan kiring.

### Yandex Music

1. Yandexni tanlang va <kbd>L</kbd> ni bosing. Katta kod va QR kod paydo böladi.
2. QR kodni telefon bilan skanerlang yoki istalgan brauzerda [ya.ru/device](https://ya.ru/device) ni oçing.
3. Yandex akkauntingizga kiring va navo körsatgan kodni kiriting.
4. Tasdiqlang — navo buni bir neça soniyada sezadi va musiqangizni yuklaydi.

Kod 5 daqiqa amal qiladi; yangisi uçun <kbd>L</kbd> ni yana bosing. Kiriş formasida kod örniga OAuth tokenni ham qöyiş mumkin. Töliq treklar va lossless uçun Yandex Plus obunasi kerak; usiz servis faqat parçalarni beradi. FLAC uçun `quality = "lossless"` ni belgilang.

### Spotify

**Spotify Premium** va bir marta taxminan ön daqiqa kerak.

<details>
<summary>Nega öz Spotify dasturçi ilovangiz kerak</summary>

2026-yildan boşlab Spotify uçinçi tomon dasturlariga Web APIdan faqat işlab çiqiş rejimida (Development Mode) foydalaniş imkonini beradi: ilova egasida Premium bölişi kerak, bitta Client IDdan köpi bilan beş foydalanuvçi foydalana oladi. Şuning uçun navo hammaga bitta umumiy kalit bera olmaydi — har bir foydalanuvçi öz ilovasini yaratadi. Norasmiy librespot kutubxonasi yangi akkauntlar uçun endi işlamaydi, rasmiy Spotify Soloist dvijogi esa şaxsiy kalit talab qiladi va uni navo bilan birga tarqatiş mumkin emas.

</details>

1. **Ilova.** [developer.spotify.com/dashboard](https://developer.spotify.com/dashboard) → Create app. Nomi istalgan. Redirect URI aynan `http://127.0.0.1:43821/callback` (`localhost` emas, `127.0.0.1`). API: Web API. Saqlang va Settings bölimidan **Client ID** ni nusxalang; Client Secret kerak emas.
2. **Soloist kaliti.** Xuddi şu panelda [Spotify Soloist API Key](https://developer.spotify.com/dashboard/soloist) ni oçing va kalit yarating.
3. **Soloist fayli.** [Spotify yuklab oliş sahifasidan](https://developer.spotify.com/documentation/soloist/reference/downloads-and-updates) Windows uçun yiğmani yuklab oling, arxivdan çiqaring va `soloist.exe` ni `%LOCALAPPDATA%\navo\spotify\soloist\` ga qöying (yoki öz yölingizni körsating).
4. **Kiriş.** navoda Spotifyni tanlang, <kbd>L</kbd> ni bosing, Client ID va kalitni kiriting. Brauzer oçiladi — Agree ni bosing.
5. **Boğlaş, bir marta.** Bir tarmoqdagi telefon yoki kompyuterda Spotifyni oçing, qurilmalar belgisini bosing va «navo» ni tanlang.

Soloistsiz navo Spotify ilovasini masofadan boşqara oladi: `[spotify]` bölimida `engine = "connect"`. Unda faqat Client ID kerak, tovuşni esa Spotify ilovasi ijro etadi.

Bunday ilovalar uçun Spotify çeklovlari: qidiruv har bir tur böyiça köpi bilan 10 ta natija qaytaradi, treklar faqat öz pleylistlaringizda körinadi, «Моя волна» yöq, qöşiq matnlari [LRCLIB](https://lrclib.net) dan olinadi.

## Tugmalar

| Tugma | Amal |
|---|---|
| <kbd>Space</kbd> | Ijro / pauza |
| <kbd>n</kbd> / <kbd>p</kbd> | Keyingi / oldingi trek |
| <kbd>←</kbd> <kbd>→</kbd> | 5 soniyaga siljitiş, <kbd>Shift</kbd> bilan 30 soniya |
| <kbd>[</kbd> <kbd>]</kbd> | 30 soniyaga siljitiş |
| <kbd>+</kbd> <kbd>-</kbd> | Ovoz balandligi |
| <kbd>j</kbd> <kbd>k</kbd> yoki <kbd>↓</kbd> <kbd>↑</kbd> | Röyxat böyiça harakat |
| <kbd>g</kbd> / <kbd>G</kbd> | Boşiga / oxiriga, <kbd>Home</kbd> / <kbd>End</kbd> ham |
| <kbd>PgDn</kbd> / <kbd>PgUp</kbd> | Bir sahifa pastga / yuqoriga, <kbd>ctrl+d</kbd> / <kbd>ctrl+u</kbd> ham |
| <kbd>Enter</kbd> | Ijro etiş yoki oçiş |
| <kbd>/</kbd> | Qidiruv |
| <kbd>Tab</kbd> | Yon menyu yoki röyxat |
| <kbd>Esc</kbd> | Orqaga |
| <kbd>1</kbd> … <kbd>5</kbd> | «Моя волна», Sevimlilar, Pleylistlar, Navbat, Matn |
| <kbd>l</kbd> | Yoqtiriş |
| <kbd>s</kbd> / <kbd>r</kbd> | Aralaştiriş / takrorlaş |
| <kbd>f</kbd> | Töliq ekranda «Hozir ijro etilmoqda» |
| <kbd>t</kbd> | Qöşiq matni |
| <kbd>v</kbd> / <kbd>a</kbd> | Spektr turi / muqova rejimi |
| <kbd>d</kbd> | Röyxat zichligi: muqovali ikki satrli yoki bir satrli qatorlar |
| <kbd>o</kbd> | Sozlamalar: mavzu, muqovadan urğu, zichlik, vizualizator, muqovalar, animatsiyalar, şaffof fon, ikonkalar, işga tuşiş ekrani. Darhol saqlanadi |
| <kbd>P</kbd> | Servisni almaştiriş |
| <kbd>L</kbd> | Kiriş yoki çiqiş |
| <kbd>?</kbd> | Barça tugmalar |
| <kbd>q</kbd> yoki <kbd>Ctrl</kbd> <kbd>C</kbd> | Dasturdan çiqiş |

Siçqonça: qatorlar va tablarni (tanlangan qatorni yana bosiş trekni ijro etadi) va pleyer tugmalarini bosiş; progress çiziğini bosiş siljitadi, ovoz çiziğini bosiş ovozni belgilaydi; ğildirak röyxatlarni aylantiradi. Istalgan tugma yoki bosiş işga tuşiş ekranini ötkazib yuboradi. Media tugmalar oyna faol bölmaganda ham işlaydi.

## Buyruqlar

| Buyruq | Nima qiladi |
|---|---|
| `navo` | Pleyerni oçiş |
| `navo --demo` | Töqima musiqa, akkauntlar va tarmoqsiz |
| `navo doctor` | Terminal, ovoz qurilmasi, tarmoq, akkauntlar va Soloistni tekşiriş |
| `navo update` | navo ni oxirgi versiyaga yangilaş (`--check` faqat tekşiradi) |
| `navo logout yandex` / `spotify` | Servis akkauntidan çiqiş va uning tokenlarini öçiriş |
| `navo terminal-profile install` / `remove` | Windows Terminaldagi «navo» profilini qöşiş yoki olib taşlaş (faqat Windows) |
| `navo --version` | Versiyani körsatiş |

| Özgaruvçi | Nima qiladi |
|---|---|
| `NAVO_LOG=debug` | `%LOCALAPPDATA%\navo\navo.log` da batafsil jurnal (`error`, `warn`, `info` odatiy, `debug`, `trace`) |
| `NAVO_HOME=<papka>` | Portativ rejim: hammasi bitta papkada, tokenlar Credential Manager örniga faylda |
| `NAVO_NO_WT=1` | Windows Terminalda qayta oçilmaslik |

Agar navo ikki marta bosib işga tuşirilsa va eski konsol oynasida oçilsa, Windows Terminal esa örnatilgan bölsa, navo özini unda qayta oçadi. cmd, PowerShell yoki Windows Terminaldan işga tuşirilganda navo öşa yerda qoladi.

## Sozlamalar

Fayl: `%APPDATA%\navo\config.toml`. U bölmasligi mumkin — unda standart qiymatlar amal qiladi; faqat özgartirmoqçi bölgan narsangizni yozing. Özgarişlar keyingi işga tuşirişda qöllanadi. 0.1 dagi fayl özgarişsiz öqiladi: yangi parametrlarning standart qiymatlari bor.

<details>
<summary>Barça parametrlar standart qiymatlari bilan</summary>

```toml
language = "ru"            # "ru", "en" yoki "uz"; birinçi işga tuşişda — tizim tili
# default_provider = "yandex"   # "yandex" yoki "spotify"; standart: oxirgisi
quality = "high"           # "low", "high" yoki "lossless"
volume = 0.7               # 0.0 dan 1.0 gaça
update_check = true        # işga tuşganda yangi versiyani tekşiriş (12 soatda bir marta)

[ui]
art = "auto"               # "auto" (Windows Terminalda Sixel, boşqalarida bloklar), "sixel", "blocks", "off"
dynamic_theme = true       # urğu rangi muqovadan
# accent = "#6E83FF"       # öz urğu rangingiz
visualizer = "bars"        # "bars", "mirror", "wave" yoki "off"
show_lyrics = true
transparent = true         # terminal fonini böyamaslik (faqat qoronği mavzular)
icons = "unicode"          # "unicode", "nerd" (Nerd Font kerak) yoki "ascii"
fps = 30
theme = "neon"             # rang mavzusi: "neon", "calm", "phosphor", "amber", "synthwave" (qoronği),
                           # "paper", "day", "pastel" (oçiq, fon doim yaxlit); o tugmasi
density = "comfortable"    # "comfortable" (muqovali ikki satrli qatorlar) yoki "compact"; d tugmasi
animations = true          # false: şifr effekti, ekvalayzer, glitç va pulssiz
boot = true                # işga tuşiş ekrani (faqat qoronği HUD mavzulari; istalgan tugma ötkazib yuboradi)

[integrations]
media_keys = true          # media tugmalar va Windows ovoz paneli
discord = false            # Discordda status
# discord_app_id = "…"     # öz Discord ilovangiz IDsi
notifications = true       # trek almaşganda bildiriş

[spotify]
# client_id = "…"          # ilovangizning Client ID si
engine = "soloist"         # "soloist" yoki "connect"
# soloist_path = 'D:\Tools\soloist.exe'
device_name = "navo"       # Spotify qurilmalar röyxatidagi nom
redirect_port = 43821      # Redirect URI bilan mos kelişi kerak
```

</details>

| Nima | Qayerda |
|---|---|
| Sozlamalar | `%APPDATA%\navo\config.toml` |
| Jurnal | `%LOCALAPPDATA%\navo\navo.log` |
| Spotify Soloist | `%LOCALAPPDATA%\navo\spotify\soloist\` |
| Muqovalar keşi | `%LOCALAPPDATA%\navo\cache\covers\` |
| Tokenlar va Soloist kaliti | Windows Credential Manager, `navo` yozuvlari |

macOSda: sozlamalar — `~/Library/Application Support/navo/config.toml`; jurnal, Soloist va tokenlar (`secrets.json`, 0600 huquqlar) — öşa papkada; muqovalar — `~/Library/Caches/navo/covers/`.

Linuxda: sozlamalar — `~/.config/navo/config.toml`; jurnal, Soloist va tokenlar (`secrets.json`, 0600 huquqlar) — `~/.local/share/navo/`; muqovalar — `~/.cache/navo/covers/`.

`NAVO_HOME` özgaruvçisi hammasini bitta papkaga yiğadi (köçma rejim): sozlamalar töğridan-töğri unda, jurnal, Soloist va tokenlar (Credential Manager örniga `secrets.json`) — `data` içki papkasida, keş — `cache` da.

## Savollar va muammolar

Biror narsa işlamasa, `navo doctor` dan boşlang: u terminal, ovoz qurilmasi, tarmoq, ikkala akkaunt va Soloistni qatorma-qator tekşiradi.

<details>
<summary>Tovuş yöq</summary>

navo Windowsning standart çiqiş qurilmasiga ijro etadi — uni «Sozlamalar» → «Tizim» → «Tovuş» da tekşiring. Yandex faqat 30 soniya ijro etadi — Yandex Plus obunasi yöq. Spotify jim — `soloist.exe`, kalit va boğlaşni tekşiring; masofadan boşqariş rejimida tovuşni Spotify ilovasi ijro etadi va u işlab turişi kerak.

</details>

<details>
<summary>Muqovalar örniga rangli kvadratlar</summary>

Haqiqiy muqovalar (Sixel) uçun Windows Terminal 1.22 yoki yangiroği kerak — uni yangilang. Boşqa terminallarda muqovalar ataylab bloklar bilan çiziladi.

</details>

<details>
<summary>Spotify har olti oyda qayta kirişni söraydi</summary>

Bu Spotify qoidasi: uçinçi tomon dasturlariga kiriş 6 oy amal qiladi va uzaytirilmaydi. <kbd>L</kbd> ni bosing va yana tasdiqlang.

</details>

<details>
<summary>Har uç oyda Soloistni yangilaşni söraydi</summary>

Spotify Soloist yiğmalari 90 kun işlaydi. [Yuklab oliş sahifasidan](https://developer.spotify.com/documentation/soloist/reference/downloads-and-updates) yangisini oling va `soloist.exe` ni almaştiring. Kalit va boğlaş saqlanib qoladi.

</details>

<details>
<summary>Ovoz panelida «Nomaʼlum ilova»</summary>

Windows ilovani «Pusk» menyusidagi yorliq orqali taniydi, uni örnatuvçi yaratadi. ZIPda yorliq yöq — navoni örnatuvçi bilan örnating. Bildirişlarga ham yorliq kerak.

</details>

<details>
<summary>INVALID_CLIENT: Invalid redirect URI</summary>

Spotify ilovasidagi Redirect URI aynan `http://127.0.0.1:43821/callback` bölişi kerak, porti `redirect_port` bilan bir xil.

</details>

Qolgani — [saytda](https://diy0r.github.io/navo/uz/faq.html). Javob topmasangiz — [issue oçing](https://github.com/DIY0R/navo/issues) va `NAVO_LOG=debug` bilan yozilgan `navo.log` ni biriktiring.

## Maxfiylik

navo faqat Yandex Music va Spotify serverlari bilan, Spotify qöşiq matnlari uçun esa LRCLIB bilan boğlanadi. Discorddagi status, agar yoqilgan bölsa, kompyuteringizdagi Discord ilovasiga yuboriladi. Analitika ham, öz serverlari ham yöq. Tokenlar Windows Credential Managerda, macOS va Linuxda esa 0600 huquqli faylda saqlanadi; akkauntdan çiqiş (<kbd>L</kbd>) ularni öçiradi.

## Masʼuliyatdan voz keçiş

navo — norasmiy mijoz. U Yandex LLC va Spotify AB bilan boğliq emas va ular tomonidan maʼqullanmagan; Yandex Music, Yandex Plus va Spotify — öz egalarining tovar belgilari. navo öz obunalaringiz (Yandex Plus, Spotify Premium) bilan şaxsiy foydalaniş uçun möljallangan va musiqa yuklab oliş uçun möljallanmagan.

## Litsenziya

[MIT](LICENSE). Saytdagi Fixel şrifti — MacPaw, SIL OFL 1.1.

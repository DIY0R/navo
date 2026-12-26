<p align="center"><a href="README.md">English</a> · Русский · <a href="README.uz.md">Özbekça</a></p>

<p align="center">
  <img src="assets/logo.svg" width="88" height="88" alt="navo">
</p>

<h1 align="center">navo</h1>

<p align="center">Яндекс Музыка и Spotify в терминале — на Windows, macOS и Linux. Тёмный неоновый интерфейс с обложками и живым спектром.</p>

<p align="center">
  <a href="https://github.com/DIY0R/navo/releases/latest"><img alt="Релиз" src="https://img.shields.io/github/v/release/DIY0R/navo?style=flat-square&label=%D1%80%D0%B5%D0%BB%D0%B8%D0%B7&labelColor=0b0d12&color=2ef0ff"></a>
  <a href="https://github.com/DIY0R/navo/releases"><img alt="Загрузки" src="https://img.shields.io/github/downloads/DIY0R/navo/total?style=flat-square&label=%D0%B7%D0%B0%D0%B3%D1%80%D1%83%D0%B7%D0%BA%D0%B8&labelColor=0b0d12&color=5c6272"></a>
  <a href="LICENSE"><img alt="Лицензия MIT" src="https://img.shields.io/github/license/DIY0R/navo?style=flat-square&label=%D0%BB%D0%B8%D1%86%D0%B5%D0%BD%D0%B7%D0%B8%D1%8F&labelColor=0b0d12&color=5c6272"></a>
  <img alt="Windows, macOS и Linux" src="https://img.shields.io/badge/Windows%20%C2%B7%20macOS%20%C2%B7%20Linux-5c6272?style=flat-square&labelColor=0b0d12">
</p>

<p align="center">
  <a href="https://diy0r.github.io/navo/ru/">Сайт и руководство</a> ·
  <a href="https://github.com/DIY0R/navo/releases/latest">Скачать</a>
</p>

<p align="center">
  <img src="docs/screenshots/demo.gif" alt="navo в работе: экран запуска, список треков с обложками, синхронный текст, полноэкранный плеер" width="960">
</p>

<p align="center"><sub>Демо-режим: треки, исполнители и обложки вымышленные.</sub></p>

<table align="center">
  <tr>
    <td><img src="docs/screenshots/boot.svg" alt="Экран запуска: логотип navo, версия, аудиоустройство и аккаунты" width="300"></td>
    <td><img src="docs/screenshots/now-playing.svg" alt="«Сейчас играет»: обложка, синхронный текст и спектр" width="300"></td>
    <td><img src="docs/screenshots/login.svg" alt="Вход в Яндекс Музыку: QR-код и код для ya.ru/device" width="300"></td>
  </tr>
  <tr>
    <td align="center"><sub>Запуск</sub></td>
    <td align="center"><sub>Сейчас играет</sub></td>
    <td align="center"><sub>Вход по QR-коду</sub></td>
  </tr>
</table>

## Возможности

- **Неоновый вид** — тёмный HUD в голубом и пурпурном: тонкие рамки с уголками, подписи `// раздел`, подсказки-клавиши, пиксельные иконки и знаки Яндекса и Spotify из блоков Unicode. Имена с эмодзи и флагами больше не ломают вёрстку. Восемь цветовых тем, три из них светлые («Бумага», «День», «Пастель»), переключаются клавишей <kbd>o</kbd> прямо в программе; спокойный вид 0.1 — одна из них: `theme = "calm"`.
- **Движение** — короткий экран запуска с вашим настоящим аудиоустройством и аккаунтами, название трека «расшифровывается» при смене, живой мини-эквалайзер в строке играющего трека, полоса прогресса пульсирует в такт музыке, спектр с падающими пиками. `animations = false` — всё неподвижно.
- **Яндекс Музыка** — вход по коду или QR с телефона, Моя волна, lossless во FLAC, синхронный текст песен.
- **Spotify** — официальный движок Spotify Soloist (звук идёт из navo) или режим пульта для приложения Spotify.
- **Обложки** — Sixel в Windows Terminal в плеере и на полном экране, цветные блоки в остальных терминалах и маленькая обложка в каждой строке списка треков. Строки по умолчанию в две линии, <kbd>d</kbd> — в одну. Акцентный цвет берётся из обложки.
- **Спектр** под плеером и полноэкранный режим «Сейчас играет» с синхронным текстом песни.
- **Часть Windows** — медиаклавиши, панель громкости с названием и обложкой, уведомления, статус в Discord.
- **Один небольшой файл** на Rust: около 0,5 % процессора, когда ничего не движется (0.1 — около 5 %). Токены — в диспетчере учётных данных Windows.

Интерфейс на русском, английском и узбекском: язык выбирается в настройках (`o`).

## Установка

navo работает на Windows 10 и 11, на macOS 11 и новее (Apple Silicon и Intel) и на Linux. Все файлы лежат на [странице релиза](https://github.com/DIY0R/navo/releases/latest), а `SHA256SUMS.txt` там же содержит хеш каждого из них.

### Windows

Нужны Windows 10 или 11 (x64) и [Windows Terminal](https://aka.ms/terminal) 1.22 или новее — в нём обложки рисуются по-настоящему.

**Установщик.** Скачайте `navo-setup-0.4.0-x64.exe` со [страницы релиза](https://github.com/DIY0R/navo/releases/latest). navo ставится только для вашего пользователя, в `%LOCALAPPDATA%\Programs\navo`, — права администратора не нужны. Установщик добавит ярлык в меню «Пуск» и предложит три пункта: `navo` в PATH, профиль «navo» в Windows Terminal и ярлык на рабочем столе (по умолчанию выключен).

**Одной командой** в PowerShell:

```powershell
irm https://raw.githubusercontent.com/DIY0R/navo/main/install.ps1 | iex
```

Команда скачает ZIP из последнего релиза, сверит его с `SHA256SUMS.txt` и поставит в ту же папку, с ярлыком в меню «Пуск», `navo` в PATH и профилем Windows Terminal.

**ZIP.** `navo-0.4.0-x86_64-pc-windows-msvc.zip` — распакуйте и запустите `navo.exe` из Windows Terminal. Проверить файлы можно по `SHA256SUMS.txt` из релиза: `Get-FileHash <файл> -Algorithm SHA256`.

### macOS

macOS 11 или новее, Apple Silicon или Intel. **Одной командой** в терминале:

```sh
curl -fsSL https://raw.githubusercontent.com/DIY0R/navo/main/install.sh | sh
```

Команда находит последний релиз, скачивает архив для вашего Mac, сверяет его с `SHA256SUMS.txt`, кладёт `navo` в `~/.local/bin` и снимает карантин. Если этой папки нет в PATH, она напечатает строку, которую нужно добавить. `NAVO_INSTALL_DIR=<папка>` ставит в другое место.

**Архив.** Выберите файл для своего Mac: `navo-0.4.0-aarch64-apple-darwin.tar.gz` для Apple Silicon (M1 и новее), `navo-0.4.0-x86_64-apple-darwin.tar.gz` для Intel. Сверьте его с `SHA256SUMS.txt` командой `shasum -a 256 <файл>`, распакуйте и перенесите `navo` в `~/.local/bin`:

```sh
tar -xzf navo-0.4.0-aarch64-apple-darwin.tar.gz
mkdir -p ~/.local/bin && mv navo-0.4.0-aarch64-apple-darwin/navo ~/.local/bin/
xattr -d com.apple.quarantine ~/.local/bin/navo
```

Последняя строка важна: файл, скачанный браузером, попадает в карантин, и Gatekeeper не даёт его запустить, потому что navo подписан только ad hoc. Команда установки делает это сама.

Если `~/.local/bin` нет в PATH, добавьте эту строку в `~/.zprofile` (zsh, оболочка по умолчанию) или в `~/.bash_profile` и откройте новое окно терминала:

```sh
export PATH="$HOME/.local/bin:$PATH"
```

Терминалы: iTerm2, WezTerm, kitty и Ghostty показывают обложки картинками. Terminal.app и Alacritty рисуют обложки блоками. В Terminal.app до macOS 26 только 256 цветов, и navo переводит тему в них.

`navo update` обновляет navo на месте и на macOS.

### Linux

`navo-0.4.0-x86_64-unknown-linux-gnu.tar.gz` (x64, ALSA). Та же команда установки работает и на Linux: она кладёт `navo` в `~/.local/bin` и проверяет сумму через `sha256sum`.

**Из исходников** — нужен Rust 1.85 или новее:

```powershell
git clone https://github.com/DIY0R/navo
cd navo
cargo build --release -p navo   # готовый файл: target\release\navo.exe
```

На Linux для сборки нужны `pkg-config`, `libasound2-dev` и `libssl-dev`. На macOS — инструменты командной строки Xcode (`xcode-select --install`); готовый файл — `target/release/navo`.

Посмотреть интерфейс без аккаунтов: `navo --demo`.

## Первый запуск

Откройте navo, клавишей <kbd>P</kbd> выберите сервис, клавишей <kbd>L</kbd> войдите.

### Яндекс Музыка

1. Выберите Яндекс и нажмите <kbd>L</kbd>. На экране появятся крупный код и QR-код.
2. Наведите камеру телефона на QR-код или откройте [ya.ru/device](https://ya.ru/device) в любом браузере.
3. Войдите в аккаунт Яндекса и введите код с экрана navo.
4. Подтвердите доступ — через несколько секунд navo загрузит вашу музыку.

Код действует 5 минут; новый — снова <kbd>L</kbd>. В форме входа можно вместо этого вставить OAuth-токен. Полные треки и lossless доступны с подпиской Яндекс Плюс, без неё сервис отдаёт только фрагменты. Для FLAC укажите `quality = "lossless"` в настройках.

### Spotify

Нужен **Spotify Premium** и около десяти минут один раз.

<details>
<summary>Почему нужно своё приложение в Spotify for Developers</summary>

С 2026 года Spotify открывает Web API сторонним программам только в режиме разработки: у владельца приложения должен быть Premium, а одним Client ID могут пользоваться не больше пяти человек. Поэтому navo не может выдать всем один общий ключ — каждый создаёт своё приложение. Неофициальная библиотека librespot для новых аккаунтов больше не работает, а официальный движок Spotify Soloist требует личный ключ, и его файл нельзя распространять вместе с navo.

</details>

1. **Приложение.** Откройте [developer.spotify.com/dashboard](https://developer.spotify.com/dashboard) → Create app. Название любое. Redirect URI — ровно `http://127.0.0.1:43821/callback` (именно `127.0.0.1`, не `localhost`). API — Web API. Сохраните и скопируйте **Client ID** из Settings; Client Secret не нужен.
2. **Ключ Soloist.** В той же панели откройте [Spotify Soloist API Key](https://developer.spotify.com/dashboard/soloist) и создайте ключ.
3. **Файл Soloist.** Скачайте сборку для Windows со [страницы загрузок Spotify](https://developer.spotify.com/documentation/soloist/reference/downloads-and-updates), распакуйте и положите `soloist.exe` в `%LOCALAPPDATA%\navo\spotify\soloist\` (или укажите свой путь).
4. **Вход.** В navo выберите Spotify, нажмите <kbd>L</kbd>, введите Client ID и ключ. Откроется браузер — нажмите Agree.
5. **Привязка, один раз.** Откройте Spotify на телефоне или компьютере в той же сети, нажмите значок устройств и выберите «navo».

Без Soloist можно управлять приложением Spotify как пультом: `engine = "connect"` в разделе `[spotify]` — тогда нужен только Client ID, а звук играет само приложение Spotify.

Ограничения Spotify для таких приложений: поиск — до 10 результатов каждого типа, треки видны только в ваших собственных плейлистах, Моей волны нет, тексты берутся из [LRCLIB](https://lrclib.net).

## Клавиши

| Клавиша | Действие |
|---|---|
| <kbd>Space</kbd> | Пауза и продолжение |
| <kbd>n</kbd> / <kbd>p</kbd> | Следующий / предыдущий трек |
| <kbd>←</kbd> <kbd>→</kbd> | Перемотка на 5 с, с <kbd>Shift</kbd> — на 30 с |
| <kbd>[</kbd> <kbd>]</kbd> | Перемотка на 30 с |
| <kbd>+</kbd> <kbd>-</kbd> | Громкость |
| <kbd>j</kbd> <kbd>k</kbd> или <kbd>↓</kbd> <kbd>↑</kbd> | По списку |
| <kbd>g</kbd> / <kbd>G</kbd> | В начало / в конец списка, так же <kbd>Home</kbd> / <kbd>End</kbd> |
| <kbd>PgDn</kbd> / <kbd>PgUp</kbd> | На страницу вниз / вверх, также <kbd>ctrl+d</kbd> / <kbd>ctrl+u</kbd> |
| <kbd>Enter</kbd> | Играть или открыть |
| <kbd>/</kbd> | Поиск |
| <kbd>Tab</kbd> | Боковое меню или список |
| <kbd>Esc</kbd> | Назад |
| <kbd>1</kbd> … <kbd>5</kbd> | Моя волна, Любимое, Плейлисты, Очередь, Текст |
| <kbd>l</kbd> | Нравится |
| <kbd>s</kbd> / <kbd>r</kbd> | Перемешать / повтор |
| <kbd>f</kbd> | Сейчас играет на весь экран |
| <kbd>t</kbd> | Текст песни |
| <kbd>v</kbd> / <kbd>a</kbd> | Вид спектра / режим обложек |
| <kbd>d</kbd> | Плотность списка: строки в две линии с обложками или в одну |
| <kbd>o</kbd> | Настройки: тема, акцент из обложки, плотность, визуализатор, обложки, анимации, прозрачный фон, иконки, заставка. Сохраняются сразу |
| <kbd>P</kbd> | Другой сервис |
| <kbd>L</kbd> | Войти или выйти |
| <kbd>?</kbd> | Все клавиши |
| <kbd>q</kbd> или <kbd>Ctrl</kbd> <kbd>C</kbd> | Выход |

Мышь: щелчок по строке или вкладке (второй щелчок по выбранной строке включает трек) и по кнопкам плеера; щелчок по полосе прогресса — перемотка, по полосе громкости — громкость; колесо прокручивает списки. Любая клавиша или щелчок пропускает экран запуска. Медиаклавиши работают, даже когда окно не в фокусе.

## Команды

| Команда | Что делает |
|---|---|
| `navo` | Открыть плеер |
| `navo --demo` | Вымышленная музыка, без аккаунтов и сети |
| `navo doctor` | Проверить терминал, звуковое устройство, сеть, аккаунты и Soloist |
| `navo update` | Обновить navo до последней версии (`--check` только проверяет) |
| `navo logout yandex` / `spotify` | Выйти из аккаунта сервиса и удалить его токены |
| `navo terminal-profile install` / `remove` | Добавить или убрать профиль «navo» в Windows Terminal (только Windows) |
| `navo --version` | Показать версию |

| Переменная | Что делает |
|---|---|
| `NAVO_LOG=debug` | Подробный журнал в `%LOCALAPPDATA%\navo\navo.log` (`error`, `warn`, `info` по умолчанию, `debug`, `trace`) |
| `NAVO_HOME=<папка>` | Переносной режим: всё в одной папке, токены в файле вместо диспетчера учётных данных |
| `NAVO_NO_WT=1` | Не переоткрываться в Windows Terminal |

Если navo запущен двойным щелчком и открылся в старом окне консоли, а Windows Terminal установлен, navo переоткроется в нём. Из cmd, PowerShell или Windows Terminal navo остаётся там, где его запустили.

## Настройки

Файл `%APPDATA%\navo\config.toml`. Его может не быть — тогда действуют значения по умолчанию; достаточно написать только то, что хотите поменять. Изменения применяются при следующем запуске. Файл от 0.1 читается как есть: у новых параметров есть значения по умолчанию.

<details>
<summary>Все параметры со значениями по умолчанию</summary>

```toml
language = "ru"            # "ru", "en" или "uz"; при первом запуске — язык системы
# default_provider = "yandex"   # "yandex" или "spotify"; по умолчанию — последний
quality = "high"           # "low", "high" или "lossless"
volume = 0.7               # от 0.0 до 1.0
update_check = true        # при запуске проверять новую версию (не чаще раза в 12 ч)

[ui]
art = "auto"               # "auto" (Sixel в Windows Terminal, иначе блоки), "sixel", "blocks", "off"
dynamic_theme = true       # акцентный цвет из обложки
# accent = "#6E83FF"       # свой акцентный цвет
visualizer = "bars"        # "bars", "mirror", "wave" или "off"
show_lyrics = true
transparent = true         # не закрашивать фон терминала (только тёмные темы)
icons = "unicode"          # "unicode", "nerd" (нужен Nerd Font) или "ascii"
fps = 30
theme = "neon"             # цветовая тема: "neon", "calm", "phosphor", "amber", "synthwave" (тёмные),
                           # "paper", "day", "pastel" (светлые, фон всегда сплошной); клавиша o
density = "comfortable"    # "comfortable" (строки в две линии с обложками) или "compact"; клавиша d
animations = true          # false: без расшифровки, эквалайзера, глитча и пульсации
boot = true                # экран запуска (только тёмные HUD-темы; любая клавиша пропускает)

[integrations]
media_keys = true          # медиаклавиши и панель громкости Windows
discord = false            # статус в Discord
# discord_app_id = "…"     # ID своего приложения Discord
notifications = true       # уведомление при смене трека

[spotify]
# client_id = "…"          # Client ID вашего приложения
engine = "soloist"         # "soloist" или "connect"
# soloist_path = 'D:\Tools\soloist.exe'
device_name = "navo"       # имя в списке устройств Spotify
redirect_port = 43821      # должен совпадать с Redirect URI
```

</details>

| Что | Где |
|---|---|
| Настройки | `%APPDATA%\navo\config.toml` |
| Журнал | `%LOCALAPPDATA%\navo\navo.log` |
| Spotify Soloist | `%LOCALAPPDATA%\navo\spotify\soloist\` |
| Кеш обложек | `%LOCALAPPDATA%\navo\cache\covers\` |
| Токены и ключ Soloist | Диспетчер учётных данных Windows, записи `navo` |

На macOS: настройки — `~/Library/Application Support/navo/config.toml`; журнал, Soloist и токены (`secrets.json`, права 0600) — в той же папке; обложки — `~/Library/Caches/navo/covers/`.

На Linux: настройки — `~/.config/navo/config.toml`; журнал, Soloist и токены (`secrets.json`, права 0600) — `~/.local/share/navo/`; обложки — `~/.cache/navo/covers/`.

Переменная `NAVO_HOME` собирает всё в одну папку (переносной режим): настройки — в ней самой, журнал, Soloist и токены (`secrets.json` вместо диспетчера учётных данных) — во вложенной папке `data`, кеш — в `cache`.

## Вопросы и проблемы

Если что-то не работает, начните с `navo doctor`: он построчно проверит терминал, звуковое устройство, сеть, оба аккаунта и Soloist.

<details>
<summary>Нет звука</summary>

navo играет в устройство вывода Windows по умолчанию — проверьте его в «Параметры» → «Система» → «Звук». Яндекс играет только 30 секунд — нет подписки Плюс. Spotify молчит — проверьте `soloist.exe`, ключ и привязку; в режиме пульта звук идёт из приложения Spotify, и оно должно быть запущено.

</details>

<details>
<summary>Вместо обложек — цветные квадраты</summary>

Настоящие обложки (Sixel) умеет Windows Terminal 1.22 и новее — обновите его. В других терминалах обложки рисуются блоками, так и задумано.

</details>

<details>
<summary>Spotify каждые полгода просит войти снова</summary>

Так устроено у Spotify: вход сторонних программ действует 6 месяцев и не продлевается. Нажмите <kbd>L</kbd> и подтвердите доступ ещё раз.

</details>

<details>
<summary>Каждые три месяца просит обновить Soloist</summary>

Сборки Spotify Soloist работают 90 дней. Скачайте новую со [страницы загрузок](https://developer.spotify.com/documentation/soloist/reference/downloads-and-updates) и замените `soloist.exe`. Ключ и привязка сохраняются.

</details>

<details>
<summary>В панели громкости «Неизвестное приложение»</summary>

Windows узнаёт программу по ярлыку в меню «Пуск», а его создаёт установщик. С ZIP-архивом ярлыка нет — поставьте navo установщиком. Уведомлениям ярлык тоже нужен.

</details>

<details>
<summary>INVALID_CLIENT: Invalid redirect URI</summary>

Redirect URI приложения Spotify должен быть ровно `http://127.0.0.1:43821/callback`, с тем же портом, что `redirect_port`.

</details>

Остальное — на [сайте](https://diy0r.github.io/navo/ru/faq.html). Не нашли ответ — [откройте issue](https://github.com/DIY0R/navo/issues) и приложите `navo.log`, записанный с `NAVO_LOG=debug`.

## Приватность

navo общается только с серверами Яндекс Музыки и Spotify, а для текстов песен Spotify — с LRCLIB. Статус в Discord, если его включить, уходит в приложение Discord на вашем компьютере. Аналитики и своих серверов у navo нет. Токены хранятся в диспетчере учётных данных Windows, а на macOS и Linux — в файле с правами 0600; выход из аккаунта (<kbd>L</kbd>) их удаляет.

## Отказ от ответственности

navo — неофициальный клиент. Он не связан с ООО «Яндекс» и Spotify AB и не одобрен ими; «Яндекс Музыка», «Яндекс Плюс» и Spotify — товарные знаки их владельцев. navo предназначен для личного использования с вашими собственными подписками (Яндекс Плюс, Spotify Premium) и не предназначен для скачивания музыки.

## Лицензия

[MIT](LICENSE). Шрифт Fixel на сайте — MacPaw, лицензия SIL OFL 1.1.

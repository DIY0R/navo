#!/usr/bin/env python3
"""Stamp the shared page chrome into every page of the navo site.

The site is plain HTML with no build step at deploy time. Each page is written by
hand, but the parts that repeat on every page (the <head>, header with the language
switcher, guide sidebar, pager and footer) come from this script, so the 21 pages
(7 pages x 3 languages) stay in sync.

What the script reads from each page and keeps:
  - <title> and <meta name="description">;
  - on index.html: everything inside <main>…</main>;
  - on guide pages: everything inside <article class="doc rise">…</article>
    except the pager. Sidebar sub-links are built from the article's <h2 id>.

Usage (from the repo root):  python3 docs/site/_tools/stamp.py
Run it after editing any page or the strings below. It is idempotent.
The _tools folder is not deployed (pages.yml removes it).
"""

from __future__ import annotations

import re
import sys
from pathlib import Path

SITE = Path(__file__).resolve().parent.parent
BASE_URL = "https://diy0r.github.io/navo/"
REPO = "https://github.com/DIY0R/navo"

PAGES = ["index", "install", "yandex", "spotify", "keys", "config", "faq"]
GUIDE = PAGES[1:]

# Language code -> folder (relative to the site root). English is the root.
LANGS = {"en": "", "ru": "ru/", "uz": "uz/"}
LOCALE = {"en": "en_US", "ru": "ru_RU", "uz": "uz_UZ"}

S = {
    "en": {
        "short": "EN", "name": "English",
        "sections": "Sections", "overview": "Overview", "guide": "Guide", "releases": "Releases",
        "github": "Source code on GitHub", "theme": "Switch theme", "theme_title": "Theme",
        "language": "Language",
        "pages": {"install": "Install", "yandex": "Yandex Music", "spotify": "Spotify",
                  "keys": "Keys", "config": "Settings", "faq": "FAQ"},
        "back": "Previous", "next": "Next", "nearby": "Nearby pages",
        "legal": "Unofficial client, not affiliated with Yandex or Spotify. For personal use "
                 "with your own subscriptions. MIT, © 2026 DIY0R.",
        "project": "Project", "issue": "Report a problem", "license": "MIT license",
    },
    "ru": {
        "short": "RU", "name": "Русский",
        "sections": "Разделы", "overview": "Обзор", "guide": "Руководство", "releases": "Релизы",
        "github": "Исходный код на GitHub", "theme": "Сменить тему", "theme_title": "Тема",
        "language": "Язык",
        "pages": {"install": "Установка", "yandex": "Яндекс Музыка", "spotify": "Spotify",
                  "keys": "Клавиши", "config": "Настройки", "faq": "Вопросы"},
        "back": "Назад", "next": "Дальше", "nearby": "Соседние страницы",
        "legal": "Неофициальный клиент, не связан с Яндексом и Spotify. Для личного "
                 "использования, с вашими собственными подписками. MIT, © 2026 DIY0R.",
        "project": "Проект", "issue": "Сообщить о проблеме", "license": "Лицензия MIT",
    },
    "uz": {
        "short": "UZ", "name": "Özbekça",
        "sections": "Bölimlar", "overview": "Asosiy", "guide": "Qöllanma", "releases": "Relizlar",
        "github": "GitHubdagi manba kodi", "theme": "Mavzuni almaştiriş", "theme_title": "Mavzu",
        "language": "Til",
        "pages": {"install": "Örnatiş", "yandex": "Yandex Music", "spotify": "Spotify",
                  "keys": "Tugmalar", "config": "Sozlamalar", "faq": "Savollar"},
        "back": "Oldingi", "next": "Keyingi", "nearby": "Qöşni sahifalar",
        "legal": "Norasmiy mijoz, Yandex va Spotify bilan boğliq emas. Öz obunalaringiz bilan "
                 "şaxsiy foydalaniş uçun. MIT, © 2026 DIY0R.",
        "project": "Loyiha", "issue": "Muammo haqida xabar beriş", "license": "MIT litsenziyasi",
    },
}

GITHUB_SVG = ('<svg viewBox="0 0 24 24" width="17" height="17" aria-hidden="true"><path fill="currentColor" '
              'd="M12 2a10 10 0 0 0-3.16 19.49c.5.09.68-.22.68-.48v-1.7c-2.78.6-3.37-1.34-3.37-1.34-.45-1.16-1.11-1.47'
              '-1.11-1.47-.91-.62.07-.6.07-.6 1 .07 1.53 1.03 1.53 1.03.9 1.52 2.34 1.08 2.91.83.09-.65.35-1.09.63-1.34-2.22'
              '-.25-4.55-1.11-4.55-4.94 0-1.09.39-1.98 1.03-2.68-.1-.25-.45-1.27.1-2.64 0 0 .84-.27 2.75 1.02a9.6 9.6 0 0 1 '
              '5 0c1.91-1.29 2.75-1.02 2.75-1.02.55 1.37.2 2.39.1 2.64.64.7 1.03 1.59 1.03 2.68 0 3.84-2.34 4.68-4.57 4.93'
              '.36.31.68.92.68 1.85v2.74c0 .27.18.58.69.48A10 10 0 0 0 12 2Z"/></svg>')
THEME_SVG = ('<svg class="i moon" viewBox="0 0 24 24" aria-hidden="true"><path d="M21 12.8A9 9 0 1 1 11.2 3a7 7 0 0 0 '
             '9.8 9.8Z"/></svg><svg class="i sun" viewBox="0 0 24 24" aria-hidden="true"><circle cx="12" cy="12" r="4"/>'
             '<path d="M12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4"/></svg>')

THEME_JS = ('<script>try{var t=localStorage.getItem("navo-theme");if(t==="dark"||(!t&&matchMedia("(prefers-color-scheme: '
            'dark)").matches))document.documentElement.classList.add("dark")}catch(e){}</script>')

# Root index only. The first visit with no saved choice picks a language from the browser
# and saves it; later visits follow the saved choice (set by the switcher). Translated pages
# never redirect, so there is no loop. Without localStorage nothing happens.
REDIRECT_JS = ('<script>try{var s=localStorage,l=s.getItem("navo-lang");if(!l){l=(navigator.languages||[navigator.language||""])'
               '.map(function(x){return String(x).slice(0,2).toLowerCase()}).filter(function(x){return x==="en"||x==="ru"||'
               'x==="uz"})[0]||"en";s.setItem("navo-lang",l)}if((l==="ru"||l==="uz")&&s.getItem("navo-lang")===l)'
               'location.replace(l+"/"+location.hash)}catch(e){}</script>')


def rel(src_lang: str, dst_lang: str, page: str) -> str:
    """Relative link from a page in src_lang to `page` in dst_lang."""
    if src_lang == dst_lang:
        return f"{page}.html"
    up = "../" if LANGS[src_lang] else ""
    return f"{up}{LANGS[dst_lang]}{page}.html"


def url(lang: str, page: str) -> str:
    return BASE_URL + LANGS[lang] + ("" if page == "index" else f"{page}.html")


def grab(pattern: str, text: str, what: str, path: Path) -> str:
    m = re.search(pattern, text, re.S)
    if not m:
        sys.exit(f"{path}: no {what}")
    return m.group(1)


def head(lang: str, page: str, title: str, desc: str) -> str:
    root = "../" if LANGS[lang] else ""
    alts = "\n".join(f'<link rel="alternate" hreflang="{l}" href="{url(l, page)}">' for l in LANGS)
    extra = REDIRECT_JS + "\n" if (lang == "en" and page == "index") else ""
    return f"""<!doctype html>
<html lang="{lang}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{title}</title>
<meta name="description" content="{desc}">
<meta name="color-scheme" content="light dark">
<meta property="og:title" content="{title}">
<meta property="og:description" content="{desc}">
<meta property="og:locale" content="{LOCALE[lang]}">
<link rel="canonical" href="{url(lang, page)}">
{alts}
<link rel="alternate" hreflang="x-default" href="{url('en', page)}">
<link rel="icon" href="{root}assets/logo.svg" type="image/svg+xml">
<link rel="preload" href="{root}assets/fonts/FixelText-Regular.woff2" as="font" type="font/woff2" crossorigin>
<link rel="stylesheet" href="{root}assets/fonts.css">
<link rel="stylesheet" href="{root}assets/tokens.css">
<link rel="stylesheet" href="{root}assets/effects.css">
<link rel="stylesheet" href="{root}assets/site.css">
{extra}{THEME_JS}
</head>"""


def header(lang: str, page: str) -> str:
    s = S[lang]
    root = "../" if LANGS[lang] else ""
    cur_over = ' aria-current="page"' if page == "index" else ""
    cur_guide = ' aria-current="page"' if page in GUIDE else ""
    switch = "".join(
        f'<a href="{rel(lang, l, page)}" hreflang="{l}" lang="{l}" title="{S[l]["name"]}" aria-label="{S[l]["name"]}"'
        + (' aria-current="true"' if l == lang else "") + f'>{S[l]["short"]}</a>'
        for l in LANGS
    )
    return f"""<header class="top"><div class="wrap">
  <a class="brand" href="index.html"><img src="{root}assets/logo.svg" alt="" width="26" height="26"><span>navo</span></a>
  <nav class="nav" aria-label="{s['sections']}"><a href="index.html"{cur_over}>{s['overview']}</a><a href="install.html"{cur_guide}>{s['guide']}</a><a href="{REPO}/releases">{s['releases']}</a></nav>
  <div class="tools">
    <nav class="lang" aria-label="{s['language']}">{switch}</nav>
    <a class="icon" href="{REPO}" aria-label="{s['github']}" title="GitHub">{GITHUB_SVG}</a>
    <button class="icon" id="theme" type="button" aria-label="{s['theme']}" title="{s['theme_title']}">{THEME_SVG}</button>
  </div>
</div></header>"""


def footer(lang: str) -> str:
    s = S[lang]
    root = "../" if LANGS[lang] else ""
    guide = "".join(f'<li><a href="{p}.html">{s["pages"][p]}</a></li>' for p in ["install", "yandex", "spotify", "keys"])
    return f"""<footer class="foot"><div class="wrap">
  <div>
    <a class="brand" href="index.html"><img src="{root}assets/logo.svg" alt="" width="22" height="22" style="width:22px;height:22px"><span style="font-size:17px">navo</span></a>
    <p class="legal">{s['legal']}</p>
  </div>
  <div><h4>{s['guide']}</h4><ul>{guide}</ul></div>
  <div><h4>{s['project']}</h4><ul><li><a href="{REPO}">GitHub</a></li><li><a href="{REPO}/releases">{s['releases']}</a></li><li><a href="{REPO}/issues">{s['issue']}</a></li><li><a href="{REPO}/blob/main/LICENSE">{s['license']}</a></li></ul></div>
</div></footer>
<script src="{root}assets/site.js" defer></script>
</body>
</html>
"""


def sidebar(lang: str, page: str, article: str) -> str:
    s = S[lang]
    out = [f'<aside class="side" aria-label="{s["guide"]}"><div class="h">{s["guide"]}</div>']
    for p in GUIDE:
        if p == page:
            out.append(f'<a href="{p}.html" aria-current="page">{s["pages"][p]}</a>')
            subs = re.findall(r'<h2 id="([^"]+)">(.*?)</h2>', article, re.S)
            out.append('<div class="sub">' + "".join(
                f'<a href="#{i}">{re.sub(r"<[^>]+>", "", t).strip()}</a>' for i, t in subs) + "</div>")
        else:
            out.append(f'<a href="{p}.html">{s["pages"][p]}</a>')
    out.append("</aside>")
    return "".join(out)


def pager(lang: str, page: str) -> str:
    s = S[lang]
    i = GUIDE.index(page)
    links = []
    if i > 0:
        p = GUIDE[i - 1]
        links.append(f'<a href="{p}.html"><small>{s["back"]}</small>{s["pages"][p]}</a>')
    if i < len(GUIDE) - 1:
        p = GUIDE[i + 1]
        links.append(f'<a class="next" href="{p}.html"><small>{s["next"]}</small>{s["pages"][p]}</a>')
    return f'<nav class="pager" aria-label="{s["nearby"]}">{"".join(links)}</nav>'


def stamp(lang: str, page: str) -> None:
    path = SITE / LANGS[lang] / f"{page}.html"
    text = path.read_text(encoding="utf-8")
    title = grab(r"<title>(.*?)</title>", text, "<title>", path)
    desc = grab(r'<meta name="description" content="(.*?)">', text, "description", path)
    if page == "index":
        main = grab(r"<main>\n?(.*?)\n?</main>", text, "<main>", path)
        body = f"<body>\n{header(lang, page)}\n<main>\n{main}\n</main>\n"
    else:
        art = grab(r'<article class="doc rise">\n?(.*?)\n?</article>', text, "<article>", path)
        art = re.sub(r'\n?<nav class="pager".*?</nav>', "", art, flags=re.S).rstrip()
        body = (f'<body class="guide-page">\n{header(lang, page)}\n<main class="wrap guide">\n'
                f'{sidebar(lang, page, art)}\n<article class="doc rise">\n{art}\n\n{pager(lang, page)}\n'
                f"</article>\n</main>\n")
    out = f"{head(lang, page, title, desc)}\n{body}{footer(lang)}"
    if out != text:
        path.write_text(out, encoding="utf-8")
        print(f"stamped {path.relative_to(SITE)}")


def main() -> None:
    missing = [f"{LANGS[l]}{p}.html" for l in LANGS for p in PAGES if not (SITE / LANGS[l] / f"{p}.html").exists()]
    if missing:
        sys.exit("missing pages: " + ", ".join(missing))
    for lang in LANGS:
        for page in PAGES:
            stamp(lang, page)


if __name__ == "__main__":
    main()

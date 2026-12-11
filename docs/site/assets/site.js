// navo site: language switcher, copy buttons, install tabs, sidebar scrollspy, and the "neon" motion:
// decrypting headings, the data-rain canvas and the hero terminal that types the install command,
// boots navo and ends on the real screenshot. Under prefers-reduced-motion all of that is skipped.
(() => {
  const root = document.documentElement;
  const reduce = matchMedia("(prefers-reduced-motion: reduce)").matches;
  const T = {
    en: { copy: "copy", copied: "copied", replay: "replay" },
    ru: { copy: "копировать", copied: "скопировано", replay: "повтор" },
    uz: { copy: "nusxalaş", copied: "nusxalandi", replay: "qayta" },
  }[root.lang] || { copy: "copy", copied: "copied", replay: "replay" };

  // Language switcher: remember an explicit choice. Only the root index reads it.
  document.querySelectorAll(".lang a[hreflang]").forEach((a) => {
    a.addEventListener("click", () => {
      try { localStorage.setItem("navo-lang", a.hreflang); } catch (_) {}
      if (location.hash) a.href = a.href.split("#")[0] + location.hash;
    });
  });

  // Copy buttons inside .code blocks: `[ copy ]` turns into a lime `[ copied ]`.
  document.querySelectorAll(".code").forEach((box) => {
    const pre = box.querySelector("pre");
    if (!pre) return;
    const btn = document.createElement("button");
    btn.className = "copy";
    btn.type = "button";
    btn.textContent = T.copy;
    btn.addEventListener("click", async () => {
      const text = pre.innerText.replace(/\n$/, "");
      try {
        await navigator.clipboard.writeText(text);
      } catch (_) {
        const r = document.createRange();
        r.selectNodeContents(pre);
        const s = getSelection();
        s.removeAllRanges();
        s.addRange(r);
        document.execCommand("copy");
        s.removeAllRanges();
      }
      btn.classList.add("done");
      btn.textContent = T.copied;
      clearTimeout(btn._t);
      btn._t = setTimeout(() => { btn.classList.remove("done"); btn.textContent = T.copy; }, 1600);
    });
    box.appendChild(btn);
  });

  // Install tabs: a selection block slides under the chosen tab.
  document.querySelectorAll("[data-seg]").forEach((seg) => {
    const box = seg.querySelector(".selbox");
    const tabs = [...seg.querySelectorAll("button[role=tab]")];
    const place = (b, animate) => {
      if (!animate) box.style.transition = "none";
      box.style.left = b.offsetLeft + "px";
      box.style.width = b.offsetWidth + "px";
      if (!animate) { box.offsetWidth; box.style.transition = ""; }
    };
    const pick = (b, animate = true) => {
      tabs.forEach((t) => {
        const on = t === b;
        t.setAttribute("aria-selected", on);
        t.tabIndex = on ? 0 : -1;
        const panel = document.getElementById(t.getAttribute("aria-controls"));
        if (panel) panel.hidden = !on;
      });
      place(b, animate);
    };
    tabs.forEach((t, i) => {
      t.addEventListener("click", () => pick(t));
      t.addEventListener("keydown", (e) => {
        const d = e.key === "ArrowRight" ? 1 : e.key === "ArrowLeft" ? -1 : 0;
        if (!d) return;
        const n = tabs[(i + d + tabs.length) % tabs.length];
        n.focus();
        pick(n);
      });
    });
    const start = () => pick(tabs.find((t) => t.getAttribute("aria-selected") === "true") || tabs[0], false);
    start();
    (document.fonts ? document.fonts.ready : Promise.resolve()).then(start);
    addEventListener("resize", start);
  });

  // Sidebar: highlight the section in view.
  const subs = [...document.querySelectorAll(".side .sub a")];
  if (subs.length && "IntersectionObserver" in window) {
    const map = new Map(subs.map((a) => [decodeURIComponent(a.hash.slice(1)), a]));
    const seen = new Set();
    const io = new IntersectionObserver((entries) => {
      entries.forEach((en) => (en.isIntersecting ? seen.add(en.target.id) : seen.delete(en.target.id)));
      const first = [...map.keys()].find((id) => seen.has(id));
      if (first) subs.forEach((a) => a.classList.toggle("on", a === map.get(first)));
    }, { rootMargin: "-80px 0px -55% 0px" });
    map.forEach((_, id) => { const el = document.getElementById(id); if (el) io.observe(el); });
  }

  if (reduce) return; // everything below is motion

  // ── Decrypt: a heading's letters scramble, then resolve left to right (once). ──
  const GLYPHS = "▓▒░#%&@$01<>/\\|=+-_*";
  const decrypt = (el, ms = 700) => {
    if (el.dataset.dec) return;
    el.dataset.dec = "1";
    const nodes = [];
    const walk = (n) => {
      for (const c of n.childNodes) {
        if (c.nodeType === 3 && c.data.trim()) nodes.push([c, c.data]);
        else if (c.nodeType === 1 && !c.classList.contains("eq")) walk(c);
      }
    };
    walk(el);
    if (!nodes.length) return;
    const t0 = performance.now();
    const step = (now) => {
      const p = Math.min(1, (now - t0) / ms);
      for (const [node, text] of nodes) {
        const keep = Math.floor(text.length * p);
        let out = text.slice(0, keep);
        for (let i = keep; i < text.length; i++) {
          const ch = text[i];
          out += /\s/.test(ch) || ch === "\u00a0" ? ch : GLYPHS[(Math.random() * GLYPHS.length) | 0];
        }
        node.data = out;
      }
      if (p < 1) requestAnimationFrame(step);
      else { for (const [node, text] of nodes) node.data = text; el.classList.add("decrypted"); }
    };
    requestAnimationFrame(step);
  };
  const heads = [...document.querySelectorAll(".doc h1, .doc h2, .sec-h, .hero h1")];
  if ("IntersectionObserver" in window) {
    const hio = new IntersectionObserver((entries) => {
      entries.forEach((en) => { if (en.isIntersecting) { decrypt(en.target); hio.unobserve(en.target); } });
    }, { threshold: 0.2 });
    heads.forEach((h) => hio.observe(h));
  }

  // ── Data rain: a few sparse glyph streams on a canvas behind the hero. ──
  // Pauses when the hero is off-screen or the tab is hidden; redraws at ~18 fps.
  const canvas = document.querySelector("canvas.rain");
  if (canvas) {
    const ctx = canvas.getContext("2d");
    const CH = "01<>|/≈·+-:navo01";
    let w = 0, h = 0, cell = 24, streams = [], visible = true, timer = 0, last = 0;
    const dpr = Math.min(1.5, devicePixelRatio || 1);
    const resize = () => {
      const r = canvas.parentElement.getBoundingClientRect();
      w = Math.round(r.width); h = Math.round(r.height);
      canvas.width = w * dpr; canvas.height = h * dpr;
      canvas.style.width = w + "px"; canvas.style.height = h + "px";
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      ctx.font = `${cell * 0.62}px "JetBrains Mono", monospace`;
      ctx.textBaseline = "top";
      const cols = Math.floor(w / cell);
      const n = Math.max(4, Math.round(cols * 0.22));
      streams = [];
      for (let i = 0; i < n; i++) streams.push(spawn(true));
      ctx.clearRect(0, 0, w, h);
    };
    const spawn = (anywhere) => ({
      x: Math.floor(Math.random() * Math.floor(w / cell)) * cell,
      y: anywhere ? Math.random() * h : -Math.random() * h * 0.5,
      v: 40 + Math.random() * 90,         // px per second
      len: 6 + Math.floor(Math.random() * 12),
      mag: Math.random() < 0.18,          // a rare magenta stream
      tick: 0,
    });
    const frame = (now) => {
      timer = 0;
      if (!visible || document.hidden) return;
      const dt = Math.min(0.1, (now - last) / 1000 || 0.05);
      last = now;
      ctx.clearRect(0, 0, w, h);
      for (const s of streams) {
        s.y += s.v * dt;
        if (s.y - s.len * cell > h) Object.assign(s, spawn(false));
        const head = Math.floor(s.y / cell) * cell;
        for (let i = 0; i < s.len; i++) {
          const y = head - i * cell;
          if (y < -cell || y > h) continue;
          const a = i === 0 ? 0.75 : 0.45 * (1 - i / s.len);
          ctx.fillStyle = i === 0 ? (s.mag ? `rgba(255,43,214,${a})` : `rgba(0,229,255,${a})`) : `rgba(${s.mag ? "255,43,214" : "0,229,255"},${a * 0.5})`;
          // the glyph changes rarely, so the stream reads as data, not noise
          const g = CH[(((s.x / cell) | 0) * 7 + ((y / cell) | 0) * 13 + ((now / 900) | 0)) % CH.length];
          ctx.fillText(g, s.x + 4, y);
        }
      }
      timer = setTimeout(() => requestAnimationFrame(frame), 55);
    };
    const run = () => { if (!timer && visible && !document.hidden) { last = performance.now(); timer = setTimeout(() => requestAnimationFrame(frame), 0); } };
    resize();
    addEventListener("resize", () => { resize(); });
    document.addEventListener("visibilitychange", run);
    if ("IntersectionObserver" in window) {
      new IntersectionObserver((en) => { visible = en[0].isIntersecting; run(); }).observe(canvas);
    } else run();
  }

  // ── Hero terminal: type the install command, boot navo, reveal the screenshot. ──
  const term = document.querySelector(".term");
  if (term) {
    const boot = term.querySelector(".boot");
    const wm = boot.querySelector(".wm");
    const replay = term.querySelector("[data-replay]");
    const esc = (s) => s.replace(/[&<>]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;" }[c]));
    let run = 0;
    const sleep = (ms, id) => new Promise((r) => setTimeout(() => r(id === run), ms));
    const line = (html) => { const d = document.createElement("div"); d.className = "row"; d.innerHTML = html; boot.appendChild(d); return d; };
    const type = async (el, text, id, speed = 28) => {
      const cur = document.createElement("span"); cur.className = "cur";
      el.appendChild(cur);
      for (let i = 0; i < text.length; i++) {
        cur.insertAdjacentText("beforebegin", text[i]);
        const ch = text[i];
        if (!(await sleep(speed + (ch === " " ? 40 : Math.random() * 30), id))) return false;
      }
      return cur;
    };
    const play = async () => {
      const id = ++run;
      term.classList.remove("ready");
      boot.querySelectorAll(".row").forEach((r) => r.remove());
      if (wm) wm.hidden = true;
      if (!(await sleep(500, id))) return;
      const p1 = line('<span class="f">PS C:\\Users\\you&gt;</span> ');
      let cur = await type(p1, "irm https://raw.githubusercontent.com/DIY0R/navo/main/install.ps1 | iex", id);
      if (!cur) return;
      cur.remove();
      if (!(await sleep(500, id))) return;
      line('<span class="m">navo 0.2.0 → %LOCALAPPDATA%\\Programs\\navo</span> <span class="ok">ok</span>');
      line('<span class="m">PATH, Windows Terminal profile</span> <span class="ok">ok</span>');
      if (!(await sleep(400, id))) return;
      const p2 = line('<span class="f">PS C:\\Users\\you&gt;</span> ');
      cur = await type(p2, "navo", id, 90);
      if (!cur) return;
      if (!(await sleep(650, id))) return;
      // boot screen, as in docs/screenshots/boot.svg
      boot.querySelectorAll(".row").forEach((r) => r.remove());
      if (wm) wm.hidden = false;
      const rows = [
        ["navo", '<span class="m">v0.2.0 · windows</span>'],
        ["audio", '<span class="m">WASAPI · Realtek(R) Audio</span> <span class="f">…</span> <span class="ok">ok</span>'],
        ["yandex", '<span class="m">Алекс · Демо-подписка</span> <span class="f">…</span> <span class="ok">ok</span>'],
        ["spotify", '<span class="y">вход не выполнен</span>'],
      ];
      for (const [k, v] of rows) {
        if (!(await sleep(260, id))) return;
        line(`<b>${esc(k)}</b> ${v}`);
      }
      if (!(await sleep(500, id))) return;
      line('<span class="f">любая клавиша — пропустить</span>');
      if (!(await sleep(1400, id))) return;
      term.classList.add("ready");
    };
    if (replay) {
      replay.textContent = T.replay;
      replay.addEventListener("click", play);
    }
    const start = () => play();
    if ("IntersectionObserver" in window) {
      const tio = new IntersectionObserver((en) => { if (en[0].isIntersecting) { tio.disconnect(); start(); } }, { threshold: 0.25 });
      tio.observe(term);
    } else start();
  }
})();

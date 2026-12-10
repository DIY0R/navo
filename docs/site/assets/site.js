// navo site: theme toggle, language switcher, copy buttons, segmented install picker,
// sidebar scrollspy. The theme class is set early by an inline script in <head> to avoid
// a flash; the root index.html also has the one-time language redirect there.
(() => {
  const root = document.documentElement;
  const reduce = matchMedia("(prefers-reduced-motion: reduce)").matches;
  const T = {
    en: { copy: "Copy", copied: "Copied" },
    ru: { copy: "Скопировать", copied: "Скопировано" },
    uz: { copy: "Nusxalaş", copied: "Nusxalandi" },
  }[root.lang] || { copy: "Copy", copied: "Copied" };

  // Language switcher: remember an explicit choice. Only the root index reads it.
  document.querySelectorAll(".lang a[hreflang]").forEach((a) => {
    a.addEventListener("click", () => {
      try { localStorage.setItem("navo-lang", a.hreflang); } catch (_) {}
      if (location.hash) a.href = a.href.split("#")[0] + location.hash;
    });
  });

  // Theme: a circle opens from the toggle (View Transitions), plain switch otherwise.
  const toggle = document.getElementById("theme");
  if (toggle) {
    toggle.addEventListener("click", (e) => {
      const go = () => {
        const dark = root.classList.toggle("dark");
        try { localStorage.setItem("navo-theme", dark ? "dark" : "light"); } catch (_) {}
      };
      if (!document.startViewTransition || reduce) return go();
      const b = e.currentTarget.getBoundingClientRect();
      const x = b.x + b.width / 2, y = b.y + b.height / 2;
      root.style.setProperty("--vt-x", x + "px");
      root.style.setProperty("--vt-y", y + "px");
      root.style.setProperty("--vt-r", Math.hypot(Math.max(x, innerWidth - x), Math.max(y, innerHeight - y)) + "px");
      document.startViewTransition(go);
    });
  }

  // Copy buttons inside .code blocks. Lines starting with "#" are comments and are copied too:
  // PowerShell and TOML both accept them.
  const ICON_COPY = '<svg class="i cp" viewBox="0 0 24 24" aria-hidden="true"><rect x="8" y="8" width="12" height="12" rx="3"/><path d="M16 8V6a2 2 0 0 0-2-2H6a2 2 0 0 0-2 2v8a2 2 0 0 0 2 2h2"/></svg>';
  const ICON_OK = '<svg class="i ok" viewBox="0 0 24 24" aria-hidden="true"><path d="m5 12.5 4.5 4.5L19 7.5"/></svg>';
  document.querySelectorAll(".code").forEach((box) => {
    const pre = box.querySelector("pre");
    if (!pre) return;
    const btn = document.createElement("button");
    btn.className = "copy";
    btn.type = "button";
    btn.setAttribute("aria-label", T.copy);
    btn.title = T.copy;
    btn.innerHTML = ICON_COPY + ICON_OK;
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
      btn.setAttribute("aria-label", T.copied);
      clearTimeout(btn._t);
      btn._t = setTimeout(() => { btn.classList.remove("done"); btn.setAttribute("aria-label", T.copy); }, 1600);
    });
    box.appendChild(btn);
  });

  // Segmented control: a pill slides to the chosen tab.
  document.querySelectorAll("[data-seg]").forEach((seg) => {
    const pill = seg.querySelector(".pill");
    const tabs = [...seg.querySelectorAll("button[role=tab]")];
    const place = (b, animate) => {
      if (!animate) pill.style.transition = "none";
      pill.style.left = b.offsetLeft + "px";
      pill.style.width = b.offsetWidth + "px";
      if (!animate) { pill.offsetWidth; pill.style.transition = ""; }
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

  // The product screenshot: if it is not there yet, keep the frame and say so quietly.
  document.querySelectorAll(".frame figure img").forEach((img) => {
    const miss = () => img.closest("figure").classList.add("missing");
    if (img.complete && img.naturalWidth === 0) miss();
    img.addEventListener("error", miss);
  });

  // Sidebar: highlight the section in view.
  const subs = [...document.querySelectorAll(".side .sub a")];
  if (subs.length && "IntersectionObserver" in window) {
    const map = new Map(subs.map((a) => [a.hash.slice(1), a]));
    const seen = new Set();
    const io = new IntersectionObserver((entries) => {
      entries.forEach((en) => (en.isIntersecting ? seen.add(en.target.id) : seen.delete(en.target.id)));
      const first = [...map.keys()].find((id) => seen.has(id));
      if (first) subs.forEach((a) => a.classList.toggle("on", a === map.get(first)));
    }, { rootMargin: "-80px 0px -55% 0px" });
    map.forEach((_, id) => { const el = document.getElementById(id); if (el) io.observe(el); });
  }
})();

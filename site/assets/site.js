// Shared by every page: language switch (es/en), install boxes, latest release, nav border and the cables.
(() => {
  const root = document.documentElement;
  const saved = (() => { try { return localStorage.getItem("ws-lang"); } catch { return null; } })();
  const fromUrl = new URLSearchParams(location.search).get("lang");
  let lang = fromUrl || saved || ((navigator.language || "es").toLowerCase().startsWith("es") ? "es" : "en");
  if (lang !== "es" && lang !== "en") lang = "es";

  const T = {
    es: { copy: "Copiar", copied: "Copiado", unix: (all) => `Instala la app (en macOS, en /Applications) y el comando workstudio${all ? ", más brain, OpenCue, Lumina, OpenBlocks y Spaces" : ""}.`, win: (all) => `En PowerShell. Instala la app para tu usuario y el comando workstudio${all ? ", más brain, OpenCue, Lumina, OpenBlocks y Spaces" : ""}.`, download: (ext, tag) => `Descargar ${ext} · ${tag}`, count: (n) => (n === 5 ? "Cada agente ve las herramientas de las cinco. Tocá un conector para desenchufar una app." : n ? `Cada agente ve las herramientas de ${n === 1 ? "una" : ["", "", "dos", "tres", "cuatro"][n]}. Nada más que tocar en su configuración.` : "Sin apps enchufadas, tus agentes no ven nada."), plug: (app, on) => `${on ? "Desenchufar" : "Enchufar"} ${app}`, fail: "Seleccioná y copiá" },
    en: { copy: "Copy", copied: "Copied!", unix: (all) => `Installs the app (on macOS, in /Applications) and the workstudio command${all ? ", plus brain, OpenCue, Lumina, OpenBlocks and Spaces" : ""}.`, win: (all) => `In PowerShell. Installs the app for your user and the workstudio command${all ? ", plus brain, OpenCue, Lumina, OpenBlocks and Spaces" : ""}.`, download: (ext, tag) => `Download ${ext} · ${tag}`, count: (n) => (n === 5 ? "Every agent sees the tools of all five. Click a jack to unplug an app." : n ? `Every agent sees the tools of ${["", "one", "two", "three", "four"][n]}. Nothing else to change in its settings.` : "With no apps plugged in, your agents see nothing."), plug: (app, on) => `${on ? "Unplug" : "Plug in"} ${app}`, fail: "Select and copy" },
  };
  const listeners = [];
  const setLang = (l) => {
    lang = l;
    root.lang = l;
    try { localStorage.setItem("ws-lang", l); } catch {}
    document.querySelectorAll("[data-set-lang]").forEach((b) => { b.classList.toggle("on", b.dataset.setLang === l); b.setAttribute("aria-pressed", b.dataset.setLang === l); });
    const title = document.querySelector(`meta[name="title-${l}"]`);
    if (title) document.title = title.content;
    listeners.forEach((f) => f());
  };
  document.querySelectorAll("[data-set-lang]").forEach((b) => b.addEventListener("click", () => setLang(b.dataset.setLang)));

  // Install boxes
  const RAW = "https://raw.githubusercontent.com/Lautaro005/workstudio/main";
  const isWin = /Windows/i.test(navigator.userAgent);
  const cmds = {
    unix: (all) => `curl -fsSL ${RAW}/install.sh | sh${all ? " -s -- --all" : ""}`,
    win: (all) => `${all ? '$env:WORKSTUDIO_WITH="brain,lumina,opencue,openblocks,spaces"; ' : ""}irm ${RAW}/install.ps1 | iex`,
  };
  document.querySelectorAll("[data-install]").forEach((box) => {
    let os = isWin ? "win" : "unix";
    const all = box.querySelector("[data-all]");
    const copy = box.querySelector("[data-copy]");
    const render = () => {
      box.querySelectorAll("[data-os]").forEach((b) => { b.classList.toggle("on", b.dataset.os === os); b.setAttribute("aria-pressed", b.dataset.os === os); });
      box.querySelector("[data-cmd]").textContent = cmds[os](all.checked);
      box.querySelector("[data-note]").textContent = T[lang][os](all.checked);
      copy.textContent = T[lang].copy;
    };
    box.querySelectorAll("[data-os]").forEach((b) => b.addEventListener("click", () => { os = b.dataset.os; render(); }));
    all.addEventListener("change", render);
    copy.addEventListener("click", async () => {
      try { await navigator.clipboard.writeText(cmds[os](all.checked)); copy.textContent = T[lang].copied; } catch { copy.textContent = T[lang].fail; }
      setTimeout(() => (copy.textContent = T[lang].copy), 1600);
    });
    listeners.push(render);
  });

  // Latest release: point the download link at the right file.
  const dl = document.querySelector("[data-download]");
  if (dl) {
    let rel = null, asset = null;
    const paint = () => {
      if (!rel) return;
      if (asset) { dl.href = asset.browser_download_url; dl.textContent = T[lang].download(asset.name.match(/\.(\w+)$/)[0], rel.tag_name); }
    };
    fetch("https://api.github.com/repos/Lautaro005/workstudio/releases/latest").then((r) => (r.ok ? r.json() : null)).then((r) => {
      if (!r) return;
      rel = r;
      const ua = navigator.userAgent;
      const pick = (re) => r.assets.find((a) => re.test(a.name));
      asset = /Windows/i.test(ua) ? pick(/x64-setup\.exe$/) : /Mac/i.test(ua) ? pick(/universal\.dmg$/) || pick(/\.dmg$/) : pick(/amd64\.AppImage$/);
      paint();
    }).catch(() => {});
    listeners.push(paint);
  }

  const nav = document.querySelector("nav.top");
  const onScroll = () => nav && nav.classList.toggle("scrolled", scrollY > 8);
  addEventListener("scroll", onScroll, { passive: true });
  onScroll();

  // The cables. Each one is a path between two jacks, measured from the page, so it follows any layout.
  // Apps plug into the server when the page opens; the server plugs into the agents as you scroll to them.
  const still = matchMedia("(prefers-reduced-motion: reduce)");
  const NS = "http://www.w3.org/2000/svg";
  const cable = (svg, color) => {
    const g = document.createElementNS(NS, "g");
    const paths = ["edge", "core"].map((c) => {
      const p = document.createElementNS(NS, "path");
      p.setAttribute("class", c);
      p.setAttribute("pathLength", "1");
      if (c === "core") p.style.stroke = color;
      return g.appendChild(p);
    });
    svg.appendChild(g);
    let shown = 1;
    // With a gap of 2 the round end of a hidden cable doesn't leave a dot at its start.
    const apply = () => paths.forEach((p) => { p.style.strokeDasharray = shown >= 1 ? "none" : `${shown} 2`; p.style.opacity = shown <= 0.001 ? 0 : 1; });
    return {
      place(a, b) {
        const dy = (b.y - a.y) * 0.55;
        paths.forEach((p) => p.setAttribute("d", `M${a.x} ${a.y}C${a.x} ${a.y + dy} ${b.x} ${b.y - dy} ${b.x} ${b.y}`));
      },
      show(v) { shown = v; apply(); },
      get shown() { return shown; },
      // Interruptible: always starts from where the cable is now.
      to(v, ms, done) {
        cancelAnimationFrame(this.raf);
        if (still.matches || !ms) { this.show(v); done?.(); return; }
        const from = shown, t0 = performance.now();
        const step = (t) => {
          const k = Math.min(1, (t - t0) / ms), e = 1 - Math.pow(1 - k, 4);
          this.show(from + (v - from) * e);
          if (k < 1) this.raf = requestAnimationFrame(step); else done?.();
        };
        this.raf = requestAnimationFrame(step);
      },
    };
  };
  const mid = (el, box) => { const r = el.getBoundingClientRect(); return { x: r.left + r.width / 2 - box.left, y: r.top + r.height / 2 - box.top }; };
  const follow = (wrap, place) => { place(); new ResizeObserver(place).observe(wrap); document.fonts?.ready.then(place); listeners.push(place); };

  const board = document.querySelector("#mcp .wrap");
  if (board) {
    const svg = board.querySelector("svg.cables");
    const apps = [...board.querySelectorAll("[data-app]")].map((jack) => {
      const id = jack.dataset.app;
      return { id, jack, into: board.querySelector(`[data-in="${id}"]`), tool: board.querySelector(`[data-tool="${id}"]`), on: true, line: cable(svg, `var(--${id})`) };
    });
    const outs = [...board.querySelectorAll("[data-out]")], ends = [...board.querySelectorAll("[data-agent]")];
    const agents = outs.map((from, i) => ({ from, to: ends[i], line: cable(svg, "#fff") }));
    const count = board.querySelector("[data-count]");
    const words = () => {
      count.textContent = T[lang].count(apps.filter((a) => a.on).length);
      apps.forEach((a) => { const w = T[lang].plug(a.jack.previousElementSibling.textContent, a.on); a.jack.title = w; });
    };
    apps.forEach((a) => a.jack.addEventListener("click", () => {
      a.on = !a.on;
      a.jack.setAttribute("aria-pressed", a.on);
      a.tool.classList.toggle("out", !a.on);
      a.into.classList.toggle("out", !a.on);
      if (a.on) a.jack.classList.remove("out");
      a.line.to(a.on ? 1 : 0, a.on ? 280 : 200, () => a.jack.classList.toggle("out", !a.on));
      words();
    }));
    listeners.push(words);
    const scrub = () => {
      const h = innerHeight;
      agents.forEach((a, i) => {
        // From the block's edge at 85% of the window to its agent at 62%; the middle ones first.
        const lag = Math.abs(i - 2.5) * 0.05;
        const top = a.from.getBoundingClientRect().top;
        const v = still.matches ? 1 : Math.max(0, Math.min(1, (0.8 - lag - top / h) / 0.3));
        a.line.show(v);
        a.from.classList.toggle("out", v <= 0.001);
        a.to.classList.toggle("out", v < 0.97);
      });
    };
    follow(board, () => {
      const box = svg.getBoundingClientRect();
      apps.forEach((a) => a.line.place(mid(a.jack, box), mid(a.into, box)));
      agents.forEach((a) => a.line.place(mid(a.from, box), mid(a.to, box)));
      scrub();
    });
    let queued = false;
    addEventListener("scroll", () => { if (!queued) { queued = true; requestAnimationFrame(() => { queued = false; scrub(); }); } }, { passive: true });
    still.addEventListener("change", scrub);
    if (!still.matches && scrollY < 40) {
      apps.forEach((a, i) => {
        a.line.show(0);
        a.into.classList.add("out");
        setTimeout(() => a.line.to(1, 620, () => a.into.classList.toggle("out", !a.on)), 120 + [0, 70, 40, 130, 100][i]);
      });
    }
  }

  // The last install box: the same five cables, coming down from the top edge.
  const cta = document.querySelector(".cta .wrap");
  if (cta) {
    const svg = cta.querySelector("svg.cables");
    const ends = [...cta.querySelectorAll("[data-end]")].map((el) => ({ el, line: cable(svg, `var(--${el.dataset.end})`) }));
    follow(cta, () => {
      const box = svg.getBoundingClientRect();
      ends.forEach(({ el, line }, i) => line.place({ x: box.width * (0.04 + 0.23 * i), y: -30 }, mid(el, box)));
    });
  }

  // Docs table of contents: highlight the section in view.
  const toc = document.querySelectorAll(".toc a[href^='#']");
  if (toc.length && "IntersectionObserver" in window) {
    const map = new Map([...toc].map((a) => [a.getAttribute("href").slice(1), a]));
    const so = new IntersectionObserver((es) => es.forEach((e) => {
      if (e.isIntersecting) { toc.forEach((a) => a.classList.remove("on")); map.get(e.target.id)?.classList.add("on"); }
    }), { rootMargin: "-20% 0px -70% 0px" });
    map.forEach((_, id) => { const el = document.getElementById(id); if (el) so.observe(el); });
  }

  setLang(lang);
  window.wsLang = () => lang;
  window.wsOnLang = (f) => listeners.push(f);
})();

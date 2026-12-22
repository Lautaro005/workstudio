// Artifacts: substantial content the model writes inside <artifact id="…" type="…" title="…"> tags.
// A message is split into Markdown parts and artifact parts; an artifact still streaming in is "open".
// An artifact written with mode="patch" holds SEARCH/REPLACE blocks that change the previous version
// (the same format the Rust side reads in artifacts.rs), so a small model can fix one line without
// rewriting the whole file.

export type ArtifactType = "html" | "svg" | "markdown" | "code" | "mermaid" | "csv" | string;

export type Artifact = {
  /** Stable id the model picks; writing it again makes a new version. */
  id: string;
  type: ArtifactType;
  title: string;
  language: string;
  content: string;
  /** Still being written. */
  open: boolean;
  /** Written as a patch over the previous version. */
  patch?: boolean;
  /** SEARCH blocks of the patch that didn't match the previous version. */
  failed?: number;
  /** What the model wrote (the patch itself, for a patch), to find this version from the message. */
  raw?: string;
};

export type Part = { kind: "text"; text: string } | { kind: "artifact"; artifact: Artifact };

const attr = (tag: string, name: string) => {
  const m = new RegExp(`(?:^|\\s)${name}\\s*=\\s*"([^"]*)"`).exec(tag) ?? new RegExp(`(?:^|\\s)${name}\\s*=\\s*'([^']*)'`).exec(tag);
  return m ? m[1] : "";
};

/** Normalises the type the model wrote ("text/html", "application/vnd.ant.code", "image/svg+xml"…). */
export function normType(t: string, language: string): ArtifactType {
  const x = t.toLowerCase();
  if (x.includes("html")) return "html";
  if (x.includes("svg")) return "svg";
  if (x.includes("csv")) return "csv";
  if (x.includes("mermaid")) return "mermaid";
  if (x.includes("markdown") || x === "md" || x === "text/plain" || x === "text" || x === "document") return "markdown";
  if (x.includes("code") || language) return "code";
  return x || "markdown";
}

export function parseParts(text: string): Part[] {
  const out: Part[] = [];
  const re = /<artifact\b([^>]*)>/g;
  let last = 0;
  let m: RegExpExecArray | null;
  while ((m = re.exec(text))) {
    if (m.index > last) out.push({ kind: "text", text: text.slice(last, m.index) });
    const tag = m[1];
    const start = m.index + m[0].length;
    const end = text.indexOf("</artifact>", start);
    let body = end >= 0 ? text.slice(start, end) : text.slice(start);
    // Some models wrap the content in a code fence anyway.
    body = body.replace(/^\s*\n/, "").replace(/\n\s*$/, "");
    const fenced = /^```[\w+-]*\n([\s\S]*?)\n?```$/.exec(body.trim());
    if (fenced) body = fenced[1];
    const language = attr(tag, "language");
    const mode = attr(tag, "mode").toLowerCase();
    out.push({
      kind: "artifact",
      artifact: {
        id: attr(tag, "id") || attr(tag, "identifier") || `artifact-${out.length}`,
        type: normType(attr(tag, "type"), language),
        title: attr(tag, "title"),
        language,
        content: body,
        open: end < 0,
        patch: mode === "patch" || mode === "edit" || mode === "update",
      },
    });
    if (end < 0) {
      last = text.length;
      break;
    }
    last = end + "</artifact>".length;
    re.lastIndex = last;
  }
  if (last < text.length) {
    // Hide a tag that is still being typed ("<arti…") at the very end.
    const rest = text.slice(last).replace(/<a(r(t(i(f(a(c(t)?)?)?)?)?)?)?$/, "");
    if (rest) out.push({ kind: "text", text: rest });
  }
  return out;
}

/** The SEARCH/REPLACE pairs of a patch. */
export function patchPairs(body: string): [string, string][] {
  const lines = body.split("\n");
  const out: [string, string][] = [];
  for (let i = 0; i < lines.length; i++) {
    if (!lines[i].trimStart().startsWith("<<<<<<<")) continue;
    const search: string[] = [];
    const repl: string[] = [];
    let j = i + 1;
    while (j < lines.length && !lines[j].trimStart().startsWith("=======")) search.push(lines[j++]);
    j++;
    while (j < lines.length && !lines[j].trimStart().startsWith(">>>>>>>")) repl.push(lines[j++]);
    out.push([search.join("\n"), repl.join("\n")]);
    i = j;
  }
  return out;
}

/** Applies a patch to `base`: the new text and how many blocks didn't match. */
export function applyPatch(base: string, body: string): { text: string; failed: number } {
  let text = base;
  let failed = 0;
  for (const [search, repl] of patchPairs(body)) {
    if (!search.trim()) {
      text = (text.endsWith("\n") ? text : text + "\n") + repl;
      continue;
    }
    const at = text.indexOf(search);
    if (at >= 0) {
      text = text.slice(0, at) + repl + text.slice(at + search.length);
      continue;
    }
    // Same lines with other indentation or trailing spaces.
    const want = search.split("\n").map((l) => l.trim());
    const have = text.split("\n");
    let found = -1;
    for (let s = 0; s + want.length <= have.length && found < 0; s++) if (want.every((w, k) => have[s + k].trim() === w)) found = s;
    if (found < 0) {
      failed++;
      continue;
    }
    have.splice(found, want.length, ...repl.split("\n"));
    text = have.join("\n");
  }
  return { text, failed };
}

/**
 * Every version of every artifact in a conversation, in order. A patch becomes a full version
 * (the previous one with its changes applied), so previews and downloads always see whole files.
 */
export function collectArtifacts(texts: string[]): Map<string, Artifact[]> {
  const map = new Map<string, Artifact[]>();
  for (const t of texts) {
    for (const p of parseParts(t)) {
      if (p.kind !== "artifact") continue;
      const list = map.get(p.artifact.id) ?? [];
      const prev = list[list.length - 1];
      let a: Artifact = { ...p.artifact, raw: p.artifact.content };
      if (a.patch) {
        if (prev) {
          const r = a.open ? { text: prev.content, failed: 0 } : applyPatch(prev.content, a.content);
          a = { ...a, type: prev.type, language: prev.language, title: a.title || prev.title, content: r.text, failed: r.failed };
        } else {
          a = { ...a, failed: patchPairs(a.content).length };
        }
      } else if (!a.title && prev) a = { ...a, title: prev.title };
      list.push(a);
      map.set(a.id, list);
    }
  }
  return map;
}

export const extFor = (a: Artifact) => {
  if (a.type === "html") return "html";
  if (a.type === "svg") return "svg";
  if (a.type === "markdown") return "md";
  if (a.type === "csv") return "csv";
  if (a.type === "mermaid") return "mmd";
  const map: Record<string, string> = { python: "py", javascript: "js", typescript: "ts", rust: "rs", ruby: "rb", shell: "sh", bash: "sh", tsx: "tsx", jsx: "jsx", json: "json", yaml: "yml", go: "go", java: "java", kotlin: "kt", swift: "swift", csharp: "cs", cpp: "cpp", c: "c", sql: "sql", css: "css", html: "html" };
  return map[a.language.toLowerCase()] ?? (a.language || "txt");
};

export const fileNameFor = (a: Artifact) => `${a.id.replace(/[^\w-]+/g, "-") || "artifact"}.${extFor(a)}`;

/** Kind of artifact for grouping and icons. */
export const groupOf = (type: string): "doc" | "web" | "code" | "image" | "data" => (type === "markdown" ? "doc" : type === "html" ? "web" : type === "svg" || type === "mermaid" ? "image" : type === "csv" ? "data" : "code");

/** Splits a CSV (or TSV) into rows, with quoted fields. */
export function parseCsv(text: string): string[][] {
  const sep = !text.includes(",") && text.includes("\t") ? "\t" : text.split("\n")[0].split(";").length > text.split("\n")[0].split(",").length ? ";" : ",";
  const rows: string[][] = [];
  let row: string[] = [];
  let cell = "";
  let q = false;
  for (let i = 0; i < text.length; i++) {
    const c = text[i];
    if (q) {
      if (c === '"' && text[i + 1] === '"') (cell += '"'), i++;
      else if (c === '"') q = false;
      else cell += c;
    } else if (c === '"') q = true;
    else if (c === sep) row.push(cell), (cell = "");
    else if (c === "\n") row.push(cell), rows.push(row), (row = []), (cell = "");
    else if (c !== "\r") cell += c;
  }
  if (cell || row.length) row.push(cell), rows.push(row);
  return rows;
}

export type Issue = { kind: "error" | "warn"; text: string };

const RESERVED = new Set(["if", "for", "while", "switch", "return", "function", "typeof", "new", "alert", "confirm", "prompt", "console", "event", "this", "window", "document", "setTimeout", "setInterval", "parseInt", "parseFloat", "Number", "String", "Math", "JSON", "Array", "Object", "Date", "location", "history"]);

/**
 * Static checks of an HTML artifact for the mistakes small models make most: handlers that call
 * functions nobody defined, ids the script looks for that don't exist, data-* attributes and
 * classes meant for clicks that no script uses, scripts from blocked hosts and placeholder text.
 * Messages are in Spanish/English through `t`.
 */
export function checkHtml(html: string, t: (s: string, v?: Record<string, string | number>) => string): Issue[] {
  const out: Issue[] = [];
  let doc: Document;
  try {
    doc = new DOMParser().parseFromString(html, "text/html");
  } catch {
    return out;
  }
  const scripts = [...doc.querySelectorAll("script:not([src])")].map((s) => s.textContent ?? "").join("\n");
  const defined = (name: string) =>
    new RegExp(`(function\\s+${name}\\b|(const|let|var)\\s+${name}\\s*=|\\b${name}\\s*=\\s*(async\\s*)?(function|\\(|[\\w$]+\\s*=>)|window\\.${name}\\s*=|\\b${name}\\s*\\([^)]*\\)\\s*\\{)`).test(scripts);
  // Inline handlers calling undefined functions.
  const missing = new Set<string>();
  doc.querySelectorAll("*").forEach((el) => {
    for (const a of [...el.attributes]) {
      if (!a.name.startsWith("on")) continue;
      for (const m of a.value.matchAll(/(^|[^.\w$])([A-Za-z_$][\w$]*)\s*\(/g)) {
        const fn = m[2];
        if (!RESERVED.has(fn) && !defined(fn)) missing.add(fn);
      }
    }
  });
  missing.forEach((fn) => out.push({ kind: "error", text: t("Un botón llama a {fn}() pero el script no define esa función.", { fn }) }));
  // Ids the script looks up that aren't in the page (and the script doesn't create).
  const ids = new Set([...doc.querySelectorAll("[id]")].map((e) => e.id));
  const looked = new Set<string>();
  for (const m of scripts.matchAll(/getElementById\(\s*['"`]([^'"`$]+)['"`]\s*\)/g)) looked.add(m[1]);
  for (const m of scripts.matchAll(/querySelector\(\s*['"`]#([\w-]+)['"`]\s*\)/g)) looked.add(m[1]);
  looked.forEach((id) => {
    if (!ids.has(id) && !new RegExp(`id\\s*=\\s*\\\\?['"]${id}\\\\?['"]|\\.id\\s*=\\s*['"\`]${id}['"\`]`).test(scripts)) out.push({ kind: "error", text: t("El script busca #{id}, pero no hay ningún elemento con ese id.", { id }) });
  });
  // data-* attributes that no script reads (typical: a menu whose items are never wired).
  const dataAttrs = new Set<string>();
  doc.querySelectorAll("body *").forEach((el) => {
    for (const a of [...el.attributes]) if (a.name.startsWith("data-")) dataAttrs.add(a.name);
  });
  dataAttrs.forEach((name) => {
    const camel = name.slice(5).replace(/-([a-z])/g, (_, c) => c.toUpperCase());
    if (!scripts.includes(name) && !scripts.includes(`dataset.${camel}`) && !scripts.includes(`dataset['${camel}']`) && !scripts.includes(`dataset["${camel}"]`)) {
      const n = doc.querySelectorAll(`[${name}]`).length;
      out.push({ kind: "warn", text: t("{n} elementos tienen {name}, pero ningún script lo usa: probablemente esos clics no hacen nada.", { n, name }) });
    }
  });
  // Elements that look clickable but nothing listens to.
  if (!/addEventListener\(\s*['"]click/.test(scripts) && !/\.onclick\s*=/.test(scripts)) {
    const dead = [...doc.querySelectorAll("button:not([onclick]):not([type=submit]), [role=button]:not([onclick])")].length;
    if (dead > 0) out.push({ kind: "warn", text: t("Hay {n} botones sin onclick y el script no escucha ningún click.", { n: dead }) });
  }
  // Scripts or styles from hosts the preview blocks.
  const ok = /^https:\/\/(cdnjs\.cloudflare\.com|cdn\.jsdelivr\.net|unpkg\.com|fonts\.googleapis\.com)\//;
  doc.querySelectorAll("script[src], link[rel=stylesheet][href]").forEach((el) => {
    const src = el.getAttribute("src") ?? el.getAttribute("href") ?? "";
    if (!ok.test(src)) out.push({ kind: "warn", text: t("Carga {src}, que la vista previa bloquea (solo cdnjs, jsDelivr, unpkg y Google Fonts).", { src: src.slice(0, 80) }) });
  });
  if (/\bfetch\s*\(|XMLHttpRequest/.test(scripts)) out.push({ kind: "warn", text: t("Usa fetch/XHR: en la vista previa no hay red, así que esos datos no van a cargar.") });
  // Placeholder text instead of content.
  const body = doc.body?.textContent ?? "";
  const ph = /(aqu[ií] (ir[aá]n?|va|van|se presentar[aá]n?)|lorem ipsum|\bTODO\b|ejemplo simulado|contenido de ejemplo|placeholder|coming soon|to be added)/i.exec(body);
  if (ph) out.push({ kind: "warn", text: t("Tiene texto de relleno («{text}») en lugar del contenido real.", { text: ph[0] }) });
  return out;
}

/**
 * The script injected at the top of an HTML artifact's preview: it reports runtime errors to the
 * panel (postMessage) and gives the page an in-memory localStorage, which a sandboxed frame lacks.
 * It goes on the same line as <head> so the page's line numbers stay right.
 */
const PROBE = `<script>(function(){var k=${JSON.stringify("__wsart")};function s(m){try{parent.postMessage({__wsart:1,k:k,msg:String(m).slice(0,400)},"*")}catch(_){}}window.addEventListener("error",function(e){s((e.message||"Error")+(e.lineno?" (línea "+e.lineno+")":""))});window.addEventListener("unhandledrejection",function(e){var r=e.reason;s("Promise: "+(r&&r.message||r))});var ok=true;try{window.localStorage.getItem("x")}catch(_){ok=false}if(!ok){var mk=function(){var d={};return{getItem:function(a){return Object.prototype.hasOwnProperty.call(d,a)?d[a]:null},setItem:function(a,b){d[a]=String(b)},removeItem:function(a){delete d[a]},clear:function(){d={}},key:function(i){return Object.keys(d)[i]||null},get length(){return Object.keys(d).length}}};try{Object.defineProperty(window,"localStorage",{value:mk(),configurable:true});Object.defineProperty(window,"sessionStorage",{value:mk(),configurable:true})}catch(_){}}})();</script>`;

export function withProbe(html: string): string {
  const head = /<head\b[^>]*>/i.exec(html);
  if (head) return html.slice(0, head.index + head[0].length) + PROBE + html.slice(head.index + head[0].length);
  const doctype = /^\s*<!doctype[^>]*>/i.exec(html);
  if (doctype) return doctype[0] + PROBE + html.slice(doctype[0].length);
  return PROBE + html;
}

/** A standalone page for a Mermaid diagram (rendered with mermaid from jsDelivr). */
export const mermaidPage = (src: string, print = false) =>
  `<!doctype html><html><head><meta charset="utf-8"><style>body{margin:0;padding:24px;font-family:system-ui,sans-serif;display:flex;justify-content:center}</style></head><body><pre class="mermaid">${src.replace(/&/g, "&amp;").replace(/</g, "&lt;")}</pre><script src="https://cdn.jsdelivr.net/npm/mermaid@11/dist/mermaid.min.js"></script><script>mermaid.initialize({startOnLoad:true,securityLevel:"strict"});</script>${print ? `<script>window.addEventListener("load",function(){setTimeout(function(){window.print()},1200)})</script>` : ""}</body></html>`;

/** A printable page (for "Download as PDF": the browser's print dialog saves it). */
export const printPage = (title: string, bodyHtml: string) =>
  `<!doctype html><html><head><meta charset="utf-8"><title>${title.replace(/</g, "&lt;")}</title><style>
body{font:15px/1.6 -apple-system,BlinkMacSystemFont,"Segoe UI",Roboto,sans-serif;color:#1c1917;max-width:760px;margin:40px auto;padding:0 24px}
h1,h2,h3{line-height:1.25;margin:1.4em 0 .5em}h1{font-size:26px}h2{font-size:20px}h3{font-size:16px}
table{border-collapse:collapse;width:100%;margin:12px 0}th,td{border:1px solid #d6d3d1;padding:6px 9px;text-align:left;vertical-align:top}th{background:#f5f5f4}
pre{background:#f5f5f4;padding:12px;border-radius:8px;white-space:pre-wrap;font:12.5px/1.5 ui-monospace,Menlo,monospace}code{font-family:ui-monospace,Menlo,monospace}
blockquote{border-left:3px solid #d6d3d1;margin:0;padding-left:14px;color:#57534e}img,svg{max-width:100%}.md-copy{display:none}
@media print{body{margin:0;max-width:none}a{color:inherit}}
</style></head><body>${bodyHtml}<script>window.addEventListener("load",function(){setTimeout(function(){window.print()},350)})</script></body></html>`;

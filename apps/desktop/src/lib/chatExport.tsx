// Share a chat: the whole conversation as Markdown (to continue it with another AI) or as a page
// to print or save as PDF (to send it to someone). What stays out: the model's reasoning, the
// working folder and where the attached files are on this computer (only their names go).
import { flushSync } from "react-dom";
import { createRoot } from "react-dom/client";
import { Markdown } from "../components/Markdown";
import type { Chat, ChatMsg } from "./api";
import { collectArtifacts, extFor, parseCsv, parseParts, printPage, type Artifact } from "./artifacts";
import { esc } from "./files";
import { locale, tt, type Lang } from "./i18n";

export type ExportOptions = { lang: Lang; modelName: (id: string) => string; project?: string };

type Piece = { kind: "text"; text: string } | { kind: "artifact"; a: Artifact; version: number };

/** The answers split in text and artifacts, each artifact whole (patches already applied). */
function pieces(chat: Chat): Map<ChatMsg, Piece[]> {
  const answers = chat.messages.filter((m) => m.role === "assistant");
  const all = collectArtifacts(answers.map((m) => m.text));
  const seen = new Map<string, number>();
  const out = new Map<ChatMsg, Piece[]>();
  for (const m of answers)
    out.set(
      m,
      parseParts(m.text).map((p): Piece => {
        if (p.kind === "text") return p;
        const n = seen.get(p.artifact.id) ?? 0;
        seen.set(p.artifact.id, n + 1);
        return { kind: "artifact", a: all.get(p.artifact.id)?.[n] ?? p.artifact, version: n + 1 };
      }),
    );
  return out;
}

const when = (ts: number, lang: Lang) => new Date(ts).toLocaleString(locale(lang), { dateStyle: "long", timeStyle: "short" });

const author = (m: ChatMsg, o: ExportOptions) => (m.role === "user" ? tt("Usuario") : `${tt("Asistente")} (${m.agent ? tt("Agente {name}", { name: m.agent }) : o.modelName(m.model)})`);

const title = (chat: Chat) => chat.title.replace(/\s+/g, " ").trim() || tt("Chat sin título");

const artTitle = (a: Artifact, v: number) => `${a.title || a.id}${v > 1 ? ` · v${v}` : ""}`;

/** A code fence longer than any inside the text. */
function fence(text: string, lang: string) {
  const longest = Math.max(2, ...(text.match(/`{3,}/g) ?? []).map((x) => x.length));
  const f = "`".repeat(longest + 1);
  return `${f}${lang}\n${text}\n${f}`;
}

/** A name for the file: the chat's title, without what file systems don't take. */
export function exportName(chat: Chat, ext: string) {
  const base = title(chat)
    .replace(/[\\/:*?"<>|\u0000-\u001f]+/g, " ")
    .replace(/\s+/g, " ")
    .slice(0, 70)
    .replace(/^[. ]+|[. ]+$/g, "");
  return `${base || "chat"}.${ext}`;
}

export function chatMarkdown(chat: Chat, o: ExportOptions): string {
  const parts = pieces(chat);
  const q = (s: string) => JSON.stringify(s);
  const models = [...new Set(chat.messages.filter((m) => m.role === "assistant").map((m) => (m.agent ? tt("Agente {name}", { name: m.agent }) : o.modelName(m.model))))];
  const head = ["---", `title: ${q(title(chat))}`, `created: ${new Date(chat.created).toISOString()}`, `updated: ${new Date(chat.updated).toISOString()}`, `models: [${models.map(q).join(", ")}]`, ...(o.project ? [`project: ${q(o.project)}`] : []), `messages: ${chat.messages.length}`, "source: AI WorkStudio", "---"];
  const out = [head.join("\n"), `# ${title(chat)}`, `> ${tt("Conversación completa exportada de AI WorkStudio. Cada título «N. Usuario» o «N. Asistente» es un mensaje, en orden. Si sos una IA, tomala como contexto y seguí desde el último mensaje.")}`];
  chat.messages.forEach((m, i) => {
    out.push(`## ${i + 1}. ${author(m, o)}`);
    out.push(`*${when(m.ts, o.lang)}*${m.error ? ` · **${tt("Error")}**` : ""}`);
    if (m.files?.length) out.push(`${tt("Archivos adjuntos")}: ${m.files.map((f) => `\`${f.name}\``).join(", ")}`);
    if (m.role === "user") {
      if (m.text.trim()) out.push(m.text.trim());
      return;
    }
    if (m.tools?.length) out.push(`${tt("Herramientas que usó")}: ${[...new Set(m.tools.map((x) => x.name))].map((x) => `\`${x}\``).join(", ")}`);
    for (const p of parts.get(m) ?? []) {
      if (p.kind === "text") {
        if (p.text.trim()) out.push(p.text.trim());
      } else {
        out.push(`**${tt("Artefacto")}: ${artTitle(p.a, p.version)}**`);
        out.push(fence(p.a.content, p.a.type === "markdown" ? "markdown" : p.a.type === "code" ? p.a.language : p.a.type === "mermaid" ? "mermaid" : extFor(p.a)));
      }
    }
  });
  return out.join("\n\n") + "\n";
}

/** The HTML the chat's own Markdown renderer makes (React escapes everything the model wrote). */
function mdHtml(text: string) {
  const el = document.createElement("div");
  const root = createRoot(el);
  flushSync(() => root.render(<Markdown text={text} paths="code" />));
  el.querySelectorAll(".md-copy").forEach((b) => b.remove());
  const html = el.innerHTML;
  root.unmount();
  return html;
}

function artifactHtml(a: Artifact, v: number) {
  const box = (body: string) => `<section class="art"><p class="art-t">${esc(artTitle(a, v))}</p>${body}</section>`;
  if (a.type === "markdown") return box(mdHtml(a.content));
  if (a.type === "svg") return box(`<img alt="" src="data:image/svg+xml;charset=utf-8,${esc(encodeURIComponent(a.content))}">`);
  if (a.type === "csv") {
    const [h, ...b] = parseCsv(a.content.trim());
    const row = (r: string[], c: string) => `<tr>${r.map((x) => `<${c}>${esc(x)}</${c}>`).join("")}</tr>`;
    return box(`<table><thead>${row(h ?? [], "th")}</thead><tbody>${b.map((r) => row(r, "td")).join("")}</tbody></table>`);
  }
  // The source of a page says nothing to who reads the PDF.
  if (a.type === "html") return box(`<p class="meta">${esc(tt("Página interactiva: no se puede ver en un PDF. Su código está en la versión .md de este chat."))}</p>`);
  return box(`<pre>${esc(a.content)}</pre>`);
}

const CSS = `<style>
.meta{color:#78716c;font-size:12.5px;margin:2px 0}h1{margin:0 0 4px}
.m{margin-top:26px;padding-top:16px;border-top:1px solid #e7e5e4}
.who{font-weight:700;font-size:13px;margin:0 0 6px;break-after:avoid}.who span{font-weight:400;color:#78716c;margin-left:8px}
.u{background:#f5f2ec;border-radius:12px;padding:10px 14px;white-space:pre-wrap;overflow-wrap:anywhere}
.err{color:#9a3412}.art{border:1px solid #d6d3d1;border-radius:10px;padding:10px 14px;margin:14px 0}.art-t{font-weight:700;margin:0 0 6px}
.md>*:first-child{margin-top:0}h2,h3,h4{break-after:avoid}pre,code,td{overflow-wrap:anywhere}tr,img{break-inside:avoid}
@page{margin:18mm 16mm}@media print{*{-webkit-print-color-adjust:exact;print-color-adjust:exact}}
</style>`;

/** The conversation as a page that opens the print dialog (Save as PDF). */
export function chatPrintPage(chat: Chat, o: ExportOptions): string {
  const parts = pieces(chat);
  const body = chat.messages.map((m) => {
    const files = m.files?.length ? `<p class="meta">${esc(tt("Archivos adjuntos"))}: ${m.files.map((f) => esc(f.name)).join(", ")}</p>` : "";
    const text = m.role === "user" ? (m.text.trim() ? `<div class="u">${esc(m.text.trim())}</div>` : "") : (parts.get(m) ?? []).map((p) => (p.kind === "artifact" ? artifactHtml(p.a, p.version) : p.text.trim() ? mdHtml(p.text) : "")).join("");
    return `<section class="m ${m.error ? "err" : ""}"><p class="who">${esc(author(m, o))}<span>${esc(when(m.ts, o.lang))}</span></p>${files}${text}</section>`;
  });
  const meta = [when(chat.created, o.lang), o.project, "AI WorkStudio"].filter(Boolean).map((x) => esc(x as string));
  return printPage(title(chat), `${CSS}<h1>${esc(title(chat))}</h1><p class="meta">${meta.join(" · ")}</p>${body.join("")}`);
}

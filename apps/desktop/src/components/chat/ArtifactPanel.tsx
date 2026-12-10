// The artifact panel next to the conversation: the list of this chat's artifacts, or one of them with
// preview or code, versions, problems found (with a button to ask the model to fix them), copy,
// download (also as PDF) and open. HTML runs in a sandboxed frame served by WorkStudio's own `wsart:`
// protocol (with its own CSP), never inside the app's page.
import { useEffect, useMemo, useRef, useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import { save as saveDialog } from "@tauri-apps/plugin-dialog";
import { ArrowLeft, BookOpen, Browser, Check, ChevronDown, Code, Copy, Download, Eye, ExternalLink, ImageIc, Loader2, Printer, Shapes, Table, Warning, Wand, X } from "../icons";
import { Markdown } from "../Markdown";
import { call, inTauri } from "../../lib/api";
import { checkHtml, fileNameFor, groupOf, mermaidPage, parseCsv, printPage, withProbe, type Artifact, type Issue } from "../../lib/artifacts";
import { useT } from "../../lib/i18n";
import { useStore } from "../../lib/store";
import { usePopover } from "../ui";

function HtmlFrame({ html, frameRef }: { html: string; frameRef?: React.RefObject<HTMLIFrameElement | null> }) {
  const [src, setSrc] = useState("");
  const page = useMemo(() => withProbe(html), [html]);
  useEffect(() => {
    if (!inTauri) return;
    let live = true;
    call<string>("artifact_put", { html: page }).then((key) => live && setSrc(convertFileSrc(key, "wsart")));
    return () => {
      live = false;
    };
  }, [page]);
  if (!inTauri) return <iframe ref={frameRef} className="artifact-frame" title="artifact" sandbox="allow-scripts allow-forms allow-modals allow-popups" srcDoc={page} />;
  if (!src) return <div className="placeholder"><Loader2 className="spin" /></div>;
  return <iframe ref={frameRef} className="artifact-frame" title="artifact" sandbox="allow-scripts allow-forms allow-modals allow-popups allow-downloads" src={src} />;
}

function CodeView({ text }: { text: string }) {
  const lines = text.split("\n");
  return (
    <pre className="artifact-code">
      <code>
        {lines.map((l, i) => (
          <div key={i} className="ln">
            <span className="ln-n">{i + 1}</span>
            <span className="ln-t">{l || " "}</span>
          </div>
        ))}
      </code>
    </pre>
  );
}

function CsvView({ text }: { text: string }) {
  const rows = useMemo(() => parseCsv(text.trim()), [text]);
  if (!rows.length) return null;
  const [head, ...body] = rows;
  return (
    <div className="artifact-table">
      <table>
        <thead>
          <tr>
            {head.map((c, i) => (
              <th key={i}>{c}</th>
            ))}
          </tr>
        </thead>
        <tbody>
          {body.map((r, i) => (
            <tr key={i}>
              {r.map((c, k) => (
                <td key={k}>{c}</td>
              ))}
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

const esc = (s: string) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");

export const artifactIcon = (type: string) => {
  const g = groupOf(type);
  return g === "doc" ? BookOpen : g === "web" ? Browser : g === "image" ? ImageIc : g === "data" ? Table : Code;
};

export function useKindLabel() {
  const t = useT();
  return (type: string, language = "") =>
    type === "html" ? t("Página") : type === "markdown" ? t("Documento") : type === "svg" ? t("Imagen") : type === "mermaid" ? t("Diagrama") : type === "csv" ? t("Tabla") : language || t("Código");
}

/** The artifacts of this conversation, newest first. */
export function ArtifactList({ items, onPick, onClose }: { items: Artifact[][]; onPick: (id: string) => void; onClose: () => void }) {
  const t = useT();
  const kind = useKindLabel();
  const list = [...items].reverse();
  return (
    <aside className="artifact-panel" aria-label={t("Artefactos")}>
      <div className="artifact-head">
        <Shapes className="head-ic" />
        <div className="artifact-title">
          <b>{t("Artefactos de este chat")}</b>
          <span className="tiny muted">{list.length === 1 ? t("1 artefacto") : t("{n} artefactos", { n: list.length })}</span>
        </div>
        <button className="icon-btn sm" title={t("Cerrar")} aria-label={t("Cerrar")} onClick={onClose}>
          <X />
        </button>
      </div>
      <div className="artifact-body art-list">
        {list.length === 0 && <div className="empty small">{t("Todavía no hay artefactos. Pedile al modelo un documento, una página, código o un diagrama.")}</div>}
        {list.map((vs) => {
          const a = vs[vs.length - 1];
          const I = artifactIcon(a.type);
          return (
            <button key={a.id} className="art-row" onClick={() => onPick(a.id)}>
              <span className="artifact-ic">
                <I />
              </span>
              <span className="artifact-txt">
                <b>{a.title || a.id}</b>
                <span>
                  {kind(a.type, a.language)}
                  {vs.length > 1 ? ` · v${vs.length}` : ""}
                </span>
              </span>
            </button>
          );
        })}
      </div>
    </aside>
  );
}

export function ArtifactPanel({
  versions,
  index,
  onIndex,
  onClose,
  onBack,
  onFix,
}: {
  versions: Artifact[];
  index: number;
  onIndex: (i: number) => void;
  onClose: () => void;
  /** Back to the list of this chat's artifacts. */
  onBack?: () => void;
  /** Asks the model to fix the problems found (unset while it answers). */
  onFix?: (text: string) => void;
}) {
  const t = useT();
  const kind = useKindLabel();
  const toast = useStore((s) => s.toast);
  const a = versions[Math.min(index, versions.length - 1)];
  const previewable = a.type !== "code";
  const [tab, setTab] = useState<"preview" | "code">(previewable ? "preview" : "code");
  const [copied, setCopied] = useState(false);
  const [runtime, setRuntime] = useState<string[]>([]);
  const [showIssues, setShowIssues] = useState(false);
  const docRef = useRef<HTMLDivElement>(null);
  const frameRef = useRef<HTMLIFrameElement | null>(null);
  const dl = usePopover();
  useEffect(() => {
    setTab(a.type !== "code" ? "preview" : "code");
  }, [a.id, a.type]);
  useEffect(() => {
    setRuntime([]);
  }, [a.content]);
  // Errors the page reports from its frame.
  useEffect(() => {
    const h = (e: MessageEvent) => {
      const d = e.data as { __wsart?: number; msg?: string } | null;
      if (!d || d.__wsart !== 1 || !d.msg) return;
      if (frameRef.current && e.source && e.source !== frameRef.current.contentWindow) return;
      setRuntime((r) => (r.includes(d.msg!) || r.length > 12 ? r : [...r, d.msg!]));
    };
    window.addEventListener("message", h);
    return () => window.removeEventListener("message", h);
  }, []);
  const svgUrl = useMemo(() => (a.type === "svg" ? `data:image/svg+xml;charset=utf-8,${encodeURIComponent(a.content)}` : ""), [a.type, a.content]);
  const mermaidHtml = useMemo(() => (a.type === "mermaid" ? mermaidPage(a.content) : ""), [a.type, a.content]);

  const issues: Issue[] = useMemo(() => {
    if (a.open) return [];
    const out: Issue[] = [];
    if (a.failed) out.push({ kind: "error", text: a.failed === 1 ? t("Un cambio no se pudo aplicar: el texto a buscar no coincide con la versión anterior.") : t("{n} cambios no se pudieron aplicar: el texto a buscar no coincide con la versión anterior.", { n: a.failed }) });
    if (a.type === "html") out.push(...checkHtml(a.content, t));
    return out;
  }, [a.content, a.type, a.open, a.failed, t]);
  const all: Issue[] = [...runtime.map((r) => ({ kind: "error" as const, text: t("Error al ejecutar: {msg}", { msg: r }) })), ...issues];
  const hasErr = all.some((i) => i.kind === "error");

  const fix = () => {
    if (!onFix) return;
    const lines = all.map((i) => `- ${i.text}`).join("\n");
    onFix(
      t("El artefacto «{title}» (id {id}, v{v}) tiene estos problemas:\n{lines}\n\nArreglalos todos. Buscá la causa en la versión actual, corregila con un parche (mode=\"patch\") o reescribilo entero si hace falta, y revisá que cada botón y cada modo funcionen con contenido real.", {
        title: a.title || a.id,
        id: a.id,
        v: Math.min(index, versions.length - 1) + 1,
        lines,
      }),
    );
  };

  const copy = async () => {
    try {
      await navigator.clipboard.writeText(a.content);
      setCopied(true);
      setTimeout(() => setCopied(false), 1300);
    } catch {
      toast(t("No pude copiar al portapapeles"), "error");
    }
  };
  const saveAs = async (name: string, content: string) => {
    if (!inTauri) {
      const url = URL.createObjectURL(new Blob([content], { type: "text/plain" }));
      const el = document.createElement("a");
      el.href = url;
      el.download = name;
      el.click();
      URL.revokeObjectURL(url);
      return;
    }
    const path = await saveDialog({ defaultPath: name });
    if (!path) return;
    try {
      await call("artifact_save", { path, content });
      toast(t("Guardado en {path}", { path }), "success");
    } catch (e) {
      toast(String(e), "error");
    }
  };
  const openPage = async (name: string, html: string) => {
    if (!inTauri) {
      const w = window.open(URL.createObjectURL(new Blob([html], { type: "text/html" })), "_blank");
      if (!w) toast(t("El navegador bloqueó la ventana"), "error");
      return;
    }
    try {
      await call("artifact_open", { name, content: html });
    } catch (e) {
      toast(String(e), "error");
    }
  };
  const base = fileNameFor(a).replace(/\.[^.]+$/, "");
  /** The artifact as a page that opens the print dialog (Save as PDF). */
  const printable = () => {
    const title = a.title || a.id;
    if (a.type === "html") {
      const script = `<script>window.addEventListener("load",function(){setTimeout(function(){window.print()},500)})</script>`;
      return /<\/body>/i.test(a.content) ? a.content.replace(/<\/body>/i, `${script}</body>`) : a.content + script;
    }
    if (a.type === "mermaid") return mermaidPage(a.content, true);
    if (a.type === "markdown") return printPage(title, `<h1>${esc(title)}</h1>` + (docRef.current?.innerHTML ?? `<pre>${esc(a.content)}</pre>`));
    if (a.type === "csv") {
      const rows = parseCsv(a.content.trim());
      const [h, ...b] = rows;
      return printPage(title, `<h1>${esc(title)}</h1><table><thead><tr>${(h ?? []).map((c) => `<th>${esc(c)}</th>`).join("")}</tr></thead><tbody>${b.map((r) => `<tr>${r.map((c) => `<td>${esc(c)}</td>`).join("")}</tr>`).join("")}</tbody></table>`);
    }
    if (a.type === "svg") return printPage(title, a.content);
    return printPage(title, `<h1>${esc(title)}</h1><pre>${esc(a.content)}</pre>`);
  };
  const asHtml = () => (a.type === "markdown" ? printPage(a.title || a.id, `<h1>${esc(a.title || a.id)}</h1>` + (docRef.current?.innerHTML ?? "")).replace(/<script>[\s\S]*?<\/script>/, "") : a.type === "mermaid" ? mermaidPage(a.content) : a.content);

  const showDoc = a.type === "markdown" && tab === "preview";
  return (
    <aside className="artifact-panel" aria-label={t("Artefacto")}>
      <div className="artifact-head">
        {onBack && (
          <button className="icon-btn sm" title={t("Todos los artefactos")} aria-label={t("Todos los artefactos")} onClick={onBack}>
            <ArrowLeft />
          </button>
        )}
        <div className="artifact-title">
          <b title={a.title}>{a.title || a.id}</b>
          <span className="tiny muted">{a.open ? t("Escribiendo…") : kind(a.type, a.language)}</span>
        </div>
        {versions.length > 1 && (
          <select className="ver-select" value={index} onChange={(e) => onIndex(Number(e.target.value))} aria-label={t("Versión")}>
            {versions.map((_, i) => (
              <option key={i} value={i}>
                v{i + 1}
              </option>
            ))}
          </select>
        )}
        {previewable && (
          <div className="seg sm">
            <button className={tab === "preview" ? "on" : ""} onClick={() => setTab("preview")} title={t("Vista")} aria-label={t("Vista")}>
              <Eye /> <span className="seg-txt">{t("Vista")}</span>
            </button>
            <button className={tab === "code" ? "on" : ""} onClick={() => setTab("code")} title={t("Código")} aria-label={t("Código")}>
              <Code /> <span className="seg-txt">{t("Código")}</span>
            </button>
          </div>
        )}
        <button className="icon-btn sm" title={t("Copiar")} aria-label={t("Copiar")} onClick={copy}>
          {copied ? <Check /> : <Copy />}
        </button>
        <div ref={dl.ref} style={{ position: "relative" }}>
          <button className="icon-btn sm dl-btn" title={t("Descargar")} aria-label={t("Descargar")} onClick={() => dl.setOpen(!dl.open)} disabled={a.open}>
            <Download />
            <ChevronDown size={11} />
          </button>
          {dl.open && (
            <div className="popover menu" style={{ right: 0, top: 34, minWidth: 230 }}>
              <button className="menu-item" onClick={() => (dl.setOpen(false), saveAs(fileNameFor(a), a.content))}>
                <Download /> {t("Archivo ({ext})", { ext: fileNameFor(a).split(".").pop() ?? "" })}
              </button>
              <button className="menu-item" onClick={() => (dl.setOpen(false), openPage(`${base}-pdf.html`, printable()))} title={t("Se abre en el navegador con el diálogo de impresión: elegí «Guardar como PDF».")}>
                <Printer /> {t("PDF (imprimir)")}
              </button>
              {(a.type === "markdown" || a.type === "mermaid") && (
                <button className="menu-item" onClick={() => (dl.setOpen(false), saveAs(`${base}.html`, asHtml()))}>
                  <Browser /> {t("Página web (.html)")}
                </button>
              )}
            </div>
          )}
        </div>
        {(a.type === "html" || a.type === "mermaid") && (
          <button className="icon-btn sm" title={t("Abrir en el navegador")} aria-label={t("Abrir en el navegador")} onClick={() => openPage(`${base}.html`, a.type === "html" ? a.content : mermaidHtml)} disabled={a.open}>
            <ExternalLink />
          </button>
        )}
        <button className="icon-btn sm" title={t("Cerrar")} aria-label={t("Cerrar")} onClick={onClose}>
          <X />
        </button>
      </div>
      {all.length > 0 && (
        <div className={`art-issues ${hasErr ? "err" : ""}`}>
          <button className="art-issues-sum" onClick={() => setShowIssues(!showIssues)} aria-expanded={showIssues}>
            <Warning /> {all.length === 1 ? t("1 problema detectado") : t("{n} problemas detectados", { n: all.length })}
            <ChevronDown size={12} />
          </button>
          {onFix && (
            <button className="btn sm" onClick={fix} title={t("Le manda los problemas al modelo para que los arregle")}>
              <Wand /> {t("Pedir que lo arregle")}
            </button>
          )}
          {showIssues && (
            <ul>
              {all.map((i, k) => (
                <li key={k} className={i.kind}>
                  {i.text}
                </li>
              ))}
            </ul>
          )}
        </div>
      )}
      <div className="artifact-body">
        {tab === "code" || a.type === "code" ? (
          <CodeView text={a.content} />
        ) : a.type === "html" ? (
          a.open ? <CodeView text={a.content} /> : <HtmlFrame html={a.content} frameRef={frameRef} />
        ) : a.type === "mermaid" ? (
          a.open ? <CodeView text={a.content} /> : <HtmlFrame html={mermaidHtml} frameRef={frameRef} />
        ) : a.type === "svg" ? (
          a.open ? <CodeView text={a.content} /> : <div className="artifact-svg"><img src={svgUrl} alt={a.title} /></div>
        ) : a.type === "csv" ? (
          <CsvView text={a.content} />
        ) : null}
        {/* The document stays mounted (hidden in code view) so "PDF" can print what it shows. */}
        {a.type === "markdown" && (
          <div className="artifact-doc" ref={docRef} style={showDoc ? undefined : { display: "none" }}>
            <Markdown text={a.content} />
          </div>
        )}
      </div>
    </aside>
  );
}

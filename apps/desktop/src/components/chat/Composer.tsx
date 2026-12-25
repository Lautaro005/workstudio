// The message box, in the style of Claude's: files, the working folder, skills and the @agent go
// in chips above the text; "+" adds files, a folder, skills or an OpenCue agent; "/" picks a skill
// and "@" an agent as you type; the pills turn brain, Lumina and the web on; the model sits on
// the right next to Send.
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { ArrowUp, AtSign, Bot, Brain, Check, ChevronDown, ChevronRight, Folder, FolderPlus, Globe, Lock, Notebook, Shapes, Paperclip, Pencil, Plus, Square, Zap, Settings as Gear, Mic, Waveform } from "../icons";
import { call, inTauri, type Attachment, type ChatModel, type OpenCueAgent, type Skill, type Usage } from "../../lib/api";
import { useLang, useT } from "../../lib/i18n";
import { speechErrorHint, speechLang, useSpeech } from "../../lib/speech";
import { useStore } from "../../lib/store";
import { BrandImg, Glyph, usePopover } from "../ui";
import { filterSkills, GroupedSkills, SearchInput } from "../skills";
import { FileChip, GROUP_LOOK } from "./Message";

export type Draft = { text: string; files: Attachment[]; skills: string[]; folder: string; mode: string; agent: string };
export const emptyDraft = (): Draft => ({ text: "", files: [], skills: [], folder: "", mode: "read", agent: "" });

export type Pill = { id: string; label: string; icon: typeof Brain; tone: string; app?: string; hint: string };
export const PILLS: Pill[] = [
  { id: "brain", label: "brain", icon: Brain, tone: "clay", app: "brain", hint: "Tu memoria y tus notas" },
  { id: "lumina", label: "Lumina", icon: Waveform, tone: "mustard", app: "lumina", hint: "Tus reuniones y archivos" },
  { id: "openblocks", label: "OpenBlocks", icon: Notebook, tone: "ink", app: "openblocks", hint: "Tus páginas de notas" },
  { id: "spaces", label: "Spaces", icon: Shapes, tone: "olive", app: "spaces", hint: "Crear, probar y usar mini apps" },
  { id: "web", label: "Web", icon: Globe, tone: "olive", hint: "Buscar y leer en internet" },
];

/** A tool's own logo (the app's icon), or its glyph for the web. */
export function PillIcon({ p, size = 15 }: { p: Pill; size?: number }) {
  if (p.app) return <BrandImg name={p.app} className="pill-brand" />;
  const I = p.icon;
  return <I size={size} />;
}

/** Tokens in short: 12345 → "12k", 8192 → "8.2k", 1048576 → "1M". */
export const kTokens = (n: number) => (n >= 1_000_000 ? +(n / 1_000_000).toFixed(1) + "M" : n >= 10_000 ? Math.round(n / 1000) + "k" : (n / 1000).toFixed(1) + "k");

/** What can take up the context: its name and what it covers. */
const CTX_PARTS: Record<string, [string, string]> = {
  messages: ["Mensajes", "Lo que se dijo en este chat, con tu último mensaje"],
  files: ["Archivos", "Los que adjuntaste y los del proyecto"],
  artifacts: ["Artefactos", "La versión actual de cada uno"],
  summary: ["Resumen", "Los mensajes viejos, ya resumidos"],
  tools: ["Herramientas", "Las de las apps y la web que tenés prendidas"],
  cli: ["Claude Code y herramientas", "Las instrucciones propias de Claude Code y las herramientas"],
  skills: ["Skills", "Las prendidas y la lista de las disponibles"],
  instructions: ["Instrucciones", "Cómo responder, tus preferencias y las del proyecto"],
};
const CLI_NAME: Record<string, string> = { claude: "Claude Code", codex: "Codex", gemini: "Gemini" };

/** How full the model's context is. A click opens what takes it up, what is kept for the answer,
 * what is free and when the conversation gets summarized (autocompact). */
export function ContextMeter({ usage, kind }: { usage: Usage; kind: string }) {
  const t = useT();
  const pop = usePopover();
  const btn = useRef<HTMLButtonElement>(null);
  const place = useMenuPlace(pop.open, btn, true, 296);
  const { used, window, auto, real } = usage;
  const pct = Math.max(0, Math.min(1, used / Math.max(1, window)));
  const r = 6.5;
  const c = 2 * Math.PI * r;
  // Older chats saved no threshold: a local model's is the window minus the room for the answer.
  const at = auto ?? window - Math.min(8192, Math.max(768, Math.floor(window / 5)));
  const level = pct > 0.85 ? "high" : pct > 0.6 ? "mid" : "low";
  const share = (n: number) => {
    const p = (n / Math.max(1, window)) * 100;
    return p > 0 && p < 1 ? "<1%" : `${Math.round(p)}%`;
  };
  const label = t("Contexto: {u} de {w} tokens ({p}%)", { u: kTokens(used), w: kTokens(window), p: Math.round(pct * 100) });
  const parts = Object.entries(usage.parts ?? {})
    .filter(([k, n]) => n > 0 && CTX_PARTS[k])
    .sort((a, b) => b[1] - a[1]);
  const reserve = at > 0 ? Math.max(0, Math.min(window - used, window - at)) : 0;
  const free = Math.max(0, window - used - reserve);
  // Past the window (a message that didn't fit), the bar is the message.
  const width = (n: number) => `${(n / Math.max(window, used, 1)) * 100}%`;
  const row = (key: string, name: string, n: number, hint?: string) => (
    <li key={key} title={hint}>
      <i className={`ctx-dot ctx-${key}`} />
      <span className="ctx-name">{name}</span>
      <span className="ctx-n">{kTokens(n)}</span>
      <span className="ctx-p">{share(n)}</span>
    </li>
  );
  return (
    <div className={`ctx-meter ${level}`} ref={pop.ref}>
      <button ref={btn} type="button" className="ctx-btn" onClick={() => pop.setOpen(!pop.open)} aria-label={label} aria-haspopup="dialog" aria-expanded={pop.open} title={pop.open ? undefined : label}>
        <svg width="18" height="18" viewBox="0 0 16 16" aria-hidden="true">
          <circle cx="8" cy="8" r={r} className="ctx-meter-track" />
          <circle cx="8" cy="8" r={r} className="ctx-meter-fill" strokeDasharray={`${c * pct} ${c}`} transform="rotate(-90 8 8)" />
        </svg>
      </button>
      {pop.open && (
        <div className="popover ctx-pop" style={place} role="dialog" aria-label={t("En qué se usa el contexto")}>
          <div className="ctx-pop-head">
            <b>{t("Contexto")}</b>
            <span>{t("{u} de {w} tokens", { u: kTokens(used), w: kTokens(window) })}</span>
            <b className="ctx-pop-pct">{Math.round((used / Math.max(1, window)) * 100)}%</b>
          </div>
          <div className="ctx-bar" aria-hidden="true">
            {parts.length > 0 ? parts.map(([k, n]) => <span key={k} className={`ctx-${k}`} style={{ width: width(n) }} />) : <span className="ctx-messages" style={{ width: width(used) }} />}
            {reserve > 0 && <span className="ctx-reserve" style={{ width: width(reserve) }} />}
          </div>
          <ul className="ctx-list">
            {parts.length > 0 ? parts.map(([k, n]) => row(k, t(CTX_PARTS[k][0]), n, t(CTX_PARTS[k][1]))) : row("messages", t("Usado"), used)}
            {reserve > 0 && row("reserve", t("Reservado para la respuesta"), reserve)}
            {row("free", t("Libre"), free)}
          </ul>
          <p className="ctx-pop-info">
            {at > 0
              ? t("Al pasar {a} tokens resumo los mensajes más viejos para seguir. Lo reciente y los artefactos quedan enteros.", { a: kTokens(at) })
              : t("{name} maneja su propio contexto. En chats muy largos le mando la parte más reciente.", { name: CLI_NAME[kind] ?? kind })}{" "}
            {parts.length === 0
              ? t("El detalle aparece con tu próximo mensaje.")
              : real
                ? t("El total lo informa Claude Code; el reparto es estimado.")
                : kind === "codex" || kind === "gemini"
                  ? t("Es una estimación y no incluye lo que {name} suma por su cuenta.", { name: CLI_NAME[kind] })
                  : t("Es una estimación.")}
          </p>
        </div>
      )}
    </div>
  );
}

const baseName = (p: string) => p.replace(/[\\/]+$/, "").split(/[\\/]/).pop() || p;

/** Where a menu opened from `btn` goes: fixed on the screen (so no scrolling box or floating
 * window clips it or grows a scrollbar), on the side with more room (`up` only breaks a tie) and
 * never taller than that room. Follows the button when the page scrolls or the window resizes. */
export function useMenuPlace(open: boolean, btn: React.RefObject<HTMLElement | null>, up = true, width = 300): React.CSSProperties | undefined {
  const [style, setStyle] = useState<React.CSSProperties>();
  useLayoutEffect(() => {
    if (!open) return setStyle(undefined);
    const calc = () => {
      const r = btn.current?.getBoundingClientRect();
      if (!r) return;
      const gap = 6;
      const margin = 10;
      const below = window.innerHeight - r.bottom - gap - margin;
      const above = r.top - gap - margin;
      const goUp = up ? above >= 380 || above > below : below < 380 && above > below;
      const room = Math.max(140, goUp ? above : below);
      const w = Math.min(width, window.innerWidth - 2 * margin);
      // Right-aligned with the button when it is on the right half, else left-aligned.
      const left = r.left + r.width / 2 > window.innerWidth / 2 ? Math.max(margin, r.right - w) : Math.min(r.left, window.innerWidth - w - margin);
      setStyle({ position: "fixed", left, width: w, right: "auto", maxHeight: Math.min(460, room), ...(goUp ? { bottom: window.innerHeight - r.top + gap, top: "auto" } : { top: r.bottom + gap, bottom: "auto" }) });
    };
    calc();
    window.addEventListener("resize", calc);
    window.addEventListener("scroll", calc, true);
    return () => {
      window.removeEventListener("resize", calc);
      window.removeEventListener("scroll", calc, true);
    };
  }, [open, btn, up, width]);
  return style;
}

export function ModelPicker({ models, value, onChange, loading, up = true }: { models: ChatModel[]; value: string; onChange: (id: string) => void; loading: boolean; up?: boolean }) {
  const pop = usePopover();
  const t = useT();
  const cur = models.find((m) => m.id === value);
  const groups = [...new Set(models.map((m) => m.group))];
  const look = GROUP_LOOK[cur?.group ?? ""] ?? ["box", "ink"];
  const btn = useRef<HTMLButtonElement>(null);
  const place = useMenuPlace(pop.open, btn, up);
  return (
    <div ref={pop.ref} style={{ position: "relative" }}>
      <button ref={btn} type="button" className="model-btn" onClick={() => pop.setOpen(!pop.open)} aria-haspopup="listbox" aria-expanded={pop.open}>
        {cur ? <Glyph icon={look[0]} color={look[1]} className="xs" /> : <Bot size={15} />}
        <span>{cur ? (cur.group === "OpenCue" ? t("Agente {name}", { name: cur.name }) : cur.name) : loading ? t("Buscando modelos…") : t("Elegí un modelo")}</span>
        <ChevronDown size={14} />
      </button>
      {pop.open && (
        <div className="popover menu model-menu" role="listbox" style={place}>
          {models.length === 0 && <div className="menu-label">{loading ? t("Buscando modelos…") : t("No encontré modelos. Instalá Claude Code, Codex, Gemini u Ollama.")}</div>}
          {groups.map((g) => (
            <div key={g}>
              <div className="menu-label">{g === "OpenCue" ? t("Agentes de OpenCue") : g}</div>
              {models
                .filter((m) => m.group === g)
                .map((m) => {
                  const l = GROUP_LOOK[m.group] ?? ["box", "ink"];
                  return (
                    <button key={m.id} role="option" aria-selected={m.id === value} className={`menu-item ${m.id === value ? "sel" : ""}`} onClick={() => (pop.setOpen(false), onChange(m.id))}>
                      <Glyph icon={l[0]} color={l[1]} className="xs" />
                      {m.name}
                      {!m.tools && m.group !== "OpenCue" && <span className="muted">{t("sin herramientas")}</span>}
                      {m.id === value && <Check size={14} style={{ marginLeft: m.tools || m.group === "OpenCue" ? "auto" : 6 }} />}
                    </button>
                  );
                })}
            </div>
          ))}
        </div>
      )}
    </div>
  );
}

type Suggest = { kind: "skill" | "agent"; query: string; start: number };

export function Composer({
  draft,
  setDraft,
  models,
  model,
  onModel,
  loadingModels,
  tools,
  onToggleTool,
  pillReady,
  canTools,
  skills,
  agents,
  running,
  onSend,
  onStop,
  onManageSkills,
  placeholder,
  autoFocus,
  hint,
  usage,
}: {
  draft: Draft;
  setDraft: (d: Draft | ((d: Draft) => Draft)) => void;
  models: ChatModel[];
  model: string;
  onModel: (id: string) => void;
  loadingModels: boolean;
  tools: string[];
  onToggleTool: (id: string) => void;
  pillReady: (p: Pill) => boolean;
  canTools: boolean;
  skills: Skill[];
  agents: OpenCueAgent[];
  running: boolean;
  onSend: () => void;
  onStop: () => void;
  onManageSkills: () => void;
  placeholder?: string;
  autoFocus?: boolean;
  hint?: string;
  usage?: Usage | null;
}) {
  const t = useT();
  const toast = useStore((s) => s.toast);
  const lang = useLang();
  const input = useRef<HTMLTextAreaElement>(null);
  // Dictation: what was typed before stays, the recognizer's text goes after it.
  const dictBase = useRef("");
  const speech = useSpeech(
    speechLang(lang),
    (said) => setDraft((d) => ({ ...d, text: dictBase.current + (dictBase.current && said ? " " : "") + said })),
    (code) => {
      const win = navigator.userAgent.includes("Windows");
      const mac = navigator.userAgent.includes("Mac");
      const alt = code === "unsupported" || code === "network" || code === "service-not-allowed" ? (win ? t(" En Windows probá el dictado del sistema con Win + H.") : mac ? t(" En macOS probá el dictado del sistema (tecla del micrófono o Fn dos veces).") : "") : "";
      const msg = code === "unsupported" ? t("Esta ventana no trae reconocimiento de voz del sistema.") : t(speechErrorHint(code)) || t("No pude usar el dictado ({code}).", { code });
      toast(msg + alt, "error");
    },
  );
  const toggleMic = () => {
    if (speech.listening) return speech.stop();
    dictBase.current = draft.text.trim();
    speech.start();
    input.current?.focus();
  };
  const plus = usePopover();
  const [sub, setSub] = useState<"" | "skills" | "agents">("");
  const [skillQ, setSkillQ] = useState("");
  const [sug, setSug] = useState<Suggest | null>(null);
  const [sel, setSel] = useState(0);

  useEffect(() => {
    if (autoFocus) input.current?.focus();
  }, [autoFocus]);
  useEffect(() => {
    const el = input.current;
    if (!el) return;
    el.style.height = "auto";
    el.style.height = `${Math.min(el.scrollHeight, 260)}px`;
  }, [draft.text]);
  useEffect(() => {
    const h = () => input.current?.focus();
    window.addEventListener("ws-focus-composer", h);
    return () => window.removeEventListener("ws-focus-composer", h);
  }, []);
  useEffect(() => {
    if (!plus.open) {
      setSub("");
      setSkillQ("");
    }
  }, [plus.open]);

  const addFiles = async () => {
    plus.setOpen(false);
    if (!inTauri) {
      setDraft((d) => ({ ...d, files: [...d.files, { name: "notas.md", path: "/Users/you/notas.md", kind: "text", size: 2048 }] }));
      return;
    }
    const picked = await openDialog({ multiple: true, directory: false });
    if (!picked) return;
    const paths = Array.isArray(picked) ? picked : [picked];
    const got = await call<Attachment[]>("files_inspect", { paths });
    setDraft((d) => ({ ...d, files: [...d.files, ...got.filter((g) => !d.files.some((f) => f.path === g.path))] }));
  };
  const pickFolder = async () => {
    plus.setOpen(false);
    if (!inTauri) {
      setDraft((d) => ({ ...d, folder: "~/Proyectos/demo" }));
      return;
    }
    const picked = await openDialog({ directory: true, multiple: false });
    if (typeof picked === "string") setDraft((d) => ({ ...d, folder: picked }));
  };
  const toggleSkill = (path: string) => setDraft((d) => ({ ...d, skills: d.skills.includes(path) ? d.skills.filter((s) => s !== path) : [...d.skills, path] }));

  const onPaste = async (e: React.ClipboardEvent) => {
    const items = [...e.clipboardData.items].filter((i) => i.kind === "file");
    if (!items.length) return;
    e.preventDefault();
    for (const it of items) {
      const file = it.getAsFile();
      if (!file) continue;
      if (file.size > 25_000_000) {
        toast(t("El archivo es muy grande"), "error");
        continue;
      }
      const data = await new Promise<string>((res) => {
        const r = new FileReader();
        r.onload = () => res(String(r.result));
        r.readAsDataURL(file);
      });
      try {
        const a = await call<Attachment>("files_save_blob", { name: file.name || "pegado.png", data });
        if (a) setDraft((d) => ({ ...d, files: [...d.files, a] }));
      } catch (err) {
        toast(String(err), "error");
      }
    }
  };

  // "/skill" and "@agent" as you type.
  const detect = (text: string, caret: number) => {
    const before = text.slice(0, caret);
    const m = /(^|\s)([/@])([\w.-]*)$/.exec(before);
    if (!m) return setSug(null);
    const kind = m[2] === "/" ? "skill" : "agent";
    if (kind === "agent" && !agents.length) return setSug(null);
    if (kind === "skill" && !skills.length) return setSug(null);
    setSug({ kind, query: m[3].toLowerCase(), start: caret - m[3].length - 1 });
    setSel(0);
  };
  const options =
    sug?.kind === "skill"
      ? filterSkills(skills, sug.query).slice(0, 60)
      : sug?.kind === "agent"
        ? agents.filter((a) => a.name.toLowerCase().includes(sug.query)).slice(0, 8)
        : [];
  const choose = (i: number) => {
    if (!sug) return;
    const o = options[i];
    if (!o) return;
    const caret = input.current?.selectionStart ?? draft.text.length;
    const text = (draft.text.slice(0, sug.start) + draft.text.slice(caret)).replace(/^\s+/, "");
    if (sug.kind === "skill") {
      const s = o as Skill;
      setDraft((d) => ({ ...d, text, skills: d.skills.includes(s.path) ? d.skills : [...d.skills, s.path] }));
    } else {
      setDraft((d) => ({ ...d, text, agent: (o as OpenCueAgent).name }));
    }
    setSug(null);
    setTimeout(() => input.current?.focus(), 0);
  };

  const skillName = (p: string) => skills.find((s) => s.path === p)?.name ?? baseName(p.replace(/[\\/]SKILL\.md$/, ""));
  const canSend = (!!draft.text.trim() || draft.files.length > 0) && (!!model || !!draft.agent);
  const chips = draft.files.length > 0 || !!draft.folder || draft.skills.length > 0 || !!draft.agent;

  return (
    <div className="composer-wrap">
      <div className="composer">
        {sug && options.length > 0 && (
          <div className="popover menu suggest-menu" role="listbox">
            {sug.kind === "skill" ? (
              <div className="menu-scroll">
                <GroupedSkills
                  items={options as Skill[]}
                  render={(o, i) => (
                    <button className={`menu-item ${i === sel ? "sel" : ""}`} onMouseDown={(e) => (e.preventDefault(), choose(i))} onMouseEnter={() => setSel(i)}>
                      <Zap />
                      <span className="sug-txt">
                        <b>/{o.name}</b>
                        {o.description && <span className="muted">{o.description}</span>}
                      </span>
                    </button>
                  )}
                />
              </div>
            ) : (
              <>
                <div className="menu-label">{t("Agentes de OpenCue")}</div>
                {options.map((o, i) => (
                  <button key={i} className={`menu-item ${i === sel ? "sel" : ""}`} onMouseDown={(e) => (e.preventDefault(), choose(i))} onMouseEnter={() => setSel(i)}>
                    <Glyph icon="opencue" color="olive" className="xs" />
                    <span className="sug-txt">
                      <b>@{(o as OpenCueAgent).name}</b>
                    </span>
                  </button>
                ))}
              </>
            )}
          </div>
        )}
        {chips && (
          <div className="composer-chips">
            {draft.agent && (
              <span className="tag-chip olive" title={t("El mensaje va a este agente de OpenCue")}>
                <AtSign /> {draft.agent}
                <button onClick={() => setDraft((d) => ({ ...d, agent: "" }))} aria-label={t("Quitar")}>
                  ×
                </button>
              </span>
            )}
            {draft.folder && (
              <span className="tag-chip ink folder-chip" title={draft.folder}>
                <Folder /> {baseName(draft.folder)}
                <button className="mode-toggle" onClick={() => setDraft((d) => ({ ...d, mode: d.mode === "edit" ? "read" : "edit" }))} title={draft.mode === "edit" ? t("Puede editar archivos y correr comandos. Click: solo lectura") : t("Solo lectura. Click: permitir editar")}>
                  {draft.mode === "edit" ? (
                    <>
                      <Pencil /> {t("Edita")}
                    </>
                  ) : (
                    <>
                      <Lock /> {t("Lee")}
                    </>
                  )}
                </button>
                <button onClick={() => setDraft((d) => ({ ...d, folder: "" }))} aria-label={t("Quitar")}>
                  ×
                </button>
              </span>
            )}
            {draft.skills.map((p) => (
              <span key={p} className="tag-chip mustard" title={p}>
                <Zap /> {skillName(p)}
                <button onClick={() => toggleSkill(p)} aria-label={t("Quitar")}>
                  ×
                </button>
              </span>
            ))}
            {draft.files.map((f, i) => (
              <FileChip key={f.path + i} f={f} onRemove={() => setDraft((d) => ({ ...d, files: d.files.filter((_, k) => k !== i) }))} />
            ))}
          </div>
        )}
        <textarea
          ref={input}
          rows={1}
          value={draft.text}
          placeholder={draft.agent ? t("Mensaje para {name}…", { name: draft.agent }) : (placeholder ?? t("Escribí un mensaje… (/ skills, @ agentes)"))}
          aria-label={t("Mensaje")}
          onPaste={onPaste}
          onChange={(e) => {
            setDraft((d) => ({ ...d, text: e.target.value }));
            detect(e.target.value, e.target.selectionStart ?? e.target.value.length);
          }}
          onBlur={() => setTimeout(() => setSug(null), 120)}
          onKeyDown={(e) => {
            if (sug && options.length) {
              if (e.key === "ArrowDown") return e.preventDefault(), setSel((sel + 1) % options.length);
              if (e.key === "ArrowUp") return e.preventDefault(), setSel((sel - 1 + options.length) % options.length);
              if (e.key === "Enter" || e.key === "Tab") return e.preventDefault(), choose(sel);
              if (e.key === "Escape") return e.preventDefault(), setSug(null);
            }
            if (e.key === "Backspace" && !draft.text && draft.agent) setDraft((d) => ({ ...d, agent: "" }));
            if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
              e.preventDefault();
              if (canSend && !running) (speech.cancel(), onSend());
            }
          }}
        />
        <div className="composer-bar">
          <div ref={plus.ref} className="composer-tools">
            <button type="button" className={`tool-btn ${plus.open ? "on" : ""}`} onClick={() => plus.setOpen(!plus.open)} aria-label={t("Agregar y herramientas")} title={t("Archivos, carpeta, skills, agentes y herramientas")}>
              <Plus />
            </button>
            {plus.open && (
              <div className="popover menu plus-menu">
                {sub === "" && (
                  <>
                    <button className="menu-item" onClick={addFiles}>
                      <Paperclip /> {t("Agregar archivos o fotos")}
                    </button>
                    <button className="menu-item" onClick={pickFolder}>
                      <FolderPlus /> {draft.folder ? t("Cambiar carpeta de trabajo") : t("Agregar carpeta de trabajo")}
                    </button>
                    <button className="menu-item" onClick={() => setSub("skills")}>
                      <Zap /> {t("Skills")}
                      <span className="muted" style={{ marginLeft: "auto" }}>
                        {draft.skills.length || ""}
                      </span>
                      <ChevronRight size={13} />
                    </button>
                    <button className="menu-item" onClick={() => setSub("agents")} disabled={!agents.length} title={!agents.length ? t("No encontré agentes de OpenCue") : undefined}>
                      <AtSign /> {t("Enviar a un agente de OpenCue")}
                      <ChevronRight size={13} style={{ marginLeft: "auto" }} />
                    </button>
                    <div className="menu-label">{t("Herramientas")}</div>
                    {PILLS.map((p) => {
                      const ready = pillReady(p);
                      const usable = canTools && ready && !draft.agent;
                      const on = usable && tools.includes(p.id);
                      const why = draft.agent ? t("El agente usa sus propias herramientas") : !canTools ? t("Este modelo no usa herramientas") : !ready ? t("{name} no está instalada o está fuera del servidor MCP", { name: p.label }) : t(p.hint);
                      return (
                        <button key={p.id} role="menuitemcheckbox" aria-checked={on} className={`menu-item tool-item ${usable ? "" : "off"}`} onClick={() => usable && onToggleTool(p.id)} title={why} aria-disabled={!usable}>
                          <span className="tool-ic">
                            <PillIcon p={p} />
                          </span>
                          <span className="sug-txt">
                            <b>{p.label}</b>
                            <span className="muted">{why}</span>
                          </span>
                          <span className={`switch ${on ? "on" : ""}`} aria-hidden />
                        </button>
                      );
                    })}
                  </>
                )}
                {sub === "skills" && (
                  <>
                    <button className="menu-label back" onClick={() => setSub("")}>
                      ‹ {t("Skills")}
                    </button>
                    {skills.length === 0 && <div className="menu-label">{t("Todavía no hay skills.")}</div>}
                    {skills.length > 0 && <SearchInput value={skillQ} onChange={setSkillQ} autoFocus />}
                    <div className="menu-scroll">
                      <GroupedSkills
                        items={filterSkills(skills, skillQ)}
                        render={(s) => (
                          <button className="menu-item two" onClick={() => toggleSkill(s.path)} title={s.path}>
                            <span className="check-box">{draft.skills.includes(s.path) && <Check size={12} />}</span>
                            <span className="sug-txt">
                              <b>{s.name}</b>
                              {s.description && <span className="muted">{s.description}</span>}
                            </span>
                          </button>
                        )}
                      />
                    </div>
                    <div className="menu-sep" />
                    <button className="menu-item" onClick={() => (plus.setOpen(false), onManageSkills())}>
                      <Gear /> {t("Administrar skills")}
                    </button>
                  </>
                )}
                {sub === "agents" && (
                  <>
                    <button className="menu-label back" onClick={() => setSub("")}>
                      ‹ {t("Agentes de OpenCue")}
                    </button>
                    {agents.map((a) => (
                      <button key={a.id} className={`menu-item ${draft.agent === a.name ? "sel" : ""}`} onClick={() => (plus.setOpen(false), setDraft((d) => ({ ...d, agent: d.agent === a.name ? "" : a.name })))}>
                        <Glyph icon="opencue" color="olive" className="xs" /> @{a.name}
                        {draft.agent === a.name && <Check size={14} style={{ marginLeft: "auto" }} />}
                      </button>
                    ))}
                  </>
                )}
              </div>
            )}
            {!draft.agent &&
              canTools &&
              PILLS.filter((p) => tools.includes(p.id) && pillReady(p)).map((p) => (
                <button key={p.id} type="button" className="tool-mini" onClick={() => onToggleTool(p.id)} title={t("{name} activado: tocá para apagarlo", { name: p.label })} aria-label={t("Desactivar {name}", { name: p.label })}>
                  <PillIcon p={p} size={14} />
                </button>
              ))}
          </div>
          <span className="spacer" />
          {usage && usage.window > 0 && !draft.agent && <ContextMeter usage={usage} kind={model.split(":")[0]} />}
          {!draft.agent && <ModelPicker models={models} value={model} onChange={onModel} loading={loadingModels} />}
          {!running && (
            <button type="button" className={`tool-btn mic ${speech.listening ? "on" : ""}`} onClick={toggleMic} aria-pressed={speech.listening} title={speech.listening ? t("Dejar de dictar") : speech.supported ? t("Dictar con el micrófono (reconocimiento de voz del sistema)") : t("Dictar con el micrófono (no disponible en esta ventana)")} aria-label={t("Dictar")}>
              <Mic />
            </button>
          )}
          {running ? (
            <button className="send stop" onClick={onStop} title={t("Detener")} aria-label={t("Detener")}>
              <Square />
            </button>
          ) : (
            <button className="send" onClick={() => (speech.cancel(), onSend())} disabled={!canSend} title={t("Enviar")} aria-label={t("Enviar")}>
              <ArrowUp />
            </button>
          )}
        </div>
      </div>
      {hint && <div className="composer-hint tiny muted">{hint}</div>}
    </div>
  );
}

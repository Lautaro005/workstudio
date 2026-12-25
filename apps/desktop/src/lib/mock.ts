// Browser-only stand-in for the Rust commands (used by `npm run dev` without Tauri).
import { collectArtifacts } from "./artifacts";
import catalog from "../../../../catalog/apps.json";

type Cb = (p: unknown) => void;
const listeners = new Map<string, Set<Cb>>();
const emit = (ev: string, p: unknown) => listeners.get(ev)?.forEach((cb) => cb(p));
const enc = (s: string) => btoa(unescape(encodeURIComponent(s)));
const now = Date.now();

let settings = {
  user_name: "Lautaro",
  theme: "system",
  system_notifications: true,
  notify_apps: {},
  auto_check_updates: true,
  update_interval_hours: 6,
  autostart: ["brain"],
  mcp_apps: {},
  opencue_agent: "",
  terminal_font_size: 13,
  terminal_shell: "",
  close_to_tray: true,
  onboarded: !location.search.includes("bienvenida"),
  language: "system",
  own_window: ["lumina"] as string[],
  chat_model: "claude:sonnet",
  chat_tools: ["brain"],
};

type MockChat = { id: string; title: string; created: number; updated: number; model: string; tools: string[]; messages: any[]; project?: string; folder?: string; mode?: string; skills?: string[]; params?: Record<string, unknown> };
const chats: MockChat[] = [
  {
    id: "c1",
    title: "¿Qué hay en mi vault sobre WorkStudio?",
    created: now - 3600_000,
    updated: now - 3500_000,
    model: "claude:sonnet",
    tools: ["brain"],
    messages: [
      { role: "user", text: "¿Qué hay en mi vault sobre WorkStudio?", ts: now - 3600_000, model: "", tools: [], error: false },
      {
        role: "assistant",
        text: "Encontré **una nota de proyecto**: `projects/workstudio.md`.\n\n- Es una app de escritorio (Tauri 2 + React) que junta brain, Lumina y OpenCue.\n- Tiene terminales ×6 con MCP, avisos y actualizaciones.\n\n| Parte | Estado |\n|---|---|\n| App | Instalada |\n| GitHub | Sin publicar |",
        ts: now - 3500_000,
        model: "claude:sonnet",
        tools: [{ name: "brain__search_knowledge", ok: true }, { name: "brain__read_file", ok: true }],
        error: false,
      },
    ],
  },
  {
    id: "c2",
    folder: "~/Documentos/Tesis",
    mode: "edit",
    title: "Patentes: repaso para el parcial",
    created: now - 7200_000,
    updated: now - 7100_000,
    model: "ollama:qwen3:8b",
    tools: ["openblocks"],
    messages: [
      { role: "user", text: "Pasame los conceptos de patentes a mi wiki", ts: now - 7200_000, model: "", tools: [], error: false, files: [{ name: "apuntes.pdf", path: "/Users/you/Desktop/apuntes.pdf", kind: "pdf", size: 120000 }] },
      {
        role: "assistant",
        text: "Una patente da **20 años** de exclusividad desde la solicitud.\n\n_(Fuente: Notion/Personal/Universidad/Elementos de Derecho Comercial/Patentes/Patentes.md)_\n\nSi te sirve de repaso, lo copio en una página *study* de tu wiki:\n\n<artifact id=\"patentes\" type=\"markdown\" title=\"Patentes (Conceptos)\">\n# Patentes\n\n- Novedad\n- Altura inventiva\n- Aplicación industrial\n</artifact>\n\nLo pegué en tu universidad de *Elementos de Derecho Comercial/Patentes/Patentes.md*. Ahora podés estudiarlo de ahí con los modos flashcard y quiz de la página.\n\n- Script: `~/Proyectos/wiki/src/mis_notas/sync_pages.py:42`\n- Planilla: /Users/you/Documents/Mi Facultad/Notas 2026.xlsx\n- [El índice](Universidad/indice.md) y https://example.com/docs/a.md\n\n| Archivo | Estado |\n|---|---|\n| Universidad/Penal/Resumen final.pdf | listo |",
        ts: now - 7100_000,
        model: "ollama:qwen3:8b",
        tools: [{ name: "openblocks__edit_page", ok: true }],
        error: false,
      },
    ],
  },
];

let statuses = [
  { id: "brain", installed: true, running: true, version: "v0.03.3.4", location: "~/.brain" },
  { id: "opencue", installed: true, running: false, version: "0.5.2", location: "~/Applications/OpenCue.app" },
  { id: "lumina", installed: true, running: true, version: "0.1.6", location: "~/.lumina" },
  { id: "openblocks", installed: true, running: true, version: "0.1.0", location: "~/.openblocks" },
  { id: "spaces", installed: true, running: false, version: "0.1.0", location: "~/.spaces" },
];

let remote = {
  enabled: false, mode: "tailscale", read_only: true, port: 8771, funnel_port: 443, has_ngrok_token: false, ngrok_domain: "", has_cf_token: false, cf_hostname: "",
  server_running: false, server_ready: false, tunnel_running: false, url: "", local_url: "http://127.0.0.1:8771/3f9c…a71e/mcp", action_url: "", fatal: "", server_error: "", wanted_port: 0, missing: "", displaced_by: "",
  tools: { tailscale: true, ngrok: false, cloudflared: true }, log: [] as string[],
};
let notes = [
  { id: 1, ts: now - 1000 * 60 * 2, app: "brain", kind: "activity", title: "brain: 3 cambios en el vault", body: "projects/workstudio.md · memory/2026-10-26.md · skills/notas.md", read: false, action: "app:brain" },
  { id: 2, ts: now - 1000 * 60 * 18, app: "lumina", kind: "activity", title: "Reunión terminada", body: "Lumina está escribiendo las notas y el resumen.", read: false, action: "app:lumina" },
  { id: 3, ts: now - 1000 * 60 * 60, app: "opencue", kind: "update", title: "OpenCue 0.5.3 disponible", body: "Tenés la 0.5.2. Actualizalo desde WorkStudio → Actualizaciones.", read: true, action: "updates" },
  { id: 4, ts: now - 1000 * 60 * 60 * 26, app: "", kind: "success", title: "MCP conectado", body: "claude-code: ya tiene las herramientas de tus apps.", read: true, action: "mcp" },
];

const servers = [
  { name: "brain", command: "/Users/you/.local/bin/uv", args: ["run", "--directory", "/Users/you/.brain", "python", "server.py"], env: {}, url: "", headers: {}, enabled: true, source: "app:brain", description: "Vault, memoria, búsqueda híbrida, skills, grafo, Fact check y web_search", ready: true, problem: "" },
  { name: "opencue", command: "/Users/you/.local/bin/opencue", args: ["mcp-serve", "--agent", ""], env: {}, url: "", headers: {}, enabled: true, source: "app:opencue", description: "Memoria, archivos, computadora y automatizaciones de un agente de OpenCue", ready: false, problem: "Elegí qué agente de OpenCue expone sus herramientas" },
  { name: "lumina", command: "/Users/you/.local/bin/lumina", args: ["mcp"], env: {}, url: "", headers: {}, enabled: true, source: "app:lumina", description: "Reuniones, transcripciones, notas y fuentes indexadas", ready: true, problem: "" },
  { name: "openblocks", command: "/Users/you/.local/bin/openblocks", args: ["mcp"], env: {}, url: "", headers: {}, enabled: true, source: "app:openblocks", description: "Buscar, leer, crear y editar las páginas del vault de OpenBlocks (tu second brain)", ready: true, problem: "" },
  { name: "spaces", command: "/Users/you/.local/bin/spaces", args: ["mcp"], env: {}, url: "", headers: {}, enabled: true, source: "app:spaces", description: "Crear, editar, ejecutar, probar y borrar mini apps (spaces)", ready: true, problem: "" },
  { name: "github", command: "", args: [], env: {}, url: "https://api.githubcopilot.com/mcp/", headers: {}, enabled: false, source: "import:claude-code", description: "", ready: true, problem: "" },
];

const updates = [
  { id: "brain", kind: "app", name: "brain", current: "v0.03.3.4", latest: "v0.03.3.4", available: false, url: "https://github.com/Lautaro005/brain/releases", notes: "", published: "2026-10-25T18:00:00Z", command: "brain update", installed: true },
  { id: "opencue", kind: "app", name: "OpenCue", current: "0.5.2", latest: "v0.5.3", available: true, url: "https://github.com/Lautaro005/opencue/releases", notes: "## OpenCue 0.5.3\n\n- Plan como checklist que se tilda solo.\n- Grupos de coding que trabajan en la carpeta del grupo.\n- Arreglos de permisos de agentes.\n- Navegador integrado: el recuadro ya no se sale de su lugar.\n- Podman como alternativa a Docker.\n- Catálogo de apps con OAuth.\n- Secretos en archivo con permisos 0600.\n- Voz local con Parakeet, Canary y Whisper.\n- Artefactos con versiones guardadas en Files.\n- Mejoras en el dashboard de inicio.\n- Corrección de la cola de mensajes mientras el agente trabaja.\n\nInstalá desde una terminal: opencue update", published: "2026-10-26T15:00:00Z", command: "curl -fsSL https://lautaro005.github.io/opencue/install.sh | sh", installed: true },
  { id: "lumina", kind: "app", name: "Lumina", current: "0.1.6", latest: "v0.1.6", available: false, url: "https://github.com/Lautaro005/lumina/releases", notes: "", published: "2026-10-25T12:00:00Z", command: "lumina update", installed: true },
  { id: "claude", kind: "cli", name: "Claude Code", current: "2.4.1", latest: "2.4.3", available: true, url: "", notes: "", published: "", command: "brew upgrade --cask claude-code", installed: true, via: "brew", channel: "stable" },
  { id: "codex", kind: "cli", name: "Codex CLI", current: "0.61.0", latest: "0.61.0", available: false, url: "", notes: "", published: "", command: "npm install -g @openai/codex@latest", installed: true },
  { id: "gemini", kind: "cli", name: "Gemini CLI", current: null, latest: "0.14.0", available: false, url: "", notes: "", published: "", command: "npm install -g @google/gemini-cli@latest", installed: false },
];

const ptys = new Map<string, string>();

const projects: any[] = [
  { id: "p1", name: "Tesis", description: "Mi tesis sobre derecho penal", instructions: "Respondé con citas de doctrina y jurisprudencia argentina.", folder: "~/Documentos/Tesis", mode: "read", model: "", tools: ["brain", "web"], skills: [], files: [{ name: "indice.md", path: "~/.workstudio/projects/p1/files/indice.md", size: 3200 }], created: Date.now() - 864e5 * 3, updated: Date.now() - 36e5 },
];
const skills = [
  { name: "resumen-reunion", description: "Resume reuniones en decisiones, pendientes y responsables", source: "workstudio", group: "WorkStudio", path: "~/.workstudio/skills/resumen-reunion/SKILL.md" },
  { name: "second-brain-setup", description: "Set up a second brain in the OpenBlocks vault: brain dump, 5–10 context files, an AGENTS.md routing table and an index per folder", source: "builtin", group: "OpenBlocks", path: "~/.workstudio/builtin-skills/second-brain-setup/SKILL.md" },
  { name: "second-brain-operator", description: "Keep the second brain current: pick the best sources, save only insights and set up a daily automation", source: "builtin", group: "OpenBlocks", path: "~/.workstudio/builtin-skills/second-brain-operator/SKILL.md" },
  { name: "second-brain-optimizer", description: "Weekly health check of the second brain with a score out of 100", source: "builtin", group: "OpenBlocks", path: "~/.workstudio/builtin-skills/second-brain-optimizer/SKILL.md" },
  { name: "pdf", description: "Leer, completar y armar PDFs", source: "claude", group: "Claude Code", path: "~/.claude/skills/pdf/SKILL.md" },
  { name: "design-critique", description: "Structured design feedback", source: "plugin", group: "Claude Code · plugins", path: "~/.claude/plugins/cache/x/design/1/skills/design-critique/SKILL.md" },
  { name: "code-review", description: "Review a diff for bugs", source: "codex", group: "Codex", path: "~/.codex/skills/code-review/SKILL.md" },
  { name: "agenda", description: "Armar la agenda de la semana", source: "opencue", group: "OpenCue", path: "~/Library/Application Support/opencue/skills/agenda/SKILL.md" },
  { name: "notas", description: "Cómo guardar notas en el vault", source: "brain", group: "brain", path: "~/.brain/vault/skills/notas.md" },
];
const perms = [
  { id: "desktop", state: "granted", at: now - 864e5 },
  { id: "documents", state: "unknown", at: 0 },
  { id: "downloads", state: "denied", at: now - 864e5 },
  { id: "volumes", state: "unknown", at: 0 },
  { id: "cloud", state: "unknown", at: 0 },
  { id: "full_disk", state: "unknown", at: 0 },
  { id: "microphone", state: "granted", at: 0 },
  { id: "speech", state: "unknown", at: 0 },
];
/** Who uses each folder, like `permissions::folders` on the Rust side. */
const folderList = () => {
  const out = new Map<string, any>();
  const add = (path: string | undefined, kind: string, id: string, name: string, mode: string) => {
    if (!path) return;
    const f = out.get(path) ?? { path, guard: "", used_by: [] };
    f.used_by.push({ kind, id, name, mode });
    out.set(path, f);
  };
  projects.forEach((p) => add(p.folder, "project", p.id, p.name, p.mode));
  automations.forEach((x) => add(x.folder, "automation", x.id, x.name, x.mode));
  chats.forEach((c) => add(c.folder, "chat", c.id, c.title, c.mode ?? "read"));
  add("~/Desktop/Mi vault", "app", "openblocks", "OpenBlocks", "");
  add("~/Documents/spaces", "app", "spaces", "Spaces", "");
  return [...out.values()];
};
const llama: any = {
  url: "http://127.0.0.1:9931",
  up: true,
  router: true,
  installed: true,
  models: [
    { id: "ggml-org/gemma-3-4b-it-GGUF:Q4_K_M", status: "loaded" },
    { id: "unsloth/Qwen3-8B-GGUF:Q4_K_M", status: "unloaded" },
  ],
};
const automations: any[] = [
  { id: "a1", name: "Actualización diaria del second brain", prompt: "Run the daily update of my second brain.", model: "claude:sonnet", tools: ["openblocks", "lumina"], skills: ["~/.workstudio/builtin-skills/second-brain-operator/SKILL.md"], project: "", folder: "", mode: "read", enabled: true, schedule: { kind: "daily", time: "07:30", days: [], every_minutes: 60 }, created: Date.now() - 864e5, last_run: Date.now() - 36e5 * 20, last_chat: "", last_error: "", runs: 1, next_run: Date.now() + 36e5 * 4 },
];

export const mock = {
  listen(ev: string, cb: Cb) {
    if (!listeners.has(ev)) listeners.set(ev, new Set());
    listeners.get(ev)!.add(cb);
    return Promise.resolve(() => listeners.get(ev)?.delete(cb));
  },
  async invoke(cmd: string, a: any = {}): Promise<unknown> {
    switch (cmd) {
      case "get_catalog":
        return { apps: catalog.apps.map((x) => ({ ...x, builtin: true })), clis: catalog.clis };
      case "get_statuses":
        return statuses;
      case "app_open_native":
      case "app_start":
        statuses = statuses.map((s) => (s.id === a.id ? { ...s, running: true } : s));
        emit("apps-status", statuses);
        return null;
      case "app_stop":
        statuses = statuses.map((s) => (s.id === a.id ? { ...s, running: false } : s));
        emit("apps-status", statuses);
        return null;
      case "pty_spawn": {
        ptys.set(a.opts.id, "");
        setTimeout(() => {
          emit("pty-data", { id: a.opts.id, data: enc("\x1b[38;2;202;138;4mWorkStudio\x1b[0m · vista previa del navegador\r\n") });
          if (a.opts.initial) emit("pty-data", { id: a.opts.id, data: enc(`\x1b[2m~/.workstudio/workspace\x1b[0m $ ${a.opts.initial}\r\n`) });
          emit("pty-data", { id: a.opts.id, data: enc("\x1b[38;2;194;65;12m❯\x1b[0m ") });
        }, 120);
        return null;
      }
      case "pty_write": {
        const d: string = a.data;
        const out = d === "\r" ? "\r\n\x1b[38;2;194;65;12m❯\x1b[0m " : d === "\x7f" ? "\b \b" : d;
        emit("pty-data", { id: a.id, data: enc(out) });
        return null;
      }
      case "clis_status":
        return [
          { id: "claude", installed: true, version: "2.4.1", path: "/Users/you/.local/bin/claude" },
          { id: "codex", installed: true, version: "0.61.0", path: "/opt/homebrew/bin/codex" },
          { id: "gemini", installed: false },
          { id: "cursor-agent", installed: false },
          { id: "brain-cli", installed: true, version: "v0.03.3.4" },
          { id: "lumina-cli", installed: true, version: "0.1.6" },
          { id: "opencue-cli", installed: true, version: "0.5.2" },
        ];
      case "mcp_list":
        return servers;
      case "mcp_toggle":
        servers.forEach((s) => s.name === a.name && (s.enabled = a.enabled));
        return null;
      case "mcp_hub_tools":
        return [
          { name: "brain__search_knowledge", description: "[brain] Búsqueda híbrida en el vault y las fuentes" },
          { name: "brain__add_memory", description: "[brain] Guarda un recuerdo duradero" },
          { name: "lumina__list_meetings", description: "[lumina] Reuniones grabadas" },
        ];
      case "chat_models":
        return [
          ...[["opus", "Opus · latest"], ["sonnet", "Sonnet · latest"], ["haiku", "Haiku · latest"], ["claude-opus-5-5", "Claude Opus 5.5"], ["claude-sonnet-5-5", "Claude Sonnet 5.5"], ["claude-haiku-5-5", "Claude Haiku 5.5"], ["claude-fable-5-1", "Claude Fable 5.1"], ["claude-opus-4-8", "Claude Opus 4.8"]].map(([id, name]) => ({ id: `claude:${id}`, name, group: "Claude Code", tools: true })),
          ...[["", "Codex · default"], ["latest:gpt-6-luna", "GPT Luna · latest"], ["latest:gpt-5.6-terra", "GPT Terra · latest"], ["latest:gpt-6.1-sol", "GPT Sol · latest"], ["gpt-6.1-sol", "GPT-6.1-Sol"], ["gpt-6-luna", "GPT-6-Luna"], ["gpt-5.6-terra", "GPT-5.6-Terra"], ["gpt-5.3-codex", "GPT-5.3-Codex"]].map(([id, name]) => ({ id: `codex:${id}`, name, group: "Codex", tools: true })),
          { id: "ollama:qwen3:8b", name: "qwen3:8b", group: "Ollama", tools: true },
          { id: "llamacpp:ggml-org/gemma-3-4b-it-GGUF:Q4_K_M", name: "ggml-org/gemma-3-4b-it-GGUF:Q4_K_M", group: "llama.cpp", tools: true },
          { id: "opencue:pacman", name: "pacman", group: "OpenCue", tools: false },
        ];
      case "chat_list":
        return [...chats].sort((x, y) => y.updated - x.updated).map(({ id, title, updated, model, project }) => ({ id, title, updated, model, project }));
      case "chat_get":
        return chats.find((c) => c.id === a.id) ?? null;
      case "artifacts_index": {
        const out: unknown[] = [];
        for (const c of [...chats].sort((x, y) => y.updated - x.updated)) {
          const m = collectArtifacts(c.messages.filter((x) => x.role === "assistant").map((x) => x.text));
          for (const [id, vs] of m) {
            const v = vs[vs.length - 1];
            out.push({ chat: c.id, chat_title: c.title, project: c.project ?? "", updated: c.updated, id, kind: v.type, title: v.title, language: v.language, versions: vs.length, size: v.content.length, preview: v.content.replace(/<(style|script|head)[\s\S]*?<\/\1>/gi, " ").replace(/<[^>]+>/g, " ").replace(/\s+/g, " ").trim().slice(0, 140) });
          }
        }
        return out;
      }
      case "chat_delete": {
        const i = chats.findIndex((c) => c.id === a.id);
        if (i >= 0) chats.splice(i, 1);
        return null;
      }
      case "chat_stop":
        return null;
      case "chat_send": {
        const o = a.opts;
        let c: MockChat | undefined = chats.find((x) => x.id === o.chat);
        if (!c) {
          c = { id: `c${Date.now()}`, title: (o.text || o.files?.[0]?.name || "").slice(0, 60), created: Date.now(), updated: Date.now(), model: o.model, tools: o.tools, messages: [], project: o.project, folder: o.folder, mode: o.mode, skills: o.skills };
          chats.push(c);
        }
        if (o.truncate != null) c.messages = c.messages.slice(0, o.truncate);
        c.folder = o.folder;
        c.mode = o.mode;
        c.skills = o.skills;
        c.messages.push({ role: "user", text: o.text, ts: Date.now(), model: "", tools: [], error: false, files: o.files, agent: o.agent, skills: (o.skills ?? []).map((p: string) => p.split("/").slice(-2, -1)[0]) });
        const id = c.id;
        const wantsPage = /pomodoro|página|pagina|html|page/i.test(o.text);
        const repaso = /repaso|estudiar/i.test(o.text);
        if (String(o.model).startsWith("ollama:") || String(o.model).startsWith("llamacpp:")) {
          const used = Math.min(16384, 2400 + c.messages.length * 1800);
          const parts = { instructions: 1500, tools: 700, skills: 200, messages: used - 2400 };
          Object.assign(c, { ctx_used: used, ctx_window: 16384, ctx_auto: 13107, ctx_parts: parts });
          setTimeout(() => emit("chat-event", { chat: c!.id, kind: "usage", text: JSON.stringify({ used, window: 16384, auto: 13107, parts }) }), 80);
          if (c.messages.length > 6) setTimeout(() => emit("chat-event", { chat: c!.id, kind: "notice", text: "La conversación se hizo larga para este modelo, así que resumí los mensajes anteriores para poder seguir." }), 90);
        } else if (String(o.model).startsWith("claude:")) {
          const used = 46200 + c.messages.length * 5900;
          const parts = { cli: 21400, instructions: 2600, files: 14800, artifacts: 5200, skills: 2200, messages: used - 46200 };
          Object.assign(c, { ctx_used: used, ctx_window: 200000, ctx_auto: 0, ctx_parts: parts, ctx_real: true });
          setTimeout(() => emit("chat-event", { chat: c!.id, kind: "usage", text: JSON.stringify({ used, window: 200000, auto: 0, parts, real: true }) }), 80);
        }
        const answer = repaso
          ? 'Armé el repaso con cuatro modos.\n\n<artifact id="repaso" type="html" title="Repaso de Obligaciones">\n<!doctype html><html><head><style>body{font-family:system-ui;padding:24px}.view{display:none}.view.active{display:block}.menu-item{border:1px solid #ccc;border-radius:10px;padding:12px;margin:6px 0;cursor:pointer}</style></head><body><div id="main" class="view active"><h1>Repaso</h1><div class="menu-item" data-view="cards">Flashcards</div><div class="menu-item" data-view="quiz">Multiple choice</div></div><div id="cards" class="view"><button onclick="showView(\'main\')">Volver</button><p>Aquí irán las tarjetas.</p></div><div id="quiz" class="view"><button onclick="volver()">Volver</button></div><script>function showView(id){document.querySelectorAll(".view").forEach(v=>v.classList.remove("active"));document.getElementById(id).classList.add("active")}document.getElementById("score").textContent="0";</script></body></html>\n</artifact>\n\nElegí un modo para empezar.'
          : o.agent
          ? `Listo, me ocupo desde OpenCue. (vista previa: respondería **${o.agent}**)`
          : wantsPage
            ? 'Te armé un pomodoro simple: 25 minutos de foco y 5 de descanso.\n\n<artifact id="pomodoro" type="html" title="Pomodoro">\n<!doctype html><html><body style="font-family:system-ui;display:grid;place-items:center;height:100vh;margin:0;background:#fff;color:#111"><div style="text-align:center"><h1 id="t" style="font-size:64px;margin:0">25:00</h1><button onclick="go()" style="font-size:18px;padding:8px 18px;border-radius:6px;border:0;background:#111;color:#fff">Empezar</button></div><script>let s=1500,i;function go(){clearInterval(i);i=setInterval(()=>{s--;t.textContent=String(Math.floor(s/60)).padStart(2,"0")+":"+String(s%60).padStart(2,"0")},1000)}</script></body></html>\n</artifact>\n\nTocá **Empezar** para arrancar.'
            : "Esto es la **vista previa del navegador**: en la app, la respuesta llega del modelo que elegiste, con " + (o.tools.length ? o.tools.join(", ") : "ninguna herramienta") + (o.files?.length ? ` y ${o.files.length} archivo(s)` : "") + (o.folder ? ` en \`${o.folder}\`` : "") + ".\n\n```python\nprint('hola')\n```";
        const chunks = answer.match(/[\s\S]{1,24}/g) ?? [];
        const tool = o.agent ? `OpenCue → ${o.agent}` : o.tools[0] ? `${o.tools[0]}__search_knowledge` : "";
        setTimeout(() => emit("chat-event", { chat: id, kind: "thinking", text: "El usuario quiere algo concreto. Reviso qué herramientas tengo y armo la respuesta." }), 120);
        if (tool) {
          setTimeout(() => emit("chat-event", { chat: id, kind: "tool", text: tool }), 250);
          setTimeout(() => emit("chat-event", { chat: id, kind: "tool_detail", text: JSON.stringify({ i: 0, detail: o.text.slice(0, 40) }) }), 300);
          setTimeout(() => emit("chat-event", { chat: id, kind: "tool_done", text: JSON.stringify({ i: 0, ok: true }) }), 450);
        }
        chunks.forEach((w, i) => setTimeout(() => emit("chat-event", { chat: id, kind: "delta", text: w }), 500 + i * 25));
        setTimeout(() => {
          c!.messages.push({ role: "assistant", text: answer, ts: Date.now(), model: o.agent ? `opencue:${o.agent}` : o.model, tools: tool ? [{ name: tool, ok: true, detail: o.text.slice(0, 40) }] : [], error: false, thinking: "El usuario quiere algo concreto. Reviso qué herramientas tengo y armo la respuesta.", agent: o.agent });
          c!.updated = Date.now();
          emit("chat-event", { chat: id, kind: "done", text: answer });
        }, 600 + chunks.length * 25);
        return id;
      }
      case "chat_update": {
        const c = chats.find((x) => x.id === a.id);
        if (c && a.title) c.title = a.title;
        if (c && a.project != null) c.project = a.project;
        if (c && a.params != null) c.params = a.params as Record<string, unknown>;
        return c;
      }
      case "files_inspect":
        return (a.paths as string[]).filter((p) => p.includes(".")).map((p) => ({ name: p.split("/").pop(), path: p, kind: /\.(png|jpe?g)$/.test(p) ? "image" : "text", size: 1200 }));
      case "files_preview":
        return "";
      case "files_save_blob":
        return { name: a.name, path: `/tmp/${a.name}`, kind: "image", size: 1000 };
      case "project_list":
        return [...projects].sort((x, y) => y.updated - x.updated);
      case "project_save": {
        const p = { ...a.project };
        if (!p.id) {
          p.id = `p${Date.now()}`;
          p.created = Date.now();
          projects.push(p);
        } else {
          const i = projects.findIndex((x) => x.id === p.id);
          p.files = projects[i]?.files ?? [];
          projects[i] = p;
        }
        p.updated = Date.now();
        return p;
      }
      case "project_delete": {
        const i = projects.findIndex((x) => x.id === a.id);
        if (i >= 0) projects.splice(i, 1);
        chats.forEach((c) => c.project === a.id && (c.project = ""));
        return null;
      }
      case "project_add_files":
      case "project_remove_file":
        return projects.find((x) => x.id === a.id);
      case "skills_list":
        return a.all ? skills : skills.filter((x: any) => !x.disabled);
      case "skill_set_enabled": {
        const k: any = skills.find((x: any) => x.path === a.path);
        if (k) k.disabled = !a.enabled;
        return null;
      }
      case "llamacpp_status":
        return llama;
      case "llamacpp_mcp_info":
        return { enabled: true, supported: true, path: "~/.workstudio/mcp/llamacpp.json", servers: ["brain", "lumina", "openblocks", "opencue"], command: "llama-server --host 127.0.0.1 --port 9931 --mcp-servers-config '~/.workstudio/mcp/llamacpp.json'", ui_url: "http://127.0.0.1:9931/" };
      case "llamacpp_restart":
        return null;
      case "llamacpp_load":
      case "llamacpp_unload": {
        const m = llama.models.find((x: any) => x.id === a.model);
        if (m) m.status = cmd === "llamacpp_load" ? "loaded" : "unloaded";
        return null;
      }
      case "llamacpp_pull":
        llama.models.push({ id: a.model, status: "downloading" });
        return null;
      case "llamacpp_delete":
        llama.models = llama.models.filter((x: any) => x.id !== a.model);
        return null;
      case "skill_read":
        return "# Pasos\n1. Leé la transcripción.\n2. Sacá decisiones, pendientes y responsables.";
      case "skill_save":
        skills.push({ name: a.name, description: a.description, source: "workstudio", group: "WorkStudio", path: `~/.workstudio/skills/${a.name}/SKILL.md` });
        return skills[skills.length - 1];
      case "skill_delete":
        return null;
      case "automations_list":
        return automations;
      case "automation_save": {
        const x = a.a;
        if (x.id) Object.assign(automations.find((y) => y.id === x.id) ?? {}, x);
        else automations.push({ ...x, id: `a${Date.now()}`, created: Date.now(), next_run: Date.now() + 36e5 });
        return x;
      }
      case "automation_delete":
        automations.splice(automations.findIndex((y) => y.id === a.id), 1);
        return null;
      case "automation_enable":
        automations.find((y) => y.id === a.id).enabled = a.on;
        return null;
      case "automation_run":
        return "";
      case "skills_folder":
        return "~/.workstudio/skills";
      case "artifact_put":
        return "k";
      case "mcp_clients":
        return [
          { id: "claude-code", name: "Claude Code", path: "~/.claude.json", detected: true, connected: ["workstudio"], external: [{ name: "vmpal", summary: "/Applications/VMPal.app/… --mcp" }] },
          { id: "claude-desktop", name: "Claude Desktop", path: "~/Library/Application Support/Claude/claude_desktop_config.json", detected: true, connected: [], external: [] },
          { id: "codex", name: "Codex", path: "~/.codex/config.toml", detected: true, connected: [], external: [{ name: "node_repl", summary: "node …" }, { name: "computer-use", summary: "…" }] },
          { id: "cursor", name: "Cursor", path: "~/.cursor/mcp.json", detected: false, connected: [], external: [] },
          { id: "gemini", name: "Gemini CLI", path: "~/.gemini/settings.json", detected: false, connected: [], external: [] },
          { id: "windsurf", name: "Windsurf", path: "~/.codeium/windsurf/mcp_config.json", detected: false, connected: [], external: [] },
        ];
      case "mcp_launch_info":
        return { claude_config: "/Users/you/.workstudio/mcp/claude.json", workspace: "/Users/you/.workstudio/workspace", codex_args: ["-c", 'mcp_servers.brain.command="uv"'], count: 2, names: ["brain", "lumina"] };
      case "mcp_preview":
        return { claude: JSON.stringify({ mcpServers: { workstudio: { type: "stdio", command: "/Applications/AI WorkStudio.app/Contents/MacOS/workstudio", args: ["mcp"] } } }, null, 2), codex: '[mcp_servers.workstudio]\ncommand = "/Applications/AI WorkStudio.app/Contents/MacOS/workstudio"\nargs = ["mcp"]\n', workspace: "/Users/you/.workstudio/workspace", members: ["brain", "lumina"] };
      case "remote_status":
        return remote;
      case "remote_save":
        remote = { ...remote, ...(a.changes.mode ? { mode: a.changes.mode } : {}), ...(a.changes.read_only !== undefined ? { read_only: a.changes.read_only } : {}) };
        return null;
      case "remote_start":
        remote = { ...remote, enabled: true, server_running: true, server_ready: true, tunnel_running: true, url: "https://mac-studio.tail1234.ts.net/3f9c…a71e/mcp", log: ["Available on the internet:", "", "https://mac-studio.tail1234.ts.net/", "|-- proxy http://127.0.0.1:8771"] };
        return null;
      case "remote_stop":
        remote = { ...remote, enabled: false, url: "" };
        return null;
      case "remote_regenerate":
        return null;
      case "remote_test":
        return { ok: true, code: "", tools: 23, detail: "" };
      case "opencue_agents":
        return [
          { id: "a1", name: "Codex" },
          { id: "a2", name: "pacman" },
          { id: "a3", name: "Investigadora" },
        ];
      case "notes_list":
        return notes;
      case "notes_mark_read":
        notes = notes.map((n) => (a.ids.length === 0 || a.ids.includes(n.id) ? { ...n, read: true } : n));
        emit("ws-notes-changed", null);
        return null;
      case "notes_clear":
        notes = [];
        emit("ws-notes-changed", null);
        return null;
      case "notify_test":
      case "notify_push": {
        const n = { id: Date.now(), ts: Date.now(), app: a.appId ?? "", kind: a.kind ?? "info", title: a.title ?? "Notificaciones activas", body: a.body ?? "Así se ven los avisos de AI WorkStudio.", read: false, action: a.action ?? "" };
        notes = [...notes, n];
        emit("ws-notification", n);
        return null;
      }
      case "updates_get":
      case "updates_check":
        return updates;
      case "settings_get":
        return settings;
      case "settings_set":
        settings = a.value;
        return null;
      case "permissions_list":
        return { os: "macos", system: perms, folders: folderList() };
      case "permissions_request": {
        const p = perms.find((x) => x.id === a.id);
        if (p) Object.assign(p, { state: "granted", at: Date.now() });
        return "granted";
      }
      case "permissions_folder_mode": {
        const list: any[] = a.kind === "chat" ? chats : a.kind === "project" ? projects : automations;
        const x = list.find((y) => y.id === a.id);
        if (x) Object.assign(x, a.mode ? { mode: a.mode } : { folder: "", mode: "read" });
        return null;
      }
      case "app_info":
        return { version: "0.1.3", os: "macos", arch: "aarch64", data_dir: "~/.workstudio", workspace: "~/.workstudio/workspace", shell: "/bin/zsh" };
      default:
        return null;
    }
  },
};

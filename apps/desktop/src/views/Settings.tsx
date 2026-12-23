import { useEffect, useState } from "react";
import { ExternalLink, FolderOpen, Languages, Loader2, Monitor, Moon, Play, Plus, RefreshCw, Square, Sun, Trash2 } from "../components/icons";
import { call, type ChatModel, type LlMcpInfo, type LlStatus, type Skill } from "../lib/api";
import { GroupedSkills, SearchInput, useSkillSearch } from "../components/skills";
import { allModels, CUSTOM_PROVIDERS } from "../lib/chatModels";
import { useStore } from "../lib/store";
import { CopyLine, Glyph, Switch } from "../components/ui";
import { reveal, openUrl } from "../lib/open";
import { useT } from "../lib/i18n";
import { Permissions } from "./Permissions";

const SECTIONS = [
  ["general", "General"],
  ["notifications", "Notificaciones"],
  ["permissions", "Permisos"],
  ["apps", "Apps"],
  ["chat", "Chat"],
  ["models", "Modelos"],
  ["terminal", "Terminal"],
  ["updates", "Actualizaciones"],
  ["about", "Acerca de"],
] as const;

const PROVIDER_LOOK: Record<string, [string, string]> = {
  "Claude Code": ["anthropic", "clay"],
  Codex: ["openai", "ink"],
  Gemini: ["gemini", "mustard"],
  Ollama: ["ollama", "ink"],
  "llama.cpp": ["llamacpp", "ink"],
  OpenCue: ["opencue", "olive"],
};

/** Settings → Chat: personal instructions every chat gets, and where skills live. */
function ChatSettings() {
  const { settings, saveSettings } = useStore();
  const t = useT();
  const [skills, setSkills] = useState<Skill[]>([]);
  const load = () => call<Skill[]>("skills_list", { folder: null, all: true }).then(setSkills).catch(() => {});
  useEffect(() => {
    load();
  }, []);
  const sk = useSkillSearch(skills);
  const off = skills.filter((k) => k.disabled).length;
  const toggle = async (k: Skill) => {
    // Optimistic: flip it now, the list is read again right after.
    setSkills((l) => l.map((x) => (x.path === k.path ? { ...x, disabled: !x.disabled } : x)));
    try {
      await call("skill_set_enabled", { path: k.path, enabled: !!k.disabled });
    } finally {
      load();
    }
  };
  if (!settings) return null;
  return (
    <section className="card card-pad col" style={{ gap: 16 }}>
      <div className="field">
        <label>{t("Instrucciones personales")}</label>
        <span className="hint">{t("Van en todos los chats, con cualquier modelo: cómo querés que te respondan, a qué te dedicás, qué evitar. Cada proyecto puede sumar las suyas.")}</span>
        <textarea
          rows={7}
          className="input"
          style={{ width: "100%", height: "auto", padding: "9px 11px", lineHeight: 1.5, resize: "vertical" }}
          defaultValue={(settings.chat_instructions as string) ?? ""}
          placeholder={t("Ej.: Soy abogado en Buenos Aires. Respondé directo, con fuentes, y avisame cuando algo no esté claro.")}
          onBlur={(e) => saveSettings({ chat_instructions: e.target.value })}
        />
      </div>
      <div className="field">
        <label>{t("Skills")}</label>
        <span className="hint">{t("WorkStudio las busca en cada herramienta y las ordena por origen. Tocá una para apagarla o encenderla: las apagadas no aparecen en el chat, los proyectos ni las automatizaciones.")}</span>
        {skills.length === 0 ? (
          <span className="small muted">{t("Todavía no hay skills.")}</span>
        ) : (
          <div className="skill-box" style={{ marginTop: 6 }}>
            <SearchInput value={sk.query} onChange={sk.setQuery} />
            <div className="skill-checks" style={{ maxHeight: 340 }}>
              <GroupedSkills
                items={sk.shown}
                render={(k) => (
                  <button className={`skill-pick ${k.disabled ? "off" : ""}`} onClick={() => toggle(k)} title={k.path} role="switch" aria-checked={!k.disabled}>
                    <span className="sug-txt">
                      <b>{k.name}</b>
                      {k.description && <span className="muted">{k.description}</span>}
                    </span>
                    <span className={`chip ${k.disabled ? "" : "olive"}`}>{k.disabled ? t("Apagada") : t("Activa")}</span>
                  </button>
                )}
              />
            </div>
            <span className="small muted">{off ? t("{a} de {b} activas", { a: skills.length - off, b: skills.length }) : t("{b} skills, todas activas", { b: skills.length })}</span>
          </div>
        )}
        <button className="btn sm" style={{ alignSelf: "flex-start", marginTop: 6 }} onClick={async () => reveal(await call<string>("skills_folder"))}>
          <FolderOpen /> {t("Abrir carpeta de skills")}
        </button>
      </div>
    </section>
  );
}

/** Settings → Models: which models of each provider show in the chat picker, and models added by hand. */
/** llama.cpp: the server's status, its models (load, unload, download, delete) and its own web UI. */
function LlamaCppCard({ hidden, setHidden }: { hidden: Set<string>; setHidden: (ids: string[], hide: boolean) => void }) {
  const { settings, saveSettings, toast } = useStore();
  const t = useT();
  const [st, setSt] = useState<LlStatus | null>(null);
  const [busy, setBusy] = useState("");
  const [pull, setPull] = useState("");
  const [mcp, setMcp] = useState<LlMcpInfo | null>(null);
  const load = () => call<LlStatus>("llamacpp_status").then(setSt).catch(() => {});
  const loadMcp = () => call<LlMcpInfo>("llamacpp_mcp_info").then(setMcp).catch(() => {});
  useEffect(() => {
    loadMcp();
  }, []);
  useEffect(() => {
    load();
    const iv = setInterval(load, 4000);
    return () => clearInterval(iv);
  }, []);
  const act = async (key: string, cmd: string, args: Record<string, unknown>, done?: string) => {
    setBusy(key);
    try {
      await call(cmd, args);
      if (done) toast(done, "success");
    } catch (e) {
      toast(String(e), "error");
    } finally {
      setBusy("");
      load();
    }
  };
  const win = navigator.userAgent.includes("Windows");
  const install = win ? "winget install llama.cpp" : "brew install llama.cpp";
  return (
    <section className="card">
      <div className="card-head">
        <Glyph icon="llamacpp" color="ink" className="xs" />
        <h3>llama.cpp</h3>
        <span className={`chip ${st?.up ? "olive" : ""}`}>{st === null ? "…" : st.up ? (st.router ? t("Corriendo · router") : t("Corriendo")) : t("Apagado")}</span>
        <span className="spacer" />
        {st?.up && (
          <button className="btn sm" onClick={() => openUrl(st.url)}>
            <ExternalLink /> {t("Abrir la interfaz de llama.cpp")}
          </button>
        )}
      </div>
      <div className="set-row">
        <div className="txt">
          <b>{t("Dirección del servidor")}</b>
          <small>{t("Vacío = la busca sola en 127.0.0.1:9931 y :8080.")}</small>
        </div>
        <input className="input mono" style={{ width: 240 }} defaultValue={settings?.llamacpp_url ?? ""} placeholder="http://127.0.0.1:9931" onBlur={(e) => saveSettings({ llamacpp_url: e.target.value.trim() }).then(load)} />
      </div>
      <div className="set-row">
        <div className="txt">
          <b>{t("Clave de API (opcional)")}</b>
          <small>{t("Solo si iniciaste llama-server con --api-key.")}</small>
        </div>
        <input className="input mono" type="password" style={{ width: 240 }} defaultValue={settings?.llamacpp_key ?? ""} onBlur={(e) => saveSettings({ llamacpp_key: e.target.value.trim() })} />
      </div>
      {st && !st.up && (
        <div className="set-row col" style={{ alignItems: "stretch", gap: 8 }}>
          <span className="small muted">
            {st.installed
              ? t("llama.cpp está instalado pero no está corriendo. Iniciá su servidor sin indicar un modelo (modo router): después podés cargar, descargar y borrar modelos desde acá, o desde su propia interfaz.")
              : t("llama.cpp no está instalado. Instalalo, iniciá su servidor sin indicar un modelo (modo router) y gestioná los modelos desde acá o desde su propia interfaz.")}
          </span>
          {!st.installed && <CopyLine text={install} />}
          <CopyLine text={mcp?.command ?? "llama-server --host 127.0.0.1 --port 9931"} />
          <span className="small muted">{t("También podés sumarlo desde Apps → llama.cpp para iniciarlo y verlo dentro de WorkStudio.")}</span>
        </div>
      )}
      <div className="set-row">
        <div className="txt">
          <b>{t("Herramientas de la familia WorkStudio")}</b>
          <small>
            {mcp && !mcp.supported
              ? t("Tu llama-server no tiene --mcp-servers-config todavía: actualizá llama.cpp para que Llama Chat use brain, Lumina, OpenBlocks, OpenCue y Spaces.")
              : mcp && mcp.servers.length
                ? t("Al iniciar llama.cpp desde WorkStudio, Llama Chat recibe estos servidores MCP: {list}.", { list: mcp.servers.join(", ") })
                : t("Al iniciar llama.cpp desde WorkStudio, Llama Chat recibe los servidores MCP de las apps instaladas (brain, Lumina, OpenBlocks, OpenCue, Spaces).")}
          </small>
        </div>
        <Switch
          on={settings?.llamacpp_mcp !== false}
          label={t("Herramientas de la familia WorkStudio")}
          onChange={(v) => saveSettings({ llamacpp_mcp: v }).then(loadMcp)}
        />
      </div>
      {mcp?.enabled && mcp.supported && (
        <div className="set-row col" style={{ alignItems: "stretch", gap: 8 }}>
          <span className="small muted">{t("Si iniciás llama-server por tu cuenta, sumale esta opción (o reinicialo desde acá):")}</span>
          <CopyLine text={mcp.command} />
          {st?.up && (
            <button className="btn sm" style={{ alignSelf: "flex-start" }} disabled={busy === "restart"} onClick={() => act("restart", "llamacpp_restart", {}, t("llama.cpp reiniciado con las herramientas de la familia"))}>
              {busy === "restart" ? <Loader2 className="spin" /> : <RefreshCw />} {t("Reiniciar llama.cpp con las herramientas")}
            </button>
          )}
        </div>
      )}
      {st?.up && st.models.length === 0 && <div className="set-row muted small">{t("Todavía no tiene modelos. Descargá uno abajo (por ejemplo ggml-org/gemma-3-4b-it-GGUF:Q4_K_M).")}</div>}
      {st?.up && (
        <div className="ll-models">
          {st.models.map((m) => {
            const mid = `llamacpp:${m.id}`;
            const loaded = m.status === "loaded";
            const working = busy === m.id || m.status === "loading" || m.status === "downloading";
            return (
              <div key={m.id} className="ll-row">
                <div className="txt">
                  <b title={m.id}>{m.id}</b>
                  <small className="muted">{m.status}</small>
                </div>
                {st.router && (
                  <>
                    {loaded ? (
                      <button className="btn sm" disabled={working} onClick={() => act(m.id, "llamacpp_unload", { model: m.id })}>
                        <Square /> {t("Liberar memoria")}
                      </button>
                    ) : (
                      <button className="btn sm" disabled={working || m.status === "incomplete"} onClick={() => act(m.id, "llamacpp_load", { model: m.id })}>
                        {working ? <Loader2 className="spin" /> : <Play />} {t("Cargar")}
                      </button>
                    )}
                    <button
                      className="icon-btn sm"
                      title={t("Borrar del disco")}
                      aria-label={t("Borrar del disco")}
                      disabled={working || loaded}
                      onClick={() => window.confirm(t("¿Borrar {name} del disco?", { name: m.id })) && act(m.id, "llamacpp_delete", { model: m.id })}
                    >
                      <Trash2 />
                    </button>
                  </>
                )}
                <Switch on={!hidden.has(mid)} onChange={(v) => setHidden([mid], !v)} label={m.id} />
              </div>
            );
          })}
        </div>
      )}
      {st?.up && st.router && (
        <div className="ll-add">
          <input className="input mono" placeholder={t("Descargar: usuario/repo:cuantización")} value={pull} onChange={(e) => setPull(e.target.value)} onKeyDown={(e) => e.key === "Enter" && pull.trim() && act("pull", "llamacpp_pull", { model: pull }, t("Descarga iniciada")).then(() => setPull(""))} />
          <button className="btn sm" disabled={!pull.trim() || busy === "pull"} onClick={() => act("pull", "llamacpp_pull", { model: pull }, t("Descarga iniciada")).then(() => setPull(""))}>
            {busy === "pull" ? <Loader2 className="spin" /> : <Plus />} {t("Descargar")}
          </button>
        </div>
      )}
      {st?.up && !st.router && <div className="set-row muted small">{t("Este servidor se inició con un modelo fijo. Para cargar, descargar y borrar modelos desde acá, iniciá llama-server sin -m (modo router).")}</div>}
    </section>
  );
}

function ModelsSettings() {
  const { settings, saveSettings } = useStore();
  const t = useT();
  const [detected, setDetected] = useState<ChatModel[] | null>(null);
  const [draft, setDraft] = useState<Record<string, string>>({});
  useEffect(() => {
    call<ChatModel[]>("chat_models").then(setDetected).catch(() => setDetected([]));
  }, []);
  if (!settings) return null;
  const hidden = new Set(settings.chat_hidden_models ?? []);
  const custom = settings.chat_custom_models ?? [];
  const all = allModels(detected ?? [], settings);
  const groups = [...new Set([...all.map((m) => m.group), ...CUSTOM_PROVIDERS.map((p) => p.group)])];
  const setHidden = (ids: string[], hide: boolean) => {
    const next = new Set(hidden);
    ids.forEach((id) => (hide ? next.add(id) : next.delete(id)));
    saveSettings({ chat_hidden_models: [...next] });
  };
  const add = (group: string) => {
    const p = CUSTOM_PROVIDERS.find((x) => x.group === group)!;
    const raw = (draft[group] ?? "").trim();
    if (!raw) return;
    const id = `${p.prefix}:${raw}`;
    if (all.some((m) => m.id === id)) {
      setHidden([id], false);
    } else {
      saveSettings({ chat_custom_models: [...custom, { id, name: raw }] });
    }
    setDraft((d) => ({ ...d, [group]: "" }));
  };
  const remove = (id: string) => saveSettings({ chat_custom_models: custom.filter((m) => m.id !== id), chat_hidden_models: [...hidden].filter((x) => x !== id) });
  if (detected === null) return <section className="card card-pad muted">{t("Buscando modelos…")}</section>;
  return (
    <div className="col" style={{ gap: 20 }}>
      <p className="muted small">{t("Elegí qué modelos de cada proveedor aparecen en el selector del chat. Solo se listan los proveedores instalados; podés sumar un modelo por su ID.")}</p>
      <LlamaCppCard hidden={hidden} setHidden={setHidden} />
      {groups.map((g) => {
        if (g === "llama.cpp") return null;
        const list = all.filter((m) => m.group === g);
        const prov = CUSTOM_PROVIDERS.find((p) => p.group === g);
        if (!list.length && !prov) return null;
        const look = PROVIDER_LOOK[g] ?? ["box", "ink"];
        const on = list.filter((m) => !hidden.has(m.id)).length;
        return (
          <section key={g} className="card">
            <div className="card-head">
              <Glyph icon={look[0]} color={look[1]} className="xs" />
              <h3>{g === "OpenCue" ? t("Agentes de OpenCue") : g}</h3>
              <span className="muted small">{t("{a} de {b} visibles", { a: on, b: list.length })}</span>
              <span className="spacer" />
              {list.length > 0 && (
                <>
                  <button className="btn sm ghost" onClick={() => setHidden(list.map((m) => m.id), false)}>
                    {t("Mostrar todos")}
                  </button>
                  <button className="btn sm ghost" onClick={() => setHidden(list.map((m) => m.id), true)}>
                    {t("Ocultar todos")}
                  </button>
                </>
              )}
            </div>
            {list.length === 0 && <div className="set-row muted small">{t("No está instalado o no tiene modelos todavía.")}</div>}
            {list.map((m) => {
              const isCustom = custom.some((c) => c.id === m.id);
              return (
                <div key={m.id} className="set-row model-row">
                  <div className="txt">
                    <b>
                      {m.name} {isCustom && <span className="chip">{t("agregado")}</span>}
                    </b>
                    <small className="mono">{m.id.split(":").slice(1).join(":") || t("predeterminado")}</small>
                  </div>
                  {isCustom && (
                    <button className="icon-btn sm" onClick={() => remove(m.id)} aria-label={t("Quitar")}>
                      <Trash2 />
                    </button>
                  )}
                  <Switch on={!hidden.has(m.id)} onChange={(v) => setHidden([m.id], !v)} label={m.name} />
                </div>
              );
            })}
            {prov && (
              <div className="set-row">
                <input
                  className="input mono"
                  placeholder={t("ID del modelo, por ejemplo {id}", { id: prov.example })}
                  value={draft[g] ?? ""}
                  onChange={(e) => setDraft((d) => ({ ...d, [g]: e.target.value }))}
                  onKeyDown={(e) => e.key === "Enter" && add(g)}
                />
                <button className="btn sm" onClick={() => add(g)} disabled={!(draft[g] ?? "").trim()}>
                  <Plus /> {t("Agregar")}
                </button>
              </div>
            )}
          </section>
        );
      })}
    </div>
  );
}

function Row({ title, sub, children }: { title: string; sub?: string; children: React.ReactNode }) {
  const t = useT();
  return (
    <div className="set-row">
      <div className="txt">
        <b>{t(title)}</b>
        {sub && <small>{t(sub)}</small>}
      </div>
      {children}
    </div>
  );
}

/** One row per app with its two switches side by side, under column titles that say what each does. */
function AppsSettings() {
  const { settings, saveSettings, apps, statuses } = useStore();
  const t = useT();
  if (!settings) return null;
  const s = settings;
  const web = apps.filter((a) => a.kind === "web");
  const openIn = s.open_in_app ?? [];
  const toggle = (list: string[], id: string, on: boolean) => (on ? [...list.filter((x) => x !== id), id] : list.filter((x) => x !== id));
  return (
    <section className="card app-prefs">
      <div className="app-prefs-head">
        <span />
        <span title={t("Arranca su servidor en segundo plano al abrir WorkStudio.")}>
          <b>{t("Iniciar con WorkStudio")}</b>
          <small>{t("En segundo plano, al abrir")}</small>
        </span>
        <span title={t("Si está apagado, al entrar ves los detalles primero.")}>
          <b>{t("Abrir directo en la app")}</b>
          <small>{t("Sin pasar por los detalles")}</small>
        </span>
      </div>
      {web.length === 0 && <div className="empty small">{t("No hay apps con servidor propio en el catálogo.")}</div>}
      {web.map((a) => {
        const st = statuses[a.id];
        return (
          <div key={a.id} className="app-prefs-row">
            <div className="app-prefs-name">
              <Glyph icon={a.icon} color={a.color} className="xs" />
              <div>
                <b>{a.name}</b>
                <small>{st?.running ? t("Corriendo") : st?.installed ? t("Instalado, detenido") : t("No instalado")}</small>
              </div>
            </div>
            <Switch
              on={s.autostart.includes(a.id)}
              onChange={(v) => saveSettings({ autostart: toggle(s.autostart, a.id, v) })}
              label={t("Iniciar {name} con WorkStudio", { name: a.name })}
            />
            <Switch
              on={openIn.includes(a.id)}
              onChange={(v) => saveSettings({ open_in_app: toggle(openIn, a.id, v) })}
              label={t("Abrir {name} directo en la app", { name: a.name })}
            />
          </div>
        );
      })}
    </section>
  );
}

export function Settings() {
  const { settings, saveSettings, apps, info } = useStore();
  const t = useT();
  const [sec, setSec] = useState<(typeof SECTIONS)[number][0]>("general");
  if (!settings) return null;
  const s = settings;
  return (
    <div className="page" style={{ maxWidth: 1000 }}>
      <div className="page-head">
        <div>
          <h1>{t("Ajustes")}</h1>
          <p>{t("Todo queda en {dir}, en tu compu.", { dir: info?.data_dir ?? "~/.workstudio" })}</p>
        </div>
      </div>
      <div className="settings">
        <nav className="settings-nav">
          {SECTIONS.map(([k, l]) => (
            <button key={k} className={`nav-item ${sec === k ? "active" : ""}`} aria-current={sec === k ? "true" : undefined} onClick={() => setSec(k)}>
              {t(l)}
            </button>
          ))}
        </nav>
        <div>
          {sec === "general" && (
            <section className="card">
              <Row title="Tu nombre" sub="Para el saludo del inicio.">
                <input className="input" style={{ width: 220 }} defaultValue={s.user_name} onBlur={(e) => saveSettings({ user_name: e.target.value.trim() })} />
              </Row>
              <Row title="Idioma" sub="El de la interfaz, los avisos y el chat.">
                <div className="seg">
                  {(
                    [
                      ["es", "Español"],
                      ["en", "English"],
                      ["system", "Sistema"],
                    ] as const
                  ).map(([v, l]) => (
                    <button key={v} className={(s.language || "system") === v ? "on" : ""} onClick={() => saveSettings({ language: v })}>
                      {v === "system" && <Languages />} {v === "system" ? t(l) : l}
                    </button>
                  ))}
                </div>
              </Row>
              <Row title="Tema" sub="Claro, oscuro o el de tu sistema.">
                <div className="seg">
                  {(
                    [
                      ["light", "Claro", Sun],
                      ["dark", "Oscuro", Moon],
                      ["system", "Sistema", Monitor],
                    ] as const
                  ).map(([v, l, I]) => (
                    <button key={v} className={s.theme === v ? "on" : ""} onClick={() => saveSettings({ theme: v })}>
                      <I /> {t(l)}
                    </button>
                  ))}
                </div>
              </Row>
              <Row title="Cerrar a la bandeja" sub="Al cerrar la ventana, WorkStudio sigue en la barra de menú para avisarte.">
                <Switch on={s.close_to_tray} onChange={(v) => saveSettings({ close_to_tray: v })} />
              </Row>
            </section>
          )}
          {sec === "notifications" && (
            <section className="card">
              <Row title="Avisos del sistema" sub="Además del centro de notificaciones, mostrar el aviso de macOS, Windows o Linux.">
                <Switch on={s.system_notifications} onChange={(v) => saveSettings({ system_notifications: v })} />
              </Row>
              {apps.map((a) => (
                <Row key={a.id} title={a.name} sub={a.id === "brain" ? "Cambios en el vault, app iniciada o detenida." : a.id === "lumina" ? "Reuniones que empiezan y terminan, app iniciada o detenida." : "App iniciada o detenida, actualizaciones."}>
                  <Switch on={s.notify_apps[a.id] ?? true} onChange={(v) => saveSettings({ notify_apps: { ...s.notify_apps, [a.id]: v } })} />
                </Row>
              ))}
              <Row title="Probar" sub="Manda un aviso de prueba.">
                <button className="btn sm" onClick={() => call("notify_test")}>
                  {t("Enviar")}
                </button>
              </Row>
            </section>
          )}
          {sec === "permissions" && <Permissions />}
          {sec === "apps" && <AppsSettings />}
          {sec === "chat" && <ChatSettings />}
          {sec === "models" && <ModelsSettings />}
          {sec === "terminal" && (
            <section className="card">
              <Row title="Tamaño de letra" sub={`${s.terminal_font_size} px`}>
                <input type="range" min={10} max={20} value={s.terminal_font_size} onChange={(e) => saveSettings({ terminal_font_size: Number(e.target.value) })} />
              </Row>
              <Row title="Shell" sub={t("Vacío = el tuyo ({shell}).", { shell: info?.shell ?? "zsh" })}>
                <input className="input mono" style={{ width: 220 }} placeholder={info?.shell} defaultValue={s.terminal_shell} onBlur={(e) => saveSettings({ terminal_shell: e.target.value.trim() })} />
              </Row>
              <Row title="Workspace de los agentes" sub="Carpeta donde arrancan Claude Code, Codex, Gemini y Cursor con el MCP cargado.">
                <button className="btn sm" onClick={() => info && reveal(info.workspace)}>
                  <FolderOpen /> {t("Abrir")}
                </button>
              </Row>
            </section>
          )}
          {sec === "updates" && (
            <section className="card">
              <Row title="Buscar actualizaciones solo" sub="Revisa GitHub (apps y WorkStudio) y npm (CLIs).">
                <Switch on={s.auto_check_updates} onChange={(v) => saveSettings({ auto_check_updates: v })} />
              </Row>
              <Row title="Cada cuánto" sub="Horas entre revisiones.">
                <select className="select" style={{ width: 140 }} value={s.update_interval_hours} onChange={(e) => saveSettings({ update_interval_hours: Number(e.target.value) })}>
                  {[1, 3, 6, 12, 24].map((h) => (
                    <option key={h} value={h}>
                      {h} h
                    </option>
                  ))}
                </select>
              </Row>
            </section>
          )}
          {sec === "about" && (
            <section className="card">
              <Row title={`AI WorkStudio ${info?.version ?? ""}`} sub={`${info?.os} · ${info?.arch}`}>
                <button className="btn sm" onClick={() => openUrl("https://lautaro005.github.io/workstudio/")}>
                  {t("Sitio")}
                </button>
              </Row>
              <Row title="Carpeta de datos" sub={info?.data_dir}>
                <button className="btn sm" onClick={() => info && reveal(info.data_dir)}>
                  <FolderOpen /> {t("Mostrar")}
                </button>
              </Row>
              <Row title="Código" sub="Apache-2.0 con Commons Clause: libre para usar, no para vender.">
                <button className="btn sm" onClick={() => openUrl("https://github.com/Lautaro005/workstudio")}>
                  GitHub
                </button>
              </Row>
            </section>
          )}
        </div>
      </div>
    </div>
  );
}

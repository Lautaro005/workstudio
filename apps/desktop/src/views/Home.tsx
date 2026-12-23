import { ArrowRight, Download, ExternalLink, Link2, MoreHorizontal, Play, RefreshCw, Square, Unlink, Loader2 } from "../components/icons";
import { useCallback, useEffect, useState } from "react";
import { call, here, isNewer, type AppDef, type McpClient, type McpServer } from "../lib/api";
import { PROFILES, opensOutside, useStore } from "../lib/store";
import { appText, useLang, useT } from "../lib/i18n";
import { Dot, Glyph, NoteIcon, timeAgo, usePopover, termLook } from "../components/ui";
import { BayRight, cableColor, JackArt, plugged, serverOf } from "../components/Bay";
import { openAction } from "../components/Shell";
import { openUrl } from "../lib/open";

function greeting() {
  const h = new Date().getHours();
  if (h < 6) return "Buenas noches";
  if (h < 13) return "Buen día";
  if (h < 20) return "Buenas tardes";
  return "Buenas noches";
}

/** State, update and the main action of an app: the same on the bay and in Apps. */
function useApp(app: AppDef) {
  const { statuses, busy, openApp, runCommand, updates, settings } = useStore();
  const t = useT();
  const st = statuses[app.id];
  const upd = updates.find((u) => u.id === app.id && u.available && !!u.latest && (!st?.version || isNewer(u.latest, st.version)));
  const b = busy[app.id];
  const updating = !!busy[`run:${app.id}`];
  const state = b ? "busy" : st?.running ? "on" : st?.installed ? "idle" : "off";
  const label = b === "start" ? t("Iniciando…") : b === "stop" ? t("Deteniendo…") : b === "open" ? t("Abriendo…") : st?.running ? t("Corriendo") : st?.installed ? t("Detenido") : t("No instalado");
  const action = !st?.installed ? (
    <button className="btn primary" onClick={() => runCommand(t("Instalar {name}", { name: app.name }), here(app.install), "~", app.id)} disabled={updating}>
      <Download /> {t("Instalar")}
    </button>
  ) : st.running || opensOutside(app, settings) ? (
    <button className="btn" onClick={() => openApp(app.id)} disabled={!!b}>
      {t("Abrir")}
    </button>
  ) : (
    <button className="btn primary" onClick={() => openApp(app.id)} disabled={!!b}>
      {b ? <Loader2 className="spin" /> : <Play />} {t("Iniciar")}
    </button>
  );
  const version = updating ? (
    <span className="chip">
      <Loader2 className="spin" /> {t("Actualizando…")}
    </span>
  ) : (
    upd && <span className="chip mustard">{t("Nueva {v}", { v: upd.latest ?? "" })}</span>
  );
  return { st, upd, updating, state: state as "on", label, action, version };
}

function AppMenu({ app, extra }: { app: AppDef; extra?: (close: () => void) => React.ReactNode }) {
  const { stop, showDetails, runCommand } = useStore();
  const { st, upd, updating } = useApp(app);
  const t = useT();
  const menu = usePopover();
  const close = () => menu.setOpen(false);
  return (
    <div ref={menu.ref} style={{ position: "relative" }}>
      <button className="icon-btn sm" onClick={() => menu.setOpen(!menu.open)} aria-label={t("Más opciones de {name}", { name: app.name })} aria-expanded={menu.open}>
        <MoreHorizontal />
      </button>
      {menu.open && (
        <div className="popover menu" style={{ right: 0, top: 32 }}>
          {st?.installed && upd && !updating && (
            <button className="menu-item" onClick={() => (close(), runCommand(t("Actualizar {name}", { name: app.name }), here(app.update), "~", app.id))}>
              <RefreshCw /> {t("Actualizar")}
            </button>
          )}
          {st?.running && (
            <button className="menu-item" onClick={() => (close(), stop(app.id))}>
              <Square /> {t("Detener")}
            </button>
          )}
          <button className="menu-item" onClick={() => (close(), showDetails(app.id))}>
            <ArrowRight /> {t("Detalles")}
          </button>
          {extra?.(close)}
          {app.site && (
            <button className="menu-item" onClick={() => (close(), openUrl(app.site))}>
              <ExternalLink /> {t("Sitio web")}
            </button>
          )}
        </div>
      )}
    </div>
  );
}

/** Apps: one card per app. */
export function AppCard({ app }: { app: AppDef }) {
  const showDetails = useStore((s) => s.showDetails);
  const t = useT();
  const lang = useLang();
  const a = useApp(app);
  return (
    <article className="card app-card">
      <div className="app-card-top">
        <Glyph icon={app.icon} color={app.color} />
        <div style={{ flex: 1, minWidth: 0 }}>
          <h3>{app.name}</h3>
          <div className="tag">{appText(app, lang).tagline}</div>
        </div>
        <AppMenu app={app} />
      </div>
      <div className="status">
        <Dot state={a.state} /> {a.label}
        {a.st?.version && <span className="muted mono">{a.st.version}</span>}
        {a.version}
      </div>
      <div className="actions">
        {a.action}
        <button className="btn" onClick={() => showDetails(app.id)}>
          {t("Detalles")}
        </button>
      </div>
    </article>
  );
}

/** Home: one module of the patch bay, with the jack that puts the app in the shared MCP server. */
function AppModule({ app, server, onPlug }: { app: AppDef; server?: McpServer; onPlug: (s: McpServer) => void }) {
  const go = useStore((s) => s.go);
  const t = useT();
  const lang = useLang();
  const a = useApp(app);
  const on = plugged(server);
  const jackTitle = !server ? "" : !server.ready ? server.problem || t("Falta un dato para sumarla al MCP") : on ? t("Sacar {name} del MCP", { name: app.name }) : t("Sumar {name} al MCP", { name: app.name });
  return (
    <article className="mod">
      <Glyph icon={app.icon} color={app.color} />
      <button className="mod-name" onClick={() => go(`app:${app.id}`)}>
        <b>{app.name}</b>
        <span>{appText(app, lang).tagline}</span>
      </button>
      <div className="mod-state">
        <span className="st">
          <Dot state={a.state} /> {a.label}
        </span>
        {a.version}
      </div>
      {a.action}
      <AppMenu
        app={app}
        extra={
          server?.ready
            ? (close) => (
                <button className="menu-item" onClick={() => (close(), onPlug(server))}>
                  {on ? <Unlink /> : <Link2 />} {on ? t("Sacar del MCP") : t("Sumar al MCP")}
                </button>
              )
            : undefined
        }
      />
      {server ? (
        <button className="jack" role="switch" aria-checked={on} aria-label={jackTitle} title={jackTitle} onClick={() => (server.ready ? onPlug(server) : go("mcp"))}>
          <JackArt on={on} color={a.st?.running ? cableColor(app.id) : "#fff"} />
        </button>
      ) : (
        <span className="jack-none" />
      )}
    </article>
  );
}

export function Home() {
  const { apps, statuses, notes, settings, go, addPane, clis, toast } = useStore();
  const t = useT();
  const [servers, setServers] = useState<McpServer[]>([]);
  const [clients, setClients] = useState<McpClient[]>([]);
  const [cliOk, setCliOk] = useState<Record<string, boolean>>({});
  const versionTick = useStore((s) => s.versionTick);
  const loadServers = useCallback(() => call<McpServer[]>("mcp_list").then(setServers).catch(() => {}), []);
  useEffect(() => {
    loadServers();
    call<McpClient[]>("mcp_clients").then(setClients).catch(() => {});
    call<{ id: string; installed: boolean }[]>("clis_status").then((l) => setCliOk(Object.fromEntries(l.map((c) => [c.id, c.installed])))).catch(() => {});
  }, [versionTick, loadServers]);
  const plug = async (s: McpServer) => {
    // The cable moves now; the list is read again right after.
    setServers((l) => l.map((x) => (x.name === s.name ? { ...x, enabled: !x.enabled } : x)));
    try {
      await call("mcp_toggle", { name: s.name, enabled: !s.enabled });
    } catch (e) {
      toast(String(e), "error");
    } finally {
      loadServers();
    }
  };
  const recent = [...notes].sort((a, b) => b.ts - a.ts).slice(0, 5);
  const name = settings?.user_name?.split(" ")[0];
  const quick = PROFILES.filter((p) => ["claude", "codex", "gemini", "shell"].includes(p.id));
  const binOk = (bin?: string) => {
    if (!bin) return true;
    const c = clis.find((x) => x.bin === bin);
    return c ? cliOk[c.id] !== false : true;
  };
  const installed = apps.filter((a) => statuses[a.id]?.installed);
  const running = installed.filter((a) => statuses[a.id]?.running);
  const inMcp = apps.filter((a) => plugged(serverOf(servers, a.id)));
  const summary = !installed.length
    ? t("Instalá tu primera app y se enchufa sola.")
    : running.length === installed.length
      ? t("Todas tus apps están corriendo.")
      : t("{a} de {b} apps corriendo.", { a: running.length, b: installed.length });
  const greet = t(greeting());
  return (
    <div className="page">
      <div className="home">
        <div className="hello">
          <div>
          <h1>{name ? `${greet}, ${name}` : greet}</h1>
          <p>
            {summary} {inMcp.length > 0 && (inMcp.length === 1 ? t("Tus IAs ya usan las herramientas de una.") : t("Tus IAs ya usan las herramientas de {n}.", { n: inMcp.length }))}
          </p>
          </div>
          <button className="btn primary" onClick={() => go("chat")}>
            {t("Abrir el chat")}
          </button>
        </div>

        <div className="bay">
          <div className="bay-apps">
            {apps.map((a) => (
              <AppModule key={a.id} app={a} server={serverOf(servers, a.id)} onPlug={plug} />
            ))}
          </div>
          <BayRight apps={apps} statuses={statuses} servers={servers} clients={clients} go={go} />
        </div>
        <div className="bay-flat">
          <b>{t("Un solo MCP")}</b>
          <p>{inMcp.length ? t("Conectadas: {list}.", { list: inMcp.map((a) => a.name).join(", ") }) : t("Todavía no hay apps conectadas.")}</p>
          <button className="btn" onClick={() => go("mcp")}>
            {t("Configurar")}
          </button>
        </div>
        <p className="bay-key">{t("Tocá un conector para sumar o sacar una app. El cable tiene color mientras la app corre y es blanco cuando está detenida.")}</p>

        <div className="home-cols">
          <section>
            <div className="home-head">
              <h2>{t("Actividad")}</h2>
              <span className="spacer" />
              {recent.length > 0 && (
                <button className="btn sm ghost" onClick={() => go("activity")}>
                  {t("Ver todo")}
                </button>
              )}
            </div>
            {recent.length === 0 && <p className="muted">{t("Cuando brain guarde algo, Lumina grabe o haya una actualización, lo vas a ver acá.")}</p>}
            {recent.map((n) => (
              <button key={n.id} className={`note ${n.read ? "" : "unread"}`} onClick={() => openAction(n.action)}>
                <NoteIcon kind={n.kind} app={n.app} />
                <div style={{ flex: 1, minWidth: 0 }}>
                  <div className="note-title">{n.title}</div>
                  {n.body && <div className="note-body">{n.body}</div>}
                </div>
                <span className="note-time">{timeAgo(n.ts)}</span>
              </button>
            ))}
          </section>
          <section>
            <div className="home-head">
              <h2>{t("Terminal rápida")}</h2>
            </div>
            <p className="muted">{t("Se abre con las herramientas de tus apps ya cargadas.")}</p>
            <div className="quick" style={{ marginTop: 12 }}>
              {quick.map((p) => {
                const look = termLook(p.id);
                const ok = binOk(p.bin);
                return (
                  <button
                    key={p.id}
                    className={`btn ${ok ? "" : "missing"}`}
                    title={ok ? undefined : t("No instalado")}
                    onClick={async () => {
                      if (await addPane(p.id)) go("terminals");
                    }}
                  >
                    <Glyph icon={look.icon} color={look.color} />
                    {p.name}
                    {!ok && <span className="tiny">{t("No instalado")}</span>}
                  </button>
                );
              })}
            </div>
          </section>
        </div>
      </div>
    </div>
  );
}

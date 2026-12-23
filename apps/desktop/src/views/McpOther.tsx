// MCP → «Usar con otra IA»: what the shared `workstudio` server carries (with or without the
// family apps) and how another AI reaches it: on this computer (generated config, one-click
// clients) or by URL (Tailscale Funnel, ngrok, Cloudflare), like brain's «Por URL (nube)».
import { useEffect, useRef, useState } from "react";
import { CircleAlert, CircleCheck, ExternalLink, Globe, Link2, Loader2, Lock, Monitor, RefreshCw } from "../components/icons";
import { call, type McpServer } from "../lib/api";
import { useStore } from "../lib/store";
import { useT } from "../lib/i18n";
import { openUrl } from "../lib/open";
import { CopyLine, Glyph, Switch } from "../components/ui";

type Preview = { claude: string; codex: string; workspace: string; members: string[] };

export type RemoteStatus = {
  enabled: boolean;
  mode: string;
  read_only: boolean;
  port: number;
  funnel_port: number;
  has_ngrok_token: boolean;
  ngrok_domain: string;
  has_cf_token: boolean;
  cf_hostname: string;
  server_running: boolean;
  server_ready: boolean;
  tunnel_running: boolean;
  url: string;
  local_url: string;
  action_url: string;
  fatal: string;
  server_error: string;
  wanted_port: number;
  missing: string;
  displaced_by: string;
  tools: { tailscale: boolean; ngrok: boolean; cloudflared: boolean };
  log: string[];
};

type TestResult = { ok: boolean; code: string; tools: number; detail: string };

const MODES = ["tailscale", "ngrok", "quick", "named", "local"] as const;
type Mode = (typeof MODES)[number];

const INSTALL: Record<string, string> = {
  tailscale: "https://tailscale.com/download",
  ngrok: "https://ngrok.com/download",
  quick: "https://developers.cloudflare.com/cloudflare-one/connections/connect-networks/downloads/",
  named: "https://developers.cloudflare.com/cloudflare-one/connections/connect-networks/downloads/",
};

function modeInfo(t: (s: string) => string): Record<Mode, { name: string; sub: string; badge?: string }> {
  return {
    tailscale: { name: "Tailscale Funnel", sub: t("URL fija y gratis. Necesita Tailscale instalado y con tu sesión."), badge: t("Recomendado") },
    ngrok: { name: "ngrok", sub: t("URL fija con el dominio gratis de tu cuenta. Pegás tu authtoken.") },
    quick: { name: t("Cloudflare rápido"), sub: t("Sin cuenta, pero la URL cambia cada vez que se abre.") },
    named: { name: t("Cloudflare con nombre"), sub: t("Tu propio dominio con un túnel de Cloudflare.") },
    local: { name: t("Solo en esta compu"), sub: t("Una URL http://127.0.0.1 para apps de tu compu que piden una URL en vez de un comando.") },
  };
}

function installed(st: RemoteStatus, m: Mode) {
  if (m === "local") return true;
  if (m === "tailscale") return st.tools.tailscale;
  if (m === "ngrok") return st.tools.ngrok;
  return st.tools.cloudflared;
}

const MISSING: Record<string, string> = {
  no_tailscale: "No encontré Tailscale. Instalalo, iniciá sesión y volvé a probar.",
  no_ngrok: "No encontré ngrok. Instalalo y volvé a probar.",
  no_ngrok_token: "Falta el authtoken de ngrok.",
  no_cloudflared: "No encontré cloudflared. Instalalo (o abrí el acceso remoto de brain una vez, que lo baja) y volvé a probar.",
  no_cf_named: "Falta el token del túnel o el dominio.",
};

const TEST_CODES: Record<string, string> = {
  dns: "El dominio todavía no existe para internet (DNS). Si recién abriste el túnel, esperá un minuto.",
  connect: "No pude conectarme a la URL.",
  timeout: "La URL no respondió a tiempo.",
  tunnel_down: "El túnel responde pero no llega a WorkStudio. Esperá unos segundos o reintentá.",
  bad_token: "La URL no es la actual (¿generaste una nueva?).",
  redirect: "La URL redirige a otro lado.",
  tls: "Problema con el certificado HTTPS.",
  http: "El servidor respondió con un error.",
  bad_body: "La respuesta no es de un servidor MCP.",
};

/** Display name of an app of the family that can hold the Tailscale URL. */
const APP_NAMES: Record<string, string> = { brain: "brain", spaces: "Spaces", openblocks: "OpenBlocks", lumina: "Lumina", workstudio: "WorkStudio" };

function RemotePanel() {
  const t = useT();
  const toast = useStore((s) => s.toast);
  const [st, setSt] = useState<RemoteStatus | null>(null);
  const [sel, setSel] = useState<Mode>("tailscale");
  const [ngrokToken, setNgrokToken] = useState("");
  const [ngrokDomain, setNgrokDomain] = useState("");
  const [cfToken, setCfToken] = useState("");
  const [cfHost, setCfHost] = useState("");
  const [busy, setBusy] = useState("");
  const [test, setTest] = useState<TestResult | null>(null);
  const [confirmNew, setConfirmNew] = useState(false);
  const first = useRef(true);
  const info = modeInfo(t);

  const refresh = async () => {
    const s = await call<RemoteStatus>("remote_status");
    setSt(s);
    if (first.current) {
      first.current = false;
      setSel((MODES as readonly string[]).includes(s.mode) ? (s.mode as Mode) : "tailscale");
      setNgrokDomain(s.ngrok_domain);
      setCfHost(s.cf_hostname);
    }
  };
  useEffect(() => {
    refresh();
    const id = setInterval(refresh, 3000);
    return () => clearInterval(id);
  }, []); // eslint-disable-line react-hooks/exhaustive-deps

  if (!st) return null;

  const run = async (key: string, fn: () => Promise<unknown>, ok?: string) => {
    setBusy(key);
    try {
      await fn();
      if (ok) toast(ok, "success");
    } catch (e) {
      const msg = String(e);
      const kept = msg.startsWith("funnel_kept:") ? msg.slice("funnel_kept:".length) : "";
      toast(
        MISSING[msg]
          ? t(MISSING[msg])
          : kept
            ? t("{app} no soltó la URL de Tailscale (puede ser una versión vieja). Apagá su acceso por URL a mano y volvé a probar.", { app: APP_NAMES[kept] ?? t("La otra app") })
            : msg,
        "error",
      );
    } finally {
      setBusy("");
      refresh();
    }
  };

  const fields = () => {
    const c: Record<string, unknown> = { mode: sel };
    if (sel === "ngrok") {
      if (ngrokToken.trim()) c.ngrok_authtoken = ngrokToken.trim();
      c.ngrok_domain = ngrokDomain;
    }
    if (sel === "named") {
      if (cfToken.trim()) c.cf_token = cfToken.trim();
      c.cf_hostname = cfHost;
    }
    return c;
  };
  const useService = () =>
    run(
      "save",
      async () => {
        await call("remote_save", { changes: fields() });
        setNgrokToken("");
        setCfToken("");
        setTest(null);
      },
      t("Guardado"),
    );
  const dirty =
    sel !== st.mode ||
    (sel === "ngrok" && (ngrokToken.trim() !== "" || ngrokDomain !== st.ngrok_domain)) ||
    (sel === "named" && (cfToken.trim() !== "" || cfHost !== st.cf_hostname));

  const toggle = (on: boolean) =>
    run(on ? "start" : "stop", async () => {
      if (on && dirty) await call("remote_save", { changes: fields() });
      await call(on ? "remote_start" : "remote_stop");
      setTest(null);
    });

  const takeover = () => run("start", () => call("remote_start", { takeover: true }));
  const takenBy = st.fatal.startsWith("funnel_taken:") ? st.fatal.slice("funnel_taken:".length) : "";
  const busyPort = st.server_error.startsWith("port_busy:") ? st.server_error.slice("port_busy:".length) : "";
  const phase = !st.enabled
    ? "off"
    : st.server_error
      ? "server_error"
      : st.fatal
      ? "fatal"
      : st.action_url && !st.url
        ? "action"
        : !st.server_ready
          ? "server"
          : !st.url
            ? "tunnel"
            : "ready";
  const phaseText: Record<string, string> = {
    off: t("Apagado"),
    fatal: takenBy ? t("La URL la tiene otra app") : t("El túnel falló"),
    server_error: busyPort ? t("Puerto ocupado") : t("El servidor no arranca"),
    action: t("Tailscale pide activar Funnel"),
    server: t("Arrancando el servidor…"),
    tunnel: t("Abriendo el túnel…"),
    ready: t("Listo"),
  };

  return (
    <div className="col" style={{ gap: 16 }}>
      <section className="card card-pad col" style={{ gap: 12 }}>
        <div className="row" style={{ gap: 12 }}>
          <div style={{ flex: 1, minWidth: 0 }}>
            <b>{t("Acceso por URL")}</b>
            <div className="small muted">
              {t("Para IAs que no pueden arrancar un comando en tu compu: Claude.ai, ChatGPT, Manus y otros agentes en la web. La URL lleva un token secreto: tratala como una contraseña.")}
            </div>
          </div>
          {phase !== "off" && <span className={`chip ${phase === "ready" ? "olive" : phase === "fatal" || phase === "server_error" ? "clay" : ""}`}>{phaseText[phase]}</span>}
          {(busy === "start" || busy === "stop") && <Loader2 className="spin" />}
          <Switch on={st.enabled} onChange={toggle} disabled={!!busy} label={t("Acceso por URL")} />
        </div>

        {!st.enabled && st.displaced_by && (
          <div className="col" style={{ gap: 6 }}>
            <div className="warn-line">
              <CircleAlert />{" "}
              {t("{app} tomó la URL de Tailscale, así que el acceso por URL de WorkStudio se apagó: Tailscale da una sola URL por compu. WorkStudio ya incluye a las otras apps de la familia, así que con su URL tenés todo junto.", { app: APP_NAMES[st.displaced_by] ?? st.displaced_by })}
            </div>
            <button className="btn sm" style={{ alignSelf: "flex-start" }} disabled={!!busy} onClick={takeover}>
              <RefreshCw /> {t("Volver a usarla en WorkStudio")}
            </button>
          </div>
        )}

        {st.enabled && st.url && (
          <div className="col" style={{ gap: 8 }}>
            <CopyLine text={st.url} />
            <div className="row" style={{ gap: 8, flexWrap: "wrap" }}>
              <button
                className="btn sm"
                disabled={busy === "test"}
                onClick={() =>
                  run("test", async () => {
                    setTest(await call<TestResult>("remote_test", { url: st.url }));
                  })
                }
              >
                {busy === "test" ? <Loader2 className="spin" /> : <Link2 />} {t("Probar la URL")}
              </button>
              <button
                className={`btn sm ${confirmNew ? "danger" : "ghost"}`}
                onClick={() => {
                  if (!confirmNew) {
                    setConfirmNew(true);
                    setTimeout(() => setConfirmNew(false), 4000);
                    return;
                  }
                  setConfirmNew(false);
                  run("regen", () => call("remote_regenerate"), t("URL nueva: la anterior dejó de andar"));
                }}
              >
                <RefreshCw /> {confirmNew ? t("¿Seguro? La URL anterior deja de andar") : t("Generar otra URL secreta")}
              </button>
            </div>
            {test &&
              (test.ok ? (
                <div className="small" style={{ color: "var(--ink)", display: "flex", gap: 6, alignItems: "center" }}>
                  <CircleCheck size={14} /> {t("Funciona: respondió con {n} herramientas.", { n: test.tools })}
                </div>
              ) : (
                <div className="warn-line">
                  <CircleAlert /> {t(TEST_CODES[test.code] ?? "No funcionó.")} {test.detail && <span className="tiny muted mono">{test.detail}</span>}
                </div>
              ))}
            <p className="small muted">
              {st.mode === "local"
                ? t("Pegala en la app de tu compu que pide la URL de un servidor MCP. No sale a internet.")
                : t("En Claude.ai: Ajustes → Conectores → Agregar conector personalizado y pegá la URL. En ChatGPT: Ajustes → Conectores (modo desarrollador). La mayoría de los agentes en la web tiene un lugar parecido.")}
            </p>
          </div>
        )}

        {st.enabled && phase === "action" && (
          <div className="warn-line" style={{ flexWrap: "wrap" }}>
            <CircleAlert /> {t("La primera vez Tailscale pide activar Funnel en tu cuenta.")}
            <button className="btn sm" onClick={() => openUrl(st.action_url)}>
              <ExternalLink /> {t("Activar Funnel")}
            </button>
          </div>
        )}
        {st.enabled && phase === "server_error" && (
          <div className="col" style={{ gap: 6 }}>
            <div className="warn-line">
              <CircleAlert />{" "}
              {busyPort
                ? t("El puerto {p} lo está usando otro programa (por ejemplo el acceso por URL de brain) y con Cloudflare con nombre el puerto es fijo. Cerrá ese programa o apuntá el «Public hostname» a otro puerto. WorkStudio vuelve a probar solo cada 30 segundos.", { p: busyPort })
                : t("El servidor MCP de WorkStudio se cerró apenas arrancó, varias veces seguidas. Este es el último error:")}
            </div>
            {!busyPort && <div className="tiny muted mono">{st.server_error}</div>}
            <button className="btn sm" style={{ alignSelf: "flex-start" }} onClick={() => run("start", () => call("remote_start"))}>
              <RefreshCw /> {t("Reintentar")}
            </button>
          </div>
        )}
        {st.enabled && st.wanted_port > 0 && !st.server_error && (
          <div className="small muted">{t("El puerto {w} lo usa otro programa, así que WorkStudio usa el {p}. La URL no cambia.", { w: st.wanted_port, p: st.port })}</div>
        )}
        {st.enabled && phase === "fatal" && takenBy && (
          <div className="col" style={{ gap: 6 }}>
            <div className="warn-line">
              <CircleAlert />{" "}
              {takenBy === "other"
                ? t("La URL de Tailscale (el puerto 443) la está usando otro programa, y Tailscale da una sola por compu. Apagalo, o usá ngrok o Cloudflare para WorkStudio.")
                : t("La URL de Tailscale la está usando {app}, y Tailscale da una sola por compu. Recomendado: usala en WorkStudio, que ya incluye a {app} y al resto de la familia. {app} deja de publicar la suya y tu IA se conecta a todo con la URL de WorkStudio.", { app: APP_NAMES[takenBy] ?? takenBy })}
            </div>
            <div className="row" style={{ gap: 8, flexWrap: "wrap" }}>
              {takenBy !== "other" && (
                <button className="btn sm primary" disabled={!!busy} onClick={takeover}>
                  {busy === "start" ? <Loader2 className="spin" /> : <Globe />} {t("Usar en WorkStudio (dar de baja la de {app})", { app: APP_NAMES[takenBy] ?? takenBy })}
                </button>
              )}
              <button className="btn sm" disabled={!!busy} onClick={() => run("start", () => call("remote_start"))}>
                <RefreshCw /> {t("Reintentar")}
              </button>
            </div>
          </div>
        )}
        {st.enabled && phase === "fatal" && !takenBy && (
          <div className="col" style={{ gap: 6 }}>
            <div className="warn-line">
              <CircleAlert /> {t("El túnel no puede abrir y reintentar solo no lo arregla. Revisá la sesión o el token y tocá Reintentar.")}
            </div>
            <div className="tiny muted mono">{st.fatal}</div>
            <button className="btn sm" style={{ alignSelf: "flex-start" }} onClick={() => run("start", () => call("remote_start"))}>
              <RefreshCw /> {t("Reintentar")}
            </button>
          </div>
        )}
        {st.missing && (
          <div className="warn-line">
            <CircleAlert /> {t(MISSING[st.missing] ?? st.missing)}
          </div>
        )}

        <div className="row" style={{ gap: 10 }}>
          <Lock size={15} />
          <div style={{ flex: 1, minWidth: 0 }}>
            <div className="small" style={{ fontWeight: 650 }}>
              {t("Solo lectura (recomendado)")}
            </div>
            <div className="tiny muted">
              {st.read_only
                ? t("La IA solo ve y usa las herramientas que leen (buscar, leer, listar). No puede escribir, borrar ni mandarle trabajo a tus agentes.")
                : t("La IA puede usar todas las herramientas, también las que escriben o borran. Usalo solo con IAs en las que confiás.")}
            </div>
          </div>
          <Switch on={st.read_only} onChange={(v) => run("ro", () => call("remote_save", { changes: { read_only: v } }))} label={t("Solo lectura (recomendado)")} />
        </div>
      </section>

      <div className="section-title">{t("Cómo se publica")}</div>
      <section className="card">
        {MODES.map((m) => {
          const ok = installed(st, m);
          return (
            <label key={m} className="server" style={{ cursor: "pointer" }}>
              <input type="radio" name="remote-mode" checked={sel === m} onChange={() => setSel(m)} style={{ marginTop: 3 }} />
              <div style={{ flex: 1, minWidth: 0 }}>
                <div className="server-name">
                  {info[m].name}
                  {info[m].badge && <span className="chip olive">{info[m].badge}</span>}
                  {st.mode === m && <span className="chip">{t("En uso")}</span>}
                  {m !== "local" && (ok ? <span className="chip">{t("Instalado")}</span> : <span className="chip clay">{t("No encontrado")}</span>)}
                </div>
                <div className="small muted">{info[m].sub}</div>
                {!ok && (
                  <button className="link small" onClick={(e) => (e.preventDefault(), openUrl(INSTALL[m]))}>
                    {t("Cómo instalarlo")} <ExternalLink size={12} />
                  </button>
                )}
              </div>
            </label>
          );
        })}
      </section>

      {sel === "tailscale" && (
        <p className="small muted">
          {t("La URL de Tailscale no lleva puerto (https://tu-compu.tu-red.ts.net/…) y hay una sola por compu, así que la usa una app de la familia a la vez. Conviene que sea WorkStudio, que ya incluye a brain, Spaces y las demás. Si otra app la tiene, WorkStudio te pregunta antes de tomarla. El Funnel vive mientras WorkStudio está abierto. En Linux puede hacer falta, una vez: sudo tailscale set --operator=$USER")}
        </p>
      )}
      {sel === "ngrok" && (
        <section className="card card-pad col" style={{ gap: 10 }}>
          <div className="field">
            <label>Authtoken</label>
            <input className="input mono" type="password" value={ngrokToken} onChange={(e) => setNgrokToken(e.target.value)} placeholder={st.has_ngrok_token ? t("Guardado (dejalo vacío para no cambiarlo)") : "2abc…"} />
            <span className="hint">{t("Está en dashboard.ngrok.com → Your Authtoken. Se guarda en ~/.workstudio/remote.json, solo en tu compu.")}</span>
          </div>
          <div className="field">
            <label>{t("Dominio (opcional)")}</label>
            <input className="input mono" value={ngrokDomain} onChange={(e) => setNgrokDomain(e.target.value)} placeholder="tu-nombre.ngrok-free.app" />
            <span className="hint">{t("El dominio gratis de tu cuenta, para que la URL no cambie. La cuenta gratis abre un túnel a la vez: si brain ya usa ngrok, elegí otro servicio acá.")}</span>
          </div>
        </section>
      )}
      {sel === "named" && (
        <section className="card card-pad col" style={{ gap: 10 }}>
          <div className="field">
            <label>{t("Token del túnel")}</label>
            <input className="input mono" type="password" value={cfToken} onChange={(e) => setCfToken(e.target.value)} placeholder={st.has_cf_token ? t("Guardado (dejalo vacío para no cambiarlo)") : "eyJh…"} />
          </div>
          <div className="field">
            <label>{t("Dominio")}</label>
            <input className="input mono" value={cfHost} onChange={(e) => setCfHost(e.target.value)} placeholder="mcp.tudominio.com" />
            <span className="hint">{t("En Cloudflare Zero Trust → Tunnels, el «Public hostname» tiene que apuntar a http://127.0.0.1:{p}.", { p: st.port })}</span>
          </div>
        </section>
      )}
      {dirty && (
        <button className="btn primary" style={{ alignSelf: "flex-start" }} disabled={busy === "save"} onClick={useService}>
          {busy === "save" ? <Loader2 className="spin" /> : <CircleCheck />} {t("Usar este servicio")}
        </button>
      )}

      {st.log.length > 0 && (
        <details className="card card-pad">
          <summary className="small" style={{ cursor: "pointer" }}>
            {t("Registro del túnel")}
          </summary>
          <pre className="code" style={{ marginTop: 10 }}>{st.log.join("\n")}</pre>
        </details>
      )}
    </div>
  );
}

export function UseWithOtherAI({ servers, onChanged, onClients }: { servers: McpServer[]; onChanged: () => void; onClients: () => void }) {
  const t = useT();
  const { apps, settings, saveSettings } = useStore();
  const [how, setHow] = useState<"local" | "url">("local");
  const [preview, setPreview] = useState<Preview | null>(null);
  const family = settings?.mcp_family !== false;
  const mine = servers.filter((s) => s.source.startsWith("app:"));
  const added = servers.filter((s) => !s.source.startsWith("app:") && s.enabled && s.ready && !s.url);

  useEffect(() => {
    call<Preview>("mcp_preview").then(setPreview);
  }, [servers, family]);

  const setFamily = async (v: boolean) => {
    await saveSettings({ mcp_family: v });
    onChanged();
  };
  const empty = preview && preview.members.length === 0;

  return (
    <div className="col" style={{ gap: 16 }}>
      <p className="muted" style={{ maxWidth: 760 }}>
        {t("Otras IAs (Claude, ChatGPT, Codex, Cursor, Gemini…) pueden usar las herramientas de WorkStudio a través de un solo servidor, workstudio. Elegí qué lleva y cómo se conecta.")}
      </p>

      <div className="section-title">{t("Qué incluye")}</div>
      <section className="card">
        <div className="server">
          <Glyph icon="sparkles" color="olive" />
          <div style={{ flex: 1, minWidth: 0 }}>
            <div className="server-name">{t("Apps de la familia WorkStudio")}</div>
            <div className="small muted">{t("brain, Lumina, OpenBlocks, OpenCue y Spaces. Apagado, la otra IA solo recibe los servidores que agregaste vos.")}</div>
          </div>
          <Switch on={family} onChange={setFamily} label={t("Apps de la familia WorkStudio")} />
        </div>
        {family &&
          mine.map((s) => {
            const app = apps.find((a) => s.source === `app:${a.id}`);
            return (
              <div key={s.name} className="server" style={{ paddingLeft: 40 }}>
                {app ? <Glyph icon={app.icon} color={app.color} /> : <Glyph icon="box" color="ink" />}
                <div style={{ flex: 1, minWidth: 0 }}>
                  <div className="server-name">{app?.name ?? s.name}</div>
                  {!s.ready && (
                    <div className="warn-line">
                      <CircleAlert /> {s.problem}
                    </div>
                  )}
                </div>
                <Switch
                  on={s.enabled}
                  onChange={async (v) => {
                    await call("mcp_toggle", { name: s.name, enabled: v });
                    onChanged();
                  }}
                  label={t("Incluir {name}", { name: s.name })}
                />
              </div>
            );
          })}
        {family && mine.length === 0 && <div className="empty">{t("Instalá brain, Lumina u OpenCue para compartir sus herramientas.")}</div>}
        <div className="server">
          <Glyph icon="box" color="ink" />
          <div style={{ flex: 1, minWidth: 0 }}>
            <div className="server-name">{t("Agregados por vos")}</div>
            <div className="small muted">{added.length ? added.map((s) => s.name).join(", ") : t("Ninguno todavía (Servidores → Agregar servidor).")}</div>
          </div>
        </div>
      </section>
      <p className="small muted" style={{ marginTop: -8 }}>
        {t("Vale para las IAs que conectes, la URL y las terminales de WorkStudio. El chat de WorkStudio elige sus herramientas con sus propios botones.")}
      </p>
      {empty && (
        <div className="warn-line">
          <CircleAlert /> {t("Así como está, el servidor no lleva nada: prendé las apps de la familia o agregá un servidor.")}
        </div>
      )}

      <div className="section-title">{t("Cómo se conecta")}</div>
      <div className="seg" style={{ alignSelf: "flex-start" }}>
        <button className={how === "local" ? "on" : ""} onClick={() => setHow("local")}>
          <Monitor /> {t("En esta compu")}
        </button>
        <button className={how === "url" ? "on" : ""} onClick={() => setHow("url")}>
          <Globe /> {t("Por URL (nube)")}
        </button>
      </div>

      {how === "local" && preview && (
        <div className="col" style={{ gap: 16 }}>
          <section className="card card-pad row" style={{ gap: 12 }}>
            <div style={{ flex: 1, minWidth: 0 }}>
              <b>{t("Con un clic")}</b>
              <p className="small muted">{t("Claude Code, Claude Desktop, Codex, Cursor, Gemini CLI y Windsurf: WorkStudio escribe el servidor en su config por vos.")}</p>
            </div>
            <button className="btn primary" onClick={onClients}>
              <Link2 /> {t("Conectar una app")}
            </button>
          </section>
          <section className="card card-pad col" style={{ gap: 10 }}>
            <b>{t("A mano")}</b>
            <p className="small muted">
              {t("Para cualquier otra IA que acepte un comando. Incluye: {list}. Cada vez que la IA lo arranca, WorkStudio levanta esos servidores y le pasa sus herramientas juntas.", { list: preview.members.join(", ") || "—" })}
            </p>
          </section>
          <section className="card card-pad col" style={{ gap: 10 }}>
            <b>Claude Code · Cursor · Claude Desktop</b>
            <pre className="code">{preview.claude}</pre>
          </section>
          <section className="card card-pad col" style={{ gap: 10 }}>
            <b>{t("Codex (config.toml)")}</b>
            <pre className="code">{preview.codex}</pre>
          </section>
          <section className="card card-pad col" style={{ gap: 10 }}>
            <b>{t("Workspace de las terminales")}</b>
            <p className="small muted">{t("Ahí viven .mcp.json (Claude Code), .cursor/mcp.json, .gemini/settings.json, .vscode/mcp.json y un AGENTS.md que explica las herramientas.")}</p>
            <CopyLine text={preview.workspace} />
          </section>
        </div>
      )}
      {how === "url" && <RemotePanel />}
    </div>
  );
}

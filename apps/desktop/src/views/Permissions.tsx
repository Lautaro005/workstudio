import { useCallback, useEffect, useState } from "react";
import { ExternalLink, FolderOpen, Loader2, Trash2 } from "../components/icons";
import { Glyph } from "../components/ui";
import { call, type FolderAccess, type FolderUse, type PermissionReport } from "../lib/api";
import { useT } from "../lib/i18n";
import { reveal } from "../lib/open";
import { useStore } from "../lib/store";

const FOLDERS: [string, string, string][] = [
  ["desktop", "Escritorio", "Si tu vault, tus spaces o la carpeta de un chat están ahí."],
  ["documents", "Documentos", "Si tu vault, tus spaces o la carpeta de un chat están ahí."],
  ["downloads", "Descargas", "Para adjuntar o trabajar con lo que bajaste."],
  ["volumes", "Discos externos y de red", "Si trabajás con una carpeta que está en otro disco."],
  ["cloud", "iCloud Drive y otras nubes", "Si trabajás con una carpeta sincronizada."],
];
const REST: [string, string, string][] = [
  ["full_disk", "Acceso total al disco", "Opcional. Abre todas las carpetas de una vez y macOS no vuelve a preguntar por ninguna."],
  ["microphone", "Micrófono", "Para dictar mensajes en el chat."],
  ["speech", "Reconocimiento de voz", "Pasa a texto lo que dictás. macOS lo pide la primera vez que dictás."],
  ["notifications", "Notificaciones", "Para mostrar los avisos de tus apps. Cuáles se muestran lo elegís en Ajustes → Notificaciones."],
];
const FIRST = 4;

/** Settings → Permissions: what the system lets WorkStudio do, and which folders each chat,
 * project and automation may use. Opening this page never makes the system ask. */
export function Permissions() {
  const t = useT();
  const { toast, go, openChatId, showDetails, apps } = useStore();
  const [rep, setRep] = useState<PermissionReport | null>(null);
  const [failed, setFailed] = useState("");
  const [busy, setBusy] = useState("");
  const [open, setOpen] = useState<Record<string, boolean>>({});
  const load = useCallback(
    () =>
      call<PermissionReport>("permissions_list")
        .then((r) => (setRep(r), setFailed("")))
        .catch((e) => setFailed(String(e))),
    [],
  );
  useEffect(() => {
    load();
    // Back from System Settings: read again what can be read without asking.
    window.addEventListener("focus", load);
    return () => window.removeEventListener("focus", load);
  }, [load]);

  if (failed)
    return (
      <section className="card card-pad col" style={{ alignItems: "flex-start" }}>
        <p>{t("No pude leer los permisos: {e}", { e: failed })}</p>
        <button className="btn" onClick={load}>
          {t("Reintentar")}
        </button>
      </section>
    );
  if (!rep) return <section className="card card-pad muted">{t("Leyendo los permisos…")}</section>;

  const mac = rep.os === "macos";
  const stateOf = (id: string) => rep.system.find((p) => p.id === id)?.state ?? "unknown";
  const settings = (id: string) => call("permissions_open_settings", { id }).catch((e) => toast(String(e), "error"));
  const ask = async (id: string) => {
    setBusy(id);
    try {
      if (id === "microphone") {
        const s = await navigator.mediaDevices.getUserMedia({ audio: true });
        s.getTracks().forEach((x) => x.stop());
      } else if ((await call<string>("permissions_request", { id })) === "denied") {
        toast(t("macOS no dio el acceso. Se cambia en Ajustes del Sistema."), "error");
      }
    } catch (e) {
      toast(id === "microphone" ? t("macOS no dio el acceso. Se cambia en Ajustes del Sistema.") : String(e), "error");
    } finally {
      setBusy("");
      load();
    }
  };
  const setMode = async (uses: FolderUse[], mode: "" | "read" | "edit") => {
    try {
      for (const u of uses) await call("permissions_folder_mode", { kind: u.kind, id: u.id, mode });
      if (!mode) toast(t("Listo: ya no usa esa carpeta"), "success");
    } catch (e) {
      toast(String(e), "error");
    } finally {
      load();
    }
  };

  const system = ([id, title, why]: [string, string, string]) => {
    const st = stateOf(id);
    const canAsk = id === "microphone" || FOLDERS.some(([f]) => f === id);
    return (
      <div key={id} className="set-row">
        <div className="txt">
          <b>{t(title)}</b>
          <small>{t(why)}</small>
        </div>
        {id !== "notifications" && (
          <span className={`chip ${st === "granted" ? "olive" : st === "denied" ? "clay" : ""}`}>
            {st === "granted" ? t("Permitido") : st === "denied" ? t("Bloqueado") : id === "full_disk" ? t("Sin activar") : t("Sin pedir")}
          </span>
        )}
        {canAsk && st === "unknown" ? (
          <button className="btn sm" onClick={() => ask(id)} disabled={!!busy}>
            {busy === id && <Loader2 className="spin" />} {t("Dar acceso")}
          </button>
        ) : (
          <button className="btn sm" onClick={() => settings(id)} title={t("Abrir Ajustes del Sistema")}>
            {t("Cambiar")} <ExternalLink />
          </button>
        )}
      </div>
    );
  };

  const kind = (u: FolderUse) => (u.kind === "chat" ? t("Chat") : u.kind === "project" ? t("Proyecto") : t("Automatización"));
  const visit = (u: FolderUse) => {
    if (u.kind === "chat") openChatId(u.id);
    if (u.kind === "app") return showDetails(u.id);
    go(u.kind === "automation" ? "automations" : "chat");
  };
  const folder = (f: FolderAccess) => {
    const own = f.used_by.filter((u) => u.kind !== "app");
    const shown = open[f.path] ? f.used_by : f.used_by.slice(0, FIRST);
    return (
      <div key={f.path} className="perm-folder">
        <div className="perm-path">
          <FolderOpen />
          <button className="link mono" onClick={() => reveal(f.path)} title={t("Mostrar la carpeta")}>
            {f.path}
          </button>
          <span className="spacer" />
          {own.length > 1 && (
            <button className="btn sm danger" onClick={() => window.confirm(t("¿Quitarles esta carpeta a los {n} que la usan? La carpeta no se borra.", { n: own.length })) && setMode(own, "")}>
              {t("Quitar a todos")}
            </button>
          )}
        </div>
        {shown.map((u) => {
          const app = u.kind === "app" ? apps.find((a) => a.id === u.id) : undefined;
          return (
            <div key={`${u.kind}:${u.id}`} className="perm-use">
              {app && <Glyph icon={app.icon} color={app.color} className="xs" />}
              <button className="perm-who" onClick={() => visit(u)}>
                <span>{u.name || t("Sin título")}</span>
                <small>{app ? t("La carpeta donde guarda sus cosas. Se cambia en la app.") : kind(u)}</small>
              </button>
              {!app && (
                <>
                  <div className="seg" role="group" aria-label={t("Qué puede hacer en la carpeta")}>
                    <button className={u.mode !== "edit" ? "on" : ""} aria-pressed={u.mode !== "edit"} onClick={() => setMode([u], "read")}>
                      {t("Leer")}
                    </button>
                    <button className={u.mode === "edit" ? "on" : ""} aria-pressed={u.mode === "edit"} onClick={() => setMode([u], "edit")}>
                      {t("Leer y editar")}
                    </button>
                  </div>
                  <button className="icon-btn sm" onClick={() => setMode([u], "")} title={t("Quitarle la carpeta")} aria-label={t("Quitarle la carpeta a {name}", { name: u.name })}>
                    <Trash2 />
                  </button>
                </>
              )}
            </div>
          );
        })}
        {f.used_by.length > FIRST && (
          <button className="btn sm ghost perm-more" onClick={() => setOpen((o) => ({ ...o, [f.path]: !o[f.path] }))}>
            {open[f.path] ? t("Ver menos") : t("Ver los {n}", { n: f.used_by.length })}
          </button>
        )}
      </div>
    );
  };

  return (
    <div className="col" style={{ gap: 26 }}>
      {mac ? (
        <>
          <div>
            <h2 className="set-title">{t("Carpetas de tu Mac")}</h2>
            <p className="set-lead">{t("macOS protege estas carpetas y pregunta la primera vez que se usan. WorkStudio pregunta una sola vez por cada una, también en nombre de las apps que abre.")}</p>
            <section className="card">{FOLDERS.map(system)}</section>
          </div>
          <div>
            <h2 className="set-title">{t("Otros permisos de macOS")}</h2>
            <section className="card">{REST.map(system)}</section>
            <p className="set-note">{t("Después de actualizar WorkStudio, macOS puede volver a preguntar una vez.")}</p>
          </div>
        </>
      ) : (
        <div>
          <h2 className="set-title">{t("Permisos del sistema")}</h2>
          <section className="card card-pad">
            <p>{rep.os === "windows" ? t("Windows no pide permiso para entrar a tus carpetas. El micrófono se cambia en Configuración → Privacidad y seguridad.") : t("Linux no pide permiso para entrar a tus carpetas: WorkStudio puede leer las que puede leer tu usuario.")}</p>
          </section>
        </div>
      )}
      <div>
        <h2 className="set-title">{t("Carpetas en uso")}</h2>
        <p className="set-lead">{t("Las que elegiste para un chat, un proyecto o una automatización, y qué puede hacer la IA en cada una.")}</p>
        <section className="card">
          {rep.folders.length === 0 && <div className="empty">{t("Ninguna todavía. Se suman al elegir una carpeta de trabajo en el chat.")}</div>}
          {rep.folders.map(folder)}
        </section>
      </div>
      <div>
        <h2 className="set-title">{t("Desde afuera de tu compu")}</h2>
        <section className="card">
          <div className="set-row">
            <div className="txt">
              <b>{t("Acceso por URL")}</b>
              <small>{t("Deja que una IA de la nube use las herramientas de tus apps con una dirección secreta.")}</small>
            </div>
            <button className="btn sm" onClick={() => go("mcp")}>
              {t("Ver en MCP")}
            </button>
          </div>
        </section>
      </div>
    </div>
  );
}

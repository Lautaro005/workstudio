// Where "Abrir" takes an app: inside WorkStudio, or to the app's own window.
import { call, type AppDef } from "../lib/api";
import { hasOwnWindow, opensOutside, useStore } from "../lib/store";
import { useT } from "../lib/i18n";

export function WhereToggle({ app }: { app: AppDef }) {
  const { settings, saveSettings, route, showDetails } = useStore();
  const t = useT();
  if (!hasOwnWindow(app)) return <span className="where-fixed">{app.kind === "native" ? t("Siempre en su app") : t("Siempre en WorkStudio")}</span>;
  const outside = opensOutside(app, settings);
  const set = (own: boolean) => {
    if (own === outside) return;
    const rest = (settings?.own_window ?? []).filter((x) => x !== app.id);
    saveSettings({ own_window: own ? [...rest, app.id] : rest });
    // Changed from the app's own page: stay on it instead of jumping into the app.
    if (route === `app:${app.id}`) showDetails(app.id);
    if (own) call("embed_close", { id: app.id }).catch(() => {});
  };
  return (
    <div className="seg where" role="group" aria-label={t("Dónde se abre {name}", { name: app.name })}>
      <button className={outside ? "" : "on"} aria-pressed={!outside} onClick={() => set(false)}>
        {t("Desde WorkStudio")}
      </button>
      <button className={outside ? "on" : ""} aria-pressed={outside} onClick={() => set(true)}>
        {t("Desde la app")}
      </button>
    </div>
  );
}

// The gear in the chat header: how a local model (Ollama or llama.cpp) answers in this chat.
// Thinking, sampling (temperature, top-p…), answer length, seed and whether it gets tools.
// Empty fields keep the model's own defaults. The values are saved in the chat (`Chat.params`)
// and can be made the default for new chats (`settings.chat_params`).
import { Settings as Gear, RotateCcw } from "../icons";
import { usePopover, Switch } from "../ui";
import { useT } from "../../lib/i18n";
import { isDefaultParams, type ChatParams } from "../../lib/api";

type NumKey = "temperature" | "top_p" | "top_k" | "min_p" | "repeat_penalty" | "max_tokens" | "seed";

/** Sliders: [key, label, min, max, step, what it does]. */
const SLIDERS: [NumKey, string, number, number, number, string][] = [
  ["temperature", "Temperatura", 0, 2, 0.05, "Más alta, respuestas más variadas; más baja, más precisas."],
  ["top_p", "Top P", 0, 1, 0.01, "Solo elige entre las palabras que suman esta probabilidad."],
  ["min_p", "Min P", 0, 1, 0.01, "Descarta las palabras mucho menos probables que la mejor."],
  ["repeat_penalty", "Penalización por repetir", 0.5, 2, 0.01, "Más de 1 hace que se repita menos."],
];
/** Whole numbers: [key, label, placeholder]. */
const NUMBERS: [NumKey, string, string][] = [
  ["top_k", "Top K", "40"],
  ["max_tokens", "Máximo de tokens", "auto"],
  ["seed", "Semilla", "auto"],
];

export function ModelSettings({
  params,
  onChange,
  local,
  canTools,
  onMakeDefault,
}: {
  params: ChatParams;
  onChange: (p: ChatParams) => void;
  /** The chat's model is Ollama or llama.cpp. */
  local: boolean;
  /** The model can call tools at all. */
  canTools: boolean;
  onMakeDefault: () => void;
}) {
  const t = useT();
  const pop = usePopover();
  const set = (k: keyof ChatParams, v: unknown) => onChange({ ...params, [k]: v });
  const changed = !isDefaultParams(params);
  const effort = ["low", "medium", "high"].includes(params.think ?? "");
  return (
    <div ref={pop.ref} style={{ position: "relative" }}>
      <button
        className={`icon-btn sm gear-btn ${pop.open ? "on" : ""}`}
        onClick={() => pop.setOpen(!pop.open)}
        title={t("Ajustes del modelo")}
        aria-label={t("Ajustes del modelo")}
        aria-expanded={pop.open}
      >
        <Gear />
        {changed && local && <span className="gear-dot" />}
      </button>
      {pop.open && (
        <div className="popover model-settings" role="dialog" aria-label={t("Ajustes del modelo")}>
          <div className="ms-head">
            <b>{t("Ajustes del modelo")}</b>
            <span className="spacer" />
            <button className="btn sm ghost" onClick={() => onChange({})} disabled={!changed} title={t("Volver a lo que trae el modelo")}>
              <RotateCcw /> {t("Restablecer")}
            </button>
          </div>
          {!local && <div className="ms-note">{t("Estos ajustes son para modelos locales (Ollama y llama.cpp). Claude Code, Codex, Gemini y los agentes de OpenCue usan los suyos.")}</div>}
          <fieldset disabled={!local} className="ms-body">
            <div className="ms-row">
              <div className="ms-label">
                {t("Pensar")}
                <span className="hint">{t("Que razone antes de responder, si el modelo sabe hacerlo.")}</span>
              </div>
              <div className="seg sm">
                {[
                  ["", t("Auto")],
                  ["on", t("Sí")],
                  ["off", t("No")],
                ].map(([v, l]) => (
                  <button key={v} className={(params.think ?? "") === v || (v === "on" && effort) ? "on" : ""} onClick={() => set("think", v)}>
                    {l}
                  </button>
                ))}
              </div>
            </div>
            {(params.think === "on" || effort) && (
              <div className="ms-row sub">
                <div className="ms-label">
                  {t("Esfuerzo")}
                  <span className="hint">{t("Para los modelos que lo aceptan, como gpt-oss.")}</span>
                </div>
                <div className="seg sm">
                  {[
                    ["on", t("Normal")],
                    ["low", t("Bajo")],
                    ["medium", t("Medio")],
                    ["high", t("Alto")],
                  ].map(([v, l]) => (
                    <button key={v} className={params.think === v ? "on" : ""} onClick={() => set("think", v)}>
                      {l}
                    </button>
                  ))}
                </div>
              </div>
            )}
            {SLIDERS.map(([k, label, min, max, step, hint]) => {
              const v = params[k] as number | null | undefined;
              const on = v != null;
              return (
                <div className="ms-slider" key={k}>
                  <div className="ms-label">
                    {t(label)}
                    <span className="hint">{t(hint)}</span>
                  </div>
                  <div className="ms-ctl">
                    <input
                      type="range"
                      min={min}
                      max={max}
                      step={step}
                      value={on ? v : (min + max) / 2}
                      className={on ? "" : "unset"}
                      aria-label={t(label)}
                      onChange={(e) => set(k, Number(e.target.value))}
                    />
                    <span className="ms-val mono">{on ? v!.toFixed(2) : t("auto")}</span>
                    <button className="icon-btn xs" onClick={() => set(k, null)} disabled={!on} title={t("Usar el del modelo")} aria-label={t("Usar el del modelo")}>
                      <RotateCcw />
                    </button>
                  </div>
                </div>
              );
            })}
            <div className="ms-numbers">
              {NUMBERS.map(([k, label, ph]) => (
                <label key={k} className="ms-num">
                  <span>{t(label)}</span>
                  <input
                    type="number"
                    inputMode="numeric"
                    min={k === "seed" ? undefined : 1}
                    step={1}
                    placeholder={t(ph)}
                    value={(params[k] as number | null | undefined) ?? ""}
                    onChange={(e) => {
                      const raw = e.target.value.trim();
                      const n = Math.trunc(Number(raw));
                      set(k, raw === "" || !Number.isFinite(n) ? null : k === "seed" ? n : Math.max(1, n));
                    }}
                  />
                </label>
              ))}
            </div>
            <div className="ms-row">
              <div className="ms-label">
                {t("Herramientas")}
                <span className="hint">
                  {canTools
                    ? t("Deja que el modelo use las tools: las apps que prendés con + y leer los archivos y la carpeta del chat.")
                    : t("Este modelo no sabe usar herramientas.")}
                </span>
              </div>
              <Switch on={canTools && !params.no_tools} disabled={!canTools} onChange={(v) => set("no_tools", !v)} label={t("Herramientas")} />
            </div>
          </fieldset>
          <div className="ms-foot">
            <span className="tiny muted">{t("Se guarda en este chat.")}</span>
            <span className="spacer" />
            <button className="btn sm ghost" disabled={!local} onClick={() => (onMakeDefault(), pop.setOpen(false))}>
              {t("Usar en chats nuevos")}
            </button>
          </div>
        </div>
      )}
    </div>
  );
}

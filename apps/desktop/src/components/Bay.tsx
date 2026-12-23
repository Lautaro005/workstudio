// The patch bay: every app is a cable that plugs into one MCP block, and the block plugs into
// the user's AIs. It's the real state, not an illustration: a cable is there when the app's tools
// are in the shared server, in the app's colour while it runs and white while it's stopped.
import { type AppDef, type AppStatus, type McpClient, type McpServer } from "../lib/api";
import { useT } from "../lib/i18n";

/** Height of a module and space between two (also in app.css, `.mod` and `.bay-apps`). */
const ROW = 84;
const GAP = 10;
/** Centre of a jack from the outer edge of its module: 12 of padding, 1.5 of border, half a jack. */
const JACK_X = 29.5;
const CABLES = 92;
const HUB = 172;

export const cableColor = (id: string) => `var(--app-${["brain", "opencue", "lumina", "openblocks", "spaces"].includes(id) ? id : "other"})`;

export const serverOf = (servers: McpServer[], id: string) => servers.find((s) => s.source === `app:${id}`);
export const plugged = (s?: McpServer) => !!s && s.enabled && s.ready;

export function JackArt({ on, color }: { on: boolean; color: string }) {
  return (
    <svg viewBox="0 0 32 32" aria-hidden>
      <circle className="ring" cx="16" cy="16" r="13" fill="#fff" stroke="#111" strokeWidth="2.5" />
      <circle cx="16" cy="16" r="5.5" fill="#111" />
      <circle className={`plug ${on ? "" : "out"}`} cx="16" cy="16" r="9.4" fill={color} stroke="#111" strokeWidth="2" />
    </svg>
  );
}

function Cable({ d, color, on }: { d: string; color: string; on: boolean }) {
  return (
    <g className={`cable ${on ? "" : "out"}`} fill="none" strokeLinecap="round">
      <path d={d} stroke="var(--cable-edge, #111)" strokeWidth="11" />
      <path d={d} stroke={color} strokeWidth="8" />
    </g>
  );
}

const curve = (x1: number, y1: number, x2: number, y2: number, sag: number) => {
  const m = (x1 + x2) / 2;
  return `M${x1} ${y1}C${m} ${y1 + sag} ${m} ${y2 + sag} ${x2} ${y2}`;
};

/** The three right columns of the bay: cables, the MCP block and the AIs that use it. */
export function BayRight({ apps, statuses, servers, clients, go }: { apps: AppDef[]; statuses: Record<string, AppStatus>; servers: McpServer[]; clients: McpClient[]; go: (r: string) => void }) {
  const t = useT();
  const n = Math.max(apps.length, 2);
  const height = n * ROW + (n - 1) * GAP;
  const top = 88;
  const step = (height - top - 36) / (n - 1);
  const hubY = (i: number) => top + i * step;
  const rowY = (i: number) => i * (ROW + GAP) + ROW / 2;
  const has = (c: McpClient) => c.connected.includes("workstudio");
  const list = [...clients].sort((a, b) => Number(has(b)) - Number(has(a)) || Number(b.detected) - Number(a.detected)).slice(0, n);
  const jack = (key: string, x: number, y: number, on: boolean, color: string) => (
    <g key={key} transform={`translate(${x - 16} ${y - 16})`}>
      <circle cx="16" cy="16" r="13" fill="#fff" stroke="#111" strokeWidth="2.5" />
      <circle cx="16" cy="16" r="5.5" fill="#111" />
      {on && <circle cx="16" cy="16" r="9.4" fill={color} stroke="#111" strokeWidth="2" />}
    </g>
  );
  const colorOf = (a: AppDef) => (statuses[a.id]?.running ? cableColor(a.id) : "#fff");
  return (
    <>
      <div className="bay-cables" aria-hidden>
        <svg width={CABLES + HUB + 60} height={height}>
          {apps.map((a, i) => (
            <Cable key={a.id} d={curve(-JACK_X, rowY(i), CABLES + JACK_X, hubY(i), 24)} color={colorOf(a)} on={plugged(serverOf(servers, a.id))} />
          ))}
          {list.map((c, i) => (
            <Cable key={c.id} d={`M${CABLES + HUB - JACK_X} ${hubY(i)}H${CABLES + HUB + 34}`} color="var(--brand)" on={has(c)} />
          ))}
          {apps.map((a, i) => serverOf(servers, a.id) && jack(a.id, CABLES + JACK_X, hubY(i), plugged(serverOf(servers, a.id)), colorOf(a)))}
          {list.map((c, i) => jack(c.id, CABLES + HUB - JACK_X, hubY(i), has(c), "var(--brand)"))}
          {list.map((c, i) => jack(`${c.id}-end`, CABLES + HUB + 34, hubY(i), has(c), "var(--brand)"))}
        </svg>
      </div>
      <button className="bay-hub" style={{ height }} onClick={() => go("mcp")} title={t("Configurar el servidor MCP")}>
        <span style={{ position: "absolute", inset: "14px 0 auto" }}>
          <b>{t("Un solo MCP")}</b>
          <span className="mono">workstudio</span>
        </span>
      </button>
      <div className="bay-clients">
        {list.map((c, i) => (
          <button key={c.id} className={`bay-client ${has(c) ? "" : "off"}`} style={{ top: hubY(i) - 16 }} onClick={() => go("mcp")} title={has(c) ? t("{name} usa el servidor de WorkStudio", { name: c.name }) : t("{name} todavía no usa el servidor de WorkStudio", { name: c.name })}>
            {c.name}
          </button>
        ))}
      </div>
    </>
  );
}

/** Welcome: the same picture, small and still. */
export function MiniBay() {
  const ids = ["brain", "opencue", "lumina", "openblocks", "spaces"];
  const x = (i: number) => 28 + i * 66;
  const hub = (i: number) => 160 + (i - 2) * 38;
  return (
    <svg className="bay-mini" viewBox="0 0 320 236" aria-hidden>
      <rect x="54" y="150" width="212" height="70" rx="6" fill="#fff" stroke="#111" strokeWidth="2" />
      {ids.map((id, i) => {
        const d = `M${x(i)} 34C${x(i)} 104 ${hub(i)} 104 ${hub(i)} 184`;
        const color = id === "brain" ? "#111" : cableColor(id);
        return (
          <g key={id} fill="none" strokeLinecap="round">
            <path d={d} stroke="#111" strokeWidth="13" />
            <path d={d} stroke={color} strokeWidth="9.5" />
            {[
              [x(i), 34],
              [hub(i), 184],
            ].map(([cx, cy]) => (
              <g key={cy}>
                <circle cx={cx} cy={cy} r="14" fill="#fff" stroke="#111" strokeWidth="2.5" />
                <circle cx={cx} cy={cy} r="9.5" fill={color} stroke="#111" strokeWidth="2" />
              </g>
            ))}
          </g>
        );
      })}
    </svg>
  );
}

<p align="center"><img src="assets/logo.svg" width="88" alt=""></p>

<h1 align="center">AI WorkStudio</h1>

<p align="center"><b>Your local AI apps in one studio.</b><br>
brain remembers, Lumina listens, OpenCue works, OpenBlocks takes notes — WorkStudio brings them together like a workspace:<br>
status, notifications, updates, shared MCP servers, a chat with a second brain, automations and up to six terminals at once. macOS, Windows and Linux.</p>

<p align="center"><a href="https://lautaro005.github.io/workstudio/">Website</a> · <a href="https://lautaro005.github.io/workstudio/docs.html">Docs</a> · <a href="https://github.com/Lautaro005/workstudio/releases">Releases</a> · <a href="CHANGELOG.md">Changelog</a></p>

## Install

macOS / Linux:

```bash
curl -fsSL https://raw.githubusercontent.com/Lautaro005/workstudio/main/install.sh | sh
```

With brain, Lumina, OpenCue, OpenBlocks and Spaces too:

```bash
curl -fsSL https://raw.githubusercontent.com/Lautaro005/workstudio/main/install.sh | sh -s -- --all
```

Windows (PowerShell):

```powershell
irm https://raw.githubusercontent.com/Lautaro005/workstudio/main/install.ps1 | iex
```

On macOS the app goes to `/Applications/AI WorkStudio.app` (or `~/Applications` with `--user`), on Linux to
`~/.local/opt/workstudio` with a menu entry, on Windows to your user's programs. All of them add a `workstudio`
command: `workstudio` opens it, `workstudio update` updates it, `workstudio uninstall` removes it (your settings in
`~/.workstudio` stay). No release yet for your platform? Add `--build` to build from source (needs git, Node and Rust).

## What it does

| | |
|---|---|
| **Workspace** | Home with every app's status and version; sidebar with live status; Google-style app launcher; ⌘K palette. Spanish and English. |
| **Apps inside** | brain, Lumina, OpenBlocks and Spaces open right inside WorkStudio (with the preferences of their own window). In Settings → Apps a toggle per app sends it to its own window instead; WorkStudio then only shows whether it is running. OpenCue always opens in its own window. |
| **Chat** | Like Claude's: talk to Claude Code, Codex, Gemini, any Ollama or llama.cpp model or an OpenCue agent (@name). Projects with instructions, knowledge files and a working folder; attach files and photos; skills from every tool under titles, searched with `/`; artifacts in a side panel and in Chat → Artifacts; autocompact for local models; share a chat as Markdown or PDF; brain, Lumina, OpenBlocks and web search from the + menu. Conversations stay in `~/.workstudio/chats`. |
| **Second brain** | Your OpenBlocks vault as the chat's context folder, after Ben AI's method: the AI reads the `AGENTS` routing map first, saves insights (not raw data), keeps the structure fixed and puts the business first. Three built-in skills set it up, update it and clean it. |
| **Automations** | Prompts that run on a schedule (daily, chosen weekdays, every N minutes or by hand) as a new chat, with the model, pills, skills, project and folder you pick. Templates for the daily update and the weekly health check. |
| **Terminals** | Up to six real terminals in a grid. Profiles for Claude Code, Codex, Gemini CLI, Cursor Agent, brain, lumina and opencue. |
| **One MCP server** | `workstudio mcp` joins the tools of your apps (and the servers you add) under one server, named `<app>__<tool>`. Terminals and the chat get it automatically; connect Claude Code, Claude Desktop, Codex, Cursor, Gemini or Windsurf with one click (with a backup), or share it by URL with cloud AIs through Tailscale, ngrok or Cloudflare. |
| **Notifications** | brain vault changes, Lumina meetings, apps that start or stop, new versions — in the app and as system notifications. Each one carries the logo of the app it comes from. |
| **Updates** | Checks GitHub releases and npm every few hours; updates each app and CLI from a terminal and reads the installed version again when the command ends; WorkStudio updates itself (signed bundles). |
| **Models** | Settings → Models: choose which models of each provider show in the chat picker and add your own by ID. |
| **llama.cpp** | Start `llama-server` from Apps and use Llama Chat inside WorkStudio or in the browser, with the MCP servers of brain, Lumina, OpenBlocks and OpenCue already added. |

### One MCP server

`workstudio mcp` is an MCP server that starts the servers of your apps, merges their tools and routes each call:
`brain__search_knowledge`, `lumina__…`, `opencue__…`. Agents see one server instead of a long list.
`workstudio mcp --only brain,lumina,openblocks,web` limits it; `web` adds WorkStudio's own `web__search` and `web__fetch`.

WorkStudio writes it to `~/.workstudio/mcp/claude.json` and to a workspace folder (`~/.workstudio/workspace`) that
agent terminals start in:

- **Claude Code** → `claude --mcp-config ~/.workstudio/mcp/claude.json`
- **Codex** → `codex -c mcp_servers.workstudio.command=… -c mcp_servers.workstudio.args=[…]` (your `config.toml` is untouched)
- **Gemini CLI** → `.gemini/settings.json` in the workspace
- **Cursor Agent** → `.cursor/mcp.json` in the workspace; VS Code → `.vscode/mcp.json`

**MCP → Use with another AI** chooses whether the family apps (brain, Lumina, OpenBlocks, OpenCue) go in it, and how
another AI reaches it: on this computer (one-click clients or the config to copy) or **by URL** for cloud AIs
(Claude.ai, ChatGPT, Manus…). By URL, WorkStudio runs `workstudio mcp --http` on `127.0.0.1:8771` and publishes it with
Tailscale Funnel (recommended, fixed URL), ngrok or Cloudflare (quick or named), with a secret token in the URL and
read-only tools by default.

HTTP servers you add are passed next to it, as they are. The servers it carries:

| App | Server |
|---|---|
| brain | `uv run --directory ~/.brain python server.py` |
| Lumina | `lumina mcp` |
| OpenCue | `opencue mcp-serve --agent <id>` (pick the agent in MCP) |
| OpenBlocks | `openblocks mcp` |
| Spaces | `spaces mcp` |

### The chat

| Model | How it runs |
|---|---|
| Claude Code (Opus / Sonnet / Haiku *latest* and each version: Opus 5.5, Sonnet 5.5, Haiku 5.5, Fable 5.1, Opus 5 … Haiku 4.5) | `claude -p` headless with your login, only the `workstudio` server (`--strict-mcp-config`) and no built-in tools |
| Codex (default, a *latest* per family and every version: your account's models from `~/.codex/models_cache.json` first, then the GPT versions Codex knows) | `codex exec --json`, read-only sandbox, `workstudio` passed with `-c` |
| Gemini CLI | `gemini -p` in a folder whose `.gemini/settings.json` has only `workstudio` |
| Ollama | `/api/chat` from WorkStudio, which runs the tool calls itself |
| llama.cpp | `llama-server`'s `/v1/chat/completions` (streaming, tool calls); models from `GET /models` (router mode) or `/v1/models`; WorkStudio runs the tool calls itself |
| OpenCue agent | OpenCue's `send_to_agent`: the agent answers with its own tools (the pills don't apply). Pick it in the menu or type `@name` |

- **Projects** (`~/.workstudio/projects`): instructions, knowledge files (their text goes with every message), a
  working folder, always-on skills, default model and tools.
- **Working folder**: read-only by default; switch it to *Edits* to let the model create and edit files and run
  commands there. Claude Code gets `Read/Glob/Grep` (+ `Edit/Write/Bash`) with `--add-dir`; Codex `-C` with a
  read-only or workspace-write sandbox; Gemini `--include-directories`; Ollama and llama.cpp WorkStudio's read-only `fs__*` tools.
- **Files**: attach, drop or paste; copied to `~/.workstudio/chats/files/<chat>`.
- **Skills**: `SKILL.md` folders (and brain's flat `skills/<name>.md`) from every tool, listed under titles:
  WorkStudio (`~/.workstudio/skills`), OpenBlocks (the three built-in second-brain skills and the vault's `skills/`),
  Claude Code (`~/.claude/skills`) and its plugins, Codex (`~/.codex/skills`, `~/.agents/skills`), Gemini
  (`~/.gemini/skills`), OpenCue (its data folder's `skills/`), brain (its vault's `skills/`) and the working folder.
  `/` opens the list; keep typing to search by name, description or title.
- **Dictation**: the microphone button uses the webview's Web Speech API, i.e. the system's recognizer (Apple's on
  macOS; `Info.plist` declares the microphone and speech-recognition usage). Where the webview has none (Linux) or it
  fails, the chat explains and points to the system dictation. Nothing is recorded or stored by WorkStudio.
- **llama.cpp**: `src-tauri/src/llamacpp.rs` finds `llama-server` (setting `llamacpp_url`, then
  `127.0.0.1:9931` and `:8080`) and, in router mode, uses `GET /models`, `POST /models/load`, `/models/unload`,
  `POST /models` (download) and `DELETE /models?model=` to manage models from Settings → Models. Optional
  `llamacpp_key` is sent as a Bearer token. The chat runs `llamacpp:<model>` through `run_openai` in `chat.rs`.
- **llama.cpp with the family's tools**: when WorkStudio starts `llama-server` it runs
  `llama-server --host 127.0.0.1 --port 9931 --mcp-servers-config ~/.workstudio/mcp/llamacpp.json` (router mode, local
  only). That file lists the stdio MCP server of each installed app (brain, Lumina, OpenBlocks, OpenCue), so Llama Chat
  shows their tools as `<app>_<tool>`. It is rewritten with the other generated configs; the switch is
  `llamacpp_mcp` (Settings → Models → llama.cpp). Builds without `--mcp-servers-config` start without it. The app page
  and **Open in the browser** follow the address where the server actually answers (9931, 8080 or `llamacpp_url`).
- **Skills on/off**: Settings → Chat lists them by origin; the ones turned off (`skills_disabled` in `settings.json`)
  are left out of `skills_list`, projects, automations and the model's catalog.
- **Second brain**: with the OpenBlocks pill on, `prompt.rs` adds a section that makes the model read the vault's
  `AGENTS` page first, open only what it routes to, save short insights where the map says, leave the folder
  structure alone and flag anything that conflicts with the business goals. The method comes from Ben AI's
  "18 tips for an AI second brain".
- **Tools used** show as one plain line ("Used 2 tools") that expands, without a box or background.
- **File pills**: `lib/filePaths.ts` finds the locations of files in an answer (strict in running text, looser inside
  code, italics, quotes or brackets, where the edges are known) and `components/PathPill.tsx` draws them; a click
  copies the path.
- **Share a chat**: `lib/chatExport.tsx` turns a saved chat into Markdown (front matter, one numbered heading per
  message, artifacts whole in code fences) or into a printable page for PDF. Reasoning, the working folder and the
  paths of attachments are left out.
- **Artifacts**: `<artifact id type title>` blocks (markdown, html, code, svg, mermaid, csv) open in a side panel
  (preview, code, versions, copy, download, PDF through the print dialog); **Chat → Artifacts** lists every artifact of
  every chat. HTML runs in a sandboxed frame served by WorkStudio's `wsart:` protocol, with a probe that reports runtime
  errors; the panel also checks the page statically (handlers calling undefined functions, missing ids, unwired
  `data-*` attributes, filler text) and **Ask to fix it** sends the problems back. Edits can be SEARCH/REPLACE patches
  (`mode="patch"`, `src-tauri/src/artifacts.rs` and `lib/artifacts.ts`), and the current version of each artifact goes
  in the prompt while the history only marks where it was made.
- **Autocompact** (`src-tauri/src/context.rs`, `chat::fit_local`): Ollama and llama.cpp models run with their real
  window (Ollama's `num_ctx`, up to 16k; llama.cpp's `/props`); when the conversation doesn't fit, the same model
  summarizes the oldest messages (`Chat.summary`, `summary_upto`), the user gets a notice and the composer a context ring.
  A click on the ring opens what takes up the context (`context::Usage`, `prompt::sizes`): the parts are estimated and
  add up to the total, which for Claude Code is the one its first request reports.
- **System prompt**: built in `src-tauri/src/prompt.rs` from ordered sections (identity, answering rules, artifacts,
  only the tools that are on, agents, your personal instructions, project, skills, folder, files, and the runtime
  context last so the prefix can be cached).

### Adding an app

New apps of the family go in [`catalog/apps.json`](catalog/apps.json) (shipped inside WorkStudio). For one of your
own, add an entry like this to the `apps` list of `~/.workstudio/apps.json` (with the `id` of a built-in app, it changes
only the fields it fills in):

```json
{
  "id": "my-app",
  "name": "My App",
  "tagline": "What it does",
  "kind": "web",
  "url": "http://127.0.0.1:9000/",
  "health": { "url": "http://127.0.0.1:9000/api/health", "contains": "ok" },
  "cli": "my-app",
  "repo": "me/my-app",
  "start": { "unix": "my-app serve", "windows": "my-app serve" },
  "install": { "unix": "curl -fsSL https://example.com/install.sh | sh", "windows": "irm https://example.com/install.ps1 | iex" },
  "update": { "unix": "my-app update", "windows": "my-app update" },
  "mcp": { "command": "{cli}", "args": ["mcp"] }
}
```

Placeholders in MCP commands: `{cli}` (full path of the app's command), `{home}` (its `home` folder), `{uv}`, `{ws}`
(`~/.workstudio`).

## Data

Everything WorkStudio keeps is in `~/.workstudio` (`WORKSTUDIO_HOME` overrides it): `settings.json`, `apps.json`,
`mcp.json`, `notifications.json`, `automations.json`, `builtin-skills/`, `mcp/` (generated configs), `workspace/` and
`logs/`.

### Automations

`src-tauri/src/automations.rs` keeps them in `~/.workstudio/automations.json` and a thread checks every 20 seconds which
are due (daily / weekly at `HH:MM` local time, every N minutes, or manual). A run is a normal chat titled
"⚡ name" started with `chat::send`, so it gets the same harness, pills and skills. They run while WorkStudio is open;
a run missed while it was closed happens once at the next start.

## Development

```bash
cd apps/desktop
npm install
npm run dev          # UI in the browser with a mock backend (http://localhost:1430)
npx tauri dev        # the desktop app
npx tauri build      # bundles (set TAURI_SIGNING_PRIVATE_KEY for updater artifacts)
```

Rust checks (what CI runs): `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` in
`apps/desktop/src-tauri`. CI also runs `npx tsc --noEmit`, `npm audit --omit=dev`, `cargo audit` and gitleaks.

Stack: Tauri 2 + Rust (portable-pty, ureq, toml_edit) and React 19 + TypeScript + zustand + xterm.js. Same family
pattern as [brain](https://github.com/Lautaro005/brain), [OpenCue](https://github.com/Lautaro005/opencue) and
[Lumina](https://github.com/Lautaro005/lumina), [OpenBlocks](https://github.com/Lautaro005/openblocks) and [Spaces](https://github.com/Lautaro005/Spaces).

## Releasing

Bump the version in `apps/desktop/package.json` (and its lock), `src-tauri/Cargo.toml` and
`src-tauri/tauri.conf.json`, add a `## X.Y.Z` entry to `CHANGELOG.md` and merge to `main`. The **Tag** workflow
checks that they agree (`.github/scripts/check_version.py`, also run by CI), creates the tag `vX.Y.Z` and calls the
**Release** workflow, which builds macOS (universal), Linux and Windows installers plus `latest.json` for the updater.
Pushing a tag by hand still works. It needs the repository secret `TAURI_SIGNING_PRIVATE_KEY` (the key
whose public half is in `tauri.conf.json`).

## License

Apache-2.0 with the Commons Clause — free to use, modify and share, not to sell. See [LICENSE](LICENSE) and
[SECURITY.md](SECURITY.md).

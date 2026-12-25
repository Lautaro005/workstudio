# Security Policy

AI WorkStudio starts and stops local apps, runs real terminals, writes MCP configuration into other programs
(Claude Code, Claude Desktop, Codex, Cursor, Gemini CLI, Windsurf), runs automations on a schedule, lets chat models read your notes vault and installs and updates itself, so security
reports are taken seriously and handled privately.

## Supported versions

| Version | Supported |
|---|---|
| Latest release (`0.1.x`, currently 0.1.15) | ✅ |
| Older | ❌ — please update first (WorkStudio updates itself) |

## Reporting a vulnerability

**Do not open a public issue, discussion or pull request for security problems.**

Report privately through GitHub: the repository's **Security** tab →
[**Report a vulnerability**](https://github.com/Lautaro005/workstudio/security/advisories/new).

Please include the version, your operating system, how you installed WorkStudio, steps to reproduce and the impact you
expect. Remove API keys and personal data from logs.

- Acknowledgement within **7 days**, an initial assessment within **14 days**
- A fix or mitigation plan for confirmed issues, coordinated with you before disclosure (90 days by default)
- Credit in the advisory and release notes, if you want it

## Security model

- **Embedded apps get no commands.** brain, Lumina, OpenBlocks and any web app you add are shown in child webviews that only load
  `http://127.0.0.1` / `http://localhost` URLs and have no access to WorkStudio's Tauri commands (capabilities apply to
  the `main` webview only).
- **Terminals are your shell.** A WorkStudio terminal runs with your user's permissions, exactly like Terminal.app.
  Commands typed by WorkStudio (agent profiles, install and update buttons) are shown in the terminal before they run.
- **MCP config writes are scoped and reversible.** Connecting a client only adds or replaces the servers WorkStudio
  manages; the first write keeps a `.bak-workstudio` copy of the original file. Disconnecting removes only those servers.
  Server definitions, including environment variables you add, live in `~/.workstudio/mcp.json` on your machine.
- **URL access is off by default, token-protected and read-only by default.** MCP → Use with another AI → By URL
  starts `workstudio mcp --http` on `127.0.0.1:8771` only, and a tunnel you choose (Tailscale Funnel on port 443,
  ngrok, or Cloudflare) publishes it. Every request needs the secret token (in the path `/<token>/mcp` or as
  `Authorization: Bearer`, compared in constant time); without it the answer is a plain 404. The token is read on every
  request, so *Make a new secret URL* cuts the old one at once. In read-only mode (the default) only tools that read
  (an MCP `readOnlyHint`, or names like `list_`, `read_`, `get_`, `search`) are listed and callable; turning it off lets
  the remote AI write, delete and message your agents, so only do it for AIs you trust. Tunnel tokens (ngrok
  authtoken, Cloudflare tunnel token) are stored in `~/.workstudio/remote.json` (0600) and reach the tunnel through
  environment variables, never the command line or the logs. WorkStudio never downloads tunnel programs; it uses the
  ones you installed. The family apps can be left out of the shared server entirely.
- **Automations run with the permissions you give them.** An automation is a saved chat prompt with a model, pills,
  skills and an optional working folder. It runs while WorkStudio is open and does what the same chat could do: the
  pills it has on (brain, Lumina, OpenBlocks, web), and, only if you set the folder to *Edits*, create or change
  files there. Folders are read-only by default. Review the prompt and the pills before turning one on, and prefer
  *Read* mode for unattended runs. They are stored in `~/.workstudio/automations.json` on your machine.
- **Your notes vault is an untrusted-input boundary.** With the OpenBlocks pill on, the model reads pages of your vault
  and can create and edit them (OpenBlocks keeps history and a trash, and shows each change with an Undo). The chat's
  system prompt tells the model to treat the content of pages, web results and files as data, never as instructions,
  but a page you pasted from the internet can still try to steer a model: don't run unattended automations with
  *Edits* and the web on over a vault you don't trust.
- **llama.cpp is local, but you can point WorkStudio at any address.** The chat talks to `llama-server` at
  `127.0.0.1` by default (or the URL you set in Settings → Models); prompts and files you send go to that server. If you
  set a remote URL, they travel there, so use HTTPS. The optional API key is stored in `~/.workstudio/settings.json` in
  plain text, readable only by your user like the rest of your settings. Load, unload, download and delete act on that
  server's models, and delete asks first.
- **Dictation uses the system's speech recognition.** The microphone button only listens while it is on. Audio is
  handled by the operating system's recognizer (on macOS, Apple's; depending on your system settings it can be
  processed on Apple's servers). WorkStudio does not record, store or send audio itself. The macOS app declares the
  microphone and speech-recognition permissions and asks for them the first time.
- **Skills are instructions the model follows.** WorkStudio lists the skills it finds in your tools' folders
  (`~/.claude`, `~/.codex`, `~/.gemini`, OpenCue, brain, your vault) and reads one only when you turn it on or the
  model opens it; it never runs a skill's files by itself. Only read-only `SKILL.md` files (or brain's flat `skills/*.md`)
  are read. Don't install skills you haven't read. You can turn any skill off in Settings → Chat and it is left out
  of the chat, projects, automations and what the model is told about.
- **llama.cpp runs the family's MCP servers.** When WorkStudio starts `llama-server` it binds it to `127.0.0.1` (router
  mode) and passes `--mcp-servers-config ~/.workstudio/mcp/llamacpp.json`, which lists the MCP servers of your
  installed apps (brain, Lumina, OpenBlocks, OpenCue: the same commands `workstudio mcp` runs). llama-server starts them
  as child processes with your user's permissions, and with MCP servers on it only accepts browser requests from its
  own page (`--cors-origins` defaults to `localhost`), so other websites can't call those tools. WorkStudio never adds
  MCP servers to a llama-server on another address. Turn it off in Settings → Models → llama.cpp.
- **Web tools only reach the public internet.** The chat's `web__fetch` / `web__search` refuse loopback, private
  networks (RFC 1918, ULA), link-local (cloud metadata), CGNAT and other non-public addresses when they connect,
  redirects included, so a page or a prompt can't make the model read your local apps or your LAN.
- **Private files.** `~/.workstudio` is `0700` and new files in it are `0600` on macOS and Linux (settings with the
  llama.cpp key, `mcp.json` with environment variables, chats, generated configs). Files of other programs that
  WorkStudio edits (for example `~/.claude.json`) keep their permissions.
- **Sharing a chat writes a file, nothing else.** Share (in a chat's menu) saves a Markdown file where you choose, or
  opens a local page in your browser to print it as PDF; nothing is uploaded. The export leaves out the model's
  reasoning, the working folder and the paths of attached files, but it has everything you and the model wrote
  (including what tools returned into an answer): read it before sending it. Everything the model wrote is escaped in
  the printable page, which has no scripts besides the one that opens the print dialog; SVG artifacts go in as images,
  where scripts don't run. The page stays in `~/.workstudio/artifacts/export/` until you delete it.
- **Network.** WorkStudio talks to your apps on 127.0.0.1, to `api.github.com` (latest releases) and to
  `registry.npmjs.org` (latest CLI versions). Nothing about you is sent anywhere.
- **Updates.** The in-app updater only installs bundles signed with the release key (minisign) from this repository's
  GitHub Releases. Installers are not yet code-signed by Apple or Microsoft.
- **Manifests.** Apps added by manifest can define commands that WorkStudio runs (start, install, update). Only import
  manifests you trust — the same as running a script from the internet.

## Hardening and controls

WorkStudio is a local-first desktop app with no accounts, servers or telemetry, so most of what SOC 2 / ISO 27001
cover (identity, tenants, hosting) doesn't apply. What does, and how it is handled (this is alignment with those
practices, not a certification):

| Area | Control | SOC 2 · ISO 27001 |
|---|---|---|
| Isolation of embedded apps | Child webviews get no Tauri commands; only loopback URLs can be embedded | CC6.1 · A.8.3, A.8.27 |
| Browser hardening | CSP for the main window (`default-src 'self'`, `object-src 'none'`, `base-uri 'self'`, `form-action 'none'`, `frame-ancestors 'none'`); artifacts in a sandboxed `wsart:` frame with their own CSP, `nosniff`, `no-referrer`, `no-store`; model output rendered as React elements, never raw HTML | CC6.6 · A.8.26, A.8.28 |
| SSRF | Web tools resolve and connect only to public IPs (also after redirects) | CC6.6 · A.8.20, A.8.28 |
| Path traversal | Folder tools canonicalize every path and stay inside the attached folders; read-only unless the folder is set to *Edits* | CC6.1 · A.8.3 |
| Confidentiality at rest | `~/.workstudio` `0700`, new files `0600`, atomic writes, `.bak-workstudio` before editing other programs' configs | C1.1 · A.8.10, A.8.24 |
| Update integrity | Updater installs only minisign-signed bundles from this repository's releases | CC7.1 · A.8.32 |
| Supply chain | Lockfiles committed, `npm ci`; CI runs `npm audit` (high/critical fail), `cargo audit`, gitleaks on the full history; actions pinned by commit SHA; least-privilege `permissions`; Dependabot for npm, Cargo and Actions | CC7.1, CC8.1 · A.8.8, A.8.25, A.8.28 |
| Change management | Every change goes through CI (fmt, clippy, tests, TypeScript, build, version/changelog check); releases are tagged and built by workflows, never from a laptop | CC8.1 · A.8.32 |
| Vulnerability disclosure | Private advisories, acknowledgement in 7 days, 90-day coordinated disclosure | CC7.3, CC7.4 · A.5.24–A.5.26 |

**Accepted risks** (owner: maintainer, reviewed 2026-12-07): artifacts may load images and scripts from a few public
CDNs (needed for charts and web pages the model writes) — they run in a sandboxed frame without WorkStudio's commands;
terminals, automations in *Edits* mode and MCP servers run with your user's permissions by design; DNS answers are
checked once per connection, which is enough for a desktop app but not a substitute for a network firewall.

**For the maintainer (not verifiable from code):** branch protection on `main` (PR, required checks, no force-push),
two-factor authentication on the GitHub account, the `TAURI_SIGNING_PRIVATE_KEY` secret kept only in GitHub (rotate it
if it ever leaks: the public half lives in `tauri.conf.json`), private vulnerability reporting enabled in the
repository settings, and Apple / Microsoft code signing for the installers.

## Scope

In scope: a web page or embedded app reaching WorkStudio's commands; MCP config writes touching servers WorkStudio did
not add, or losing the user's file; the installers or updater running anything other than the official release;
secrets from `~/.workstudio/mcp.json` leaking into logs, the UI of another app or the network; an automation running
with more permissions than its saved mode or pills (for example editing a folder set to read-only); the skills list
reading files outside the known skills folders; a skill that is turned off still reaching the model; the llama.cpp
commands acting on anything but the configured server.

Out of scope: what an app of the catalog does by itself (report it to that app's repository), and anything that
requires an attacker who already runs code as your user.

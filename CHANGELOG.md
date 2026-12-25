# Changelog

## 0.1.15 — 2026-12-25

- **See what takes up the context.** Click the ring next to the model: a bar and a short list show how many tokens go to
  messages, files, artifacts, tools, skills, instructions and the summary of older messages, what is kept for the answer
  and what is free, and from how many tokens the conversation gets summarized. With Claude Code the total is now the one
  Claude reports, with its own instructions and tools included; everywhere else the panel says it is an estimate.
- **OpenBlocks can open in its own app.** Settings → Apps said "Always in WorkStudio" for people who had added OpenBlocks
  from OpenBlocks' own settings: that entry, written for older versions, replaced WorkStudio's whole one. An entry in
  `~/.workstudio/apps.json` with the id of a built-in app now changes only the fields it fills in.

## 0.1.14 — 2026-12-23

- **New design.** WorkStudio is now a patch bay: on Home each app is a module with its state, and a cable plugs it into
  the shared MCP server (click the jack to plug or unplug it). One system for the whole app, light and dark: solid
  outlines, ink for what is selected, a filled dot for what is running, always with the word next to it. New logo colors,
  narrow windows fold the sidebar by themselves, and everything can be used from the keyboard. The website has the same
  look, with real screenshots.
- **One toggle to choose where each app opens.** Settings → Apps (and each app's details) replaces the two columns of
  switches with a toggle. **In WorkStudio**: the app opens right inside, without stopping at its details. **In its own
  app**: it opens in its own window and WorkStudio only shows it as running. It works the same from Home, Apps, the
  sidebar, the launcher, the search bar and the tray menu, which now lists every app of the family. Which apps start
  with WorkStudio is a list of its own, below.
- **Settings → Permissions.** What WorkStudio can do on your computer, in one place: the folders macOS protects, Full Disk
  Access, microphone, speech and notifications, plus the folders your chats, projects and automations use, with a button
  to make each one read-only.
- **macOS asks for a folder once.** The Desktop prompt came back several times because every app WorkStudio starts asked
  on its own. WorkStudio now settles each folder once, on behalf of the apps it opens. After an update macOS may ask one
  more time.
- **URL access.** Turning read-only on or off no longer restarts the tunnel (with a quick Cloudflare tunnel that changed the
  URL). If another app doesn't let go of the Tailscale URL, the server still starts and the card says who has it. The
  token is accepted with any spelling of `Bearer`, and oversized requests are cut before they are read. Lumina joins the
  apps that take turns with the URL.

## 0.1.13 — 2026-12-22

- **Notifications carry their app's logo.** A notice from brain shows brain's logo, one from Lumina shows Lumina's, and
  so on; WorkStudio's own (MCP connections, CLI updates, tests) show WorkStudio's. In the bell, Home and Activity a small
  mark on the logo says whether it's an update, a warning or good news. System notifications have it too: as the icon
  on Linux and Windows, and on the right on macOS, which always keeps WorkStudio's icon on the left. The number on the
  bell no longer hides the bell.
- **File locations in the chat are pills.** When an answer names a file by its location
  (`Notion/University/Commercial Law/Patents.md`, `~/notes/todo.md`, `C:\Users\…`, `src/app.ts:42`), the chat shows a
  pill with the kind of file, its name and its last folders. The full path is in the tooltip and a click copies it. It
  works in plain text, italics, bold, code, tables and links to local files; web addresses stay links. File names with
  underscores no longer turn into italics.
- **Share a chat.** The menu of each chat (three dots or right click) has **Share**: **Markdown (.md)**, the whole
  conversation in order with its artifacts, ready for another AI to continue; or **PDF**, a clean page that opens in your
  browser with the print dialog (Save as PDF), to send to someone. The model's reasoning, your working folder and the
  location of the attached files stay out.
- **Collapsed sidebar with its groups.** Folded, the sidebar keeps the views, your apps and the system items apart with a
  line, like the full one. In short windows the list scrolls instead of running over your name.

## 0.1.12 — 2026-12-21

- **The Tailscale URL works from cloud AIs.** URL access publishes on Funnel's port 443, so the URL has no port
  (`https://<computer>.<tailnet>.ts.net/<token>/mcp`), like brain's. The URLs with `:8443` or `:10000` failed with
  "not found" in Claude.ai and other cloud agents.
- **One Tailscale URL for the whole family.** Tailscale gives one such URL per computer, so brain, Spaces and
  WorkStudio take turns. If brain or Spaces has it, the card says which one and offers **Use in WorkStudio**: the
  other app turns its own URL access off by itself, and since WorkStudio's URL already carries brain, Spaces and the
  rest, your AI reaches everything with one URL. If another app takes it, WorkStudio turns its URL access off and says
  who took it, with a button to take it back. The apps agree through `~/.workstudio-family/funnel.json`.

## 0.1.11 — 2026-12-21

- **Model settings in the chat.** The gear at the top right of every chat (it replaces the ⋯ menu there) sets how a
  local model answers: **thinking** (Auto, Yes, No, and the effort for models like gpt-oss), **temperature**, **Top P**,
  **Min P**, **Top K**, **repeat penalty**, **max tokens**, **seed** and whether the model gets **tools** at all.
  Empty fields keep the model's own defaults. They go to Ollama (`think` and `options`) and to llama.cpp
  (`chat_template_kwargs` and the sampling fields), are saved in the chat, and **Use in new chats** makes them the
  default. Claude Code, Codex, Gemini and OpenCue agents keep their own settings (the panel says so). A dot on the
  gear shows that the chat has its own settings.
- **Right click on a chat.** Every chat in the list has a menu on right click, or from its three dots (they replace
  the trash icon): open, rename, move to a project, take it out of one, and delete. It works with the keyboard
  (arrows, Esc) and stays inside the window.
- **Spaces joins the family.** The new app [Spaces](https://github.com/Lautaro005/Spaces) (mini apps an AI builds,
  tests and uses, like Hugging Face Spaces but local) is in Apps and in the sidebar with its status and version, opens
  inside WorkStudio, stops with `POST /api/quit`, gets updates and notices like the others, and its MCP server
  (`spaces mcp`) joins the shared `workstudio mcp` server with the rest of the family, as `spaces__*`, also over URL access and in Llama Chat (on or off in Settings → Apps). The chat has a **Spaces** tool switch in
  **+**, and `install.sh --all` / `WORKSTUDIO_WITH` install it too. If Spaces had to use another port, WorkStudio
  reads it from `~/.spaces/port` (catalog field `port_file`, available for any app).
- **Sidebar**: the line "Local · N running" under your name is gone; your name sits centered next to your avatar.

## 0.1.10 — 2026-12-20

- **Settings → Apps, one row per app.** Each app with its own server has a single row (logo, name and whether it's
  running) and two switches under column titles: **Start with WorkStudio** and **Open straight into the app**. Before,
  every app had two full rows that repeated its name.
- **Claude Code updates the way you installed it.** WorkStudio looks at where `claude` really lives and uses that
  method's channel and command: the Homebrew cask `claude-code` (stable) is compared with the version the cask has
  today and updated with `brew upgrade --cask claude-code` (or `claude-code@latest`), npm with `npm install -g`, the
  official installer with `claude update` and the channel set in `~/.claude/settings.json`, WinGet with `winget
  upgrade`, and the apt/dnf/apk repositories with their own commands. Before, it compared every install with npm's
  newest release, so a Homebrew install always showed an update that `brew` could never bring. Updates shows the method
  and channel next to the version, and the CLIs drawer in Terminals uses the same command.
- **Fewer folder prompts from macOS.** The MCP servers WorkStudio starts (brain, Lumina, OpenBlocks, OpenCue) no
  longer inherit the chat's working folder: with a folder on the Desktop, each one made macOS ask for the Desktop
  again, three times per message. The skills listing is read once for the send, the chat and the menu, and the app
  now explains why it asks for the Desktop, Documents, Downloads and external drives.
- **URL access with a port that's taken.** If another program (brain's URL access, a WorkStudio left open…) already
  uses port 8771, WorkStudio starts on the next free one and says so on the card; with a named Cloudflare tunnel,
  whose port is fixed, the card says the port is taken and WorkStudio tries again every 30 s. If Tailscale Funnel's
  port 8443 is already published by another app, it moves to 10000 or 443, and if all three are taken the card says
  so. A server that keeps closing right after it starts is retried three times and then the card shows its error,
  instead of retrying forever while the URL never showed up.

## 0.1.9 — 2026-12-13

- **Local models use their real context.** WorkStudio reads the context a llama.cpp model is loaded with (the one you
  set in the llama.cpp app or with `-c`): `/props` with the API key when there is one, the model's entry in `/models`,
  and when the model isn't loaded yet it loads it first (the chat would do it anyway) and reads it. Before, a model
  that wasn't loaded, or a server with a key, fell back to 8k and long messages failed with "too long". With Ollama,
  a model already loaded with more context (from the Ollama app) keeps it; otherwise up to 16k as before. If the
  server still doesn't say, the error explains that the window was a guess.
- **Room for the conversation in small windows**: the tool definitions take at most a quarter of the window (shorter
  descriptions first, then the tools of brain's own connections), and the project's files and artifacts share what's
  left instead of a fixed 120k characters. A cut file says so to the model.
- **Context ring**: hovering it (or focusing it) shows used / total tokens, a bar with the mark where autocompact
  starts, and what happens then. Claude Code, Codex and Gemini also get the ring, with their window (200k or 1M for
  Claude, 272k for Codex, 1M for Gemini).
- **Model picker**: it opens toward the side with room and never taller than that room, so in a project (box at the
  top) it opens downward and every model is visible. In the new-project window it floats above the window instead of
  making it scroll.
- **Project page**: the three cards (Instructions, Knowledge, Folder and skills) are the same height when they sit in
  a row.

## 0.1.8 — 2026-12-10

- **Chat input like OpenBlocks', cleaner.** One row under the text: **+** (files and photos, working folder, skills,
  OpenCue agents and the **tool switches** for brain, Lumina, OpenBlocks and Web, each with a line on what it does),
  the tools that are on as small logos (click one to turn it off), and on the right the context ring, the model, the
  microphone and Send. The hint line under the box only shows what matters (the working folder or the @agent).
- **Lumina and OpenBlocks no longer share a logo**: the tools show each app's own icon.
- **Autocompact for local models** (Ollama and llama.cpp), like OpenBlocks 0.1.7. WorkStudio reads the model's real
  window (Ollama's `/api/show`, asked for with `num_ctx` up to 16k; llama.cpp's `/props`). When the conversation
  outgrows it, the same model summarizes the oldest messages, the summary rides in the system prompt and the answer
  shows a short notice. A ring next to the model shows how full the context is. A message that can't fit even alone
  isn't sent: the chat explains how big it is and what to do. Claude Code, Codex and Gemini keep their own handling.
- **Artifacts, rebuilt for local models.**
  - New kinds: **Mermaid** diagrams and **CSV** tables (with a table view), besides documents, pages, code and SVG.
  - **Download as PDF** (it opens in the browser with the print dialog: "Save as PDF") and, for documents and
    diagrams, as a web page.
  - **Artifacts** button in the chat header with the list of that chat's artifacts, and **Chat → Artifacts**, a library
    of every artifact of every chat, filtered by kind (documents, pages, code, images and diagrams, tables) and
    searchable. Opening one goes to its chat with the artifact open.
  - **Problems found** above a page: runtime errors reported from the sandboxed frame, buttons calling functions the
    script never defines, ids the script looks for that don't exist, `data-*` attributes no script reads (the menu that
    does nothing), blocked scripts, `fetch` calls and filler text ("Aquí irán…"). **Ask to fix it** sends them to the
    model.
  - **Edits by patch**: the model can change an artifact with SEARCH/REPLACE blocks (`mode="patch"`) instead of
    rewriting it, so a small model fixes the broken line without breaking the rest. Blocks that don't match are
    reported.
  - **Harness**: the current version of each artifact goes in the system prompt once (the history only marks where it
    was made), so it survives autocompact and the model edits the real text. The artifact rules were rewritten: plan
    first, real content and never placeholders, one data structure for the content, every button and mode wired,
    script at the end of the body, a sandbox checklist, and how to fix a reported error. Pages get an in-memory
    `localStorage` in the preview.
- **New project window, redone**: the name and description as the title, instructions, and one compact list for the
  working folder (read or edit), the model, the tools (with their logos) and the always-on skills (picked only when you
  open them).
- **Project page fits small windows**: below ~900 px of width the side cards go under the chats in a grid, and the
  input no longer wraps onto two rows.
- **Fix: Settings → Models scrolled sideways.** Long commands (the `llama-server` line) pushed the settings column
  wider than the window; the column now shrinks and the cards wrap.
- Research for the artifacts harness: aider's edit formats (SEARCH/REPLACE), LibreChat's and Open WebUI's artifacts
  (sandboxed frames, fixed types, explicit library lists) and on-device artifact viewers.

## 0.1.7 — 2026-12-09

- **MCP → Use with another AI** (it was "Generated config"). One place to share WorkStudio's tools with other AIs:
  - **What it includes**: a switch for the **WorkStudio family apps** (brain, Lumina, OpenBlocks, OpenCue), with each
    app's own switch under it. Off, the shared `workstudio` server only carries the servers you added. It applies to
    the clients you connect, the URL and WorkStudio's terminals; the chat keeps choosing its tools with its pills.
  - **On this computer**: connect Claude Code, Claude Desktop, Codex, Cursor, Gemini CLI or Windsurf in one click, or
    copy the config by hand (the JSON, Codex's `config.toml` and the terminals' workspace, as before).
  - **By URL (cloud)**, for AIs that can't start a command on your computer (Claude.ai, ChatGPT, Manus and other web
    agents), like brain's URL access. WorkStudio runs `workstudio mcp --http` on `127.0.0.1:8771` and publishes it with
    the tunnel you pick: **Tailscale Funnel** (recommended, fixed and free URL; WorkStudio uses Funnel port 8443 so it
    can live next to brain's), **ngrok** (fixed URL with your account's free domain), **Cloudflare quick** (no account,
    the URL changes) or **Cloudflare named** (your domain). **Only on this computer** gives an `http://127.0.0.1` URL for
    local apps that ask for a URL. The URL carries a secret token; **Test the URL** checks it end to end like a cloud
    AI would, and **Make a new secret URL** cuts the old one at once.
  - **Read-only by default**: over the URL the AI only sees and calls the tools that read. Turn it off only for AIs you
    trust.
  - WorkStudio finds Tailscale, ngrok and cloudflared (also the one brain downloads) but never downloads them. If a
    tunnel fails in a way retrying won't fix (no Tailscale session, a wrong token) it stops and says so, with
    **Retry**; Tailscale's "turn on Funnel" link shows up as a button. A server or tunnel that dies (sleep, a crash)
    comes back on its own, and the access turns itself back on when WorkStudio opens if you left it on.
- `workstudio mcp --http [--port N]` serves the hub over Streamable HTTP (stateless, JSON answers, no SSE: quick
  tunnels don't carry it). `GET`/`DELETE` answer 405; a trailing slash is accepted.

## 0.1.6 — 2026-12-07

- **llama.cpp gets the tools of the whole family.** When WorkStudio starts `llama-server` (Apps → llama.cpp), it
  passes `--mcp-servers-config ~/.workstudio/mcp/llamacpp.json`: the MCP servers of brain, Lumina, OpenBlocks and
  OpenCue (the installed and enabled ones), one per app, so **Llama Chat**, llama.cpp's own web interface, lists them on
  its MCP page and its models can call `brain_search_knowledge`, `lumina_get_meeting`, `openblocks_search_pages`… The file is
  rewritten whenever the MCP list changes. Needs a `llama-server` with `--mcp-servers-config` (builds from mid-2026);
  with an older one WorkStudio starts it as before and says so. **Settings → Models → llama.cpp** has a switch for it,
  the exact command to start it by hand and **Restart llama.cpp with the tools**.
- **Fix: llama.cpp's interface didn't load from WorkStudio.** The app page, the embedded view and **Open in the
  browser** always pointed to `127.0.0.1:9931`, even when `llama-server` answered on `:8080` (older builds) or at the
  address set in Settings → Models. They now follow the address where it actually answers. WorkStudio starts it on
  `127.0.0.1` in router mode, and an embedded view whose app moved navigates to the new address.
- **When an app doesn't start, WorkStudio says why.** If it isn't answering after ~10 s and its process is gone, the
  error shows the last lines of its log (`~/.workstudio/logs/<app>.log`): a port in use, an old build, a missing model.
- **Fix: release notes in Updates.** The box under an app with a new version now shows the notes **as Markdown**
  (headings, lists, links, code) instead of raw characters, and **scrolls** on its own with the wheel, the trackpad
  or the keyboard. Long notes are cut at a line, never in the middle of a code block (up to 8,000 characters).
- **OpenCue joins the shared MCP by itself.** Until you pick an agent in MCP, the first OpenCue agent exposes its
  tools, so OpenCue is part of `workstudio mcp`, the chat and llama.cpp like the other apps. The workspace's
  `AGENTS.md` now describes OpenBlocks too.
- **Security hardening** (aligned with SOC 2 / ISO 27001 practices — see SECURITY.md):
  - `web__fetch` and `web__search` only reach **public internet addresses**: loopback, private networks, link-local
    (cloud metadata) and the like are refused at connection time, redirects included, so a web page or a prompt can't
    make the chat read your local apps (SSRF).
  - `~/.workstudio` is now readable only by you (`0700`), and new files there are created `0600` (settings with the
    llama.cpp key, MCP servers with their environment variables, chats). Configs of other programs keep their mode.
  - Stricter CSP for the main window (`object-src 'none'`, `base-uri 'self'`, `form-action 'none'`,
    `frame-ancestors 'none'`); artifacts are served with `nosniff`, `no-referrer` and `no-store`.
  - Dependencies: `cargo audit` found 10 known vulnerabilities in the Rust lockfile; all are patched by updating
    `tauri-plugin-updater` (2.14.1, `zip` 9.9), `serde_json`, `url`, `cookie`, `rustix` and two yanked crates.
    `npm audit` is clean.
  - CI: least-privilege `permissions`, every action pinned by commit SHA, `npm audit`, `cargo audit`, a gitleaks scan
    of the full history, a TypeScript check and a version/changelog check. Dependabot for npm, Cargo and Actions.
- **Releases tag themselves.** A new `Tag` workflow creates `vX.Y.Z` when a version bump reaches `main` (the three
  version files agree and CHANGELOG.md has the entry) and builds the release; nothing happens if the tag exists.

## 0.1.5 — 2026-11-16

- **llama.cpp.** The chat can now use models served by [llama.cpp](https://github.com/ggml-org/llama.cpp)'s
  `llama-server` (OpenAI-compatible API, streaming and tool calls — the hub's tools and the folder tools work).
  - Models show in the picker under **llama.cpp** (`llamacpp:<model>`); the server is found on its own at
    `127.0.0.1:9931` (current builds) or `:8080` (older ones), or at the address you set.
  - **Settings → Models → llama.cpp** manages it like Ollama's app does: status, **load / unload** models,
    **download** one (`user/repo:quant` from Hugging Face), **delete** it from disk, show or hide each one in the
    picker, an optional API key, and a button that opens llama.cpp's own web interface. Loading, downloading and
    deleting use the server's **router mode** (start `llama-server` without a model); a server started with `-m`
    still works for chatting.
  - llama.cpp is also in **Apps** (start it, see its interface inside WorkStudio).
- **Speech to text in the chat.** A microphone button next to Send dictates into the message using the
  **system's speech recognition** (the webview's Web Speech API: on macOS it is Apple's dictation, so no model is
  shipped). What you had typed stays and the dictated text goes after it, live. If the window has no recognizer
  (Linux) or it fails, WorkStudio says why and points to the system's own dictation (Win + H on Windows, the
  microphone key or Fn twice on macOS). The app asks for the microphone and speech-recognition permissions once.
- **Search bars in every list of skills**: the **+ → Skills** menu of the chat, the project's "always-on skills", the
  skills manager, the automation editor and Settings → Chat. They filter by name, description or title, and the
  lists keep their titles (WorkStudio, OpenBlocks, Claude Code, Codex…).
- **Updates: the release notes box is taller and scrolls**, so you can read what an update changes.
- **Settings → Chat → Skills** now lists the skills **grouped by where they came from**, and clicking one turns it
  **off or on**. Turned-off skills disappear from the chat (`/`, **+ → Skills**), projects, automations and the
  catalog the model sees; the choice is kept in `settings.json` (`skills_disabled`).
- Fix: in the skills manager the rows had been squeezed into a column by a style meant for the chat's list.

## 0.1.4 — 2026-11-03

- **OpenBlocks joins the family.** WorkStudio now detects, starts, stops, embeds and updates
  [OpenBlocks](https://lautaro005.github.io/openblocks/) (block notes on a Markdown vault) like brain, Lumina and
  OpenCue: it has its page, its logo, its status in the sidebar, Home and the launcher, and its MCP server
  (`openblocks mcp`) joins the single `workstudio` server as `openblocks__*`. `install.sh --all` / `WORKSTUDIO_WITH`
  install it too.
- **The chat uses OpenBlocks as a second brain** (method from Ben AI's "18 tips to set up your AI second brain"
  and its guide):
  - A new **OpenBlocks pill** next to brain, Lumina and Web. With it on, the system prompt adds a section: read the
    vault's `AGENTS` routing map first and open only what it points to (and the index of a big folder); look before
    answering and name the pages used; **save insights, not raw data**; keep the folder structure fixed and index
    pages up to date; and a **"business first"** rule — if a request conflicts with the goals in the vault, say so
    instead of agreeing.
  - Three built-in skills in the OpenBlocks group: **`/second-brain-setup`** (brain dump one question at a time →
    5–10 context files, `AGENTS` under 200 lines and an index per folder), **`/second-brain-operator`** (daily
    update from meetings and notes, retiring stale pages) and **`/second-brain-optimizer`** (weekly health check
    with a score out of 100).
- **Tools used in the chat no longer have a box or background.** They show as one plain line of text ("Used 2
  tools") that expands into a simple list.
- **Automations.** A new **Automations** item in the sidebar: prompts that run by themselves — every day at a time,
  on chosen weekdays, every N minutes or by hand — with the model, pills, skills, project and working folder you pick.
  Each run is a chat titled "⚡ name"; **Run now**, edit, pause and open the last run from the list. Four templates:
  daily second-brain update, weekly clean-up with a health score, morning briefing and end-of-day meetings. They run
  while WorkStudio is open (it stays in the tray) and a run missed while it was closed happens once at the next start.
  Stored in `~/.workstudio/automations.json`.
- **Skills from every tool, under titles, searched with `/`.** WorkStudio finds the skills of **WorkStudio**,
  **OpenBlocks**, **Claude Code** (and its plugins), **Codex**, **Gemini**, **OpenCue** and **brain** (plus the
  working folder's) and lists them under a title for each. Typing `/` opens the whole list; keep typing to search by
  name, description or title. The **+ → Skills** menu and the automation editor use the same grouped list. brain's
  flat `skills/<name>.md` files work too.
- OpenBlocks' logo is in the app and the site. Site, docs, README, SECURITY.md and llms.txt updated.

## 0.1.3 — 2026-11-02

- **The update button no longer shows on apps that are up to date.** An app's details page (brain, Lumina, OpenCue)
  showed "Update to vX" whenever a release existed, even the one already installed; now it shows only when the release
  is newer than the installed version (same rule on Home cards).
- **A new chat, in the style of Claude's:**
  - **Projects** with their own instructions, knowledge files, working folder (read-only or editing), always-on
    skills, default model and tools. A page per project with its chats; move a chat into or out of a project.
  - **Working folder**: attach a folder (with **+** or by dropping it on the chat). Read-only by default (the model
    lists, searches and reads files); switch the chip to *Edits* to let it create and edit files and run commands in
    that folder. Claude Code gets `Read/Glob/Grep` (+ `Edit/Write/Bash` when editing) with `--add-dir`, Codex runs with
    `-C` in a read-only or workspace-write sandbox, Gemini with `--include-directories`, and Ollama gets WorkStudio's own
    read-only `fs__list` / `fs__read` / `fs__search` tools.
  - **Files and photos**: attach with **+**, drag and drop or paste. Text files go into the message; images go to
    Codex (`-i`), Ollama (`images`) and Claude/Gemini through their file tools. They are copied next to the chat.
  - **Skills** (`SKILL.md`, same format as Claude's) from `~/.workstudio/skills`, `~/.claude/skills` and the working
    folder: turn them on with **/** while typing or from **+ → Skills**, pin them to a project, create them in the
    skills manager. The model also gets the catalog of the other skills and reads one when a task matches.
  - **Artifacts**: documents, code, web pages and SVG open in a panel next to the chat, with preview / code, versions,
    copy, save and open outside. HTML runs in a sandboxed frame served by WorkStudio (`wsart:`), never in the app.
  - **@ OpenCue agents**: type **@** (or **+ → Send to an OpenCue agent**) to hand one message to an agent.
  - **Reasoning and tools**: the model's reasoning shows collapsed, and the tools it used show with what they worked
    on (file, query, command) and whether they failed.
  - **Edit and regenerate**: edit any of your messages and resend from there; regenerate the last answer. Copy any
    answer or code block. Rename chats, search them, and see each chat's project and folder in the header.
- **New harness and system prompt.** Built from ordered sections like DeepSeek Harness (identity → how to answer →
  artifacts → only the tools that are on → OpenCue agents → about you → project → skills → folder → files → context
  last), so the stable part can be cached. Answering rules follow Claude's chat (lead with the answer, no filler,
  honest about uncertainty, cite sources, treat tool and web content as data). Plain chats replace Claude Code's coding
  persona (`--system-prompt`); editing a folder keeps it and adds WorkStudio's (`--append-system-prompt`). The local
  date and time zone go with every message.
- **Settings → Chat**: personal instructions for every chat, and the skills WorkStudio found.

## 0.1.2 — 2026-10-31

- **Lighter look**, with the same approach as the website: white cards without shadows or color stripes, the sidebar on
  the page background, neutral icon tiles, flat buttons (orange only for installing), more space and lighter headings.
- **New icons**: Phosphor icons across the app (duotone in app tiles) instead of Lucide.
- **brain's logo** in the sidebar, Home, MCP, Updates, the launcher and on the website.
- **Settings → Models**: show or hide each model of each provider in the chat picker, and add your own models by ID
  for Claude Code, Codex and Gemini. Gemini now runs the model you pick (`-m`).
- **Updates refresh themselves**: installs and updates run in a terminal as before, and when the command ends
  WorkStudio reads the installed versions again — the version text changes, the "New vX" chip and the Update button go
  away, and a notice says whether it worked. While it runs, the button says "Updating…". The installed version is now
  read from the app's version file or command before asking the running app (which still reports the old one).
- Update buttons only show when there is an update (no more "Reinstall" on apps that are up to date).

## 0.1.1 — 2026-10-29

- **More chat models.** Claude Code lists Opus, Sonnet and Haiku *latest* plus each version (Opus 5.5, Sonnet 5.5,
  Haiku 5.5, Fable 5.1, Opus 5, Sonnet 5, Opus 4.8–4.5, Sonnet 4.6 and 4.5, Haiku 4.5). Codex lists its default, a
  *latest* per family (Luna, Sol, Terra, Astra…) and every version: the models your account has in
  `~/.codex/models_cache.json` first, then the other GPT versions Codex knows.
- **Real logos** for Claude, OpenAI, Gemini, Ollama, Lumina and OpenCue in the chat, terminals, CLIs, updates, MCP and
  the sidebar (black logos turn white in dark mode).
- **Alignment fixes**: app cards on Home keep their status and buttons on the same line; Recent activity, Quick
  terminal, the MCP page and Updates line their icons up with the card titles; multi-line rows keep the icon at the top.
- **New website**: lighter, more minimal design; Spanish and English; nav items aligned with the logo and the Install
  button; the app sketch just says "Good afternoon"; provider logos; new Docs, Privacy policy and Changelog pages; and
  `llms.txt` for AI agents.

## 0.1.0 — 2026-10-27

First version.

- **Workspace** for brain, OpenCue and Lumina: home with each app's status and version, a sidebar with live status
  dots, a Google-style app launcher and a ⌘K command palette. Spanish and English (Settings → Language, or on the
  welcome screen), including notifications and the tray.
- **Apps inside WorkStudio**: brain's dashboard and Lumina open in the main window (child webview) with the preferences
  of their own window (theme, language, menu, graph colors); OpenCue opens in its own window. Apps open on their
  details; "Open straight into the app" (per app) skips them. Start, stop, install and update each app with one click.
- **Chat** in the sidebar: Claude Code, Codex, Gemini, Ollama models or an OpenCue agent, with pills for brain, Lumina
  and web search (WorkStudio's own `web__search` / `web__fetch`). Answers stream in, with the tools they used.
- **One MCP server**: `workstudio mcp` carries the tools of every app as `<app>__<tool>`. Terminals get it
  automatically (`--mcp-config` for Claude Code, `-c mcp_servers…` for Codex, workspace files for Gemini and Cursor).
  One-click connect / disconnect for Claude Code, Claude Desktop, Codex, Cursor, Gemini CLI and Windsurf, with a backup;
  connecting removes the separate entries of your apps. The MCP page keeps your apps, servers you added and servers
  found in other clients apart.
- **More apps** through `~/.workstudio/apps.json` (same format as `catalog/apps.json`): web URL, start / install /
  update commands, GitHub repo for updates and its MCP server.
- **Terminals**: up to six real terminals in a grid (auto, columns, rows), maximize one, restart, open in a folder.
  Profiles for Claude Code, Codex, Gemini CLI, Cursor Agent, brain, lumina and opencue.
- **Notifications**: app started / stopped, brain vault changes, Lumina meetings, new versions, MCP connections — in the
  notification center and as system notifications (per-app switches).
- **Updates**: checks GitHub releases (apps) and npm (agent CLIs) every few hours; WorkStudio updates itself with signed
  bundles.
- **CLIs panel** to install or update Claude Code, Codex, Gemini CLI, Cursor Agent and the family's commands.
- **Installers**: `install.sh` (macOS → /Applications, Linux → AppImage + menu entry) and `install.ps1` (Windows), with
  `--all` to install the three apps too, `--build` to build from source and `--uninstall`.
- **Landing page** in `site/`.

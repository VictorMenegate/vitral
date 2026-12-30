# Vitral: an open-source ADE for AI coding agents

> Português: [README.pt-BR.md](README.pt-BR.md) · Español: [README.es.md](README.es.md) · Manual: [English](docs/MANUAL.en.md), [Português](LEIA-ME.md)

**Vitral is an ADE, an Agentic Development Environment.** It is a desktop app built around AI
coding agents instead of around a text editor: the agents write the code, and you direct, review
and approve. Run many agents at the same time, side by side, each one working directly in a folder
on your computer. See every command and every edit they make. Let a chat go on by itself until the
work is done, or split it with others. Put together a team of bots that hand work to each other, run
multi-step workflows, let agents use a built-in browser, and talk instead of typing.

Free and open source (MIT). Linux and Windows, with an [Android app](#your-chats-on-your-phone) to
continue your chats from anywhere. Interface in English, Portuguese and Spanish.

**Works with the coding agents you already use:** Claude Code, Codex CLI, Gemini (Antigravity CLI),
GitHub Copilot CLI, Cursor Agent, OpenCode, Qwen Code, Kimi and Grok. Vitral uses each agent's own
login and plan, so **there is no API key to paste**.

![The Vitral window: the chat list on the left, with what is waiting for you at the top, and an open conversation showing a plan, a code block and the message box](docs/imagens/conversa.png)

## Why an ADE

An IDE is made for a person who writes code. An ADE is made for agents that write code while you
supervise. The unit of work stops being the file and becomes the conversation with an agent, and
what you need changes with it: one place for every agent session, what is waiting for you on top,
permissions you can read before allowing, review and undo of what changed, plan limits that do not
stop the work, and agents that can work together. That is what Vitral is.

## Features

### Many agents in parallel

- **One list for every chat.** What needs you (a permission, a plan, a stop, an error, a new reply)
  and what is running sit on top, then pinned chats, then the rest. Ctrl+K searches titles,
  messages and folders.
- **Each chat works directly in a folder.** The agent runs in your folder, as in a terminal: no
  copy and no merge step. **Chat in another folder…** offers the folders that already have
  chats, any folder on your computer, or **No folder**, just to talk.
- **Side by side.** Up to 4 chats in panes, each pane with tabs. Drag a chat to the middle
  of a pane to make it a tab, or to the edge to open it beside.
- **Switch agents mid-chat.** Pick another agent's model and the chat moves to it with what
  was already said. A second agent can review every edit automatically.
- **Bring your history.** Claude Code sessions from the terminal and the VS Code extension become
  chats, with their history, in their own folder.

### See and control what agents do

- **The whole trail of each reply.** The work folds into one line ("Worked 6 min · 13 commands ·
  edited cart.py") that opens every command, edit and subagent, with tokens and time.
- **Permissions in plain sight.** Each request is a card with the full command. Anything risky
  (`rm -rf`, `sudo`, `| sh`) asks you to hold the button before allowing.
- **Review and undo.** The **Details** panel shows what the chat edited and, under **In the
  folder**, everything git sees changed, with the diff and an **Undo** per file. **Restore files**
  on one of your messages puts back what the agent changed since then.
- **Images in the reply.** Ask to see an image and the agent shows it in the chat, from your computer
  or from the web; a click opens it large. One from the web waits for your **Show**, unless you
  already allowed the site.
- **Plan limits do not stop the work.** At an account's limit, the chat continues on another
  account, or repeats the request by itself when the limit resets.

### Work that runs to the end

None of this starts by itself: you turn it on in the "…" of the message box, or ask for it in the
message.

- **Until done.** The chat keeps a list of what is left and goes on by itself until everything is
  closed, even with its tab closed, after the plan resets or after Vitral reopens. When it stops, it
  says why.
- **Done means proven.** Each item closes with a proof: Vitral checks that the command ran and passed,
  or that the file exists, and another agent checks the whole list before the end. What is missing
  goes back to the one that did it.
- **Workstreams.** Ask to split the work, and the chat opens others, each with its own request and what
  counts as done. They work two at a time (you choose from 1 to 4), never two writing in the same
  folder, and the results come back in a single message.
- **Memory across chats.** Agents search what was already discussed when they need it, and Codex,
  Gemini and the others also know where the project's memory is. When it fills up or has loose notes,
  **Tidy** proposes what to merge and remove, with a copy kept first.

### Bots, channels and workflows

- **Bots.** Each bot has a name, instructions, an AI model, a folder, its own memory and a face that
  shows whether it is working, waiting for you or stuck. A bot can ask another for help and wait
  for the answer, or create new bots and workflows when you ask.
- **Backup models.** When a bot's plan hits its limit, it moves to the next AI on its list and goes
  back by itself when the plan resets.
- **Channels.** A conversation with several bots: `@name` talks to one; without a name, the
  channel's lead answers or hands the work to a teammate.
- **Workflows.** Steps in sequence, each one done by a bot, with your approval before a step,
  steps that run together, conditions, typed fields the answer must return, a time of day or an
  interval, and a command line trigger: `vitral --fluxo "Report" "order 42"`. A run that failed
  continues from the step where it stopped, and the history keeps the last runs.

![A channel with three bots, each with its own face: you ask what is missing for a launch, the lead bot hands the work to the writer and the reviewer, and their answers come back to the channel](docs/imagens/bots-canal.png)

![A workflow drawn as a board: the trigger set for Mondays at 8, then two steps that run together side by side, each with its bot, its request, a condition, the fields its answer must return and its last answer](docs/imagens/fluxo.png)

![Creating a bot: a big face with a color to pick, the name, the role, what it does, the AI, and ready-made templates below](docs/imagens/bot-novo.png)

![The settings of a bot: its face and color, name, role and instructions, and the Brain group with the AI and a backup AI](docs/imagens/ia-do-bot.png)

### A browser for agents

Agents open pages, read them, click and fill forms in a browser inside Vitral. The right panel
shows the pages they opened as thumbnails, with what each agent is doing on its page; click one and
the browser takes the whole window, with the page at full size, the agents' tabs on top and a box
to talk to the agent below it. The browser belongs to the agent: you can click and type on the same
page, and an address you open in its tab is one it sees and can use. The chat tells you when its
agent opened a page, with a thumbnail and what it is doing there. Each site asks your permission,
addresses on your own machine's network never open, and what a page says reaches the agent marked as
third-party text. When only you can go on (a password, a code, a CAPTCHA), the agent asks, the
browser comes to the front, and what you type never passes through the model. It needs a
Chromium-based browser installed (Chrome, Chromium, Edge, Brave or Helium); on Linux, Vitral talks
to it through a private pipe, with no port open.

![A bot's chat on the left and, in the right panel, the page it opened as a thumbnail: a shop checkout where it applied a discount code](docs/imagens/navegador.png)

### Your chats on your phone

The Android app shows the chats on your computer and continues them from anywhere, as long as the
computer is on. Read the answer and the work behind it, reply with a photo or a file, allow or deny
a request, approve a plan, stop, or start a new chat in one of your folders. It tells you when a chat
finishes or needs you, with **Allow** and **Deny** on the notification itself.

Turn it on in **Settings › Phone** and scan the code. There is no account and no server of ours: the
phone and the computer talk directly when the networks let them, and through a public
[iroh](https://github.com/n0-computer/iroh) relay when they do not. What goes between them is
encrypted end to end; the relay sees only IP addresses, times and volume. With it on, closing the
window does not stop Vitral, so the phone still finds the computer.

![The Android app: the chat list with what is running and what is waiting for you, an open chat with the work folded into one line, and a permission request with Allow and Deny](docs/imagens/celular.png)

### Voice

Click the microphone and talk: the text appears in the message box while you speak, transcribed on
your own computer, so the audio never leaves it. The speech model (670 MB) downloads the first time.

### Settings you can search

**Ctrl+,** opens the settings, and you just type: the option shows up right there, from any of the
fourteen parts, ready to change. Shortcuts, sound and quiet hours, the width of the chat, the keys that
send and stop, the editor and the terminal that open your files. **Reset** puts a whole part back to
its defaults, with **Undo**, and your choices can be copied to another computer.

![The settings: the search field and the fourteen parts on the left, and the chat options on the right, from the width of the text to the key that sends a message](docs/imagens/configuracoes.png)

### And also

- **Nothing is lost on a crash.** If Vitral closes or the computer shuts down, what was running
  stays paused with **Resume**. While an agent is working, the computer does not suspend.
- **Suggested next message.** After each reply the box suggests what to send next; Tab accepts it.
- **Ideas board** (Ctrl+I) for what to do later.
- **Team memory.** Connect a shared memory server and agents share what they learn; you search and
  read it inside Vitral.

### A new chat in any folder

![The new chat palette: the folders that already have chats, with the path under each name, plus another folder and no folder](docs/imagens/novo-chat-em-outra-pasta.png)

### Finding what was said

Ctrl+F searches inside the chat, with a counter, F3 to move between matches and the matches
highlighted, ignoring accents and case.

![Search inside the conversation: the field with a search term, the match counter and the matches highlighted along the conversation](docs/imagens/busca-na-conversa.png)

## Install

### What you need first

- **At least one coding agent** installed and logged in (any of the ones above). Vitral offers to
  install Codex and Gemini for you.
- **Git.**
- A **plan** that handles several chats at once. Vitral shows the usage of each plan.
- Anything missing shows up as a warning in the window.

### Linux (x86_64)

```sh
curl -fsSL https://github.com/VictorMenegate/vitral/releases/latest/download/instalar.sh | sh
```

No `sudo`, no compiling. The script checks `SHA256SUMS` (and the signature, if `minisign` is
installed), downloads the package, tests that the binary starts, and installs only in your home
folder:

- the app in `~/.local/share/vitral/app/<version>/`, with `atual` (current) and `anterior`
  (previous) links;
- the desktop entry, icons and the `vitral` command in `~/.local/bin` (if that folder exists);
- data in `~/.local/share/vitral` and preferences in `~/.config/vitral`.

Needs glibc 2.39 or newer (Ubuntu 24.04, Fedora 40 and later).

**Updates are automatic.** Vitral looks for a new version, checks its signature, installs it in the
background and tells you once: "Version X ready · Restart". It **never restarts by itself**, and asks
first if chats are working. In **Settings › Updates** you choose Automatic, Notify only or Off. If a
new version fails to open twice, the next attempt goes back to the previous one and tells you.

### Windows 10 (1809) and 11, x64

Download `vitral-<version>-windows-x86_64-instalador.exe` from the
[latest release](https://github.com/VictorMenegate/vitral/releases/latest) and run it. The install is
per user, **no administrator needed**.

- **SmartScreen warns the first time.** The installer has no paid code-signing certificate, so
  Windows shows SmartScreen: **More info › Run anyway**. The real check is the SHA-256 and the
  minisign signature, below.
- The app goes to `%LOCALAPPDATA%\Programs\Vitral` with a Start menu shortcut; data in
  `%LOCALAPPDATA%\vitral` and configuration in `%APPDATA%\vitral`. Uninstalling removes only the
  program: data and configuration stay.
- You also need **Git for Windows**: Claude Code runs its commands in its Git Bash.
- There is a **portable** `.zip` too: run `vitral.exe` directly. It only tells you about new
  versions, with **Download**, which opens the release page.

### Android 8 or later

On the phone, open
[`vitral-android.apk`](https://github.com/VictorMenegate/vitral/releases/latest/download/vitral-android.apk)
and install it. Android asks once to allow installs from the browser. Then, on the computer, open
**Settings › Phone**, turn it on, and scan **Show code** with the app.

- The phone and the computer should have the same version. When the computer is ahead, the app offers
  the matching APK.
- Whoever connects can do what you can do in the app. Lost the phone? **Remove** it in the same place.

## Verify what you downloaded

Every release file is listed in `SHA256SUMS`, which is signed with **minisign** (Ed25519). The public
key is [`pacote/vitral.pub`](pacote/vitral.pub), the same one built into the app to check every
automatic update.

```sh
# in the folder where you downloaded the release files
minisign -Vm SHA256SUMS -P RWTYL8CpwbDBQDlQSSec/5qzypGrJ8CnO/aKN6XDMIuKEQajo8ZmyHoS
sha256sum -c SHA256SUMS --ignore-missing
```

`vitral-versao.json` (the manifest the updater reads) has its own signature,
`vitral-versao.json.minisig`.

## How it works

```
you
 │
 ├─ chat "Coupon in the cart" ─── directly in ~/Projects/shop
 ├─ chat "New footer"         ─── directly in ~/Projects/site
 ├─ bot  "Reviewer"           ─── in ~/Projects/shop, asked by the other chats
 └─ ...
```

- **One chat, one folder.** Each chat runs its agent directly in its folder: what it changes is in
  your folder right away. Permission mode, model, effort and account are chosen per chat.
- **Chats that talk to each other.** A chat can message another, open a new one or ask a bot.
  After 6 automatic messages in a row between the same two chats, Vitral waits for you.
- **Your data stays with you.** Conversations live on your computer, written in a way that survives
  power loss. The agent calls its own model with its own login; voice is transcribed locally.

## Questions

**Is there a desktop app for Claude Code, Codex and the other coding agents?**
Yes: Vitral runs them in one window, many at once, with their own logins.

**Can I run several AI coding agents in parallel on the same project?**
Yes. Each chat works in its folder, and Vitral warns you when two chats edit the same file.

**Does it need an API key?**
No. It uses the login and the plan of each agent you already have.

**Does my code or my voice go anywhere new?**
No. Code goes only where your agent already sends it, and voice is transcribed on your computer. If you
turn on the phone app, the chats also go to your phone, encrypted end to end.

## What Vitral is not

- **Not an editor.** Vitral organizes and supervises agents; the agents write the code.
- **Not a model.** It has no AI of its own: it uses your agents' plans, and several chats at once
  spend more of them.
- **Not a server.** There is no background service: closing the window leaves what was working
  paused, with **Resume** on the next launch (in **Until done**, the chat goes on by itself), and
  workflows on a schedule run while Vitral is open. With the phone app on, or with **Keep running when
  closed** in the settings, it goes on without the window until you choose **Quit**.
- **One per user.** Opening it again hands the request to the window that is already open.

## Building from source

```sh
git clone https://github.com/VictorMenegate/vitral.git
cd vitral
cargo build                     # rust-toolchain.toml pins the Rust version
cargo test
./target/debug/vitral           # opens the app
./target/debug/vitral --versao  # version, channel and commit, no window
```

On Fedora, build dependencies: `libxkbcommon-devel libxkbcommon-x11-devel wayland-devel
vulkan-loader-devel fontconfig-devel freetype-devel libxcb-devel`. On Ubuntu 24.04:
`pkg-config libxkbcommon-dev libxkbcommon-x11-dev libxcb1-dev libx11-xcb-dev libx11-dev
libwayland-dev libvulkan-dev libfontconfig-dev libfreetype-dev`.

`CLAUDE_FALSO=1` swaps the agent for a fake one that does not call any model, for testing, and
`ferramentas/aceite-do-time.sh <binary>` runs the end-to-end check of bots, channels, workflows and
the browser. `ferramentas/prints-readme.sh <binary>` takes the images of this README again, from the
real app with demo data.

## More documentation

- **[Manual](docs/MANUAL.en.md)** (English translation of [LEIA-ME.md](LEIA-ME.md)): how each part
  works, what has been decided, and the gotchas.
- **[NOVIDADES.md](NOVIDADES.md)**: what changed in each version (Portuguese); the release notes
  on GitHub carry the same text.

## License

Vitral is MIT: see [LICENSE](LICENSE). Bundled third-party code and fonts keep their own licenses,
next to them in the repository (`vendor/`, `assets/fontes/OFL.txt`).

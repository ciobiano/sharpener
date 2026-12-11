<img src="site/scripts/brand/icon.svg" width="96" height="96" alt="Sharpener icon">

# Sharpener

A native Rust infinite canvas for planning, working and sketching. It is modeled on the
behavior of [Paper](https://paper.design) and built clean-room on `wgpu` + `winit` + `egui`.

![Sharpener main window](docs/screenshots/app_demo.png)

A local-first design and whiteboard tool. Projects are folders of pages; each page is an
infinite canvas with frames, groups, components and instances, auto layout and constraints,
vector paths and booleans, gradients and image fills, rich text, smart guides, and
pressure-sensitive ink — plus a whiteboard mode: hand-drawn (rough.js-style) shapes, arrows that
bind to shapes and re-route, elbow connectors, sticky notes, a laser pointer and a shape
library. Everything autosaves, and exports to PNG, SVG and PDF; Excalidraw files and SVG import.

![Figma-core features](docs/screenshots/milestone3_figma_core.png)

> **Clean-room note.** `analysis/PAPER_ARCHITECTURE.md` documents how Paper Desktop 0.5.15 is
> put together, from a licensed install. The Electron package turned out to be a thin shell
> around the hosted web editor. Sharpener re-implements *behavior* only. No Paper code,
> shaders, icons, fonts or assets are used or committed. The UI and canvas text use
> [Inter](https://rsms.me/inter/) 4.1 (SIL OFL 1.1), bundled in `assets/fonts/`.

## Reverse-engineered origin

Sharpener is a fork of [michaelshimeles/sketch](https://github.com/michaelshimeles/sketch), an
independent, clean-room-style reimplementation. Sketch was reverse engineered from
[Paper](https://paper.design) by studying the behavior of the Paper desktop app with
[REA](https://github.com/morluto/rea) and Claude Code. Neither project is affiliated with or
endorsed by Paper. No original Paper code or assets are included in this repository.

## Workspace guides

- [What’s new and how to get started](docs/sketch-update.md)
- [Build and play a prototype](docs/prototypes.md)

## Projects

Sharpener opens on a **home screen** of your projects (recents grid with thumbnails, New, Import,
and Rename / Duplicate / Move to Trash from each card's ⋯ menu or right-click; restore from
Trash). Each project is a plain folder in `~/Documents/Sharpener/<name>/` holding `project.json`
(with the project's design tokens and comments), one JSON file per page in `pages/` and files
attached to comments in `attachments/`. Work is autosaved about a second after each change with
crash-safe atomic writes; files are versioned and older versions migrate on load. Set
`SHARPENER_HOME` to use another folder.

Sharpener used to be called Sketch, and before that paper-rs. On first launch it moves the
projects folder from `~/Documents/sketch-rs` (or `~/Documents/paper-rs`) to
`~/Documents/Sharpener`, and its settings folder from `sketch-rs` to `Sharpener` (`sharpener`
on Linux). The old `SKETCH_RS_*` and `PAPER_RS_*` environment variables still work when the
matching `SHARPENER_*` one isn't set. The Mac app still answers to
`Contents/MacOS/sketch-rs-mcp`, so agents set up before the rename keep working. Documents keep
the `.sketch-rs` extension and format, and `.paper-rs` files and older libraries still open.

A project has any number of **pages** (Pages list at the top of the left sidebar: + to add,
double-click to rename, right-click to duplicate or delete, drag to reorder). Each page is its
own infinite canvas with its own undo history and view. Copy and paste works between pages and
between projects.

## Download

Get the latest version from the
[releases page](https://github.com/ciobiano/sharpener/releases/latest). What changed in each
version is in [CHANGELOG.md](CHANGELOG.md).

| System | File |
|---|---|
| macOS 11 or later, Apple Silicon and Intel | `Sharpener.dmg` |
| Windows, x64 | `Sharpener-<version>-windows-x64.zip` |
| Windows on Arm | `Sharpener-<version>-windows-arm64.zip` |
| Linux, x86_64 | `Sharpener-<version>-linux-x86_64.tar.gz` |
| Linux, ARM64 | `Sharpener-<version>-linux-arm64.tar.gz` |

None of the apps are notarized or signed by a publisher yet, so each system stops them the first
time:

- **macOS:** on macOS 15 or later, open System Settings › Privacy & Security and click Open
  Anyway next to the note about Sharpener. On earlier versions, Control-click Sharpener in
  Applications and choose Open.
- **Windows:** unzip the folder and open `sharpener.exe`. If Windows says it protected your PC,
  click More info, then Run anyway.
- **Linux:** unpack the folder somewhere it can stay and run `./sharpener`.
  `scripts/install-linux-desktop.sh`, inside the folder, adds Sharpener to the app launcher. The
  Linux builds need glibc 2.35 or later (Ubuntu 22.04, Debian 12, Fedora 36 and newer).

The Mac app checks for updates itself. On Windows and Linux, download new versions from the
releases page. Video export needs macOS; elsewhere the Video section is disabled.

## Build and run

You need Rust 1.95 or newer (`rust-version` in `Cargo.toml`; the latest stable is recommended). Install it with [rustup](https://rustup.rs).

```sh
git clone https://github.com/ciobiano/sharpener.git
cd sharpener
cargo build --release
./target/release/sharpener                  # projects home screen
./target/release/sharpener --demo           # sample planning board (not saved)
./target/release/sharpener ~/Documents/Sharpener/Plan   # open a project folder
./target/release/sharpener board.sketch-rs   # open a Sketch 0.1 document
```

### macOS

The download is a universal app for Apple Silicon and Intel on macOS 11 or later. It isn't
notarized yet, so macOS stops it the first time you open it. On macOS 15 or later, open System
Settings › Privacy & Security and click Open Anyway next to the note about Sharpener. On earlier
versions, Control-click Sharpener in Applications and choose Open. After that it opens normally. It checks for new releases once a day through [Sparkle](https://sparkle-project.org)
and offers to install them; Sharpener › Check for Updates… checks at once. To build it yourself:

```sh
xcode-select --install          # command line tools (linker)
curl https://sh.rustup.rs -sSf | sh
cargo build --release && ./target/release/sharpener --demo
```

It uses Metal through wgpu. Shortcuts use ⌘, and trackpad pinch zooms.

`scripts/release-macos.sh` builds the universal `Sharpener.app` with `sharpener-mcp` inside, signs
it with a Developer ID certificate, notarizes it and packages `Sharpener.dmg`, plus the zip and
signed `appcast.xml` that installed copies update from. The one-time credential setup is at the
top of the script. Releases go to the repository named in `SUFeedURL`. About shows the version
and, in brackets, the build (`CFBundleVersion` in `packaging/macos/Info.plist`), for example
0.1.2 (0.1.3). Installed copies update only to a higher build, so raise the build for every
release; the version in `Cargo.toml` changes only when you want the visible version to.
Publishing the release starts the `Windows and Linux builds` workflow
(`.github/workflows/desktop.yml`), which builds the Windows and Linux packages and attaches them
to the same release.

Without a Developer ID certificate, `SIGN_IDENTITY=- scripts/release-macos.sh` signs ad hoc and
skips notarizing. Gatekeeper blocks that build on other Macs, but on the Mac that built it the
installed copy still updates through Sparkle from each release you publish.

### Linux

```sh
# Debian/Ubuntu runtime libraries (usually already present on desktops)
sudo apt install libxkbcommon-x11-0 libxcb-xkb1 libvulkan1 mesa-vulkan-drivers
cargo build --release && ./target/release/sharpener --demo
```

It runs on X11 and Wayland through Vulkan, or GL as a fallback. Shortcuts use Ctrl. File
dialogs use the XDG desktop portal.

The desktop entry and the app icon live in `packaging/linux`. Install them into your home to get
a launcher entry and the Sharpener icon in the taskbar and the Alt+Tab switcher:

```sh
scripts/install-linux-desktop.sh target/release/sharpener
```

The script takes the binary from the PATH when you leave the path out. The icons are rendered
from the brand icon in `site/scripts/brand/icon.svg`, the same one the Mac build uses, so rerun
`cargo run --example gen-linux-icons` after changing it.

### Windows

Install Rust with [rustup](https://rustup.rs) and the
[Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) with the
"Desktop development with C++" workload (the linker). On Windows on ARM, use the ARM64 rustup
(`rustc -vV` shows `host: aarch64-pc-windows-msvc`) and also select the MSVC ARM64 build tools,
which that toolchain needs to link. An x64 toolchain also works, but it builds an x64 binary
that runs under emulation.

```powershell
cargo build --release
.\target\release\sharpener.exe --demo
```

It uses Vulkan or DirectX 12 through wgpu. Shortcuts use Ctrl, and file dialogs are the native
Windows ones. Projects go in your Documents folder (OneDrive's, if Documents is redirected
there). It has been run natively on Windows 11 ARM64; the x64 build has been run only under
x64 emulation on that machine (see Known gaps).

### Headless (servers, CI)

No display is needed. wgpu renders offscreen, through Mesa lavapipe when there is no GPU:

```sh
sharpener --screenshot ui.png --demo --size 1440x900 --scale 2      # full UI
sharpener --screenshot home.png --home                              # projects home screen
sharpener --export-png out.png PROJECT_DIR --page 0 --scale 2 [--transparent]
sharpener --export-svg out.svg PROJECT_DIR
sharpener --export-pdf out.pdf PROJECT_DIR --frames                 # one PDF page per frame
sharpener --export out_dir PROJECT_DIR --format png --scope frames  # a folder of PNGs
sharpener --import board.excalidraw                                 # new project, prints its folder
```

### Video export

With one layer selected (usually a frame), the Style panel's Video section has a Record button.
Pick 1x or 2x, a frame rate (24, 30 or 60 fps) and a length cap (15 s, 60 s or 5 min). Sharpener
captures the layer while you or an agent keep editing, and the capture rate drops (to 30, 20, 15,
10, 5 fps, whichever are below your choice) rather than stalling the UI when the encoder falls
behind. Recording ends at the cap, or when you press Stop.

Stop returns at once. The button reads "Saving…" while the file is finished in the background,
then a save dialog asks for an H.264 `.mp4`. If you cancel the dialog the recording is kept, and
the section offers "Save last recording…" until you start a new one.

The video has one fixed size: the union of the layer's drawn bounds (shadows and outlines
included) over the whole recording, padded to an even number of pixels. If the layer grows
mid-recording, earlier frames sit on white at their own size and position rather than being
scaled. Frames are spooled to temporary PNGs while recording and encoded at Stop. Encoding uses
the system encoder (AVFoundation), so no encoder is bundled and no ffmpeg is needed. This needs
macOS; elsewhere the section shows but is disabled.

## AI agents (MCP)

![A sign-in screen written by an agent through write_html](docs/screenshots/milestone7_mcp.png)

Sharpener serves the [Model Context Protocol](https://modelcontextprotocol.io) while it runs, so
agents such as Claude Code and Codex can read and design on the open canvas, the way Paper's
own MCP server works (behaviour notes: `analysis/paper-mcp.md`). Every tool call runs through
the editor like a user edit: one undo step per call, and the window repaints immediately.

* **Streamable HTTP** (built into the app): `http://127.0.0.1:29980/mcp`. Paper uses 29979, so
  both can run. Loopback only; requests from browsers (with an `Origin` header) and foreign
  `Host` headers are rejected. `SHARPENER_MCP_PORT=NNNN` changes the port; `SHARPENER_MCP=0`
  turns the server off.
* **stdio**: `sharpener-mcp` (built next to `sharpener`, and in the Mac download at
  `/Applications/Sharpener.app/Contents/MacOS/sharpener-mcp`, or `sharpener-mcp.exe` on Windows) relays stdio to the running app. It
  lists the tools even when the app is closed, and tells the agent to start the app if a
  call can't reach it.

The commands below register the server as `sharpener`. A setup registered as `sketch` before
the rename keeps working; the name is only the agent's label for it.

### Claude Code

```sh
# HTTP (the app must be running)
claude mcp add --transport http --scope user sharpener http://127.0.0.1:29980/mcp
# or stdio through the bridge
claude mcp add --scope user sharpener -- /Applications/Sharpener.app/Contents/MacOS/sharpener-mcp
```

### Codex

```sh
# HTTP
codex mcp add sharpener --url http://127.0.0.1:29980/mcp
# or stdio
codex mcp add sharpener -- /Applications/Sharpener.app/Contents/MacOS/sharpener-mcp
```

which writes this to `~/.codex/config.toml` (either form works):

```toml
[mcp_servers.sharpener]
url = "http://127.0.0.1:29980/mcp"
# command = "/Applications/Sharpener.app/Contents/MacOS/sharpener-mcp"
```

Then ask the agent something like *"In Sharpener, create a 390×844 mobile artboard and design a
sign-in screen"*, or *"draw a flowchart of our deploy process on a new page, hand-drawn
style"*.

### Tools

Names and arguments follow Paper's MCP server where Sharpener has an equivalent, so prompts
written for Paper work here too.

| Group | Tools |
|---|---|
| Projects & pages | `list_resources`, `open_file`, `create_file`, `create_page`, `rename_pages` |
| Read | `get_basic_info`, `get_selection`, `get_node_info`, `get_children`, `get_tree_summary`, `get_computed_styles`, `get_jsx`, `find_nodes`, `get_fill_image`, `get_font_family_info`, `get_guide` |
| See | `get_screenshot` (PNG image content of a node or the page), `export` (PNG/SVG/PDF files), `export_combined_pdf` |
| Write | `create_artboard`, `write_html`, `update_styles`, `set_text_content`, `rename_nodes`, `duplicate_nodes`, `move_nodes`, `delete_nodes`, `finish_working_on_nodes` (saves) |
| Design tokens | `get_tokens` (JSON, CSS `:root` or Tailwind v4 `@theme`), `create_tokens`, `set_tokens` |
| Comments | `list_comment_threads`, `get_comment_thread`, `list_comment_thread_authors`, `set_comment_thread_status` |
| Sharpener extras | `create_shape` (rectangles, ellipses, diamonds, stars, stickies, text, lines, arrows bound to shapes), `select_nodes`, `undo`, `redo`, `reply_to_comment_thread`, `set_comment_reaction` |

`write_html` takes HTML with inline styles: flexbox (`display:flex`, direction, gap, padding,
alignment, `flex-grow`, wrap) and block stacking map onto auto layout with CSS's stretch rules;
text gets size, weight, italic, color, line height, letter spacing, alignment and rich-text
runs (`<b>`, `<i>`, `<span style>`); boxes get backgrounds (colors, gradients, images),
borders, radii, opacity and blend modes; `<img>` takes local paths or `data:` URIs and `<svg>`
is imported as vectors. `update_styles` takes the same CSS as JSON, plus the hand-drawn keys
`sketch`, `roughness`, `fillStyle`, `strokeStyle`. Node ids look like `3fa9c1:14` (page and
node); `pageId` lets an agent work on another page without switching the user's view.

**Design tokens** are named values saved with the project: colors, spacing, radii, font sizes
and weights, line heights, letter spacing, opacity, breakpoints and container widths. A token
can alias another (`--primary: var(--blue-500)`). Styles passed to `write_html`,
`update_styles` and `create_artboard` can use `var(--name)` or `var(--name, fallback)`; the
layer remembers which properties came from which tokens, and changing or renaming a token
updates those layers on every page. Setting a property to a plain value unlinks it, and a
property changed by hand in the inspector stops following its token. `get_computed_styles` shows linked properties as `var(...)`. With
nothing selected, the inspector's Tokens section lists the tokens by type and edits them.

You can link a layer to a token by hand too. The fill color, corner radius, auto layout gap and
padding, and a text layer's font size, color and weight each have a token button that lists the
tokens of the matching type. A linked field shows the token's name instead of its value; its
menu switches to another token or unlinks the field, which keeps the current value. Typing a new
value into a linked field unlinks it. Each pick or unlink is one undo step.

**Comments** pin feedback to the design. Press C (or pick the speech bubble in the toolbar),
click a layer or an empty spot, type and press Return; Shift+Return starts a new line. While
commenting, dragging moves the canvas, and a click places a comment. Pins stay on the canvas
after you close a thread, resolved ones included (they turn grey with a check), and follow
their layer when it moves. Hover a pin to preview the thread; click it to read it, reply,
react, attach files (copied into the project's `attachments/` folder), resolve or reopen it,
or delete it. A reply you leave unsent is still there when you reopen the thread. Type `@` to
mention someone who has commented in the project, or `@agent` for any agent; arrow keys and
Return pick a name. Shift+C hides or shows the pins. The Comments view (Agent tab in the
inspector, then Comments) lists open, resolved or all threads; clicking one jumps to its pin.
Your name comes from your macOS account the first time you comment; Rename at the bottom of
the Comments view changes it.

Agents work through the same threads. `list_comment_threads` finds open feedback
(`mentionedUserId: "agent"` narrows it to threads that say @agent), `get_comment_thread`
returns every message with its mentions, reactions and attachments (images come back as
images too), and the agent replies, reacts and resolves under its own name, taken from its
MCP client (Claude Code shows as "Claude Code"). `reply_to_comment_thread` takes
`resolve: true` to reply and close the thread in one call. People who share a project folder
each comment under their own name.

### Deliver mentions to a running agent

The Comments view decides when comments for agents go out. **When I send** (the default) keeps
them: leave comments on as many frames as you like, then press Send on the bar at the top of
the canvas, and the agent gets them all in one message. Held comments show "Not sent" in the
Comments view, and nothing is lost if you quit first. If you tell the agent in chat to look
instead, a held comment stops waiting as soon as the agent it is for reads the thread. **Right away** sends each comment as you post it. In either mode, a reply in a thread that
already has an agent in it goes to that agent without a new @, so you can go back and forth
in the thread. A reply that names agents goes to exactly those agents. Send needs a
connected listener for each agent a comment is for; comments for an agent nobody is
listening as stay waiting, and the status says which. Resolving a thread drops its held
comments. An agent reading the thread picks up only the held comments meant for it.

Run one listener per receiving conversation. Its name appears in the Sharpener comment picker while it is connected. A named mention goes to listeners with that name. During testing, `@agent` reaches every listener. Two sessions registered under the same name both receive its mentions.

Build the app and bridge with `cargo build --bins`. For a Codex conversation in T3 Code, run this in the foreground with the ID of the conversation you want to receive comments:

```sh
target/debug/sharpener-mcp --deliver-mentions Codex -- t3 thread send "$T3CODE_THREAD_ID" -
```

T3 sets `T3CODE_THREAD_ID` inside a thread. In a separate terminal, substitute the destination thread ID. The same command works for another T3 provider when you change the listener name and destination thread. The listener finds every open Sharpener app by itself, development builds included.

For another host, replace the command after `--` with its message sender. Sharpener runs it once per mention and writes one JSON event to its standard input. The event contains the local `mcpUrl`, a `message` to hand to the agent, and a `mention` object with `commentThreadId`, `messageId`, and `fileId` when available. When the person sent several comments together, `mention.also` lists the others as `{commentThreadId, messageId}` objects in order, and `message` names every one of them. Configure the host to use that Sharpener MCP endpoint. The host needs a way to submit a message to an existing conversation.

Posting a new comment or reply in Sharpener triggers delivery. The listener starts at the latest comment, retries a failed command, and advances after a successful exit. A receiver can use the message ID to deduplicate a retry. A running listener can recover up to 64 recent events after a disconnect. Stop the listener with Ctrl+C.

### Use Claude Code's native channel

The bridge ships inside the app and also serves Sharpener's tools, so one entry covers both directions. Register it with Claude Code in the directory you work in:

```sh
claude mcp add --scope local sharpener-mentions -- /Applications/Sharpener.app/Contents/MacOS/sharpener-mcp --claude-channel
```

Then start a Claude Code terminal session there:

```sh
claude --dangerously-load-development-channels server:sharpener-mentions
```

Claude Code asks you to confirm the custom development channel. No port setup is needed: every open Sharpener app lists its MCP port for the bridge, so it finds the installed app, a dev build on another port, or both. Comments come from all of them; tool calls go to the newest one. Set `SHARPENER_MCP_PORT` in the bridge's environment only to pin it to one port.

Post a new comment or reply containing `@Claude Code` or `@agent` (and press Send, unless the Comments view is set to Right away). Each addressed session gets one message with what every comment says, who wrote it, and which layer and page it is on, so the agent starts on the design without looking each thread up. Attachments and older replies stay a `get_comment_thread` call away. You can mention Claude Code before its first reply. Opening a saved project or posting a reply through MCP sends no event. Comments posted while the channel is offline are still available through `list_comment_threads`.

Claude documents the startup flag and organization settings in its [channels reference](https://code.claude.com/docs/en/channels-reference).

## Tests

```sh
cargo test                                # ~140 tests: unit, scenario, headless GPU, CLI
SHARPENER_REQUIRE_GPU=1 cargo test         # fail (instead of skip) when no GPU adapter exists
cargo test --release --test perf -- --nocapture   # 10k-element frame timings
```

* **Unit tests** cover geometry, vector paths, the rough.js port (compared with real
  rough.js 4.6.4 output), auto layout and constraints, booleans, rich text spans, the elbow
  router, formats and migrations, atomic writes, the project store, PDF structure, Excalidraw
  and SVG import, the palette's fuzzy matching and the shortcut table.
* **Scenario tests** drive the editor with synthetic pointer and keyboard events:
  `src/editor/tests.rs` (core editing), `tests/projects.rs` (projects, autosave, pages),
  `tests/figma.rs` (groups, components, auto layout, constraints, pen, booleans, rich text,
  guides), `tests/excalidraw.rs` (hand-drawn style, arrows, quick-connect, stickies, laser,
  library), `tests/workflow.rs` (layers drag, palette, shortcuts), `tests/io.rs` (export,
  import, clipboard, CLI), `tests/mcp.rs` (every MCP tool on a headless session, then an rmcp
  client over HTTP and through the `sharpener-mcp` stdio bridge).
* **Headless GPU tests** render through wgpu, assert pixels and write the screenshots below.
  One rasterizes the SVG export with resvg and compares it with the GPU render; one renders
  the PDF export with pdftoppm when installed.

| Milestone | Screenshot(s) in `docs/screenshots/` |
|---|---|
| 1. Local projects | `milestone1_home.png`, `milestone1_trash.png` |
| 2. Pages | `milestone2_pages.png` |
| 3. Figma core | `milestone3_figma_core.png`, `milestone3_canvas.png` |
| 4. Excalidraw core | `milestone4_whiteboard.png` |
| 5. Inspector, palette, shortcuts | `milestone5_inspector.png`, `milestone5_palette.png`, `milestone5_shortcuts.png` |
| 6. Import / export | `milestone6_pdf_page.png` (PDF rasterized by pdftoppm), `milestone6_excalidraw_import.png`, `milestone6_svg_import.png` |
| 7. MCP server | `milestone7_mcp.png` (a screen written through `write_html`, captured with `get_screenshot`), `milestone7_mcp_live_xvfb.png` (the live app after Claude Code drew into it over the stdio bridge), `milestone7_mcp_live_windows_arm64.png` (the same on Windows 11 ARM64, over HTTP and the bridge) |
| Sketch 0.1 | `m1_*` … `m6_*`, `app_demo.png`, `x11_window_xvfb.png` |

## Using it

![Whiteboard features](docs/screenshots/milestone4_whiteboard.png)

The tools sit in the floating bar at the bottom of the canvas. Select a layer to edit it in
the **Design** panel on the right. The **Layers** panel on the left shows the tree: click to
select, Shift-click to add, double-click to rename, and use 👁 / 🔒 to hide or lock. The
**Up/Down** buttons reorder.

* Draw a frame around existing shapes and it adopts them. Shapes drawn inside a frame become
  its children, and dragging a layer into or out of a frame re-parents it.
* Top-level frames that contain content act as canvas regions. Drag from their body to
  marquee-select inside them, and drag the frame by its name label.
* The pencil keeps a constant on-screen width at any zoom. With nothing selected, set width,
  smoothing and color in the Design panel.
* Hold ⌘/Ctrl while dragging to suspend snapping.

### Keyboard shortcuts

⌘ on macOS, Ctrl on Linux and Windows. Press `?` or ⌘/ in the app for the full grouped list
(100+ bindings), or ⌘K to search every command.

| Keys | Action | Keys | Action |
|---|---|---|---|
| V / 1 | Move | ⌘K | Command palette |
| H, or hold Space | Hand (pan) | ⌘Z / ⌘⇧Z | Undo / redo |
| F or A | Frame | ⌘G / ⌘⇧G | Group / ungroup |
| R / 2, O / 4, D / 3 | Rectangle, ellipse, diamond | ⌘⌥G | Frame selection |
| ⇧Y, ⇧S | Polygon, star | ⌘⌥K / ⌘⌥B | Create component / detach |
| L / 6, ⇧L / 5 | Line, arrow | ⇧A / ⌥⇧A | Add / remove auto layout |
| P, ⇧P / 7 | Pen, pencil | ⌥A ⌥H ⌥D / ⌥W ⌥V ⌥S | Align left/center/right, top/middle/bottom |
| T / 8, S | Text, sticky note | ⌥⇧H / ⌥⇧V | Distribute spacing |
| K | Laser pointer | ⌥⇧U S I E | Union, subtract, intersect, exclude |
| C | Comment | ⇧C | Show / hide comments |
| E / 0 | Eraser | ⌘E | Flatten |
| G | Generate image (box and prompt only; no image model yet) | | |
| 9, ⌘⇧K | Place image | ⌘B / ⌘I / ⌘U / ⌘⇧X | Bold, italic, underline, strikethrough |
| Enter / ⇧Enter | Edit (text, path) / select parent | ⌘⌥H | Hand-drawn style |
| Tab / ⇧Tab | Next / previous sibling | ⇧H / ⇧V | Flip |
| ⌥-drag | Duplicate while dragging | ⌘⌥C / ⌘⌥V | Copy / paste properties |
| ⌥ hover | Measure distances | ⌘R | Rename |
| ⌘= / ⌘- / ⇧0 | Zoom in / out / 100% | ⇧1 / ⇧2 | Zoom to fit / selection |
| PageUp / PageDown | Previous / next page | ⌘\\ | Show / hide sidebars |

## Feature parity: Paper / Figma / Excalidraw vs Sharpener

Columns 2–4 say whether each product has the feature (✓) and where the behavior was learned:
Paper from its desktop shell and public docs (`analysis/PAPER_ARCHITECTURE.md`), Figma from
public docs (`analysis/FIGMA_NOTES.md`), Excalidraw from its MIT source
(`analysis/EXCALIDRAW_NOTES.md`). The last column is Sharpener: ✅ done, ⚠️ partial (see
Known gaps), ⏳ planned in a later milestone, ❌ not planned.

| Feature | Paper | Figma | Excalidraw | Sharpener |
|---|---|---|---|---|
| Local projects, recents grid, trash | (cloud dashboard) | ✓ (cloud) | (single file) | ✅ Folders in `~/Documents/Sharpener`, thumbnails, rename/duplicate/trash/restore |
| Autosave, crash-safe, versioned files | ✓ (cloud) | ✓ (cloud) | ✓ (browser storage) | ✅ 1 s autosave, atomic writes, migration chain (page v1→v3) |
| Pages, infinite canvas per page | ✓ | ✓ | – | ✅ Per-page history and camera, reorder/duplicate/delete |
| Frames with clipping | ✓ | ✓ | ✓ | ✅ ⚠️ clip is rectangular (corner radius not clipped) |
| Groups | ✓ | ✓ | ✓ | ✅ Bounds follow children, click selects group, double-click enters, scale on resize |
| Components, instances, overrides | – | ✓ | (library only) | ✅ Live sync, per-property overrides, reset, detach, go to main |
| Auto layout (direction, gap, padding, hug/fill/fixed, wrap) | ✓ (flexbox) | ✓ | – | ✅ Drag-reorder in flow, space-between, absolute children |
| Constraints | – | ✓ | – | ✅ Left/right/stretch/center/scale per axis, ⌘ to ignore |
| Pen tool, vector point editing | ✓ | ✓ | – | ✅ Corner/smooth points, handles (⌥ breaks), close, delete, toggle |
| Boolean ops (union/subtract/intersect/exclude), flatten | (roadmap) | ✓ | – | ✅ ⚠️ destructive (result is a path, curves flattened) |
| Gradients (linear, radial) | ✓ | ✓ | – | ✅ Multi-stop, angle, radius; ⚠️ no on-canvas gradient handles |
| Image fills | ✓ | ✓ | ✓ (image element) | ✅ Fill/fit/stretch/tile, place image (⌘⇧K), drag-and-drop, stored in project |
| Strokes: width, align, dash, caps, joins | ✓ | ✓ | ✓ | ✅ |
| Corner radius (per corner), polygons, stars | ✓ | ✓ | – | ✅ |
| Opacity, blend modes | ✓ | ✓ | ✓ (opacity) | ✅ ⚠️ canvas renders 5 modes exactly, all 16 exact in SVG |
| Rich text (per-range bold/italic/size/colour) | ✓ | ✓ | – | ✅ Plus underline, strikethrough, line height, letter spacing |
| Align / distribute | ✓ | ✓ | ✓ | ✅ ⌥A/D/W/S/H/V, ⌥⇧H/V |
| Smart guides, spacing, measurement | ✓ | ✓ | – | ✅ Edge/center snap, equal spacing, ⌥-hover distances |
| Hand-drawn (rough) style per element | – | – | ✓ | ✅ rough.js 4.6.4 port, verified against rough.js output; sloppiness, fill styles |
| Bound arrows, elbow arrows, quick shapes, sticky notes | – | (FigJam) | ✓ | ✅ Orbit binding that follows shapes, straight/curved/elbow, 5 heads, diamond, quick-connect, stickies |
| Laser pointer, shape library | – | (FigJam) | ✓ | ✅ Fading laser trail; shared library with starter items |
| Inspector, layers drag-reorder, command palette (⌘K) | ✓ | ✓ | ✓ | ✅ Sectioned inspector, tree drag above/below/into, fuzzy palette over actions, pages, layers, library |
| Export PNG / SVG / PDF of selection, frame, page | ✓ | ✓ | ✓ (PNG/SVG) | ✅ Selection, each frame, page or all pages; vector PDF with gradients, images, blend modes; copy as PNG/SVG |
| Import .excalidraw / SVG, copy-paste across projects | – | ✓ (SVG) | ✓ | ✅ .excalidraw scenes, .excalidrawlib libraries, SVG (paths, gradients, images, text), system clipboard between pages, projects and apps |
| Freehand ink with pressure | – | (pencil) | ✓ | ✅ Smoothing, pressure, eraser |
| MCP server for AI agents | ✓ | ✓ (Dev Mode) | ✓ (community) | ✅ Streamable HTTP in the app + stdio bridge; Paper-compatible tool names, `write_html`, screenshots, whiteboard shapes |
| Design tokens / variables | ✓ | ✓ (variables) | – | ✅ Typed tokens with aliases, `var()` in agent styles, linked layers follow changes; JSON, CSS and Tailwind output |
| Comments | ✓ | ✓ | (Excalidraw+) | ✅ Threads pinned to layers, replies, reactions, attachments, @mentions; agents read, reply and resolve over MCP |
| Multiplayer, cloud sync, plugins | ✓ | ✓ | ✓ | ❌ local-first by design |

## Known gaps

* **Paper's document model is HTML/CSS.** Sharpener uses geometric nodes with flexbox-like auto
  layout on frames; there are no variables, CSS export or code generation.
* **Rendering approximations.** Frame clipping is a rectangle (scissor), so rounded frames
  don't clip their corners. Group opacity multiplies into children instead of compositing the
  group. Overlay, color dodge/burn, hard/soft light, difference, exclusion, hue, saturation,
  color and luminosity blend as Normal on the canvas (they are exact in SVG export).
* **Booleans are destructive**: the result is a new vector path with flattened curves.
  Gradients are edited in the inspector only.
* **macOS testing is thin.** The notarized universal build runs on an M4 Pro Mac under the
  hardened runtime. The window opens on Metal, Sparkle loads, MCP edits land and autosave
  writes them. Mouse, trackpad and keyboard input, the menus, Sparkle's update window and the
  Intel slice haven't been tested on a Mac. On Linux, the real window was exercised under Xvfb;
  the screenshot is `x11_window_xvfb.png`.
* **Windows** has been run on one machine: Windows 11 ARM64 (Snapdragon X Elite, Adreno
  X1-85), natively. The x64 build was run there under x64 emulation, not on x64 hardware.
  `sharpener.exe` is a console program, so starting it from Explorer also opens a console
  window (which carries the log and the CLI output).
* **Pen pressure.** winit 0.30 does not expose tablet pressure for pen events that arrive as
  mouse input, which is common with macOS and Wacom tablets. Pressure comes from touch/pen
  `force` when the platform reports it. Otherwise it is simulated from stroke velocity.
* **Text** uses Inter by default, or any font installed on the system that a CSS
  `font-family` names (through MCP; there is no font picker yet). There is no shaping, so
  there are no ligatures, complex scripts or RTL. IME preedit is not displayed
  (committed text works).
* **No rotation.** Nodes are axis-aligned boxes; rotated imports are baked into paths.
* **Undo granularity.** Document renames from the Design panel are not undoable, and the
  selection is not part of history.
* **Performance.** Nodes are tessellated once per zoom octave and cached; unchanged frames
  reuse the previous item list and GPU buffers, so panning uploads nothing. With 10k visible
  nodes a cached frame takes ~3 ms (release, `tests/perf.rs`); the first frame at a new zoom
  octave takes ~140 ms on a CPU. Not tuned for 100k+.
* **PDF**: text is outlined (not selectable); gradient stop transparency uses the first
  stop's alpha; tiled image fills are drawn as repeated images.
* **Import**: Excalidraw rotation is baked into paths (text rotation is dropped), bound text
  inside shapes stays a separate text layer (except sticky notes), and fonts map to Inter.
  SVG patterns, filters, masks and clip paths are not imported.
* **MCP**: one project is open at a time, so `fileId` must name the open project (call
  `open_file` to switch; the user's window switches too). No AI image generation
  (Paper has it). Moving or duplicating layers between pages isn't
  supported. Remote `http(s)` images aren't fetched; pass a local path or a `data:` URI.
  CSS margin, grid, shadows and transforms are reported back as ignored styles.
* **Design tokens**: the inspector's token picker covers fill color, corner radius, gap,
  padding, font size, text color and font weight; agents can link any property through
  `var()`. The picker offers a fill token only on a layer with one fill, and links padding on
  all four sides at once. Token edits aren't part of undo history.
  Changing a token adds one undo step per page it touches, which undoes the layers but not the
  token.
* **Comments**: there is no live sync. People see each other's comments when they share the
  project folder (a synced folder or git), and two people commenting at the same moment can
  overwrite each other's save. Comments aren't part of undo history. Mentions are
  highlighted by name, so after someone renames themselves their older mentions show as plain
  text, though they still point at that person. Emoji use egui's black-and-white emoji font.
* **Linux file dialogs** need an XDG desktop portal. Without one, Save/Open dialogs return
  nothing. The headless CLI is unaffected.

## Project layout

```
src/geom.rs        vectors, rects, camera
src/vector.rs      bezier paths: flatten, hit test, SVG data, shapes, dashes
src/model/         Node / NodeKind / paints / Document arena
src/history.rs     transactions, undo/redo
src/layout.rs      auto layout, constraints, group bounds
src/ink.rs         stroke smoothing, pressure, outline
src/text.rs        rich text layout and glyph outlines
src/assets.rs      image registry (content-hashed)
src/project/       project store, manifest/page formats, migrations
src/session.rs     open project, autosave, thumbnails
src/editor/        tools, structure (groups/components), vector ops, pages, text editing
src/render/        draw ops → cached meshes → wgpu; headless capture
src/io/            PNG, SVG, PDF, export scopes, Excalidraw + SVG import, clipboard,
                   atomic writes
src/connector.rs   arrow bindings, elbow router, arrowheads
src/library.rs     shared shape library
src/ui/            home screen, pages, layers, inspector
src/app.rs         winit application
src/mcp/           MCP server (rmcp): tools, HTML/CSS mapping, HTTP service
src/bin/sharpener-mcp.rs  stdio bridge to the running app
analysis/          reverse-engineering findings and design (raw dumps are gitignored)
docs/screenshots/  headless renders produced by `cargo test`
site/              the download page (SvelteKit on Vercel); see site/README.md
AGENTS.md          workflow for coding agents; its skills live in .agents/skills/
```

## License

MIT OR Apache-2.0 for the code in this repository. Inter (Regular, Medium, SemiBold) is
© The Inter Project Authors under the SIL Open Font License 1.1; see `assets/fonts/OFL.txt`.
The agent skills in `.agents/skills/` keep their own licenses; see `THIRD_PARTY.md`.

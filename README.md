<img src="site/scripts/brand/icon.svg" width="96" height="96" alt="Sharpener icon">

# Sharpener

A free design and whiteboard app for Mac, Windows and Linux. User flows, sticky notes and
editable screens sit on one infinite canvas, and every project saves as a plain folder on your
computer. It's written in Rust on `wgpu`, `winit` and `egui`, and AI agents can design on the
canvas through its built-in MCP server.

**Download:** [getsharpener.com](https://getsharpener.com) ·
**Current version:** 1.1.0 ([what changed](CHANGELOG.md))

![Sharpener main window](docs/screenshots/app_demo.png)

## What it does

- **Design.** Frames, groups, components with overrides, auto layout and constraints, vector
  paths and booleans, gradients and image fills, rich text, smart guides and design tokens.
- **Whiteboard.** Hand-drawn shapes, arrows that stay bound to shapes, elbow connectors, sticky
  notes, a laser pointer, pressure-sensitive ink and a shape library.
- **Prototypes.** Link frames and click through a flow. See [docs/prototypes.md](docs/prototypes.md).
- **Comments.** Pin threads to layers, reply, react, attach files and @mention people or agents.
- **Agents.** Claude Code, Codex and other MCP clients read and edit the open canvas. Every
  call is one undo step and shows up in the window straight away.
- **Files.** Export PNG, SVG and PDF. Import Excalidraw scenes and libraries, and SVG. Record a
  layer to MP4 on macOS.

Open several projects as tabs in one window, or in separate windows. Each project keeps its own
undo history and autosave.

![Design features](docs/screenshots/milestone3_figma_core.png)

## Download

The [download page](https://getsharpener.com/downloads) picks the right build for your
system. Every build is also on the
[releases page](https://github.com/ciobiano/sharpener/releases/latest).

| System | File |
|---|---|
| macOS 11 or later, Apple Silicon and Intel | `Sharpener.dmg` |
| Windows, x64 | `Sharpener-<version>-windows-x64.zip` |
| Windows on Arm | `Sharpener-<version>-windows-arm64.zip` |
| Linux, x86_64 | `Sharpener-<version>-linux-x86_64.tar.gz` |
| Linux, ARM64 | `Sharpener-<version>-linux-arm64.tar.gz` |

None of the builds are notarized or signed by a publisher yet, so each system stops them the
first time:

- **macOS:** on macOS 15 or later, open System Settings › Privacy & Security and click Open
  Anyway next to the note about Sharpener. On earlier versions, Control-click Sharpener in
  Applications and choose Open.
- **Windows:** unzip the folder and open `sharpener.exe`. If Windows says it protected your PC,
  click More info, then Run anyway.
- **Linux:** unpack the folder somewhere it can stay and run `./sharpener`.
  `scripts/install-linux-desktop.sh`, inside the folder, adds Sharpener to the app launcher. The
  Linux builds need glibc 2.35 or later (Ubuntu 22.04, Debian 12, Fedora 36 and newer).

The Mac app checks for updates once a day through [Sparkle](https://sparkle-project.org), and
Sharpener › Check for Updates… checks at once. On Windows and Linux, download new versions from
the releases page.

## Where your work goes

Sharpener opens on the Dashboard: recent projects, drafts, folders and Trash. Each project is a
folder in `~/Documents/Sharpener/<name>/` with `project.json` (design tokens and comments
included), one JSON file per page in `pages/`, and comment attachments in `attachments/`. Work
saves about a second after each change, with crash-safe atomic writes. Older files migrate when
they open. Set `SHARPENER_HOME` to keep projects somewhere else.

Sharpener used to be called Sketch, and before that paper-rs. On first launch it moves
`~/Documents/sketch-rs` (or `~/Documents/paper-rs`) to `~/Documents/Sharpener`, and its settings
folder from `sketch-rs` to `Sharpener` (`sharpener` on Linux). The old `SKETCH_RS_*` and
`PAPER_RS_*` environment variables still work when the matching `SHARPENER_*` one isn't set.
Documents keep the `.sketch-rs` extension, and `.paper-rs` files still open.

## AI agents

Sharpener serves the [Model Context Protocol](https://modelcontextprotocol.io) while it runs.
Tool names and arguments follow Paper's MCP server where Sharpener has an equivalent, so prompts
written for Paper work here too.

- **HTTP**, built into the app: `http://127.0.0.1:29980/mcp`. Loopback only. Requests with an
  `Origin` header or a foreign `Host` are rejected. `SHARPENER_MCP_PORT=NNNN` changes the port
  and `SHARPENER_MCP=0` turns the server off.
- **stdio**: `sharpener-mcp` relays to the running app. It's built next to `sharpener`, and the
  Mac app has it at `/Applications/Sharpener.app/Contents/MacOS/sharpener-mcp`
  (`sharpener-mcp.exe` on Windows). It lists the tools even when the app is closed.

Claude Code:

```sh
claude mcp add --transport http --scope user sharpener http://127.0.0.1:29980/mcp
# or through the bridge
claude mcp add --scope user sharpener -- /Applications/Sharpener.app/Contents/MacOS/sharpener-mcp
```

Codex:

```sh
codex mcp add sharpener --url http://127.0.0.1:29980/mcp
# or through the bridge
codex mcp add sharpener -- /Applications/Sharpener.app/Contents/MacOS/sharpener-mcp
```

Then ask something like *"In Sharpener, create a 390×844 mobile artboard and design a sign-in
screen"*. A setup registered as `sketch` before the rename keeps working, and the Mac app still
answers to `Contents/MacOS/sketch-rs-mcp`.

[docs/agents.md](docs/agents.md) lists every tool and explains design tokens, comments, and how
comments that mention an agent reach a running Claude Code or Codex session.

## Build and run

You need Rust 1.95 or newer (`rust-version` in `Cargo.toml`). Install it with
[rustup](https://rustup.rs).

```sh
git clone https://github.com/ciobiano/sharpener.git
cd sharpener
cargo build --release
./target/release/sharpener                               # Dashboard
./target/release/sharpener --demo                        # sample board, not saved
./target/release/sharpener ~/Documents/Sharpener/Plan    # open a project folder
./target/release/sharpener board.sketch-rs               # open a Sketch 0.1 document
```

### macOS

```sh
xcode-select --install          # command line tools (linker)
cargo build --release && ./target/release/sharpener --demo
```

It renders with Metal. Shortcuts use ⌘, and trackpad pinch zooms. Building and publishing a
release is in [docs/releasing.md](docs/releasing.md).

### Linux

```sh
# Debian/Ubuntu runtime libraries (usually already there on a desktop)
sudo apt install libxkbcommon-x11-0 libxcb-xkb1 libvulkan1 mesa-vulkan-drivers
cargo build --release && ./target/release/sharpener --demo
```

It runs on X11 and Wayland through Vulkan, with GL as a fallback. Shortcuts use Ctrl, and file
dialogs need an XDG desktop portal. To get a launcher entry and the icon in the taskbar:

```sh
scripts/install-linux-desktop.sh target/release/sharpener
```

The Linux icons are rendered from `site/scripts/brand/icon.svg`. Rerun
`cargo run --example gen-linux-icons` after changing it.

### Windows

Install Rust with [rustup](https://rustup.rs) and the
[Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) with the
"Desktop development with C++" workload. On Windows on Arm, use the ARM64 rustup (`rustc -vV`
shows `host: aarch64-pc-windows-msvc`) and also select the MSVC ARM64 build tools. An x64
toolchain works too, but its binary runs under emulation.

```powershell
cargo build --release
.\target\release\sharpener.exe --demo
```

It renders with Vulkan or DirectX 12. Shortcuts use Ctrl. Projects go in your Documents folder
(OneDrive's, if Documents is redirected there).

### Headless

No display is needed. wgpu renders offscreen, through Mesa lavapipe when there's no GPU:

```sh
sharpener --screenshot ui.png --demo --size 1440x900 --scale 2      # full UI
sharpener --screenshot home.png --home                              # Dashboard
sharpener --export-png out.png PROJECT_DIR --page 0 --scale 2 [--transparent]
sharpener --export-svg out.svg PROJECT_DIR
sharpener --export-pdf out.pdf PROJECT_DIR --frames                 # one PDF page per frame
sharpener --export out_dir PROJECT_DIR --format png --scope frames  # a folder of PNGs
sharpener --import board.excalidraw                                 # new project, prints its folder
```

## Using it

The tools sit in the floating bar at the bottom of the canvas. Select a layer and edit it in
**Style** on the right. Pages and the layer tree are on the left.
[docs/workspace.md](docs/workspace.md) is a short tour, and
[docs/reference.md](docs/reference.md) covers how the canvas behaves, video export, a feature
comparison with Paper, Figma and Excalidraw, and the known gaps.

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

## Tests

```sh
cargo test                                        # unit, scenario, headless GPU and CLI tests
SHARPENER_REQUIRE_GPU=1 cargo test                # fail instead of skip when there's no GPU adapter
cargo test --release --test perf -- --nocapture   # frame timings with 10k elements
```

The GPU tests render through wgpu into `docs/screenshots/` (gitignored except the three doc
images: `app_demo.png`, `milestone3_figma_core.png` and `milestone4_whiteboard.png`). On a Mac
those three often differ from the committed bytes, so restore them with
`git checkout -- docs/screenshots` unless you meant to update them. Before a pull request, also
run `cargo fmt --check` and `cargo clippy --all-targets -- -D warnings`.
[docs/testing.md](docs/testing.md) says what each suite covers.

## Project layout

```
src/app.rs         winit application, windows and tabs
src/main.rs        command line
src/model/         nodes, paints, document arena
src/editor/        tools, groups and components, vector ops, pages, text editing, shortcuts
src/render/        draw ops, cached meshes, wgpu, headless capture
src/ui/            Dashboard, workspace, inspector, pages, comments, prototypes, video
src/project/       project store, file formats, migrations
src/session.rs     open project, autosave, thumbnails
src/io/            PNG, SVG and PDF export, Excalidraw and SVG import, clipboard, atomic writes
src/mcp/           MCP server: tools, HTML/CSS mapping, HTTP service
src/bin/sharpener-mcp.rs  stdio bridge to the running app
src/comments.rs    comment threads
src/tokens.rs      design tokens
src/layout.rs      auto layout, constraints, group bounds
src/connector.rs   arrow binding, elbow router, arrowheads
analysis/          behavior notes from studying Paper, Figma and Excalidraw
docs/              guides, reference, release notes and test screenshots
packaging/         macOS, Windows and Linux packaging
site/              the download site (SvelteKit on Vercel), see site/README.md
AGENTS.md          workflow for coding agents
```

## Origin

Sharpener is a fork of [michaelshimeles/sketch](https://github.com/michaelshimeles/sketch) by
Michael Shimeles, maintained by [Raphael Obiano](https://github.com/ciobiano). Sketch rebuilt
how the [Paper](https://paper.design) desktop app behaves by studying it with
[REA](https://github.com/morluto/rea) and Claude Code. The canvas engine underneath is
Michael's work.

It's a clean-room reimplementation. `analysis/PAPER_ARCHITECTURE.md` records how Paper Desktop
0.5.15 behaves, from a licensed install, and Sharpener reimplements that behavior only. No Paper
code, shaders, icons, fonts or assets are in this repository. Neither project is affiliated
with or endorsed by Paper. Figma was studied from its public docs and Excalidraw from its MIT
source. Ported algorithms are credited in [THIRD_PARTY.md](THIRD_PARTY.md).

## License

MIT or Apache-2.0, at your option, for the code in this repository. The UI and canvas text use
[Inter](https://rsms.me/inter/) 4.1 (Regular, Medium, SemiBold), © The Inter Project Authors
under the SIL Open Font License 1.1, bundled in `assets/fonts/` (see `assets/fonts/OFL.txt`).
The agent skills in `.agents/skills/` keep their own licenses, see `THIRD_PARTY.md`.

# Reference

How the canvas works, video export, how Sharpener compares with Paper, Figma and Excalidraw,
and what it doesn't do yet. Shortcuts are in the [README](../README.md#keyboard-shortcuts).

## Using it

![Whiteboard features](screenshots/milestone4_whiteboard.png)

The tools sit in the floating bar at the bottom of the canvas. Select a layer to edit it in
**Style** on the right. The left sidebar shows the pages and the layer tree: click to select,
Shift-click to add, double-click to rename, drag to reorder or move a layer into a frame, and
use the hide and lock buttons on each row.

* Draw a frame around existing shapes and it adopts them. Shapes drawn inside a frame become
  its children, and dragging a layer into or out of a frame re-parents it.
* Top-level frames that contain content act as canvas regions. Drag from their body to
  marquee-select inside them, and drag the frame by its name label.
* The pencil keeps a constant on-screen width at any zoom. With nothing selected, set width,
  smoothing and color in Style.
* Hold ⌘/Ctrl while dragging to suspend snapping.

## Video export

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
  layout on frames, not HTML and CSS.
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
* **Text** uses Inter by default, or any font installed on the system, chosen with the
  searchable font family and weight pickers in the Style panel or through CSS `font-family`
  over MCP. There is no shaping, so there are no ligatures, complex scripts or RTL. IME preedit
  is not displayed (committed text works).
* **Undo granularity.** Selection is not part of history. Page renames undo and redo, while page
  deletion, design token edits and comments sit outside undo history.
* **Performance.** Nodes are tessellated once per zoom octave and cached; unchanged frames
  reuse the previous item list and GPU buffers, so panning uploads nothing. With 10k visible
  nodes a cached frame takes ~3 ms (release, `tests/perf.rs`); the first frame at a new zoom
  octave takes ~140 ms on a CPU. Not tuned for 100k+.
* **PDF**: text is outlined (not selectable); gradient stop transparency uses the first
  stop's alpha; tiled image fills are drawn as repeated images.
* **Import**: Excalidraw shapes, text, images, sticky notes and frames keep their editable
  rotation (lines and arrows rotate their endpoints so connector bindings stay exact), bound
  text inside shapes stays a separate text layer (except sticky notes), and fonts map to Inter.
  SVG patterns, filters, masks and clip paths are not imported.
* **MCP**: agents can act on background project tabs by `fileId` (call `open_file` to switch the
  visible window). No AI image generation (Paper has it). Moving or duplicating layers between
  pages isn't supported. Remote `http(s)` images aren't fetched; pass a local path or a `data:`
  URI. `transform: rotate(...)` maps to layer rotation; other transforms, CSS margin, grid and
  shadows are reported back as ignored styles.
* **Design tokens**: the inspector's token picker covers fill color, corner radius, gap,
  padding, font size, text color and font weight; agents can link any property through
  `var()`. The picker offers a fill token only on a layer with one fill, and links padding on
  all four sides at once. Token edits aren't part of undo history. Changing a token adds one
  undo step per page it touches, which undoes the layers but not the token.
* **Comments**: there is no live sync. People see each other's comments when they share the
  project folder (a synced folder or git), and two people commenting at the same moment can
  overwrite each other's save. Comments aren't part of undo history. Mentions are
  highlighted by name, so after someone renames themselves their older mentions show as plain
  text, though they still point at that person. Emoji use egui's black-and-white emoji font.
* **Linux file dialogs** need an XDG desktop portal. Without one, Save/Open dialogs return
  nothing. The headless CLI is unaffected.

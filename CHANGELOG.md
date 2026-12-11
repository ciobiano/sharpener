# Changelog

What changed in each release of Sharpener, newest first. Versions before 1.0.0 shipped under the
name Sketch. The full notes for each release are on its
[release page](https://github.com/ciobiano/sharpener/releases).

## [Unreleased]

## [1.1.0] - 2026-12-11

### Added

- Open several projects as tabs in one window. Each project keeps its own undo history and
  autosave, and File › New Window still opens a separate window. Agents can work on a project
  whose tab is in the background.
- Comments sent to an agent carry what they say: the author, the text, the layer and page, up to
  three earlier replies and the names of any attachments. Claude Code gets a batch in one message
  and can start on the design without looking up each thread.
- Agents can reply to a comment thread and resolve it in one call.
- The MCP bridge finds every open Sharpener by itself, including development builds on other
  ports, so it needs no port setup.

### Changed

- The programs are now `sharpener` and `sharpener-mcp`. The Mac app keeps a `sketch-rs-mcp`
  link, so agents set up for 1.0.0 keep working.
- Projects live in `~/Documents/Sharpener`. On first launch the app moves `~/Documents/sketch-rs`
  there, and moves its settings folder from `sketch-rs` to `Sharpener`.
- Environment variables start with `SHARPENER_`. The `SKETCH_RS_` and `PAPER_RS_` names still
  work.
- The MCP server reports its name as `sharpener`.
- Assets is now called Flow Library. The light theme has softer tab outlines and dividers, and a
  solid sidebar so labels stay readable.
- Comments held until you press Send go out only when the agent they're for is listening. The
  rest stay held, and the Send bar says when no agent is connected.

### Fixed

- Held comments could be lost or reach the wrong agent. Now only reading a thread counts as
  picking them up, and only for the agent that reads it; replying, reacting and resolving don't.
- Resolving a thread drops its held comments, so Send no longer delivers comments from a closed
  thread.
- Command listeners such as T3 and Codex get every comment in a batch, not only the first.
- A plain reply no longer tells Claude Code it was mentioned.

## [1.0.0] - 2026-12-10

The first release under the name Sharpener. Installed copies of Sketch 0.1 offer it as an update.
The Mac app isn't notarized; the [release notes](docs/releases/v1.0.0.md) say how to open it the
first time.

### Added

- Downloads for Windows (x64 and ARM64) and Linux (x86_64 and ARM64), added to the release after
  it came out. They're built from a later commit that also gives the app its icon on Windows and
  Linux. Neither updates itself, and video export stays Mac-only.
- A dark theme, which Sharpener remembers.
- Home sorts projects into drafts, folders and resources, and renames a project in place.
- Layer and backdrop filters; box, drop and inner shadows, with chained drop shadows; outlines;
  borders with a width and color per side; text strokes. PDF export includes shadows.
- Layout guides on frames. They turn with the frame, and layers snap to them.
- Prototypes: play a prototype from its frames and move between them.
- Text in any font family and weight installed on the computer.
- Video export settings for frame rate and length.
- Agents can set box shadows, outlines and per-side borders, and SVG export includes them.

### Changed

- The app is called Sharpener and has a new icon, the Cut mark.
- A redesigned desktop workspace, with headers on the sidebars and one button to show or hide
  them.
- The Style panel has full auto layout controls, shows Mixed for fields that differ across the
  selection, offers Auto line height, and reorders fills and shadows by dragging.
- Long video recordings use less memory, Stop no longer holds up the app, and canceling the save
  keeps the recording.
- CSS that Sharpener can't map is kept on the layer instead of being dropped.
- Updates come from `ciobiano/sharpener`. The old `ciobiano/sketch` address redirects there.

### Fixed

- The default pencil ink is light on a dark canvas, so it no longer disappears.
- Layers that agents anchor to the right or bottom of a frame land in the right place.
- On Linux, quitting no longer crashes on Wayland.
- On Windows, the app no longer picks the GL renderer.

## [0.1.3] - 2026-11-20

### Added

- Comments. Press C and click a layer or an empty spot to pin a thread to the design. Pins stay on
  the canvas, with a preview on hover.
- People and agents work through the same threads. Mentions go to Claude Code or to a named agent
  session.
- Comments for agents can wait until you press Send, or go out right away.

## [0.1.2] - 2026-11-20

A practice release to test updating from this repository. No app changes.

## [0.1.1] - 2026-11-20

The first release from this repository, which installed copies update from. The app is signed ad
hoc and not notarized.

### Added

- Design tokens: define colors, spacing and type as tokens in the Tokens panel, and link layer
  properties to them from the inspector.
- Agents can use tokens in styles with `var()`.

## [0.1.0] - 2026-10-21

The first release of Sketch, from
[michaelshimeles/sketch](https://github.com/michaelshimeles/sketch).

### Added

- Projects are folders of pages, and every page is an infinite canvas with frames, components,
  auto layout, vector paths, rich text and pressure-sensitive ink.
- A whiteboard mode with hand-drawn shapes, arrows that stay attached to shapes, sticky notes and
  a laser pointer.
- Everything autosaves. Export to PNG, SVG or PDF, and import Excalidraw and SVG files.
- An MCP server starts with the app, so agents like Claude Code can read and edit the canvas.

[Unreleased]: https://github.com/ciobiano/sharpener/compare/v1.1.0...HEAD
[1.1.0]: https://github.com/ciobiano/sharpener/releases/tag/v1.1.0
[1.0.0]: https://github.com/ciobiano/sharpener/releases/tag/v1.0.0
[0.1.3]: https://github.com/ciobiano/sharpener/releases/tag/v0.1.3
[0.1.2]: https://github.com/ciobiano/sharpener/releases/tag/v0.1.2
[0.1.1]: https://github.com/ciobiano/sharpener/releases/tag/v0.1.1
[0.1.0]: https://github.com/michaelshimeles/sketch/releases/tag/v0.1.0

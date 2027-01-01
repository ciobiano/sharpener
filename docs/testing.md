# Tests

The commands are in the [README](../README.md#tests).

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
* **Headless GPU tests** render through wgpu, assert pixels and write images to
  `docs/screenshots/`. One rasterizes the SVG export with resvg and compares it with the GPU
  render; one renders the PDF export with pdftoppm when installed.

Only the three images embedded in `README.md` and `docs/reference.md` stay tracked in git:
`app_demo.png`, `milestone3_figma_core.png` and `milestone4_whiteboard.png`. The other test
renders stay gitignored locally and upload as the `screenshots` artifact in CI.

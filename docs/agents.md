# AI agents (MCP)

Setup for Claude Code and Codex is in the [README](../README.md#ai-agents). This page covers
the tools, design tokens, comments and how comments reach a running agent.

## Tools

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

## Deliver mentions to a running agent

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

## Use Claude Code's native channel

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


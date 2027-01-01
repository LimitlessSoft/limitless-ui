# limitless-ui-mcp

An [MCP](https://modelcontextprotocol.io) server that helps AI tools (Claude Code, Cursor, and others) build with
[limitless-ui](https://github.com/LimitlessSoft/limitless-ui). They look up the real API instead of guessing it, and see the interfaces they
make. It runs on your machine and needs no network.

```sh
cargo install limitless-ui-mcp
claude mcp add limitless-ui -- limitless-ui-mcp    # Claude Code
```

Other tools take the same command in their settings:

```json
{ "mcpServers": { "limitless-ui": { "command": "limitless-ui-mcp" } } }
```

| Tool | Answers with |
|---|---|
| `guide` | How to build apps, or (`topic: "lui"`) the format of `.lui` files |
| `list_widgets` | Every widget, type and function, a line each |
| `search` | Widgets, methods and examples with the given words |
| `describe` | All about one widget or type: methods, `.lui` properties, examples that use it |
| `example` | Working code from the demo |
| `check_ui` | Mistakes in a `.lui` interface, or the handlers and ids it has |
| `render_ui` | A picture of a `.lui` interface, in any size and theme |

Use the version of the server that matches the version of `limitless-ui` in your project.

## Where its knowledge comes from

`docs/guide.md` is written by hand; its examples are compiled as tests. `data/` and the repository's `llms-full.txt` are generated from the
library's source and the demo. A test fails when they are out of date; this writes them again:

```sh
UPDATE_AI_DOCS=1 cargo test -p limitless-ui-mcp --test generated
```

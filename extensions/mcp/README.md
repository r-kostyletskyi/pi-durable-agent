# MCP servers

Connects to the servers in Pi's own `mcp.json` with `@earendil-works/pi-mcp` and gives Pi each of
their tools, with or without code mode.

## Usage

- The Extensions dialog lists the servers (`details.tsx`), each with a switch.
- Each tool of a connected server is a tool of its own, `mcp__<server>__<tool>` (pi-mcp's names), in
  the namespace `mcp__<server>`, described by the server's `description` or the instructions it sent.
  The tools are **deferred**: the model is not offered them up front, so dozens of them cost the prompt
  nothing until one is used.
- **With code mode** a script finds them with `api()` and calls them as `tools.mcp__<server>__<tool>()`;
  the `codemode` section lists the namespaces. A server still connecting is a pending namespace, so
  a script's call to it waits for its tools (a minute at most).
- **Without code mode** the `mcp` section lists the servers and `tool_search` (Pi Durable's) loads
  the tools the model asks for into the conversation; it then calls them directly, with their own
  schemas. `tool_search` is offered with code mode too: one tool, and it does no harm there.
- A tool whose input schema has a property name model APIs refuse (`$filter`) is for scripts only.
- The list shows a stdio server's `command` only, never its arguments, environment or headers.

## Configuration

- `<agent dir>/mcp.json` (so profiles work). A server is `command` + `args` + `env` + `cwd` (stdio)
  or `url` + `headers` (Streamable HTTP). An `env` or `headers` value starting with `!` is a shell
  command whose output is the value, as in Pi's other files.
- Each entry is checked by pi-mcp's `validateMcpServerConfig`, the shape Pi's own `mcp.json` uses: a
  server name of letters, digits, `_` and `-`, and well-typed fields. A refused entry shows its reason
  as the server's error and starts nothing. `timeout` (seconds) bounds each request, and `protocol:
  "2026-07-28"` speaks only MCP's stateless revision; by default a server that rejects `initialize`
  is tried with it.
- Servers are on unless `enabled: false` is set; a saved switch overrides that default. The switch is
  stored in `enabled.json` under `mcp/` in the data directory. `mcp.json` is never written, because
  Pi's CLI reads it too.
- An HTTP server whose `headers` have no `Authorization` (any case) signs in with OAuth, as in Pi's
  CLI; see Sign-in below.

## Behavior

- Servers that are on connect in the background when the extension installs; a failure shows as the
  server's status. Turning the extension off, reloading it or stopping the server closes them.
- Each connect, failure, close or switch reinstalls the extension (`host.reinstall`) with the tools of
  the servers connected now. A server switched off takes its tools away; a conversation that loaded
  one with `tool_search` keeps the name, which then has no effect. A call to a server that went away
  answers that it is not connected.
- A tool result's text over 20 KB (`MCP_OUTPUT_MAX_BYTES`) reaches the model cut in the middle, with
  the path of a file holding the whole text; binary resources other than images are saved the same
  way. The files go to `pi-mcp-output/` in the system's temporary folder.
- The details view re-reads `mcp.json`, but existing connections do not adopt edits. Turn a server
  off and on, or reload the extension, to connect with the updated configuration.

## Sign-in

- Until the user signs in, an OAuth server shows `auth` ("sign-in needed") with a **Sign in** button
  in the status popover and the Extensions dialog; the button gives an **Open sign-in page** link.
  The callback is a loopback server on `127.0.0.1`, so the browser must run on the same machine as
  the app. The flow is PKCE with dynamic client registration; a callback not completed in 5 minutes
  is dropped. A second click replaces the first sign-in, and switching the server off or reloading
  the extension ends it.
- Tokens, the registered client and discovery state are kept in `<data dir>/mcp/oauth.json` (mode
  0600), keyed by server name and URL. This is separate from Pi CLI's `mcp-auth.json`, which is never
  read or written, so signing in here does not sign in Pi's CLI. Access tokens are refreshed on their
  own (30 s before expiry, or after a 401); a server without a refresh token goes back to `auth`.
  Tokens, secrets and codes never appear in the list, in action results or in the log.

## Limits

Not supported: OAuth client ID metadata documents (CIMD), a custom client id, secret, scope or
callback setting, sign-out, a refresh lock across processes (two processes using one data dir may
rotate a refresh token twice), a project's own `.pi/mcp.json`, automatic reconfiguration of live
connections, `exposure`, a server's `tools/list_changed`, structured output for scripts (they get
the text a model would), resources and prompts.

## Native client

`native/` draws the MCP chip in the status bar, read again every five seconds, its popover with a switch
per server, and the Extensions dialog's page with the same servers and switches, as `web.tsx` and
`details.tsx` do.

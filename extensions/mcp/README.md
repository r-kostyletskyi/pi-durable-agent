# MCP servers

Connects to the servers in Pi's own `mcp.json` with `@earendil-works/pi-mcp` and gives Pi one tool,
`mcp`, to use them.

## Usage

- The Extensions dialog lists the servers (`details.tsx`), each with a switch.
- The `mcp` tool: no arguments lists connected servers; `server` shows its tools with their input
  schemas; `server` + `tool` + `arguments` calls one. A server's tools are not registered one by one,
  because there can be dozens and an extension's tool set is fixed when it is installed.
- The list shows a stdio server's `command` only, never its arguments, environment or headers.

## Configuration

- `<agent dir>/mcp.json` (so profiles work). A server is `command` + `args` + `env` (stdio) or
  `url` + `headers` (Streamable HTTP). An `env` or `headers` value starting with `!` is a shell
  command whose output is the value, as in Pi's other files.
- Servers are on unless `enabled: false` is set; a saved switch overrides that default. The switch is
  stored in `enabled.json` under `mcp/` in the data directory. `mcp.json` is never written, because
  Pi's CLI reads it too.
- An HTTP server whose `headers` have no `Authorization` (any case) signs in with OAuth, as in Pi's
  CLI; see Sign-in below.

## Behavior

- Servers that are on connect in the background when the extension installs; a failure shows as the
  server's status. Turning the extension off, reloading it or stopping the server closes them.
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
connections, `exposure`, resources and prompts.

# MCP servers

`extensions/mcp` reads the servers from Pi's own `mcp.json` (`<agent dir>/mcp.json`, so profiles
work) and connects to them with `@earendil-works/pi-mcp`. The Extensions dialog lists them (`details.tsx`), each with a switch.

- A server is `command` + `args` + `env` (stdio) or `url` + `headers` (Streamable HTTP). An `env` or
  `headers` value starting with `!` is a shell command whose output is the value, as in Pi's other
  files. Servers are on unless `enabled: false` is set; a saved switch overrides that default.
- The switch is stored in `enabled.json` under the data directory's `mcp/`. `mcp.json` is never
  written: Pi's CLI reads it too.
- Servers that are on connect when the extension installs, in the background; a failure shows as
  the server's status. Turning an extension off, reloading it or stopping the server closes them.
- Pi gets one tool, `mcp`: no arguments lists connected servers, `server` shows its tools with their input
  schemas, `server` + `tool` + `arguments` calls one. A server's tools are not registered one by one:
  there can be dozens, and the tool set of an extension is fixed when it is installed.
- The list shows a stdio server's `command` only, never its arguments, environment or headers.
- The details state re-reads `mcp.json`, but existing connections do not automatically adopt edits.
  Turn a server off and on, or reload the extension, to connect with its updated configuration.
- OAuth: an HTTP server whose `headers` have no `Authorization` (any case) signs in with OAuth, as in
  Pi's CLI. Until the user signs in it shows `auth` ("sign-in needed") with a **Sign in** button in the
  status popover and the Extensions dialog; the button gives an **Open sign-in page** link. The callback
  is a loopback server on `127.0.0.1`, so the browser must run on the same machine as the app. The flow
  is PKCE with dynamic client registration; a callback not completed in 5 minutes is dropped. A second
  click replaces the first sign-in, and switching the server off or reloading the extension ends it.
- Tokens, the registered client and discovery state are kept in `<data dir>/mcp/oauth.json` (mode
  0600), keyed by server name and URL. This is separate from Pi CLI's `mcp-auth.json`, which is never
  read or written, so signing in here does not sign in Pi's CLI. Access tokens are refreshed on their
  own (30 s before expiry, or after a 401); a server without a refresh token goes back to `auth`.
  Tokens, secrets and codes never appear in the list, in action results or in the log.
- Not built: OAuth client ID metadata documents (CIMD), a custom client id, secret, scope or callback
  setting, sign-out, a refresh lock across processes (two processes using one data dir may rotate a
  refresh token twice), a project's own `.pi/mcp.json`, automatic connection reconfiguration,
  `exposure`, resources and prompts.

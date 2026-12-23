# Stack

What the app is built with, why, and what each choice costs. Versions are what `package.json` pins.

## Shape

- **One Node process** serves the browser and runs the agent. No second service, no queue.
- **One SQLite file** holds conversations, entries, and runs. `pi-durable` writes it
  (`@earendil-works/pi-durable/storage/sqlite/node`).
- **One browser bundle** built by Vite. The server is never bundled.
- **SSE plus plain `POST`s** carry state: `pi-durable` already hands out the committed view, and the
  browser never streams upward, so there is no WebSocket.

## Chosen

| Layer      | Choice                                                     | Why                                                                          | Cost                                                                            |
| ---------- | ---------------------------------------------------------- | ---------------------------------------------------------------------------- | ------------------------------------------------------------------------------- |
| Runtime    | Node 26                                                    | Runs `.ts` directly by type stripping: no build, no watcher for the server   | Imports need the `.ts` extension; erasable syntax only                          |
| Language   | TypeScript 7, `strict`, `noEmit`                           | Vite and Node strip types; `tsc` only checks                                 | Nothing is emitted, so no declaration files                                     |
| UI         | React 19                                                   | Known; the ecosystem `shadcn` copies expect                                  | A virtual DOM we do not need for a mostly-append-only transcript                |
| Build      | Vite 8, root `web/`, output `dist/`                        | Fast HMR on the client, nothing on the server                                | Two module systems to keep apart                                                |
| Styles     | Tailwind 4 through `@tailwindcss/vite`                     | No `tailwind.config.js`; design tokens live in CSS `@theme`                  | Class strings are long; needs `sortTailwindcss`                                 |
| Components | `shadcn/ui`, copied in on demand                           | The code lands in the repo, so it can be edited freely                       | Radix comes as the single `radix-ui` package                                    |
| Icons      | `lucide-react`                                             | What `shadcn` expects                                                        | One dependency for tree-shaken icons                                            |
| Toasts     | `sonner`                                                   | Animation, stacking, announcements and timeouts we would otherwise write     | Its own skin is switched off and replaced by the theme                          |
| Markdown   | `react-markdown`, `remark-gfm`, `@pierre/highlights` 0.6.0 | Answers render as Markdown; code uses fast Wasm tokenization and theme roles | All built-in lexers arrive in one lazy chunk; less language coverage than Shiki |
| Diffs      | `@pierre/diffs` 1.7.2                                      | One parser, word diff and theme for tool edits and extension diff lists      | Loaded lazily; uses the Highlights backend for syntax highlighting              |
| Zoom       | `react-zoom-pan-pinch` 4.4.0                               | Wheel, pinch and drag in the viewer, as people expect them                   | A dependency for gestures; it injects its own stylesheet                        |
| Agent      | `@earendil-works/pi-durable` 1.11.0                        | Tools, durable state, model turns, subagents, tasks, extensions              | Marked experimental upstream: the API may change between releases               |
| Routing    | Hono 4, `@hono/node-server` 2                              | Typed routes and validators, and the browser's typed client (`hc`)           | A framework in the server; the raw paths depend on its adapter                  |
| Validation | Zod 4, `@hono/zod-validator`                               | One schema is a route's checked input and `hc`'s typed input                 | Two dependencies; `jsonBody` reads the body itself                              |
| Lint       | `oxlint`                                                   | Fast, no plugin zoo                                                          | Rule coverage is smaller than ESLint's                                          |
| Format     | `oxfmt`                                                    | 4 spaces, 100 columns, sorted imports and Tailwind classes                   | Young tool; formatting may shift between versions                               |
| Packages   | pnpm 11                                                    | Matches the other repos                                                      | —                                                                               |

`@/` maps to `web/src`. The theme is Catppuccin ([theme.md](theme.md)).

## Syntax highlighting

`web/src/lib/highlight.ts` is the shared adapter for Markdown fences, file previews, write results,
codemode and bash-view's embedded Python/JavaScript. Highlights returns line tokens with UTF-16 source
offsets, so the existing renderers and shell overlays keep their contract. A CSS-variable palette maps
syntax scopes to existing theme roles; no bundled colours or inline styles reach the renderer.
The engine loads on first use. Unlabelled code does not load it; unsupported languages stay plain.
ANSI is deliberately not interpreted, because that would change the source text.

`@pierre/diffs` 1.7.2 uses its native Highlights backend for edit cards and Git diff lists. The shared
options and prefetch both select `preferredHighlighter: "highlights"`, so whichever opens first uses
the same backend. Diff syntax colours still come from the shared role theme. `vite.config.ts` aliases
every `shiki` path to `shiki-stub.ts`, so no Shiki code or grammar reaches `dist`; a Diffs upgrade that
imports a Shiki name the stub lacks fails the build, which is how the one backend stays out.
Word highlights use `@pierre/patches`, the Wasm differ Diffs ships with, and fall back to jsdiff when
Wasm cannot load. CodeView's own find panel (Cmd/Ctrl+F) is off: it paints colours outside the roles.
Highlights uses lexers rather than TextMate grammars: token boundaries and classifications differ,
and some Shiki languages (for example `brainfuck`, `befunge`) stay plain. Streaming
still uses the existing 150 ms debounce and full-block tokenization, not a second incremental pipeline.

## What we did not take

- **Access control**: no accounts, roles, invites, sharing, take-turns.
- **Infrastructure**: no spend limits, gallery or PR watches. Worktrees and push notifications exist as
  extensions (`git-worktree`, `push`), not in the core.
- **Front-end libraries**: no state library, no router library, no component framework, no data-fetching
  cache. The data arrives over SSE into one hand-written store; `web/src/lib/route.ts` keeps `?session=` and
  `?page=` in step with the history.
- **Server tooling**: no bundler, no nodemon. `scripts/serve.ts` starts the server again when the
  app asks (exit code 75), and that one parent is the whole watcher.
- **Server frameworks beyond the route table**: Hono routes and validates; the socket, the event
  streams, the static files and the shutdown stay `node:http`, hand-written. `streamSSE` and
  `hono/compress` would drop the gzip flush per event and the 1 MB stall cap, and `hono/compress` gzips a
  15-byte body and ignores `q` values.
- **An SSE library**: it would replace about fifty lines and none of the gzip, stall or snapshot logic.
- **A monorepo split** (`apps/web`, `apps/server`): it would cut every extension in half. Server, browser and
  extension stay in one repository, with an extension as a vertical folder.
- **Feature-Sliced Design**: it fights the extension model.

## Rules the stack imposes

1. Server files import with the `.ts` extension: `import { x } from "./db.ts"`.
2. Server files use erasable syntax only: no `enum`, no parameter properties, no `namespace`.
3. Client files never import from `server/`, except `import type { AppType }` from
   `server/app-type.ts`, which types the `hc` client. The rest of the contract is the event stream
   and `shared/`.
4. The browser learns state from the server's event stream. No polling loops.
5. The server binds `127.0.0.1`. With no sign-in, that binding **is** the security model.
6. One gate and one repair: `pnpm check` and `pnpm fix`. The strict flags and rules, and the
   mistake each one catches, are in [conventions.md](conventions.md).

## The Pi packages

- **They move together, pinned exactly.** `pi-durable`, `pi-ai`, `pi-coding-agent`, `chord`, `pi-codemode`
  and `pi-mcp` are one version in the root and in every extension's `package.json`. `pi-durable` pins
  `chord`, `pi-ai`, `pi-codemode`, `pi-schema` and `pi-telemetry` to its own version, and a second `chord`
  copy would give two `Context` implementations, so `withCancel` and `BACKGROUND_CONTEXT` could stop
  matching.
- **Schemas.** `pi-schema` arrives with `pi-durable`; a tool's schema is built with it
  ([conventions.md](conventions.md#extensions-and-tests)). `typebox` is in the tree only as
  `pi-coding-agent`'s dependency, which `ModelRuntime` needs.
- **Data goes forward only.** A new Pi version migrates older `pi.live`, `pi.tool` and `pi.generation`
  documents when it reads them, and the older version cannot read what the newer wrote. Back up
  `data/state.sqlite` (with `-wal` and `-shm`) before the first start on a new version.
- **Reads are frozen.** What `tx.task()`, `tx.conversation()`, `getTask()`, `runtime.entry()` and published
  entries return is shared with Durable's caches, and mutating it throws.
- **A conversation view is a window** of its newest entries, and a watch merges the commits made while its
  listener runs ([server.md](server.md#the-view-is-a-window)). So `host.onCommit` listeners can receive
  fewer calls than there were commits.
- **The core's tools get an image processor.** `createCodingTools({ images })` with pi-images
  (`createNodePiImages`, a worker thread that exits when idle): without one, `read` refuses an image
  over 2000 px instead of fitting it.
- **Harness-written error results** (`tool_unavailable`, `invalid_arguments`, `blocked`, `interrupted`,
  `restart_limit`, `aborted`) go through `afterTool`.
- **`pi.live.runFailure`** says why a run ended without an answer (`model_error`, `interrupted`,
  `restart_limit`, ...). Nothing reads it yet, so a run that failed that way ends idle with no failure shown in
  the transcript.

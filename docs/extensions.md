# Extensions

Everything the app can do beyond the core is a folder in `extensions/`. The core knows no
extension by name; the loader only knows folders.

## The contract

```text
extensions/git-branch/
  server.ts       default export (host) => Extension | undefined; may export `status` and `actions`
  server.test.ts  its tests, run by `pnpm test`; never loaded
  refs.ts         action refs and types shared with `web.tsx`
  web.tsx         status items and settings sections (the browser loads it)
  sw.js           optional: plain script the build appends to the production service worker
```

Only `server.ts` is required for the server, and only `web.tsx` for the browser. `api.ts` (typed
dependencies between extensions) does not exist yet.

```ts
import { defineExtension } from "@earendil-works/pi-durable";

import type { Host } from "../../server/sdk.ts";

export default function prompt(host: Host) {
    return defineExtension({
        name: host.name, // always the folder's name
        sections: [/* prompt sections */],
        tools: [/* tools */],
        hooks: [/* checks and changes on tool calls */],
    });
}
```

Rules the loader enforces, and why:

| Rule                                       | Why                                                                                                                   |
| ------------------------------------------ | --------------------------------------------------------------------------------------------------------------------- |
| The extension's name is the folder's       | Reloading replaces by name; a name that drifts installs twice                                                         |
| `coding-tools` is reserved                 | The core's tools are installed there; a folder would replace them                                                     |
| A tool or section name has one owner       | The harness keeps the last one silently; an extension that changes another's uses `wraps`                             |
| A folder without `server.ts` is skipped    | The server installs nothing for it, and `GET /api/extensions` does not list it. The browser still loads its `web.tsx` |
| Names starting with `_` or `.` are skipped | A place to park a folder under construction                                                                           |
| A failed folder keeps its last version     | A typo must not take a working feature away                                                                           |

## Name, description, on and off

A folder may export `meta` next to its default export. The owner sees it in the list of extensions:

```ts
export const meta = {
    title: "Cache hit",
    description: "Shows how much input came from the cache.",
};
```

- Both fields must be non-empty strings. Otherwise the folder fails with a reason that names `meta`.
- Without `meta` the title is the folder's name and the description is empty.
- The owner can turn each folder on or off. The choice is stored on the server in
  `extensions.json` in the data directory: `{ "disabled": ["folder"] }`. A missing or broken file
  means every folder is on.
- A disabled folder is not installed: its default export is not called, and it has no actions or
  status field. Turning a folder off drops the installed version and runs its disposers. Turning it
  on installs it again. Both work live, with no restart.
- To show the title of a disabled folder, the loader still imports `server.ts` to read `meta`. So the
  module's top level must have no side effects: no timers, no subscriptions, no file writes. Start
  those in the default export and register their cleanup with `host.onDispose`.
- **The modal:** the Settings panel has a footer with a puzzle icon ("Extensions"). It opens a modal
  with one row per folder: title, description, an error if there is one, and a switch. A switch
  calls `PUT /api/extensions/:name`; if the server refuses, the switch goes back and the error shows
  in the row.
- **The browser half follows the switch.** `web/src/extensions.ts` reads `GET /api/extensions` at
  start and after each toggle. It imports the `web.tsx` of a folder only when the folder is on, and
  only once. Status items and settings sections of a folder that is off go away at once, with no
  page reload. A folder the server does not list (web code only) stays on.
- `PUT /api/extensions/:name` with `{ "enabled": boolean }` changes the choice
  ([server.md](server.md)).

## Status fields

A folder may also export `status` next to its default export. It receives the conversation's active
entries on every commit and returns one field, or nothing:

```ts
import type { StatusProvider } from "../../server/sdk.ts";

export const status: StatusProvider = ({ entries, contextWindow }) => ({
    text: "13 tok/s",
    title: "…",
});
```

The field may name a `slot`: `start`, `center`, or `end` (the default) of the status bar, for what is
about the app; `composer`, the line under the composer, for what one conversation used; or `title`,
in a small line under the conversation's title. It may also have a
`label`, and a `meter` (`fill` 0 to 1, `tone` `warn` or `danger`). `contextWindow(provider, model)` gives a
model's window from the catalog. Below `sm`, `end` fields are hidden and a `center` field loses its label.
`extensions/context-meter` draws its own `composer` item in `web.tsx` instead, because it opens a popup on hover; its server half serves the breakdown as an action and reads `host.contextWindow`.

The field travels in `live.status` of the event stream, keyed by the folder's name. The core knows no
field by name: install the folder and it appears, remove the folder and the next event drops it.
`extensions/tokens-per-second` is the example. A folder that only adds a field still returns
`defineExtension({ name: host.name })`, so it is listed as installed.

## Actions

A folder may export `actions` next to its default export: a plain object of functions, or a function
`(host) => Record<string, Action>` when the actions need the host (for example `host.dataDir`) and the
module must keep no state. The function runs when the version is built: if it throws, the build fails
and the old version stays. The browser
calls one through the single route `POST /api/extensions/:extension/actions/:action`, so a new
action needs no new route in the core.

```ts
import { ActionError, type Action } from "../../server/sdk.ts";

export const actions: Record<string, Action> = {
    rename({ args, session }) {
        if (typeof args !== "string") {
            throw new ActionError("args must be a string"); // 400
        }

        return { renamed: args, cwd: session?.cwd ?? null }; // 200 { result }
    },
};
```

- The call is `{ args, session }`. `args` is unchecked JSON: the action validates it. `session` is
  `{ id, cwd }` when the request named one, else `null`.
- `ActionError` answers 400 with its message. Any other throw answers 500 with its message.
- An unknown extension, action, or session answers 404.
- The result must be JSON-serialisable. The action decides what it returns; nothing else is exposed.
- Actions follow the installed version: a failed replacement keeps the old actions, and a removed
  folder, or one that installs nothing, drops them. A bad `actions` export (not a plain object, or a
  value that is not a function) fails the build with that reason.

## The browser half

A folder may also hold `web.tsx`. Vite bundles every `extensions/*/web.tsx` (a folder name starting
with `_` or `.` is skipped) as a lazy module, and the core reads the folder name from the path. The default export is a
`WebExtension` (`web/src/sdk/types.ts`):

```tsx
import type { StatusProps, WebExtension } from "@/sdk/types.ts";

function Item({ session }: StatusProps) {
    return <span className="text-faint font-mono">{session?.cwd}</span>;
}

export default { status: [{ id: "cwd", slot: "start", component: Item }] } satisfies WebExtension;
```

- **Status items** fill the same places (`start`, `center`, `end`, `composer`, `title`), before the fields that
  `status` providers send. `session` is `{ id, cwd, busy }`, or `null` before one is open. The item
  draws its own markup (`hidden sm:flex` and so on) and uses theme roles for colour. It also gets
  `sessions`: every session, unfiltered (the sidebar leaves out those started from another
  session, the item does not). That is how an item counts something across sessions, such as the
  working agents of every parent, in the `start`, `center` or `end` slot of the status bar.
- `component` must be a plain function component; a `memo` or `forwardRef` object is rejected.
- Modules load after the first render, each on its own: the app renders while they load. A module that
  throws at top level, fails to import, or has a bad shape is skipped with a `console.error` that
  names the folder; the others still load. A second item with the same `id` in one folder is skipped
  the same way. Each item sits in an error boundary: an item that throws while rendering hides only
  itself and logs once.
- **Calling the server half:** `callAction(ref, args, sessionId)` from `@/sdk/actions.ts` posts to
  the action route. A non-OK answer throws an `Error` with the server's message. `ref` comes from
  `actionRef<Args, Result>(extension, name, parse)` in `shared/extension-api.ts`; put it in a browser-safe
  `refs.ts` in the folder. `parse(value: unknown): Result` returns the result or throws; `callAction`
  returns what it returns, and a throw becomes the error of the call. The server never uses the ref.
- **Settings sections** (`settings: [{ id, title, group?, component }]`, or `subsections` in place of `component`) are drawn in the Settings panel
  after the core Session block. Each is an accordion row, closed by default; the component mounts only
  while the row is open, so a closed section fetches nothing. Open rows are remembered per device
  (`localStorage` key `settings:open`). `group` is `"agent"` (what the agent is told and runs with:
  instructions, profiles, skills) or `"device"` (this browser: notifications); the shell orders and
  labels the groups (Agent, Device), and a section without a known `group` goes under "Other". They
  get the same `session` as status items. Each sits in an error boundary; the loading, skipping,
  duplicate-`id` and function-component rules are those of status items.
  A section may give a non-empty `subsections: [{ id, title, component }]` instead of a `component`
  (not both): when open, its row lists the subsections as indented accordion rows, each with its own
  open state (`settings:open` key `${folder}:${id}/${subId}`, kept when the section is closed), its own
  error boundary, and a component that mounts only while its row is open.
- **An extension owns its settings:** its defaults, validation, storage and the effect of a change.
  The core only draws the section. Store the value through the folder's own actions (a broken or
  missing file gives the defaults), validate `args` there, and apply the change in the browser at once
  (a small store in `web.tsx` can share it between an item and a section).
- `extensions/push` is an example of a settings section with buttons, actions and a commit
  listener ([push.md](push.md)). `extensions/git-branch` is an example of a `branch` action on
  the server and a `title` status item: the branch of the session's folder. `extensions/git-worktree`
  shows the worktree beside it, and the button that removes one.

### The service worker facet

A folder may hold `sw.js`: a plain script with no imports. The build appends it, wrapped in an
IIFE, to the production worker, so a feature can handle `push` or `notificationclick` without a
change to `web/sw.js`. It does not run in `pnpm dev` (no worker is registered there), and it is
never turned off with the folder's switch: the worker is built from the files present. Check any
data it receives, because it runs outside the page.

### Panels

`web.tsx` may also export `panels: [{ id, title, icon, component }]`. Each adds a button to the
conversation header; the open panel sits to the right of the transcript (a full-screen overlay
below `lg`). The component gets `{ session, onClose, expanded, setExpanded }`: a panel that draws its
own control may ask to fill the conversation instead of the drawer, and the shell places it there
(the same frame and box an extension's page takes) with the transcript and composer hidden and inert
under it. The body stays mounted across the toggle, so a live view inside it keeps its state; Escape,
closing the panel and changing session all return it to the drawer. The core draws no button of its
own: a panel that does not ask never expands. `extensions/browser` is the example: its
frames travel as base64 through an action that waits for the next one, as extensions have no
routes of their own. A panel may add `badge`, a component that gets `StatusProps` and returns a
number (or text) for a small count on the corner of its button, or `null` for none; the core draws
the pill and hides it when the component returns nothing. `extensions/notes` is the example.

### Pages

`web.tsx` may also export `pages: [{ id, title, icon, component, badge? }]`. Each adds a button to the
conversation header; it opens the page in place of the conversation — the transcript and composer
make way for a frame with the page's title and a close button; a sub-location adds a back arrow to
its parent. The page's body fills the rest. The sidebar, an extension's panel and the status bar
stay as they are. The transcript and composer stay mounted out of sight, so a draft, a scroll
position and a running answer survive the visit.

- **The address carries it**: `/?session=N&page=<folder>:<id>&sub=<sub>`. Opening a page adds a
  history step, so browser Back and the phone's back gesture return to the conversation. The page's
  own `navigate(sub)` adds a step the same way, so Back walks its sub-locations. Session links
  (`/?session=N`, the sidebar, Home) drop the page; a deep link opens it directly.
- **The component** gets `PageProps`: `session` (never null — a page exists inside one session),
  `sub` (its own place from the address, undefined at the root), `navigate(sub)` and `close(focus?)`
  (back to the conversation; `close("composer")` asks the shell to put the caret there).
- **The frame owns the way out.** Close always returns to the conversation. The back arrow appears
  only when the address has a sub-location, and goes to its parent — the sub without its last
  segment, or the page root. That step uses the history entry behind it only when that entry is the
  parent; from a deep link it replaces its own entry instead of leaving the app. The frame focuses
  its title on entry unless the page's body claimed the keyboard (a detail's heading, a review
  layer), and closing restores focus to the header button that opened the page, or to the composer
  after `close("composer")`.
- **The body does not scroll for you.** The frame fills the area and clips; the page's component
  owns its one scroll, so a page with two views keeps each view's position.
- **A badge** works as a panel's does: a component fed `StatusProps`, returning a count or nothing.
- `extensions/git-history` is the example: the history list and a commit's detail are two
  sub-locations of one page.

### Tool icons

`web.tsx` may export `tools: [{ id, icon }]`: `id` is the name of a tool the folder registers,
`icon` a lucide icon. The transcript marks that tool's finished steps with it; a tool without one
gets a wrench. The core's own tools (`bash`, `read`, `edit`, …) keep the core's icons.

### Tool argument views

`web.tsx` may export `toolViews: [{ id, args }]`: `id` is the name of a tool the folder
registers, `args` gets the arguments the model sent (unchecked, so read them with a type check) and
returns what the transcript shows in place of their JSON; `null` keeps the JSON. The tool's output
below is unchanged. `extensions/codemode` shows its `code` argument as highlighted JavaScript.

### Session menu items

`web.tsx` may export `sessionMenu: [{ id, label, icon, run, submenu? }]`. Each item sits at the top
of a session row's menu, above Rename, Archive and Delete, with a separator. `run(sessionId)` is the
whole behaviour: the item's label is the toast while it runs, a rejection becomes a toast with its
message, and the list is re-read afterwards, so an item that names the session shows the new name
by itself. `extensions/auto-session-name` is the example.

`submenu` takes the place of `run`: the core wraps the component in a Radix `DropdownMenuSub`, so
the extension supplies rows (`DropdownMenuItem` from `@/components/ui/dropdown-menu`) and nothing
else, and gets `session`. A row whose `onSelect` calls `preventDefault()` keeps the submenu open, so
one visit can set several things; the submenu is mounted only while it is open. `extensions/tags`
puts its tags on and off this way.

### Marks on session rows

`web.tsx` may export `sessionRow: [{ id, component }]`. The component draws inside a session row's
link, between the title and the time, in the sidebar's list and on the home page, wrapped in an error
boundary and given `session`. It is part of the row: no box, border or background of its own, and it
truncates what it says rather than pushing the title out. `extensions/tags` draws its tag chips
there, reading the store shared with its settings form, so a tag made in the Extensions dialog shows
on the rows at once.

### Filters in the session list

`web.tsx` may export `sessionFilter: [{ id, component }]`. The component is drawn in the sidebar
between the folder scope and the new-session button, inside an error boundary, and draws the whole
control itself, margins included; the extension that has nothing to filter by draws nothing. It gets
`setMatch(match)`: the predicate the list keeps, or `null` for every session. Call it from an effect
or a handler, never while rendering, and only when the answer moved — a new function re-renders the
list and every row.

The folder scope, the fuzzy search and the archive switch still apply on top, and the counts in the
folder menu stay as they were: a filter narrows the list, it does not re-count the folders.
`extensions/tags` draws one chip per tag there, and keeps every session that carries at least one
chosen tag.

### Options in the new-session picker

`web.tsx` may export `newSession: [{ id, component, blocked, place }]`. Each option is drawn in
the folder picker's footer, under the "Show hidden" row, and the component draws the whole option:
`extensions/git-worktree` draws a checkbox and a name field. Its props are `{ cwd, use, refused }`:
`cwd` is the folder picked so far, `use(values)` says what the option collected, from an effect
rather than while rendering, and `null` means "the folder as picked". Core keeps those values as
plain JSON and does nothing else with them.

`blocked(values)` answers whether Open can go ahead — while it says no, Open is disabled — and
`place(cwd, values)` runs on Open, when the option collected something: it returns the folder the
session starts in, and a throw keeps the picker open. Either answer reaches the option as `refused`,
which the option says next to its own field: no caption is drawn for it. A failure is said, not
held, so a refusal worth another try can be retried; changing the option's values clears it.
`extensions/git-worktree` makes the worktree there, so the session starts in it without the core
knowing what a worktree is (see [Git worktrees](#git-worktrees)).

## The host

`host` is what an extension knows about the process. It grows only when a feature needs more:

| Member                  | Is                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| ----------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `name`                  | The folder's name; use it as the extension's name                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| `cwd`                   | The folder the app was started in                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| `dataDir`               | Where the app keeps its state                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| `log`                   | One line to the server's output                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| `onDispose`             | Registers cleanup for the timers and subscriptions this version holds. It runs once: after a newer version is installed or the folder is removed and the tool calls, actions and HTTP requests this version had running have ended, or at once when the server stops. A disposer that throws is logged; the others still run                                                                                                                                                                                                                                                                                                                                                 |
| `onCommit`              | Registers a listener `(view: CommitView) => void \| Promise<void>` called after every commit of every conversation, with `{ session: { id, cwd, owner? }, entries, busy }`; `owner` is the id of the session that started this one (a task-owned conversation), absent for a session a person created. It is removed when this version is replaced, turned off or deleted; a throw is logged without data                                                                                                                                                                                                                                                                    |
| `sessionRequest`        | `(session) => Promise<{ model, messages, send } \| undefined>`: the conversation's model, the messages its next request would send, and one request on top through the same model runtime, on the hour-long cache. `send(messages, signal, options?)` takes `{ systemPrompt, maxTokens, cacheRetention, sessionId, reasoning }` for a request of its own — the messages you pass are what is sent, not the conversation's. For work that reuses the cache and adds nothing to the transcript; see [Keep warm](#keep-warm)                                                                                                                                                    |
| `sessionTitle`          | `(session) => Promise<string \| null>`: the name the sidebar shows — the one set by hand from `app.title`, else the conversation's first question — or null while it has neither. Titles belong to the core, so an extension that names a conversation in its own UI asks instead of guessing                                                                                                                                                                                                                                                                                                                                                                                |
| `sessionName`           | `(session) => Promise<string \| null>`: the name someone gave it, by hand or through an extension, without the first question the sidebar falls back to. This is the "is it named yet?" question; `sessionTitle` is the "what do I show?" one                                                                                                                                                                                                                                                                                                                                                                                                                                |
| `sessionOwner`          | `(session) => Promise<number \| undefined>`: the conversation that owns this one, a subagent's parent, from its immutable record; undefined for a session a person started. For an extension that treats a top-level session and a worker differently                                                                                                                                                                                                                                                                                                                                                                                                                        |
| `setSessionTitle`       | `(session, title) => Promise<void>`: names the conversation for every browser, and an empty title goes back to the first question. The list is sent to the browsers at once, because a title is a document and no commit carries it                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| `readDoc`               | `(doc, session) => Promise<value>`: the current value of a conversation document, or its initial value while that conversation has none. It is for the places a tool call's `api.snapshot` does not reach, a commit listener and an action. The extension passes its own `defineDoc` token. It only reads: it creates no document and moves no revision                                                                                                                                                                                                                                                                                                                      |
| `notifySessionChanged`  | `(session) => void`: says that something about the session changed which its own commits do not show, such as a conversation this extension started for it. Within 250 ms the server sends that session's `live` event again with a new `revision`, and a web component reads it as `session.revision` in `StatusProps`. Many calls in the window make one event                                                                                                                                                                                                                                                                                                             |
| `notify`                | `(notice: { level: "success" \| "error", message, session?, description? }) => void`: a toast in every open browser tab. With `session` it is that session's own toast, top right for six seconds, and it rides the session list stream, which every tab holds whether or not it shows a session: `message` is the session's title, `description` the line under it, a click opens the session, and a tab already showing that session stays silent, since its transcript shows what happened. Without `session` it is the plain notice the loader sends, in the bottom centre, on the conversation streams a tab showing a session holds. A throw is the caller's to handle |
| `registerModelProvider` | `(provider: Provider) => () => void`: puts a pi-ai provider in the catalog and in front of the model picker, and returns how to take it out. The registration goes with this extension version                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| `folderGroup`           | `(resolve: (cwd) => Promise<string \| undefined>) => void`: says which folder a session's folder is shown under in the sidebar's folder menu, such as the repository a worktree belongs to; undefined leaves it a folder of its own, and a throw counts the same. The first answer in folder order wins. It goes with this extension version, and the list is sent again when it changes                                                                                                                                                                                                                                                                                     |

For `sessionRequest.send`, omitted `reasoning` inherits the session's thinking level; `"off"`
explicitly disables thinking for that request.

## Live, without a restart

The loader watches `extensions/` and reloads only the changed folders after 150 ms of quiet:

- **added** → installed, and the next request uses it;
- **changed** → the old one is replaced in place; a running tool call finishes on the old code;
- **broken** → the previous version stays installed, and the folder is listed as failed;
- **removed** → uninstalled, and its disposers run.

One thing does not reload: `host` itself. A member added to it in `server/` arrives with the process, so
an extension that calls one on the first live load fails with `host.sessionTitle is not a function`.
Restart the server after adding a member, before an extension uses it.

Connected conversation tabs show a toast after a live load, reload, removal or failure. A failure
says when the previous version is still active. Initial startup loads are silent; disabled folders
stay off. These notices report the server half, not whether the browser half finished its Vite HMR
update. Browser HMR is available in development only; production serves the last built UI.

Disposers follow the version that registered them:

- **Replaced:** the new version is built first. If it builds, it is installed, then the old
  version's disposers run. If the build fails (throw, wrong name, bad export), the disposers that
  the failed attempt registered run, and the old version keeps its own.
- **Installs nothing** (the default export returns `undefined`): the old version is uninstalled and
  its disposers run. The disposers of the new run are kept, not run: the module did run and holds
  what it registered, so they run on the next reload, removal, or stop.
- **Running calls:** a replaced or removed version's disposers wait for the tool calls, actions and
  HTTP requests of that version that are still running, then run once. There is no timeout, so a
  call that never ends keeps the old version's resources. Hooks are not counted (a pause parks one
  until its disposer lets it go), and neither are provider fetch wrappers and request shapers that
  an in-flight model request already holds.
- **Stop:** `Extensions.dispose()` stops the watcher and runs every disposer at once, without
  waiting for running calls. `server/main.ts` calls it on SIGINT and SIGTERM.

```bash
curl -s http://127.0.0.1:8788/api/extensions
{"installed":["cache-hit","prompt"],"failed":[],"extensions":[{"name":"cache-hit","title":"Cache hit","description":"…","enabled":true,"installed":true}, …]}
```

A failure looks like this, and the server keeps serving. `extensions` has an `error` on that folder:

```json
{
    "installed": ["cache-hit", "prompt"],
    "failed": [{ "folder": "probe", "reason": "server.ts has no default function export" }],
    "extensions": [
        {
            "name": "probe",
            "title": "probe",
            "description": "",
            "enabled": true,
            "installed": false,
            "error": "server.ts has no default function export"
        }
    ]
}
```

A reload imports `server.ts` again under a new `?v=` URL. A resolve hook gives the same query to every
file that `server.ts` imports from inside its own folder, also in subfolders, so a changed helper runs
its new code. Packages, `node_modules`, and files outside the folder (such as `server/extensions.ts`)
get no query and stay single instances. Each reload keeps the old module graph (`server.ts` and its
helpers) in memory until the process restarts. A module's top-level state is not kept across a reload. Keep
state in documents or in `data/`, never in a module. Cleanup goes in `host.onDispose`.

`web.tsx` goes live through Vite HMR. Vite's root is `web/`, so `vite.config.ts` adds `extensions/`
to the watcher. What happens in `pnpm dev`:

- **file changed** → a live update: Vite re-imports the module and the item list is read again,
  without a page reload;
- **syntax error** → the same update; the browser then gets the transform error, until the file
  is fixed;
- **file removed** (any file under `extensions/` that the page loaded, or the whole folder) → a full page reload. A live
  update does not work here: Vite sends an update for the deleted module, the browser gets a 404 for
  it (`Failed to reload`), and the item list is not rebuilt. `vite.config.ts` therefore drops the
  update and reloads the page;
- **folder added** → a live update: `web/src/extensions.ts` lists the new `web.tsx` without a
  restart. Without the watcher entry a new folder was not seen.

## What an extension may not do

- Import another extension's files. Later this goes through `api.ts` and `host.need` / `host.want`.
- Read or write the core's SQLite directly.
- Add a name to `RESERVED`.

## Subagents

`extensions/subagents` lets a conversation delegate work to agents in separate durable
conversations, following Pi Durable's background-task ownership pattern. Its complete usage and
maintenance guide lives with the feature: [Subagents README](../extensions/subagents/README.md).
Remaining proposals and historical verification notes are in its
[handoff](../extensions/subagents/HANDOFF.md).

- **Four tools:** `agent_spawn` starts a profile on a self-contained task; `agent_send` steers it or
  continues it with its own context; `agent_stop` aborts its current run; `agent_status` lists agents
  or shows one agent's working/idle state and a text preview. Names are local to the parent
  conversation. The browser facet gives all four tools bot icons.
- **Profiles:** Markdown with required `name`, `description`, and (at spawn) exact `model`, optional
  `tools` and `thinking`, and instructions in the body. Read from `<Pi agent directory>/agents/`
  (normally `~/.pi/agent/agents/`), then the nearest `.pi/agents/` above the session's cwd, overriding by name.
  Edits affect future spawns without a restart, not agents already started.
- **Profile-only model/thinking:** spawn accepts only `agent`, `task`, optional `name`, and
  optional `cwd`; model/thinking overrides are rejected. Missing, malformed, unavailable, or
  unauthenticated models return an error without creating an agent. Thinking must be supported by
  the profile's model; omission means `off`, invalid/unsupported values fail. No fallback, mapping,
  or silent clamping.
- **Inheritance:** a child starts with the parent's agent configuration, not its transcript; the
  profile supplies its model/thinking and applies instructions and optional tool restrictions.
  The subagents extension is removed from children, preventing recursive delegation. Children share
  the machine's permissions; this is not a sandbox. A child works in the parent's folder unless
  `cwd` names another absolute folder, such as a worktree, in which case every tool call of that child
  runs there.
- **Reports:** background reporter tasks deliver answers automatically as steering input to the
  parent. `subagents.instruction` names `Orchestrator`; `subagents.report` names the child agent.
  Both use the generic [`data.author` convention](server.md#messages-from-application-authors) and
  link to the source conversation. Cards fold on screen, but the full report enters model context.
- **Stopping:** the parent's foreground Stop does not stop its background agents. `agent_stop`
  suppresses the unanswered result of a stopped run, keeps its context, and permits a later send.
  Direct input in the child creates no new reporter and therefore no automatic report to the parent.
- **Changing a model:** the folder's `details.tsx` lists the profiles a spawn would see, with each
  one's model and thinking level, and opens the composer's own model menu. The `setModel` action
  writes `model:` and `thinking:` into that profile's Markdown frontmatter (`profile-model.ts`:
  one line per key, symlinks resolved, line endings and mode kept, atomic replace, and a refusal
  instead of a partial edit), so the next spawn uses it and a running agent keeps its own. It takes
  a profile **name**, never a path, and resolves it through the same discovery, from `host.cwd` —
  the dialog has no conversation. **Use default** removes both lines. See the local README.
- **Current limits:** reports have no length bound; a child session is a main-list row only when
  its parent is gone. There is no full-result status parameter, model mapping, `ask_question` tool, or
  per-profile skill selection. See the local README before relying on stop/delete behavior.

## Planned, with where each comes from

| Folder  | What it is                                                | Source                              |
| ------- | --------------------------------------------------------- | ----------------------------------- |
| `files` | File browser in the drawer                                | Pi Pocket's file browser, rewritten |
| `web`   | The page the agent is working on, beside the conversation | Pi Pocket core, adapted             |

None of these exist yet. A folder is added when its feature is built, never as a placeholder.

## Adding one

1. Make the folder, write `server.ts`, export one extension named `host.name`.
2. Save. `GET /api/extensions` should list it.
3. Use it: the section, tool, or hook appears on the next request.
4. Put its tests in the folder, as `server.test.ts`. `pnpm test` runs `test/` and `extensions/`. The
   loader reads only `server.ts` and the browser only `web.tsx`, so a test file is never installed.

Deleting the folder is the whole removal, tests included.

## Not built

The browser has no extension-owned routes or URL space of its own. A page is a slot in the shell:
its `sub` is a location inside that page, and the extension decides what it means. Anything that
needs its own HTTP endpoints uses the raw HTTP seam ([Raw HTTP and composer drafts](#raw-http-and-composer-drafts)).

## Header items and Git statistics

`web.tsx` may export `header: [{ id, component }]`. A header item gets the same `StatusProps`
as a status item, renders before the panel buttons, follows the extension's enabled switch and
has its own error boundary. The shell knows no feature by name.

`extensions/git-stats` uses this slot for a rounded `+added −deleted ↑ahead ↓behind` badge:

- Line counts compare the whole working tree with HEAD (staged and unstaged combined), including
  untracked, non-ignored files. A replaced line contributes one deletion and one addition; Git does
  not report a separate “modified lines” count. Binary files contribute no line counts.
- An initial branch without commits is supported. Outside a working-tree repository, it draws nothing.
- Commit counts compare against the configured upstream as of the **last fetch**. The extension
  does not fetch or pull automatically. Without an upstream, the counters show `?` and Push is disabled.
- Counts refresh every ten seconds, after agent activity and after a push.
- Push asks for confirmation, rechecks the branch on the server and sends only HEAD to that branch's
  configured upstream. No force, tag following or recursive submodule pushes. No automatic commit,
  upstream creation or pull/rebase. A behind/diverged branch must be reconciled in Git first.
- Push has a 60-second timeout and disables terminal credential prompts; configure Git credentials
  beforehand. Failures are shown in the header popover and can be dismissed.

## Blocks above the composer

`web.tsx` may export `aboveComposer: [{ id, component }]`. The component renders between the
queued messages and the message box (top to bottom: transcript, queued messages, these blocks, the
box), inside its own error boundary, and follows the extension's enabled
switch. Its props are `StatusProps` plus `openSession(id)`, the app's own navigation, so a link
can open another session without a page load. A component that has nothing to show returns
`null` and takes no space. `extensions/subagents` uses it for the strip of working agents.

## Under the session list

`web.tsx` may export `sidebarBottom: [{ id, component }]`. The component renders in the sidebar
column under the session list, inside its own error boundary, and follows the extension's enabled
switch. Its props are `StatusProps` (`session`: the open session, or null on the home page) plus
`sessions` (every session, unfiltered: the list itself leaves out those started from another
session) and `openSession(id)`, the app's own navigation. On a phone it also closes the drawer.

- **The core owns the frame.** A drag handle sits between the list and the area
  (`role="separator"`). Drag it, or focus it and press `↑` / `↓` (16px; with Shift 64px), `Home` /
  `End` (the limits), `Enter` or double-click (back to fitting the content). The height is kept in
  `localStorage` (`sidebarBottomHeight`). Limits: the area keeps a minimum of about two rows and the list
  three rows (table below).
- **Hidden when empty.** If no item renders anything, the handle and the area are not drawn and
  take no space. A component with nothing to show returns `null`.
- **Sizing contract.** The area has a bounded height. Make the root
  `flex min-h-0 flex-1 flex-col`, keep a fixed heading, and put `overflow-y-auto` on the part that
  grows. Without a saved height the area fits its content, between the minimum and a cap of about
  six rows.
- **Hidden in the collapsed rail**; in the phone drawer it stays under the list.

| Size (px)            | From `lg` | Below `lg` |
| -------------------- | --------- | ---------- |
| Area minimum         | 96        | 120        |
| List minimum         | 148       | 160        |
| Handle height        | 10        | 16         |
| Area cap, no saved h | 224       | 296        |

The values come from the approved agents-area mockup (`docs/mockups/`); the arithmetic is
`web/src/lib/sidebar-bottom.ts`. `extensions/subagents` uses this slot for the agents of the open
session.

## Markers in the status popover

`web.tsx` may export `statusRow: [{ id, has, component, submenu? }]`. The status bar's "working"
count opens a list of the sessions at work. For each session, `has(session, sessions)` says whether
the extension puts a marker on its row; the rule is generic: **a row that has a marker is listed
even while its session is idle**, and it does not raise the "working" count. `has` is a plain
function (no hooks) over the full session list, called for every session whenever the status bar
renders, so keep it a cheap filter.

- **`component` is the marker.** It renders inside the row's link, between the title and the time,
  inside an error boundary, with `session`, `sessions` and `openSession(id)` (closes the popover
  and opens the session). It is part of the row, so it has no box, border or background of its
  own, and it stays small: the row keeps the height of the other rows. It follows the extension's
  enabled switch.
- **`submenu` is optional and is the content of the row's submenu.** The core makes the whole row
  the trigger of a Radix `DropdownMenuSub` and renders `DropdownMenuSubContent` around the
  component, so the extension supplies rows (`DropdownMenuItem` from
  `@/components/ui/dropdown-menu`) and nothing else. The first item with a `submenu` wins for a
  row. The submenu is mounted only while it is open.
- **Why `has` and not a component that returns `null`.** The core must know before it renders
  whether a row is listed, and a hidden Radix menu item still takes part in keyboard navigation.
- **Why the click is handled by the core.** Radix opens a submenu when its trigger is clicked, so
  a trigger that is also a link needs its `onClick` to call `preventDefault()` (Radix then skips
  its own open) and open the session itself. Hover, ArrowRight and Space still open the submenu
  through Radix.

How a row with a submenu behaves:

| Input               | Wide screen (640px and up)                              | Narrow screen                                                         |
| ------------------- | ------------------------------------------------------- | --------------------------------------------------------------------- |
| Mouse over the row  | Opens the submenu beside the row after Radix's delay    | Nothing (no hover on a phone)                                         |
| Leaving the row     | Closes it, unless the pointer crosses into it           | Not applicable                                                        |
| Click on the row    | Opens the session                                       | First click opens the submenu below the row; second opens the session |
| Touch, first tap    | Opens the submenu; the second tap opens the session     | As the click above                                                    |
| Enter               | Opens the session                                       | As the click above                                                    |
| ArrowRight or Space | Opens the submenu and focuses its first row             | Space is a click                                                      |
| ArrowLeft, Escape   | ArrowLeft closes the submenu; Escape closes the popover | Escape closes the popover                                             |

Radix puts a submenu beside its row and offers no other side, which on a phone would cover the row
or run off the screen, so below 640px the submenu opens inline under the row, inside the popover.
Keyboard focus alone does not open the submenu: it would move focus while someone arrows through
the list.

- Sessions started from another session (`parent` in the full list) are not rows of the popover,
  as they are not in the sidebar. Whoever started them counts them, so a count of the agents is
  the extension's own status item. A child whose parent is gone is a row like any session.

## Composer items and Dictation

`web.tsx` may export `composer: [{ id, component }]`. The component renders in the composer's row,
before Send, inside its own error boundary, and follows the extension's enabled switch. Its
props are `StatusProps` plus `field` (a ref to the message box), `setText(value)` (replaces the
text as typing would, so the draft keeps it) and `onSent(listener)` (runs just before a message is
sent; returns the way to stop listening). The shell knows no feature by name.

`extensions/dictation` uses this slot for a mic, ported from Pi Pocket's `local-dictation`. The
browser records with `MediaRecorder`, resamples what it heard to 16 kHz mono 16-bit PCM and posts it
to this server's own routes, which transcribe it here with `transcribe-cpp` — a Handy whisper or
parakeet GGUF on Metal. The Web Speech API is gone: no audio reaches a speech service, and dictating needs no
network. A browser without `MediaRecorder`, or a page off https or localhost, shows no mic.

- Three settings live in `dictation.json` in the data directory, and `details.tsx` — the Dictation
  row in the Extensions dialog, expanded — is the only way to change them: `language` (Auto, English
  or Ukrainian — `uk` stands in while the file does not exist yet, and `auto` passes no hint at all
  so the model detects it), `model` (null for the first Handy GGUF found, else an absolute
  `.gguf` path) and `idleMinutes` (0 to 1440, default 10). No environment variables, and no settings
  section in the shell's panel. A file written before the model and the idle time were settings
  still reads, taking the defaults for the two it lacks.
- The model dropdown lists the whisper and parakeet GGUFs under `~/.cache/huggingface/hub` with
  their names and sizes, the `large-v3-turbo` `Q8_0` first, and says so when there is none. A
  parakeet ignores the language hint and detects it instead. The model holds ~900 MB
  with Metal, so it loads when a recording starts and goes after `idleMinutes` without a dictation;
  `0` lets it go as soon as the dictation that needed it ends. A failed load is tried again at the
  next one, and a chosen model whose file is gone says which path it wanted.
- The audio arrives in numbered parts of 300 000 bytes, joined back in number order and refused
  past 32 MB; the parts of a recording the browser never finished sending go after ten minutes,
  and anything under 0.35 s is a tap rather than a word.
- A short rising tone marks the start of a recording and a falling one its end (`beep.ts`, Web
  Audio; no files). The tone follows listening, not the text: transcription finishes later and says
  nothing.
- It never sends. Tap the mic again to stop, and the words go into the box at the caret, with a
  space only where words would touch and a capital on a sentence's first word (`insert.ts`, no
  React; its tests are plain strings). Leaving the page or turning the extension off drops a
  recording in flight.
- `server.ts` holds the model, the routes (`warm`, `audio`, `transcribe` under
  `/api/extensions/dictation/http/`) and the two actions behind the settings, `settings` and
  `saveSettings`, which validate every field with the rules the file is read with. `details.tsx`
  asks for them only while the folder is installed and on; off, it says so instead.

## Provider request shaping

The generic `host.shapeModelRequests(shape)` seam receives `(payload, model)` immediately
before transmission. Return a replacement or `undefined` to leave the payload untouched.
Registrations follow the extension's disposal lifecycle. The harness wraps both streaming
turns and non-streaming compaction requests, preserving any existing `onPayload` callback.
The core seam requires a server restart on first installation; subsequent extension changes
and toggles apply live to new requests.

## Kiro ACP models

`extensions/kiro-acp` adds the local `kiro-cli`'s models as provider `kiro-acp`, through
`@vantuh/pi-kiro-acp` from the checkout beside this one (`file:../pi-kiro-acp`). The dependency is
installed _injected_, so the package shares this app's `@earendil-works/pi-ai` instead of loading a
second copy; build it once there with `npm run build`, which is what writes the `dist/` the
`./provider` subpath points at. Pi keeps the conversation and the tools: Kiro sees the session's
tools over an in-process MCP server, and its own built-ins are refused at the permission gate.
`provider.close()` stops the `kiro-cli` processes it started, on reload, off, removal and shutdown.

Kiro signs in through `kiro-cli` itself, so there is no key to add. The model picker's `scoped` tab
lists only what `~/.pi/agent/settings.json` names in `enabledModels`; until `kiro-acp/<model>`
entries are added there, the Kiro models sit in `all`.

## Anthropic subscription request shaping

`extensions/anthropic-subscription` adds the Claude Code billing system block to native
Anthropic OAuth payloads, following Pi Pocket's `anthropic-subscription` feature and the
billing recipe in `@gotgenes/pi-anthropic-auth`. It does not launch Claude Code, rewrite
project prompts, suppress warnings, or guarantee subscription classification by Anthropic.
API-key payloads and other providers are left unchanged. Existing billing blocks are not duplicated;
messages, tools, and cache controls stay intact.

It is enabled by default, like other folders; turn **Anthropic subscription** off in the
Extensions dialog to send Pi's original payloads. The version defaults to `2.1.280` and can
be overridden with `PI_ANTHROPIC_AUTH_CLAUDE_CODE_VERSION=X.Y.Z` before starting the server.
A malformed override fails the extension load instead of silently sending a bad identity.

## Details in the Extensions dialog

An optional `extensions/<folder>/details.tsx` default-exports a plain function component
receiving `ExtensionDetailsProps` from the browser SDK: `{ enabled, installed }`.
Its presence makes the folder's title an expandable button in the Extensions dialog.
The switch remains separate; expanding does not enable the extension.

This facet is separate from `web.tsx`: it is lazy-loaded only when expanded, including
for disabled folders, without importing or mounting their normal browser features.
Keep its module top level side-effect-free. A loading or rendering failure is isolated
with an error boundary and an inline message. Like `web.tsx`, it uses Vite HMR.
Details may use the existing action API, but actions are unavailable when a folder is
not installed; the component must respect both props and show an honest offline state.
Polling and subscriptions must stop on collapse, disable or unmount. Tailwind scans
extension folders too, so their details components can use theme utilities.

Anthropic subscription details separate the selected billing version and its source from
**Sent billing version**, parsed from the outgoing billing block. Existing blocks remain
unchanged; an absent or unparseable version shows unavailable instead of the selected value.
The last-request fields describe only Anthropic POST messages requests across all sessions;
other providers and endpoints cannot overwrite them. Request fields are published as one
snapshot, and late responses/retries cannot replace a more recently started request's snapshot.
The learned floor is shared knowledge and may still be raised by an older request.
These in-memory diagnostics reset on extension reload/disable and retain no message text,
system prompt or token.
The open details refresh every three seconds, with no polling while disabled or collapsed.
A disabled folder shows only the bundled default, not a claim about the effective env override.
The displayed version is not the transport's HTTP User-Agent, and an applied shape does
not prove either a successful response or subscription billing.

### Resolved transport and OAuth detection

`host.wrapModelFetch((next, model) => fetch)` wraps the final model HTTP transport,
including its resolved authorization and User-Agent headers. Registrations follow the
same replacement/disposal lifecycle as payload shapers. Call the supplied `next` rather
than global fetch, preserving caller transports, signals and streaming responses.
Never log or retain credentials. Installing this new core capability requires a restart.

Anthropic subscription now checks the actual outgoing Bearer OAuth token on POST messages
requests instead of trusting a system-prompt identity marker. API keys and other providers
pass through untouched, even if their prompts contain a Claude Code identity. The helper
that builds the billing block assumes its caller has already checked OAuth authorization.

### Billing-version synchronization

For OAuth messages requests, the selected version is the numeric maximum of the bundled
version, the learned minimum and the final `claude-cli/X.Y.Z` User-Agent token. The token
may follow other whitespace-separated User-Agent tokens, but partial names and versions
with extra components or suffixes do not match. The HTTP User-Agent itself
is not rewritten. An explicit environment override is absolute, even when lower.
Details show both billing and observed Pi versions and distinguish a transport-derived
version. Unknown User-Agents fall back to the bundled version; no package registry or
local Claude installation is queried. Existing billing blocks are not replaced.

### Version rejection hints

Only a structured HTTP 400 with `error.details.error_code=claude_code_version_too_old`
is interpreted as a version rejection. A named required floor and recovery hint appear
in extension details and are appended to the original SDK error message. The error code,
status and request ID remain intact. Unknown wording produces a hint without inventing a
floor. Successful streams, other HTTP errors and non-JSON responses are not consumed or
rewritten. Diagnostic state keeps only the generated hint, floor and timestamp, not the
raw upstream error. Explicit version overrides get a specific explanation. If the actual
sent billing version already meets the required floor, the hint recommends updating Pi
rather than setting the billing version to the same value. Unparseable existing blocks
never result in a claim that their version met the floor.

### Bounded version recovery

A structured version rejection with a higher, explicitly named floor may replay the
request exactly once with a rebuilt billing block. Only blocks generated by this extension
are replayed; existing blocks, unknown floors, explicit overrides and aborted requests
are never retried. Network failures, successful responses and other HTTP errors get no
extension retry. The caller's transport and signal are used for both attempts.
The learned minimum is shared across this extension's requests in memory and discarded
on reload/disable. A second version rejection is surfaced with a hint, never chased.
Details show the learned minimum and whether the last OAuth request's retry recovered.

### On-demand account lookup

**Check subscription** in the extension details queries Anthropic's undocumented
`https://api.anthropic.com/api/oauth/profile` endpoint only when clicked. It shows the
organization/subscription type and status, seat/rate-limit tiers, and whether extra usage
is enabled. Missing or unfamiliar fields show Unknown. This does not report remaining
quota or prove which pool a model request was billed against.

Email and organization name are excluded from the server's result unless **Include email
and organization** is explicitly checked. Unchecking clears the displayed profile. Nothing
is persisted; there is no background profile polling. Lookup has a five-second timeout,
disallows redirects and returns sanitized failures rather than raw auth errors or bodies.
API-key or missing authorization causes no profile HTTP request. No model call is made.

The generic `host.resolveModelAuth(provider, signal)` capability resolves current request
authorization through ModelRuntime, including its normal refresh and credential locking.
It is server-only: credentials must never be returned to the browser, logged or cached by
extensions. The core supplies this because extensions must not read Pi's credential files
or implement OAuth refresh. Restart the server once to install this new capability.

## Raw HTTP and composer drafts

A server module may export `http: (host: Host) => HttpHandler`. Its factory runs after the default
export and returns a handler receiving `{ request, response, path }`, where `path` is relative to
`/api/extensions/:folder/http/` and includes the query string. Unlike JSON actions, it can stream
HTML, binary bodies and SSE. The handler owns ending the response and any upstream cleanup.
It follows reload/disable/removal and last-good-version rules just like actions. Core refuses
foreign-origin browser requests before dispatching it (and before extension actions).

Browser extensions may call `appendComposerDraft(sessionId, text, optionalUniqueId)` from
`@/sdk/composer.ts`. It appends without replacing existing input, updates a mounted composer, and
keeps inactive-session drafts separate. An optional ID deduplicates repeated delivery during the
page lifetime. It never submits a message. `extensions/git-history` uses both seams;
see [Git history and embedded review](git-history.md).

## Usage limits

`extensions/usage-limits` shows the five-hour limit of the current conversation's provider as a
meter in the `end` slot of the status bar (`5h ▮▮▯ 13%`, warn above 70%, danger above 90%). It
follows `session.model` (`provider/modelId`, in `StatusProps`), so a new session or a model change
shows the new provider's window. A click opens a popover above the button with every provider's
windows and reset times; the current provider is highlighted.

- Providers: Anthropic (OAuth only), OpenCode Go, OpenAI Codex, and Kiro. These are undocumented
  endpoints; a failing provider is an error row, never a crash.
- Anthropic and OpenCode Go tokens come from `host.resolveModelAuth` and never leave the server.
- Pi's OpenAI token is refused by the ChatGPT usage endpoint (HTTP 401), so Codex reads the Codex
  CLI's own sign-in from `$CODEX_HOME/auth.json` (`~/.codex/auth.json`). Without it Codex is absent.
- The browser reads every five minutes and when the popover opens (the refresh button does the same).
  A session switch only picks another row of the data already loaded. The server caches for four
  minutes and skips a forced read when the last one is under 30 s old. A provider that answers 429 is
  left alone for five minutes and keeps its last reading.
- Kiro's plan credits are not on the ACP wire, so `readKiro` parses `kiro-cli chat --no-interactive
  /usage` (a CLI format, not an API). Without `kiro-cli` the provider is absent. The credits bucket
  is the status bar's meter for `kiro-acp` models, labelled `Credits` instead of `5h`. It does not
  import `extensions/kiro-acp`.
- **Which providers.** The row in the Extensions dialog expands (`details.tsx`) to one switch per
  provider. The choice is stored in `usage-limits.json` in the data directory
  (`{ "hidden": ["codex"] }`; a missing or broken file shows all). A hidden provider is not asked at
  all and is not in the popover; if it is the current one, the status bar shows only the gauge icon.
  Changes apply at once.

## Keep warm

`extensions/keep-warm` renews the conversation's prompt cache while you are away, so your next
message reads the whole context at a tenth of the input price instead of writing it again. Ported
from Ultimate's `extensions/keep-warm`, with the harness seam below instead of theirs.

- **Why an hour.** Anthropic writes the prompt cache with `cache_control.ttl: "1h"` only when the
  request asks for it. The core opens the harness with `stream: { cacheRetention: "long" }`, so every
  request of every conversation asks; without it the cache dies after five minutes and no ping can
  renew it. A cache read costs 0.1× the input price and renews the hour, a write costs 1.25× (five
  minutes) or 2× (an hour), and only the new suffix is written.
- **When it pings.** A timer outside the task scheduler looks once a minute. A ping is due when the
  conversation's own last cache request is 55–60 minutes old, it has no run, it is on `anthropic`,
  and your latest input to it is under 8 hours old. A cache already past its hour is cold: a ping
  then would only pay to rebuild it.
- **What it sends.** The conversation's next context exactly as the harness would send it — pi-durable
  keeps the system sections and tool declarations inside the message stream — plus one user line
  asking for `ok`. Nothing is written to the transcript, and nothing is queued: the request goes
  straight through the model runtime, so `shapeModelRequests` and every installed fetch wrapper
  (`anthropic-subscription`) shape it like any other.
- **Never twice.** The attempt is stored as `interrupted` before the request is sent, so a crash
  mid-request counts as a failure; a failure blocks further pings until the conversation's next real
  request, so an outage or a rate limit is never retried in a loop. The switch, the conversations the
  user stopped and the last ping are in `keep-warm.json` in the data directory
  (`{ "off": true, "stop": { "3": 1793… }, "last": { "3": { … } } }`); the user's last input and the
  last cached answer come from the commits, and a restart recovers them from the baseline views the
  loader hands over.
- **What it costs.** A ping's tokens are not in `pi.usage`: they belong to no entry, so the
  conversation's spend does not include them. The popover shows what the last ping read and wrote.
- **The chip.** `warm` in the `end` slot: an ember flame (`--role-ember`, Catppuccin's peach) while
  it is on, dim while it is off. The popover has the switch, "Warm until 14:52" or "Cold since …",
  the next ping or why none is coming, and the last ping's read and write.
- **The switch is one for every conversation.** A ping is a spend, so the popover also lists what it
  is spent on: "Also warming", one row per other conversation with a ping coming, the most recently
  asked first, with the time of that ping. Rows come from the commits and the state file — the same
  data the tick reads — so the list never promises a ping the tick will not send. A conversation
  whose cache is already cold is not listed: it is not being warmed, and a ping would only pay to
  rebuild it. Each row is named through `sessionTitle`, so it says what the sidebar says, a rename
  included; when the core has no name yet — nothing asked, nothing written — the row falls back to
  the folder the conversation works in, and to nothing else. A conversation the core can no longer
  build a request for — deleted, unknown, or with no model chosen — is forgotten on the next tick,
  so the list stops promising a ping that cannot run.

The host members it uses are the two core seams: `sessionRequest(session)` answers the
conversation's model, the messages its next request would send, and `send(messages, signal, options?)`,
one request through the same model runtime; `sessionTitle(session)` answers the name the sidebar shows,
so a row in "Also warming" never has to re-derive it in the browser.
`busy` comes from `onCommit`, not from the seams.

## Session names

`extensions/auto-session-name` names a conversation from what it was about. Ported from the Pi
extension of the same name, which carries Pi Web's "generate name" policy: the whole conversation
under a character budget, the session's model, strict title parsing, and no fallback — a failed run
leaves the name alone instead of naming the session after a fragment of the user's own message.

- **The transcript.** `lib.ts` keeps the policy verbatim: 800 characters of each user turn, 300 of
  an intermediate reply and 600 of the newest, 6000 across the session with 40% reserved for the
  opening turns (a session states its goal early and then drifts into chores), tool calls and their
  results dropped, both ends kept and the middle elided. It reads the conversation's model context
  from `sessionRequest`, typed as pi-ai's `Message`: this copy has no branch for the roles only a Pi
  session record has (`bashExecution`, `compactionSummary`, `custom`), because a compaction reaches
  this app's model as the user message that carries its summary. That type is imported rather than
  restated, so a message shape that changes upstream breaks the file instead of passing silently.
- **The request.** The session's model at the cheapest thinking level it supports (Gemini's
  unsupported `minimal` skipped), 512 output tokens shared with the reasoning, no prompt cache or
  session id — too small to reuse a prefix or to warm one — and a 90-second abort. Its own system
  prompt, one user message, the harness's fetch wrappers shaping it like any other request.
- **Automatic, off by default.** `details.tsx` in the Extensions dialog turns it on; the setting is
  `auto-session-name.json` in the data directory. Then a run that ends names its session **only while
  the session has no name** — `sessionName`, not `sessionTitle`, because the first question is not a
  name. A name set by hand is never replaced, and neither is one this extension set, so it happens
  once per session. A failed call changes nothing and the next settle tries again.
- **The menu item.** "Generate name" in a session row's menu is the explicit path, and the only one
  that replaces a name: it keeps a name that landed while the title was generating, and says so.
- **What it names.** The title lands in `app.title` through `setSessionTitle`, so the sidebar, the
  header and every extension that asks `sessionTitle` see it. Clearing the name by hand returns the
  session to its first question, and turns automatic naming on for it again.

## MCP servers

`extensions/mcp` reads the servers from Pi's own `mcp.json` (`<agent dir>/mcp.json`, so profiles
work) and connects to them with `@earendil-works/pi-mcp`. The Extensions dialog lists them (`details.tsx`), each with a switch.

- A server is `command` + `args` + `env` (stdio) or `url` + `headers` (Streamable HTTP). An `env` or
  `headers` value starting with `!` is a shell command whose output is the value, as in Pi's other
  files. `enabled: false` is the default for a server; the switch overrides it.
- The switch is stored in `enabled.json` under the data directory's `mcp/`. `mcp.json` is never
  written: Pi's CLI reads it too.
- Servers that are on connect when the extension installs, in the background; a failure shows as
  the server's status. Turning an extension off, reloading it or stopping the server closes them.
- Pi gets one tool, `mcp`: no arguments lists the servers, `server` shows its tools with their input
  schemas, `server` + `tool` + `arguments` calls one. A server's tools are not registered one by one:
  there can be dozens, and the tool set of an extension is fixed when it is installed.
- The list shows a stdio server's `command` only, never its arguments, environment or headers.
- Not built: OAuth (`mcp-auth.json`), a project's own `.pi/mcp.json`, reading the file again while
  a server is connected (turn it off and on), `exposure`, resources and prompts.

## Web search

`extensions/web-search` gives Pi one tool, `web_search`: `query` or `queries` (up to five, folded
into one prompt, not one call each) and optional `urls` to read alongside. There is no search API
and no key of its own: it asks a model with a built-in search tool, on a subscription already signed
in, and returns that model's answer followed by `## Sources` and a `Searched with` line.

- The order is ChatGPT, Claude, Kiro. A provider without a login, or whose call fails or times out,
  hands over to the next; the error lists each reason. A stop ends the chain at once.
- **ChatGPT**: Pi's `openai` "Sign in with ChatGPT" token, sent to `api.openai.com/v1/responses` with
  the `web_search` tool on `gpt-6-luna`. An `sk-…` API key is skipped, so the API is never billed.
- **Claude**: the `sk-ant-oat…` subscription token, sent to `/v1/messages` with the
  `web_search_20260209` server tool on `claude-haiku-5-5`. The call does not go through Pi's model
  transport, so it repeats the billing block of `anthropic-subscription` itself (an extension may not
  import another), and its version recovery too: a 400 `claude_code_version_too_old` is replayed
  once with the version it names, which later searches start from until the server restarts.
  `PI_ANTHROPIC_AUTH_CLAUDE_CODE_VERSION` overrides both extensions and turns the learning off.
- **Kiro**: `kiro-cli chat --no-interactive --output-format=stream-json` in an empty temporary
  folder, trusting only Kiro's own `web_search` and `web_fetch`. The process group is killed on stop,
  timeout or output past 4 MiB, so `kiro-cli-chat` does not outlive the call.
- Timeouts: 60 s per HTTP provider, 90 s for Kiro. Errors carry a status and at most 200 characters
  of body, never headers or tokens.
- The names `web_search` and `queries` match the `pi-web-access` package the Pi CLI uses, so one
  subagent profile works in both.

## Fetching a page

`extensions/web-fetch` gives Pi `fetch_content`: one `url`, and `offset` to read on. It returns
`# <title>`, `URL: <final URL>` and the page as Markdown, at most 40 000 characters a call, with a
note saying which `offset` continues it. A call is also kept under the harness's 50 KiB and 2000
lines (the tool declares them), so multibyte or many-line pages return fewer characters, and the
note's `offset` is always where the next call starts.

- HTML goes through linkedom, Readability and Turndown (the path of `pi-web-access`'s `extract.ts`);
  links are made absolute first, and inline `data:` images are replaced by their alt text. A page
  Readability finds no article in (often one built by JavaScript) returns its title, URL and a line
  saying there is no readable text. Plain text, Markdown and JSON come back as they are.
- The charset comes from a BOM, then `Content-Type`, then a `<meta>` in the first 4 KiB (where
  utf-16 and utf-32 are read as UTF-8, as browsers do), else UTF-8.
- 30 s timeout, a 5 MiB cap on the body (reading stops there), and a content type that is not text,
  HTML or JSON is refused before the body is read. PDFs are not read.
- There is no guard against private addresses: the agent has `bash` and `curl` on the same machine,
  so refusing them here would protect nothing.
- The name `fetch_content` is the one `pi-web-access` uses, for the same reason as `web_search`.

## Code mode

`extensions/codemode` installs Pi Durable's own `codemode` extension next to every other tool: the
model writes a JavaScript script that calls its tools as `await tools.<name>(args)` in a QuickJS
sandbox (`@earendil-works/pi-codemode`, 256 MiB), and only the script's output reaches it. The
model keeps all its tools as well; `modelTools` is not set.

- A script survives a restart: it resumes where it was, without repeating finished calls.
- The extension's name is `codemode`, as the folder's, so no renaming was needed.
- The sandbox is closed when a version is replaced or the folder goes, once its running script
  finishes on it, and at once when the server stops. A script a restart interrupts is not failed: it
  replays on the next process's sandbox.
- `pi-codemode` is a direct dependency, pinned to the version `pi-durable` uses.
- Its `web.tsx` contributes a `toolViews` entry, so a call's `code` shows as highlighted JavaScript
  instead of JSON with escaped newlines.

## Git worktrees

`extensions/git-worktree` puts a `New worktree` checkbox in the folder picker, with a name field
beside it. Open then makes a worktree of the picked folder's repository
and starts the session **in** it, so two sessions can work on the same repository without stepping
on each other's files.

- **Where it starts from:** the tip of the branch the folder is on, so local commits that were
  never pushed come with it. Uncommitted changes and new files do not: a worktree is a clean place
  to start. Ignored files would not be copied either way.
- **Where it goes:** `worktrees/<repository>/<name>` under the server's data folder, never inside
  your repository, so the folder you picked is left as it was. The repository's own name is the
  folder even when the picker is open inside a worktree.
- **The name** is slugified (lowercase, letters, digits, `.`, `_`, `-`, at most 40 characters) and
  is both the folder's name and the new branch's. A name that is a branch already, or a folder that
  is there already, refuses with a message under the picker.
- **The session folder keeps its place:** picking `packages/app` of a repository starts the session
  in `packages/app` of the worktree.
- Refused: a folder in no repository, and a repository with no commit yet. The worktree's branch
  stays after the session is deleted, with whatever was committed on it; nothing removes it yet.
- **Beside the branch badge**, `extensions/git-worktree` shows the worktree the session is in: its
  name, and a small × inside the badge. The × asks one question in a centred dialog — the folder,
  what goes with it, and that the branch stays — and then removes the worktree through the `remove`
  action. git removes it from the repository it belongs to, never from inside it: a shell there
  would be standing in the folder being deleted. The branch is kept, and so is its commits; a
  worktree with changes git would lose is **refused**, with git's own words shown in the dialog, and
  nothing is removed. A worktree someone made elsewhere is shown the same way, without the ×.
- **In the sidebar,** a worktree's sessions appear under their repository's folder in the folder
  menu, read through `folderGroup` and `mainCheckoutOf`; the answer is kept per folder until the
  extension reloads. A worktree this server made is remembered in `git-worktree.json` under the
  data folder as it is made, so its sessions stay under the repository after the worktree is gone
  and git has forgotten it. Turning `git-worktree` off makes them folders of their own again.
- **When the worktree is deleted under the session**, nothing of the session is lost: its row keeps
  the folder it was created in, the transcript stays readable, and the stream keeps working. What
  ends is the work: every tool call answers `Working directory does not exist: <folder>`. Deleting
  a worktree from the terminal leaves the session like that, so the header shows the worktree's
  name in red instead of the branch badges, with the session's own folder in its tooltip. It is
  read through the `state` action of `git-worktree`, again whenever the session's run state
  changes, so a worktree deleted while the app is open shows red at the next message, not at once.

## Notes

`extensions/notes` is a personal Markdown scratchpad per repository, in the Notes panel (Edit and
Preview, saved as you type). The agent never sees it: the extension has no tools, prompt sections or
hooks.

- **One note per repository.** The key is the main worktree found through `git rev-parse
  --git-common-dir`, so every worktree and subfolder of a repository shares one note; a folder outside
  git uses itself. A session without a folder has no note.
- **Where it lives.** `notes/<repository-name>-<hash of its path>.md` in the data directory — never
  in the project, so it is never committed. A missing file is an empty note.
- **Conflicts.** `write` carries the content hash it was based on and is refused when the file has
  changed since (another tab or device). The panel then offers to load the newer text or overwrite
  it with yours. A panel with no unsaved edits re-reads the note when the window gets focus.
- **The badge** on the panel button counts the open checkboxes (`- [ ]`, `* [ ]`) of the note.

## Hotkeys

`extensions/hotkeys` binds keys to the shell's commands (`session.new`, `folder.pick`, from `@/sdk/commands.ts`) and to stepping through the sidebar's sessions; the defaults and `data/hotkeys.json` are described in its `lib.ts`. Keys bind by physical position (`event.code`), so a binding works on any keyboard layout. A field keeps the keys typed into it; a field inside `[data-shell-keys]` — the composer's textarea carries it — keeps only its typing, and the shell's keys (the session arrows) still reach it.

## Personal

`extensions/personal` adds the owner's standing instructions, and optionally a personal development
plan (PDP), to the system prompt as one `personal` section. The section is tagged, as sections are
by default.

- **Where it is set.** Settings → Personal, in two subsections of `web.tsx`. Instructions: a text
  area (Markdown). Learning plan (PDP): a "Send to the agent" switch that opens a guidance text area
  (with a reset to the default) and a list of topics, each with a deadline and a done box. Each
  subsection loads, edits and saves only its own part; a save reads the latest config and replaces
  just that part, so saving one never overwrites the other.
- **Where it lives.** `personal.json` in the data directory, written atomically:
  `{ "instructions": "", "pdp": { "enabled": false, "guidance": "…", "topics": [{ "topic": "", "deadline": "YYYY-MM-DD", "done": false }] } }`.
  A missing or broken file means the defaults (no instructions, plan off); a wrong field falls back
  alone. A save with a wrong shape (a deadline that is not a day, an empty topic, a non-boolean) is
  refused and the file stays as it was. The file is read on every prompt build, so a save applies to
  the next request with no reload.
- **Subagents do not get it.** The section asks `host.sessionOwner` and renders nothing for a
  conversation that has an owner, so a worker with a narrow job does not pay for the tokens.
- **The PDP can be switched off.** Off, or with no topics, the plan is not in the prompt; the
  guidance and topics are kept in the file. With no instructions and no plan to send there is no
  section at all.
- **Status** is worked out when the prompt is built, from the local date: `done`, else `overdue` once
  the deadline is past, `due soon` from 30 days before it (the deadline day included), else `planned`.

## Skills

`extensions/skills` shows every skill the open session can use, with its description and where it
comes from, and sets per skill whether the model may use it. It installs the `skills` prompt
section, which used to be rendered by `extensions/prompt`; that extension now holds only the rules
and the project's instruction files.

- **Where it is set.** Settings → Skills, three subsections of `web.tsx`. Global: the owner's own
  skills, in every project (`~/.agents/skills`, `~/.pi/agent/skills`). Project: the skills that
  come with the session's folder (`<cwd>/.agents/skills`, `<cwd>/.pi/skills`). Both list one row per skill
  with its name, a source badge (`user` or `project`), the description (two lines, tap to expand),
  an `Off` / `Auto` / `Always` control, a `Use` button that adds `/skill:name ` to the message box,
  and, for a mode that is not the default, a "changed" mark and `Reset`. A filter box appears above
  eight skills. Problems: what Pi said while loading them, such as two skills with one name (the
  message says which file is used and which is hidden) or a skill file it could not read.
- **The three modes.** `Off` (`manual`): the skill is not in the prompt and is used only with
  `/skill:name`. `Auto`: listed in the prompt with its name and description, and the model reads the
  file when the task matches (Pi's normal behaviour). `Always`: the whole `SKILL.md` body, without
  its frontmatter, is in the system prompt of every request, in the `<skill>` block that
  `/skill:name` writes. The default, until the owner chooses, is `manual` when the skill's
  frontmatter says `disable-model-invocation: true`, else `auto`.
- **Where it lives.** `skills.json` in the data directory, written atomically:
  `{ "modes": { "<skill name>": "manual" | "auto" | "always" } }`. A choice is global, by skill
  name, not per project. Setting a skill back to its default removes its key. A missing or broken
  file means every skill at its default, and an entry with an unknown value is ignored alone. A
  `setMode` with an unknown mode or an empty name is refused and the file stays as it was. The file
  is read on every prompt build and every action, so a change applies to the next request.
- **`/skill:name` always works.** The `/` list and the expansion of `/skill:name` are the core's
  (`server/skills.ts`) and ignore the mode: explicit use is allowed for every skill.
- **Same rule as before for the reader.** The section needs a `read` or `bash` tool; without one it
  renders nothing, `Always` skills included.
- **Subagents.** The section renders for every conversation, a subagent's included. The `subagents`
  extension wraps it by profile (`skills:` of its Markdown profile): absent lists every skill, as
  this section does for a top-level session; `none` or an empty list lists none; names list only
  those skills, in Pi's listing format whatever their mode (a skill with
  `disable-model-invocation: true` is never listed). A named skill the folder lacks fails the
  spawn ([subagents README](../extensions/subagents/README.md#skills)).
- **Which folder.** The `list` action reads the skills of the calling session's folder, or the app's
  folder when it is called from none. The core's search order is unchanged (`~/.pi/agent/skills`,
  `<cwd>/.pi/skills`, `<cwd>/.agents/skills`, `~/.agents/skills`; the first skill of a name wins).
  Pi marks only the first two as `user` and `project`, so the badge for the `.agents/skills` folders
  is derived from the file's place: under the session's folder is `project`, under home is `user`.

## Learning lessons

`extensions/learning` turns the learning plan of [Personal](#personal) into lessons on top of the
`teach` skill ([README](../extensions/learning/README.md)). It installs the `suggest_lesson` tool and
the `learning` prompt section.

- **Workspaces.** `~/learning/<slug>`, or `PI_LEARNING_ROOT/<slug>`; a slug is kebab case
  (`^[a-z0-9]+(-[a-z0-9]+)*$`). Inside: `MISSION.md`, `lessons/*.html`, `learning-records/*.md`,
  `assets/`, as the `teach` skill lays them out. A session whose folder is inside the root is a
  lesson session of the first folder under it; every other top-level session is a work session.
- **Work session.** The section lists each workspace with the first heading of its `MISSION.md` and
  the titles of its learning records (the latest 50). When the work substantively touches a subtopic
  of a PDP topic that is not learned, the agent calls `suggest_lesson` once; if it is learned, it
  reminds the owner and cites the record. It never teaches a full lesson there.
- **Cards.** `suggest_lesson` (`slug`, `topic`, `subtopic`) adds a card to `learning.json` in the data
  directory, written atomically: `{ "suggestions": { "<session id>": [{ id, slug, topic, subtopic }] } }`.
  The same slug and subtopic is added once per session. The actions `suggestions`, `skip` and
  `start` read and change the cards; `start` creates the workspace, removes the card and returns the
  folder and first message (`/skill:teach` and a request for ONE lesson) for the new session.
- **Lesson session.** The section carries the quiz contract. The `lessons` action lists
  `lessons/*.html` with their `<title>`. Raw HTTP, `GET` only: `/quiz.js` and
  `/lesson/<slug>/<path>`, the latter refusing anything outside the workspace (`..`, encoded `..`,
  absolute paths, symlinks out) with 404. A lesson `.html` is sent self-contained (the quiz widget,
  workspace stylesheets and scripts, and images are written into it), since a sandboxed frame's
  requests are cross-site and the core refuses them; links to other lessons are posted to the panel
  as `learning.open`. Lessons run in an iframe with `sandbox="allow-scripts"`;
  the quiz posts the answers to the page around it, which sends them to the session as a message.
- **Subagents do not get it.** Both sections ask `host.sessionOwner` and render nothing for a
  conversation that has an owner; `suggest_lesson` is refused there and in a lesson session.

## Image limit

`extensions/image-limit` shrinks an image that a provider would refuse, before each request leaves:
its `GenerationTask.beforeRequest` hook walks the whole model context, so an attachment, an image a
tool returned and an image already committed all pass through it. The case it answers is Anthropic's
"At least one of the image dimensions exceed max allowed size for many-image requests: 3000 pixels":
an image that breaks a request stays in the history it came from, so every later turn fails too,
until the session is abandoned.

- **2000 px on the longest side**, the cap both providers use when a request carries more than one
  image. Resizing is `resizeImage` from `@earendil-works/pi-coding-agent` — Photon in a worker, the
  same code an image read by `files` already goes through — so no new dependency.
- **Only an image over the limit is touched.** Everything else goes byte-identical, which is what
  keeps the provider's prompt cache holding across turns; the decision is made on the dimensions the
  decoder reports, not on encoded size. The library encodes PNG first and falls back to JPEG only
  when a photo will not fit under its 4.5 MB cap, so an image with transparency stays PNG, and a
  result also stays under the provider's 5 MB per-image limit. An image under 2000 px that is over
  that 5 MB is left alone: a different limit, and not the one this answers.
- **One decode per image.** Sized images are remembered by MIME type, payload length and a hash of
  the payload — 128 of them, oldest evicted, cleared in `host.onDispose` — and a second request that
  carries an image while it is being resized waits on the same work instead of starting a second
  decode. The same image always leaves as the same bytes.
- **It fails open.** An image the decoder cannot read, or one the encoder cannot get under the limit,
  goes as it is: a shrinking pass never drops a part and never fails the request.
- **The transcript is not rewritten.** The hook returns replacement messages for that request only,
  so the conversation keeps the pixels the person sent, and compaction reads them as text anyway.
- **Nothing to configure and no restart.** It is a hook like any other, installed and removed live;
  turn it off in the Extensions dialog to send images exactly as they are.

## Bash timeout

`extensions/bash-timeout` puts two timers on every `bash` call, so a command that hangs cannot hold a
conversation, a subagent or a nested call forever: an **idle guard** keyed to progress, and a
**ceiling** keyed to wall clock. The idle guard catches the stuck command in seconds; the ceiling is
the backstop for one that prints forever without finishing.

The ceiling. A `beforeTool` hook sets the call's `timeout` (seconds) to the limit when the model gave
none, an invalid one or a longer one; a shorter one is kept. The hook runs before intent, so the
recorded call carries the limit.

- **Who stops it.** Pi-durable's `NodeExecutionEnv`: on timeout it kills the command's process group
  and the model gets `Command timed out after N seconds` with the output printed so far. The ceiling
  adds no timer of its own.
- **Whose clock it was.** pi's message gives the seconds but not whose: read plainly, an agent's
  shared limit is indistinguishable from a timeout the model chose. When the limit is what applied,
  `afterTool` adds one sentence to that message — the agent's shared bash limit (10 min), not a
  timeout it asked for; the command was killed, not finished; split it into smaller steps or narrow
  its scope. A timeout the model set for itself keeps pi's bare message, because that one really was
  its own.
- **Everyone hears about it.** A timeout the limit caused is said in every open browser tab, the
  home page included, as the session's own toast, the shape a finished run has: the session's
  title, `Bash timed out after 5 min · sleep 91; echo done · pi-durable-agent` under it, top-right
  for six seconds, a click opens that session. The tab showing the session now stays silent,
  because the red tool row is already there. A timeout the model asked for itself, being shorter
  than the limit, is the model's own choice and is not reported; neither is any other error.
  `beforeTool` records the whole decision — the limit in seconds, or that the model's own timeout
  stays — in the call's task, and `afterTool` reads that same answer back, so a resumed attempt
  cannot run on one timeout and be reported as another, and only the extension's own timeout counts.
- **The limit.** Whole minutes, 1 to 120, default 10, in `bash-timeout.json` in the data directory
  (`{ "minutes": 10 }`; a missing or broken file means the default). The row in the Extensions dialog
  expands (`details.tsx`) to the input. The file is read on every call, so a change applies to the
  next command; a command already running keeps the timeout it started with.

The idle guard. A wrap on the tool itself (`wrapTool`, `idleGuard`): if the command prints nothing,
on either stream, for `IDLE_SECONDS` (120, a constant in `refs.ts`, not a setting), the wrap cancels
a child of the call's context. `@earendil-works/chord`'s `withCancel` gives that child, so the
environment kills the command's process group and the caller's own Stop still reaches it.

- **It observes instead of rewriting.** The wrap proxies `api.output` to stamp the last activity and
  forwards the chunk and its `skipped` count unchanged, so the output window, the spill file and the
  retained tail stay pi's, and the model keeps whatever the command had already printed.
- **What the model reads.** One error diagnostic, code `bash_idle`: `No output for 120s, so the
  command was killed. Retry with a command that prints progress, or find out why it is silent.` The
  verdict travels in the result, so `afterTool` recognises it without a memo — which is also why the
  idle branch runs before the ceiling's memo check: a call the model gave its own shorter timeout is
  never touched by the ceiling, and the idle guard kills it anyway.
- **Everyone hears about it.** An idle kill is said in every open browser tab the way the ceiling's
  is: `Bash idle for 2 min · pnpm test · pi-durable-agent`, the same toast, the same suppression in
  the tab already showing that session. The wait is read back from the kill itself, so an
  `IDLE_SECONDS` edited below a minute is named in seconds instead of rounding to `0 min`.
- **What is left alone.** A normal end, the ceiling's timeout and the caller's abort are rethrown
  untouched. The environment reports a timeout ahead of an abort, so a command that hits both stays a
  timeout — the right precedence, and never two notices for one call. No opt-out: a per-call exception
  would turn "stuck" back into "ten minutes stuck".
- **No false alarm on Stop.** Only an abort while the caller's own signal is still live counts as a
  hang; pressing Stop is not reported.
- **The cost.** Output is an imperfect measure of progress: a step that is legitimately silent for two
  minutes — a buffered compile, a slow pull — is killed. The kill is recoverable, the model sees the
  output so far and is told why, and 120 s is deliberately generous. A command printing steadily while
  stuck satisfies the idle guard; only the ceiling stops that, which is why both timers stay.

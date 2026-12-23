# Agent profiles

Switches one conversation to an installed agent's instructions, such as a Kiro CLI custom agent. The
profile adds to the system prompt; the model, the tools and the rules stay as they are.

## Usage

A chip beside Send, with a robot and the profile's name, opens the list: **Default** (no profile)
and every profile the enabled sources find for the session's folder. Picking one applies from the
conversation's next request, also in the middle of a run. The chip is hidden while there is nothing
to pick and nothing picked.

The model is not changed by a profile: pick it with the model chip as usual.

## Configuration

- **Sources.** Settings → **Agent profiles** has one switch per format. A source that is off is not
  listed, and a session that picked one of its profiles gets no instructions until it is on again.
- **State.** `agent-profiles.json` in the data directory: `{ "sessions": { "<id>": "<source>:<name>" },
  "disabled": ["<source>"] }`. A missing or broken file means no profile anywhere and every source on.
  A deleted session's entry is removed.

### Kiro agents

Read as `kiro-cli` installs them: `~/.kiro/agents/`, then the nearest `.kiro/agents/` above the
session's folder, whose agents replace global ones of the same name. Run the agent's `install.sh`
(`--global` for `~/.kiro`) first; a source checkout is not read, because `install.sh` rewrites its
paths.

- An agent is a `.json` file, or Markdown with frontmatter whose body is the prompt. Markdown
  without frontmatter is a prompt file, not an agent.
- `prompt`: inline text, or a `file://` path whose file is read.
- `resources`: `file://` globs are inlined as `<resource path="…">` blocks; `skill://` globs are
  listed as skills the agent reads on demand.
- A relative path is tried from the agent's folder, then from the folder holding `.kiro`, then from
  the session's folder: installs differ in which one they mean.
- Ignored: `tools`, `allowedTools`, `permissions`, `model`, `mcpServers`, `welcomeMessage`.

## Behavior

- The section is `agent_profile`: one line naming the profile, then its instructions. The files are
  read on every request, so an edit applies on the next one. A profile that fails to read (its
  prompt file is gone) adds nothing, and the server log names it.
- Only the session that picked a profile gets it. A subagent started from it does not.
- Changing the profile changes the system prompt, so the next request misses the provider cache once.
- **Size.** Resources are inlined whole, with no cap: an agent with many rules files costs that many
  tokens on every request (a project's `dotnet-dev` is about 130k characters).

## Adding a format

Write `server/<format>.ts` exporting a `ProfileSource` (`server/sources.ts`) and add it to `SOURCES`
there. The picker, the settings switch and the section need nothing else.

## Native client

`native/` draws the agent profile picker beside Send and the Settings section with one switch per format,
as `web.tsx` does.

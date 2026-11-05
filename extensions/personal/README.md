# Personal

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

The [learning](../learning/README.md) extension turns the plan into lessons.

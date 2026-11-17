# Skills

`extensions/skills` shows every skill the open session can use, with its description and where it
comes from, and sets per skill whether the model may use it. It installs the `skills` prompt
section, which used to be rendered by `extensions/prompt`; that extension now holds only the rules
and the project's instruction files.

- **Where it is set.** Settings → Skills, three subsections (`web/`). Global: the owner's own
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
  spawn ([subagents README](../subagents/README.md#skills)).
- **Which folder.** The `list` action reads the skills of the calling session's folder, or the app's
  folder when it is called from none. The core's search order is unchanged (`~/.pi/agent/skills`,
  `<cwd>/.pi/skills`, `<cwd>/.agents/skills`, `~/.agents/skills`; the first skill of a name wins).
  Pi marks only the first two as `user` and `project`, so the badge for the `.agents/skills` folders
  is derived from the file's place: under the session's folder is `project`, under home is `user`.
- **The composer button.** A sparkles button beside the microphone (`web/skills-button.tsx`) calls
  `openSkillPicker` from the composer SDK; it has no list or search of its own. On an empty draft the
  composer shows its `/` list of commands and skills. On a draft with text it shows the skills only, filtered
  by the word typed after the `/`; a pick puts `/skill:name ` first and the draft becomes its request (the
  server expands a skill only at the start of a message), and Escape gives the draft back unchanged.

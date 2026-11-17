# Learning lessons

Turns the personal learning plan (PDP, from `extensions/personal`) into lessons, on top of the
`teach` skill. While you work, the agent may offer a lesson on a subtopic your work touches; you
start it in its own session in a teaching workspace, and the quiz in the lesson sends your answers
back to that session for grading.

- **Workspaces.** `~/learning/<slug>` (override with `PI_LEARNING_ROOT`), one per topic, laid out as
  the `teach` skill says: `MISSION.md`, `lessons/NNNN-name.html`, `learning-records/NNNN-name.md`,
  `assets/`. A session whose folder is inside the root is a _lesson session_ of the first folder
  under it.
- **Work session.** The `learning` prompt section lists the workspaces with their mission and what
  was already learned. For a subtopic not yet learned the agent calls `suggest_lesson`
  (`slug`, `topic`, `subtopic`), once; for one already learned it reminds you and cites the record.
  The card waits in `learning.json` in the data folder until you start or skip it.
- **Lesson session.** The section carries the quiz contract: a lesson loads
  `/api/extensions/learning/http/quiz.js`, writes each question as
  `<form data-quiz="id"><p data-question>…</p>` with radio buttons or a `<textarea>`, and ends with
  one `<button data-quiz-submit>`. Submitting posts `{ type: "learning.quiz", lesson, answers }` to
  the page around the lesson frame. Learning records are written only from graded answers.
- **Not for subagents.** Neither section is rendered for a conversation that has an owner, and
  `suggest_lesson` refuses there and in a lesson session.

## Server

| Action        | Args     | Result                                                           |
| ------------- | -------- | ---------------------------------------------------------------- |
| `suggestions` | -        | `{ suggestions: Suggestion[] }` waiting in this session          |
| `skip`        | `{ id }` | `{ ok: true }`                                                   |
| `start`       | `{ id }` | `{ cwd, prompt }`: the workspace is created, the card is removed |
| `lessons`     | -        | `{ slug, lessons: { file, title }[] }`; `slug` null outside      |

HTTP under `/api/extensions/learning/http`, `GET` only (anything else is 405):

- `/quiz.js`: the quiz widget (`assets/quiz.js`, read on each request).
- `/lesson/<slug>/<path>`: a file of the workspace (html, css, js, json, svg, images, fonts, txt).
  Anything that resolves outside the workspace, through `..`, an encoded `..`, an absolute path or a
  symlink, is 404. Every file is sent `no-store` with `sandbox allow-scripts` as its policy. A
  lesson `.html` is sent self-contained, because its sandboxed frame has an opaque origin and the
  core refuses what such a frame loads: the quiz widget, workspace `<link rel="stylesheet">` and
  `<script src>` are inlined, and workspace `<img>` become `data:` URIs. A reference that is
  absolute, missing or outside the workspace is left as written.

The web half shows the lesson in an iframe with `sandbox="allow-scripts"` (no same-origin) and
accepts a quiz message only from that frame. A relative link to another `.html` page in a lesson is
not followed by the frame: the widget posts `{ type: "learning.open", file }` and the panel opens
that lesson if it is in the list.

Tests: `node --test extensions/learning/`. They use a temporary root (`PI_LEARNING_ROOT`) and data
folder.

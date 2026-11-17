/** The two prompt sections of the extension: one for a work session, one for a lesson session. */
import { QUIZ_MESSAGE } from "../refs.ts";
import { RECORDS_IN_PROMPT, type WorkspaceSummary, learningRoot } from "./workspace.ts";

/** Where a lesson loads the quiz widget from; the app serves it. */
export const QUIZ_SCRIPT = "/api/extensions/learning/http/quiz.js";

/** What the owner has in the learning workspaces, and what the agent does with it in a work session. */
export function workSection(workspaces: readonly WorkspaceSummary[]): string {
    const list =
        workspaces.length === 0
            ? "- none yet"
            : workspaces
                  .map((workspace) => {
                      const shown = workspace.learned.slice(-RECORDS_IN_PROMPT);
                      const learned =
                          shown.length === 0
                              ? "  - already learned: nothing yet"
                              : [
                                    workspace.learned.length > shown.length
                                        ? `  - already learned (latest ${String(shown.length)} of ${String(workspace.learned.length)}):`
                                        : "  - already learned:",
                                    ...shown.map((title) => `    - ${title}`),
                                ].join("\n");

                      return [
                          `- ${workspace.slug}: ${workspace.mission ?? "no mission yet"}`,
                          learned,
                      ].join("\n");
                  })
                  .join("\n");

    return [
        "# Learning lessons",
        "",
        `The owner learns in teaching workspaces, one folder per topic, under ${learningRoot()}. A workspace is a folder named in kebab case; its learning records say what the owner already knows.`,
        "",
        "Workspaces:",
        list,
        "",
        "When the work in this session substantively touches a subtopic of a topic in the owner's learning plan (the personal learning plan in this prompt) that is not already learned, call `suggest_lesson` once with `slug` (the topic in kebab case; a workspace that does not exist yet is fine), `topic` and `subtopic`. It shows the owner a card to start a lesson in a separate session. Do not call it again for the same subtopic, and do not interrupt the work for it.",
        "If the subtopic is already learned, remind the owner in one or two sentences and cite the learning record title.",
        "Never teach a full lesson in this session; the card is how a lesson starts.",
    ].join("\n");
}

/** The contract a lesson page has to follow so that its quiz answers reach this conversation. */
export function lessonSection(slug: string): string {
    return [
        "# Lesson session",
        "",
        `This session is the teaching workspace "${slug}" (${learningRoot()}/${slug}). The app shows each saved \`lessons/*.html\` beside the chat inside a sandboxed frame, so there is no need to open it in a browser. The frame has no access to the network, storage or the app: a lesson is plain HTML, CSS and JavaScript that works from its own files. Link stylesheets, scripts and images from \`assets/\` with relative paths such as \`../assets/lesson.css\`.`,
        "",
        "Quiz contract. Every lesson ends with a quiz, written like this:",
        "",
        "```html",
        `<script src="${QUIZ_SCRIPT}"></script>`,
        "",
        '<form data-quiz="q1">',
        "  <p data-question>The question text</p>",
        '  <label><input type="radio" name="q1" value="A"> First answer</label>',
        '  <label><input type="radio" name="q1" value="B"> Second answer</label>',
        "</form>",
        '<form data-quiz="q2">',
        "  <p data-question>A question answered in words</p>",
        '  <textarea name="q2"></textarea>',
        "</form>",
        "",
        "<button data-quiz-submit>Submit answers</button>",
        "```",
        "",
        '- One `<form data-quiz="<question id>">` per question, with the id also as the `name` of its inputs. Use radio buttons for choices and a `<textarea>` for a free answer.',
        "- Exactly one `<button data-quiz-submit>`, after the last question.",
        `- The page does not grade. When the owner submits, their answers arrive in this conversation as a message that starts with \`Quiz answers for "<lesson title>":\`, followed by numbered \`Q: …\` and \`A: …\` lines (the message type behind it is \`${QUIZ_MESSAGE}\`). Grade them yourself, explain each mistake, and say what to practise next.`,
        "- Write learning records only from graded quiz answers the user submitted. Record what the graded answers show the owner knows or got wrong, never what the lesson merely said.",
    ].join("\n");
}

import { ArrowLeft, GraduationCap } from "lucide-react";
import { useEffect, useRef, useState } from "react";

import { ScrollArea } from "@/components/ui/scroll-area.tsx";
import { sendMessage } from "@/lib/api.ts";
import { callAction } from "@/sdk/actions.ts";
import type { PanelProps } from "@/sdk/types.ts";

import { OPEN_MESSAGE, QUIZ_MESSAGE, lessons } from "../refs.ts";

type Lessons = ReturnType<typeof lessons.parse>;
type Lesson = Lessons["lessons"][number];

type Answer = { question: string; answer: string };
type Quiz = { lesson: string; answers: Answer[] };

const message = (failure: unknown) =>
    failure instanceof Error ? failure.message : String(failure);

function isAnswer(value: unknown): value is Answer {
    return (
        typeof value === "object" &&
        value !== null &&
        typeof Reflect.get(value, "question") === "string" &&
        typeof Reflect.get(value, "answer") === "string"
    );
}

/** What the lesson's quiz widget posts; anything else a frame might say is not an answer. */
function quizOf(data: unknown): Quiz | null {
    if (typeof data !== "object" || data === null || Reflect.get(data, "type") !== QUIZ_MESSAGE) {
        return null;
    }

    const lesson: unknown = Reflect.get(data, "lesson");
    const answers: unknown = Reflect.get(data, "answers");

    if (typeof lesson !== "string" || !Array.isArray(answers) || !answers.every(isAnswer)) {
        return null;
    }

    return { lesson, answers };
}

/** The lesson file a link in the frame asks to open; anything else a frame might say is not that. */
function openOf(data: unknown): string | null {
    if (typeof data !== "object" || data === null || Reflect.get(data, "type") !== OPEN_MESSAGE) {
        return null;
    }

    const file: unknown = Reflect.get(data, "file");

    return typeof file === "string" ? file : null;
}

const oneLine = (text: string) => text.replace(/\s+/g, " ").trim();

/** `Quiz answers for "<lesson>":` and one numbered `Q: … / A: …` entry per question. */
function quizMessage({ lesson, answers }: Quiz): string {
    const lines = answers.map(
        ({ question, answer }, index) =>
            `${String(index + 1)}. Q: ${oneLine(question)} / A: ${answer.trim().replace(/\n/g, "\n   ")}`,
    );

    return [`Quiz answers for "${oneLine(lesson)}":`, ...lines].join("\n");
}

const lessonSrc = (slug: string, file: string) =>
    `/api/extensions/learning/http/lesson/${encodeURIComponent(slug)}/lessons/${encodeURIComponent(file)}`;

// A lesson is written into the workspace while the session runs, so the list is asked for again
// whenever the server says the session changed.
function useLessons(session: number, revision: number): Lessons | string | null {
    const [found, setFound] = useState<{ session: number; value: Lessons | string } | null>(null);

    useEffect(() => {
        let alive = true;

        void (async () => {
            let value: Lessons | string;

            try {
                value = await callAction(lessons, undefined, session);
            } catch (failure) {
                value = message(failure);
            }

            if (alive) {
                setFound({ session, value });
            }
        })();

        return () => {
            alive = false;
        };
        // oxlint-disable-next-line react/exhaustive-effect-dependencies -- the revision only says "ask again"
    }, [session, revision]);

    return found !== null && found.session === session ? found.value : null;
}

function Viewer({
    session,
    slug,
    lesson,
    files,
    onOpen,
    onBack,
}: {
    session: number;
    slug: string;
    lesson: Lesson;
    /** The files in the current lessons list: a link can open only one of these. */
    files: string[];
    onOpen: (file: string) => void;
    onBack: () => void;
}) {
    const frame = useRef<HTMLIFrameElement>(null);
    const [error, setError] = useState<string | null>(null);

    // The frame is sandboxed without same-origin, so its message carries `origin: "null"`; the
    // check that counts is that it came from this frame's own window.
    useEffect(() => {
        const listener = (event: MessageEvent<unknown>): void => {
            const target = frame.current?.contentWindow ?? null;

            if (target === null || event.source !== target) {
                return;
            }

            const next = openOf(event.data);

            if (next !== null) {
                if (files.includes(next)) {
                    onOpen(next);
                }

                return;
            }

            const quiz = quizOf(event.data);

            if (quiz === null || quiz.answers.length === 0) {
                return;
            }

            void (async () => {
                try {
                    const sent = await sendMessage(session, quizMessage(quiz), []);

                    setError(sent ? null : "The answers were not sent.");
                } catch (failure) {
                    setError(message(failure));
                }
            })();
        };

        window.addEventListener("message", listener);

        return () => {
            window.removeEventListener("message", listener);
        };
    }, [session, files, onOpen]);

    return (
        <>
            <div className="border-edge-soft flex items-center gap-1 border-b p-2">
                <button
                    type="button"
                    title="Back to the lessons"
                    aria-label="Back to the lessons"
                    onClick={onBack}
                    className="rounded-control text-muted hover:bg-raised hover:text-ink flex size-7 shrink-0 items-center justify-center"
                >
                    <ArrowLeft className="size-4" />
                </button>
                <span className="text-interface text-ink min-w-0 flex-1 truncate">
                    {lesson.title}
                </span>
            </div>
            {error === null ? null : (
                <p role="alert" className="text-danger text-interface px-3 py-2">
                    {error}
                </p>
            )}
            <iframe
                ref={frame}
                title={`Lesson: ${lesson.title}`}
                sandbox="allow-scripts"
                src={lessonSrc(slug, lesson.file)}
                className="min-h-0 w-full flex-1 border-0"
            />
        </>
    );
}

function List({
    slug,
    items,
    onOpen,
}: {
    slug: string;
    items: Lesson[];
    onOpen: (file: string) => void;
}) {
    if (items.length === 0) {
        return (
            <p className="text-faint text-interface p-3">
                No lessons in {slug} yet. A lesson appears here once the agent writes it.
            </p>
        );
    }

    return (
        <ScrollArea className="min-h-0 flex-1">
            <ul className="flex flex-col p-1">
                {items.map((item) => (
                    <li key={item.file}>
                        <button
                            type="button"
                            onClick={() => {
                                onOpen(item.file);
                            }}
                            className="rounded-control text-interface text-ink hover:bg-raised flex w-full items-center gap-2 px-2 py-2 text-left max-[760px]:py-2.5"
                        >
                            <GraduationCap className="text-muted size-4 shrink-0" aria-hidden />
                            <span className="min-w-0 flex-1 truncate">{item.title}</span>
                        </button>
                    </li>
                ))}
            </ul>
        </ScrollArea>
    );
}

export function LessonsPanel({ session }: PanelProps) {
    const id = session?.id ?? null;
    const found = useLessons(id ?? 0, session?.revision ?? 0);
    const [open, setOpen] = useState<{ session: number; file: string } | null>(null);

    if (id === null) {
        return <p className="text-faint text-interface p-3">Open a session to see its lessons.</p>;
    }

    if (found === null) {
        return <p className="text-faint text-interface p-3">Loading lessons…</p>;
    }

    if (typeof found === "string") {
        return <p className="text-danger text-interface p-3">{found}</p>;
    }

    if (found.slug === null) {
        return (
            <p className="text-faint text-interface p-3">
                Lessons belong to a session started from a lesson card. This one is not one.
            </p>
        );
    }

    const lesson =
        open !== null && open.session === id
            ? found.lessons.find((item) => item.file === open.file)
            : undefined;

    return lesson === undefined ? (
        <div className="flex min-h-0 flex-1 flex-col">
            <List
                slug={found.slug}
                items={found.lessons}
                onOpen={(file) => {
                    setOpen({ session: id, file });
                }}
            />
        </div>
    ) : (
        <div className="flex min-h-0 flex-1 flex-col">
            <Viewer
                key={`${String(id)}/${lesson.file}`}
                session={id}
                slug={found.slug}
                lesson={lesson}
                files={found.lessons.map((item) => item.file)}
                onOpen={(file) => {
                    setOpen({ session: id, file });
                }}
                onBack={() => {
                    setOpen(null);
                }}
            />
        </div>
    );
}

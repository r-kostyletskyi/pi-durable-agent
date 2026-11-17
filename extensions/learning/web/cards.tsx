import { useEffect, useState } from "react";

import { Button } from "@/components/ui/button.tsx";
import { createSession, sendMessage } from "@/lib/api.ts";
import { callAction } from "@/sdk/actions.ts";
import type { AboveComposerProps } from "@/sdk/types.ts";

import { skip, start, type Suggestion, suggestions } from "../refs.ts";

const message = (failure: unknown) =>
    failure instanceof Error ? failure.message : String(failure);

// A suggestion is made by the agent while it works, so the parent never changes when one arrives.
// The server says so through `revision` whenever it adds or removes one.
function usePending(
    session: number | null,
    revision: number,
): [Suggestion[], (id: string) => void] {
    const [found, setFound] = useState<{ session: number; items: Suggestion[] } | null>(null);

    useEffect(() => {
        if (session === null) {
            return undefined;
        }

        let alive = true;

        void (async () => {
            let items: Suggestion[] = [];

            try {
                ({ suggestions: items } = await callAction(suggestions, undefined, session));
            } catch {
                items = [];
            }

            if (alive) {
                setFound({ session, items });
            }
        })();

        return () => {
            alive = false;
        };
        // oxlint-disable-next-line react/exhaustive-effect-dependencies -- the revision only says "ask again"
    }, [session, revision]);

    const items = found !== null && found.session === session ? found.items : [];

    const drop = (id: string): void => {
        setFound((current) =>
            current === null
                ? null
                : { ...current, items: current.items.filter((item) => item.id !== id) },
        );
    };

    return [items, drop];
}

function Card({
    suggestion,
    busy,
    onStart,
    onSkip,
}: {
    suggestion: Suggestion;
    busy: boolean;
    onStart: () => void;
    onSkip: () => void;
}) {
    return (
        <li className="rounded-control border-edge-soft bg-panel flex flex-wrap items-center gap-x-3 gap-y-2 border px-3 py-2">
            <div className="min-w-0 flex-1 basis-40">
                <p className="text-ink text-sidebar truncate font-medium">
                    Lesson: {suggestion.subtopic}
                </p>
                <p className="text-muted text-meta truncate">{suggestion.topic}</p>
            </div>
            <div className="flex shrink-0 gap-1.5">
                <Button
                    disabled={busy}
                    aria-label={`Start the lesson: ${suggestion.subtopic}`}
                    onClick={onStart}
                    className="text-sidebar py-1 max-[760px]:py-2"
                >
                    Start
                </Button>
                <Button
                    variant="ghost"
                    disabled={busy}
                    aria-label={`Skip the lesson: ${suggestion.subtopic}`}
                    onClick={onSkip}
                    className="text-sidebar py-1 max-[760px]:py-2"
                >
                    Skip
                </Button>
            </div>
        </li>
    );
}

/** The lessons the agent offered while it worked on this session: one card each, nothing when there are none. */
export function Suggestions({ session, openSession }: AboveComposerProps) {
    const id = session?.id ?? null;
    const [items, drop] = usePending(id, session?.revision ?? 0);
    const [working, setWorking] = useState<ReadonlySet<string>>(new Set());
    const [error, setError] = useState<string | null>(null);

    const mark = (suggestion: string, on: boolean): void => {
        setWorking((current) => {
            const next = new Set(current);

            if (on) {
                next.add(suggestion);
            } else {
                next.delete(suggestion);
            }

            return next;
        });
    };

    // The server removes the suggestion and makes the folder; the lesson session opens with the
    // prompt it returned as its first message.
    const begin = async (suggestion: Suggestion): Promise<void> => {
        if (id === null) {
            return;
        }

        mark(suggestion.id, true);
        setError(null);

        try {
            const { cwd, prompt } = await callAction(start, { id: suggestion.id }, id);

            drop(suggestion.id);

            const created = await createSession(cwd);

            if (created === 0) {
                throw new Error("The lesson session could not be created.");
            }

            if (!(await sendMessage(created, prompt, []))) {
                throw new Error("The lesson prompt was not sent.");
            }

            openSession(created);
        } catch (failure) {
            setError(message(failure));
        } finally {
            mark(suggestion.id, false);
        }
    };

    const leave = async (suggestion: Suggestion): Promise<void> => {
        if (id === null) {
            return;
        }

        mark(suggestion.id, true);
        setError(null);

        try {
            await callAction(skip, { id: suggestion.id }, id);
            drop(suggestion.id);
        } catch (failure) {
            setError(message(failure));
        } finally {
            mark(suggestion.id, false);
        }
    };

    if (items.length === 0 && error === null) {
        return null;
    }

    return (
        <section aria-label="Suggested lessons" className="shrink-0 px-1.5 py-0.5">
            {error === null ? null : (
                <p role="alert" className="text-danger text-meta px-1 pb-1">
                    {error}
                </p>
            )}
            <ul className="flex flex-col gap-1.5">
                {items.map((suggestion) => (
                    <Card
                        key={suggestion.id}
                        suggestion={suggestion}
                        busy={working.has(suggestion.id)}
                        onStart={() => {
                            void begin(suggestion);
                        }}
                        onSkip={() => {
                            void leave(suggestion);
                        }}
                    />
                ))}
            </ul>
        </section>
    );
}

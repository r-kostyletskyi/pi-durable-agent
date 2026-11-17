import { type KeyboardEvent, type RefObject, useEffect, useMemo, useState } from "react";

import { listProjectFiles, listSkills, type SkillInfo } from "@/lib/api.ts";
import { composerDraft, setComposerDraft, subscribeSkillPicker } from "@/sdk/composer.ts";

import { type Candidate, matchingFiles, slashCandidates } from "./candidate.ts";
import { listClosed, wholePick } from "./pick-rules.ts";
import { afterEdit, opening, pickerFilter, pickerText, placeSkill } from "./skill-picker.ts";
import { slashTrigger } from "./slash-trigger.ts";

export function useCompletion({
    sessionId,
    text,
    field,
    instantOk,
    onNewSession,
    onToggleMenu,
}: {
    sessionId: string;
    text: string;
    field: RefObject<HTMLTextAreaElement | null>;
    /** Nothing is attached or quoted, so a command with no arguments may run at once. */
    instantOk: boolean;
    onNewSession: () => void;
    onToggleMenu: () => void;
}) {
    const [skills, setSkills] = useState<SkillInfo[]>([]);
    const [projectFiles, setProjectFiles] = useState<string[]>([]);
    const [caret, setCaret] = useState(0);
    const [marked, setMarked] = useState(0);
    // The list closes on Escape, or on the text a pick left, and opens again when the text changes.
    const [dismissed, setDismissed] = useState<string | null>(null);
    // The draft the skill picker was opened over; while set, the box holds `/` + a filter + that draft.
    const [original, setOriginal] = useState<string | null>(null);
    const filter = original === null ? undefined : pickerFilter(text, original);
    const picking = original !== null && filter !== undefined;

    useEffect(
        () =>
            subscribeSkillPicker((asked) => {
                if (asked !== sessionId) {
                    return;
                }

                const draft = composerDraft(sessionId);
                const what = opening(draft);

                if (what.kind === "slash") {
                    setOriginal(null);
                    setDismissed(null);
                    setComposerDraft(sessionId, "/");
                } else if (what.kind === "again") {
                    setOriginal(null);
                    setDismissed(null);
                } else {
                    setOriginal(what.text);
                    setComposerDraft(sessionId, pickerText(what.text));
                }
            }),
        [sessionId],
    );

    // The picker's filter is typed right after the `/`: put the caret there when the picker opens.
    useEffect(() => {
        if (original !== null) {
            field.current?.setSelectionRange(1, 1);
        }
    }, [original, field]);

    useEffect(() => {
        void listSkills(Number(sessionId)).then(setSkills);
        void listProjectFiles(Number(sessionId)).then(setProjectFiles);
    }, [sessionId]);

    // "/" or "/ne" (no space yet) asks for a command or a skill, the closest name first. A picked command is
    // inserted without a trailing space, so the pick closes the list itself. A "/" at the caret in a longer
    // draft asks for nothing; the skill picker (skill-picker.ts) is opened by openSkillPicker.
    const typed = picking ? filter : slashTrigger(text);
    // "@" at the start of a word, wherever the caret is in the text, asks for a file of the folder.
    const mention = typed === undefined ? /(^|\s)@([^\s@]*)$/.exec(text.slice(0, caret)) : null;
    const mentioned = mention?.[2];
    const fileMatches = useMemo(
        (): string[] => matchingFiles(projectFiles, mentioned),
        [projectFiles, mentioned],
    );
    const mentionAt = caret - (mentioned?.length ?? 0) - 1;
    const fileCandidates: Candidate[] =
        mentioned === undefined || listClosed(text, dismissed)
            ? []
            : fileMatches.map((path): Candidate => {
                  const slash = path.lastIndexOf("/");

                  return {
                      label: path.slice(slash + 1),
                      description: slash < 0 ? "" : path.slice(0, slash),
                      insert: `@${path} `,
                      replace: [mentionAt, caret],
                  };
              });
    const matches: Candidate[] =
        typed === undefined || (!picking && listClosed(text, dismissed))
            ? fileCandidates
            : slashCandidates(typed, skills, picking);
    const place = (next: string, end: number): void => {
        setComposerDraft(sessionId, next);
        setCaret(end);
        requestAnimationFrame(() => {
            field.current?.setSelectionRange(end, end);
        });
    };
    /** Leaves the picker and gives the box its original draft back, exactly. */
    const leavePicker = (): void => {
        if (original === null) {
            return;
        }

        setOriginal(null);

        if (picking) {
            setComposerDraft(sessionId, original);
        }
    };
    const pick = (candidate: Candidate): void => {
        if (picking) {
            const placed = placeSkill(original, candidate.insert);

            setOriginal(null);
            place(placed.text, placed.caret);

            return;
        }

        if (candidate.replace !== undefined) {
            const [from, to] = candidate.replace;

            place(
                text.slice(0, from) + candidate.insert + text.slice(to),
                from + candidate.insert.length,
            );

            return;
        }

        const picked = wholePick(candidate, instantOk);

        if ("run" in picked) {
            setComposerDraft(sessionId, "");

            if (picked.run === "new") {
                onNewSession();
            } else {
                onToggleMenu();
            }

            return;
        }

        setComposerDraft(sessionId, picked.text);
        setDismissed(picked.dismissed);
    };

    /** An edit of the box's text: while the picker is open, one that breaks it gives the original draft back. */
    const edited = (value: string): string => {
        if (!picking) {
            setOriginal(null);

            return value;
        }

        if (pickerFilter(value, original) !== undefined) {
            return value;
        }

        setOriginal(null);

        return afterEdit(value, original);
    };

    /** Answers whether the key was the list's. */
    const handleKey = (event: KeyboardEvent<HTMLTextAreaElement>): boolean => {
        const chosen = matches[Math.min(marked, matches.length - 1)];

        if (picking && !event.nativeEvent.isComposing) {
            // The box holds `/ …`: it is never sent, so Enter with nothing to pick does nothing.
            if (event.key === "Escape") {
                event.preventDefault();
                leavePicker();

                return true;
            }

            if (event.key === "Tab" || (event.key === "Enter" && !event.shiftKey)) {
                event.preventDefault();

                if (chosen !== undefined) {
                    pick(chosen);
                }

                return true;
            }
        }

        if (chosen !== undefined && !event.nativeEvent.isComposing) {
            if (event.key === "ArrowDown" || event.key === "ArrowUp") {
                event.preventDefault();
                setMarked(
                    (marked + (event.key === "ArrowDown" ? 1 : -1) + matches.length) %
                        matches.length,
                );

                return true;
            }

            if (event.key === "Tab" || (event.key === "Enter" && !event.shiftKey)) {
                event.preventDefault();
                pick(chosen);

                return true;
            }

            if (event.key === "Escape") {
                setDismissed(text);

                return true;
            }
        }

        return false;
    };

    return { matches, marked, setMarked, setCaret, pick, handleKey, picking, leavePicker, edited };
}

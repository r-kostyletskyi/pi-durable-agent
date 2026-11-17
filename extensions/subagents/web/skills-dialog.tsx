import { useEffect, useId, useState } from "react";

import { Button } from "@/components/ui/button";
import {
    Dialog,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
} from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { ScrollArea } from "@/components/ui/scroll-area";
import { callAction } from "@/sdk/actions.ts";

import { skillNames, type SkillName } from "../refs.ts";

/** Below this many skills the list is short enough to scan without a filter. */
const FILTER_ABOVE = 8;

type Props = {
    profile: string;
    /** The skills the profile names now; null: it names none, so it lists every skill. */
    current: string[] | null;
    onSave: (skills: string[]) => void;
    onClose: () => void;
};

/**
 * The skills a profile lists, one checkbox per skill the session's folder has; a profile without a
 * `skills:` line starts with all of them ticked. OK writes the ticked ones in the order the list
 * shows them, or `none` when nothing is ticked; Cancel and Close discard. Names the profile has
 * but the folder lacks stay in the list, ticked, so they can be seen and removed.
 */
export function SkillsDialog({ profile, current, onSave, onClose }: Props) {
    const [available, setAvailable] = useState<SkillName[] | null>(null);
    const [error, setError] = useState<string | null>(null);
    const [chosen, setChosen] = useState<string[]>(current ?? []);
    const [query, setQuery] = useState("");
    const filterId = useId();
    const listId = useId();

    useEffect(() => {
        let alive = true;

        void (async () => {
            try {
                const found = await callAction(skillNames, undefined, null);

                if (alive) {
                    setAvailable(found);

                    if (current === null) {
                        setChosen(found.map((skill) => skill.name));
                    }
                }
            } catch (cause) {
                if (alive) {
                    setError(cause instanceof Error ? cause.message : "Could not read the skills");
                }
            }
        })();

        return () => {
            alive = false;
        };
    }, [current]);

    const known = new Set((available ?? []).map((skill) => skill.name));
    const rows: SkillName[] = [
        ...(available ?? []),
        ...(current ?? [])
            .filter((name) => available !== null && !known.has(name))
            .map((name) => ({ name, description: "Not found in this folder." })),
    ];
    const needle = query.trim().toLowerCase();
    const shown = rows.filter(
        (skill) =>
            needle === "" ||
            skill.name.toLowerCase().includes(needle) ||
            skill.description.toLowerCase().includes(needle),
    );

    const toggle = (name: string, on: boolean): void => {
        setChosen((before) =>
            on
                ? [...before.filter((each) => each !== name), name]
                : before.filter((each) => each !== name),
        );
    };

    return (
        <Dialog
            open
            onOpenChange={(open) => {
                if (!open) {
                    onClose();
                }
            }}
        >
            <DialogContent className="bg-panel sm:h-[min(32rem,80dvh)]">
                <DialogHeader>
                    <DialogTitle>Skills of {profile}</DialogTitle>
                    <DialogDescription>
                        Agents started from this profile list the ticked skills, and read one when
                        it applies. Nothing ticked lists none.
                    </DialogDescription>
                </DialogHeader>

                {rows.length > FILTER_ABOVE ? (
                    <div className="border-edge-soft border-b px-3 py-2">
                        <label htmlFor={filterId} className="sr-only">
                            Filter skills
                        </label>
                        <Input
                            id={filterId}
                            value={query}
                            onChange={(event) => {
                                setQuery(event.target.value);
                            }}
                            placeholder="Filter skills"
                        />
                    </div>
                ) : null}

                <ScrollArea className="min-h-0 flex-1">
                    <div className="text-meta flex flex-col gap-0.5 px-1.5 py-1.5">
                        {error === null ? null : (
                            <p role="alert" className="text-danger px-1.5 break-words">
                                {error}
                            </p>
                        )}
                        {available === null && error === null ? (
                            <p className="text-faint px-1.5">Loading…</p>
                        ) : null}
                        {available !== null && rows.length === 0 ? (
                            <p className="text-faint px-1.5">No skills in this folder.</p>
                        ) : null}
                        {available !== null && rows.length > 0 && shown.length === 0 ? (
                            <p className="text-faint px-1.5">No skill matches.</p>
                        ) : null}

                        {shown.map((skill) => {
                            const id = `${listId}-${skill.name}`;

                            return (
                                <div
                                    key={skill.name}
                                    className="rounded-control hover:bg-raised flex items-start gap-2.5 px-1.5 py-1.5"
                                >
                                    <input
                                        id={id}
                                        type="checkbox"
                                        className="accent-accent mt-0.5 size-4 shrink-0"
                                        aria-describedby={`${id}-description`}
                                        checked={chosen.includes(skill.name)}
                                        onChange={(event) => {
                                            toggle(skill.name, event.target.checked);
                                        }}
                                    />
                                    <div className="min-w-0">
                                        <label
                                            htmlFor={id}
                                            className="text-ink text-interface block cursor-pointer font-mono break-all"
                                        >
                                            {skill.name}
                                        </label>
                                        <span
                                            id={`${id}-description`}
                                            className="text-muted block truncate"
                                        >
                                            {skill.description}
                                        </span>
                                    </div>
                                </div>
                            );
                        })}
                    </div>
                </ScrollArea>

                <DialogFooter className="border-edge-soft border-t">
                    <Button variant="ghost" onClick={onClose}>
                        Cancel
                    </Button>
                    <Button
                        disabled={available === null}
                        onClick={() => {
                            onSave(chosen);
                            onClose();
                        }}
                    >
                        OK
                    </Button>
                </DialogFooter>
            </DialogContent>
        </Dialog>
    );
}

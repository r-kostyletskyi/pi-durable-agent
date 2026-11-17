import { useState } from "react";

import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Tabs, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { appendComposerDraft } from "@/sdk/composer.ts";

import { isMode } from "../refs.ts";
import type { SkillMode, SkillRow } from "../refs.ts";

/** Off is `manual`: the skill is not offered, and `/skill:name` is the only way in. */
const CHOICES: readonly { mode: SkillMode; label: string; hint: string }[] = [
    { mode: "manual", label: "Off", hint: "Only with /skill:name" },
    { mode: "auto", label: "Auto", hint: "Listed in the prompt; the model decides" },
    { mode: "always", label: "Always", hint: "The whole skill is in the system prompt" },
];

export function Row({
    skill,
    saving,
    session,
    onMode,
}: {
    skill: SkillRow;
    saving: boolean;
    session: number | null;
    onMode: (mode: SkillMode) => void;
}) {
    const [open, setOpen] = useState(false);
    const changed = skill.mode !== skill.defaultMode;

    return (
        <li className="border-edge-soft rounded-card flex flex-col gap-2 border p-2">
            <div className="flex items-center gap-2">
                <span className="text-ink min-w-0 flex-1 font-mono break-all">{skill.name}</span>
                <Badge title={skill.filePath}>{skill.source}</Badge>
            </div>

            <button
                type="button"
                aria-expanded={open}
                onClick={() => {
                    setOpen(!open);
                }}
                className={`text-meta text-muted focus-visible:ring-accent rounded-control text-left break-words outline-none focus-visible:ring-2 ${open ? "" : "line-clamp-2"}`}
            >
                {skill.description}
            </button>

            <div className="flex flex-wrap items-center gap-x-3 gap-y-2">
                <Tabs
                    value={skill.mode}
                    onValueChange={(value) => {
                        if (isMode(value)) {
                            onMode(value);
                        }
                    }}
                >
                    <TabsList aria-label={`How ${skill.name} is offered`}>
                        {CHOICES.map((choice) => (
                            <TabsTrigger
                                key={choice.mode}
                                value={choice.mode}
                                title={choice.hint}
                                disabled={saving}
                                className="text-meta px-3"
                            >
                                {choice.label}
                            </TabsTrigger>
                        ))}
                    </TabsList>
                </Tabs>

                {changed ? (
                    <>
                        <span className="text-meta text-faint">changed</span>
                        <Button
                            variant="ghost"
                            className="text-meta px-2 py-1"
                            disabled={saving}
                            aria-label={`Reset ${skill.name} to its default`}
                            onClick={() => {
                                onMode(skill.defaultMode);
                            }}
                        >
                            Reset
                        </Button>
                    </>
                ) : null}

                <Button
                    variant="ghost"
                    className="text-meta ml-auto px-2 py-1"
                    disabled={session === null}
                    aria-label={`Use ${skill.name} in the next message`}
                    title="Adds /skill:name to the message box"
                    onClick={() => {
                        if (session !== null) {
                            appendComposerDraft(session, `/skill:${skill.name} `);
                        }
                    }}
                >
                    Use
                </Button>
            </div>
        </li>
    );
}

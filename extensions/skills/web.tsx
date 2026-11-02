import { useEffect, useState } from "react";

import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Tabs, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { callAction } from "@/sdk/actions.ts";
import { appendComposerDraft } from "@/sdk/composer.ts";
import type { SettingsProps, WebExtension } from "@/sdk/types.ts";

import { isMode, list, setMode } from "./refs.ts";
import type { SkillMode, SkillRow, SkillsView } from "./refs.ts";

/** Past this many skills a filter box is worth its row. */
const FILTER_FROM = 9;

/** Off is `manual`: the skill is not offered, and `/skill:name` is the only way in. */
const CHOICES: readonly { mode: SkillMode; label: string; hint: string }[] = [
    { mode: "manual", label: "Off", hint: "Only with /skill:name" },
    { mode: "auto", label: "Auto", hint: "Listed in the prompt; the model decides" },
    { mode: "always", label: "Always", hint: "The whole skill is in the system prompt" },
];

function message(cause: unknown, fallback: string): string {
    return cause instanceof Error ? cause.message : fallback;
}

/** The session's skills, loaded when the subsection opens and again when the session changes (the server reads the folder from the session). */
function useView(session: SettingsProps["session"]) {
    const [view, setView] = useState<SkillsView | null>(null);
    const [error, setError] = useState<string | null>(null);
    const id = session?.id ?? null;

    useEffect(() => {
        let alive = true;

        void (async () => {
            try {
                const found = await callAction(list, undefined, id);

                if (alive) {
                    setView(found);
                    setError(null);
                }
            } catch (cause) {
                if (alive) {
                    setError(message(cause, "Could not read the skills"));
                }
            }
        })();

        return () => {
            alive = false;
        };
    }, [id]);

    return { view, setView, error, setError, id };
}

function Pending({ error }: { error: string | null }) {
    return error === null ? (
        <p className="text-meta text-faint">Loading…</p>
    ) : (
        <p role="alert" className="text-meta text-danger break-words">
            {error}
        </p>
    );
}

function Row({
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

/**
 * Global skills are the owner's own, in every project (`~/.agents/skills`, `~/.pi/agent/skills`);
 * project skills come with the session's folder (`<cwd>/.agents/skills`, `<cwd>/.pi/skills`).
 */
type Scope = "global" | "project";

function GlobalSkills(props: SettingsProps) {
    return <Installed {...props} scope="global" />;
}

function ProjectSkills(props: SettingsProps) {
    return <Installed {...props} scope="project" />;
}

function Installed({ session, scope }: SettingsProps & { scope: Scope }) {
    const { view: all, setView, error, setError, id } = useView(session);
    const view =
        all === null
            ? null
            : {
                  ...all,
                  skills: all.skills.filter(
                      (skill) => (skill.source === "project") === (scope === "project"),
                  ),
              };
    const [saving, setSaving] = useState<string | null>(null);
    const [filter, setFilter] = useState("");

    if (view === null) {
        return <Pending error={error} />;
    }

    const choose = async (name: string, mode: SkillMode): Promise<void> => {
        setSaving(name);

        try {
            setView(await callAction(setMode, { name, mode }, id));
            setError(null);
        } catch (cause) {
            setError(message(cause, "Could not save the mode"));
        } finally {
            setSaving(null);
        }
    };

    const needle = filter.trim().toLowerCase();
    const shown = view.skills.filter(
        (skill) =>
            needle === "" ||
            skill.name.toLowerCase().includes(needle) ||
            skill.description.toLowerCase().includes(needle),
    );

    return (
        <div className="text-meta flex flex-col gap-3">
            <p className="text-faint">
                {scope === "global"
                    ? "Your own skills, in every project."
                    : `Skills that come with ${session?.cwd ?? "this session's folder"}.`}{" "}
                Off: only with <span className="font-mono">/skill:name</span>. Auto: listed for the
                model to pick. Always: the whole skill is in every request.
            </p>

            {view.skills.length >= FILTER_FROM ? (
                <Input
                    type="search"
                    value={filter}
                    placeholder="Filter skills"
                    aria-label="Filter skills"
                    onChange={(event) => {
                        setFilter(event.target.value);
                    }}
                />
            ) : null}

            {error === null ? null : (
                <p role="alert" className="text-danger break-words">
                    {error}
                </p>
            )}

            {view.skills.length === 0 ? (
                <p className="text-faint">
                    {scope === "global"
                        ? "No skills in ~/.agents/skills or ~/.pi/agent/skills."
                        : "No skills in this folder's .agents/skills or .pi/skills."}
                </p>
            ) : shown.length === 0 ? (
                <p className="text-faint">No skill matches.</p>
            ) : (
                <ul className="flex flex-col gap-2">
                    {shown.map((skill) => (
                        <Row
                            key={skill.filePath}
                            skill={skill}
                            saving={saving === skill.name}
                            session={id}
                            onMode={(mode) => {
                                void choose(skill.name, mode);
                            }}
                        />
                    ))}
                </ul>
            )}
        </div>
    );
}

function Problems({ session }: SettingsProps) {
    const { view, error } = useView(session);

    if (view === null) {
        return <Pending error={error} />;
    }

    if (view.problems.length === 0) {
        return <p className="text-meta text-faint">No problems.</p>;
    }

    return (
        <ul className="text-meta flex flex-col gap-2">
            {view.problems.map((problem, index) => (
                // Problems have no identity beyond their place in the list Pi returned.
                <li
                    key={`${problem.message}:${problem.path ?? ""}:${String(index)}`}
                    className="border-edge-soft rounded-card flex flex-col gap-1 border p-2"
                >
                    <span className="text-warn">{problem.kind}</span>
                    <span className="text-ink break-words">{problem.message}</span>
                    {problem.path === undefined ? null : (
                        <span className="text-faint font-mono break-all">{problem.path}</span>
                    )}
                </li>
            ))}
        </ul>
    );
}

export default {
    settings: [
        {
            id: "skills",
            title: "Skills",
            group: "agent",
            subsections: [
                { id: "global", title: "Global", component: GlobalSkills },
                { id: "project", title: "Project", component: ProjectSkills },
                { id: "problems", title: "Problems", component: Problems },
            ],
        },
    ],
} satisfies WebExtension;

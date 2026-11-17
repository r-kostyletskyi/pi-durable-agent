import { useState } from "react";

import { Input } from "@/components/ui/input";
import { callAction } from "@/sdk/actions.ts";
import type { SettingsProps } from "@/sdk/types.ts";

import { setMode } from "../refs.ts";
import type { SkillMode } from "../refs.ts";
import { message } from "./message.ts";
import { Pending } from "./pending.tsx";
import { Row } from "./skill-row.tsx";
import { useView } from "./use-view.ts";

/** Past this many skills a filter box is worth its row. */
const FILTER_FROM = 9;

/**
 * Global skills are the owner's own, in every project (`~/.agents/skills`, `~/.pi/agent/skills`);
 * project skills come with the session's folder (`<cwd>/.agents/skills`, `<cwd>/.pi/skills`).
 */
export type Scope = "global" | "project";

export function Installed({ session, scope }: SettingsProps & { scope: Scope }) {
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

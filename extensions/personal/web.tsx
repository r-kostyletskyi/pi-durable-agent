import { Plus, X } from "lucide-react";
import { useEffect, useState } from "react";

import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Switch } from "@/components/ui/switch";
import { callAction } from "@/sdk/actions.ts";
import type { SettingsProps, WebExtension } from "@/sdk/types.ts";

import {
    DEFAULT_GUIDANCE,
    getConfig,
    localDate,
    setConfig,
    statusOf,
    type PdpStatus,
    type PdpTopic,
    type PersonalConfig,
} from "./refs.ts";

const FIELD =
    "rounded-control border-edge bg-sunken text-ink text-interface placeholder:text-faint focus-visible:ring-accent w-full min-w-0 border px-2 py-1 outline-none focus-visible:ring-2";

const TONES: Record<PdpStatus, string> = {
    done: "text-ok",
    overdue: "text-danger",
    "due soon": "text-warn",
    planned: "text-faint",
};

function message(cause: unknown, fallback: string): string {
    return cause instanceof Error ? cause.message : fallback;
}

function Personal(_props: SettingsProps) {
    const [saved, setSaved] = useState<PersonalConfig | null>(null);
    const [draft, setDraft] = useState<PersonalConfig | null>(null);
    const [error, setError] = useState<string | null>(null);
    const [saving, setSaving] = useState(false);
    // One key per topic, in the topics' order: a row keeps its inputs when one before it goes.
    const [keys, setKeys] = useState<number[]>([]);
    const [today] = useState(() => localDate(new Date()));

    useEffect(() => {
        let alive = true;

        void (async () => {
            try {
                const found = await callAction(getConfig, undefined, null);

                if (alive) {
                    setSaved(found);
                    setDraft(found);
                    setKeys(found.pdp.topics.map((_topic, index) => index));
                    setError(null);
                }
            } catch (cause) {
                if (alive) {
                    setError(message(cause, "Could not read the settings"));
                }
            }
        })();

        return () => {
            alive = false;
        };
    }, []);

    if (draft === null || saved === null) {
        return error === null ? (
            <p className="text-meta text-faint">Loading…</p>
        ) : (
            <p role="alert" className="text-meta text-danger break-words">
                {error}
            </p>
        );
    }

    const changed = JSON.stringify(draft) !== JSON.stringify(saved);

    const patchPdp = (patch: Partial<PersonalConfig["pdp"]>): void => {
        setDraft({ ...draft, pdp: { ...draft.pdp, ...patch } });
    };
    const patchTopic = (index: number, patch: Partial<PdpTopic>): void => {
        patchPdp({
            topics: draft.pdp.topics.map((each, at) =>
                at === index ? { ...each, ...patch } : each,
            ),
        });
    };

    const save = async (): Promise<void> => {
        setSaving(true);

        try {
            const stored = await callAction(setConfig, draft, null);

            setSaved(stored);
            setDraft(stored);
            setKeys(stored.pdp.topics.map((_topic, index) => index));
            setError(null);
        } catch (cause) {
            setError(message(cause, "Could not save the settings"));
        } finally {
            setSaving(false);
        }
    };

    return (
        <div className="text-meta flex flex-col gap-4">
            <label className="flex flex-col gap-1">
                <span className="text-ink text-interface">Instructions</span>
                <span className="text-faint">
                    Markdown. Added to the system prompt of every top-level session, not to
                    subagents.
                </span>
                <textarea
                    value={draft.instructions}
                    onChange={(event) => {
                        setDraft({ ...draft, instructions: event.target.value });
                    }}
                    rows={8}
                    className={`${FIELD} resize-y font-mono`}
                />
            </label>

            <section className="border-edge-soft flex flex-col gap-3 border-t pt-3">
                <div className="flex items-center justify-between gap-3">
                    <span id="personal-pdp-title" className="text-ink text-interface">
                        Personal development plan
                    </span>
                    <Switch
                        checked={draft.pdp.enabled}
                        onCheckedChange={(enabled) => {
                            patchPdp({ enabled });
                        }}
                        aria-labelledby="personal-pdp-title"
                    />
                </div>

                {draft.pdp.enabled ? (
                    <>
                        <label className="flex flex-col gap-1">
                            <span className="text-faint">
                                Guidance: how the agent treats these topics
                            </span>
                            <textarea
                                value={draft.pdp.guidance}
                                onChange={(event) => {
                                    patchPdp({ guidance: event.target.value });
                                }}
                                rows={6}
                                className={`${FIELD} resize-y`}
                            />
                        </label>
                        <div>
                            <Button
                                variant="ghost"
                                className="text-meta px-2 py-1"
                                disabled={draft.pdp.guidance === DEFAULT_GUIDANCE}
                                onClick={() => {
                                    patchPdp({ guidance: DEFAULT_GUIDANCE });
                                }}
                            >
                                Reset to default
                            </Button>
                        </div>

                        <ul className="flex flex-col gap-2">
                            {draft.pdp.topics.map((each, index) => {
                                const number = String(index + 1);
                                const status = statusOf(each, today);

                                return (
                                    // A topic has no identity beyond its place in the list.
                                    <li
                                        key={keys[index] ?? index}
                                        className="border-edge-soft rounded-card flex flex-col gap-2 border p-2"
                                    >
                                        <div className="flex items-center gap-2">
                                            <Input
                                                type="text"
                                                value={each.topic}
                                                placeholder="Topic"
                                                aria-label={`Topic ${number}`}
                                                onChange={(event) => {
                                                    patchTopic(index, {
                                                        topic: event.target.value,
                                                    });
                                                }}
                                            />
                                            <Button
                                                variant="ghost"
                                                className="size-8 shrink-0 p-0"
                                                aria-label={`Remove topic ${number}`}
                                                onClick={() => {
                                                    setKeys(
                                                        keys.filter((_key, at) => at !== index),
                                                    );
                                                    patchPdp({
                                                        topics: draft.pdp.topics.filter(
                                                            (_topic, at) => at !== index,
                                                        ),
                                                    });
                                                }}
                                            >
                                                <X aria-hidden="true" className="size-4" />
                                            </Button>
                                        </div>
                                        <div className="flex flex-wrap items-center gap-x-3 gap-y-2">
                                            <Input
                                                type="date"
                                                value={each.deadline}
                                                aria-label={`Deadline for topic ${number}`}
                                                className="w-auto"
                                                onChange={(event) => {
                                                    patchTopic(index, {
                                                        deadline: event.target.value,
                                                    });
                                                }}
                                            />
                                            <label className="text-muted flex items-center gap-1.5">
                                                <input
                                                    type="checkbox"
                                                    checked={each.done}
                                                    onChange={(event) => {
                                                        patchTopic(index, {
                                                            done: event.target.checked,
                                                        });
                                                    }}
                                                    className="accent-accent size-4"
                                                />
                                                Done
                                            </label>
                                            <span className={`${TONES[status]} ml-auto`}>
                                                {status}
                                            </span>
                                        </div>
                                    </li>
                                );
                            })}
                        </ul>

                        <div>
                            <Button
                                variant="ghost"
                                className="text-meta px-2 py-1"
                                onClick={() => {
                                    setKeys([...keys, Math.max(-1, ...keys) + 1]);
                                    patchPdp({
                                        topics: [
                                            ...draft.pdp.topics,
                                            { topic: "", deadline: today, done: false },
                                        ],
                                    });
                                }}
                            >
                                <Plus aria-hidden="true" className="size-4" />
                                Add topic
                            </Button>
                        </div>
                    </>
                ) : (
                    <p className="text-faint">
                        Off: the plan, its guidance and its topics are kept but not sent to the
                        agent.
                    </p>
                )}
            </section>

            {error === null ? null : (
                <p role="alert" className="text-danger break-words">
                    {error}
                </p>
            )}

            <div>
                <Button disabled={!changed || saving} onClick={() => void save()}>
                    {saving ? "Saving…" : "Save"}
                </Button>
            </div>
        </div>
    );
}

export default {
    settings: [{ id: "personal", title: "Personal", group: "agent", component: Personal }],
} satisfies WebExtension;

import { Plus, X } from "lucide-react";
import { useId, useState } from "react";

import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Switch } from "@/components/ui/switch";
import type { SettingsProps } from "@/sdk/types.ts";

import {
    DEFAULT_GUIDANCE,
    localDate,
    statusOf,
    type PdpStatus,
    type PdpTopic,
    type PersonalConfig,
} from "../refs.ts";
import { FIELD } from "./field.ts";
import { Pending } from "./pending.tsx";
import { SaveBar } from "./save-bar.tsx";
import type { Part } from "./use-part.ts";
import { usePart } from "./use-part.ts";

const TONES: Record<PdpStatus, string> = {
    done: "text-ok",
    overdue: "text-danger",
    "due soon": "text-warn",
    planned: "text-faint",
};

const PDP: Part<PersonalConfig["pdp"]> = {
    pick: (config) => config.pdp,
    merge: (config, pdp) => ({ ...config, pdp }),
};

export function LearningPlan(_props: SettingsProps) {
    const { saved, draft, setDraft, error, saving, changed, save } = usePart(PDP);
    const labelId = useId();
    // One key per topic, in the topics' order: a row keeps its inputs when one before it goes.
    const [keys, setKeys] = useState<number[]>([]);
    const [keysFrom, setKeysFrom] = useState<typeof saved>(null);
    const [today] = useState(() => localDate(new Date()));

    // A load or a save brings new topics: number them again.
    if (saved !== keysFrom) {
        setKeysFrom(saved);
        setKeys(saved === null ? [] : saved.topics.map((_topic, index) => index));
    }

    if (draft === null) {
        return <Pending error={error} />;
    }

    const patchPdp = (patch: Partial<PersonalConfig["pdp"]>): void => {
        setDraft({ ...draft, ...patch });
    };
    const patchTopic = (index: number, patch: Partial<PdpTopic>): void => {
        patchPdp({
            topics: draft.topics.map((each, at) => (at === index ? { ...each, ...patch } : each)),
        });
    };

    return (
        <div className="text-meta flex flex-col gap-3">
            <div className="flex items-center justify-between gap-3">
                <span id={labelId} className="text-ink">
                    Send to the agent
                </span>
                <Switch
                    checked={draft.enabled}
                    onCheckedChange={(enabled) => {
                        patchPdp({ enabled });
                    }}
                    aria-labelledby={labelId}
                />
            </div>

            {draft.enabled ? (
                <>
                    <label className="flex flex-col gap-1">
                        <span className="text-faint">
                            Guidance: how the agent treats these topics
                        </span>
                        <textarea
                            value={draft.guidance}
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
                            disabled={draft.guidance === DEFAULT_GUIDANCE}
                            onClick={() => {
                                patchPdp({ guidance: DEFAULT_GUIDANCE });
                            }}
                        >
                            Reset to default
                        </Button>
                    </div>

                    <ul className="flex flex-col gap-2">
                        {draft.topics.map((each, index) => {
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
                                                setKeys(keys.filter((_key, at) => at !== index));
                                                patchPdp({
                                                    topics: draft.topics.filter(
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
                                        <span className={`${TONES[status]} ml-auto`}>{status}</span>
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
                                        ...draft.topics,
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
                    Off: the plan, its guidance and its topics are kept but not sent to the agent.
                </p>
            )}

            <SaveBar error={error} disabled={!changed} saving={saving} onSave={() => void save()} />
        </div>
    );
}

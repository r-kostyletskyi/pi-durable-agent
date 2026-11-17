import { useEffect, useState } from "react";

import { callAction } from "@/sdk/actions.ts";

import { getConfig, setConfig, type PersonalConfig } from "../refs.ts";

function message(cause: unknown, fallback: string): string {
    return cause instanceof Error ? cause.message : fallback;
}

/** Which part of the config a subsection owns: what it reads from it, and how it writes only that part back. */
export type Part<T> = {
    pick: (config: PersonalConfig) => T;
    merge: (config: PersonalConfig, part: T) => PersonalConfig;
};

/**
 * One subsection's copy of its part of the config: loaded on mount, edited as a draft, saved on its
 * own. Saving reads the latest config first and replaces only this part, so a part saved from
 * another subsection since the load is not overwritten.
 */
export function usePart<T>(part: Part<T>) {
    const [saved, setSaved] = useState<T | null>(null);
    const [draft, setDraft] = useState<T | null>(null);
    const [error, setError] = useState<string | null>(null);
    const [saving, setSaving] = useState(false);

    useEffect(() => {
        let alive = true;

        void (async () => {
            try {
                const found = part.pick(await callAction(getConfig, undefined, null));

                if (alive) {
                    setSaved(found);
                    setDraft(found);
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
    }, [part]);

    const changed = JSON.stringify(draft) !== JSON.stringify(saved);

    const save = async (): Promise<void> => {
        if (draft === null) {
            return;
        }

        setSaving(true);

        try {
            const latest = await callAction(getConfig, undefined, null);
            const stored = part.pick(await callAction(setConfig, part.merge(latest, draft), null));

            setSaved(stored);
            setDraft(stored);
            setError(null);
        } catch (cause) {
            setError(message(cause, "Could not save the settings"));
        } finally {
            setSaving(false);
        }
    };

    return { saved, draft, setDraft, error, saving, changed, save };
}

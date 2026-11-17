import { useEffect, useState } from "react";

import { callAction } from "@/sdk/actions.ts";
import type { SettingsProps } from "@/sdk/types.ts";

import { list } from "../refs.ts";
import type { SkillsView } from "../refs.ts";
import { message } from "./message.ts";

/** The session's skills, loaded when the subsection opens and again when the session changes (the server reads the folder from the session). */
export function useView(session: SettingsProps["session"]) {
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

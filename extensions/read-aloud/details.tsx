/** What the Extensions dialog shows under Read aloud: the language the voice reads in. */

import { useEffect, useRef, useState } from "react";

import { Spinner } from "@/components/ui/spinner.tsx";
import { ToggleGroup, ToggleGroupItem } from "@/components/ui/toggle-group.tsx";
import { toast } from "@/lib/toast.ts";
import { callAction } from "@/sdk/actions.ts";
import type { ExtensionDetailsProps } from "@/sdk/types.ts";
import { DetailsNote } from "@/ui/details.tsx";

import { messageOf } from "../../shared/guards.ts";
import { isLanguage, type Language, LANGUAGES, saveSettings, settings } from "./refs.ts";

const LABELS: Record<Language, string> = { uk: "Ukrainian", en: "English" };

export default function Details({ enabled, installed }: ExtensionDetailsProps) {
    // Actions come from the server half, which is not there while the folder is off or failed.
    if (!enabled) {
        return <DetailsNote>Turn Read aloud on to choose its language.</DetailsNote>;
    }

    if (!installed) {
        return (
            <p className="text-meta text-muted">
                Read aloud did not load; the language is unavailable.
            </p>
        );
    }

    return <LanguagePicker />;
}

function LanguagePicker() {
    const [current, setCurrent] = useState<Language | undefined>();
    // Saves go out in order but their answers need not arrive in order: only the last may draw.
    const turn = useRef(0);

    useEffect(() => {
        let live = true;

        void (async () => {
            try {
                const found = await callAction(settings, undefined, null);

                if (live) {
                    setCurrent(found.language);
                }
            } catch (failure) {
                if (live) {
                    toast.error(messageOf(failure));
                }
            }
        })();

        return () => {
            live = false;
        };
    }, []);

    if (current === undefined) {
        return <Spinner className="text-faint" />;
    }

    const pick = async (language: Language): Promise<void> => {
        const before = current;
        const mine = ++turn.current;

        setCurrent(language);

        try {
            const answer = await callAction(saveSettings, { language }, null);

            if (mine === turn.current) {
                setCurrent(answer.language);
            }
        } catch (failure) {
            if (mine === turn.current) {
                setCurrent(before);
            }

            toast.error(messageOf(failure));
        }
    };

    return (
        <div className="flex flex-col gap-1">
            <span className="text-meta text-faint">Language</span>
            <ToggleGroup
                type="single"
                value={current}
                aria-label="Language"
                // A single group lets its pressed item be pressed off; a language always stays chosen.
                onValueChange={(value) => {
                    if (isLanguage(value)) {
                        void pick(value);
                    }
                }}
                className="bg-sunken flex self-start p-0.5"
            >
                {LANGUAGES.map((language) => (
                    <ToggleGroupItem key={language} value={language} className="px-2 py-1">
                        {LABELS[language]}
                    </ToggleGroupItem>
                ))}
            </ToggleGroup>
            <p className="text-meta text-muted">
                English words inside Ukrainian text are still read well in Ukrainian.
            </p>
        </div>
    );
}

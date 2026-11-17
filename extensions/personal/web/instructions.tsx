import type { SettingsProps } from "@/sdk/types.ts";

import { FIELD } from "./field.ts";
import { Pending } from "./pending.tsx";
import { SaveBar } from "./save-bar.tsx";
import type { Part } from "./use-part.ts";
import { usePart } from "./use-part.ts";

const INSTRUCTIONS: Part<string> = {
    pick: (config) => config.instructions,
    merge: (config, instructions) => ({ ...config, instructions }),
};

export function Instructions(_props: SettingsProps) {
    const { draft, setDraft, error, saving, changed, save } = usePart(INSTRUCTIONS);

    if (draft === null) {
        return <Pending error={error} />;
    }

    return (
        <div className="text-meta flex flex-col gap-3">
            <p className="text-faint">
                Markdown. Added to the system prompt of every top-level session, not to subagents.
            </p>
            <textarea
                value={draft}
                aria-label="Instructions"
                onChange={(event) => {
                    setDraft(event.target.value);
                }}
                rows={8}
                className={`${FIELD} resize-y font-mono`}
            />
            <SaveBar error={error} disabled={!changed} saving={saving} onSave={() => void save()} />
        </div>
    );
}

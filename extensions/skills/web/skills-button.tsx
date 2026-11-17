import { Sparkles } from "lucide-react";

import { Button } from "@/components/ui/button";
import { Hint } from "@/components/ui/tooltip";
import { openSkillPicker } from "@/sdk/composer.ts";
import type { ComposerProps } from "@/sdk/types.ts";

/**
 * Asks the composer to open its skill list, so skills are picked without remembering their names. Nothing is
 * listed here: the list and its picks are the composer's, and the button only asks.
 */
export function SkillsButton({ session }: ComposerProps) {
    return (
        <Hint label="Skills">
            <Button
                variant="ghost"
                size="icon"
                aria-label="Skills"
                disabled={session === null}
                // Keep focus in the textarea so the caret and the phone keyboard stay put.
                onMouseDown={(event) => {
                    event.preventDefault();
                }}
                onClick={() => {
                    if (session !== null) {
                        openSkillPicker(String(session.id));
                    }
                }}
            >
                <Sparkles className="size-4" />
            </Button>
        </Hint>
    );
}

import { RotateCw } from "lucide-react";

import { Badge } from "@/components/ui/badge";
import { Hint } from "@/components/ui/tooltip";
import { formatDuration } from "@/lib/format.ts";

import { Rule } from "./compaction/rule.tsx";
import { useNow } from "./use-now.ts";

/** The model's attempt failed and the run waits to try again: why, and how long until it does. */
export function RetryingMark({ at, error }: { at: number; error: string }) {
    const now = useNow(true);

    return (
        <div className="flex items-center gap-3">
            <Rule />
            <Hint label={error}>
                {/* Sans, unlike the badges that hold a value: this one holds a sentence. */}
                <Badge tone="warn" className="font-sans">
                    <RotateCw />
                    {now < at
                        ? `model failed, retrying in ${formatDuration(at - now)}`
                        : "retrying"}
                </Badge>
            </Hint>
            <Rule />
        </div>
    );
}

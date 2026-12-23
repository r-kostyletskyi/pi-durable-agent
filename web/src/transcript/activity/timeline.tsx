import type { ReactNode } from "react";

import { Separator } from "@/components/ui/separator";

/** Step lines on one rule: a group's steps, or the calls a script made. */
export function Timeline({ children }: { children: ReactNode }) {
    return (
        <div className="relative py-1.5">
            {/* 22px is where the marks' centres are, so the 1px rule runs through each of them. */}
            <Separator
                orientation="vertical"
                className="bg-edge absolute top-5 bottom-5 left-[22px]"
            />
            {children}
        </div>
    );
}

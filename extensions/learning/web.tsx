import { GraduationCap } from "lucide-react";

import type { WebExtension } from "@/sdk/types.ts";

import { Suggestions } from "./web/cards.tsx";
import { LessonsPanel } from "./web/panel.tsx";

export default {
    aboveComposer: [{ id: "suggestions", component: Suggestions }],
    panels: [
        {
            id: "lessons",
            title: "Lessons",
            icon: <GraduationCap className="size-4" />,
            component: LessonsPanel,
        },
    ],
} satisfies WebExtension;

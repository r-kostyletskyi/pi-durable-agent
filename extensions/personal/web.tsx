import type { WebExtension } from "@/sdk/types.ts";

import { Instructions } from "./web/instructions.tsx";
import { LearningPlan } from "./web/learning-plan.tsx";

export default {
    settings: [
        {
            id: "personal",
            title: "Personal",
            group: "agent",
            subsections: [
                { id: "instructions", title: "Instructions", component: Instructions },
                { id: "pdp", title: "Learning plan (PDP)", component: LearningPlan },
            ],
        },
    ],
} satisfies WebExtension;

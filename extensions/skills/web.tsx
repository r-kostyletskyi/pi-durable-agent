import type { WebExtension } from "@/sdk/types.ts";

import { GlobalSkills } from "./web/global-skills.tsx";
import { Problems } from "./web/problems.tsx";
import { ProjectSkills } from "./web/project-skills.tsx";

export default {
    settings: [
        {
            id: "skills",
            title: "Skills",
            group: "agent",
            subsections: [
                { id: "global", title: "Global", component: GlobalSkills },
                { id: "project", title: "Project", component: ProjectSkills },
                { id: "problems", title: "Problems", component: Problems },
            ],
        },
    ],
} satisfies WebExtension;

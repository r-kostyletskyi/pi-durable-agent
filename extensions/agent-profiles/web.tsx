import type { WebExtension } from "@/sdk/types.ts";

import { ProfilePicker } from "./web/profile-picker.tsx";
import { SourcesSection } from "./web/sources-section.tsx";

export default {
    composer: [{ id: "agent-profile", component: ProfilePicker }],
    settings: [{ id: "sources", title: "Agent profiles", component: SourcesSection }],
} satisfies WebExtension;

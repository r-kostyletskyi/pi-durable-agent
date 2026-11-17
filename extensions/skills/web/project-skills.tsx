import type { SettingsProps } from "@/sdk/types.ts";

import { Installed } from "./installed.tsx";

export function ProjectSkills(props: SettingsProps) {
    return <Installed {...props} scope="project" />;
}

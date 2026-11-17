import type { SettingsProps } from "@/sdk/types.ts";

import { Installed } from "./installed.tsx";

export function GlobalSkills(props: SettingsProps) {
    return <Installed {...props} scope="global" />;
}

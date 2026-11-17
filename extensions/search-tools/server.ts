/**
 * Search tools: `grep`, `find` and `ls`, read-only, under the names and parameters of Pi's own. The
 * core installs only `read`, `write`, `edit` and `bash`; an agent profile shared with the Pi CLI that
 * lists `tools: read, grep, find, ls` would lose three of them here, and a subagent's tools are cut
 * to its parent's. Installing them lets that profile work unchanged in both.
 */

import { defineExtension } from "@earendil-works/pi-durable";

import type { Host } from "../../server/sdk.ts";
import { searchTools } from "./server/tools.ts";

export const meta = {
    title: "Search tools",
    description: "Read-only grep, find and ls, named as in Pi, so shared agent profiles work.",
};

export default function searchToolsExtension(host: Host) {
    return defineExtension({ name: host.name, tools: searchTools(host) });
}

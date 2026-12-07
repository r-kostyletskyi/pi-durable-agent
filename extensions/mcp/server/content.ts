import { randomUUID } from "node:crypto";
import { mkdir, writeFile } from "node:fs/promises";
import { join } from "node:path";

import {
    type CallToolResult,
    limitMcpContent,
    type LlmContent,
    type McpOutputSaver,
    toMcpModelContent,
} from "@earendil-works/pi-mcp";

/**
 * What the model sees of a tool result: text within pi-mcp's limit, cut in the middle beyond it, with the
 * full text and any binary resource saved in `dir` under a path the model can read.
 */
export async function modelContent(
    server: string,
    result: CallToolResult,
    dir: string,
): Promise<LlmContent[]> {
    const save: McpOutputSaver = async (data, extension) => {
        await mkdir(dir, { recursive: true });
        const path = join(dir, `${randomUUID()}${extension}`);

        await writeFile(path, data);

        return path;
    };
    const { content } = await limitMcpContent(
        await toMcpModelContent(server, result, { saveOutput: save }),
        save,
    );

    return content;
}

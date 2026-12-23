/**
 * MCP: the servers in Pi's own `mcp.json`, each with a switch in the Extensions dialog.
 *
 * Each tool of a connected server is a tool of its own, `mcp__<server>__<tool>`, in the server's
 * namespace and deferred, so dozens of them cost the prompt nothing up front: code mode scripts find
 * them with `api()` and call them, and without code mode `tool_search` offers the ones the model asks
 * for. A server still connecting is a pending namespace: a script's call to it waits. Switching a
 * server off closes its connection and takes its tools away.
 */

import { tmpdir } from "node:os";
import { join } from "node:path";

import { getAgentDir } from "@earendil-works/pi-coding-agent";
import {
    defineExtension,
    defineTool,
    type Extension,
    section,
    type ToolNamespace,
    type ToolRegistration,
} from "@earendil-works/pi-durable";
import { CODEMODE_TOOL_NAME } from "@earendil-works/pi-durable/codemode";
import {
    createToolSearchTool,
    TOOL_SEARCH_TOOL_NAME,
} from "@earendil-works/pi-durable/tool-search";
import {
    createMcpToolName,
    isMcpInputSchemaDeclarable,
    mcpNamespace,
    normalizeMcpInputSchema,
} from "@earendil-works/pi-mcp";

import { ActionError, type Action, type Host } from "../../server/sdk.ts";
import { isRecord, messageOf } from "../../shared/guards.ts";
import { Connections } from "./server/connections.ts";
import { modelContent } from "./server/content.ts";
import { describeFailure } from "./server/oauth.ts";

export const meta = {
    title: "MCP servers",
    description:
        "Connects to the servers in Pi's mcp.json; switch each one on or off in the Extensions dialog.",
    toggle: true,
};

const instances = new WeakMap<Host, Connections>();

function connectionsOf(host: Host): Connections {
    const found = instances.get(host);

    if (found === undefined) {
        throw new Error("MCP is not running");
    }

    return found;
}

export const actions = (host: Host): Record<string, Action> => ({
    state: () => connectionsOf(host).list(),
    toggle: async ({ args }) => {
        if (
            typeof args !== "object" ||
            args === null ||
            !("name" in args) ||
            typeof args.name !== "string" ||
            !("enabled" in args) ||
            typeof args.enabled !== "boolean"
        ) {
            throw new ActionError("args must be { name: string, enabled: boolean }");
        }

        const connections = connectionsOf(host);

        try {
            await connections.setEnabled(args.name, args.enabled);
        } catch (error) {
            throw new ActionError(messageOf(error));
        }

        return connections.list();
    },
    signIn: async ({ args }) => {
        if (
            typeof args !== "object" ||
            args === null ||
            !("name" in args) ||
            typeof args.name !== "string"
        ) {
            throw new ActionError("args must be { name: string }");
        }

        const connections = connectionsOf(host);
        let url: string | undefined;

        try {
            url = (await connections.signIn(args.name)).url;
        } catch (error) {
            throw new ActionError(describeFailure(error));
        }

        return { ...(url === undefined ? {} : { url }), state: connections.list() };
    },
});

function namespaceOf(server: string, summary: string, pending = false): ToolNamespace {
    return {
        name: mcpNamespace(server),
        description: summary === "" ? `MCP server ${server}` : summary,
        ...(pending ? { pending } : {}),
    };
}

/** One tool per tool of each connected server; a name two tools would share gets pi-mcp's hash suffix. */
function serverTools(connections: Connections): ToolRegistration[] {
    const taken = new Set<string>();

    return connections.connected().flatMap(([server, live]) =>
        live.tools.map((tool) => {
            const name = createMcpToolName(server, tool.name, (candidate) => taken.has(candidate));

            taken.add(name);

            return defineTool({
                name,
                description:
                    [tool.description?.trim(), tool.title].find(
                        (text) => text !== undefined && text !== "",
                    ) ?? `MCP tool ${tool.name} from server ${server}`,
                parameters: normalizeMcpInputSchema(tool.inputSchema),
                namespace: namespaceOf(server, live.summary),
                deferred: true,
                // A property name a model API refuses (`$filter`) leaves the tool to scripts.
                ...(isMcpInputSchemaDeclarable(tool.inputSchema)
                    ? {}
                    : { callers: ["tools"] as const }),
                execute: async (args, _api, context) => {
                    // Looked up per call: a reconnect replaces the client this tool was made with.
                    const client = connections
                        .connected()
                        .find(([one]) => one === server)?.[1].client;

                    if (client === undefined) {
                        return {
                            output: [
                                { type: "text", text: `MCP server "${server}" is not connected.` },
                            ],
                            isError: true,
                        };
                    }

                    const result = await client.callTool(tool.name, isRecord(args) ? args : {}, {
                        ...(context.abortSignal === undefined
                            ? {}
                            : { signal: context.abortSignal }),
                    });
                    // In the temporary folder, as Pi's bash keeps a cut output: the system clears it, not this app.
                    const output = await modelContent(
                        server,
                        result,
                        join(tmpdir(), "pi-mcp-output"),
                    );

                    return {
                        output:
                            output.length === 0 ? [{ type: "text", text: "(no output)" }] : output,
                        ...(result.isError === true ? { isError: true } : {}),
                    };
                },
            });
        }),
    );
}

/** The servers that are on, for a model without code mode, whose section would list them otherwise. */
function serversSection(connections: Connections): string | undefined {
    const servers = connections.all();

    if (servers.length === 0) {
        return undefined;
    }

    return [
        `MCP servers are connected. Their tools are not offered up front: load the ones you need with ${TOOL_SEARCH_TOOL_NAME}, then call them.`,
        ...servers.map(([server, live]) =>
            live.summary === "" ? `- ${server}` : `- ${server}: ${live.summary}`,
        ),
    ].join("\n");
}

export default function createMcp(host: Host) {
    const connections = new Connections(
        join(getAgentDir(), "mcp.json"),
        join(host.dataDir, "mcp", "enabled.json"),
        host.log,
        () => {
            try {
                host.reinstall(build());
            } catch (error) {
                host.log(`mcp: ${messageOf(error)}`);
            }
        },
        join(host.dataDir, "mcp", "oauth.json"),
    );
    const search = createToolSearchTool();
    const build = (): Extension =>
        defineExtension({
            name: host.name,
            namespaces: connections
                .all()
                .filter(([, live]) => live.status === "connecting")
                .map(([server, live]) => namespaceOf(server, live.summary, true)),
            tools: [search, ...serverTools(connections)],
            sections: [
                section("mcp", (input) =>
                    input.agent.tools.some((tool) => tool.name === CODEMODE_TOOL_NAME)
                        ? undefined
                        : serversSection(connections),
                ),
            ],
        });

    instances.set(host, connections);
    host.onDispose(() => connections.close());
    // A server may take long to start (a command may fetch its package): do not hold the install.
    void connections.start().catch((error: unknown) => {
        host.log(`mcp: ${messageOf(error)}`);
    });

    return build();
}

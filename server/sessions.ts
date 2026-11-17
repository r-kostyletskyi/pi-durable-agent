/**
 * Conversations as the browser sees them: a list, a folder each, an agent each. The harness owns the
 * conversations; this file only opens them, names them after their first question, and remembers which
 * folder each one works in.
 */

import type { Context } from "@earendil-works/chord/context";
import { type Api, clampThinkingLevel, type Model } from "@earendil-works/pi-ai";
import {
    MODEL_THINKING_LEVELS,
    type ModelThinkingLevel,
} from "@earendil-works/pi-ai/providers/model-schema";
import {
    AgentDoc,
    type Conversation,
    type ConversationDocToken,
    type ConversationId,
    type Cursor,
    defineDoc,
    type Harness,
    type JsonObject,
    type Tx,
} from "@earendil-works/pi-durable";

import type { SessionSummary } from "../shared/protocol.ts";
import { userTextOf } from "./user-entry.ts";

/** When a session's newest run started, or when it was created. 0 until something sets it. */
const ClockDoc = defineDoc({
    kind: "app.clock",
    version: 1,
    scope: "conversation",
    history: "latest",
    fork: "initial",
    initial: () => ({ activeAt: 0 }),
    checkpointWhen: () => true,
});

/** Sidebar visibility only; archiving never changes the agent's lifecycle. */
const ArchiveDoc = defineDoc({
    kind: "app.archive",
    version: 1,
    scope: "conversation",
    history: "latest",
    fork: "initial",
    initial: (): { archived: boolean } => ({ archived: false }),
    checkpointWhen: () => true,
});

/** When the latest run ended and when a person last saw the session, both on the server's clock. */
const AttentionDoc = defineDoc({
    kind: "app.attention",
    version: 1,
    scope: "conversation",
    history: "latest",
    fork: "initial",
    initial: () => ({ endedAt: 0, seenAt: 0 }),
    checkpointWhen: () => true,
});

/** Gone from the list for good. The rows stay where they are; only the sidebar forgets the session. */
const DeletedDoc = defineDoc({
    kind: "app.deleted",
    version: 1,
    scope: "conversation",
    history: "latest",
    fork: "initial",
    initial: (): { deleted: boolean } => ({ deleted: false }),
    checkpointWhen: () => true,
});

/** A name chosen by hand. Empty means none: the session is named after its first question. */
const TitleDoc = defineDoc({
    kind: "app.title",
    version: 1,
    scope: "conversation",
    history: "latest",
    fork: "initial",
    initial: (): { title: string } => ({ title: "" }),
    checkpointWhen: () => true,
});

/** The model a new session starts with. Empty strings mean "none chosen": the `MODEL` variable rules. */
const SettingsDoc = defineDoc({
    kind: "app.settings",
    version: 1,
    scope: "session",
    initial: () => ({ provider: "", modelId: "", thinkingLevel: "" }),
    checkpointWhen: () => true,
});

export type Opened = {
    id: ConversationId;
    conversation: Conversation;
    /** The newest entry id every browser of the session has been sent, 0 before any. */
    newestSent: number;
    watched: boolean;
};

type ModelRef = { provider: string; modelId: string };

export type ModelCatalog = {
    getModel: (provider: string, modelId: string) => Model<Api> | undefined;
};

/** The level Pi would use for the model: a level it does not support is not sent at all, so the provider picks. */
export function supportedLevel(
    models: ModelCatalog,
    model: ModelRef,
    level: ModelThinkingLevel,
): ModelThinkingLevel {
    const known = models.getModel(model.provider, model.modelId);

    return known === undefined ? level : clampThinkingLevel(known, level);
}

/** A session's name is one line: the first question can be a paragraph. */
function oneLine(text: string): string {
    return text.replace(/\s+/g, " ").trim();
}

/** The first question in the log, cut: what a session is called until someone names it. */
async function firstQuestion(tx: Tx, id: ConversationId): Promise<string | null> {
    const page = await tx.scanEntries({ conversationId: id, order: "ascending" }, 5);

    for (const record of page.items) {
        const text = userTextOf(record);

        if (text !== undefined) {
            const line = oneLine(text);

            if (line !== "") {
                return line.slice(0, 80);
            }
        }
    }

    return null;
}

/**
 * The start time of a session's newest message, which the model message carries, stored in the clock as it is
 * read: a session older than the clock has no other time. Null when it has no message either.
 */
async function stamped(tx: Tx, id: ConversationId): Promise<number | null> {
    const page = await tx.scanEntries({ conversationId: id, order: "descending" }, 1);
    const stamp = page.items[0]?.model?.[0]?.timestamp;

    if (stamp === undefined) {
        return null;
    }

    (await tx.doc(ClockDoc, id)).activeAt = stamp;

    return stamp;
}

export class Sessions {
    readonly #harness: Harness;
    readonly #model: ModelRef;
    readonly #level: ModelThinkingLevel;
    readonly #models: ModelCatalog;
    readonly #available: (() => Promise<readonly { provider: string; id: string }[]>) | undefined;
    readonly #context: Context;
    readonly #open = new Map<ConversationId, Opened>();
    /** The first question of a conversation, once it has one: it never changes, and names the session. */
    readonly #questions = new Map<ConversationId, string>();

    constructor(options: {
        harness: Harness;
        /** What a session starts with when no default was chosen, or the chosen one is gone. */
        model: ModelRef;
        /** The thinking level that goes with `model`; "off" when not given. */
        level?: ModelThinkingLevel;
        models: ModelCatalog;
        /** The models that can be used now. Without it, a chosen default is never judged gone. */
        available?: () => Promise<readonly { provider: string; id: string }[]>;
        context: Context;
    }) {
        this.#harness = options.harness;
        this.#model = options.model;
        this.#level = options.level ?? "off";
        this.#available = options.available;
        this.#models = options.models;
        this.#context = options.context;
    }

    async create(cwd: string): Promise<Conversation> {
        const chosen = await this.starting();
        const model = chosen.model;
        const conversation = await this.#harness.createConversation(
            {
                ownership: { kind: "ownerless" },
                agent: {
                    model,
                    cwd,
                    thinkingLevel: supportedLevel(this.#models, model, chosen.thinkingLevel),
                },
            },
            this.#context,
        );

        await this.touch(conversation.id);

        return conversation;
    }

    /**
     * The model and level a new session starts with: the one chosen with "Make default" while it can still be
     * used, else the fallback. The saved choice is left as it is, so a model that comes back is used again.
     */
    async starting(
        available?: readonly { provider: string; id: string }[],
    ): Promise<{ model: ModelRef; thinkingLevel: ModelThinkingLevel }> {
        const chosen = await this.defaults();

        return chosen !== undefined && (await this.#usable(chosen.model, available))
            ? chosen
            : { model: this.#model, thinkingLevel: this.#level };
    }

    /**
     * False only when the list of usable models is known, is not empty, and lacks the model. A list that cannot be
     * read, or is empty (nothing signed in yet), says nothing about the model, so the choice is trusted.
     */
    async #usable(
        model: ModelRef,
        given?: readonly { provider: string; id: string }[],
    ): Promise<boolean> {
        if (given === undefined && this.#available === undefined) {
            return true;
        }

        try {
            const available = given ?? (await this.#available?.()) ?? [];

            return (
                available.length === 0 ||
                available.some((m) => m.provider === model.provider && m.id === model.modelId)
            );
        } catch {
            return true;
        }
    }

    /** The model chosen with "Make default", if any. */
    async defaults(): Promise<
        | { model: { provider: string; modelId: string }; thinkingLevel: ModelThinkingLevel }
        | undefined
    > {
        const stored =
            (await this.#harness.snapshot(SettingsDoc, this.#context)) ??
            SettingsDoc.definition.initial();
        const thinkingLevel = MODEL_THINKING_LEVELS.find((level) => level === stored.thinkingLevel);

        return stored.provider === "" || stored.modelId === "" || thinkingLevel === undefined
            ? undefined
            : { model: { provider: stored.provider, modelId: stored.modelId }, thinkingLevel };
    }

    async setDefaults(
        model: { provider: string; modelId: string },
        thinkingLevel: ModelThinkingLevel,
    ): Promise<void> {
        await this.#harness.commit(async (tx) => {
            const doc = await tx.doc(SettingsDoc);

            doc.provider = model.provider;
            doc.modelId = model.modelId;
            doc.thinkingLevel = thinkingLevel;
        }, this.#context);
    }

    /**
     * Records that a run of the session starts, or that a person wrote into one already under way: a
     * row's time. Every run start touches it, so a session that only an extension or a subagent gives
     * work is ordered by when that work began.
     */
    async touch(id: ConversationId): Promise<void> {
        await this.#harness.commit(async (tx) => {
            (await tx.doc(ClockDoc, id)).activeAt = Date.now();
        }, this.#context);
    }

    async ended(id: ConversationId, at: number): Promise<void> {
        await this.#harness.commit(async (tx) => {
            (await tx.doc(AttentionDoc, id)).endedAt = at;
        }, this.#context);
    }

    async seen(id: ConversationId): Promise<void> {
        await this.#harness.commit(async (tx) => {
            (await tx.doc(AttentionDoc, id)).seenAt = Date.now();
        }, this.#context);
    }

    /** Whether the session was seen after its latest run ended. */
    async seenSinceEnd(id: ConversationId): Promise<boolean> {
        const attention = await this.readDoc(AttentionDoc, id);

        return attention.seenAt >= attention.endedAt;
    }

    async setArchived(id: ConversationId, archived: boolean): Promise<void> {
        await this.#harness.commit(async (tx) => {
            (await tx.doc(ArchiveDoc, id)).archived = archived;
        }, this.#context);
    }

    /** Deleting stops the session's run and marks it: the transcript stays in storage, out of every list. */
    async delete(id: ConversationId): Promise<void> {
        // A deleted session cannot be seen or stopped, so a run left in it would go on working unseen.
        await (await this.#harness.conversation(id, this.#context))?.abort(this.#context);
        await this.#harness.commit(async (tx) => {
            (await tx.doc(DeletedDoc, id)).deleted = true;
        }, this.#context);
        this.#open.delete(id);
        this.#questions.delete(id);
    }

    /** Moves the session to another folder: its next request runs there, and its history stays. */
    async setCwd(id: ConversationId, cwd: string): Promise<void> {
        const opened = await this.open(id);

        if (opened === undefined) {
            throw new Error(`no session ${String(id)}`);
        }

        await opened.conversation.configure({ cwd }, this.#context);
    }

    /** Names the session by hand; an empty name goes back to the automatic one. */
    async setTitle(id: ConversationId, title: string): Promise<void> {
        await this.#harness.commit(async (tx) => {
            (await tx.doc(TitleDoc, id)).title = title;
        }, this.#context);
    }

    /** The conversation with its state attached, opened once and then kept. */
    async open(id: ConversationId): Promise<Opened | undefined> {
        const known = this.#open.get(id);

        if (known !== undefined) {
            return known;
        }

        if (await this.#isDeleted(id)) {
            return undefined;
        }

        const conversation = await this.#harness.conversation(id, this.#context);

        if (conversation === undefined) {
            return undefined;
        }

        const opened: Opened = { id, conversation, newestSent: 0, watched: false };

        this.#open.set(id, opened);

        return opened;
    }

    /** The id of every conversation that was not deleted, read page by page. Nothing else about them is loaded. */
    async ids(): Promise<ConversationId[]> {
        const ids: ConversationId[] = [];
        let cursor: Cursor | undefined;

        do {
            const next: Cursor | undefined = cursor;
            const page = await this.#harness.commit(
                (tx) => tx.scanConversations({}, 100, next),
                this.#context,
            );

            for (const { id } of page.items) {
                if (!(await this.#isDeleted(id))) {
                    ids.push(id);
                }
            }

            cursor = page.next;
        } while (cursor !== undefined);

        return ids;
    }

    async list(busy: (id: ConversationId) => boolean): Promise<SessionSummary[]> {
        const summaries: SessionSummary[] = [];
        let cursor: Cursor | undefined;

        do {
            const next: Cursor | undefined = cursor;
            const page = await this.#harness.commit(
                (tx) => tx.scanConversations({}, 100, next),
                this.#context,
            );

            for (const { id } of page.items) {
                const row = await this.row(id, busy(id));

                if (row !== undefined) {
                    summaries.push(row);
                }
            }

            cursor = page.next;
        } while (cursor !== undefined);

        return summaries;
    }

    /**
     * One row, from one commit: the harness runs one commit or read at a time, so a row that asked for its
     * documents, record, agent and question one at a time would hold that line six times. Undefined for a
     * deleted session and for one whose owner chain is deleted: neither has a row in any list.
     */
    async row(id: ConversationId, working: boolean): Promise<SessionSummary | undefined> {
        const remembered = this.#questions.get(id);
        const read = await this.#harness.commit(async (tx) => {
            if ((await tx.doc(DeletedDoc, id)).deleted) {
                return undefined;
            }

            const record = await tx.conversation(id);

            if (record === undefined) {
                return undefined;
            }

            // A session that a deleted one started has no row to hang under, and the sidebar would show
            // it as a session of its own. Its own children have the same problem, so walk the whole chain.
            const owner = record.owner?.conversationId;

            for (
                let ancestor = owner;
                ancestor !== undefined;
                ancestor = (await tx.conversation(ancestor))?.owner?.conversationId
            ) {
                if ((await tx.doc(DeletedDoc, ancestor)).deleted) {
                    return undefined;
                }
            }

            // The three fields a row shows from `pi.agent`, as `resolveAgent()` derives them: resolving the
            // whole agent would compose its tools and sections for every conversation in the list.
            const agent = await tx.doc(AgentDoc, id);
            const chosen = (await tx.doc(TitleDoc, id)).title;
            const attention = await tx.doc(AttentionDoc, id);
            const archived = (await tx.doc(ArchiveDoc, id)).archived;
            const clock = await tx.doc(ClockDoc, id);
            const activeAt = clock.activeAt > 0 ? clock.activeAt : await stamped(tx, id);

            return {
                name: chosen === "" ? null : oneLine(chosen),
                asked: chosen === "" ? (remembered ?? (await firstQuestion(tx, id))) : null,
                cwd: agent.cwd ?? null,
                model:
                    agent.model === undefined
                        ? null
                        : `${agent.model.provider}/${agent.model.modelId}`,
                thinkingLevel: agent.thinkingLevel ?? "off",
                archived,
                endedAt: attention.endedAt,
                seenAt: attention.seenAt,
                activeAt,
                owner,
            };
        }, this.#context);

        if (read === undefined) {
            return undefined;
        }

        if (read.asked !== null) {
            this.#questions.set(id, read.asked);
        }

        return {
            id,
            name: read.name,
            title: read.name ?? read.asked,
            cwd: read.cwd,
            model: read.model,
            thinkingLevel: read.thinkingLevel,
            busy: working,
            archived: read.archived,
            activeAt: read.activeAt,
            unseen: !working && !read.archived && read.endedAt > read.seenAt,
            ...(read.endedAt > 0 ? { endedAt: read.endedAt } : {}),
            ...(read.owner === undefined ? {} : { parent: Number(read.owner) }),
        };
    }

    /** The conversation that started this one, from the immutable record; undefined for a session a person created. */
    async owner(id: ConversationId): Promise<number | undefined> {
        const record = await this.#harness.commit((tx) => tx.conversation(id), this.#context);

        return record?.owner === undefined ? undefined : Number(record.owner.conversationId);
    }

    /**
     * The current value of a conversation document, or its initial value while the conversation has
     * none. It only reads: no document is created and no revision moves.
     */
    async readDoc<T extends JsonObject>(
        doc: ConversationDocToken<T>,
        id: ConversationId,
    ): Promise<Readonly<T>> {
        return (await this.#harness.snapshot(doc, id, this.#context)) ?? doc.definition.initial();
    }

    /** A deleted session is out of the lists for good; its rows stay in storage. */
    async #isDeleted(id: ConversationId): Promise<boolean> {
        return (await this.readDoc(DeletedDoc, id)).deleted;
    }

    /** The name the sidebar shows: the one set by hand, else the first question. None for a deleted session, which no list shows. */
    async title(id: ConversationId): Promise<string | null> {
        if (await this.#isDeleted(id)) {
            return null;
        }

        return (await this.name(id)) ?? (await this.#question(id));
    }

    /** The name set by hand or by an extension, or null while the first question still names the session. */
    async name(id: ConversationId): Promise<string | null> {
        const chosen = (await this.readDoc(TitleDoc, id)).title;

        return chosen === "" ? null : oneLine(chosen);
    }

    /** The first question, read from the log only until it is found. */
    async #question(id: ConversationId): Promise<string | null> {
        const remembered = this.#questions.get(id);

        if (remembered !== undefined) {
            return remembered;
        }

        const asked = await this.#harness.commit((tx) => firstQuestion(tx, id), this.#context);

        if (asked !== null) {
            this.#questions.set(id, asked);
        }

        return asked;
    }
}

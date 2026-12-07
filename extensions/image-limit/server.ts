/**
 * Shrinks the images in the model context before each request, so a screenshot wider than the
 * provider's many-image limit does not fail every turn that still carries it: Anthropic answers
 * "At least one of the image dimensions exceed max allowed size for many-image requests: 3000
 * pixels" and leaves the image in the history, where it breaks each later request too.
 *
 * The hook sees the whole context, so an attachment, an image a tool returned and an image already
 * committed all pass through it. The result is used for that request only; nothing is rewritten in
 * the transcript, and compaction still summarizes what the user sent as text.
 *
 * A tool's images (`read`, MCP, code mode's `image()`) are also fitted once before their result is
 * committed, by Pi Durable's fit-images `afterTool` hook, so the transcript keeps them small.
 */
import { createHash } from "node:crypto";

import type { ImageContent, Message, TextContent } from "@earendil-works/pi-ai";
import { defineExtension, GenerationTask, hook } from "@earendil-works/pi-durable";
import { createFitImagesExtension } from "@earendil-works/pi-durable/images/fit";
import { createNodePiImages } from "@earendil-works/pi-durable/images/pi-images/node";
import { DEFAULT_IMAGE_LIMITS, type ImageProcessor } from "@earendil-works/pi-durable/tools";

import type { Host } from "../../server/sdk.ts";

export const meta = {
    title: "Image limit",
    description: "Shrinks images the provider would refuse to accept, before each request.",
};

/**
 * How many images stay remembered. The hook runs on every request and each conversation sends its
 * own images, so this covers what is open for a while without pinning a session's whole history.
 */
const REMEMBERED = 128;

type Part = TextContent | ImageContent;

/**
 * The image to send in place of the original, or `null` for one that goes as it is. The value is the
 * work itself, so two requests that carry the same image decode it once; it is never a rejection,
 * because an image that cannot be shrunk must not cost the request.
 */
const remembered = new Map<string, Promise<ImageContent | null>>();

/** Started on the first image; its worker thread exits when idle, so a version nobody uses holds nothing. */
let started: Promise<ImageProcessor> | undefined;

const processor: ImageProcessor = {
    prepare: async (bytes, mimeType, limits) =>
        (await (started ??= createNodePiImages())).prepare(bytes, mimeType, limits),
};

/** Keyed by a hash rather than the payload: the payload of one screenshot is megabytes. */
function keyOf(image: ImageContent): string {
    const hash = createHash("sha256").update(image.data).digest("hex");

    return `${image.mimeType}:${String(image.data.length)}:${hash}`;
}

/**
 * Resize one image, or `null` when it goes as it is: within the 2000 px and 4.5 MB defaults,
 * unreadable, or the encoder found nothing that fits. A JPEG result loses transparency; the 4.5 MB
 * cap keeps a result under the provider's 5 MB per-image limit.
 */
async function shrink(image: ImageContent): Promise<ImageContent | null> {
    try {
        const result = await processor.prepare(
            Buffer.from(image.data, "base64"),
            image.mimeType,
            DEFAULT_IMAGE_LIMITS,
        );

        if (
            result === undefined ||
            (result.data === image.data && result.mimeType === image.mimeType)
        ) {
            return null;
        }

        return { type: "image", data: result.data, mimeType: result.mimeType };
    } catch {
        return null;
    }
}

/** The image as the provider should see it, or undefined when it goes as it is. */
async function smaller(image: ImageContent): Promise<ImageContent | undefined> {
    const key = keyOf(image);
    let resized = remembered.get(key);

    if (resized === undefined) {
        if (remembered.size >= REMEMBERED) {
            const oldest = remembered.keys().next();

            if (!oldest.done) {
                remembered.delete(oldest.value);
            }
        }

        resized = shrink(image);
        remembered.set(key, resized);
    }

    return (await resized) ?? undefined;
}

/** The content with every oversized image replaced, or undefined when it holds none. */
async function shrunk(content: readonly Part[]): Promise<Part[] | undefined> {
    let replaced: Part[] | undefined;

    for (const [index, part] of content.entries()) {
        if (part.type !== "image") {
            continue;
        }

        const smallerPart = await smaller(part);

        if (smallerPart === undefined) {
            continue;
        }

        replaced ??= [...content];
        replaced[index] = smallerPart;
    }

    return replaced;
}

/** Runs before each request attempt, including a retry, which is also what recovers a failed turn. */
export async function beforeRequest(request: {
    readonly messages: readonly Message[];
}): Promise<{ readonly messages: readonly Message[] } | undefined> {
    let changed = false;
    const messages: Message[] = [];

    for (const message of request.messages) {
        if (message.role === "user" && typeof message.content !== "string") {
            const content = await shrunk(message.content);

            changed ||= content !== undefined;
            messages.push(content === undefined ? message : { ...message, content });
            continue;
        }

        if (message.role === "toolResult") {
            const content = await shrunk(message.content);

            changed ||= content !== undefined;
            messages.push(content === undefined ? message : { ...message, content });
            continue;
        }

        messages.push(message);
    }

    return changed ? { messages } : undefined;
}

export default function imageLimit(host: Host) {
    // A replaced or removed version must not hold the images of a conversation nobody can reach.
    host.onDispose(() => {
        remembered.clear();
    });

    // A tool's images are fitted once, before they are stored; the request-time pass still covers attachments.
    const fit = createFitImagesExtension(processor);

    return defineExtension({
        name: host.name,
        hooks: [hook(GenerationTask, { beforeRequest }), ...(fit.hooks ?? [])],
    });
}

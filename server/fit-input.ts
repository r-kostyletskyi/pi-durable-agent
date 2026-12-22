import type { Api, ImageContent, Model, TextContent } from "@earendil-works/pi-ai";
import { fitImages } from "@earendil-works/pi-durable/images/fit";
import { type ImageProcessor, imageLimits } from "@earendil-works/pi-durable/tools";

export type InputContent = (TextContent | ImageContent)[];

/**
 * A person's attachments fitted to the model's image limits before they are stored, as Pi Durable fits a tool's
 * images: the transcript keeps the smaller copy, and the original stays in the uploads folder. What changed is
 * told to the model in a last text part, so it can map coordinates back.
 */
export async function fitInput(
    content: InputContent,
    model: Model<Api> | undefined,
    processor: ImageProcessor,
): Promise<InputContent> {
    const fitted = await fitImages(content, imageLimits(model), processor);

    if (fitted.kind === "unchanged") {
        return content;
    }

    return fitted.notes.length === 0
        ? fitted.content
        : [...fitted.content, { type: "text", text: fitted.notes.join("\n") }];
}

/**
 * A person's attachment reaches the transcript fitted to the model's image limits, as a tool's image does, with a note
 * for the model; an image already within them is stored as it came.
 */

import assert from "node:assert/strict";
import { describe, it } from "node:test";
import { crc32, deflateSync } from "node:zlib";

import { createNodePiImages } from "@earendil-works/pi-durable/images/pi-images/node";

import { fitInput, type InputContent } from "../server/fit-input.ts";

/** A grey PNG of `width` by `height`, built by hand so the test needs no image library. */
function png(width: number, height: number): string {
    const chunk = (type: string, data: Buffer): Buffer => {
        const body = Buffer.concat([Buffer.from(type, "latin1"), data]);
        const sized = Buffer.alloc(4);
        const sum = Buffer.alloc(4);

        sized.writeUInt32BE(data.length);
        sum.writeUInt32BE(crc32(body));

        return Buffer.concat([sized, body, sum]);
    };
    const header = Buffer.alloc(13);

    header.writeUInt32BE(width, 0);
    header.writeUInt32BE(height, 4);
    header[8] = 8; // bit depth
    header[9] = 0; // greyscale

    // Each row: filter byte 0, then one grey byte per pixel.
    const rows = Buffer.alloc((width + 1) * height, 0x80);

    for (let row = 0; row < height; row += 1) {
        rows[row * (width + 1)] = 0;
    }

    return Buffer.concat([
        Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
        chunk("IHDR", header),
        chunk("IDAT", deflateSync(rows)),
        chunk("IEND", Buffer.alloc(0)),
    ]).toString("base64");
}

/** The width a PNG's header says it has. */
function widthOf(data: string): number {
    return Buffer.from(data, "base64").readUInt32BE(16);
}

void describe("fitInput", async () => {
    const images = await createNodePiImages();

    void it("shrinks an image wider than the model takes, and tells the model so", async () => {
        const fitted = await fitInput(
            [
                { type: "text", text: "look" },
                { type: "image", data: png(3000, 20), mimeType: "image/png" },
            ],
            undefined,
            images,
        );
        const image = fitted.find((part) => part.type === "image");
        const note = fitted.at(-1);

        assert.equal(fitted[0]?.type === "text" ? fitted[0].text : undefined, "look");
        assert.ok(image?.type === "image");
        assert.equal(image.mimeType, "image/png");
        assert.ok(widthOf(image.data) <= 2000, `stored ${String(widthOf(image.data))} wide`);
        assert.ok(note?.type === "text" && note.text !== "look", "a note follows the content");
    });

    void it("stores an image within the limits as it came", async () => {
        const content: InputContent = [
            { type: "text", text: "small" },
            { type: "image", data: png(40, 20), mimeType: "image/png" },
        ];

        assert.equal(await fitInput(content, undefined, images), content);
    });
});

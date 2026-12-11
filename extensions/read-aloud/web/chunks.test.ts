import assert from "node:assert/strict";
import { describe, it } from "node:test";

import { chunksOf } from "./chunks.ts";

void describe("chunksOf", () => {
    void it("starts with about 60 characters and grows while each piece is made before its turn", () => {
        const sentence = "Це речення має рівно сорок символів тут."; // 40 characters
        const chunks = chunksOf(Array.from({ length: 40 }, () => sentence).join(" "));
        const making = (chars: number): number => 1.2 + 0.41 * chars * 0.07;
        const playing = (chars: number): number => chars * 0.07 + 0.25;

        assert.equal(chunks[0]?.length, 81);
        assert.ok((chunks.at(-2)?.length ?? 0) > 250);

        // Piece k is made by the time pieces 1..k-1 have played, even at 1.5 times the time: no silence between them.
        for (let k = 1; k < chunks.length; k++) {
            const made = chunks
                .slice(1, k + 1)
                .reduce((sum, chunk) => sum + making(chunk.length), 0);
            const played = chunks
                .slice(0, k)
                .reduce((sum, chunk) => sum + playing(chunk.length), 0);

            assert.ok(made <= played, `piece ${String(k)} is made ${String(made - played)} s late`);
        }
    });

    void it("splits at line breaks and puts a full stop after a line without one", () => {
        assert.deepEqual(
            chunksOf("Short title\n\nFirst point\nnext point\nthe last point of all."),
            ["Short title. First point. next point. the last point of all."],
        );
    });

    void it("cuts a long sentence at a space and never makes a piece over 300 characters", () => {
        const word = "слово ";
        const chunks = chunksOf(`Початок. ${word.repeat(120)}кінець.`);

        assert.equal(chunks[0], "Початок.");
        assert.ok(chunks.length > 2);
        assert.ok(chunks.every((chunk) => chunk.length <= 300 && chunk !== ""));
        assert.ok(chunks.some((chunk) => chunk.length > 250));
        assert.equal(chunks.join(" ").split(/\s+/).length, 122);
    });

    void it("says nothing for blank text", () => {
        assert.deepEqual(chunksOf("  \n\n "), []);
    });
});

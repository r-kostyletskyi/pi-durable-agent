/**
 * `read` on a screenshot wider than a provider takes: the core gives it an image processor, so the model gets the
 * picture fitted to 2000 px instead of an error. A real server runs in a temporary folder with a faux model.
 */

import assert from "node:assert/strict";
import { writeFile } from "node:fs/promises";
import { join } from "node:path";
import { DatabaseSync } from "node:sqlite";
import { after, it } from "node:test";
import { setTimeout as delay } from "node:timers/promises";
import { crc32, deflateSync } from "node:zlib";

import { cleanUp, linkExtension, REPO, sandbox, startServer } from "./fixtures/server.ts";

after(cleanUp);

/** A grey PNG of that size. */
function png(width: number, height: number): Buffer {
    const chunk = (type: string, data: Buffer) => {
        const out = Buffer.alloc(12 + data.length);

        out.writeUInt32BE(data.length, 0);
        out.write(type, 4, "ascii");
        data.copy(out, 8);
        out.writeUInt32BE(crc32(out.subarray(4, 8 + data.length)), 8 + data.length);

        return out;
    };
    const header = Buffer.alloc(13);

    header.writeUInt32BE(width, 0);
    header.writeUInt32BE(height, 4);
    header[8] = 8;
    header[9] = 0;

    const rows = Buffer.alloc(height * (1 + width), 0x80);

    // Each row starts with its filter byte: 0, none.
    for (let row = 0; row < height; row++) {
        rows[row * (1 + width)] = 0;
    }

    return Buffer.concat([
        Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
        chunk("IHDR", header),
        chunk("IDAT", deflateSync(rows)),
        chunk("IEND", Buffer.alloc(0)),
    ]);
}

void it("reads an image wider than 2000 px as one fitted to it", async () => {
    const box = await sandbox("read-image");

    await linkExtension(box, "fauxmodel", {
        "server.ts": join(REPO, "test", "fixtures", "faux-read-image-model.ts"),
    });
    await writeFile(join(box.cwd, "wide.png"), png(2400, 64));

    const server = await startServer({ box, env: { MODEL: "fx/m1" } });
    const post = async (path: string, body: unknown) =>
        await (
            await fetch(server.base + path, {
                method: "POST",
                headers: { "content-type": "application/json" },
                body: JSON.stringify(body),
            })
        ).json();
    const created: unknown = await post("/api/sessions", { cwd: box.cwd });
    const session = Number(Reflect.get(Object(created), "session"));

    await post("/api/messages", { session, text: "look" });

    const db = new DatabaseSync(join(box.dataDir, "state.sqlite"), { readOnly: true });
    let stored: string | undefined;

    try {
        for (let attempt = 0; attempt < 100 && stored === undefined; attempt++) {
            await delay(100);
            const row = db
                .prepare("SELECT record FROM entries WHERE record LIKE ? LIMIT 1")
                .get('%"role":"toolResult"%');

            stored = typeof row?.["record"] === "string" ? row["record"] : undefined;
        }
    } finally {
        db.close();
    }

    assert.ok(stored !== undefined, server.output());

    const result: unknown = JSON.parse(stored);
    const message = Reflect.get(Object(Reflect.get(Object(result), "model")), "0");
    const content: unknown = Reflect.get(Object(message), "content");
    const image = Array.isArray(content)
        ? content.find((part) => Reflect.get(Object(part), "type") === "image")
        : undefined;
    const data = Reflect.get(Object(image), "data");

    assert.notEqual(Reflect.get(Object(message), "isError"), true, stored.slice(0, 400));
    assert.ok(typeof data === "string");

    const bytes = Buffer.from(data, "base64");
    const isPng = bytes.readUInt32BE(0) === 0x89504e47;

    assert.ok(isPng, "a grey PNG stays a PNG");
    assert.equal(Math.max(bytes.readUInt32BE(16), bytes.readUInt32BE(20)), 2000);
});

#!/usr/bin/env bash
# Cross-builds the Windows x64 app on this Mac and serves it to the LAN until Stop is pressed.
# --once also stops after the first full download. Needs `cargo install cargo-xwin --locked`.
set -euo pipefail
cd "$(dirname "$0")"

ONCE=0
[[ "${1:-}" == "--once" ]] && ONCE=1
TARGET=x86_64-pc-windows-msvc

command -v cargo-xwin >/dev/null || { echo "needs cargo-xwin: cargo install cargo-xwin --locked" >&2; exit 1; }
cargo xwin build --release --target "$TARGET"

mkdir -p target/windows
EXE=target/windows/PiDurable.exe
cp "target/$TARGET/release/pi-durable-agent-native.exe" "$EXE"

REV="$(git rev-parse --short HEAD)$(git diff --quiet HEAD -- . || echo -dirty)"
export EXE ONCE REV PORT="${PORT:-8790}" HOST="$(scutil --get LocalHostName).local" IP="$(ipconfig getifaddr en0 || true)"
exec node --input-type=module - <<'JS'
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { createServer } from "node:http";

const { EXE, ONCE, REV, PORT, HOST, IP } = process.env;
const bytes = readFileSync(EXE);
const sha = createHash("sha256").update(bytes).digest("hex");
const url = `http://${HOST}:${PORT}`;
const ps = `iwr ${url}/PiDurable.exe -OutFile $env:TEMP\\PiDurable.exe; & $env:TEMP\\PiDurable.exe`;
const page = `<!doctype html><meta name="viewport" content="width=device-width">
<title>PiDurable ${REV}</title><body style="font-family:system-ui;max-width:40rem;margin:2rem auto">
<h1>PiDurable.exe</h1>
<p>${REV} · built ${new Date().toLocaleString()} · ${(bytes.length / 1e6).toFixed(1)} MB</p>
<p><a href="/PiDurable.exe" download>Download</a></p>
<p>Or in PowerShell (downloads and runs it):</p><pre style="white-space:pre-wrap">${ps}</pre>
<p><small>sha256 ${sha}</small></p>
<form method="post" action="/stop"><button>Stop server</button></form>`;

const stop = (why) => {
    console.log(why);
    server.close();
    server.closeAllConnections();
};
const server = createServer((req, res) => {
    if (req.method === "POST" && req.url === "/stop") {
        res.end("Stopped.");
        return stop("stopped from the page");
    }
    if (req.url === "/PiDurable.exe") {
        res.writeHead(200, {
            "content-type": "application/vnd.microsoft.portable-executable",
            "content-length": bytes.length,
            "content-disposition": 'attachment; filename="PiDurable.exe"',
        });
        if (ONCE === "1") res.on("finish", () => stop("downloaded once, stopping"));
        return res.end(bytes);
    }
    res.writeHead(200, { "content-type": "text/html; charset=utf-8" }).end(page);
});
server.listen(Number(PORT), "0.0.0.0", () => {
    console.log(`Serving ${EXE} (${REV}) to the LAN:\n  ${url}${IP ? `\n  http://${IP}:${PORT}` : ""}`);
    console.log(`PowerShell: ${ps.replace(HOST, IP || HOST)}`);
});
JS

// Drive the BabySitter page over WebView2's debugging port. Usage: node cdp.mjs <port> <steps.json>
// steps: [["eval", "js"], ["shot", "file.png"], ["wait", ms]]
import fs from "node:fs";
const [port, stepsFile] = process.argv.slice(2);
const pages = await (await fetch(`http://127.0.0.1:${port}/json`)).json();
const page = pages.find((p) => p.type === "page" && !p.url.includes("orb.html"));
if (!page) { console.log("no page", pages.map((p) => p.url)); process.exit(1); }
const ws = new WebSocket(page.webSocketDebuggerUrl);
await new Promise((r) => (ws.onopen = r));
let id = 0; const waiting = new Map();
ws.onmessage = (m) => { const d = JSON.parse(m.data); if (d.id && waiting.has(d.id)) { waiting.get(d.id)(d); waiting.delete(d.id); } };
const call = (method, params = {}) => new Promise((r) => { const i = ++id; waiting.set(i, r); ws.send(JSON.stringify({ id: i, method, params })); });
for (const [kind, arg] of JSON.parse(fs.readFileSync(stepsFile, "utf8"))) {
  if (kind === "eval") {
    const r = await call("Runtime.evaluate", { expression: arg, awaitPromise: true, returnByValue: true });
    const v = r.result?.result?.value ?? r.result?.exceptionDetails?.exception?.description;
    if (v !== undefined) console.log("=>", typeof v === "string" ? v : JSON.stringify(v));
  } else if (kind === "shot") {
    const r = await call("Page.captureScreenshot", { format: "png" });
    fs.writeFileSync(arg, Buffer.from(r.result.data, "base64")); console.log("shot", arg);
  } else if (kind === "wait") await new Promise((r) => setTimeout(r, arg));
}
ws.close();

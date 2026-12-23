// Strangers who know a relay's address and open connections without ever proving who they are, from one address and from
// many. A real device must get in all the while. It runs relay.js, the very file that Kinlink carries and uploads.
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { setTimeout as delay } from "node:timers/promises";
import { Miniflare, Response, convertV4MiniflareOptions } from "miniflare";
import WebSocket from "ws";
import { ed25519 } from "@noble/curves/ed25519.js";
import { blake3 } from "@noble/hashes/blake3.js";
import { bytesToHex, utf8ToBytes } from "@noble/hashes/utils.js";
const secret = "0123456789abcdef0123456789abcdef";
const script = await readFile(process.argv[2] ?? "relay.js", "utf8");
const { secretKey, publicKey } = ed25519.keygen();
let server, base;
/// Each attack meets a fresh relay, so that none of them is slowed down by what the one before left behind.
async function start() {
  server = new Miniflare(
    convertV4MiniflareOptions({
      host: "127.0.0.1",
      port: 0,
      cf: false,
      telemetry: { enabled: false },
      outboundService: () => new Response("No network in this test", { status: 451 }),
      modules: true,
      script,
      compatibilityDate: "2026-10-01",
      durableObjects: { ROOM: { className: "Room", useSQLite: true } },
      bindings: { ADMIN_SECRET: secret },
    }),
  );
  base = (await server.ready).origin;
  const put = await fetch(`${base}/admin/${bytesToHex(publicKey)}`, { method: "PUT", headers: { Authorization: "Bearer " + secret } });
  assert.equal(put.status, 204);
}
const open = new Set();
/// Resolves with the socket and its challenge, or with the HTTP status that refused it.
const dial = (ip) =>
  new Promise((done) => {
    const ws = new WebSocket(base.replace("http", "ws") + "/relay", "iroh-relay-v3", { headers: { "cf-connecting-ip": ip } });
    ws.binaryType = "arraybuffer";
    ws.once("message", (d) => done({ ws, challenge: new Uint8Array(d) }));
    ws.once("unexpected-response", (_, res) => (res.resume(), done({ status: res.statusCode })));
    ws.on("error", () => done({ status: 0 }));
    ws.on("close", () => open.delete(ws));
    open.add(ws);
  });
/// A device as Kinlink is one: it answers the challenge after `wait` ms, as over a slow line.
async function device(ip, wait) {
  const { ws, challenge, status } = await dial(ip);
  if (!ws) return `refused ${status}`;
  await delay(wait);
  const digest = blake3
    .create({ context: utf8ToBytes("iroh-relay handshake v3 challenge signature") })
    .update(challenge.slice(1))
    .update(utf8ToBytes(base + "/"))
    .digest();
  const said = new Promise((done) => {
    ws.once("message", (d) => done(new Uint8Array(d)[0] === 2 ? "in" : "denied"));
    ws.once("close", (code) => done("closed " + code));
  });
  if (ws.readyState !== WebSocket.OPEN) return "closed early";
  ws.send(Uint8Array.of(1, ...publicKey, 64, ...ed25519.sign(digest, secretKey)));
  const answer = await said;
  ws.close();
  return answer;
}
async function siege(name, addresses, everyMs, seconds, own) {
  await start();
  let going = true,
    strangers = 0;
  const attack = (async () => {
    for (let i = 0; going; i++) {
      strangers++;
      void dial(addresses(i));
      await delay(everyMs);
    }
  })();
  await delay(600);
  const results = [];
  const until = Date.now() + seconds * 1000;
  while (Date.now() < until) {
    results.push(await device(own, 300));
    await delay(150);
  }
  going = false;
  await attack;
  for (const ws of open) ws.terminate();
  await server.dispose();
  const out = results.filter((r) => r !== "in");
  console.log(`${out.length ? "FAIL" : "PASS"} ${name}: ${strangers} silent connections, a device got in ${results.length - out.length} of ${results.length} times${out.length ? " (" + [...new Set(out)].join(", ") + ")" : ""}`);
  if (out.length) process.exitCode = 1;
}
try {
  await siege("one address", () => "203.0.113.7", 40, 5, "198.51.100.2");
  await siege("thirty addresses", (i) => `203.0.113.${1 + (i % 30)}`, 20, 6, "198.51.100.2");
  await siege("one home with many IPv6 addresses", (i) => `2001:db8:1:2:${(i % 65535).toString(16)}::1`, 20, 5, "2001:db8:9::5");
  // C7: a /48 is one connection for many providers, and holds 65,536 of the networks above. Then five of them.
  await siege("one IPv6 connection with many networks", (i) => `2001:db8:1:${(i % 65535).toString(16)}::1`, 4, 4, "2001:db8:9::5");
  await siege("five of them", (i) => `2001:db8:${1 + (i % 5)}:${(i % 65535).toString(16)}::1`, 4, 4, "2001:db8:9::5");
  // Someone behind the same address as the device, such as one office: a few places are still enough for a device.
  await siege("the device's own address", () => "198.51.100.2", 400, 5, "198.51.100.2");
} finally {
  for (const ws of open) ws.terminate();
  await server?.dispose();
}
process.exit();

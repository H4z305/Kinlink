// Protocol pin: iroh-relay 1.7.0, v3. See docs/relay-protocol.md.
import { DurableObject } from "cloudflare:workers";
import { ed25519 } from "@noble/curves/ed25519.js";
import { blake3 } from "@noble/hashes/blake3.js";
import { bytesToHex, hexToBytes, utf8ToBytes } from "@noble/hashes/utils.js";
interface Env {
  ROOM: DurableObjectNamespace<Room>;
  /** Optional: a private update feed. Without the bucket the address answers 404. */
  FEED?: R2Bucket;
  ADMIN_SECRET?: string;
}
const protocol = "iroh-relay-v3";
const response = (status: number, body?: string) =>
  new Response(body, { status });
export default {
  async fetch(req: Request, env: Env) {
    const path = new URL(req.url).pathname;
    if (req.method === "GET" && path === "/ping") return response(200);
    if (
      req.method === "GET" &&
      /^\/feed\/(latest\.json|Kinlink-\d+\.\d+\.\d+-setup\.exe)$/.test(path)
    ) {
      const file = await env.FEED?.get(path.slice(6));
      return file
        ? new Response(file.body, {
            headers: {
              "content-type": path.endsWith(".json")
                ? "application/json"
                : "application/octet-stream",
              "cache-control": "no-store",
              "x-content-type-options": "nosniff",
            },
          })
        : response(404);
    }
    if (path.startsWith("/admin/")) {
      const bearer = utf8ToBytes(req.headers.get("authorization") ?? "");
      const expected = utf8ToBytes("Bearer " + env.ADMIN_SECRET);
      if (
        !env.ADMIN_SECRET ||
        bearer.length !== expected.length ||
        !crypto.subtle.timingSafeEqual(bearer, expected)
      )
        return response(403);
    } else if (path !== "/relay") return response(404);
    return env.ROOM.getByName("kinlink").fetch(req);
  },
};
type Session = { start: number; count: number; bytes: number } & (
  | {
      kind: "pending";
      nonce: Uint8Array;
      origin: string;
      deadline: number;
      from: string;
    }
  | { kind: "ready"; id: string; sent: string[] }
);
const session = (ws: WebSocket): Session => ws.deserializeAttachment();
const active = (ws: WebSocket) => ws.readyState === 1;
/** Connections that have not proved who they are: in all, from one address, and from one IPv6 block. */
const waiting = 64;
const waitingEach = 4;
const waitingBlock = 16;
/**
 * Whom a connection is counted against. Cloudflare sets the header and nobody can send their own. A home gets a whole
 * /64 of IPv6, so that counts as one address.
 */
function origin(req: Request) {
  const ip = (req.headers.get("cf-connecting-ip") ?? "").toLowerCase();
  if (!ip.includes(":")) return ip;
  const [head = "", tail] = ip.split("::");
  const left = head ? head.split(":") : [];
  const right = tail ? tail.split(":") : [];
  const zeros = Math.max(0, 8 - left.length - right.length);
  const groups =
    tail === undefined
      ? left
      : [...left, ...Array<string>(zeros).fill("0"), ...right];
  return groups
    .slice(0, 4)
    .map((g) => g.replace(/^0+(?=.)/, ""))
    .join(":");
}
/** Many providers give one customer a whole /48 of IPv6, which is 65,536 of the addresses above. */
const block = (from: string) => from.split(":").slice(0, 3).join(":");
export class Room extends DurableObject<Env> {
  private allowed = new Set<string>();
  constructor(ctx: DurableObjectState, env: Env) {
    super(ctx, env);
    ctx.blockConcurrencyWhile(async () => {
      this.allowed = new Set((await ctx.storage.get<string[]>("ids")) ?? []);
    });
  }
  sockets() {
    return this.ctx.getWebSockets().filter(active);
  }
  peer(id: string) {
    return this.sockets().find((ws) => {
      const s = session(ws);
      return s.kind === "ready" && s.id === id;
    });
  }
  /**
   * Silent connections never keep a device out. A new one takes the place of the oldest from the same address or block,
   * and when all places are taken, of the oldest from the block that holds the most. A device answers within a second
   * or so.
   */
  makeRoom(from: string) {
    const blocks = new Map<string, { ws: WebSocket; from: string }[]>();
    let all = 0;
    for (const ws of this.sockets()) {
      const s = session(ws);
      if (s.kind !== "pending") continue;
      all++;
      const list = blocks.get(block(s.from));
      if (list) list.push({ ws, from: s.from });
      else blocks.set(block(s.from), [{ ws, from: s.from }]);
    }
    const age = (ws: WebSocket) => {
      const s = session(ws);
      return s.kind === "pending" ? s.deadline : Infinity;
    };
    const near = blocks.get(block(from)) ?? [];
    const own = near.filter((x) => x.from === from);
    let crowd =
      own.length >= waitingEach
        ? own
        : near.length >= waitingBlock
          ? near
          : undefined;
    if (!crowd && all >= waiting)
      for (const list of blocks.values())
        if (!crowd || list.length > crowd.length) crowd = list;
    crowd
      ?.reduce((a, b) => (age(b.ws) < age(a.ws) ? b : a))
      .ws.close(1013, "make room");
  }
  async fetch(req: Request) {
    const url = new URL(req.url);
    const id = /^\/admin\/([a-f0-9]{64})$/.exec(url.pathname)?.[1];
    if (id && (req.method === "PUT" || req.method === "DELETE")) {
      if (req.method === "PUT") {
        if (this.allowed.size >= 64 && !this.allowed.has(id))
          return response(409);
        this.allowed.add(id);
      } else {
        this.allowed.delete(id);
        this.peer(id)?.close(1008, "revoked");
      }
      await this.ctx.storage.put("ids", [...this.allowed]);
      return response(204);
    }
    if (
      url.pathname !== "/relay" ||
      req.method !== "GET" ||
      req.headers.get("upgrade")?.toLowerCase() !== "websocket"
    )
      return response(400);
    if (
      !req.headers
        .get("sec-websocket-protocol")
        ?.split(",")
        .some((x) => x.trim() === protocol)
    )
      return response(426, "Requires " + protocol);
    const now = Date.now();
    this.makeRoom(origin(req));
    const { 0: client, 1: ws } = new WebSocketPair();
    // Short random connection tags fit 64 recipient references in a 2 KiB attachment.
    this.ctx.acceptWebSocket(ws, [
      bytesToHex(crypto.getRandomValues(new Uint8Array(8))),
    ]);
    const nonce = crypto.getRandomValues(new Uint8Array(16));
    ws.serializeAttachment({
      kind: "pending",
      nonce,
      origin: url.origin.replace(/\.$/, "") + "/",
      deadline: now + 10000,
      from: origin(req),
      start: now,
      count: 0,
      bytes: 0,
    } satisfies Session);
    ws.send(Uint8Array.of(0, ...nonce));
    if ((await this.ctx.storage.getAlarm()) === null)
      await this.ctx.storage.setAlarm(now + 10000);
    return new Response(null, {
      status: 101,
      webSocket: client,
      headers: { "Sec-WebSocket-Protocol": protocol },
    });
  }
  async alarm() {
    let next = Infinity;
    for (const ws of this.sockets()) {
      const s = session(ws);
      if (s.kind === "pending") {
        if (s.deadline <= Date.now()) ws.close(1008, "timeout");
        else next = Math.min(next, s.deadline);
      }
    }
    if (Number.isFinite(next)) await this.ctx.storage.setAlarm(next);
  }
  webSocketMessage(ws: WebSocket, data: ArrayBuffer | string) {
    if (!active(ws)) return;
    if (typeof data === "string" || data.byteLength > 65536)
      return ws.close(1009, "binary packet limit");
    const b = new Uint8Array(data),
      s = session(ws),
      now = Date.now();
    if (s.kind === "pending") {
      const key = b.slice(1, 33),
        id = bytesToHex(key);
      const digest = blake3
        .create({
          context: utf8ToBytes("iroh-relay handshake v3 challenge signature"),
        })
        .update(s.nonce)
        .update(utf8ToBytes(s.origin))
        .digest();
      if (
        now >= s.deadline ||
        b.length !== 98 ||
        b[0] !== 1 ||
        b[33] !== 64 ||
        !this.allowed.has(id) ||
        !ed25519.verify(b.slice(34), digest, key, { zip215: false })
      ) {
        ws.send(Uint8Array.of(3, 6, ...utf8ToBytes("denied")));
        return ws.close(1008, "denied");
      }
      this.peer(id)?.close(1008, "replaced");
      ws.serializeAttachment({
        kind: "ready",
        sent: [],
        id,
        start: now,
        count: 0,
        bytes: 0,
      } satisfies Session);
      return ws.send(Uint8Array.of(2));
    }
    if (now - s.start >= 1000) {
      s.start = now;
      s.count = s.bytes = 0;
    }
    if (++s.count > 512 || (s.bytes += b.length) > 4 * 1024 * 1024)
      return ws.close(1008, "rate");
    ws.serializeAttachment(s);
    if ((b[0] === 9 || b[0] === 10) && b.length === 9) {
      if (b[0] === 9) {
        b[0] = 10;
        ws.send(b);
      }
      return;
    }
    if ((b[0] !== 4 && b[0] !== 5) || b.length < (b[0] === 4 ? 34 : 36))
      return ws.close(1002, "invalid frame");
    const dst = b.slice(1, 33),
      peer = this.peer(bytesToHex(dst));
    if (!peer) return;
    b[0] += 2;
    b.set(hexToBytes(s.id), 1);
    peer.send(b);
    const tag = this.ctx.getTags(peer)[0];
    if (!s.sent.includes(tag)) {
      if (s.sent.length >= 64)
        s.sent = s.sent.filter((t) => this.ctx.getWebSockets(t).some(active));
      s.sent.push(tag);
      ws.serializeAttachment(s);
    }
  }
  webSocketClose(ws: WebSocket, code: number, reason: string) {
    if (active(ws)) ws.close(1000);
    const s = session(ws);
    if (s.kind !== "ready" || this.peer(s.id)) return;
    const gone = Uint8Array.of(8, ...hexToBytes(s.id));
    for (const tag of s.sent)
      for (const peer of this.ctx.getWebSockets(tag))
        if (active(peer)) peer.send(gone);
  }
  webSocketError(ws: WebSocket) {
    if (active(ws)) ws.close(1011);
  }
}

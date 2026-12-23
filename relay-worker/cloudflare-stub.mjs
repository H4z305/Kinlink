// A stand-in for api.cloudflare.com on this PC, for the tests of "Make my relay". It follows the documented answers and
// error numbers, and runs what Kinlink uploads in the real Workers runtime, so the relay it "hosts" is a working one.
// It prints its port and the relay's address, and ends when its input closes. Nothing here reaches the internet.
//   POST /stub/set    changes how it behaves: any of the fields of `mood` below
//   POST /stub/reset  an empty account again
//   GET  /stub/state  what it holds and every call it saw, without authorization values
import http from "node:http";
import { randomBytes, timingSafeEqual } from "node:crypto";
import { Miniflare, Response, convertV4MiniflareOptions } from "miniflare";

const HOME = "0a".repeat(16),
  OTHER = "0b".repeat(16);
const hex = (n) => randomBytes(n).toString("hex");
const calm = () => ({
  token: "", // the one token that works
  rights: ["account", "workers"], // "account" sees accounts, "workers" changes Workers, "tokens" and "kv" are too much
  accounts: 1,
  unverified: false,
  takenNames: 0, // so many workers.dev names are refused as taken
  fail: null, // { on: "PUT scripts", how: 429 | 503 | "drop" | "drop-after" | "html" | "lie" | "redirect" | "huge", times: 1 }
});
let mood = calm(),
  subdomain = {},
  scripts = {},
  calls = [];

const offline = { cf: false, telemetry: { enabled: false }, outboundService: () => new Response("No network in this test", { status: 451 }) };
const EMPTY = { modules: true, script: "export default { fetch() { return new Response(null, { status: 404 }); } }", compatibilityDate: "2026-10-01" };
const options = (o) => convertV4MiniflareOptions({ host: "::1", port: 0, ...offline, ...o });
const relay = new Miniflare(options(EMPTY));
const relayUrl = (await relay.ready).origin + "/";
// Only a published Worker answers at the relay's address.
async function serve() {
  const w = Object.values(scripts).find((w) => w.published && w.ours);
  await relay.setOptions(
    options(w ? { modules: true, script: w.code, compatibilityDate: w.meta.compatibility_date, durableObjects: { ROOM: { className: w.classes[0], useSQLite: true } }, bindings: { ADMIN_SECRET: w.secret } } : EMPTY),
  );
  if ((await relay.ready).origin + "/" !== relayUrl) throw new Error("the relay moved");
}

const no = (status, code, message) => ({ status, body: { success: false, errors: [{ code, message }], messages: [], result: null } });
const yes = (result) => ({ status: 200, body: { success: true, errors: [], messages: [], result } });
const denied = () => no(403, 10000, "Authentication error");

/// The parts of an upload, by name. Strict on purpose: a sloppy body should fail here and not at Cloudflare.
function parts(type, body) {
  const edge = /^multipart\/form-data; boundary=([\w-]{1,70})$/.exec(type)?.[1];
  if (!edge) return null;
  const text = body.toString("utf8");
  if (!text.startsWith(`--${edge}\r\n`) || !text.endsWith(`\r\n--${edge}--\r\n`)) return null;
  const found = {};
  for (const part of text.slice(edge.length + 4, -(edge.length + 8)).split(`\r\n--${edge}\r\n`)) {
    const cut = part.indexOf("\r\n\r\n");
    const head = part.slice(0, cut);
    found[/name="([^"]+)"/.exec(head)?.[1]] = { type: /Content-Type: (.+)/.exec(head)?.[1], text: part.slice(cut + 4) };
  }
  return found;
}
async function upload(name, type, body) {
  const p = parts(type, body);
  let meta;
  try {
    meta = JSON.parse(p.metadata.text);
  } catch {
    return no(400, 10026, "Could not parse request body");
  }
  const main = p[meta.main_module];
  if (main?.type !== "application/javascript+module") return no(400, 10021, "No such module");
  const old = scripts[name];
  const step = meta.migrations;
  if (Array.isArray(step)) return no(400, 10021, "migrations must be an object");
  if (step && (step.old_tag || "") !== (old?.migration_tag || "")) return no(412, 10079, "migration tag precondition failed");
  const classes = [...(old?.classes || []), ...(step?.new_sqlite_classes || [])];
  if (new Set(classes).size !== classes.length) return no(400, 10074, "class exists");
  for (const b of meta.bindings) if (b.type === "durable_object_namespace" && !classes.includes(b.class_name)) return no(400, 10061, "no such class");
  if ((meta.tags || []).some((t) => /[,&]/.test(t))) return no(400, 10021, "bad tag");
  scripts[name] = {
    tag: old?.tag || hex(16),
    tags: meta.tags || [],
    migration_tag: step?.new_tag || old?.migration_tag,
    classes,
    code: main.text,
    meta: { ...meta, bindings: meta.bindings.map(({ text, ...b }) => b) },
    secret: meta.bindings.find((b) => b.name === "ADMIN_SECRET")?.text,
    published: old?.published || false,
    previews: old?.previews ?? true,
    uploads: (old?.uploads || 0) + 1,
    ours: true,
  };
  await serve();
  return yes({ id: name, etag: hex(16) });
}
async function answer(method, path, headers, body) {
  const said = Buffer.from(headers.authorization || ""),
    want = Buffer.from("Bearer " + mood.token);
  const known = mood.token && said.length === want.length && timingSafeEqual(said, want);
  if (path === "/user/tokens/verify") return known ? yes({ id: hex(16), status: "active" }) : no(401, 1000, "Invalid API Token");
  if (!known) return no(403, 9109, "Invalid access token");
  const may = (right) => mood.rights.includes(right);
  if (path === "/user/tokens") return may("tokens") ? yes([]) : no(403, 9109, "Unauthorized to access requested resource");
  if (path === "/accounts") return yes(may("account") ? [{ id: HOME, name: "Sam's Account" }, { id: OTHER, name: "Work\u202e <b>" }].slice(0, mood.accounts) : []);
  const [, account, rest] = /^\/accounts\/([0-9a-f]{32})\/(.+)$/.exec(path) || [];
  if (!account || (account === OTHER && mood.accounts < 2)) return denied();
  if (rest === "storage/kv/namespaces") return may("kv") ? yes([]) : denied();
  if (!may("workers")) return denied();
  if (mood.unverified && method !== "GET") return no(403, 10034, "workers.api.error.email_verification_required");
  if (rest === "workers/subdomain") {
    if (method === "GET") return subdomain[account] ? yes({ subdomain: subdomain[account] }) : no(404, 10007, "not found");
    if (subdomain[account]) return no(409, 10036, "already has a subdomain");
    if (mood.takenNames-- > 0) return no(409, 10031, "unavailable");
    subdomain[account] = JSON.parse(body).subdomain;
    return yes({ subdomain: subdomain[account] });
  }
  if (rest === "workers/scripts" && method === "GET")
    return yes(Object.entries(scripts).map(([id, w]) => ({ id, tag: w.tag, tags: w.tags, migration_tag: w.migration_tag })));
  const [, name, sub] = /^workers\/scripts\/([a-z0-9_][a-z0-9_-]*)(\/subdomain)?$/.exec(rest) || [];
  if (!name) return no(404, 7003, "No route for the URI");
  if (method === "PUT" && !sub) return upload(name, headers["content-type"] || "", body);
  if (!scripts[name]) return no(404, 10007, "not found");
  if (method === "POST" && sub) {
    const o = JSON.parse(body);
    Object.assign(scripts[name], { published: o.enabled, previews: o.previews_enabled });
    await serve();
    return yes(o);
  }
  if (method === "DELETE" && !sub) {
    delete scripts[name];
    await serve();
    return { status: 200, body: "" }; // as documented: no body
  }
  return no(405, 10405, "Method not allowed");
}
const server = http.createServer(async (req, res) => {
  const chunks = [];
  for await (const c of req) chunks.push(c);
  const body = Buffer.concat(chunks);
  const url = new URL(req.url, "http://x");
  const send = (status, value) => res.writeHead(status, { "content-type": "application/json" }).end(value === "" ? "" : JSON.stringify(value));
  try {
    if (url.pathname === "/stub/state") return send(200, { mood: { ...mood, token: undefined }, subdomain, calls, scripts: Object.fromEntries(Object.entries(scripts).map(([k, { code, secret, ...w }]) => [k, { ...w, size: code.length }])) });
    if (url.pathname === "/stub/set") {
      const { script, unlist, home, ...rest } = JSON.parse(body);
      Object.assign(mood, rest);
      if (home) subdomain[HOME] = home;
      // A Worker the owner has already: ours only in name, or one of ours that was changed by hand.
      if (script) scripts[script.name] = { ...(scripts[script.name] || { classes: [], code: "", meta: {}, uploads: 0, tags: [], tag: hex(16) }), ...script };
      if (unlist) delete scripts[unlist];
      await serve();
      return send(200, true);
    }
    if (url.pathname === "/stub/reset") {
      [mood, subdomain, scripts, calls] = [calm(), {}, {}, []];
      await serve();
      return send(200, true);
    }
    const path = url.pathname.replace(/^\/client\/v4/, "");
    if (path === url.pathname) return send(404, "");
    const short = `${req.method} ${path.replace(/^\/accounts\/[0-9a-f]{32}\/(workers\/)?/, "")}`;
    calls.push(short);
    const f = mood.fail;
    const hit = f && f.times !== 0 && short.startsWith(f.on);
    if (hit) f.times = (f.times ?? 1) - 1;
    if (hit && f.how === "drop") return req.socket.destroy();
    if (hit && f.how === "html") return res.writeHead(200, { "content-type": "text/html" }).end("<html>hello</html>");
    if (hit && f.how === "lie") return send(200, { success: true, errors: [], messages: [], result: f.result });
    if (hit && f.how === "redirect") return res.writeHead(307, { location: `http://127.0.0.1:${server.address().port}/stolen` }).end();
    if (hit && f.how === "huge") return res.writeHead(200).end(Buffer.alloc(9 * 1024 * 1024, 32));
    if (hit && typeof f.how === "number") return send(f.how, no(f.how, 971, "stub").body);
    const { status, body: out } = await answer(req.method, path, req.headers, body);
    if (hit && f.how === "drop-after") return req.socket.destroy();
    send(status, out);
  } catch (e) {
    console.error(e);
    send(500, { success: false, errors: [], messages: [], result: null });
  }
});
await new Promise((r) => server.listen(0, "127.0.0.1", r));
console.log(JSON.stringify({ port: server.address().port, relay: relayUrl }));
process.stdin.resume();
process.stdin.on("end", async () => {
  server.closeAllConnections();
  await relay.dispose();
  process.exit(0);
});

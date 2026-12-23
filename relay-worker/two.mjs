// Two copies of the relay Worker on this PC, standing in for the public relays. It prints both addresses, allows the
// given IDs, and ends when its input closes. Usage: node two.mjs [ID ...]
import { build, stop } from "esbuild";
import { Miniflare, Response, convertV4MiniflareOptions } from "miniflare";
const secret = (crypto.randomUUID() + crypto.randomUUID()).replaceAll("-", "");
const bundle = await build({
  entryPoints: ["index.ts"],
  external: ["cloudflare:workers"],
  bundle: true,
  format: "esm",
  write: false,
}).finally(stop);
const servers = [1, 2].map(
  () =>
    new Miniflare(
      convertV4MiniflareOptions({
        host: "::1",
        port: 0,
        cf: false,
        telemetry: { enabled: false },
        outboundService: () => new Response("No network in this test", { status: 451 }),
        modules: true,
        script: bundle.outputFiles[0].text,
        compatibilityDate: "2026-10-01",
        durableObjects: { ROOM: { className: "Room", useSQLite: true } },
        bindings: { ADMIN_SECRET: secret },
      }),
    ),
);
const urls = [];
for (const server of servers) {
  const base = (await server.ready).origin;
  for (const id of process.argv.slice(2)) {
    const res = await fetch(`${base}/admin/${id}`, { method: "PUT", headers: { Authorization: "Bearer " + secret } });
    if (res.status !== 204) throw new Error("admin " + res.status);
  }
  // No feed bucket is set up here, as in the public guide.
  if ((await fetch(base + "/feed/latest.json")).status !== 404) throw new Error("feed without a bucket");
  urls.push(base + "/");
}
console.log(JSON.stringify({ urls, secret }));
process.stdin.resume();
process.stdin.on("end", async () => {
  await Promise.all(servers.map((s) => s.dispose()));
  process.exit(0);
});

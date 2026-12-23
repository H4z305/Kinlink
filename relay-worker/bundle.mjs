// Writes relay.js: index.ts and its two libraries as the one file that Kinlink carries and uploads for "Make my relay".
// Run it after changing index.ts or a dependency. "node bundle.mjs --check" fails when relay.js is not what they give.
import { readFile, writeFile } from "node:fs/promises";
import { build, stop } from "esbuild";
const { outputFiles } = await build({
  entryPoints: ["index.ts"],
  external: ["cloudflare:workers"],
  bundle: true,
  format: "esm",
  target: "es2022",
  legalComments: "inline",
  banner: { js: "// Made by relay-worker/bundle.mjs from index.ts. Do not edit." },
  write: false,
}).finally(stop);
const text = outputFiles[0].text;
if (process.argv[2] !== "--check") {
  await writeFile("relay.js", text);
  console.log(`relay.js, ${text.length} characters`);
} else if ((await readFile("relay.js", "utf8")).replaceAll("\r\n", "\n") !== text) {
  console.error("relay.js is not what index.ts gives. Run: node bundle.mjs");
  process.exitCode = 1;
} else console.log("PASS relay.js is built from index.ts");

// How friends reach each other, as the owner sees it: setup, a mismatch, Settings and Friends. The page runs with a
// mocked bridge that records every call, so nothing here can touch a network. English and Arabic, light and dark.

const { chromium } = require("playwright");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const out = path.join(__dirname, "../screenshots/v1-public");
const ORIGIN = "https://kinlink.invalid/";
fs.mkdirSync(out, { recursive: true });

function bridge([lang, theme]) {
  localStorage.lang = lang;
  localStorage.theme = theme;
  window.calls = [];
  window.fix = { host: { hosting: false }, said: { ok: true }, setup: true, relay: "disabled", pending: null, friends: [], via: { match: true } };
  const me = "3f9a".repeat(16);
  window.__TAURI_INTERNALS__ = {
    invoke: async (_, { args }) => {
      calls.push(args);
      const [a, b] = args;
      if (a === "boot")
        return fix.setup ? { setup: true, defaultRelay: null } : { id: me, relay: fix.relay, pending: fix.pending, existing: false, availability: "available" };
      if (a === "create") {
        fix.setup = false;
        fix.relay = b === "private" ? "disabled" : b;
        fix.pending = b === "private" ? args[2] : null;
        return { id: me };
      }
      if (a === "relay") {
        fix.relay = b === "later" ? "disabled" : b === "private" ? `self_hosted(${args[2]})` : b;
        fix.pending = b === "later" ? args[2] : null;
        return { relay: fix.relay, ready: b !== "later" };
      }
      if (a === "wizard") return b === "get" ? { status: "done", step: 0, answers: {}, touched: {} } : true;
      if (a === "host") return b === "state" ? fix.host : b === "save" || b === "allow" || b === "remove" ? fix.said : { ok: true };
      if (a === "reveal") return { sas: "12345 67890", id: "7c21".repeat(16) };
      if (a === "accept") return { id: "7c21".repeat(16), offline_notice: "ab".repeat(32) };
      if (a === "activate") return ((fix.relay = `self_hosted(${fix.pending})`), (fix.pending = null), { ready: true });
      if (a === "revoke") return ((fix.friends = []), { revoked: b });
      if (a === "via") return fix.via;
      if (a === "join") {
        const t = fix.wanted.theirs;
        fix.relay = t.kind === "public" ? "n0" : t.kind === "lan" ? "lan" : "disabled";
        fix.pending = t.kind === "own" ? t.url : null;
      }
      if (a === "redeem" || a === "join") return { response: "ab".repeat(90), id: "7c21".repeat(16) };
      if (a === "invite") return { invite: "cd".repeat(110) };
      if (a === "friends") return fix.friends;
      if (a === "tour") return { state: "done" };
      if (a === "about") return { version: "0.7.0", windows: "", github: false, walls: false };
      if (a === "relay-guide") return "# Host your own Kinlink relay on Cloudflare";
      if (a === "update") return { version: "0.7.0", feed: "https://updates.example.org/latest.json", installed: true, auto: true, waiting: null };
      if (a === "telegram") return { linked: false, replies: {}, modes: {} };
      if (a === "settings")
        return {
          days: 90, home: "C:\\Users\\Sam\\AppData\\Roaming\\Kinlink", relay: fix.relay, now: { status: "available", back: "" }, calendar: { on: false },
          prefs: {
            status: "available", back: "", status_label: "", notify: true, digest: false, rate: 3, quiet_start: "", quiet_end: "", cap: 10, routine_days: 7,
            tray: true, hide: true, autostart: false, feedback_to: "", elauncher: false, calendar: "",
            prayer: { on: false, city: "makkah", lat: 0, lon: 0, method: "umm_al_qura", hanafi: false, before: [5, 5, 5, 5, 5], after: [30, 20, 20, 20, 25] },
            social: { approval: false, arabic: false, friday: false, majlis: false, ping: false, volume: 35 },
          },
        };
      if (a === "social") return { friday: "2026-12-18", friends: 1, total: { pings: 4, asks: 2, sessions: 0 }, sessions: [], health: { score: 90, delta: 0, secrets: true } };
      if (a === "prayer") return { cities: [], methods: [], times: [] };
      if (a === "tray") return { enabled: true };
      if (["media", "voice", "majlis", "project", "shelf", "preview"].includes(a)) return [];
      return {};
    },
  };
}

(async () => {
  const browser = await chromium.launch({ channel: "chrome", headless: true, args: ["--disable-background-networking"] });
  let shots = 0;
  const run = async (lang, theme) => {
    const page = await browser.newPage({ viewport: { width: 1120, height: 860 } });
    page.setDefaultTimeout(5000);
    const errors = [];
    page.on("pageerror", (e) => errors.push(e.message));
    await page.route("**/*", (route) => {
      const url = new URL(route.request().url());
      const file = url.pathname.slice(1) || "index.html";
      if (url.origin + "/" !== ORIGIN || !/^[a-z0-9.-]+\.(js|html|css|woff2)$/.test(file)) return route.abort();
      return route.fulfill({ path: path.join(__dirname, "ui", file) });
    });
    await page.addInitScript(bridge, [lang, theme]);
    const T = (en, ar) => (lang === "ar" ? ar : en);
    const press = async (name) => {
      await page.getByRole("button", { name, exact: true }).click();
      await page.locator("body:not([aria-busy])").waitFor();
    };
    const see = (text) => page.getByText(text, { exact: false }).first().waitFor();
    const pick = (value) => page.locator(`input[name=relay][value="${value}"]`).check();
    const relays = () => page.evaluate(() => calls.filter((c) => c[0] === "relay" || c[0] === "create"));
    const hostCalls = () => page.evaluate(() => calls.filter((c) => c[0] === "host" && c[1] !== "state"));
    const snap = async (name, box) => {
      const body = await page.locator("body").innerText();
      assert(!/[٠-٩۰-۹]/.test(body), "Western digits only");
      assert(!/undefined|\[object|NaN/.test(body), name + ": " + body.match(/.{30}(undefined|\[object|NaN).{0,30}/)?.[0]);
      assert(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth), name + " scrolls sideways");
      if (lang === "ar") assert(!/\b(relay|network|choice|friend)\b/i.test(body.replace(/https?:\S+/g, "")), "untranslated English on " + name);
      await page.evaluate(() => document.activeElement?.blur());
      const file = path.join(out, `${name}-${lang}-${theme}.png`);
      if (box) await page.locator(box).screenshot({ path: file, animations: "disabled" });
      else await page.screenshot({ path: file, fullPage: true, animations: "disabled" });
      shots++;
    };
    const load = async (state) => {
      await page.goto(ORIGIN);
      await page.locator("body:not([aria-busy])").waitFor();
      if (state) {
        await page.evaluate(async (s) => {
          Object.assign(fix, { setup: false }, s);
          await show(0);
        }, state);
        await page.locator("body:not([aria-busy])").waitFor();
      }
    };

    // Setup: a friend's invite, three choices and "decide later", none taken for the owner, and no step without one.
    await page.setViewportSize({ width: 1120, height: 1430 }); // the whole step, with its button in place
    await load();
    const create = T("Create identity", "إنشاء الهوية");
    assert.equal(await page.locator("input[name=relay]").count(), 5);
    assert.equal(await page.locator("input[name=relay]:checked").count(), 0);
    await snap("setup-choice");
    await press(create);
    await see(T("Choose how friends reach this PC, or pick Decide later.", "اختر كيف يصل أصدقاؤك إلى هذا الجهاز، أو اختر «أقرّر لاحقًا»."));
    assert.deepEqual(await relays(), [], "nothing is created or contacted without a choice");
    assert.deepEqual(await page.locator("input[name=relay]").evaluateAll((l) => l.map((i) => i.value)), ["invite", "private", "n0", "lan", "disabled"], "own relay comes first of the ways to connect");
    for (const value of ["n0", "private", "lan"]) {
      await pick(value);
      const sees = page.getByText(T("Whoever runs the relay can still see both IP addresses", "يستطيع من يشغّل الخادم رؤية عنواني IP"), { exact: false });
      assert.equal(await sees.isVisible(), value !== "lan", value);
      assert.equal(await page.locator(".field-error").innerText(), "", "the hint goes once something is chosen");
      await snap("setup-" + value);
    }
    await pick("invite");
    await snap("setup-invited");
    await pick("private");
    assert(await page.locator('input[name=host][value="make"]').isChecked());
    assert.equal(await page.locator('.reach-own input[type="url"]').isVisible(), false, "nothing to fill in for a relay Kinlink makes");
    await page.locator('input[name=host][value="me"]').check();
    const secretBox = page.locator('.reach-own input[type="password"]');
    await page.locator('.reach-own input[type="url"]').fill("https://kinlink-relay.example.workers.dev");
    await secretBox.fill("s3cret".repeat(6));
    await snap("setup-own-host");
    // A refused secret: the identity exists, the owner is told, and the secret is gone from the page.
    await page.evaluate(() => (fix.said = { ok: false, why: "secret" }));
    await press(create);
    await see(T("The relay refused this admin secret", "رفض الخادم هذا الرمز السري"));
    assert.deepEqual(await relays(), [["create", "private", "https://kinlink-relay.example.workers.dev"]]);
    assert.deepEqual(await hostCalls(), [["host", "save", "https://kinlink-relay.example.workers.dev", "s3cret".repeat(6)]]);
    assert(!(await page.content()).includes("s3crets3cret"));
    await load();
    await pick("n0");
    await press(create);
    assert.deepEqual(await relays(), [["create", "n0", ""]]);
    // Invited: straight to the one thing left to do, with nothing chosen or contacted until the invite is here.
    await load();
    await pick("invite");
    await press(create);
    await see(T("Paste your friend's invite", "الصق دعوة صديقك"));
    assert.deepEqual(await relays(), [["create", "disabled", ""]]);
    await snap("join");

    await page.setViewportSize({ width: 1120, height: 860 });
    // A friend's code that names another choice: said at once, with nothing redeemed until it is settled.
    const invite = "ef".repeat(100);
    for (const [name, relay, via] of [
      ["differs-lan", "n0", { mine: { kind: "public" }, theirs: { kind: "lan" }, match: false }],
      ["differs-public", "lan", { mine: { kind: "lan" }, theirs: { kind: "public" }, match: false }],
      ["differs-own", "n0", { mine: { kind: "public" }, theirs: { kind: "own", url: "https://relay.example.org/" }, match: false }],
      ["differs-guest", "disabled", { mine: null, theirs: { kind: "own", url: "https://kinlink-relay.example.workers.dev/", local: false }, match: false }],
      ["differs-local", "disabled", { mine: null, theirs: { kind: "own", url: "https://10.0.0.2/", local: true }, match: false }],
      ["differs-none", "disabled", { mine: null, theirs: { kind: "public" }, match: false }],
    ]) {
      await load({ relay, via });
      await page.evaluate(() => show(1));
      if (relay === "disabled") {
        await see(T("Choose how friends reach you first", "اختر أولًا كيف يصل إليك أصدقاؤك"));
        await snap("pair-no-choice");
      }
      await page.getByLabel(T("Invite or response code", "رمز الدعوة أو الرد")).fill(invite);
      await press(T("Redeem", "استخدام الرمز"));
      if (via.theirs.local) await see(T("Careful: this address is inside a private network", "انتبه: هذا العنوان داخل شبكة خاصة"));
      if (name === "differs-guest" || name === "differs-local") await see(T("Your friend hosts a relay", "صديقك يستضيف خادمًا وسيطًا"));
      else await see(relay === "disabled" ? T("You haven't yet", "ولم تختر أنت بعد") : T("You and your friend connect in different ways", "أنت وصديقك تتصلان بطريقتين مختلفتين"));
      assert.equal(await page.evaluate(() => calls.some((c) => c[0] === "redeem" || c[0] === "join")), false, "the code is still unused");
      assert.deepEqual(await relays(), [], "no switch without a click");
      await snap(name);
      await page.evaluate(() => (fix.wanted = fix.via));
      await page.locator("#page .card .primary").first().click();
      await page.waitForFunction(() => calls.some((c) => c[0] === "join"));
      // One request does both, so the choice can't outlive a pairing that fails.
      assert.deepEqual(await page.evaluate(() => calls.filter((c) => c[0] === "join")), [["join", invite]]);
      assert.deepEqual(await relays(), []);
      if (name !== "differs-guest") continue;
      // The guest's whole job from here: the receipt, the digits and a name. The relay starts by itself.
      await page.getByLabel(T("Receipt from your friend", "الإيصال من صديقك")).fill("ab.cd");
      await press(T("Check receipt", "تحقق من الإيصال"));
      await page.getByLabel(T("Name", "الاسم"), { exact: true }).fill("Rana");
      await press(T("Accept", "قبول"));
      await see(T("Your friend hosts the relay", "صديقك يستضيف الخادم"));
      assert.equal(await page.evaluate(() => calls.filter((c) => c[0] === "activate").length), 1);
      assert.deepEqual(await hostCalls(), []);
      await snap("paired-guest");
    }
    // The host: one click after the digits, never by itself.
    await load({ relay: "disabled", pending: "https://kinlink-relay.example.workers.dev/", host: { hosting: true } });
    await page.evaluate(() => {
      pair = { id: "7c21".repeat(16), sas: "12345 67890", receipt: "ab.cd" };
      pairAt = Date.now();
      return show(1);
    });
    await page.getByLabel(T("Name", "الاسم"), { exact: true }).fill("Sam");
    await press(T("Accept", "قبول"));
    const allow = T("Allow this friend on my relay", "اسمح لهذا الصديق على خادمي");
    await see(allow);
    assert.deepEqual(await hostCalls(), [], "nobody is allowed without a click");
    await snap("paired-host");
    await page.evaluate(() => (fix.said = { ok: false, why: "silent" }));
    await press(allow);
    await see(T("The relay didn't answer", "لم يرد الخادم"));
    await page.evaluate(() => (fix.said = { ok: true }));
    await press(allow);
    await see(T("Allowed. Your friend can connect now.", "تم السماح، ويستطيع صديقك الاتصال الآن."));
    assert.deepEqual(await hostCalls(), [["host", "allow", "7c21".repeat(16)], ["host", "allow", "7c21".repeat(16)]]);

    // Settings and Friends after pairing.
    const sam = { id: "7c21".repeat(16), alias: "Sam", trust: "friend", online: false, paused: false, manual: false, activity: 0.02, via: "lan", reach: false };
    await load({ relay: "n0", friends: [sam] });
    await snap("start-connected-public");
    await page.evaluate(() => show(2));
    await see(T("You can't reach each other", "لا يستطيع أحدكما الوصول إلى الآخر"));
    await snap("friend-differs");
    await page.evaluate(() => show(6));
    const relay = page.locator("#relay-settings");
    for (const value of ["n0", "private", "lan", "disabled"]) {
      await relay.locator("select").selectOption(value);
      await snap("settings-" + value, "#relay-settings");
    }
    await relay.locator("select").selectOption("n0");
    await press(T("Apply", "تطبيق"));
    await page.locator("dialog[open]").waitFor();
    assert.deepEqual(await relays(), [], "the public relays need a yes");
    await snap("settings-public-confirm");
    // The daily look for updates is in plain sight and can be turned off.
    const daily = page.getByRole("switch", { name: T("Look for updates once a day", "ابحث عن تحديثات مرة كل يوم") });
    await page.evaluate(() => document.querySelector("dialog").close());
    assert(await daily.isChecked());
    await page.locator("article", { has: daily }).screenshot({ path: path.join(out, `settings-updates-${lang}-${theme}.png`) });
    await daily.uncheck();
    await page.waitForFunction(() => calls.some((c) => c.join() === "update,auto,off"));
    // Removing a friend asks about the relay, and only a yes takes them off.
    await load({ relay: "self_hosted(https://kinlink-relay.example.workers.dev/)", host: { hosting: true }, friends: [{ ...sam, via: "own", reach: true }] });
    await page.evaluate(() => show(6));
    await page.locator("#relay-settings").scrollIntoViewIfNeeded();
    await snap("settings-hosting", "#relay-settings");
    await page.evaluate(() => show(2));
    await press(T("Revoke", "إلغاء الإقران"));
    await page.locator("dialog").getByRole("button", { name: T("Unpair", "إلغاء الإقران"), exact: true }).click();
    await see(T("Take them off your relay too?", "إزالته من خادمك الوسيط أيضًا؟"));
    assert.deepEqual(await hostCalls(), []);
    await snap("relay-remove");
    await press(T("Take them off", "أزله"));
    await page.waitForFunction(() => calls.some((c) => c[0] === "host" && c[1] === "remove"));
    assert.deepEqual(errors, []);
    await page.close();
    console.log("PASS connection screens", lang, theme);
  };
  try {
    // Two pages at a time.
    await Promise.all([run("en", "light"), run("ar", "dark")]);
    await Promise.all([run("en", "dark"), run("ar", "light")]);
    console.log(`PASS ${shots} pictures`);
  } finally {
    await browser.close();
  }
})().catch((e) => {
  console.error(e);
  process.exitCode = 1;
});

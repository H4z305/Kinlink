// "Make my relay" and the shortest way to a first friend, as the owner sees them. The page runs with a mocked bridge
// that records every call, so nothing here can touch a network or Cloudflare. English and Arabic, light and dark.
// It also counts what a host and a guest have to click, paste and type.
const { chromium } = require("playwright");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const out = path.join(__dirname, "../screenshots/v1-relay");
const ORIGIN = "https://kinlink.invalid/";
const TOKEN = "cfut_PAGECANARY_a1B2c3D4e5F6g7H8i9J0k1L2m3N4o5P6";
const URL_ = "https://kinlink-relay-1a2b3c4d.example.workers.dev/";
fs.mkdirSync(out, { recursive: true });

function bridge([lang, theme, made]) {
  localStorage.lang = lang;
  localStorage.theme = theme;
  window.calls = [];
  window.clip = [];
  navigator.clipboard.writeText = async (v) => void clip.push(v);
  window.fix = { setup: true, relay: "disabled", pending: null, friends: [], host: { hosting: false, made: null, job: null }, via: { match: true } };
  // The job in Rust: a test moves it on and ends it.
  window.job = (step, accounts = []) => (fix.host.job = { step, accounts });
  window.finish = (v, host = {}) => {
    fix.host = { ...fix.host, job: null, ...host };
    if (v.ok && host.made && fix.relay === "disabled") fix.pending = made;
    window.endJob(v);
  };
  const me = "3f9a".repeat(16);
  window.__TAURI_INTERNALS__ = {
    invoke: async (_, { args }) => {
      calls.push(args);
      const [a, b] = args;
      if (a === "boot") return fix.setup ? { setup: true, defaultRelay: null } : { id: me, relay: fix.relay, pending: fix.pending, existing: false, availability: "available" };
      if (a === "create") return ((fix.setup = false), { id: me });
      if (a === "relay-guide") return "THE GUIDE";
      if (a === "relay") return ((fix.pending = b === "later" ? args[2] : null), { ready: false });
      if (a === "wizard") return b === "get" ? { v: 2, status: "skipped", step: 1, answers: { ais: [], work: [], subscriptions: [] }, touched: {} } : true;
      if (a === "host") {
        if (b === "state") return structuredClone(fix.host);
        if (b === "forget") return ((fix.host = { hosting: false, made: null, job: null }), (fix.relay = "disabled"), { ok: true });
        if (["make", "unmake", "finish"].includes(b)) return new Promise((r) => (window.endJob = r));
        return b.startsWith("token-") ? true : { ok: true };
      }
      if (a === "via") return fix.via;
      if (a === "invite") return { invite: "cd".repeat(110) };
      if (a === "join") return ((fix.pending = fix.via.theirs.url), { response: "ab".repeat(130), id: "7c21".repeat(16) });
      if (a === "redeem") return fix.pending && fix.host.hosting ? { receipt: "ab".repeat(32) + "." + "cd".repeat(32), sas: "12345 67890", id: "7c21".repeat(16), name: "friend" } : { response: "ab".repeat(130), id: "7c21".repeat(16) };
      if (a === "reveal") return { sas: "12345 67890", id: "7c21".repeat(16), name: "friend" };
      if (a === "accept") return { id: "7c21".repeat(16), offline_notice: "ab".repeat(32) };
      if (a === "activate") return ((fix.relay = `self_hosted(${fix.pending})`), (fix.pending = null), { ready: true });
      if (a === "friends") return fix.friends;
      if (a === "tour") return { state: "done" };
      if (a === "about") return { version: "0.7.0", windows: "", github: false, walls: false };
      if (a === "update") return { version: "0.7.0", feed: "", installed: true, auto: true, waiting: null };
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
      if (a === "prayer") return { cities: [], methods: [], times: [] };
      if (["media", "voice", "majlis", "project", "shelf", "preview"].includes(a)) return [];
      return {};
    },
  };
}

(async () => {
  const browser = await chromium.launch({ channel: "chrome", headless: true, args: ["--disable-background-networking"] });
  let shots = 0;
  const run = async (lang, theme) => {
    const page = await browser.newPage({ viewport: { width: 1120, height: 900 } });
    page.setDefaultTimeout(5000);
    const errors = [],
      logged = [];
    page.on("pageerror", (e) => errors.push(e.message));
    page.on("console", (m) => logged.push(m.text()));
    await page.route("**/*", (route) => {
      const url = new URL(route.request().url());
      const file = url.pathname.slice(1) || "index.html";
      if (url.origin + "/" !== ORIGIN || !/^[a-z0-9.-]+\.(js|html|css|woff2)$/.test(file)) return route.abort();
      return route.fulfill({ path: path.join(__dirname, "ui", file) });
    });
    await page.addInitScript(bridge, [lang, theme, URL_]);
    const T = (en, ar) => (lang === "ar" ? ar : en);
    let effort = { clicks: [], pastes: 0, typed: 0 };
    const idle = () => page.locator("body:not([aria-busy])").waitFor();
    const press = async (en, ar) => {
      effort.clicks.push(en);
      await page.getByRole("button", { name: T(en, ar), exact: true }).click();
      await idle();
    };
    const choose = async (name, value, en) => {
      effort.clicks.push(en);
      await page.locator(`input[name=${name}][value="${value}"]`).check();
    };
    // A real paste event, with the text the browser would put in the field when nobody stops it.
    const paste = async (selector, value) => {
      effort.pastes++;
      await page.locator(selector).evaluate((i, v) => {
        const data = new DataTransfer();
        data.setData("text", v);
        if (i.dispatchEvent(new ClipboardEvent("paste", { clipboardData: data, bubbles: true, cancelable: true }))) i.value = v;
      }, value);
      await page.waitForTimeout(30);
      await idle();
    };
    const see = (en, ar) => page.getByText(T(en, ar), { exact: false }).first().waitFor();
    const calls = (...first) => page.evaluate((f) => calls.filter((c) => f.every((x, i) => c[i] === x)), first);
    const clean = async (where) => {
      const held = await page.evaluate(() => document.documentElement.outerHTML + [...document.querySelectorAll("input")].map((i) => i.value).join() + JSON.stringify(mk) + JSON.stringify({ ...localStorage }) + JSON.stringify({ ...sessionStorage }) + clip.join());
      assert(!held.includes("PAGECANARY"), "the token is still in the page: " + where);
    };
    const snap = async (name, box) => {
      const body = await page.locator("body").innerText();
      assert(!/[٠-٩۰-۹]/.test(body), "Western digits only");
      assert(!/undefined|\[object|NaN/.test(body), name + ": " + body.match(/.{0,30}(undefined|\[object|NaN).{0,30}/)?.[0]);
      assert(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth), name + " scrolls sideways");
      if (lang === "ar") assert(!/\b(relay|account|friend|again|devices)\b/i.test(body.replace(/https?:\S+|kinlink-relay-\w+|Account Settings, Read|Sam.s Account/g, "")), "untranslated English on " + name);
      await clean(name);
      await page.evaluate(() => document.activeElement?.blur());
      const file = path.join(out, `${name}-${lang}-${theme}.png`);
      if (box) await page.locator(box).screenshot({ path: file, animations: "disabled" });
      else await page.screenshot({ path: file, fullPage: true, animations: "disabled" });
      shots++;
    };
    const load = async (state) => {
      effort = { clicks: [], pastes: 0, typed: 0 };
      await page.goto(ORIGIN);
      await idle();
      if (!state) return;
      const [to, more] = state;
      await page.evaluate(async ([to, more]) => {
        Object.assign(fix, { setup: false }, more);
        profile = await rpc("boot");
        if (to === 6 && fix.host?.made?.ready !== false) settingsAt = "connection";
        await show(to);
      }, [to, more]);
      await idle();
    };
    const secretField = '#relay-maker input[type="password"]';
    const step = async (name, accounts) => {
      await page.evaluate(([n, a]) => job(n, a), [name, accounts]);
      await page.waitForFunction((n) => mk.step === n, name);
    };
    const end = (v, host) => page.evaluate(([v, h]) => finish(v, h), [v, host]);
    const madeHost = (more = {}) => ({ hosting: true, url: URL_, made: { url: URL_, ready: true, waiting: false, old: false, ...more } });

    // The host, from the first page to a working connection.
    await load();
    await choose("relay", "n0", "I'll invite");
    await page.locator(".other-ways > summary").click();
    effort.clicks.push("Other ways");
    await choose("way", "private", "Own relay");
    await press("See what it does first", "اطّلع على التفاصيل أولًا");
    await see("What it creates there", "ما الذي سيُنشأ هناك");
    assert.deepEqual(await calls("host", "token-page"), [], "the browser opens only after a click");
    // Said before anything opens: how far it was tested, what a paid plan changes, and the way by hand.
    const experimental = ["Experimental: tested with a stand-in, not yet with the real Cloudflare. If it stops, nothing of yours is lost; you can set up a relay by hand or use the same Wi-Fi.", "لم يُختبر بعد مع Cloudflare نفسها"];
    await see(...experimental);
    await see("On a paid plan it doesn't stop, and requests can cost you money", "أما في الخطة المدفوعة فلا يتوقف، وقد تكلفك الطلبات مالًا");
    assert(!/minute|دقيق|دقائق/.test(await page.locator("#relay-maker").innerText()), "a time that nobody measured");
    await snap("1-offer");
    const byHand = async () => {
      await page.getByRole("button", { name: T("Set up a relay by hand", "إعداد خادم يدويًا"), exact: true }).click();
      await idle();
      assert.deepEqual((await calls("relay-guide")).at(-1), ["relay-guide", lang]);
      assert(await page.locator("#relay-maker .relay-guide").isVisible());
    };
    await byHand();
    await press("Make my relay", "أنشئ خادمي");
    assert.equal((await calls("host", "token-page")).length, 1);
    await snap("2-paste");
    await paste(secretField, TOKEN);
    assert.deepEqual(await calls("host", "make"), [["host", "make", TOKEN]], "handed over once");
    await clean("while it works");
    await step("upload");
    await snap("3-progress");
    await step("wait");
    await end({ ok: true, wide: false }, madeHost());
    await see("Your relay is ready", "خادمك جاهز");
    await snap("4-ready");
    await press("Invite a friend", "ادعُ صديقًا");
    assert.deepEqual(await page.evaluate(() => clip), ["cd".repeat(110)], "the invite is on the clipboard");
    await see("Invite copied", "نُسخت الدعوة");
    await snap("5-invite");
    await paste("#page input", "ab ".repeat(130) + "\n");
    assert.deepEqual((await calls("redeem"))[0][1], "ab".repeat(130), "a code broken up by a chat app still works");
    assert.equal((await page.evaluate(() => clip)).at(-1), "ab".repeat(32) + "." + "cd".repeat(32));
    await snap("6-digits-host");
    assert.equal(await page.locator('#page input[maxlength="96"]').inputValue(), "friend");
    await see("Accepting also allows this friend on your relay", "القبول يسمح أيضًا لهذا الصديق");
    assert.deepEqual(await calls("host", "allow"), [], "nobody is let in before the digits are accepted");
    await press("Accept", "قبول");
    await see("Allowed. Your friend can connect now.", "تم السماح");
    assert.deepEqual(await calls("host", "allow"), [["host", "allow", "7c21".repeat(16)]]);
    const host = effort;
    assert.deepEqual(host.clicks, ["I'll invite", "Other ways", "Own relay", "See what it does first", "Make my relay", "Invite a friend", "Accept"]);
    assert.deepEqual([host.pastes, host.typed], [2, 0]);

    // The guest.
    await load();
    await page.evaluate((url) => (fix.via = { mine: null, theirs: { kind: "own", url, local: false }, match: false }), URL_);
    await choose("relay", "invite", "I have an invite");
    await paste(".reach-ways:not([hidden]) input", "ef".repeat(130));
    assert.deepEqual([...(await calls("redeem")), ...(await calls("join"))], [], "the address is shown first");
    await press("Connect the way your friend does", "اتصل بطريقة صديقك");
    assert.equal((await page.evaluate(() => clip)).at(-1), "ab".repeat(130));
    await snap("7-response-guest");
    await paste("#page input", "ab".repeat(32) + "." + "cd".repeat(32));
    await see("Compare these digits aloud", "طابقا هذه الأرقام بصوت مسموع");
    await press("Accept", "قبول");
    await see("Your friend hosts the relay", "صديقك يستضيف الخادم");
    assert.deepEqual(effort, { clicks: ["I have an invite", "Connect the way your friend does", "Accept"], pastes: 2, typed: 0 });
    if (lang === "en" && theme === "light") {
      console.log(`COUNT host ${host.clicks.length} clicks, ${host.pastes} pastes, ${host.typed} typed: ${host.clicks.join(", ")}`);
      console.log(`COUNT guest ${effort.clicks.length} clicks, ${effort.pastes} pastes, ${effort.typed} typed: ${effort.clicks.join(", ")}`);
    }

    // Two accounts: the owner chooses, and may choose none.
    await load([1, {}]);
    await page.locator(".other-ways > summary").click();
    await press("Make my relay", "أنشئ خادمي");
    await press("Make my relay", "أنشئ خادمي");
    await paste(secretField, TOKEN);
    await step("pick", [{ id: "0a".repeat(16), name: "Sam's Account" }, { id: "0b".repeat(16), name: "\u202eWork <b>" }, { id: "0c".repeat(16), name: "Sam's Account" }]);
    await snap("pick-account");
    // C8: a name is no proof. The start of the ID is there, and hidden characters are codes.
    const names = await page.locator("#relay-maker .actions").first().getByRole("button").allInnerTexts();
    assert.deepEqual(names.map((n) => n.replace(/\s+/g, " ").trim()), ["Sam's Account 0a0a0a0a", "\\u202eWork <b> 0b0b0b0b", "Sam's Account 0c0c0c0c"]);
    assert.equal(await page.locator("#relay-maker b").count(), 0, "a name is only text");
    await page.getByRole("button", { name: "0a0a0a0a" }).click();
    assert.deepEqual(await calls("host", "pick"), [["host", "pick", "0a".repeat(16)]]);
    await end({ ok: false, why: "cancelled" });
    await see("No account was chosen", "لم يُختر أي حساب");
    await byHand();

    // Every reason to stop has its own sentence and a way on.
    for (const why of await page.evaluate(() => Object.keys(MK_WHY))) {
      await page.evaluate((w) => mkGo("bad", { task: "make", why: w, waiting: w === "slow", wide: w === "rights" }), why);
      const text = await page.locator("#relay-maker .card p").first().innerText();
      assert.equal(text, await page.evaluate((w) => t(...MK_WHY[w]), why));
      assert((await page.locator("#relay-maker button").count()) >= 1);
      // C5: whatever stopped it, a token that was sent still works until it is deleted. A Global API Key is no token.
      const reminder = page.locator("#relay-maker").getByRole("button", { name: T("Delete the token at Cloudflare", "احذف الرمز في Cloudflare"), exact: true });
      assert.equal(await reminder.count(), why === "key" ? 0 : 1, why);
      if (["key", "rights", "slow", "foreign", "offline"].includes(why)) await snap("stopped-" + why, "#relay-maker");
    }
    for (const code of [10021, 10037]) await page.evaluate((c) => mkGo("bad", { why: "refused", code: c, waiting: false, wide: false }), code);
    await see("as many Workers as its plan allows", "الحد الأقصى من برامج Worker");
    // Stopped after Cloudflare's part: no second token.
    await page.evaluate(() => mkGo("bad", { task: "make", why: "slow", waiting: true }));
    await press("Check again", "تحقق مرة أخرى");
    assert.equal((await calls("host", "finish")).length, 1);
    await end({ ok: true, wide: false }, madeHost());
    await see("Your relay is ready", "خادمك جاهز");
    // A token that can do too much is named, loudly.
    await page.evaluate((url) => mkGo("done", { task: "make", wide: true, url }), URL_);
    await see("can do much more in your account", "أن يفعل في حسابك أكثر");
    await snap("done-wide", "#relay-maker");
    await press("Delete the token at Cloudflare", "احذف الرمز في Cloudflare");
    assert.equal((await calls("host", "token-list")).length, 1);

    // Settings: offered with an own relay and none yet; afterwards updated and removed, each only after a yes.
    await load([6, {}]);
    assert.equal(await page.locator("#relay-maker .card").count(), 0);
    await page.locator('.jumps [data-to="connection"]').click();
    await page.locator("#relay-settings select").selectOption("private");
    await see("What it creates there", "ما الذي سيُنشأ هناك");
    await snap("settings-offer");
    await page.evaluate(() => show(1));
    await idle();
    await see("Use the free relays and make an invite", "استخدم الخوادم المجانية وأنشئ دعوة");
    await load([6, { relay: `self_hosted(${URL_})`, host: madeHost({ old: true }) }]);
    await page.locator('.jumps [data-to="connection"]').click();
    await snap("settings-made", "#relay-settings");
    for (const [task, open, sure, enYes, arYes, done] of [
      ["make", ["Update my relay", "حدّث خادمي"], "update", "Update it", "حدّثه", ["Your relay is up to date", "خادمك محدّث"]],
      ["unmake", ["Remove my relay", "أزل خادمي"], "remove", "Remove it", "أزله", ["Your relay is removed", "أُزيل خادمك"]],
    ]) {
      const before = (await calls("host", "token-page")).length;
      await press(...open);
      await page.locator("dialog[open]").waitFor();
      assert.equal((await calls("host", "token-page")).length, before, "nothing before the yes");
      await snap("confirm-" + sure);
      await press(enYes, arYes);
      await snap("paste-" + sure, "#relay-maker");
      await page.locator(secretField).fill(TOKEN);
      await press("Continue", "متابعة");
      assert.deepEqual((await calls("host", task)).at(-1), ["host", task, TOKEN]);
      if (task === "unmake") await step("remove");
      await page.evaluate((t) => t === "unmake" && (fix.relay = "disabled"), task);
      await end({ ok: true, wide: false }, task === "unmake" ? { hosting: false, url: null, made: null } : madeHost());
      await see(...done);
      await snap("settings-" + sure + "d", "#relay-maker");
      await press("Done", "تم");
    }
    await see("What it creates there", "ما الذي سيُنشأ هناك").catch(() => {});
    // C4: not in Cloudflare's list. Nothing is called removed, and only the owner's word lets go of it.
    await load([6, { relay: `self_hosted(${URL_})`, host: madeHost() }]);
    await press("Remove my relay", "أزل خادمي");
    await press("Remove it", "أزله");
    await paste(secretField, TOKEN);
    await end({ ok: false, why: "unlisted", wide: false }, madeHost());
    await see("Cloudflare's list doesn't name your relay", "لا تذكر قائمة Cloudflare خادمك");
    assert.equal(await page.getByText(T("Your relay is removed", "أُزيل خادمك")).count(), 0);
    assert((await page.locator("#relay-maker").innerText()).includes("kinlink-relay-1a2b3c4d"), "the name to look for");
    await snap("stopped-unlisted", "#relay-maker");
    assert.deepEqual(await calls("host", "forget"), []);
    await press("It isn't there. Forget it", "ليس هناك. انسَه");
    assert.deepEqual(await calls("host", "forget"), [["host", "forget", "gone"]]);
    assert.equal(await page.locator(".made-relay").count(), 0);
    // Closed in the middle: Settings says so and goes on.
    await load([6, { host: { hosting: false, made: { url: URL_, ready: false, waiting: false, old: false }, job: null } }]);
    await see("was stopped before it was done", "توقف قبل أن ينتهي");
    await snap("settings-half", "#relay-maker");
    assert.deepEqual(errors, []);
    assert(!logged.join().includes("PAGECANARY"), "the token is in the console");
    await page.close();
    console.log("PASS relay screens", lang, theme);
  };
  try {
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

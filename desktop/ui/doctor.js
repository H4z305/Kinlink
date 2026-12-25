// Doctor & quota. Each check is asked alone and has its own time, so one that fails or hangs never blanks the page.
/* Usage */
const ago = (secs) => {
  const m = Math.floor(secs / 60);
  if (m < 1) return t("just now", "الآن");
  if (m < 60) return t(m === 1 ? "1 minute ago" : `${m} minutes ago`, m === 1 ? "قبل دقيقة" : m === 2 ? "قبل دقيقتين" : `قبل ${m} ${m < 11 ? "دقائق" : "دقيقة"}`);
  const h = Math.floor(m / 60);
  if (h < 24) return t(h === 1 ? "1 hour ago" : `${h} hours ago`, h === 1 ? "قبل ساعة" : h === 2 ? "قبل ساعتين" : `قبل ${h} ${h < 11 ? "ساعات" : "ساعة"}`);
  return t("more than a day ago", "قبل أكثر من يوم");
};
const CODEX_SAID = {
  signed_out: ["Codex isn't signed in. Open Codex, sign in, then press Read again.", "لم تسجّل الدخول في Codex. افتح Codex وسجّل الدخول ثم اضغط «اقرأ من جديد»."],
  slow: ["Codex didn't answer within 20 seconds. Check your internet connection, then press Read again.", "لم يرد Codex خلال 20 ثانية. تحقق من الإنترنت ثم اضغط «اقرأ من جديد»."],
  odd: ["Codex answered with something Kinlink doesn't understand. Updating Codex may help. Until then you can enter the numbers yourself below.", "رد Codex بما لا يفهمه Kinlink. قد يفيد تحديث Codex. وحتى ذلك الحين يمكنك إدخال الأرقام بنفسك أدناه."],
  blocked: ["Windows couldn't start Codex. Check that it opens by itself, then press Read again.", "تعذّر على Windows تشغيل Codex. تأكد أنه يفتح وحده ثم اضغط «اقرأ من جديد»."],
};
function usageMeter(name, w) {
  const known = typeof w?.used === "number", pct = known ? Math.round(w.used) : 0;
  const tone = { AMBER: "warn", RED: "bad", CRITICAL: "bad" }[w?.band] || "good";
  const bar = cls(el("span", el("span")), "meter " + tone);
  bar.firstChild.style.setProperty("--fill", String(pct / 100));
  bar.setAttribute("role", "meter");
  bar.setAttribute("aria-label", name);
  for (const [k, v] of [["min", 0], ["max", 100], ["now", pct]]) bar.setAttribute("aria-value" + k, String(v));
  return cls(
    el(
      "div",
      el("span", name),
      bar,
      cls(text(known ? pct + "%" : "—", true), "num"),
      cls(el("span", known && w.reset * 1000 > Date.now() ? t("resets ", "يتجدد ") + moment(w.reset) : ""), "help"),
    ),
    "usage-meter",
  );
}
function usageAccount(name, p, note, ...more) {
  const read = p?.observed_at;
  return cls(
    el(
      "section",
      row(
        el("h3", name),
        read && !p.stale ? band(p.band) : null,
        read ? help(t("Read ", "قُرئ ") + ago(Date.now() / 1000 - read)) : null,
        p?.stale ? pill(t("Old", "قديم"), "warn") : null,
      ),
      read ? usageMeter(t("5 hours", "5 ساعات"), p["5h"]) : null,
      read ? usageMeter(t("7 days", "7 أيام"), p["7d"]) : null,
      note ? hint(note, "muted") : null,
      more.some(Boolean) ? actions(...more) : null,
    ),
    "usage-account",
  );
}
async function claudeHook() {
  const v = await rpc("usage", "claude", "preview");
  if (v.cannot)
    return say(
      v.cannot === "path"
        ? t("Kinlink's folder has characters that a status line can't hold. Enter the numbers yourself instead.", "في مسار Kinlink رموز لا يقبلها سطر الحالة. أدخل الأرقام بنفسك بدلًا من ذلك.")
        : t("Your status line is several commands in one, so Kinlink leaves it alone. Move them into a script file, or enter the numbers yourself.", "سطر الحالة لديك مكوّن من عدة أوامر، لذا لا يغيّره Kinlink. انقلها إلى ملف نصي، أو أدخل الأرقام بنفسك."),
      true,
    );
  confirmAction(
    t("Read Claude Code's limits?", "قراءة حدود Claude Code؟"),
    el(
      "div",
      hint(
        t(
          "Claude Code gives its usage numbers only to its status line. Kinlink can read them there: it adds itself to one entry of Claude Code's settings.",
          "لا يعطي Claude Code أرقام استهلاكه إلا لسطر الحالة. يستطيع Kinlink قراءتها هناك بإضافة نفسه إلى بند واحد في إعدادات Claude Code.",
        ),
      ),
      help([t("File: ", "الملف: "), code(v.file)]),
      el("h3", t("Now", "الآن")),
      v.before ? preview(v.before) : hint(t("No status line", "لا يوجد سطر حالة"), "muted"),
      el("h3", t("After", "بعد التغيير")),
      preview(v.after),
      help(
        t(
          v.before ? "Your own status line keeps working and gets the same input as before. Kinlink keeps only the percentages and reset times. You can turn this off here at any time." : "Kinlink then shows the percentages as your status line and keeps only those numbers. You can turn this off here at any time.",
          v.before ? "يستمر سطر الحالة الخاص بك في العمل بالمدخلات نفسها. لا يحفظ Kinlink إلا النسب وأوقات التجدد، ويمكنك إيقاف ذلك من هنا متى شئت." : "يعرض Kinlink عندئذ النسب في سطر الحالة ولا يحفظ سوى هذه الأرقام، ويمكنك إيقاف ذلك من هنا متى شئت.",
        ),
      ),
    ),
    t("Make this change", "نفّذ هذا التغيير"),
    async () => {
      await rpc("usage", "claude", "on", v.token);
      await show(5);
      say(t("On. The numbers appear after Claude Code's next answer.", "تم التفعيل. تظهر الأرقام بعد الرد التالي من Claude Code."));
    },
    "primary",
  );
  $("dialog").classList.add("wide");
  $("dialog").addEventListener("close", () => $("dialog").classList.remove("wide"), { once: true });
}
function usageByHand(p) {
  const number = (name, w) => {
    const f = field(name, { type: "number", dir: "ltr" });
    Object.assign(f.i, { min: 0, max: 100, step: 1, required: false, value: w?.used ?? "" });
    return cls(f.n, "field short"), f;
  };
  const short = number(t("5 hours, % used", "5 ساعات، % المستهلك"), p["5h"]), week = number(t("7 days, % used", "7 أيام، % المستهلك"), p["7d"]);
  const d = el(
    "details",
    el("summary", t("Enter the numbers yourself", "أدخل الأرقام بنفسك")),
    cls(
      el(
        "div",
        cls(
          el(
            "div",
            short.n,
            week.n,
            button(t("Save", "حفظ"), async () => {
              if (!short.i.reportValidity() || !week.i.reportValidity()) return;
              await rpc("usage", "manual", short.value, week.value);
              await show(5);
              say(t("Saved", "تم الحفظ"));
            }, "", ["Enter at least one number from 0 to 100.", "أدخل رقمًا واحدًا على الأقل من 0 إلى 100."]),
            p.observed_at ? button(t("Remove", "إزالة"), async () => (await rpc("usage", "manual", "clear"), show(5)), "quiet") : null,
          ),
          "row end",
        ),
        help(t("For any AI account. Your tool or its website shows these numbers.", "لأي حساب ذكاء اصطناعي. تجد هذه الأرقام في أداتك أو موقعها.")),
      ),
      "by-hand",
    ),
  );
  return d;
}
function usageBody(q, said) {
  const tools = q.tools || {}, { codex = {}, claude = {}, manual = {} } = q.pools, parts = [];
  if (tools.codex !== "not_installed") {
    const note = said === "reading" ? null : CODEX_SAID[said] ? t(...CODEX_SAID[said]) : null;
    parts.push(usageAccount("Codex", codex, note, said === "reading" ? spinner(t("Reading…", "جارٍ القراءة…")) : null));
  }
  if (tools.claude !== "not_installed") {
    const on = tools.claude === "on";
    parts.push(
      usageAccount(
        "Claude",
        claude,
        on
          ? claude.observed_at
            ? claude.stale
              ? t("The numbers come with Claude Code's answers. They are fresh again after its next one.", "تأتي الأرقام مع ردود Claude Code، وتتحدّث بعد رده التالي.")
              : null
            : t("On. The numbers appear after Claude Code's next answer.", "مفعّل. تظهر الأرقام بعد الرد التالي من Claude Code.")
          : tools.claude === "unreadable"
            ? t("Claude Code's settings file can't be read, so Kinlink leaves it alone. Enter the numbers yourself below.", "تتعذّر قراءة ملف إعدادات Claude Code، لذا لا يغيّره Kinlink. أدخل الأرقام بنفسك أدناه.")
            : t("Off. Kinlink can read the numbers from Claude Code's status line. You see the exact change first.", "غير مفعّل. يستطيع Kinlink قراءة الأرقام من سطر الحالة في Claude Code، وترى التغيير بدقة قبل تنفيذه."),
        on
          ? button(t("Turn off", "إيقاف"), async () => {
              await rpc("usage", "claude", "off");
              await show(5);
              say(t("Off. Claude Code's settings are as they were.", "تم الإيقاف. عادت إعدادات Claude Code كما كانت."));
            }, "quiet")
          : tools.claude === "off"
            ? button(t("Show the change", "عرض التغيير"), claudeHook)
            : null,
      ),
    );
  }
  if (manual.observed_at) parts.push(usageAccount(t("Entered by you", "أدخلتها بنفسك"), manual));
  if (!parts.length) parts.push(hint(t("No Codex or Claude Code on this PC. You can enter the numbers of any other tool yourself.", "لا يوجد Codex أو Claude Code على هذا الجهاز. يمكنك إدخال أرقام أي أداة أخرى بنفسك."), "muted"));
  if (q.others?.length) parts.push(help(t(["Not readable: ", ltr(q.others.join(", ")), ". These don't tell other programs what is left."], ["لا يمكن قراءتها: ", ltr(q.others.join(", ")), ". لا تخبر هذه الأدوات غيرها بما تبقّى."])));
  return [...parts, usageByHand(manual)];
}
function usageCard(q, r) {
  const hours = Math.round((q.tools?.old_after ?? 3600) / 3600);
  const body = cls(el("div"), "usage");
  const paint = (v, said) => body.replaceChildren(...usageBody(v, said));
  const read = async (how) => {
    paint(q, "reading");
    let said = "odd";
    try {
      said = (await rpc("usage", "refresh", how)).codex;
      q = { ...(await rpc("quota")), others: q.others };
    } finally {
      if (r === revision) paint(q, said);
    }
  };
  const again = button(t("Read again", "اقرأ من جديد"), () => read("now"), "quiet", null, "refresh");
  const c = card(
    t("Usage limits", "حدود الاستخدام"),
    {
      tag: q.tools?.codex === "not_installed" ? null : again,
      sub: t(
        "How much of your own AI allowance is used. Kinlink only advises. These numbers stay on this PC and never go to a friend.",
        "مقدار ما استهلكته من حصتك في أدوات الذكاء الاصطناعي. يكتفي Kinlink بالنصح. تبقى هذه الأرقام على جهازك ولا تصل إلى أي صديق.",
      ),
    },
    body,
    help(t(hours === 1 ? "Numbers older than an hour count as unknown." : `Numbers older than ${hours} hours count as unknown.`, hours === 1 ? "الأرقام الأقدم من ساعة تُعدّ غير معروفة." : `الأرقام الأقدم من ${hours} ساعات تُعدّ غير معروفة.`)),
  );
  paint(q);
  if (q.tools && q.tools.codex !== "not_installed") void read("open").catch(() => {});
  return c;
}

/* Checks */
/// key: [title, the words for each finding]. Findings come from src/doctor.rs as codes.
const CHECK_NAMES = {
  app: ["Kinlink", "Kinlink"],
  relay: ["Connection", "الاتصال"],
  clock: ["Clock", "الساعة"],
  directory: ["Data folder", "مجلد البيانات"],
  identity: ["Identity key", "مفتاح الهوية"],
  transcript: ["Encrypted history", "السجل المشفّر"],
  mcp: ["AI tools on this PC", "أدوات الذكاء على هذا الجهاز"],
  telegram: ["Telegram", "تيليجرام"],
  wsl2: ["Sandbox", "البيئة المعزولة"],
  orca: ["Orca", "Orca"],
};
const apart = (v) => {
  const s = Math.abs(v.seconds ?? 0);
  return s < 120 ? t(`${s} seconds`, `${s} ثانية`) : t(`${Math.round(s / 60)} minutes`, minutes(Math.round(s / 60)));
};
const FINDINGS = {
  app: (v) => t(`Version ${v.version}. WebView2 ${v.webview}.`, `الإصدار ${v.version}. نسخة WebView2 هي ${v.webview}.`),
  app_update: (v) => t(`Version ${v.version}. A newer one is ready.`, `الإصدار ${v.version}. يتوفر إصدار أحدث.`),
  app_webview: () => t("WebView2 can't be found. Repair Microsoft Edge WebView2 in Windows Settings, under Apps.", "تعذّر العثور على WebView2. أصلح Microsoft Edge WebView2 من إعدادات Windows ثم التطبيقات."),
  relay_public: () => t("Connected through the free public relays.", "متصل عبر الخوادم العامة المجانية."),
  relay_own: () => t("Connected to your chosen relay.", "متصل بالخادم الوسيط الذي اخترته."),
  relay_lan: () => t("Same network only. No relay is used.", "الشبكة نفسها فقط، دون خادم وسيط."),
  relay_no_network: () => t("This PC isn't on a local network. Connect it to your Wi-Fi or cable.", "هذا الجهاز غير متصل بشبكة محلية. صِله بالواي فاي أو بالكيبل."),
  relay_pending: () => t("Your relay is saved but still off. It switches on after your first pairing.", "حُفظ خادمك الوسيط لكنه متوقف، ويعمل بعد أول إقران."),
  relay_not_chosen: () => t("You haven't chosen how friends reach this PC.", "لم تختر بعد كيف يصل أصدقاؤك إلى هذا الجهاز."),
  relay_unreachable: () => t("The relay doesn't answer. Check your internet connection. Kinlink keeps trying by itself.", "لا يرد الخادم الوسيط. تحقق من الإنترنت. يواصل Kinlink المحاولة تلقائيًا."),
  not_compared: () => t("Not compared yet. Kinlink compares clocks whenever a friend answers.", "لم تُقارن بعد. يقارن Kinlink الساعات كلما رد صديق."),
  clock_right: () => t("Agrees with your friends' PCs.", "متوافقة مع أجهزة أصدقائك."),
  clock_some: (v) => t(`Differs from a friend's PC by ${apart(v)}. That still works.`, `الفرق عن جهاز أحد أصدقائك ${apart(v)}، ولا يمنع ذلك العمل.`),
  clock_off: (v) => t(`Differs from a friend's PC by ${apart(v)}. Messages are refused above 5 minutes. Set the time automatically on both PCs.`, `الفرق عن جهاز أحد أصدقائك ${apart(v)}، وتُرفض الرسائل إذا زاد على 5 دقائق. اضبطا الوقت تلقائيًا على الجهازين.`),
  directory: () => t("Only your Windows account can open it.", "لا يفتحه إلا حسابك في Windows."),
  directory_bad: () => t("Other accounts on this PC may be able to open it.", "ربما تستطيع حسابات أخرى على هذا الجهاز فتحه."),
  identity: () => t("Present and protected.", "موجود ومحمي."),
  identity_bad: () => t("Missing, unreadable or open to other accounts.", "مفقود أو تتعذّر قراءته أو متاح لحسابات أخرى."),
  transcript: () => t("Every record can be read and is whole.", "كل السجلات مقروءة وسليمة."),
  transcript_bad: () => t("Some records can't be read, or the key is open to other accounts.", "تتعذّر قراءة بعض السجلات، أو أن المفتاح متاح لحسابات أخرى."),
  mcp: () => t("The local server for AI tools starts.", "يعمل الخادم المحلي لأدوات الذكاء."),
  mcp_bad: () => t("The local server for AI tools doesn't start. Installing Kinlink again repairs it. Your data stays.", "لا يعمل الخادم المحلي لأدوات الذكاء. إعادة تثبيت Kinlink تصلحه مع بقاء بياناتك."),
  telegram: () => t("Linked to your account.", "مرتبط بحسابك."),
  telegram_unused: () => t("Not set up. Only needed to approve requests from your phone.", "غير معدّ. تحتاجه فقط للموافقة على الطلبات من جوالك."),
  telegram_half: () => t("Half set up. Finish linking it, or remove it.", "الإعداد غير مكتمل. أكمل الربط أو احذفه."),
  wsl2: () => t("WSL 2 is ready.", "نظام WSL 2 جاهز."),
  wsl2_unused: () => t("Not set up. Only needed to run steps in the sandbox.", "غير معدّ. تحتاجه فقط لتشغيل الخطوات في البيئة المعزولة."),
  orca: () => t("Runs on this PC only.", "يعمل على هذا الجهاز فقط."),
  orca_quiet: () => t("Installed, not running.", "مثبّت ولا يعمل الآن."),
  orca_unused: () => t("Not installed. Kinlink doesn't need it.", "غير مثبّت، ولا يحتاجه Kinlink."),
  orca_public: () => t("Orca accepts connections from outside this PC. Turn that off in Orca unless you want it.", "يقبل Orca اتصالات من خارج هذا الجهاز. أوقف ذلك من Orca إن لم تكن تريده."),
  unfinished: () => t("This check didn't finish. The others are not affected.", "لم يكتمل هذا الفحص، ولا يؤثر ذلك في بقية الفحوص."),
};
const CHECK_STATUS = {
  PASS: ["Fine", "سليم", "good"],
  WARN: ["Check", "راجع", "warn"],
  FAIL: ["Problem", "خلل", "bad"],
  OFF: ["Not used", "غير مستخدم", "plain"],
};
/// Rust ends every check by itself. This is for the case that no answer comes at all.
const CHECK_LIMIT = 45000;
const inTime = (p, limit = CHECK_LIMIT) => Promise.race([p, new Promise((_, no) => setTimeout(() => no("timeout"), limit))]);
function checksCard(r) {
  const found = new Map(); // key: { status, why, friend? }, for the summary and the report
  const groups = [
    [t("Needed", "أساسي"), { app: ["app"], relay: ["relay"], clock: ["clock"], files: ["directory", "identity", "transcript"] }],
    [t("Optional", "اختياري"), { telegram: ["telegram"], mcp: ["mcp"], wsl2: ["wsl2"], ...(ORCA.works === "no" ? {} : { orca: ["orca"] }) }],
  ];
  const rows = new Map(), fixing = { directory_bad: 1, identity_bad: 1, transcript_bad: 1 };
  const tag = pill(t("Checking…", "جارٍ الفحص…"), "plain");
  const summary = () => {
    const bad = [...found.values()].filter((v) => v.status === "FAIL" || v.status === "WARN").length, open = [...rows.keys()].filter((k) => !found.has(k)).length;
    tag.className = "pill " + (open ? "plain" : bad ? "warn" : "good");
    tag.textContent = open ? t("Checking…", "جارٍ الفحص…") : bad ? t(`${bad} to look at`, `${bad} بحاجة إلى مراجعة`) : t("All fine", "كل شيء سليم");
  };
  const put = (key, status, said, fix) => {
    const li = rows.get(key), [en, a, tone] = CHECK_STATUS[status] || CHECK_STATUS.WARN;
    li.querySelector(".pill, .spinner")?.remove();
    li.querySelector(".help")?.remove();
    li.querySelector(".actions")?.remove();
    li.append(pill(t(en, a), tone), cls(el("div", ...[].concat(said)), "help"), ...(fix ? [actions(fix)] : []));
    summary();
  };
  const fixFor = (v, again) => {
    if (fixing[v.why])
      return button(t("Repair access", "إصلاح الصلاحيات"), async () => {
        const done = await rpc("doctor", "fix");
        await again();
        say(done.fixes?.length ? t("Repaired. Only your account has access now.", "تم الإصلاح، والوصول الآن لحسابك وحده.") : t("Nothing could be repaired automatically. Send us a report from the Feedback page.", "لم يمكن إصلاح شيء تلقائيًا. أرسل لنا بلاغًا من صفحة الملاحظات."), !done.fixes?.length);
      });
    if (["relay_not_chosen", "relay_pending"].includes(v.why)) return button(t("Open Settings", "فتح الإعدادات"), toConnection);
    if (v.why === "app_update") return button(t("Open Settings", "فتح الإعدادات"), () => show(6));
    if (v.why === "clock_off") return button(t("Open clock settings", "فتح إعدادات الوقت"), () => rpc("clock-settings"));
    if (v.why === "telegram_half") return button(t("Open Telegram setup", "فتح إعداد تيليجرام"), () => show(0));
    if (["unfinished", "relay_unreachable", "relay_no_network", "mcp_bad"].includes(v.why)) return button(t("Check again", "افحص من جديد"), again);
    return null;
  };
  const check = async (part, keys) => {
    let list;
    try {
      list = await inTime(rpc("doctor", part));
    } catch {
      list = [];
    }
    if (r !== revision) return;
    for (const key of keys) {
      const v = list.find?.((x) => x.key === key) || { status: "WARN", why: "unfinished" };
      found.set(key, v);
      put(key, v.status, (FINDINGS[v.why] || FINDINGS.unfinished)(v), v.status === "PASS" || v.status === "OFF" ? null : fixFor(v, () => check(part, keys)));
      if (v.why === "not_compared") rows.get(key).querySelector(".pill").textContent = t("Not yet", "ليس بعد");
    }
  };
  const item = (key, title) => {
    const li = el("li", el("b", ...[].concat(title)), cls(el("span"), "spinner"));
    rows.set(key, li);
    return li;
  };
  const friend = async (f) => {
    const key = "friend:" + f.id;
    if (f.paused) {
      found.set(key, { status: "OFF", why: "paused" });
      return put(key, "OFF", reasonText("paused", f), reasonAction("paused", f));
    }
    let v;
    try {
      v = await inTime(rpc("test", f.id));
      if (!v?.steps) throw "unknown";
    } catch (e) {
      v = { steps: [], why: reasonCode(e) };
    }
    if (r !== revision) return;
    const ms = v.steps?.find((s) => s.step === "answer")?.ms;
    // A friend who is away is no fault of anyone's PC.
    const status = !v.why ? (v.old ? "WARN" : "PASS") : v.why === "offline" ? "OFF" : "FAIL";
    found.set(key, { status, why: v.why || (v.old ? "older version" : "reached") });
    put(
      key,
      status,
      v.why
        ? reasonText(v.why, f) || FINDINGS.unfinished()
        : v.old
          ? t([text(f.alias), " can be reached but has an older Kinlink. Ask them to update."], ["يمكن الوصول إلى ", text(f.alias), " لكن إصداره من Kinlink أقدم. اطلب منه التحديث."])
          : ms == null ? t("Reached.", "تم الوصول.") : t(`Reached. Answers in ${ms} ms.`, `تم الوصول، ويرد خلال ${ms} مللي ثانية.`),
      v.why ? reasonAction(v.why, f, () => friend(f)) : null,
    );
    if (v.why === "offline") rows.get(key).querySelector(".pill").textContent = t("Away", "غير متصل");
  };
  const people = el("div");
  const list = (title, ...items) => el("section", el("h3", title), cls(el("ul", ...items), "checks"));
  const body = groups.map(([title, parts]) => list(title, ...Object.values(parts).flat().map((k) => item(k, t(...CHECK_NAMES[k])))));
  body.splice(1, 0, people);
  // Names, IDs, folders, keys and addresses stay out: only this page's own words and codes go in.
  const report = () =>
    ["Kinlink report", ...[...found].map(([key, v]) => {
      const n = [...found.keys()].filter((k) => k.startsWith("friend:")).indexOf(key) + 1;
      const extra = v.version ? ` (${v.version}, WebView2 ${v.webview})` : v.seconds != null ? ` (${v.seconds} s)` : "";
      return `${n ? "friend " + n : key}: ${CHECK_STATUS[v.status]?.[0] ?? v.status}, ${v.why}${extra}`;
    })].join("\n");
  const start = async () => {
    const all = groups.flatMap(([, parts]) => Object.entries(parts)).filter(([p]) => p !== "clock").map(([p, keys]) => check(p, keys));
    let friends = [];
    try {
      friends = await rpc("friends");
    } catch {}
    if (r !== revision) return;
    if (friends.length) people.replaceChildren(list(t("Friends", "الأصدقاء"), ...friends.map((f) => item("friend:" + f.id, [text(f.alias)]))));
    // Their answers carry the time, so the clock comes last.
    await Promise.all(friends.map(friend));
    if (r === revision) await check("clock", ["clock"]);
    await Promise.all(all);
  };
  void start();
  return card(
    t("Health of this PC", "سلامة هذا الجهاز"),
    { tag, sub: t("These checks only look. Nothing changes until you press a button.", "هذه الفحوص للاطلاع فقط، ولا يتغير شيء حتى تضغط زرًا.") },
    cls(el("div", ...body), "check-groups"),
    actions(
      button(t("Copy report", "نسخ التقرير"), async () => {
        await navigator.clipboard.writeText(report());
        say(t("Copied. It has no names, IDs, folders, keys or addresses.", "تم النسخ. لا يحوي أسماء ولا معرّفات ولا مجلدات ولا مفاتيح ولا عناوين."));
      }, "", null, "copy"),
      button(t("Check again", "افحص من جديد"), () => show(5), "quiet"),
    ),
  );
}
/// Advice needs a number to go by. Without one it would only repeat the default route.
function adviceCard(q) {
  const adv = q.advice, pool = q.pools?.[adv?.pool];
  if (!adv || !pool?.observed_at || pool.stale) return null;
  // Advice to use one that isn't here, or has nothing left, helps nobody. The Workers page suggests one that is ready.
  if (q.tools?.[adv.pool] === "not_installed" || ["stop_pool", "blocked_step_down"].includes(adv.action))
    return card(t("Advice for everyday work", "توصية للعمل اليومي"), {}, hint(t(["Your routing table names ", label(POOLS, adv.pool), ", which has little allowance left or isn't here. The Workers page suggests one that is ready."], ["يسمي جدول التوجيه لديك ", label(POOLS, adv.pool), "، وقد تبقّى القليل من حصته أو أنه غير موجود هنا. تقترح صفحة العمّال أداة جاهزة."])), actions(button(t("Open Workers", "فتح العمّال"), () => show(WORKERS_PAGE), "", E.page)));
  const [aen, aar, tone] = ACTIONS[adv.action] || [adv.action, adv.action, ""];
  const task = TASKS[adv.task] || [adv.task, adv.task];
  return card(
    t(["Advice for ", t(...task)], ["توصية ", t(...task)]),
    { tag: pill(t(aen, aar), tone) },
    facts(
      [t("Account", "الحساب"), label(POOLS, adv.pool)],
      [t("Model", "النموذج"), code(adv.model)],
      [t("Effort", "الجهد"), EFFORTS[adv.effort] ? t(...EFFORTS[adv.effort]) : code(adv.effort)],
      [t("Weight", "الحِمل"), label(WEIGHTS, adv.weight)],
    ),
    hint(
      t(
        adv.prompt.startsWith("How hard") ? "How hard do you want to push this? Go ahead, use less effort, or step down to a lighter model." : adv.prompt,
        PROMPTS_AR[adv.action] || "إلى أي حد تريد الدفع بهذه المهمة؟ تابع، أو خفّف الجهد، أو انزل مستوى.",
      ),
    ),
    ...(adv.notes || []).filter((n) => ADVICE_NOTES[n]).map((n) => hint(t(...ADVICE_NOTES[n]), "warn-line")),
    help(t("Suggested models are a starting point. Kinlink doesn't check that your account has them.", "النماذج المقترحة نقطة بداية، ولا يتحقق Kinlink من توفرها في حسابك.")),
  );
}
async function doctor(out, r) {
  // Neither half waits for the other.
  const [q, found] = await Promise.all([rpc("quota").catch(() => null), aisFound()]);
  if (q) q.others = found.filter((f) => f.kind === "folder" && !["claude", "codex"].includes(f.id)).map((f) => f.name);
  out.append(
    ...(q ? [usageCard(q, r), adviceCard(q)].filter(Boolean) : [card(t("Usage limits", "حدود الاستخدام"), {}, hint(t("The usage numbers can't be read right now. The checks below still work.", "تتعذّر قراءة أرقام الاستهلاك الآن، وتبقى الفحوص أدناه تعمل.")), actions(button(t("Try again", "إعادة المحاولة"), () => show(5))))]),
    checksCard(r),
  );
}

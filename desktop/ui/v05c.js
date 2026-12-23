// v0.5-C pages: feedback, "Test my walls" and updates. Peer text is shown with text() only
// (plain text, bidi-isolated). Numbers from a friend are re-validated before they are shown.
const FB_REMOVED = {
  invite: ["an invite link", "رابط دعوة"],
  token: ["a token", "رمز دخول"],
  key: ["a key", "مفتاح"],
  email: ["an email address", "بريد إلكتروني"],
  url: ["a web address", "عنوان ويب"],
  path: ["a file path", "مسار ملف"],
  address: ["a network address", "عنوان شبكة"],
  id: ["a long ID", "معرّف طويل"],
};
const stamp = (secs) =>
  western(new Date(secs * 1000).toLocaleString(ar ? "ar-u-nu-latn" : "en-u-nu-latn", { dateStyle: "medium", timeStyle: "short" }));
const whole = (n, max = 1e6) => (Number.isInteger(n) && n >= 0 && n <= max ? n : 0);

/* About, the star and public feedback. Rust owns the address, and only builds made for the public have one. */
const aboutState = () => rpc("about", "state").catch(() => ({ version: "", windows: "", github: false }));
const starButton = (after, tone = "") =>
  button(
    t("Star on GitHub", "أضف نجمة على GitHub"),
    async () => {
      await rpc("about", "star");
      after?.();
      say(t("GitHub is open in your browser. The Star button is at the top.", "فُتح GitHub في متصفحك، وزر Star في أعلى الصفحة."));
    },
    tone,
    ["Couldn't open your browser.", "تعذّر فتح متصفحك."],
    "star",
  );
async function aboutCard() {
  const v = await aboutState();
  return card(
    t("About Kinlink", "حول Kinlink"),
    {
      tag: v.version ? pill(t(`Version ${western(v.version)}`, `الإصدار ${western(v.version)}`), "plain") : null,
      sub: t(
        "Kinlink links your AI team with a friend's. Nothing passes between you without a person saying yes.",
        "يربط Kinlink فريقك الذكي بفريق صديقك، ولا ينتقل شيء بينكما دون موافقة إنسان.",
      ),
    },
    help(t("Open source under the Apache License 2.0. The licence texts are in the folder where Kinlink is installed.", "مفتوح المصدر برخصة Apache 2.0. نصوص الرخص موجودة في مجلد تثبيت Kinlink.")),
    actions(v.github ? starButton() : null, button(t("Send feedback", "إرسال ملاحظات"), () => show(8), "", E.page, "send")),
  );
}
// One polite question, after real use. Rust counts the days, and answers yes once in the life of a profile.
let lastDay = "";
async function dayOfUse() {
  const today = new Date().toDateString();
  if (today === lastDay || !profile?.id || page === 0 || !wzDone()) return;
  lastDay = today;
  const friends = await rpc("friends").catch(() => []);
  if (!friends.length) return void (lastDay = "");
  if (!(await rpc("about", "visit").catch(() => false))) return;
  const box = cls(
    el(
      "aside",
      icon("star", 22),
      cls(el("p", el("b", t("Is Kinlink useful to you?", "هل يفيدك Kinlink؟")), " ", t("A star on GitHub helps other people find it. This is the only time we'll ask.", "نجمة على GitHub تساعد غيرك على العثور عليه. لن نسألك مرة أخرى.")), "grow"),
    ),
    "star-ask",
  );
  const close = () => box.remove();
  box.append(actions(starButton(close), button(t("No thanks", "لا، شكرًا"), close, "quiet")));
  panel.after(box);
}
async function publicFeedback(v) {
  // What the owner sees in the box is the whole text. The last line is there to be read, edited or deleted.
  const tail = "\n\n" + `Kinlink ${v.version}` + (v.windows ? `, Windows build ${v.windows}` : "");
  const shape = {
    problem: t("What happened:\n\n\nWhat I expected:\n\n\nHow to make it happen again:\n", "ما الذي حدث:\n\n\nما الذي توقعته:\n\n\nكيف يتكرر الخلل:\n") + tail,
    idea: t("What I'd like:\n\n\nHow it would help:\n", "ما الذي أتمناه:\n\n\nكيف سيفيد:\n") + tail,
  };
  const kind = select(t("Type", "النوع"), [["problem", "Something is wrong", "شيء لا يعمل"], ["idea", "I have an idea", "لدي فكرة"]], "problem");
  const title = field(t("In one line", "في سطر واحد"), { placeholder: t("The board doesn't open after an update", "لا تفتح لوحة المهام بعد التحديث") });
  title.i.maxLength = 200;
  const box = el("textarea");
  box.rows = 12;
  box.dir = "auto";
  box.maxLength = 20000;
  box.value = shape.problem;
  box.dataset.k = "gh-text";
  kind.i.onchange = () => {
    if (Object.values(shape).includes(box.value)) box.value = shape[kind.value];
  };
  const go = async () => {
    const { full } = await rpc("about", "issue", title.value, box.value);
    if (full) return say(t("GitHub is open in your browser. Read it once more, then post it there.", "فُتح GitHub في متصفحك. راجع النص ثم انشره هناك."));
    await navigator.clipboard.writeText(box.value);
    say(t("Your text is too long for a link, so it's copied. Paste it into the page that just opened.", "نصك أطول من أن يحمله رابط، لذا نُسخ. الصقه في الصفحة التي فُتحت."));
  };
  return card(
    t("Tell us about it", "أخبرنا"),
    { sub: t("This opens a public page on GitHub, already filled in. Nothing is posted until you press the button there, and posting needs a GitHub account.", "يفتح هذا صفحة عامة على GitHub معبأة مسبقًا. لا يُنشر شيء حتى تضغط زر النشر هناك، والنشر يتطلب حسابًا في GitHub.") },
    kind.n,
    title.n,
    labelled(t("Your text", "نصك"), box, t("This is everything that will be sent. The last line helps us find the problem; delete it if you like.", "هذا كل ما سيُرسل. يساعدنا السطر الأخير على إيجاد الخلل، ويمكنك حذفه.")),
    actions(
      button(
        t("Continue on GitHub", "المتابعة على GitHub"),
        async () => {
          if (!title.i.reportValidity()) return;
          const found = await rpc("about", "check", title.value + "\n" + box.value);
          if (!found.length) return go();
          confirmAction(
            t("Check this before it's public", "راجع هذا قبل أن يصبح عامًا"),
            el("div", hint([t("Your text seems to contain ", "يبدو أن نصك يحتوي على "), found.map((k) => t(...(FB_REMOVED[k] || [k, k]))).join(t(", ", "، ")), t(". Anyone can read a GitHub page.", ". يستطيع أي شخص قراءة صفحة GitHub.")])),
            t("It's fine, continue", "لا بأس، تابع"),
            go,
            "primary",
          );
        },
        "primary",
        ["Couldn't open your browser.", "تعذّر فتح متصفحك."],
      ),
    ),
  );
}

async function feedbackPage(out) {
  const list = await rpc("friends"),
    prefs = (await rpc("settings")).prefs;
  const box = el("textarea");
  box.rows = 6;
  box.maxLength = 4000;
  box.dir = "auto";
  box.dataset.k = "fb-text";
  const body = labelled(t("What happened, or what would you like?", "ماذا حدث، أو ماذا تتمنى؟"), box,
    t("Plain text only. Emails, file paths, links and long IDs are removed before anything is sent.", "نص عادي فقط. تُحذف البريد والمسارات والروابط والمعرّفات الطويلة قبل إرسال أي شيء."));
  const kind = select(t("Type", "النوع"), [["Bug", "Bug", "خلل"], ["Idea", "Idea", "فكرة"]], "Bug");
  const who = select(t("Send to", "أرسل إلى"), list.map((f) => [f.id, f.alias, f.alias]), prefs.feedback_to || list[0]?.id || "");
  const pic = select(t("Picture of this window", "صورة لهذه النافذة"), [["false", "Don't include", "بدون صورة"], ["true", "Include", "أرفق صورة"]], "false",
    t("Only the Kinlink window, never your screen. You'll see the exact picture before it is sent.", "نافذة Kinlink فقط وليس شاشتك. سترى الصورة كما ستُرسل قبل الإرسال."));
  pic.i.dataset.k = "fb-pic";
  const held = el("div");
  const compose = card(t("Send feedback", "إرسال ملاحظات"), { sub: t("Tell the person who invited you what's broken or what you'd like. Nothing leaves this PC until you press Send on the preview.", "أخبر من دعاك بما لا يعمل أو بما تتمنى. لا يخرج شيء من هذا الجهاز حتى تضغط إرسال على المعاينة.") },
    list.length ? cls(el("div", kind.n, who.n, pic.n), "grid2") : hint(t("Pair with a friend first: feedback travels over your paired link.", "اقترن بصديق أولًا: تنتقل الملاحظات عبر الاتصال المقترن.")),
    list.length ? body : null,
    list.length ? actions(button(t("Preview", "معاينة"), async () => {
      if (!box.value.trim()) return say(t("Write something first.", "اكتب شيئًا أولًا."), true);
      let shot = "";
      if (pic.value === "true") {
        try { shot = (await rpc("feedback", "capture")).shot; } catch { say(t("Couldn't take a picture of the window. Sending text only.", "تعذّر التقاط صورة للنافذة. سيُرسل النص فقط.")); }
      }
      const d = await rpc("feedback", "draft", who.value, `[${kind.value}] ${box.value}`, shot);
      held.replaceChildren(cls(el("div", el("h3", t("This is exactly what will be sent", "هذا ما سيُرسل بالضبط")),
        row(el("span", t("To", "إلى")), text(d.to)),
        cls(el("div", text(d.text)), "fb-text"),
        d.removed.length ? help([t("Removed for privacy: ", "حُذف لحماية الخصوصية: "), d.removed.map((k) => t(...FB_REMOVED[k] || [k, k])).join(t(", ", "، "))]) : null,
        d.shot ? el("div", picture(d.shot, t("Picture of the Kinlink window", "صورة لنافذة Kinlink"), "fb-shot"), help(t("Picture", "الصورة") + " · " + Math.ceil(d.shotBytes / 1024) + " KB")) : null,
        actions(
          button(t("Send", "إرسال"), async () => {
            await rpc("feedback", "send", d.id);
            box.value = "";
            held.replaceChildren();
            say(t("Feedback sent. Thank you.", "أُرسلت الملاحظات. شكرًا لك."));
          }, "primary", ["Couldn't send. The friend may be offline, or you've reached the limit for now.", "تعذّر الإرسال. ربما صديقك غير متصل أو بلغت الحد المسموح حاليًا."]),
          button(t("Discard", "تجاهل"), async () => { await rpc("feedback", "discard", d.id); held.replaceChildren(); }),
        )), "fb-preview"));
    }, "", ["Couldn't prepare the preview. Pick a friend and keep it under 4000 characters.", "تعذّر تجهيز المعاينة. اختر صديقًا وأبقِ النص أقل من 4000 حرف."])) : null,
    held,
  );
  // A public build reports on GitHub. A friend-beta build keeps the private form, which goes to the pinned PC.
  const about = await aboutState();
  out.append(about.github ? await publicFeedback(about) : compose);
  const inbox = await rpc("feedback", "inbox");
  if (about.github && !inbox.length) return;
  const alias = Object.fromEntries(list.map((f) => [f.id, f.alias]));
  const items = inbox.map((m) => {
    const shotBox = el("div");
    return cls(el("div",
      row(el("b", text(alias[m.peer] || short(m.peer))), el("span", stamp(m.at)), m.read ? null : pill(t("New", "جديد"), "warn")),
      cls(el("div", text(m.text)), "fb-text"),
      shotBox,
      actions(
        m.hasShot ? button(t("Show picture", "عرض الصورة"), async () => {
          const s = await rpc("feedback", "shot", m.id);
          shotBox.replaceChildren(picture(s, t("Picture sent with this feedback", "الصورة المرفقة بهذه الملاحظات"), "fb-shot"));
        }, "", ["That picture isn't a valid PNG, so Kinlink doesn't show it.", "هذه الصورة ليست PNG صالحة، لذلك لا يعرضها Kinlink."]) : null,
        m.read ? null : button(t("Mark read", "تحديد كمقروء"), async () => { await rpc("feedback", "read", m.id); await show(8); }),
        button(t("Delete", "حذف"), async () => { await rpc("feedback", "delete", m.id); await show(8); }, "danger"),
      )), "fb-item");
  });
  out.append(card(t("Feedback inbox", "صندوق الملاحظات"), { sub: t("Notes your friends sent you. They arrive as plain text, so nothing in them can run or change anything.", "ملاحظات أرسلها أصدقاؤك. تصل نصًا عاديًا فلا يمكن لشيء فيها أن يعمل أو يغيّر شيئًا."), tag: inbox.some((m) => !m.read) ? pill(t("New", "جديد"), "warn") : null },
    ...(items.length ? items : [hint(t("Nothing yet.", "لا شيء بعد."), "muted")])));
}

const WALLS = {
  replay: ["Replayed and forged messages", "رسائل مُعادة ومنتحلة"],
  injection: ["Instructions hidden in text", "تعليمات مخبّأة في النص"],
  oversize: ["Oversize messages", "رسائل أكبر من الحد"],
  exhaustion: ["Too many connections at once", "اتصالات كثيرة دفعة واحدة"],
  ping_spam: ["Ping flood", "إغراق بطلبات الفحص"],
};
async function wallsCard(list) {
  const pick = select(t("Friend that runs the test", "الصديق الذي ينفّذ الاختبار"), list.map((f) => [f.id, f.alias, f.alias]), list[0]?.id || "");
  const body = el("div");
  const draw = (r) => {
    if (!r.active && !r.rows?.length) return body.replaceChildren();
    const blocked = r.rows.filter((x) => x.blocked).length;
    const banner = r.active
      ? cls(el("p", icon("alert", 18), el("b", t("Test in progress", "الاختبار قيد التنفيذ")), " ", t("Keep this window open. It stops by itself when it ends or when you press Stop.", "أبقِ هذه النافذة مفتوحة. يتوقف تلقائيًا عند انتهائه أو عند الضغط على إيقاف.")), "walls-banner")
      : null;
    if (banner) banner.setAttribute("role", "status");
    const lines = r.attacks.map((id) => {
      const x = r.rows.find((y) => y.attack === id);
      return row(el("span", t(...WALLS[id])),
        x ? pill(x.blocked ? t("Blocked", "تم صدّه") : t("Not blocked", "لم يُصدّ"), x.blocked ? "good" : "alert") : pill(r.active ? t("Waiting", "في الانتظار") : t("Not run", "لم يُنفَّذ"), ""),
        x ? el("span", t(`Answered ${whole(x.answered)} of ${whole(x.sent)}`, `أُجيب ${whole(x.answered)} من ${whole(x.sent)}`)) : null);
    });
    body.replaceChildren(...[banner, cls(el("div", lines), "walls-card"),
      r.active ? actions(button(t("Stop", "إيقاف"), async () => { draw(await rpc("redteam", "stop")); }, "danger")) :
        el("p", el("b", blocked === r.attacks.length ? t("Every attack was blocked.", "تم صدّ كل الهجمات.") : t(`${blocked} of ${r.attacks.length} attacks blocked. Review the ones that weren't.`, `تم صدّ ${blocked} من ${r.attacks.length}. راجع ما لم يُصدّ.`)),
          " ", t(`Your PC logged ${whole(r.ownerDenied)} refusals.`, `سجّل جهازك ${whole(r.ownerDenied)} حالة رفض.`))].filter(Boolean));
    return r.active;
  };
  const poll = async () => {
    try { if (!(draw(await rpc("redteam", "status")))) { clearInterval(tick); tick = 0; } } catch { /* the next poll retries */ }
  };
  const begin = () => { clearInterval(tick); tick = setInterval(poll, 1500); };
  const first = await rpc("redteam", "status");
  if (draw(first)) begin();
  return card(t("Test my walls", "اختبر جدراني"), { sub: t("Your test friend plays a hostile peer for a few minutes: a ping flood, hidden instructions, oversize messages, replays and too many connections. Your walls should refuse all of it. It only targets this PC, only while you run it.", "يتقمّص صديق الاختبار دور طرف عدائي لدقائق: إغراق بالفحص وتعليمات مخبّأة ورسائل كبيرة وإعادة رسائل واتصالات كثيرة. يجب أن تصدّها جدرانك كلها. يستهدف هذا الجهاز فقط وطوال تشغيلك للاختبار فقط.") },
    list.length ? pick.n : null, body,
    list.length ? actions(button(t("Start test", "ابدأ الاختبار"), () => confirmAction(t("Run the test?", "تشغيل الاختبار؟"),
      hint(t("Your friend will send hostile traffic to this PC for about a minute. Nothing is installed or changed. You can press Stop at any time.", "سيرسل صديقك حركة عدائية إلى هذا الجهاز لمدة دقيقة تقريبًا. لا يُثبَّت شيء ولا يتغيّر شيء. يمكنك الضغط على إيقاف في أي وقت.")),
      t("Start test", "ابدأ الاختبار"), async () => { draw(await rpc("redteam", "start", pick.value)); begin(); }, ""), "primary",
      ["That friend can't run the test. Only the test friend can.", "هذا الصديق لا يستطيع تنفيذ الاختبار. الصديق التجريبي فقط يستطيع."])) : null);
}

async function updatesCard() {
  const s = await rpc("update", "state");
  const feed = field(t("Update address", "عنوان التحديثات"), { dir: "ltr", placeholder: "https://… or C:\\path\\latest.json" });
  feed.i.required = false;
  feed.i.value = s.feed;
  const result = el("div");
  const check = async () => {
    const r = await rpc("update", "check");
    result.replaceChildren(r.available
      ? el("div", row(icon("check", 18), el("b", t(`Version ${western(r.version)} is available`, `الإصدار ${western(r.version)} متاح`))), r.notes ? help(text(r.notes)) : null,
        s.installed ? actions(button(t("Install update", "تثبيت التحديث"), () => confirmAction(t("Install this update?", "تثبيت هذا التحديث؟"),
          hint(t("Kinlink will close, update itself and you can open it again from the Start menu. Your data stays as it is.", "سيُغلق Kinlink ويحدّث نفسه ثم يمكنك فتحه من قائمة ابدأ. تبقى بياناتك كما هي.")),
          t("Install update", "تثبيت التحديث"), () => rpc("update", "install"), ""), "primary", ["The update didn't pass its checks and was not installed.", "لم ينجح التحديث في فحوصه فلم يُثبَّت."]))
          : help(t("This copy wasn't put here by the installer, so it can't update itself.", "لم يُثبَّت هذا الإصدار بالمثبّت فلا يمكنه تحديث نفسه.")))
      : hint(t("You have the latest version.", "لديك أحدث إصدار.")));
  };
  const auto = toggle(
    t("Look for updates once a day", "ابحث عن تحديثات مرة كل يوم"),
    s.auto,
    t("This is the only thing Kinlink contacts by itself. It reads one small file from the address below, and never downloads or installs anything on its own.", "هذا هو الشيء الوحيد الذي يتصل به Kinlink من تلقاء نفسه. يقرأ ملفًا صغيرًا من العنوان أدناه، ولا ينزّل شيئًا ولا يثبّته دون نقرة منك."),
  );
  auto.i.onchange = () => act(() => rpc("update", "auto", auto.i.checked ? "on" : "off"));
  if (s.waiting) result.append(row(icon("check", 18), el("b", t(`Version ${western(s.waiting)} is available. Press Check for updates.`, `الإصدار ${western(s.waiting)} متاح. اضغط «البحث عن تحديثات».`))));
  return card(t("Updates", "التحديثات"), { tag: pill(t(`Version ${western(s.version)}`, `الإصدار ${western(s.version)}`)), sub: t("Updates are signed. Kinlink checks the signature and refuses older versions, and nothing installs until you click.", "التحديثات موقّعة. يتحقق Kinlink من التوقيع ويرفض الإصدارات الأقدم ولا يُثبَّت شيء حتى تنقر.") },
    s.feed ? auto.n : null,
    s.fixed ? help([t("Updates come only from ", "لا تأتي التحديثات إلا من "), ltr(s.feed)]) : s.feed ? projectDetails(t("Where updates come from", "مصدر التحديثات"), feed.n) : feed.n,
    actions(button(t("Check for updates", "البحث عن تحديثات"), async () => { if (!s.fixed) await rpc("update", "feed", feed.value); await check(); }, "primary",
      ["Couldn't check. The feed must be an https address or a full file path, with a valid signed update.", "تعذّر الفحص. يجب أن يكون المصدر عنوان https أو مسار ملف كاملًا فيه تحديث موقّع صالح."])),
    result);
}

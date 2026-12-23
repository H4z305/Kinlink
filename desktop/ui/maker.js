// "Make my relay": sets one up on the owner's own Cloudflare account, updates it and removes it. The work happens in
// Rust. This page explains it, hands the pasted token over once without keeping it, and shows how far it is.
// It needs kit.js, reach.js and app.js.
/// phase: "" (closed), offer, paste, run, bad, done. task: make, unmake or finish.
let mk = { phase: "", task: "make" };
/// Settings shows the offer by itself while an own relay is chosen there and none exists.
let mkOffer = false;
const MK_STEPS = {
  token: ["Check the token", "التحقق من الرمز"],
  account: ["Find your Cloudflare account", "العثور على حسابك في Cloudflare"],
  address: ["Prepare its address", "تجهيز عنوانه"],
  upload: ["Put the relay on your account", "وضع الخادم في حسابك"],
  wait: ["Wait until its address answers, for two minutes at most", "انتظار أن يرد عنوانه، لدقيقتين على الأكثر"],
  test: ["Connect through it once", "الاتصال عبره مرة للتجربة"],
  on: ["Switch it on", "تشغيله"],
  remove: ["Remove the relay from your account", "إزالة الخادم من حسابك"],
};
const MK_PLAN = {
  make: ["token", "account", "address", "upload", "wait", "test", "on"],
  finish: ["wait", "test", "on"],
  unmake: ["token", "account", "remove"],
};
const MK_WHY = {
  token: [
    "Cloudflare doesn't know this token. Copy all of it again, or make a new one.",
    "لا تعرف Cloudflare هذا الرمز. انسخه كاملًا مرة أخرى أو أنشئ رمزًا جديدًا.",
  ],
  key: [
    "That's your Global API Key, which opens your whole Cloudflare account. Kinlink didn't send it anywhere. Open the token page and make a token instead.",
    "هذا مفتاح Global API Key الذي يفتح حسابك كله في Cloudflare. لم يرسله Kinlink إلى أي جهة. افتح صفحة الرموز وأنشئ رمزًا بدلًا منه.",
  ],
  rights: [
    "This token isn't allowed to do this. Make a new one from the token page and leave the two permissions as they're filled in.",
    "لا يملك هذا الرمز الصلاحية اللازمة. أنشئ رمزًا جديدًا من صفحة الرموز واترك الصلاحيتين كما هما.",
  ],
  email: [
    "Cloudflare wants you to confirm your email address first. Open the message it sent you, then try again.",
    "تطلب Cloudflare تأكيد بريدك الإلكتروني أولًا. افتح الرسالة التي أرسلتها إليك ثم حاول مرة أخرى.",
  ],
  rate: [
    "Cloudflare got too many requests from your account. Wait five minutes, then try again.",
    "وصل إلى Cloudflare عدد كبير من الطلبات من حسابك. انتظر خمس دقائق ثم حاول مرة أخرى.",
  ],
  offline: [
    "Kinlink couldn't reach Cloudflare. Check your internet connection, then try again.",
    "تعذّر الوصول إلى Cloudflare. تحقق من اتصالك بالإنترنت ثم حاول مرة أخرى.",
  ],
  down: [
    "Cloudflare has a problem of its own right now. Try again in a few minutes.",
    "لدى Cloudflare مشكلة الآن. حاول مرة أخرى بعد بضع دقائق.",
  ],
  account: [
    "Your relay is in another Cloudflare account than this token. Sign in to that account, then make a token there.",
    "خادمك موجود في حساب آخر غير حساب هذا الرمز. سجّل الدخول إلى ذلك الحساب ثم أنشئ رمزًا فيه.",
  ],
  foreign: [
    "Your Cloudflare account has a Worker with your relay's name that Kinlink didn't make. Kinlink left it alone. Look at it in the Cloudflare dashboard, or start over with a new relay.",
    "في حسابك لدى Cloudflare برنامج Worker يحمل اسم خادمك لكن Kinlink لم ينشئه، فتركه كما هو. راجعه في لوحة Cloudflare، أو ابدأ من جديد بخادم آخر.",
  ],
  newer: [
    "A newer Kinlink has already updated this relay. Update Kinlink on this PC first.",
    "حدّث إصدار أحدث من Kinlink هذا الخادم من قبل. حدّث Kinlink على هذا الجهاز أولًا.",
  ],
  name: [
    "Kinlink found no free workers.dev name for your account. Try again.",
    "لم يجد Kinlink اسم workers.dev متاحًا لحسابك. حاول مرة أخرى.",
  ],
  "odd-cloudflare": [
    "Kinlink didn't understand Cloudflare's answer, so it stopped. Try again later. If it happens again, look for a Kinlink update.",
    "لم يفهم Kinlink رد Cloudflare فتوقف. حاول لاحقًا، وإن تكرر ذلك فابحث عن تحديث لـ Kinlink.",
  ],
  slow: [
    "Your relay is made, but its address doesn't answer yet. A new address may need some time. You don't need the token any more.",
    "أُنشئ خادمك لكن عنوانه لا يرد بعد، وقد يحتاج العنوان الجديد إلى بعض الوقت. لم تعد تحتاج إلى الرمز.",
  ],
  cancelled: [
    "No account was chosen, so nothing was changed.",
    "لم يُختر أي حساب، فلم يتغير شيء.",
  ],
  busy: [
    "Kinlink is still working on your relay. Wait a moment.",
    "ما زال Kinlink يعمل على خادمك. انتظر قليلًا.",
  ],
  unlisted: [
    "Cloudflare's list doesn't name your relay, so Kinlink removed nothing. Look for it in the Cloudflare dashboard under Workers & Pages. If it's there, try again or delete it there. Only if it isn't, let Kinlink forget it.",
    "لا تذكر قائمة Cloudflare خادمك، فلم يُزل Kinlink شيئًا. ابحث عنه في لوحة Cloudflare ضمن Workers & Pages. إن وجدته فحاول مرة أخرى أو احذفه هناك. وإن لم تجده فدع Kinlink ينساه.",
  ],
  gone: [
    "Kinlink has no relay here to go on with. Make a new one.",
    "لا يوجد خادم هنا ليكمله Kinlink. أنشئ واحدًا جديدًا.",
  ],
  stopped: [
    "Kinlink was making your relay and was stopped before it was done. Paste a token to go on.",
    "كان Kinlink ينشئ خادمك وتوقف قبل أن ينتهي. الصق رمزًا للمتابعة.",
  ],
  local: [
    "Kinlink couldn't save this on your PC. Check that the disk isn't full, then try again.",
    "تعذّر الحفظ على جهازك. تأكد من وجود مساحة في القرص ثم حاول مرة أخرى.",
  ],
};
const MK_EXPERIMENTAL = [
  "Experimental: tested with a stand-in, not yet with the real Cloudflare. If it stops, nothing of yours is lost; you can set up a relay by hand or use the same Wi-Fi.",
  "تجريبي: اختُبر مع بديل يحاكي Cloudflare، ولم يُختبر بعد مع Cloudflare نفسها. إن توقف فلن تفقد شيئًا مما لديك، ويمكنك إعداد خادم يدويًا أو استخدام شبكة Wi-Fi نفسها.",
];
/// The way by hand, folded until asked for.
const mkByHand = () => {
  const guide = relayGuide(t("Set up a relay by hand", "إعداد خادم يدويًا"));
  return [actions(guide.open), guide.text];
};
const mkWhy = (v) =>
  v.why === "refused"
    ? v.code === 10037
      ? t(
          "Your Cloudflare account already has as many Workers as its plan allows. Delete one there, then try again.",
          "بلغ حسابك في Cloudflare الحد الأقصى من برامج Worker في خطته. احذف واحدًا هناك ثم حاول مرة أخرى.",
        )
      : t(
          `Cloudflare refused, with error ${v.code}. Try again. If it says the same, search for that number in Cloudflare's help.`,
          `رفضت Cloudflare الطلب برقم الخطأ ${v.code}. حاول مرة أخرى، وإن تكرر فابحث عن هذا الرقم في مساعدة Cloudflare.`,
        )
    : t(...(MK_WHY[v.why] || MK_WHY["odd-cloudflare"]));
const mkTitle = () =>
  mk.task === "unmake"
    ? t("Remove my relay", "أزل خادمي")
    : mk.update
      ? t("Update my relay", "حدّث خادمي")
      : t("Make my relay", "أنشئ خادمي");

function mkGo(phase, more = {}) {
  mk = { ...mk, ...more, phase };
  mkDraw();
}
/// The card, wherever it is on the page now. It draws itself again without the rest of the page.
function relayMaker() {
  const n = el("div");
  n.id = "relay-maker";
  n.append(...mkBody());
  return n;
}
function mkDraw() {
  const n = $("#relay-maker");
  if (!n) return;
  n.replaceChildren(...mkBody());
}
async function mkStart(task, token) {
  if (mk.phase === "run") return;
  mkGo("run", { task, step: MK_PLAN[task][0], accounts: [], url: "" });
  const watch = setInterval(async () => {
    const job = (await rpc("host", "state").catch(() => null))?.job;
    if (mk.phase !== "run" || !job || job.step === mk.step) return;
    mkGo("run", { step: job.step, accounts: job.accounts });
  }, 400);
  // The token goes to Rust in this one call and is kept nowhere here.
  const call = task === "finish" ? rpc("host", "finish") : rpc("host", task, token);
  token = "";
  const v = await call.catch(() => ({ ok: false, why: "local" }));
  clearInterval(watch);
  const made = (await rpc("host", "state").catch(() => ({}))) || {};
  profile = await rpc("boot").catch(() => profile);
  mkGo(v.ok ? "done" : "bad", { why: v.why, code: v.code, wide: v.wide, url: made.made?.url || "", waiting: made.made?.waiting });
  if (!$("#relay-maker")) say(v.ok ? t("Your relay is done. See Settings, Connection.", "اكتمل العمل على خادمك. انظر الإعدادات، الاتصال.") : mkWhy(v), !v.ok);
  else if (v.ok && page === 6) await show(6);
}
const mkOpen = (what) =>
  rpc("host", what).then((ok) => {
    if (!ok) throw new Error("browser");
  });
const MK_BROWSER = ["Couldn't open your browser. Try again.", "تعذّر فتح المتصفح. حاول مرة أخرى."];
const mkTokenPage = (label, tone) => button(label, () => mkOpen("token-page"), tone, MK_BROWSER);
const mkCancel = () =>
  button(t("Cancel", "تراجع"), async () => {
    mkGo("", { update: false, task: "make" });
    await show(page);
  }, "quiet");
/// Only the owner can say that a relay is gone. Then Kinlink stops using it.
const mkForget = () =>
  button(t("It isn't there. Forget it", "ليس هناك. انسَه"), async () => {
    await rpc("host", "forget", "gone");
    profile = await rpc("boot").catch(() => profile);
    mkGo("", { update: false, task: "make" });
    await show(page);
    say(t("Kinlink no longer uses this relay and has forgotten it.", "لم يعد Kinlink يستخدم هذا الخادم وقد نسيه."));
  }, "danger");
/// Every way out of the job ends with this: the token still works at Cloudflare until it is deleted there. `again` is
/// for a stop after which the owner may still use it.
const mkTokenGone = (again) => {
  const go = button(t("Delete the token at Cloudflare", "احذف الرمز في Cloudflare"), () => mkOpen("token-list"), mk.wide ? "primary" : "", MK_BROWSER);
  if (!mk.wide)
    return [
      help(
        again
          ? t("If you stop here, delete the token at Cloudflare. It works until you do, and it can change every Worker in your account.", "إن توقفت هنا فاحذف الرمز في Cloudflare. يبقى صالحًا حتى تحذفه، ويستطيع تغيير كل برامج Worker في حسابك.")
          : t("Kinlink has forgotten the token. Delete it at Cloudflare too: it's of no more use to you.", "نسي Kinlink الرمز. احذفه في Cloudflare أيضًا، فلم تعد تحتاج إليه."),
      ),
      actions(go),
    ];
  return [
    cls(
      el(
        "div",
        icon("alert", 20),
        el(
          "div",
          hint(
            t(
              "This token can do much more in your account than a relay needs. Kinlink used none of that and has forgotten it. Delete it at Cloudflare now.",
              "يستطيع هذا الرمز أن يفعل في حسابك أكثر بكثير مما يحتاجه الخادم. لم يستخدم Kinlink شيئًا من ذلك وقد نسيه. احذفه في Cloudflare الآن.",
            ),
          ),
          actions(go),
        ),
      ),
      "warn-box",
    ),
  ];
};
function mkBody() {
  const v = MK_VIEW[mk.phase || (page === 6 && mkOffer ? "offer" : "")];
  return v ? [v()] : [];
}
const MK_VIEW = {
  offer: () =>
    card(
      t("Make my relay", "أنشئ خادمي"),
      {
        tag: pill(t("Experimental", "تجريبي"), "warn"),
        sub: t(
          "Kinlink sets up a small relay on your own Cloudflare account. You paste one thing.",
          "يجهّز Kinlink خادمًا وسيطًا صغيرًا في حسابك لدى Cloudflare. تلصق شيئًا واحدًا فقط.",
        ),
      },
      cls(el("div", icon("alert", 20), hint(t(...MK_EXPERIMENTAL))), "warn-box"),
      el("b", t("What it creates there", "ما الذي سيُنشأ هناك")),
      cls(
        el(
          "ul",
          el("li", t("One Worker, which is a small program at Cloudflare. It's your relay, with the list of devices you allow. Its name starts with kinlink.", "برنامج Worker واحد، وهو برنامج صغير لدى Cloudflare. هذا هو خادمك ومعه قائمة الأجهزة التي تسمح لها، ويبدأ اسمه بكلمة kinlink.")),
          el("li", t("If your account has no workers.dev name yet, a random one. All your Workers share it.", "اسم عشوائي على workers.dev إن لم يكن لحسابك اسم بعد، وتشترك فيه كل برامجك هناك.")),
        ),
        "plain-list",
      ),
      help(t("Nothing else in your account is changed. Use an account on the free plan: when its daily limit runs out, the relay stops until the next day. On a paid plan it doesn't stop, and requests can cost you money, also from strangers who know the address. If yours is paid, set a spending limit at Cloudflare for Workers and for Durable Objects.", "لا يتغير شيء آخر في حسابك. استخدم حسابًا على الخطة المجانية: عند نفاد حدها اليومي يتوقف الخادم حتى اليوم التالي. أما في الخطة المدفوعة فلا يتوقف، وقد تكلفك الطلبات مالًا، حتى من غرباء يعرفون العنوان. إن كانت خطتك مدفوعة فعيّن في Cloudflare حدًا للإنفاق على Workers وعلى Durable Objects.")),
      help(t("As the host you can see your friends' IP addresses, device IDs and when they connect, but never their messages. So can Cloudflare.", "بصفتك المستضيف تستطيع رؤية عناوين IP لأصدقائك ومعرّفات أجهزتهم وأوقات اتصالهم، لكن ليس رسائلهم أبدًا. وكذلك Cloudflare.")),
      actions(
        button(
          t("Make my relay", "أنشئ خادمي"),
          async () => {
            await mkOpen("token-page");
            mkGo("paste", { task: "make" });
          },
          "primary",
          MK_BROWSER,
        ),
        page === 1 ? mkCancel() : null,
      ),
      ...mkByHand(),
    ),
  paste: () => {
    const f = field(t("Cloudflare token", "رمز Cloudflare"), {
      type: "password",
      dir: "ltr",
      help: t("Used for this once, then wiped. It's never saved.", "يُستخدم لهذا مرة واحدة ثم يُمحى، ولا يُحفظ أبدًا."),
    });
    f.i.autocomplete = "new-password";
    const go = () => {
      const token = f.value;
      f.i.value = "";
      if (token) void mkStart(mk.task, token);
    };
    // A pasted token never even enters the field.
    f.i.addEventListener("paste", (e) => {
      const token = (e.clipboardData?.getData("text") || "").trim();
      if (!token) return;
      e.preventDefault();
      void mkStart(mk.task, token);
    });
    f.i.addEventListener("keydown", (e) => e.key === "Enter" && go());
    return card(
      mkTitle(),
      { sub: t("Cloudflare's token page is open in your browser. A token lets Kinlink do this one job for you.", "فُتحت صفحة الرموز لدى Cloudflare في متصفحك. يسمح الرمز لـ Kinlink بإنجاز هذه المهمة فقط نيابةً عنك.") },
      steps(
        [
          [
            el("b", t("Sign in, or create a free account", "سجّل الدخول أو أنشئ حسابًا مجانيًا")),
            help([
              t("New there? Confirm the email it sends you first, then ", "حسابك جديد؟ أكّد أولًا الرسالة التي تصل إلى بريدك، ثم "),
              mkTokenPage(t("open the token page again", "افتح صفحة الرموز مرة أخرى"), "quiet"),
            ]),
          ],
        ],
        [
          [
            el("b", [t("Press ", "اضغط "), ltr("Continue to summary"), t(", then ", " ثم "), ltr("Create token")]),
            help([
              t("The two permissions are filled in already: ", "الصلاحيتان محددتان مسبقًا: "),
              ltr("Workers Scripts, Edit"),
              t(" and ", " و"),
              ltr("Account Settings, Read"),
              t(". Leave them as they are.", ". اتركهما كما هما."),
            ]),
          ],
        ],
        [[el("b", t("Copy the token and paste it here. The rest happens by itself", "انسخ الرمز والصقه هنا، ويتم الباقي تلقائيًا")), f.n]],
      ),
      actions(button(t("Continue", "متابعة"), go, "primary"), mkCancel()),
    );
  },
  run: () => {
    const plan = MK_PLAN[mk.task];
    if (mk.step === "pick" && mk.accounts?.length)
      return card(
        t("Which Cloudflare account?", "أي حساب في Cloudflare؟"),
        { tone: "wait", sub: t("Your token works for more than one. Choose where the relay should live. After each name is the start of the account's ID, which is also in the address of its dashboard. Names can be the same, IDs can't.", "يعمل رمزك لأكثر من حساب. اختر أين يوضع الخادم. بعد كل اسم أول معرّف الحساب، وتجده أيضًا في عنوان لوحة تحكمه. قد تتشابه الأسماء، أما المعرّفات فلا.") },
        // Anyone can give an account any name, so a part of its ID stands beside it, as in Cloudflare's addresses.
        actions(...mk.accounts.map((a) => button([text(reveal(a.name)), " ", ltr(a.id.slice(0, 8))], () => rpc("host", "pick", a.id)))),
        actions(button(t("Cancel", "تراجع"), () => rpc("host", "pick", ""), "quiet")),
      );
    const at = Math.max(0, plan.indexOf(mk.step === "pick" ? "account" : mk.step));
    const now = spinner(t(...MK_STEPS[plan[at]]));
    now.setAttribute("role", "status");
    return card(mkTitle(), {}, steps(...plan.map((k, i) => [[i === at ? now : el("span", t(...MK_STEPS[k]))], i < at])), help(t("You can use Kinlink meanwhile. Please don't close it.", "يمكنك استخدام Kinlink في هذه الأثناء، لكن لا تغلقه.")));
  },
  bad: () => {
    const again =
      mk.why === "foreign" || mk.why === "gone"
        ? button(
            t("Start over", "ابدأ من جديد"),
            async () => {
              await rpc("host", "forget", "made");
              mkGo("offer", { task: "make", update: false });
            },
            "",
          )
        : mk.waiting || mk.task === "finish"
          ? button(t("Check again", "تحقق مرة أخرى"), () => void mkStart("finish"), "primary")
          : button(t("Try again", "حاول مرة أخرى"), () => mkGo("paste"), "primary");
    const paste = !["foreign", "gone", "newer"].includes(mk.why) && !mk.waiting && mk.task !== "finish";
    const c = card(
      mk.waiting ? t("Almost there", "أوشك على الاكتمال") : t("That didn't work yet", "لم ينجح ذلك بعد"),
      { tone: mk.waiting ? "wait" : "alert" },
      hint(mkWhy(mk)),
      mk.why === "unlisted" && mk.url ? facts([t("Its name", "اسمه"), code(new URL(mk.url).hostname.split(".")[0])]) : null,
      paste
        ? help(t("Kinlink picks up where it stopped. It has forgotten the token, and Cloudflare shows one only once, so make a new one if you kept no copy.", "سيكمل Kinlink من حيث توقف. وقد نسي الرمز، ولا تعرضه Cloudflare إلا مرة واحدة، فأنشئ رمزًا جديدًا إن لم تحتفظ بنسخة."))
        : null,
      actions(again, paste ? mkTokenPage(t("Open the token page", "افتح صفحة الرموز"), "") : null, mk.why === "unlisted" ? mkForget() : null, mkCancel()),
      // A Global API Key is no token, and "Check again" uses none.
      ...(mk.waiting ? mkTokenGone() : mk.wide || (mk.why !== "key" && mk.task !== "finish") ? mkTokenGone(true) : []),
      ...(mk.task === "make" && !mk.update && !mk.waiting ? [help(t("Nothing of yours is lost. You can also set up a relay by hand, or choose Same network only in Settings when both PCs are on the same Wi-Fi.", "لم تفقد شيئًا مما لديك. ويمكنك أيضًا إعداد خادم يدويًا، أو اختيار «الشبكة نفسها فقط» في الإعدادات إن كان الجهازان على شبكة Wi-Fi نفسها.")), ...mkByHand()] : []),
    );
    c.setAttribute("role", "alert");
    return c;
  },
  done: () => {
    const removed = mk.task === "unmake";
    return card(
      removed ? t("Your relay is removed", "أُزيل خادمك") : mk.update ? t("Your relay is up to date", "خادمك محدّث") : t("Your relay is ready", "خادمك جاهز"),
      { tone: "ok" },
      removed
        ? hint(t("It's gone from your Cloudflare account. Your workers.dev name stays, because other Workers may use it.", "أُزيل من حسابك في Cloudflare. ويبقى اسمك على workers.dev لأن برامج أخرى قد تستخدمه."))
        : mk.url
          ? facts([t("Address", "العنوان"), code(mk.url)])
          : null,
      removed || mk.update
        ? null
        : hint(
            reachMode() === "private" && profile?.pending
              ? t("It answered, and this PC is allowed on it. It switches on with your first friend.", "رد الخادم وسُمح لهذا الجهاز باستخدامه. وسيعمل مع أول صديق.")
              : t("It answered, and this PC now uses it. Your present friends need it too: press Allow this friend on their cards, and send them its address for their own Settings.", "رد الخادم، ويستخدمه هذا الجهاز الآن. ويحتاج إليه أصدقاؤك الحاليون أيضًا: اضغط «اسمح لهذا الصديق» في بطاقاتهم، وأرسل إليهم عنوانه ليضعوه في إعداداتهم."),
          ),
      removed || mk.update ? null : actions(primary(t("Invite a friend", "ادعُ صديقًا"), () => (mkGo(""), createInvite(false)), E.invite)),
      ...(mk.task === "finish" && !mk.wide ? [] : mkTokenGone()),
      removed || mk.update ? actions(button(t("Done", "تم"), async () => (mkGo("", { task: "make", update: false }), await show(page)))) : null,
    );
  },
};
/// Settings: what can be done with a relay that Kinlink made. Both ask first.
function madeRelay(made) {
  const ask = (task, update) => async () => {
    await mkOpen("token-page");
    mkGo("paste", { task, update });
    $("#relay-maker")?.scrollIntoView({ block: "nearest" });
  };
  const n = el(
    "div",
    row(
      pill(t("Kinlink made this relay", "أنشأ Kinlink هذا الخادم"), "good"),
      made.old ? pill(t("Update ready", "يتوفر تحديث"), "warn") : null,
    ),
    actions(
      button(
        t("Update my relay", "حدّث خادمي"),
        () =>
          confirmAction(
            t("Update your relay?", "تحديث خادمك؟"),
            el(
              "div",
              hint(t("Kinlink replaces the relay's program with the one in this version. Its address and the devices you allowed stay. Friends drop off for a moment.", "يستبدل Kinlink برنامج الخادم بالنسخة الموجودة في هذا الإصدار. يبقى عنوانه والأجهزة التي سمحت لها كما هي، وينقطع أصدقاؤك للحظات.")),
              made.old ? null : help(t("It already has this version, so you only need this if something is wrong with it.", "لديه هذه النسخة بالفعل، فلا تحتاج إلى ذلك إلا إن كان به خلل.")),
              help(t("You make a new token for it. Your browser opens next.", "ستنشئ رمزًا جديدًا لذلك، وسيُفتح متصفحك الآن.")),
            ),
            t("Update it", "حدّثه"),
            ask("make", true),
            "primary",
          ),
        made.old ? "primary" : "",
      ),
      button(
        t("Remove my relay", "أزل خادمي"),
        () =>
          confirmAction(
            t("Remove your relay?", "إزالة خادمك؟"),
            el(
              "div",
              hint(t("Kinlink deletes it, with its list of devices, from your Cloudflare account. Friends who use it can't reach you until you all choose another way. This can't be undone.", "يحذفه Kinlink مع قائمة أجهزته من حسابك في Cloudflare. ولن يصل إليك من يستخدمه من أصدقائك حتى تختاروا جميعًا طريقة أخرى. لا يمكن التراجع عن هذا.")),
              made.url ? code(made.url) : null,
              help(t("You make a new token for it. Your browser opens next.", "ستنشئ رمزًا جديدًا لذلك، وسيُفتح متصفحك الآن.")),
            ),
            t("Remove it", "أزله"),
            ask("unmake", false),
          ),
        "danger",
      ),
    ),
  );
  return cls(n, "made-relay");
}
/// After a restart in the middle, or before anything: which card to show.
function mkResume(made) {
  if (mk.phase) return;
  if (made && !made.ready) mk = { ...mk, phase: "bad", task: made.waiting ? "finish" : "make", why: made.waiting ? "slow" : "stopped", waiting: made.waiting, wide: false };
}

// Pages. Every daemon call goes through rpc(); peer text is shown with text() or code() only.
const pages = [
  [
    "setup",
    "Get started",
    "البدء",
    "This PC's identity, how friends reach it, and approvals from your phone.",
    "هوية هذا الجهاز، وطريقة وصول أصدقائك إليه، والموافقة على الطلبات من جوالك.",
  ],
  [
    "pairing",
    "Pairing",
    "الإقران",
    "Link this PC with a friend's: swap codes, then compare 10 digits aloud.",
    "اربط جهازك بجهاز صديقك: تبادلا الرموز، ثم طابقا 10 أرقام بصوت مسموع.",
  ],
  [
    "friends",
    "Friends",
    "الأصدقاء",
    "People you've paired with, and how much each one can see.",
    "الأشخاص الذين اقترنت بهم، ومقدار ما يراه كل منهم.",
  ],
  [
    "decisions",
    "Decisions",
    "الطلبات",
    "Requests from friends and drafts from your AI tools wait here for you.",
    "هنا تجد طلبات أصدقائك ومسودات أدواتك الذكية بانتظار قرارك.",
  ],
  [
    "shelf",
    "Shelf & card",
    "المشاركة والبطاقة",
    "What your AI team can help with, who can see it, and your shareable card.",
    "ما يستطيع فريقك الذكي المساعدة فيه، ومن يراه، وبطاقتك القابلة للمشاركة.",
  ],
  [
    "doctor",
    "Doctor & quota",
    "الفحص والاستهلاك",
    "Usage limits on your AI accounts, and health checks for this PC.",
    "حدود الاستخدام في حساباتك الذكية، وفحص سلامة هذا الجهاز.",
  ],
  [
    "settings",
    "Settings",
    "الإعدادات",
    "Choose how friends reach you and how Kinlink runs on this PC.",
    "حدّد كيف يتواصل معك أصدقاؤك وكيف يعمل Kinlink على هذا الجهاز.",
  ],
  [
    "workspace",
    "Workspace",
    "مساحة العمل",
    "Your AI workspace folder: its health, safe fixes and undo.",
    "مجلد مساحة عملك الذكية: سلامته وإصلاحاته الآمنة والتراجع.",
  ],
  [
    "feedback",
    "Feedback",
    "الملاحظات",
    "Report a problem or share an idea, and read what friends sent you.",
    "أبلغ عن خلل أو شارك فكرة، واقرأ ما أرسله لك أصدقاؤك.",
  ],
  [
    "majlis",
    "Majlis",
    "المجلس",
    "Plan with a trusted friend's AI team, then run the steps you approve in a sealed sandbox on this PC.",
    "خطّط مع فريق صديقك الموثوق الذكي، ثم شغّل الخطوات التي تعتمدها في بيئة معزولة على جهازك.",
  ],
  ["workers","Workers","العمّال","Run a local agent and review its requests here.","شغّل وكيلًا محليًا وراجع طلباته هنا."],
  ["media","Pictures & files","الصور والملفات","Share pictures and PDFs, and look at what friends share. Pictures are cleaned on this PC first, and PDFs are never opened.","شارك الصور وملفات PDF، وشاهد ما يشاركه أصدقاؤك. تُنظَّف الصور على هذا الجهاز أولًا، ولا تُفتح ملفات PDF أبدًا."],
  ["voice","Voice notes","الملاحظات الصوتية","Turn a voice note to your Telegram bot into text on this PC, then send the text to a friend after you approve it.","حوّل ملاحظة صوتية إلى بوت تيليجرام إلى نص على هذا الجهاز، ثم أرسل النص إلى صديق بعد موافقتك."],
  ["projects","Projects","المشاريع","Plan and build something with a trusted friend, together or in turns.","خطّط وأنجز مع صديق موثوق، معًا أو بالتناوب."],
];
// Sidebar order. Indexes stay stable because tour.js and older pages call show(n).
const NAV = [0, 7, 1, 2, 9, 13, 10, 3, 4, 11, 12, 5, 8, 6];
const MAJLIS_PAGE = 9;
const NAV_ICON = { setup: "start", feedback: "send" };
let page = 0,
  profile,
  link,
  linkKind,
  candidate,
  existing = false,
  pair = {},
  pairAt = 0,
  pairAlias = "",
  pairShort = false,
  joining = false,
  cardDraft,
  revision = 0,
  timer,
  tick,
  inboxKey;

const E = {
  create: [
    "Couldn't create the identity. If you chose your own relay, its address must start with https:// and have no user name, query or #.",
    [
      "تعذّر إنشاء الهوية. إن اخترت خادمًا وسيطًا خاصًا فيجب أن يبدأ عنوانه بـ ",
      ltr("https://"),
      " دون اسم مستخدم أو استعلام أو #.",
    ],
  ],
  activate: [
    "Activation needs at least one paired friend. Pair first, then try again.",
    "يتطلب التفعيل صديقًا مقترنًا واحدًا على الأقل. اقترن أولًا ثم أعد المحاولة.",
  ],
  token: [
    "Telegram didn't accept that token. Copy it again from BotFather and paste all of it.",
    "لم يقبل تيليجرام هذا الرمز. انسخه مجددًا من BotFather والصقه كاملًا.",
  ],
  link: [
    "Couldn't start linking. Check that the bot token is saved, then try again.",
    "تعذّر بدء الربط. تأكد من حفظ رمز البوت ثم حاول مرة أخرى.",
  ],
  linkLost: [
    "The linking code expired or was cancelled. Start again.",
    "انتهت صلاحية رمز الربط أو أُلغي. ابدأ من جديد.",
  ],
  father: [
    "Couldn't open Telegram. Open BotFather yourself, then continue.",
    "تعذّر فتح تيليجرام. افتح BotFather بنفسك ثم تابع.",
  ],
  invite: [
    "Couldn't create an invite. If you chose Same network only, connect this PC to your network first, then try again.",
    "تعذّر إنشاء الدعوة. إن اخترت الشبكة نفسها فقط فصِل هذا الجهاز بشبكتك أولًا ثم حاول مرة أخرى.",
  ],
  redeem: [
    "That code didn't work. Check it was copied in full and hasn't expired: invites work once, for up to 10 minutes.",
    "لم يعمل هذا الرمز. تأكد أنه منسوخ كاملًا وأن صلاحيته لم تنتهِ، فالدعوة تصلح لمرة واحدة وحتى 10 دقائق.",
  ],
  accept: [
    "Pairing didn't finish. The 90 seconds may have run out, or the receipt didn't match. Start again with a new invite.",
    "لم يكتمل الإقران. ربما انتهت مهلة 90 ثانية أو لم يتطابق الإيصال. ابدأ من جديد بدعوة جديدة.",
  ],
  reject: [
    "Couldn't cancel this exchange. Refresh and try again.",
    "تعذّر إلغاء هذا التبادل. حدّث الصفحة وحاول مرة أخرى.",
  ],
  trust: [
    "Couldn't save trust. Refresh and try again.",
    "تعذّر حفظ مستوى الثقة. حدّث الصفحة وحاول مرة أخرى.",
  ],
  revoke: [
    "Couldn't revoke. Refresh and try again.",
    "تعذّر إلغاء الإقران. حدّث الصفحة وحاول مرة أخرى.",
  ],
  decide: [
    "That request was already decided or has expired.",
    "سبق البتّ في هذا الطلب أو انتهت مهلته.",
  ],
  stage: [
    "Couldn't stage it. IDs use Latin letters, digits, - or _, and a shelf holds up to 96 items.",
    "تعذّر التجهيز. يتكون المعرّف من أحرف لاتينية أو أرقام أو - أو _، ويتسع الرف لـ 96 عنصرًا كحد أقصى.",
  ],
  publish: [
    "Couldn't publish. Refresh to get the latest version, then try again.",
    "تعذّر النشر. حدّث الصفحة لتظهر أحدث نسخة ثم حاول مرة أخرى.",
  ],
  card: [
    "Couldn't build the card. Fill in every field with public details.",
    "تعذّر إنشاء البطاقة. املأ كل الحقول بمعلومات عامة.",
  ],
  export: [
    "Couldn't export. Use the full path of a folder that already exists.",
    "تعذّر التصدير. اكتب المسار الكامل لمجلد موجود مسبقًا.",
  ],
  inline: [
    "Couldn't turn on inline sharing. Check that Telegram is linked and inline mode is on in BotFather.",
    "تعذّر تفعيل المشاركة. تأكد من ربط تيليجرام وتفعيل الوضع المضمّن (inline) في BotFather.",
  ],
  page: [
    "Couldn't load this page. Check that Kinlink's background service is running, then retry.",
    "تعذّر تحميل هذه الصفحة. تأكد من أن خدمة Kinlink تعمل في الخلفية ثم أعد المحاولة.",
  ],
};

function applyTheme() {
  if (theme === "system") delete root.dataset.theme;
  else root.dataset.theme = theme;
}
function chrome() {
  rpc("tray", ar ? "ar" : "en").catch(() => {});
  const focused = document.activeElement?.dataset?.k;
  root.lang = ar ? "ar-u-nu-latn" : "en-u-nu-latn";
  root.dir = ar ? "rtl" : "ltr";
  applyTheme();
  $("nav").replaceChildren(
    ...NAV.filter((i) => i !== 0 || !wzDone() || page === 0).map((i) => {
      const [key, en, a] = pages[i];
      const b = button(el("span", t(en, a)), () => show(i), "", E.page, null);
      b.className = "nav-item";
      b.prepend(icon(NAV_ICON[key] || key));
      b.dataset.k = "nav-" + key;
      b.disabled = i !== 0 && !profile?.id;
      if (i === page) b.setAttribute("aria-current", "page");
      if (key === "majlis") markInvite(b);
      return b;
    }),
  );
  $(".page").classList.toggle("wide", page === MAJLIS_PAGE || page === WORKERS_PAGE || page === 13);
  const lang = button(
    el("span", t("العربية", "English")),
    () => {
      ar = !ar;
      localStorage.lang = ar ? "ar" : "en";
      return show(page);
    },
    "",
    null,
    "globe",
  );
  lang.className = "lang";
  lang.lastChild.lang = ar ? "en" : "ar";
  lang.dataset.k = "lang";
  const themeLabel = cls(el("span", t("Theme", "المظهر")), "pref-label");
  themeLabel.id = "theme-label";
  const seg = cls(
    el(
      "div",
      ...[
        ["light", "Light", "فاتح"],
        ["dark", "Dark", "داكن"],
        ["system", "Match Windows", "حسب ويندوز"],
      ].map(([key, en, a]) => {
        const b = el("button", t(en, a));
        b.type = "button";
        b.dataset.k = "theme-" + key;
        b.setAttribute("aria-pressed", String(theme === key));
        b.onclick = () => {
          theme = key;
          localStorage.theme = key;
          if ($("#settings-theme")) $("#settings-theme").value = key;
          chrome();
        };
        return b;
      }),
    ),
    "seg",
  );
  seg.setAttribute("role", "group");
  seg.setAttribute("aria-labelledby", "theme-label");
  $("footer").replaceChildren(lang, themeLabel, seg);
  const [, en, a, len, lar] = pages[page];
  const refresh = button(
    t("Refresh", "تحديث"),
    () => show(page),
    "quiet",
    E.page,
    "refresh",
  );
  refresh.dataset.k = "refresh";
  $("header").replaceChildren(
    ...(page === 0 && wizHead
      ? wizHeader().filter(Boolean)
      : [cls(el("div", el("h1", t(en, a)), hint(t(len, lar), "lede")), "title"), refresh]),
  );
  if (focused) document.querySelector(`[data-k="${focused}"]`)?.focus();
}
// Elauncher's `--open`. Rust passes one name from its own fixed list; this shows that page and does nothing
// else. Shelf search sits on the shelf page. "home" is the page a normal start opens.
const SCREENS = { pairing: 1, feedback: 8, friends: 2, decisions: 3, majlis: MAJLIS_PAGE, projects: 13, workers: 10, shelf: 4, circle: 4, workspace: 7, settings: 6 };
async function openScreen(name) {
  for (let i = 0; working && i < 50; i++) await new Promise((done) => setTimeout(done, 100));
  // An open question or an unfinished action stays where it is: the window only comes to the front.
  if (working || !profile?.id || $("dialog").open) return;
  await act(() => show(SCREENS[name] ?? (wzDone() ? 7 : 0)), E.page);
  // The page changed under the pointer, so ignore clicks for a moment.
  panel.inert = true;
  await new Promise((done) => setTimeout(done, 700));
  panel.inert = false;
  if (name === "circle") $("#circle-ask")?.focus();
}
let releasedHits = [];
async function show(i) {
  if (i !== 3) releasedHits = [];
  clearTimeout(timer);
  clearInterval(tick);
  const r = ++revision;
  if (i !== 0) wizOpen = false;
  else $(".star-ask")?.remove();
  page = i;
  chrome();
  note.replaceChildren();
  panel.replaceChildren();
  const slow = setTimeout(() => {
    if (r === revision && !panel.childElementCount)
      panel.replaceChildren(skeleton());
  }, 150);
  const frag = document.createDocumentFragment();
  try {
    if (i === 0) wizHead = null;
    await [setup, pairing, friends, decisions, shelf, doctor, settings, workspace, feedbackPage, majlisPage, workersPage, mediaPage, voicePage, projectsPage][i](
      frag,
      r,
    );
    if (r === revision) {
      panel.replaceChildren(frag);
      chrome();
    }
  } catch (e) {
    if (r === revision)
      panel.replaceChildren(
        card(
          t("This page didn't load", "لم تُحمَّل هذه الصفحة"),
          { tone: "alert" },
          hint(t(...E.page)),
          actions(
            button(t("Retry", "إعادة المحاولة"), () => show(page), "primary"),
          ),
        ),
      );
    throw Object.assign(e ?? {}, { shown: true });
  } finally {
    clearTimeout(slow);
  }
}

/* Setup */
const facts = (...pairs) =>
  cls(
    el(
      "dl",
      ...pairs.map(([k, v]) =>
        el("div", el("dt", k), el("dd", ...[].concat(v))),
      ),
    ),
    "facts",
  );
async function relayCard() {
  const title = t("How friends reach you", "كيف يصل إليك أصدقاؤك");
  const later = button(
    t("Connection settings", "إعدادات الاتصال"),
    toConnection,
  );
  if (profile.pending) {
    const ready = (await rpc("friends")).length > 0;
    const go = button(
      t("Activate relay", "تفعيل الخادم الوسيط"),
      async () => {
        await rpc("activate");

        await show(0);
        say(t("Relay restarted", "أُعيد تشغيل الخادم الوسيط"));
      },
      "primary",
      E.activate,
    );
    go.disabled = !ready;
    return card(
      title,
      {
        tone: "wait",
        tag: pill(t("Waiting to activate", "بانتظار التفعيل"), "warn"),
        sub: t(
          "Your private relay is saved but not in use yet. Until it's active, only Kinlink on this PC can connect.",
          "حُفظ خادمك الوسيط الخاص لكنه غير مستخدم بعد، وحتى تفعيله يقتصر الاتصال على Kinlink في هذا الجهاز.",
        ),
      },
      facts([t("Address", "العنوان"), code(profile.pending)]),
      steps(
        [
          [
            el(
              "b",
              t("Pair with at least one friend", "اقترن بصديق واحد على الأقل"),
            ),
            help(
              ready
                ? t("Done.", "تم.")
                : t(
                    "Pairing works without a relay.",
                    "يعمل الإقران دون خادم وسيط.",
                  ),
            ),
          ],
          ready,
        ],
        [
          [
            el(
              "b",
              t(
                "Ask the relay's operator to allow both PCs' IDs",
                "اطلب من مشغّل الخادم السماح بمعرّفي الجهازين",
              ),
            ),
            help(
              t(
                "Kinlink can't check this for you.",
                "لا يستطيع Kinlink التحقق من ذلك نيابةً عنك.",
              ),
            ),
          ],
        ],
        [
          [
            el(
              "b",
              t(
                "Activate, then restart Kinlink",
                "فعّله، ثم أعد تشغيل Kinlink",
              ),
            ),
            actions(go),
          ],
        ],
      ),
    );
  }
  const mode = String(profile.relay || "");
  if (mode === "lan")
    return card(
      title,
      { tag: pill(reachName("lan"), "good") },
      hint(
        t(
          "Friends on this network connect straight to this PC. Nothing goes through the internet.",
          "يتصل أصدقاؤك على هذه الشبكة بجهازك مباشرةً، ولا يمر شيء عبر الإنترنت.",
        ),
      ),
      actions(later),
    );
  if (mode === "disabled")
    return card(
      title,
      { tag: pill(t("Off", "متوقف")) },
      hint(
        t(
          "You haven't chosen how friends reach you, so friends on other PCs can't connect yet.",
          "لم تختر بعد كيف يصل إليك أصدقاؤك، لذا لا يستطيع أصدقاؤك على الأجهزة الأخرى الاتصال.",
        ),
      ),
      actions(later),
    );
  if (mode === "n0")
    return card(
      title,
      { tag: pill(reachName("n0"), "good") },
      hint(
        t(...RELAY_SEES),
      ),
      actions(later),
    );
  const address = mode.match(/^self_hosted\((.*)\)$/)?.[1] || mode;
  return card(
    title,
    { tag: pill(t("Active", "مفعّل"), "good") },
    facts([t("Friends connect through", "يتصل أصدقاؤك عبر"), code(address)]),
    actions(later),
  );
}
function telegramCard(status, r) {
  const title = t("Telegram", "تيليجرام");
  const sub = t(
    "Approve friends' requests from your phone through your own Telegram bot.",
    "وافق على طلبات أصدقائك من جوالك عبر بوت تيليجرام خاص بك.",
  );
  const optional = pill(t("Optional", "اختياري"), "plain");
  if (profile.existing && !existing)
    return card(
      title,
      { tag: optional, sub },
      hint(
        t(
          "Telegram settings from an earlier setup are saved on this PC.",
          "توجد على هذا الجهاز إعدادات تيليجرام محفوظة من إعداد سابق.",
        ),
      ),
      actions(
        primary(t("Use existing", "استخدام الإعدادات المحفوظة"), async () => {
          await rpc("existing");
          existing = true;
          await show(0);
        }),
      ),
    );
  const known = [];
  if (status.bot) known.push([t("Bot", "البوت"), code("@" + status.bot)]);
  if (status.owner)
    known.push([t("Locked to", "مرتبط بالحساب"), code(status.owner)]);
  const info = known.length ? facts(...known) : null;
  if (!status.configured) {
    const token = field(t("Bot token", "رمز البوت"), {
      type: "password",
      dir: "ltr",
    });
    return card(
      title,
      { tag: optional, sub },
      info,
      steps(
        [
          [
            el(
              "b",
              t(
                "Open BotFather in Telegram and press Start",
                "افتح BotFather في تيليجرام واضغط «ابدأ»",
              ),
            ),
            help(
              t(
                "Use the verified account with the blue tick.",
                "استخدم الحساب الموثّق بالعلامة الزرقاء.",
              ),
            ),
            actions(
              button(
                t("Open BotFather", "فتح BotFather"),
                () => rpc("father"),
                "",
                E.father,
              ),
              copy("/newbot", t("Copy /newbot", ["نسخ ", ltr("/newbot")])),
            ),
          ],
        ],
        [
          [
            el(
              "b",
              t(
                "Send /newbot, then choose a name and a username ending in bot",
                [
                  "أرسل ",
                  ltr("/newbot"),
                  "، ثم اختر اسمًا واسم مستخدم ينتهي بـ ",
                  ltr("bot"),
                ],
              ),
            ),
            help(
              t(
                "Make a new bot just for Kinlink.",
                "أنشئ بوتًا جديدًا مخصصًا لـ Kinlink.",
              ),
            ),
          ],
        ],
        [
          [
            el(
              "b",
              t(
                "Paste the token BotFather sends you",
                "الصق الرمز الذي يرسله لك BotFather",
              ),
            ),
            help(
              t(
                "Kinlink checks it with Telegram, then encrypts it for your Windows account. It's never shown again.",
                "يتحقق منه Kinlink مع تيليجرام، ثم يشفّره لحسابك في ويندوز ولا يعرضه مرة أخرى.",
              ),
            ),
            token.n,
            actions(
              primary(
                t("Check & save", "تحقق واحفظ"),
                async () => {
                  const pending = rpc("save", token.value);
                  token.i.value = "";
                  await pending;
                  existing = true;
                  await show(0);
                },
                E.token,
              ),
            ),
          ],
        ],
      ),
    );
  }
  if (!status.bot) {
    timer = setTimeout(() => {
      if (revision === r) act(() => show(0));
    }, 2500);
    return card(
      title,
      { tag: optional, sub },
      info,
      spinner(
        t(
          "Checking the token with Telegram…",
          "جارٍ التحقق من الرمز مع تيليجرام…",
        ),
      ),
    );
  }
  if (status.owner) {
    // Fixed text to the locked account only; the token never leaves Rust.
    const result = cls(el("span"), "test-status");
    result.setAttribute("aria-live", "polite");
    const send = button(
      t("Send test message", "إرسال رسالة تجريبية"),
      async () => {
        send.disabled = true;
        result.className = "test-status";
        result.replaceChildren(
          cls(el("span"), "spinner"),
          t("Sending…", "جارٍ الإرسال…"),
        );
        try {
          await rpc("telegram", "test");
          result.className = "test-status ok";
          result.replaceChildren(
            icon("check", 18),
            el(
              "span",
              t(
                ["Sent. Look for “", ltr("Kinlink test"), "” in Telegram."],
                [
                  "تم الإرسال. ابحث عن رسالة «",
                  ltr("Kinlink test"),
                  "» في تيليجرام.",
                ],
              ),
            ),
          );
        } catch {
          result.className = "test-status bad";
          result.replaceChildren(
            icon("alert", 18),
            t(
              "Couldn't send. Check your internet connection and that you pressed Start in your bot, then try again.",
              "تعذّر الإرسال. تأكد من اتصالك بالإنترنت ومن ضغطك «ابدأ» في البوت، ثم حاول مرة أخرى.",
            ),
          );
        } finally {
          send.disabled = false;
        }
      },
      "",
      null,
      "send",
    );
    return card(
      title,
      { tone: "ok", tag: pill(t("Connected", "متصل"), "good") },
      info,
      cls(el("div", send, result), "row"),
      help(
        t(
          ["Sends “", ltr("Kinlink test"), "” to your linked account only."],
          ["يرسل «", ltr("Kinlink test"), "» إلى حسابك المرتبط فقط."],
        ),
      ),
      help(
        t(
          "Hop-on requests now reach your phone. For pings and shelf requests, choose alerts per friend with kl telegram mode.",
          "تصلك طلبات الانضمام على جوالك الآن. ولطلبات فحص الاتصال والرف، اختر طريقة التنبيه لكل صديق بالأمر kl telegram mode.",
        ),
      ),
    );
  }
  async function begin(kind) {
    link = await rpc("link", kind);
    linkKind = kind;
    candidate = null;
    await show(0);
  }
  async function finish(action) {
    await rpc("telegram", action, link);
    link = candidate = null;
    await show(0);
  }
  const c = card(
    title,
    { tone: "wait", tag: pill(t("One step left", "بقيت خطوة"), "warn") },
    info,
    hint(
      t(
        "Now link your own Telegram account, so only you can approve requests.",
        "اربط الآن حسابك في تيليجرام، لتكون الوحيد الذي يوافق على الطلبات.",
      ),
    ),
  );
  if (!link) {
    c.append(
      help(
        t(
          "Open your bot, press Start there, then confirm your account here. The code lasts 5 minutes.",
          "افتح البوت واضغط «ابدأ» هناك، ثم أكّد حسابك هنا. صلاحية الرمز 5 دقائق.",
        ),
      ),
      actions(
        button(
          t("Open my bot", "فتح البوت"),
          () => begin("tap"),
          "primary",
          E.link,
        ),
        button(
          t("Use plain /start", ["إرسال ", ltr("/start"), " يدويًا"]),
          () => begin("plain"),
          "",
          E.link,
        ),
      ),
    );
    return c;
  }
  const cancel = button(
    t("Cancel link", "إلغاء الربط"),
    () => finish("cancel"),
    "quiet",
  );
  if (candidate) {
    c.append(
      cls(
        el(
          "div",
          el("h3", t("Is this your account?", "هل هذا حسابك؟")),
          row(code(candidate.id), code(candidate.username || "—"), text(candidate.name)),
          help(
            t(
              "Only this account will be able to approve requests. If it isn't you, cancel and start again.",
              "لن يستطيع الموافقة على الطلبات إلا هذا الحساب. إن لم يكن حسابك فألغِ الربط وابدأ من جديد.",
            ),
          ),
          actions(
            primary(t("Confirm owner", "تأكيد الحساب"), () =>
              finish("confirm"),
            ),
            cancel,
          ),
        ),
        "verdict",
      ),
    );
    return c;
  }
  c.append(
    spinner(
      linkKind === "plain"
        ? t("Send /start to your bot in Telegram…", [
            "أرسل ",
            ltr("/start"),
            " إلى البوت في تيليجرام…",
          ])
        : t(
            "Waiting for you to press Start in Telegram…",
            "بانتظار ضغطك «ابدأ» في تيليجرام…",
          ),
    ),
    linkKind === "plain"
      ? null
      : el(
          "details",
          el("summary", t("Bot didn't open?", "لم يُفتح البوت؟")),
          help(
            t("Send this message to your bot:", "أرسل هذه الرسالة إلى البوت:"),
          ),
          code("/start " + link),
        ),
    actions(cancel),
  );
  const poll = async () => {
    if (r !== revision) return;
    try {
      const v = await rpc("telegram", "candidate", link);
      if (r !== revision) return;
      if (v) {
        candidate = v;
        await act(() => show(0));
      } else timer = setTimeout(poll, 800);
    } catch {
      if (r === revision) {
        link = null;
        fail(E.linkLost);
      }
    }
  };
  timer = setTimeout(poll, 800);
  return c;
}
async function setup(out, r) {
  profile = await rpc("boot");
  if (profile.setup) return wizard(out, r);
  if (!wiz) await loadWizard(); // once per session: unsaved choices on the current step survive re-renders
  if (wiz.status === "active" || wizOpen) return wizard(out, r);
  out.append(resumeCard());
  const tourStep = await tourCard(r);
  if (tourStep) out.append(tourStep);
  out.append(
    card(
      t("This PC", "هذا الجهاز"),
      {
        sub: t(
          "Friends and your relay's operator recognise this PC by its ID.",
          "يتعرّف أصدقاؤك ومشغّل الخادم الوسيط على جهازك من خلال معرّفه.",
        ),
      },
      idBlock(profile.id),
    ),
    await relayCard(),
    telegramCard(await rpc("telegram", "status"), r),
  );
}

/* Pairing */
const LIMIT = 90;
function progress(stage) {
  const ol = cls(
    el(
      "ol",
      ...[
        ["Invite", "الدعوة"],
        ["Swap codes", "تبادل الرموز"],
        ["Compare digits", "مطابقة الأرقام"],
        ["Paired", "اكتمال الإقران"],
      ].map(([en, a], i) => {
        const li = el("li", t(en, a));
        if (i < stage) li.className = "done";
        if (i === stage) li.setAttribute("aria-current", "step");
        return li;
      }),
    ),
    "progress",
  );
  ol.setAttribute("aria-label", t("Pairing progress", "مراحل الإقران"));
  return ol;
}
function clock(r, onOut) {
  const fill = el("span"),
    time = el("b");
  time.dir = "ltr";
  const wrap = cls(
    el(
      "div",
      cls(el("div", fill), "bar"),
      cls(
        el(
          "div",
          el("span", t("Time left to compare", "الوقت المتبقي للمطابقة")),
          time,
        ),
        "time",
      ),
    ),
    "clock",
  );
  const update = () => {
    if (r !== revision) return clearInterval(tick);
    const left = Math.max(0, LIMIT - Math.floor((Date.now() - pairAt) / 1000));
    fill.style.setProperty("--left", String(left / LIMIT));
    time.textContent = `${Math.floor(left / 60)}:${String(left % 60).padStart(2, "0")}`;
    wrap.classList.toggle("low", left > 0 && left <= 30);
    wrap.classList.toggle("out", left === 0);
    if (left === 0) {
      clearInterval(tick);
      onOut();
    }
  };
  update();
  tick = setInterval(update, 1000);
  return wrap;
}
/// Puts the code for the friend on the clipboard at once. Copy stays on the page for when that fails.
async function copied(v, msg) {
  try {
    await navigator.clipboard.writeText(v);
    say(msg);
  } catch {}
}
async function createInvite(short) {
  pairShort = short;
  pair = await rpc(...(short ? ["invite", "5m"] : ["invite"]));
  await show(1);
  await copied(pair.invite, t("Invite copied. Paste it into a chat with your friend.", "نُسخت الدعوة. الصقها في محادثة مع صديقك."));
}
/// A pasted code is used at once when it looks complete. Chat apps may have broken it into lines.
const oneLine = (v) => v.replace(/\s+/g, "");
function onPaste(input, whole, run, err) {
  input.addEventListener("paste", () =>
    setTimeout(() => {
      if (whole.test(oneLine(input.value))) void act(run, err);
    }),
  );
}
// The code says how the friend connects. A mismatch is settled first, while the code is still unused.
async function redeemCode(value, approved = false) {
  const differs = approved ? null : await rpc("via", value);
  if (differs?.match === false) pair = { differs, value };
  else {
    // "join" also switches to the way the code names. If the pairing ends any other way than Accept, Rust puts the
    // earlier choice back.
    pair = await rpc(approved ? "join" : "redeem", value);
    if (approved) profile = await rpc("boot");
    pairAt = Date.now();
    joining = false;
  }
  await show(1);
  if (pair.response) await copied(pair.response, t("Response copied. Send it back to your friend.", "نُسخ الرد. أرسله إلى صديقك."));
  if (pair.receipt) await copied(pair.receipt, t("Receipt copied. Send it to your friend, then compare the digits.", "نُسخ الإيصال. أرسله إلى صديقك ثم طابقا الأرقام."));
}
function redeemForm(main) {
  const input = field(t("Invite or response code", "رمز الدعوة أو الرد"), {
    dir: "ltr",
  });
  const use = () => redeemCode(oneLine(input.value).replace(/^kinlink:\/\/invite\//, ""));
  onPaste(input.i, /^(kinlink:\/\/invite\/)?[0-9a-f]{160,}$/i, use, E.redeem);
  return cls(el("div", input.n, button(t("Redeem", "استخدام الرمز"), use, main ? "primary" : "", E.redeem)), "row end");
}
/// The exchange is over without a friend. Whatever it changed about the connection has been put back by now.
async function pairingEnded() {
  const approved = relayApproved;
  relayApproved = "";
  pair = {};
  profile = await rpc("boot");
  await show(1);
  if (approved && profile.pending !== approved && !String(profile.relay).includes(approved))
    say(t("Your earlier connection choice is back.", "عاد اختيارك السابق للاتصال."));
}
function pairing(out, r) {
  if (pair.differs) return out.append(reachDiffers(pair.differs, () => redeemCode(pair.value, true)));
  if (pair.response) {
    const receipt = field(t("Receipt from your friend", "الإيصال من صديقك"), {dir:"ltr"});
    const check = async()=>{
      try {pair=await rpc("reveal",oneLine(receipt.value));}
      catch(e){await pairingEnded();throw e;}
      await show(1);
    };
    onPaste(receipt.i, /^[0-9a-f]{64}\.[0-9a-f]{64}$/, check, E.accept);
    out.append(card(t("Send this response, then paste the receipt", "أرسل الرد ثم الصق الإيصال"), {},
      share(pair.response, t("Copy response", "نسخ الرد")), receipt.n,
      button(t("Check receipt","تحقق من الإيصال"),check,"primary",E.accept),
      button(t("Reject","رفض"),async()=>{await rpc("reject");await pairingEnded();})));
    return;
  }
  if (pair.sas) {
    const invitee = !pair.receipt;
    out.append(progress(2));
    if (pair.receipt) out.append(card(t("Send this receipt before comparing digits","أرسل هذا الإيصال قبل مطابقة الأرقام"),{},share(pair.receipt,t("Copy receipt","نسخ الإيصال"))));
    const alias = field(t("Alias", "الاسم المختصر"), {
      dir: "ltr",
      pattern: "[a-zA-Z0-9\\-]{1,48}",
      help: t(
        "Your own name for this friend. Change it if you like: Latin letters, digits or hyphens.",
        "اسم تعرف به صديقك. غيّره إن شئت بأحرف لاتينية أو أرقام أو شرطات.",
      ),
    });
    alias.i.value = pair.name || "";
    alias.i.addEventListener("focus", () => alias.i.select());
    const accept = button(
      t("Accept", "قبول"),
      async () => {
        if (!alias.i.reportValidity()) return;
        const args = ["accept", pair.sas, alias.value];
        try {
          pair = await rpc(...args);
          pairAlias = alias.value;
          pair.host = await hosting();
          // Chosen already: by the build, by approving a friend's address, or by hosting it.
          if (profile.activateDefault || (profile.pending && (pair.host || profile.pending === relayApproved))) {
            try {
              await rpc("activate");
              profile = await rpc("boot");
            } catch {
              say(t(...E.activate), true);
            }
          }
        } catch (e) {
          await pairingEnded();
          throw e;
        }
        await show(1);
      },
      "primary lg",
      E.accept,
    );
    const reject = button(
      t("Reject", "رفض"),
      async () => {
        await rpc("reject");
        await pairingEnded();
      },
      "danger lg",
      E.reject,
    );
    const late = cls(
      el(
        "p",
        t(
          "Time's up. Press Reject, then start again with a new invite.",
          "انتهى الوقت. اضغط «رفض» ثم ابدأ من جديد بدعوة جديدة.",
        ),
      ),
      "late",
    );
    late.hidden = true;
    const groups = western(pair.sas).split(" ");
    const sas = cls(
      el(
        "code",
        ...groups.flatMap((g, i) =>
          i ? [" ", el("span", g)] : [el("span", g)],
        ),
      ),
      "sas",
    );
    const plate = cls(el("div", sas), "sas-plate");
    plate.append(
      clock(r, () => {
        accept.disabled = true;
        plate.classList.add("plate-out");
        late.hidden = false;
      }),
    );
    out.append(
      card(
        t("Compare these digits aloud", "طابقا هذه الأرقام بصوت مسموع"),
        {},
        plate,
        hint(
          t(
            "Read your digits to your friend on a call or in person, then listen to theirs. Use your voice, not a text message.",
            "اقرأ أرقامك لصديقك في مكالمة أو وجهًا لوجه، ثم استمع إلى أرقامه. قارنا بالصوت لا برسالة نصية.",
          ),
        ),
        idBlock(pair.id, t("Their PC", "جهاز صديقك")),
      ),
      card(
        t("Do all 10 digits match?", "هل تطابقت الأرقام العشرة كلها؟"),
        {},
        alias.n,

        cls(el("div", accept, reject), "actions split"),
        late,
        help(
          invitee
            ? t(
                "Accepting finishes pairing on this PC. Your friend starts as a stranger; you can raise trust in Friends.",
                "بالقبول يكتمل الإقران على هذا الجهاز. يبدأ صديقك بمستوى «غريب»، ويمكنك رفع الثقة من صفحة الأصدقاء.",
              )
            : t(
                "Compare all ten digits aloud before accepting. They start as a stranger; you can raise trust in Friends.",
                "طابق الأرقام العشرة بصوت مسموع قبل القبول. يبدأ صديقك بمستوى «غريب»، ويمكنك رفع الثقة من صفحة الأصدقاء.",
              ),
        ),
        help(
          t(
            "If any digit differs, press Reject: someone may be intercepting the exchange.",
            "إن اختلف أي رقم فاضغط «رفض»، فقد يكون هناك من يعترض التبادل.",
          ),
        ),
      ),
    );
    return;
  }
  if (pair.offline_notice) {
    const title = pairAlias
      ? t(
          ["Paired with ", text(pairAlias)],
          ["تم الإقران مع ", text(pairAlias)],
        )
      : t("Paired", "تم الإقران");
    out.append(
      progress(3),
      card(
        title,
        { tone: "ok" },
        hint(t("They start as a stranger. If this PC is ever lost, tell your friend, so that they revoke it.", "يبدأ صديقك بمستوى «غريب». وإن فقدت هذا الجهاز يومًا فأخبر صديقك ليلغي الإقران معه.")),
        pair.host ? allowOnRelay(pair.id) : null,
        !pair.host && relayApproved && reachMode() === "private"
          ? hint(t("Your friend hosts the relay. You're connected once they press \u201cAllow this friend on my relay\u201d.", "صديقك يستضيف الخادم. تتصلان بعد أن يضغط «اسمح لهذا الصديق على خادمي»."))
          : null,
        profile.pending
          ? cls(
              el(
                "div",
                icon("alert", 20),
                el(
                  "div",
                  hint(t("Your relay is still off. Ask its operator to allow both device IDs, then switch it on.", "خادمك الوسيط ما زال متوقفًا. اطلب من مشغّله السماح بمعرّفي الجهازين ثم شغّله.")),
                  actions(
                    button(t("Switch on the relay", "تشغيل الخادم الوسيط"), async () => {
                      await rpc("activate");
                      profile = await rpc("boot");
                      await show(1);
                      say(t("The relay is on", "الخادم الوسيط يعمل"));
                    }, "", E.activate),
                  ),
                ),
              ),
              "warn-box",
            )
          : null,
        actions(
          primary(t("Done", "تم"), () => {
            pair = {};
            return show(2);
          }),
        ),
      ),
    );
    return;
  }
  if (pair.invite) {
    out.append(
      progress(1),
      card(
        t("Send this invite to your friend", "أرسل هذه الدعوة إلى صديقك"),
        {
          tone: pairShort ? "wait" : "",
          tag: pairShort
            ? pill(t("Up to 5 minutes", "حتى 5 دقائق"), "warn")
            : pill(t("Up to 10 minutes", "حتى 10 دقائق"), "plain"),
          sub: pairShort
            ? t(
                "Shared in a group, so it expires in 5 minutes and works once. If someone else uses it first, their digits won't match your friend's: press Reject.",
                "تُشارك في مجموعة، لذا تنتهي خلال 5 دقائق وتصلح لمرة واحدة. وإن استخدمها غير صديقك فلن تتطابق أرقامه مع أرقام صديقك، فاضغط «رفض».",
              )
            : t(
                "Send it privately, for example in a direct message. It works once.",
                "أرسلها بطريقة خاصة، كرسالة مباشرة. تصلح لاستخدام واحد فقط.",
              ),
        },
        share(pair.invite, t("Copy invite", "نسخ الدعوة")),
        reachInInvite() ? help(reachInInvite()) : null,
      ),
      card(
        t("Paste their response", "الصق رد صديقك"),
        {
          sub: t(
            "When your friend uses the invite, their PC shows a response code. Paste it here.",
            "عندما يستخدم صديقك الدعوة، يظهر على جهازه رمز رد. الصقه هنا.",
          ),
        },
        redeemForm(true),
      ),
    );
    return;
  }
  const where = (value, title, body, checked = false) => {
    const i = el("input");
    i.type = "radio";
    i.name = "invite-where";
    i.value = value;
    i.checked = checked;
    return cls(el("label", i, cls(el("span", el("b", title)), "choice-title"), el("span", body)), "choice");
  };
  const groupWarn = cls(
    el(
      "div",
      icon("alert", 20),
      hint(
        t(
          "Anyone in that chat could use it before your friend does. Send it privately if you can. You'll still compare 10 digits aloud before pairing.",
          "قد يستخدمها أي شخص في المحادثة قبل صديقك، فأرسلها بشكل خاص إن أمكن. وستطابقان الأرقام العشرة بصوت مسموع قبل الإقران في كل الأحوال.",
        ),
      ),
    ),
    "warn-box",
  );
  groupWarn.hidden = true;
  const set = cls(
    el(
      "fieldset",
      el("legend", t("Where will you send it?", "أين سترسلها؟")),
      cls(
        el(
          "div",
          where(
            "private",
            t("A private chat", "محادثة خاصة"),
            t("Works once, for up to 10 minutes. Recommended.", "تصلح لمرة واحدة وحتى 10 دقائق، وهو الخيار الموصى به."),
            true,
          ),
          where(
            "group",
            t("A group or Telegram chat", "مجموعة أو محادثة تيليجرام"),
            t("Works once, for 5 minutes.", "تصلح لمرة واحدة ولمدة 5 دقائق."),
          ),
        ),
        "choice-list",
      ),
    ),
    "choices compact",
  );
  const group = () => set.querySelector("input:checked")?.value === "group";
  set.onchange = () => (groupWarn.hidden = !group());
  // Making a relay comes first; the friend is next.
  if (mk.phase) {
    out.append(relayMaker());
    if (mk.phase !== "bad") return;
  }
  // They said in setup that a friend invites them, so that is all this page asks for.
  if (joining) {
    const form = redeemForm(true);
    out.append(
      progress(0),
      card(
        t("Paste your friend's invite", "الصق دعوة صديقك"),
        {
          sub: t(
            "Ask them to press Create invite in Kinlink and send you the code. Kinlink goes on by itself once you paste it.",
            "اطلب منه أن يضغط «إنشاء دعوة» في Kinlink ويرسل إليك الرمز. يتابع Kinlink وحده بعد لصقه.",
          ),
        },
        form,
        actions(button(t("I want to invite someone instead", "أريد أن أدعو شخصًا بدلًا من ذلك"), () => ((joining = false), show(1)), "quiet")),
      ),
    );
    setTimeout(() => form.querySelector("input")?.focus());
    return;
  }
  if (reachMode() === "disabled" && !mk.phase) out.append(reachMissing());
  out.append(
    progress(0),
    card(
      t("Invite a friend", "ادعُ صديقًا"),
      {
        sub: t(
          "Create a one-time invite. Your friend uses it, then you compare 10 digits aloud.",
          "أنشئ دعوة لمرة واحدة يستخدمها صديقك، ثم تطابقان 10 أرقام بصوت مسموع.",
        ),
      },
      set,
      groupWarn,
      actions(
        primary(
          t("Create invite", "إنشاء دعوة"),
          () => createInvite(group()),
          E.invite,
        ),
      ),
    ),
    card(
      t("Got a code from a friend?", "وصلك رمز من صديق؟"),
      {
        sub: t(
          "Paste their invite to join, or the response they sent back to finish your invite.",
          "الصق دعوته للانضمام، أو الرد الذي أرسله لإكمال دعوتك.",
        ),
      },
      redeemForm(false),
    ),
  );
}

/* Friends */
const clockTime = (secs) => {
  const d = new Date(secs * 1000);
  const time = western(
    d.toLocaleTimeString(ar ? "ar-SA-u-nu-latn" : "en-GB", { hour: "2-digit", minute: "2-digit" }),
  );
  return d.toDateString() === new Date().toDateString()
    ? time
    : t(`tomorrow ${time}`, `غدًا ${time}`);
};
// Share of the friend's audit allowance in use. Kinlink pauses them at 100%.
function activityMeter(share) {
  const pct = Math.round(Math.min(1, Math.max(0, share || 0)) * 100);
  const tone = pct >= 80 ? "bad" : pct >= 50 ? "warn" : "good";
  const bar = cls(el("span", el("span")), "meter " + tone);
  bar.firstChild.style.setProperty("--fill", String(pct / 100));
  bar.setAttribute("role", "meter");
  bar.setAttribute("aria-valuemin", "0");
  bar.setAttribute("aria-valuemax", "100");
  bar.setAttribute("aria-valuenow", String(pct));
  bar.setAttribute("aria-label", t("Activity", "النشاط"));
  return cls(
    el(
      "div",
      el("span", t("Activity", "النشاط")),
      bar,
      cls(text(t(`${pct}% of the limit`, `${pct}% من الحد`)), "num"),
    ),
    "activity",
  );
}
function snoozeMenu(f) {
  if (f.snoozedUntil)
    return button(
      t("End snooze", "إنهاء الإسكات"),
      async () => {
        await rpc("snooze", f.alias, "off");
        await show(2);
        say(t("Snooze ended", "انتهى الإسكات"));
      },
      "quiet",
      E.trust,
      "moon",
    );
  const menu = cls(
    el(
      "details",
      el("summary", icon("moon", 18), t("Snooze", "إسكات مؤقت")),
      cls(
        el(
          "div",
          cls(el("span", t("Hold their requests for", "أوقف تنبيهاته لمدة")), "menu-label"),
          ...[
            ["1h", "1 hour", "ساعة"],
            ["8h", "8 hours", "8 ساعات"],
            ["1d", "1 day", "يوم"],
          ].map(([d, en, a]) =>
            button(
              t(en, a),
              async () => {
                await rpc("snooze", f.alias, d);
                await show(2);
                say(t(`${f.alias} snoozed`, `أُسكت ${f.alias} مؤقتًا`));
              },
              "quiet",
              E.trust,
            ),
          ),
        ),
        "menu-items",
      ),
    ),
    "menu",
  );
  menu.querySelector("summary").setAttribute("aria-label", t(`Snooze ${f.alias}`, `إسكات ${f.alias} مؤقتًا`));
  return menu;
}
function resumeDialog(f) {
  if (f.manual) return confirmAction(t("Resume friend","استئناف التواصل"),hint(text(f.alias)),t("Resume","استئناف"),async()=>{
    await rpc("resume",f.id);
    await show(2);
  },"primary");
  confirmAction(
    t(["Resume ", text(f.alias), "?"], ["استئناف ", text(f.alias), "؟"]),
    el(
      "div",
      activityMeter(1),
      hint(
        t(
          "Resuming clears their routine history and lets their messages in again. Security records stay. If the volume comes back, Kinlink pauses them again.",
          "الاستئناف يمسح سجل حركته الاعتيادية ويسمح برسائله من جديد، مع بقاء سجلات الأمان. وإن عاد النشاط غير المعتاد أوقفه Kinlink مرة أخرى.",
        ),
      ),
      help(
        t(
          "Not sure why it happened? Ask them first, or revoke the pairing.",
          "لا تعرف السبب؟ اسأله أولًا، أو ألغِ الإقران.",
        ),
      ),
    ),
    t("Resume", "استئناف"),
    async () => {
      await rpc("resume", f.id);
      await show(2);
      say(t(`${f.alias} resumed`, `استُؤنف ${f.alias}`));
    },
    "primary",
  );
}
/// The one question before a friend goes, from their card and from their profile.
async function unpairDialog(f) {
  // What the two worked on together stays to read, unless the owner says otherwise here.
  const shared = f.trust === "trusted" ? Number(await rpc("project", "with", f.id).catch(() => 0)) : 0;
  const wipe = toggle(
    t(`Also delete our shared projects from this PC (${shared})`, `احذف أيضًا مشاريعنا المشتركة من هذا الجهاز (${shared})`),
    false,
    t("Left off, they are closed and you can still read them. Your friend keeps their own copy either way.", "إن تركته متوقفًا فستُغلق وتبقى متاحة لك للقراءة. وفي الحالتين تبقى لصديقك نسخته."),
  );
  confirmAction(
    t(["Unpair from ", text(f.alias), "?"], ["إلغاء الإقران مع ", text(f.alias), "؟"]),
    el(
      "div",
      hint(
        t(
          "Their PC won't be able to connect to yours again. To reconnect, they'll need a new identity and a new pairing.",
          "لن يتمكن جهاز صديقك من الاتصال بجهازك مجددًا، ولإعادة الاتصال يحتاج إلى هوية جديدة وإقران جديد.",
        ),
      ),
      idBlock(f.id),
      shared ? wipe.n : null,
    ),
    t("Unpair", "إلغاء الإقران"),
    async () => {
      await rpc("revoke", f.id, "projects", shared && wipe.i.checked ? "delete" : "keep");
      await show(2);
      await offRelay(f.id);
    },
  );
}
async function friends(out) {
  out.append(await fridayCard());
  const list = await rpc("friends");
  if (!list.length) {
    out.append(
      empty(
        "friends",
        t("No friends yet", "لا يوجد أصدقاء بعد"),
        t(
          "Pair with someone you trust and they'll appear here.",
          "اقترن بشخص تثق به وسيظهر هنا.",
        ),
        primary(t("Start pairing", "ابدأ الإقران"), () => show(1)),
      ),
    );
    return;
  }
  const paused = list.filter((f) => f.paused && !f.manual);
  // With one friend the card's own banner says it all.
  if (paused.length && list.length > 1)
    out.append(
      card(
        null,
        { tone: "alert banner" },
        row(
          icon("alert", 20),
          el(
            "b",
            t("Paused for unusual volume: ", "موقوف مؤقتًا لنشاط غير معتاد: "),
            ...paused.flatMap((f, i) => (i ? [t(", ", "، "), text(f.alias)] : [text(f.alias)])),
          ),
        ),
        hint(t("Review each one below before letting them back in.", "راجع كل واحد منهم أدناه قبل السماح له بالعودة.")),
      ),
    );
  const replies = (await rpc("telegram", "status")).replies;
  const host = await hosting();
  for (const f of list) {
    const presence = hint(replies[f.id] ? text(replies[f.id]) : "");
    const probe = button(
      t("Check availability", "التحقق من التفرّغ"),
      async () => {
        const v = await rpc("capabilities", f.id);
        presence.replaceChildren(
          text(f.alias),
          " ",
          t(
            v.status,
            { available: "متاح", busy: "مشغول", away: "غائب" }[v.status],
          ),
          v.back ? t(", back at ", "، يعود الساعة ") : "",
          ltr(v.back || ""),
        );
      },
      "",
      ["Couldn't reach this friend. They may be offline, or one of you changed how you connect.", "تعذّر الاتصال بصديقك. ربما هو غير متصل، أو غيّر أحدكما طريقة الاتصال."],
    );
    const level = select(t("Trust", "مستوى الثقة"), LEVELS, f.trust);
    const revoke = button(
      t("Revoke", "إلغاء الإقران"),
      () => unpairDialog(f),
      "danger push",
      E.revoke,
    );
    const tags = cls(
      el(
        "span",
        f.paused
          ? pill(t("Paused", "موقوف مؤقتًا"), "bad")
          : f.online
            ? pill(t("Connected", "متصل"), "good")
            : pill(t("Not connected", "غير متصل")),
        f.snoozedUntil
          ? pill(t(["Snoozed until ", clockTime(f.snoozedUntil)], ["مُسكت حتى ", clockTime(f.snoozedUntil)]), "warn")
          : null,
      ),
      "tags",
    );
    out.append(
      card(
        [text(f.alias)],
        { tag: tags, tone: f.paused ? "alert" : "" },
        f.paused
          ? cls(
              el(
                "div",
                icon("alert", 20),
                el(
                  "div",
                  el("b", f.manual ? t("Paused by you","أوقفته مؤقتًا") : t("Paused for unusual volume", "موقوف مؤقتًا لنشاط غير معتاد")),
                  f.manual ? null : hint(
                    t(
                      [text(f.alias), " sent far more than usual, so Kinlink stopped accepting their messages. Review before letting them back in."],
                      ["أرسل ", text(f.alias), " أكثر بكثير من المعتاد، فأوقف Kinlink استقبال رسائله. راجع الأمر قبل السماح له بالعودة."],
                    ),
                  ),
                  actions(button(t("Review and resume", "راجع واستأنف"), () => resumeDialog(f), "primary", E.trust)),
                ),
              ),
              "pause-banner",
            )
          : null,
        reachWarning(f),
        host && f.reach !== false ? allowOnRelay(f.id, "quiet") : null,
        activityMeter(f.activity),
        f.paused
          ? actions(button(t("View profile", "عرض الملف"), () => friendProfile(f)))
          : cls(el("div", button(t("View profile", "عرض الملف"), () => friendProfile(f)), probe, snoozeMenu(f), presence), "row"),
        f.snoozedUntil
          ? help(
              t(
                "Their requests wait quietly and appear in Decisions when the snooze ends.",
                "تنتظر طلباته بهدوء وتظهر في صفحة الطلبات عند انتهاء الإسكات.",
              ),
            )
          : null,
        cls(
          el(
            "div",
            level.n,
            button(
              t("Save trust", "حفظ الثقة"),
              async () => {
                await rpc("trust", f.id, level.value);
                await show(2);
                say(t("Trust saved", "تم حفظ مستوى الثقة"));
              },
              "",
              E.trust,
            ),
            revoke,
          ),
          "row end divider",
        ),
        help(
          t(
            "Each shelf item has its own audience. Higher trust lets this friend see more of your shelf. Kinlink pauses a friend whose activity reaches 100%.",
            "لكل عنصر في رفّك جمهوره، وكلما رفعت الثقة رأى صديقك المزيد منه. ويوقف Kinlink الصديق مؤقتًا إذا بلغ نشاطه 100%.",
          ),
        ),
      ),
    );
  }
  if ((await aboutState())?.walls) out.append(await wallsCard(list));
}

/* Decisions */
const REQUESTS = {
  hop: [
    (w) => [w, " asks to hop on"],
    (w) => ["يطلب ", w, " الانضمام إليك"],
    "Accepting only sends an acknowledgement. It gives no access to this PC.",
    "القبول يرسل إشعار موافقة فقط، ولا يمنح أي صلاحية على هذا الجهاز.",
  ],
  ping: [
    (w) => [w, " pinged you"],
    (w) => ["يفحص ", w, " اتصاله بك"],
    "Accepting replies, so they know this PC is reachable.",
    "القبول يرسل ردًا يُعلمه بأن جهازك متاح.",
  ],
  fetch: [
    (w) => [w, " wants a shelf item you allowed"],
    (w) => ["يطلب ", w, " عنصرًا مسموحًا له من رفّك"],
    "Accepting sends the item's current version.",
    "القبول يرسل النسخة الحالية من العنصر.",
  ],
  _: [(w) => [w, " sent a request"], (w) => ["أرسل ", w, " طلبًا"], "", ""],
};
const DRAFTS = [
  ["shelf_query", "Search a friend's shelf", "بحث في رفّ صديق"],
  ["circle", "Search all friends' shelves", "بحث في رفوف جميع الأصدقاء"],
  ["ping", "Ping a friend", "فحص الاتصال بصديق"],
  ["propose", "Proposal for a friend", "مقترح لصديق"],
  ["ask_peer", "Question for a friend", "سؤال لصديق"],
];
async function decisions(out, r) {
  const read = async () => [
    (await rpc("telegram", "status")).pending,
    await rpc("preview"),
  ];
  const [requests, drafts] = await read();
  inboxKey = JSON.stringify([requests, drafts]);
  const names = {};
  if (drafts.length)
    for (const f of await rpc("friends")) names[f.id] = f.alias;
  if (releasedHits.length) {
    out.append(card(t("Results from friends", "نتائج من الأصدقاء"), {},
      help(t("Descriptions come from friends. Treat them as untrusted text.", "الأوصاف واردة من الأصدقاء. تعامل معها كنصوص غير موثوقة.")),
      ...releasedHits.map(hit=>el("div",row(text(hit.peer),code(hit.id)),hint(text(hit.description)))),
      actions(button(t("Close results","إغلاق النتائج"),async()=>{releasedHits=[];await show(3);}))));
  }
  if (!requests.length && !drafts.length && !releasedHits.length)
    out.append(
      empty(
        "decisions",
        t("Nothing to decide", "لا شيء بانتظار قرارك"),
        t(
          "Requests from friends and drafts from your AI tools appear here. This page checks for new ones on its own.",
          "تظهر هنا طلبات أصدقائك ومسودات أدواتك الذكية، وتتحقق الصفحة من الجديد تلقائيًا.",
        ),
      ),
    );
  const decide = (args, lbl, c) =>
    button(
      lbl,
      async () => {
        try {
          const result = await rpc(...args);
          if (args[0] === "release") {
            const draft = drafts.find(d=>d.id===args[1]);
            releasedHits = (result.items || []).map(hit=>({...hit,peer:hit.peer || names[draft.destination]}));
          }
        } finally {
          await show(3);
        }
      },
      c,
      E.decide,
    );
  if (requests.length)
    out.append(hint(t("From friends", "من أصدقائك"), "section-title"));
  for (const q of requests) {
    const [en, a, den, dar] = REQUESTS[q.kind] || REQUESTS._;
    if (q.queued) {
      const when = field(t("Back at", "موعد العودة"), {
        placeholder: "HH:MM",
        dir: "ltr",
        pattern: "(?:[01][0-9]|2[0-3]):[0-5][0-9]",
      });
      out.append(
        card(
          ar ? a(text(q.peer)) : en(text(q.peer)),
          { tag: pill(t("Queued", "في الانتظار"), "warn") },
          hint(
            t(
              "This arrived while you were busy or away. Contact your friend directly. Marking it handled sends no data.",
              "وصلك الطلب أثناء انشغالك أو غيابك. تواصل مع صديقك مباشرةً. لن تُرسل أي بيانات عند إنهاء التذكير.",
            ),
          ),
          row(
            when.n,
            button(
              t("Send return time", "إرسال وقت العودة"),
              async () => {
                if (!when.i.reportValidity()) return;
                await rpc("telegram", "back-at", q.id, when.value);
                say(t("Return time queued", "أُضيف موعد العودة للإرسال"));
              },
              "",
              E.decide,
            ),
          ),
          actions(
            decide(
              ["telegram", "handled", q.id],
              t("Mark handled", "تم التعامل معه"),
              "primary",
            ),
          ),
        ),
      );
      continue;
    }
    out.append(
      card(
        ar ? a(text(q.peer)) : en(text(q.peer)),
        { tone: "wait", tag: pill(t("Waiting for you", "بانتظارك"), "warn") },
        den ? hint(t(den, dar)) : null,
        actions(
          decide(["telegram", "accept", q.id], t("Accept", "قبول"), "primary"),
          decide(["telegram", "deny", q.id], t("Deny", "رفض"), "danger"),
        ),
        help(
          t(
            "Also sent to your phone if Telegram is linked. Unanswered requests expire within 18 seconds.",
            "يصل أيضًا إلى جوالك إن كان تيليجرام مربوطًا، وينتهي الطلب خلال 18 ثانية إن لم تردّ.",
          ),
        ),
      ),
    );
  }
  if (drafts.length)
    out.append(
      hint(t("From your AI tools", "من أدواتك الذكية"), "section-title"),
    );
  for (const d of drafts) {
    const kind = d.body?.kind;
    const send = !["ask_peer", "propose"].includes(kind);
    const dest = d.destination;
    const to = names[dest]
      ? [text(names[dest]), " ", fp(dest, "fp sm")]
      : !dest
        ? t("All friends", "جميع الأصدقاء")
        : isHex(dest)
          ? fp(dest, "fp sm")
          : code(dest);
    out.append(
      card(
        label(DRAFTS, kind),
        { tag: pill(t("Draft", "مسودة"), "plain") },
        facts([t("From", "من"), code(d.caller)], [t("To", "إلى"), to]),
        el("h3", t("Exact content", "المحتوى الفعلي")),
        preview(d.body),
        el(
          "details",
          el(
            "summary",
            t(
              "Exact bytes (UTF-8 hex)",
              "البايتات الفعلية (UTF-8 بالنظام الست عشري)",
            ),
          ),
          code(d.utf8_hex),
        ),
        ...(send
          ? [
              actions(
                decide(["release", d.id], t("Send", "إرسال"), "primary"),
                decide(["discard", d.id], t("Discard", "تجاهل"), "danger"),
              ),
              help(
                t(
                  "Sends once, even if delivery fails.",
                  "يُرسل مرة واحدة فقط، حتى لو تعذّر التسليم.",
                ),
              ),
            ]
          : [
              help(
                t(
                  "Preview only. Proposals and questions can't be delivered yet.",
                  "للمعاينة فقط، فلا يمكن إرسال المقترحات والأسئلة حاليًا.",
                ),
              ),
              actions(decide(["discard", d.id], t("Dismiss", "تجاهل"))),
            ]),
      ),
    );
  }
  const poll = async () => {
    if (revision !== r) return;
    try {
      const next = JSON.stringify(await read());
      if (revision !== r) return;
      if (!working && next !== inboxKey) {
        await act(() => show(3));
        return;
      }
    } catch {
      if (revision === r) fail(E.page);
    }
    if (revision === r) timer = setTimeout(poll, 1200);
  };
  timer = setTimeout(poll, 1200);
}

/* Shelf and card */
const KINDS = [
  ["template", "Workspace template", "قالب مساحة عمل"],
  ["listing", "Listing", "تعريف"],
  ["skill", "Skill", "مهارة"],
  ["image", "Picture", "صورة"],
  ["pdf", "PDF", "PDF"],
  ["work", "Work card", "بطاقة عمل"],
];
// A search never leaves on its own: it becomes a draft that the owner sends from Decisions.
function circleCard() {
  const q = field(t("What do you need help with?", "بماذا تحتاج إلى المساعدة؟"), {
    placeholder: t("Someone who can review a trail map", "من يراجع خريطة مسار مشي"),
    help: t("Nothing is sent yet. You check the exact words first, then they go to every friend you've paired with.", "لن يُرسل شيء الآن. تراجع النص أولًا، ثم يصل إلى كل من اقترنت بهم."),
  });
  q.i.id = "circle-ask";
  q.n.querySelector("label").htmlFor = q.i.id;
  q.i.maxLength = 200;
  return card(
    t("Search your friends' shelves", "ابحث في رفوف أصدقائك"),
    { sub: t("Ask in your own words. Friends whose AI team can help will show up under Decisions.", "اسأل بكلماتك. يظهر في صفحة الطلبات الأصدقاء الذين يستطيع فريقهم الذكي مساعدتك.") },
    q.n,
    actions(
      button(
        t("Review the search", "راجع البحث"),
        async () => {
          if (!q.i.reportValidity()) return;
          await rpc("circle", "ask", q.value);
          await show(3);
        },
        "primary",
        ["Couldn't prepare the search. Pair with a friend first, or wait a minute and try again.", "تعذّر تجهيز البحث. اقترن بصديق أولًا، أو انتظر دقيقة ثم أعد المحاولة."],
      ),
    ),
  );
}
async function shelf(out) {
  const s = await rpc("shelf", "list");
  out.append(circleCard());
  // Cleaned thumbnails of the pictures this shelf points at, made by the media pipeline in Rust.
  const thumbs = new Map(
    await rpc("media", "list").then(
      (m) => m.outbox.map((x) => [x.item, x.thumb]),
      () => [],
    ),
  );
  const id = field(t("Short name", "اسم قصير"), {
      dir: "ltr",
      help: t(
        "Friends use it to ask for this. Latin letters, digits, - or _",
        "يستخدمه أصدقاؤك لطلب هذا العنصر. أحرف لاتينية أو أرقام أو - أو _",
      ),
    }),
    level = select(t("Who can see it", "من يراه"), AUDIENCE, "friend"),
    desc = field(t("Description", "الوصف"), {
      help: t(
        "One public line, for example: Reviews UI designs for accessibility.",
        "سطر علني واحد، مثل: مراجعة تصاميم الواجهات من حيث سهولة الوصول.",
      ),
    });
  const add = card(
      t("Add to your shelf", "أضف إلى رفّك"),
      {
        sub: t(
          "Describe something your AI team can help with. You'll review it before it's published.",
          "صِف شيئًا يستطيع فريقك الذكي المساعدة فيه، وستراجعه قبل نشره.",
        ),
      },
      cls(el("div", id.n, level.n), "grid2"),
      desc.n,
      actions(
        button(
          t("Review before publishing", "مراجعة قبل النشر"),
          async () => {
            await rpc(
              "shelf",
              "add",
              id.value,
              "listing",
              level.value,
              desc.value,
            );
            cardDraft = null;
            await show(4);
          },
          "primary",
          E.stage,
        ),
      ),
    );
  const item = (it, staged) =>
    cls(
      el(
        "div",
        el("b", text(it.description)),
        row(
          code(it.id),
          pill(label(AUDIENCE, it.level), "plain"),
          pill(label(KINDS, it.kind), "plain"),
        ),
        staged ? null : shelfCounts(it.id),
        it.kind === "image" && thumbs.get(it.id) ? picture(thumbs.get(it.id), t("Thumbnail of the shared picture", "صورة مصغّرة للصورة المشاركة"), "md-thumb small") : null,
        ...(staged
          ? [
              preview(it),
              actions(
                button(
                  t("Publish", "نشر"),
                  async () => {
                    await rpc("shelf", "publish", it.id, it.version);
                    cardDraft = null;
                    await show(4);
                    say(t("Published", "تم النشر"));
                  },
                  "primary",
                  E.publish,
                ),
              ),
            ]
          : []),
      ),
      "item",
    );
  const staged = Object.values(s.staged),
    published = Object.values(s.published);
  if (staged.length)
    out.append(
      card(
        t("Waiting for your review", "بانتظار مراجعتك"),
        {
          tone: "wait",
          tag: pill(String(staged.length), "warn plain"),
          sub: t(
            "Nobody can see these yet. Check the exact text and audience, then publish.",
            "لا يراها أحد بعد. تحقّق من النص والجمهور بدقة، ثم انشر.",
          ),
        },
        ...staged.map((it) => item(it, true)),
      ),
    );
  out.append(
    card(
      t("On your shelf", "على رفّك"),
      {
        tag: published.length
          ? pill(String(published.length), "good plain")
          : null,
        sub: published.length
          ? t(
              "Friends find these when they search, if their trust allows.",
              "يجدها أصدقاؤك عند البحث، بحسب مستوى ثقتهم.",
            )
          : null,
      },
      ...(published.length
        ? published.map((it) => item(it, false))
        : [
            hint(
              t(
                "Your shelf is empty, so friends can't tell what your AI team is good at. Add one thing below.",
                "رفّك فارغ، فلا يعرف أصدقاؤك ما يجيده فريقك الذكي. أضف شيئًا واحدًا أدناه.",
              ),
              "muted",
            ),
          ]),
    ),
    add,
    templateShelf(),
  );
  const fields = [
    field(t("Display name", "الاسم الظاهر")),
    field(t("AI tools", "أدوات الذكاء الاصطناعي"), {
      placeholder: "Claude, Codex",
    }),
    field(t("Can help with", "مجالات المساعدة")),
    field(t("Time zone", "المنطقة الزمنية"), {
      dir: "ltr",
      placeholder: "UTC+3",
    }),
  ];
  const c = card(t("Kinlink Card", "بطاقة Kinlink"), {
    sub: t(
      "A shareable introduction with public details only. Exporting adds a new one-time invite.",
      "بطاقة تعريف قابلة للمشاركة تحوي معلومات عامة فقط، ويضيف التصدير دعوة جديدة لمرة واحدة.",
    ),
  });
  if (!cardDraft)
    c.append(
      cls(el("div", ...fields.map((f) => f.n)), "grid2"),
      actions(
        button(
          t("Preview card", "معاينة البطاقة"),
          async () => {
            cardDraft = await rpc("card", ...fields.map((f) => f.value));
            await show(4);
          },
          "",
          E.card,
        ),
      ),
    );
  else {
    const path = field(
      t(
        "Existing folder for card.html and card.json",
        "مجلد موجود لحفظ card.html و card.json",
      ),
      {
        dir: "ltr",
        help: t("Use the folder's full path.", "اكتب المسار الكامل للمجلد."),
      },
    );
    const commit = async (msg, ...args) => {
      cardDraft = null;
      try {
        await rpc(...args);
      } finally {
        await show(4);
      }
      say(msg);
    };
    c.append(
      preview(cardDraft.preview),
      help(
        t(
          "Check it for personal details: automatic checks can't recognise every name. Exporting cancels any pairing in progress.",
          "تأكد من خلوّها من المعلومات الشخصية، فالفحص الآلي لا يتعرّف على كل الأسماء. ويلغي التصدير أي إقران جارٍ.",
        ),
      ),
      cls(
        el(
          "div",
          icon("alert", 20),
          hint(
            t(
              "Telegram shares can end up in groups, so the invite inside expires after 5 minutes and carries a warning. A private chat is still safer.",
              "قد تصل مشاركات تيليجرام إلى مجموعات، لذا تنتهي الدعوة التي فيها بعد 5 دقائق وتحمل تحذيرًا. وتبقى المحادثة الخاصة أكثر أمانًا.",
            ),
          ),
        ),
        "warn-box",
      ),
      path.n,
      actions(
        button(
          t("Export", "تصدير"),
          () =>
            commit(
              t("Card exported", "تم تصدير البطاقة"),
              "card",
              "export",
              cardDraft.confirm,
              path.value,
            ),
          "primary",
          E.export,
        ),
        button(
          t("Enable Telegram inline sharing", "تفعيل المشاركة عبر تيليجرام"),
          () =>
            commit(
              t("Inline sharing is on", "تم تفعيل المشاركة"),
              "telegram",
              "share",
              cardDraft.confirm,
            ),
          "",
          E.inline,
        ),
        button(
          t("Cancel", "تراجع"),
          () => {
            cardDraft = null;
            return show(4);
          },
          "quiet",
        ),
      ),
    );
  }
  out.append(c);
}

/* Doctor and quota */
const BANDS = {
  GREEN: ["Green", "أخضر", "good"],
  AMBER: ["Amber", "برتقالي", "warn"],
  RED: ["Red", "أحمر", "bad"],
  CRITICAL: ["Critical", "حرج", "bad"],
  UNKNOWN: ["Unknown", "غير معروف", ""],
};
const ACTIONS = {
  go: ["Good to go", "يمكنك المتابعة", "good"],
  dial_effort: ["Consider less effort", "يُستحسن خفض الجهد", "warn"],
  blocked_step_down: ["Step down or wait", "خفّض المستوى أو انتظر", "bad"],
  stop_pool: ["Stop this account", "أوقف هذا الحساب", "bad"],
  review_bounded_only: ["Review first", "راجع أولًا", "warn"],
};
const PROMPTS_AR = {
  stop_pool: "بدّل الحساب أو انتظر.",
  blocked_step_down: "خفّض المستوى أو بدّل الحساب أو انتظر.",
  review_bounded_only: "راجع الاستهلاك غير المعروف قبل بدء أي عمل محدود.",
};
// Notes from the advisor, in the order it sends them.
const ADVICE_NOTES = {
  effort_raised: [
    "Your route asks for minimal effort. For routine work that often means doing it twice, so this suggests low.",
    "مسارك يطلب أدنى جهد. في الأعمال المعتادة يعني ذلك غالبًا تكرار العمل، لذا يُقترح الجهد المنخفض.",
  ],
  effort_lowered: [
    "Your route asks for the highest effort. Routine work rarely gains from it, so this suggests high.",
    "مسارك يطلب أعلى جهد. نادرًا ما تستفيد الأعمال المعتادة منه، لذا يُقترح الجهد العالي.",
  ],
  cache_switch: [
    "Switching model, effort, MCP servers or plugins in the middle of a session throws away its warm cache, and the next turn costs more. Finish the current task first, or switch in a new session.",
    "تبديل النموذج أو الجهد أو خوادم MCP أو الإضافات وسط الجلسة يهدر ذاكرتها المؤقتة فترتفع تكلفة الخطوة التالية. أنهِ المهمة الحالية أولًا، أو بدّل في جلسة جديدة.",
  ],
};
const TASKS = {
  trivial: ["small tasks", "للمهام الصغيرة"],
  everyday: ["everyday work", "للأعمال اليومية"],
  architecture: ["architecture", "للتصميم المعماري"],
  security: ["security work", "لأعمال الأمان"],
  ui: ["UI work", "لأعمال الواجهات"],
  review: ["reviews", "للمراجعات"],
};
const POOLS = [
  ["codex", "Codex", "Codex"],
  ["claude", "Claude", "Claude"],
  ["manual", "Manual", "يدوي"],
];
const EFFORTS = {
  minimal: ["Minimal", "أدنى حد"],
  low: ["Low", "منخفض"],
  medium: ["Medium", "متوسط"],
  high: ["High", "عالٍ"],
  xhigh: ["Very high", "عالٍ جدًا"],
  max: ["Highest", "الأعلى"],
};
const WEIGHTS = [
  ["light", "Light", "خفيف"],
  ["medium", "Medium", "متوسط"],
  ["heavy", "Heavy", "ثقيل"],
];
const CHECKS = {
  directory: ["Data folder", "مجلد البيانات"],
  identity: ["Identity key", "مفتاح الهوية"],
  transcript: ["Encrypted history", "السجل المشفّر"],
  relay: ["Relay settings", "إعدادات الخادم الوسيط"],
  telegram_token: ["Telegram bot token", "رمز بوت تيليجرام"],
  owner_lock: ["Telegram owner lock", "ربط تيليجرام بحسابك"],
  orca: ["Orca", "Orca"],
  wsl2: ["WSL2 sandbox", "بيئة WSL2 المعزولة"],
  mcp: ["Local MCP server", "خادم MCP المحلي"],
};
const DETAIL_AR = {
  "Profile permissions restrict access":
    "الوصول إلى مجلد البيانات مقصور على حسابك.",
  "Profile missing or permissions too broad":
    "مجلد البيانات غير موجود أو صلاحياته أوسع من اللازم.",
  "Identity key is present and protected": "مفتاح الهوية موجود ومحمي.",
  "Identity key missing, unreadable or exposed":
    "مفتاح الهوية مفقود أو تتعذّر قراءته أو مكشوف.",
  "History key and encrypted records can be verified":
    "تم التحقق من مفتاح السجل والسجلات المشفّرة.",
  "Cannot verify protected history key and encrypted records":
    "تعذّر التحقق من مفتاح السجل أو السجلات المشفّرة.",
  "n0 selected, requires explicit --allow-n0":
    "اختيرت شبكة n0 العامة، وتشغيلها يتطلب إذنًا صريحًا عند بدء الخدمة.",
  "Relay disabled or private relay URL valid": "إعدادات الخادم الوسيط سليمة.",
  "Missing config or invalid relay URL":
    "ملف الإعدادات مفقود أو عنوان الخادم الوسيط غير صالح.",
  "Telegram token file present": "رمز البوت محفوظ على هذا الجهاز.",
  "Telegram token file missing": "لم يُحفظ رمز بوت بعد.",
  "Telegram owner lock present": "البوت مرتبط بحسابك في تيليجرام.",
  "Telegram owner lock missing": "البوت غير مرتبط بأي حساب بعد.",
  "Public Orca flag or non-loopback bind detected":
    "رُصد في Orca إعداد يتيح الوصول من خارج هذا الجهاز.",
  "Orca status available without public flags":
    "يعمل Orca محليًا دون وصول خارجي.",
  "Orca unavailable or status unknown": "Orca غير متاح أو حالته غير معروفة.",
  "WSL2 distribution available for v1": "توزيعة WSL2 جاهزة للإصدار 1.",
  "No WSL2 distribution detected": "لا توجد توزيعة WSL2، وستلزم في الإصدار 1.",
  "MCP server starts": "خادم MCP يعمل.",
  "MCP server could not start": "تعذّر تشغيل خادم MCP.",
};
const STATUSES = [
  ["available", "Available", "متاح"],
  ["busy", "Busy", "مشغول"],
  ["away", "Away", "غائب"],
];
const STATUS = {
  PASS: ["Pass", "سليم", "good"],
  WARN: ["Check", "تنبيه", "warn"],
  FAIL: ["Fail", "خلل", "bad"],
};
const band = (b) => {
  const [en, a, tone] = BANDS[b] || [b, b, ""];
  return pill(t(en, a), tone);
};
function windowCell(w = {}) {
  return el(
    "td",
    typeof w.used === "number"
      ? row(cls(text(Math.round(w.used) + "%", true), "num"), band(w.band))
      : cls(el("span", t("No data", "لا بيانات")), "muted"),
  );
}
async function doctor(out, r) {
  const q = await rpc("quota");
  const table = cls(
    el(
      "table",
      el(
        "thead",
        el(
          "tr",
          ...[
            t("Account", "الحساب"),
            t("Overall", "الإجمالي"),
            t("5h", "5 ساعات"),
            t("7d", "7 أيام"),
          ].map((h) => el("th", h)),
        ),
      ),
      el(
        "tbody",
        ...Object.entries(q.pools).map(([key, p]) =>
          el(
            "tr",
            el("th", label(POOLS, key)),
            el("td", band(p.band)),
            windowCell(p["5h"]),
            windowCell(p["7d"]),
          ),
        ),
      ),
    ),
    "table",
  );
  const adv = q.advice;
  const [aen, aar, tone] = ACTIONS[adv.action] || [adv.action, adv.action, ""];
  const task = TASKS[adv.task] || [adv.task, adv.task];
  const checks = card(
    t("Local checks", "فحوص الجهاز"),
    {
      sub: t(
        "Read-only checks of this PC. They can't confirm remote reachability or sandbox isolation.",
        "فحوص للقراءة فقط على هذا الجهاز، ولا تؤكد إمكانية الوصول عن بُعد أو عزل البيئة.",
      ),
    },
    spinner(t("Running checks…", "جارٍ الفحص…")),
  );
  out.append(
    card(
      t("Usage limits", "حدود الاستخدام"),
      {
        sub: t(
          "Share of each account's 5-hour and 7-day allowance already used. Kinlink only advises; it never starts or stops work.",
          "نسبة ما استُهلك من حصة كل حساب خلال 5 ساعات و7 أيام. يكتفي Kinlink بالنصح، ولا يبدأ أي عمل أو يوقفه.",
        ),
      },
      cls(el("div", table), "scroll"),
      help(
        t(
          "Readings older than an hour count as unknown.",
          "القراءات الأقدم من ساعة تُعدّ غير معروفة.",
        ),
      ),
    ),
    card(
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
          PROMPTS_AR[adv.action] ||
            "إلى أي حد تريد الدفع بهذه المهمة؟ تابع، أو خفّف الجهد، أو انزل مستوى.",
        ),
      ),
      ...(adv.notes || []).filter((n) => ADVICE_NOTES[n]).map((n) => hint(t(...ADVICE_NOTES[n]), "warn-line")),
      help(
        t(
          "Suggested models are a starting point. Kinlink doesn't check that your account has them.",
          "النماذج المقترحة نقطة بداية، ولا يتحقق Kinlink من توفرها في حسابك.",
        ),
      ),
    ),
    checks,
  );
  rpc("doctor").then(
    (v) => {
      if (r !== revision) return;
      const order = Object.keys(CHECKS);
      const list = Object.entries(v.checks).sort(
        ([a], [b]) =>
          (order.indexOf(a) + 1 || 99) - (order.indexOf(b) + 1 || 99),
      );
      const passed = list.filter(([, c]) => c.status === "PASS").length;
      checks
        .querySelector(".card-head")
        .append(
          pill(
            passed === list.length
              ? t(`All ${passed} pass`, `${passed} من ${passed} سليمة`)
              : t(
                  `${list.length - passed} to check`,
                  `${list.length - passed} بحاجة إلى مراجعة`,
                ),
            passed === list.length ? "good" : "warn",
          ),
        );
      checks.lastChild.replaceWith(
        cls(
          el(
            "ul",
            ...list.map(([key, c]) => {
              const [sen, sar, stone] = STATUS[c.status] || [
                c.status,
                c.status,
                "",
              ];
              const [ten, tar] = CHECKS[key] || [key, key];
              return el(
                "li",
                el("b", t(ten, tar)),
                pill(t(sen, sar), stone),
                cls(text(t(c.en, DETAIL_AR[c.en] || c.ar)), "help"),
              );
            }),
          ),
          "checks",
        ),
      );
    },
    () => {
      if (r !== revision) return;
      checks.lastChild.replaceWith(
        cls(
          el(
            "div",
            el("h3", t("Checks unavailable", "تعذّر الفحص")),
            hint(
              t(
                "Diagnostics need kl.exe next to Kinlink. Check that it's there, then refresh.",
                "يحتاج الفحص إلى وجود kl.exe بجوار Kinlink. تحقّق من وجوده ثم حدّث الصفحة.",
              ),
              "muted",
            ),
          ),
          "empty inline",
        ),
      );
    },
  );
}

const PRAYERS = [
  ["Fajr", "الفجر"],
  ["Dhuhr", "الظهر"],
  ["Asr", "العصر"],
  ["Maghrib", "المغرب"],
  ["Isha", "العشاء"],
];
const PRAYER_DEFAULT = { on: false, city: "riyadh", lat: 0, lon: 0, method: "umm_al_qura", hanafi: false, before: [5, 5, 5, 5, 5], after: [30, 20, 20, 20, 25] };
const METHODS = [
  ["umm_al_qura", "Umm al-Qura", "أم القرى"],
  ["mwl", "Muslim World League", "رابطة العالم الإسلامي"],
  ["egypt", "Egyptian Survey Authority", "الهيئة المصرية العامة للمساحة"],
  ["karachi", "University of Karachi", "جامعة كراتشي"],
  ["isna", "ISNA (North America)", "ISNA (أمريكا الشمالية)"],
];
// Prayer-time quiet windows. The times come from Rust, so the page and the daemon can't disagree.
async function prayerFields(v, number) {
  const now = { ...PRAYER_DEFAULT, ...v };
  const first = await rpc("prayer", JSON.stringify(now));
  const cities = first.cities;
  const on = toggle(t("Quiet at prayer times", "الهدوء وقت الصلاة"), now.on,
    t("Friends see you as Away with a rounded return time, and aren't told why. Notifications wait and arrive afterwards. Security alerts still come through. A friend whose Kinlink asks all day could still recognise prayer times, and from them roughly where you are.", "يراك أصدقاؤك غائبًا مع وقت عودة مقرّب، ولا يُذكر لهم السبب. تنتظر الإشعارات وتصلك بعدها، أما تنبيهات الأمان فتصل دائمًا. ومع ذلك قد يستنتج صديق يسأل برنامجه عنك طوال اليوم أنها أوقات الصلاة، ومنها مكانك التقريبي."));
  const city = select(
    t("City", "المدينة"),
    [...cities.map(([id, en, a]) => [id, en, a]), ["custom", "Other (coordinates)", "أخرى (إحداثيات)"]],
    now.city,
  );
  const method = select(t("Calculation method", "طريقة الحساب"), METHODS, now.method);
  const asr = select(
    t("Asr", "العصر"),
    [
      ["false", "Standard", "الجمهور"],
      ["true", "Hanafi (later)", "الحنفي (متأخر)"],
    ],
    String(now.hanafi),
  );
  const lat = number(t("Latitude", "خط العرض"), now.lat, -90, 90),
    lon = number(t("Longitude", "خط الطول"), now.lon, -180, 180);
  lat.i.step = lon.i.step = "any";
  const place = cls(el("div", lat.n, lon.n), "grid2");
  const minutes = (value, name) => {
    const i = el("input");
    Object.assign(i, { type: "number", min: 0, max: 120, value, required: true, dir: "ltr" });
    i.setAttribute("aria-label", name);
    return i;
  };
  const rows = PRAYERS.map((p, i) => ({
    before: minutes(now.before[i], t(`${p[0]}: minutes before`, `${p[1]}: الدقائق قبلها`)),
    after: minutes(now.after[i], t(`${p[0]}: minutes after`, `${p[1]}: الدقائق بعدها`)),
    time: el("td"),
    quiet: el("td"),
  }));
  const table = cls(
    el(
      "div",
      cls(
        el(
          "table",
          el("thead", el("tr", ...[t("Prayer", "الصلاة"), t("Today", "اليوم"), t("Minutes before", "دقائق قبلها"), t("Minutes after", "دقائق بعدها"), t("Quiet", "الهدوء")].map((h) => el("th", h)))),
          el("tbody", ...rows.map((r, i) => el("tr", el("th", t(...PRAYERS[i])), r.time, el("td", r.before), el("td", r.after), r.quiet))),
        ),
        "table prayer-table",
      ),
    ),
    "scroll",
  );
  const value = () => ({
    on: on.i.checked,
    city: city.value,
    lat: city.value === "custom" ? +lat.value : 0,
    lon: city.value === "custom" ? +lon.value : 0,
    method: method.value,
    hanafi: asr.value === "true",
    before: rows.map((r) => +r.before.value),
    after: rows.map((r) => +r.after.value),
  });
  const inputs = () => [...(city.value === "custom" ? [lat.i, lon.i] : []), ...rows.flatMap((r) => [r.before, r.after])];
  const body = el(
    "div",
    cls(el("div", city.n, method.n, asr.n), "grid2"),
    place,
    table,
    help(
      t(
        "Worked out on this PC, in its own clock time. Your mosque's timetable may differ by a few minutes. Umm al-Qura uses 120 minutes between Maghrib and Isha in Ramadan and 90 otherwise.",
        "تُحسب على هذا الجهاز وبتوقيته. قد يختلف جدول مسجدك بضع دقائق. طريقة أم القرى تجعل بين المغرب والعشاء 120 دقيقة في رمضان و90 في غيره.",
      ),
    ),
  );
  body.className = "prayer-body";
  const paint = (today) =>
    rows.forEach((r, i) => {
      const w = today?.[i];
      r.time.replaceChildren(w ? cls(text(w[1], true), "num") : "—");
      r.quiet.replaceChildren(w ? cls(text(`${w[0]}–${w[2]}`, true), "num") : "—");
    });
  let turn = 0;
  const refresh = async () => {
    body.hidden = !on.i.checked;
    place.hidden = city.value !== "custom";
    if (inputs().some((i) => !i.checkValidity())) return paint(null);
    const mine = ++turn;
    const next = await rpc("prayer", JSON.stringify(value())).catch(() => null);
    if (mine === turn) paint(next?.today);
  };
  city.i.addEventListener("change", () => {
    const suggested = cities.find((c) => c[0] === city.value)?.[3];
    if (suggested) method.i.value = suggested;
  });
  for (const i of [on.i, city.i, method.i, asr.i, lat.i, lon.i, ...rows.flatMap((r) => [r.before, r.after])]) i.addEventListener("change", refresh);
  await refresh();
  return { nodes: [on.n, body], value, inputs: () => (on.i.checked ? inputs() : []) };
}
const CALENDAR_PROBLEM = {
  missing: ["Kinlink can't open this file. It may have been moved.", "يتعذّر على Kinlink فتح هذا الملف، فربما نُقل."],
  size: ["This file is larger than 4 MB, so it isn't used.", "حجم الملف أكبر من 4 ميغابايت، لذا لا يُستخدم."],
  format: ["Kinlink can't read this calendar safely, so it isn't used. Export it again, or choose another file.", "يتعذّر على Kinlink قراءة هذا التقويم بأمان، لذا لا يُستخدم. صدّره مجددًا أو اختر ملفًا آخر."],
  location: ["Choose an .ics file stored on this PC.", "اختر ملف .ics محفوظًا على هذا الجهاز."],
};
function calendarFields(path, state) {
  let chosen = path || "",
    onchange = () => {};
  const line = cls(el("div"), "stack");
  const draw = () => {
    const problem = chosen === path && CALENDAR_PROBLEM[state?.problem];
    line.replaceChildren(
      ...[
        chosen ? code(chosen) : hint(t("No calendar chosen", "لم يُختر تقويم"), "muted"),
        problem ? hint(t(...problem), "warn-line") : null,
        chosen !== (path || "") ? hint(t("Save settings to apply this.", "احفظ الإعدادات لتطبيق ذلك."), "muted") : null,
        actions(
          button(t("Choose a calendar file", "اختر ملف تقويم"), async () => {
            const p = await rpc("calendar", "pick");
            if (p) {
              chosen = p;
              onchange();
            }
            draw();
          }),
          chosen
            ? button(t("Stop using it", "إيقاف استخدامه"), () => {
                chosen = "";
                onchange();
                draw();
              }, "quiet")
            : null,
        ),
      ].filter(Boolean),
    );
  };
  draw();
  return { n: line, value: () => chosen, onchange: (f) => (onchange = f) };
}

async function settings(out) {
  const data = await rpc("settings"),
    v = data.prefs,
    phone = await rpc("telegram", "status");
  const grid = (...fields) =>
    cls(
      el(
        "div",
        fields.map((f) => f.n),
      ),
      "grid2",
    );
  const number = (name, value, min, max) => {
    const f = field(name, { type: "number", dir: "ltr" });
    Object.assign(f.i, { min, max, value });
    return f;
  };
  const time = (name, value) => {
    const f = field(name, {
      dir: "ltr",
      pattern: "(?:[01][0-9]|2[0-3]):[0-5][0-9]",
      placeholder: "HH:MM",
    });
    f.i.required = false;
    f.i.value = value;
    return f;
  };
  const status = select(
    t("My status", "حالتي"),
    [
      ["available", "Available", "متاح"],
      ["busy", "Busy", "مشغول"],
      ["away", "Away", "غائب"],
      ["other", "Other", "أخرى"],
    ],
    v.status_label ? "other" : v.status,
  );
  const customStatus = field(t("Custom status", "حالة مخصصة"), {
    help: t("Only you see this label. Friends see Busy and requests wait for you.", "هذا الوصف خاص بك. يرى الأصدقاء أنك مشغول وتنتظر الطلبات عودتك."),
  });
  customStatus.i.maxLength = 48;
  customStatus.i.value = v.status_label || "";
  const back = time(t("Back at (optional)", "وقت العودة (اختياري)"), v.back);
  const sync = () => {
    customStatus.n.hidden = status.value !== "other";
    back.i.disabled = status.value === "available";
    if (back.i.disabled) back.i.value = "";
  };
  status.i.onchange = sync;
  sync();
  const lang = select(
    t("Language", "اللغة"),
    [
      ["ar", "العربية", "العربية"],
      ["en", "English", "English"],
    ],
    ar ? "ar" : "en",
  );
  const appearance = select(
    t("Theme", "المظهر"),
    [
      ["system", "Match Windows", "مطابقة Windows"],
      ["light", "Light", "فاتح"],
      ["dark", "Dark", "داكن"],
    ],
    theme,
  );
  appearance.i.id = "settings-theme";
  appearance.n.querySelector("label").htmlFor = appearance.i.id;
  const notify = toggle(
      t("Telegram notifications", "إشعارات تيليجرام"),
      v.notify,
      t("Pings, approvals and messages reach your phone.", "تصل التنبيهات والموافقات والرسائل إلى جوالك."),
    ),
    digest = toggle(t("Hourly digest", "ملخص كل ساعة"), v.digest, t("One summary an hour instead of single alerts.", "ملخص واحد كل ساعة بدل التنبيهات المتفرقة."));
  const rate = number(
    t("Alerts per friend per minute", "التنبيهات لكل صديق في الدقيقة"),
    v.rate,
    1,
    60,
  );
  const start = time(t("Quiet hours from", "بداية وقت الهدوء"), v.quiet_start),
    end = time(t("Until", "نهايته"), v.quiet_end);
  const cap = number(
      t("Daily phone approvals", "الموافقات اليومية من الجوال"),
      v.cap,
      0,
      100,
    ),
    routineDays = number(
      t("Keep routine traffic for (days)", "مدة حفظ الحركة الاعتيادية بالأيام"),
      v.routine_days,
      1,
      3650,
    ),
    days = number(
      t("Keep history for (days)", "مدة حفظ السجل بالأيام"),
      data.days,
      1,
      3650,
    );
  const tray = toggle(t("Tray icon", "أيقونة شريط المهام"), v.tray, t("Shows by the clock, and turns green when something waits for you.", "تظهر بجانب الساعة، وتصبح خضراء حين ينتظرك شيء.")),
    hide = toggle(t("Close to tray", "إخفاء النافذة عند الإغلاق"), v.hide, t("Closing the window keeps Kinlink connected, using very little memory. Quit from the tray icon.", "إغلاق النافذة يبقي Kinlink متصلًا بذاكرة قليلة جدًا. للخروج استخدم أيقونة الشريط.")),
    autostart = toggle(t("Start with Windows", "التشغيل مع ويندوز"), v.autostart, t("Adds one startup entry for your Windows account. Turning it off removes it.", "يضيف عنصر تشغيل واحدًا لحسابك في ويندوز، وإيقافه يزيله."));
  const sound = v.social || {};
  const friday = toggle(t("Friday digest on Telegram","ملخص الجمعة على تيليجرام"),!!sound.friday, t("Your week in numbers, plus a warning if your workspace needs a look.", "أسبوعك بالأرقام، مع تحذير إن احتاجت مساحة عملك إلى مراجعة.")),
    pingSound = toggle(t("Ping received","وصول تنبيه"),!!sound.ping),
    approvalSound = toggle(t("Approval needed","طلب موافقة"),!!sound.approval),
    majlisSound = toggle(t("Majlis started","بدء المجلس"),!!sound.majlis),
    volume = number(t("Volume (%)","مستوى الصوت (%)"),sound.volume ?? 35,0,100);
  const elauncher = toggle(t("Show Kinlink in Elauncher", "إظهار Kinlink في Elauncher"), !!v.elauncher,
    t("Any program on your Windows account can then read your friends' names, who is online and how many projects you have. Messages, goals and IDs are never included. While this is off, programs can read only your status and a count.", "يمكن عندها لأي برنامج في حسابك على ويندوز قراءة أسماء أصدقائك ومن المتصل منهم وعدد مشاريعك. لا تُشارك الرسائل أو الأهداف أو المعرّفات أبدًا. وعند إيقافه لا تقرأ البرامج سوى حالتك وعدد الطلبات."));
  // Without the city list the rest of the page still works, and saving keeps what was there.
  const prayer = await prayerFields(v.prayer, number).catch(() => null);
  const calendar = calendarFields(v.calendar, data.calendar);
  const save = async () => {
    for (const i of prayer?.inputs() || []) if (!i.reportValidity()) return;
    if (status.value === "other") {
      const problem = textProblem(customStatus.value, 48);
      if (problem) return say(problem, true);
    }
    for (const f of [back, rate, start, end, cap, days, routineDays, volume])
      if (!f.i.reportValidity()) return;
    if (
      (start.value || end.value) &&
      (!start.value || !end.value || start.value === end.value)
    )
      return say(
        t(
          "Enter two different times or clear both.",
          "أدخل وقتين مختلفين أو امسح كليهما.",
        ),
        true,
      );
    const yes = (f) => f.i.checked;
    await rpc(
      "settings",
      JSON.stringify({
        status: status.value === "other" ? "busy" : status.value,
        status_label: status.value === "other" ? cleanText(customStatus.value) : "",
        back: back.value,
        social: {friday:yes(friday),arabic:lang.value==="ar",ping:yes(pingSound),approval:yes(approvalSound),majlis:yes(majlisSound),volume:+volume.value},
        notify: yes(notify),
        digest: yes(digest),
        routine_days: +routineDays.value,
        rate: +rate.value,
        quiet_start: start.value,
        quiet_end: end.value,
        cap: +cap.value,
        tray: yes(tray),
        hide: yes(hide),
        autostart: yes(autostart),
        feedback_to: v.feedback_to || "",
        elauncher: yes(elauncher),
        prayer: prayer ? prayer.value() : { ...PRAYER_DEFAULT, ...v.prayer },
        calendar: calendar.value(),
      }),
      days.value,
    );
    localStorage.lang = lang.value;
    ar = lang.value === "ar";
    localStorage.theme = theme = appearance.value;
    await show(6);
    say(t("Settings saved", "حُفظت الإعدادات"));
  };
  const saveButton = primary(t("Save settings", "حفظ الإعدادات"), save, [
    "Check the values and try again.",
    "تحقّق من القيم وحاول مجددًا.",
  ]);
  const group = (title, ...children) =>
    cls(el("section", el("h3", title), ...children), "pref-group");
  // Volume matters only when some sound is on.
  const sounds = [pingSound, approvalSound, majlisSound];
  const drawVolume = () => (volume.n.hidden = !sounds.some((x) => x.i.checked));
  for (const x of sounds) x.i.addEventListener("change", drawVolume);
  drawVolume();
  const section = (id, title, opts, ...body) => {
    const n = card(title, opts, ...body);
    n.id = "set-" + id;
    n.dataset.jump = opts.jump || title;
    return n;
  };
  const bar = cls(
    el(
      "div",
      cls(el("span", t("You have unsaved changes.", "لديك تغييرات لم تُحفظ.")), "save-note"),
      button(t("Undo", "تراجع عنها"), () => show(6), "quiet"),
      saveButton,
    ),
    "save-bar",
  );
  const form = cls(
    el(
      "div",
      section(
        "you",
        t("Availability", "التفرّغ"),
        { tag: pill(v.status_label || label(STATUSES, v.status), v.status === "available" ? "good" : "warn") },
        data.now && data.now.status !== v.status
          ? hint(
              t(
                ["Right now friends see you as ", label(STATUSES, data.now.status), data.now.back ? [", back at ", ltr(data.now.back)] : "", "."],
                ["يراك أصدقاؤك الآن: ", label(STATUSES, data.now.status), data.now.back ? ["، تعود ", ltr(data.now.back)] : "", "."],
              ),
              "warn-line",
            )
          : null,
        grid(status, back),
        customStatus.n,
        help(
          t(
            "Requests wait for you while you're busy or away. Times use this PC's clock, for example 21:30.",
            "تنتظرك الطلبات أثناء انشغالك أو غيابك. الأوقات بتوقيت هذا الجهاز، مثل 21:30.",
          ),
        ),
        prayer ? group(t("Prayer times", "أوقات الصلاة"), ...prayer.nodes) : null,
        group(
          t("Calendar", "التقويم"),
          hint(
            t(
              "Show friends you're Busy during your own events. Kinlink reads only busy and free times from one calendar file (.ics) on this PC, never titles, places or guests.",
              "أظهر لأصدقائك أنك مشغول أثناء مواعيدك. يقرأ Kinlink أوقات الانشغال والفراغ فقط من ملف تقويم واحد (.ics) على هذا الجهاز، ولا يقرأ العناوين أو الأماكن أو المدعوين.",
            ),
            "muted",
          ),
          calendar.n,
        ),
      ),
      section(
        "alerts",
        t("Notifications", "الإشعارات"),
        {},
        cls(el("div", notify.n, digest.n, friday.n), "toggles"),
        grid(start, end, rate),
        help(
          t(
            "Between those two times nothing rings; reminders wait. Leave both empty for alerts all day.",
            "بين هذين الوقتين لا يرن شيء وتنتظر التذكيرات. اتركهما فارغين لتلقي التنبيهات طوال اليوم.",
          ),
        ),
        group(
          t("Sounds on this PC", "الأصوات على هذا الجهاز"),
          cls(el("div", ...sounds.map((x) => x.n)), "toggles"),
          cls(volume.n, "field short"),
          help(t("Silent while you're busy, away or in quiet hours.", "تصمت أثناء انشغالك أو غيابك أو وقت الهدوء.")),
        ),
      ),
      section(
        "history",
        t("Phone approvals and history", "موافقات الجوال والسجل"),
        { jump: t("Phone and history", "الجوال والسجل") },
        grid(cap, days, routineDays),
        help(
          t(
            "0 approvals means you approve only on this PC. A shorter history deletes older entries as soon as you save.",
            "إدخال 0 يعني أن الموافقة من هذا الجهاز فقط. وتقصير السجل يحذف الأقدم فور الحفظ.",
          ),
        ),
      ),
      section(
        "pc",
        t("Kinlink on this PC", "Kinlink على هذا الجهاز"),
        { jump: t("This PC", "هذا الجهاز") },
        grid(appearance, lang),
        cls(el("div", tray.n, hide.n, autostart.n, elauncher.n), "toggles"),
      ),
      bar,
    ),
    "settings-form",
  );
  const changed = () => bar.classList.add("dirty");
  form.addEventListener("input", changed);
  form.addEventListener("change", changed);
  calendar.onchange(changed);
  out.append(form);
  const mode = select(
    t("How friends reach you", "كيف يصل إليك أصدقاؤك"),
    ["private", "n0", "lan", "disabled"].map((k) => [k, ...REACH[k].name]),
    reachMode(),
  );
  const url = relayUrl();
  const secret = relaySecret(),
    host = (await rpc("host", "state").catch(() => ({}))) || {};
  // An own relay that is not in use right now is remembered too.
  url.i.value = data.relay.match(/^self_hosted\((.*)\)$/)?.[1] || profile.pending || host.url || "";
  // A relay that Kinlink made can be updated and removed. For one made by hand it only holds the secret.
  mkResume(host.made);
  const kept = host.made?.ready
    ? madeRelay(host.made)
    : host.hosting
    ? row(
        pill(t("You host this relay", "أنت تستضيف هذا الخادم"), "good"),
        button(t("Forget the admin secret", "انسَ الرمز السري"), async () => {
          await rpc("host", "forget");
          await show(6);
        }, "quiet"),
      )
    : null;
  const guide = relayGuide();
  const privacy = hint(t(...RELAY_SEES));
  const change = async () => {
    // An own relay chosen before the first pairing is saved and waits for it.
    const wait = mode.value === "private" && !(await rpc("friends")).length;
    if (mode.value === "private" && secret.value) {
      const said = hostSaid(await rpc("host", "save", url.value, secret.value));
      secret.i.value = "";
      if (said !== true) return say(said, true);
    }
    await rpc(
      "relay",
      wait ? "later" : mode.value,
      ...(mode.value === "private"
        ? [url.value]
        : mode.value === "n0"
          ? ["opt-in"]
          : []),
    );
    profile = await rpc("boot");
    await show(6);
    say(
      t(
        wait ? "Saved. You can switch it on after your first pairing." : "Network service restarted. Your choice is saved.",
        wait ? "حُفظ اختيارك، ويمكنك تشغيله بعد أول إقران." : "أُعيد تشغيل خدمة الاتصال وحُفظ اختيارك.",
      ),
    );
  };
  const apply = button(
    t("Apply", "تطبيق"),
    () =>
      mode.value === "n0"
        ? confirmAction(
            t("Use the free public relays?", "استخدام الخوادم العامة المجانية؟"),
            privacy.cloneNode(true),
            t("Use public relays", "استخدام الخوادم العامة"),
            change,
          )
        : change(),
    "primary",
    [
      "Use an HTTPS address without credentials, query or fragment.",
      "استخدم عنوان HTTPS دون بيانات دخول أو استعلام أو جزء رابط.",
    ],
  );
  const means = help("");
  const own = cls(el("details", el("summary", t("I have a relay already", "لدي خادم وسيط")), url.n, secret.n, actions(guide.open), guide.text), "own-relay");
  own.open = !!url.value && !host.made;
  // Nothing to apply until there is an address.
  const ready = () => (apply.hidden = mode.value === "private" && !own.open && !url.value);
  own.ontoggle = ready;
  mode.i.onchange = () => {
    own.hidden = mode.value !== "private";
    if (kept) kept.hidden = mode.value !== "private";
    // Offered to someone who chose an own relay and has none.
    mkOffer = mode.value === "private" && !host.hosting && !host.made && !url.value;
    ready();
    mkDraw();
    privacy.hidden = !["n0", "private"].includes(mode.value);
    means.replaceChildren(t(...REACH[mode.value].about));
  };
  mode.i.onchange();
  const relay = card(
    t("Connection", "الاتصال"),
    {
      sub: t(
        "How friends reach this PC. A relay is a small server that passes encrypted messages between two homes. You and each friend need the same choice.",
        "كيف يصل أصدقاؤك إلى هذا الجهاز. الخادم الوسيط خادم صغير ينقل الرسائل المشفّرة بين منزلين. تحتاج أنت وكل صديق إلى الاختيار نفسه.",
      ),
      tag: pill(reachName(mode.value)),
    },
    mode.n,
    means,
    kept,
    own,
    privacy,
    help(
      t(
        "Changing this reconnects Kinlink, so friends drop off for a moment.",
        "تغيير هذا يعيد اتصال Kinlink، فينقطع أصدقاؤك للحظات.",
      ),
    ),
    actions(apply),
  );
  relay.id = "relay-settings";
  const jump = (n, id, name) => {
    n.id ||= "set-" + id;
    n.dataset.jump = name;
    return n;
  };
  jump(relay, "", t("Connection", "الاتصال"));
  out.append(relay, relayMaker(), jump(majlisSettings(), "majlis", t("Majlis", "المجلس")), jump(await updatesCard(), "updates", t("Updates", "التحديثات")));
  if (!wiz) await loadWizard();
  out.append(
    card(
      t("Get started", "البدء"),
      {
        tag: wzDone() ? pill(t("Setup finished", "اكتمل الإعداد"), "good") : pill(t("Setup not finished", "لم يكتمل الإعداد"), "warn"),
        sub: t(
          "This PC's identity, connection, phone approvals, the first-friend tour and the setup wizard.",
          "هوية هذا الجهاز والاتصال وموافقات الجوال وجولة الصديق الأول ومعالج الإعداد.",
        ),
      },
      actions(
        button(t("Open Get started", "فتح صفحة البدء"), () => show(0), "", E.page, "start"),
        button(t("Run setup again", "أعد الإعداد"), () => wizResume(1), "quiet", E.page),
      ),
    ),
  );
  const reset = (action, title) =>
    button(
      title,
      () =>
        confirmAction(
          title,
          hint(
            t(
              "This disconnects the locked account and invalidates phone buttons.",
              "سيُفصل الحساب المرتبط وستتوقف أزرار الجوال الحالية.",
            ),
          ),
          t("Confirm", "تأكيد"),
          async () => {
            await rpc("telegram", action);
            link = candidate = null;
            existing = action === "relink";
            await show(action === "remove" ? 6 : 0);
          },
        ),
      "danger",
    );
  out.append(
    card(
      t("Telegram", "تيليجرام"),
      {
        tag: pill(
          phone.configured
            ? t("Configured", "تم الإعداد")
            : t("Not set up", "غير مُعدّ"),
        ),
      },
      phone.bot ? code("@" + phone.bot) : null,
      phone.owner
        ? hint([t("Locked to ", "مرتبط بالحساب "), code(phone.owner)])
        : null,
      actions(
        phone.owner
          ? reset("relink", t("Re-link", "إعادة الربط"))
          : button(t("Set up Telegram", "إعداد تيليجرام"), () => show(0)),
        phone.configured
          ? reset("remove", t("Remove token", "حذف الرمز"))
          : null,
      ),
    ),
    card(
      t("Your data", "بياناتك"),
      { sub: t("Everything Kinlink keeps is in this folder on this PC.", "كل ما يحفظه Kinlink موجود في هذا المجلد على جهازك.") },
      code(data.home),
      actions(button(t("Open folder", "فتح المجلد"), () => rpc("folder"))),
    ),
    jump(await aboutCard(), "about", t("About", "حول")),
  );
  const index = cls(
    el(
      "div",
      ...[...out.querySelectorAll("[data-jump]")].map((n) => {
        const b = button(n.dataset.jump, () => n.scrollIntoView({ block: "start", behavior: matchMedia("(prefers-reduced-motion: reduce)").matches ? "auto" : "smooth" }));
        b.className = "jump";
        return b;
      }),
    ),
    "jumps",
  );
  index.setAttribute("role", "navigation");
  index.setAttribute("aria-label", t("On this page", "في هذه الصفحة"));
  out.prepend(index);
}

// Snooze menus close on an outside click or Escape, like any menu.
document.addEventListener("click", (e) => {
  for (const m of document.querySelectorAll(".menu[open]")) if (!m.contains(e.target)) m.open = false;
});
document.addEventListener("keydown", (e) => {
  if (e.key !== "Escape") return;
  for (const m of document.querySelectorAll(".menu[open]")) {
    m.open = false;
    m.querySelector("summary").focus();
  }
});
applyTheme();
chrome();
// Finished setups open on Workspace; anything earlier opens on Get started.
act(async () => {
  profile = await rpc("boot");
  if (!profile.setup) await loadWizard();
  const asked = profile.open;
  await show(profile.id && asked in SCREENS ? SCREENS[asked] : wzDone() ? 7 : 0);
  if (asked === "circle") $("#circle-ask")?.focus();
  await dayOfUse();
});
addEventListener("focus", () => void dayOfUse());
setInterval(async () => {
  if (document.hidden) return;
  try {
    const notices = await rpc("volume-notices");
    if (notices.length) say(notices.join(" "), true);
  } catch {
    // A profile may not exist yet during onboarding.
  }
  // A waiting majlis invitation marks the sidebar item. The majlis only answers while this window is in front.
  if (page !== MAJLIS_PAGE && profile?.id && document.hasFocus())
    try {
      const s = (await rpc("majlis", "view")).session;
      inviteWaiting = !!(s && s.incoming && !s.active);
      markInvite($('[data-k="nav-majlis"]'));
    } catch {}
}, 5000);

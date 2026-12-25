// Setup wizard and Workspace page (v0.5-B). The onboarding engine does the work through rpc("onboard", ...):
// questions, scan, plan, apply, rollback and health. This file owns the screens, the draft and navigation only.
// Nothing reaches the workspace folder before the owner presses Create workspace on the confirm step.
const WZ_STEPS = [
  ["welcome", "Welcome", "الترحيب"],
  ["experience", "Experience", "الخبرة"],
  ["language", "Language", "اللغة"],
  ["ais", "AI tools", "الأدوات الذكية"],
  ["work", "Work", "مجال العمل"],
  ["budget", "Usage", "الاستهلاك"],
  ["privacy", "Privacy", "الخصوصية"],
  ["notify", "Notifications", "التنبيهات"],
  ["workspace", "Workspace", "مساحة العمل"],
  ["scan", "Scan", "الفحص"],
  ["plan", "Plan", "الخطة"],
  ["apply", "Create", "الإنشاء"],
  ["done", "Done", "تم"],
];
const WZ_COUNTED = WZ_STEPS.length - 1;
const wzIndex = (key) => WZ_STEPS.findIndex((s) => s[0] === key);
let wiz = null,
  wizHead = null,
  wizPlan = null,
  wizPlanKey = "",
  wizScan = null,
  wizDetect = null,
  wizOpen = false; // the wizard stays on screen this session, including its Done step

const WZ_ERR = [
  [
    "choose an existing parent directory",
    "The folder above it doesn't exist. Pick a place inside a folder that already exists.",
    "المجلد الأعلى منه غير موجود. اختر مكانًا داخل مجلد موجود.",
  ],
  [
    "choose an absolute local folder",
    "Use a full path that starts with a drive letter, such as C:\\.",
    "اكتب مسارًا كاملًا يبدأ بحرف القرص، مثل C:\\.",
  ],
  [
    "home-wide access refused",
    "Pick a folder inside your user folder, not the user folder itself.",
    "اختر مجلدًا داخل مجلد المستخدم، لا مجلد المستخدم نفسه.",
  ],
  [
    "excluded root",
    "Kinlink doesn't look in private places such as Documents, Downloads, Desktop or cloud folders. Pick a projects folder.",
    "لا يبحث Kinlink في الأماكن الخاصة مثل المستندات والتنزيلات وسطح المكتب ومجلدات السحابة. اختر مجلد مشاريع.",
  ],
  [
    "visible directory required",
    "That folder doesn't exist or is hidden.",
    "هذا المجلد غير موجود أو مخفي.",
  ],
  [
    "local drive required",
    "Use a folder on this PC's own drive, not a network or removable drive.",
    "استخدم مجلدًا على قرص هذا الجهاز، لا قرص شبكة ولا قرصًا خارجيًا.",
  ],
  [
    "ambiguous",
    "That path has parts Kinlink can't trust, such as .., ~ or a trailing dot. Type the plain full path.",
    "في هذا المسار أجزاء لا يثق بها Kinlink، مثل .. أو ~ أو نقطة في آخره. اكتب المسار الكامل بصيغته العادية.",
  ],
  [
    "redirected path refused",
    "That path goes through a shortcut or link. Use the real folder.",
    "يمر هذا المسار عبر اختصار أو رابط، فاستخدم المجلد الحقيقي.",
  ],
  [
    "invalid workspace",
    "That path is a file, not a folder.",
    "هذا المسار ملف وليس مجلدًا.",
  ],
  [
    "folder conflict",
    "A file is in the way where Kinlink needs a folder. Rename it or choose another folder.",
    "يوجد ملف في مكان يحتاج فيه Kinlink إلى مجلد. غيّر اسمه أو اختر مجلدًا آخر.",
  ],
  [
    "dailyLimit",
    "A strict cap needs a daily token limit above 0.",
    "السقف الصارم يتطلب حدًا يوميًا للتوكنات أكبر من صفر.",
  ],
  [
    "stale or modified plan",
    "The folder changed after the plan was made. Review the plan again.",
    "تغيّر المجلد بعد إعداد الخطة، فراجع الخطة مرة أخرى.",
  ],
  [
    "journal mismatch",
    "The folder changed after the plan was made. Review the plan again.",
    "تغيّر المجلد بعد إعداد الخطة، فراجع الخطة مرة أخرى.",
  ],
  [
    "no matching journal",
    "The undo record is missing or was changed, so Kinlink can't roll back safely.",
    "سجل التراجع مفقود أو معدَّل، لذا لا يستطيع Kinlink التراجع بأمان.",
  ],
  [
    "choose an existing workspace",
    "The workspace folder no longer exists.",
    "مجلد مساحة العمل لم يعد موجودًا.",
  ],
];
function engineError(v) {
  const msg = String(v?.error || "");
  const hit = WZ_ERR.find(([k]) => msg.includes(k));
  return hit
    ? t(hit[1], hit[2])
    : t(
        "Kinlink couldn't use that folder. Check the path and try again.",
        "تعذّر على Kinlink استخدام هذا المجلد. تحقق من المسار وحاول مرة أخرى.",
      );
}
// Throws a shown error so act() keeps the inline message instead of a generic toast.
async function engine(...args) {
  const v = await rpc("onboard", ...args);
  if (v && v.error) {
    say(engineError(v), true);
    throw Object.assign(new Error(v.error), { shown: true });
  }
  return v;
}

/* Draft */
function freshWizard() {
  return {
    v: 2,
    status: "active",
    step: 1,
    touched: {},
    answers: {
      experience: "",
      language: ar ? "ar" : "en",
      ais: [],
      subscriptions: [],
      work: [],
      workText: "",
      aiText: "",
      planText: "",
      layout: "projects",
      budget: "balanced",
      dailyLimit: "",
      privacy: "approved",
      notification: "inbox",
      workspace: "create",
      root: "",
      scan: "skip",
    },
    coding: false,
    applied: null,
  };
}
async function loadWizard() {
  const saved = await rpc("wizard", "get");
  // Profiles made before the wizard existed keep their setup: the wizard waits on Get started.
  wiz =
    saved && saved.v === 2 && saved.answers
      ? saved
      : saved && saved.v === 1 && saved.answers
        ? upgradeDraft(saved)
        : Object.assign(freshWizard(), { status: "skipped", fresh: true });
  wiz.step = Math.min(Math.max(0, wiz.step | 0), WZ_STEPS.length - 1);
  return wiz;
}
// Version 1 drafts had one text-less "custom" work choice. It becomes "Something else", and the wizard asks for the words.
function upgradeDraft(old) {
  const draft = Object.assign(freshWizard(), old, { v: 2 });
  draft.answers = Object.assign(freshWizard().answers, old.answers);
  draft.answers.work = [...new Set(draft.answers.work.map((k) => (k === "custom" ? "other" : k)))];
  return draft;
}
const saveWizard = () => rpc("wizard", "save", JSON.stringify(wiz));
const wzDone = () => wiz?.status === "done";
const level = () => wiz?.answers.experience || "some";
// Explanation depth follows the experience answer: newcomers get the why, power users the minimum.
const deep = (forNew, forSome = forNew, forPower = forSome) =>
  ({ new: forNew, some: forSome, power: forPower })[level()];
function engineAnswers() {
  const a = wiz.answers;
  const out = {
    schemaVersion: 2,
    templateVersion: 2,
    root: a.root,
    language: a.language,
    os: "windows",
    experience: a.experience,
    work: a.work,
    ais: a.ais,
    subscriptions: a.subscriptions,
    budget: a.budget,
    privacy: a.privacy,
    notification: a.notification,
    workspace: a.workspace,
    scan: a.scan,
    layout: a.layout,
    connect: "skip",
    review: "preview",
  };
  // Each text belongs to one "other" choice and is only sent while that choice is ticked.
  if (a.work.includes("other")) out.workText = a.workText;
  if (a.ais.includes("mcp")) out.aiText = a.aiText;
  if (a.subscriptions.includes("api")) out.planText = a.planText;
  if (a.budget === "strict") out.dailyLimit = Number(a.dailyLimit);
  return out;
}

/* Text for "Other" choices. Mirrors the engine's rules, which stay the final check. */
const WZ_TEXT_BAD = { test: (v) => /[<>`\[\]{}|\\]/.test(v) || HIDDEN.test(v.replaceAll("\ufe0f", "")) };
const WZ_SECRET =
  /(sk-[a-z0-9_-]{12,}|gh[pousr]_[a-z0-9_]{12,}|github_pat_[a-z0-9_]{12,}|AKIA[A-Z0-9]{16}|(?:token|api[_ -]?key|password|secret)\s*[:=]\s*['"]?[^\s'"]{8,})/i;
const cleanText = (v) => western(v).replace(/\s+/g, " ").trim();
function textProblem(raw, max) {
  const v = cleanText(raw);
  if (!v) return t("Write a few words, or untick this choice.", "اكتب بضع كلمات، أو ألغِ تحديد هذا الخيار.");
  if ([...v].length > max) return t(`Use ${max} characters or fewer.`, `استخدم ${max} حرفًا أو أقل.`);
  if (WZ_TEXT_BAD.test(v))
    return t(
      "Use plain words only: no < > [ ] { } | \\ or backticks.",
      "استخدم كلمات عادية فقط، دون الرموز < > [ ] { } | \\ أو علامة الاقتباس المائلة.",
    );
  if (WZ_SECRET.test(v)) return t("This looks like a key or password. Don't put secrets here.", "يبدو هذا مفتاحًا أو كلمة مرور، فلا تكتب الأسرار هنا.");
  return "";
}
// A text box that shows only while its "other" choice is ticked. The draft keeps the words if the choice is unticked and ticked again.
function otherField(key, shown, name, o) {
  const f = field(name, o);
  f.i.value = wiz.answers[key];
  f.i.maxLength = (o.max || 60) + 20;
  f.i.required = false;
  f.i.oninput = () => (wiz.answers[key] = f.i.value);
  f.n.hidden = !shown;
  f.n.dataset.other = key;
  f.n.classList.add("other-field");
  return f;
}
const WZ_WORK = [
  ["coding", "Coding", "البرمجة", "Apps, scripts and tools", "التطبيقات والسكربتات والأدوات"],
  ["study", "Study", "الدراسة", "Courses, exams and learning", "المقررات والاختبارات والتعلم"],
  ["research", "Research", "البحث", "Reading, notes and summaries", "القراءة والملاحظات والملخصات"],
  ["writing", "Writing", "الكتابة", "Articles, reports and docs", "المقالات والتقارير والمستندات"],
  ["design", "Design", "التصميم", "Interfaces, visuals and reviews", "الواجهات والمرئيات ومراجعتها"],
  ["content", "Content and media", "المحتوى والإعلام", "Posts, video, audio and social media", "المنشورات والفيديو والصوتيات ووسائل التواصل"],
  ["business", "Business and operations", "الأعمال والعمليات", "Plans, meetings and day-to-day running", "الخطط والاجتماعات وسير العمل اليومي"],
  ["data", "Data", "البيانات", "Spreadsheets, analysis and reports", "الجداول والتحليل والتقارير"],
  ["teaching", "Teaching", "التدريس", "Lessons, materials and assessment", "الدروس والمواد والتقويم"],
  ["other", "Something else", "مجال آخر", "Describe it in your own words", "صفه بكلماتك"],
];

/* Small parts */
function pathLine(root) {
  return cls(el("div", icon("folder", 18), code(root)), "path-line");
}
// Plain term and description rows, for explanations that are too long for fact tiles.
function kv(...pairs) {
  return cls(el("dl", ...pairs.map(([k, v]) => el("div", el("dt", k), el("dd", v)))), "kv");
}
function srOnly(node) {
  node.className = (node.className + " sr").trim();
  return node;
}
// Radio or checkbox cards. Values write straight into the draft, so a re-render keeps them.
function options(legend, list, value, opts = {}) {
  const { multiple = false, onChange, grid = false, quiet = false } = opts;
  const name = "o" + ++uid;
  const leg = el("legend", legend);
  if (quiet) srOnly(leg);
  const box = cls(el("div"), grid ? "choice-grid" : "choice-list");
  for (const [key, title, desc, extra, lang] of list) {
    const i = el("input");
    i.type = multiple ? "checkbox" : "radio";
    i.name = name;
    i.value = key;
    i.checked = multiple ? (value || []).includes(key) : value === key;
    const b = el("b", title);
    if (lang) b.lang = lang;
    const showDesc = desc && level() !== "power";
    const lab = cls(
      el("label", i, cls(el("span", b, extra || null), "choice-title"), showDesc ? el("span", desc) : null),
      showDesc ? "choice" : "choice bare",
    );
    box.append(lab);
  }
  const set = cls(el("fieldset", leg, box), "choices");
  const read = () =>
    multiple
      ? [...set.querySelectorAll("input:checked")].map((i) => i.value)
      : set.querySelector("input:checked")?.value;
  set.onchange = () => onChange?.(read());
  return {
    n: set,
    get value() {
      return read();
    },
  };
}
function bind(key, after) {
  return (v) => {
    wiz.answers[key] = v;
    wiz.touched[key] = true;
    after?.(v);
  };
}
function bars(n) {
  const b = cls(el("span", el("i"), el("i"), el("i")), "level-bars l" + n);
  b.setAttribute("aria-hidden", "true");
  return b;
}
function stepBar(index, extra = null) {
  const total = WZ_COUNTED;
  const ol = cls(
    el(
      "ol",
      ...WZ_STEPS.slice(0, total).map((s, i) => {
        const li = el("li", srOnly(el("span", t(s[1], s[2]))));
        if (i < index) li.className = "done";
        if (i === index) li.setAttribute("aria-current", "step");
        return li;
      }),
    ),
    "wiz-bar",
  );
  ol.setAttribute("aria-label", t("Setup progress", "مراحل الإعداد"));
  const count = cls(
    el(
      "span",
      index >= total
        ? t("Setup complete", "اكتمل الإعداد")
        : t(
            `Step ${index + 1} of ${total}`,
            `الخطوة ${index + 1} من ${total}`,
          ),
    ),
    "wiz-count",
  );
  return cls(el("div", ol, count, extra), "wiz-progress");
}
// The header shows the step's question; chrome() reads this.
function wizHeader() {
  const h = wizHead;
  const later =
    h.index > 0 && h.index < WZ_COUNTED
      ? button(t("Set up later", "أكمل لاحقًا"), wizLater, "quiet push")
      : null;
  if (later) later.dataset.k = "wiz-later";
  return [
    cls(
      el("div", stepBar(h.index, later), el("h1", h.title), h.lede ? hint(h.lede, "lede") : null),
      "title wiz-title",
    ),
  ];
}
const wzErr = () => {
  const p = cls(el("p"), "field-error");
  p.setAttribute("role", "alert");
  return p;
};
function wizNav(s) {
  const err = s.err || wzErr();
  const back =
    s.back === false
      ? el("span")
      : button(t("Back", "السابق"), wizBack, "", null);
  if (s.back !== false) back.dataset.k = "wiz-back";
  const next = s.next
    ? button(
        s.nextLabel || t("Continue", "متابعة"),
        async () => {
          err.textContent = "";
          const problem = await s.next();
          if (problem) {
            err.textContent = problem;
            return;
          }
        },
        "primary lg",
      )
    : null;
  if (next) next.dataset.k = "wiz-next";
  // The words on the button say what this choice does.
  s.label?.((words) => next.lastChild.replaceWith(el("span", words)), () => next.click());
  if (next && s.nextDisabled) next.disabled = true;
  return [err, cls(el("div", back, s.extra || null, next), "wiz-nav")];
}
async function wizGo(step) {
  if (WZ_STEPS[wiz.step][0] === "scan" && step !== wiz.step) wizScan = null; // raw scan results never outlive the step
  wiz.step = step;
  wiz.status = WZ_STEPS[step][0] === "done" ? "done" : wiz.status === "done" ? "done" : "active";
  wizOpen = true;
  await saveWizard();
  scrollTo(0, 0);
  await show(0);
}
const wizNext = () => wizGo(wiz.step + 1);
async function wizBack() {
  await wizGo(Math.max(0, wiz.step - 1));
}
async function wizLater() {
  wizScan = null;
  wizOpen = false;
  wiz.status = "skipped";
  await saveWizard();
  await show(0);
  say(
    t(
      "Saved. Continue any time from Get started.",
      "حُفظت إجاباتك. تابع متى شئت من صفحة البدء.",
    ),
  );
}
// The first step with a missing required answer, so a jump ahead never reaches the plan half-filled.
function firstMissing() {
  const a = wiz.answers;
  const gaps = [
    ["experience", !a.experience],
    [
      "ais",
      !a.ais.length ||
        !a.subscriptions.length ||
        (a.ais.includes("mcp") && textProblem(a.aiText, 60)) ||
        (a.subscriptions.includes("api") && textProblem(a.planText, 60)),
    ],
    ["work", !a.work.length || (a.work.includes("other") && textProblem(a.workText, 120))],
  ].find(([, missing]) => missing);
  return gaps ? wzIndex(gaps[0]) : WZ_STEPS.length;
}
async function wizResume(step) {
  if (!wiz) await loadWizard();
  if (step != null) wiz.step = Math.min(step, firstMissing());
  if (wzDone() && step == null) wiz.step = 1;
  delete wiz.fresh;
  wiz.status = "active";
  wizOpen = true;
  await saveWizard();
  await show(0);
}

/* Steps. Each returns { title, lede, body: [nodes], next, back, nextLabel }. */
const WZ = {};
WZ.welcome = async () => {
  if (!profile?.setup)
    return {
      title: t("This PC is ready", "هذا الجهاز جاهز"),
      lede: t(
        "Kinlink created this PC's identity. Friends recognise it by this ID.",
        "أنشأ Kinlink هوية هذا الجهاز، ويتعرّف عليه أصدقاؤك من خلال هذا المعرّف.",
      ),
      body: [card(null, {}, idBlock(profile.id))],
      back: false,
      next: wizNext,
    };
  const reach = reachChoice(profile.defaultRelay);
  return {
    title: t("Welcome to Kinlink", "أهلًا بك في Kinlink"),
    lede: t(
      "Kinlink links your AI team with the people you trust. Your keys stay on this PC, and nothing is shared until you choose to share it.",
      "يربط Kinlink فريقك الذكي بمن تثق بهم. تبقى مفاتيحك على هذا الجهاز، ولا يُشارَك شيء حتى تقرر مشاركته.",
    ),
    body: [
      reach.n,
      help(
        t(
          "After this, Kinlink can look at your AI tools and plan a workspace with you. You can stop at any step and go on later.",
          "بعد هذا يستطيع Kinlink التعرف على أدواتك الذكية وتخطيط مساحة عمل معك. يمكنك التوقف عند أي خطوة والمتابعة لاحقًا.",
        ),
      ),
    ],
    back: false,
    next: async () => {
      if (reach.problem()) return reach.problem();
      await rpc("create", ...reach.create()).catch(() => {
        say(t(...E.create), true);
        throw Object.assign(new Error("create"), { shown: true });
      });
      wiz = freshWizard();
      profile = await rpc("boot");
      const relay = await reach.finish().catch(() => t(...HOST_WHY.silent));
      // Hosting and joining go straight on to the friend. The rest of setup waits on Get started.
      const next = reach.next();
      if (next) {
        wiz.status = "skipped";
        await saveWizard();
        if (next === "make") mk.phase = "offer";
        scrollTo(0, 0);
        const failed = (e, err) => {
          fail(err, e);
          throw Object.assign(new Error("next"), { shown: true });
        };
        if (next === "join") {
          joining = true;
          return redeemCode(reach.invite()).catch(async (e) => (await show(1), failed(e, E.redeem)));
        }
        if (relay) say(relay, true);
        return next === "invite" ? createInvite(false).catch(async (e) => (await show(1), failed(e, E.invite))) : show(1);
      }
      await saveWizard();
      scrollTo(0, 0);
      await show(0);
      if (relay) say(t([relay, " Your relay isn't ready yet: try again in Settings, Connection."], [relay, " خادمك غير جاهز بعد، فحاول مجددًا من الإعدادات، الاتصال."]), true);
    },
    nextLabel: reach.label(),
    label: reach.watch,
  };
};
WZ.experience = async () => {
  const a = wiz.answers;
  const pick = options(
    t("How familiar are you with AI tools?", "ما مدى خبرتك بأدوات الذكاء الاصطناعي؟"),
    [
      [
        "new",
        t("New to AI", "جديد على الذكاء الاصطناعي"),
        t("I'm just getting started. Explain things as we go.", "بدأت للتو، واشرح لي كل خطوة."),
        bars(1),
      ],
      [
        "some",
        t("Some experience", "لدي بعض الخبرة"),
        t("I use an AI assistant regularly.", "أستخدم مساعدًا ذكيًا بانتظام."),
        bars(2),
      ],
      [
        "power",
        t("Power user", "مستخدم متقدم"),
        t(
          "I run agents, MCP servers or several AIs. Keep it brief.",
          "أشغّل وكلاء أو خوادم MCP أو أكثر من أداة ذكية. اختصر لي.",
        ),
        bars(3),
      ],
    ],
    a.experience,
    {
      quiet: true,
      onChange: bind("experience", (v) => {
        if (!wiz.touched.budgetPicked) a.budget = v === "power" ? "unlimited" : "balanced";
      }),
    },
  );
  return {
    title: t("How familiar are you with AI tools?", "ما مدى خبرتك بأدوات الذكاء الاصطناعي؟"),
    lede: t(
      "Kinlink adjusts how much it explains and suggests sensible defaults for you.",
      "يضبط Kinlink مقدار الشرح ويقترح عليك إعدادات مناسبة.",
    ),
    body: [pick.n],
    next: () =>
      a.experience
        ? wizNext()
        : t("Choose one to continue.", "اختر واحدًا للمتابعة."),
  };
};
WZ.language = async () => {
  const pick = options(
    t("Which language do you prefer?", "ما اللغة التي تفضّلها؟"),
    [
      ["ar", "العربية", t("Arabic interface and workspace files", "الواجهة وملفات مساحة العمل بالعربية"), null, "ar"],
      ["en", "English", t("English interface and workspace files", "الواجهة وملفات مساحة العمل بالإنجليزية"), null, "en"],
    ],
    wiz.answers.language,
    {
      quiet: true,
      onChange: bind("language", async (v) => {
        ar = v === "ar";
        localStorage.lang = v;
        await act(() => show(0));
      }),
    },
  );
  return {
    title: t("Which language do you prefer?", "ما اللغة التي تفضّلها؟"),
    lede: t(
      "Kinlink and your workspace files will use it. You can switch the app's language any time.",
      "ستستخدمها واجهة Kinlink وملفات مساحة عملك، ويمكنك تغيير لغة الواجهة متى شئت.",
    ),
    body: [pick.n],
    next: wizNext,
  };
};
const WZ_AIS = [
  ["claude", "Claude", "Claude Code or the Claude app", "Claude Code أو تطبيق Claude"],
  ["codex", "Codex", "OpenAI's coding agent", "وكيل البرمجة من OpenAI"],
  ["orca", "Orca", "Runs several agents side by side", "يشغّل عدة وكلاء جنبًا إلى جنب"],
  ["gemini", "Gemini", "Google's assistant or CLI", "مساعد Google أو أداة سطر الأوامر"],
  ["copilot", "GitHub Copilot", "In your editor or terminal", "في محرر الأكواد أو الطرفية"],
  ["local", ["Local models", "نماذج محلية"], "Ollama, LM Studio or similar", "Ollama أو LM Studio أو ما يشبههما"],
  ["mcp", ["Another MCP client", "عميل MCP آخر"], "Any app that speaks MCP", "أي تطبيق يدعم MCP"],
  ["help", ["I'm not sure yet", "لست متأكدًا بعد"], "Kinlink will keep things simple", "سيبقي Kinlink الأمور بسيطة"],
];
const WZ_SUBS = [
  ["claude", "Claude Pro or Max", "Claude Pro أو Max"],
  ["codex", "ChatGPT plan with Codex", "اشتراك ChatGPT مع Codex"],
  ["openai", "OpenAI API credits", "رصيد OpenAI API"],
  ["google", "Google AI plan", "اشتراك Google AI"],
  ["github", "GitHub Copilot plan", "اشتراك GitHub Copilot"],
  ["orca", "Orca", "Orca"],
  ["api", "Other API keys", "مفاتيح API أخرى"],
  ["local", "Local only, no plan", "محلي فقط، بلا اشتراك"],
  ["none", "No paid plan", "لا أدفع لأي اشتراك"],
  ["unknown", "Not sure", "لست متأكدًا"],
];
let wizOrca = "";
WZ.ais = async () => {
  const a = wiz.answers;
  await orcaLoad();
  const found = new Set((wizDetect?.findings || []).map((f) => f.tool));
  const badge = () => pill(t("Found on this PC", "موجود في هذا الجهاز"), "good");
  const mcpText = otherField("aiText", a.ais.includes("mcp"), t("Which MCP client?", "أي عميل MCP؟"), {
    max: 60,
    placeholder: t("For example: my editor's MCP extension", "مثلًا: إضافة MCP في محررنا"),
    help: t("Its name only. It goes into your instruction files.", "اسمه فقط، ويُكتب في ملفات التعليمات."),
  });
  // Found on this PC: the answer is filled in, and counts once the owner goes on.
  const orca = ORCA.loaded ? options(
    t("Do you work with Orca?", "هل تعمل مع Orca؟"),
    [["yes", t("Yes", "نعم"), null, ORCA.found ? badge() : null], ["later", t("Not yet, what is it?", "ليس بعد، ما هو؟")], ["no", t("No", "لا")]],
    wizOrca || ORCA.works || (ORCA.found ? "yes" : ""),
    { onChange: (v) => { wizOrca = v; orcaMore.hidden = v !== "later"; } },
  ) : null;
  const orcaMore = orcaExplain();
  orcaMore.hidden = !orca || orca.value !== "later";
  const tools = options(
    t("Which AI tools do you use?", "ما أدوات الذكاء الاصطناعي التي تستخدمها؟"),
    WZ_AIS.filter(([k]) => k !== "orca" || ORCA.works !== "no").map(([key, name, en, arabic]) => [
      key,
      Array.isArray(name) ? t(...name) : name,
      t(en, arabic),
      found.has(key) ? badge() : null,
    ]),
    a.ais,
    {
      multiple: true,
      grid: true,
      quiet: true,
      onChange: bind("ais", (v) => (mcpText.n.hidden = !v.includes("mcp"))),
    },
  );
  const result = cls(el("p"), "test-status");
  result.setAttribute("aria-live", "polite");
  if (wizDetect) {
    const names = WZ_AIS.filter(([k]) => found.has(k)).map(([, n]) => (Array.isArray(n) ? t(...n) : n));
    result.className = names.length ? "test-status ok" : "test-status";
    result.append(
      names.length ? icon("check", 18) : null,
      el(
        "span",
        names.length
          ? t(`Found ${names.join(", ")}. Tick the ones you use.`, `وُجد: ${names.join("، ")}. حدّد ما تستخدمه منها.`)
          : t(
              "Nothing found in PATH. That's fine: tick what you use.",
              "لم يُعثر على شيء في PATH، ولا بأس، حدّد ما تستخدمه.",
            ),
        wizDetect.more?.length ? [" ", t([" Also here: ", ltr(wizDetect.more.join(", ")), ". You find them under My AIs."], [" ويوجد أيضًا: ", ltr(wizDetect.more.join(", ")), ". تجدها في صفحة أدواتي الذكية."])] : "",
      ),
    );
  }
  const detect = card(
    t("Look for AI tools on this PC", "ابحث عن الأدوات الذكية في هذا الجهاز"),
    {
      tag: pill(t("Optional", "اختياري"), "plain"),
      sub: t(
        "Kinlink checks the folders where programs are installed for names such as claude.exe or codex.cmd. It doesn't run them or open them. It asks Ollama and LM Studio on this PC which models they have.",
        "يبحث Kinlink في مجلدات البرامج عن أسماء ملفات مثل claude.exe أو codex.cmd دون تشغيلها أو فتحها، ويسأل Ollama وLM Studio على هذا الجهاز عن النماذج المتوفرة.",
      ),
    },
    row(
      button(
        wizDetect ? t("Look again", "ابحث مجددًا") : t("Look for AI tools", "ابحث الآن"),
        async () => {
          const [seen, all] = await Promise.all([engine("detect"), aisFound()]);
          // The same list as the page My AIs, in the words of this question.
          const known = { claude: "claude", "claude-app": "claude", codex: "codex", gemini: "gemini", copilot: "copilot", ollama: "local", lmstudio: "local" };
          wizDetect = { ...seen, findings: [...(seen?.findings || []), ...all.filter((f) => known[f.id]).map((f) => ({ tool: known[f.id] }))], more: all.filter((f) => !known[f.id]).map((f) => f.name) };
          await show(0);
        },
        "",
        null,
        "refresh",
      ),
      result,
    ),
  );
  const planText = otherField("planText", a.subscriptions.includes("api"), t("Which other API keys or plans?", "أي مفاتيح API أو اشتراكات أخرى؟"), {
    max: 60,
    placeholder: t("For example: a proxy with its own limit", "مثلًا: وسيط له حد استخدام خاص"),
    help: t("The name only, never the key itself.", "الاسم فقط، وليس المفتاح نفسه."),
  });
  const subs = options(
    t("Which plans do you pay for?", "ما الاشتراكات التي تدفع مقابلها؟"),
    WZ_SUBS.filter(([k]) => k !== "orca" || ORCA.works !== "no").map(([key, en, arabic]) => [key, t(en, arabic)]),
    a.subscriptions,
    {
      multiple: true,
      grid: true,
      onChange: bind("subscriptions", (v) => (planText.n.hidden = !v.includes("api"))),
    },
  );
  const helpNew = a.ais.includes("help")
    ? card(
        t("Starting without an AI tool", "البدء دون أداة ذكية"),
        { tone: "wait" },
        hint(
          t(
            "Kinlink works best with an AI that can use files on your PC, such as Claude Code or Codex. You can finish setup now and connect one later; the workspace is ready when you are.",
            "يعمل Kinlink بأفضل صورة مع أداة ذكية تستطيع العمل على ملفات جهازك، مثل Claude Code أو Codex. يمكنك إكمال الإعداد الآن وربط أداة لاحقًا، وستكون مساحة العمل جاهزة متى أردت.",
          ),
        ),
      )
    : null;
  return {
    title: t("Which AI tools do you use?", "ما أدوات الذكاء الاصطناعي التي تستخدمها؟"),
    lede: deep(
      t(
        "An AI tool here means an assistant that can work on your files, such as Claude Code or Codex. Pick all that apply. No tool yet? Choose “I'm not sure yet”.",
        "نقصد بالأداة الذكية مساعدًا يستطيع العمل على ملفاتك، مثل Claude Code أو Codex. اختر كل ما ينطبق، وإن لم تكن لديك أداة بعد فاختر «لست متأكدًا بعد».",
      ),
      t(
        "Pick all that apply. Kinlink can look for them on this PC first.",
        "اختر كل ما ينطبق، ويمكن لـ Kinlink البحث عنها في هذا الجهاز أولًا.",
      ),
      t("Pick all that apply.", "اختر كل ما ينطبق."),
    ),
    body: [
      detect,
      tools.n,
      mcpText.n,
      orca ? card(null, {}, orca.n, orcaMore) : null,
      helpNew,
      card(
        null,
        {},
        subs.n,
        planText.n,
        help(
          t(
            "A tool on your PC doesn't prove a plan, so confirm it here. Kinlink uses this only for usage advice.",
            "وجود الأداة لا يعني وجود اشتراك، لذا أكّده هنا. يستخدم Kinlink هذه المعلومة لنصائح الاستهلاك فقط.",
          ),
        ),
      ),
    ],
    next: () =>
      !a.ais.length
        ? t("Choose at least one AI tool, or “I'm not sure yet”.", "اختر أداة واحدة على الأقل، أو «لست متأكدًا بعد».")
        : !a.subscriptions.length
          ? t("Choose at least one plan, or “Not sure”.", "اختر اشتراكًا واحدًا على الأقل، أو «لست متأكدًا».")
          : (a.ais.includes("mcp") && textProblem(a.aiText, 60)) || (a.subscriptions.includes("api") && textProblem(a.planText, 60)) || (async () => {
              if (orca?.value) await orcaAnswer(orca.value);
              return wizNext();
            })(),
  };
};
WZ.work = async () => {
  const a = wiz.answers;
  const other = otherField("workText", a.work.includes("other"), t("Describe your other work", "صف عملك الآخر"), {
    max: 120,
    placeholder: t("For example: Quran memorization circles", "مثلًا: حلقات تحفيظ القرآن"),
    help: t(
      "A few plain words. Kinlink uses them to name a stage and a folder, and writes them into your instruction files.",
      "بضع كلمات عادية. يستخدمها Kinlink في تسمية مرحلة ومجلد، ويكتبها في ملفات التعليمات.",
    ),
  });
  const pick = options(
    t("What kinds of work do you do?", "ما أنواع العمل التي تقوم بها؟"),
    WZ_WORK.map(([key, en, arabic, descEn, descAr]) => [key, t(en, arabic), t(descEn, descAr)]),
    a.work,
    { multiple: true, grid: true, quiet: true, onChange: bind("work", (v) => (other.n.hidden = !v.includes("other"))) },
  );
  return {
    title: t("What kinds of work do you do?", "ما أنواع العمل التي تقوم بها؟"),
    lede: deep(
      t(
        "Pick every kind that applies. Your workspace gets starter skills, folders and instructions for each one.",
        "اختر كل نوع ينطبق عليك. ستحصل مساحة عملك على مهارات ومجلدات وتعليمات تناسب كل نوع.",
      ),
      t("Pick every kind that applies.", "اختر كل نوع ينطبق عليك."),
    ),
    body: [pick.n, other.n],
    next: () => (a.work.length ? (a.work.includes("other") && textProblem(a.workText, 120)) || wizNext() : t("Choose at least one.", "اختر مجالًا واحدًا على الأقل.")),
  };
};
WZ.budget = async () => {
  const a = wiz.answers;
  const limit = field(t("Daily token limit", "الحد اليومي من التوكنات"), {
    type: "number",
    dir: "ltr",
    placeholder: "50000",
    help: t("For example 50000. A strict cap needs one.", "مثلًا 50000، وهو مطلوب للسقف الصارم."),
  });
  limit.i.min = 1;
  limit.i.step = 1;
  limit.i.value = a.dailyLimit;
  limit.i.oninput = () => (a.dailyLimit = limit.value);
  limit.n.hidden = a.budget !== "strict";
  const pick = options(
    t("How should Kinlink manage usage?", "كيف تريد أن يدير Kinlink استهلاكك؟"),
    [
      [
        "strict",
        t("Strict cap", "سقف صارم"),
        t(
          "The cheapest suitable model at low effort, within a daily token limit you set.",
          "أرخص نموذج مناسب بجهد منخفض، ضمن حد يومي من التوكنات تحدده أنت.",
        ),
      ],
      [
        "balanced",
        t("Balanced", "متوازن"),
        t(
          "Matches the model to the task, medium effort by default, and warns at 70%.",
          "يختار النموذج حسب المهمة بجهد متوسط افتراضيًا، وينبّهك عند 70%.",
        ),
      ],
      [
        "unlimited",
        t("Best quality", "أفضل جودة"),
        t("Prefers stronger models. Your plan's own limits still apply.", "يفضّل النماذج الأقوى، وتبقى حدود اشتراكك سارية."),
      ],
    ],
    a.budget,
    {
      quiet: true,
      onChange: bind("budget", (v) => {
        wiz.touched.budgetPicked = true;
        limit.n.hidden = v !== "strict";
      }),
    },
  );
  return {
    title: t("How should Kinlink manage usage?", "كيف تريد أن يدير Kinlink استهلاكك؟"),
    lede: deep(
      t(
        "AI plans have limits that reset every few hours or every week. Kinlink suggests a model and effort for each task so you don't run out. It only advises: it never starts or stops your AI.",
        "للاشتراكات الذكية حدود تتجدد كل بضع ساعات أو كل أسبوع. يقترح Kinlink النموذج ومستوى الجهد لكل مهمة حتى لا تنفد حصتك، وهو ينصح فقط ولا يشغّل أداتك أو يوقفها.",
      ),
      t(
        "Kinlink suggests a model and effort for each task. It only advises.",
        "يقترح Kinlink نموذجًا ومستوى جهد لكل مهمة، وينصح فقط.",
      ),
      t("Advice only. Routes stay editable.", "نصائح فقط، والمسارات قابلة للتعديل."),
    ),
    body: [pick.n, limit.n],
    next: () => {
      if (a.budget !== "strict") {
        a.dailyLimit = "";
        return wizNext();
      }
      const n = Number(limit.value);
      return Number.isInteger(n) && n > 0
        ? ((a.dailyLimit = String(n)), wizNext())
        : t("Enter a whole number above 0 for the daily limit.", "أدخل عددًا صحيحًا أكبر من صفر للحد اليومي.");
    },
  };
};
WZ.privacy = async () => {
  const a = wiz.answers;
  const cloud = a.ais.some((k) => ["claude", "codex", "gemini", "copilot"].includes(k));
  const warn = cls(
    el(
      "div",
      icon("alert", 20),
      hint(
        t(
          "Claude, Codex, Gemini and Copilot process your work on their providers' servers. Keep “On this PC only” only if you'll use local models.",
          "تعالج Claude وCodex وGemini وCopilot عملك على خوادم مزوّديها، فاختر «على هذا الجهاز فقط» إن كنت ستستخدم نماذج محلية فقط.",
        ),
      ),
    ),
    "warn-box",
  );
  const sync = () => (warn.hidden = !(cloud && a.privacy === "local"));
  const pick = options(
    t("Where may your work be processed?", "أين يُسمح بمعالجة عملك؟"),
    [
      [
        "approved",
        t("On this PC and with the AI providers I chose", "على هذا الجهاز ولدى مزوّدي الذكاء الاصطناعي الذين اخترتهم"),
        t(
          "Your AI tools may send work to their providers, such as Anthropic or OpenAI.",
          "قد ترسل أدواتك العمل إلى مزوّديها، مثل Anthropic أو OpenAI.",
        ),
      ],
      [
        "local",
        t("On this PC only", "على هذا الجهاز فقط"),
        t(
          "For local models. Cloud tools such as Claude or Codex don't fit this rule.",
          "مناسب للنماذج المحلية، ولا يتوافق مع الأدوات السحابية مثل Claude أو Codex.",
        ),
      ],
    ],
    a.privacy,
    { quiet: true, onChange: bind("privacy", sync) },
  );
  sync();
  return {
    title: t("Where may your work be processed?", "أين يُسمح بمعالجة عملك؟"),
    lede: deep(
      t(
        "This shapes the rules in your workspace. Kinlink itself never sends your files anywhere.",
        "يحدد هذا القواعد في مساحة عملك، أما Kinlink نفسه فلا يرسل ملفاتك إلى أي مكان.",
      ),
      t("This sets the processing rule in your workspace.", "يحدد هذا قاعدة المعالجة في مساحة عملك."),
    ),
    body: [
      pick.n,
      warn,
      card(
        t("Who can see what", "من يرى ماذا"),
        {},
        kv(
          [t("Friends", "الأصدقاء"), t("Only shelf items you publish, by their trust level", "ما تنشره في رفّك فقط، بحسب مستوى ثقتهم")],
          [t("AI providers", "مزوّدو الذكاء الاصطناعي"), t("What your own AI tools send them. Kinlink sends nothing", "ما ترسله أدواتك إليهم، ولا يرسل Kinlink شيئًا")],
          [t("Telegram", "تيليجرام"), t("A friend's name and the kind of request, never the content", "اسم صديقك ونوع الطلب فقط، دون المحتوى")],
          [t("Relay operator", "مشغّل الخادم الوسيط"), t("Device IDs and connection times", "معرّفات الأجهزة وأوقات الاتصال")],
        ),
        help(
          t(
            "Your history is encrypted on this PC and kept for 90 days by default. Change it in Settings.",
            "يُحفظ سجلك مشفّرًا على هذا الجهاز لمدة 90 يومًا افتراضيًا، ويمكنك تغييرها من الإعدادات.",
          ),
        ),
      ),
    ],
    next: wizNext,
  };
};
WZ.notify = async (r) => {
  const a = wiz.answers;
  const pick = options(
    t("Where should Kinlink reach you?", "أين يصلك Kinlink؟"),
    [
      ["inbox", t("In Kinlink only", "داخل Kinlink فقط"), t("Requests wait on the Decisions page.", "تنتظرك الطلبات في صفحة الطلبات.")],
      [
        "desktop",
        t("Tray icon alert", "تنبيه في شريط المهام"),
        t("The Kinlink tray icon changes when something needs you.", "تتغير أيقونة Kinlink في شريط المهام عندما يحتاجك أمر ما."),
      ],
      [
        "telegram",
        t("My phone, through Telegram", "جوالي عبر تيليجرام"),
        t("Approve or deny from your phone with your own bot.", "وافق أو ارفض من جوالك عبر بوت خاص بك."),
      ],
    ],
    a.notification,
    { quiet: true, onChange: bind("notification", () => act(() => show(0))) },
  );
  const phone = a.notification === "telegram" ? telegramCard(await rpc("telegram", "status"), r) : null;
  return {
    title: t("Where should Kinlink reach you?", "أين يصلك Kinlink؟"),
    lede: deep(
      t(
        "When a friend asks for something, Kinlink lets you know. Nothing is approved without you.",
        "عندما يطلب صديق شيئًا ينبّهك Kinlink، ولا يُوافَق على شيء دونك.",
      ),
      t("Nothing is approved without you.", "لا يُوافَق على شيء دونك."),
    ),
    body: [
      pick.n,
      phone,
      help(t("Some decisions, such as pairing, always need this PC.", "بعض القرارات، كالإقران، تتطلب هذا الجهاز دائمًا.")),
    ],
    next: wizNext,
  };
};
// What the stage names come from, so the owner knows why a pipeline looks the way it does.
const layoutHelp = () =>
  t(
    "Stage names come from the kinds of work you picked, and from your own words if you chose Something else. You'll see them before anything is created.",
    "تُشتق أسماء المراحل من أنواع العمل التي اخترتها، ومن كلماتك إن اخترت مجالًا آخر. سترى الأسماء قبل إنشاء أي شيء.",
  );
WZ.workspace = async () => {
  const a = wiz.answers;
  if (!a.root && a.workspace === "create") a.root = (await rpc("onboard", "suggest").catch(() => ({}))).root || "";
  const folder = field(
    a.workspace === "create" ? t("New workspace folder", "مجلد مساحة العمل الجديدة") : t("Your workspace folder", "مجلد مساحة عملك"),
    {
      dir: "ltr",
      placeholder: "C:\\Users\\…\\AI Workspace",
      help: t(
        "The full path. Its parent folder must already exist.",
        "المسار الكامل، ويجب أن يكون المجلد الذي يحتويه موجودًا.",
      ),
    },
  );
  folder.i.value = a.root;
  folder.i.oninput = () => (a.root = folder.value);
  const pick = options(
    t("Do you have a workspace for your AI?", "هل لديك مساحة عمل لأدواتك الذكية؟"),
    [
      [
        "create",
        t("Create a new workspace", "أنشئ مساحة عمل جديدة"),
        t(
          "Kinlink shows you every file first, then creates only what's missing.",
          "يعرض عليك Kinlink كل ملف أولًا، ثم ينشئ الناقص فقط.",
        ),
      ],
      ["preview", t("Preview changes to my folder", "عاين التغييرات على مجلدي"), t("See what Kinlink would add. Nothing is written.", "اطّلع على ما سيضيفه Kinlink دون كتابة أي شيء.")],
      [
        "keep",
        t("Keep my setup as it is", "أبقِ إعدادي كما هو"),
        t("No files. Kinlink can still check its health later.", "دون أي ملفات، ويمكن لـ Kinlink فحص سلامته لاحقًا."),
      ],
    ],
    a.workspace,
    { quiet: true, onChange: bind("workspace", () => act(() => show(0))) },
  );
  const layout = options(
    t("How should the workspace be laid out?", "كيف تريد تخطيط مساحة العمل؟"),
    [
      ["projects", t("Projects", "مشاريع"), t("A folder for each project, with notes and skills beside them.", "مجلد لكل مشروع، وبجانبه الملاحظات والمهارات.")],
      [
        "pipeline",
        t("Repeatable pipeline", "خط عمل متكرر"),
        t(
          "Numbered stages that hand work forward, for work you do the same way again and again.",
          "مراحل مرقّمة تسلّم العمل واحدة للتالية، للعمل الذي تكرره بالطريقة نفسها.",
        ),
      ],
      ["both", t("Both", "الاثنان معًا"), t("Projects and a pipeline side by side.", "المشاريع وخط العمل جنبًا إلى جنب.")],
    ],
    a.layout,
    { grid: true, onChange: bind("layout") },
  );
  return {
    title: t("Do you have a workspace for your AI?", "هل لديك مساحة عمل لأدواتك الذكية؟"),
    lede: deep(
      t(
        "A workspace is a folder of short instructions, skills and notes your AI reads, so it works the way you like. Kinlink can create one for you.",
        "مساحة العمل مجلد يضم تعليمات مختصرة ومهارات وملاحظات تقرؤها أداتك الذكية لتعمل بالطريقة التي تفضّلها، ويستطيع Kinlink إنشاءها لك.",
      ),
      t("Create one, preview changes to yours, or keep it as it is.", "أنشئ واحدة، أو عاين التغييرات على مساحتك، أو أبقها كما هي."),
    ),
    body: [pick.n, a.workspace === "keep" ? null : card(null, {}, layout.n, help(layoutHelp())), card(null, {}, folder.n)],
    next: () =>
      /^[a-z]:\\/i.test(folder.value)
        ? ((a.root = folder.value), wizNext())
        : t(
            "Enter a full folder path that starts with a drive letter, such as C:\\.",
            "اكتب المسار الكامل للمجلد بدءًا بحرف القرص، مثل C:\\.",
          ),
  };
};
const WZ_REASON = {
  "project candidate": ["Project folder", "مجلد مشروع"],
  "project marker": ["Marker file", "ملف مؤشر"],
};
WZ.scan = async () => {
  const a = wiz.answers;
  const where = field(t("Folder to look in", "المجلد المراد فحصه"), {
    dir: "ltr",
    placeholder: "C:\\Projects",
  });
  where.i.value = wizScan?.root || "";
  const findings = wizScan?.findings || [];
  const effect = cls(el("p"), "help");
  effect.setAttribute("aria-live", "polite");
  const list = findings.length
    ? cls(
        el(
          "ul",
          ...findings.map((f, i) => {
            const box = el("input");
            box.type = "checkbox";
            box.checked = !!f.selected;
            box.onchange = () => {
              f.selected = box.checked;
              update();
            };
            const [en, arabic] = WZ_REASON[f.reason] || [f.reason, f.reason];
            return el(
              "li",
              cls(el("label", box, code(f.path), pill(t(en, arabic), "plain")), "finding"),
            );
          }),
        ),
        "findings",
      )
    : null;
  const codeMarkers = () =>
    findings.filter((f) => f.selected && /(Cargo\.toml|package\.json|pyproject\.toml)$/i.test(f.path)).length;
  function update() {
    const n = codeMarkers();
    effect.textContent =
      n && !a.work.includes("coding")
        ? t("Coding will be added to your work because you ticked code markers.", "سيُضاف مجال البرمجة إلى عملك لأنك حدّدت مؤشرات برمجية.")
        : t("Ticked items only adjust your answers. Nothing else is kept.", "العناصر المحددة تعدّل إجاباتك فقط، ولا يُحفظ أي شيء آخر.");
  }
  update();
  const rules = card(
    t("What Kinlink looks at", "ما يطّلع عليه Kinlink"),
    {},
    cls(el(
      "div",
      cls(el("div",
        el("h3", t("Reads", "يقرأ")),
        cls(el("ul",
          el("li", t("Folder names, two levels deep, up to 500 entries", "أسماء المجلدات حتى مستويين، وبحد أقصى 500 عنصر")),
          el("li", t("Whether these files exist: ", "وجود هذه الملفات فقط: "), ltr("Cargo.toml, package.json, pyproject.toml, AGENTS.md, CLAUDE.md")),
        ), "plain-list"),
      ), "rule-col"),
      cls(el("div",
        el("h3", t("Skips", "يتجاوز")),
        cls(el("ul",
          el("li", t("Hidden folders, Documents, Downloads, Desktop, Pictures, cloud sync, browser and mail folders", "المجلدات المخفية والمستندات والتنزيلات وسطح المكتب والصور ومجلدات السحابة والمتصفح والبريد")),
          el("li", t(
            ["Credentials, keys, ", ltr(".env"), " files, notes, dependencies such as ", ltr("node_modules"), ", and links to other places"],
            ["بيانات الدخول والمفاتيح وملفات ", ltr(".env"), " والملاحظات والاعتماديات مثل ", ltr("node_modules"), " والروابط إلى أماكن أخرى"],
          )),
        ), "plain-list"),
      ), "rule-col"),
    ), "rules"),
    help(
      t(
        "It never opens a file, runs anything or sends results anywhere. Results are forgotten when you leave this step.",
        "لا يفتح أي ملف ولا يشغّل شيئًا ولا يرسل النتائج لأي جهة، وتُنسى النتائج عند مغادرة هذه الخطوة.",
      ),
    ),
  );
  const look = card(
    null,
    {},
    cls(
      el(
        "div",
        where.n,
        button(
          t("Look in this folder", "افحص هذا المجلد"),
          async () => {
            const root = where.value;
            const v = await engine("scan", root);
            wizScan = { root, findings: v.findings.map((f) => ({ ...f, selected: false })), limit: v.limitReached };
            await show(0);
          },
          "",
        ),
      ),
      "row end",
    ),
    wizScan
      ? findings.length
        ? cls(
            el(
              "div",
              el("h3", t("Tick what you want Kinlink to use", "حدّد ما تريد أن يستخدمه Kinlink")),
              list,
              effect,
              wizScan.limit ? help(t("Kinlink stopped at 500 entries.", "توقف Kinlink عند 500 عنصر.")) : null,
            ),
            "scan-results",
          )
        : hint(t("Nothing to show in that folder.", "لا يوجد ما يُعرض في هذا المجلد."), "muted")
      : null,
  );
  return {
    title: t("Look at your projects first?", "هل نلقي نظرة على مشاريعك أولًا؟"),
    lede: t(
      "Optional. Kinlink can list your project folders so your answers fit your work. You see everything it finds before anything is used.",
      "خطوة اختيارية. يستطيع Kinlink سرد مجلدات مشاريعك لتناسب إجاباتك عملك، وترى كل ما يجده قبل استخدام أي شيء.",
    ),
    body: [rules, look],
    nextLabel: wizScan ? t("Continue", "متابعة") : t("Skip this step", "تخطَّ هذه الخطوة"),
    next: async () => {
      a.scan = wizScan ? "opt-in" : "skip";
      if (codeMarkers() && !a.work.includes("coding")) {
        a.work = [...a.work, "coding"];
        wiz.coding = true;
      }
      wizScan = null;
      return wizNext();
    },
  };
};
async function planFor() {
  const answers = engineAnswers();
  const key = JSON.stringify(answers);
  if (wizPlan && wizPlanKey === key) return wizPlan;
  const v = await rpc("onboard", "plan", key);
  wizPlan = v;
  wizPlanKey = key;
  return v;
}
const WZ_TASKS = {
  trivial: ["Small tasks", "المهام الصغيرة"],
  everyday: ["Everyday work", "الأعمال اليومية"],
  architecture: ["Architecture", "التصميم المعماري"],
  security: ["Security", "الأمان"],
  ui: ["UI work", "الواجهات"],
  review: ["Reviews", "المراجعات"],
  review_alt: ["Second reviewer", "مراجع ثانٍ"],
};
const WZ_EFFORT = { low: ["Low", "منخفض"], medium: ["Medium", "متوسط"], high: ["High", "مرتفع"] };
function routesOf(plan) {
  try {
    const r = JSON.parse(plan.files[".kinlink/routing.json"].content);
    const ok = ["trivial", "everyday", "architecture", "security", "ui", "review"].every(
      (k) => Array.isArray(r[k]) && ["codex", "claude", "manual"].includes(r[k][0]),
    );
    return { routes: r, ok };
  } catch {
    return { routes: {}, ok: false };
  }
}
function counts(plan) {
  const files = Object.values(plan.files || {});
  return {
    dirs: (plan.directories || []).length,
    create: files.filter((f) => f.action === "create").length,
    same: files.filter((f) => f.action === "unchanged").length,
    skip: (plan.conflicts || []).length,
  };
}
function planTree(plan) {
  const nodes = new Map();
  const add = (path, kind, status) => {
    const parts = path.split("/").filter(Boolean);
    let cur = "";
    parts.forEach((part, i) => {
      cur = cur ? cur + "/" + part : part;
      const last = i === parts.length - 1;
      if (!nodes.has(cur))
        nodes.set(cur, { name: part, depth: i, kind: last ? kind : "dir", status: last ? status : "" });
      else if (last) Object.assign(nodes.get(cur), { kind, status });
    });
  };
  for (const d of plan.directories || []) if (d) add(d, "dir", "create");
  for (const [name, f] of Object.entries(plan.files || {})) add(name, "file", f.action);
  const sorted = [...nodes.entries()].sort(([a], [b]) => a.localeCompare(b));
  const tag = {
    create: [t("New", "جديد"), "good"],
    unchanged: [t("Already there", "موجود مسبقًا"), "plain"],
    skip: [t("Kept as is", "يبقى كما هو"), "warn"],
  };
  const ul = cls(
    el(
      "ul",
      ...sorted.map(([, n]) => {
        const li = cls(
          el(
            "li",
            icon(n.kind === "dir" ? "folder" : "file", 16),
            text(n.name + (n.kind === "dir" ? "/" : ""), true),
            n.status && n.status !== "create" && tag[n.status] ? pill(...tag[n.status]) : null,
          ),
          "d" + Math.min(n.depth, 4) + (n.kind === "dir" ? " dir" : ""),
        );
        return li;
      }),
    ),
    "tree",
  );
  ul.dir = "ltr";
  return ul;
}
function docPreview(plan, lang) {
  const names = ["AGENTS.md", "RULES.md", "README.md", "CONTEXT.md", "skills/example/SKILL.md", "projects/sample/README.md"].filter(
    (n) => plan.files?.[n],
  );
  if (!names.length) return null;
  const body = el("pre");
  body.dir = lang === "ar" ? "rtl" : "ltr";
  body.lang = lang;
  body.className = "doc";
  const tabs = cls(el("div"), "file-tabs");
  tabs.setAttribute("role", "group");
  tabs.setAttribute("aria-label", t("Files to preview", "الملفات المعروضة"));
  const pickFile = (name) => {
    body.replaceChildren(western(plan.files[name].content));
    for (const b of tabs.children) b.setAttribute("aria-pressed", String(b.dataset.file === name));
  };
  for (const name of names) {
    const b = el("button", ltr(name));
    b.type = "button";
    b.dataset.file = name;
    b.onclick = () => pickFile(name);
    tabs.append(b);
  }
  pickFile(names[0]);
  return card(
    t("Instruction files", "ملفات التعليمات"),
    {
      sub: t(
        ["Your AI reads these first. They're in the language you chose. ", ltr("CLAUDE.md"), " matches ", ltr("AGENTS.md"), "."],
        ["تقرؤها أداتك الذكية أولًا، وهي باللغة التي اخترتها. ومحتوى ", ltr("CLAUDE.md"), " مطابق لـ ", ltr("AGENTS.md"), "."],
      ),
    },
    tabs,
    body,
  );
}
// The answers behind the plan, in the owner's own words, plus the stages a pipeline will have.
function answerSummary(plan) {
  const a = plan.answers;
  const names = WZ_WORK.filter(([k]) => a.work.includes(k) && k !== "other").map(([, en, arabic]) => t(en, arabic));
  const stagesOf = Object.entries(plan.files || {})
    .filter(([k]) => /^stages\/\d\d-[^/]+\/CONTEXT\.md$/.test(k))
    .map(([, f]) => f.content.split("\n")[0].replace(/^#\s*/, ""));
  const layout = { projects: ["Projects", "مشاريع"], pipeline: ["Repeatable pipeline", "خط عمل متكرر"], both: ["Projects and a pipeline", "مشاريع وخط عمل"] }[a.layout] || ["Projects", "مشاريع"];
  return card(
    t("Your answers", "إجاباتك"),
    {},
    facts(
      ...[
        [t("Kinds of work", "أنواع العمل"), cls(el("span", ...names.map((n) => pill(n, "plain")), a.workText ? pill(text(a.workText), "plain") : null), "pills")],
        [t("Layout", "التخطيط"), text(t(...layout))],
        a.aiText ? [t("MCP client", "عميل MCP"), text(a.aiText)] : null,
        a.planText ? [t("Other plans or keys", "اشتراكات أو مفاتيح أخرى"), text(a.planText)] : null,
      ].filter(Boolean),
    ),
    stagesOf.length
      ? el("div", cls(el("h3", t("Pipeline stages", "مراحل خط العمل")), "mini"), cls(el("ol", ...stagesOf.map((s) => Object.assign(el("li", text(s)), { dir: "auto" }))), "stage-list"))
      : null,
  );
}
function routeTable(routes) {
  const rows = Object.keys(WZ_TASKS).filter((k) => routes[k]).map((k) => [k, routes[k]]);
  if (!rows.length) return null;
  return cls(
    el(
      "table",
      el(
        "thead",
        el("tr", ...[t("Task", "المهمة"), t("AI", "الأداة"), t("Model", "النموذج"), t("Effort", "الجهد")].map((h) => el("th", h))),
      ),
      el(
        "tbody",
        ...rows.map(([k, r]) =>
          el(
            "tr",
            el("th", t(...WZ_TASKS[k])),
            el("td", label(POOLS, r[0])),
            el("td", code(r[1])),
            el("td", t(...(WZ_EFFORT[r[2]] || [r[2], r[2]]))),
          ),
        ),
      ),
    ),
    "table",
  );
}
WZ.plan = async () => {
  const a = wiz.answers;
  const plan = await planFor();
  if (plan.error)
    return {
      title: t("Review your workspace plan", "راجع خطة مساحة العمل"),
      lede: t("Nothing has been written.", "لم يُكتب أي شيء."),
      body: [
        card(
          t("This folder can't be used", "لا يمكن استخدام هذا المجلد"),
          { tone: "alert" },
          hint(engineError(plan)),
          pathLine(a.root),
          actions(
            button(t("Change the folder", "غيّر المجلد"), () => wizGo(wzIndex("workspace")), "primary"),
          ),
        ),
      ],
    };
  const c = counts(plan);
  const { routes } = routesOf(plan);
  const keep = a.workspace === "keep";
  return {
    title: t("Review your workspace plan", "راجع خطة مساحة العمل"),
    lede: t("Nothing has been written yet. Check the folders and files below.", "لم يُكتب أي شيء بعد. راجع المجلدات والملفات أدناه."),
    body: keep
      ? [
          card(
            t("Nothing to change", "لا تغييرات"),
            { tone: "ok" },
            hint(
              t(
                "You chose to keep your setup, so Kinlink won't create or change any file. It will remember this folder for health checks.",
                "اخترت إبقاء إعدادك، لذا لن ينشئ Kinlink أي ملف ولن يغيّر شيئًا، وسيتذكر هذا المجلد لفحص سلامته.",
              ),
            ),
            pathLine(a.root),
          ),
        ]
      : [
          a.workspace === "preview"
            ? card(null, { tone: "wait" }, hint(t("Preview only. Kinlink won't write any of this.", "معاينة فقط، ولن يكتب Kinlink أيًّا من ذلك.")))
            : null,
          card(
            null,
            {},
            pathLine(a.root),
            facts(
              [t("New folders", "مجلدات جديدة"), cls(text(c.dirs), "num")],
              [t("New files", "ملفات جديدة"), cls(text(c.create), "num")],
              [t("Left as they are", "تبقى كما هي"), cls(text(c.skip + c.same), "num")],
            ),
            c.skip
              ? hint(
                  t(
                    "Some files already exist with your own content. Kinlink leaves them alone and marks them “Kept as is”.",
                    "بعض الملفات موجودة بمحتواك الخاص، فيتركها Kinlink كما هي ويعلّمها بعبارة «يبقى كما هو».",
                  ),
                  "warn-line",
                )
              : null,
          ),
          answerSummary(plan),
          card(t("Folders and files", "المجلدات والملفات"), {}, planTree(plan)),
          docPreview(plan, a.language),
          Object.keys(routes).length
            ? card(
                t("Suggested model routes", "مسارات النماذج المقترحة"),
                {
                  sub: t(
                    "Advice for Kinlink's quota guard. You'll choose whether to use them on the next step.",
                    "اقتراحات لحارس الاستهلاك في Kinlink، وتقرر في الخطوة التالية هل تستخدمها.",
                  ),
                },
                cls(el("div", routeTable(routes)), "scroll"),
              )
            : null,
        ],
    next: wizNext,
  };
};
WZ.apply = async () => {
  const a = wiz.answers;
  if (wiz.applied && wiz.appliedKey === JSON.stringify(engineAnswers()))
    return {
      title: t("Workspace created", "أُنشئت مساحة العمل"),
      lede: t(
        "This setup has already been applied. To undo it, use Roll back on the Workspace page.",
        "طُبّق هذا الإعداد من قبل، وللتراجع عنه استخدم زر التراجع في صفحة مساحة العمل.",
      ),
      body: [appliedFacts()],
      next: wizNext,
    };
  const plan = await planFor();
  if (plan.error) return WZ.plan();
  const c = counts(plan);
  const { routes, ok } = routesOf(plan);
  const create = a.workspace === "create";
  const adopt = el("input");
  adopt.type = "checkbox";
  adopt.id = "adopt-routes";
  adopt.disabled = !ok;
  const adoptLabel = el("label", t("Use the suggested model routes in Kinlink's quota guard", "استخدم مسارات النماذج المقترحة في حارس الاستهلاك"));
  adoptLabel.htmlFor = adopt.id;
  const consent = create
    ? card(
        null,
        {},
        pathLine(a.root),
        facts(
          [t("New folders", "مجلدات جديدة"), cls(text(c.dirs), "num")],
          [t("New files", "ملفات جديدة"), cls(text(c.create), "num")],
          [t("Left as they are", "تبقى كما هي"), cls(text(c.skip + c.same), "num")],
        ),
        cls(
          el(
            "ul",
            el("li", icon("check", 18), t("Creates only missing folders and files. Existing files stay untouched.", "ينشئ المجلدات والملفات الناقصة فقط، ولا يمس الملفات الموجودة.")),
            el("li", icon("check", 18), t("Saves an undo record in .kinlink so you can roll back from the Workspace page.", "يحفظ سجل تراجع في .kinlink لتتمكن من التراجع من صفحة مساحة العمل.")),
            el("li", icon("check", 18), t("Doesn't install anything, connect accounts or publish files.", "لا يثبّت أي برنامج ولا يربط حسابات ولا ينشر ملفات.")),
          ),
          "consent",
        ),
      )
    : card(
        null,
        { tone: "ok" },
        hint(
          a.workspace === "preview"
            ? t("Nothing will be written. Kinlink remembers the folder so it can check its health.", "لن يُكتب أي شيء، وسيتذكر Kinlink المجلد لفحص سلامته.")
            : t("No files will change. Kinlink remembers the folder so it can check its health.", "لن يتغير أي ملف، وسيتذكر Kinlink المجلد لفحص سلامته."),
        ),
        pathLine(a.root),
      );
  const quota =
    create && Object.keys(routes).length
      ? card(
          t("Quota guard", "حارس الاستهلاك"),
          {},
          cls(el("div", adopt, adoptLabel), "check-row"),
          help(
            ok
              ? t(
                  "Off unless you tick it. Replaces the routes behind the advice on Doctor & quota. Rolling back restores the old ones.",
                  "لا يُفعَّل إلا إذا حددته. يستبدل المسارات التي تعتمد عليها نصائح صفحة الفحص والاستهلاك، والتراجع يعيد المسارات السابقة.",
                )
              : t(
                  "Not available: your choices don't include Claude or Codex, so the routes aren't complete.",
                  "غير متاح: لا تشمل اختياراتك Claude أو Codex، فالمسارات غير مكتملة.",
                ),
          ),
          el("details", el("summary", t("Show the routes", "عرض المسارات")), cls(el("div", routeTable(routes)), "scroll")),
        )
      : null;
  const progressLine = cls(el("div"), "apply-progress");
  progressLine.setAttribute("aria-live", "polite");
  return {
    title: create ? t("Create your workspace", "أنشئ مساحة عملك") : t("Finish setup", "أنهِ الإعداد"),
    lede: create
      ? t(
          "This is the only step that writes to your PC. Kinlink checks the plan again right before writing.",
          "هذه الخطوة الوحيدة التي تكتب على جهازك، ويعيد Kinlink التحقق من الخطة قبل الكتابة مباشرة.",
        )
      : t("Kinlink won't write any files.", "لن يكتب Kinlink أي ملفات."),
    body: [consent, quota, progressLine],
    nextLabel: create ? t("Create workspace", "أنشئ مساحة العمل") : t("Finish setup", "أنهِ الإعداد"),
    next: async () => {
      if (!create) {
        const ok = await rpc("workspace", "use", a.root, a.workspace).catch(() => false);
        if (!ok)
          return t(
            "That folder doesn't exist. Go back and choose the folder you use now.",
            "هذا المجلد غير موجود. ارجع واختر المجلد الذي تستخدمه حاليًا.",
          );
        wiz.applied = { mode: a.workspace, created: 0, skipped: [], adopted: false };
        wiz.appliedKey = JSON.stringify(engineAnswers());
        return wizGo(wzIndex("done"));
      }
      progressLine.replaceChildren(spinner(t("Creating your workspace…", "جارٍ إنشاء مساحة العمل…")));
      let v;
      try {
        v = await rpc("onboard", "apply", JSON.stringify(plan), adopt.checked ? "adopt" : "keep");
      } catch {
        progressLine.replaceChildren();
        return t("Couldn't create the workspace. Nothing was changed.", "تعذّر إنشاء مساحة العمل، ولم يتغير شيء.");
      }
      if (v.error) {
        progressLine.replaceChildren();
        wizPlan = null;
        return engineError(v);
      }
      wiz.applied = {
        mode: "create",
        created: v.result.created.length,
        skipped: v.result.skipped || [],
        adopted: v.adopted,
      };
      wiz.appliedKey = JSON.stringify(engineAnswers());
      wizPlan = null;
      return wizGo(wzIndex("done"));
    },
  };
};
function appliedFacts() {
  const x = wiz.applied || {};
  return card(
    null,
    { tone: "ok" },
    pathLine(wiz.answers.root),
    facts(
      ...(x.mode === "create"
        ? [
            [t("Files created", "الملفات المنشأة"), cls(text(x.created), "num")],
            [t("Left as they are", "تبقى كما هي"), cls(text(x.skipped.length), "num")],
            [t("Quota guard", "حارس الاستهلاك"), x.adopted ? t("Uses the suggested routes", "يستخدم المسارات المقترحة") : t("Unchanged", "دون تغيير")],
          ]
        : [[t("Files", "الملفات"), t("None written", "لم يُكتب شيء")]]),
    ),
    actions(
      button(t("Open folder", "فتح المجلد"), () => rpc("workspace", "open"), "", ["Couldn't open the folder.", "تعذّر فتح المجلد."], "folder"),
    ),
  );
}
WZ.done = async () => {
  const created = wiz.applied?.mode === "create";
  const first =
    level() === "new" && created
      ? card(
          t("Your first task", "مهمتك الأولى"),
          { sub: t("A short exercise to see the workspace in action.", "تمرين قصير لترى مساحة العمل وهي تعمل.") },
          steps(
            [t("Open the workspace folder in your AI tool, for example Claude Code.", "افتح مجلد مساحة العمل في أداتك الذكية، مثل Claude Code.")],
            [
              el(
                "span",
                t(
                  ["Ask it: “Read ", ltr("projects/sample/README.md"), " and help me fill in the brief.”"],
                  ["اطلب منها: «اقرأ ", ltr("projects/sample/README.md"), " وساعدني في تعبئة الملخص.»"],
                ),
              ),
            ],
            [t("Check its answer against the acceptance section in the same file.", "راجع إجابتها مقابل قسم القبول في الملف نفسه.")],
          ),
        )
      : null;
  return {
    title: created ? t("Your workspace is ready", "مساحة عملك جاهزة") : t("Setup is finished", "اكتمل الإعداد"),
    lede: created
      ? t("Check its health or undo it any time from the Workspace page.", "افحص سلامتها أو تراجع عنها متى شئت من صفحة مساحة العمل.")
      : t("Kinlink will check your folder's health from the Workspace page.", "سيفحص Kinlink سلامة مجلدك من صفحة مساحة العمل."),
    body: [
      appliedFacts(),
      first,
      card(
        t("Next: pair with a friend", "التالي: اقترن بصديق"),
        {},
        hint(
          t(
            "Send your invite in a private chat, not a group, then compare the 10 digits by voice.",
            "أرسل دعوتك في محادثة خاصة لا في مجموعة، ثم طابقا الأرقام العشرة بالصوت.",
          ),
        ),
        actions(button(t("Pair with a friend", "اقترن بصديق"), () => show(1), "", E.page, "pairing")),
      ),
      bringCard(),
    ],
    nextLabel: t("Go to Home", "انتقل إلى الرئيسية"),
    next: () => show(HOME_PAGE),
  };
};

/* Wizard frame, called by setup() on the Get started page. */
async function wizard(out, r) {
  const key = profile?.setup ? "welcome" : WZ_STEPS[wiz.step][0];
  const index = profile?.setup ? 0 : wiz.step;
  const s = await WZ[key](r);
  if (r !== revision) return;
  wizHead = { index, title: s.title, lede: s.lede };
  const box = cls(el("div", ...s.body.filter(Boolean)), "wiz-body");
  box.dataset.step = key;
  out.append(box, ...wizNav(s));
}
function resumeCard() {
  if (wzDone())
    return card(
      t("Setup", "الإعداد"),
      {
        tag: pill(t("Finished", "مكتمل"), "good"),
        sub: t(
          "Run it again to create another workspace or change your answers.",
          "أعد تشغيله لإنشاء مساحة عمل أخرى أو تغيير إجاباتك.",
        ),
      },
      actions(button(t("Run setup again", "أعد الإعداد"), () => wizResume(1), "", E.page)),
    );
  if (wiz.fresh)
    return card(
      t("Set up your AI workspace", "جهّز مساحة عملك الذكية"),
      {
        tone: "hero",
        sub: t(
          "Kinlink can now build a workspace for your AI tools and check its health. Nothing is written until you confirm.",
          "يستطيع Kinlink الآن إنشاء مساحة عمل لأدواتك الذكية وفحص سلامتها، ولا يُكتب شيء حتى تؤكد.",
        ),
      },
      actions(button(t("Start setup", "ابدأ الإعداد"), () => wizResume(1), "primary lg", E.page)),
    );
  const [, en, arabic] = WZ_STEPS[wiz.step];
  return card(
    t("Finish setting up", "أكمل الإعداد"),
    {
      tone: "hero",
      sub: t(
        `You stopped at step ${wiz.step + 1} of ${WZ_COUNTED}: ${en}. Your answers are saved on this PC.`,
        `توقفت عند الخطوة ${wiz.step + 1} من ${WZ_COUNTED}: ${arabic}. إجاباتك محفوظة على هذا الجهاز.`,
      ),
    },
    stepBar(wiz.step),
    actions(button(t("Continue setup", "تابع الإعداد"), () => wizResume(), "primary lg", E.page)),
  );
}

/* Workspace page */
const WS_CATS = [
  ["instructions", "Instructions", "التعليمات"],
  ["skills", "Skills", "المهارات"],
  ["memory", "Memory", "الذاكرة"],
  ["structure", "Folders", "المجلدات"],
  ["secrets", "No exposed secrets", "خلوّها من الأسرار"],
  ["size", "Size budget", "ميزانية الحجم"],
  ["links", "Links", "الروابط"],
  ["stages", "Pipeline stages", "مراحل خط العمل"],
];
const WS_FIX = {
  "Create this directory.": "أنشئ هذا المجلد.",
  "Create a nonempty index with links to reviewed entries.": "أنشئ فهرسًا فيه روابط للعناصر التي راجعتها.",
  "Add concise scope, approval and verification rules.": "أضف قواعد مختصرة للنطاق والموافقات والتحقق.",
  "Compare both entry points and align their shared rules.": "قارن ملفي التعليمات ووحّد قواعدهما المشتركة.",
  "Move credentials to a private store and rotate exposed values.": "انقل بيانات الدخول إلى مكان خاص، وغيّر أي قيمة انكشفت.",
  "Remove the suspected token and rotate it if genuine.": "احذف الرمز المشتبه به، وغيّره إن كان حقيقيًا.",
  "Repair the missing or out-of-scope relative link.": "أصلح الرابط المفقود أو الذي يشير إلى خارج مساحة العمل.",
  "Add SKILL.md with a name and description.": "أضف ملف SKILL.md فيه اسم ووصف.",
  "Add name and description to the skill front matter.": "أضف الاسم والوصف في رأس ملف المهارة.",
};
let wsManual = new Set();
// Safe fixes are the engine's --fix set: missing folders and the two index stubs. Everything else is manual.
const wsSafe = (issue) => !wsManual.has(issue.path) && issue.auto === true;
function ring(score) {
  const ns = "http://www.w3.org/2000/svg",
    r = 62,
    len = 2 * Math.PI * r;
  const svg = document.createElementNS(ns, "svg");
  for (const [k, v] of Object.entries({ viewBox: "0 0 150 150", width: 150, height: 150, "aria-hidden": "true", focusable: "false" }))
    svg.setAttribute(k, v);
  const circle = (c) => {
    const n = document.createElementNS(ns, "circle");
    for (const [k, v] of Object.entries({ cx: 75, cy: 75, r, fill: "none", class: c })) n.setAttribute(k, v);
    return n;
  };
  const track = circle("ring-track"),
    value = circle("ring-value");
  value.setAttribute("stroke-dasharray", `${(len * score) / 100} ${len}`);
  value.setAttribute("transform", "rotate(-90 75 75)");
  svg.append(track, value);
  const tone = score >= 80 ? "good" : score >= 50 ? "warn" : "bad";
  const wrap = cls(
    el(
      "div",
      svg,
      cls(el("div", cls(text(score, true), "ring-score"), cls(el("span", t("of 100", "من 100")), "ring-of")), "ring-center"),
    ),
    "ring " + tone,
  );
  wrap.setAttribute("role", "meter");
  wrap.setAttribute("aria-valuemin", "0");
  wrap.setAttribute("aria-valuemax", "100");
  wrap.setAttribute("aria-valuenow", String(score));
  wrap.setAttribute("aria-label", t("Workspace health", "سلامة مساحة العمل"));
  return wrap;
}
const when = (iso) =>
  western(
    new Date(iso).toLocaleString(ar ? "ar-SA-u-nu-latn-ca-gregory" : "en-GB", {
      dateStyle: "medium",
      timeStyle: "short",
    }),
  );
async function workspace(out, r) {
  const made = await workspaceState(out, r);
  // Moving a setup between PCs is rare, so it comes after the workspace itself.
  if (made !== null) out.append(bundlePanel(made));
}
/// True when there is a workspace to look at, null when the owner has already left the page.
async function workspaceState(out, r) {
  if (!wiz) await loadWizard();
  const st = await rpc("workspace", "state");
  if (!st || !st.root) {
    out.append(
      empty(
        "workspace",
        t("No workspace yet", "لا توجد مساحة عمل بعد"),
        t(
          "Create one with the setup wizard, or point Kinlink at the folder you already use to check its health.",
          "أنشئ واحدة بمعالج الإعداد، أو حدّد لـ Kinlink المجلد الذي تستخدمه لفحص سلامته.",
        ),
        primary(t("Set up a workspace", "أعدّ مساحة عمل"), () => wizResume(wzIndex("workspace")), E.page),
      ),
    );
    return false;
  }
  const open = button(t("Open folder", "فتح المجلد"), () => rpc("workspace", "open"), "", ["Couldn't open the folder.", "تعذّر فتح المجلد."], "folder");
  if (!st.exists) {
    out.append(
      card(
        t("The folder isn't there", "المجلد غير موجود"),
        { tone: "wait" },
        hint(
          st.rolledBack
            ? t("You rolled back the last setup and the folder is now gone.", "تراجعت عن آخر إعداد ولم يعد المجلد موجودًا.")
            : t("Kinlink can't find the workspace folder. It may have been moved or deleted.", "لا يجد Kinlink مجلد مساحة العمل، فربما نُقل أو حُذف."),
        ),
        facts([t("Folder", "المجلد"), code(st.root)]),
        actions(primary(t("Set up a workspace", "أعدّ مساحة عمل"), () => wizResume(wzIndex("workspace")), E.page)),
      ),
    );
    return false;
  }
  const h = await rpc("onboard", "health");
  if (r !== revision) return null;
  if (h.error) {
    out.append(card(t("Health check didn't run", "تعذّر فحص السلامة"), { tone: "alert" }, hint(engineError(h)), actions(open)));
    return true;
  }
  const tone = h.score >= 80 ? "good" : h.score >= 50 ? "warn" : "bad";
  const [ben, bar] =
    h.score >= 80 ? ["In good shape", "بحالة جيدة"] : h.score >= 50 ? ["Needs attention", "تحتاج إلى انتباه"] : ["Needs fixing", "تحتاج إلى إصلاح"];
  const safe = h.issues.filter(wsSafe);
  const fixAll = async () => {
    const paths = safe.map((i) => i.path);
    confirmAction(
      t("Fix safe issues?", "إصلاح المشكلات الآمنة؟"),
      el(
        "div",
        hint(
          t(
            "Kinlink creates only these missing folders and index files, all at once. It doesn't change or delete anything.",
            "ينشئ Kinlink هذه المجلدات وملفات الفهرس الناقصة فقط، دفعة واحدة، ولا يغيّر أو يحذف أي شيء.",
          ),
        ),
        cls(el("ul", ...paths.map((p) => el("li", code(p)))), "plain-list"),
      ),
      t("Create them", "أنشئها"),
      async () => {
        const v = await engine("health", "fix");
        for (const p of paths) if (!(v.created || []).some((c) => p.replace(/\\/g, "/") === c)) wsManual.add(p);
        await show(7);
        say(
          v.created?.length
            ? t(`Created ${v.created.length} items. Score: ${v.score}.`, `تم الإنشاء. العناصر الجديدة: ${v.created.length}، والنتيجة: ${v.score}.`)
            : t("Nothing needed creating.", "لم يكن هناك ما يلزم إنشاؤه."),
        );
      },
      "primary",
    );
  };
  out.append(
    card(
      null,
      { tone: "hero health" },
      cls(
        el(
          "div",
          ring(h.score),
          el(
            "div",
            cls(el("h2", icon(tone === "good" ? "check" : "alert", 22), t(ben, bar)), "health-title " + tone),
            hint(
              t(
                `${Object.keys(h.max).length === 8 ? "Eight" : "Seven"} checks, weighted by how much they matter. Secrets and instructions count most.`,
                `${Object.keys(h.max).length === 8 ? "ثمانية" : "سبعة"} فحوص موزونة بحسب أهميتها، وأثقلها الأسرار والتعليمات.`,
              ),
            ),
            pathLine(st.root),
            actions(open),
          ),
        ),
        "health-hero",
      ),
      h.partial
        ? help(
            t(
              "Partial check: Kinlink stops after 500 entries and skips large or unreadable files.",
              "فحص جزئي: يتوقف Kinlink بعد 500 عنصر ويتجاوز الملفات الكبيرة أو التي تتعذّر قراءتها.",
            ),
          )
        : null,
    ),
    card(
      t("Checks", "الفحوص"),
      {},
      cls(
        el(
          "ul",
          ...WS_CATS.filter(([k]) => k in h.max).map(([k, en, arabic]) => {
            const got = h.categories[k] ?? 0,
              max = h.max[k];
            const ok = got === max;
            return cls(
              el(
                "li",
                cls(el("span", icon(ok ? "check" : "alert", 18)), ok ? "ok" : "bad"),
                el("span", t(en, arabic)),
                cls(text(`${got}/${max}`, true), "num"),
              ),
              ok ? "" : "lost",
            );
          }),
        ),
        "cat-list",
      ),
      help(t("A clean result can't prove there are no secrets: the check looks for common patterns.", "النتيجة السليمة لا تثبت خلوّها من الأسرار، فالفحص يبحث عن أنماط شائعة.")),
    ),
  );
  out.append(
    card(
      t("Issues", "المشكلات"),
      { tag: h.issues.length ? pill(String(h.issues.length), "warn plain") : pill(t("None", "لا توجد"), "good") },
      ...(h.issues.length
        ? [
            ...h.issues.map((issue) =>
              cls(
                el(
                  "div",
                  el(
                    "div",
                    row(pill(label(WS_CATS, issue.category), "plain"), code(issue.path || ".")),
                    hint(t(issue.fix, issue.fix_ar || WS_FIX[issue.fix] || issue.fix)),
                  ),
                  wsSafe(issue)
                    ? button(t("Fix", "إصلاح"), fixAll, "", E.page)
                    : cls(el("span", t("By hand", "يدويًا")), "manual"),
                ),
                "item issue",
              ),
            ),
            help(
              t(
                "Kinlink only creates missing folders and index files. It never edits your files, so the rest is up to you.",
                "لا ينشئ Kinlink إلا المجلدات وملفات الفهرس الناقصة، ولا يعدّل ملفاتك أبدًا، فالباقي يعود إليك.",
              ),
            ),
          ]
        : [hint(t("Nothing to fix.", "لا يوجد ما يحتاج إلى إصلاح."), "muted")]),
    ),
  );
  if (st.mode === "create" || st.rolledBack) {
    const adopted = !!st.adopted;
    out.append(
      card(
        t("Last setup", "آخر إعداد"),
        { tag: st.rolledBack ? pill(t("Rolled back", "تم التراجع"), "plain") : null },
        facts(
          [t("Applied", "تاريخ التطبيق"), text(when(st.at))],
          [t("Files created", "الملفات المنشأة"), cls(text(st.result?.created?.length ?? 0), "num")],
          [t("Quota guard", "حارس الاستهلاك"), adopted ? t("Uses the suggested routes", "يستخدم المسارات المقترحة") : t("Unchanged", "دون تغيير")],
        ),
        st.canRollback
          ? actions(
              button(
                t("Roll back last setup", "تراجع عن آخر إعداد"),
                () =>
                  confirmAction(
                    t("Roll back the last setup?", "التراجع عن آخر إعداد؟"),
                    el(
                      "div",
                      hint(
                        t(
                          "Kinlink removes the files it created that you haven't edited, and the empty folders it made. Files you changed stay.",
                          "يحذف Kinlink الملفات التي أنشأها ولم تعدّلها، والمجلدات الفارغة التي أنشأها، وتبقى الملفات التي غيّرتها.",
                        ),
                      ),
                      adopted
                        ? hint(t("The quota guard goes back to its previous routes.", "ويعود حارس الاستهلاك إلى مساراته السابقة."))
                        : null,
                    ),
                    t("Roll back", "تراجع عن الإعداد"),
                    async () => {
                      const v = await engine("rollback");
                      if (wiz) {
                        wiz.applied = null;
                        await saveWizard();
                      }
                      await show(7);
                      say(
                        t(
                          `Rolled back. Removed ${v.result.removed.length} files; kept ${v.result.preserved.length} you edited.`,
                          `تم التراجع. الملفات المحذوفة: ${v.result.removed.length}، والباقية لأنك عدّلتها: ${v.result.preserved.length}.`,
                        ),
                      );
                    },
                  ),
                "danger",
                E.page,
              ),
            )
          : st.rolledBack
            ? help(t(["Rolled back on ", text(when(st.rolledBack)), "."], ["تم التراجع في ", text(when(st.rolledBack)), "."]))
            : null,
      ),
    );
  }
  return true;
}

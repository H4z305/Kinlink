// "My AIs": every AI program found on this PC, what Kinlink can honestly do with each, and Kinlink as a tool of theirs.
// Opening the page starts none of them. A question to one, or a change in its settings, takes the owner's click.
const AIS_PAGE = 17;
const aisCall = (...a) => rpc("ais", ...a);
/// What is on this PC, by name only. Nothing found and no answer are the same to those who ask.
const aisFound = async () => {
  const v = await aisCall("found").catch(() => null);
  return Array.isArray(v) ? v : [];
};
/// The names of agents, also those that only Orca or a friend mentions.
const AI_NAMES = {
  claude: "Claude", codex: "Codex", gemini: "Gemini", antigravity: "Antigravity", copilot: "Copilot", cursor: "Cursor", opencode: "OpenCode", opencode2: "OpenCode 2",
  hermes: "Hermes", dsh: "DeepSeek Harness", aider: "Aider", grok: "Grok", pi: "Pi", muse: "Muse", ollama: "Ollama", lmstudio: "LM Studio",
};
const AI_STATE = {
  ready: ["Ready", "جاهز", "good"],
  signin: ["Needs sign-in", "يحتاج تسجيل دخول", "warn"],
  unusable: ["Can't be used from here", "لا يمكن استخدامه من هنا", ""],
  off: ["Server off", "الخادم متوقف", "warn"],
  unknown: ["Not checked", "لم يُفحص", ""],
};
/// Why, in one sentence. Everything here is known, not guessed.
function aiWhy(f) {
  const n = ltr(f.name), said = f.tried?.at ? clockFormat({ day: "numeric", month: "short", hour: "numeric", minute: "2-digit" })(f.tried.at) : "";
  return {
    signed: t("A sign-in is saved on this PC. “Try it” shows whether it still works.", "يوجد تسجيل دخول محفوظ على هذا الجهاز. زر «جرّبه» يبيّن إن كان لا يزال صالحًا."),
    tried: f.tried?.ok
      ? t(`Answered in ${seconds(f.tried.ms)}, ${said}.`, `أجاب خلال ${seconds(f.tried.ms)} (${said}).`)
      : t("It said that nobody is signed in. Open it once yourself and sign in, then try it again.", "قال إنه لا يوجد تسجيل دخول. افتحه بنفسك وسجّل الدخول ثم جرّبه مجددًا."),
    last: [t(`Last try, ${said}: `, `آخر تجربة (${said}): `), t(...(TRY_WHY[f.tried?.why] ?? TRY_WHY.failed))],
    starter: t([n, " itself isn't installed. VS Code only put a starter here that offers to install it."], [n, " نفسه غير مثبّت. وضع VS Code هنا مُشغّلًا يعرض تثبيته فقط."]),
    own_service: t([n, " works in its own service and its own folder, with its own rules. Kinlink can't give it a folder or pass on its questions. It can use Kinlink as a tool."], ["يعمل ", n, " في خدمته ومجلده الخاصين وبقواعده. لا يستطيع Kinlink إعطاءه مجلدًا ولا نقل أسئلته، لكنه يستطيع استخدام Kinlink أداةً."]),
    window_only: t([n, " is a window for you. Other programs can't give it work."], [n, " نافذة تستخدمها أنت، ولا تستطيع البرامج الأخرى تكليفه بعمل."]),
    orca_only: t(["Kinlink knows no safe way to run ", n, " itself. Through Orca it works, on a board."], ["لا يعرف Kinlink طريقة آمنة لتشغيل ", n, " بنفسه. يعمل عبر Orca على لوحة."]),
    orca: t("Orca has it. Kinlink didn't find the program itself, so it works on boards only.", "موجود في Orca. لم يجد Kinlink البرنامج نفسه، لذا يعمل على اللوحات فقط."),
    no_models: t("The server runs, but no model that can answer is installed.", "الخادم يعمل، لكن لا يوجد نموذج مثبّت يستطيع الإجابة."),
    key: t("The server wants a key. Kinlink doesn't keep keys, so it can't be used from here.", "يطلب الخادم مفتاحًا، ولا يحفظ Kinlink المفاتيح، لذا لا يمكن استخدامه من هنا."),
    strange: t("Another program answers at its address.", "برنامج آخر يردّ على عنوانه."),
    gone: t("The program isn't where it was.", "لم يعد البرنامج في مكانه."),
  }[f.why] ?? (f.kind === "local" && f.state === "ready"
    ? t(`Its server answers, with ${f.models.length} ${f.models.length === 1 ? "model" : "models"} for you.`, `خادمه يعمل، والنماذج المتاحة: ${f.models.length}.`)
    : f.asks === "never" && f.state === "unknown" ? t("Found. It opens in its own terminal, so only starting it shows whether someone is signed in.", "موجود. يفتح في طرفيته، فلا يتبيّن تسجيل الدخول إلا عند تشغيله.")
    : f.state === "off"
    ? f.id === "lmstudio"
      ? [t("Start it in LM Studio under Developer, or with ", "شغّله من LM Studio في قسم Developer، أو بالأمر "), code("lms server start"), "."]
      : [t("Open Ollama from the Start menu, or run ", "افتح Ollama من قائمة ابدأ، أو نفّذ "), code("ollama serve"), "."]
    : f.state === "signin" ? t("No sign-in is saved on this PC. Open it once yourself and sign in.", "لا يوجد تسجيل دخول محفوظ على هذا الجهاز. افتحه بنفسك وسجّل الدخول.")
    : t("Found. Kinlink can't see from outside whether someone is signed in. “Try it” shows it.", "موجود. لا يستطيع Kinlink أن يعرف من الخارج إن كان تسجيل الدخول قائمًا. زر «جرّبه» يبيّن ذلك."));
}
const seconds = (ms) => (ms < 950 ? t("under a second", "أقل من ثانية") : t(`${(ms / 1000).toFixed(1)} seconds`, `${(ms / 1000).toFixed(1)} ثانية`));
/// What it can be used for, and what Kinlink can promise about questions.
const AI_ASKS = {
  each: ["Asks you here before every tool.", "يسألك هنا قبل كل أداة."],
  own: ["Reads by itself, asks you here before it changes anything.", "يقرأ بنفسه، ويسألك هنا قبل أي تغيير."],
  never: ["Kinlink can't ask you before its tools.", "لا يستطيع Kinlink أن يسألك قبل أدواته."],
  local: ["Answers and drafts only, no tools and no files.", "إجابات ومسودات فقط، بلا أدوات ولا ملفات."],
};
const aiDoes = (f) => (f.kind === "local" ? t(...AI_ASKS.local) : f.kind === "folder" && !["starter", "gone", "orca_only"].includes(f.why) ? t(...(f.path ? AI_ASKS[f.asks] : AI_ASKS.never)) : null);
const TRY_WHY = {
  signin: ["Nobody is signed in. Open it once yourself and sign in.", "لا يوجد تسجيل دخول. افتحه بنفسك وسجّل الدخول."],
  slow: ["No answer in 2 minutes. Kinlink stopped it.", "لا إجابة خلال دقيقتين، فأوقفه Kinlink."],
  unasked: ["It wanted to work without asking, so Kinlink stopped it.", "أراد العمل دون سؤال، فأوقفه Kinlink."],
  model: ["The model didn't answer. It may be too big for this PC, or still loading.", "لم يُجب النموذج. ربما هو أكبر من قدرة الجهاز أو ما زال يُحمّل."],
  failed: ["It started and ended without an answer. Open it yourself to see why.", "بدأ وانتهى دون إجابة. افتحه بنفسك لمعرفة السبب."],
};
function aiQuota(f, q) {
  if (f.kind === "local") return t("No allowance to watch.", "لا توجد حصة لمراقبتها.");
  const p = q?.pools?.[f.quota], used = [p?.["5h"]?.used, p?.["7d"]?.used].filter((n) => typeof n === "number");
  if (!f.quota) return t("Allowance not readable.", "لا يمكن قراءة حصته.");
  return used.length ? t(`${Math.round(Math.max(...used))}% of its allowance used.`, `استُهلك ${Math.round(Math.max(...used))}% من حصته.`) : t("Allowance not read yet.", "لم تُقرأ حصته بعد.");
}
function aiRow(f, q) {
  const [en, a, tone] = AI_STATE[f.state], out = cls(el("div"), "ai-said");
  out.setAttribute("role", "status");
  const runs = f.path && ["folder", "local"].includes(f.kind) && !["unusable", "off"].includes(f.state);
  const model = f.kind === "local" && f.models.length ? select(t("Model", "النموذج"), f.models.map((m) => [m, m, m]), f.models[0]) : null;
  const attempt = button(t("Try it", "جرّبه"), async () => {
    out.replaceChildren(spinner(t("Asking for one word…", "يُطلب منه كلمة واحدة…")));
    const v = await rpc("workers", "try", f.id, model?.value ?? "").catch(() => ({ why: "failed" }));
    out.replaceChildren(v.ok
      ? row(icon("check", 18), el("span", t(`Answered in ${seconds(v.ms)}: `, `أجاب خلال ${seconds(v.ms)}: `), text(v.said)))
      : row(icon("alert", 18), el("span", t(...(TRY_WHY[v.why] ?? TRY_WHY.failed)))));
    pillAt.replaceWith((pillAt = pill(t(...AI_STATE[v.ok ? "ready" : v.why === "signin" ? "signin" : "unknown"].slice(0, 2)), v.ok ? "good" : "warn")));
  }, "", null, "play");
  let pillAt = pill(t(en, a), tone);
  const does = aiDoes(f);
  return cls(
    el(
      "li",
      cls(el("div", el("b", ltr(f.name)), pillAt), "ai-title"),
      hint(aiWhy(f)),
      does && f.state !== "unusable" ? help([does, " ", aiQuota(f, q), f.orca ? t(" Also in Orca.", " موجود أيضًا في Orca.") : ""]) : null,
      model?.n ?? null,
      out,
      actions(
        runs && f.asks !== "never" ? attempt : null,
        runs ? button(f.kind === "local" ? t("Ask or draft", "اسأل أو اكتب مسودة") : t("Give it work", "كلّفه بعمل"), () => ((WK.want = f.id), (WK.open = "new"), show(WORKERS_PAGE)), "quiet", E.page) : null,
        !runs && f.orca && f.why !== "starter" ? button(t("Open boards", "فتح اللوحات"), () => show(BOARDS_PAGE), "quiet", E.page) : null,
        button(f.hidden ? t("Show again", "إظهار مجددًا") : t("Hide", "إخفاء"), async () => { await aisCall(f.hidden ? "show" : "hide", f.id); await show(AIS_PAGE); }, "quiet"),
        f.hand ? button(t("Take off the list", "إزالة من القائمة"), async () => { await aisCall("remove", f.id); await show(AIS_PAGE); }, "quiet") : null,
      ),
    ),
    "ai",
  );
}
async function aisPage(out, r) {
  const [v, q] = await Promise.all([aisCall("list"), rpc("quota").catch(() => null), orcaLoad()]);
  const shown = v.items.filter((f) => !f.hidden), hidden = v.items.filter((f) => f.hidden);
  const list = (items) => cls(el("ul", ...items.map((f) => aiRow(f, q))), "plain-list ais");
  const groups = [
    [t("Agents that work in a folder", "وكلاء يعملون في مجلد"), shown.filter((f) => f.kind === "folder" && f.state !== "unusable")],
    [t("Models on this PC", "نماذج على هذا الجهاز"), shown.filter((f) => f.kind === "local" && f.state !== "unusable")],
    [t("Found, with limits", "موجودة مع قيود"), shown.filter((f) => f.kind === "app" || f.state === "unusable")],
  ].filter((g) => g[1].length);
  if (shown.length) out.append(toolsCard());
  else out.append(empty("ais", t("No AI found on this PC", "لم تُوجد أداة ذكية على هذا الجهاز"), t("Kinlink looked where npm, pnpm, bun, WinGet and the usual installers put programs. Install one, or add yours by hand.", "بحث Kinlink حيث تضع npm وpnpm وbun وWinGet وبرامج التثبيت المعتادة ملفاتها. ثبّت أداة أو أضف أداتك يدويًا.")));
  for (const [name, items] of groups) out.append(card(name, {}, list(items)));
  if (v.orca && v.orca !== "ready") out.append(alertLine([t("Orca's own list is missing here. ", "قائمة Orca غير متوفرة هنا. "), ORCA_TROUBLE()[v.orca] ?? ""]));
  /* By hand */
  const which = select(t("Which one is it?", "ما هي؟"), [...v.known.map(([id, name]) => [id, name, name]), ["", "Another program", "برنامج آخر"]], ""), name = field(t("Name", "الاسم"));
  const note = help("");
  which.i.onchange = () => {
    name.n.hidden = !!which.value;
    note.textContent = which.value ? "" : t("It opens in its own terminal, and Kinlink can't ask you before its tools.", "يفتح في طرفيته، ولا يستطيع Kinlink أن يسألك قبل أدواته.");
  };
  which.i.onchange();
  out.append(cls(el("details", el("summary", t("Add one by hand", "إضافة أداة يدويًا")), which.n, name.n, note, actions(button(t("Choose the program…", "اختر البرنامج…"), async () => {
    if (await aisCall("add", which.value, which.value ? "-" : name.value)) await show(AIS_PAGE);
  }, "", ["Couldn't add it. Choose an .exe or .cmd file on this PC, and give it a name.", "تعذّرت الإضافة. اختر ملف .exe أو .cmd على هذا الجهاز واكتب له اسمًا."], "folder"))), "card ai-hand"));
  if (hidden.length) out.append(cls(el("details", el("summary", t(`Hidden (${hidden.length})`, `المخفية (${hidden.length})`)), list(hidden)), "card ai-hand"));
}

/* Kinlink as a tool of theirs */
const TOOL_STATE = {
  ours: ["Connected", "متصل", "good"], absent: ["Not connected", "غير متصل", ""], other: ["Someone else's entry", "إدخال من غير Kinlink", "warn"],
  unreadable: ["Settings not readable", "تعذّرت قراءة الإعدادات", "warn"], slow: ["No answer", "لا رد", "warn"],
};
function toolsCard() {
  const body = el("div"), c = card(t("Connect all to Kinlink", "ربط الكل بـ Kinlink"), {
    sub: t("Your AIs can then search your shelf and prepare messages for you to check. They can't send, pair or approve anything.", "عندها تستطيع أدواتك البحث في رفّك وتجهيز رسائل تراجعها أنت، ولا تستطيع إرسال شيء أو الإقران أو الموافقة."),
  }, body);
  const start = () => body.replaceChildren(actions(primary(t("Show me the changes", "أرني التغييرات"), look)));
  const look = async () => {
    body.replaceChildren(spinner(t("Reading each one's list of tools…", "تُقرأ قائمة أدوات كل منها…")));
    let v;
    try { v = await aisCall("tools", "look"); } catch (e) { start(); throw e; }
    draw(v.items);
  };
  const draw = (items, done = []) => {
    const open = items.filter((x) => x.state === "absent"), ticks = new Map();
    const go = button("", () => add([...ticks].filter(([, i]) => i.checked).map(([id]) => id)), "primary", ["Something changed since you looked. Look again.", "تغيّر شيء منذ آخر عرض. اعرض التغييرات مجددًا."]);
    const count = () => {
      const n = [...ticks.values()].filter((i) => i.checked).length;
      go.textContent = t(`Make ${n === 1 ? "this change" : `these ${n} changes`}`, n === 1 ? "نفّذ هذا التغيير" : `نفّذ هذه التغييرات (${n})`);
      go.disabled = !n;
    };
    const lines = items.filter((x) => TOOL_STATE[x.state]).map((x) => {
      const [en, a, tone] = TOOL_STATE[x.state], result = done.find((d) => d.id === x.id);
      let name = el("b", ltr(x.name));
      if (x.state === "absent") {
        const i = el("input");
        Object.assign(i, { type: "checkbox", checked: true, onchange: count });
        ticks.set(x.id, i);
        name = cls(el("label", i, name), "check-line");
      }
      return cls(el("li",
        cls(el("div", name, pill(t(en, a), tone)), "ai-title"),
        result && !result.ok ? help(t("That didn't work. Its settings are as shown here.", "لم تنجح العملية. إعداداته كما تظهر هنا."), "field-error") : null,
        x.state === "absent" ? [
          help(x.file ? [t("Adds this to ", "يضيف هذا إلى "), code(x.file), t(" and leaves the rest as it is:", " ويترك الباقي كما هو:")] : t("Runs its own command:", "ينفّذ أمره الخاص:")),
          cls(el("pre", text(x.change, true)), "bd-exact"),
          x.asks_back ? help(t("It then asks whether to use all of Kinlink's tools. Kinlink answers yes.", "ثم يسأل إن كان سيستخدم كل أدوات Kinlink، فيجيب Kinlink بنعم.")) : null,
        ] : null,
        x.state === "other" ? help(t("It has an entry named kinlink that this Kinlink didn't make. It stays as it is.", "لديه إدخال باسم kinlink لم يضفه هذا البرنامج، ويبقى كما هو.")) : null,
        x.state === "unreadable" ? help([t("Kinlink can't read its settings safely, so it changes nothing. You can add this by hand: ", "لا يستطيع Kinlink قراءة إعداداته بأمان، لذا لا يغيّر شيئًا. يمكنك إضافة هذا يدويًا: "), code(x.change ?? "")]) : null,
        x.state === "ours" ? actions(
          button(t("Test it", "اختباره"), async () => ((await aisCall("tools", "test", x.id)) ? say(t([text(x.name), " would hear Kinlink."], ["سيسمع ", text(x.name), " رد Kinlink."])) : say(t("Kinlink didn't answer. Open the Doctor page.", "لم يردّ Kinlink. افتح صفحة الفحص."), true))),
          button(t("Undo", "تراجع"), async () => {
            const v = await aisCall("tools", "undo", x.id);
            draw((await aisCall("tools", "look")).items);
            say(v.ok ? t("Taken out again", "أُزيل") : t("That didn't work. Its entry is still there.", "لم تنجح العملية وما زال الإدخال موجودًا."), !v.ok);
          }, "quiet", null, "undo"),
        ) : null,
      ), "ai");
    });
    const none = items.filter((x) => x.state === "none");
    body.replaceChildren(
      cls(el("ul", ...lines), "plain-list ais"),
      none.length ? help([t("No way to add tools that Kinlink knows of: ", "لا يعرف Kinlink طريقة لإضافة أدوات إلى: "), ltr(none.map((x) => x.name).join(", ")), "."]) : "",
      open.length && !done.length ? hint(t("Nothing has been changed yet. New chats see Kinlink, open ones usually don't.", "لم يتغير شيء بعد. ترى المحادثات الجديدة Kinlink، أما المفتوحة فلا تراه غالبًا."), "muted") : "",
      actions(open.length ? go : null, button(t("Look again", "تحقق مجددًا"), look, "quiet", null, "refresh")),
    );
    count();
  };
  const add = async (ids) => {
    const plan = await aisCall("tools", "plan", JSON.stringify(ids));
    const seen = [...body.querySelectorAll("pre")].map((n) => n.textContent);
    // The yes covers what is on the screen, to the letter.
    if (!plan.items.length || plan.items.length !== ids.length || !plan.items.every((x) => seen.includes(western(x.change)))) throw null;
    body.replaceChildren(spinner(t("One after the other…", "واحدة تلو الأخرى…")));
    const done = await aisCall("tools", "add", JSON.stringify(ids), plan.digest).catch(() => ids.map((id) => ({ id, ok: false })));
    draw((await aisCall("tools", "look")).items, done);
    const bad = done.filter((d) => !d.ok).length;
    say(bad ? t(`${done.length - bad} connected, ${bad} not`, `اتصل ${done.length - bad} ولم يتصل ${bad}`) : t("All connected", "اتصلت كلها"), !!bad);
  };
  start();
  return c;
}
/// In Settings: the way to the page.
const aisCard = () => card(t("My AIs", "أدواتي الذكية"), { sub: t("Every AI on this PC in one list: what is ready, what needs a sign-in, and Kinlink as a tool of each.", "كل أداة ذكية على هذا الجهاز في قائمة واحدة: الجاهز منها وما يحتاج تسجيل دخول، وKinlink أداةً لكل منها.") }, actions(button(t("Open My AIs", "فتح أدواتي الذكية"), () => show(AIS_PAGE), "", E.page, "ais")));

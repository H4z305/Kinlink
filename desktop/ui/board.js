// Boards: agreed steps, done by agents in the owner's Orca, by the owner, or by a friend. Rust decides what may start;
// this page shows the exact text, and sends back the digest of what it showed.
const BOARDS_PAGE = 14;
const boardCall = (...a) => rpc("board", ...a);
let boardId = "", boardNote = "";
let ORCA = { works: "", found: false };
async function orcaLoad() {
  const v = await boardCall("choice").catch(() => null);
  if (typeof v?.works === "string") ORCA = { ...v, loaded: true };
  return ORCA;
}
const nr = (v) => ltr(String(v));
const listed = (deps) => deps.map((d) => d + 1).join(t(", ", "، "));
const withOrca = () => ORCA.works === "yes";

const BD_NOW = () => ({
  waiting: [t("Waiting", "ينتظر"), ""], ready: [t("Your turn", "دورك"), "warn"], held: [t("On hold", "معلّقة"), "warn"],
  starting: [t("Starting", "يبدأ"), "good"], running: [t("Running", "يعمل"), "good"], asks: [t("Asks you", "يسألك"), "warn"],
  done: [t("Done", "تم"), "good"], failed: [t("Failed", "تعذّرت"), "bad"], stopped: [t("Stopped", "أُوقفت"), ""], unclear: [t("Unclear", "غير مؤكد"), "warn"],
});
/// Why a step stands where it stands, in one sentence.
function boardWhy(s, b) {
  const friend = b.friend_name ? text(b.friend_name) : t("your friend", "صديقك");
  const when = s.until ? moment(s.until) : null;
  return {
    inputs: s.deps.length === 1 ? [t("Waits for step ", "تنتظر الخطوة "), nr(s.deps[0] + 1), "."] : [t("Waits for steps ", "تنتظر الخطوات "), listed(s.deps), "."],
    paused: t("The board is paused.", "اللوحة متوقفة مؤقتًا."),
    limit: t("Starts when another step ends.", "تبدأ عندما تنتهي خطوة أخرى."),
    after_friend: [t("What it needs from ", "ما تحتاجه من "), friend, t(" is done. It starts when you say so.", " جاهز. تبدأ حين تقرر أنت.")],
    quota: when
      ? s.now === "held"
        ? [t("The allowance is used up. It is back ", "نفدت الحصة، وتعود "), when, "."]
        : [t("The agent ran out of allowance. It is back ", "نفدت حصة الوكيل، وتعود "), when, "."]
      : t("The agent has no allowance left.", "لم يبقَ للوكيل حصة."),
    refused: t("Orca didn't start it.", "لم يبدأها Orca."),
    ended: t("The worker ended without a report.", "انتهى العامل دون تقرير."),
    reported: t("The worker says it couldn't do it.", "أفاد العامل بأنه لم يستطع إنجازها."),
    not_started: t("It never started in Orca.", "لم تبدأ في Orca أصلًا."),
    start_unclear: t("Orca hasn't said yet whether it started. Kinlink keeps looking and won't start it twice.", "لم يؤكد Orca بعد أنها بدأت. يواصل Kinlink التحقق ولن يبدأها مرتين."),
    stop_unclear: t("Orca couldn't confirm that it stopped. Look at the worker in Orca.", "لم يؤكد Orca توقفها. راجع العامل في Orca."),
    lost: t("Orca no longer lists this worker. Look in Orca whether it still runs.", "لم يعد Orca يعرض هذا العامل. راجع في Orca هل ما زال يعمل."),
    place_gone: t("Its workspace is no longer in Orca. Edit the board and choose another.", "لم تعد مساحة العمل موجودة في Orca. عدّل اللوحة واختر غيرها."),
    in_orca: t("It was stopped in Orca.", "أُوقفت من داخل Orca."),
    by_you: t("You stopped it.", "أوقفتها أنت."),
    look: t("The worker needs you in Orca, perhaps for a permission.", "العامل يحتاجك في Orca، ربما لمنحه إذنًا."),
    friend_open: [friend, t(" hasn't started it.", " لم يبدأها بعد.")],
    friend_took: [friend, t(" took it.", " تولّاها.")],
    friend_works: [friend, t(" is working on it.", " يعمل عليها.")],
    friend_stuck: [friend, t(" is stuck on it.", " متعثّر فيها.")],
  }[s.why] ?? null;
}
const ORCA_TROUBLE = () => ({
  orca_missing: t("Orca isn't on this PC.", "Orca غير مثبّت على هذا الجهاز."),
  orca_closed: t("Orca is closed. Open it, and the board goes on by itself.", "Orca مغلق. افتحه وتكمل اللوحة وحدها."),
  orca_old: t("This Orca is too old for boards. Update it in Orca.", "إصدار Orca هذا أقدم مما تحتاجه اللوحات. حدّثه من داخل Orca."),
  orca_slow: t("Orca didn't answer in time. Kinlink tries again shortly.", "لم يردّ Orca في الوقت المناسب. سيعيد Kinlink المحاولة بعد قليل."),
  orca_odd: t("Orca answered in a way Kinlink doesn't know. An update of either may help.", "ردّ Orca بصيغة لا يعرفها Kinlink. قد يفيد تحديث أحدهما."),
  orca_desk: t("Kinlink's tab in Orca was closed. It opens a new one.", "أُغلق تبويب Kinlink في Orca، وسيفتح تبويبًا جديدًا."),
  orca_refused: t("Orca refused. Kinlink tries again shortly.", "رفض Orca الطلب. سيعيد Kinlink المحاولة بعد قليل."),
  orca_off: t("You said you don't work with Orca, so its steps don't start. You can change that in Settings.", "ذكرت أنك لا تستخدم Orca، لذلك لا تبدأ خطواته. يمكنك تغيير ذلك من الإعدادات."),
});
const alertLine = (words, ...acts) => cls(el("div", icon("alert", 18), el("span", ...[].concat(words)), ...acts), "bd-alert");

/* The question */
/// Asked in setup and once on the start page. It can be changed in Settings.
function orcaExplain() {
  return cls(
    el(
      "div",
      hint(t(
        "Orca is a desktop app that runs several AI agents side by side, each on its own task. With it, Kinlink can hand the steps you approve to those agents and show you how they get on.",
        "Orca تطبيق مكتبي يشغّل عدة وكلاء أذكياء جنبًا إلى جنب، لكلٍّ مهمته. ومعه يستطيع Kinlink تسليم الخطوات التي تعتمدها إلى هؤلاء الوكلاء ويعرض لك تقدّمهم.",
      )),
      actions(button(t("Open Orca's website", "فتح موقع Orca"), () => rpc("orca-site"), "", null, "globe")),
      help(t("Kinlink doesn't install it, and works well without it.", "لا يثبّته Kinlink، ويعمل جيدًا بدونه.")),
    ),
    "bd-explain",
  );
}
const ORCA_ANSWERS = () => [["yes", t("Yes", "نعم")], ["later", t("Not yet, what is it?", "ليس بعد، ما هو؟")], ["no", t("No", "لا")]];
async function orcaAnswer(how) {
  await boardCall("works", how);
  ORCA.works = how;
}
async function orcaAsk(r) {
  $(".orca-ask")?.remove();
  if (page !== 7 || !wiz || wiz.status === "active") return;
  await orcaLoad();
  if (!ORCA.loaded || ORCA.works !== "" || r !== revision) return;
  const box = cls(el("aside"), "star-ask orca-ask");
  const done = (how) => async () => {
    await orcaAnswer(how);
    if (how === "yes") return box.remove(), show(BOARDS_PAGE);
    if (how === "no") return box.remove(), say(t("Orca parts are hidden. You can change this in Settings.", "أُخفيت أجزاء Orca. يمكنك تغيير ذلك من الإعدادات."));
    box.replaceChildren(icon("workers", 22), orcaExplain(), actions(button(t("Close", "إغلاق"), () => box.remove(), "quiet")));
  };
  box.append(
    icon("workers", 22),
    el("p", el("b", t("Do you work with Orca?", "هل تعمل مع Orca؟")), " ", ORCA.found
      ? t("It is on this PC. Kinlink can run agreed steps there.", "إنه مثبّت على هذا الجهاز، ويستطيع Kinlink تشغيل الخطوات المتفق عليها فيه.")
      : t("Kinlink can run agreed steps there.", "يستطيع Kinlink تشغيل الخطوات المتفق عليها فيه.")),
    actions(...ORCA_ANSWERS().map(([k, name]) => button(name, done(k), k === "yes" && ORCA.found ? "primary" : ""))),
  );
  panel.after(box);
}

/* The list */
async function boardsPage(out, r) {
  await orcaLoad();
  const list = await boardCall("list");
  if (boardId && Array.isArray(list) && list.some((b) => b.id === boardId)) return boardView(out, r);
  boardId = "";
  const name = field(t("Name of a new board", "اسم لوحة جديدة"), { placeholder: t("For example: Garden shed", "مثلًا: مخزن الحديقة") });
  name.i.maxLength = 60;
  const start = primary(t("Make a board", "إنشاء لوحة"), async () => {
    if (!name.value) return name.i.focus();
    boardId = (await boardCall("draft", "own", name.value)).id;
    await show(BOARDS_PAGE);
  });
  name.i.onkeydown = (e) => { if (e.key === "Enter") start.click(); };
  const open = async (id) => { boardId = id; await show(BOARDS_PAGE); };
  const rows = (Array.isArray(list) ? list : []).map((b) => {
    const [words, tone] = !b.on ? [t("Draft", "مسودة"), "plain"]
      : b.asks ? [t("Asks you", "يسألك"), "warn"] : b.failed ? [t("Needs a look", "تحتاج نظرة"), "bad"]
      : b.done === b.steps ? [t("Done", "تمت"), "good"] : b.running ? [t("Running", "تعمل"), "good"] : b.ready ? [t("Your turn", "دورك"), "warn"] : [t("Waiting", "تنتظر"), ""];
    const li = el("button", cls(el("span", el("b", text(b.name)), help([ltr(`${b.done}/${b.steps}`), t(" steps done", " خطوات تمت"), b.project ? t(" · shared project", " · مشروع مشترك") : ""])), "bd-row-text"), pill(words, tone), icon("back", 18));
    li.type = "button";
    li.onclick = () => act(() => open(b.id), E.page);
    return el("li", cls(li, "bd-row"));
  });
  out.append(
    rows.length
      ? cls(el("ul", ...rows), "bd-list")
      : empty("list", t("No boards yet", "لا توجد لوحات بعد"), t(
          "A board turns agreed steps into work: what comes first, who does it, and how far it is. Make one here, or from a project or a majlis.",
          "تحوّل اللوحة الخطوات المتفق عليها إلى عمل: ما الذي يأتي أولًا، ومن ينجزه، وأين وصل. أنشئها هنا، أو من مشروع أو مجلس.",
        )),
    cls(el("div", name.n, start), "bd-new"),
  );
}

/* One board */
const BD_WHO = () => [["orca", "An agent in my Orca", "وكيل في Orca لديّ"], ["me", "Me", "أنا"], ["friend", "My friend", "صديقي"]].filter(([k]) => k !== "orca" || withOrca());
const boardHead = (b, ...more) => cls(
  el("div", button(t("All boards", "كل اللوحات"), () => { boardId = ""; return show(BOARDS_PAGE); }, "quiet", null, "back"), el("h2", text(b.name)), ...more),
  "bd-head",
);
async function boardView(out, r) {
  const b = await boardCall("view", boardId);
  const root = cls(el("div"), "bd");
  out.append(root);
  if (!b.on) return boardDraft(root, b);
  let current = b, drawn = "";
  const draw = (v) => {
    current = v;
    const sig = JSON.stringify([v.steps, v.trouble, v.paused, v.name]);
    // A half-written answer stays as it is while the worker waits for it.
    if (sig === drawn) return;
    const typed = [...root.querySelectorAll("textarea[data-q]")].map((a) => [a.dataset.q, a.value, a === document.activeElement]);
    drawn = sig;
    boardLive(root, v, draw);
    for (const [q, words, on] of typed) {
      const a = root.querySelector(`textarea[data-q="${q}"]`);
      if (a) { a.value = words; if (on) a.focus(); }
    }
  };
  draw(b);
  let last = 0;
  const look = async () => {
    if (r !== revision || page !== BOARDS_PAGE) return;
    if (document.visibilityState === "visible" && !working) {
      try {
        // The friend's steps come with the project. It is asked only while this page is open.
        if (b.project && Date.now() - last > 30000) { last = Date.now(); rpc("project", "sync", b.project).catch(() => {}); }
        const v = await boardCall("view", boardId);
        if (r === revision && !working && v?.on) draw(v);
      } catch { /* not in front, or closed just now: the next look says more */ }
    }
    if (r === revision) setTimeout(look, 3000);
  };
  setTimeout(look, 3000);
}
const orcaKind = (id) => ({ claude: "Claude", codex: "Codex", gemini: "Gemini", antigravity: "Antigravity", copilot: "Copilot", cursor: "Cursor", opencode: "OpenCode", grok: "Grok", pi: "Pi", muse: "Muse" })[id] ?? id;
const whoLine = (s, b) => s.friend ? [b.friend_name ? text(b.friend_name) : t("Your friend", "صديقك")] : s.orca ? [ltr([orcaKind(s.agent), s.model, s.effort].filter(Boolean).join(" · "))] : [t("You", "أنت")];
/// The words a worker gets, to the letter: `text` would write other digits as 0 to 9.
const exactWords = (s) => cls(el("pre", Object.assign(el("bdi", s.text), { dir: "auto" })), "bd-exact");
function boardLive(root, b, draw) {
  const NOW = BD_NOW(), call = async (...a) => draw(await boardCall(...a));
  const done = b.steps.filter((s) => s.now === "done").length;
  const running = b.steps.some((s) => s.orca && ["starting", "running", "asks", "unclear"].includes(s.now));
  const steps = b.steps.map((s, i) => {
    const [name, tone] = NOW[s.now], why = boardWhy(s, b), acts = [];
    const p = (label, op, c = "", ico) => button(label, () => call(op, b.id, s.id), c, null, ico);
    if (s.friend ? !s.task : !s.orca) {
      if (["ready", "waiting"].includes(s.now) && s.deps.every((d) => b.steps[d].now === "done"))
        acts.push(button(s.friend ? t("They finished it", "أنجزها صديقي") : t("I finished it", "أنجزتها"), () => call("tick", b.id, s.id, "done"), s.friend ? "" : "primary", null, "check"));
      if (s.now === "done" && !b.steps.some((o) => o.deps.includes(i) && !["waiting", "ready", "held"].includes(o.now)))
        acts.push(button(t("Not done after all", "لم تتم بعد"), () => call("tick", b.id, s.id, "open"), "quiet"));
    }
    if (s.orca) {
      if (s.why === "after_friend") acts.push(p(t("Start", "ابدأ"), "start", "primary", "play"));
      if (s.now === "held") acts.push(p(t("Start anyway", "ابدأ رغم ذلك"), "force"));
      if (["running", "asks"].includes(s.now) || s.why === "stop_unclear") acts.push(p(t("Stop", "إيقاف"), "stop", "", "stop"));
      if (["lost", "stop_unclear"].includes(s.why)) acts.push(p(t("It has ended", "انتهى فعلًا"), "ended", "quiet"));
      if (["failed", "stopped"].includes(s.now)) {
        if (s.deps.every((d) => b.steps[d].now === "done")) acts.push(p(t("Try again", "إعادة المحاولة"), "again", "primary", "refresh"));
        acts.push(button(t("I did it myself", "أنجزتها بنفسي"), () => call("tick", b.id, s.id, "done"), "quiet"));
      }
    }
    const answer = s.ask ? el("textarea") : null;
    if (answer) Object.assign(answer, { rows: 2, maxLength: 1900, dir: "auto" }), (answer.dataset.q = s.ask.id);
    const share = b.project && s.task && !s.friend && s.now === "done"
      ? s.shared ? help(t("You shared a result.", "شاركت نتيجة.")) : button(t("Share a result", "مشاركة نتيجة"), () => shareResult(b, s, call), "", null, "send") : null;
    return cls(
      el(
        "li",
        cls(el("span", s.now === "done" ? icon("check", 18) : nr(i + 1)), "bd-no"),
        cls(
          el(
            "div",
            cls(el("div", el("h3", text(s.title)), pill(name, tone)), "bd-title"),
            help([...whoLine(s, b), s.deps.length ? [" · ", t("after ", "بعد "), listed(s.deps)] : ""]),
            why ? hint(why, "muted") : null,
            s.said && s.said !== s.report ? cls(el("blockquote", text(s.said)), "bd-said") : null,
            s.ask ? cls(el("div",
              cls(el("blockquote", text(s.ask.text)), "bd-said"),
              labelled(t("Your answer", "إجابتك"), answer),
              actions(primary(t("Send answer", "إرسال الإجابة"), async () => {
                if (!answer.value.trim()) return answer.focus();
                await call("answer", b.id, s.id, s.ask.id, answer.value);
              }))), "bd-ask") : null,
            acts.length || share ? actions(...acts, share) : null,
            s.report ? el("details", el("summary", t("What the worker reported", "تقرير العامل")), cls(el("div", text(s.report)), "bd-words")) : null,
            s.result ? cls(el("div", el("b", [b.friend_name ? text(b.friend_name) : "", t(" shared a result", " شارك نتيجة")]), cls(el("blockquote", text(s.result)), "bd-said"),
              help(t("For you to read. No agent gets these words unless you put them into a step yourself.", "للقراءة فقط. لا يصل هذا النص إلى أي وكيل إلا إذا أضفته أنت إلى خطوة."))), "bd-result") : null,
            el("details", el("summary", s.orca ? t("Exact text of this step", "النص الكامل لهذه الخطوة") : t("Details", "التفاصيل")), exactWords(s)),
          ),
          "bd-body",
        ),
      ),
      `bd-step ${s.now}`,
    );
  });
  const trouble = b.trouble && ORCA_TROUBLE()[b.trouble];
  root.replaceChildren(
    boardHead(b, help([ltr(`${done}/${b.steps.length}`), t(" steps done", " خطوات تمت")])),
    ...[trouble ? alertLine(trouble, b.trouble === "orca_off" ? button(t("Open Settings", "فتح الإعدادات"), () => show(6), "quiet") : null) : null,
      b.finished ? cls(el("div", icon("check", 20), el("span", t("Every step is done.", "تمت كل الخطوات."))), "bd-finished") : null].filter(Boolean),
    cls(el("ol", ...steps), "bd-steps"),
    actions(
      ...[b.finished || !b.steps.some((s) => s.orca) ? null : b.paused ? primary(t("Go on", "متابعة"), () => call("resume", b.id)) : button(t("Pause", "إيقاف مؤقت"), () => call("pause", b.id)),
      running ? null : button(t("Edit the board", "تعديل اللوحة"), async () => { await boardCall("reopen", b.id); await show(BOARDS_PAGE); }, "", null, "sign"),
      running ? null : deleteBoard(b)].filter(Boolean),
    ),
    help(b.steps.some((s) => s.orca) ? t("Pausing starts nothing new. Steps that run go on, also when Kinlink closes.", "الإيقاف المؤقت لا يبدأ شيئًا جديدًا. الخطوات الجارية تكمل، حتى لو أُغلق Kinlink.") : ""),
  );
}
const deleteBoard = (b) => button(t("Delete board", "حذف اللوحة"), () => confirmAction(
  t("Delete this board?", "حذف هذه اللوحة؟"),
  hint(t("The board and its reports go away. The work itself, and anything in Orca, stays.", "تُحذف اللوحة وتقاريرها. أما العمل نفسه وما في Orca فيبقى.")),
  t("Delete", "حذف"),
  async () => { await boardCall("delete", b.id); boardId = ""; await show(BOARDS_PAGE); },
), "quiet");
function shareResult(b, s, call) {
  const d = $("dialog"), words = el("textarea");
  Object.assign(words, { rows: 6, maxLength: 800, dir: "auto", value: s.report.slice(0, 800) });
  d.replaceChildren(
    el("h2", t("Share a result", "مشاركة نتيجة")),
    hint([t("This text goes into the shared project, where ", "يُضاف هذا النص إلى المشروع المشترك، حيث يقرؤه "), b.friend_name ? text(b.friend_name) : t("your friend", "صديقك"), t(" can read it. Change it as you like.", ". عدّله كما تشاء.")]),
    labelled(t("Text to share", "النص المراد مشاركته"), words, t("Look for names, paths and private details before you send it.", "ابحث عن الأسماء والمسارات والتفاصيل الخاصة قبل الإرسال.")),
    actions(button(t("Cancel", "تراجع"), () => d.close()), primary(t("Share", "مشاركة"), async () => {
      if (!words.value.trim()) return words.focus();
      d.close();
      await call("share", b.id, s.id, words.value);
      rpc("project", "sync", b.project).catch(() => {});
    })),
  );
  d.showModal();
  words.focus();
}

/* A draft */
async function boardDraft(root, b) {
  const lines = b.steps.map((s) => ({ ...s, who: s.friend ? "friend" : s.orca && withOrca() ? "orca" : "me", deps: new Set(s.deps), kind: "auto" }));
  let place = b.place?.id ? b.place : null, limit = String(b.limit), name = b.name;
  let orca = null, places = null, open = 0;
  const models = {};
  // The imported project this draft was started from.
  const wants = boardWants;
  boardWants = null;
  const needsOrca = () => lines.some((l) => l.who === "orca");
  const box = cls(el("div"), "bd-draft");
  root.replaceChildren(boardHead(b, pill(t("Draft", "مسودة"), "plain")), box);
  const ask = async (agent) => (models[agent] ??= (await boardCall("models", agent).catch(() => ({}))).models ?? []);
  const reach = async () => {
    if (orca || !needsOrca()) return;
    [orca, places] = await Promise.all([boardCall("orca"), boardCall("places"), THINGS ?? thingsLoad()]);
    if (orca.state !== "ready") return;
    if (!place && wants) place = places.places?.find((p) => slash(p.path) === slash(wants.path)) ?? null;
    if (wants) return;
    if (!place && places.places?.length === 1) place = places.places[0];
  };
  /// Kinlink's proposal for a step: the owner's routing table and what is left of the allowance.
  const propose = async (l) => {
    if (orca?.state !== "ready" || !orca.agents.length) return;
    const v = await boardCall("suggest", l.kind, l.title || "-", JSON.stringify(orca.agents.map((a) => a.id)));
    l.agent = v.agent; l.why = v.why; l.until = v.until; l.found = v.class;
    const known = await ask(v.agent), m = known.find((x) => x.id === v.model);
    l.model = m ? m.id : "";
    l.effort = m && m.efforts.includes(v.effort) ? v.effort : "";
  };
  const data = () => JSON.stringify({
    name: name.trim(), place: needsOrca() && place ? place : { id: "", path: "", name: "" }, limit: +limit,
    steps: lines.map((l) => ({ id: l.id ?? "", title: l.title.trim(), text: l.text.replaceAll("\t", "    ").replaceAll("\r", ""), deps: [...l.deps].sort((x, y) => x - y), friend: l.who === "friend", orca: l.who === "orca", agent: l.who === "orca" ? l.agent ?? "" : "", model: l.who === "orca" ? l.model ?? "" : "", effort: l.who === "orca" ? l.effort ?? "" : "" })),
  });
  const save = async () => {
    const bytes = new TextEncoder();
    const bad = lines.findIndex((l) => !l.title.trim() || !l.text.trim() || (l.who === "orca" && !l.agent) || bytes.encode(l.text).length > 8192
      // Tabs become spaces, and joiners in emoji and Persian are ordinary writing.
      || HIDDEN.test((l.title + l.text).replace(/[\t\r\u200c\u200d\ufe0f]/g, "")));
    if (bad >= 0) {
      open = bad;
      draw();
      say(t(`Step ${bad + 1} needs a title, a text of at most 8,000 letters without hidden characters and, in Orca, an agent.`, `تحتاج الخطوة ${bad + 1} إلى عنوان ونص بلا رموز مخفية ولا يتجاوز الحد، وإلى وكيل إن كانت في Orca.`), true);
      return null;
    }
    const v = await boardCall("save", b.id, data());
    v.steps.forEach((s, i) => (lines[i].id = s.id));
    return v;
  };
  const review = async () => {
    if (!lines.length) return say(t("Add a step first.", "أضف خطوة أولًا."), true);
    if (needsOrca() && !place) return say(t("Choose where the agents work first.", "اختر أولًا أين يعمل الوكلاء."), true);
    const v = await save();
    if (!v) return;
    root.replaceChildren(...[
      boardHead(v, pill(t("Check and approve", "راجع واعتمد"), "warn")),
      hint(v.steps.some((s) => s.orca)
        ? t("Each agent gets exactly the text below, and nothing else from Kinlink. After your approval the steps start by themselves, in this order.", "يتلقى كل وكيل النص أدناه كما هو، ولا شيء غيره من Kinlink. بعد اعتمادك تبدأ الخطوات تلقائيًا بهذا الترتيب.")
        : t("This is the board as it will be.", "هذه هي اللوحة كما ستكون.")),
      ...(v.steps.some((s) => s.orca) ? [facts([t("Workspace in Orca", "مساحة العمل في Orca"), [text(v.place.name || v.place.path), help(ltr(v.place.path))]], [t("At the same time", "في الوقت نفسه"), [t(`${v.limit} at most`, `${v.limit} كحد أقصى`)]]),
        alertLine(t("These agents work with your accounts and can change files in that workspace. Steps that run together share it.", "يعمل هؤلاء الوكلاء بحساباتك ويمكنهم تغيير ملفات مساحة العمل هذه. الخطوات المتزامنة تتشاركها."))] : []),
      cls(el("ol", ...v.steps.map((s, i) => cls(el("li", cls(el("span", s.now === "done" ? icon("check", 18) : nr(i + 1)), "bd-no"), cls(el("div",
        cls(el("div", el("h3", text(s.title)), s.theirs ? pill(t("Has your friend's words", "فيها كلمات صديقك"), "warn") : null), "bd-title"),
        help([...whoLine(s, v), s.deps.length ? [" · ", t("after ", "بعد "), listed(s.deps)] : ""]),
        exactWords(s)), "bd-body")), "bd-step"))), "bd-steps"),
      v.project ? help(t("Your friend sees the state of your steps in the project: taken, in progress, stuck or done. Never the text, the agent or its report.", "يرى صديقك حالة خطواتك في المشروع: محجوزة أو قيد العمل أو متعثرة أو مكتملة، ولا يرى النص ولا الوكيل ولا تقريره.")) : null,
      actions(
        primary(v.steps.some((s) => s.orca) ? t("Approve the board and start", "اعتماد اللوحة والبدء") : t("Approve the board", "اعتماد اللوحة"), async () => { await boardCall("approve", v.id, v.digest); await show(BOARDS_PAGE); }),
        button(t("Back to editing", "العودة إلى التعديل"), () => { root.replaceChildren(boardHead(b, pill(t("Draft", "مسودة"), "plain")), box); draw(); }),
      ),
    ].filter(Boolean));
    root.querySelector("h2")?.scrollIntoView({ block: "nearest" });
  };
  const input = (l, i) => {
    const title = field(t("Title", "العنوان")), words = el("textarea"), more = el("div");
    title.i.value = l.title; title.i.maxLength = 60;
    title.i.oninput = () => (l.title = title.i.value);
    Object.assign(words, { rows: Math.min(14, Math.max(4, l.text.split("\n").length + 1)), maxLength: 8000, dir: "auto", value: l.text });
    words.oninput = () => (l.text = words.value);
    const who = select(t("Who does it?", "من ينفّذها؟"), BD_WHO(), l.who);
    who.i.onchange = () => act(async () => { l.who = who.value; await reach(); if (l.who === "orca" && !l.agent) await propose(l); draw(); });
    if (l.who === "orca" && orca?.state === "ready") {
      const agents = select(t("Agent", "الوكيل"), orca.agents.map((a) => [a.id, a.name, a.name]), l.agent);
      agents.i.onchange = () => act(async () => { l.agent = agents.value; l.model = l.effort = l.why = ""; await ask(l.agent); draw(); });
      const list = models[l.agent] ?? [], m = list.find((x) => x.id === l.model);
      const model = select(t("Model", "النموذج"), [["", "The agent's usual one", "المعتاد لدى الوكيل"], ...list.map((x) => [x.id, x.name || x.id, x.name || x.id])], l.model);
      model.i.onchange = () => { l.model = model.value; l.effort = l.why = ""; draw(); };
      const effort = select(t("Effort", "الجهد"), [["", "Usual", "المعتاد"], ...(m?.efforts ?? []).map((e) => [e, ...({ low: ["Low", "منخفض"], medium: ["Medium", "متوسط"], high: ["High", "عالٍ"], xhigh: ["Very high", "عالٍ جدًا"], max: ["Highest", "الأعلى"], minimal: ["Minimal", "أدنى"], none: ["None", "بلا"] })[e]])], l.effort);
      effort.i.onchange = () => { l.effort = effort.value; l.why = ""; };
      effort.i.disabled = !m?.efforts.length;
      const kind = select(t("Kind of work", "نوع العمل"), [["auto", "Decide for me", "حدّده لي"], ["trivial", "Tiny", "بسيط جدًا"], ["everyday", "Everyday", "يومي"], ["ui", "Screens and design", "واجهات وتصميم"], ["review", "Review", "مراجعة"], ["architecture", "Structure", "بنية"], ["security", "Security", "أمان"]], l.kind);
      kind.i.onchange = () => act(async () => { l.kind = kind.value; await propose(l); draw(); });
      const why = {
        table: t("Kinlink's suggestion, from your routing table. Change it as you like.", "اقتراح Kinlink من جدول التوجيه لديك. غيّره كما تشاء."),
        tight: t("From your routing table. Its allowance is running low.", "من جدول التوجيه لديك، وحصته توشك على النفاد."),
        allowance: t("Your table's first choice has no allowance left, so this is the next one.", "نفدت حصة الخيار الأول في جدولك، فهذا هو التالي."),
        table_missing: t("Your table's first choice isn't in Orca, so this is the next one.", "الخيار الأول في جدولك غير موجود في Orca، فهذا هو التالي."),
      }[l.why];
      more.append(cls(el("div", kind.n, agents.n, model.n, effort.n), "bd-agent"), why ? help(why) : "");
    }
    if (i) {
      const boxes = lines.slice(0, i).map((o, j) => {
        const c = el("input"); c.type = "checkbox"; c.checked = l.deps.has(j);
        c.onchange = () => (c.checked ? l.deps.add(j) : l.deps.delete(j));
        return cls(el("label", c, el("span", nr(j + 1), " ", text(o.title || "…"))), "bd-dep");
      });
      more.append(cls(el("fieldset", el("legend", t("Starts after", "تبدأ بعد")), ...boxes), "bd-deps"));
    }
    const drop = button(t("Remove step", "حذف الخطوة"), () => {
      lines.splice(i, 1);
      for (const o of lines) o.deps = new Set([...o.deps].filter((d) => d !== i).map((d) => (d > i ? d - 1 : d)));
      open = Math.max(0, i - 1);
      draw();
    }, "quiet");
    return [
      l.theirs ? alertLine(t("This text has words of your friend in it. Read it closely before an agent gets it.", "في هذا النص كلمات من صديقك. اقرأه جيدًا قبل أن يصل إلى أي وكيل.")) : null,
      title.n,
      labelled(l.who === "orca" ? t("Exact text for the agent", "النص الذي يصل إلى الوكيل") : t("What to do", "ما المطلوب"), words),
      ...results(l, i, words),
      who.n, more, actions(drop),
    ];
  };
  /// What a friend shared about a step this one waits for. It gets into the text only by this click, and is approved with it.
  const results = (l, i, words) => [...l.deps].filter((d) => lines[d]?.result && !l.text.includes(lines[d].result)).map((d) => cls(el("div",
    el("b", t(`Shared result of step ${d + 1}`, `النتيجة المشاركة للخطوة ${d + 1}`)), cls(el("blockquote", text(lines[d].result)), "bd-said"),
    actions(button(t("Add to my text", "إضافتها إلى نصي"), () => { l.text = words.value = `${l.text}\n\n${lines[d].result}`; l.theirs = true; draw(); }, "", null, "plus"))), "bd-result"));
  function draw() {
    const nameField = field(t("Name of the board", "اسم اللوحة"));
    nameField.i.value = name; nameField.i.maxLength = 60;
    nameField.i.oninput = () => (name = nameField.i.value);
    const nodes = [nameField.n];
    if (needsOrca()) {
      if (!orca) nodes.push(spinner(t("Asking Orca…", "جارٍ سؤال Orca…")));
      else if (orca.state !== "ready") nodes.push(alertLine(ORCA_TROUBLE()[orca.state], button(t("Look again", "تحقق مجددًا"), async () => { orca = null; await reach(); for (const l of lines) if (l.who === "orca" && !l.agent) await propose(l); draw(); }, "quiet")));
      else {
        const list = places?.places ?? [];
        const where = select(t("Workspace in Orca", "مساحة العمل في Orca"), [["", "Choose one", "اختر واحدة"], ...list.map((p) => { const n = `${reveal(knownAs(p.path)?.name || p.name)} (${reveal(p.path)})`; return [p.id, n, n]; })], place?.id ?? "", t("The agents work in this folder.", "يعمل الوكلاء في هذا المجلد."));
        where.i.onchange = () => (place = list.find((p) => p.id === where.value) ?? null);
        const most = select(t("At the same time", "في الوقت نفسه"), ["1", "2", "3", "4"].map((k) => [k, k, k]), limit, t("More at once uses the allowance faster.", "كلما زاد العدد نفدت الحصة أسرع."));
        most.i.onchange = () => (limit = most.value);
        nodes.push(cls(el("div", where.n, most.n), "grid2"));
        if (wants && !list.some((p) => slash(p.path) === slash(wants.path)))
          nodes.push(alertLine(t(["Orca doesn't know “", text(wants.name), "” yet."], ["لا يعرف Orca «", text(wants.name), "» بعد."]), addToOrca(wants, async () => { orca = null; await reach(); draw(); })));
      }
    }
    const list = lines.map((l, i) => {
      const head = el("button", cls(el("span", l.now === "done" ? icon("check", 18) : nr(i + 1)), "bd-no"), cls(el("span", el("b", l.title ? text(l.title) : t("New step", "خطوة جديدة")), help([...whoLine({ ...l, friend: l.who === "friend", orca: l.who === "orca" && l.agent }, b), l.deps.size ? [" · ", t("after ", "بعد "), listed([...l.deps].sort((x, y) => x - y))] : ""])), "bd-row-text"), l.theirs ? pill(t("Friend's words", "كلمات صديقك"), "warn") : null, icon("down", 18));
      head.type = "button";
      head.setAttribute("aria-expanded", String(open === i));
      head.onclick = () => { open = open === i ? -1 : i; draw(); box.querySelectorAll(".bd-edit > button")[i]?.focus(); };
      return cls(el("li", cls(head, "bd-row"), open === i ? cls(el("div", ...(l.now === "done" ? [exactWords(l), help(t("Done. It stays as it is.", "تمت، وتبقى كما هي."))] : input(l, i)).filter(Boolean)), "bd-fields") : null), open === i ? "bd-edit open" : "bd-edit");
    });
    nodes.push(
      cls(el("ol", ...list), "bd-list"),
      actions(button(t("Add a step", "إضافة خطوة"), async () => {
        lines.push({ id: "", title: "", text: "", who: withOrca() ? "orca" : "me", deps: new Set(), kind: "auto" });
        open = lines.length - 1;
        await reach();
        if (lines[open].who === "orca") await propose(lines[open]);
        draw();
        box.querySelector(".bd-fields input")?.focus();
      }, "", null, "plus")),
      cls(actions(primary(t("Check and approve", "المراجعة والاعتماد"), review), button(t("Save draft", "حفظ المسودة"), async () => { if (await save()) say(t("Draft saved", "حُفظت المسودة")); }), deleteBoard(b)), "actions bd-end"),
    );
    box.replaceChildren(...nodes);
  }
  if (lines.length > 1) open = -1;
  draw();
  if (needsOrca()) {
    await reach();
    for (const a of new Set(lines.filter((l) => l.who === "orca" && l.agent).map((l) => l.agent))) await ask(a);
    draw();
  }
}
/// From a project or a majlis: the draft opens at once.
async function openBoard(...draft) {
  await orcaLoad();
  const v = await boardCall("draft", ...draft);
  boardId = v.id;
  await show(BOARDS_PAGE);
}

/* Settings */
async function orcaSettings() {
  await orcaLoad();
  const c = card(t("Orca", "Orca"), { sub: t("Orca runs several AI agents side by side. Kinlink can hand approved steps to them.", "يشغّل Orca عدة وكلاء أذكياء جنبًا إلى جنب، ويستطيع Kinlink تسليمهم الخطوات المعتمدة.") });
  const body = cls(el("div"), "bd-settings");
  c.append(body);
  const draw = async () => {
    const ask = select(t("Do you work with Orca?", "هل تعمل مع Orca؟"), [...(ORCA.works ? [] : [["", "Not answered", "لم تُجب"]]), ["yes", "Yes", "نعم"], ["later", "Not yet", "ليس بعد"], ["no", "No, hide it", "لا، أخفه"]], ORCA.works);
    ask.i.onchange = () => act(async () => { if (!ask.value) return; await orcaAnswer(ask.value); await draw(); say(t("Saved", "تم الحفظ")); });
    body.replaceChildren(ask.n);
    if (ORCA.works === "later") return body.append(orcaExplain());
    if (ORCA.works !== "yes") return;
    const wait = spinner(t("Asking Orca…", "جارٍ سؤال Orca…"));
    body.append(wait);
    const v = await boardCall("orca");
    wait.remove();
    if (v.state !== "ready") body.append(alertLine(ORCA_TROUBLE()[v.state] ?? "", button(t("Look again", "تحقق مجددًا"), draw, "quiet")));
    else body.append(facts([t("Orca", "Orca"), [t("Running", "يعمل"), " · ", ltr(v.version)]], [t("Agents", "الوكلاء"), [v.agents.length ? text(v.agents.map((a) => a.name).join(ar ? "، " : ", ")) : t("None yet", "لا يوجد بعد")]]));
    const tell = toggle(t("Tell friends that I work with Orca", "إخبار الأصدقاء بأنني أعمل مع Orca"), v.tell, [
      t("Friends you set to Friend or Trusted see “Works with Orca” and the kinds of agents", "يرى من تضعهم في مستوى صديق أو موثوق عبارة «يعمل مع Orca» وأنواع الوكلاء"),
      v.tell && v.agents_told?.length ? [": ", ltr(v.agents_told.map(orcaKind).join(", "))] : t(", for example Claude and Codex", "، مثل Claude وCodex"),
      t(". Never names, folders, projects, numbers or usage.", ". ولا يرون أسماء ولا مجلدات ولا مشاريع ولا أعدادًا ولا استهلاكًا."),
    ]);
    tell.i.onchange = () => act(async () => { try { await boardCall("tell", tell.i.checked ? "on" : "off"); } finally { await draw(); } }, ["Orca must be running for this.", "يجب أن يكون Orca مفتوحًا لهذا."]);
    body.append(tell.n, el("h3", t("Kinlink as a tool of your agents", "Kinlink أداةً لوكلائك")), hint(t(
      "Agents in Orca can then search your shelf and prepare messages for you to check. They can't send, pair or approve anything.",
      "عندها يستطيع الوكلاء في Orca البحث في رفّك وتجهيز رسائل تراجعها أنت، ولا يستطيعون إرسال شيء أو الاقتران أو الاعتماد.",
    ), "muted"));
    for (const who of ["claude", "codex"].filter((w) => !v.agents.length || v.agents.some((a) => a.id === w))) body.append(connector(who));
    body.append(el("details", el("summary", t("Other agents", "وكلاء آخرون")), hint(t("Add Kinlink in Orca's MCP settings by hand, with the program and the arguments shown for Claude above.", "أضف Kinlink يدويًا من إعدادات MCP في Orca، بالبرنامج والوسائط الظاهرة أعلاه لدى Claude."))));
  };
  await draw();
  return c;
}
/// One agent program: whether Kinlink is among its tools, the exact change, and the way back.
function connector(who) {
  const box = cls(el("div"), "bd-connect");
  const draw = async (how = "look") => {
    box.replaceChildren(spinner([orcaKind(who), "…"]));
    let v;
    try { v = await boardCall("connect", who, how); } catch { v = { state: "slow" }; }
    if (how === "test") { await draw(); return v.works ? say(t(`Kinlink answered as ${orcaKind(who)} would hear it.`, `ردّ Kinlink كما سيسمعه ${orcaKind(who)}.`)) : say(t("Kinlink didn't answer. Open the Doctor page.", "لم يردّ Kinlink. افتح صفحة الفحص."), true); }
    if (v.ok === false) say(t("That didn't work. Nothing was changed.", "لم تنجح العملية، ولم يتغير شيء."), true);
    const [words, tone] = { ours: [t("Added", "مضاف"), "good"], absent: [t("Not added", "غير مضاف"), ""], other: [t("Another entry", "إدخال آخر"), "warn"], no_agent: [t("Not on this PC", "غير موجود على هذا الجهاز"), ""] }[v.state] ?? [t("No answer", "لا رد"), "warn"];
    box.replaceChildren(
      cls(el("div", el("b", orcaKind(who)), pill(words, tone)), "bd-title"),
      ...(v.state === "absent" ? [
        help([orcaKind(who), t(" keeps this list itself, and Orca starts the same program. This is the exact command:", " يحتفظ بهذه القائمة بنفسه، وOrca يشغّل البرنامج ذاته. هذا هو الأمر كما سيُنفّذ:")]),
        cls(el("pre", text(v.add, true)), "bd-exact"),
        actions(button([t("Add to ", "إضافة إلى "), orcaKind(who)], () => draw("add"), "primary")),
      ] : v.state === "ours" ? [
        help([t("New chats have it. Undo runs ", "تجده المحادثات الجديدة. التراجع ينفّذ "), code(v.remove), "."]),
        actions(button(t("Test it", "اختباره"), () => draw("test")), button(t("Undo", "تراجع"), () => draw("remove"), "quiet", null, "undo")),
      ] : v.state === "other" ? [help(t("There is an entry named kinlink that this Kinlink didn't make. It stays as it is.", "يوجد إدخال باسم kinlink لم يضفه هذا البرنامج، ويبقى كما هو."))]
        : v.state === "slow" ? [actions(button(t("Look again", "تحقق مجددًا"), () => draw(), "quiet"))] : []),
    );
  };
  void draw();
  return box;
}
/// On a friend's card, only when they chose to tell.
const worksLine = (f) => Array.isArray(f.look?.works)
  ? row(icon("workers", 18), el("span", t("Works with Orca", "يعمل مع Orca"), f.look.works.length ? [" · ", ltr(f.look.works.map(orcaKind).join(", "))] : ""))
  : null;

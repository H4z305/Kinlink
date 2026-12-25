// The offline sandbox: presence, reviewed files, boundary approvals and the solo panel.
// Snapshots, diffs and command output are inert text, including bidi controls. The Majlis page reuses these parts.
const BOX = {
  presence: { active: false, left: 0, idle: 10, quiet: 0, away: "", at: 0 },
  files: null, // { count, at } once the owner approves a snapshot
  broken: false, // a failed step closed the guest: roll back or load the files again
  checkpoints: [], // [{ n, step, at }]
  current: 0,
  epoch: 0, // bumps whenever the guest is replaced, so earlier step results stop counting
};
const watchers = new Set(),
  tickers = new Set();
// Redraws when the sandbox state changes or every second. Entries go once their node has left the page.
function watchNode(set, node, fn) {
  set.add({ node, fn, seen: false, born: Date.now() });
  fn();
  return node;
}
function sweep(set) {
  for (const w of set)
    if (w.node.isConnected) {
      w.seen = true;
      w.fn();
    } else if (w.seen || Date.now() - w.born > 10000) set.delete(w);
}
const onBox = (node, fn) => watchNode(watchers, node, fn),
  everySecond = (node, fn) => watchNode(tickers, node, fn),
  boxChanged = () => (sweep(watchers), sweep(tickers));
setInterval(() => sweep(tickers), 1000);

const plural = (n, one, two, few, many) =>
  n === 1 ? one : n === 2 ? two : n >= 3 && n <= 10 ? n + " " + few : n + " " + many;
// Minutes in natural Arabic: nominative after تبقّى, genitive after بعد and منذ.
const minutes = (n, gen = false) =>
  ar
    ? plural(n, "دقيقة واحدة", gen ? "دقيقتين" : "دقيقتان", "دقائق", "دقيقة")
    : n + " min";
const hhmm = (secs) =>
  western(
    new Date(secs * 1000).toLocaleTimeString(ar ? "ar-SA-u-nu-latn-ca-gregory" : "en-GB", {
      hour: "2-digit",
      minute: "2-digit",
    }),
  );
const presenceLeft = () =>
  Math.max(0, BOX.presence.left - Math.floor((Date.now() - BOX.presence.at) / 1000));
const presenceOn = () => BOX.presence.active && presenceLeft() > 0;
function clearBox() {
  BOX.files = null;
  BOX.broken = false;
  BOX.checkpoints = [];
  BOX.current = 0;
  BOX.epoch++;
}
const AWAY = {
  idle: ["Away: idle", "غائب: الجهاز خامل"],
  locked: ["Away: PC locked", "غائب: الجهاز مقفل"],
  gap: ["Away: PC asleep", "غائب: الجهاز في وضع السكون"],
  time: ["Presence time ended", "انتهت مدة الحضور"],
  ended: ["Presence ended", "انتهى الحضور"],
};
async function readPresence() {
  let p;
  try {
    p = await rpc("sandbox", "presence");
  } catch {
    return false;
  }
  if (!p || typeof p !== "object") return false;
  const was = BOX.presence;
  BOX.presence = { ...p, at: Date.now() };
  if (was.active && !p.active) {
    const lost = BOX.files || BOX.checkpoints.length;
    clearBox();
    const why = AWAY[p.away] || AWAY.ended;
    say(
      t(
        why[0] + (lost ? ". The sandbox was cleared. Confirm presence to continue." : "."),
        why[1] + (lost ? ". مُسحت البيئة المعزولة، فأكّد حضورك للمتابعة." : "."),
      ),
      true,
    );
  }
  if (was.active !== p.active || was.away !== p.away || was.idle !== p.idle) boxChanged();
  return true;
}

// Presence: one Windows Hello check opens a lease. Lock, idle or time ends it, and with it the sandbox.
function presenceDialog(extend, suggest = 30) {
  const d = $("dialog");
  const choices = [
    ["15", "15 minutes", "15 دقيقة"],
    ["30", "30 minutes", "30 دقيقة"],
    ["60", "1 hour", "ساعة واحدة"],
    ["120", "2 hours", "ساعتان"],
  ];
  const pick = choices.find(([v]) => Number(v) >= suggest)?.[0] || "120";
  const span = select(t("Stay present for", "مدة الحضور"), choices, pick);
  const phrase = field(
    t(
      ["Only if Windows Hello isn't set up, type ", ltr("I'm at my PC")],
      ["إن لم يكن ", ltr("Windows Hello"), " مُعدًّا فقط، اكتب ", ltr("I'm at my PC")],
    ),
    { dir: "ltr" },
  );
  phrase.i.required = false;
  const error = cls(el("p"), "field-error");
  error.setAttribute("role", "alert");
  const loses = extend && (BOX.files || BOX.checkpoints.length);
  const cancel = button(t("Cancel", "تراجع"), () => d.close());
  const go = button(
    extend
      ? t("Extend with Windows Hello", "التمديد عبر Windows Hello")
      : t("Confirm with Windows Hello", "التأكيد عبر Windows Hello"),
    async () => {
      error.textContent = "";
      try {
        await rpc("sandbox", "start", span.value, phrase.value);
      } catch {
        error.textContent = t(
          "Presence wasn't confirmed. Windows Hello was cancelled or isn't available, or the phrase didn't match.",
          "لم يُؤكَّد الحضور. أُلغي Windows Hello أو لم يكن متاحًا، أو لم تطابق العبارة.",
        );
        throw Object.assign(Error("presence"), { shown: true });
      }
      d.close();
      clearBox();
      BOX.presence = {
        ...BOX.presence,
        active: true,
        away: "",
        left: Number(span.value) * 60,
        at: Date.now(),
      };
      boxChanged();
      await readPresence();
      say(t("You're marked present.", "تم تأكيد حضورك."));
    },
    "primary",
  );
  d.replaceChildren(
    el(
      "h2",
      extend
        ? t("Extend presence", "تمديد الحضور")
        : t("Confirm you're at your PC", "أكّد أنك أمام جهازك"),
    ),
    hint(
      t(
        `Windows Hello checks it's you. Presence lets approved steps run in the sandbox, and ends when you lock the PC, after ${minutes(BOX.presence.idle)} without input, or when the time runs out.`,
        `يتحقق Windows Hello من هويتك. يسمح الحضور بتشغيل الخطوات المعتمدة في البيئة المعزولة، وينتهي عند قفل الجهاز أو بعد ${minutes(BOX.presence.idle, true)} دون نشاط أو عند انتهاء المدة.`,
      ),
    ),
    loses
      ? cls(
          el(
            "div",
            icon("alert", 18),
            hint(
              t(
                "Extending starts a fresh sandbox: the loaded files and checkpoints are cleared. Your spec and its steps stay.",
                "التمديد يبدأ بيئة معزولة جديدة، فتُمسح الملفات المحمّلة ونقاط الحفظ. تبقى خطة العمل وخطواتها.",
              ),
            ),
          ),
          "warn-box",
        )
      : null,
    span.n,
    phrase.n,
    error,
    actions(cancel, go),
  );
  d.showModal();
  cancel.focus();
}
// The pill the owner always sees: "At my PC · 24 min left", "Away: idle" and so on, with Confirm or Extend.
function presenceChip(suggest = () => 30) {
  const label = el("span"),
    tag = pill(label),
    line = help(""),
    confirm = button(t("Confirm presence", "تأكيد الحضور"), () => presenceDialog(false, suggest()), "primary"),
    extend = button(t("Extend", "تمديد"), () => presenceDialog(true, suggest()), "quiet");
  const node = cls(el("div", cls(el("div", tag, confirm, extend), "presence-row"), line), "presence");
  return everySecond(node, () => {
    const p = BOX.presence,
      on = presenceOn(),
      left = presenceLeft(),
      quiet = Math.min(p.quiet + Math.floor((Date.now() - p.at) / 1000), 1e6),
      limit = p.idle * 60;
    confirm.hidden = on;
    extend.hidden = !on;
    node.dataset.state = on ? "on" : p.away ? "away" : "off";
    if (on) {
      const m = Math.max(1, Math.ceil(left / 60));
      tag.className = "pill good";
      label.textContent = t(`At my PC · ${m} min left`, `أمام جهازي · تبقّى ${minutes(m)}`);
      const soon = quiet >= 60 && quiet >= limit / 2;
      line.className = soon ? "help warn-line" : "help";
      const gone = Math.floor(quiet / 60),
        rest = Math.max(1, Math.ceil((limit - quiet) / 60));
      line.textContent = soon
        ? t(
            `No input for ${gone} min · ends in ${rest} min`,
            `لا نشاط منذ ${minutes(gone, true)} · ينتهي بعد ${minutes(rest, true)}`,
          )
        : t(
            `Ends by itself after ${p.idle} min without input`,
            `ينتهي تلقائيًا بعد ${minutes(p.idle, true)} دون نشاط`,
          );
    } else {
      tag.className = "pill" + (p.away ? " warn" : "");
      label.textContent = p.away
        ? t(...(AWAY[p.away] || AWAY.ended))
        : t("Presence not confirmed", "لم تؤكد حضورك");
      line.className = "help";
      line.textContent = t(
        "Needed before anything runs in the sandbox.",
        "مطلوب قبل تشغيل أي شيء في البيئة المعزولة.",
      );
    }
  });
}

// A reviewed text snapshot becomes the guest's files. Every load replaces the guest and its checkpoints.
function describeChange(c) {
  const was = c["-"],
    now = c["+"];
  const kind = !was && now ? ["New", "جديد"] : was && !now ? ["Removed", "محذوف"] : ["Changed", "معدّل"];
  const body = now?.text ?? "";
  return el(
    "li",
    cls(
      el(
        "div",
        code(c.path ?? ""),
        pill(t(...kind), "plain"),
        c.entry
          ? pill(t("Config, script or hook: read it", "إعدادات أو سكربت أو خطاف: اقرأه"), "warn")
          : null,
        now?.executable ? pill(t("Executable", "قابل للتنفيذ"), "warn") : null,
      ),
      "diff-head",
    ),
    body ? el("details", el("summary", t("Show text", "إظهار النص")), el("pre", text(body, true))) : null,
  );
}
function filesLoader(onDone, approvedTree) {
  const area = el("textarea");
  area.dir = "ltr";
  area.rows = 5;
  if (approvedTree) {
    area.readOnly = true;
    area.value = JSON.stringify(approvedTree, null, 2);
  }
  area.maxLength = 262144;
  area.spellcheck = false;
  area.placeholder = '{"README.md":{"text":"hello"}}';
  const review = el("div"),
    form = labelled(
      t("Project snapshot (JSON)", "لقطة المشروع (JSON)"),
      area,
      t(
        "Paste the text snapshot of the shared project, up to 256 KB and 512 files. Loading replaces the sandbox, its work and its checkpoints.",
        "الصق اللقطة النصية للمشروع المشترك، حتى 256 كيلوبايت و512 ملفًا. التحميل يستبدل البيئة المعزولة وعملها ونقاط حفظها.",
      ),
    );
  const node = cls(el("div"), "box-loader");
  node.hidden = true;
  const close = () => {
    node.hidden = true;
    review.replaceChildren();
    onDone?.();
  };
  const read = button(
    t("Review files", "مراجعة الملفات"),
    async () => {
      review.replaceChildren();
      const data = await rpc("sandbox", "pull", area.value);
      const token = data.review,
        changes = Array.isArray(data.changes) ? data.changes : [];
      let count = 0;
      try {
        count = Object.keys(JSON.parse(area.value)).length;
      } catch {}
      const approve = button(
        t("Approve these files", "اعتماد هذه الملفات"),
        async () => {
          await rpc("sandbox", "approve", token);
          clearBox();
          BOX.files = { count, at: Date.now() / 1000 };
          area.value = "";
          close();
          boxChanged();
          say(t("Files loaded into the sandbox.", "حُمّلت الملفات في البيئة المعزولة."));
        },
        "primary",
        [
          "Couldn't approve these files. Presence may have ended, or WSL2 isn't ready: check Doctor.",
          "تعذّر اعتماد هذه الملفات. ربما انتهى الحضور أو أن WSL2 غير جاهز، فراجع صفحة الفحص.",
        ],
      );
      review.replaceChildren(
        ...[
        el(
          "h3",
          changes.length
            ? t(
                `${changes.length} ${changes.length === 1 ? "change" : "changes"} to review`,
                `${plural(changes.length, "تغيير واحد", "تغييران", "تغييرات", "تغييرًا")} للمراجعة`,
              )
            : t("No changes since the files you last approved", "لا تغييرات منذ آخر ملفات اعتمدتها"),
        ),
        changes.length ? cls(el("ul", changes.map(describeChange)), "diff") : null,
        el("details", el("summary", t("Exact data", "البيانات كما هي")), preview(changes)),
        actions(approve, button(t("Cancel", "تراجع"), () => review.replaceChildren())),
        ].filter(Boolean),
      );
      approve.focus();
    },
    "",
    [
      "Couldn't read the snapshot. Paste the JSON exactly, and confirm presence first.",
      "تعذّرت قراءة اللقطة. الصق JSON كما هو، وأكّد حضورك أولًا.",
    ],
  );
  node.append(form, actions(read, button(t("Close", "إغلاق"), close)), review);
  return { node, open: () => ((node.hidden = false), area.focus()) };
}
// Steps 1 and 2 of every sandbox: presence, then files. Updated in place so focus stays put.
function boxReady(solo) {
  const row = (title) => {
    const mark = cls(el("span"), "box-mark"),
      note = help(""),
      tools = cls(el("div"), "box-tools");
    return { li: el("li", mark, el("div", el("b", title), note, tools)), note, tools };
  };
  const one = row(t("Confirm you're at your PC", "أكّد أنك أمام جهازك")),
    two = row(t("Load the project files", "حمّل ملفات المشروع"));
  if (solo) one.tools.append(presenceChip());
  const loader = filesLoader(() => load.focus());
  const load = button(t("Load files", "تحميل الملفات"), () => loader.open(), "", null, "file");
  two.tools.append(load);
  const list = cls(el("ol", one.li, two.li), "box-ready");
  const node = el("div", list, loader.node);
  return onBox(node, () => {
    const on = presenceOn(),
      f = BOX.files;
    one.li.className = on ? "done" : "";
    if (!solo)
      one.note.textContent = on
        ? t("Confirmed. See the pill at the top.", "تم التأكيد. راجع الشارة في الأعلى.")
        : t("Use Confirm presence at the top of the page.", "استخدم «تأكيد الحضور» أعلى الصفحة.");
    two.li.className = f && !BOX.broken ? "done" : BOX.broken ? "warn" : "";
    two.note.textContent = BOX.broken
      ? t(
          "A step failed and the sandbox closed. Roll back to a checkpoint or load the files again.",
          "فشلت خطوة فأُغلقت البيئة المعزولة. ارجع إلى نقطة حفظ أو حمّل الملفات من جديد.",
        )
      : f
        ? t(
            `${f.count} ${f.count === 1 ? "file" : "files"} loaded at ${hhmm(f.at)}.`,
            `حُمّل ${plural(f.count, "ملف واحد", "ملفان", "ملفات", "ملفًا")} الساعة ${hhmm(f.at)}.`,
          )
        : on
          ? t("Nothing loaded yet.", "لم يُحمَّل شيء بعد.")
          : t("Available once you're marked present.", "متاح بعد تأكيد حضورك.");
    load.disabled = !on;
    load.lastChild.textContent = f ? t("Load again", "تحميل من جديد") : t("Load files", "تحميل الملفات");
  });
}

// Boundary approvals. Each preview is single-use; nothing crosses until the owner approves it here.
function approval(title, body, approveLabel, onApprove, onDismiss, err) {
  const yes = button(approveLabel, onApprove, "primary", err),
    no = button(t("Cancel", "تراجع"), onDismiss);
  const node = cls(el("div", el("h3", ...[].concat(title)), ...body, actions(yes, no)), "boundary");
  return { node, yes };
}
function copyOutBlock() {
  const path = field(t("File inside the sandbox", "ملف داخل البيئة المعزولة"), {
    dir: "ltr",
    placeholder: "notes/summary.md",
  });
  path.i.required = false;
  const slot = el("div");
  const go = button(
    t("Preview the copy", "معاينة النسخة"),
    async () => {
      const data = await rpc("sandbox", "copy", path.value);
      const a = approval(
        t("Create this file in your workspace?", "إنشاء هذا الملف في مساحة عملك؟"),
        [
          hint(
            t(
              "Kinlink writes a new text file with a random name. It never overwrites or deletes anything.",
              "ينشئ Kinlink ملفًا نصيًا جديدًا باسم عشوائي، ولا يستبدل أي ملف أو يحذفه.",
            ),
          ),
          el("div", cls(el("span", t("Destination", "الوجهة")), "muted"), " ", code(String(data.destination ?? ""))),
          el("pre", text(String(data["+"] ?? ""), true)),
        ],
        t("Create this file once", "إنشاء الملف مرة واحدة"),
        async () => {
          await rpc("sandbox", "export", data.approve);
          path.i.value = "";
          slot.replaceChildren(hint(t("File created in your workspace.", "أُنشئ الملف في مساحة عملك."), "ok-note"));
        },
        () => slot.replaceChildren(),
        [
          "Couldn't create the file. Check the workspace folder on the Workspace page.",
          "تعذّر إنشاء الملف. تحقق من مجلد مساحة العمل في صفحتها.",
        ],
      );
      slot.replaceChildren(a.node);
      a.yes.focus();
    },
    "",
    [
      "Couldn't preview that file. Check the path inside the sandbox and that you're present.",
      "تعذّرت معاينة الملف. تحقق من مساره داخل البيئة وأنك حاضر.",
    ],
  );
  return cls(el("div", cls(el("div", path.n, go), "row end"), slot), "copy-out");
}
const EFFECT = {
  push: ["Push to ", "رفع إلى "],
  "create-pr": ["Open a pull request on ", "فتح طلب دمج في "],
  credential: ["Use a credential for ", "استخدام بيانات دخول لـ "],
  egress: ["Send data to ", "إرسال بيانات إلى "],
  "external-delete": ["Delete outside the sandbox: ", "حذف خارج البيئة المعزولة: "],
};
// Shows a pending outside action inline. Returns false when nothing is waiting.
async function effectInline(slot, quietly = false) {
  let data;
  try {
    data = await rpc("sandbox", "effect");
  } catch {
    if (!quietly) slot.replaceChildren(hint(t("Nothing is waiting for approval.", "لا شيء بانتظار الموافقة."), "muted"));
    return false;
  }
  const a = data.action || {},
    target = a.destination ?? a.path ?? "";
  const done = (msg) => slot.replaceChildren(hint(msg, "muted"));
  const box = approval(
    [t(...(EFFECT[a.kind] || ["Outside action: ", "إجراء خارجي: "])), text(String(target))],
    [
      hint(
        t(
          "The sandbox asks to reach outside. Nothing leaves unless you approve, and the approval works once.",
          "تطلب البيئة المعزولة الوصول إلى الخارج. لا يخرج شيء دون موافقتك، والموافقة صالحة لمرة واحدة.",
        ),
      ),
      el("details", el("summary", t("Exact request", "الطلب كما هو")), preview(a)),
    ],
    t("Approve once", "موافقة لمرة واحدة"),
    async () => {
      await rpc("sandbox", "allow", data.approve);
      done(t("Approved once.", "تمت الموافقة لمرة واحدة."));
    },
    () => {},
    ["That request expired. Check again.", "انتهت صلاحية هذا الطلب. تحقق مجددًا."],
  );
  const deny = button(
    t("Deny", "رفض"),
    async () => {
      await rpc("sandbox", "deny", data.approve);
      done(t("Denied. Nothing left the sandbox.", "رُفض الطلب، ولم يخرج شيء من البيئة المعزولة."));
    },
    "danger",
    ["That request expired. Check again.", "انتهت صلاحية هذا الطلب. تحقق مجددًا."],
  );
  box.node.querySelector(".actions").replaceChildren(box.yes, deny);
  box.node.classList.add("alert");
  slot.replaceChildren(box.node);
  return true;
}

// The sandbox on its own, without a majlis: open a shared project's files offline and run your own commands.
function sandboxPanel() {
  const cmd = field(t("Command", "الأمر"), { dir: "ltr", placeholder: "ls" });
  const output = el("div"),
    effect = el("div");
  const denied = [
    "Sandbox action blocked. Check presence, the loaded files and WSL2 in Doctor.",
    "رُفض الإجراء. تحقق من الحضور والملفات المحمّلة وحالة WSL2 في صفحة الفحص.",
  ];
  const run = button(
    t("Run in sandbox", "تشغيل في البيئة"),
    async () => {
      output.replaceChildren(spinner(t("Running in the sandbox…", "جارٍ التشغيل في البيئة…")));
      try {
        output.replaceChildren(el("pre", text(String(await rpc("sandbox", "run", cmd.value)), true)));
      } catch (e) {
        output.replaceChildren();
        throw e;
      }
    },
    "",
    denied,
    "play",
  );
  // Stop stays available even when a command is busy.
  const stop = el("button", icon("close", 18), t("End and destroy", "إنهاء وحذف"));
  stop.type = "button";
  stop.className = "btn danger";
  stop.onclick = async () => {
    try {
      await rpc("sandbox", "destroy");
      clearBox();
      BOX.presence = { ...BOX.presence, active: false, away: "ended" };
      boxChanged();
      output.replaceChildren();
      say(t("Sandbox ended and destroyed.", "أُنهيت البيئة المعزولة وحُذفت."));
    } catch {
      fail(denied);
    }
  };
  const keepIt = button(
    t("End and keep for review", "إنهاء واحتفاظ للمراجعة"),
    async () => {
      const name = await rpc("sandbox", "keep");
      clearBox();
      BOX.presence = { ...BOX.presence, active: false, away: "ended" };
      boxChanged();
      say(
        name
          ? [t("Stopped and kept as ", "أُوقفت واحتُفظ بها باسم "), code(String(name))]
          : t("Sandbox ended.", "انتهت البيئة المعزولة."),
      );
    },
    "",
    denied,
  );
  const tools = el(
    "div",
    cls(el("div", cmd.n, run), "row end"),
    output,
    el("h3", t("Bring results out", "إخراج النتائج")),
    copyOutBlock(),
    actions(
      button(t("Check for an outside action", "التحقق من طلب خارجي"), () => effectInline(effect), "", denied),
    ),
    effect,
  );
  // What needs an open sandbox isn't there before one is.
  const own = cls(el("div", el("b", t("Run your own commands", "شغّل أوامرك")), tools), "box-step"), ends = actions(stop, keepIt);
  const node = card(
    t("Sandbox", "البيئة المعزولة"),
    {
      tag: cls(el("span", icon("box", 20)), "card-icon"),
      sub: t(
        "Open a shared project's files in a sealed box on this PC: no network, no credentials, and nothing leaves without your approval. Works with or without a majlis.",
        "افتح ملفات مشروع مشترك في بيئة مغلقة على جهازك: بلا شبكة ولا بيانات دخول، ولا يخرج شيء دون موافقتك. تعمل مع مجلس أو دونه.",
      ),
      tone: "sandbox",
    },
    boxReady(true),
    own,
    ends,
  );
  return onBox(node, () => {
    const ready = presenceOn() && BOX.files && !BOX.broken;
    run.disabled = own.hidden = !ready;
    // An open one can always be ended, also when its files are broken or a command hangs.
    ends.hidden = !presenceOn() && !BOX.files;
  });
}

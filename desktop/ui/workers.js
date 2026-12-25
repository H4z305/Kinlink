// Workers: local agents the owner starts from this window. The only source of an ordinary run
// is the composer below. A Majlis dispatch carries a review token, never a command or a peer card.
// Agent text goes through text(). Anything the owner approves is shown exactly, in a
// left-to-right block, with hidden characters escaped by code point.
const work = (...args) => rpc("workers", ...args);
const WORKERS_PAGE = 10;
// Kept for this window session: the open worker, answers sent from here and the unfinished
// form. The trust tick and attachments are never kept.
const WK = { open: null, answers: {}, form: {} };
const ANSWER_LIMIT = 120000;

const WE = {
  start: [
    "Couldn't start the worker. Check that the folder exists and the agent is still installed, then try again.",
    "تعذّر تشغيل العامل. تأكد من وجود المجلد ومن أن الوكيل ما زال مثبتًا، ثم حاول مجددًا.",
  ],
  answer: [
    "That request is no longer waiting. After two minutes Kinlink denies it by itself.",
    "لم يعد هذا الطلب بانتظارك، إذ يرفضه Kinlink تلقائيًا بعد دقيقتين.",
  ],
  stop: [
    "Couldn't stop it. It may have ended already; refresh to check.",
    "تعذّر الإيقاف، وربما انتهى بالفعل. حدّث الصفحة للتأكد.",
  ],
  send: [
    "Couldn't send that line. The terminal may have ended.",
    "تعذّر إرسال السطر، وربما انتهت الطرفية.",
  ],
  pick: [
    "Couldn't open the folder picker. Type the folder's full path instead.",
    "تعذّر فتح نافذة اختيار المجلد. اكتب المسار الكامل للمجلد بدلًا من ذلك.",
  ],
};

const NAMES = {
  codex: "Codex",
  "codex-acp": "Codex",
  claude: "Claude",
  "claude-agent-acp": "Claude",
  gemini: "Gemini",
  aider: "Aider",
  opencode: "OpenCode",
};
const baseName = (p) =>
  String(p ?? "")
    .split(/[\\/]/)
    .filter(Boolean)
    .pop() || String(p ?? "");
function agentName(a) {
  if (a.name) return a.name;
  const s = baseName(a.cli).replace(/\.exe$/i, "");
  return NAMES[s.toLowerCase()] || s;
}
const KIND = {
  ACP: ["ACP", "ACP"],
  Claude: ["Native", "مباشر"],
  PTY: ["Terminal", "طرفية"],
  Codex: ["Native", "مباشر"],
  Local: ["On this PC", "على هذا الجهاز"],
};
const KIND_LONG = {
  ACP: ["Asks you before it changes anything", "يسألك قبل أي تغيير"],
  Claude: ["Asks you before every tool", "يسألك قبل كل أداة"],
  Codex: ["Asks you before it changes anything", "يسألك قبل أي تغيير"],
  Local: ["Answers and drafts, no tools", "إجابات ومسودات بلا أدوات"],
  PTY: ["Its own terminal, asks nothing here", "طرفيته الخاصة، ولا يسأل هنا"],
};
const KIND_NOTE = {
  ACP: [
    "It reads and searches files without asking. Before it changes a file, runs a program or goes online it is meant to ask, and Kinlink shows you the question. It decides by its own settings when to ask. If it does such a thing without a question, Kinlink stops it right after and tells you, but that one thing has then happened. Your account and billing apply.",
    "يقرأ الملفات ويبحث فيها دون سؤال. وقبل تغيير ملف أو تشغيل برنامج أو استخدام الإنترنت يُفترض أن يسأل، فيعرض لك Kinlink السؤال. وهو يقرر حسب إعداداته متى يسأل. وإن فعل شيئًا من ذلك دون سؤال أوقفه Kinlink بعده مباشرة وأخبرك، لكن ذلك الشيء يكون قد حدث. يُستخدم حسابك وقد تُطبَّق رسوم.",
  ],
  Codex: [
    "Codex looks around without asking, in a sandbox that can't write. It asks you here before every change to a file and before any other command. If one of the MCP tools in your own Codex settings starts, Kinlink stops the worker, because Codex may not ask about those. Your account and billing apply.",
    "يتصفح Codex الملفات دون سؤال داخل بيئة لا تستطيع الكتابة. ويسألك هنا قبل كل تغيير في ملف وقبل أي أمر آخر. وإن بدأت إحدى أدوات MCP في إعدادات Codex الخاصة بك أوقف Kinlink العامل، لأن Codex قد لا يسأل عنها. يُستخدم حسابك وقد تُطبَّق رسوم.",
  ],
  Local: [
    "It answers from a model on this PC. Nothing leaves this PC, and it gets no tools, files or folder. Smaller models are often wrong, so read the answer before you use it.",
    "يجيب من نموذج على هذا الجهاز. لا يخرج شيء من الجهاز، ولا يحصل على أدوات أو ملفات أو مجلد. تخطئ النماذج الصغيرة كثيرًا، فاقرأ الإجابة قبل استخدامها.",
  ],
  Claude: [
    "Kinlink asks you before each tool Claude wants to use, reading files included. For this, your own Claude settings, hooks and MCP servers are left out. Your sign-in stays, unless it is kept in those settings. If a rule of your organisation lets a tool run unasked, Kinlink stops the worker right after it. Up to 5 turns with a $1 budget setting; actual spend can go over it.",
    "يسألك Kinlink قبل كل أداة يريد Claude استخدامها، ومنها قراءة الملفات. ولهذا لا تُستخدم إعدادات Claude الخاصة بك ولا خطافاته ولا خوادم MCP لديك. ويبقى تسجيل دخولك ما لم يكن محفوظًا في تلك الإعدادات. وإن سمحت قاعدة من مؤسستك بتشغيل أداة دون سؤال أوقف Kinlink العامل بعدها مباشرة. حتى 5 جولات وميزانية دولار واحد، وقد تتجاوز التكلفة الفعلية هذا الحد.",
  ],
  PTY: [
    "Text in, text out. Kinlink never asks you about anything it does. It follows its own settings and acts as you.",
    "نص يدخل ونص يخرج. لا يسألك Kinlink عن أي شيء يفعله هذا البرنامج، فهو يتبع إعداداته ويعمل باسمك.",
  ],
};
const kindName = (k) => t(...(KIND[k] || [k, k]));
const STATES = {
  waiting: ["Waiting for you", "بانتظارك", "warn"],
  running: ["Running", "قيد التشغيل", "good"],
  finished: ["Finished", "اكتمل", ""],
  stopped: ["Stopped", "أُوقف", ""],
  failed: ["Failed", "تعذّر", "bad"],
};
const phase = (w) =>
  w.status === "running" ? (w.pending ? "waiting" : "running") : w.status;
function statePill(w) {
  const [en, a, tone] = STATES[phase(w)] || [w.status, w.status, ""];
  return pill(t(en, a), tone);
}
const clockAt = (ms) => (ms ? hhmm(ms / 1000) : "");
const wkStamp = (ms) => (ms ? cls(el("time", clockAt(ms)), "wk-time") : null);

// Exact display: hidden characters and non-ASCII digits become their codes. The list is in kit.js.
const INVISIBLE = { test: (s) => String(s).split(/[\n\t]/).some((x) => HIDDEN.test(x)) };
const plain = revealLines;
function exactBlock(s, c) {
  const n = cls(el("div", plain(s)), c);
  n.dir = "ltr";
  return n;
}
const exactCode = (s) => el("code", ltr(plain(s)));

/* What an agent asks for, in words */
const str = (v) =>
  typeof v === "string"
    ? v
    : Array.isArray(v) && v.length && v.every((x) => typeof x === "string")
      ? v.join(" ")
      : "";
const obj = (v) => (v && typeof v === "object" && !Array.isArray(v) ? v : {});
const DELETES =
  /(^|[^\w-])(rm|rmdir|rd|del|erase|Remove-Item|shred|format)(?![\w-])|git\s+(reset\s+--hard|clean)/i;
const NETWORK =
  /(^|[^\w-])(curl|wget|Invoke-WebRequest|Invoke-RestMethod|iwr|irm|ssh|scp)(?![\w-])|git\s+(push|pull|fetch|clone)|npm\s+(i|install|publish)(?![\w-])|pip\s+install/i;
const SHELLS = ["bash", "shell", "powershell", "exec", "execute", "localshell", "terminal"];
const EDITS = ["write", "create", "edit", "multiedit", "notebookedit", "strreplace", "applypatch", "patch"];
const UNKNOWN_TOOL = [
  "Kinlink can't tell what this tool does. Check the details.",
  "لا يعرف Kinlink ما تفعله هذه الأداة، فراجع التفاصيل.",
];
// Relative paths start in the working folder. Anything with .. or another root is outside it.
function inside(path, root) {
  const norm = (x) =>
    String(x).replace(/\//g, "\\").replace(/\\+$/, "").toLowerCase();
  const p = norm(path);
  if (/(^|\\)\.\.(\\|$)/.test(p)) return false;
  if (!/^([a-z]:|\\)/.test(p)) return true;
  const r = norm(root || "");
  return !!r && (p === r || p.startsWith(r + "\\"));
}
function changes(input, diffs) {
  const pairs = diffs.length
    ? diffs.map((x) => [str(x.oldText), str(x.newText)])
    : "old_string" in input || "new_string" in input
      ? [[str(input.old_string), str(input.new_string)]]
      : Array.isArray(input.edits)
        ? input.edits.map((e) => [str(obj(e).old_string), str(obj(e).new_string)])
        : typeof input.content === "string"
          ? [["", input.content]]
          : typeof input.new_source === "string"
            ? [["", input.new_source]]
            : [];
  return pairs.length ? pairs : null;
}
// ACP sends a tool call (title, kind, rawInput, locations, content); Claude sends tool_name and input.
function describe(raw, root) {
  const p = obj(raw),
    input = obj(p.input ?? p.rawInput),
    tool = str(p.tool_name) || str(p.title) || str(p.kind),
    key = tool.toLowerCase().replace(/[\s_-]/g, ""),
    kind = str(p.kind).toLowerCase(),
    diffs = (Array.isArray(p.content) ? p.content : [])
      .map(obj)
      .filter((c) => c.type === "diff"),
    loc = obj(Array.isArray(p.locations) ? p.locations[0] : null),
    path =
      str(input.file_path) ||
      str(input.path) ||
      str(input.notebook_path) ||
      str(loc.path) ||
      str(diffs[0]?.path),
    command = str(input.command) || str(input.cmd),
    d = { tool, risk: "medium", file: false, target: "" };
  if (command || kind === "execute" || SHELLS.includes(key))
    Object.assign(d, {
      verb: ["run a command", "تشغيل أمر"],
      target: command,
      risk: "high",
      note: str(input.description),
      why: DELETES.test(command)
        ? ["This command can delete files.", "قد يحذف هذا الأمر ملفات."]
        : NETWORK.test(command)
          ? ["This command reaches the internet.", "يتصل هذا الأمر بالإنترنت."]
          : [
              "A command can do anything your Windows account can.",
              "يستطيع الأمر فعل أي شيء يتيحه حساب ويندوز الخاص بك.",
            ],
    });
  else if (kind === "delete" || /^(delete|remove)/.test(key))
    Object.assign(d, {
      verb: ["delete a file", "حذف ملف"],
      target: path,
      risk: "high",
      file: true,
      why: ["Deleted files may not come back.", "قد لا تعود الملفات المحذوفة."],
    });
  else if (kind === "move" || key === "move" || key === "rename")
    Object.assign(d, {
      verb: ["move a file", "نقل ملف"],
      target: path,
      to: str(input.destination) || str(input.new_path) || str(input.to),
      file: true,
      why: ["Moves or renames a file.", "ينقل ملفًا أو يغيّر اسمه."],
    });
  else if (kind === "edit" || EDITS.includes(key) || diffs.length) {
    const fresh =
      key === "write" ||
      key === "create" ||
      (diffs.length > 0 && diffs.every((x) => x.oldText == null));
    Object.assign(d, {
      verb: fresh ? ["write a file", "كتابة ملف"] : ["edit a file", "تعديل ملف"],
      target: path,
      file: true,
      diff: changes(input, diffs),
      why: ["Changes a file in your working folder.", "يغيّر ملفًا في مجلد العمل."],
    });
  } else if (kind === "read" || key === "read" || key === "view")
    Object.assign(d, {
      verb: ["read a file", "قراءة ملف"],
      target: path,
      risk: "low",
      file: true,
      why: ["Reads only. Nothing changes.", "قراءة فقط دون أي تغيير."],
    });
  else if (key === "websearch")
    Object.assign(d, {
      verb: ["search the web", "البحث في الويب"],
      target: str(input.query),
      why: ["The search words leave this PC.", "تخرج كلمات البحث من جهازك."],
    });
  else if (kind === "fetch" || key === "webfetch" || key === "fetch")
    Object.assign(d, {
      verb: ["open a web address", "فتح عنوان ويب"],
      target: str(input.url),
      why: ["Contacts a site outside this PC.", "يتصل بموقع خارج جهازك."],
    });
  else if (kind === "search" || ["glob", "grep", "ls", "search", "find"].includes(key)) {
    const words = str(input.pattern) || str(input.query);
    Object.assign(d, {
      verb: ["search your files", "البحث في ملفاتك"],
      target: words || path,
      where: words ? path : "",
      file: !words,
      risk: "low",
      why: ["Looks through files. Nothing changes.", "يبحث في الملفات دون أي تغيير."],
    });
  } else
    Object.assign(d, {
      verb: path ? ["work on a file", "التعامل مع ملف"] : ["use a tool", "استخدام أداة"],
      target: path,
      file: !!path,
      why: UNKNOWN_TOOL,
    });
  for (const s of [d.file ? d.target : "", d.to, d.where].filter(Boolean))
    if (!inside(s, root)) {
      d.risk = d.risk === "low" ? "medium" : "high";
      d.why = ["Outside the working folder you chose.", "خارج مجلد العمل الذي اخترته."];
      break;
    }
  if ([d.target, d.to, d.where].some((s) => s && INVISIBLE.test(s))) {
    d.risk = "high";
    d.why = [
      "Contains hidden characters, shown here as \\u codes.",
      "يحتوي على محارف مخفية تظهر هنا بصيغة \\u.",
    ];
  }
  return d;
}
function diffView(pairs) {
  const out = [],
    LIMIT = 80;
  let hidden = 0;
  const push = (sign, line, c) =>
    out.length < LIMIT
      ? out.push(cls(el("span", sign + " " + plain(line)), c))
      : hidden++;
  for (const [a, b] of pairs) {
    const x = a ? a.replace(/\r\n?/g, "\n").split("\n") : [],
      y = b ? b.replace(/\r\n?/g, "\n").split("\n") : [];
    let s = 0,
      e = 0;
    while (s < x.length && s < y.length && x[s] === y[s]) s++;
    while (
      e < x.length - s &&
      e < y.length - s &&
      x[x.length - 1 - e] === y[y.length - 1 - e]
    )
      e++;
    if (out.length) push(" ", "…", "gap");
    x.slice(Math.max(0, s - 2), s).forEach((l) => push(" ", l, "ctx"));
    x.slice(s, x.length - e).forEach((l) => push("-", l, "del"));
    y.slice(s, y.length - e).forEach((l) => push("+", l, "add"));
    y.slice(y.length - e, y.length - e + 2).forEach((l) => push(" ", l, "ctx"));
  }
  const pre = cls(el("pre", out), "wk-diff");
  pre.dir = "ltr";
  pre.setAttribute("aria-label", t("Changes", "التغييرات"));
  return el(
    "div",
    pre,
    hidden
      ? help(
          t(
            `${hidden} more lines aren't shown. Open Details for everything.`,
            `عدد الأسطر غير المعروضة: ${hidden}. افتح «التفاصيل» لرؤية الكل.`,
          ),
        )
      : null,
  );
}

/* Transcript */
function prose(s) {
  return s.split(/```/).map((part, i) => {
    if (!(i % 2)) return el("span", text(part));
    const n = el("pre", escapeHidden(part.replace(/^[\w+.-]*\n/, "")));
    n.dir = "ltr";
    return n;
  });
}
// Display only: the terminal's colour and cursor codes are dropped, the bytes are not changed.
const cleanTerminal = (s) =>
  plain(
    s
      .replace(/\x1b\[[0-?]*[ -/]*[@-~]|\x1b\][^\x07\x1b]*(\x07|\x1b\\)|\x1b[@-Z\\-_]/g, "")
      .replace(/\r\n?/g, "\n"),
  );
function message(mine, body, at, who, extra) {
  return cls(
    el(
      "div",
      cls(el("div", body), "wk-bubble"),
      cls(el("div", who, at ? " · " : null, wkStamp(at), extra), "wk-meta"),
    ),
    "wk-msg" + (mine ? " mine" : ""),
  );
}
function line(ico, content, at, tone = "", tail = null) {
  return cls(
    el("div", icon(ico, 16), el("span", content), tail, wkStamp(at)),
    ("wk-row " + tone).trim(),
  );
}
const quiet = (s) => cls(el("p", s), "wk-quiet");
const kib = (bytes) => Math.max(1, Math.round(bytes / 1024)) + " KiB";
function figure(url, at, name) {
  const img = picture(url, t(`Image from ${name}`, `صورة من ${name}`)),
    size = cls(el("span"), "wk-dim");
  img.onload = () => {
    img.width = img.naturalWidth;
    img.height = img.naturalHeight;
    size.replaceChildren(ltr(`PNG · ${img.naturalWidth} × ${img.naturalHeight} px · ${kib((url.length * 3) / 4)}`));
  };
  return cls(
    el("figure", img, el("figcaption", t(`Image from ${name}`, `صورة من ${name}`), size, wkStamp(at))),
    "wk-figure",
  );
}
function fileCard(e) {
  return cls(
    el(
      "div",
      cls(el("span", icon("file", 20)), "wk-file-mark"),
      el(
        "div",
        el("strong", text(e.file)),
        help(
          t(
            "Listed only. Kinlink doesn't open or download files.",
            "للعرض فقط، فلا يفتح Kinlink الملفات ولا ينزّلها.",
          ),
        ),
      ),
      code(e.mime),
      wkStamp(e.at),
    ),
    "wk-file",
  );
}
const shortTarget = (s) => (s.length > 72 ? s.slice(0, 70) + "…" : s);
function askLine(w, e) {
  const open = e.key === w.pending && w.status === "running",
    sent = WK.answers[e.key],
    d = e.permission ? describe(e.permission, w.root) : null;
  const outcome = open
    ? STATES.waiting
    : sent === "once"
      ? ["Allowed once", "سُمح به مرة واحدة", "good"]
      : sent === ""
        ? d
          ? ["Denied", "رُفض", ""]
          : ["Declined", "رُفض", ""]
        : sent
          ? [`Answered ${sent}`, `الإجابة: ${sent}`, "good"]
          : e.at && Date.now() - e.at >= ANSWER_LIMIT
            ? ["Timed out, so denied", "انتهت المهلة فرُفض", ""]
            : ["No longer waiting", "لم يعد بانتظارك", ""];
  return line(
    d ? "alert" : "question",
    d
      ? [
          t(`Asked to ${d.verb[0]}`, `طلب ${d.verb[1]}`),
          d.target ? [" ", exactCode(shortTarget(d.target))] : null,
        ]
      : t("Asked which output format to use", "سأل عن صيغة الإخراج"),
    e.at,
    "ask",
    pill(western(t(outcome[0], outcome[1])), outcome[2]),
  );
}
function transcript(w) {
  const name = agentName(w.agent),
    kind = w.agent.kind,
    nodes = [];
  if (w.dropped)
    nodes.push(
      quiet(
        t(
          "Earlier output was trimmed. Kinlink keeps the latest 256 events.",
          "اقتُطعت مخرجات أقدم، إذ يحتفظ Kinlink بآخر 256 حدثًا.",
        ),
      ),
    );
  if (w.prompt)
    nodes.push(
      message(
        true,
        el("span", text(w.prompt)),
        w.started,
        t("You", "أنت"),
        w.image ? [" · ", t("1 image attached", "صورة مرفقة")] : null,
      ),
    );
  const chunks = [];
  for (const e of w.events) {
    const prev = chunks.at(-1);
    if (e.text != null && prev?.text != null) prev.text += e.text;
    else chunks.push({ ...e });
  }
  for (const e of chunks) {
    if (e.text != null) {
      if (kind === "PTY") {
        const n = cls(el("pre", cleanTerminal(e.text)), "wk-console");
        n.dir = "ltr";
        nodes.push(n);
      } else nodes.push(message(false, prose(e.text), e.at, name));
    } else if (e.image) nodes.push(figure(e.image, e.at, name));
    else if (e.unasked)
      nodes.push(
        line(
          "alert",
          t(
            `Stopped: ${name} was set to use a tool, or used one, without asking you here. Its settings or a rule on this PC allow it. Check what changed in the folder.`,
            `أُوقف: كان ${name} سيستخدم أداة أو استخدمها دون أن يسألك هنا، لأن إعداداته أو قاعدة على هذا الجهاز تسمح بذلك. راجع ما تغيّر في المجلد.`,
          ),
          e.at,
          "bad",
        ),
      );
    else if (e.invalid)
      nodes.push(
        line(
          "alert",
          t(
            "An image was blocked: it wasn't a valid PNG within 2048 × 2048 px.",
            "حُجبت صورة لأنها ليست PNG صالحة ضمن 2048 × 2048 بكسل.",
          ),
          e.at,
          "bad",
        ),
      );
    else if (e.file) nodes.push(fileCard(e));
    else if (e.tool) nodes.push(line("tool", [t("Tool ", "أداة "), el("b", text(e.tool))], e.at));
    else if (e.key) nodes.push(askLine(w, e));
  }
  const x = clockAt(w.ended);
  const END = {
    finished: [x ? `Finished at ${x}.` : "Finished.", x ? `اكتمل الساعة ${x}.` : "اكتمل."],
    stopped: [
      `Stopped${x ? " at " + x : ""}. Anything it already changed stays changed.`,
      `أُوقف${x ? " الساعة " + x : ""}، ويبقى ما غيّره قبل ذلك كما هو.`,
    ],
    failed: [
      `Ended with an error${x ? " at " + x : ""}. Nothing was retried.`,
      `انتهى بخطأ${x ? " الساعة " + x : ""}، ولم تُعَد المحاولة.`,
    ],
  }[w.status];
  if (END) nodes.push(quiet(t(...END)));
  if (w.status === "failed" && w.why !== "unasked" && TRY_WHY[w.why]) nodes.push(quiet(t(...TRY_WHY[w.why])));
  else if (w.pending) nodes.push(quiet(t("Waiting for your answer below.", "بانتظار إجابتك أدناه.")));
  else nodes.push(cls(spinner(t(`${name} is working…`, `يعمل ${name}…`)), "row wk-working"));
  return nodes;
}

/* Decisions, pinned under the transcript */
function deadline(e, question) {
  if (!e.at) return null;
  const n = cls(el("div", el("span"), cls(el("span", el("span")), "mj-drain")), "wk-deadline");
  n.dataset.at = e.at;
  if (question) n.dataset.question = "1";
  return n;
}
function tickDeadlines(scope) {
  for (const n of scope.querySelectorAll(".wk-deadline")) {
    const left = Math.max(0, Number(n.dataset.at) + ANSWER_LIMIT - Date.now()),
      s = Math.ceil(left / 1000),
      mmss = Math.floor(s / 60) + ":" + String(s % 60).padStart(2, "0"),
      q = n.dataset.question;
    n.firstChild.textContent = left
      ? t(
          `If you don't answer, Kinlink ${q ? "declines" : "denies"} it in ${mmss}.`,
          `إن لم تُجب فسيرفضه Kinlink بعد ${mmss}.`,
        )
      : t("Time's up. Kinlink denied it.", "انتهت المهلة فرفضه Kinlink.");
    n.querySelector(".mj-drain > span").style.setProperty("--left", String(left / ANSWER_LIMIT));
    n.classList.toggle("low", left < 30000);
    if (!left)
      n.closest(".wk-ask")
        ?.querySelectorAll("button, input")
        .forEach((b) => (b.disabled = true));
  }
}
const RISK = {
  low: ["Low risk", "مخاطر منخفضة", "good"],
  medium: ["Medium risk", "مخاطر متوسطة", "warn"],
  high: ["High risk", "مخاطر مرتفعة", "bad"],
};
function askHead(ico, title, tag) {
  const h = el("h3", title);
  h.id = "wk-ask-" + ++uid;
  return [cls(el("div", cls(el("span", icon(ico, 18)), "wk-ask-mark"), h, tag), "wk-ask-head"), h.id];
}
function approvalCard(w, e, answer) {
  const d = describe(e.permission, w.root),
    name = agentName(w.agent),
    [riskEn, riskAr, tone] = RISK[d.risk];
  const [head, id] = askHead(
    d.risk === "low" ? "check" : "alert",
    t(`${name} wants to ${d.verb[0]}`, `يطلب ${name} ${d.verb[1]}`),
    pill(t(riskEn, riskAr), tone),
  );
  const label = (en, a) => cls(el("span", t(en, a)), "wk-label");
  const card = cls(
    el(
      "div",
      head,
      d.tool && d.why === UNKNOWN_TOOL ? help([t("Tool: ", "الأداة: "), text(d.tool)]) : null,
      d.target
        ? exactBlock(d.target, "wk-target")
        : cls(el("p", t("The agent didn't say which one.", "لم يحدد الوكيل الهدف.")), "wk-target missing"),
      d.to ? [label("Move to", "النقل إلى"), exactBlock(d.to, "wk-target")] : null,
      d.where ? [label("Where", "المكان"), exactBlock(d.where, "wk-target")] : null,
      cls(el("p", t(...d.why)), "wk-why"),
      d.note ? cls(el("p", t("In its words: ", "بحسب وصفه: "), text(d.note)), "wk-note") : null,
      d.diff ? diffView(d.diff) : null,
      cls(
        el(
          "details",
          el("summary", t("Details", "التفاصيل")),
          el("pre", plain(JSON.stringify(e.permission, null, 2))),
        ),
        "wk-details",
      ),
      actions(
        primary(t("Allow once", "السماح مرة واحدة"), () => answer("once"), WE.answer),
        button(t("Deny", "رفض"), () => answer(""), "", WE.answer),
      ),
      deadline(e, false),
    ),
    "wk-ask " + d.risk,
  );
  card.setAttribute("role", "group");
  card.setAttribute("aria-labelledby", id);
  return card;
}
function questionCard(w, e, answer) {
  const name = agentName(w.agent),
    options = Array.isArray(e.options) && e.options.length ? e.options : null,
    f = field(t("Another format", "صيغة أخرى"), {
      dir: "ltr",
      help: "PDF · PNG · SVG · JPEG · WebP · CSV · JSON · TXT · HTML · Markdown · MD · DOCX · XLSX",
    });
  f.i.maxLength = 8;
  f.i.required = false;
  const [head, id] = askHead(
    "question",
    t(`${name} asks which output format to use`, `يسألك ${name} عن صيغة الإخراج`),
  );
  const card = cls(
    el(
      "div",
      head,
      help(
        t(
          "Only a format name goes back to the agent.",
          "لا يُرسل إلى الوكيل إلا اسم الصيغة.",
        ),
      ),
      cls(
        el(
          "div",
          (options || ["PDF", "PNG", "CSV"]).map((o) =>
            button(text(o, true), () => answer(String(o)), "", WE.answer),
          ),
        ),
        "mj-options",
      ),
      options
        ? null
        : cls(row(f.n, button(t("Send", "إرسال"), () => answer(f.value), "", WE.answer)), "row end"),
      actions(button(t("Decline", "رفض الطلب"), () => answer(""), "quiet", WE.answer)),
      deadline(e, true),
    ),
    "wk-ask question",
  );
  card.setAttribute("role", "group");
  card.setAttribute("aria-labelledby", id);
  return card;
}

/* One worker */
const nearEnd = (b) => b.scrollHeight - b.scrollTop - b.clientHeight < 48;
function terminalInput(w, refresh) {
  const input = field(t("Type a line for the terminal", "اكتب سطرًا للطرفية"), { dir: "ltr" });
  input.i.maxLength = 4095;
  input.i.required = false;
  const send = button(
    t("Send", "إرسال"),
    async () => {
      await work("input", w.id, input.value);
      input.i.value = "";
      await refresh();
    },
    "primary",
    WE.send,
    "send",
  );
  input.i.onkeydown = (ev) => {
    if (ev.key === "Enter") {
      ev.preventDefault();
      send.click();
    }
  };
  return cls(
    el(
      "div",
      cls(row(input.n, send), "row end"),
      help(
        t(
          "Sends the text and Enter. Nothing typed here goes through Kinlink's approvals.",
          "يُرسل النص ثم Enter، ولا يمر ما تكتبه هنا عبر موافقات Kinlink.",
        ),
      ),
    ),
    "wk-term",
  );
}
function detailView(w, refresh) {
  const D = { id: w.id, version: "", head: "", first: true };
  D.box = cls(el("div"), "wk-transcript");
  D.box.tabIndex = 0;
  D.box.setAttribute("role", "log");
  D.box.setAttribute("aria-label", t("Transcript", "سجل المحادثة"));
  D.jump = el("button", icon("down", 16), t("Jump to latest", "الانتقال إلى الأحدث"));
  D.jump.type = "button";
  D.jump.className = "btn wk-jump";
  D.jump.hidden = true;
  D.jump.onclick = () => {
    D.jump.hidden = true;
    D.box.scrollTo({
      top: D.box.scrollHeight,
      behavior: matchMedia("(prefers-reduced-motion: reduce)").matches ? "auto" : "smooth",
    });
  };
  // Shown whenever the newest output is out of view, so reading older output is never yanked.
  D.box.onscroll = () => {
    if (nearEnd(D.box)) D.jump.hidden = true;
  };
  D.box.onscrollend = () => (D.jump.hidden = nearEnd(D.box));
  D.top = el("header");
  D.decision = cls(el("div"), "wk-decision");
  D.term = w.agent.kind === "PTY" ? terminalInput(w, refresh) : null;
  D.node = cls(
    el("section", D.top, cls(el("div", D.box, D.jump), "wk-log-wrap"), D.decision, D.term),
    "wk-detail",
  );
  D.node.setAttribute("aria-label", agentName(w.agent));
  return D;
}
function paintDetail(D, w, refresh) {
  const active = w.status === "running";
  if (D.head !== phase(w)) {
    D.head = phase(w);
    D.top.replaceChildren(
      el(
        "div",
        cls(
          el(
            "div",
            el("h2", agentName(w.agent)),
            cls(el("span", kindName(w.agent.kind)), "wk-kind"),
            statePill(w),
          ),
          "wk-title",
        ),
        cls(
          el(
            "p",
            w.root ? [icon("folder", 15), text(w.root, true)] : null,
            w.started
              ? cls(
                  el("span", t(`Started ${clockAt(w.started)}`, `بدأ الساعة ${clockAt(w.started)}`)),
                  "wk-started",
                )
              : null,
          ),
          "wk-sub",
        ),
      ),
      active
        ? button(
            t("Stop", "إيقاف"),
            async () => {
              await work("stop", w.id);
              await refresh();
            },
            "danger",
            WE.stop,
            "stop",
          )
        : "",
    );
    if (D.term) D.term.hidden = !active;
  }
  const version = w.status + w.seq,
    sel = getSelection(),
    reading = sel && !sel.isCollapsed && D.box.contains(sel.anchorNode);
  // Don't rebuild under a text selection; the next poll catches up.
  if (D.version !== version && !reading) {
    const end = D.first || nearEnd(D.box),
      top = D.box.scrollTop;
    D.box.replaceChildren(...transcript(w));
    if (end) {
      D.box.scrollTop = D.box.scrollHeight;
      if (!D.box.isConnected)
        requestAnimationFrame(() => (D.box.scrollTop = D.box.scrollHeight));
    } else {
      D.box.scrollTop = top;
      D.jump.hidden = false;
    }
    D.first = false;
    D.version = version;
  }
  const key = active ? w.pending || "" : "";
  if (D.decision.dataset.key !== key) {
    D.decision.dataset.key = key;
    const e = key && w.events.find((x) => x.key === key);
    const answer = async (v) => {
      await work("answer", w.id, key, v);
      WK.answers[key] = v;
      await refresh();
    };
    D.decision.replaceChildren(
      e ? (e.permission ? approvalCard(w, e, answer) : questionCard(w, e, answer)) : "",
    );
  }
  tickDeadlines(D.decision);
}

/* The list */
const GROUPS = [
  ["waiting", "Waiting for you", "بانتظارك"],
  ["running", "Running", "قيد التشغيل"],
  ["done", "Done", "منتهية"],
];
const groupOf = (w) => (phase(w) === "waiting" || phase(w) === "running" ? phase(w) : "done");
const newest = (a, b) => (b.started || 0) - (a.started || 0);
function sideList(all, open, choose) {
  const fresh = button(t("New worker", "عامل جديد"), () => choose("new"), "", null, "plus");
  fresh.classList.add("wk-new-btn");
  if (open === "new") fresh.setAttribute("aria-current", "true");
  return [
    fresh,
    ...GROUPS.map(([k, en, a]) => {
      const ws = all.filter((w) => groupOf(w) === k).sort(newest);
      if (!ws.length) return null;
      const h = el("h3", t(en, a), cls(el("span", String(ws.length)), "wk-count"));
      return cls(
        el(
          "div",
          h,
          ws.map((w) => {
            const b = el(
              "button",
              cls(el("span", el("strong", agentName(w.agent)), statePill(w)), "wk-item-top"),
              w.prompt
                ? cls(el("span", text(w.prompt.split("\n")[0].slice(0, 160))), "wk-item-prompt")
                : null,
              cls(
                el(
                  "span",
                  w.root ? text(baseName(w.root), true) : null,
                  w.root && w.started ? " · " : null,
                  clockAt(w.started),
                ),
                "wk-item-meta",
              ),
            );
            b.type = "button";
            b.className = "wk-item";
            b.dataset.id = w.id;
            if (w.id === open) b.setAttribute("aria-current", "true");
            b.onclick = () => choose(w.id);
            return b;
          }),
        ),
        "wk-group",
      );
    }),
  ];
}

/* Quota advice */
/// What is left of the allowance decides what fits: go, less effort, or a lighter one.
const poolOf = (q, id) => (["claude", "codex"].includes(id) ? q?.pools?.[id] : null);
const actionOf = (q, id) => ({ CRITICAL: "stop_pool", RED: "blocked_step_down", AMBER: "dial_effort" })[poolOf(q, id)?.band] ?? "go";
function adviceView(q, use) {
  const a = q.advice, route = q.route;
  if (route) {
    const p = poolOf(q, route.agent), why = {
      table: t("Your routing table names it for everyday work.", "يسميه جدول التوجيه لديك للعمل اليومي."),
      tight: t("Its allowance is tight, and nothing else is ready.", "حصته ضيقة، ولا يوجد غيره جاهز."),
      allowance: t("The one in your routing table has little allowance left.", "تبقّى القليل من حصة الأداة المذكورة في جدول التوجيه."),
      table_missing: t("The one in your routing table isn't ready on this PC.", "الأداة المذكورة في جدول التوجيه غير جاهزة على هذا الجهاز."),
    }[route.why];
    return cls(el("div",
      route.agent
        ? row(el("strong", t("Suggested route", "المسار المقترح")), el("b", ltr(route.name)), p ? band(p.band || "UNKNOWN") : pill(t("Allowance not readable", "الحصة غير مقروءة")), use)
        : el("strong", t("No agent has allowance left right now.", "لا يوجد وكيل لديه حصة متبقية الآن.")),
      help([route.agent ? why : "", " ", t("Advice only: nothing is reserved.", "توصية فقط ولا يُحجز شيء.")]),
    ), "wk-advice");
  }
  const [aen, aar, tone] = ACTIONS[a.action] || [a.action, a.action, ""];
  return cls(
    el(
      "div",
      row(
        el("strong", t("Suggested route", "المسار المقترح")),
        code([a.pool, a.model, a.effort].filter(Boolean).join(" · ")),
        band(q.pools?.[a.pool]?.band || "UNKNOWN"),
        a.action ? pill(t(aen, aar), tone) : null,
      ),
      help(
        t(
          "Advice only: nothing is reserved. Local agents keep their own model and effort settings.",
          "توصية فقط ولا يُحجز شيء، ويحتفظ الوكيل المحلي بإعدادات النموذج والجهد الخاصة به.",
        ),
      ),
    ),
    "wk-advice",
  );
}
async function workerAdvice() {
  const q = await rpc("quota");
  return { a: q.advice, node: adviceView(q) };
}
/// The approved step moves to a board, once and word for word. There the owner picks agent and place, and approves again.
function orcaStep(st) {
  return button(t("Put this step on a board", "نقل هذه الخطوة إلى لوحة"), async () => {
    await checkSpec(st);
    const b = await rpc("sandbox", "joint", MJ.live.grant.nonce, "orca", st.token);
    MJ.records.decisions.push(t("Moved a step to a board", "نُقلت خطوة إلى لوحة"));
    st.state = "ready";
    delete st.token;
    boardId = b.id;
    await show(BOARDS_PAGE);
  }, "", null, "boards");
}

/* New worker */
function composer(agents, started) {
  const f = WK.form,
    steps = {};
  let image = "",
    adviceAt = 0,
    advice = null,
    choice = "",
    attachGen = 0;
  function step(key, title, ...body) {
    const h = el("h3", title);
    h.id = "wk-step-" + key;
    const error = cls(el("p"), "wk-error");
    error.setAttribute("role", "alert");
    const li = cls(el("li", h, ...body, error), "wk-step");
    steps[key] = { li, h, error };
    return li;
  }
  const flag = (key, msg) => steps[key].error.replaceChildren(icon("alert", 16), el("span", msg));

  // 1. Agent and trust
  const group = "wk-agent-" + ++uid,
    radios = agents.map((_, i) => {
      const r = el("input");
      r.type = "radio";
      r.name = group;
      r.value = String(i);
      return r;
    });
  const wanted = agents.findIndex((a) => a.id === WK.want);
  WK.want = null;
  (radios[wanted] || radios[f.agent] || radios[Math.max(0, agents.findIndex((a) => a.state === "ready" && a.kind !== "Local"))]).checked = true;
  const picker = cls(
    el(
      "div",
      agents.map((a, i) =>
        cls(
          el(
            "label",
            radios[i],
            el("span", el("strong", agentName(a)), el("span", t(...(KIND_LONG[a.kind] || [a.kind, a.kind]))), a.state === "signin" ? cls(el("span", t("Needs sign-in", "يحتاج تسجيل دخول")), "wk-signin") : null),
          ),
          "wk-agent",
        ),
      ),
    ),
    "wk-agents",
  );
  picker.setAttribute("role", "radiogroup");
  picker.setAttribute("aria-labelledby", "wk-step-agent");
  const selected = () => agents[Number(radios.find((r) => r.checked).value)];
  const paths = cls(el("div"), "wk-paths"),
    kindNote = help(""),
    trust = el("input");
  trust.type = "checkbox";
  trust.id = "wk-trust";
  const trustLabel = el(
    "label",
    el("strong", t("I trust these programs", "أثق بهذه البرامج")),
    cls(
      el(
        "span",
        t(
          "Kinlink starts them as you, in the folder below. They can read and change files there, run other programs, and use your accounts and the internet. Kinlink only sees the requests they send it for approval.",
          "يشغّلها Kinlink باسمك في المجلد أدناه، فتستطيع قراءة ملفاته وتعديلها وتشغيل برامج أخرى واستخدام حساباتك والإنترنت. ولا يرى Kinlink إلا الطلبات التي ترسلها إليه للموافقة.",
        ),
      ),
      "help",
    ),
  );
  trustLabel.htmlFor = trust.id;
  const trustBox = cls(el("div", trust, trustLabel), "wk-trust");
  const chip = (label, p) => cls(el("span", el("span", label), exactCode(p)), "wk-path");

  const model = cls(el("div"), "wk-model"), models = {};
  const modelOf = () => (selected().kind === "Local" ? models[selected().id]?.value ?? "" : "");

  // 2. Folder
  const dir = field(t("Full path", "المسار الكامل"), {
      dir: "ltr",
      placeholder: "C:\\Projects\\…",
    }),
    folderNote = cls(el("p"), "help wk-warn");
  dir.i.value = f.dir || "";
  const browse = button(
    t("Choose folder…", "اختيار مجلد…"),
    async () => {
      const p = await work("folder");
      if (typeof p === "string" && p) {
        dir.i.value = p;
        changed("folder");
      }
    },
    "",
    WE.pick,
    "folder",
  );
  const folderOk = (v) => /^[A-Za-z]:[\\/]/.test(v);

  // 3. Prompt
  const prompt = el("textarea");
  prompt.className = "wk-prompt";
  prompt.dir = "auto";
  prompt.rows = 4;
  prompt.maxLength = 16384;
  prompt.value = f.prompt || "";
  prompt.setAttribute("aria-labelledby", "wk-step-prompt");
  prompt.placeholder = t(
    "Say what to do, which files matter and what done looks like.",
    "اذكر المطلوب والملفات المعنية وكيف تبدو النتيجة المنتهية.",
  );

  // 4. Image
  const media = cls(el("div"), "wk-media"),
    chooser = el("input");
  chooser.type = "file";
  chooser.accept = "image/png";
  chooser.hidden = true;
  chooser.tabIndex = -1;
  const drop = cls(
    el(
      "div",
      icon("image", 20),
      el("span", t("Paste or drop a PNG here, or", "الصق صورة PNG أو أسقطها هنا، أو")),
      button(t("choose one…", "اختر صورة…"), () => chooser.click(), "quiet"),
      chooser,
    ),
    "wk-drop",
  );
  const imageNote = help("");
  async function attach(files, e) {
    if (!files?.length) return;
    e?.preventDefault();
    const version = ++attachGen,
      file = files[0];
    image = "";
    media.replaceChildren();
    try {
      if (selected().kind === "PTY" || files.length !== 1 || file.type !== "image/png" || file.size > 786432)
        throw Error();
      const header = new DataView(await file.slice(0, 24).arrayBuffer());
      if (header.getUint32(0) !== 0x89504e47 || header.getUint32(16) > 2048 || header.getUint32(20) > 2048)
        throw Error();
      // A saved picture may have come from anywhere, so it is rebuilt before this page or the agent sees it.
      const bytes = new Uint8Array(await file.arrayBuffer());
      let raw = "";
      for (let i = 0; i < bytes.length; i += 32768) raw += String.fromCharCode(...bytes.subarray(i, i + 32768));
      const img = picture(await rpc("media", "clean", btoa(raw)), t("Attached image", "الصورة المرفقة"));
      await img.decode();
      if (version !== attachGen) return;
      image = img.src.split(",")[1];
      media.replaceChildren(
        cls(
          el(
            "figure",
            img,
            el(
              "figcaption",
              el("strong", text(file.name)),
              cls(
                el("span", ltr(`${header.getUint32(16)} × ${header.getUint32(20)} px · ${kib(file.size)}`)),
                "wk-dim",
              ),
              help(t(`Goes only to ${agentName(selected())}.`, `تُرسل إلى ${agentName(selected())} فقط.`)),
            ),
            button(
              t("Remove", "إزالة"),
              () => {
                attachGen++;
                image = "";
                media.replaceChildren();
                refresh();
              },
              "quiet",
              null,
              "close",
            ),
          ),
          "wk-attached",
        ),
      );
    } catch {
      if (version === attachGen)
        media.replaceChildren(
          el(
            "p",
            icon("alert", 16),
            t(
              "That image can't be attached. Use one PNG up to 768 KiB and 2048 × 2048 px.",
              "تعذّر إرفاق الصورة. استخدم صورة PNG واحدة حتى 768 كيلوبايت و2048 × 2048 بكسل.",
            ),
          ),
        );
    }
    refresh();
  }
  const fromEvent = (e) => attach((e.clipboardData || e.dataTransfer)?.files, e);
  prompt.onpaste = fromEvent;
  prompt.ondragover = (e) => e.preventDefault();
  prompt.ondrop = fromEvent;
  drop.ondragover = (e) => {
    e.preventDefault();
    drop.classList.add("over");
  };
  drop.ondragleave = () => drop.classList.remove("over");
  drop.ondrop = (e) => {
    drop.classList.remove("over");
    fromEvent(e);
  };
  chooser.onchange = () => {
    attach(chooser.files);
    chooser.value = "";
  };

  // 5. Quota advice and the owner's choice
  const quota = el("div"),
    after = help("");
  const SUGGEST = { go: "go", dial_effort: "dial", blocked_step_down: "step", stop_pool: "step" };
  function choices(a) {
    const name = "wk-choice-" + ++uid,
      box = cls(
        el(
          "div",
          [
            ["go", "Go with this route", "المتابعة بهذا المسار"],
            ["dial", "Use less effort", "خفض الجهد"],
            ["step", "Step down to a lighter agent", "اختيار وكيل أخف"],
          ].map(([k, en, arb]) => {
            const r = el("input");
            r.type = "radio";
            r.name = name;
            r.value = k;
            r.onchange = () => decide(k);
            return cls(
              el(
                "label",
                r,
                t(en, arb),
                SUGGEST[a.action] === k ? cls(el("span", t("Suggested", "مقترح")), "wk-rec") : null,
              ),
              "chip",
            );
          }),
        ),
        "chip-row wk-choices",
      );
    box.setAttribute("role", "radiogroup");
    box.setAttribute("aria-labelledby", "wk-step-quota");
    return box;
  }
  function decide(k) {
    choice = k;
    steps.quota.error.replaceChildren();
    after.textContent =
      k === "dial"
        ? t(
            `Lower the effort in ${agentName(selected())}'s own settings before you start. Kinlink can't change it for local agents.`,
            `اخفض الجهد من إعدادات ${agentName(selected())} نفسه قبل التشغيل، إذ لا يستطيع Kinlink تغييره للوكلاء المحليين.`,
          )
        : k === "step"
          ? t(
              "Pick a lighter agent in step 1. Changing the agent clears this choice.",
              "اختر وكيلًا أخف في الخطوة 1، وتغيير الوكيل يلغي هذا الاختيار.",
            )
          : "";
    if (k === "step") radios.find((r) => r.checked).focus();
    refresh();
  }
  /// The advice is about what could be used; the choice is about the agent picked in step 1.
  function drawAdvice() {
    if (!advice) return;
    const a = selected();
    if (a.kind === "Local") {
      choice = "go";
      return quota.replaceChildren(help(t("It runs on this PC, so there is no allowance to watch.", "يعمل على هذا الجهاز، فلا توجد حصة لمراقبتها.")));
    }
    const other = agents.findIndex((x) => x.id === advice.route?.agent && x.kind !== "PTY");
    const use = advice.route?.agent && a.id !== advice.route.agent && other >= 0
      ? button([t("Use ", "استخدم "), ltr(agentName(agents[other]))], () => ((radios[other].checked = true), agentChanged()), "quiet") : null;
    quota.replaceChildren(adviceView(advice, use), choices({ action: advice.route ? actionOf(advice, a.id) : advice.advice.action }));
  }
  async function loadAdvice() {
    advice = null;
    choice = "";
    after.textContent = "";
    quota.replaceChildren(spinner(t("Checking quota…", "جارٍ فحص الحصة…")));
    try {
      const q = await rpc("quota");
      advice = q;
      adviceAt = Date.now();
      const able = agents.filter((a) => !["PTY", "Local"].includes(a.kind) && a.state !== "signin");
      if (able.length || !q.advice) {
        const v = await boardCall("suggest", "everyday", "", JSON.stringify([...new Set(able.map((a) => a.id))])).catch(() => null);
        if (v && "agent" in v) q.route = { ...v, name: able.find((a) => a.id === v.agent)?.name ?? v.agent };
      }
      drawAdvice();
    } catch {
      quota.replaceChildren(
        cls(el("p", icon("alert", 16), t("Couldn't read the quota advice.", "تعذّرت قراءة توصية الحصة.")), "wk-error"),
        button(t("Try again", "إعادة المحاولة"), loadAdvice, "", null, "refresh"),
      );
    }
    refresh();
  }

  function refresh() {
    const a = selected(),
      manual = a.kind === "PTY",
      v = dir.value;
    steps.agent.li.classList.toggle("done", trust.checked || a.kind === "Local");
    steps.folder.li.classList.toggle("done", folderOk(v));
    steps.prompt.li.classList.toggle("done", !!prompt.value.trim());
    steps.image.li.classList.toggle("done", !!image);
    steps.quota.li.classList.toggle("done", choice === "go" || choice === "dial");
    drop.hidden = manual;
    imageNote.textContent = manual
      ? t("Manual terminals take text only.", "الطرفية اليدوية تقبل النص فقط.")
      : t(
          "One PNG up to 768 KiB and 2048 × 2048 px.",
          "صورة PNG واحدة حتى 768 كيلوبايت و2048 × 2048 بكسل.",
        );
    folderNote.textContent = /^[A-Za-z]:[\\/]?$/.test(v)
      ? t(
          "That's a whole drive. The agent could change anything on it.",
          "هذا قرص كامل، وقد يغيّر الوكيل أي شيء فيه.",
        )
      : "";
  }
  function agentChanged() {
    const a = selected();
    f.agent = agents.indexOf(a);
    trust.checked = false;
    paths.replaceChildren(
      chip(a.exe === a.cli ? t("Program", "البرنامج") : t("Adapter", "المحوّل"), a.exe),
      a.exe === a.cli ? "" : chip(t("Agent", "الوكيل"), a.cli),
    );
    kindNote.textContent = t(...(KIND_NOTE[a.kind] || ["", ""]));
    const local = a.kind === "Local";
    model.replaceChildren(...(local ? [(models[a.id] ??= select(t("Model", "النموذج"), a.models.map((m) => [m, m, m]), a.models[0])).n] : []));
    // Nothing to trust in a model that gets words and gives words.
    steps.folder.li.hidden = steps.image.li.hidden = trustBox.hidden = local;
    if (["PTY", "Local"].includes(a.kind) && image) {
      attachGen++;
      image = "";
      media.replaceChildren();
    }
    if (choice) {
      choice = "";
      after.textContent = "";
    }
    drawAdvice();
    steps.agent.error.replaceChildren();
    refresh();
  }
  function changed(key) {
    f.dir = dir.i.value;
    f.prompt = prompt.value;
    steps[key].error.replaceChildren();
    refresh();
  }
  radios.forEach((r) => (r.onchange = agentChanged));
  trust.onchange = () => {
    steps.agent.error.replaceChildren();
    refresh();
  };
  dir.i.oninput = () => changed("folder");
  prompt.oninput = () => changed("prompt");

  async function startWorker() {
    Object.values(steps).forEach((s) => s.error.replaceChildren());
    const a = selected(),
      v = dir.value;
    const problem = a.kind !== "Local" && !trust.checked
      ? ["agent", t("Tick “I trust these programs” to continue.", "ضع علامة على «أثق بهذه البرامج» للمتابعة."), trust]
      : a.kind !== "Local" && !folderOk(v)
        ? [
            "folder",
            t("Enter the folder's full path, like C:\\Projects\\site, or choose it.", "اكتب المسار الكامل للمجلد مثل C:\\Projects\\site أو اختره."),
            dir.i,
          ]
        : !prompt.value.trim()
          ? ["prompt", t("Write what the agent should do.", "اكتب ما تريد من الوكيل فعله."), prompt]
          : !advice
            ? ["quota", t("Wait for the quota advice, or try again.", "انتظر توصية الحصة أو أعد المحاولة."), null]
            : choice === "step"
              ? ["quota", t("Pick a lighter agent in step 1 first.", "اختر وكيلًا أخف في الخطوة 1 أولًا."), radios.find((r) => r.checked)]
              : !choice
                ? ["quota", t("Choose how to go with the quota advice.", "اختر كيف تتعامل مع توصية الحصة."), quota.querySelector("input")]
                : null;
    if (problem) {
      const [key, msg, focus] = problem;
      flag(key, msg);
      focus?.focus();
      return;
    }
    if (Date.now() - adviceAt > 60000) {
      await loadAdvice();
      flag(
        "quota",
        t(
          "The advice was over a minute old, so Kinlink checked it again. Choose again.",
          "مضت أكثر من دقيقة على التوصية فأعاد Kinlink فحصها. اختر مجددًا.",
        ),
      );
      return;
    }
    const id = await work("start", JSON.stringify(a), v, prompt.value, image, ...(a.kind === "Local" ? [modelOf()] : []));
    prompt.value = f.prompt = "";
    attachGen++;
    image = "";
    media.replaceChildren();
    trust.checked = false;
    say(t("Worker started", "بدأ العامل"));
    loadAdvice();
    await started(id);
  }

  const startButton = primary(t("Start worker", "تشغيل العامل"), startWorker, WE.start);
  startButton.classList.add("lg");
  const form = card(
    t("New worker", "عامل جديد"),
    {
      sub: t(
        "Run a local agent in a folder you choose. You'll see what it says and answer what it asks.",
        "شغّل وكيلًا محليًا في مجلد تختاره، وتابع ما يقوله وأجب عمّا يطلبه.",
      ),
    },
    cls(
      el(
        "ol",
        step("agent", t("Agent", "الوكيل"), picker, kindNote, model, paths, trustBox),
        step(
          "folder",
          t("Folder", "المجلد"),
          cls(el("div", dir.n, browse), "row end wk-folder"),
          help(t("The agent starts here and works inside it. Pick a project folder.", "يبدأ الوكيل هنا ويعمل داخله. اختر مجلد مشروع.")),
          folderNote,
        ),
        step("prompt", t("Prompt", "الطلب"), prompt),
        step(
          "image",
          [t("Image", "صورة"), cls(el("span", t("Optional", "اختياري")), "wk-optional")],
          drop,
          imageNote,
          media,
        ),
        step("quota", t("Quota advice", "توصية الحصة"), quota, after),
      ),
      "steps wk-steps",
    ),
    cls(
      el(
        "div",
        startButton,
        help(t("Kinlink checks the programs and the folder again as it starts.", "يتحقق Kinlink من البرامج والمجلد مرة أخرى عند التشغيل.")),
      ),
      "wk-start",
    ),
  );
  form.classList.add("wk-new");
  agentChanged();
  loadAdvice();
  return form;
}
function noAgents() {
  return empty(
    "workers",
    t("No agents found on this PC", "لم يُعثر على وكلاء في هذا الجهاز"),
    t(
      "My AIs shows what Kinlink found, and lets you add one by hand.",
      "تعرض صفحة أدواتي الذكية ما وجده Kinlink، وتتيح لك إضافة أداة يدويًا.",
    ),
    primary(t("Open My AIs", "فتح أدواتي الذكية"), () => show(AIS_PAGE)),
    button(t("Check again", "إعادة البحث"), () => show(WORKERS_PAGE), "quiet", null, "refresh"),
  );
}

/* The page */
async function workersPage(out, r) {
  let agents;
  try {
    [agents] = await Promise.all([work("detect"), orcaLoad().catch(() => {})]);
  } catch {
    // Worker requests only answer the main window while it is in front.
    out.append(
      card(
        t("Workers need this window in front", "يحتاج العمّال إلى أن تكون هذه النافذة في المقدمة"),
        { tone: "wait" },
        hint(
          t(
            "For safety, workers only answer while Kinlink is the window in front. Click into this window, then try again.",
            "لأسباب أمنية لا يستجيب العمّال إلا حين تكون نافذة Kinlink في المقدمة. انقر داخل هذه النافذة ثم أعد المحاولة.",
          ),
        ),
        actions(button(t("Try again", "إعادة المحاولة"), () => show(WORKERS_PAGE), "primary")),
      ),
    );
    return;
  }
  const side = cls(el("div"), "wk-side"),
    main = cls(el("div"), "wk-main"),
    split = cls(el("div", side, main), "wk-split"),
    cache = new Map(),
    views = new Map();
  side.setAttribute("role", "group");
  side.setAttribute("aria-label", t("Workers", "العمّال"));
  const stale = cls(
    el("p", t("Updates pause while Kinlink isn't the window in front.", "تتوقف التحديثات حين لا تكون نافذة Kinlink في المقدمة.")),
    "help wk-stale",
  );
  stale.hidden = true;
  // The owner works with Orca: what runs there belongs on a board.
  const boards = withOrca() ? cls(row(icon("boards", 18), el("span", t("Work for several agents, or through Orca, goes on a board.", "العمل لعدة وكلاء أو عبر Orca مكانه لوحة.")), button(t("Open boards", "فتح اللوحات"), () => show(BOARDS_PAGE), "quiet", E.page)), "row wk-boards") : null;
  out.append(cls(el("div", stale, boards, split), "wk"));
  let all = [],
    listed = "",
    busy = null;
  const form = agents.length
    ? composer(agents, async (id) => {
        WK.open = id;
        await refresh();
      })
    : noAgents();
  function choose(id) {
    WK.open = id;
    render();
    if (id !== "new") main.querySelector(".wk-transcript")?.focus({ preventScroll: true });
  }
  function render() {
    if (WK.open !== "new" && !all.some((w) => w.id === WK.open))
      WK.open =
        (
          all.find((w) => phase(w) === "waiting") ||
          all.find((w) => w.status === "running") ||
          [...all].sort(newest)[0]
        )?.id || "new";
    split.classList.toggle("solo", !all.length);
    const key = JSON.stringify([WK.open, ar, all.map((w) => [w.id, phase(w)])]);
    if (key !== listed) {
      listed = key;
      const focused = side.contains(document.activeElement)
        ? document.activeElement.dataset.id || "new"
        : null;
      side.replaceChildren(...sideList(all, WK.open, choose).filter(Boolean));
      if (focused)
        side.querySelector(focused === "new" ? ".wk-new-btn" : `[data-id="${focused}"]`)?.focus();
    }
    if (WK.open === "new") {
      if (main.firstChild !== form) main.replaceChildren(form);
      return;
    }
    const w = all.find((x) => x.id === WK.open);
    let D = views.get(w.id);
    if (!D) views.set(w.id, (D = detailView(w, refresh)));
    if (main.firstChild !== D.node) {
      // A detached scroll box forgets its position: keep where each transcript was read to.
      for (const v of views.values())
        if (v.node.isConnected) v.at = nearEnd(v.box) ? null : v.box.scrollTop;
      main.replaceChildren(D.node);
      if (D.at != null) D.box.scrollTop = D.at;
      else if (!D.first) D.box.scrollTop = D.box.scrollHeight;
    }
    paintDetail(D, w, refresh);
  }
  async function poll() {
    if (revision !== r) return;
    const versions = Object.fromEntries([...cache].map(([id, w]) => [id, w.status + w.seq]));
    const list = await work("list", JSON.stringify(versions));
    if (revision !== r) return;
    for (const id of cache.keys())
      if (!list.some((x) => x.id === id)) {
        cache.delete(id);
        views.delete(id);
      }
    all = list
      .map((x) => {
        if (x.events) cache.set(x.id, x);
        return cache.get(x.id);
      })
      .filter(Boolean);
    render();
  }
  // One request at a time; a caller after an action waits for a poll that starts after it.
  async function refresh() {
    while (busy) await busy;
    busy = poll()
      .then(() => (stale.hidden = true))
      .catch(() => (stale.hidden = false))
      .finally(() => (busy = null));
    return busy;
  }
  async function loop() {
    await refresh();
    if (revision === r) setTimeout(loop, 650);
  }
  await refresh();
  setTimeout(loop, 650);
}

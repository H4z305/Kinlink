// Shared helpers and components. Plain DOM only: no innerHTML and no style attributes.
// The pairing countdown sets one CSS custom property through CSSOM, which the CSP allows.
const $ = (s) => document.querySelector(s),
  root = document.documentElement;
let ar = localStorage.lang === "ar",
  theme = ["light", "dark"].includes(localStorage.theme)
    ? localStorage.theme
    : "system",
  working = false,
  noteTimer;
const t = (en, arabic) => (ar ? arabic : en);
const western = (v) =>
  String(v)
    .replace(/[٠-٩۰-۹]/g, (d) => String(d.charCodeAt(0) & 15))
    .replace(/[\u202a-\u202e\u2066-\u2069]/g, "");
/// Going to another page never waits for what the old page is doing. That goes on in the background, but it has no voice any
/// more: once an answer comes for an action the owner has left, the words that follow it can't show a page or a message.
/// `turn` numbers the owner's actions, `abandoned` holds those they left while they ran, and -1 stands for whatever such a
/// one still asks for. Every answer decides for itself, because others may arrive at the same moment.
let turn = 0,
  left = false;
const abandoned = new Set([-1]),
  settled = new MessageChannel();
// What follows from an answer runs before the next message is heard.
settled.port1.onmessage = () => (left = false);
const rpc = (...args) => {
  const mine = left ? -1 : working ? turn : 0;
  return window.__TAURI_INTERNALS__.invoke("request", { args: args.map(String) }).finally(() => {
    left = abandoned.has(mine);
    if (left) settled.port2.postMessage(0);
  });
};
const panel = $("#page"),
  note = $("#note");
function el(tag, ...children) {
  const n = document.createElement(tag);
  n.append(...children.flat(3).filter((c) => c != null && c !== false));
  return n;
}
// Isolates commands, URLs and other Latin tokens inside Arabic sentences.
function ltr(s) {
  const n = el("bdi", s);
  n.dir = "ltr";
  return n;
}
const cls = (n, c) => ((n.className = c), n);
function text(v, ltr = false) {
  const n = el("bdi", western(v));
  n.dir = ltr ? "ltr" : "auto";
  return n;
}
const code = (v) => el("code", text(v, true)),
  hint = (s, c = "") => cls(el("p", s), c),
  help = (s) => hint(s, "help"),
  row = (...a) => cls(el("div", ...a), "row"),
  actions = (...a) => cls(el("div", ...a), "actions");
/// Every character that shows nothing or changes how others are shown. The same list as HIDDEN in src/review.rs; a test
/// compares them. It is the only one the pages have.
const HIDDEN_RANGES = "0-9 b-1f 7f-9f ad 34f 61c 115f-1160 17b4-17b5 180b-180f 200b-200f 2028-202e 2060-206f 2800 3164 fe00-fe0f feff ffa0 fff0-fffb 1bca0-1bca3 1d173-1d17a e0000-e0fff";
const HIDDEN_SET = HIDDEN_RANGES.split(" ").map((r) => r.split("-").map((h) => `\\u{${h}}`).join("-")).join("");
const HIDDEN = new RegExp(`[${HIDDEN_SET}]`, "u");
const SHOWN = new RegExp(`[${HIDDEN_SET}\\u{660}-\\u{669}\\u{6f0}-\\u{6f9}]`, "gu");
/// For exact previews: hidden characters and digits of other scripts appear as their code, \u200b or \u{e0041}.
const reveal = (s) =>
  String(s).replace(SHOWN, (c) => {
    const n = c.codePointAt(0).toString(16);
    return n.length > 4 ? `\\u{${n}}` : "\\u" + n.padStart(4, "0");
  });
/// The same where line breaks and tabs are part of the text.
const revealLines = (s) => String(s).split(/([\n\t])/).map((x) => (x === "\n" || x === "\t" ? x : reveal(x))).join("");
const exact = (v) => revealLines(JSON.stringify(v, null, 2));
const preview = (v) => el("pre", text(exact(v), true));

const ICONS = {
  settings: [
    [12, 12, 3],
    [12, 12, 8],
    "M12 1v3M12 20v3M1 12h3M20 12h3M4 4l2 2M18 18l2 2M4 20l2-2M18 6l2-2",
  ],
  setup: ["M4 7h9", "M17 7h3", "M4 17h3", "M11 17h9", [15, 7, 2], [9, 17, 2]],
  pairing: [
    "M10 13.5a4 4 0 0 0 5.66.34l3-3a4 4 0 0 0-5.66-5.66l-1.3 1.3",
    "M14 10.5a4 4 0 0 0-5.66-.34l-3 3a4 4 0 0 0 5.66 5.66l1.3-1.3",
  ],
  friends: [
    [9, 8, 3.2],
    "M3.5 19.5a5.5 5.5 0 0 1 11 0",
    [17, 9, 2.4],
    "M16 14.2a4.5 4.5 0 0 1 4.5 5.3",
  ],
  decisions: [
    "M4 13.5 6.6 6.2A1.8 1.8 0 0 1 8.3 5h7.4a1.8 1.8 0 0 1 1.7 1.2l2.6 7.3v4.2a1.8 1.8 0 0 1-1.8 1.8H5.8A1.8 1.8 0 0 1 4 17.7z",
    "M4 13.5h4.4l1.5 2.4h4.2l1.5-2.4H20",
  ],
  shelf: [
    "M3.5 20h17",
    "M6 20V5.5h3.4V20",
    "M9.4 20V8.5h3.4V20",
    "m14.6 9.3 3.2-.8 2.7 11.1",
  ],
  doctor: ["M3 12.5h4l2.2-5.5 4.3 11 2.3-5.5H21"],
  refresh: ["M19.5 12a7.5 7.5 0 1 1-2.2-5.3L20 9.4", "M20 4.5v4.9h-4.9"],
  copy: [
    "M9 10.2A1.7 1.7 0 0 1 10.7 8.5h7.6A1.7 1.7 0 0 1 20 10.2v7.6a1.7 1.7 0 0 1-1.7 1.7h-7.6A1.7 1.7 0 0 1 9 17.8z",
    "M15 8.5V6.2A1.7 1.7 0 0 0 13.3 4.5H5.7A1.7 1.7 0 0 0 4 6.2v7.6a1.7 1.7 0 0 0 1.7 1.7H9",
  ],
  globe: [
    [12, 12, 8.5],
    "M3.5 12h17",
    "M12 3.5c2.4 2.5 3.5 5.3 3.5 8.5s-1.1 6-3.5 8.5c-2.4-2.5-3.5-5.3-3.5-8.5s1.1-6 3.5-8.5z",
  ],
  check: ["m5 12.5 4.5 4.5L19 7.5"],
  alert: ["M12 4 2.8 19.5h18.4z", "M12 10v4.5", "M12 17.2v.1"],
  send: ["M20.5 3.5 3.5 10.6l6.8 2.6 2.6 6.8z", "m20.5 3.5-10.2 9.7"],
  start: ["M5.5 21V4.5", "M5.5 5.2c4.2-2.4 7 2.2 13 0v8.6c-6 2.2-8.8-2.4-13 0"],
  folder: [
    "M3.5 7.2A1.7 1.7 0 0 1 5.2 5.5h4.1l2 2.2h7.5a1.7 1.7 0 0 1 1.7 1.7v8.4a1.7 1.7 0 0 1-1.7 1.7H5.2a1.7 1.7 0 0 1-1.7-1.7z",
  ],
  workspace: [
    "M3.5 7.2A1.7 1.7 0 0 1 5.2 5.5h4.1l2 2.2h7.5a1.7 1.7 0 0 1 1.7 1.7v8.4a1.7 1.7 0 0 1-1.7 1.7H5.2a1.7 1.7 0 0 1-1.7-1.7z",
    "m9 14.2 2 2 4-4.2",
  ],
  file: ["M7 3.5h6.5l4 4v13H7z", "M13.5 3.5v4h4"],
  moon: ["M19.5 14.5A7.5 7.5 0 0 1 9.5 4.5a7.5 7.5 0 1 0 10 10z"],
  workers: ["M3 5h18v14H3z", "m7 9 3 3-3 3", "M13 15h4"],
  // Majlis: seating along three walls, seen from above.
  majlis: ["M4.5 5.5v13h15v-13", "M8.5 5.5v9h7v-9"],
  play: ["M8 5.5v13l10-6.5z"],
  undo: ["M9 5 4.5 9.5 9 14", "M4.5 9.5H15a4.5 4.5 0 0 1 0 9h-4"],
  sign: ["M5.5 17.5 6.6 13 16 3.6a2.1 2.1 0 0 1 3 3L9.6 16z", "M4 21h16"],
  box: ["M4 8.2 12 4.5l8 3.7v7.6l-8 3.7-8-3.7z", "m4 8.2 8 3.7 8-3.7", "M12 11.9v7.6"],
  question: [[12, 12, 8.5], "M9.7 9.5a2.4 2.4 0 0 1 4.6.9c0 1.7-2.3 2-2.3 3.5", "M12 16.8v.1"],
  list: ["M9.5 7h10", "M9.5 12h10", "M9.5 17h10", "M5 7v.1", "M5 12v.1", "M5 17v.1"],
  plus: ["M12 5.5v13", "M5.5 12h13"],
  timer: [[12, 13.5, 7.5], "M12 13.5V9.8", "M9.5 3h5"],
  close: ["m6.5 6.5 11 11", "m17.5 6.5-11 11"],
  tool: ["M14.5 4.5a4.5 4.5 0 0 0-4.3 5.9l-5.7 5.7a2 2 0 0 0 2.8 2.8l5.7-5.7a4.5 4.5 0 0 0 5.9-4.3l-2.7 2.7-2.6-.6-.6-2.6z"],
  image: ["M4 5.5h16v13H4z", [9, 10, 1.6], "m4 16.5 4.5-4 3.5 3 3-2.5 5 4"],
  stop: ["M7 7h10v10H7z"],
  media: ["M4 5.5h16v13H4z", [9, 10, 1.6], "m4 16.5 4.5-4 3.5 3 3-2.5 5 4"],
  voice: ["M12 3.5a3 3 0 0 0-3 3v5a3 3 0 0 0 6 0v-5a3 3 0 0 0-3-3z", "M6.5 11.5a5.5 5.5 0 0 0 11 0", "M12 17v3.5", "M9 20.5h6"],
  // A board with three lanes.
  projects: ["M4 5h16v14H4z", "M9.4 5v14", "M14.7 5v14"],
  back: ["m14.5 6-6 6 6 6"],
  home: ["M4 11.5 12 4.5l8 7", "M6 10v9.5h12V10", "M10 19.5v-5h4v5"],
  // Several minds, one line to each.
  ais: [[12, 12, 2.6], [5, 6, 1.8], [19, 6, 1.8], [5, 18, 1.8], [19, 18, 1.8], "m6.4 7.2 3.6 3M17.6 7.2l-3.6 3M6.4 16.8l3.6-3M17.6 16.8l-3.6-3"],
  more: [[5.5, 12, 1.2], [12, 12, 1.2], [18.5, 12, 1.2]],
  sun: [[12, 12, 3.6], "M12 3.5v2M12 18.5v2M3.5 12h2M18.5 12h2M6 6l1.4 1.4M16.6 16.6 18 18M6 18l1.4-1.4M16.6 7.4 18 6"],
  screen: ["M4 5.5h16v10.5H4z", "M9 19.5h6", "M12 16v3.5"],
  // Steps that follow each other: one leads to two.
  boards: ["M4 9.5h5v5H4z", "M15 4.5h5v5h-5z", "M15 14.5h5v5h-5z", "M9 12h3", "M15 7h-3v10h3"],
  star: ["m12 4 2.5 5.1 5.6.8-4 4 .9 5.6-5-2.7-5 2.7.9-5.6-4-4 5.6-.8z"],
  down: ["M12 5v13", "m6.5 12.5 5.5 5.5 5.5-5.5"],
};
function icon(name, size = 20) {
  const ns = "http://www.w3.org/2000/svg";
  const s = document.createElementNS(ns, "svg");
  for (const [k, v] of Object.entries({
    viewBox: "0 0 24 24",
    width: size,
    height: size,
    fill: "none",
    stroke: "currentColor",
    "stroke-width": size > 24 ? 1.4 : 1.8,
    "stroke-linecap": "round",
    "stroke-linejoin": "round",
    "aria-hidden": "true",
    focusable: "false",
  }))
    s.setAttribute(k, v);
  for (const part of ICONS[name]) {
    const n = document.createElementNS(
      ns,
      typeof part === "string" ? "path" : "circle",
    );
    if (typeof part === "string") n.setAttribute("d", part);
    else
      ["cx", "cy", "r"].forEach((k, i) => n.setAttribute(k, String(part[i])));
    s.append(n);
  }
  return s;
}

// Status messages: success fades on its own, errors stay until the next action.
function say(msg, error = false) {
  if (left) return;
  clearTimeout(noteTimer);
  note.className = error ? "note error" : "note";
  note.replaceChildren(...[msg].flat());
  const shown = note.textContent;
  if (!error)
    noteTimer = setTimeout(() => {
      if (note.textContent === shown) note.replaceChildren();
    }, 3500);
}
/// `e` is what Rust answered: one word for the cause. Where that word has a sentence, it says more than `err` can.
function fail(err, e) {
  say(
    reasonNote(e) ?? (err
      ? t(...err)
      : t(
          "That didn't work. Check the details and try again.",
          "لم تنجح العملية. راجع البيانات وحاول مرة أخرى.",
        )),
    true,
  );
}
const WORKING = () => t("Working…", "جارٍ التنفيذ…");
/// `go`: the owner leaves for another page. That works at once, whatever is still running.
async function act(fn, err, go = false) {
  if (working && !go) return;
  if (working) abandoned.add(turn);
  const mine = ++turn;
  working = true;
  left = false;
  if (note.classList.contains("error")) note.replaceChildren();
  const slow = setTimeout(() => {
    if (mine === turn && !note.textContent) say(WORKING());
  }, 300);
  document.body.setAttribute("aria-busy", "true");
  try {
    await fn();
    if (mine === turn && note.textContent === WORKING()) note.replaceChildren();
  } catch (e) {
    if (mine === turn && !e?.shown) fail(err, e);
  } finally {
    clearTimeout(slow);
    if (mine !== turn) return;
    working = false;
    document.body.removeAttribute("aria-busy");
  }
}
function button(label, fn, c = "", err, ico) {
  // A label of several parts stays one piece, or the gap beside the icon opens up inside the words.
  const b = el("button", ico ? icon(ico, 18) : null, Array.isArray(label) ? el("span", ...label) : label);
  b.type = "button";
  b.className = ("btn " + c).trim();
  b.onclick = () => act(fn, err);
  return b;
}
const primary = (label, fn, err) => button(label, fn, "primary", err);
const copy = (v, label = t("Copy", "نسخ"), c = "") =>
  button(
    label,
    async () => {
      await navigator.clipboard.writeText(v);
      say(t("Copied", "تم النسخ"));
    },
    c,
    null,
    "copy",
  );
let uid = 0;
function labelled(name, input, h) {
  const lab = el("label", name);
  input.id = lab.htmlFor = "f" + ++uid;
  const note = h ? help(h) : null;
  if (note) {
    note.id = input.id + "h";
    input.setAttribute("aria-describedby", note.id);
  }
  return cls(el("div", lab, input, note), "field");
}
function field(name, o = {}) {
  const i = el("input");
  i.type = o.type || "text";
  i.dir = o.dir || "auto";
  i.autocomplete = "off";
  i.spellcheck = false;
  i.required = true;
  if (o.placeholder) i.placeholder = o.placeholder;
  if (o.pattern) i.pattern = o.pattern;
  return {
    n: labelled(name, i, o.help),
    i,
    get value() {
      return i.value.trim();
    },
  };
}
function select(label, items, value, h) {
  const i = el(
    "select",
    ...items.map(([key, en, arabic]) => new Option(t(en, arabic), key)),
  );
  i.value = value;
  return {
    n: labelled(label, i, h),
    i,
    get value() {
      return i.value;
    },
  };
}
/// An on/off setting. The whole row is the label; a note says what turning it on does.
function toggle(name, on, note) {
  const i = el("input"),
    title = cls(el("span", name), "toggle-name"),
    more = note ? cls(el("span", note), "toggle-note") : null;
  i.type = "checkbox";
  i.setAttribute("role", "switch");
  i.checked = !!on;
  i.id = "f" + ++uid;
  title.id = i.id + "n";
  i.setAttribute("aria-labelledby", title.id);
  if (more) {
    more.id = i.id + "h";
    i.setAttribute("aria-describedby", more.id);
  }
  const n = cls(el("label", cls(el("span", title, more), "toggle-text"), i), "toggle");
  n.htmlFor = i.id;
  return { n, i };
}
// Dates and times in the owner's own clock. Whole phrases, so Arabic keeps its order: 18 ديسمبر 2026، 2:51 ص.
const clockFormat = (o) => (secs) => western(new Date(secs * 1000).toLocaleString(ar ? "ar-SA-u-ca-gregory-nu-latn" : "en-GB", o));
const day = clockFormat({ day: "numeric", month: "long", year: "numeric" });
const moment = (secs) => clockFormat({ day: "numeric", month: "short", year: "numeric", hour: ar ? "numeric" : "2-digit", minute: "2-digit" })(secs);
const LEVELS = [
  ["stranger", "Stranger", "غريب"],
  ["friend", "Friend", "صديق"],
  ["trusted", "Trusted", "موثوق"],
];
const AUDIENCE = [
  ["stranger", "Everyone you've paired with", "كل من اقترنت بهم"],
  ["friend", "Friends and trusted", "الأصدقاء والموثوقون"],
  ["trusted", "Trusted only", "الموثوقون فقط"],
];
const label = (list, key) => {
  const hit = list.find((x) => x[0] === key);
  return hit ? t(hit[1], hit[2]) : western(key);
};
function pill(content, tone = "") {
  return cls(el("span", content), ("pill " + tone).trim());
}
function card(title, opts = {}, ...body) {
  const head = title
    ? cls(el("div", el("h2", ...[].concat(title)), opts.tag), "card-head")
    : null;
  const c = el("article", head, opts.sub ? hint(opts.sub, "muted") : null);
  c.append(...body.filter((b) => b != null && b !== false));
  c.className = ("card " + (opts.tone || "")).trim();
  return c;
}
function steps(...items) {
  return cls(
    el(
      "ol",
      ...items.map(([content, done]) => {
        const li = el("li", ...[].concat(content));
        if (done) li.className = "done";
        return li;
      }),
    ),
    "steps",
  );
}
function empty(ico, title, body, ...acts) {
  return cls(
    el(
      "div",
      icon(ico, 32),
      el("h2", title),
      hint(body, "muted"),
      acts.length ? actions(...acts) : null,
    ),
    "empty",
  );
}
function skeleton() {
  return cls(el("div", el("span"), el("span"), el("span")), "skeleton");
}
function spinner(msg) {
  return row(cls(el("span"), "spinner"), el("span", msg));
}

// Device IDs: short grouped fingerprint first, full hex on request.
const isHex = (v) => /^[0-9a-f]{64}$/i.test(String(v));
function short(id) {
  const s = western(id).toLowerCase();
  return isHex(s) ? `${s.slice(0, 4)} ${s.slice(4, 8)} … ${s.slice(-4)}` : s;
}
function fp(id, c = "fp") {
  const n = cls(el("span", short(id)), c);
  n.dir = "ltr";
  return n;
}
function idBlock(id, who) {
  const full = cls(
    el("span", (western(id).match(/.{1,4}/g) || []).join(" ")),
    "hex",
  );
  full.dir = "ltr";
  const more = cls(
    el(
      "details",
      el("summary", t("Show full ID", "إظهار المعرّف كاملًا")),
      full,
    ),
    "full",
  );
  return el(
    "div",
    cls(
      el(
        "div",
        who ? cls(el("span", who), "who") : null,
        fp(id),
        copy(id, t("Copy full ID", "نسخ المعرّف كاملًا"), "quiet"),
      ),
      "idline",
    ),
    isHex(id) ? more : null,
  );
}
/// The only place that shows a picture, apart from our own QR code. It takes what the gate in src/media.rs let through,
/// a plain PNG that Kinlink encoded itself, and shows nothing else.
function picture(url, alt, c = "") {
  const img = el("img");
  if (typeof url === "string" && /^data:image\/png;base64,[A-Za-z0-9+/]+={0,2}$/.test(url)) img.src = url;
  img.alt = alt;
  img.draggable = false;
  if (c) img.className = c;
  return img;
}
function share(v, copyLabel) {
  const qr = qrcode(0, "M");
  qr.addData(v);
  qr.make();
  const img = el("img");
  img.src = qr.createDataURL(4, 20);
  img.alt = t("QR code of the code below", "رمز QR للرمز أدناه");
  return cls(
    el(
      "div",
      cls(el("div", img), "qr"),
      cls(
        el(
          "div",
          copy(v, copyLabel, "primary"),
          el("details", el("summary", t("Show code", "إظهار الرمز")), code(v)),
        ),
        "share-body",
      ),
    ),
    "share",
  );
}
function confirmAction(title, detail, confirmLabel, fn, tone = "danger") {
  if (left) return;
  const d = $("dialog");
  const cancel = button(t("Cancel", "تراجع"), () => d.close());
  d.replaceChildren(
    el("h2", ...[].concat(title)),
    detail,
    actions(
      cancel,
      button(
        confirmLabel,
        async () => {
          d.close();
          await fn();
        },
        tone,
      ),
    ),
  );
  d.showModal();
  cancel.focus();
}

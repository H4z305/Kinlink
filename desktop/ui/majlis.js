// The Majlis page. Peer strings enter the DOM only through text() or code(), each inside a bidi isolate.
// Commands are owner-written: the spec editor never copies a card into a command field.
let inviteWaiting = false;
/// A dot in the sidebar, with words for those who can't see it.
function markNav(b, on, words) {
  if (!b) return;
  b.querySelector(".nav-dot")?.remove();
  if (on) b.append(cls(el("span", cls(el("span", words), "sr")), "nav-dot"));
}
let askWaiting = false;
const markInvite = (b) => markNav(b, inviteWaiting, t("Invitation waiting", "دعوة بانتظارك"));
const MJ = {
  root: null,
  key: "",
  view: null,
  live: null,
  stale: false,
  start: null,
  ended: null,
  endedByMe: false,
  spec: null,
  editing: null,
  focus: null,
  chain: Promise.resolve(),
};
const ME = {
  friends: ["Couldn't load your friends. Refresh and try again.", "تعذّر تحميل قائمة أصدقائك. حدّث الصفحة وحاول مجددًا."],
  offer: [
    "Your friend's PC didn't take the invitation. Try again in a minute, or test the connection on the Friends page.",
    "لم يقبل جهاز صديقك الدعوة. حاول بعد دقيقة، أو افحص الاتصال من صفحة الأصدقاء.",
  ],
  accept: ["Couldn't join. The invitation may have lapsed or been cancelled.", "تعذّر الانضمام. ربما انتهت صلاحية الدعوة أو أُلغيت."],
  end: ["The session had already ended.", "كانت الجلسة قد انتهت بالفعل."],
  plan: [
    "Your planner couldn't draft a card. The session may have ended, or the live planner's quota is too low.",
    "تعذّر على مخططك صياغة بطاقة. ربما انتهت الجلسة أو أن حصة المخطط المباشر منخفضة.",
  ],
  share: [
    "Couldn't share the card. The session may have ended or reached 32 cards.",
    "تعذّرت مشاركة البطاقة. ربما انتهت الجلسة أو بلغت 32 بطاقة.",
  ],
  review: [
    "Couldn't prepare this step. Confirm presence and load the files first.",
    "تعذّر تجهيز هذه الخطوة. أكّد حضورك وحمّل الملفات أولًا.",
  ],
  run: [
    "The step didn't finish, so the sandbox closed. Roll back to a checkpoint or load the files again.",
    "لم تكتمل الخطوة فأُغلقت البيئة المعزولة. ارجع إلى نقطة حفظ أو حمّل الملفات من جديد.",
  ],
  rollback: ["Couldn't roll back. Presence may have ended.", "تعذّر الرجوع. ربما انتهى الحضور."],
};
const joint = (op, v = "") => rpc("sandbox", "joint", MJ.live.grant.nonce, op, v);
const now = () => Math.floor(Date.now() / 1000);
const pad = (n) => String(n).padStart(2, "0");
const countdown = (s) => {
  const h = Math.floor(s / 3600),
    m = Math.floor((s % 3600) / 60);
  return h ? `${h}:${pad(m)}:${pad(s % 60)}` : `${pad(m)}:${pad(s % 60)}`;
};
function duration(secs) {
  const m = Math.round(secs / 60);
  if (m % 60) return ar ? minutes(m) : m + " minutes";
  const h = m / 60;
  return ar ? plural(h, "ساعة واحدة", "ساعتان", "ساعات", "ساعة") : h === 1 ? "1 hour" : h + " hours";
}
function avatar(name) {
  const first = name ? Array.from(western(name).trim())[0] || "?" : t("Y", "أ");
  return cls(el("span", text(first)), "mj-avatar" + (name ? "" : " me"));
}
function sectionHead(title, ...rest) {
  return cls(el("div", el("h2", title), ...rest), "mj-section-head");
}
function risk(r) {
  const k = {
    low: ["Low risk", "مخاطر منخفضة", "good"],
    medium: ["Medium risk", "مخاطر متوسطة", "warn"],
    high: ["High risk", "مخاطر مرتفعة", "bad"],
  }[r] || ["Risk not stated", "المخاطر غير محددة", ""];
  return pill(t(k[0], k[1]), k[2]);
}

// Polling. One refresh at a time; the page stops polling when another page opens.
async function majlisPage(out, r) {
  const root = cls(el("div"), "mj");
  Object.assign(MJ, { root, key: "", view: null, focus: null });
  // A half-done start flow keeps its answers, but trust may have changed on the Friends page meanwhile.
  if (MJ.start) delete MJ.start.friends;
  out.append(root);
  await majlisRefresh();
  const poll = async () => {
    if (r !== revision || MJ.root !== root) return;
    await majlisRefresh();
    setTimeout(poll, 1800);
  };
  setTimeout(poll, 1800);
}
const majlisRefresh = () => (MJ.chain = MJ.chain.then(refreshNow, refreshNow));
const repaint = () => ((MJ.key = ""), majlisRefresh());
async function refreshNow() {
  let v;
  try {
    v = await rpc("majlis", "view");
  } catch {
    MJ.stale = true;
    if (MJ.staleNode) MJ.staleNode.hidden = false;
    if (!MJ.view && MJ.key !== "offline") await paint("offline");
    return;
  }
  MJ.stale = false;
  if (MJ.staleNode) MJ.staleNode.hidden = true;
  const s = v.session;
  // Recap first: ending the session also ends the presence bound to it, which clears the checkpoints.
  if (MJ.live && (!s || !s.active || s.grant.nonce !== MJ.live.grant.nonce)) {
    MJ.ended = recap(MJ.live);
    if (MJ.ended.project) {
      const e=MJ.ended;
      try {
        await projectCall("local",e.project,e.nonce,JSON.stringify({checkpoint:e.checkpoint,steps:MJ.records.steps,recap:e.rows.map(([k,v])=>k+" · "+v).join("\n")}));
      } catch { say(t("Could not save the local recap.","تعذّر حفظ ملخص الجلسة محليًا."),true); }
    }
    MJ.live = MJ.spec = MJ.editing = null;
    MJ.endedByMe = false;
  }
  await readPresence();
  if (s && !s.active && MJ.endedByMe) MJ.endedByMe = false;
  if (s?.active) {
    if (MJ.live?.grant.nonce !== s.grant.nonce) {
      MJ.spec = MJ.editing = null;
      MJ.records = { specs: [], steps: [], decisions: [""], questions: [], next: [] };
    }
    MJ.live = s;
  }
  MJ.view = v;
  inviteWaiting = !!(s && s.incoming && !s.active);
  markInvite($('[data-k="nav-majlis"]'));
  const key = !s
    ? MJ.start
      ? "start"
      : MJ.ended
        ? "ended"
        : "lobby"
    : (s.active ? "live:" : s.incoming ? "in:" : "out:") + s.grant.nonce + (s.waiting ? ":" + s.waiting.why : "");
  if (key !== MJ.key) await paint(key);
  else if (s?.active) updateLive(s);
}
async function paint(key) {
  const root = MJ.root;
  MJ.key = key;
  MJ.staleNode = null;
  const s = MJ.view?.session,
    kind = key.split(":")[0];
  let parts;
  try {
    parts =
      kind === "lobby"
        ? lobby()
        : kind === "start"
          ? await startFlow()
          : kind === "ended"
            ? [endedView()]
            : kind === "offline"
              ? [offlineView()]
              : kind === "live"
                ? liveView(s)
                : [pendingView(s, kind === "in")];
  } catch {
    MJ.start = null;
    MJ.key = "";
    fail(ME.friends);
    return;
  }
  if (MJ.root !== root) return;
  root.replaceChildren(...parts);
  if (MJ.focus) root.querySelector(MJ.focus)?.focus();
  MJ.focus = null;
}

// No session: what a majlis is, how to start one, and the sandbox on its own.
function lobby() {
  const go = button(
    t("Start a majlis with a trusted friend", "ابدأ مجلسًا مع صديق موثوق"),
    async () => {
      MJ.ended = null;
      MJ.start = { step: 0, minutes: "60" };
      MJ.focus = ".mj-start input:enabled";
      await repaint();
    },
    "primary lg",
    ME.friends,
    "majlis",
  );
  const how = [
    ["Pick a trusted friend and agree on a goal and a time limit.", "اختر صديقًا موثوقًا واتفقا على هدف ومدة."],
    ["You both sign the terms. Each PC checks the other's signature.", "يوقّع كلاكما الشروط، ويتحقق كل جهاز من توقيع الآخر."],
    [
      "Your planners trade proposals and questions. Nothing is shared until you press Share.",
      "يتبادل مخططاكما المقترحات والأسئلة، ولا يُشارَك شيء حتى تضغط «مشاركة».",
    ],
    [
      "Approve a proposal as a spec, then run its steps one at a time in the sandbox.",
      "اعتمد مقترحًا كخطة عمل، ثم شغّل خطواتها واحدة تلو الأخرى في البيئة المعزولة.",
    ],
  ];
  return [
    cls(
      el(
        "section",
        cls(el("span", icon("majlis", 30)), "mj-emblem"),
        el("h2", t("No majlis running", "لا يوجد مجلس قائم")),
        hint(
          t(
            "A majlis is a time-boxed session with one trusted friend. Your AI planners trade ideas, you decide what becomes a spec, and each command you write and approve runs in a sealed sandbox on this PC. AI agents don't work inside the sandbox.",
            "المجلس جلسة محددة المدة مع صديق موثوق واحد. يتبادل مخططاكما الذكيان الأفكار، وتقرر أنت ما يصبح خطة عمل، ثم يُنفَّذ كل أمر تكتبه وتوافق عليه في بيئة معزولة على جهازك. ولا تعمل الوكلاء الذكية داخل هذه البيئة.",
          ),
          "muted",
        ),
        cls(el("ol", how.map(([en, a]) => el("li", t(en, a)))), "mj-how"),
        actions(go),
      ),
      "mj-intro",
    ),
    sandboxPanel(),
  ];
}

// Start flow: friend, goal and time, then sign. The friend signs on their own PC to begin.
const SPANS = [
  ["30", "30 minutes", "30 دقيقة"],
  ["60", "1 hour", "ساعة واحدة"],
  ["120", "2 hours", "ساعتان"],
  ["240", "4 hours", "4 ساعات"],
];
async function startFlow() {
  const st = MJ.start;
  st.friends ??= await rpc("friends");
  const ok = (f) => f.trust === "trusted" && !f.paused;
  const friend = st.friends.find((f) => f.id === st.friend && ok(f));
  if (!friend) Object.assign(st, { step: 0, friend: null });
  const names = [t("Friend", "الصديق"), t("Goal and time", "الهدف والمدة"), t("Sign", "التوقيع")];
  const progress = cls(
    el(
      "ol",
      names.map((n, i) => {
        const li = el("li", n);
        if (i < st.step) li.className = "done";
        if (i === st.step) li.setAttribute("aria-current", "step");
        return li;
      }),
    ),
    "progress three",
  );
  const to = (n, focus) => async () => {
    st.step = n;
    MJ.focus = focus;
    await repaint();
  };
  const cancel = button(t("Cancel", "إلغاء"), async () => {
    MJ.start = null;
    await repaint();
  }, "quiet");
  const back = (n) => button(t("Back", "السابق"), to(n, ".mj-start .btn.primary"));
  const error = cls(el("p"), "field-error");
  error.setAttribute("role", "alert");
  let body, nav;
  if (st.step === 0) {
    const next = button(t("Continue", "متابعة"), to(1, ".mj-start textarea"), "primary");
    next.disabled = !st.friend;
    const choices = st.friends.map((f) => {
      const input = el("input");
      Object.assign(input, { type: "radio", name: "mj-friend", value: f.id, disabled: !ok(f), checked: ok(f) && f.id === st.friend });
      input.onchange = () => {
        st.friend = f.id;
        next.disabled = false;
      };
      const sub = ok(f)
        ? [t("Trusted", "موثوق"), " · ", f.online ? t("Connected", "متصل") : t("Not connected right now", "غير متصل الآن")]
        : f.paused
          ? t("Paused for unusual volume", "موقوف مؤقتًا لنشاط غير معتاد")
          : [label(LEVELS, f.trust), t(": only trusted friends can join a majlis", ": المجلس للأصدقاء الموثوقين فقط")];
      return cls(el("label", input, el("b", text(f.alias)), el("span", sub)), "choice" + (ok(f) ? "" : " off"));
    });
    body = st.friends.length
      ? [
          cls(
            el("fieldset", el("legend", t("Who do you want to plan with?", "مع من تريد أن تخطط؟")), ...choices),
            "choices",
          ),
          st.friends.some(ok)
            ? null
            : cls(
                el(
                  "div",
                  icon("alert", 18),
                  el(
                    "div",
                    hint(
                      t(
                        "Only trusted friends can join a majlis. You can raise a friend's trust on the Friends page.",
                        "المجلس للأصدقاء الموثوقين فقط، ويمكنك رفع مستوى ثقة صديق من صفحة الأصدقاء.",
                      ),
                    ),
                    actions(button(t("Open Friends", "فتح الأصدقاء"), () => show(2), "", null, "friends")),
                  ),
                ),
                "warn-box",
              ),
        ]
      : [
          empty(
            "friends",
            t("No friends yet", "لا يوجد أصدقاء بعد"),
            t(
              "A majlis needs a trusted friend. Pair first, then mark them as trusted on the Friends page.",
              "يحتاج المجلس إلى صديق موثوق. اقترن أولًا ثم اجعله موثوقًا من صفحة الأصدقاء.",
            ),
            primary(t("Start pairing", "ابدأ الإقران"), () => show(1)),
          ),
        ];
    nav = [cancel, next];
  } else if (st.step === 1) {
    const scope = el("textarea");
    Object.assign(scope, { rows: 3, maxLength: 512, dir: "auto", value: st.scope || "" });
    const goal = labelled(
      t("What do you want to plan together?", "ما الذي تريدان التخطيط له معًا؟"),
      scope,
      t("You both see this goal, and your planners only plan within it.", "يرى كلاكما هذا الهدف، ولا يخطط مخططاكما إلا ضمنه."),
    );
    const ws = field(t("Project and version", "المشروع والإصدار"), {
      placeholder: t("For example: Walking guide v1", "مثال: دليل المشي، الإصدار 1"),
      help: t(
        "A label you both recognise. Kinlink doesn't fetch or check any files.",
        "اسم يعرفه كلاكما. لا يجلب Kinlink أي ملفات ولا يتحقق منها.",
      ),
    });
    ws.i.maxLength = 128;
    ws.i.value = st.workspace || "";
    // The owner's own projects, to choose from. Their friend learns the one name that is signed.
    const mine = el("datalist", ...(THINGS ?? (await thingsLoad())).things.filter((x) => x.kind === "project").slice(0, 200).map((x) => Object.assign(el("option"), { value: [...x.name].slice(0, 120).join("") })));
    mine.id = "my-projects";
    ws.i.setAttribute("list", mine.id);
    ws.n.append(mine);
    const chips = SPANS.map(([v, en, a]) => {
      const input = el("input");
      Object.assign(input, { type: "radio", name: "mj-span", value: v, checked: v === st.minutes });
      input.onchange = () => (st.minutes = v);
      return cls(el("label", input, t(en, a)), "chip");
    });
    const keepText = () => {
      st.scope = scope.value.trim();
      st.workspace = ws.value;
    };
    for (const i of [scope, ws.i]) i.addEventListener("input", () => (error.textContent = ""));
    body = [
      goal,
      ws.n,
      cls(
        el(
          "fieldset",
          el("legend", t("Time limit", "المدة")),
          cls(el("div", chips), "chip-row"),
          help(
            t(
              "The majlis ends by itself when time runs out. Either of you can end it sooner.",
              "ينتهي المجلس تلقائيًا عند انتهاء المدة، ويمكن لأي منكما إنهاؤه قبل ذلك.",
            ),
          ),
        ),
        "choices chips",
      ),
      error,
    ];
    nav = [
      button(t("Back", "السابق"), async () => {
        keepText();
        await to(0, ".mj-start input:checked")();
      }),
      button(
        t("Continue", "متابعة"),
        async () => {
          keepText();
          if (!st.scope || !st.workspace || HIDDEN.test((st.scope + st.workspace).replace(/[\u200c\u200d\ufe0f]/g, ""))) {
            error.textContent =
              !st.scope || !st.workspace
                ? t("Write the goal and the project name.", "اكتب الهدف واسم المشروع.")
                : t(
                    "Remove the hidden formatting characters from the goal or project name.",
                    "احذف رموز التنسيق المخفية من الهدف أو اسم المشروع.",
                  );
            (st.scope ? ws.i : scope).focus();
            return;
          }
          await to(2, ".mj-start .btn.primary")();
        },
        "primary",
      ),
    ];
  } else {
    const ends = now() + Number(st.minutes) * 60;
    body = [
      cls(
        el(
          "dl",
          [
            [t("With", "مع"), text(friend.alias)],
            [t("Goal", "الهدف"), text(st.scope)],
            [t("Project", "المشروع"), text(st.workspace)],
            [t("Time limit", "المدة"), duration(Number(st.minutes) * 60) + t(` · until about ${hhmm(ends)}`, ` · حتى نحو ${hhmm(ends)}`)],
            [t("Cards", "البطاقات"), t("Up to 32 from each of you", "حتى 32 بطاقة من كل منكما")],
          ].map(([k, v]) => el("div", el("dt", k), el("dd", v))),
        ),
        "kv",
      ),
      hint([
        t("Signing uses this PC's key. ", "يستخدم التوقيع مفتاح جهازك. "),
        t("", "يتحقق جهاز "),
        text(friend.alias),
        t(
          "'s PC checks your signature, then they sign the same terms to begin.",
          " من توقيعك، ثم يلزم توقيع الطرف الآخر على الشروط نفسها لتبدأ الجلسة.",
        ),
      ]),
    ];
    const sign = button(
      t("Sign and invite", "توقيع ودعوة"),
      withFriend(friend, async () => {
        const sent = await rpc("majlis", "offer", friend.id, st.workspace, st.scope, st.minutes);
        MJ.start = null;
        MJ.focus = ".mj-pending h2";
        await repaint();
        say(sent?.waiting ? t("Invitation signed. It goes out as soon as your friend can be reached.", "وُقّعت الدعوة، وتُرسل حالما يمكن الوصول إلى صديقك.") : t("Invitation signed and sent.", "وُقّعت الدعوة وأُرسلت."));
      }),
      "primary",
      ME.offer,
      "sign",
    );
    body.push(readyList(friend, sign));
    nav = [back(1), sign];
  }
  return [
    card(
      t("Start a majlis", "ابدأ مجلسًا"),
      { tone: "mj-start" },
      progress,
      ...body,
      cls(el("div", ...nav), "actions split"),
    ),
  ];
}

/// What an invitation needs, looked up before it is signed and again every few seconds while the page is open.
function readyList(f, sign) {
  const list = cls(el("ul"), "conn-test"), box = cls(el("section", el("h3", t("Before you sign", "قبل التوقيع")), list), "mj-ready");
  const line = (ok, said, act) => cls(el("li", icon(ok === true ? "check" : ok === false ? "close" : "timer", 18), el("span", said), act), ok === true ? "ok" : ok === false ? "bad" : "");
  const n = () => text(f.alias);
  const paint = (v) => {
    const look = v?.look, why = look?.why, away = why === "offline" || why === "relay_unreachable";
    const other = why && !away ? why : Math.abs(look?.clock ?? 0) > 300 ? "clock_off" : null;
    const lines = [
      line(true, t(["You set ", n(), " to Trusted"], ["جعلت ", n(), " موثوقًا"])),
      !look
        ? line(null, t(["Looking for ", n(), "…"], ["جارٍ البحث عن ", n(), "…"]))
        : v.online
          ? line(true, t([n(), " is connected"], [n(), " متصل"]))
          : line(null, why === "relay_unreachable" ? reasonText(why, f) : t([n(), " isn't connected now. The invitation waits for them."], [n(), " غير متصل الآن. ستنتظره الدعوة."])),
      look?.trusts === true ? line(true, t([n(), " set you to Trusted"], ["جعلك ", n(), " موثوقًا"])) : look?.trusts === false ? line(false, reasonText("not_trusted_by_friend", f), askTrustButton(f)) : null,
      look?.old ? line(null, t([n(), " has an older Kinlink. The invitation still works if they set you to Trusted."], ["لدى ", n(), " إصدار أقدم من Kinlink. تصل الدعوة إن كان قد جعلك موثوقًا."])) : null,
      other ? line(false, reasonText(other, f), reasonAction(other, f)) : null,
    ];
    list.replaceChildren(...lines.filter(Boolean));
    sign.disabled = look?.trusts === false || !!other;
  };
  paint(null);
  const again = async () => {
    const v = await rpc("look", f.id).catch(() => null);
    if (!box.isConnected && !first) return;
    first = false;
    if (v) paint(v);
    setTimeout(() => box.isConnected && void again(), 5000);
  };
  let first = true;
  void again();
  return box;
}
// Signatures and terms. A session starts only when both PCs have signed the same terms.
function signature(who, done) {
  return cls(
    el(
      "div",
      cls(el("span", icon(done ? "check" : "sign", 18)), "mj-sig-mark"),
      el("div", el("b", who), el("span", done ? t("Signed", "تم التوقيع") : t("Not signed yet", "بانتظار التوقيع"))),
    ),
    "mj-sig" + (done ? " done" : ""),
  );
}
function termsList(g) {
  return cls(
    el(
      "dl",
      [
        [t("Goal", "الهدف"), text(g.scope)],
        [t("Project", "المشروع"), text(g.workspace)],
        [t("Time limit", "المدة"), duration(g.end - g.start) + t(` · until ${hhmm(g.end)}`, ` · حتى ${hhmm(g.end)}`)],
        [t("Cards", "البطاقات"), t("Up to 32 from each of you", "حتى 32 بطاقة من كل منكما")],
      ].map(([k, v]) => el("div", el("dt", k), el("dd", v))),
    ),
    "kv",
  );
}
function signedTerms(g) {
  const day = (s) =>
    western(
      new Date(s * 1000).toLocaleString(ar ? "ar-SA-u-nu-latn-ca-gregory" : "en-GB", {
        dateStyle: "medium",
        timeStyle: "short",
      }),
    );
  return cls(
    el(
      "details",
      el("summary", icon("sign", 16), t("Signed terms", "الشروط الموقّعة")),
      cls(
        el(
          "dl",
          [
            [t("Starts", "البداية"), day(g.start)],
            [t("Ends", "النهاية"), day(g.end)],
            [t("Goal", "الهدف"), text(g.scope)],
            [t("Project", "المشروع"), text(g.workspace)],
            [t("Cards each", "بطاقات كل طرف"), String(g.turns ?? 32)],
            [t("Session ID", "معرّف الجلسة"), fp(g.nonce, "fp sm")],
          ].map(([k, v]) => el("div", el("dt", k), el("dd", v))),
        ),
        "kv",
      ),
      help(
        t(
          "Both PCs signed exactly these terms with their own keys. The revision is a label you agreed on; Kinlink doesn't check files against it.",
          "وقّع الجهازان هذه الشروط نفسها بمفتاحيهما. الإصدار اسم اتفقتما عليه، ولا يطابق Kinlink الملفات معه.",
        ),
      ),
      el("details", el("summary", t("Exact signed data", "البيانات الموقّعة كما هي")), preview(g)),
    ),
    "mj-terms",
  );
}
function pendingView(s, incoming) {
  const g = s.grant, w = s.waiting, friend = { id: s.peerId, alias: s.peer, trust: "trusted" };
  const retry = async () => {
    try {
      await rpc("majlis", "retry", g.nonce);
    } finally {
      await repaint();
    }
  };
  const end = button(
    incoming ? t("Decline", "رفض") : t("Cancel invitation", "إلغاء الدعوة"),
    async () => {
      await rpc("majlis", "end", g.nonce);
      await majlisRefresh();
      say(incoming ? t("Invitation declined.", "رُفضت الدعوة.") : t("Invitation cancelled.", "أُلغيت الدعوة."));
    },
    incoming ? "" : "danger",
    ME.end,
  );
  const join = incoming
    ? button(
        t("Sign and join", "توقيع وانضمام"),
        async () => {
          try {
            await withFriend(friend, () => rpc("majlis", "accept", g.nonce))();
          } finally {
            MJ.focus = ".mj-composer textarea";
            await majlisRefresh();
          }
        },
        "primary lg",
        ME.accept,
        "sign",
      )
    : null;
  return card(
    incoming
      ? t([text(s.peer), " invited you to a majlis"], ["دعوة إلى مجلس من ", text(s.peer)])
      : w
        ? t(["Waiting for ", text(s.peer)], ["بانتظار ", text(s.peer)])
        : t(["Waiting for ", text(s.peer), " to sign"], ["بانتظار توقيع ", text(s.peer)]),
    {
      tag: pill(incoming ? t("Your signature needed", "بانتظار توقيعك") : w ? (w.trying ? t("Not delivered yet", "لم تصل بعد") : t("Couldn't be delivered", "تعذّر إيصالها")) : t("Invitation sent", "أُرسلت الدعوة"), w && !w.trying ? "bad" : "warn"),
      tone: incoming ? "hero mj-pending mj-invite" : "wait mj-pending",
    },
    cls(
      el(
        "div",
        incoming ? signature(text(s.peer), true) : signature(t("You", "أنت"), true),
        cls(el("span"), "mj-sig-line"),
        incoming ? signature(t("You", "أنت"), false) : signature(text(s.peer), false),
      ),
      "mj-sigs",
    ),
    termsList(g),
    w ? el("div", hint(reasonText(w.why, friend) || t(...ME.offer)), w.trying ? hint(t(`Kinlink delivers the invitation by itself as soon as that changes, until ${hhmm(g.end)}.`, `يوصل Kinlink الدعوة تلقائيًا حالما يتغير ذلك، حتى ${hhmm(g.end)}.`), "muted") : actions(reasonAction(w.why, friend), button(t("Try again", "إعادة المحاولة"), retry, "", ME.offer))) : null,
    w ? null : hint(
      incoming
        ? t(
            `Signing joins the majlis until ${hhmm(g.end)}. Either of you can end it at any time, and nothing runs on this PC unless you approve it.`,
            `بالتوقيع تنضم إلى المجلس حتى ${hhmm(g.end)}. يمكن لأي منكما إنهاؤه في أي وقت، ولا يُشغَّل شيء على جهازك دون موافقتك.`,
          )
        : t(
            [text(s.peer), ` sees the invitation on their Majlis page. It lapses at ${hhmm(g.end)} if it isn't signed.`],
            ["تظهر الدعوة في صفحة المجلس لدى ", text(s.peer), `، وتسقط الساعة ${hhmm(g.end)} إن لم تُوقَّع.`],
          ),
    ),
    actions(join, end),
    signedTerms(g),
  );
}

// Live session: the bar, two lanes of cards, then the work that runs in the sandbox.
const suggestMinutes = () => Math.min(120, Math.max(15, Math.ceil(((MJ.live?.grant.end ?? 0) - now()) / 60)));
function barView(s) {
  const g = s.grant,
    time = el("b"),
    sub = el("span"),
    drain = cls(el("span", el("span")), "mj-drain"),
    clock = cls(el("div", icon("timer", 18), el("div", el("div", time, sub), drain)), "mj-clock");
  // Ending must stay available during a planner turn or a sandbox command, so it skips the busy lock.
  const end = el("button", icon("close", 18), t("End session", "إنهاء الجلسة"));
  end.type = "button";
  end.className = "btn danger";
  end.onclick = async () => {
    MJ.endedByMe = true;
    try {
      await rpc("majlis", "end", g.nonce);
    } catch {
      fail(ME.end);
    } finally {
      await majlisRefresh();
    }
  };
  const stale = cls(
    el("p", t("Updates pause while Kinlink isn't the window in front.", "تتوقف التحديثات حين لا تكون نافذة Kinlink في المقدمة.")),
    "help mj-stale",
  );
  stale.hidden = !MJ.stale;
  MJ.staleNode = stale;
  const node = cls(
    el(
      "section",
      cls(el("div", avatar(s.peer), el("div", el("b", text(s.peer)), cls(el("span", text(g.scope)), "mj-goal"))), "mj-who"),
      clock,
      presenceChip(suggestMinutes),
      end,
      stale,
    ),
    "mj-bar",
  );
  node.setAttribute("aria-label", t("Session", "الجلسة"));
  return everySecond(node, () => {
    const total = Math.max(1, g.end - g.start),
      left = Math.max(0, g.end - now());
    time.textContent = countdown(left);
    sub.textContent = t(` left · ends ${hhmm(g.end)}`, ` متبقية · تنتهي ${hhmm(g.end)}`);
    drain.style.setProperty("--left", String(Math.min(1, left / total)));
    clock.classList.toggle("low", left < 300);
  });
}
function plannerLine(cost) {
  if (!cost || cost.class === "fixture")
    return [t("Planner: Built-in · cost class free", "المخطط: المدمج · فئة التكلفة: مجانية"), false];
  const band = {
    GREEN: ["quota fine", "الحصة جيدة"],
    AMBER: ["quota getting low", "الحصة تقترب من حدها"],
    RED: ["quota too low", "الحصة منخفضة جدًا"],
  }[cost.band] || ["quota unknown", "الحصة غير معروفة"];
  return [
    t(
      `Planner: Claude · cost class light, up to $0.25 a turn · ${band[0]}`,
      `المخطط: Claude · فئة التكلفة: خفيفة، حتى 0.25 دولار للدور · ${band[1]}`,
    ),
    cost.allowed === false,
  ];
}
function cardView(c, side, s, draft = false) {
  const by =
    side === "theirs"
      ? [t("From ", "من "), text(s.peer)]
      : draft
        ? t("Private draft: only you can see it", "مسودة خاصة: لا يراها غيرك")
        : t("Shared by you", "مشاركتك");
  const proposal = c.type === "Proposal";
  const head = cls(
    el(
      "div",
      cls(el("span", icon(proposal ? "list" : "question", 16), proposal ? t("Proposal", "مقترح") : t("Question", "سؤال")), "mj-kind"),
      proposal ? risk(c.risk) : null,
    ),
    "mj-card-head",
  );
  const body = proposal
    ? [
        el("h3", text(c.title)),
        cls(el("ol", (c.steps || []).map((x) => el("li", text(x)))), "mj-ref-steps"),
        c.rationale ? hint(text(c.rationale), "muted") : null,
        c.files_touched?.length
          ? cls(el("div", cls(el("span", t("Files", "الملفات")), "muted"), ...c.files_touched.map(code)), "mj-files")
          : null,
        draft
          ? null
          : actions(
              button(t("Approve as spec", "اعتماد كخطة عمل"), () => openEditor(c, side, s), side === "theirs" ? "primary" : "", null, "check"),
              c.steps?.length ? button(t("Make a board", "إنشاء لوحة"), () => openBoard("steps", JSON.stringify({ name: String(c.title).slice(0, 60), about: [c.rationale, c.files_touched?.length ? "Files: " + c.files_touched.join(", ") : ""].filter(Boolean).join("\n\n").slice(0, 1900), steps: c.steps.slice(0, 24) })), "", null, "boards") : null,
            ),
      ]
    : [
        el("h3", text(c.text)),
        cls(el("div", (c.options || []).map((o) => button(text(o), () => answer(c.text, o)))), "mj-options"),
        help(t("Pick an answer to pass it to your planner.", "اختر إجابة لتمريرها إلى مخططك.")),
      ];
  return cls(el("article", cls(el("p", by), "mj-by"), head, ...body), `mj-card ${side}${draft ? " draft" : ""}`);
}
function answer(q, o) {
  if (!MJ.note) return;
  MJ.note.value = western(q) + " — " + western(o);
  MJ.note.focus();
}
function liveView(s) {
  const g = s.grant;
  const note = el("textarea");
  Object.assign(note, { rows: 3, maxLength: 4096, dir: "auto" });
  MJ.note = note;
  const line = cls(el("p"), "help mj-planner");
  const ask = button(
    t("Ask my planner", "اسأل مخططي"),
    async () => {
      // The spinner stays until the turn returns; a live turn can take up to 45 seconds.
      MJ.thinking = true;
      MJ.lanes.sig = "";
      updateLive(MJ.live);
      try {
        await rpc("majlis", "plan", g.nonce, note.value);
        note.value = "";
      } finally {
        MJ.thinking = false;
        MJ.lanes.sig = "";
        await majlisRefresh();
      }
    },
    "primary",
    ME.plan,
  );
  const composer = cls(
    el(
      "div",
      labelled(
        t("Note to your planner", "ملاحظة لمخططك"),
        note,
        t(
          "Private. Your planner sees the goal, the last six cards and this note, then drafts one card for you to check.",
          "خاصة. يرى مخططك الهدف وآخر ست بطاقات وهذه الملاحظة، ثم يصوغ بطاقة واحدة لتراجعها.",
        ),
      ),
      cls(el("div", ask, line), "row"),
    ),
    "mj-composer",
  );
  MJ.lanes = { cards: cls(el("div"), "mj-cards"), draft: cls(el("div"), "mj-cards"), line, sig: "" };
  const lanes = cls(
    el(
      "div",
      cls(el("div", avatar(s.peer), el("div", el("b", text(s.peer)), help(t("Cards they shared", "البطاقات الواردة")))), "mj-lane"),
      cls(el("div", avatar(null), el("div", el("b", t("You", "أنت")), help(t("Your drafts and shared cards", "مسوداتك وما شاركته")))), "mj-lane"),
    ),
    "mj-lanes",
  );
  updateLive(s);
  return [
    barView(s),
    signedTerms(g),
    picturesView(s),
    cls(
      el(
        "section",
        sectionHead(t("Planning", "التخطيط")),
        lanes,
        cls(el("div", MJ.lanes.cards, MJ.lanes.draft, composer), "mj-timeline"),
      ),
      "mj-plan",
    ),
    workView(),
    githubPanel(),
  ];
}
function updateLive(s) {
  MJ.live = s;
  refreshPictures();
  const L = MJ.lanes,
    cost = MJ.view?.cost;
  const sig = JSON.stringify([s.history, s.draft, cost, !!MJ.thinking]);
  if (!L || sig === L.sig) return;
  L.sig = sig;
  const [line, warn] = plannerLine(cost);
  L.line.textContent = line;
  L.line.classList.toggle("warn-line", warn);
  L.cards.replaceChildren(
    ...(s.history.length
      ? s.history.map(([mine, c]) => cardView(c, mine ? "mine" : "theirs", s))
      : [
          cls(
            el(
              "p",
              t(
                [
                  "No cards yet. Ask your planner for a first idea, or wait for ",
                  text(s.peer),
                  "'s.",
                ],
                ["لا بطاقات بعد. اطلب من مخططك فكرة أولى، أو انتظر ما يشاركه ", text(s.peer), "."],
              ),
            ),
            "mj-quiet help",
          ),
        ]),
  );
  if (MJ.thinking)
    return L.draft.replaceChildren(
      cls(el("div", spinner(t("Your planner is drafting a card…", "يصوغ مخططك بطاقة…"))), "mj-card mine draft mj-thinking"),
    );
  if (!s.draft) return L.draft.replaceChildren();
  const sent = s.history.filter(([mine]) => mine).length;
  const art = cardView(s.draft[1], "mine", s, true);
  art.append(
    cls(
      el(
        "div",
        button(
          t(["Share with ", text(s.peer)], ["مشاركة مع ", text(s.peer)]),
          async () => {
            await rpc("majlis", "share", s.grant.nonce, s.draft[0]);
            await majlisRefresh();
            say(t("Card shared.", "تمت مشاركة البطاقة."));
          },
          "primary",
          ME.share,
          "send",
        ),
        help(t(`${sent} of 32 shared so far`, `شاركت ${sent} من 32 حتى الآن`)),
      ),
      "actions",
    ),
  );
  L.draft.replaceChildren(art);
}

// Approved work: readiness, the spec editor or its steps, and the checkpoint list.
function workView() {
  const steps = cls(el("div"), "mj-steps-area"),
    cps = cls(el("aside"), "mj-checkpoints");
  cps.setAttribute("aria-label", t("Checkpoints", "نقاط الحفظ"));
  MJ.stepsArea = steps;
  const node = cls(
    el(
      "section",
      sectionHead(
        t("Approved steps", "الخطوات المعتمدة"),
        help(
          t(
            "Nothing from the planners runs by itself. You turn a proposal into a spec, write each command, and approve each run.",
            "لا يُشغَّل شيء من المخططين تلقائيًا: تحوّل المقترح إلى خطة عمل، وتكتب كل أمر، وتوافق على كل تشغيل.",
          ),
        ),
      ),
      boxReady(false),
      cls(el("div", steps, cps), "mj-work-grid"),
    ),
    "card mj-work",
  );
  return onBox(node, () => {
    drawSteps();
    drawCheckpoints(cps);
  });
}
function openEditor(c, side, s) {
  const base = c
    ? {
        title: c.title,
        from: side,
        peer: s?.peer,
        risk: c.risk,
        rationale: c.rationale,
        files: c.files_touched || [],
        steps: (c.steps || []).map((name) => ({ name, cmd: "" })),
      }
    : { ...MJ.spec, steps: MJ.spec.steps.map(({ name, cmd }) => ({ name, cmd })) };
  MJ.editing = editorView(base, !c);
  drawSteps();
  MJ.editing.node.scrollIntoView({ block: "start" });
  MJ.editing.focus();
}
function editorView(base, editing) {
  const title = field(t("Spec title", "عنوان خطة العمل"));
  title.i.maxLength = 160;
  title.i.value = western(base.title || "");
  const rows = cls(el("ol"), "mj-edit-steps"),
    items = [];
  const addRow = (name = "", cmd = "") => {
    const n = field(t("Step", "الخطوة")),
      c = field(t("Command to run in the sandbox", "الأمر الذي يُشغَّل في البيئة المعزولة"), {
        dir: "ltr",
        placeholder: "sh scripts/check.sh",
      });
    n.i.maxLength = 320;
    n.i.value = western(name);
    c.i.maxLength = 4096;
    c.i.value = cmd;
    c.i.classList.add("mono");
    const item = { n, c };
    const rm = button(icon("close", 16), () => {
      items.splice(items.indexOf(item), 1);
      li.remove();
      (items.at(-1)?.n.i || add).focus();
    }, "quiet icon-only");
    rm.setAttribute("aria-label", t("Remove this step", "إزالة هذه الخطوة"));
    const li = el("li", cls(el("div", n.n, c.n), "mj-edit-fields"), rm);
    items.push(item);
    rows.append(li);
  };
  base.steps.forEach((x) => addRow(x.name, x.cmd));
  const add = button(t("Add a step", "إضافة خطوة"), () => {
    addRow();
    items.at(-1).n.i.focus();
  }, "quiet", null, "plus");
  const error = cls(el("p"), "field-error");
  error.setAttribute("role", "alert");
  const save = button(
    t("Save spec", "حفظ خطة العمل"),
    async () => {
      const steps = items.map((x) => ({ name: x.n.value, cmd: x.c.value }));
      const missing = !title.value || !steps.length || steps.some((x) => !x.name || !x.cmd);
      const hidden = steps.some((x) => HIDDEN.test(x.cmd));
      if (missing || hidden) {
        error.textContent = hidden
          ? t("A command contains hidden direction characters. Type it again by hand.", "يحتوي أحد الأوامر على رموز اتجاه مخفية، فاكتبه من جديد بيدك.")
          : t("Give the spec a title, and give every step a name and a command.", "أعطِ خطة العمل عنوانًا، وأعطِ كل خطوة اسمًا وأمرًا.");
        (items.find((x) => !x.n.value)?.n.i || items.find((x) => !x.c.value || HIDDEN.test(x.c.value))?.c.i || title.i).focus();
        return;
      }
      const specTitle = title.value;
      const hash = await specHash({title: specTitle, steps});
      MJ.spec = {
        hash,
        title: specTitle,
        from: base.from,
        peer: base.peer,
        steps: steps.map((x) => ({ ...x, state: "ready", epoch: -1 })),
      };
      MJ.records.specs.push({title: specTitle, hash});
      MJ.editing = null;
      drawSteps();
      MJ.stepsArea.querySelector(".mj-step .btn")?.focus();
      say(t("Spec saved. Run the steps one at a time.", "حُفظت خطة العمل. شغّل الخطوات واحدة تلو الأخرى."));
    },
    "primary",
    null,
    "check",
  );
  const cancel = button(t("Cancel", "تراجع"), () => {
    MJ.editing = null;
    drawSteps();
  });
  const source =
    base.from === "theirs"
      ? [t("Based on the proposal from ", "مبنية على مقترح من "), text(base.peer || "")]
      : t("Based on your planner's proposal", "مبنية على مقترح مخططك");
  rows.addEventListener("input", () => (error.textContent = ""));
  title.i.addEventListener("input", () => (error.textContent = ""));
  const node = cls(
    el(
      "div",
      cls(
        el(
          "div",
          el("div", el("h3", editing ? t("Edit spec", "تعديل خطة العمل") : t("New spec", "خطة عمل جديدة")), help(source)),
          base.risk ? risk(base.risk) : null,
        ),
        "mj-editor-head",
      ),
      title.n,
      cls(
        el(
          "div",
          icon("box", 18),
          hint(
            t(
              "Commands are never copied from cards. Write each one yourself; it runs only after you approve it, inside the sandbox.",
              "لا تُنسخ الأوامر من البطاقات أبدًا. اكتب كل أمر بنفسك، ولن يُشغَّل إلا بعد موافقتك وداخل البيئة المعزولة.",
            ),
          ),
        ),
        "mj-rule",
      ),
      rows,
      actions(add),
      base.rationale
        ? el("details", el("summary", t("Why it was proposed", "سبب الاقتراح")), hint(text(base.rationale), "muted"))
        : null,
      base.files?.length
        ? cls(el("div", cls(el("span", t("Files it mentions", "الملفات المذكورة")), "muted"), ...base.files.map(code)), "mj-files")
        : null,
      MJ.spec && !editing ? help(t("Saving replaces your current spec. Checkpoints stay.", "الحفظ يستبدل خطة العمل الحالية، وتبقى نقاط الحفظ.")) : null,
      error,
      actions(save, cancel),
    ),
    "mj-editor",
  );
  return { node, focus: () => (items.find((x) => !x.c.value)?.c.i || title.i).focus() };
}
const shown = (st) => (st.epoch === BOX.epoch ? st.state : "ready");
function drawSteps() {
  const area = MJ.stepsArea;
  if (!area) return;
  if (MJ.editing) {
    if (area.firstChild !== MJ.editing.node) area.replaceChildren(MJ.editing.node);
    return;
  }
  if (!MJ.spec)
    return area.replaceChildren(
      cls(
        el(
          "div",
          icon("list", 26),
          el("h3", t("No spec yet", "لا توجد خطة عمل بعد")),
          hint(
            t(
              "Choose Approve as spec on a proposal above. You write the commands yourself; nothing is copied from the cards.",
              "اختر «اعتماد كخطة عمل» على أحد المقترحات أعلاه. تكتب الأوامر بنفسك، ولا يُنسخ شيء من البطاقات.",
            ),
            "muted",
          ),
        ),
        "empty inline mj-nospec",
      ),
    );
  const full = BOX.checkpoints.length >= 32;
  // The sandbox holds one reviewed command at a time, so one step is reviewed or run at a time.
  const busy = MJ.spec.steps.some((x) => ["review", "running"].includes(shown(x)));
  const ready = presenceOn() && BOX.files && !BOX.broken && !full && !busy;
  const next = MJ.spec.steps.findIndex((x) => shown(x) !== "done");
  area.replaceChildren(
    ...[
    cls(
      el(
        "div",
        el(
          "div",
          el("h3", text(MJ.spec.title)),
          pill([t("Locked ", "مقفلة "), ltr(MJ.spec.hash.slice(0,12))]),
          help(
            MJ.spec.from === "theirs"
              ? [t("From the proposal by ", "من مقترح "), text(MJ.spec.peer || "")]
              : t("From your planner's proposal", "من مقترح مخططك"),
          ),
        ),
        button(t("Edit spec", "تعديل خطة العمل"), () => openEditor(null), "quiet", null, "sign"),
      ),
      "mj-spec-head",
    ),
    ready || busy
      ? null
      : help(
          full
            ? t("The sandbox holds 32 checkpoints. Load the files again to keep going.", "تتسع البيئة لـ 32 نقطة حفظ. حمّل الملفات من جديد للمتابعة.")
            : t("Steps run once you're present and the files are loaded.", "تعمل الخطوات بعد تأكيد حضورك وتحميل الملفات."),
        ),
    cls(el("ol", MJ.spec.steps.map((st, i) => stepView(st, i, ready, i === next))), "mj-run"),
    ].filter(Boolean),
  );
}
function stepView(st, i, ready, next) {
  const cur = shown(st);
  const status = {
    ready: t("Not run yet", "لم تُشغَّل بعد"),
    review: t("Check the exact command, then approve it.", "راجع الأمر كما هو ثم وافق عليه."),
    running: null,
    done: t(`Done at ${hhmm(st.at)} · checkpoint ${st.checkpoint}`, `اكتملت الساعة ${hhmm(st.at)} · نقطة الحفظ ${st.checkpoint}`),
    undone: t(`Rolled back · it made checkpoint ${st.checkpoint}`, `تم التراجع عنها · أنشأت نقطة الحفظ ${st.checkpoint}`),
    failed: t("Failed, so the sandbox closed.", "فشلت، فأُغلقت البيئة المعزولة."),
  }[cur];
  const run = button(
    cur === "done" || cur === "undone" ? t("Run again", "تشغيل مجددًا") : t("Run in sandbox", "تشغيل في البيئة"),
    async () => {
      await checkSpec(st);
      const r = await joint("review", st.cmd);
      Object.assign(st, { state: "review", token: r.token, reviewed: String(r.spec ?? st.cmd), epoch: BOX.epoch });
      drawSteps();
      MJ.stepsArea.querySelector(".mj-step.review .boundary .btn.primary")?.focus();
    },
    next && cur !== "review" ? "primary" : "",
    ME.review,
    "play",
  );
  run.disabled = !ready || cur === "review" || cur === "running";
  // Notes from an earlier sandbox don't carry over to a fresh one.
  if (st.boxEpoch !== BOX.epoch) Object.assign(st, { boxEpoch: BOX.epoch, copyNode: copyOutBlock(), effectNode: null });
  const copyToggle = button(
    st.copyOpen ? t("Hide copy out", "إخفاء النسخ للخارج") : t("Copy a file out", "نسخ ملف للخارج"),
    () => {
      st.copyOpen = !st.copyOpen;
      drawSteps();
    },
    "quiet",
    null,
    "copy",
  );
  copyToggle.disabled = (!ready && !st.copyOpen) || cur === "running";
  const slots = [];
  if (cur === "review") {
    const a = approval(
      t("Run this exact command once?", "تشغيل هذا الأمر كما هو لمرة واحدة؟"),
      [
        el("pre", text(escapeHidden(st.reviewed), true)),
        help(
          t(
            "It runs offline in the sandbox as an unprivileged user. Kinlink saves a checkpoint when it finishes.",
            "يعمل دون اتصال داخل البيئة المعزولة بصلاحيات محدودة، ويحفظ Kinlink نقطة حفظ عند انتهائه.",
          ),
        ),
      ],
      t("Approve and run once", "موافقة وتشغيل لمرة واحدة"),
      () => runStep(st),
      () => {
        st.state = "ready";
        drawSteps();
      },
      ME.run,
    );
    slots.push(a.node);
    if (withOrca()) slots.push(orcaStep(st));
  }
  if (cur === "running") slots.push(spinner(t("Running in the sandbox…", "جارٍ التشغيل في البيئة المعزولة…")));
  if (cur === "done" && st.output)
    slots.push(el("details", el("summary", t("Output", "المخرجات")), el("pre", text(st.output, true))));
  if (st.effectNode?.firstChild) slots.push(st.effectNode);
  if (st.copyOpen) slots.push(st.copyNode);
  return cls(
    el(
      "li",
      cls(el("span", cur === "done" ? icon("check", 16) : String(i + 1)), "mj-step-mark"),
      el(
        "div",
        el("b", text(st.name)),
        code(st.cmd),
        status ? help(status) : null,
        actions(run, copyToggle),
        ...slots,
      ),
    ),
    "mj-step " + cur,
  );
}
// Exact previews show hidden characters and non-Latin digits by code point.
const escapeHidden = revealLines;
async function runStep(st) {
  st.state = "running";
  drawSteps();
  let r;
  try {
    await checkSpec(st);
    r = await joint("approve", st.token);
  } catch (e) {
    st.state = "failed";
    BOX.broken = true;
    boxChanged();
    throw e;
  }
  Object.assign(st, {
    state: "done",
    checkpoint: r.checkpoint,
    output: String(r.output ?? ""),
    at: now(),
    epoch: BOX.epoch,
  });
  MJ.records.steps.push({index: MJ.spec.steps.indexOf(st)+1, checkpoint: r.checkpoint, hash: MJ.spec.hash});
  BOX.checkpoints = BOX.checkpoints.filter((c) => c.n < r.checkpoint).concat({ n: r.checkpoint, step: st.name, at: st.at });
  BOX.current = r.checkpoint;
  BOX.broken = false;
  st.boxEpoch = BOX.epoch;
  st.effectNode = el("div");
  boxChanged();
  // A host adapter may ask to reach outside after a step. Show it right under that step.
  if (await effectInline(st.effectNode, true)) drawSteps();
}
function drawCheckpoints(node) {
  const list = BOX.checkpoints;
  const item = (cp) => {
    const current = cp.n === BOX.current;
    return cls(
      el(
        "li",
        cls(el("span"), "mj-cp-dot"),
        el(
          "div",
          el("b", t(`Checkpoint ${cp.n}`, `نقطة الحفظ ${cp.n}`)),
          help([t("After ", "بعد "), text(cp.step), " · ", hhmm(cp.at)]),
          current
            ? pill(t("Current", "الحالية"), "good")
            : button(t("Roll back to here", "الرجوع إلى هنا"), () => confirmRollback(cp), "quiet", null, "undo"),
        ),
      ),
      "mj-cp" + (current ? " current" : ""),
    );
  };
  node.replaceChildren(
    el("h3", t("Checkpoints", "نقاط الحفظ")),
    !list.length && BOX.files && MJ.live?.grant.workspace.startsWith("kl/") &&
      button(t("Restore latest local archive", "استعادة آخر نسخة محلية"), async () => {
        await joint("resume");
        BOX.checkpoints = [{ n: 1, step: t("Restored archive", "نسخة مستعادة"), at: Date.now() }];
        BOX.current = 1;
        drawCheckpoints(node);
      }),
    list.length
      ? cls(
          el(
            "ol",
            BOX.files
              ? cls(el("li", cls(el("span"), "mj-cp-dot"), el("div", el("b", t("Files loaded", "تحميل الملفات")), help(hhmm(BOX.files.at)))), "mj-cp base")
              : null,
            list.map(item),
          ),
          "mj-cps",
        )
      : help(
          t(
            "Each step you run saves a checkpoint here, so you can roll the sandbox back.",
            "كل خطوة تشغّلها تحفظ نقطة هنا، لتتمكن من إرجاع البيئة المعزولة إليها.",
          ),
        ),
  );
}
function confirmRollback(cp) {
  confirmAction(
    t(`Roll back to checkpoint ${cp.n}?`, `الرجوع إلى نقطة الحفظ ${cp.n}؟`),
    hint([
      t("The sandbox goes back to how it was right after ", "تعود البيئة المعزولة إلى ما كانت عليه بعد "),
      text(cp.step),
      t(
        ". Later checkpoints stay in the list, and files already copied to your workspace stay where they are.",
        " مباشرة. تبقى نقاط الحفظ اللاحقة في القائمة، وتبقى الملفات المنسوخة إلى مساحة عملك كما هي.",
      ),
    ]),
    t("Roll back", "الرجوع إليها"),
    async () => {
      try {
        await joint("rollback", String(cp.n));
      } catch {
        fail(ME.rollback);
        throw Object.assign(Error("rollback"), { shown: true });
      }
      BOX.current = cp.n;
      BOX.broken = false;
      for (const st of MJ.spec?.steps || [])
        if (shown(st) === "done" && st.checkpoint > cp.n) st.state = "undone";
      boxChanged();
      say(t(`Rolled back to checkpoint ${cp.n}.`, `تم الرجوع إلى نقطة الحفظ ${cp.n}.`));
    },
    "primary",
  );
}

// After a session: a short recap, then back to the lobby.
function recap(live) {
  const mine = live.history.filter(([m]) => m).length;
  return {
    peer: live.peer,
    project: /^kl\/([a-f0-9]{16})@/.exec(live.grant.workspace)?.[1],
    checkpoint: MJ.records.steps.at(-1)?.checkpoint || 0,
    nonce: live.grant.nonce,
    rows: recapRows(live, MJ.records),
    started: live.grant.start,
    ended: Math.min(now(), live.grant.end),
    planned: Math.round((live.grant.end - live.grant.start) / 60),
    by: MJ.endedByMe ? "you" : now() >= live.grant.end - 3 ? "time" : "them",
    mine,
    theirs: live.history.length - mine,
    steps: MJ.records.steps.length,
    checkpoints: MJ.records.steps.length,
  };
}
function endedView() {
  const e = MJ.ended;
  const reason = {
    you: t("You ended the session.", "أنهيت الجلسة."),
    time: t("The agreed time ran out.", "انتهت المدة المتفق عليها."),
    them: t(
      [text(e.peer), " ended the session, or the connection dropped."],
      ["أُنهيت الجلسة من طرف ", text(e.peer), "، أو انقطع الاتصال."],
    ),
  }[e.by];
  const n = (v) => cls(el("span", String(v)), "num");
  return card(
    t(["Your majlis with ", text(e.peer), " has ended"], ["انتهى مجلسك مع ", text(e.peer)]),
    { tag: pill(t("Ended", "انتهى")), tone: "mj-ended" },
    hint(reason),
    recapPanel(e),
    e.project ? projectRecap(e) : null,
    facts(
      [t(["Cards from ", text(e.peer)], ["بطاقات من ", text(e.peer)]), n(e.theirs)],
      [t("Cards you shared", "بطاقات شاركتها"), n(e.mine)],
      [t("Steps run", "خطوات شُغّلت"), n(e.steps)],
      [t("Checkpoints", "نقاط الحفظ"), n(e.checkpoints)],
    ),
    help(
      t(
        "The sandbox closed. Project archives and files copied to your workspace stay.",
        "أُغلقت البيئة المعزولة. تبقى نسخ المشروع والملفات التي نسختها إلى مساحة عملك.",
      ),
    ),
    actions(
      button(
        t("Start another majlis", "ابدأ مجلسًا آخر"),
        async () => {
          MJ.ended = null;
          MJ.start = { step: 0, minutes: "60" };
          MJ.focus = ".mj-start input:enabled";
          await repaint();
        },
        "primary",
        ME.friends,
        "majlis",
      ),
      button(t("Close", "إغلاق"), async () => {
        MJ.ended = null;
        await repaint();
      }),
    ),
  );
}
function offlineView() {
  return card(
    t("The majlis isn't answering", "المجلس لا يستجيب"),
    { tone: "wait" },
    hint(
      t(
        "For safety, the majlis only answers while Kinlink is the window in front, and Kinlink's background service must be running. Click into this window, then try again.",
        "لأسباب أمنية لا يستجيب المجلس إلا حين تكون نافذة Kinlink في المقدمة، ويجب أن تعمل خدمة Kinlink في الخلفية. انقر داخل هذه النافذة ثم أعد المحاولة.",
      ),
    ),
    actions(primary(t("Try again", "أعد المحاولة"), () => repaint())),
  );
}

// Settings: idle limit and the planner backend.
function majlisSettings() {
  const idle = field(t("End my presence after (idle minutes)", "إنهاء حضوري بعد (دقائق خمول)"), {
    type: "number",
    dir: "ltr",
    help: t("Your approvals in a majlis stop counting when you walk away from the PC.", "تتوقف موافقاتك في المجلس عن السريان حين تبتعد عن الجهاز."),
  });
  Object.assign(idle.i, { min: 1, max: 120 });
  rpc("sandbox", "idle")
    .then((v) => {
      idle.i.value = v;
    })
    .catch(() => {});
  const path = field(t("Where claude.exe is", "مكان claude.exe"), { dir: "ltr", placeholder: "C:\\Users\\you\\.local\\bin\\claude.exe" });
  return card(
    t("Majlis", "المجلس"),
    {},
    cls(el("div", idle.n), "field short"),
    actions(button(t("Save idle limit", "حفظ حد الخمول"), () => (idle.i.reportValidity() ? rpc("sandbox", "idle", idle.value).then(() => say(t("Saved", "تم الحفظ"))) : null))),
    projectDetails(
      t("Let Claude suggest steps during a majlis", "دع Claude يقترح الخطوات أثناء المجلس"),
      hint(
        t(
          "The built-in planner is free and stays on this PC. If you use Claude instead, the goal, the last six cards and your notes are sent to it, up to $0.25 a turn. Kinlink goes back to the built-in planner when it closes.",
          "المخطط المدمج مجاني ويعمل على جهازك. أما إن استخدمت Claude فيُرسل إليه الهدف وآخر ست بطاقات وملاحظاتك، حتى 0.25 دولار لكل دور. ويعود Kinlink إلى المخطط المدمج عند إغلاقه.",
        ),
      ),
      path.n,
      actions(
        button(t("Use Claude", "استخدام Claude"), async () => {
          if (!path.i.reportValidity()) return;
          await rpc("majlis", "backend", path.value);
          say(t("Claude will suggest steps until Kinlink closes", "سيقترح Claude الخطوات حتى يُغلق Kinlink"));
        }, "", ["Couldn't use that program. Check the path.", "تعذّر استخدام هذا البرنامج. تحقّق من المسار."]),
        button(t("Use the built-in planner", "استخدام المخطط المدمج"), async () => {
          await rpc("majlis", "backend", "");
          say(t("Built-in planner selected", "تم اختيار المخطط المدمج"));
        }, "quiet"),
      ),
    ),
  );
}

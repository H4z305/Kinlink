// How friends reach this PC: the same words in setup, Settings, pairing and Friends. It needs kit.js and app.js.
// A new PC has no choice yet, and Kinlink contacts nothing until its owner makes one.
const REACH = {
  private: {
    name: ["Own relay", "خادم وسيط خاص"],
    about: [
      "You or your friend hosts a small relay on a free Cloudflare account. Only one of you needs to. No other company's relay is in between.",
      "يستضيف أحدكما خادمًا وسيطًا صغيرًا في حساب مجاني لدى Cloudflare. يكفي أن يفعل ذلك واحد منكما، ولا يمر اتصالكما بخادم وسيط لشركة أخرى.",
    ],
  },
  n0: {
    name: ["Free public relays", "الخوادم الوسيطة العامة المجانية"],
    about: [
      "If neither of you can host one. Nothing to set up. They're run by n0, the makers of iroh, the networking library Kinlink uses.",
      "إن لم يستطع أي منكما استضافة خادم. لا تحتاج إلى إعداد. تشغّلها n0، الشركة التي طوّرت iroh، وهي مكتبة الاتصال التي يستخدمها Kinlink.",
    ],
  },
  lan: {
    name: ["Same network only", "الشبكة نفسها فقط"],
    about: [
      "No relay and no internet. Works while both PCs are on the same home or office network. If Windows asks, allow Kinlink on private networks.",
      "بلا خادم وسيط ولا إنترنت. تعمل ما دام الجهازان على شبكة المنزل أو المكتب نفسها. إن سألك Windows فاسمح لـ Kinlink على الشبكات الخاصة.",
    ],
  },
  disabled: {
    name: ["Not chosen yet", "لم تختر بعد"],
    about: [
      "Kinlink contacts nothing. You can look around, but friends on other PCs can't connect until you choose.",
      "لا يتصل Kinlink بأي جهة. يمكنك التجوّل فيه، لكن أصدقاءك على الأجهزة الأخرى لا يستطيعون الاتصال حتى تختار.",
    ],
  },
};
const RELAY_SEES = [
  "Messages stay encrypted end to end. Whoever runs the relay can still see both IP addresses, both device IDs, and when and how much you connect.",
  "تبقى الرسائل مشفّرة من طرف إلى طرف. ومع ذلك يستطيع من يشغّل الخادم رؤية عنواني IP ومعرّفي الجهازين ووقت الاتصال وحجمه.",
];
const HOST_WHY = {
  address: [
    "Use the https:// address that Cloudflare showed, with nothing after it.",
    "استخدم عنوان https:// الذي أظهرته Cloudflare دون أي إضافة بعده.",
  ],
  short: [
    "The admin secret must have at least 32 letters or digits, without spaces.",
    "يجب ألا يقل الرمز السري عن 32 حرفًا أو رقمًا دون مسافات.",
  ],
  secret: [
    "The relay refused this admin secret. Copy it again.",
    "رفض الخادم هذا الرمز السري. انسخه مرة أخرى.",
  ],
  full: [
    "The relay's list is full. Remove a device first.",
    "قائمة الخادم ممتلئة. احذف جهازًا أولًا.",
  ],
  silent: [
    "The relay didn't answer. Check the address and your connection.",
    "لم يرد الخادم. تحقق من العنوان ومن اتصالك.",
  ],
  odd: [
    "That address answered, but not like a Kinlink relay. Check it.",
    "رد هذا العنوان، لكن ليس كما يرد خادم Kinlink. تحقق منه.",
  ],
};
/// True, or a sentence that says what to do.
const hostSaid = (v) =>
  v?.ok ? true : t(...(HOST_WHY[v?.why] || HOST_WHY.silent));
const hosting = async () =>
  (await rpc("host", "state").catch(() => ({})))?.hosting === true;
const REACH_KIND = { public: "n0", own: "private", lan: "lan" };
const reachName = (key) => t(...REACH[key].name);
/// This PC's choice. An own relay counts as soon as it is saved, though it waits for the first pairing.
const reachMode = () => {
  const r = String(profile?.relay || "disabled");
  return profile?.pending || r.startsWith("self_hosted")
    ? "private"
    : REACH[r]
      ? r
      : "disabled";
};

function relayUrl() {
  return field(t("Relay URL", "عنوان الخادم الوسيط (URL)"), {
    type: "url",
    dir: "ltr",
    placeholder: "https://",
    help: t(
      "Starts with https://. Your invite carries it, so your friend doesn't type it.",
      ["يبدأ بـ ", ltr("https://"), "، وتحمله دعوتك فلا يكتبه صديقك."],
    ),
  });
}
/// Goes to Rust once and is stored encrypted there. The page never gets it back.
function relaySecret() {
  const f = field(t("Admin secret", "الرمز السري للمشرف"), {
    type: "password",
    dir: "ltr",
    help: t(
      "The secret you set on Cloudflare. It lets Kinlink add friends to your relay when you say so. It's tested, encrypted on this PC and never shown again. Leave it empty if your relay has none.",
      "الرمز الذي عيّنته في Cloudflare. به يضيف Kinlink أصدقاءك إلى خادمك عندما تأمره. يُختبر ثم يُحفظ مشفّرًا على هذا الجهاز ولا يظهر مجددًا. اتركه فارغًا إن لم يكن لخادمك رمز.",
    ),
  });
  f.i.required = false;
  f.i.autocomplete = "new-password";
  return f;
}
/// The Cloudflare guide, folded until asked for. Returns the button and the text it opens.
function relayGuide(label = t("Host your own relay on Cloudflare", "استضف خادمك الوسيط على Cloudflare")) {
  const text = cls(el("pre"), "relay-guide");
  text.hidden = true;
  text.dir = ar ? "rtl" : "ltr";
  const open = button(
    label,
    async () => {
      if (!text.textContent)
        text.textContent = await rpc("relay-guide", ar ? "ar" : "en");
      text.hidden = !text.hidden;
      open.setAttribute("aria-expanded", String(!text.hidden));
    },
    "",
    E.page,
  );
  open.setAttribute("aria-expanded", "false");
  return { open, text };
}

/// Setup's version: "a friend invites me", three plain choices and "decide later", none of them picked in advance.
/// Only a friends' beta, built for one relay, starts on it.
function reachChoice(builtIn) {
  const url = relayUrl(),
    secret = relaySecret(),
    guide = relayGuide(),
    sees = cls(
      el("div", icon("alert", 20), hint(t(...RELAY_SEES))),
      "warn-box",
    );
  if (builtIn) url.i.value = builtIn;
  const option = (group, value, title, about, on, tag) => {
    const i = el("input");
    i.type = "radio";
    i.name = group;
    i.value = value;
    i.checked = on;
    return cls(
      el(
        "label",
        i,
        cls(
          el("span", el("b", title), tag ? [" ", tag] : null),
          "choice-title",
        ),
        el("span", about),
      ),
      "choice",
    );
  };
  const group = (legend, ...items) =>
    cls(
      el("fieldset", legend, cls(el("div", ...items), "choice-list")),
      "choices",
    );
  const best = pill(t("Recommended", "موصى به"), "good");
  const set = group(
    srOnly(
      el(
        "legend",
        t(
          "How should friends reach this PC?",
          "كيف يصل أصدقاؤك إلى هذا الجهاز؟",
        ),
      ),
    ),
    option(
      "relay",
      "invite",
      t("A friend invites me", "صديق يدعوني"),
      t(
        "Paste their invite next. It says how the two of you connect, and Kinlink shows you before using it. There's nothing else to choose.",
        "الصق دعوته في الخطوة التالية. فيها طريقة اتصالكما، ويعرضها لك Kinlink قبل استخدامها. لا تحتاج إلى اختيار شيء آخر.",
      ),
      false,
    ),
    ...["private", "n0", "lan"].map((k) =>
      option(
        "relay",
        k,
        reachName(k),
        t(...REACH[k].about),
        !!builtIn && k === "private",
        k === "private" ? best : null,
      ),
    ),
    option(
      "relay",
      "disabled",
      t("Decide later", "أقرّر لاحقًا"),
      t(...REACH.disabled.about),
      false,
    ),
  );
  const who = group(
    el("legend", t("Do you have one?", "هل لديك خادم؟")),
    option(
      "host",
      "make",
      t("Make one for me", "أنشئ لي واحدًا"),
      t(
        "Experimental: not yet tested with the real Cloudflare. Kinlink does it on your own free Cloudflare account. It explains everything first, and nothing happens until you say so.",
        "تجريبي: لم يُختبر بعد مع Cloudflare نفسها. ينشئه Kinlink في حسابك المجاني لدى Cloudflare. يشرح لك كل شيء أولًا، ولا يحدث شيء حتى توافق.",
      ),
      !builtIn,
    ),
    option(
      "host",
      "me",
      t("I have one already", "لدي خادم"),
      t("Enter its address and admin secret.", "أدخل عنوانه ورمزه السري."),
      !!builtIn,
    ),
  );
  const mine = el("div", url.n, secret.n, actions(guide.open), guide.text);
  const own = cls(el("div", who, mine), "reach-own");
  const picked = (n) => n.querySelector("input:checked")?.value || "";
  const sync = () => {
    $(".field-error")?.replaceChildren();
    own.hidden = picked(set) !== "private";
    mine.hidden = picked(who) !== "me";
    sees.hidden = !["n0", "private"].includes(picked(set));
  };
  set.onchange = who.onchange = sync;
  sync();
  return {
    n: card(
      t("How should friends reach this PC?", "كيف يصل أصدقاؤك إلى هذا الجهاز؟"),
      {
        tone: "relay-details",
        sub: t(
          "You and each friend need the same choice. Kinlink contacts nothing until you choose, and you can change it later in Settings.",
          "تحتاج أنت وكل صديق إلى الاختيار نفسه. لا يتصل Kinlink بأي جهة حتى تختار، ويمكنك تغيير ذلك لاحقًا من الإعدادات.",
        ),
      },
      set,
      own,
      sees,
    ),
    /// What is still missing, or nothing.
    problem: () =>
      picked(set)
        ? ""
        : t(
            "Choose how friends reach this PC, or pick Decide later.",
            "اختر كيف يصل أصدقاؤك إلى هذا الجهاز، أو اختر «أقرّر لاحقًا».",
          ),
    // Without an address yet, nothing is chosen or contacted: the invite brings one, or the new relay does.
    create: () =>
      picked(set) === "invite" || (picked(set) === "private" && picked(who) === "make")
        ? ["disabled", ""]
        : [picked(set), url.value],
    /// Where setup goes on: "join" with a friend's invite, "make" a relay, or nothing special.
    next: () =>
      picked(set) === "invite" ? "join" : picked(set) === "private" && picked(who) === "make" ? "make" : "",
    /// Tests and stores the secret, once this PC has an identity the relay can allow.
    finish: async () => {
      if (picked(set) !== "private" || picked(who) !== "me" || !secret.value)
        return "";
      const said = hostSaid(await rpc("host", "save", url.value, secret.value));
      secret.i.value = "";
      return said === true ? "" : said;
    },
  };
}

let relayApproved = "";
/// A friend's code named another choice. Nothing has been used up yet, so this can still be put right.
function reachDiffers(d, again) {
  const theirs = REACH_KIND[d.theirs.kind],
    mine = d.mine ? REACH_KIND[d.mine.kind] : "disabled",
    same = theirs === mine; // two different own relays
  const go = async () => {
    // Approved for this pairing. An own relay starts by itself once the friend is accepted.
    relayApproved = theirs === "private" ? d.theirs.url : "";
    try {
      await again();
    } catch (e) {
      await pairingEnded();
      throw e;
    }
  };
  return card(
    !d.mine && theirs === "private"
      ? t("Your friend hosts a relay", "صديقك يستضيف خادمًا وسيطًا")
      : d.mine
        ? t(
            "You and your friend connect in different ways",
            "أنت وصديقك تتصلان بطريقتين مختلفتين",
          )
        : t(
            "Your friend has chosen how to connect. You haven't yet",
            "اختار صديقك طريقة الاتصال، ولم تختر أنت بعد",
          ),
    { tone: "wait" },
    facts(
      [
        t("Your friend", "صديقك"),
        [
          reachName(theirs),
          d.theirs.url ? el("div", code(d.theirs.url)) : null,
        ].filter(Boolean),
      ],
      [
        t("You", "أنت"),
        [
          reachName(mine),
          same && d.mine.url ? el("div", code(d.mine.url)) : null,
        ].filter(Boolean),
      ],
    ),
    hint(
      !d.mine && theirs === "private"
        ? t(
            "Your messages will pass through it, encrypted. Approve it once and there's nothing more to set up.",
            "ستمر رسائلكما عبره مشفّرة. وافق عليه مرة واحدة ولا تحتاج إلى إعداد آخر.",
          )
        : t(
            "You could pair, but no message would ever arrive. Both of you need the same choice.",
            "يمكنكما الإقران، لكن لن تصل أي رسالة. تحتاجان إلى الاختيار نفسه.",
          ),
    ),
    help(t(...REACH[theirs].about)),
    theirs === "lan" ? null : help(t(...RELAY_SEES)),
    theirs === "private"
      ? help(
          t(
            "This address came with the code. The relay's host is whoever set it up, usually your friend. Use it only if your friend told you about it.",
            "وصل هذا العنوان مع الرمز. ومن يستضيف الخادم هو من أنشأه، وغالبًا صديقك. استخدمه فقط إن أخبرك صديقك به.",
          ),
        )
      : null,
    d.theirs.local
      ? cls(
          el(
            "div",
            icon("alert", 20),
            hint(
              t(
                "Careful: this address is inside a private network, or on this PC itself. A friend in another home can't use such a relay, and a stranger could be trying to reach a device in your home. Cancel unless you know this relay.",
                "انتبه: هذا العنوان داخل شبكة خاصة أو على هذا الجهاز نفسه. لا يستطيع صديق في منزل آخر استخدام خادم كهذا، وقد يحاول غريب الوصول إلى جهاز في منزلك. ألغِ ما لم تكن تعرف هذا الخادم.",
              ),
            ),
          ),
          "warn-box",
        )
      : null,
    mine === "disabled"
      ? null
      : help(
          t(
            "Friends who use your present choice would need to switch too.",
            "سيحتاج أصدقاؤك الذين يستخدمون اختيارك الحالي إلى التغيير أيضًا.",
          ),
        ),
    help(
      t(
        "It stays only if you accept this friend. If you reject, or the time runs out, your present choice comes back.",
        "يبقى هذا الاختيار فقط إن قبلت هذا الصديق. وإن رفضت أو انتهى الوقت عاد اختيارك الحالي.",
      ),
    ),
    actions(
      button(
        theirs === "private"
          ? t("Use this relay", "استخدم هذا الخادم")
          : [t("Use: ", "استخدم: "), reachName(theirs)],
        go,
        "primary",
        [
          "Couldn't switch. Check the network and try again, or change it in Settings.",
          "تعذّر التغيير. تحقق من الشبكة وحاول مرة أخرى، أو غيّره من الإعدادات.",
        ],
      ),
      button(
        t("Cancel", "تراجع"),
        async () => {
          pair = {};
          await show(1);
        },
        "quiet",
      ),
    ),
    !d.mine
      ? null
      : help(
          t(
            "Or keep yours and ask your friend to switch, then send a new code.",
            "أو أبقِ اختيارك واطلب من صديقك التغيير ثم إرسال رمز جديد.",
          ),
        ),
  );
}
const toConnection = async () => {
  await show(6);
  $("#relay-settings")?.scrollIntoView();
};
/// Shown above pairing while this PC has no choice.
const reachMissing = () =>
  card(
    t("Choose how friends reach you first", "اختر أولًا كيف يصل إليك أصدقاؤك"),
    {
      tone: "wait",
      sub: t(
        "If your friend hosts a relay, paste their invite below: it brings the address. Otherwise choose now.",
        "إن كان صديقك يستضيف خادمًا وسيطًا فالصق دعوته أدناه، فهي تحمل العنوان. وإلا فاختر الآن.",
      ),
    },
    actions(
      button(t("Choose now", "اختر الآن"), toConnection, "primary"),
      button(t("Make my relay", "أنشئ خادمي"), async () => {
        mkResume((await rpc("host", "state")).made);
        if (!mk.phase) mk = { phase: "offer", task: "make" };
        await show(1);
      }),
    ),
  );
/// What an invite says about this PC, for the person about to send it.
const reachInInvite = () =>
  ({
    n0: t(
      "The invite says you use the free public relays, so your friend's Kinlink can check.",
      "تذكر الدعوة أنك تستخدم الخوادم العامة المجانية، ليتحقق Kinlink عند صديقك.",
    ),
    private: t(
      "The invite includes your relay's address, so your friend's Kinlink can check.",
      "تتضمن الدعوة عنوان خادمك الوسيط، ليتحقق Kinlink عند صديقك.",
    ),
    lan: t(
      "The invite includes this PC's address on your local network.",
      "تتضمن الدعوة عنوان هذا الجهاز على شبكتك المحلية.",
    ),
  })[reachMode()] || null;
/// On a friend's card when the last choice we know of differs from ours.
const reachWarning = (f) =>
  f.reach === false
    ? cls(
        el(
          "div",
          icon("alert", 20),
          el(
            "div",
            hint([
              t(
                "You can't reach each other: ",
                "لا يستطيع أحدكما الوصول إلى الآخر: ",
              ),
              text(f.alias),
              t(" was last on ", " كان آخر اختياره «"),
              reachName(REACH_KIND[f.via]),
              t(", and you're on ", "»، واختيارك «"),
              reachName(reachMode()),
              t(".", "»."),
            ]),
            actions(
              button(
                t("Connection settings", "إعدادات الاتصال"),
                toConnection,
                "quiet",
              ),
            ),
          ),
        ),
        "warn-box",
      )
    : null;
/// The host's one click after the digits matched. The friend's code already carried their ID.
function allowOnRelay(id, tone = "primary") {
  const note = help("");
  const go = button(
    t("Allow this friend on my relay", "اسمح لهذا الصديق على خادمي"),
    async () => {
      const said = hostSaid(await rpc("host", "allow", id));
      note.replaceChildren(
        said === true
          ? t(
              "Allowed. Your friend can connect now.",
              "تم السماح، ويستطيع صديقك الاتصال الآن.",
            )
          : said,
      );
      if (said === true) go.disabled = true;
    },
    tone,
    HOST_WHY.silent,
  );
  return el("div", actions(go), note);
}
/// Asked after a friend was removed. Leaving them on the list would let them keep using the relay.
async function offRelay(id) {
  if (!(await hosting())) return;
  confirmAction(
    t("Take them off your relay too?", "إزالته من خادمك الوسيط أيضًا؟"),
    hint(
      t(
        "They're no longer your friend here, but your relay still lets their PC in.",
        "لم يعد صديقك هنا، لكن خادمك ما زال يسمح لجهازه بالدخول.",
      ),
    ),
    t("Take them off", "أزله"),
    async () => {
      const said = hostSaid(await rpc("host", "remove", id));
      say(
        said === true ? t("Removed from your relay", "أُزيل من خادمك") : said,
        said !== true,
      );
    },
  );
}

// From "Connect with a friend?" to the first message each way, and what to do when two friends connect in different ways.
// It needs kit.js, reach.js and friend.js. Nobody has to know what a relay is: every page here has one button to go on.
const PUBLIC_SEES = [
  "The free relays are run by a company called n0. It can see that your two PCs talk, when, how much and from which IP addresses, but never what you say or share.",
  "الخوادم الوسيطة المجانية تشغّلها شركة اسمها n0. تستطيع أن ترى أن جهازيكما يتصلان ومتى وكم ومن أي عناوين IP، لكنها لا ترى أبدًا ما تقولانه أو تتشاركانه.",
];
const SWITCH_CODE = /kinlink-switch:[\w-]+/;
/// One field takes every code a friend can send, also with other words around it. Chat apps may have broken it into lines.
const findCode = (raw) => {
  const flat = raw.replace(/\s+/g, ""), code = /7b22[0-9a-f]{156,}/i;
  return raw.match(SWITCH_CODE)?.[0] || flat.match(SWITCH_CODE)?.[0] || (raw.match(code) || flat.match(code))?.[0] || flat.replace(/^kinlink:\/\/invite\//, "");
};
const connected = () => ["n0", "lan"].includes(profile?.relay) || String(profile?.relay).startsWith("self_hosted");

/* Setup */
/// The one question. The free relays need one press; everything else is folded away under "Other ways".
function reachChoice(builtIn) {
  const url = relayUrl(), secret = relaySecret(), guide = relayGuide();
  if (builtIn) url.i.value = builtIn;
  const option = (group, value, title, about, on) => {
    const i = el("input");
    Object.assign(i, { type: "radio", name: group, value, checked: !!on });
    return cls(el("label", i, cls(el("span", el("b", title)), "choice-title"), el("span", about)), "choice");
  };
  const group = (legend, ...items) => cls(el("fieldset", legend, cls(el("div", ...items), "choice-list")), "choices");
  const invite = field(t("Your friend's invite", "دعوة صديقك"), {
    dir: "ltr",
    help: t("Paste it and Kinlink goes on by itself. It shows you how the two of you will connect before it uses it.", "الصقها ويتابع Kinlink وحده. سيعرض لك طريقة اتصالكما قبل استخدامها."),
  });
  invite.i.required = false;
  const set = group(
    srOnly(el("legend", t("Connect with a friend?", "تريد الاتصال بصديق؟"))),
    option("relay", "n0", t("I'll invite", "سأدعو صديقًا"), t("Kinlink makes an invite. You send it, and your friend pastes it.", "ينشئ Kinlink دعوة ترسلها إلى صديقك فيلصقها عنده.")),
    option("relay", "invite", t("I have an invite", "وصلتني دعوة"), t("A friend sent you a long code. Paste it, and there's nothing else to choose.", "أرسل إليك صديق رمزًا طويلًا. الصقه ولا تحتاج إلى اختيار شيء آخر.")),
    option("relay", "disabled", t("Not now", "ليس الآن"), t("Look around first. Kinlink contacts nothing until you choose.", "تجوّل أولًا. لا يتصل Kinlink بأي جهة حتى تختار.")),
  );
  const other = group(
    srOnly(el("legend", t("Other ways", "طرق أخرى"))),
    option("way", "private", reachName("private"), t(...REACH.private.about), !!builtIn),
    option("way", "lan", reachName("lan"), t(...REACH.lan.about)),
    option("way", "n0", t("No, the free relays are fine", "لا، الخوادم المجانية تكفي"), t(...REACH.n0.about), !builtIn),
  );
  const who = group(
    el("legend", t("Do you have one?", "هل لديك خادم؟")),
    option("host", "make", t("Make one for me", "أنشئ لي واحدًا"), t(
      "Experimental: not yet tested with the real Cloudflare. Kinlink does it on your own free Cloudflare account. It explains everything first, and nothing happens until you say so.",
      "تجريبي: لم يُختبر بعد مع Cloudflare نفسها. ينشئه Kinlink في حسابك المجاني لدى Cloudflare. يشرح لك كل شيء أولًا، ولا يحدث شيء حتى توافق.",
    ), !builtIn),
    option("host", "me", t("I have one already", "لدي خادم"), t("Enter its address and admin secret.", "أدخل عنوانه ورمزه السري."), !!builtIn),
  );
  const mine = el("div", url.n, secret.n, actions(guide.open), guide.text);
  const own = cls(el("div", who, mine), "reach-own");
  const more = cls(el("details", el("summary", t("Other ways", "طرق أخرى")), other, own), "other-ways");
  more.open = !!builtIn;
  const sees = hint("");
  const ways = cls(el("div", sees, more), "reach-ways");
  const paste = cls(el("div", invite.n), "reach-ways");
  const picked = (n) => n.querySelector("input:checked")?.value || "";
  const way = () => (picked(set) === "n0" ? picked(other) : picked(set));
  let relabel = () => {};
  const label = () =>
    ({
      n0: t("Use the free relays and make an invite", "استخدم الخوادم المجانية وأنشئ دعوة"),
      lan: t("Make an invite", "أنشئ دعوة"),
      private: picked(who) === "make" ? t("See what it does first", "اطّلع على التفاصيل أولًا") : t("Make an invite", "أنشئ دعوة"),
      invite: t("Use this invite", "استخدم هذه الدعوة"),
    })[way()] || t("Create identity", "إنشاء الهوية");
  const sync = () => {
    $(".field-error")?.replaceChildren();
    ways.hidden = picked(set) !== "n0";
    paste.hidden = picked(set) !== "invite";
    own.hidden = way() !== "private";
    mine.hidden = picked(who) !== "me";
    sees.replaceChildren(t(...(way() === "n0" ? PUBLIC_SEES : way() === "private" ? RELAY_SEES : REACH.lan.about)));
    relabel(label());
    if (picked(set) === "invite") invite.i.focus();
  };
  set.onchange = other.onchange = who.onchange = sync;
  if (builtIn) set.querySelector('[value="n0"]').checked = true;
  sync();
  return {
    n: card(t("Connect with a friend?", "تريد الاتصال بصديق؟"), {
      tone: "relay-details",
      sub: t("You can change this later, and connect with more friends any time.", "يمكنك تغيير هذا لاحقًا والاتصال بأصدقاء آخرين متى شئت."),
    }, set, ways, paste),
    label,
    /// Calls back with the words of the button whenever they change, and when an invite was pasted.
    watch: (words, go) => {
      relabel = words;
      // The button has its own guard against a second press, so this only presses it.
      invite.i.addEventListener("paste", () => setTimeout(() => /[0-9a-f]{160,}/i.test(oneLine(invite.value)) && go()));
    },
    problem: () =>
      !picked(set)
        ? t("Choose one to go on.", "اختر واحدًا للمتابعة.")
        : picked(set) === "invite" && !invite.value.trim()
          ? t("Paste the invite your friend sent you.", "الصق الدعوة التي أرسلها إليك صديقك.")
          : "",
    // Without an address yet, nothing is chosen or contacted: the invite brings one, or the new relay does.
    create: () => (way() === "invite" || (way() === "private" && picked(who) === "make") ? ["disabled", ""] : [way(), way() === "private" ? url.value : ""]),
    /// Where setup goes on: "join" with a friend's invite, "make" a relay, "invite" a friend, or nothing special.
    next: () => (way() === "disabled" ? "" : way() === "invite" ? "join" : way() === "private" && picked(who) === "make" ? "make" : "invite"),
    invite: () => findCode(invite.value),
    /// Tests and stores the secret, once this PC has an identity the relay can allow.
    finish: async () => {
      if (way() !== "private" || picked(who) !== "me" || !secret.value) return "";
      const said = hostSaid(await rpc("host", "save", url.value, secret.value));
      secret.i.value = "";
      return said === true ? "" : said;
    },
  };
}

/// The same, on the Pairing page of a PC that has no connection yet.
const otherWays = () =>
  cls(
    el(
      "details",
      el("summary", t("Other ways", "طرق أخرى")),
      help(t("Your own relay, or no relay at all when both PCs are on the same network.", "خادم وسيط خاص بك، أو بلا خادم إن كان الجهازان على الشبكة نفسها.")),
      actions(
        button(t("Make my relay", "أنشئ خادمي"), async () => {
          mkResume((await rpc("host", "state")).made);
          if (!mk.phase) mk = { phase: "offer", task: "make" };
          await show(1);
        }),
        button(t("Choose in Settings", "اختر من الإعدادات"), toConnection),
      ),
    ),
    "other-ways",
  );

/* The invite is out, or was just used */
/// The friend's Kinlink answers by itself when it can. Then the digits are here without another code.
function awaitFriend(r) {
  const look = async () => {
    if (r !== revision || !pair.invite) return;
    const v = await rpc("pairing").catch(() => null);
    if (r !== revision) return;
    if (v?.stage === "compare") {
      pair = { ...v, auto: true };
      pairAt = Date.now() - (LIMIT - v.left) * 1000;
      return act(() => show(1));
    }
    if (v?.stage === "none") {
      pair = {};
      await act(() => show(1));
      return say(t("The invite has ended. Make a new one when your friend is there.", "انتهت صلاحية الدعوة. أنشئ دعوة جديدة عندما يكون صديقك جاهزًا."), true);
    }
    timer = setTimeout(look, 1200);
  };
  timer = setTimeout(look, 1200);
  return spinner(t("Waiting for your friend to paste it. The digits appear here by themselves.", "بانتظار أن يلصقها صديقك. ستظهر الأرقام هنا تلقائيًا."));
}
/// The guest's Kinlink brings the response itself. When that doesn't work, the codes are there to copy.
async function knock(r) {
  const v = await rpc("knock").catch((e) => ({ why: reasonCode(e) }));
  if (r !== revision || !pair.response) return;
  if (v?.sas) pair = { ...v, auto: true };
  else if (["unknown", "bad_code"].includes(v?.why) && (await rpc("pairing").catch(() => null))?.stage === "none") {
    // The answer didn't fit the invite, and Rust ended the exchange.
    await pairingEnded();
    return fail(E.accept);
  } else pair.byHand = true;
  await show(1);
  if (pair.byHand) await copied(pair.response, t("Response copied. Send it back to your friend.", "نُسخ الرد. أرسله إلى صديقك."));
}
/// The suggested name "friend" isn't one, so sentences say "your friend" until the owner types a real one.
const who = (name, start) => (/^friend(-\d+)?$/.test(name) ? t(start ? "Your friend" : "your friend", "صديقك") : text(name));
/// "Almost" until a message went each way, then done. `pair.offline_notice` is there right after Accept.
function finishPage(out, r) {
  const f = { id: pair.id, alias: pairAlias }, box = cls(el("div"), "inline-box"), trust = trustQuestion(f);
  const paint = (v) => {
    if (v?.met && v.online)
      return box.replaceChildren(
        progress(2),
        card(t(["Connected with ", who(f.alias)], ["اتصلت بـ ", who(f.alias)]), { tone: "ok" }, hint(t("A message went each way. If this PC is ever lost, tell your friend, so that they unpair it.", "وصلت رسالة في كل اتجاه. وإن فقدت هذا الجهاز يومًا فأخبر صديقك ليلغي الإقران معه."))),
      );
    const why = v?.look?.why, waits = !why || why === "unpaired" || why === "offline";
    box.replaceChildren(
      progress(1),
      card(
        t(["Almost: waiting for ", who(f.alias)], ["بقي القليل: بانتظار ", who(f.alias)]),
        { tone: "wait" },
        waits ? hint(t(["Ask them to press Accept on their PC, if the digits matched. This page goes on by itself."], ["اطلب منه أن يضغط «قبول» على جهازه إن تطابقت الأرقام. تتابع هذه الصفحة وحدها."])) : el("div", hint(reasonText(why, f) || ""), actions(reasonAction(why, f, null))),
        pair.relayHost ? hint(t("Your friend hosts the relay, and their Accept lets this PC in.", "صديقك يستضيف الخادم الوسيط، وقبوله يسمح لجهازك بالدخول.")) : null,
        spinner(t("Trying to reach them…", "جارٍ محاولة الوصول إليه…")),
      ),
    );
  };
  const look = async () => {
    if (r !== revision) return;
    const v = await rpc("look", f.id).catch(() => null);
    if (r !== revision) return;
    paint(v);
    if (!(v?.met && v.online)) timer = setTimeout(look, 3000);
  };
  paint(null);
  void look();
  out.append(
    box,
    ...[
      pair.host ? card(t("Your relay", "خادمك الوسيط"), {}, allowOnRelay(f.id, "", pair.allowed)) : null,
      profile.pending ? relayOffNote() : null,
      pair.again ? null : trust,
    ].filter(Boolean),
    actions(primary(t("Done", "تم"), () => ((pair = {}), show(2)))),
  );
}
const relayOffNote = () =>
  cls(
    el("div", icon("alert", 20), el("div",
      hint(t("Your relay is still off. Ask its operator to allow both device IDs, then switch it on.", "خادمك الوسيط ما زال متوقفًا. اطلب من مشغّله السماح بمعرّفي الجهازين ثم شغّله.")),
      actions(button(t("Switch on the relay", "تشغيل الخادم الوسيط"), async () => {
        await rpc("activate");
        profile = await rpc("boot");
        await show(1);
        say(t("The relay is on", "الخادم الوسيط يعمل"));
      }, "", E.activate)))),
    "warn-box",
  );
/// Each person's own choice, in plain words. Nothing is raised without a click, and the friend isn't told.
function trustQuestion(f) {
  const note = help("");
  const rows = LEVELS.map(([key]) => {
    const i = el("input");
    Object.assign(i, { type: "radio", name: "trust", value: key, checked: key === "stranger" });
    // Not through act(): its lock would swallow a quick press on Done.
    i.onchange = () =>
      rpc("trust", f.id, key).then(
        () => note.replaceChildren(t("Saved. You can change it any time on the Friends page.", "حُفظ. يمكنك تغييره متى شئت من صفحة الأصدقاء.")),
        (e) => fail(E.trust, e),
      );
    return cls(el("label", i, cls(el("span", el("b", label(LEVELS, key))), "choice-title"), el("span", t(...TRUST_MEANS[key]))), "choice");
  });
  return card(
    t(["What may ", who(f.alias), " do?"], ["ما الذي تسمح به لـ ", who(f.alias), "؟"]),
    { sub: t("This is your choice alone. They choose the same about you on their PC.", "هذا قرارك وحدك، ويقرر صديقك الأمر نفسه عنك على جهازه.") },
    cls(el("fieldset", srOnly(el("legend", t("Trust", "مستوى الثقة"))), cls(el("div", ...rows), "choice-list")), "choices"),
    note,
  );
}

/* Two friends, two ways */
const wayOf = (v) => (v ? reachName(REACH_KIND[v.kind]) : reachName("disabled"));
const names = (list) => list.flatMap((n, i) => (i ? [t(", ", "، "), text(n)] : [text(n)]));
/// Who can't be reached after the change, or nothing.
const lostNote = (list) =>
  list.length
    ? cls(el("div", icon("alert", 20), hint([t("You won't reach these friends any more until they switch too: ", "لن تصل إلى هؤلاء الأصدقاء حتى يغيّروا هم أيضًا: "), ...names(list)])), "warn-box")
    : null;
const sameWay = (n) => t(["Connect the way ", who(n), " does"], ["اتصل بطريقة ", who(n)]);
/// What a friend's way means here, before the one button.
const planBody = (p) =>
  el(
    "div",
    facts([who(p.alias, true), [wayOf(p.way.theirs), p.way.theirs?.url ? el("div", code(p.way.theirs.url)) : null].filter(Boolean)], [t("You", "أنت"), wayOf(p.way.mine)]),
    p.way.theirs?.kind === "public" ? hint(t(...PUBLIC_SEES)) : p.way.theirs?.kind === "own" ? hint(t(...RELAY_SEES)) : hint(t(...REACH.lan.about)),
    p.way.theirs?.local ? cls(el("div", icon("alert", 20), hint(t(...LOCAL_RELAY))), "warn-box") : null,
    lostNote(p.lost),
  );
/// Takes up the friend's way and goes on to see whether they answer.
const takeUp = (how, what, p) => async () => {
  const { id } = await rpc("switch", how, what);
  profile = await rpc("boot");
  pairAlias = p.alias;
  pair = { id, offline_notice: true, again: true };
  $("dialog").close();
  await show(1);
};
/// A friend's code: "I changed how I connect". Their word, this owner's click.
function switchPage(out) {
  const p = pair.plan;
  if (p.way.match)
    return out.append(card(t(["You already connect the way ", who(p.alias), " does"], ["تتصل أصلًا بطريقة ", who(p.alias)]), { tone: "ok" }, actions(primary(t("Check the connection", "افحص الاتصال"), () => ((pairAlias = p.alias), (pair = { id: p.id, offline_notice: true, again: true }), show(1))))));
  out.append(
    card(
      t([who(p.alias, true), " changed how they connect"], ["غيّر ", who(p.alias), " طريقة اتصاله"]),
      { tone: "wait" },
      planBody(p),
      actions(
        button(sameWay(p.alias), takeUp("use", pair.switchCode, p), "primary", E.redeem),
        button(t("Not now", "ليس الآن"), () => ((pair = {}), show(2)), "quiet"),
      ),
    ),
  );
}
/// The words and the code for friends who can't be reached. `list` holds friends as `friends` gives them.
async function askSwitch(list) {
  const code = await rpc("switch", "note"), host = await hosting(), d = $("dialog");
  const way = reachMode(), done = help(""), at = String(profile.relay).match(/^self_hosted\((.*)\)$/)?.[1];
  const older = `${reachName(way)}${at ? ` (${at})` : ""}`;
  done.setAttribute("role", "status");
  // The point ends the code: a field of one line drops the line breaks.
  const words = t(
    `I changed how my Kinlink connects. Please open Kinlink, choose Pairing, and paste this whole message there:\n${code}.\nIf your Kinlink is older than 0.9 and says the code is wrong: open Settings, find Connection, choose “${older}”, and press Apply. That is all.`,
    `غيّرت طريقة اتصال Kinlink عندي. افتح Kinlink ثم صفحة الإقران والصق هذه الرسالة كلها:\n${code}.\nإن كان إصدارك أقدم من 0.9 وقال إن الرمز خاطئ فافتح الإعدادات ثم الاتصال واختر «${older}» واضغط تطبيق. هذا كل شيء.`,
  );
  const send = button(t("Copy the message", "نسخ الرسالة"), async () => {
    // They get in only if this relay knows them, so that goes along with asking.
    if (host && way === "private")
      for (const f of list) {
        const said = hostSaid(await rpc("host", "allow", f.id));
        if (said !== true) return done.replaceChildren(said);
      }
    await navigator.clipboard.writeText(words);
    done.replaceChildren(t("Copied. Send it in any chat.", "نُسخت. أرسلها في أي محادثة."));
  }, "primary");
  d.replaceChildren(
    el("h2", list.length === 1 ? t(["Ask ", who(list[0].alias), " to switch too"], ["اطلب من ", who(list[0].alias), " التغيير أيضًا"]) : t("Ask them to switch too", "اطلب منهم التغيير أيضًا")),
    el(
      "div",
      hint(t("You can't reach each other now, so send this message in a chat. They see one button, and the choice is theirs.", "لا يصل أحدكما إلى الآخر الآن، فأرسل هذه الرسالة في محادثة. سيظهر لهم زر واحد والقرار لهم.")),
      cls(el("pre", text(words)), "message"),
      host && way === "private" ? hint(t("Copying also allows them on your relay.", "النسخ يسمح لهم أيضًا بالدخول إلى خادمك الوسيط.")) : null,
      done,
    ),
    actions(button(t("Close", "إغلاق"), () => d.close()), send),
  );
  if (!d.open) d.showModal();
}
/// Two ways out of "you connect in different ways": follow them, or ask them to follow.
/// The first way changes this PC with one click and needs no message. The second keeps this PC as it is, for one message.
async function fixWay(f) {
  const p = await rpc("switch", "last", f.id).catch(() => null);
  if (!p?.way?.theirs || p.way.match) return askSwitch([f]);
  const d = $("dialog");
  d.replaceChildren(
    el("h2", t(["You and ", who(f.alias), " connect in different ways"], ["تتصل أنت و", who(f.alias), " بطريقتين مختلفتين"])),
    planBody(p),
    help(t("Did you change on purpose, and your friend stayed behind? Then bring them over: you send one message, and nothing changes here.", "هل غيّرت طريقتك عن قصد وبقي صديقك على القديمة؟ انقله إليك إذًا: ترسل رسالة واحدة ولا يتغير شيء هنا.")),
    actions(
      button(t("Cancel", "تراجع"), () => d.close(), "quiet"),
      button(t(["Bring ", who(f.alias), " over to mine"], ["انقل ", who(f.alias), " إلى طريقتي"]), () => askSwitch([f])),
      button(sameWay(f.alias), takeUp("follow", f.id, p), "primary", ["Couldn't switch. Check the network and try again.", "تعذّر التغيير. تحقق من الشبكة وحاول مرة أخرى."]),
    ),
  );
  d.showModal();
}
/// In plain words, on Home.
const connectionLine = () =>
  row(icon("pairing", 18), el("span", t("You connect through: ", "طريقة اتصالك: "), el("b", reachName(reachMode()))), button(t("Change", "تغيير"), toConnection, "quiet"));

// Where you stand with a friend: why something didn't work and what to do about it, who is there now, names, and the
// connection test. Rust sends one word for each cause (src/reason.rs). The sentences are here and nowhere else.
const REASONS = {
  not_trusted_by_me: [(n) => ["You haven't set ", n, " to Trusted yet. A majlis and shared projects need that from both of you."], (n) => ["لم تجعل ", n, " موثوقًا بعد. يحتاج المجلس والمشاريع المشتركة إلى ذلك من كليكما."]],
  not_trusted_by_friend: [(n) => [n, " hasn't set you to Trusted yet. Only they can do that, on their PC."], (n) => ["لم يجعلك ", n, " موثوقًا بعد. القرار له وحده، من جهازه."]],
  offline: [(n) => [n, " isn't connected. Their PC may be off, or Kinlink isn't running there."], (n) => [n, " غير متصل الآن. ربما جهازه مطفأ أو Kinlink لا يعمل عليه."]],
  relay_unreachable: [
    () => ["This PC can't reach the relay. Check your internet connection. Kinlink keeps trying by itself.", reachMode() === "private" ? " Or the relay's host hasn't let this PC in yet: ask them to press \u201cAllow this friend on my relay\u201d." : ""],
    () => ["لا يصل هذا الجهاز إلى الخادم الوسيط. تحقق من اتصالك بالإنترنت. يواصل Kinlink المحاولة تلقائيًا.", reachMode() === "private" ? " أو لم يسمح صاحب الخادم لجهازك بعد، فاطلب منه أن يضغط «اسمح لهذا الصديق على خادمي»." : ""],
  ],
  different_connection: [(n) => ["You and ", n, " connect in different ways, so nothing can get through."], (n) => ["تتصل أنت و", n, " بطريقتين مختلفتين، فلا يصل شيء بينكما."]],
  clock_off: [(n) => ["The clocks of your PC and ", n, "'s PC are more than 5 minutes apart. Set the time automatically in Windows on both PCs."], (n) => ["الفرق بين ساعة جهازك وساعة جهاز ", n, " أكثر من 5 دقائق. اضبطا الوقت تلقائيًا في Windows على الجهازين."]],
  session_open: [(n) => ["You or ", n, " already have a majlis or an invitation open. End it first, then try again."], (n) => ["لديك أو لدى ", n, " مجلس أو دعوة مفتوحة. أنهِياها أولًا ثم حاول مرة أخرى."]],
  bad_text: [() => ["The text is empty, too long, or holds hidden characters. Type it again instead of pasting it."], () => ["النص فارغ أو طويل جدًا أو يحوي رموزًا مخفية. اكتبه من جديد بدل لصقه."]],
  paused: [(n) => ["Messages between you and ", n, " are paused, by you or by them."], (n) => ["التواصل بينك وبين ", n, " موقوف مؤقتًا، منك أو منه."]],
  unpaired: [(n) => [n, " has unpaired from this PC. To connect again, unpair here too and pair anew."], (n) => ["ألغى ", n, " الإقران مع هذا الجهاز. للاتصال من جديد ألغِ الإقران هنا أيضًا ثم اقترنا مجددًا."]],
  not_accepted: [(n) => [n, " hasn't pressed Accept yet. If they no longer can, pair again: one of you sends a new invite."], (n) => ["لم يضغط ", n, " «قبول» بعد. وإن لم يعد ذلك ممكنًا فأعيدا الإقران بدعوة جديدة من أحدكما."]],
  friend_outdated: [(n) => [n, " has an older Kinlink that can't do this or can't say why it refused. Ask them to update it, and to set you to Trusted."], (n) => ["لدى ", n, " إصدار أقدم من Kinlink لا يدعم هذا أو لا يذكر سبب الرفض. اطلب منه التحديث وأن يجعلك موثوقًا."]],
  already_friends: [() => ["You're already paired with this friend. Open Friends to see whether you're connected."], () => ["أنت مقترن بهذا الصديق بالفعل. افتح صفحة الأصدقاء لترى إن كنتما متصلين."]],
  blocked: [() => ["You unpaired this PC earlier, so its codes no longer work here. Your friend needs a new identity to pair again."], () => ["ألغيت الإقران مع هذا الجهاز سابقًا، فلم تعد رموزه تعمل هنا. يحتاج صديقك إلى هوية جديدة ليقترن بك."]],
  bad_code: [() => ["That code is damaged, too old, or not from one of your friends. Ask for a new one."], () => ["هذا الرمز تالف أو قديم أو ليس من أحد أصدقائك. اطلب رمزًا جديدًا."]],
  timeout: [(n) => [n, "'s PC is there but didn't answer in time. Try again in a moment."], (n) => ["جهاز ", n, " متصل لكنه لم يرد في الوقت المناسب. حاول بعد قليل."]],
};
const reasonCode = (e) => (typeof e === "string" ? e : e?.code);
/// What stands in the sentence: the friend's name, or "Your friend".
const called = (f) => (f?.alias ? text(f.alias) : t("Your friend", "صديقك"));
/// The sentence for a cause, or null when there is only "it didn't work".
function reasonText(code, f) {
  const r = REASONS[code === "unpaired" && f?.met === false ? "not_accepted" : code];
  return r ? el("span", ...[].concat(t(r[0], r[1])(called(f)))) : null;
}
/// The one thing that helps, where Kinlink can do it. `again` repeats what failed.
function reasonAction(code, f, again, c = "") {
  const retry = again ? button(t("Try again", "إعادة المحاولة"), again, c) : null;
  if (code === "not_trusted_by_me" && f?.id) return button(t("Set to Trusted", "اجعله موثوقًا"), () => trustDialog(f, again), c);
  if (code === "not_trusted_by_friend" && f?.id) return askTrustButton(f, c);
  if (code === "different_connection") return f?.id ? button(t("Fix connection", "إصلاح الاتصال"), () => fixWay(f), c) : button(t("Open Settings", "فتح الإعدادات"), toConnection, c);
  if (code === "clock_off") return button(t("Open clock settings", "فتح إعدادات الوقت"), () => rpc("clock-settings"), c);
  if (code === "paused" && f?.paused) return button(t("Review and resume", "راجع واستأنف"), () => resumeDialog(f), c);
  if (code === "unpaired" && f?.id && f.met === false) return button(t("Pair again", "أعد الإقران"), () => ((pair = {}), show(1)), c);
  if (code === "unpaired" && f?.id) return button(t("Unpair here too", "إلغاء الإقران هنا أيضًا"), () => unpairDialog(f), c);
  return ["offline", "relay_unreachable", "timeout"].includes(code) ? retry : null;
}
/// For the message at the bottom: the sentence and its button, or null.
function reasonNote(e) {
  const code = reasonCode(e), said = reasonText(code, e?.friend);
  if (!said) return null;
  const act = reasonAction(code, e?.friend, e?.again);
  return act ? [said, actions(act)] : [said];
}
/// Runs something that concerns one friend, so that a failure can name them and offer the way out.
const withFriend = (f, fn) => async () => {
  try {
    return await fn();
  } catch (e) {
    throw e?.shown ? e : { code: reasonCode(e), friend: f, again: withFriend(f, fn) };
  }
};

/* Trust */
function trustDialog(f, then) {
  confirmAction(
    t(["Set ", text(f.alias), " to Trusted?"], ["هل تجعل ", text(f.alias), " موثوقًا؟"]),
    hint(t(...TRUST_MEANS.trusted)),
    t("Set to Trusted", "اجعله موثوقًا"),
    async () => {
      await rpc("trust", f.id, "trusted");
      f.trust = "trusted";
      f.asked = false;
      if (then) await then();
      else await show(page);
      say(t("Trust saved", "تم حفظ مستوى الثقة"));
    },
    "primary",
  );
}
const askTrustButton = (f, c = "") =>
  button(
    t(["Ask ", text(f.alias), " to trust you"], ["اطلب من ", text(f.alias), " أن يثق بك"]),
    withFriend(f, async () => {
      await rpc("ask-trust", f.id);
      say(t(["Asked. ", text(f.alias), " sees the question on their Friends page and decides."], ["أُرسل الطلب. يظهر لدى ", text(f.alias), " في صفحة الأصدقاء، والقرار له."]));
    }),
    c,
  );
/// A friend asks to be trusted. Only the owner's click changes anything.
function askedBanner(f) {
  if (!f.asked) return null;
  return cls(
    el(
      "div",
      icon("friends", 20),
      el(
        "div",
        el("b", t([text(f.alias), " asks you to set them to Trusted"], ["يطلب ", text(f.alias), " أن تجعله موثوقًا"])),
        hint(t(...TRUST_MEANS.trusted)),
        actions(
          button(t("Set to Trusted", "اجعله موثوقًا"), () => trustDialog(f), "primary"),
          button(t("Not now", "ليس الآن"), async () => {
            await rpc("trust-later", f.id);
            await show(2);
          }),
        ),
      ),
    ),
    "ask-banner",
  );
}

/* Names */
/// The same rule as src/names.rs, which has the last word.
const nameField = (value) => {
  const f = field(t("Name", "الاسم"), {
    help: t("Your own name for this friend. Only you see it. Spaces and Arabic are fine.", "الاسم الذي تعرف به صديقك. لا يراه غيرك، ويمكن أن يحوي مسافات وأحرفًا عربية."),
  });
  f.i.maxLength = 96;
  f.i.value = value || "";
  return f;
};
const NAME_BAD = [
  "That name can't be used. Another friend may have it already, or it holds characters that names can't have.",
  "لا يمكن استخدام هذا الاسم. ربما يحمله صديق آخر، أو فيه رموز لا تصلح للأسماء.",
];
function renameDialog(f) {
  const name = nameField(f.alias), bad = cls(el("p"), "field-error"), d = $("dialog");
  bad.setAttribute("role", "alert");
  const save = async () => {
    try {
      await rpc("rename", f.id, name.value);
    } catch (e) {
      bad.textContent = t(...NAME_BAD);
      name.i.focus();
      return;
    }
    d.close();
    await show(2);
    say(t("Name saved", "تم حفظ الاسم"));
  };
  name.i.addEventListener("input", () => (bad.textContent = ""));
  name.i.addEventListener("keydown", (e) => {
    if (e.key === "Enter") void act(save);
  });
  d.replaceChildren(
    el("h2", t(["Rename ", text(f.alias)], ["تغيير اسم ", text(f.alias)])),
    el("div", name.n, bad),
    actions(button(t("Cancel", "تراجع"), () => d.close()), button(t("Save name", "حفظ الاسم"), save, "primary")),
  );
  d.showModal();
  name.i.select();
}

/* Who is there */
/// The last look at a friend, in one line. `f.look` comes from Rust; null means nobody has looked yet.
const statusPill = (f, looking) =>
  f.paused
    ? pill(t("Paused", "موقوف مؤقتًا"), "bad")
    : f.online && f.met !== false
      ? pill(t("Connected", "متصل"), "good")
      : looking
        ? pill(t("Checking…", "جارٍ التحقق…"), "plain")
        : f.met === false
          ? pill(t("Never connected yet", "لم يتصل بعد"), "warn")
        : pill(f.met === null ? t("Not connected now", "غير متصل الآن") : t("Not connected", "غير متصل"));
/// What stands between you two, if anything. An absent friend is not a problem to solve.
function statusLine(f) {
  const look = f.look, code = look?.why;
  if (!look || f.paused || f.reach === false) return null;
  if (code && (code !== "offline" || f.met === false)) return row(icon("alert", 18), reasonText(code, f), f.met === false && code === "different_connection" ? null : reasonAction(code, f, null, "quiet"));
  if (Math.abs(look.clock ?? 0) > 300) return row(icon("alert", 18), reasonText("clock_off", f), reasonAction("clock_off", f, null, "quiet"));
  if (look.old) return row(icon("alert", 18), el("span", t([text(f.alias), " has an older Kinlink. Ask them to update for everything to work."], ["لدى ", text(f.alias), " إصدار أقدم من Kinlink. اطلب منه التحديث ليعمل كل شيء."])));
  if (f.trust === "trusted" && look.trusts === false) return row(icon("alert", 18), reasonText("not_trusted_by_friend", f), askTrustButton(f, "quiet"));
  return null;
}
/// Looks at every friend while the page is open, now and every 30 seconds. A hidden window looks at nobody.
function watchFriends(list, r, update) {
  const round = async () => {
    if (r !== revision) return;
    if (document.visibilityState === "visible")
      await Promise.all(
        list.filter((f) => !f.paused && f.reach !== false).map(async (f) => {
          try {
            Object.assign(f, await rpc("look", f.id));
          } catch {
            return;
          }
          if (r === revision) update(f);
        }),
      );
    if (r === revision) setTimeout(round, 30000);
  };
  void round();
}

/* Test connection */
const TEST_STEPS = {
  relay: ["Your relay", "خادمك الوسيط"],
  friend: [(n) => [n, "'s PC"], (n) => ["جهاز ", n]],
  answer: ["Their answer", "الرد"],
};
function testConnection(f) {
  const out = cls(el("div"), "conn-test");
  out.hidden = true;
  out.setAttribute("role", "status");
  const run = async () => {
    out.hidden = false;
    out.replaceChildren(spinner(t("Testing. This can take up to 30 seconds…", "جارٍ الفحص، وقد يستغرق حتى 30 ثانية…")));
    let v;
    try {
      v = await rpc("test", f.id);
    } catch (e) {
      out.hidden = true;
      throw e;
    }
    const line = (s) => {
      const [en, a] = TEST_STEPS[s.step], label = typeof en === "string" ? t(en, a) : t(en, a)(text(f.alias));
      return cls(
        el(
          "li",
          icon(s.ok ? "check" : "close", 18),
          el("span", ...[].concat(label)),
          cls(el("span", !s.ok ? t("No answer", "لا رد") : s.ms == null ? t("Reached", "تم الوصول") : t(`${s.ms} ms`, `${s.ms} مللي ثانية`)), "num"),
        ),
        s.ok ? "ok" : "bad",
      );
    };
    out.replaceChildren(
      el("ul", ...v.steps.map(line)),
      v.why
        ? el("div", hint(reasonText(v.why, f) || t("Something else went wrong. Try again in a moment.", "حدث خلل آخر. حاول بعد قليل.")), actions(reasonAction(v.why, f, run)))
        : hint(
            v.old
              ? t("You can reach each other. Their Kinlink is older, so ask them to update.", "يصل كل منكما إلى الآخر. إصدار Kinlink لديه أقدم، فاطلب منه التحديث.")
              : t("You can reach each other.", "يصل كل منكما إلى الآخر."),
          ),
    );
  };
  // The same check under the name of what it is for: it finds the cause and offers the button.
  // Where a warning above has that button already, this one keeps its own name.
  const broken = f.met === false && f.reach !== false;
  return { out, open: button(broken ? t("Fix connection", "إصلاح الاتصال") : t("Test connection", "فحص الاتصال"), run, broken ? "primary" : "") };
}

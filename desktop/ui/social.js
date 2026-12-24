// Friends over time: the weekly digest and each friend's own page.
const socialTime = (at) => (at ? moment(at) : t("Not known", "غير معروف"));
function sessionRow(s, alias) {
  const detail = cls(el("div"), "session-recap");
  const open = button(t("Read recap", "قراءة الملخص"), async () => {
    const value = await rpc("majlis", "recap", s.nonce, "read", "").catch(() => null);
    detail.replaceChildren(
      value
        ? el("p", text(value))
        : help(t("This recap is gone. A shared recap can be read for 15 minutes after the majlis.", "لم يعد هذا الملخص متاحًا. تمكن قراءة الملخص المشترك خلال 15 دقيقة بعد المجلس.")),
    );
  }, "quiet");
  return cls(
    el(
      "div",
      row(
        el("b", t("Majlis with ", "مجلس مع "), text(alias)),
        hint(socialTime(s.at), "help"),
        s.cards == null ? null : help(t(`${s.cards} cards exchanged`, `البطاقات المتبادلة: ${s.cards}`)),
        s.recap ? open : null,
      ),
      detail,
    ),
    "session-row",
  );
}
async function fridayCard() {
  const d = await rpc("social", "digest");
  const h = d.health;
  const change = h.delta ? t(h.delta > 0 ? `up ${h.delta} this week` : `down ${-h.delta} this week`, h.delta > 0 ? `ارتفعت ${h.delta} هذا الأسبوع` : `انخفضت ${-h.delta} هذا الأسبوع`) : "";
  const stat = (name, value, note) => cls(el("div", el("dt", name, note ? [el("br"), note] : null), el("dd", String(value))), "stat");
  const quiet = !d.friends && !d.total.pings && !d.total.sessions && !d.total.asks;
  return card(
    null,
    {},
    cls(
      el(
        "details",
        el(
          "summary",
          el("b", t("Your week with friends", "أسبوعك مع الأصدقاء")),
          cls(el("span", t("the week before Friday, ", "الأسبوع السابق للجمعة، "), day(Date.parse(d.friday + "T12:00:00") / 1000)), "summary-note"),
        ),
        quiet
          ? hint(t("A quiet week. Ping a friend or search their shelf to start something.", "أسبوع هادئ. تفقّد صديقًا أو ابحث في رفّه لتبدأ شيئًا."), "muted")
          : cls(
              el(
                "dl",
                stat(t("New friends", "أصدقاء جدد"), d.friends),
                stat(t("Pings", "تنبيهات"), d.total.pings),
                stat(t("Majlis", "المجالس"), d.total.sessions),
                stat(t("Asked from your shelf", "طلبات من رفّك"), d.total.asks),
                h.score == null ? null : stat(t("Workspace health", "سلامة مساحة العمل"), h.score, change),
              ),
              "stats",
            ),
        ...d.sessions.map((m) => sessionRow(m.session, m.alias)),
        help(t("Counted on this PC only.", "تُحسب على هذا الجهاز فقط.")),
      ),
      "digest",
    ),
    h.secrets
      ? cls(
          row(
            icon("alert", 18),
            el("span", t("Your workspace may contain a password or key.", "قد تحوي مساحة عملك كلمة مرور أو مفتاحًا.")),
            button(t("Check it", "افحصها"), () => show(7), "quiet", E.page),
          ),
          "row warn-line",
        )
      : null,
  );
}
const TRUST_MEANS = {
  stranger: ["Can ping you. Sees only what your shelf shows to everyone you've paired with.", "يمكنه تنبيهك، ولا يرى من رفّك إلا المتاح لكل من اقترنت بهم."],
  friend: ["Can ping you, and can also find and ask for what your shelf shows to friends.", "يمكنه تنبيهك، والبحث أيضًا في ما يتيحه رفّك للأصدقاء وطلبه."],
  trusted: ["Everything a friend can do, plus majlis and shared projects with you. You still approve each step.", "كل ما يمكن للصديق، إضافة إلى المجلس والمشاريع المشتركة معك، وتبقى الموافقة على كل خطوة بيدك."],
};
async function friendProfile(f) {
  const current = revision;
  const [{ history: h, items }, mine] = await Promise.all([rpc("social", "profile", f.id), rpc("shelf", "list").catch(() => null)]);
  if (current !== revision) return;
  clearInterval(tick);
  const name = text(f.alias);
  const test = testConnection(f);
  const means = help(t(...TRUST_MEANS[f.trust]));
  const level = select(t("Trust", "مستوى الثقة"), LEVELS, f.trust);
  level.i.onchange = () => means.replaceChildren(t(...TRUST_MEANS[level.value]));
  const confirm = (label, title, detail, yes, args, tone) =>
    button(label, () => confirmAction(title(), hint(detail()), yes, async () => {
      await rpc(...args());
      await show(2);
    }, tone === "danger" ? "danger" : "primary"), tone);
  // The shelf knows what each item is about; the profile only knows its short name.
  const about = new Map(Object.values(mine?.published || {}).map((x) => [x.id, x.description]));
  const list = (ids, none) =>
    ids.length
      ? cls(el("ul", ...ids.map((x) => el("li", about.get(x) ? el("b", text(about.get(x))) : null, " ", code(x)))), "plain-list")
      : hint(none, "muted");
  const asks = Object.entries(h.asks).sort((a, b) => b[1].count - a[1].count);
  panel.replaceChildren(
    actions(button(t("All friends", "كل الأصدقاء"), () => show(2), "quiet back", E.page, "back")),
    card(
      [name],
      { tag: statusPill(f) },
      askedBanner(f),
      (statusLine(f) || worksLine(f)) && cls(el("div", ...[statusLine(f), worksLine(f)].filter(Boolean)), "friend-status"),
      hint(
        f.online
          ? t(`Paired since ${day(h.paired || Date.now() / 1000)}.`, `مقترن منذ ${day(h.paired || Date.now() / 1000)}.`)
          : t(`Last seen ${socialTime(h.seen)}.`, `آخر ظهور: ${socialTime(h.seen)}.`),
        "muted",
      ),
      cls(row(level.n, confirm(t("Change trust", "تغيير الثقة"), () => t(["Change trust for ", name.cloneNode(true), "?"], ["تغيير الثقة لدى ", name.cloneNode(true), "؟"]), () => t(...TRUST_MEANS[level.value]), t("Change trust", "تغيير الثقة"), () => ["trust", f.id, level.value], "")), "row end"),
      means,
      actions(button(t("Rename", "تغيير الاسم"), () => renameDialog(f)), f.paused ? null : test.open),
      test.out,
      h.changed ? help(t(`Last changed ${day(h.changed)}.`, `آخر تغيير: ${day(h.changed)}.`)) : null,
      cls(el("details", el("summary", t("Device ID", "معرّف الجهاز")), help(t("Every PC has its own. Compare it with your friend only if you want to be sure it's still the same PC.", "لكل جهاز معرّف خاص. قارنه مع صديقك فقط إن أردت التأكد أنه الجهاز نفسه.")), idBlock(f.id)), "full"),
    ),
    card(
      t("Shelves", "الرفوف"),
      {},
      cls(
        el(
          "div",
          el("section", el("h3", t(["What ", name.cloneNode(true), " can see on yours"], ["ما يراه ", name.cloneNode(true), " على رفّك"])), list(items, t("Nothing yet. Add something to your shelf, or raise the trust level.", "لا شيء بعد. أضف شيئًا إلى رفّك أو ارفع مستوى الثقة."))),
          el("section", el("h3", t("What you've seen on theirs", "ما رأيته على رفّه")), list(h.shared, t("Nothing yet. Search their shelf from the Shelf page.", "لا شيء بعد. ابحث في رفّه من صفحة المشاركة."))),
        ),
        "halves",
      ),
    ),
    card(
      t("Asked from your shelf", "ما طلبه من رفّك"),
      {},
      asks.length
        ? cls(
            el(
              "table",
              el("thead", el("tr", ...[t("Item", "العنصر"), t("Times", "المرات"), t("Last asked", "آخر طلب")].map((x) => el("th", x)))),
              el("tbody", ...asks.map(([id, a]) => el("tr", el("th", about.get(id) ? text(about.get(id)) : code(id)), cls(el("td", String(a.count)), "num"), el("td", socialTime(a.last))))),
            ),
            "table",
          )
        : hint(t("No requests yet.", "لا طلبات بعد."), "muted"),
    ),
    card(
      t("Together lately", "نشاطكما الأخير"),
      {},
      h.ping ? hint(t(["Last ping from ", name.cloneNode(true), ": " + socialTime(h.ping)], ["آخر تنبيه من ", name.cloneNode(true), ": " + socialTime(h.ping)])) : null,
      ...h.sessions.slice(0, 6).map((s) => sessionRow(s, f.alias)),
      h.ping || h.sessions.length
        ? null
        : hint(t("Nothing yet. Your pings and majlis sessions will show here.", "لا شيء بعد. ستظهر هنا التنبيهات والمجالس بينكما."), "muted"),
    ),
    card(
      t("Pause or remove", "إيقاف أو إزالة"),
      {},
      hint(t("Pausing stops everything this friend sends until you resume. Unpairing removes the friend. To return, they'd need a new identity and a new pairing.", "الإيقاف يمنع كل ما يرسله هذا الصديق حتى تستأنف. أما إلغاء الإقران فيزيل الصديق، وتتطلب عودته هوية جديدة وإقرانًا جديدًا."), "muted"),
      actions(
        f.paused
          ? button(t("Review and resume", "راجع واستأنف"), () => resumeDialog(f), "primary")
          : confirm(t("Pause friend", "إيقاف الصديق مؤقتًا"), () => t(["Pause ", name.cloneNode(true), "?"], ["إيقاف ", name.cloneNode(true), " مؤقتًا؟"]), () => t("Requests from this friend stop until you resume.", "تتوقف طلبات هذا الصديق حتى تستأنف."), t("Pause friend", "إيقاف الصديق مؤقتًا"), () => ["social", "pause", f.id], ""),
        button(t("Unpair", "إلغاء الإقران"), () => unpairDialog(f), "danger", E.revoke),
      ),
    ),
  );
  window.scrollTo(0, 0);
}
/// Who asked for one shelf item, and how often. Kept on this PC.
function shelfCounts(id) {
  const list = cls(el("div"), "shelf-counts");
  const b = button(t("Who asked for this?", "من طلب هذا؟"), async () => {
    const rows = await rpc("social", "item", id);
    list.replaceChildren(
      rows.length
        ? cls(el("ul", ...rows.map((r) => el("li", el("b", text(r.alias)), " ", t(r.count === 1 ? "asked once" : `asked ${r.count} times`, `عدد المرات: ${r.count}`), cls(el("span", t(", last ", "، آخرها ") + socialTime(r.last)), "muted")))), "plain-list")
        : hint(t("Nobody yet.", "لا أحد بعد."), "muted"),
    );
  }, "quiet");
  return el("div", b, list);
}

// Three short original sine motifs. No audio files, URLs or external playback.
// Windows starts an audio process for the first sound, so each chime opens its own player and closes it.
function playChime(kind,volume){
  const notes = {ping:[740,988],approval:[523,659,784],majlis:[392,587,784]}[kind];
  if(!notes || !window.AudioContext || !navigator.userActivation?.hasBeenActive)return;
  const chimeContext=new AudioContext();
  setTimeout(()=>chimeContext.close().catch(()=>{}),1200);
  notes.forEach((frequency,i)=>{
    const at=chimeContext.currentTime+i*0.085;
    const tone=chimeContext.createOscillator(), gain=chimeContext.createGain();
    tone.frequency.value=frequency;
    gain.gain.setValueAtTime(0,at);
    gain.gain.linearRampToValueAtTime(volume*0.0012,at+0.012);
    gain.gain.exponentialRampToValueAtTime(0.0001,at+0.21);
    tone.connect(gain).connect(chimeContext.destination);
    tone.start(at);tone.stop(at+0.22);
  });
}
async function pollChimes(){
  try {
    const {events,volume}=await rpc("social","sounds");
    for(const k of new Set(events))playChime(k,volume);
  } catch { /* daemon starting or stopping */ }
  setTimeout(pollChimes,1200);
}
setTimeout(pollChimes,1200);

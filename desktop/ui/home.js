// Home: your projects, what is running, what waits for your answer, and who is connected. A section with nothing in it isn't
// there, so a newcomer sees two or three lines and not a dashboard of zeros.
const HOME_PAGE = 16;
const homeCard = (title, more, ...body) => card(title, {}, ...body, more ? actions(more) : null);
/// One thing that waits, and the page where it is answered.
const waiting = (words, name, go) => el("li", row(el("span", ...[].concat(words)), button(name, go, "", E.page)));
/// Friends whose unfinished connection the owner doesn't want to hear about on Home. Their card still says it.
const notNow = () => {
  try {
    const v = JSON.parse(localStorage.notNow);
    return Array.isArray(v) ? v : [];
  } catch {
    return [];
  }
};
/// Drawn while the window was behind another one, when boards and projects don't answer.
let homeBlind = false;
addEventListener("focus", () => {
  if (homeBlind && page === HOME_PAGE && !working) void act(() => show(HOME_PAGE), E.page);
});
/// What is running changes by itself. Whoever is in the middle of something here isn't disturbed.
const homeAgain = (r) =>
  (timer = setTimeout(() => {
    if (r !== revision) return;
    if (!document.hasFocus() || working || $("dialog").open || panel.contains(document.activeElement)) return homeAgain(r);
    void act(() => show(HOME_PAGE), E.page);
  }, 30000));
async function homePage(out, r) {
  homeBlind = !document.hasFocus();
  const quiet = (p, other) => p.catch(() => other);
  await orcaLoad();
  const [friends, things, boards, phone, drafts, room, shared, q] = await Promise.all([
    quiet(rpc("friends"), []), thingsLoad(), quiet(boardCall("list"), []), quiet(rpc("telegram", "status"), {}), quiet(rpc("preview"), []),
    quiet(rpc("majlis", "view"), {}), quiet(projectCall("list"), []), quiet(rpc("quota"), null),
  ]);
  const list = (v) => (Array.isArray(v) ? v : []), people = list(friends), work = list(boards);
  /* What needs an answer */
  const asks = [];
  const open = (id) => () => ((boardId = id), show(BOARDS_PAGE));
  if (room?.session?.incoming && !room.session.active) asks.push(waiting(t("A friend invites you to a majlis", "صديق يدعوك إلى مجلس"), t("Look", "عرض"), () => show(MAJLIS_PAGE)));
  for (const f of people.filter((f) => f.asked)) asks.push(waiting(t([text(f.alias), " asks for your trust"], ["يطلب ", text(f.alias), " ثقتك"]), t("Decide", "قرّر"), () => show(2)));
  for (const b of work.filter((b) => b.on && b.asks)) asks.push(waiting(t(["An agent asks you something in ", text(b.name)], ["يسألك وكيل في ", text(b.name)]), t("Answer", "أجب"), open(b.id)));
  for (const b of work.filter((b) => b.on && !b.asks && b.failed)) asks.push(waiting(t(["A step needs a look in ", text(b.name)], ["خطوة تحتاج نظرة في ", text(b.name)]), t("Look", "عرض"), open(b.id)));
  for (const b of work.filter((b) => b.on && !b.asks && !b.failed && b.ready)) asks.push(waiting(t(["It's your turn in ", text(b.name)], ["دورك في ", text(b.name)]), t("Open", "فتح"), open(b.id)));
  for (const p of list(shared).filter((p) => p.status === "invited")) asks.push(waiting(t([text(p.alias), " invites you to a project"], ["يدعوك ", text(p.alias), " إلى مشروع"]), t("Look", "عرض"), () => show(13)));
  const held = list(phone.pending).length + list(drafts).length;
  if (held) asks.push(waiting(t(`${held} waiting in Decisions`, `${held} بانتظارك في الطلبات`), t("Decide", "قرّر"), () => show(3)));
  if (asks.length) out.append(homeCard(t("Needs your answer", "بانتظار ردّك"), null, cls(el("ul", ...asks), "plain-list home-asks")));
  const orca = orcaAsk();
  if (orca) out.append(orca);
  /* What is running */
  const busy = work.filter((b) => b.on && b.running).slice(0, 5);
  if (busy.length) {
    const lines = (await Promise.all(busy.map((b) => quiet(boardCall("view", b.id), null)))).flatMap((b) =>
      list(b?.steps).filter((s) => ["starting", "running"].includes(s.now) && !s.friend).map((s) => {
        const pool = q?.pools?.[s.agent], used = [pool?.["7d"]?.used, pool?.["5h"]?.used].filter((n) => typeof n === "number");
        return el("li", row(orcaKind(s.agent), el("span", el("b", text(s.title)), help([text(b.name), " · ", s.now === "starting" ? t("starting", "يبدأ") : t("in progress", "قيد العمل"), used.length ? [" · ", t(`${Math.round(Math.max(...used))}% of the allowance used`, `استُهلك ${Math.round(Math.max(...used))}% من الحصة`)] : ""])), button(t("Open", "فتح"), open(b.id), "", E.page)));
      }));
    if (lines.length) out.append(homeCard(t("Running now", "يعمل الآن"), null, cls(el("ul", ...lines), "plain-list home-asks")));
  }
  if (r !== revision) return;
  /* My projects */
  const mine = things.things.filter((x) => x.kind === "project" && !x.missing);
  if (mine.length)
    out.append(
      homeCard(
        t("My projects", "مشاريعي"),
        button(t(`All ${things.things.length}`, `الكل ${things.things.length}`), () => ((thingOpen = ""), show(THINGS_PAGE)), "quiet", E.page),
        cls(
          el(
            "ul",
            ...mine.slice(0, 6).map((x) => {
              const b = el("button", el("b", text(x.name)), help([madeOf(x), usedOn(x) ? [" · ", usedOn(x)] : ""]));
              b.type = "button";
              b.onclick = () => act(() => ((thingOpen = x.id), show(THINGS_PAGE)), E.page);
              return el("li", cls(b, "tile"));
            }),
          ),
          "tiles",
        ),
      ),
    );
  /* Friends and the connection */
  const names = cls(el("ul"), "plain-list home-friends");
  // An unfinished pairing can be mended from here, until the owner says not now. Someone who is just off needs nothing.
  const paint = () => names.replaceChildren(...people.slice(0, 8).map((f) => {
    const mend = (f.met === false || f.reach === false) && !f.paused && !notNow().includes(f.id);
    return el("li", row(el("b", text(f.alias)), statusPill(f, !f.look && f.reach !== false), ...(mend ? [
      button(t("Fix connection", "إصلاح الاتصال"), () => (f.reach === false ? fixWay(f) : show(2)), "", E.page),
      button(t("Not now", "ليس الآن"), () => ((localStorage.notNow = JSON.stringify([...notNow(), f.id].slice(-50))), paint()), "quiet"),
    ] : [])));
  }));
  paint();
  out.append(
    homeCard(
      t("Friends", "الأصدقاء"),
      null,
      people.length ? names : hint(t("Nobody is paired with this PC yet.", "لم يقترن أحد بهذا الجهاز بعد.")),
      reachMode() === "disabled" ? null : connectionLine(),
      actions(people.length ? button(t("All friends", "كل الأصدقاء"), () => show(2), "quiet", E.page) : null, button(t("Connect with a friend", "اتصل بصديق"), () => ((pair = {}), show(1)), people.length ? "quiet" : "primary", E.page)),
    ),
  );
  if (people.length) watchFriends(people, r, paint);
  /* What a newcomer can do next */
  if (!things.things.length && !things.unknown) out.append(bringCard(people.length ? "primary" : ""));
  if (!wzDone()) out.append(resumeCard());
  if (r === revision) homeAgain(r);
}

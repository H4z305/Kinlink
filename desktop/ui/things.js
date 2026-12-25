// "My projects": what is already on this PC. Kinlink only remembers where it is (src/things.rs). Names, paths and first lines
// come from files, so they are shown with text() only. Nothing here leaves the PC before the owner shares one item.
const THINGS_PAGE = 15;
let THINGS = null, thingOpen = "", thingsLook = null, thingsFind = "";
const thingsCall = async (...a) => rpc("things", ...a);
async function thingsLoad() {
  THINGS = await thingsCall("state").catch(() => null);
  // Rust answers only while this window is in front, so "nothing" and "not now" are different.
  THINGS = THINGS?.things ? THINGS : { things: [], folders: [], never: [], search: null, unknown: true };
  return THINGS;
}
const MADE = { rust: ["Rust", "Rust"], node: ["Node.js", "Node.js"], python: ["Python", "Python"], dotnet: [".NET", ".NET"], go: ["Go", "Go"], ai: ["AI workspace", "مساحة عمل ذكية"], git: ["Git", "Git"], "": ["Folder", "مجلد"] };
const madeOf = (x) => (x.kind === "skill" ? t("Skill", "مهارة") : t(...(MADE[x.made] || MADE[""])));
const usedOn = (x) => (x.used ? clockFormat({ day: "numeric", month: "short", year: "numeric" })(x.used) : "");
const PRIVATE_NOTE = [
  "This list stays on this PC. Friends see nothing of it, not even how long it is, until you share a single item and have seen exactly what they will see.",
  "تبقى هذه القائمة على هذا الجهاز. لا يرى أصدقاؤك منها شيئًا، ولا حتى طولها، حتى تشارك عنصرًا واحدًا بعد أن ترى تمامًا ما سيظهر لهم.",
];
const matches = (x, words) => words.every((w) => `${x.name} ${x.path} ${x.about}`.toLowerCase().includes(w));
/// A long list draws its first part, and the rest on request.
function longList(items, row, size = 60) {
  const ul = cls(el("ul"), "bd-list things-list");
  const more = (from) => {
    ul.append(...items.slice(from, from + size).map(row));
    if (items.length > from + size) {
      const b = button(t(`Show ${Math.min(size, items.length - from - size)} more of ${items.length}`, `عرض ${Math.min(size, items.length - from - size)} أخرى من ${items.length}`), () => (li.remove(), more(from + size)), "quiet"), li = el("li", b);
      ul.append(li);
    }
  };
  more(0);
  return ul;
}
const thingWords = (x) =>
  cls(
    el("span", el("b", text(x.name)), x.about ? help(text(x.about)) : null, cls(el("span", text(x.path, true), usedOn(x) ? [" · ", usedOn(x)] : ""), "help path")),
    "bd-row-text",
  );
const thingPills = (x) =>
  [
    x.fresh ? pill(t("New", "جديد"), "good") : null,
    x.missing ? pill(t("Not found any more", "لم يعد موجودًا"), "warn") : null,
    pill(madeOf(x), "plain"),
    x.git && x.made !== "git" ? pill("Git", "plain") : null,
  ].filter(Boolean);

/// The way in, from the end of setup, Home and Settings.
const bringCard = (tone = "") =>
  card(
    t("Bring in what you already have", "أحضر ما لديك بالفعل"),
    {},
    hint(t("Kinlink can list the projects and skills on this PC. The list stays here.", "يستطيع Kinlink عرض المشاريع والمهارات الموجودة على هذا الجهاز. تبقى القائمة هنا.")),
    actions(button(t("Look for them", "ابحث عنها"), () => show(THINGS_PAGE), tone, E.page)),
  );
async function thingsPage(out, r) {
  const v = await thingsLoad(), search = v.search;
  if (thingOpen) {
    const x = v.things.find((y) => y.id === thingOpen);
    if (x) return thingView(out, x);
    thingOpen = "";
  }
  if (search?.running) return thingsRunning(out, r, search);
  if (thingsLook) return thingsChoose(out);
  if (search?.found?.length && !thingsSkip) return thingsFound(out, search);
  if (!v.things.length) return thingsChoose(out, search);
  return thingsMine(out, v, search);
}
/* Where to look */
async function thingsChoose(out, last) {
  if (!thingsLook) {
    // The service answers only while this window is in front. No answer isn't "no folders", so it is asked again next time.
    const found = await thingsCall("suggest").catch(() => null);
    const fresh = { folders: (found ?? []).map((p) => ({ p, on: true })), skills: true, orca: true };
    if (found) thingsLook = fresh;
    var once = fresh;
  }
  const st = thingsLook ?? once;
  await orcaLoad();
  const has = THINGS.things.length > 0, err = cls(el("p"), "field-error");
  err.setAttribute("role", "alert");
  const rows = st.folders.map((f) => {
    const i = el("input");
    Object.assign(i, { type: "checkbox", checked: f.on });
    i.onchange = () => (f.on = i.checked);
    return el("li", cls(el("label", i, text(f.p, true)), "check-line"));
  });
  const skills = toggle(t("Skills of Claude, Codex and others", "مهارات Claude وCodex وغيرهما"), st.skills, t("From their usual places on this PC.", "من أماكنها المعتادة على هذا الجهاز."));
  skills.i.onchange = () => (st.skills = skills.i.checked);
  const orca = withOrca() ? toggle(t("Projects that Orca already knows", "المشاريع التي يعرفها Orca"), st.orca, t("Names and folders only. Nothing your agents wrote.", "الأسماء والمجلدات فقط، ولا شيء مما كتبه وكلاؤك.")) : null;
  if (orca) orca.i.onchange = () => (st.orca = orca.i.checked);
  const look = (only) => async () => {
    await thingsCall("search", JSON.stringify(only ? { folders: [], skills: false, orca: true } : { folders: st.folders.filter((f) => f.on).map((f) => f.p), skills: st.skills, orca: !!orca && st.orca }));
    thingsLook = null;
    thingsSkip = false;
    await show(THINGS_PAGE);
  };
  out.append(
    card(
      t("Bring in what you already have", "أحضر ما لديك بالفعل"),
      { sub: t("Kinlink looks for projects and skills and remembers where they are. It doesn't move, copy or change any file.", "يبحث Kinlink عن المشاريع والمهارات ويتذكر أماكنها، ولا ينقل أي ملف ولا ينسخه ولا يغيّره.") },
      // Someone who works with Orca has the list already. It comes first, and is enough by itself.
      orca ? orca.n : null,
      orca ? actions(button(t("Take only the ones from Orca", "خذ مشاريع Orca فقط"), look(true), "", ["Orca didn't answer. Open it, then try again.", "لم يردّ Orca. افتحه ثم حاول مجددًا."])) : null,
      el("h3", orca ? t("And look in these folders", "وابحث في هذه المجلدات") : t("Look in these folders", "ابحث في هذه المجلدات")),
      rows.length ? cls(el("ul", ...rows), "plain-list") : hint(t("Add the folder where your projects are.", "أضف المجلد الذي فيه مشاريعك."), "muted"),
      actions(
        button(t("Add a folder", "إضافة مجلد"), async () => {
          const p = await thingsCall("pick");
          if (!p) return;
          if (!(await thingsCall("check", p))) {
            err.textContent = t("Pick a smaller folder. Whole drives, your whole user folder, system folders and places of keys are never searched.", "اختر مجلدًا أصغر. لا يبحث Kinlink في قرص كامل أو مجلد المستخدم كله أو مجلدات النظام أو أماكن المفاتيح.");
            return;
          }
          if (!st.folders.some((f) => f.p === p)) st.folders.push({ p, on: true });
          await show(THINGS_PAGE);
        }, "", null, "folder"),
      ),
      err,
      skills.n,
      hint(t(...PRIVATE_NOTE)),
      help(t("It never opens hidden folders, places of passwords and keys, browser profiles, mail, or files that are only in the cloud. It reads the title and first line of a README or SKILL.md, and nothing else.", "لا يفتح أبدًا المجلدات المخفية وأماكن كلمات المرور والمفاتيح وملفات المتصفح والبريد والملفات الموجودة في السحابة فقط. يقرأ عنوان README أو SKILL.md وسطره الأول ولا شيء غير ذلك.")),
      last?.end && !last.running ? alertLine(foundEnd(last)) : null,
      actions(
        primary(t("Look now", "ابحث الآن"), look(false), ["Couldn't look. Choose at least one folder that still exists.", "تعذّر البحث. اختر مجلدًا واحدًا موجودًا على الأقل."]),
        has ? button(t("Cancel", "تراجع"), () => ((thingsLook = null), show(THINGS_PAGE)), "quiet") : null,
      ),
    ),
    THINGS.never.length ? neverCard() : "",
  );
}
function thingsRunning(out, r, search) {
  const line = spinner(t("Looking…", "جارٍ البحث…")), n = help("");
  const paint = (s) => n.replaceChildren(t(`${s.folders} folders, ${s.count} found so far`, `${s.folders} مجلد، ووُجد ${s.count} حتى الآن`));
  paint(search);
  out.append(card(t("Looking at what you have", "جارٍ التعرف على ما لديك"), { sub: t("You can go on using Kinlink meanwhile.", "يمكنك متابعة استخدام Kinlink في هذه الأثناء.") }, line, n, actions(button(t("Stop", "إيقاف"), () => thingsCall("stop"), "", null, "stop"))));
  const look = async () => {
    if (r !== revision) return;
    const s = (await thingsLoad()).search;
    if (r !== revision) return;
    if (!s?.running) return act(() => show(THINGS_PAGE), E.page);
    paint(s);
    timer = setTimeout(look, 500);
  };
  timer = setTimeout(look, 400);
}
const foundEnd = (s) =>
  ({
    time: t("The search stopped after one minute. Choose smaller folders to see the rest.", "توقف البحث بعد دقيقة واحدة. اختر مجلدات أصغر لترى الباقي."),
    many: t("There is more than Kinlink takes in at once. Choose smaller folders to see the rest.", "يوجد أكثر مما يعرضه Kinlink دفعة واحدة. اختر مجلدات أصغر لترى الباقي."),
    stopped: t("You stopped the search. This is what it had found.", "أوقفت البحث. هذا ما وُجد حتى ذلك الحين."),
    done: s.found?.length ? "" : t("Nothing new found there.", "لم يوجد شيء جديد هناك."),
  })[s.end] || "";
const orcaNote = (s) => (s.orca && s.orca !== "ready" ? help(t("Orca didn't answer, so its projects are missing here.", "لم يرد Orca، فمشاريعه غير موجودة هنا.")) : null);
/* What was found: choose, then bring in */
function thingsFound(out, search) {
  const chosen = new Set(search.found.filter((x) => x.kind === "project").map((x) => x.id));
  const go = primary("", async () => {
    await thingsCall("import", JSON.stringify([...chosen]));
    // What was left out isn't asked about again until the next search.
    thingsSkip = true;
    await show(THINGS_PAGE);
    say(t(`Brought in ${chosen.size}`, `أُحضر ${chosen.size}`));
  });
  const all = button("", () => {
    const on = shown.every((x) => chosen.has(x.id));
    for (const x of shown) on ? chosen.delete(x.id) : chosen.add(x.id);
    draw();
  }, "quiet");
  const find = field(t("Search", "بحث"), { placeholder: t("Name or folder", "الاسم أو المجلد") }), box = el("div");
  let shown = search.found;
  const count = () => {
    go.textContent = t(`Bring in ${chosen.size}`, `أحضر ${chosen.size}`);
    go.disabled = !chosen.size;
    all.textContent = shown.length && shown.every((x) => chosen.has(x.id)) ? t("Clear all", "إلغاء تحديد الكل") : t(`Select all ${shown.length}`, `تحديد الكل ${shown.length}`);
  };
  const row = (x) => {
    const i = el("input");
    Object.assign(i, { type: "checkbox", checked: chosen.has(x.id) });
    i.onchange = () => (i.checked ? chosen.add(x.id) : chosen.delete(x.id), count());
    return el("li", cls(el("div", cls(el("label", i, thingWords(x)), "thing-pick"), ...thingPills(x), button(t("Never show", "لا تُظهره أبدًا"), async () => {
      await thingsCall("never", x.id);
      chosen.delete(x.id);
      await show(THINGS_PAGE);
    }, "quiet")), "bd-row thing-row"));
  };
  const draw = () => {
    const words = find.i.value.toLowerCase().split(/\s+/).filter(Boolean);
    shown = search.found.filter((x) => matches(x, words));
    const group = (kind, name) => {
      const some = shown.filter((x) => x.kind === kind);
      return some.length ? [el("h3", name, " ", nr(some.length)), longList(some, row)] : [];
    };
    box.replaceChildren(...group("project", t("Projects", "المشاريع")), ...group("skill", t("Skills", "المهارات")), ...(shown.length ? [] : [hint(t("Nothing matches.", "لا يوجد تطابق."), "muted")]));
    count();
  };
  find.i.oninput = draw;
  draw();
  const end = foundEnd(search);
  out.append(
    ...[
      hint(t("Choose what Kinlink should know. Your files stay where they are.", "اختر ما ينبغي أن يعرفه Kinlink. تبقى ملفاتك في مكانها.")),
      end ? alertLine(end) : null,
      search.shut ? help(t(`${search.shut} folders couldn't be opened and were left out.`, `تعذّر فتح ${search.shut} من المجلدات فتُركت.`)) : null,
      orcaNote(search),
      cls(el("div", find.n, all), "row end"),
      box,
      cls(el("div", button(t("Not now", "ليس الآن"), () => ((thingsSkip = true), show(THINGS_PAGE)), "quiet"), go), "wiz-nav"),
    ].filter(Boolean),
  );
}
let thingsSkip = false;
/// What setup and Settings found already. Nothing new is looked for.
async function toolsLine() {
  const names = (await aisFound()).map((f) => f.name);
  if (withOrca()) names.push("Orca");
  if (!names.length) return null;
  return row(icon("tool", 18), el("span", t("AI tools on this PC: ", "أدوات الذكاء الاصطناعي على هذا الجهاز: "), el("b", names.join(t(", ", "، ")))), button(t("My AIs", "أدواتي الذكية"), () => show(AIS_PAGE), "quiet", E.page));
}
/* What Kinlink knows */
async function thingsMine(out, v, search) {
  await orcaLoad();
  const tools = await toolsLine();
  const find = field(t("Search", "بحث"), { placeholder: t("Name or folder", "الاسم أو المجلد") }), box = el("div");
  find.i.value = thingsFind;
  const row = (x) => {
    const b = el("button", thingWords(x), ...thingPills(x), icon("back", 18));
    b.type = "button";
    b.onclick = () => act(() => ((thingOpen = x.id), show(THINGS_PAGE)), E.page);
    return el("li", cls(b, "bd-row"));
  };
  const draw = () => {
    thingsFind = find.i.value;
    const words = thingsFind.toLowerCase().split(/\s+/).filter(Boolean), some = v.things.filter((x) => matches(x, words));
    const group = (kind, name) => {
      const g = some.filter((x) => x.kind === kind);
      return g.length ? [el("h3", name, " ", nr(g.length)), longList(g, row)] : [];
    };
    box.replaceChildren(...group("project", t("Projects", "المشاريع")), ...group("skill", t("Skills", "المهارات")), ...(some.length ? [] : [hint(t("Nothing matches.", "لا يوجد تطابق."), "muted")]));
  };
  find.i.oninput = draw;
  draw();
  const again = button(t("Look for new ones", "ابحث عن الجديد"), async () => {
    thingsSkip = false;
    await orcaLoad();
    await thingsCall("search", JSON.stringify({ folders: v.folders, skills: true, orca: withOrca() }));
    await show(THINGS_PAGE);
  }, "", ["Couldn't look. One of the folders may be gone.", "تعذّر البحث. ربما لم يعد أحد المجلدات موجودًا."], "refresh");
  out.append(
    ...[
      cls(el("div", find.n, again, button(t("Look in other folders", "ابحث في مجلدات أخرى"), () => ((thingsLook = { folders: v.folders.map((p) => ({ p, on: true })), skills: true, orca: true }), show(THINGS_PAGE)), "quiet")), "row end"),
      search?.end ? help(foundEnd(search) || "") : null,
      box,
      tools,
      help(t(...PRIVATE_NOTE)),
      v.never.length ? neverCard() : null,
    ].filter(Boolean),
  );
}
const neverCard = () =>
  cls(
    el("details", el("summary", t(`Folders that are never shown (${THINGS.never.length})`, `مجلدات لا تظهر أبدًا (${THINGS.never.length})`)),
      cls(el("ul", ...THINGS.never.map((p, i) => el("li", row(text(p, true), button(t("Allow again", "السماح مجددًا"), async () => { await thingsCall("allow", String(i)); await show(THINGS_PAGE); }, "quiet"))))), "plain-list")),
    "by-hand",
  );
/* One of them */
function thingView(out, x) {
  const project = x.kind === "project";
  const note = help("");
  note.setAttribute("role", "status");
  out.append(
    cls(el("div", button(t("All of them", "الكل"), () => ((thingOpen = ""), show(THINGS_PAGE)), "quiet", null, "back"), el("h2", text(x.name)), ...thingPills({ ...x, fresh: false })), "bd-head"),
    card(
      null,
      {},
      x.about ? hint(text(x.about)) : null,
      facts([t("Folder", "المجلد"), text(x.path, true)], ...(usedOn(x) ? [[t("Last change", "آخر تغيير"), usedOn(x)]] : [])),
      x.missing ? alertLine(t("This folder isn't there any more. If you moved it, look for new ones.", "لم يعد هذا المجلد موجودًا. إن نقلته فابحث عن الجديد.")) : null,
      actions(
        ...(project && !x.missing
          ? [
              withOrca() ? button(t("Open in Orca", "فتح في Orca"), async () => note.replaceChildren(...[].concat(orcaOpened(await thingsCall("orca-open", x.id), x))), "primary") : null,
              button(t("New board", "لوحة جديدة"), () => boardFrom(x), withOrca() ? "" : "primary"),
              button(t("Start with a friend", "ابدأ مع صديق"), () => togetherDialog(x)),
            ]
          : []),
        button(t("Share", "مشاركة"), () => shareThing(x)),
        x.missing ? null : button(t("Open folder", "فتح المجلد"), () => thingsCall("open", x.id), "quiet"),
      ),
      note,
    ),
    actions(
      button(t("Take it off this list", "إزالته من القائمة"), async () => { await thingsCall("forget", x.id); thingOpen = ""; await show(THINGS_PAGE); }, "quiet"),
      button(t("Never show this folder", "لا تُظهر هذا المجلد أبدًا"), async () => { await thingsCall("never", x.id); thingOpen = ""; await show(THINGS_PAGE); }, "quiet"),
    ),
    help(t("Neither changes the folder itself.", "لا يغيّر أي منهما المجلد نفسه.")),
  );
}
const orcaOpened = (word, x) =>
  word === "open"
    ? t("Opened in Orca.", "فُتح في Orca.")
    : word === "sidebar"
      ? t("Orca knows this folder. Open it from Orca's sidebar: folders without Git can't be opened from outside.", "يعرف Orca هذا المجلد. افتحه من الشريط الجانبي في Orca، فالمجلدات بلا Git لا تُفتح من الخارج.")
      : word === "unknown"
        ? [t("Orca doesn't know this folder yet. ", "لا يعرف Orca هذا المجلد بعد. "), addToOrca(x, () => show(THINGS_PAGE))]
        : ORCA_TROUBLE()[word] || t("Orca didn't answer.", "لم يرد Orca.");
const addToOrca = (x, then) =>
  button(t("Add it to Orca", "أضفه إلى Orca"), async () => {
    const word = await thingsCall("orca-add", x.id);
    if (word !== "added") return say(ORCA_TROUBLE()[word] || t("Orca didn't take it.", "لم يقبله Orca."), true);
    await then();
    say(t("Orca knows it now.", "أصبح Orca يعرفه."));
  }, "quiet");
/// A board draft that already knows its folder. `boardWants` is read by board.js once Orca's workspaces are known.
let boardWants = null;
async function boardFrom(x) {
  boardWants = x;
  await openBoard("own", [...x.name].slice(0, 60).join("").trim() || "Board");
}
const slash = (p) => String(p).replaceAll("/", "\\").replace(/\\+$/, "").toLowerCase();
/// The owner's name for a workspace of Orca, when they imported that folder.
const knownAs = (path) => THINGS?.things.find((x) => x.kind === "project" && slash(x.path) === slash(path));
/// "owner/repo" out of an address of a host that a shared project can name.
const repoOf = (url) => url?.match(/^https:\/\/github\.com\/([\w.-]+\/[\w.-]+?)(?:\.git)?$/)?.[1] || "";
let projectWants = null;
function togetherDialog(x) {
  const d = $("dialog");
  d.replaceChildren(
    el("h2", t(["Start “", text(x.name), "” with a friend"], ["ابدأ «", text(x.name), "» مع صديق"])),
    el("div", hint(t("Your friend learns its name only when you send the invitation.", "لا يعرف صديقك اسمه إلا عندما ترسل الدعوة."))),
    actions(
      button(t("Cancel", "تراجع"), () => d.close(), "quiet"),
      button(t("Plan it in a majlis", "خطّطا له في مجلس"), async () => {
        d.close();
        MJ.start = { step: 0, minutes: "60", workspace: [...x.name].slice(0, 100).join("") };
        await show(MAJLIS_PAGE);
      }),
      button(t("Make a shared project", "أنشئ مشروعًا مشتركًا"), async () => {
        const { url } = await thingsCall("address", x.id);
        projectWants = { goal: x.name, repo: repoOf(url) };
        d.close();
        await show(13);
      }, "primary"),
    ),
  );
  d.showModal();
}
/* Share: one item, after seeing exactly what friends will see */
async function shareThing(x) {
  const where = x.kind === "project" ? await thingsCall("address", x.id).catch(() => ({})) : {};
  const d = $("dialog"), bytes = (s) => new TextEncoder().encode(s).length;
  const id = field(t("Name on your shelf", "الاسم على رفّك"), { dir: "ltr", help: t("Latin letters, digits, - and _.", "أحرف لاتينية وأرقام و- و_.") });
  const about = field(t("Short description", "وصف قصير")), level = select(t("Who may see it", "من يراه"), AUDIENCE, "friend");
  const link = where.url ? toggle(t("With its address, so they can get it", "مع عنوانه ليتمكنوا من الحصول عليه"), false, text(where.url, true)) : null;
  id.i.value = x.name.normalize("NFKD").replace(/[^A-Za-z0-9_-]+/g, "-").replace(/^-+|-+$/g, "").slice(0, 48) || "project";
  id.i.maxLength = 48;
  about.i.value = [...(x.about || x.name)].slice(0, 90).join("");
  const seen = cls(el("div"), "preview-box"), bad = cls(el("p"), "field-error");
  bad.setAttribute("role", "alert");
  const words = () => [about.i.value.trim(), link?.i.checked ? where.url : ""].filter(Boolean).join(" ");
  const draw = () => {
    seen.replaceChildren(code(id.i.value), hint(text(words())));
    bad.textContent = !/^[A-Za-z0-9_-]{1,48}$/.test(id.i.value) ? t("The name can't be used.", "لا يمكن استخدام هذا الاسم.") : !words() || bytes(words()) > 192 ? t("Write a description of at most 192 bytes.", "اكتب وصفًا لا يتجاوز 192 بايت.") : "";
    go.disabled = !!bad.textContent;
  };
  const go = button(t("Share it", "شاركه"), async () => {
    await rpc("shelf", "add", id.i.value, "listing", level.value, words());
    const staged = (await rpc("shelf", "list")).staged?.[id.i.value];
    await rpc("shelf", "publish", id.i.value, String(staged.version));
    d.close();
    say(t("Shared. You can take it off your shelf any time.", "تمت المشاركة. يمكنك إزالته من رفّك متى شئت."));
  }, "primary", ["Couldn't share it. Something on your shelf may have this name already.", "تعذّرت المشاركة. ربما يوجد على رفّك عنصر بهذا الاسم."]);
  for (const i of [id.i, about.i]) i.oninput = draw;
  if (link) link.i.onchange = draw;
  draw();
  d.replaceChildren(
    el("h2", t("Share this one item", "شارك هذا العنصر وحده")),
    cls(el(
      "div",
      id.n,
      about.n,
      level.n,
      link?.n ?? null,
      where.why === "private" ? help(t("Its address holds a name or password, so it can't be shared.", "في عنوانه اسم أو كلمة مرور، فلا يمكن مشاركته.")) : null,
      el("h3", t("This is exactly what they will see", "هذا تمامًا ما سيرونه")),
      seen,
      bad,
      help(t("Not the folder, not where it is, and nothing else from your list.", "لا المجلد ولا مكانه ولا أي شيء آخر من قائمتك.")),
    ), "form-stack"),
    actions(button(t("Cancel", "تراجع"), () => d.close(), "quiet"), go),
  );
  d.showModal();
}
/// On something a friend shares: an address at its end, as shareThing() writes it. Rust checks the address again.
function getProject(description) {
  const url = String(description).match(/(?:^|\s)(https:\/\/[^\s]+)$/)?.[1];
  if (!url || !repoShape(url)) return null;
  return button(t("Get this project", "احصل على هذا المشروع"), async () => {
    if (!(await thingsCall("gettable", url))) return say(t("Kinlink can't use this address.", "لا يستطيع Kinlink استخدام هذا العنوان."), true);
    const d = $("dialog"), note = el("div");
    const go = button(t("Choose a folder and get it", "اختر مجلدًا واحصل عليه"), () => {
      go.disabled = true;
      note.replaceChildren(spinner(t("Getting it…", "جارٍ الجلب…")));
      // Not through act(): it may take minutes, and the rest of Kinlink stays usable.
      thingsCall("get", url).then(
        (v) => {
          go.disabled = false;
          note.replaceChildren(
            v?.ok ? hint(t(["It's in ", text(v.path, true)], ["أصبح في ", text(v.path, true)]))
              : v?.why === "no_git" ? hint(t("This needs Git for Windows. Install it, then try again.", "يلزم Git for Windows. ثبّته ثم حاول مرة أخرى."))
              : v ? hint(t("Couldn't get it. It may be private or gone, or the connection dropped.", "تعذّر جلبه. ربما هو خاص أو لم يعد موجودًا، أو انقطع الاتصال.")) : "",
          );
        },
        () => ((go.disabled = false), note.replaceChildren(hint(t("Couldn't get it. A folder of that name may be there already.", "تعذّر جلبه. ربما يوجد مجلد بالاسم نفسه.")))),
      );
    }, "primary");
    d.replaceChildren(
      el("h2", t("Get this project?", "تريد الحصول على هذا المشروع؟")),
      el("div", facts([t("From", "من"), code(url)]), hint(t("Kinlink copies the files into a folder you choose and runs nothing from them. The host of that address sees your IP address.", "ينسخ Kinlink الملفات إلى مجلد تختاره ولا يشغّل منها شيئًا. يرى مستضيف هذا العنوان عنوان IP الخاص بك.")), note),
      actions(button(t("Close", "إغلاق"), () => d.close(), "quiet"), go),
    );
    d.showModal();
  });
}
const repoShape = (url) => url.length <= 160 && /^https:\/\/[a-z0-9.-]+\/[\w./-]+$/i.test(url);

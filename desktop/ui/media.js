// V1-5: pictures, PDFs and voice notes. Everything shown here reaches the page already cleaned by Rust:
// pictures are bare PNG data URLs, PDFs are metadata only, and peer text is only ever set as text.
const MEDIA_PAGE = 11,
  VOICE_PAGE = 12;
const sizeText = (n) => (n >= 1048576 ? (n / 1048576).toFixed(1) + t(" MB", " ميغابايت") : Math.max(1, Math.round(n / 1024)) + t(" KB", " كيلوبايت"));
const two = (n) => String(n).padStart(2, "0");
const clockText = (s) => moment(s);
const FLAGS = {
  javascript: ["Contains JavaScript", "يحتوي على JavaScript"],
  "auto-action": ["Runs something when opened", "ينفّذ شيئًا عند فتحه"],
  launch: ["Can launch a program", "يستطيع تشغيل برنامج"],
  "embedded-file": ["Has a file inside", "يحتوي على ملف مضمّن"],
  encrypted: ["Encrypted", "مشفّر"],
  link: ["Has web links", "يحتوي على روابط"],
  "rich-content": ["Has active forms or media", "يحتوي على نماذج أو وسائط نشطة"],
  "huge-object-count": ["Unusually many objects", "عدد غير معتاد من العناصر"],
  "not-parsed": ["Could not be read safely", "تعذّرت قراءته بأمان"],
};
const REMOVED = {
  exif: ["Camera details", "تفاصيل الكاميرا"],
  gps: ["Location", "الموقع"],
  text: ["Embedded text", "نص مضمّن"],
  xmp: ["Editing details", "تفاصيل التحرير"],
};
const MD = {
  pick: [
    "Couldn't prepare that file. Pictures must be PNG, JPEG or WebP, up to 2 MB and 4096 pixels on each side. PDFs must be real PDFs up to 2 MB. Pick the file again.",
    "تعذّر تجهيز الملف. يجب أن تكون الصور بصيغة PNG أو JPEG أو WebP بحجم أقصاه 2 ميغابايت و4096 بكسل لكل ضلع، وملفات PDF حقيقية حتى 2 ميغابايت. اختر الملف من جديد.",
  ],
  publish: [
    "Couldn't publish. Prepare the preview again, then publish.",
    "تعذّر النشر. جهّز المعاينة من جديد ثم انشر.",
  ],
  get: [
    "Couldn't get that item. Your friend may be away or busy, or it isn't a picture or PDF that passes Kinlink's checks.",
    "تعذّر الحصول على العنصر. قد يكون صديقك بعيدًا أو مشغولًا، أو أنه ليس صورة أو PDF يجتاز فحوص Kinlink.",
  ],
  list: [
    "Couldn't read that friend's shelf. Check that they are online.",
    "تعذّرت قراءة رفّ هذا الصديق. تأكد من أنه متصل.",
  ],
  save: [
    "Couldn't save the file. Choose a folder you can write to; Kinlink never overwrites an existing file.",
    "تعذّر حفظ الملف. اختر مجلدًا يمكنك الكتابة فيه، فلن يستبدل Kinlink أي ملف موجود.",
  ],
  voice: [
    "That didn't work. Check the address (it must be on this PC, like http://127.0.0.1:8178) and try again.",
    "لم تنجح العملية. تحقق من العنوان (يجب أن يكون على هذا الجهاز مثل http://127.0.0.1:8178) ثم أعد المحاولة.",
  ],
  pre: [
    "Couldn't prepare the draft. Pick a friend at Friend level or higher and keep the text short.",
    "تعذّر تجهيز المسودة. اختر صديقًا بمستوى صديق أو أعلى واجعل النص قصيرًا.",
  ],
  send: [
    "Couldn't send. The draft may have expired, or your friend is offline. Preview it again.",
    "تعذّر الإرسال. ربما انتهت صلاحية المسودة أو أن صديقك غير متصل. جهّزها من جديد.",
  ],
};
function showDialog(title, body, ...acts) {
  const d = $("dialog");
  const close = button(t("Close", "إغلاق"), () => d.close());
  d.replaceChildren(el("h2", title), body, actions(...acts, close));
  d.showModal();
  close.focus();
}
const flagPills = (flags) => (flags || []).filter((f) => FLAGS[f]).map((f) => pill(t(...FLAGS[f]), "warn"));
/// What cleaning took out of a received picture, as a sentence: a bare "Location" could read as still there.
const removedLine = (r) => {
  const names = (r || []).filter((k) => REMOVED[k]).map((k) => t(REMOVED[k][0].toLowerCase(), REMOVED[k][1]));
  return names.length ? help(t("Removed before you saw it: ", "أُزيل قبل أن تراها: ") + names.join(t(", ", "، "))) : null;
};
const removedPills = (r) => (r || []).filter((k) => REMOVED[k]).map((k) => pill(t(...REMOVED[k]), "good"));
function pdfFacts(m) {
  const p = m.pdf || {};
  return cls(
    el(
      "div",
      cls(el("div", icon("list", 28), el("b", t("PDF: details only", "PDF: التفاصيل فقط"))), "md-pdf-head"),
      el(
        "dl",
        el("dt", t("Title", "العنوان")),
        el("dd", p.title ? text(p.title) : t("Unknown", "غير معروف")),
        el("dt", t("Pages", "الصفحات")),
        el("dd", p.pages == null ? t("Unknown", "غير معروف") : String(p.pages)),
        m.size ? [el("dt", t("Size", "الحجم")), el("dd", sizeText(m.size))] : null,
      ),
      cls(el("div", ...flagPills(p.flags)), "row"),
    ),
    "md-pdf",
  );
}
const pickName = (name) =>
  name
    .replace(/\.[^.]+$/, "")
    .replace(/[^A-Za-z0-9_-]+/g, "-")
    .replace(/^-+|-+$/g, "")
    .slice(0, 48);

// ---- Pictures and files page ----
async function mediaPage(out, r) {
  const [friendsList, data] = await Promise.all([rpc("friends"), rpc("media", "list")]);
  const redraw = () => show(MEDIA_PAGE);
  const inbox = data.inbox,
    outbox = data.outbox;
  out.append(
    ...(inbox.length ? [inboxCard(inbox, redraw), stageCard(redraw)] : [stageCard(redraw)]),
    outboxCard(outbox, redraw),
    friendCard(friendsList.filter((f) => !f.paused), redraw),
    ...(inbox.length ? [] : [inboxCard(inbox, redraw)]),
  );
}
function stageCard(after) {
  const picked = { name: "", kind: "image" },
    chosen = cls(el("b"), "md-chosen"),
    preview = el("div");
  const id = field(t("Short name", "اسم قصير"), {
    dir: "ltr",
    placeholder: "team-photo",
    help: t("Friends use it to ask for this. Latin letters, digits, - or _", "يستخدمه أصدقاؤك لطلب الملف. أحرف لاتينية وأرقام و- أو _"),
  });
  const desc = field(t("What is it?", "ما هذا الملف؟"), { placeholder: t("The view from the second camp", "المنظر من المخيم الثاني") });
  desc.i.maxLength = 192;
  const level = select(t("Who can see it", "من يراه"), [["friend", "Friends and trusted", "الأصدقاء والموثوقون"], ["trusted", "Trusted only", "الموثوقون فقط"]], "friend");
  const choose = button(
    t("Choose a picture or PDF…", "اختر صورة أو ملف PDF…"),
    async () => {
      const f = await rpc("media", "pick");
      if (!f.name) return;
      picked.name = f.name;
      picked.kind = /\.pdf$/i.test(f.name) ? "pdf" : "image";
      chosen.replaceChildren(ltr(f.name));
      if (!id.i.value) id.i.value = pickName(f.name);
      preview.replaceChildren();
      more.hidden = false;
      desc.i.focus();
    },
    "",
    MD.pick,
    "image",
  );
  const prepare = primary(
    t("Preview what will be shared", "معاينة ما سيُشارك"),
    async () => {
      if (!desc.i.reportValidity() || !id.i.reportValidity()) return;
      const r = await rpc("media", "stage", "", picked.kind, level.value, id.value, desc.value);
      picked.name = "";
      chosen.replaceChildren();
      more.hidden = true;
      preview.replaceChildren(previewView(r, after));
    },
    MD.pick,
  );
  // The rest of the form matters only once there is a file.
  const more = cls(el("div", desc.n, cls(el("div", id.n, level.n), "grid2"), actions(prepare)), "md-more");
  more.hidden = true;
  return card(
    t("Share a picture or PDF", "شارك صورة أو ملف PDF"),
    { sub: t("Pictures are cleaned on this PC first: camera details and location are removed. You see exactly what will be shared before it goes on your shelf.", "تُنظَّف الصور على هذا الجهاز أولًا فتُزال تفاصيل الكاميرا والموقع. ترى بالضبط ما سيُشارك قبل أن يوضع على رفّك.") },
    row(choose, chosen),
    more,
    preview,
  );
}
function previewView(r, after) {
  const p = r.preview;
  return cls(
    el(
      "div",
      el("h3", t("Check before it goes on your shelf", "راجع قبل وضعه على رفّك")),
      p.kind === "image"
        ? picture(p.thumb, t("Preview of the cleaned picture", "معاينة الصورة بعد التنظيف"), "md-thumb")
        : pdfFacts({ pdf: p.pdf, size: p.bytesOut, sha: p.sha }),
      cls(el("div", pill(t(`${sizeText(p.bytesIn)} in`, `${sizeText(p.bytesIn)} قبل`), "plain"), pill(t(`${sizeText(p.bytesOut)} to send`, `${sizeText(p.bytesOut)} للإرسال`), "plain"), ...removedPills(p.removed)), "row"),
      hint(
        p.kind === "image"
          ? t("Friends receive a plain PNG. Camera details, location and embedded text are removed.", "يتلقى الأصدقاء صورة PNG عادية. تُزال تفاصيل الكاميرا والموقع والنص المضمّن.")
          : t("A PDF is sent exactly as it is. It can carry an author name, edit history or hidden text.", "يُرسل ملف PDF كما هو تمامًا. قد يحمل اسم المؤلف أو سجل التعديلات أو نصًا مخفيًا."),
        "help",
      ),
      actions(
        primary(t("Publish to my shelf", "انشر على رفّي"), async () => {
          await rpc("shelf", "publish", r.item, r.version);
          say(t("Published to your shelf.", "نُشر على رفّك."));
          await after();
        }, MD.publish),
        button(t("Discard", "تجاهل"), async () => {
          await rpc("media", "unshelve", r.item);
          await after();
        }),
      ),
    ),
    "md-preview",
  );
}
function outboxCard(items, after) {
  return card(
    t("On your shelf", "على رفّك"),
    {},
    items.length
      ? cls(
          el(
            "div",
            ...items.map((m) =>
              cls(
                el(
                  "div",
                  m.kind === "image" ? picture(m.thumb, t("Your shared picture", "صورتك المشاركة"), "md-thumb small") : cls(el("div", icon("list", 28)), "md-pdf-icon"),
                  el("div", el("b", text(m.desc || m.item)), cls(el("div", pill(m.kind === "image" ? t("Picture", "صورة") : "PDF", "plain"), pill(sizeText(m.size), "plain"), code(m.item)), "row")),
                  button(t("Remove", "إزالة"), async () => {
                    await rpc("media", "unshelve", m.item);
                    await after();
                  }, "quiet"),
                ),
                "md-item",
              ),
            ),
          ),
          "md-list",
        )
      : hint(t("Nothing shared yet.", "لا شيء مشارك بعد."), "muted"),
  );
}
function friendCard(friends, after) {
  const list = cls(el("div"), "md-list");
  const pick = select(t("Friend", "الصديق"), friends.map((f) => [f.id, f.alias, f.alias]), friends[0]?.id ?? "");
  const get = async (id) => {
    const c = await rpc("media", "pull", pick.value, id);
    say(c.kind === "pdf" ? t("PDF received as a details card.", "وصل ملف PDF كبطاقة تفاصيل.") : t("Picture received and cleaned.", "وصلت الصورة وجرى تنظيفها."));
    await after();
  };
  const look = button(t("Look at their shelf", "اعرض رفّه"), async () => {
    const hits = await rpc("media", "browse", pick.value);
    list.replaceChildren(
      ...(hits.length
        ? hits.map((h) =>
            cls(el("div", el("div", el("b", ltr(h.id)), hint(text(h.description), "muted")), button(t("Get", "احصل عليه"), () => get(h.id), "", MD.get, "down")), "md-item"),
          )
        : [hint(t("Nothing on their shelf for you.", "لا شيء على رفّه لك."), "muted")]),
    );
  }, "", MD.list);
  return card(
    t("Get from a friend", "احصل على ملف من صديق"),
    { sub: t("Your friend's PC is asked first. Files arrive in small checked pieces and nothing is opened.", "يُسأل جهاز صديقك أولًا. تصل الملفات على أجزاء صغيرة مفحوصة ولا يُفتح شيء.") },
    ...(friends.length ? [pick.n, actions(look), list] : [hint(t("Pair with a friend first.", "اقترن بصديق أولًا."), "muted")]),
  );
}
function inboxCard(items, after) {
  return card(
    t("Received", "المستلَم"),
    { sub: t("Pictures are cleaned before you see them. Kinlink never opens a PDF; it only shows what the file says about itself.", "تُنظَّف الصور قبل أن تراها. ولا يفتح Kinlink ملفات PDF، بل يعرض ما يذكره الملف عن نفسه فقط.") },
    items.length
      ? cls(
          el(
            "div",
            ...items.map((m) => {
              const head = el("div", el("b", text(m.item === "majlis" ? t("Majlis picture", "صورة من المجلس") : m.desc || m.item)), hint([t("From ", "من "), text(m.peer), " · ", clockText(m.at)], "muted"));
              const body =
                m.kind === "image"
                  ? button(
                      picture(m.thumb, t("Open the picture", "افتح الصورة"), "md-thumb small"),
                      async () => {
                        const v = await rpc("media", "view", m.id);
                        showDialog(t("Picture", "الصورة"), cls(el("div", picture(v.display, t("The cleaned picture", "الصورة بعد التنظيف"), "md-full"), hint(`${v.w} × ${v.h}`, "muted")), "md-view"));
                      },
                      "quiet md-open",
                    )
                  : pdfFacts(m);
              const acts = [
                m.kind === "pdf"
                  ? button(t("Save to disk…", "حفظ على القرص…"), () =>
                      confirmAction(
                        t("Save this PDF?", "حفظ ملف PDF هذا؟"),
                        hint(t("Kinlink has not opened this file and cannot tell whether it is safe. Your PDF reader may run what is inside it. Save it only if you trust the sender.", "لم يفتح Kinlink هذا الملف ولا يستطيع الجزم بسلامته. قد يشغّل قارئ PDF ما بداخله. احفظه فقط إن كنت تثق بالمرسل."), "help"),
                        t("Choose a folder and save", "اختر مجلدًا واحفظ"),
                        async () => {
                          const folder = await rpc("media", "save-folder");
                          if (!folder) return;
                          const r = await rpc("media", "save", m.id, folder, "confirm");
                          say([t("Saved to ", "حُفظ في "), ltr(r.path)]);
                        },
                        "danger",
                      ), "", MD.save)
                  : null,
                button(t("Remove", "إزالة"), async () => {
                  await rpc("media", "delete", m.id);
                  await after();
                }, "quiet"),
              ];
              return cls(el("div", head, body, removedLine(m.removed), actions(...acts)), "md-item col");
            }),
          ),
          "md-list",
        )
      : hint(t("Nothing received yet.", "لم يصلك شيء بعد."), "muted"),
  );
}

// ---- Pictures inside a majlis ----
const PICS = { sig: "", box: null };
function picturesView(s) {
  PICS.box = cls(el("div"), "md-strip");
  PICS.sig = "";
  const share = button(
    t("Share a picture…", "شارك صورة…"),
    async () => {
      const f = await rpc("media", "pick");
      if (!f.name) return;
      const h = await rpc("media", "hold", "");
      showDialog(
        t(["Send to ", text(s.peer), "?"], ["إرسال إلى ", text(s.peer), "؟"]),
        cls(
          el(
            "div",
            picture(h.thumb, t("Preview of the cleaned picture", "معاينة الصورة بعد التنظيف"), "md-thumb"),
            cls(el("div", pill(sizeText(h.bytesOut), "plain"), ...removedPills(h.removed)), "row"),
            hint(t("This is the cleaned PNG your friend will get. Camera details and location are removed.", "هذه هي صورة PNG المنظّفة التي سيتلقاها صديقك. أُزيلت تفاصيل الكاميرا والموقع."), "help"),
          ),
          "md-preview",
        ),
        primary(t("Send", "إرسال"), async () => {
          $("dialog").close();
          await rpc("media", "attach", s.grant.nonce, h.token);
          PICS.sig = "";
          await refreshPictures();
          say(t("Picture sent.", "أُرسلت الصورة."));
        }, MD.send),
        button(t("Don't send", "لا ترسل"), async () => {
          $("dialog").close();
          await rpc("media", "discard", h.token);
        }),
      );
    },
    "",
    MD.pick,
    "image",
  );
  refreshPictures();
  return cls(el("section", sectionHead(t("Pictures", "الصور")), hint(t("Pictures you share and receive here are cleaned on each PC. Nothing is opened.", "تُنظَّف الصور التي تشاركها وتستلمها هنا على كل جهاز. لا يُفتح شيء."), "help"), PICS.box, actions(share)), "mj-pics");
}
async function refreshPictures() {
  if (!PICS.box) return;
  let list;
  try {
    list = await rpc("media", "session");
  } catch {
    return;
  }
  const sig = JSON.stringify(list.map((p) => [p.sha, p.state]));
  if (sig === PICS.sig || !PICS.box) return;
  PICS.sig = sig;
  PICS.box.replaceChildren(
    ...(list.length
      ? list.map((p) =>
          cls(
            el(
              "figure",
              p.state === "ready"
                ? picture(p.thumb, p.mine ? t("A picture you shared", "صورة شاركتها") : t("A picture they shared", "صورة شاركها"), "md-thumb small")
                : cls(el("div", p.state === "refused" ? t("Refused", "مرفوضة") : spinner(t("Receiving…", "جارٍ الاستلام…"))), "md-wait"),
              el("figcaption", p.mine ? t("You", "أنت") : text(p.peer)),
            ),
            "md-pic" + (p.state === "refused" ? " bad" : ""),
          ),
        )
      : [hint(t("No pictures yet.", "لا صور بعد."), "muted")]),
  );
}

// ---- Voice notes page ----
async function voicePage(out, r) {
  const root = cls(el("div"), "vc");
  out.append(root);
  let sig = "";
  const draw = async (force) => {
    const [s, friends, inbox] = await Promise.all([rpc("voice", "status"), rpc("friends"), rpc("voice", "inbox")]);
    const key = JSON.stringify([s, inbox, friends.map((f) => [f.id, f.trust])]);
    if (key === sig && !force) return;
    if (!force && root.contains(document.activeElement) && document.activeElement.matches("textarea,input,select")) return;
    sig = key;
    const again = () => draw(true);
    root.replaceChildren(...(s.whisper.ready || s.drafts.length || s.held.length
        ? [heldCard(s, again), draftsCard(s, friends, again), voiceInboxCard(inbox, again), transcriberCard(s, again)]
        : [transcriberCard(s, again), draftsCard(s, friends, again), voiceInboxCard(inbox, again)]).filter(Boolean));
  };
  await draw(true);
  const poll = async () => {
    if (r !== revision || page !== VOICE_PAGE) return;
    try {
      await draw(false);
    } catch {}
    setTimeout(poll, 3000);
  };
  setTimeout(poll, 3000);
}
// What this PC already has, and the exact command for those paths. Kinlink installs and starts nothing.
function setupCheck(g, again) {
  const part = (name, why, path, missing) =>
    el(
      "li",
      el("b", name),
      path ? pill(t("Ready", "جاهز"), "good") : pill(t("Missing", "ناقص"), "warn"),
      cls(el("span", path ? why : missing), "help"),
      path ? code(path) : null,
    );
  const all = g.server && g.model && g.ffmpeg;
  const box = el(
    "div",
    cls(
      el(
        "ul",
        part("whisper.cpp", t("Turns speech into text.", "يحوّل الكلام إلى نص."), g.server, t("Turns speech into text. Download it, then add the folder that holds whisper-server.exe to your Windows PATH.", "يحوّل الكلام إلى نص. نزّله ثم أضف المجلد الذي فيه whisper-server.exe إلى PATH في ويندوز.")),
        part(
          t("A speech model", "نموذج الكلام"),
          t("Arabic and English.", "للعربية والإنجليزية."),
          g.model,
          g.englishOnly
            ? t("You have an English-only model (its name has .en). Download ggml-small.bin for Arabic too.", "لديك نموذج للإنجليزية فقط (في اسمه .en). نزّل ggml-small.bin للعربية أيضًا.")
            : t("Download ggml-small.bin into a folder named models, next to whisper-server.exe.", "نزّل ggml-small.bin في مجلد اسمه models بجوار whisper-server.exe."),
        ),
        part("ffmpeg", t("Reads Telegram's voice format.", "يقرأ صيغة تيليجرام الصوتية."), g.ffmpeg, t("Reads Telegram's voice format. Install it, then add it to your Windows PATH.", "يقرأ صيغة تيليجرام الصوتية. ثبّته ثم أضفه إلى PATH في ويندوز.")),
      ),
      "checks",
    ),
    g.command
      ? cls(
          el(
            "div",
            hint(all ? t("Everything is here. Run this in PowerShell and leave that window open:", "كل شيء جاهز. شغّل هذا في PowerShell واترك نافذته مفتوحة:") : t("When nothing is missing, run this in PowerShell and leave that window open:", "حين لا ينقص شيء، شغّل هذا في PowerShell واترك نافذته مفتوحة:")),
            code(g.command),
            actions(copy(g.command, t("Copy command", "نسخ الأمر")), button(t("Check again", "افحص مجددًا"), again, "quiet", MD.voice, "refresh")),
          ),
          "stack",
        )
      : actions(button(t("Check again", "افحص مجددًا"), again, "", MD.voice, "refresh")),
  );
  return cls(box, "stack");
}
function transcriberCard(s, again) {
  const w = s.whisper;
  const url = field(t("Address, if you changed the port", "العنوان، إن غيّرت المنفذ"), { dir: "ltr", placeholder: "http://127.0.0.1:8178", help: t("Only this PC is allowed: 127.0.0.1 or localhost with a port. Leave empty to look for one.", "يُسمح بهذا الجهاز فقط: 127.0.0.1 أو localhost مع رقم منفذ. اتركه فارغًا للبحث تلقائيًا.") });
  url.i.required = false;
  url.i.value = w.configured || "";
  const keep = el("input");
  keep.type = "checkbox";
  keep.checked = !!s.keep;
  const keepLabel = cls(el("label", keep, " ", t("Keep each voice note's audio on this PC after it is turned into text", "احتفظ بالملف الصوتي على هذا الجهاز بعد تحويله إلى نص")), "vc-check");
  const options = projectDetails(
    t("Options", "خيارات"),
    keepLabel,
    url.n,
    actions(
      button(t("Save", "حفظ"), async () => {
        await rpc("voice", "config", url.i.value.trim(), keep.checked ? "1" : "0");
        say(t("Saved.", "تم الحفظ."));
        await again();
      }, "", MD.voice),
    ),
  );
  return card(
    t("Speech to text on this PC", "تحويل الكلام إلى نص على هذا الجهاز"),
    {
      tag: pill(w.ready ? t("Ready", "جاهز") : t("Not set up", "غير مُعدّ"), w.ready ? "good" : "warn"),
      sub: w.ready
        ? t("Your voice notes are turned into text here. The audio never leaves this PC.", "تُحوَّل ملاحظاتك الصوتية إلى نص هنا، ولا يغادر الصوت هذا الجهاز.")
        : t("Kinlink uses whisper.cpp, a free program that runs on your own PC, so your voice never goes to a server. It needs three things, once:", "يستخدم Kinlink برنامج whisper.cpp المجاني الذي يعمل على جهازك، فلا يصل صوتك إلى أي خادم. يلزمه ثلاثة أشياء لمرة واحدة:"),
    },
    !w.ready && !s.telegram
      ? cls(row(el("span", t("Link your Telegram bot first. Voice notes arrive through it.", "اربط بوت تيليجرام أولًا، فالملاحظات الصوتية تصل عبره.")), button(t("Link Telegram", "ربط تيليجرام"), () => show(0), "quiet", E.page)), "row warn-line")
      : null,
    w.ready
      ? null
      : s.guide
        ? setupCheck(s.guide, again)
        : steps(
            [t("Install whisper.cpp on this PC and download a speech model such as ggml-small.", "ثبّت whisper.cpp على هذا الجهاز ونزّل نموذج كلام مثل ggml-small.")],
            [t(["Start its server: ", code("whisper-server -m ggml-small.bin --convert --port 8178")], ["شغّل خادمه: ", code("whisper-server -m ggml-small.bin --convert --port 8178")])],
            [t("Come back here: Kinlink finds it on its own. Arabic and English both work.", "عد إلى هنا: يعثر Kinlink عليه تلقائيًا. تعمل العربية والإنجليزية.")],
          ),
    options,
  );
}
function heldCard(s, again) {
  if (!s.held.length) return null;
  return card(
    t("Waiting for your OK", "بانتظار موافقتك"),
    { sub: t("Nothing has been sent. Text goes out only when you press Send.", "لم يُرسل شيء. يخرج النص فقط عند ضغطك على إرسال.") },
    ...s.held.map((h) =>
      cls(
        el(
          "div",
          el("b", t(["To ", text(h.to || "?")], ["إلى ", text(h.to || "?")])),
          cls(el("p", text(h.text)), "vc-text"),
          actions(
            primary(t("Send", "إرسال"), async () => {
              await rpc("voice", "send", h.token);
              say(t("Sent as text.", "أُرسل كنص."));
              await again();
            }, MD.send),
            button(t("Don't send", "لا ترسل"), async () => {
              await rpc("voice", "discard", h.token);
              await again();
            }),
          ),
        ),
        "md-item col",
      ),
    ),
  );
}
function draftsCard(s, friends, again) {
  const able = friends.filter((f) => ["friend", "trusted"].includes(f.trust));
  return card(
    t("From your phone", "من جوالك"),
    { sub: t("Edit the text if it misheard you, choose a friend, then preview. Only the text can be sent, never the audio.", "عدّل النص إن أخطأ في فهمك، واختر صديقًا، ثم عاين. يمكن إرسال النص فقط وليس الصوت أبدًا.") },
    s.drafts.length
      ? cls(
          el(
            "div",
            ...s.drafts.map((d) => {
              const ta = el("textarea");
              Object.assign(ta, { rows: 3, maxLength: 1500, value: d.text, dir: "auto" });
              ta.lang = d.lang;
              const who = select(t("Send to", "أرسل إلى"), able.map((f) => [f.id, f.alias, f.alias]), able[0]?.id ?? "");
              return cls(
                el(
                  "div",
                  cls(el("div", el("b", clockText(d.at)), cls(el("span", d.lang === "ar" ? t("Arabic", "بالعربية") : t("English", "بالإنجليزية"), t(`, ${d.seconds} seconds`, `، ${d.seconds} ثانية`)), "help"), ...(d.removed.length ? [pill(t("Personal details removed", "أُزيلت بيانات شخصية"), "warn")] : []), ...(d.kept ? [pill(t("Audio kept", "الصوت محفوظ"), "plain")] : [])), "row"),
                  labelled(t("Transcript", "النص"), ta),
                  able.length ? who.n : hint(t("Make a friend Friend level or higher to send to them.", "ارفع مستوى صديق إلى «صديق» أو أعلى لتتمكن من الإرسال إليه."), "help"),
                  actions(
                    able.length
                      ? primary(t("Preview", "معاينة"), async () => {
                          const h = await rpc("voice", "pick", d.id, who.value, ta.value);
                          say(h.phone ? t("Held for your OK. Your phone can also send it because this friend's ping is waiting.", "محفوظة بانتظار موافقتك. يستطيع جوالك إرسالها أيضًا لأن تنبيه هذا الصديق بانتظار الرد.") : t("Held for your OK below.", "محفوظة بانتظار موافقتك أدناه."));
                          await again();
                        }, MD.pre)
                      : null,
                    button(t("Delete note", "احذف الملاحظة"), async () => {
                      await rpc("voice", "discard", d.id);
                      await again();
                    }, "quiet"),
                  ),
                ),
                "md-item col",
              );
            }),
          ),
          "md-list",
        )
      : empty("voice", t("No voice notes waiting", "لا ملاحظات صوتية بانتظارك"), t("Send a voice message to your Kinlink bot on Telegram. It appears here as text.", "أرسل رسالة صوتية إلى بوت Kinlink في تيليجرام فتظهر هنا كنص.")),
  );
}
function voiceInboxCard(items, again) {
  return card(
    t("From friends", "من الأصدقاء"),
    { sub: t("Friends send only the text, after approving it on their PC.", "يرسل الأصدقاء النص فقط بعد موافقتهم عليه على جهازهم.") },
    items.length
      ? cls(
          el(
            "div",
            ...items.map((m) =>
              cls(
                el(
                  "div",
                  el("b", text(m.from || "?")),
                  hint(clockText(m.at), "muted"),
                  cls(el("p", text(m.text)), "vc-text"),
                  actions(button(t("Delete", "حذف"), async () => {
                    await rpc("voice", "inbox-delete", m.id);
                    await again();
                  }, "quiet")),
                ),
                "md-item col",
              ),
            ),
          ),
          "md-list",
        )
      : hint(t("Nothing yet.", "لا شيء بعد."), "muted"),
  );
}

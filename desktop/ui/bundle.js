// Quarantined files are displayed as text. Only the local generator writes host files.
function bundleProblem(result) {
  if (!result.error) return false;
  say(result.error === "secret"
    ? t("Possible secret in the workspace profile or custom answers. Remove it before sharing.", "قد يحتوي ملف الإعدادات أو إجاباتك على بيانات سرية. احذفها قبل المشاركة.")
    : t("Create a workspace first. Its saved settings must still match the builder.", "أنشئ مساحة عمل أولًا. يجب أن تطابق إعداداتها المحفوظة ما أنشأه المعالج."), true);
  return true;
}

function templateShelf() {
  const id = field(t("Name for this setup", "اسم لهذا الإعداد"), { dir: "ltr", placeholder: "weekly-research" });
  const description = field(t("What it's for", "فائدته"), { placeholder: t("A setup for weekly reading notes", "إعداد لملاحظات القراءة الأسبوعية") });
  const friend = field(t("Friend's name", "اسم الصديق"));
  const remote = field(t("Name of their setup", "اسم الإعداد لديه"), { dir: "ltr", placeholder: "weekly-research" });
  const previewArea = el("div");
  const share = button(t("Review my setup", "مراجعة إعدادي"), async () => {
    if (!id.i.reportValidity() || !description.i.reportValidity()) return;
    const result = await rpc("bundle", "stage", id.value, description.value);
    if (!bundleProblem(result)) await show(4);
  }, "", E.stage);
  const receive = button(t("Get it and check it", "إحضاره وفحصه"), async () => {
    if (!friend.i.reportValidity() || !remote.i.reportValidity()) return;
    previewArea.replaceChildren();
    const review = await rpc("fetch", friend.value, remote.value);
    if (!review.files) return say(t("Nothing came back. Check the name, or try again when your friend is online.", "لم يصل شيء. تحقّق من الاسم أو أعد المحاولة حين يتصل صديقك."), true);
    quarantineView(previewArea, review);
  }, "", ["Couldn't get it. Check the friend's name and the setup's name, and that they share it with you.", "تعذّر إحضاره. تحقّق من اسم الصديق واسم الإعداد وأنه يشاركه معك."]);
  return card(t("Swap workspace setups", "تبادل إعدادات مساحة العمل"),
    { sub: t("Your folders and rules, without your files, accounts or keys.", "مجلداتك وقواعدك فقط، دون ملفاتك أو حساباتك أو مفاتيحك.") },
    cls(
      el("div",
        el("section", el("h3", t("Share yours", "شارك إعدادك")), id.n, description.n, actions(share)),
        el("section", el("h3", t("Use a friend's", "استخدم إعداد صديق")), friend.n, remote.n, actions(receive))),
      "halves"),
    previewArea);
}

/// `made` is false until there is a workspace to save; then only a file from another PC is any use.
function bundlePanel(made) {
  const result = el("div");
  const file = el("input");
  file.type = "file";
  file.accept = ".kinlink";
  file.hidden = true;
  file.onchange = () => act(async () => {
    const chosen = file.files[0];
    file.value = "";
    if (!chosen) return;
    result.replaceChildren();
    if (chosen.size > 24576) return say(t("That file is too big to be a Kinlink setup.", "هذا الملف أكبر من أن يكون إعداد Kinlink."),true);
    const raw = new TextDecoder("utf-8",{fatal:true}).decode(await chosen.arrayBuffer());
    quarantineView(result, await rpc("bundle","inspect",raw));
  }, ["This file isn't a setup Kinlink can use safely. Ask for a fresh copy.", "هذا الملف ليس إعدادًا يمكن لـ Kinlink استخدامه بأمان. اطلب نسخة جديدة."]);
  const save = button(t("Save setup to a file","حفظ الإعداد في ملف"), async () => {
    result.replaceChildren();
    const v = await rpc("bundle","export");
    if (bundleProblem(v)) return;
    result.append(el("b", t("Saved. Copy this file to your other PC, then choose “Use a setup file” there.", "تم الحفظ. انسخ هذا الملف إلى جهازك الآخر، ثم اختر هناك «استخدام ملف إعداد».")), code(v.path), actions(copy(v.path, t("Copy location", "نسخ المكان"))), fingerprint(v.digest));
  });
  return card(made ? t("Move this setup to another PC","نقل هذا الإعداد إلى جهاز آخر") : t("Already set up on another PC?","هل أعددته على جهاز آخر؟"), {
    sub: !made ? t("Save the setup to a file there, copy the file here, and use it as your starting point.", "احفظ الإعداد هناك في ملف، وانسخ الملف إلى هنا، ثم ابدأ منه.") :t("Your folder layout and your setup answers, including anything you typed there. Your own files and accounts stay here.", "تخطيط مجلداتك وإجاباتك في الإعداد بما فيها ما كتبته بنفسك. تبقى ملفاتك وحساباتك على هذا الجهاز."),
  },actions(made && save,button(t("Use a setup file","استخدام ملف إعداد"),()=>file.click())),file,cls(result,"bundle-result"));
}

/// Lets two people check that they hold the same file. Optional, so it stays folded.
function fingerprint(digest) {
  return cls(el("details", el("summary", t("File fingerprint", "بصمة الملف")),
    help(t("Read the first and last few characters to your friend. If they match on both PCs, it's the same file.", "اقرأ لصديقك أول الأحرف وآخرها. إن تطابقت على الجهازين فالملف نفسه.")), code(digest)), "full");
}
function quarantineView(target, data) {
  const labels = {
    path:["Tries to leave its folder","يحاول الخروج من مجلده"],
    unicode:["Hidden characters","محارف مخفية"],
    hook:["Runs by itself","يعمل تلقائيًا"],
    mcp:["Connects tools to your AI","يربط أدوات بذكائك"],
    permissions:["Changes permissions","يغيّر الأذونات"],
    script:["Program","برنامج"],
    instructions:["Instructions for your AI","تعليمات لذكائك"],
  };
  function entry(f) {
    const allow = f.allow && data.valid ? button(t("Look at it in the sandbox","معاينته في البيئة المعزولة"),async()=>{
      await rpc("bundle","allow",data.token,f.allow);
      allow.disabled = true;
      allow.textContent = t("Added to the sandbox check","أُضيف إلى الفحص المعزول");
    }) : null;
    const line = el("summary",code(f.path), f.flags.map(flag => pill(t(...labels[flag]),"warn")),
      f.blocked ? pill(t("Blocked","محظور"),"bad") : null);
    const pre = el("pre", f.text);
    pre.dir = "auto";
    return el("details",line,pre,allow ? actions(allow) : null);
  }
  const extras = data.files.filter(f=>f.extra);
  const local = data.files.filter(f=>!f.extra);
  const approve = primary(t("Use this setup","استخدام هذا الإعداد"), async()=>{
    const accepted = await rpc("bundle","approve",data.token);
    const start = async () => {
      wiz = freshWizard();
      wizScan = null;
      Object.assign(wiz.answers, accepted.answers, {root:"",scan:"skip",dailyLimit:String(accepted.answers.dailyLimit || "")});
      await wizResume(wzIndex("workspace"));
    };
    if (!Object.keys(accepted.sandbox).length) return start();
    const loader = filesLoader(null,accepted.sandbox);
    target.replaceChildren(card(t("Look at the extra files","معاينة الملفات الإضافية"),{},
      hint(t("Confirm it's you, and they open in a sealed sandbox. None of them go into your workspace.", "أكّد حضورك لتُفتح في بيئة معزولة. لا ينتقل أي منها إلى مساحة عملك.")),
      presenceChip(),loader.node,actions(primary(t("Continue to setup","متابعة إلى الإعداد"), start))));
    loader.open();
  },["This check expired. Open the setup again.", "انتهت مهلة الفحص. افتح الإعداد مجددًا."]);
  approve.disabled = !data.valid || !data.token;
  const review = card(t("Check this setup before you use it","افحص هذا الإعداد قبل استخدامه"),{
    tone:"wait",
    tag:pill(data.valid ? t("File is intact","الملف سليم") : t("File was changed","الملف معدّل"),data.valid?"good":"bad"),
    sub:data.valid
      ? t("Nothing on this PC has changed. If you use it, setup opens with these answers filled in, and you choose a new folder before anything is created.",
          "لم يتغير شيء على جهازك. إن استخدمته يُفتح الإعداد معبأً بهذه الإجابات، وتختار مجلدًا جديدًا قبل إنشاء أي شيء.")
      : t("This file doesn't match its own fingerprint, so it can't be used. Ask for a fresh copy.", "هذا الملف لا يطابق بصمته، لذا لا يمكن استخدامه. اطلب نسخة جديدة."),
  },
    extras.length ? cls(el("section",el("h3", t("Extra files, left out","ملفات إضافية مستبعدة")),
      help(t("These came along but aren't part of the setup. They stay off unless you open one in the sandbox.", "جاءت هذه مع الإعداد وليست جزءًا منه. تبقى معطّلة ما لم تفتح أحدها في البيئة المعزولة.")),extras.map(entry)), "bundle-extras") : null,
    el("details",el("summary",t("Files setup will create","ملفات سينشئها الإعداد")," ",cls(el("span",String(local.length)),"count")),local.map(entry)),
    el("details",el("summary",t("Folders","المجلدات")," ",cls(el("span",String(data.folders.length)),"count")),cls(el("ul",...data.folders.map(f=>el("li",code(f)))),"plain-list")),
    fingerprint(data.digest),
    actions(approve,button(t("Don't use it","عدم استخدامه"),()=>target.replaceChildren(),"quiet")));
  review.classList.add("bundle-review");
  target.replaceChildren(review);
  review.scrollIntoView({block:"nearest"});
}

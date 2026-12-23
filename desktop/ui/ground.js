// The plan covers the owner-edited title and ordered steps. Run state is deliberately excluded.
async function specHash({ title, steps }) {
  const bytes = new TextEncoder().encode(
    JSON.stringify({
      title,
      steps: steps.map(({ name, cmd }) => ({ name, cmd })),
    }),
  );
  const digest = await crypto.subtle.digest("SHA-256", bytes);
  return Array.from(new Uint8Array(digest), (b) =>
    b.toString(16).padStart(2, "0"),
  ).join("");
}
async function checkSpec(st) {
  const plan = MJ.spec;
  if (
    !plan?.steps.includes(st) ||
    (await specHash(plan)) !== plan.hash ||
    (st.reviewed != null && st.reviewed !== st.cmd)
  )
    throw Error("Spec changed");
}

function githubPanel() {
  const repo = field(t("Repository", "المستودع"), {
      placeholder: "owner/repo",
      dir: "ltr",
    }),
    branch = field(t("Branch", "الفرع"), {
      placeholder: "feature",
      dir: "ltr",
    }),
    status = el("div"),
    stage = el("div"),
    notes = el("div"),
    failure = [
      "Check your gh sign-in, presence, repository and branch. Review the files again if the branch changed.",
      "تحقق من تسجيل الدخول عبر gh والحضور والمستودع والفرع. راجع الملفات مجددًا إن تغيّر الفرع.",
    ];
  const targetProject = projectTarget && projectTarget.workspace === MJ.live?.grant.workspace ? projectTarget : null;
  if (targetProject) {
    repo.i.value = targetProject.repo;
    branch.i.value = targetProject.branch;
  }
  const request = (data) => joint("github", JSON.stringify(data));
  const auth = button(
    t("Check gh sign-in", "تحقق من تسجيل الدخول"),
    async () => {
      status.replaceChildren();
      const login = await request({ op: "auth" });
      status.append(pill([t("Signed in ", "تم تسجيل الدخول "), ltr(login)]));
    },
    "",
    failure,
  );
  const pull = primary(
    t("Review branch files", "راجع ملفات الفرع"),
    async () => {
      const target = { repo: repo.value, branch: branch.value };
      if (!target.repo || !target.branch) {
        fail(failure);
        return;
      }
      stage.replaceChildren();
      clearBox();
      boxChanged();
      const r = await request({ op: "pull", ...target });
      const load = primary(
        t("Approve files and link", "اعتماد الملفات وربط المستودع"),
        async () => {
          await rpc("sandbox", "approve", r.review);
          BOX.files = { count: r.count, at: now(), target };
          boxChanged();
          stage.replaceChildren(composer(target));
        },
        failure,
      );
      stage.replaceChildren(
        el(
          "h3",
          ltr(
            target.repo + " · " + target.branch + " · " + r.head.slice(0, 12),
          ),
        ),
        help(
          t(
            "Check changes before loading. Highlighted files can change how tools run.",
            "راجع التغييرات قبل التحميل. الملفات المميزة قد تغيّر طريقة تشغيل الأدوات.",
          ),
        ),
        el("ul", r.changes.map(describeChange)),
        el(
          "details",
          el("summary", t("Exact changes", "التغييرات كاملة")),
          preview(r.changes),
        ),
        actions(
          load,
          button(t("Cancel", "تراجع"), () => stage.replaceChildren()),
        ),
      );
    },
    failure,
  );
  function composer(target) {
    const kinds = [
      ["issue", "Open an issue", "فتح مسألة"],
      ["comment", "Comment on an issue", "تعليق على مسألة"],
      ["pr", "Open a pull request", "فتح طلب دمج"],
      ["push", "Push a new text file", "رفع ملف نصي جديد"],
    ];
    const kind = select(t("Action", "الإجراء"), kinds, "issue"),
      title = field(t("Title or commit message", "العنوان أو رسالة التعديل")),
      number = field(t("Issue number", "رقم المسألة")),
      base = field(t("Merge into branch", "فرع الدمج")),
      path = field(t("New file path", "مسار الملف الجديد")),
      body = el("textarea"),
      friend = el("textarea"),
      review = cls(el("div"), "gh-preview");
    body.dir = friend.dir = "auto";
    body.rows = 4;
    const quote = labelled(
      t("Quote from friend (optional)", "اقتباس من صديق (اختياري)"),
      friend,
    );
    const source = select(
      t("File source", "مصدر الملف"),
      [
        [
          "sandbox",
          "Read this path in the sandbox",
          "قراءة المسار من البيئة المعزولة",
        ],
        ["text", "Write text here", "كتابة النص هنا"],
      ],
      "sandbox",
    );
    const content = labelled(
      t("Body or file contents", "النص أو محتوى الملف"),
      body,
    );
    const form = cls(
      el(
        "div",
        kind.n,
        title.n,
        number.n,
        base.n,
        path.n,
        source.n,
        content,
        quote,
      ),
      "gh-form",
    );
    form.oninput = () => {
      review.replaceChildren();
      title.n.hidden = kind.value === "comment";
      number.n.hidden = kind.value !== "comment";
      base.n.hidden = kind.value !== "pr";
      path.n.hidden = kind.value !== "push";
      quote.hidden = kind.value === "push";
      source.n.hidden = !quote.hidden;
      content.hidden = quote.hidden && source.value === "sandbox";
    };
    form.oninput();
    const show = primary(
      t("Preview on GitHub", "معاينة الإجراء على GitHub"),
      async () => {
        review.replaceChildren();
        const op = kind.value,
          label = t(...kinds.find((x) => x[0] === op).slice(1));
        const r = await request({
          op,
          title: title.n.hidden ? "" : title.value,
          number: number.value,
          base: base.value,
          path: path.value,
          sandbox: content.hidden,
          body: content.hidden ? "" : body.value,
          friend: quote.hidden ? "" : friend.value,
        });
        if (r.blocked) {
          review.replaceChildren(
            help(
              t(
                "Attribution removed. Enter the missing title or text and preview again.",
                "حُذفت أسطر نسب العمل. أكمل العنوان أو النص ثم راجع المعاينة.",
              ),
            ),
          );
          return;
        }
        const approve = primary(
          t("Approve once", "موافقة لمرة واحدة"),
          async () => {
            review.replaceChildren();
            if (op==="push" && MJ.live?.grant.workspace.startsWith("kl/")) {
              if (!targetProject?.path || targetProject.repo!==target.repo || targetProject.branch!==target.branch) {
                say(t("Open this task from Check hand-off first.","افتح المهمة من فحص التسليم أولًا."),true);
                return;
              }
              const report=await projectCall("handoff",targetProject.id,String(targetProject.i),targetProject.path);
              if(report.head!==r.head){say(t("Refresh the local task branch before pushing.","حدّث فرع المهمة المحلي قبل الرفع."),true);return;}
              if(report.warnings.length){
                say([t("Resolve or refresh these branches first · ","عالج التعارض أو حدّث الفروع أولًا · "),ltr(report.warnings.map(w=>w.branch).join(", "))],true);
                return;
              }
            }
            await request({ op: "approve", token: r.token, clone: op==="push" ? targetProject?.path : undefined });
            MJ.records.decisions.push(label + " · " + r.repo);
            say(t("Sent to GitHub", "أُرسل إلى GitHub"));
            if (op === "push")
              stage.replaceChildren(
                help(
                  t(
                    "Review the updated branch before another action.",
                    "راجع الفرع المحدّث قبل أي إجراء آخر.",
                  ),
                ),
              );
          },
          failure,
        );
        const destination =
          r.repo +
          " · " +
          r.branch +
          (op === "comment"
            ? " #" + number.value
            : op === "pr"
              ? " → " + r.request.input.base
              : "");
        review.replaceChildren(
          el("h3", label, " · ", ltr(destination)),
          help([
            t("Account ", "الحساب "),
            ltr(r.account),
            " · ",
            ltr(r.head.slice(0, 12)),
          ]),
          help(
            t(
              "People with repository access can see this. The change may trigger workflows.",
              "يمكن لمن يملك صلاحية الاطلاع رؤيته، وقد يبدأ تشغيل إجراءات تلقائية.",
            ),
          ),
          r.warn
            ? pill(
                t(
                  "Attribution removed. Check the cleaned text.",
                  "حُذفت أسطر نسب العمل. راجع النص بعد التنظيف.",
                ),
                "warn",
              )
            : null,
          el("b", text(escapeHidden(r.title))),
          el("pre", text(escapeHidden(r.body))),
          r.diff.length
            ? el(
                "ul",
                r.diff.map(([file, change, plus, minus]) =>
                  el(
                    "li",
                    code(
                      escapeHidden(file) +
                        " · " +
                        change +
                        " +" +
                        plus +
                        " −" +
                        minus,
                    ),
                  ),
                ),
              )
            : help(t("No file changes", "لا تغييرات في الملفات")),
          el(
            "details",
            el("summary", t("Exact gh request", "الطلب الكامل")),
            el("pre", escapeHidden(JSON.stringify(r.request, null, 2))),
          ),
          actions(
            approve,
            button(
              t("Cancel", "تراجع"),
              async () => {
                review.replaceChildren();
                await request({ op: "cancel", token: r.token });
              },
              failure,
            ),
          ),
        );
      },
      failure,
    );
    return el(
      "section",
      el("h3", ltr(target.repo + " · " + target.branch)),
      form,
      actions(show),
      review,
    );
  }
  if (BOX.files?.target) {
    repo.i.value = BOX.files.target.repo;
    branch.i.value = BOX.files.target.branch;
    stage.append(composer(BOX.files.target));
  }
  repo.i.oninput = branch.i.oninput = () => stage.replaceChildren();
  const alias = field(t("Your alias", "اسمك المختصر"));
  alias.i.maxLength = 48;
  alias.i.value = MJ.records.alias || "";
  alias.i.oninput = () => (MJ.records.alias = alias.value);
  notes.append(alias.n);
  for (const [key, en, arabic] of [
    ["decisions", "Decisions", "القرارات"],
    ["questions", "Open questions", "أسئلة مفتوحة"],
    ["next", "Next steps", "الخطوات التالية"],
  ]) {
    const item = field(t(en, arabic));
    item.i.maxLength = 160;
    item.i.value = MJ.records[key][0] || "";
    item.i.oninput = () => (MJ.records[key][0] = item.value);
    notes.append(item.n);
  }
  return cls(
    el(
      "section",
      el(
        "details",
        el("summary", t("GitHub · shared repository", "GitHub · مستودع مشترك")),
        help(
          t(
            "Confirm presence first. Reviewing a branch replaces the sandbox and its checkpoints. Sign in separately with gh.",
            "أكّد حضورك أولًا. مراجعة الفرع تستبدل البيئة ونقاط حفظها. سجّل الدخول عبر gh خارج التطبيق.",
          ),
        ),
        actions(auth, status),
        repo.n,
        branch.n,
        actions(pull),
        stage,
      ),
      el(
        "details",
        el("summary", t("Private recap notes", "ملاحظات خاصة للملخص")),
        notes,
      ),
    ),
    "card mj-ground",
  );
}

function recapRows(live, records) {
  const flat = (v) =>
    western(v)
      .replace(/[\p{Cc}\p{Cf}]+/gu, " ")
      .trim();
  const join = (values) => values.map(flat).filter(Boolean).join(" · ") || "—";
  const { specs, steps, decisions, questions, next } = records;
  return [
    [t("Goal", "الهدف"), flat(live.grant.scope)],
    [
      t("Participants", "المشاركون"),
      join([records.alias || t("You", "أنت"), live.peer]),
    ],
    [t("Decisions", "القرارات"), join(decisions)],
    [
      t("Approved specs", "الخطط المعتمدة"),
      join(specs.map((s) => s.title + " " + s.hash)),
    ],
    [
      t("Steps run", "الخطوات المنفذة"),
      join(steps.map((s) => s.hash.slice(0, 8) + " / " + s.index)),
    ],
    [
      t("Checkpoints", "نقاط الحفظ"),
      join(steps.map((s) => "#" + s.checkpoint)),
    ],
    [t("Open questions", "أسئلة مفتوحة"), join(questions)],
    [t("Next steps", "الخطوات التالية"), join(next)],
  ];
}
function recapPanel(e) {
  const title = t("Majlis recap", "ملخص المجلس");
  const escape = (s) => s.replace(/[\\\x60*_{}[\]()<>#+.!|~@&-]/g, "\\$&");
  const md =
    "# " +
    title +
    "\n\n" +
    e.rows.map(([k, v]) => "## " + k + "\n\n" + escape(v)).join("\n\n") +
    "\n";
  // The paper carries the brand, the date and how long the session ran. Hashes are shortened here for
  // reading; the Markdown copy keeps them in full for checking.
  const when = (at, o) => new Date(at * 1000).toLocaleString(ar ? "ar-EG-u-nu-latn-ca-gregory" : "en-GB", o);
  const clock = (at) => ltr(when(at, { hour: "2-digit", minute: "2-digit", hour12: false }));
  const ran = Math.max(1, Math.round((e.ended - e.started) / 60));
  const paper = cls(
    el(
      "article",
      cls(
        el(
          "header",
          cls(el("div", el("i"), el("b", "Kinlink")), "mj-brand"),
          el("span", text(when(e.ended, { dateStyle: "long" }))),
        ),
        "mj-paper-head",
      ),
      el("h2", title),
      cls(
        el(
          "p",
          clock(e.started),
          " – ",
          clock(e.ended),
          " · ",
          t(`${ran} of ${e.planned} planned minutes`, `${ran} من ${e.planned} دقيقة مخططة`),
        ),
        "mj-timer",
      ),
      e.rows.map(([k, v]) =>
        el(
          "section",
          el("h3", k),
          el(
            "p",
            v
              .split(/([a-f0-9]{64}|[a-zA-Z0-9_.-]+\/[a-zA-Z0-9_.-]+)/)
              .map((part) =>
                /^[a-f0-9]{64}$/.test(part)
                  ? cls(ltr(part.slice(0, 12)), "gh-hash")
                  : /^[a-zA-Z0-9_.-]+\/[a-zA-Z0-9_.-]+$/.test(part)
                    ? cls(ltr(part), "gh-repo")
                    : text(part),
              ),
          ),
        ),
      ),
    ),
    "mj-paper",
  );
  const share = el("div");
  const call = (op, v = "") => rpc("majlis", "recap", e.nonce, op, v);
  const error = [
    "Recap sharing requires a connected, trusted friend within 15 minutes of ending.",
    "تتطلب المشاركة اتصال صديق موثوق خلال 15 دقيقة من انتهاء المجلس.",
  ];
  return el(
    "div",
    paper,
    actions(
      button(t("Save Markdown", "حفظ Markdown"), () => {
        const a = el("a");
        a.href = URL.createObjectURL(
          new Blob([md], { type: "text/markdown;charset=utf-8" }),
        );
        a.download = "majlis.md";
        a.click();
        setTimeout(() => URL.revokeObjectURL(a.href), 30000);
      }),
      button(t("Print / Save PDF", "طباعة أو حفظ PDF"), async () => {
        await document.fonts.ready;
        window.print();
      }),
      button(
        t("Preview sharing", "معاينة المشاركة"),
        async () => {
          const r = await call("preview", md);
          share.replaceChildren(
            el("h3", t("Send to ", "إرسال إلى "), text(e.peer)),
            code(r.peer),
            el("pre", text(r.text)),
            actions(
              primary(
                t("Send recap once", "إرسال الملخص مرة واحدة"),
                async () => {
                  share.replaceChildren();
                  await call("approve", r.token);
                  say(t("Recap sent", "أُرسل الملخص"));
                },
                error,
              ),
              button(
                t("Cancel", "تراجع"),
                async () => {
                  share.replaceChildren();
                  await call("cancel", r.token);
                },
                error,
              ),
            ),
          );
        },
        "",
        error,
      ),
      button(
        t("Check friend's recap", "عرض ملخص الصديق"),
        async () => {
          const value = await call("read");
          share.replaceChildren(
            value
              ? el("pre", text(value))
              : help(t("No recap received", "لم يصل ملخص")),
          );
        },
        "",
        error,
      ),
    ),
    share,
  );
}

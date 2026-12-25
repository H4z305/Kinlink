// Project mutations always include the revision displayed to the signer.
let projectId = "",
  projectTarget;
const projectCall = (...args) => rpc("project", ...args);
const projectLabels = () => ({
  chat: t("Message", "رسالة"),
  reply: t("Planner reply", "رد المخطط"),
  baton: t("Hand-off", "تسليم"),
  pin: t("Idea", "فكرة"),
  accept: t("Accepted", "موافقة"),
  active: t("Active", "نشط"),
  paused: t("Paused", "متوقف"),
  archived: t("Archived", "مؤرشف"),
  invited: t("Invitation", "دعوة"),
  closed: t("Closed", "مغلق"),
  create: t("Created", "إنشاء"),
  propose: t("Plan proposed", "اقتراح خطة"),
  approve: t("Plan signed", "توقيع الخطة"),
  consent: t("Owner agreed", "موافقة المسؤول"),
  add: t("Task added", "إضافة مهمة"),
  sitting: t("Sitting", "جلسة"),
  open: t("Open", "متاحة"),
  claimed: t("Claimed", "محجوزة"),
  progress: t("In progress", "قيد العمل"),
  blocked: t("Blocked", "معلّقة"),
  done: t("Done", "مكتملة"),
  keep: t("Kept", "احتفاظ"),
  release: t("Task given back", "إعادة مهمة"),
});
/// One line of news. English reads as a sentence; Arabic names the event, so it never has to guess a gender.
const PROJECT_DID = {
  create: "started the project", propose: "suggested a plan", approve: "signed the plan", consent: "agreed to the plan change on",
  add: "added the task", claimed: "took", progress: "started", blocked: "got stuck on", done: "finished", keep: "kept", open: "gave back", release: "gave back",
  chat: "wrote a message", reply: "got a reply from their AI", baton: "handed over", pin: "saved an idea", accept: "said yes to an idea", sitting: "shared a recap",
  active: "resumed the project", paused: "paused the project", archived: "archived the project",
};
function projectNews(op, task, who) {
  const title = task ? el("b", text(task.title)) : null;
  return el("li", ...(ar
    ? [projectLabels()[op] || "تغيير", title ? [": ", title] : null, " (", text(who), ")"]
    : [text(who), " ", PROJECT_DID[op] || "changed something", title ? [" ", title] : null]));
}
const PROJECT_TONE = { active: "good", paused: "warn", archived: "" };
function projectDetails(title, ...nodes) {
  return cls(el("details", el("summary", title), cls(el("div", ...nodes), "project-more")), "project-details");
}
async function projectsPage(out) {
  const list = await projectCall("list"),
    labels = projectLabels();
  const root = cls(el("div"), "project-view");
  out.append(root);
  const open = async (id) => {
    projectId = id;
    await show(13);
  };
  const row = list.find((p) => p.id === projectId && p.status !== "invited");
  if (!row) return projectList(root, list, open, labels);
  let current,
    dirty = false,
    syncing = false,
    loggedOff = false;
  root.addEventListener("input", () => {
    dirty = true;
  });
  const refresh = async (p) => {
    const b = p.budget;
    if (p.status === "active" && b && !b.ask && b.spent < b.cap && b.pending.length) {
      try {
        p = await projectCall("plan", p.id, p.head, b.pending[0], "auto");
      } catch {
        say(
          t(
            "Your AI couldn't reply. Check its reply limit below, then sync again.",
            "تعذّر رد مساعدك الذكي. راجع حد الردود أدناه ثم أعد المزامنة.",
          ),
          true,
        );
      }
    }
    render(p);
  };
  const render = (p) => {
    current = p;
    dirty = false;
    const peer = p.creator === p.me ? p.guest : p.creator,
      active = p.status === "active",
      person = (id) => (id === p.me ? t("You", "أنت") : row.alias),
      update = async (a) => refresh(await projectCall("act", p.id, p.head, JSON.stringify(a))),
      sync = async () => refresh(await projectCall("sync", p.id)),
      state = (name, status) => button(name, () => update({ op: "state", status })),
      branch = (i) => p.branches?.[i] || "kl/" + p.id + "/" + (i + 1);
    const resume = async (i, path) => {
      const c = await projectCall("continue", p.id);
      MJ.ended = null;
      MJ.start = { step: 2, minutes: "60", friend: c.peer, workspace: c.workspace, scope: c.scope };
      projectTarget = { ...c, id: p.id, i, path, repo: p.repo, branch: i === undefined ? "" : branch(i) };
      await show(9);
    };
    const pending = p.pending,
      review = pending && active && pending.author !== p.me;
    const plan = el("textarea");
    plan.dir = "auto";
    plan.rows = 5;
    plan.placeholder = t("A printed guide to three trails, in Arabic and English. Done when both languages are proofread and the map prints on A4.", "دليل مطبوع لثلاثة مسارات بالعربية والإنجليزية. يكتمل حين تُراجع اللغتان وتُطبع الخريطة على ورق A4.");
    plan.value = p.spec;
    const planBox = projectPlan(p, plan, update);
    const top = card(
      [text(p.goal)],
      { tag: pill(labels[p.status], PROJECT_TONE[p.status]) },
      cls(projectRow(el("span", t("With ", "مع "), text(row.alias)), ltr(p.repo)), "project-meta"),
      p.status === "closed"
        ? hint(t("You unpaired this friend. This copy is only for reading, and nothing is sent any more.", "ألغيت الإقران مع هذا الصديق. هذه النسخة للقراءة فقط، ولا يُرسل شيء بعد الآن."), "warn-line")
        : null,
      p.status === "paused"
        ? hint(t("Paused. The board is read-only until one of you resumes it.", "متوقف مؤقتًا. اللوحة للقراءة فقط حتى يستأنفها أحدكما."), "warn-line")
        : null,
      actions(
        active &&
          p.version > 0 &&
          !review &&
          primary(t("Continue where we left off", "متابعة من حيث توقفنا"), () => resume()),
        p.status === "paused" && state(t("Resume project", "استئناف المشروع"), "active"),
        p.status !== "closed" && button(t("Sync now", "مزامنة الآن"), sync, "", [
          "Sync didn't finish. Your friend may be offline. Your changes are kept, so try again later.",
          "لم تكتمل المزامنة. قد يكون صديقك غير متصل. تغييراتك محفوظة، فحاول لاحقًا.",
        ], "refresh"),
      ),
      active
        ? help(
            t(
              "Kinlink syncs about every 30 seconds while this page is open. Working together live opens a majlis, which you both sign.",
              "يزامن Kinlink كل 30 ثانية تقريبًا ما دامت هذه الصفحة مفتوحة. والعمل المباشر معًا يفتح مجلسًا توقّعانه كلاكما.",
            ),
          )
        : null,
    );
    root.replaceChildren(
      actions(button(t("All projects", "كل المشاريع"), () => open(""), "quiet back", E.page, "back")),
      top,
    );
    // The next thing only this owner can do comes before everything else.
    if (review)
      root.append(
        card(
          [t("Review the plan from ", "راجع الخطة المقترحة من "), text(row.alias)],
          { tone: "wait", tag: pill(t(`Version ${p.version + 1}`, `الإصدار ${p.version + 1}`), "warn") },
          cls(el("pre", text(pending.spec)), "project-spec"),
          p.tasks.some((x) => x.owner && x.status !== "done")
            ? help(
                t(
                  "Everyone who has taken a task must also agree to the change on that task.",
                  "على كل من أخذ مهمة أن يوافق على التغيير في مهمته أيضًا.",
                ),
              )
            : null,
          actions(primary(t("Sign this plan", "توقيع هذه الخطة"), () => update({ op: "approve", digest: pending.digest }))),
          projectPrint(pending.digest),
        ),
      );
    else if (pending && active)
      root.append(
        cls(
          card(null, {}, el("p", t(["Waiting for ", text(row.alias), " to sign your plan."], ["بانتظار توقيع ", text(row.alias), " على خطتك."]))),
          "card project-wait",
        ),
      );
    else if (active && !p.version) {
      planBox.open = true;
      root.append(planBox);
    }
    const news = p.unread
      ? cls(
          el(
            "ul",
            ...p.changes
              .slice(-Math.min(5, p.unread))
              .reverse()
              .map(([op, i, id]) => projectNews(op, i == null ? null : p.tasks[i], person(id))),
          ),
          "project-news",
        )
      : null;
    if (p.status === "archived" || p.status === "closed")
      root.append(
        card(
          t("How it ended", "خاتمة المشروع"),
          {},
          facts(
            [t("Tasks done", "المهام المكتملة"), ltr(p.final_count + " / " + p.tasks.length)],
            [t("Sessions together", "الجلسات المشتركة"), p.timeline.length],
          ),
          cls(el("pre", text(p.spec)), "project-spec"),
        ),
      );
    const relay =
      p.budget &&
      projectRelay(p, person, row.alias, update, render, resume, plan, planBox, news, () => {
        loggedOff = true;
      });
    if (relay) {
      if (p.version && active) root.append(relay.arrival);
    } else if (news) root.append(card(t("Since your last visit", "منذ آخر زيارة"), {}, news));

    const columns = {},
      grid = cls(el("div"), "project-board");
    const COLUMN_EMPTY = {
      open: t("No open tasks", "لا مهام متاحة"),
      claimed: t("Nobody has taken one", "لم يأخذ أحد مهمة"),
      progress: t("Nothing under way", "لا عمل جارٍ"),
      blocked: t("Nothing is stuck", "لا شيء معلّق"),
      done: t("Nothing done yet", "لم يكتمل شيء بعد"),
    };
    for (const k of ["open", "claimed", "progress", "blocked", "done"]) {
      columns[k] = el("section", el("h3", labels[k]));
      grid.append(columns[k]);
    }
    p.tasks.forEach((task, i) => {
      const waiting = task.deps.filter((d) => p.tasks[d].status !== "done"),
        mine = task.owner === p.me;
      const box = cls(
        el(
          "article",
          el("strong", text(task.title)),
          pill(
            task.owner ? person(task.owner) : task.anyone ? t("Free to take", "متاحة للجميع") : [t("For ", "مخصصة: "), text(person(task.side))],
            "plain" + (mine ? " good" : ""),
          ),
          task.area ? cls(el("div", el("span", t("Files", "الملفات")), " ", ltr(task.area)), "project-area") : null,
        ),
        "project-task",
      );
      box.tabIndex = -1;
      box.id = "project-task-" + i;
      columns[waiting.length ? "blocked" : task.status].append(box);
      for (const d of waiting)
        box.append(
          button([t("Waits for ", "تنتظر "), text(p.tasks[d].title)], () =>
            document.getElementById("project-task-" + d).focus(),
          "quiet"),
        );
      if (!active || waiting.length || task.status === "done") return;
      const move = (status, name, tone = "") =>
        button(
          name,
          async () => {
            try {
              await update({ op: "move", task: i, status });
            } catch {
              try {
                await sync();
              } catch {}
              say(
                t(
                  "That didn't go through. Your friend may have taken this task first.",
                  "لم يتم ذلك. ربما أخذ صديقك هذه المهمة قبلك.",
                ),
                true,
              );
            }
          },
          tone,
        );
      if (!task.owner && (task.anyone || task.side === p.me)) box.append(move("claimed", t("Take it", "سآخذها")));
      if (!mine) return;
      if (p.stale[i])
        box.append(
          hint(t("Quiet for a while. Still working on this?", "لا جديد منذ مدة. هل ما زلت تعمل عليها؟"), "warn-line"),
          move("keep", t("Yes, keep it", "نعم، أبقها لي")),
        );
      else if (task.status === "claimed") box.append(move("progress", t("Start", "ابدأ")));
      else if (task.status === "progress") box.append(move("done", t("Mark done", "اكتملت")));
      if (pending && !pending.consents.includes(i))
        box.append(button(t("Agree to the plan change", "موافقة على تغيير الخطة"), () => update({ op: "consent", task: i })));
      const path = field(t("Your copy of the repository", "نسختك من المستودع"), {
          dir: "ltr",
          placeholder: "C:\\Work\\guide",
          help: t("A folder on this PC that you trust.", "مجلد تثق به على هذا الجهاز."),
        }),
        result = el("div");
      box.append(
        projectDetails(
          t("More", "المزيد"),
          ...[
            ["progress", t("In progress", "قيد العمل")],
            ["blocked", t("I'm stuck", "تعثّرت")],
            ["done", t("Mark done", "اكتملت")],
          ]
            .filter(([k]) => k !== task.status)
            .map(([k, name]) => move(k, name)),
          move("open", t("Give it back", "إعادتها للقائمة")),
          el("h4", t("Check your branch", "فحص فرعك")),
          cls(el("div", el("span", t("Branch", "الفرع")), " ", ltr(branch(i))), "project-area"),
          path.n,
          button(t("Check for conflicts", "فحص التعارض"), async () => {
            const r = await projectCall("handoff", p.id, String(i), path.value);
            result.replaceChildren(
              ...r.warnings.map((w) =>
                hint(
                  [w.conflict ? t("Conflicts with ", "يتعارض مع ") : t("Couldn't check ", "تعذّر فحص "), ltr(w.branch)],
                  "warn-line",
                ),
              ),
            );
            if (!r.warnings.length)
              result.append(
                hint(t("No conflicts found.", "لا يوجد تعارض.")),
                primary(t("Open in Majlis", "فتح في المجلس"), () => resume(i, path.value)),
              );
          }),
          result,
        ),
      );
    });
    for (const [k, section] of Object.entries(columns)) {
      const n = section.children.length - 1;
      section.classList.toggle("bare", !n);
      if (n) section.firstChild.append(" ", cls(el("span", String(n)), "count"));
      else section.append(help(COLUMN_EMPTY[k]));
    }
    const tasks = card(t("Tasks", "المهام"), {
      tag: p.tasks.length ? pill(ltr(p.tasks.filter((x) => x.status === "done").length + " / " + p.tasks.length), "plain") : null,
    });
    if (p.tasks.length) tasks.append(cls(el("div", grid), "project-lanes"));
    else
      tasks.append(
        hint(
          p.version
            ? t("Split the plan into tasks. Each of you takes the ones you want.", "قسّما الخطة إلى مهام، ويأخذ كل منكما ما يريد.")
            : t("Tasks open up once you have both signed the plan.", "تُفتح المهام بعد أن توقّعا الخطة كلاكما."),
          "muted",
        ),
      );
    if (active && p.version) tasks.append(projectAdd(p, peer, row.alias, update));
    root.append(tasks);
    if (relay && (p.version || p.chat.length)) root.append(relay.talk);
    const later = cls(el("div"), "project-later");
    if (relay?.baton && p.version) later.append(relay.baton);
    if (!(active && !p.version && !pending)) later.append(planBox);
    later.append(projectHistory(p, person));
    // A closed project takes no settings any more.
    if (relay && p.status !== "closed") later.append(relay.options);
    const over = p.status === "archived" || p.status === "closed";
    if (!over)
      later.append(
        projectDetails(
          t("Pause or archive", "إيقاف أو أرشفة"),
          active
            ? el(
                "div",
                hint(t("Pausing makes the board read-only for both of you. You can resume at any time.", "الإيقاف يجعل اللوحة للقراءة فقط لكليكما، ويمكنك الاستئناف متى شئت.")),
                actions(state(t("Pause project", "إيقاف مؤقت"), "paused")),
              )
            : null,
          el(
            "div",
            hint(t("Archiving closes the board for good. You can still read it.", "الأرشفة تغلق اللوحة نهائيًا، وتبقى متاحة للقراءة.")),
            actions(
              button(
                t("Archive project", "أرشفة المشروع"),
                () =>
                  confirmAction(
                    t("Archive this project?", "أرشفة هذا المشروع؟"),
                    hint(t("This closes the board for both of you and can't be undone.", "سيغلق ذلك اللوحة لكليكما ولا يمكن التراجع عنه.")),
                    t("Archive project", "أرشفة المشروع"),
                    () => update({ op: "state", status: "archived" }),
                  ),
                "danger",
              ),
            ),
          ),
        ),
      );
    // Gone from this PC for good, whatever state it is in.
    later.append(
      projectDetails(
        t("Delete from this PC", "الحذف من هذا الجهاز"),
        over ? null : hint(t("Archive it first if your friend should see that it is over.", "أرشفه أولًا إن أردت أن يعرف صديقك أنه انتهى.")),
        hint(t("Deletes the plan, tasks, messages, notes and saved sandbox copies here. Your friend keeps their own copy.", "يحذف الخطة والمهام والرسائل والملاحظات ونسخ البيئة المعزولة المحفوظة من هنا، وتبقى لصديقك نسخته.")),
        actions(
          button(
            t("Delete project", "حذف المشروع"),
            () =>
              confirmAction(
                t("Delete this project?", "حذف هذا المشروع؟"),
                hint(t("This can't be undone.", "لا يمكن التراجع عن ذلك.")),
                t("Delete project", "حذف المشروع"),
                async () => {
                  await projectCall("delete", p.id);
                  await open("");
                },
              ),
            "danger",
          ),
        ),
      ),
    );
    root.append(later);
  };
  await refresh(await projectCall("view", row.id));
  // Only exchange while this board is visible. Never replace an owner draft.
  const reconnect = async () => {
    if (!root.isConnected) {
      clearInterval(timer);
      return;
    }
    if (
      syncing ||
      dirty ||
      !document.hasFocus() ||
      document.hidden ||
      !current.head ||
      current.status === "archived" ||
      current.status === "closed"
    )
      return;
    const before = current;
    syncing = true;
    try {
      const fresh = await projectCall(loggedOff ? "sync" : "reconnect", row.id);
      if (
        root.isConnected &&
        !dirty &&
        before === current &&
        (fresh.head !== before.head || JSON.stringify(fresh.presence) !== JSON.stringify(before.presence))
      )
        await refresh(fresh);
    } catch {
      /* Signed edits remain queued for the next connection. */
    } finally {
      syncing = false;
    }
  };
  const timer = setInterval(reconnect, 30000);
  void reconnect();
}

const projectRow = (...items) => cls(el("div", ...items), "row");
/// The long signature number, for anyone who wants to compare it. Nobody needs it to work.
function projectPrint(digest) {
  return cls(
    el("details", el("summary", t("Plan fingerprint", "بصمة الخطة")), help(t("The same number on both PCs means the same text.", "تطابق الرقم على الجهازين يعني أن النص واحد.")), code(digest)),
    "full",
  );
}
function projectPlan(p, plan, update) {
  const active = p.status === "active";
  return projectDetails(
    p.version ? t("Plan, signed by you both", "الخطة، موقّعة منكما") : t("Write the plan", "اكتب الخطة"),
    p.version
      ? cls(el("pre", text(p.spec)), "project-spec")
      : hint(t("Say what you'll make and what done looks like. It counts once you both sign it.", "اكتب ما ستنجزانه ومتى يُعد مكتملًا. تُعتمد الخطة بعد توقيعكما كليكما.")),
    active && labelled(p.version ? t("Suggest a change", "اقترح تغييرًا") : t("Plan", "الخطة"), plan),
    active &&
      actions(
        button(
          t("Sign and send to my friend", "توقيع وإرسال إلى صديقي"),
          () => (plan.value.trim() ? update({ op: "propose", version: p.version + 1, spec: plan.value }) : say(t("Write the plan first.", "اكتب الخطة أولًا."), true)),
          p.version ? "" : "primary",
        ),
      ),
    p.version ? projectPrint(p.digest) : null,
  );
}
function projectHistory(p, person) {
  const sittings = [
    ...p.timeline,
    ...(p.local || [])
      .filter((l) => !p.timeline.some((v) => v.nonce === l.nonce && v.actor === l.actor))
      .map((l) => ({ ...l, mine: true, recap: l.recap || t(`${l.cards} cards exchanged`, `عدد البطاقات المتبادلة: ${l.cards}`) })),
  ].sort((a, b) => b.at - a.at);
  return projectDetails(
    t("Sessions so far", "الجلسات السابقة"),
    ...(sittings.length
      ? sittings.map((s) =>
          cls(
            el(
              "div",
              projectRow(el("b", text(person(s.actor))), help(day(s.at)), s.mine ? pill(t("Only on this PC", "على هذا الجهاز فقط"), "plain") : null, s.checkpoint ? help(t(`Checkpoint ${s.checkpoint}`, `نقطة الحفظ ${s.checkpoint}`)) : null),
              el("p", text(western(s.recap))),
            ),
            "project-sitting",
          ),
        )
      : [hint(t("After a majlis for this project, share its recap here so you both remember where you stopped.", "بعد كل مجلس لهذا المشروع شارك ملخصه هنا لتتذكّرا أين توقفتما."), "muted")]),
  );
}
function projectAdd(p, peer, alias, update) {
  const title = field(t("Task", "المهمة"), { placeholder: t("Draw the cover", "رسم الغلاف") }),
    area = field(t("Files it touches", "الملفات المعنية"), {
      dir: "ltr",
      placeholder: "docs/**",
      help: t("A file or folder in the repository. Two people can't take tasks on the same files.", "ملف أو مجلد في المستودع. لا يمكن لشخصين أخذ مهام على الملفات نفسها."),
    }),
    side = select(
      t("Who can take it", "من يمكنه أخذها"),
      [
        ["any", "Either of us", "أي منا"],
        [p.me, "Me", "أنا"],
        [peer, alias, alias],
      ],
      "any",
    );
  const after = p.tasks.map((x, i) => [x, i]).filter(([x]) => x.status !== "done").map(([x, i]) => {
    const box = el("input");
    box.type = "checkbox";
    box.value = i;
    return [box, cls(el("label", box, text(x.title)), "check")];
  });
  return projectDetails(
    t("Add a task", "إضافة مهمة"),
    title.n,
    cls(el("div", area.n, side.n), "grid2"),
    after.length ? cls(el("fieldset", el("legend", t("Must wait for (optional)", "تنتظر اكتمال (اختياري)")), ...after.map((x) => x[1])), "checks-group") : null,
    actions(
      primary(t("Add task", "إضافة المهمة"), async () => {
        if (!title.i.reportValidity() || !area.i.reportValidity()) return;
        const path = area.value.toLowerCase().split(/[*?\[{]/)[0];
        const clash = p.tasks.find((x) => {
          const other = x.area.toLowerCase().split(/[*?\[{]/)[0];
          return x.status !== "done" && (other.startsWith(path) || path.startsWith(other));
        });
        try {
          await update({
            op: "add",
            task: {
              title: title.value,
              area: area.value,
              anyone: side.value === "any",
              side: side.value === "any" ? p.me : side.value,
              deps: after.filter(([box]) => box.checked).map(([box]) => +box.value),
            },
          });
        } catch {
          say(
            clash
              ? [t("These files already belong to the task ", "هذه الملفات تخص مهمة أخرى: "), text(clash.title)]
              : t("Couldn't add it. Use a path inside the repository, like docs/guide.md.", "تعذّرت الإضافة. اكتب مسارًا داخل المستودع مثل docs/guide.md."),
            true,
          );
        }
      }),
    ),
  );
}
async function projectList(root, list, open, labels) {
  const friends = (await rpc("friends")).filter((f) => f.trust === "trusted" && !f.paused);
  for (const p of list.filter((p) => p.status === "invited"))
    root.append(
      card(
        [text(p.alias), t(" invites you to a project", " يدعوك إلى مشروع")],
        { tone: "wait", tag: pill(labels.invited, "warn") },
        cls(el("p", text(p.goal)), "project-goal"),
        cls(projectRow(ltr(p.repo)), "project-meta"),
        help(
          t(
            "Accepting adds it to your projects. Then you both see the same board, and a plan still needs your signature. Until then your friend isn't told anything.",
            "بالقبول يُضاف إلى مشاريعك وترى أنت وصديقك اللوحة نفسها، وتبقى الخطة بحاجة إلى توقيعك. ولا يُخبَر صديقك بشيء قبل ذلك.",
          ),
        ),
        actions(
          primary(t("Accept project", "قبول المشروع"), async () => {
            await projectCall("accept", p.id);
            await open(p.id);
          }),
          button(t("Decline", "رفض"), async () => {
            await projectCall("decline", p.id);
            await open("");
          }),
        ),
      ),
    );
  for (const p of list.filter((p) => p.status !== "invited"))
    root.append(
      card(
        [text(p.goal)],
        { tag: pill(labels[p.status], PROJECT_TONE[p.status]) },
        cls(projectRow(el("span", t("With ", "مع "), text(p.alias)), p.repo ? ltr(p.repo) : null), "project-meta"),
        actions(button(t("Open board", "عرض المهام"), () => open(p.id), list.length === 1 ? "primary" : "")),
      ),
    );
  if (!friends.length) {
    if (!list.length)
      root.append(
        empty(
          "projects",
          t("Build something with a friend", "أنجز شيئًا مع صديق"),
          t(
            "A project is a shared plan, a task board and a chat that stay in step on both PCs. It needs a friend you've marked as Trusted.",
            "المشروع خطة مشتركة ولوحة مهام ومحادثة تبقى متطابقة على الجهازين. يلزمه صديق حددته كموثوق.",
          ),
          button(t("Go to Friends", "الذهاب إلى الأصدقاء"), () => show(2), "primary", E.page),
        ),
      );
    else root.append(help(t("To start another project, mark a friend as Trusted first.", "لبدء مشروع آخر حدّد صديقًا كموثوق أولًا.")));
    return;
  }
  const peer = select(t("With", "مع"), friends.map((f) => [f.id, f.alias, f.alias]), friends[0].id),
    goal = field(t("What do you want to make together?", "ما الذي تريدان إنجازه معًا؟"), { placeholder: t("A bilingual field guide", "دليل ميداني باللغتين") }),
    repo = field(t("GitHub repository", "مستودع GitHub"), {
      placeholder: "owner/repo",
      dir: "ltr",
      help: t("Where the work lives. Kinlink never pushes to it on its own.", "حيث يُحفظ العمل. لا يرفع Kinlink إليه شيئًا من تلقاء نفسه."),
    }),
    days = field(t("Ask about a quiet task after (days)", "اسأل عن المهمة الساكنة بعد (أيام)"), { type: "number", dir: "ltr" });
  Object.assign(days.i, { value: "3", min: 1, max: 90 });
  // Started from "My projects". The owner still reads and sends it.
  if (projectWants) {
    goal.i.value = projectWants.goal;
    repo.i.value = projectWants.repo;
    projectWants = null;
  }
  const form = [
    goal.n,
    cls(el("div", peer.n, repo.n, days.n), "grid2"),
    actions(
      primary(
        t("Create project", "إنشاء المشروع"),
        async () => {
          for (const f of [goal, repo, days]) if (!f.i.reportValidity()) return;
          const p = await projectCall("create", peer.value, JSON.stringify({ op: "create", goal: goal.value, repo: repo.value, days: +days.value }));
          await open(p.id);
        },
        ["Couldn't create it. Write the repository as owner/name, and check that this friend is still Trusted.", "تعذّر الإنشاء. اكتب المستودع بصيغة owner/name وتأكد أن الصديق ما زال موثوقًا."],
      ),
    ),
    help(t("Next, you write a short plan and both of you sign it.", "بعد ذلك تكتب خطة قصيرة توقّعانها كلاكما.")),
  ];
  root.append(
    list.length
      ? projectDetails(t("Start another project", "ابدأ مشروعًا آخر"), ...form)
      : card(
          t("Start a project together", "ابدآ مشروعًا معًا"),
          { sub: t("A shared plan, a task board and a chat that stay in step on both PCs.", "خطة مشتركة ولوحة مهام ومحادثة تبقى متطابقة على الجهازين.") },
          ...form,
        ),
  );
}

function projectRecap(e) {
  const preview = el("textarea");
  preview.dir = "auto";
  preview.rows = 6;
  preview.value = e.rows.map(([k, v]) => k + " · " + v).join("\n");
  const box = projectDetails(
    t("Attach to shared project", "إرفاق بالمشروع المشترك"),
    preview,
    primary(t("Share this recap and checkpoint number", "مشاركة هذا الملخص ورقم نقطة الحفظ"), async () => {
      const p = await projectCall("view", e.project);
      await projectCall(
        "act",
        p.id,
        p.head,
        JSON.stringify({ op: "sitting", nonce: e.nonce, checkpoint: e.checkpoint, recap: preview.value }),
      );
      box.replaceChildren(hint(t("Attached to project", "أُرفق بالمشروع")));
    }),
  );
  return box;
}

/// The board's own tags read as names: "@friend-ai" in Rana's message means your AI, and in yours it means Rana's.
function mentions(message, mine, alias) {
  return String(message)
    .split(/(@my-ai|@friend-ai)(?![\w-])/)
    .filter(Boolean)
    .map((part) =>
      part === "@my-ai" || part === "@friend-ai"
        ? cls(el("b", (part === "@my-ai") === mine ? t("Your AI", "مساعدك") : t([text(alias), "'s AI"], ["مساعد ", text(alias)])), "mention")
        : text(part),
    );
}
function projectRelay(p, person, alias, update, render, resume, plan, planBox, news, loggedOff) {
  const active = p.status === "active",
    b = p.budget,
    left = Math.max(0, b.cap - b.spent),
    peer = p.me === p.creator ? p.guest : p.creator;
  const invoke = async (...a) => {
    const result = await projectCall(...a);
    if (a[0] === "logoff") loggedOff();
    render(result);
  };
  const next = p.tasks.find(
    (x) =>
      x.status === "open" &&
      (x.anyone || x.side === p.me) &&
      x.deps.every((i) => p.tasks[i].status === "done"),
  );
  // Hours are the friend's own. Their UTC offset matters only when it differs from this PC's.
  const presence = (id, info, recent) => {
    const here = recent && info?.available;
    const hours = info?.start && info?.end ? info.start + "–" + info.end : "";
    const zone = info?.zone && info.zone !== p.presence.me?.zone ? " (UTC" + info.zone + ")" : "";
    return el(
      "li",
      el("b", text(person(id))),
      pill(here ? (info.building ? t("Working now", "يعمل الآن") : t("Available", "متاح")) : t("Away", "غائب"), here ? "good" : ""),
      hours ? help([t("Usually ", "عادةً "), ltr(western(hours + zone))]) : null,
    );
  };
  const latest = p.batons.filter((x) => x.actor === peer).at(-1);
  const arrival = card(
    t("While you were away", "أثناء غيابك"),
    {},
    latest
      ? cls(el("blockquote", el("p", text(latest.note)), el("footer", text(alias))), "project-note")
      : hint(t(["When ", text(alias), " stops for the day, their note appears here."], ["عندما ينهي ", text(alias), " يومه تظهر ملاحظته هنا."]), "muted"),
    news,
    next ? el("p", t("A good next task: ", "مهمة مناسبة الآن: "), el("b", text(next.title))) : null,
    cls(el("ul", presence(p.me, p.presence.me, true), presence(peer, p.presence.peer, p.presence.recent)), "project-people"),
    active &&
      p.version > 0 &&
      p.presence.recent &&
      p.presence.peer?.available &&
      p.presence.me.available &&
      actions(button(t("You're both here. Work together now", "كلاكما هنا، اعملا معًا الآن"), () => resume())),
    active &&
      p.version > 0 &&
      p.tasks.some((x) => x.status !== "done") &&
      actions(button(t("Put the open tasks on a board", "وضع المهام المفتوحة على لوحة"), () => openBoard("project", p.id), "", null, "boards")),
  );
  if (p.conflicts.length)
    arrival.append(
      cls(
        el(
          "div",
          el("b", t("You both changed the same thing", "غيّرتما الشيء نفسه")),
          help(t("The first change counted, and this one didn't. No files or branches were touched, so you can try again.", "اعتُمد التغيير الأول ولم يُعتمد ما يلي. لم تُمس أي ملفات أو فروع، ويمكنك المحاولة مجددًا.")),
          el(
            "ul",
            ...p.conflicts.slice(-5).map((c) => {
              const line = projectNews(c.action?.status || c.action?.op, p.tasks[c.action?.task], person(c.actor));
              line.append(help(text(c.reason)));
              return line;
            }),
          ),
        ),
        "project-clash",
      ),
    );

  const input = el("textarea"),
    suggestions = actions();
  input.rows = 2;
  input.dir = "auto";
  input.maxLength = 2000;
  const put = (tag) => {
    input.value = (input.value.replace(/(?:^|\s)@[^\s]*$/, "").trimEnd() + " " + tag + " ").trimStart();
    input.focus();
    suggest();
  };
  // The tags are what the board understands; the buttons spare people from knowing them.
  const suggest = () => {
    const match = input.value.match(/(?:^|\s)(@[^\s]*)$/);
    suggestions.replaceChildren(
      ...[
        ["@my-ai", t("Ask my AI", "اسأل مساعدي")],
        ["@friend-ai", t(["Ask ", text(alias), "'s AI"], ["اسأل مساعد ", text(alias)])],
      ]
        .filter(([tag]) => !match || tag.startsWith(match[1]))
        .map(([tag, name]) => {
          const n = button(name, () => put(tag), "quiet");
          n.title = tag;
          return n;
        }),
    );
  };
  input.oninput = suggest;
  suggest();
  const chat = card(t("Project chat", "محادثة المشروع"), {
    tag: pill(t(`${left} of ${b.cap} AI replies left`, `ردود المساعد المتبقية: ${left} من ${b.cap}`), "plain"),
  });
  const feed = cls(el("div"), "relay-feed");
  for (const m of p.chat) {
    const mine = m.actor === p.me;
    feed.append(
      cls(
        el(
          "section",
          cls(el("div", ...mentions(m.text, mine, alias)), "bubble"),
          cls(
            projectRow(
              el("span", m.reply ? (mine ? t("Your AI", "مساعدك") : t([text(alias), "'s AI"], ["مساعد ", text(alias)])) : text(person(m.actor))),
              active &&
                !p.ideas.some((i) => i.id === m.id) &&
                button(t("Save as idea", "حفظ كفكرة"), () => update({ op: "pin", message: m.id }), "quiet"),
              active &&
                b.pending.includes(m.id) &&
                b.spent < b.cap &&
                button(t("Let my AI reply once", "اسمح لمساعدي برد واحد"), () => invoke("plan", p.id, p.head, m.id, "confirm")),
            ),
            "bubble-meta",
          ),
        ),
        mine ? "mine" : "",
      ),
    );
  }
  if (!p.chat.length) feed.append(hint(t("Nothing said yet. Messages reach your friend at the next sync.", "لا رسائل بعد. تصل الرسائل إلى صديقك عند المزامنة التالية."), "muted"));
  chat.append(feed);
  if (active)
    chat.append(
      labelled(t("Message", "رسالة"), input),
      suggestions,
      actions(
        primary(t("Send message", "إرسال الرسالة"), () => (input.value.trim() ? update({ op: "chat", text: input.value }) : say(t("Write a message first.", "اكتب رسالة أولًا."), true))),
      ),
    );
  const ideas = card(t("Ideas", "الأفكار"), { tag: p.ideas.length ? pill(String(p.ideas.length), "plain") : null });
  if (!p.ideas.length)
    ideas.append(
      hint(t("Save a chat message as an idea. When you both say yes, it becomes a suggested change to the plan.", "احفظ رسالة كفكرة. وحين توافقان عليها تصبح تغييرًا مقترحًا على الخطة."), "muted"),
    );
  for (const i of p.ideas) {
    const yes = i.accepted.includes(p.me);
    ideas.append(
      cls(
        el(
          "section",
          el("p", el("b", text(i.text))),
          ...(i.assessments || p.chat.filter((m) => m.reply === i.id)).map((m) =>
            help([m.actor === p.me ? t("Your AI: ", "مساعدك: ") : t([text(alias), "'s AI: "], ["مساعد ", text(alias), ": "]), text(m.text)]),
          ),
          help(
            i.accepted.length > 1
              ? t("You both said yes.", "وافقتما كلاكما.")
              : yes
                ? t(["Waiting for ", text(alias), "."], ["بانتظار ", text(alias), "."])
                : i.accepted.length
                  ? t([text(alias), " said yes."], ["وافق ", text(alias), "."])
                  : t("Nobody has said yes yet.", "لم يوافق أحد بعد."),
          ),
          actions(
            active && !yes && button(t("Yes, let's do it", "نعم، لننفّذها"), () => update({ op: "accept", message: i.id })),
            active &&
              b.spent < b.cap &&
              !i.assessments?.some((m) => m.actor === p.me) &&
              button(t("Ask my AI", "اسأل مساعدي"), () => invoke("plan", p.id, p.head, i.id, "assess"), "quiet"),
            active &&
              i.draft &&
              button(
                t("Review the plan change", "راجع تغيير الخطة"),
                () => {
                  plan.value = i.draft;
                  planBox.open = true;
                  plan.focus();
                },
                "primary",
              ),
          ),
        ),
        "idea",
      ),
    );
  }

  const cap = field(t("AI replies allowed in this project", "ردود المساعد المسموحة في هذا المشروع"), {
      type: "number",
      dir: "ltr",
      help: t(`${b.spent} used so far. Replies use your own AI account.`, `المستخدم حتى الآن: ${b.spent}. تستهلك الردود حسابك أنت.`),
    }),
    keep = field(t("Sandbox copies to keep (1–8)", "نسخ البيئة المعزولة المحفوظة (1–8)"), { type: "number", dir: "ltr" });
  Object.assign(cap.i, { value: b.cap, min: 0, max: 100 });
  Object.assign(keep.i, { value: b.keep, min: 1, max: 8 });
  const ask = toggle(t("Ask me before my AI replies", "اسألني قبل أن يرد مساعدي"), b.ask),
    ping = toggle(t("Telegram me when it's my turn", "نبّهني في تيليجرام حين يأتي دوري"), b.ping),
    hours = toggle(
      t("Show this friend my hours", "أظهر ساعات عملي لهذا الصديق"),
      b.hours,
      t("Your quiet hours, your time zone and whether you're working on this project now. Off, they see only whether you're available.", "ساعات الهدوء ومنطقتك الزمنية وهل تعمل على هذا المشروع الآن. وإن كان متوقفًا فلا يرى إلا هل أنت متاح."),
    );
  const options = projectDetails(
    t("My settings for this project", "إعداداتي لهذا المشروع"),
    ask.n,
    ping.n,
    hours.n,
    cls(el("div", cap.n, keep.n), "grid2"),
    actions(
      button(t("Save these settings", "حفظ هذه الإعدادات"), () => {
        if (!cap.i.reportValidity() || !keep.i.reportValidity()) return;
        return invoke("options", p.id, JSON.stringify({ cap: Number(cap.i.value), keep: Number(keep.i.value), ask: ask.i.checked, ping: ping.i.checked, hours: hours.i.checked }));
      }),
    ),
  );

  const note = el("textarea"),
    release = [];
  note.rows = 4;
  note.dir = "auto";
  note.placeholder = t("Done today, what's half finished, what's next, open questions", "ما أُنجز اليوم، وما لم يكتمل، والخطوة التالية، والأسئلة المفتوحة");
  const baton = projectDetails(
    t("Stop for today and hand over", "إنهاء اليوم وتسليم الدور"),
    hint(t([text(alias), " sees your note first thing on their board."], ["تظهر ملاحظتك لـ", text(alias), " في أعلى لوحته."])),
    labelled(t(["Note for ", text(alias)], ["ملاحظة إلى ", text(alias)]), note),
    b.spent < b.cap
      ? actions(
          button(t("Draft it with my AI", "صياغة بمساعدي"), async () => {
            note.value = await projectCall("plan", p.id, p.head, "", "baton");
          }),
        )
      : null,
  );
  const body = baton.lastChild;
  const repo = field(t("Your copy of the repository", "نسختك من المستودع"), {
    dir: "ltr",
    placeholder: "C:\\Work\\guide",
    help: t("Kinlink marks your last commit on each branch. Commit first; other changes aren't saved.", "يضع Kinlink علامة عند آخر إيداع في كل فرع. أودِع عملك أولًا، فغير ذلك لا يُحفظ."),
  });
  p.tasks.forEach((task, i) => {
    if (task.owner !== p.me || task.status === "done") return;
    const box = el("input");
    box.type = "checkbox";
    release.push([box, i, cls(el("label", box, text(task.title)), "check")]);
  });
  if (release.length)
    body.append(
      cls(el("fieldset", el("legend", t(["Let ", text(alias), " continue these"], ["اسمح لـ", text(alias), " بمتابعة هذه"])), ...release.map((r) => r[2])), "checks-group"),
      repo.n,
    );
  body.append(
    actions(
      primary(t("Hand over", "تسليم الدور"), () => {
        if (!note.value.trim()) return say(t("Write a short note first.", "اكتب ملاحظة قصيرة أولًا."), true);
        return invoke(
          "logoff",
          p.id,
          p.head,
          repo.i.value,
          JSON.stringify({ op: "baton", note: note.value, release: release.filter(([box]) => box.checked).map(([, i]) => i) }),
        );
      }),
    ),
  );
  return { arrival, talk: cls(el("div", chat, ideas), "relay-grid"), options, baton: active ? baton : null };
}

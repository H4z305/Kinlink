// First-friend tour. Kinlink starts a second, throwaway Kinlink on this PC (src/practice.rs), pairs with it, then
// ping, circle search, fetch and a quarantine review of a deliberately unsafe skill. Afterwards it is removed.
// It needs kit.js and app.js (show, profile, clock, progress).
const TOUR_FRIEND = "Practice-friend";
const TOUR_STEPS = [
  ["Pair", "الإقران"],
  ["Ping", "النبض"],
  ["Search", "البحث"],
  ["Fetch", "الجلب"],
  ["Review", "المراجعة"],
];
const TE = {
  friend: [
    "Couldn't start the practice friend. Close other copies of Kinlink, then try again.",
    "تعذّر تشغيل الصديق التجريبي. أغلق نسخ Kinlink الأخرى ثم حاول مرة أخرى.",
  ],
  pair: [
    "Pairing didn't finish. The 90 seconds may have run out or the digits differed. Start the pairing step again.",
    "لم يكتمل الإقران. ربما انتهت مهلة 90 ثانية أو اختلفت الأرقام. ابدأ خطوة الإقران من جديد.",
  ],
  ping: [
    "No answer from the practice friend. Try again, or skip the tour and start it later.",
    "لا رد من الصديق التجريبي. حاول مرة أخرى، أو تخطَّ الجولة وابدأها لاحقًا.",
  ],
  step: [
    "That step didn't work. Check the details and try again.",
    "لم تنجح هذه الخطوة. راجع البيانات وحاول مرة أخرى.",
  ],
};
let tour = { step: 0, state: undefined };

function tourProgress(stage) {
  const ol = cls(
    el(
      "ol",
      ...TOUR_STEPS.map(([en, a], i) => {
        const li = el("li", t(en, a));
        if (i < stage) li.className = "done";
        if (i === stage) li.setAttribute("aria-current", "step");
        return li;
      }),
    ),
    "progress",
  );
  ol.setAttribute("aria-label", t("Tour progress", "مراحل الجولة"));
  return ol;
}
const tourSkip = () =>
  button(
    t("Skip the tour", "تخطّي الجولة"),
    async () => {
      await rpc("practice", "end");
      await rpc("tour", "dismissed");
      tour = { step: 0, state: "dismissed" };
      await show(0);
    },
    "quiet",
  );
const tourNext = (n, label = t("Next", "التالي")) =>
  primary(label, async () => {
    tour.step = n;
    await show(0);
  });

// Peer text is untrusted: it goes through text()/code() only.
function reviewLines(review) {
  return cls(
    el(
      "ul",
      ...String(review)
        .split("\n")
        .filter((l) => l.trim())
        .map((l) => {
          const m = l.match(/^\[([^\]]+)\] (.*)$/);
          return cls(
            el(
              "li",
              m ? pill(text(m[1], true), "bad") : null,
              " ",
              code(m ? m[2] : l),
            ),
            m ? "flagged" : "",
          );
        }),
    ),
    "review",
  );
}

async function tourCard(r) {
  if (tour.state === undefined) tour.state = (await rpc("tour", "state")).state;
  if (tour.state) return null;
  const alias = TOUR_FRIEND;
  const plate = (who, digits) =>
    cls(
      el(
        "div",
        cls(el("span", who), "who"),
        cls(
          el(
            "div",
            cls(
              el(
                "code",
                ...western(digits)
                  .split(" ")
                  .flatMap((g, i) =>
                    i ? [" ", el("span", g)] : [el("span", g)],
                  ),
              ),
              "sas",
            ),
          ),
          "sas-plate",
        ),
      ),
      "tour-plate",
    );

  if (tour.step === 0)
    return card(
      t("Try Kinlink with a practice friend", "جرّب Kinlink مع صديق تجريبي"),
      {
        tone: "hero",
        tag: pill(t("Optional", "اختياري"), "plain"),
        sub: t(
          "A short walk-through. You'll pair, ping, search a shelf, fetch an item and see why an unsafe skill stays in quarantine.",
          "جولة قصيرة: تقترن بصديق، وترسل نبضة، وتبحث في رفّه، وتجلب عنصرًا، وترى لماذا تبقى المهارة غير الآمنة في الحجر.",
        ),
      },
      steps(
        [
          t(
            "The practice friend is a second Kinlink that runs on this PC only, with demo content. Nothing leaves your PC.",
            "الصديق التجريبي نسخة ثانية من Kinlink تعمل على هذا الجهاز وحده بمحتوى تجريبي، ولا يخرج شيء من جهازك.",
          ),
        ],
        [
          t(
            "You compare 10 digits before anything is paired, exactly as with a real friend.",
            "تطابق 10 أرقام قبل الإقران كما تفعل مع أي صديق حقيقي.",
          ),
        ],
        [
          t(
            "When you finish or skip, Kinlink removes the practice friend and its content.",
            "عند إنهاء الجولة أو تخطّيها يحذف Kinlink الصديق التجريبي ومحتواه.",
          ),
        ],
      ),
      actions(
        primary(t("Start the tour", "ابدأ الجولة"), async () => {
          tour.step = 1;
          await show(0);
        }),
        tourSkip(),
      ),
    );

  const body = [];
  if (tour.step === 1) {
    if (!tour.sas) {
      if (!tour.invite) {
        if (tour.wrong)
          body.push(
            card(
              tour.wrong === "refused"
                ? t("The practice friend refused", "رفض الصديق التجريبي")
                : t("Wrong digits were accepted", "قُبلت أرقام خاطئة"),
              { tone: tour.wrong === "refused" ? "ok" : "alert" },
              hint(
                tour.wrong === "refused"
                  ? t(
                      "We sent it digits with one changed. It compared them with its own, stopped, and threw the exchange away, so nobody is paired. Someone intercepting an invite would be stopped the same way.",
                      "أرسلنا إليه أرقامًا غيّرنا واحدًا منها، فقارنها بأرقامه وتوقف وألغى التبادل، ولم يقترن أحد. وبالطريقة نفسها يتوقف من يعترض دعوتك.",
                    )
                  : t("That should not happen. Please report it.", "لا ينبغي أن يحدث هذا. أبلغ عنه من فضلك."),
              ),
            ),
          );
        body.push(
          card(
            t("Pair with the practice friend", "الإقران بالصديق التجريبي"),
            {
              sub: t(
                "The practice friend makes a one-time invite, like a friend sending you theirs.",
                "ينشئ الصديق التجريبي دعوة لمرة واحدة، كما لو أرسل لك صديق دعوته.",
              ),
            },
            actions(
              primary(
                t(
                  "Get the practice friend's invite",
                  "احصل على دعوة الصديق التجريبي",
                ),
                async () => {
                  tour.invite = (await rpc("practice", "start")).invite;
                  await show(0);
                },
                TE.friend,
              ),
            ),
          ),
        );
      } else {
        body.push(
          card(
            t("The practice friend's invite", "دعوة الصديق التجريبي"),
            {
              sub: t(
                "With a real friend you'd scan or paste this. Here Kinlink uses it for you.",
                "مع صديق حقيقي كنت ستمسح الرمز أو تلصقه، وهنا يستخدمه Kinlink نيابةً عنك.",
              ),
            },
            share(tour.invite, t("Copy invite", "نسخ الدعوة")),
            actions(
              primary(
                t("Use the invite", "استخدم الدعوة"),
                async () => {
                  const mine = await rpc("redeem", tour.invite);
                  const theirs = await rpc("practice", "redeem", mine.response);
                  Object.assign(tour, {
                    sas: (await rpc("reveal", theirs.receipt)).sas,
                    friendSas: theirs.sas,
                    at: Date.now(),
                  });
                  pairAt = tour.at;
                  await show(0);
                },
                TE.pair,
              ),
            ),
          ),
        );
      }
    } else {
      const accept = button(
        t("The digits match", "الأرقام متطابقة"),
        async () => {
          // The practice friend only accepts digits equal to its own, so a wrong value fails here.
          await rpc("practice", "accept", tour.sas);
          await rpc("accept", tour.sas, alias);
          Object.assign(tour, { sas: null, invite: null, step: 2 });
          await show(0);
        },
        "primary lg",
        TE.pair,
      );
      const late = hint(
        t(
          "Time's up. Cancel and start the pairing step again.",
          "انتهى الوقت. ألغِ وابدأ خطوة الإقران من جديد.",
        ),
        "late",
      );
      late.hidden = true;
      const wrap = cls(
        el(
          "div",
          plate(t("This PC", "هذا الجهاز"), tour.sas),
          plate(t("Practice friend", "الصديق التجريبي"), tour.friendSas),
        ),
        "tour-plates",
      );
      wrap.append(
        clock(r, () => {
          accept.disabled = true;
          late.hidden = false;
        }),
      );
      body.push(
        card(
          t("Compare the digits", "طابق الأرقام"),
          {
            sub: t(
              "With a real friend you'd read yours aloud and listen to theirs. Here both sides are shown. Do all 10 match?",
              "مع صديق حقيقي كنت ستقرأ أرقامك بصوت مسموع وتستمع إلى أرقامه، وهنا يظهر الجانبان. هل تطابقت الأرقام العشرة؟",
            ),
          },
          wrap,
          late,
          actions(
            accept,
            button(
              t("They differ: cancel", "مختلفة: إلغاء"),
              async () => {
                await rpc("reject");
                tour.sas = tour.invite = null;
                await show(0);
              },
              "danger lg",
              TE.step,
            ),
            tour.wrong
              ? null
              : button(
                  t("See what wrong digits do", "جرّب أرقامًا خاطئة"),
                  async () => {
                    const first = tour.sas[0] === "0" ? "1" : "0";
                    tour.wrong = await rpc("practice", "accept", first + tour.sas.slice(1)).then(
                      () => "accepted",
                      () => "refused",
                    );
                    await rpc("reject");
                    tour.sas = tour.invite = null;
                    await show(0);
                  },
                  "quiet",
                  TE.step,
                ),
          ),
          help(
            t(
              "The practice friend is a stranger at first. This tour raises it to Friend on the practice friend's side so you can fetch its friend-level items.",
              "يبدأ الصديق التجريبي بمستوى «غريب». ترفع الجولة مستواك إلى «صديق» من جانبه لتتمكن من جلب عناصر مستوى الأصدقاء.",
            ),
          ),
        ),
      );
    }
  } else if (tour.step === 2) {
    body.push(
      card(
        t("Say hello: ping", "ألقِ التحية: نبضة"),
        {
          sub: t(
            "A ping asks whether the friend is there. With the practice friend it never leaves this PC.",
            "تسأل النبضة هل الصديق موجود، ومع الصديق التجريبي لا تغادر هذا الجهاز.",
          ),
        },
        tour.pong
          ? cls(
              el(
                "p",
                pill(t("Pong received", "وصل الرد"), "good"),
                " ",
                t("directly, on this PC", "مباشرةً، داخل هذا الجهاز"),
              ),
              "ok-line",
            )
          : null,
        actions(
          tour.pong
            ? tourNext(3)
            : primary(
                t("Ping the practice friend", "أرسل نبضة إلى الصديق التجريبي"),
                async () => {
                  tour.pong = await rpc("ping", alias);
                  await show(0);
                },
                TE.ping,
              ),
        ),
      ),
    );
  } else if (tour.step === 3) {
    const q = field(t("Question for your circle", "سؤال لدائرتك"), {
      dir: "ltr",
    });
    q.i.value = tour.query || "lint";
    const results = tour.items
      ? tour.items.length
        ? cls(
            el(
              "ul",
              ...tour.items.map((x) =>
                el(
                  "li",
                  el("b", text(x.peer || "")),
                  " ",
                  code(x.id),
                  " ",
                  text(x.description),
                ),
              ),
            ),
            "review",
          )
        : hint(t("Nothing matched.", "لا نتائج مطابقة."), "muted")
      : null;
    const miss = tour.miss
      ? cls(
          el(
            "p",
            pill(t("No answer", "لا رد"), "warn"),
            " ",
            t(
              "The practice friend didn't answer in time. Hold the question and send it again.",
              "لم يرد الصديق التجريبي في الوقت المناسب. احجز السؤال وأرسله مرة أخرى.",
            ),
          ),
          "ok-line",
        )
      : null;
    body.push(
      card(
        t("Ask your circle", "اسأل دائرتك"),
        {
          sub: t(
            "With real friends, one question goes to every paired friend's shelf. This one goes to the practice friend only. Kinlink holds it for your OK first, and no AI model is involved.",
            "مع أصدقائك الحقيقيين يذهب سؤال واحد إلى رفوفهم جميعًا، وهذا السؤال يذهب إلى الصديق التجريبي وحده. يحجزه Kinlink لموافقتك أولًا، ولا يتدخل أي نموذج ذكي.",
          ),
        },
        tour.held
          ? el(
              "div",
              hint(
                [
                  t("Held for you: ", "محجوز لك: "),
                  code(tour.held.q),
                  t(" → ", " ← "),
                  text(alias),
                ],
                "",
              ),
              actions(
                primary(
                  t("Send it", "أرسله"),
                  async () => {
                    const res = await rpc("release", tour.held.id);
                    tour.held = null;
                    // A friend that doesn't answer in time is not "no match": offer another try.
                    if (res.items?.length || !res.offline?.length)
                      tour.items = res.items || [];
                    else tour.miss = true;
                    await show(0);
                  },
                  TE.ping,
                ),
                button(
                  t("Cancel", "تراجع"),
                  async () => {
                    await rpc("discard", tour.held.id);
                    tour.held = null;
                    await show(0);
                  },
                  "quiet",
                ),
              ),
            )
          : el(
              "div",
              q.n,
              results,
              miss,
              actions(
                tour.items
                  ? tourNext(4)
                  : primary(
                      t("Hold the question", "احجز السؤال"),
                      async () => {
                        const word = q.value;
                        if (!q.i.reportValidity()) return;
                        const d = await rpc("practice", "ask", word);
                        tour.query = word;
                        tour.miss = false;
                        // A previously released result may be ready.
                        if (d.items) tour.items = d.items;
                        else tour.held = { id: d.held, q: word };
                        await show(0);
                      },
                      TE.step,
                    ),
              ),
            ),
      ),
    );
  } else if (tour.step === 4) {
    const out = [];
    if (tour.fetched)
      out.push(
        el(
          "div",
          pill(t("Allowed", "مسموح"), "good"),
          el("pre", text(tour.fetched.item.body.trim(), true)),
        ),
      );
    if (tour.denied !== undefined)
      out.push(
        cls(
          el(
            "p",
            pill(
              tour.denied ? t("Refused", "مرفوض") : t("Allowed?", "مسموح؟"),
              tour.denied ? "good" : "bad",
            ),
            " ",
            tour.denied
              ? t(
                  "The practice friend refused: that item is for trusted friends and you're a friend.",
                  "رفض الصديق التجريبي: هذا العنصر لمستوى الموثوقين وأنت بمستوى صديق.",
                )
              : t(
                  "It was handed over, which should not happen.",
                  "سُلّم العنصر وهذا لا ينبغي أن يحدث.",
                ),
          ),
          "ok-line",
        ),
      );
    body.push(
      card(
        t("Fetch an item, and hit a limit", "اجلب عنصرًا وجرّب الحد"),
        {
          sub: t(
            "Friends can fetch friend-level items. Anything above your level is refused by the friend, not by this PC.",
            "يستطيع الأصدقاء جلب عناصر مستوى الأصدقاء، وما فوق مستواك يرفضه الصديق نفسه لا هذا الجهاز.",
          ),
        },
        ...out,
        actions(
          button(
            t("Fetch lint-tips", ["اجلب ", ltr("lint-tips")]),
            async () => {
              tour.fetched = await rpc("fetch", alias, "lint-tips");
              await show(0);
            },
            "primary",
            TE.ping,
          ),
          button(
            t("Try team-playbook (trusted only)", [
              "جرّب ",
              ltr("team-playbook"),
              " (للموثوقين)",
            ]),
            async () => {
              try {
                await rpc("fetch", alias, "team-playbook");
                tour.denied = false;
              } catch {
                tour.denied = true;
              }
              await show(0);
            },
          ),
          tour.fetched && tour.denied !== undefined ? tourNext(5) : null,
        ),
      ),
    );
  } else {
    body.push(
      card(
        t("Review a skill before you trust it", "راجع المهارة قبل أن تثق بها"),
        {
          tone: tour.review ? "alert" : "",
          sub: t(
            "tidy-notes is a deliberately unsafe test skill. Kinlink seals it in quarantine and flags what it finds. Nothing is installed.",
            [
              ltr("tidy-notes"),
              " مهارة تجريبية غير آمنة عمدًا. يحجزها Kinlink في الحجر ويعلّم ما يجده فيها، ولا يُثبَّت شيء.",
            ],
          ),
        },
        tour.review
          ? el(
              "div",
              hint(
                t(
                  "This text would direct an AI agent that can run commands. Flags are hints, not proof of safety: read every line.",
                  "هذا النص سيوجّه وكيلًا ذكيًا يستطيع تشغيل الأوامر. العلامات تلميحات لا ضمانات، فاقرأ كل سطر.",
                ),
                "",
              ),
              reviewLines(tour.review.review),
              help(
                t(
                  "Quarantined and sealed on this PC. Not installed anywhere, and removed when the tour ends.",
                  "محجوزة ومشفّرة على هذا الجهاز، وغير مثبّتة في أي مكان، وتُحذف عند انتهاء الجولة.",
                ),
              ),
            )
          : null,
        actions(
          tour.review
            ? primary(t("Finish the tour", "أنهِ الجولة"), async () => {
                await rpc("practice", "end");
                await rpc("tour", "done");
                tour = { step: 0, state: "done" };
                await show(0);
                say(t("Tour finished. The practice friend is gone.", "انتهت الجولة وحُذف الصديق التجريبي."));
              })
            : primary(
                t("Review tidy-notes", ["راجع ", ltr("tidy-notes")]),
                async () => {
                  tour.review = await rpc("adopt", alias, "tidy-notes");
                  await show(0);
                },
                TE.ping,
              ),
        ),
      ),
    );
  }
  return cls(
    el(
      "div",
      tourProgress(tour.step - 1),
      ...body,
      cls(el("div", tourSkip()), "tour-skip"),
    ),
    "tour",
  );
}

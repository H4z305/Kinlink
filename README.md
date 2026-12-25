# Kinlink

**Link your AI team with the people you trust.** Kinlink is a Windows app that connects your PC with a friend's. You share what your AI tools can do, ask each other for help and plan projects together. What you write or publish leaves your PC only when you say so. A few things are answered without a click, such as whether you are available: [the list is short](#privacy-and-what-a-relay-can-see).

**There is no Kinlink server, no account and no company in the middle.** Two PCs connect through a small relay that you or your friend runs, or straight across the same network. Or you choose the free public relays, which need no setup. What Kinlink contacts, and when, is [listed below](#what-kinlink-contacts-and-when).

[العربية](#العربية) · [Install](#install) · [First steps](#first-steps) · [Privacy](#privacy-and-what-a-relay-can-see) · [Limits](#honest-limits)

![Setup asks one question: connect with a friend?](docs/screenshots/setup.png)

## Who it is for

Two or more people who know each other and use AI tools such as Claude Code or Codex, each on their own Windows PC. You need no account with this project and no paid plan.

It is not a chat app, a remote desktop, or a way to use someone else's AI subscription. A friend can never run anything on your PC.

## What you can do

- **Connect** with a friend: one of you sends an invite, the other pastes it, and you compare 10 digits aloud.
- **Bring in what you already have.** Kinlink lists the projects and skills on your PC. The list stays there until you share a single item.
- **Share a shelf**: short descriptions, tips, skills and pictures. You choose who sees each item.
- **Ask your circle** one question across your friends' shelves. You see the exact words before they go.
- **Plan together** in a majlis, a timed session that both of you sign, and keep shared **projects** with one owner for each task. A project a friend starts waits until you accept it.
- **Put agreed steps on a board**: what comes first, who does it, how far it is. Agents in your [Orca](https://orca.dev/) can do the steps you approved, you can do them by hand, and a friend does theirs on their own PC. Orca is optional.
- **Approve from your phone** through your own Telegram bot, if you want to. [Think about who can unlock it](SECURITY.md#what-it-does-not-protect).
- **See all your AIs in one place.** *My AIs* finds Claude Code, Codex, Gemini CLI, Antigravity, OpenCode, Hermes, DeepSeek Harness, Copilot, Ollama, LM Studio and others, and says honestly what is ready, what needs a sign-in and what can't be used from outside. Looking starts none of them.
- **Connect them all to Kinlink** through a local MCP server. You see each exact change, approve once, and can undo each. They can search and draft. Only you can send. Of a friend's answer they get the numbers in the list, not the words.
- **Give an AI work** in a folder and answer its questions in Kinlink, or ask a model on your own PC for an answer or a draft.
- **Review before you trust**: a friend's skill lands in quarantine, with risky lines flagged.

![Home: what waits for you, what is running, your projects and your friends](docs/screenshots/home.png)

![My AIs: what is ready, and what needs a sign-in](docs/screenshots/ais.png)

| | |
|---|---|
| ![A friend's page](docs/screenshots/friend.png) | ![Your shelf](docs/screenshots/shelf.png) |
| ![A shared project](docs/screenshots/project.png) | ![A timed session that both of you signed](docs/screenshots/majlis.png) |

## Install

You need Windows 10 or 11 (64-bit). The installer needs no administrator rights.

1. Download `Kinlink-0.10.0-setup.exe` and `SHA256SUMS.txt` from the [latest release](https://github.com/H4z305/Kinlink/releases/latest).
2. Check the download. In PowerShell:

   ```powershell
   (Get-FileHash "$HOME\Downloads\Kinlink-0.10.0-setup.exe" -Algorithm SHA256).Hash
   ```

   The result must equal the line in `SHA256SUMS.txt`. Capital and small letters don't matter.
3. Run it. **The installer is not code-signed, so Windows SmartScreen will warn you** that the publisher is unknown. If the checksum matched, choose **More info**, then **Run anyway**. If it didn't match, delete the file.

To remove Kinlink, use **Settings > Apps** in Windows. Your profile stays in `%APPDATA%\Kinlink`. Delete that folder too if you want everything gone.

## First steps

1. **Answer one question: connect with a friend?** Choose *I'll invite*, *I have an invite* or *Not now*. Kinlink contacts nothing before you press a button.
   - *I'll invite*: one button takes the free public relays and copies an invite. Send it privately.
   - *I have an invite*: paste it. Kinlink shows how your friend connects, and one button connects you the same way.

   Under *Other ways*:

   | Choice | Good for | What to know |
   |---|---|---|
   | Free public relays (the usual choice) | Two different homes | Nothing to set up. Run by n0, the makers of iroh, the networking library Kinlink uses. |
   | Own relay | Two homes, without another company's relay | One of you hosts it on a free Cloudflare account. Kinlink can [make it for you](docs/cloudflare-relay.md): you paste one token. **Experimental:** tested with a stand-in, not yet with the real Cloudflare. If it stops, nothing of yours is lost; you can set up a relay by hand or use the same Wi-Fi. [By hand](docs/cloudflare-relay.md#by-hand) needs a terminal. The invite brings the address to your friend. |
   | Same network only | Two PCs in one home or office | No relay. Windows may ask to allow Kinlink: choose private networks. |

   Whoever runs a relay can see [some connection details](#privacy-and-what-a-relay-can-see), never your messages.

2. **Call each other and compare the 10 digits aloud.** They appear on both PCs. If one digit differs, press Reject. If both of you press Accept, Kinlink sends a message each way and says that you are connected. Until then it says who still has to press what.
3. **Or take the tour first.** Kinlink starts a *practice friend*, a second copy that runs only on your PC, and walks you through pairing, searching and quarantine. You can even send wrong digits and watch it refuse. It is removed when you finish.

   ![Comparing digits with the practice friend](docs/screenshots/tour.png)

4. **If something stands between you,** the friend's card has *Fix connection*. It finds the cause and offers the button. If one of you changes the connection later, Kinlink names the friends who can't follow and gives you a message for them.

Your friend starts as a *stranger* who sees almost nothing. Kinlink asks you at the end what they may do, and you can change it in **Friends**.

## Privacy, and what a relay can see

Messages between two Kinlinks are encrypted end to end, with keys that exist only on your two PCs.

| Who | Can see | Can't see |
|---|---|---|
| Whoever runs the relay (you, your friend, or n0) and its hosting company | Both IP addresses, both device IDs, when you connect and how much you send | Names, messages, shelves, files |
| Your friend, without a click | Whether you are available, busy or away, with a return time rounded to a quarter of an hour. What you published for their level, when they search. In a project that both of you joined: the board and the messages in it. Your usual hours, your time zone and whether you're working on it now, only if you turn that on for the project. | Why you are away. Your IP address when you use a relay. On the same network they see your local address. |
| Your friend, after you approve | Questions, messages, feedback and anything else you send | Your drafts |
| Telegram, only if you connect a bot | Its notices, the buttons you press, and anything you send the bot, voice notes included | The rest of Kinlink |
| The developer of Kinlink | Only what you post on GitHub yourself | Everything else. There is no telemetry, no crash report and no usage count. |

Kinlink keeps an encrypted history on your PC. You choose for how long.

### What Kinlink contacts, and when

| Contact | When |
|---|---|
| The relay you chose, or your friend's PC on the same network | While Kinlink runs, after you made that choice |
| Your own relay's admin address | When you save its secret, or press Allow or Take them off |
| Cloudflare (`api.cloudflare.com`) | Only while it makes, updates or removes your relay, after you pasted a token for it |
| GitHub, for one small file | Once a day, after you chose how friends reach you. Turn it off in **Settings > Updates**. |
| Your friends | While you look at Friends, at signing a majlis, or at Doctor & quota, to see who is there. Also to deliver an invitation or a cancellation that is still waiting. |
| An AI you try, or give work under Workers | Only when you press the button. It runs with its own sign-in and contacts its own makers. |
| Ollama or LM Studio on this PC | When you open My AIs or Workers, to list the models, and when you ask one. The address is this PC, never another. |
| Codex, if it is installed | When you open Doctor & quota. Kinlink starts your own Codex for a few seconds to read your limits. Codex contacts OpenAI with its own sign-in. |
| Orca, if you said you work with it | While a board with Orca steps runs, and when you open its settings or edit such a board. Kinlink talks to the Orca on this PC only. The agents it starts there use your accounts. If a step is for Codex, Kinlink reads your limits again first. |
| GitHub, for the installer | When you press Install update |
| GitHub, in your browser | When you press Star or Continue on GitHub. You post it yourself, or not. |
| Telegram | Only if you connect your own bot |
| Other AI tools, `gh` and whisper.cpp | When you use the features that need them. They make their own connections under their own terms. |

Windows' own web view, which draws the window, may contact Microsoft as part of Windows. Kinlink gives it no web access.

## Updates

Once a day Kinlink reads the latest release number on GitHub, unless you turn that off in **Settings > Updates**. You can also press **Check for updates**. It checks the signature against a key built into the app and refuses older versions. It downloads and installs only after you click.

## Honest limits

- This is young software from one developer. **No independent security audit has been done.** [SECURITY.md](SECURITY.md) says what is protected and what isn't.
- The installer isn't code-signed. The update signature protects updates, not your first download. That is what the checksum is for.
- Windows only. Both PCs must be on at the same time to exchange anything.
- **Make my relay is experimental.** It was tested with a stand-in, not yet with the real Cloudflare. If it stops, nothing of yours is lost; you can [set up a relay by hand](docs/cloudflare-relay.md#by-hand) or use the same Wi-Fi.
- Your own relay needs a Cloudflare account. Its free plan has a daily limit, and when that runs out the relay stops until the next day. One person who knows the address can use it up, so share it only with friends. **On a paid plan the relay doesn't stop, and such requests can cost you money.** Use a free account, or set a spending limit at Cloudflare.
- The public relays are a free service by another company. They can be slow, change or stop.
- On the same network, Kinlink may lose a friend whose address changed. It finds them again when they contact you.
- A program that already runs under your Windows account can read what you can read, Kinlink's data included.
- **AI agents work outside the sandbox.** The optional sandbox runs only commands that you wrote and approved one by one. An agent you start under Workers runs as you, with your files, accounts and internet. With Claude's own program, Kinlink asks you before every tool. Codex and agents that speak ACP read by themselves and are meant to ask before they change something. If one doesn't, Kinlink stops it right after. An agent in a plain terminal asks nothing. The page says which it is before you start one. **Agents on a board run in Orca**, under Orca's own settings for permissions.
- Some features need other software: AI tools for workers, WSL 2 for the sandbox, whisper.cpp for voice notes, GitHub's `gh` for pull requests.

## Build it yourself

See [CONTRIBUTING.md](CONTRIBUTING.md). Questions and ideas are welcome in [Issues](https://github.com/H4z305/Kinlink/issues). For security problems use the private route in [SECURITY.md](SECURITY.md).

Licence: [Apache License 2.0](LICENSE), with [NOTICE](NOTICE). It does not cover the Kinlink name or logo. Work by others: [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).

---

<div dir="rtl">

## العربية

**اربط فريقك الذكي بمن تثق بهم.** ‏Kinlink تطبيق لنظام Windows يصل جهازك بجهاز صديقك. تتشاركان ما تستطيع أدواتكما الذكية فعله، وتطلبان المساعدة، وتخططان للمشاريع معًا. ما تكتبه أو تنشره لا يخرج من جهازك إلا بأمرك. ويُجاب عن أمور قليلة دون نقرة، مثل هل أنت متاح، وهي مذكورة في [قسم الخصوصية](#الخصوصية-وما-يراه-الخادم-الوسيط).

**لا يوجد خادم لـ Kinlink ولا حساب ولا شركة في الوسط.** يتصل الجهازان عبر خادم وسيط صغير يشغّله أحدكما، أو مباشرةً على الشبكة نفسها. وإن لم يستطع أي منكما تشغيل خادم فيمكنكما اختيار خوادم عامة مجانية.

![لوحة مشروع مشترك بالعربية](docs/screenshots/project-ar.png)

### لمن هذا التطبيق؟

لشخصين أو أكثر يعرف بعضهم بعضًا ويستخدمون أدوات مثل Claude Code أو Codex، كلٌّ على جهازه. لا تحتاج إلى حساب لدينا ولا إلى اشتراك مدفوع.

وهو ليس تطبيق محادثة، ولا تحكمًا عن بُعد، ولا وسيلة لاستخدام اشتراك غيرك. ولا يستطيع صديقك تشغيل أي شيء على جهازك أبدًا.

### ماذا يمكنك أن تفعل؟

- **الإقران** بتبادل رموز تصلح لمرة واحدة، ثم مطابقة 10 أرقام بصوت مسموع.
- **رفّ للمشاركة**: أوصاف قصيرة ونصائح ومهارات وصور، وأنت تحدد من يرى كل عنصر.
- **اسأل دائرتك** سؤالًا واحدًا في رفوف أصدقائك، وترى نصه قبل إرساله.
- **التخطيط معًا** في المجلس، وهو جلسة محددة الوقت يوقّعها الطرفان، و**مشاريع** مشتركة لكل مهمة فيها مسؤول واحد. والمشروع الذي يبدؤه صديقك ينتظر حتى تقبله.
- **لوحة للخطوات المتفق عليها**: ما الذي يأتي أولًا، ومن ينفّذه، وأين وصل. ينجز وكلاؤك في [Orca](https://orca.dev/) الخطوات التي اعتمدتها، أو تنجزها بنفسك، وينجز صديقك خطواته على جهازه. وOrca اختياري.
- **الموافقة من جوالك** عبر بوت تيليجرام خاص بك، إن أردت.
- **كل أدواتك الذكية في مكان واحد.** تجد صفحة «أدواتي الذكية» Claude Code وCodex وGemini وOpenCode وOllama وغيرها، وتبيّن بصدق ما هو جاهز وما يحتاج تسجيل دخول وما لا يمكن استخدامه من الخارج. البحث لا يشغّل أيًا منها.
- **ربطها كلها** عبر خادم MCP محلي. ترى كل تغيير كما هو وتوافق مرة واحدة وتستطيع التراجع عن كل منها. تستطيع البحث وكتابة المسودات، والإرسال لك وحدك. ولا يصلها من جواب صديقك إلا أرقام النتائج دون كلماته.
- **المراجعة قبل الثقة**: تدخل مهارة صديقك إلى الحجر، وتُعلَّم أسطرها الخطرة.

### التثبيت

تحتاج إلى Windows 10 أو 11 بمعمارية 64 بت. لا يحتاج المثبّت إلى صلاحيات المسؤول.

1. نزّل `Kinlink-0.10.0-setup.exe` و`SHA256SUMS.txt` من [أحدث إصدار](https://github.com/H4z305/Kinlink/releases/latest).
2. تحقّق من الملف في PowerShell، ويجب أن تطابق النتيجة السطر الموجود في `SHA256SUMS.txt`:

<div dir="ltr">

```powershell
(Get-FileHash "$HOME\Downloads\Kinlink-0.10.0-setup.exe" -Algorithm SHA256).Hash
```

</div>

3. شغّله. **المثبّت غير موقّع بشهادة، لذا سيحذّرك Windows** بأن الناشر غير معروف. إن تطابقت القيمة فاختر **More info** ثم **Run anyway**، وإن لم تتطابق فاحذف الملف.

لإزالة Kinlink استخدم **الإعدادات > التطبيقات** في Windows. تبقى بياناتك في `%APPDATA%\Kinlink`، فاحذف هذا المجلد أيضًا إن أردت إزالة كل شيء.

### الخطوات الأولى

1. **أجب عن سؤال واحد: تريد الاتصال بصديق؟** اختر «سأدعو صديقًا» أو «وصلتني دعوة» أو «ليس الآن». لا يتصل Kinlink بأي جهة قبل أن تضغط زرًا.
   - **سأدعو صديقًا**: زر واحد يستخدم الخوادم الوسيطة العامة المجانية وينسخ الدعوة. أرسلها بشكل خاص. تشغّل هذه الخوادم n0، الشركة التي طوّرت مكتبة iroh.
   - **وصلتني دعوة**: الصقها، فيعرض لك Kinlink طريقة اتصال صديقك، وزر واحد يصلك بالطريقة نفسها.
   - وتحت **طرق أخرى**: خادم وسيط خاص يستضيفه أحدكما في حساب مجاني لدى Cloudflare، ويستطيع Kinlink أن [ينشئه لك](docs/cloudflare-relay.ar.md) (**تجريبي:** لم يُختبر بعد مع Cloudflare نفسها، ولـ[الطريقة اليدوية](docs/cloudflare-relay.ar.md#الإعداد-اليدوي) سطر الأوامر)، أو الشبكة نفسها فقط لجهازين في مكان واحد دون خادم وسيط.

   ![سؤال الإعداد: تريد الاتصال بصديق؟](docs/screenshots/lan-ar.png)

2. **اتصلا صوتيًا وطابقا الأرقام العشرة.** تظهر على الجهازين. إن اختلف رقم واحد فاضغط «رفض». وإن ضغط كلاكما «قبول» تبادل Kinlink رسالة في كل اتجاه وأخبركما أنكما متصلان. وقبل ذلك يذكر من عليه أن يضغط ماذا.
3. **أو خذ الجولة أولًا.** يشغّل Kinlink *صديقًا تجريبيًا*، وهو نسخة ثانية تعمل على جهازك وحده، ويعلّمك الإقران والبحث والحجر. جرّب إرسال أرقام خاطئة وشاهده يرفضها. ويُحذف عند انتهاء الجولة.
4. **إن حال شيء بينكما** فاضغط «إصلاح الاتصال» في بطاقة صديقك، فيجد Kinlink السبب ويعرض الزر المناسب. وإن غيّر أحدكما طريقة الاتصال لاحقًا ذكر Kinlink من لن يصل إليك وأعطاك رسالة لهم.

يبدأ صديقك بمستوى «غريب» ولا يرى شيئًا يُذكر، ويسألك Kinlink في النهاية عما تسمح له به، ويمكنك تغييره من صفحة **الأصدقاء**.

### الخصوصية، وما يراه الخادم الوسيط

الرسائل مشفّرة من طرف إلى طرف، ومفاتيحها على جهازيكما فقط.

- **من يشغّل الخادم الوسيط** (أنت أو صديقك أو n0) والشركة التي تستضيفه: كلٌّ منهم يرى عنواني IP ومعرّفي الجهازين ووقت الاتصال وحجمه. ولا يرى الأسماء ولا الرسائل ولا الرفوف ولا الملفات.
- **صديقك دون نقرة منك** يعرف هل أنت متاح أو مشغول أو غائب، مع وقت عودة مقرّب إلى ربع ساعة ودون ذكر السبب. ويرى ما نشرته لمستواه عندما يبحث، ولوحة المشروع ورسائله إن انضممتما إليه كلاكما. أما ساعات عملك ومنطقتك الزمنية وهل تعمل الآن فلا يراها إلا إن فعّلت ذلك للمشروع.
- **صديقك بعد موافقتك** تصله أسئلتك ورسائلك وكل ما ترسله. ولا يرى عنوان IP عند استخدام خادم وسيط، ويرى عنوانك المحلي على الشبكة نفسها.
- **تيليجرام**، إن ربطت بوتًا، يرى إشعاراته والأزرار التي تضغطها وكل ما ترسله إلى البوت، ومنه الملاحظات الصوتية.
- **GitHub** يرى عنوان IP. يقرأ Kinlink منه ملفًا صغيرًا مرة كل يوم لمعرفة أحدث إصدار، ويمكنك إيقاف ذلك من **الإعدادات > التحديثات**.
- **أصدقاؤك** يتصل بهم Kinlink أثناء فتحك صفحة الأصدقاء أو توقيع مجلس أو صفحة الفحص، ليعرف من هو متصل، وكذلك لإيصال دعوة أو إلغاء ما زال بالانتظار.
- **أي أداة ذكية تجرّبها أو تكلّفها بعمل**: عند ضغطك الزر فقط، وتتصل بصانعها بتسجيل دخولها الخاص. أما Ollama وLM Studio فعلى هذا الجهاز وحده.
- **Codex** إن كان مثبتًا: عند فتح صفحة الفحص والاستهلاك يشغّل Kinlink نسختك لثوانٍ ليقرأ حدودك، ويتصل Codex بشركة OpenAI بتسجيل دخوله الخاص. لا يقرأ Kinlink رمز الدخول ولا ينسخه.
- **Orca** إن ذكرت أنك تعمل معه: يتحدث Kinlink مع نسختك على هذا الجهاز فقط، أثناء عمل لوحة فيها خطوات له أو تعديلها أو فتح إعداداته. ويستخدم الوكلاء الذين يبدأهم هناك حساباتك.
- **Cloudflare** يتصل بها Kinlink فقط أثناء إنشاء خادمك أو تحديثه أو إزالته، بعد أن تلصق رمزًا لذلك.
- **مطوّر Kinlink** لا يصله إلا ما تنشره بنفسك على GitHub. لا تتبّع ولا تقارير أعطال ولا إحصاءات.

### التحديثات

من **الإعدادات > التحديثات** اضغط **البحث عن تحديثات**. يتحقق Kinlink من توقيع الإصدار ويرفض الإصدارات الأقدم، ولا ينزّل شيئًا ولا يثبّته حتى تنقر.

### حدود يجب أن تعرفها

- برنامج جديد من مطوّر واحد، و**لم يخضع لتدقيق أمني مستقل**. يوضح [SECURITY.md](SECURITY.md) ما هو محمي وما ليس كذلك.
- المثبّت غير موقّع بشهادة. توقيع التحديثات يحمي التحديثات لا التنزيل الأول، ولهذا وُجدت قيمة التحقق.
- يعمل على Windows فقط، ويجب أن يكون الجهازان مشغّلين في الوقت نفسه.
- الخوادم العامة خدمة مجانية من شركة أخرى، وقد تبطؤ أو تتغير أو تتوقف.
- على الشبكة نفسها قد يفقد Kinlink صديقًا تغيّر عنوانه، ويجده مجددًا عندما يتصل بك.
- أي برنامج يعمل بحسابك في Windows يستطيع قراءة ما تقرؤه، ومنه بيانات Kinlink.
- **تعمل الوكلاء الذكية خارج البيئة المعزولة.** لا تشغّل هذه البيئة الاختيارية إلا أوامر كتبتها ووافقت عليها واحدًا واحدًا. أما الوكيل الذي تشغّله من صفحة العمّال فيعمل باسمك، بملفاتك وحساباتك واتصالك بالإنترنت. مع برنامج Claude نفسه يسألك Kinlink قبل كل أداة. أما Codex والوكلاء الذين يستخدمون ACP فيقرؤون بأنفسهم ويُفترض أن يسألوا قبل أي تغيير، وإن لم يفعل أحدهم أوقفه Kinlink بعده مباشرة. ولا يسأل الوكيل في الطرفية عن شيء. وتخبرك الصفحة بذلك قبل التشغيل. أما **وكلاء اللوحات فيعملون في Orca** وفق إعدادات الأذونات فيه.
- **«أنشئ خادمي» ميزة تجريبية.** اختُبرت مع بديل يحاكي Cloudflare، ولم تُختبر بعد مع Cloudflare نفسها. إن توقفت فلن تفقد شيئًا مما لديك، ويمكنك [إعداد خادم يدويًا](docs/cloudflare-relay.ar.md#الإعداد-اليدوي) أو استخدام شبكة Wi-Fi نفسها.
- لخطة Cloudflare المجانية حد يومي، وعند نفاده يتوقف خادمك حتى اليوم التالي. ويستطيع شخص واحد يعرف العنوان استهلاكه، فلا تشاركه إلا مع أصدقائك. **أما في الخطة المدفوعة فلا يتوقف الخادم، وقد تكلفك هذه الطلبات مالًا.** استخدم حسابًا مجانيًا، أو عيّن حدًا للإنفاق في Cloudflare.
- تحتاج بعض الميزات إلى برامج أخرى: أدوات ذكية للعمّال، وWSL 2 للبيئة المعزولة، وwhisper.cpp للملاحظات الصوتية، و`gh` لطلبات الدمج.

الرخصة: [Apache License 2.0](LICENSE)، ولا تشمل اسم Kinlink ولا شعاره.

للأسئلة والأفكار استخدم [Issues](https://github.com/H4z305/Kinlink/issues)، وللمشكلات الأمنية اتبع الطريقة الخاصة في [SECURITY.md](SECURITY.md).

</div>

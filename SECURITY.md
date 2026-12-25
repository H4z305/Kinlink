# Security

## Report a problem privately

Please don't open a public issue. On the [Security page](https://github.com/H4z305/Kinlink/security) choose **Report a vulnerability**. Only the maintainer sees it. Say which version you use, what an attacker needs, and how to reproduce it with test profiles.

This is a one-person project: expect a first answer within about a week. There is no bug bounty. Please test only on your own PCs, never against another person's Kinlink or a relay you don't run.

Only the latest release gets fixes.

## What Kinlink protects

- **Who you talk to.** Each PC has its own key. Pairing swaps one-time codes, then both people compare 10 digits aloud. Someone who changes the codes on the way ends up with different digits. From 0.9.0 the friend's Kinlink brings its code to yours by itself, but only while your invite is open, only once, and the digits still decide.
- **What you say.** Traffic between two Kinlinks is encrypted end to end (QUIC with TLS 1.3, through the iroh library). A relay passes it on without being able to read it.
- **What a friend can do.** A friend can ping you, search what you published for their level, and ask. A trusted friend can invite you to a project, which does nothing until you accept. They can't run anything, change a setting or raise their own trust. They can ask you to trust them, and you decide. When your PC refuses a paired friend, it may tell them one of a few fixed reasons, such as "not trusted yet" or "clocks too far apart". Strangers get no answer.
- **What your AI tools can do.** They get a local MCP server that can search and draft. Sending needs your approval. They have no approve or trust command, and of a friend's answer they get only whose it is, how far you trust them and its number in the list.
- **What a worker may do, with Claude's own program.** Kinlink asks you before every tool, also before reading a file. Your own Claude settings, hooks and MCP servers are left out for this. Kinlink stops a run in which a tool was used unasked. Codex runs in its own read-only sandbox and asks for anything beyond. Other agents that speak ACP are told to ask, and are stopped when they change something without a question.
- **What changes in your AIs' settings.** Only what *Connect all* showed you, word for word, after your yes. It adds one entry named `kinlink`. Undo removes only an entry that starts this Kinlink with this profile.
- **The list of your projects.** It is made only when you ask, encrypted in your profile, and seen by nobody else: no friend, no AI tool, no log, no report. Kinlink skips hidden folders, places of passwords and keys, browser profiles, mail, links and files that are only in the cloud. It reads the title and first line of a README or SKILL.md. You share one item at a time, after seeing exactly what friends will see.
- **A project you get from a friend.** You see the address and choose the folder. Kinlink runs Git without hooks, filters, submodules or your sign-ins, and starts nothing from it.
- **What reaches an agent in Orca.** Only a board you approved, and only the text you saw, to the letter. A friend's words can fill a draft, never more. When a friend says their step is done, yours still waits for your click. Kinlink stops only workers it started itself. It never uses, shows or passes on an Orca pairing code, and never shares a terminal.
- **Your AI accounts.** To show how much of your allowance is used, Kinlink starts your own Codex for a few seconds, and reads along in Claude Code's status line if you turn that on. It never reads, copies or sends a sign-in, keeps only percentages and times, and never tells a friend.
- **Your keys and the content of your history.** They are encrypted for your Windows account (DPAPI). What stays readable to someone who has your disk is listed below.
- **Updates.** A release must carry a valid signature from the key built into the app, be newer than any version seen before, and match its signed checksum.
- **Things that arrive.** Pictures are rebuilt before you see them, PDFs are never opened, and a friend's skill stays in quarantine until you have read it. Messages that are nested too deeply are refused before they are read.

## What it does not protect

- **A PC that is already compromised.** A program under your Windows account can read what you can read.
- **Who and when, from someone who has your disk or a backup.** The history file shows friends' device IDs, and the time and size of each record, without a key. Your settings are plain files too: the relay's address, the place for prayer times, quiet hours, the calendar's path and your Telegram user ID.
- **An unlocked phone, or your Telegram account,** if you connected a bot. Whoever has it can approve waiting requests and send feedback up to your daily limit, answer a friend who pinged you, change your status and post your invite card. They can't change trust, pair, install or read your history. With a daily limit of 0 the phone approves nothing and sends nothing but your status.
- **When you are away.** Friends aren't told why. Someone whose Kinlink asks all day could still recognise prayer times, and from them roughly where you are.
- **What an agent does as a worker,** other than Claude's own program. It reads what it wants, it decides when to ask, and Kinlink knows only what it reports. When Kinlink stops one that didn't ask, that one action has already happened. AI agents don't run inside the sandbox.
- **What an agent does in Orca.** It runs as you, in the workspace you chose, under Orca's own permission settings. Steps that run at the same time share that folder.
- **Your first download.** The installer isn't code-signed. Compare the checksum.
- **Who you talk to, from the relay's operator.** They see both IP addresses, both device IDs, times and amounts.
- **Your local address, from a friend** when you choose *Same network only*. That choice also makes Kinlink listen on your local network. It answers only private addresses and drops anyone you haven't paired with.
- **Something you already sent.** Revoking a friend can't take it back.
- **Skipped digits.** If you accept without comparing them aloud, pairing proves nothing.
- **An AI tool that a reviewed skill misleads.** The flags are hints, not proof.

No independent audit has been done. The full reasoning, with limits and known risks, is in [docs/threat-model.md](docs/threat-model.md).

## Before you use your own relay

Whoever hosts it, and the company it runs on, sees the same connection details as any other operator. Anyone who knows the address can use up the free plan's daily limit, which stops the relay until the next day. On a paid Cloudflare plan it doesn't stop, and their requests can cost the host money: use a free account, or set a spending limit there. A flood from many networks at once can keep devices out. None of them can read anything or get in. An invite can name a relay. Kinlink shows the address, warns if it points into a private network, and asks before it uses it. Accept only one your friend told you about. If you then reject the friend, or the pairing fails in any other way, your earlier choice comes back.

*Make my relay* needs a Cloudflare token that can change every Worker in your account. Kinlink uses it for that one job, never saves it, and touches only the relay it made itself. Delete the token at Cloudflare afterwards, also when it didn't work: Kinlink offers the link both times. This feature is experimental: it was tested with a stand-in, not yet with the real Cloudflare.

Don't change your `workers.dev` name while you host a relay. If someone else took the old name, Kinlink would send them your relay's admin secret with the next **Allow**. They still couldn't read messages, but they could take your relay's place.

If you host one, its admin secret is encrypted on your PC, tied to that one address, and sent nowhere else. Adding or removing someone is always your click in the window. A friend, an AI tool or another program can't do it.

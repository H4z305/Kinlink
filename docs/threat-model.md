# Threat model

What Kinlink defends, against whom, and what is left. These are the maintainer's own reasons and tests. No independent review has been done.

**Worth protecting:** your identity key, credentials, private files, unsent drafts, shared work and the record of what you approved.

**Assumed hostile:** strangers, a friend whose PC was taken over, text written to mislead an AI, a curious relay, a stolen phone, a malicious repository.

**Trusted:** Windows, your own account on it, and the Kinlink window. Malware under your account, or an administrator, can defeat local protection.

## Pairing

The inviter commits to a random value inside the invite and reveals it only after the friend has answered. Both PCs then compute 10 digits from both identities, that value and the friend's own random value. Someone in the middle has to choose before they can know the digits, so a guess succeeds once in 10,000,000,000. Codes work once and expire in 10 minutes at most. A failed comparison ends the exchange. If the owner had approved the friend's way of connecting for it, their earlier choice comes back: after Reject, wrong digits, a bad receipt, the time limit, a new invite or a crash. Comparing by voice is the owner's part and can't be enforced.

An invite also says how the inviter connects. That part is not covered by the digits, because it decides only *how* a PC is looked for, never *who* it is: every connection must prove the pinned identity. So a changed invite can make a friend unreachable, or name another relay. Kinlink accepts only HTTPS addresses without credentials (or plain HTTP inside a private network), shows the address and asks first. For *Same network only* it accepts only private IPv4 addresses.

From 0.9.0 the friend's Kinlink can bring its answer to the inviter over the connection and take the receipt back (`src/knock.rs`). The codes, the commitment and the digits are the same. The inviter answers only while an invite is open, only the holder of that invite, only if the connection proves the identity named in the answer, and once. Everyone else gets silence, and tries are limited. Whoever uses an invite first gets the one answer, as before: their digits don't match the friend's. Anyone who knows a device ID can see that it runs 0.9.0 or newer. The time to compare is 5 minutes, up from 90 seconds. It gives no second guess, because the digits belong to one exchange.

A pairing counts as finished once a message went each way. One that never got that far can be done again, or given up without blocking the other PC. A friend the owner unpaired after that stays blocked.

### Changing the connection later

A code that asks a friend to follow holds the way of connecting and a time, signed with the sender's identity. Only a paired friend's code from the last 30 days is accepted. It names nobody, but whoever sees it learns the address of an own relay. It shows what would change and which friends would be lost, and nothing happens without a click. Someone who has a friend's old code can only offer that old choice again.

## How friends reach each other

| Choice | Listens | Contacts | Seen by others |
|---|---|---|---|
| Not chosen | this PC only (127.0.0.1) | nothing | nothing |
| Free public relays | nothing directly | n0's relays | the operator sees both IP addresses, both IDs, times and amounts |
| Own relay | nothing directly | that relay | the same, for whoever hosts it |
| Same network only | the local network, IPv4 | paired friends' addresses | anyone on that network can see that something listens |

With a relay, direct connections are switched off, so friends don't learn each other's public address. That costs speed. On the local network, a connection from any address that isn't private is dropped before it is answered, and anyone not paired is disconnected before a single request is read. A friend's new address is learned only from a connection that proved their identity. Kinlink opens no router ports and announces nothing on the network.

## Hosting a relay

The host's admin secret can add and remove devices on their relay. Kinlink tests it once, stores it with DPAPI together with the address it was tested on, and sends it only there, over HTTPS, without following redirects. It is not shown again, not logged, and not part of any export. Only the window can use it. A friend can be allowed only after the digits were compared, and the click is the owner's. Removing a friend offers to take them off.

The address of a relay is no secret, so strangers can knock. A connection that hasn't proved a device on the list gets 10 seconds, 4 places for each address, 16 for each IPv6 block and 64 in all. One address is one IPv4 address or an IPv6 /64, and one block is a /48, because many providers give one customer a whole /48. A new connection takes the place of the oldest from the address or block that holds most, so silent connections from a few of them keep nobody out. A flood from very many networks still can. So can someone who shares the device's own address or block.

Every request counts at Cloudflare, also a refused one. On the free plan, one person who knows the address can use up the daily limit, and the relay stops until the next day. On a paid plan it doesn't stop, and the requests can cost the host money. Kinlink can't prevent either. The guide, the README and the first card say so.

The relay's address contains the host's `workers.dev` name. If the host changes that name and someone else can take the old one, they receive the admin secret with the next **Allow**, because Kinlink knows a relay by its address. The guide warns about it.

A relay can lie: it can refuse, delay or drop traffic, or claim to have changed its list. It can't read or change messages, or pretend to be a friend. An invite can name any HTTPS address, so the guest sees it and approves it once. An address inside a private network gets a clear warning. A public name that secretly leads into a private network is not detected; Kinlink would only try to open a relay connection there.

## Making a relay

With *Make my relay*, Kinlink works in the owner's Cloudflare account, using a token they create for it.

**The token.** It could change every Worker in that account, so it is the most dangerous thing Kinlink ever holds. The page gives it to Rust in one call and clears the field. Rust keeps it inside the one running job, never in the profile, a log, an error, the history or the local pipe, and overwrites its own copy when the job ends. A question about which account to use waits at most three minutes. Copies that the web view and the HTTP library make for a moment are freed, but Kinlink can't overwrite those. The token works until the owner deletes it at Cloudflare, so Kinlink offers that after success and after every stop in which a token was used. A Global API Key is recognised and never sent. If the token could also read other tokens or stored data, Kinlink says so. It doesn't notice every extra permission.

**Where it goes.** Only to `api.cloudflare.com`, over HTTPS, without a proxy or redirects, and only after the click. The addresses for the browser are constants. Account IDs and the `workers.dev` name in Cloudflare's answers must fit a strict pattern, so an answer can't send the admin secret to another host. Cloudflare's own words are never shown, only its error number.

**Only our own Worker.** Before anything is created, Kinlink stores a random name and a random mark with DPAPI, and puts the mark on the Worker as a tag. It replaces or deletes a Worker only if the name, the mark and, once known, Cloudflare's permanent ID all fit. Otherwise it stops. If Cloudflare's list doesn't name the Worker, that is no proof that it is gone: Kinlink then removes nothing and keeps what it knows until the owner has looked. If a token works for several accounts, the owner chooses, with the start of each account's ID beside its name, because names can be the same. Cloudflare has no "only if absent" for uploads. Between the check and the upload, someone with access to the account could create a Worker with that same random name, and it would be replaced.

**What is created.** One Worker with its storage, without request logs and without extra preview addresses, and a `workers.dev` name if the account has none. The admin secret is 32 random bytes, made on the PC. The relay's program ships inside Kinlink, so the update signature covers it.

## What a friend can do

Everyone starts as a stranger. Only the owner raises trust, in the window.

| | Stranger | Friend | Trusted |
|---|---|---|---|
| Ping, availability | limited | limited | limited |
| Shelf | public descriptions | also items for friends | also items for trusted friends |
| Timed joint session | no | no | after both sign |
| Shared project | no | no | can invite; it opens when the owner accepts, and a plan needs both signatures |
| Run something, change a setting | never | never | never |

Each friend gets 4 connections at a time, 120 new ones, 6 pings and 120 requests a minute, frames of 64 KiB, and a share of the history. A friend who uses up that share is paused until the owner looks. Strangers share one small part of the history, and while there is room, their knocks push out neither the owner's record nor a friend's. Once the whole database is full, making room for any record can delete friends' oldest ones, and the owner's go last.

**Projects.** Each friend can have 4 invitations waiting, 16 open projects, 3 MiB of entries they wrote, and 4,095 such entries in one project. All friends together can use 12 MiB. After that each still gets 256 KiB. The owner's own entries are never counted against a friend's share or refused because of it, so the owner can write in, archive and delete a project however much a friend has sent. The owner has 4,095 entries of their own in each project, and one more to archive it. The board itself is shared: both together have 96 tasks, 64 ideas and 256 recaps. An invitation tells the friend nothing, holds at most 64 entries and can be declined for good. Project messages get 4 seconds of work a minute for each friend, because everything else waits meanwhile. Unpairing deletes invitations and closes projects. The owner's copy stays readable unless they choose to delete it.

**What a friend learns without a click:** whether the owner is available, busy or away, and a return time rounded up to a quarter of an hour. Someone who asks all day could still recognise prayer times from when it changes, and from them roughly the region. In an accepted project: the board, and whether the owner is available. The usual hours, the time zone and "working now" are sent only for a project where the owner turned that on.

**What a refusal says.** From 0.7.1 a paired friend may hear one of these when this PC refuses them, as a number and nothing more: you aren't trusted, our clocks are too far apart, a session is already open, the text can't be used, or you are paused. Anything else is "something else", also a declined request or a busy PC. They can also ask whether they are set to Trusted, and get a plain yes or no. A stranger, and a friend who was unpaired, gets the same silent hang-up as before, whatever the cause. From that silence a former friend can work out that they were unpaired. Before pairing is checked, the handshake shows anyone who knows the device ID whether this is from before 0.7.1, from before 0.8.0, or newer.

**Working with Orca.** If the owner turns it on, friends on the level Friend or Trusted hear that they work with Orca, and which kinds of agents, from a fixed list of names (`src/ais.rs`). Nothing else about Orca leaves this PC: no names of the owner's own agents, no folders, projects, counts or usage. It is off until then, a stranger never hears it, and it is sent only to a Kinlink from 0.8.0 on. What a friend says is cut down to the same names.

**Asking to be trusted** puts one question on the Friends page. Trust changes only by the owner's own click and a second confirmation. "Not now" keeps the question away for a day, and the friend isn't told.

**Clocks.** Two paired PCs may differ by 5 minutes, because home PCs often drift. The time in a message doesn't say who sent it; the pinned keys of the connection do. What the time limits is how long a copy could be used, so each message ID is remembered, on every connection, for as long as the message could still pass, and an invitation to a majlis is used up once. A replay therefore needs the friend's own key, and then it gains nothing over a new message.

**Reading what arrives.** All JSON from outside is read in one place, which refuses nesting deeper than 64 levels before a parser sees it. Without that, one small message from any paired friend could end the program, as it could up to version 0.6.1.

## Your projects and skills

The search runs only when the owner starts it, in folders they chose, for at most a minute. Whole drives, the whole user folder, system folders and places of keys can't be chosen. It follows no links or junctions and opens no file that is only in the cloud. It looks at names, and reads at most 2 KB of a README.md or SKILL.md, from which it keeps the title and first line. A line that looks like a secret or an email address is dropped. These words are untrusted and are shown as text. The list is encrypted in the profile, and only the window can ask for it. Another program of the same Windows user could search the folders itself.

The address of a project is read from its Git settings when the owner opens *Share*, never with a name or password in it. *Get this project* accepts HTTPS addresses of public hosts only and runs Git without the owner's settings, hooks, filters, submodules and sign-ins. What it brings is still a stranger's code: an editor or agent that opens the folder may run it.

From Orca, Kinlink takes names and folders, nothing agents wrote and no pairing code.

## Local programs and AI tools

Any program of the same Windows user can call Kinlink's local pipe. It offers a status, a count of waiting items, a summary without names unless the owner turned names on, one of a fixed list of pages to open, and the MCP requests. MCP can search and draft. A draft waits for the owner, up to 10 minutes. The pipe has no command to approve, trust or send. A caller's name is a label, not proof. What a friend answers is shown in the window. The AI tool gets the owner's name for that friend, their trust and the number in the list, never an item's ID or description.

## Usage of your own AI accounts

When the owner opens *Doctor & quota*, Kinlink starts the installed Codex as `codex app-server`, asks it for the account's limits and ends it, with everything it started, within 20 seconds. The same happens before a step on a board starts Codex, if the last reading is older than 10 minutes. Codex uses its own sign-in and its own connection. Kinlink never opens, copies or sends a sign-in of any provider. It looks for the program in the search path and in the folders its installers use, so a program planted there would be started, as it would be by the owner in a terminal.

Claude Code gives its limits only to its status line. If the owner agrees to the exact change shown, Kinlink puts its own small program in front of that one entry in Claude Code's settings. The program sees all that Claude Code tells its status line, such as the folder and the model. It passes that on unchanged to the owner's own command, and keeps only the percentages and reset times. Turning it off, or uninstalling, takes the entry out again.

On the disk are percentages, reset times and the time of reading. No request, reply or project ever carries them to a friend. A local AI tool can read them through MCP, as before.

## Workers

An agent that the owner starts as a worker runs as the owner: with their files, accounts and internet, outside the sandbox. The page says before the start what Kinlink can promise.

- **Claude's own program:** a question before every tool, reading included. Kinlink starts it without the owner's Claude settings, the folder's settings, hooks and other MCP servers, because each of them could let a tool run unasked. The sign-in stays, except one kept in those settings. Rules that an organisation installed on the PC still apply. Kinlink checks how Claude started and compares each tool result with the questions. If one is missing, it stops the run, but that one tool has run by then.
- **Codex:** through its own `app-server`, with a read-only sandbox and the approval policy `untrusted`. If Codex answers that other rules apply, for example of an organisation, nothing is sent. Every change to a file and every command beyond Codex's own list of harmless ones is a question. An MCP tool of the owner's Codex settings ends the run.
- **Agents that speak ACP** (Gemini CLI, Antigravity, OpenCode, Hermes, DeepSeek Harness, Copilot, and adapters): they decide when to ask. Kinlink passes the questions on. If the agent stands in a mode that works without asking, Kinlink switches it to its asking mode or stops. OpenCode, which allows everything by default, is started with a setting for this run that asks. If a tool call other than reading or searching finishes without a question, the run ends at once, but that one call has happened. An agent that lies about what it does can't be caught this way.
- **Terminals:** no promise. A terminal asks nothing here, and the page says so.
- **Local models** get words and give words. Kinlink speaks plain HTTP to 127.0.0.1 only, with a limit in time and size, and gives them no tools, files or folder.
- ***Try it*** sends one fixed question from an empty temporary folder, only on a click, and answers every wish for a tool with no.

## The list of AIs, and Kinlink as their tool

Looking for AIs reads file names on the search path and in the folders of installers, asks Orca for its list if the owner works with it, looks whether a sign-in file exists, and asks two local addresses for their models. It starts no program and opens no sign-in. The list, what the owner hid or added, and the result of the last try stay in `ais.json` in the profile. No friend, tile or MCP answer carries them.

*Connect all* shows each change to the letter and does exactly that after one approval, which covers a digest over all of them. Programs that have a command for it change their own settings. For the others Kinlink adds one entry to the file their makers document, checks that nothing else moved, and refuses a file it can't read as strict JSON. What counts as done is what stands there afterwards. An entry named `kinlink` that starts something else is never touched.

## Boards and Orca

Orca runs AI agents on this PC, as the owner. A board hands it steps.

- **What starts a worker:** the owner's approval of the whole board, by a digest over every word, the order, the agents, the workspace and the limit. The page shows the exact text first. If anything differs afterwards, nothing starts. Steps then start by themselves, in order, 2 at a time, 4 at most over all boards.
- **What a friend can do to it: nothing.** Words from a project or a majlis fill a draft, marked as a friend's, with hidden characters shown as codes. Later changes to the project never reach an approved board. When the friend marks their own step as done, a step that waits for it asks for the owner's click. A result they share is shown for reading. It gets into a step only when the owner puts it there and approves again.
- **What the friend learns:** the state of the owner's steps, as ordinary entries of the shared project: taken, in progress, stuck, done. A result only when the owner sends one, after seeing the text.
- **Orca's answers are outside input.** Kinlink runs Orca's command line with a limit in time and size, reads JSON through the one place for it, takes only the fields it knows, and checks each ID against its pattern. Text from Orca or a worker is shown as text.
- **Commands to Orca** carry no words of a step, a friend or a worker. Texts go through a temporary file that can't be changed while Orca reads it. None of Orca's environment variables are passed on, so a pairing code or another Orca in the environment never decides where a command goes, and every command names this PC's own Orca.
- **Kinlink's own terminal.** Orca answers only callers with a terminal, so Kinlink opens one, and Orca may type into it that mail has come. It runs a small program that throws away all input, and closes with it. A shell there would take a worker's words for commands.
- **Stopping:** only a worker that Kinlink started for that step, by its ID, after Orca has shown it in the board's own Run.
- **After a crash or a lost answer** Kinlink looks for the one worker it doesn't know in that Run. It never starts a step twice by itself.
- **Which agents have Kinlink as a tool** is changed by the agents' own commands, shown first. Only an entry that starts this Kinlink with this profile is ever removed.

What remains: an agent in Orca can do what the owner can. Its permission questions are Orca's. Another program of the same Windows user can call Orca as Kinlink does, and can change Kinlink's files.

## The phone

If the owner connects a Telegram bot, their account can do these things without the window: approve or deny a waiting request (ping, hop on, a shelf item already published for that friend), send feedback they typed, send a transcribed voice reply to a friend who is waiting for one, change their status, and post their invite card after approving it on the PC. Approvals, feedback and voice replies count toward one daily limit, 10 unless changed. With 0 it can only deny, change the status and answer a waiting friend with it. It can't pair, change trust, install, read the history or change settings. Someone with the unlocked phone, or with the Telegram account, can do the same. Telegram sees these messages.

## The practice friend

The tour runs a second Kinlink inside the same process, with a throwaway identity and demo text. It listens on 127.0.0.1 only. The owner's profile never raises its trust, can only dial it, and leaves it out of lists, counts, AI tools and ordinary questions. Its demo skill can be read but not installed. It is erased when the tour ends, and after a crash before Kinlink starts working again.

## Things that arrive

Text from friends is shown as text. Where the owner approves exact words, characters that show nothing or change how others look appear as codes: direction marks, zero-width characters, tag letters and blanks. In projects, the owner can't write such characters. A friend's entry may hold them, because version 0.6.1 allowed most of them and refusing a signed entry would stop the project, so the page and every AI prompt get their codes. Every picture is decoded and encoded again within size limits before the page gets it, whichever way it came. A text that only looks like a picture is dropped without being decoded. PDFs are only described. Skills and templates are sealed in quarantine, and suspicious lines are flagged. The flags are hints: an instruction can be dangerous without matching one.

In a majlis, commands run in an optional WSL 2 sandbox without network, Windows drives or personal settings. The owner writes each command and approves it. No AI agent runs in there. Anything leaving it needs a preview and a yes.

## What is on the disk

Keys, and the content of the history, projects and messages, are encrypted for the owner's Windows account. Someone with the disk or a backup, but not the sign-in, can still read which device IDs are friends, when each record was made and how large it is, and the settings: the relay's address, the place for prayer times, quiet hours, the calendar's path, the connection choice and the Telegram user ID.

## Updates

A manifest names one file, its size and SHA-256, and is signed with Ed25519. Kinlink checks the signature, refuses versions older than any it has verified, follows at most three redirects, all HTTPS, and checks the file before starting it. It looks once a day, unless the owner turned that off, and only after they chose how friends reach them. A public build asks only the address it was built with, whatever an earlier build left in the profile. GitHub then sees an IP address. It downloads nothing without a click. A stolen signing key would defeat this. So would replacing the first download, which only the published checksum covers.

## What is left

- People may skip the comparison, or trust the wrong friend.
- A relay learns who talks to whom and when.
- A stolen identity key works until friends revoke it.
- Many networks together can keep a relay busy. Anyone who knows its address can use up a daily limit, or cost its host money on a paid plan.
- Two friends were tested over a relay on one PC, not yet for long over two home networks.
- Boards were tested with a stand-in for Orca and one short run with a real one. A later Orca may answer differently. Kinlink then says so and starts nothing.
- *Make my relay* was tested with a stand-in, not yet with the real Cloudflare.
- On *Same network only* and on public relays, strangers can still knock. It costs this PC a little work each time.
- Image, font and database libraries can have bugs of their own.
- A skill the owner approved can still mislead a powerful AI tool.

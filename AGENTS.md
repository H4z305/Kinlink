# Guide for coding agents and new contributors

Kinlink is a Windows desktop app: a Rust core (`src/`), a Tauri window (`desktop/`) and plain JavaScript pages (`desktop/ui/`). Read [CONTRIBUTING.md](CONTRIBUTING.md) for the commands and rules, and [docs/threat-model.md](docs/threat-model.md) before touching anything a friend can reach.

## Map

| Path | What it holds |
|---|---|
| `src/lib.rs` | `State`, the local commands and the service loop |
| `src/pair.rs` | invites, responses, receipts and the 10 digits |
| `src/reach.rs` | how friends reach each other, and mismatches |
| `src/host.rs` | the owner's own relay: its secret, and who may use it. Window only |
| `src/host/make.rs`, `notifier/src/cloudflare.rs` | *Make my relay*: the job, and the few Cloudflare calls. The token never leaves them |
| `src/reason.rs`, `src/standing.rs` | why something with a friend failed, as a closed list, and who is there |
| `src/names.rs` | the owner's own names for friends |
| `src/usage.rs`, `src/quota.rs` | how much of the owner's AI allowance is used |
| `src/doctor.rs` | the health checks, each alone and with its own time limit |
| `src/wire.rs` | frames, limits, dialing and answering |
| `notifier/src/outside.rs` | the one way to read JSON |
| `src/hardening.rs` | a test for each finding of the security review of 0.7.0 |
| `src/practice.rs` | the practice friend of the first-friend tour |
| `src/shelf.rs`, `src/review.rs` | published items, trust, quarantine |
| `src/majlis.rs`, `src/project.rs` | timed sessions and shared projects |
| `src/board.rs`, `src/board/engine.rs` | boards: the rules, and the thread that runs approved ones |
| `src/board/orca.rs`, `src/board/link.rs` | the only way to Orca's command line; the owner's choices about Orca |
| `src/project/boards.rs` | what a shared project gives a board, and what a board tells it |
| `src/mcp.rs` | the MCP server for local AI tools: search and draft only |
| `src/ipc.rs` | the local pipe. Any program of this user can call it, so it offers almost nothing |
| `src/update.rs` | signed updates |
| `src/telegram.rs`, `notifier/` | approvals through the owner's own bot |
| `src/sandbox/` | the optional WSL 2 sandbox |
| `desktop/src/app.rs` | the window: a fixed list of requests the page may make |
| `desktop/ui/` | the pages. `kit.js` has the parts, `t("English", "عربي")` every text |
| `relay-worker/` | the relay for Cloudflare Workers. Run `node bundle.mjs` there after a change: the app ships `relay.js` |
| `crates/fake-orca` | a stand-in for Orca's command line in tests. Never part of a release |
| `crates/kl-rogue` | a hostile peer for tests. Never part of a release |

## Never weaken

1. Both sides compare digits before either is saved. The codes can't be reused.
2. Only the owner's window pairs, trusts and installs. Sending and approving happen there too, or on the owner's phone through their own bot, within a daily limit. The pipe, MCP and friends can do none of this.
3. A friend's text is shown, never executed, and never reaches a tool-using model unreviewed. MCP answers carry no word of theirs, not even an item's ID.
4. Nothing is contacted before the owner chooses how friends reach the PC. Afterwards Kinlink contacts something by itself only for the daily update check, which can be turned off, and to deliver an invitation or a cancellation the owner started. Friends are looked up while the owner looks at a page that shows them, and at no other time.
5. Nothing leads to the developer except the GitHub page the user opens. `src/lib.rs` refuses to compile a public build that says otherwise.
6. The practice friend stays on loopback, a stranger, out of every list and question, and leaves nothing behind.
7. Update manifests keep their exact fields: older versions must be able to read them.
8. Invites stay readable by older versions where possible: leave optional fields out rather than sending them empty.
9. JSON is read only through `notifier/src/outside.rs`, which counts nesting before parsing. A test refuses any other way.
10. A picture reaches the page only through `media::for_page`, which drops whatever `media::data_url` didn't make and never decodes. It is shown only by `picture()` in `kit.js`.
11. No message from a friend holds the state for long. Their limits count what they wrote, never what the owner writes, and however much a friend sent, the owner can write in, archive and delete a project. What all friends share leaves each of them a part.
12. A choice that came with a friend's code ends with that pairing, unless the owner accepts the friend.
13. A paired friend learns why they were refused only through `Reason::to_friend`. A stranger always gets 0. Trust never rises without the owner's click.
14. Usage numbers never go into a message to a friend, and no code reads a provider's sign-in.
15. A signed project entry keeps the rule it was signed under: a stricter one stops the project for good. New rules apply to what the owner writes, and `view` shows hidden characters as codes.
16. A worker in Orca starts only from a board whose digest the owner approved, with exactly that text. Nothing from a friend starts, changes or steers one, and a step after a friend's step waits for the owner's click.
17. Kinlink's terminal in Orca never runs a shell that reads input. Kinlink passes no pairing code and none of Orca's variables on, and stops only workers it started.

## Before you finish

Run `scripts\quick-test.ps1`. Say plainly what you did not test. Don't add credits for tools to commits, code or pages.

# Contributing

Bug reports and small fixes are the most useful help. For anything larger, open an issue first so that no one's work is wasted. Security problems go through [SECURITY.md](SECURITY.md).

## Build and test

You need Windows 10 or 11, [Rust](https://rustup.rs) (the version in `rust-toolchain.toml` installs itself) with the Visual C++ build tools, and Node.js 22 or later for the page tests.

```powershell
powershell -File scripts\quick-test.ps1         # builds the app and runs the unit tests
powershell -File scripts\quick-test.ps1 -Page   # also the connection screens, in an installed Chrome
.\target\debug\kinlink.exe --home "$env:TEMP\kinlink-dev"   # a throwaway profile
```

The tests use temporary profiles and this PC only. Never point a test at n0's public relays, a real bot or your own profile.

Before a release the maintainer also runs longer window, sandbox and hostile-peer suites that are tied to one PC and are not in this repository.

An installer also needs Go, Python and NSIS 3 (unpacked to `installer\nsis`): `scripts\build-installer.ps1 -Version 0.0.1 -OutDir out -PubKey <your own test key>`. Only the maintainer can sign updates.

## Rules

- Keep the promises in [SECURITY.md](SECURITY.md). A change that touches pairing, frames, trust, approval or updates needs a test that fails without it.
- Text from a friend is data. Show it as text and never act on it.
- Every visible sentence exists in English and Arabic, in plain words, with digits 0-9.
- No new dependency without a reason in the pull request.
- No telemetry, no background requests, no personal data in code, tests or pictures.

Contributions come under the same licence as the project, the [Apache License 2.0](LICENSE).

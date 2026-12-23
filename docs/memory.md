# Memory

Kinlink stays in the tray so friends can reach you, often on a laptop with 8 GB of RAM. This page records what it costs, what was changed, and where the limits in `scripts\verify-v1-ui.ps1` come from.

## Results

| State | RAM before | RAM after | Reserved before | Reserved after |
|---|---:|---:|---:|---:|
| Just opened | 85 MB | 85 MB | 204 MB | 204 MB |
| Open and idle | 85 MB | 85 MB | 206 MB | 207 MB |
| Busy, highest reading | 203 MB | 152 MB | 440 MB | 314 MB |
| In the tray, 1 minute | 123 MB | 10 MB | 275 MB | 265 MB |
| In the tray, 10 minutes | 123 MB | 22 MB | 275 MB | 265 MB |
| Reopened | 122 MB | 52 MB | 274 MB | 296 MB |

| Starting it again to a drawn window | Before | After |
|---|---:|---:|
| 2 seconds after hiding | 40 ms | 40 ms |
| After 10 minutes in the tray | 41 ms | 57 ms |

CPU time from the first to the tenth minute in the tray: 5.3 s before, 0.7 s after.

The two runs differ in one way. Someone was using the PC during the second, so it ran at low priority on half the cores. That doesn't change the resting figures, but the "busy" row is a sampled peak, so don't credit its drop to this work. Every sample is in [`memory-before.json`](memory-before.json) and [`memory-after.json`](memory-after.json).

"RAM" is private memory held right now, the figure Task Manager shows. "Reserved" also counts private memory that Windows may keep in the page file. "Drawn" runs from starting a second `kinlink.exe` to a window with content. Every number covers the whole process tree: Kinlink and the WebView2 processes it started.

Measured with optimised builds of the same day on a desktop PC with 64 GB of RAM, as the median of three copies side by side. Each copy had one paired friend, 12 shelf items and a finished setup. "Busy" is the highest reading while every page opens three times in a row. Expect longer times on a small laptop.

## What it does

- **The page rests.** Five seconds after the window is hidden or minimised, `desktop\src\window.rs` tells WebView2 the page is out of sight, pauses it (`TrySuspend`), and a second later hands the unused memory of Kinlink and its own WebView2 processes back to Windows. Everything stays loaded, so opening the window again takes about 15 ms longer than before, too little to notice.
- **The daemon doesn't.** It runs in the Kinlink process, not in the page. `scripts\v1_ui_rest.py` proves it with a real window at rest: a friend's ping is answered, a prayer window holds a notice and then delivers it to Telegram, idle ends presence, and a majlis stays connected until its lease ends on both sides.
- **The page never rests too early.** Not before it has started the daemon, and not while a request is still being answered.
- **Chimes still ring.** They play in the page, so a waiting chime wakes it out of sight. It rests again three seconds later.
- **No open audio player.** The page used to open one at the first click and keep it. Now each chime opens a player and closes it. This one was not measured on its own.

Resting doesn't shrink the reserved figure much, and after reopening it is about 22 MB higher than before. On a PC short of RAM, Windows can now give that memory to other programs at once. If it does, the first opening afterwards reads some of it back from disk.

## Not done

| Option | Why not |
|---|---|
| Closing the page in the tray and loading it again on demand | Elauncher measured this for the same kind of window: 1.6 s to open instead of 0.05 s. It would also lose anything typed but not sent |
| Browser flags such as `--disable-gpu` | Microsoft advises against them in released apps, and scrolling costs more CPU |
| A separate helper process for the daemon | The Kinlink process itself holds only about 6 MB of RAM |

## Limits in the release gate

`verify-v1-ui.ps1` measures one copy of the test build after 20 seconds in the tray, when Windows has not taken back everything yet.

| Check | Measured | Limit |
|---|---:|---:|
| RAM while open | 87 MB | 130 MB |
| RAM in the tray | 23 MB | 50 MB |
| Reserved in the tray | 242 MB | 380 MB |
| Started again to a drawn window | 36 ms | 500 ms |

The reserved figure depends on the graphics driver, and the last one on how busy the PC is, so those two have the most room.

The version before this work fails the tray limit with 123 MB.

## Measure again

```powershell
tools\measure-memory.ps1                  # every state, 3 copies, about 14 minutes
tools\measure-memory.ps1 -TrayMinutes 0   # without the 10 minutes in the tray
tools\measure-memory.ps1 -Gate -Runs 1    # what the gate runs: open, tray and reopening against the limits
```

Without `-Exe` it measures `target\release\kinlink.exe`. The profiles are disposable, and `kl.exe` and `kinlinkd.exe` from `target\debug` prepare them.

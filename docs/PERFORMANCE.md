# Performance

Slate's goal is to feel like a small native utility. This document lists the engineering
targets, how Slate is measured, and the measured results. **Numbers are recorded only from
real runs of the scripts below; nothing here is estimated.**

## Targets

These are engineering targets, not guarantees.

| Metric | Target | Measured as |
|---|---|---|
| Idle CPU | < 0.5 % averaged over 60 s | Whole process tree, % of one core, widget visible, master closed, no interaction |
| Idle memory | ideally < 60 MB | Whole tree; PSS (Linux) / private working set (Windows) reported separately from shared |
| Memory in normal widget use | < 100 MB | Same, after normal use with the master window closed again |
| Cold start | < 2 s | Exec to first visible window |
| GPU | minimal while idle; no continuous rendering | Qualitative: no animation loops (checked with OS GPU counters) |
| Network | no persistent connections | `ss -tunp` / Resource Monitor show no sockets owned by the tree |
| Install size | small | Installer / package sizes from the release build |

Design choices that serve these targets are in [ARCHITECTURE.md](../ARCHITECTURE.md): an
event-driven scheduler that sleeps until the next event (5-minute safety cap), no UI timers
or polling, a master window that is destroyed on close, a single WebView process group, and
indexed and paginated queries.

## What "memory" means here

A WebView app is several processes. On Linux: `slate`, `WebKitWebProcess`,
`WebKitNetworkProcess`, sometimes bubblewrap/xdg-dbus-proxy sandbox helpers. On Windows:
`slate.exe` and several `msedgewebview2.exe` (browser, renderer, GPU, utility). Measuring
only the main process can understate memory severalfold, so **the whole tree is always
measured**:

- **RSS / working set** counts shared libraries once per process, so summing it over-counts.
  It is reported for completeness.
- **PSS** (Linux) splits each shared page between the processes that map it. It is the
  fairest single number for "memory this app costs".
- **USS / private working set** is memory only this tree uses (`Private_Clean + Private_Dirty`
  on Linux; `WorkingSetPrivate` on Windows). It is roughly what is freed when Slate exits, and
  close to Task Manager's "Memory" column.
- **Shared** = RSS − USS (Linux) or working set − private working set (Windows), mostly
  WebKit/WebView2 and GTK/system DLL pages that other apps share too.

## Methodology

1. Use a release build (`npx tauri build`), not `tauri dev`. Dev builds load Vite and are much
   larger.
2. Use a realistic, fixed dataset, such as a copy of a real database or the same export
   imported for every run. Record the number of tasks and occurrences.
3. Cold start: reboot, or at least make sure Slate is not running, and on Linux drop the page
   cache if you want a truly cold disk (`sync; echo 3 | sudo tee /proc/sys/vm/drop_caches`).
   Report warm starts separately if useful.
4. Let the app settle (default 10 s), then sample for 60 s without touching it.
5. Scenarios:
   - **A. Idle widget**: start, widget visible, master never opened.
   - **B. After use**: open the master window, browse Overview, Library and Calendar, close it,
     then measure idle. This checks that closing master releases its memory.
   - **C. Hidden**: widget hidden, tray only.
6. Record the environment: OS and version, session (X11/Wayland/Windows), desktop, CPU,
   RAM, display scaling, WebView version (`WebKitGTK` package version / WebView2 runtime
   version), and the Slate commit.
7. Run each scenario 3 times and report the median, and the spread if it is large.

### Linux: `scripts/measure-perf.sh`

Requires `python3`. Optional: `xdotool` for startup timing and `xvfb-run` for headless runs.

```sh
# Measure a fresh launch on your real desktop session (X11 or XWayland for startup timing):
scripts/measure-perf.sh --label "A idle widget, 40 tasks" -- target/release/slate

# Headless (CI-like; no compositor or GPU, so numbers are not representative of a desktop):
scripts/measure-perf.sh --xvfb --label "A headless" -- target/release/slate

# Attach to an already running Slate (e.g. for scenario B after manual use):
scripts/measure-perf.sh --attach "$(pgrep -x slate)" --label "B after use"
```

How it works:

- **Process tree**: the root pid plus all descendants, found by reading the parent pid from
  `/proc/<pid>/stat` for every process on each sample. Processes that appear later (the
  WebKit helpers start lazily) are picked up automatically.
- **CPU**: `utime + stime` per process, in clock ticks, from `/proc/<pid>/stat`. The tree
  total also includes `cutime + cstime` so that short-lived children reaped inside the tree
  are counted, with corrections to avoid double counting. It is reported as % of one core
  (`top` style) and % of all cores. Resolution is one clock tick (usually 10 ms), so a
  60 s window resolves about 0.02 % of one core.
- **Memory**: `/proc/<pid>/smaps_rollup` (kernel 4.14+) per process: `Rss`, `Pss`,
  `Private_Clean + Private_Dirty` (USS) and `Shared_Clean + Shared_Dirty`. Min, mean and max
  over the window are reported for the tree totals.
- **Cold start**: time from launching the binary to the first *viewable* X11 window whose
  `_NET_WM_PID` is the Slate pid, polled with `xdotool search --onlyvisible --pid` every
  50 ms. Limits:
  - It measures window **map**, not first WebView paint. WebKit may paint a few frames later.
  - On a native **Wayland** session it cannot see windows. Run Slate under XWayland
    (`GDK_BACKEND=x11`) for the timing run, or time startup by hand.
  - Polling adds up to 50 ms of granularity plus process start overhead.
  - Under `--xvfb` there is no window manager or compositor and no GPU, so treat headless
    results as relative only.
- Output: a markdown table on stdout plus `perf/raw/perf-<timestamp>.{md,json}`. `perf/raw/`
  is git-ignored. Paste the markdown into the results below.

The script was checked against synthetic process trees: an xterm with a bash child, a
periodic CPU loop and a Python process holding 50 MB came out at 53 MB USS, and a 25 % duty
cycle busy loop measured 24.3 %. Those are sanity checks of the tool, not Slate results.

### Windows: `scripts/measure-perf.ps1`

Runs in Windows PowerShell 5.1 or PowerShell 7 and needs no admin rights.

```powershell
# Fresh launch of the installed per-user build (default path %LOCALAPPDATA%\Slate\slate.exe):
powershell -ExecutionPolicy Bypass -File scripts\measure-perf.ps1 -Label "A idle widget"

# Specific binary, or attach to a running instance:
powershell -ExecutionPolicy Bypass -File scripts\measure-perf.ps1 -Exe .\target\release\slate.exe
powershell -ExecutionPolicy Bypass -File scripts\measure-perf.ps1 -Attach (Get-Process slate).Id -Label "B after use"
```

How it works:

- **Process tree**: `Get-CimInstance Win32_Process`, following `ParentProcessId` from
  `slate.exe` to its `msedgewebview2.exe` children. A child must have been created after its
  parent, which guards against PID reuse.
- **CPU**: `UserModeTime + KernelModeTime` (100 ns units) deltas per process over the window,
  as % of one core and % of all logical CPUs. Task Manager shows the latter.
- **Memory**: `WorkingSetSize` (working set), `Win32_PerfFormattedData_PerfProc_Process.WorkingSetPrivate`
  (private working set), shared = working set − private working set, and `PrivatePageCount`
  (private bytes / commit).
- **Cold start**: `Start-Process` until `EnumWindows` finds a visible top-level window owned
  by `slate.exe`, polled every 20 ms. This is window creation, not first WebView paint.
- Make sure no Slate instance is running first. The single-instance plugin would make a second
  launch hand off to the running instance and exit.
- Output: markdown and JSON in `perf\raw\`.

The PowerShell script has been syntax-checked with PowerShell 7 on Linux. It has not yet been
run on Windows (no Windows host was available when it was written). Validate it on first use.

## Results

### Linux, measured 2026-12-12 (release build, commit after integration)

Environment: Ubuntu 24.04 cloud container, 4 vCPU, Xvfb 1600x900 + openbox, **no GPU (Mesa software rendering)**,
WebKitGTK 4.1 from Ubuntu 24.04. Data: 10 tasks, ~110 occurrences. Measured with `scripts/measure-perf.sh`
(whole process tree: `slate` + `WebKitWebProcess` + `WebKitNetworkProcess`). These numbers say nothing about
Windows (WebView2) or a real KDE Plasma desktop with a GPU; they must be re-measured there.

| Scenario | Idle CPU (avg 60 s, % of one core) | Whole-tree USS (private) | Whole-tree PSS | Cold start to first window |
|---|---:|---:|---:|---:|
| Widget only, WebKit defaults (DMA-BUF renderer on) | 0.17 % | 251 MB | 346 MB | 362 ms |
| Widget only, Slate default (DMA-BUF renderer off) | 0.15 % | 126 MB | 212 MB | 352 ms |
| Widget + master window open, idle 30 s | 0.13 % | 155 MB | 294 MB | n/a |

Per process (Slate default, widget only): `slate` 40.6 MB USS, `WebKitWebProcess` 75.5 MB, `WebKitNetworkProcess` 9.5 MB.

Against the targets:
- Idle CPU < 0.5 %: **met** in this environment (0.15 % of one core, 0.04 % of all cores).
- Cold start < 2 s: **met** (~0.35 s to first mapped window).
- Idle memory < 60 MB / < 100 MB: **not met** on Linux. The WebKitGTK web process alone is ~75 MB private and the
  GTK/WebKit libraries in the main process ~40 MB. This is the baseline cost of a WebKitGTK WebView, not Slate's own
  data. Disabling WebKit's DMA-BUF renderer halved the total (251 -> 126 MB USS), which is why Slate now sets
  `WEBKIT_DISABLE_DMABUF_RENDERER=1` by default (opt out with `SLATE_WEBKIT_GPU=1`).
- Master window release on close: not measured in this run (the scripted close step failed); the window is destroyed
  on close by design and should be verified with `--attach`.

Release binary: 10.4 MB (Linux x86_64, LTO, stripped). `.deb` 4.0 MB, AppImage 79 MB (bundles WebKitGTK).
Windows NSIS installer (cross-built from Linux with the GNU toolchain, unsigned): 2.6 MB.

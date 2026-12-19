# Performance

Slate should feel like a small native utility. What I aim for:

| | Target |
|---|---|
| Idle CPU | under 0.5% of one core |
| Memory | as low as the webview allows (ideally under 100 MB) |
| Cold start | under 2 s |
| Network | none |

What keeps it there: the scheduler sleeps until the next thing is due (capped at 5 minutes),
the UI has no timers or polling, and the queries are indexed and paged (see
[ARCHITECTURE.md](../ARCHITECTURE.md)).

## Measuring

Always measure a release build (`npx tauri build`) and the whole process tree. A webview app is
several processes (`WebKitWebProcess` etc. on Linux, `msedgewebview2.exe` on Windows), and the
main process alone hides most of the memory. PSS (Linux) or private working set (Windows) is
the fair number; RSS counts shared libraries over and over.

```sh
# Linux (python3; xdotool for start-up timing)
scripts/measure-perf.sh --label "idle widget" -- target/release/slate
scripts/measure-perf.sh --attach "$(pgrep -x slate)" --label "after use"
```

```powershell
# Windows
powershell -ExecutionPolicy Bypass -File scripts\measure-perf.ps1 -Label "idle widget"
```

Both sample for 60 s after a 10 s settle and write markdown and JSON to `perf/raw/` (ignored by
git). Make sure Slate isn't already running for a fresh launch, since the single-instance check
would hand off to it.

Query timings on a big synthetic history (about 51k occurrences):

```sh
cargo test -p slate-core --release -- --ignored perf --nocapture
```

## Where it stands

Idle CPU and start-up are well within target. Memory isn't: on Linux the WebKitGTK web process
alone is around 75 MB, so the whole tree lands around 120 MB. Turning off WebKit's DMA-BUF
renderer halved it, which is why that's the default now (`SLATE_WEBKIT_GPU=1` turns it back on).

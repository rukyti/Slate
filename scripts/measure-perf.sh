#!/usr/bin/env bash
# measure-perf.sh: idle CPU / memory / cold-start measurement for Slate on Linux.
#
# Measures the WHOLE process tree (slate + WebKitWebProcess / WebKitNetworkProcess and any
# other descendants, found through /proc parent links), sampling once per interval:
#   * CPU: utime+stime deltas from /proc/<pid>/stat, averaged over the window
#   * Memory: /proc/<pid>/smaps_rollup -> RSS, PSS, USS (Private_Clean+Private_Dirty), shared
#   * Cold start: time from exec to the first *viewable* X11 window owned by the root pid
#     (xdotool polling; X11/XWayland/Xvfb only, see docs/PERFORMANCE.md for limits)
#
# Output: markdown table on stdout, plus <out>/perf-<timestamp>.md and .json.
# Requires: bash, python3, procfs. Optional: xdotool (startup), xvfb-run (--xvfb).
#
# Usage:
#   scripts/measure-perf.sh [options] -- /path/to/slate [args...]
#   scripts/measure-perf.sh [options] --attach <pid>
# Options:
#   --duration S        sampling window in seconds (default 60)
#   --interval S        sampling interval in seconds (default 1)
#   --settle S          wait after startup before sampling (default 10)
#   --startup-timeout S give up waiting for the first window after S seconds (default 30)
#   --xvfb              run the binary under xvfb-run (headless; no compositor, no GPU)
#   --out DIR           where to write results (default perf/raw)
#   --label TEXT        free-form label stored in the report (e.g. "widget idle, 20 tasks")
#   --keep-running      do not terminate the launched process tree afterwards
#   --attach PID        measure an already running tree (no startup time)
set -euo pipefail

DURATION=60
INTERVAL=1
SETTLE=10
STARTUP_TIMEOUT=30
XVFB=0
OUT_DIR="perf/raw"
LABEL=""
KEEP=0
ATTACH=""

die() { echo "measure-perf: $*" >&2; exit 2; }

while [[ $# -gt 0 ]]; do
  case "$1" in
    --duration) DURATION="$2"; shift 2 ;;
    --interval) INTERVAL="$2"; shift 2 ;;
    --settle) SETTLE="$2"; shift 2 ;;
    --startup-timeout) STARTUP_TIMEOUT="$2"; shift 2 ;;
    --xvfb) XVFB=1; shift ;;
    --out) OUT_DIR="$2"; shift 2 ;;
    --label) LABEL="$2"; shift 2 ;;
    --keep-running) KEEP=1; shift ;;
    --attach) ATTACH="$2"; shift 2 ;;
    -h|--help) sed -n '2,30p' "$0"; exit 0 ;;
    --) shift; break ;;
    *) break ;;
  esac
done

command -v python3 >/dev/null || die "python3 is required"
[[ -r /proc/self/smaps_rollup ]] || die "/proc/<pid>/smaps_rollup not available (kernel >= 4.14 needed)"

mkdir -p "$OUT_DIR"
STAMP=$(date +%Y%m%d-%H%M%S)
BASE="$OUT_DIR/perf-$STAMP"

LAUNCHED_PID=""
ROOT_PID=""
STARTUP_MS=""
STARTUP_METHOD="not measured"
BINARY=""
DISPLAY_KIND="${XDG_SESSION_TYPE:-unknown}"

cleanup() {
  if [[ -n "$LAUNCHED_PID" && "$KEEP" -eq 0 ]]; then
    # Terminate the whole tree we started (children first is not required; SIGTERM the group).
    kill -TERM -- "-$LAUNCHED_PID" 2>/dev/null || kill -TERM "$LAUNCHED_PID" 2>/dev/null || true
    sleep 1
    kill -KILL -- "-$LAUNCHED_PID" 2>/dev/null || true
  fi
}
trap cleanup EXIT

now_ns() { date +%s%N; }

if [[ -n "$ATTACH" ]]; then
  [[ -d "/proc/$ATTACH" ]] || die "no such pid: $ATTACH"
  ROOT_PID="$ATTACH"
  BINARY="$(readlink -f "/proc/$ATTACH/exe" 2>/dev/null || echo "pid $ATTACH")"
  STARTUP_METHOD="not measured (--attach)"
else
  [[ $# -ge 1 ]] || die "missing binary; usage: $0 [options] -- /path/to/slate"
  BINARY="$(readlink -f "$1")"
  [[ -x "$BINARY" ]] || die "not executable: $1"
  shift
  if [[ "$XVFB" -eq 1 ]]; then
    command -v xvfb-run >/dev/null || die "--xvfb needs xvfb-run (xvfb package)"
    DISPLAY_KIND="xvfb"
  fi

  T0=$(now_ns)
  if [[ "$XVFB" -eq 1 ]]; then
    # xvfb-run exports DISPLAY only to its child, so the startup probe runs inside it too.
    setsid xvfb-run -a -s "-screen 0 1920x1080x24" \
      bash -c '"$@" & app=$!; echo "$app" > "'"$BASE"'.pid"; wait "$app"' _ "$BINARY" "$@" \
      >"$BASE.app.log" 2>&1 &
  else
    setsid "$BINARY" "$@" >"$BASE.app.log" 2>&1 &
  fi
  LAUNCHED_PID=$!

  # Resolve the real app pid.
  for _ in $(seq 1 200); do
    if [[ "$XVFB" -eq 1 ]]; then
      [[ -s "$BASE.pid" ]] && ROOT_PID=$(cat "$BASE.pid") && break
    else
      ROOT_PID=$LAUNCHED_PID; break
    fi
    sleep 0.05
  done
  [[ -n "$ROOT_PID" ]] || die "could not determine app pid"

  # Cold start: first viewable window owned by the app pid.
  if command -v xdotool >/dev/null; then
    if [[ "$XVFB" -eq 1 ]]; then
      # xvfb-run gives only its child the DISPLAY and the auth cookie file; borrow both.
      XDISPLAY=$(tr '\0' '\n' < "/proc/$ROOT_PID/environ" 2>/dev/null | sed -n 's/^DISPLAY=//p' | head -1)
      export XAUTHORITY
      XAUTHORITY=$(tr '\0' '\n' < "/proc/$ROOT_PID/environ" 2>/dev/null | sed -n 's/^XAUTHORITY=//p' | head -1)
    else
      XDISPLAY="${DISPLAY:-}"
    fi
    if [[ -n "$XDISPLAY" ]]; then
      STARTUP_METHOD="xdotool: first viewable X11 window with _NET_WM_PID=$ROOT_PID (50 ms polling)"
      deadline=$(( $(now_ns) + STARTUP_TIMEOUT * 1000000000 ))
      while [[ $(now_ns) -lt $deadline ]]; do
        if DISPLAY="$XDISPLAY" xdotool search --onlyvisible --pid "$ROOT_PID" >/dev/null 2>&1; then
          STARTUP_MS=$(( ($(now_ns) - T0) / 1000000 ))
          break
        fi
        [[ -d "/proc/$ROOT_PID" ]] || break
        sleep 0.05
      done
      [[ -n "$STARTUP_MS" ]] || STARTUP_METHOD="$STARTUP_METHOD: no window within ${STARTUP_TIMEOUT}s (native Wayland window, crash, or no window)"
    else
      STARTUP_METHOD="not measured (no X11 DISPLAY; native Wayland windows are invisible to xdotool)"
    fi
  else
    STARTUP_METHOD="not measured (xdotool not installed)"
  fi
  [[ -d "/proc/$ROOT_PID" ]] || { cat "$BASE.app.log" >&2; die "process exited during startup"; }
  echo "measure-perf: startup ${STARTUP_MS:-n/a} ms; settling ${SETTLE}s" >&2
  sleep "$SETTLE"
fi

echo "measure-perf: sampling pid $ROOT_PID tree for ${DURATION}s every ${INTERVAL}s" >&2

python3 - "$ROOT_PID" "$DURATION" "$INTERVAL" "$BASE" "$BINARY" "${STARTUP_MS:-}" \
  "$STARTUP_METHOD" "$DISPLAY_KIND" "$LABEL" "$SETTLE" <<'PY'
import json, os, platform, sys, time

root, duration, interval, base, binary, startup_ms, startup_method, display, label, settle = sys.argv[1:11]
root, duration, interval = int(root), float(duration), float(interval)
CLK = os.sysconf('SC_CLK_TCK')
NCPU = os.cpu_count() or 1
MEM_KEYS = ('Rss', 'Pss', 'Private_Clean', 'Private_Dirty', 'Shared_Clean', 'Shared_Dirty', 'Swap')

def read_stat(pid):
    with open(f'/proc/{pid}/stat') as f:
        s = f.read()
    comm = s[s.index('(') + 1:s.rindex(')')]
    rest = s[s.rindex(')') + 2:].split()
    # rest[0]=state, rest[1]=ppid, utime/stime=rest[11:13], cutime/cstime=rest[13:15]
    own = int(rest[11]) + int(rest[12])
    return comm, int(rest[1]), own, own + int(rest[13]) + int(rest[14])

def tree(root):
    kids = {}
    for d in os.listdir('/proc'):
        if d.isdigit():
            try:
                _, ppid, _, _ = read_stat(d)
                kids.setdefault(ppid, []).append(int(d))
            except (OSError, ValueError, IndexError):
                pass
    out, todo = [], [root]
    while todo:
        p = todo.pop(0)
        out.append(p)
        todo.extend(sorted(kids.get(p, [])))
    return out

def read_mem(pid):
    m = {}
    with open(f'/proc/{pid}/smaps_rollup') as f:
        for line in f:
            k, _, v = line.partition(':')
            if k in MEM_KEYS:
                m[k] = int(v.split()[0])
    uss = m.get('Private_Clean', 0) + m.get('Private_Dirty', 0)
    shared = m.get('Shared_Clean', 0) + m.get('Shared_Dirty', 0)
    return {'rss_kb': m.get('Rss', 0), 'pss_kb': m.get('Pss', 0), 'uss_kb': uss,
            'shared_kb': shared, 'swap_kb': m.get('Swap', 0)}

def cmdline(pid):
    try:
        with open(f'/proc/{pid}/cmdline', 'rb') as f:
            return f.read().replace(b'\0', b' ').decode(errors='replace').strip()[:160]
    except OSError:
        return ''

procs = {}    # pid -> info
samples = []
t_start = time.monotonic()
next_t = t_start
prev = None          # pid -> (ppid, total ticks incl. reaped children) from the previous sample
prev_t = None
tree_ticks = 0       # accurate whole-tree CPU ticks over the window
while True:
    now = time.monotonic()
    elapsed = now - t_start
    tot = {'rss_kb': 0, 'pss_kb': 0, 'uss_kb': 0, 'shared_kb': 0, 'swap_kb': 0}
    cur = {}
    for pid in tree(root):
        try:
            comm, ppid, own, withkids = read_stat(pid)
            mem = read_mem(pid)
        except (OSError, ValueError, IndexError):
            continue
        cur[pid] = (ppid, withkids)
        p = procs.get(pid)
        if p is None:
            p = procs[pid] = {'pid': pid, 'ppid': ppid, 'name': comm, 'cmd': cmdline(pid),
                              'first_ticks': own, 'first_t': elapsed, 'mem_samples': []}
        p['last_ticks'], p['last_t'], p['last_mem'] = own, elapsed, mem
        p['mem_samples'].append(mem)
        for k in tot:
            tot[k] += mem[k]
    if not cur:
        print('measure-perf: process tree is gone', file=sys.stderr)
        break
    sample = {'t': round(elapsed, 3), 'nprocs': len(cur), **tot}
    if prev is not None:
        # Interval CPU (one core = 100%). Counts utime+stime+cutime+cstime so that short-lived
        # children reaped inside the tree are included; a pid that vanished had its earlier
        # ticks counted already and they reappear in the parent's cutime, so subtract them.
        d = 0
        for pid, (_, t) in cur.items():
            d += t - prev[pid][1] if pid in prev else t
        for pid, (ppid, t) in prev.items():
            if pid not in cur and ppid in cur:
                d -= t
        d = max(d, 0)
        tree_ticks += d
        sample['cpu_percent'] = round(d / CLK / (elapsed - prev_t) * 100, 3)
    prev, prev_t = cur, elapsed
    samples.append(sample)
    if elapsed >= duration:
        break
    next_t += interval
    time.sleep(max(0.0, next_t - time.monotonic()))

window = samples[-1]['t'] - samples[0]['t'] if len(samples) > 1 else 0.0
rows = []
short = {'count': 0, 'cpu_ticks': 0, 'names': set()}
for p in procs.values():
    dt = p['last_ticks'] - p['first_ticks']
    span = p['last_t'] - p['first_t']
    if window and span < window * 0.5 and p['pid'] != root:
        # Observed for less than half the window: summarised in one row to keep the table readable.
        short['count'] += 1
        short['cpu_ticks'] += dt
        short['names'].add(p['name'])
        continue
    ms = p['mem_samples']
    mean = lambda k: round(sum(m[k] for m in ms) / len(ms))
    rows.append({
        'pid': p['pid'], 'ppid': p['ppid'], 'name': p['name'], 'cmd': p['cmd'],
        'observed_s': round(span, 1),
        'cpu_seconds': round(dt / CLK, 3),
        'cpu_percent_avg': round(dt / CLK / window * 100, 3) if window else None,
        'last': p['last_mem'],
        'mean': {k: mean(k) for k in ('rss_kb', 'pss_kb', 'uss_kb', 'shared_kb')},
        'max_pss_kb': max(m['pss_kb'] for m in ms),
    })
total_ticks = tree_ticks
rows.sort(key=lambda r: -r['last']['pss_kb'])

def stat(key):
    vals = [s[key] for s in samples]
    return {'min': min(vals), 'mean': round(sum(vals) / len(vals)), 'max': max(vals), 'last': vals[-1]}

cpu_avg = round(total_ticks / CLK / window * 100, 3) if window else None
result = {
    'tool': 'scripts/measure-perf.sh', 'version': 1,
    'label': label, 'binary': binary, 'root_pid': root,
    'started_utc': time.strftime('%Y-%m-%dT%H:%M:%SZ', time.gmtime(time.time() - window)),
    'host': {'kernel': platform.release(), 'cpus': NCPU, 'clk_tck': CLK, 'display': display,
             'desktop': os.environ.get('XDG_CURRENT_DESKTOP', '')},
    'settle_s': float(settle), 'window_s': round(window, 2), 'interval_s': interval,
    'startup_ms': int(startup_ms) if startup_ms else None, 'startup_method': startup_method,
    'totals': {
        'cpu_percent_avg_one_core': cpu_avg,
        'cpu_percent_avg_all_cores': round(cpu_avg / NCPU, 3) if cpu_avg is not None else None,
        'cpu_seconds': round(total_ticks / CLK, 3),
        'rss_kb': stat('rss_kb'), 'pss_kb': stat('pss_kb'), 'uss_kb': stat('uss_kb'),
        'shared_kb': stat('shared_kb'), 'nprocs_max': max(s['nprocs'] for s in samples),
    },
    'processes': rows,
    'short_lived': {'count': short['count'], 'names': sorted(short['names']),
                    'cpu_seconds_while_observed': round(short['cpu_ticks'] / CLK, 3)},
    'samples': samples,
}
with open(base + '.json', 'w') as f:
    json.dump(result, f, indent=2)

mb = lambda kb: f'{kb / 1024:.1f}'
L = []
L.append(f'## Slate perf sample {result["started_utc"]}' + (f': {label}' if label else ''))
L.append('')
L.append(f'- Binary: `{binary}` (root pid {root})')
L.append(f'- Host: Linux {result["host"]["kernel"]}, {NCPU} CPUs, display: {display}'
         + (f', desktop: {result["host"]["desktop"]}' if result['host']['desktop'] else ''))
L.append(f'- Window: {result["window_s"]} s after {settle} s settle, {interval} s interval, {len(samples)} samples')
L.append(f'- Cold start: {str(result["startup_ms"]) + " ms" if result["startup_ms"] is not None else "n/a"} ({startup_method})')
L.append('')
L.append('| PID | Process | CPU avg % (1 core) | CPU s | RSS MB | PSS MB | USS MB | Shared MB |')
L.append('|---:|---|---:|---:|---:|---:|---:|---:|')
for r in rows:
    m = r['last']
    cpu = f'{r["cpu_percent_avg"]:.2f}' if r['cpu_percent_avg'] is not None else 'n/a'
    L.append(f'| {r["pid"]} | {r["name"]} | {cpu} | {r["cpu_seconds"]:.2f} | {mb(m["rss_kb"])} | '
             f'{mb(m["pss_kb"])} | {mb(m["uss_kb"])} | {mb(m["shared_kb"])} |')
if short['count']:
    L.append(f'| | ({short["count"]} short-lived: {", ".join(sorted(short["names"]))}) | '
             f'{short["cpu_ticks"] / CLK / window * 100:.2f} | {short["cpu_ticks"] / CLK:.2f} | | | | |')
t = result['totals']
cpu_s = f'{cpu_avg:.2f}' if cpu_avg is not None else 'n/a'
L.append(f'| | **Whole tree ({t["nprocs_max"]} procs max)** | **{cpu_s}** | **{t["cpu_seconds"]:.2f}** | '
         f'**{mb(t["rss_kb"]["last"])}** | **{mb(t["pss_kb"]["last"])}** | **{mb(t["uss_kb"]["last"])}** | '
         f'**{mb(t["shared_kb"]["last"])}** |')
L.append('')
L.append('Per-process CPU is the process\'s own utime+stime while observed; the total also includes '
         'children that exited and were reaped inside the tree (cutime/cstime).')
L.append('Memory columns are the last sample. Over the window (MB, min / mean / max):')
L.append('')
for k, name in (('pss_kb', 'PSS'), ('uss_kb', 'USS (private)'), ('rss_kb', 'RSS')):
    s = t[k]
    L.append(f'- {name}: {mb(s["min"])} / {mb(s["mean"])} / {mb(s["max"])}')
L.append(f'- CPU: {cpu_s}% of one core = '
         f'{t["cpu_percent_avg_all_cores"] if t["cpu_percent_avg_all_cores"] is not None else "n/a"}% of all {NCPU} cores')
L.append('')
L.append('RSS double-counts shared libraries across processes; PSS splits shared pages '
         'proportionally and is the fairest whole-tree total; USS is memory freed if the tree exits.')
md = '\n'.join(L) + '\n'
with open(base + '.md', 'w') as f:
    f.write(md)
print(md)
print(f'measure-perf: wrote {base}.md and {base}.json', file=sys.stderr)
PY

#!/usr/bin/env bash
# Generate docs/THIRD_PARTY_LICENSES.md: name, version and declared licence of every
# third-party component that ends up in a Slate release.
#
#   * Rust: the dependency graph of the `slate` crate (normal + build deps, no dev-deps),
#     resolved by `cargo metadata` for the shipped targets (Linux x64, Windows x64 MSVC).
#   * JavaScript: npm production dependencies (package.json "dependencies", walked
#     recursively through node_modules) plus build-time packages whose runtime code is
#     compiled into the frontend bundle (svelte).
#
# Licences are taken from the packages' own metadata (Cargo `license` field, package.json
# `license`); they are declarations, not a legal review.
# Requires: cargo, python3, an installed node_modules (npm ci).
set -euo pipefail
cd "$(dirname "$0")/.."

OUT="${1:-docs/THIRD_PARTY_LICENSES.md}"
TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT

TARGETS=(x86_64-unknown-linux-gnu x86_64-pc-windows-msvc)
for t in "${TARGETS[@]}"; do
  cargo metadata --format-version 1 --locked --filter-platform "$t" > "$TMP/meta-$t.json"
done

[[ -d node_modules ]] || { echo "gen-licenses: node_modules missing; run npm ci first" >&2; exit 1; }

python3 - "$OUT" "$TMP" "${TARGETS[@]}" <<'PY'
import json, os, sys, glob
out, tmp, *targets = sys.argv[1:]

# Build-time npm packages whose runtime is compiled into dist/ (keep in sync with the frontend).
BUNDLED_DEV = ['svelte']

# ---------------- Rust ----------------
crates = {}       # (name, version) -> info
workspace = set()
for t in targets:
    meta = json.load(open(os.path.join(tmp, f'meta-{t}.json')))
    pkgs = {p['id']: p for p in meta['packages']}
    workspace |= set(meta['workspace_members'])
    nodes = {n['id']: n for n in meta['resolve']['nodes']}
    root = next(i for i in meta['workspace_members'] if pkgs[i]['name'] == 'slate')
    seen, todo = set(), [root]
    while todo:
        cur = todo.pop()
        if cur in seen:
            continue
        seen.add(cur)
        for dep in nodes[cur]['deps']:
            kinds = {k['kind'] for k in dep['dep_kinds']}
            if kinds - {'dev'}:          # None (normal) or 'build'
                todo.append(dep['pkg'])
    for i in seen:
        if i in workspace:
            continue
        p = pkgs[i]
        key = (p['name'], p['version'])
        info = crates.setdefault(key, {
            'name': p['name'], 'version': p['version'],
            'license': p.get('license') or ('see ' + p['license_file'] if p.get('license_file') else 'UNKNOWN'),
            'repository': p.get('repository') or p.get('homepage') or '',
            'targets': set()})
        info['targets'].add(t)

# ---------------- npm ----------------
def read_pkg(path):
    try:
        with open(os.path.join(path, 'package.json')) as f:
            return json.load(f)
    except (OSError, ValueError):
        return None

def resolve(name, from_dir):
    # Node resolution: nearest node_modules up the tree.
    d = from_dir
    while True:
        cand = os.path.join(d, 'node_modules', name)
        if os.path.isfile(os.path.join(cand, 'package.json')):
            return cand
        if os.path.abspath(d) == os.path.abspath('.'):
            return None
        d = os.path.dirname(d)

def lic(pj):
    l = pj.get('license')
    if isinstance(l, dict):
        l = l.get('type')
    if not l and isinstance(pj.get('licenses'), list):
        l = ' OR '.join(x.get('type', '?') for x in pj['licenses'])
    return l or 'UNKNOWN'

root_pkg = read_pkg('.')
npm = {}
def walk(names, from_dir, why, recurse=True):
    for name in names:
        path = resolve(name, from_dir)
        if not path:
            print(f'gen-licenses: warning: {name} not installed', file=sys.stderr)
            continue
        pj = read_pkg(path)
        key = (pj['name'], pj.get('version', '?'))
        if key in npm:
            continue
        repo = pj.get('repository')
        if isinstance(repo, dict):
            repo = repo.get('url', '')
        npm[key] = {'name': pj['name'], 'version': pj.get('version', '?'), 'license': lic(pj),
                    'repository': (repo or pj.get('homepage') or '').replace('git+', ''), 'why': why}
        if recurse:
            walk(list((pj.get('dependencies') or {}).keys()), path, why)

walk(list((root_pkg.get('dependencies') or {}).keys()), '.', 'runtime dependency')
# Only the package itself: its own dependencies (compiler, parser) stay at build time.
walk(BUNDLED_DEV, '.', 'runtime compiled into the frontend bundle', recurse=False)

# ---------------- render ----------------
def summary(items):
    counts = {}
    for i in items:
        counts[i['license']] = counts.get(i['license'], 0) + 1
    return sorted(counts.items(), key=lambda kv: (-kv[1], kv[0]))

def esc(s):
    return str(s).replace('|', '\\|')

short = {'x86_64-unknown-linux-gnu': 'Linux', 'x86_64-pc-windows-msvc': 'Windows'}
rust = sorted(crates.values(), key=lambda c: (c['name'], c['version']))
js = sorted(npm.values(), key=lambda c: (c['name'], c['version']))
L = []
L.append('# Third-party licences')
L.append('')
L.append('Generated by `scripts/gen-licenses.sh`; do not edit by hand. Licences are the SPDX expressions '
         'declared in each package\'s own metadata, not a legal review. Full licence texts are in each '
         'package\'s source distribution (crates.io / npm).')
L.append('')
L.append('Slate itself is MIT licensed (see `LICENSE`).')
L.append('')
L.append('## Not listed below')
L.append('')
L.append('- **System libraries** used at runtime but not shipped by Slate: Microsoft Edge WebView2 Runtime '
         '(Windows), WebKitGTK, GTK 3, libayatana-appindicator (Linux). The AppImage bundles WebKitGTK/GTK and '
         'their dependencies from the build system; their licences (mostly LGPL-2.1+/MIT) are those of the '
         'distribution packages.')
L.append('- **Installer tooling**: NSIS (zlib licence) and Tauri\'s `nsis_tauri_utils` plugin (MIT/Apache-2.0) '
         'are embedded in the Windows installer; the internet-assisted installer downloads Microsoft\'s WebView2 '
         'bootstrapper at install time; WiX Toolset (MS-RL) builds the MSI. Linux deb/rpm packages include Tauri\'s '
         '`libgsttauriasset.so` GStreamer plugin (MIT/Apache-2.0).')
L.append('- **Build-only tools** (Vite, TypeScript, svelte-check, Vitest, Tauri CLI, ts-rs at test time) whose '
         'code is not part of the shipped application.')
L.append('')
L.append(f'## Rust crates ({len(rust)})')
L.append('')
L.append('Licence summary: ' + ', '.join(f'{k} ({v})' for k, v in summary(rust)))
L.append('')
L.append('| Crate | Version | Licence | Platforms | Source |')
L.append('|---|---|---|---|---|')
for c in rust:
    plats = 'all' if len(c['targets']) == len(targets) else ', '.join(short.get(t, t) for t in sorted(c['targets']))
    L.append(f'| {esc(c["name"])} | {c["version"]} | {esc(c["license"])} | {plats} | {esc(c["repository"])} |')
L.append('')
L.append(f'## JavaScript packages ({len(js)})')
L.append('')
L.append('Licence summary: ' + ', '.join(f'{k} ({v})' for k, v in summary(js)))
L.append('')
L.append('| Package | Version | Licence | Why shipped | Source |')
L.append('|---|---|---|---|---|')
for c in js:
    L.append(f'| {esc(c["name"])} | {c["version"]} | {esc(c["license"])} | {c["why"]} | {esc(c["repository"])} |')
L.append('')
unknown = [c['name'] for c in rust + js if c['license'] in ('UNKNOWN',)]
if unknown:
    L.append('Packages without a declared licence (check manually): ' + ', '.join(unknown))
    L.append('')
with open(out, 'w') as f:
    f.write('\n'.join(L))
print(f'gen-licenses: {len(rust)} crates, {len(js)} npm packages -> {out}', file=sys.stderr)
PY

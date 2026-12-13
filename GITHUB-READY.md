# GitHub-ready ✅

This folder has been cleaned and checked and is ready to push. Everything in it is meant to go on GitHub.

## What was checked
- **No API keys, tokens, passwords or private keys.** Slate makes no network calls and needs no keys at all.
- **No personal data.** There are no names, emails, local PC paths or device ids. The screenshots only show demo tasks.
- **No leftover prompts or working notes.** Scratch planning files and raw design exports were removed.
- **No build output or dependencies.** `node_modules/`, `target/`, `dist/` and logs are all in `.gitignore`.
- **Fresh history.** This copy has no `.git` folder, so your first commit starts clean.
- **Tests pass:**
  - Rust (core + app): 265
  - Frontend: 181
  - Type check: 0 errors

## What to push
Push everything in this folder:

```
.github/            CI and release workflows
crates/slate-core/  Rust core (database, recurring engine, stats, notes, backups)
src-tauri/          Desktop shell (windows, tray, shortcuts, commands, icons)
src/                Svelte frontend
tests/              Frontend tests
docs/               Docs + README images
packaging/          Linux .desktop, Arch PKGBUILD, Windows installer bits
scripts/            Helper scripts (bindings, icons, licences, perf)
README.md  ARCHITECTURE.md  CHANGELOG.md  ROADMAP.md  LICENSE  GITHUB-READY.md
Cargo.toml  Cargo.lock  package.json  package-lock.json
index.html  vite.config.ts  tsconfig.json  svelte.config.js  .gitignore
```

## Don't push
These live outside this folder; just keep them out of the repo:
- `installers\`: upload these to a GitHub **Release** instead of committing them.
- `slate-git-history.bundle` and `slate-source-0.1.0.zip`: old working copies.
- The old `slate\` folder: an earlier working copy that still has the files this cleanup removed.

## Push it
Create an empty repo on GitHub called **Slate** (no README, no licence, since this folder already has both). Then run this from inside this folder:

```sh
git init -b main
git add .
git commit -m "Slate 0.1.0"
git remote add origin https://github.com/<your-username>/Slate.git
git push -u origin main
```

If you also want a `development` branch to work on:

```sh
git checkout -b development
git push -u origin development
```

## After pushing (small to-dos)
- Replace `https://github.com/CHANGE-ME/slate` in `packaging/arch/PKGBUILD` with your repo URL.
- Make a Release (tag `v0.1.0`) and attach the files from `installers\`. The README's download section points to the Releases page.
- You can delete this file whenever you like.

# Installing Slate

- [Windows](#windows): NSIS installer (recommended), offline installer, MSI, portable
- [Linux](#linux): AppImage, .deb, Arch PKGBUILD, KDE Plasma / Wayland notes
- [Uninstall](#uninstall): removing the app, autostart and (optionally) your data
- [Building installers](#building-installers): for maintainers

> **Builds are not code-signed.** Windows will show SmartScreen warnings and Linux packages
> are not signed by any repository. Verify downloads against the published `SHA256SUMS-*.txt`.

## Windows

Requirements: Windows 10 (1809+) or Windows 11, x64. Slate renders its UI with the
**Microsoft Edge WebView2 Runtime**, which is preinstalled on Windows 11 and kept up to date
by Windows Update. On Windows 10 it is usually present already (Edge installs it).

### NSIS installer (recommended): `Slate_<version>_x64-setup.exe`

- **Per-user install, no administrator rights.** It installs to
  `%LOCALAPPDATA%\Slate\` and registers in *Installed apps* under your account only (HKCU).
- Adds a **Start Menu** entry (`Slate`).
- **Desktop shortcut: optional, off by default.** The last page has a "Create desktop shortcut"
  checkbox, unticked by default, because Slate already lives on your desktop as a widget.
  Silent installs (`/S`) and passive installs (`/P`) skip that page and *do* create the
  shortcut unless you also pass `/NS`.
- **WebView2 (internet-assisted):** if the runtime is already installed (the normal case)
  nothing is downloaded. If it is missing, the installer downloads Microsoft's small
  WebView2 bootstrapper and installs the runtime, which needs an internet connection at
  install time only.
- "Launch Slate when I sign in" is a setting inside Slate (Settings → General). It is not an
  installer option. Enabling it writes a per-user `HKCU\…\Run` value named `Slate`.

Command-line switches (from Tauri's NSIS template): `/S` silent, `/P` passive (progress only),
`/NS` no desktop shortcut, `/D=<path>` install directory (must be last).

### Offline installer: `Slate_<version>_x64-offline-setup.exe`

This variant has the full WebView2 runtime installer embedded (roughly 130 MB larger) and is
for machines without internet access that do not have WebView2 yet. It behaves the same
otherwise. If WebView2 is already present, nothing extra is installed.

### MSI: `Slate_<version>_x64_en-US.msi`

For managed or enterprise deployment (Intune, GPO). Tauri's WiX template installs
**per machine** into `C:\Program Files\Slate\` and therefore **requires administrator
rights**. It has no per-user mode, so use the NSIS installer for per-user installs. WebView2
is handled the same way as in the internet-assisted NSIS installer. Tauri's MSI template
always creates a desktop shortcut, and on uninstall it does **not** remove the per-user
autostart value (see [Uninstall](#windows-1)). Don't install both the MSI and the NSIS build at
the same time.

### Portable (zip)

`Slate_<version>_x64-portable.zip` contains only `slate.exe`. It requires WebView2 to be
installed already. It is "portable" only in that it needs no installer: data is still stored
in `%APPDATA%\app.slate.desktop\`, not next to the exe. It creates no Start Menu entry and
has no uninstaller. If you enabled autostart, disable it in Settings before deleting the exe
(see [Uninstall](#windows-1)).

### SmartScreen and "Unknown publisher"

Because the installers are not Authenticode-signed:

- Microsoft Defender SmartScreen may show **"Windows protected your PC"**. Choose **More info →
  Run anyway** if you trust the source and the checksum matches.
- The UAC or installer dialogs show **"Unknown publisher"**. The NSIS installer does not
  request elevation at all.
- Some antivirus products are more suspicious of unsigned NSIS installers. Compare the
  SHA-256 checksum (`Get-FileHash .\Slate_*_x64-setup.exe`) with `SHA256SUMS-windows.txt`.

## Linux

Runtime libraries: **WebKitGTK 4.1** and **GTK 3**. The tray icon additionally needs
**libayatana-appindicator** (or libappindicator-gtk3) and a desktop with a
StatusNotifierItem host. KDE Plasma has one built in; GNOME needs the *AppIndicator and
KStatusNotifierItem Support* extension.

### AppImage: `Slate_<version>_amd64.AppImage`

```sh
chmod +x Slate_*_amd64.AppImage
./Slate_*_amd64.AppImage
```

- Self-contained: it bundles WebKitGTK, GTK and their dependencies (which is why it is about
  77 MB, against about 2 MB for the deb). It was built on Ubuntu 22.04, so it runs on
  distributions with glibc 2.35 or newer.
- **FUSE:** AppImages mount themselves with FUSE 2 (`libfuse.so.2`). If you get
  `dlopen(): error loading libfuse.so.2`, either install it (Arch: `sudo pacman -S fuse2`;
  Ubuntu 22.04+: `sudo apt install libfuse2` / `libfuse2t64`) or run without FUSE:
  `./Slate_*_amd64.AppImage --appimage-extract-and-run` (or set `APPIMAGE_EXTRACT_AND_RUN=1`).
- The AppImage has no automatic desktop integration. Use a tool such as Gear Lever or
  AppImageLauncher, or create a `.desktop` file yourself (see `packaging/linux/slate.desktop`,
  and set `Exec=` to the AppImage path).
- If you enable "Launch Slate when I sign in", the autostart entry points at the AppImage's
  current path. Moving the file breaks it; toggle the setting off and on again.

### Debian / Ubuntu: `Slate_<version>_amd64.deb`

```sh
sudo apt install ./Slate_*_amd64.deb
```

Dependencies are pulled in automatically: `libwebkit2gtk-4.1-0`, `libgtk-3-0` and
`libayatana-appindicator3-1` (Tauri declares the tray library as a hard dependency). Ubuntu
22.04 / Debian 12 or newer is needed for WebKitGTK 4.1. The package installs
`/usr/bin/slate`, `/usr/share/applications/Slate.desktop`, hicolor icons and Tauri's small
`libgsttauriasset.so` GStreamer plugin under `/usr/lib/Slate/`. An `.rpm` with the same
content can be built (`--bundles rpm`) but is not part of the release workflow.

### Arch Linux: PKGBUILD

`packaging/arch/PKGBUILD` builds from source. Until there is a public repository its
`source=` URL is a placeholder, so build from a local checkout:

```sh
sudo pacman -S --needed base-devel git rust nodejs npm webkit2gtk-4.1 gtk3 libayatana-appindicator
cd packaging/arch
SLATE_REPO="file://$(git rev-parse --show-toplevel)" SLATE_REF="branch=main" makepkg -si
```

It installs `/usr/bin/slate`, `/usr/share/applications/slate.desktop`, icons (32 to 512 px
plus scalable SVG) and the licence. `libayatana-appindicator` is an optional dependency, needed
for the tray icon.

### KDE Plasma 6 notes (X11 and Wayland)

- **X11:** the widget can be kept below other windows and out of the taskbar and pager using
  standard EWMH hints.
- **Wayland:** clients cannot choose their own position or stacking layer, so on Wayland the
  widget behaves as a normal window. You can approximate "on the desktop" with a KWin window
  rule (System Settings → Window Management → Window Rules: match window class `slate`, set
  *Keep below others*, *Skip taskbar*, *Skip pager*, and *Position* to remember).
- **Global shortcuts on Wayland** may not register from inside the app. If they fail, Slate
  explains why in Settings → Shortcuts, and you can bind `slate` actions in System Settings →
  Shortcuts instead.

What each mode really does, and how Slate detects it, is described in
**[PLATFORM.md](PLATFORM.md)**.

## Uninstall

Uninstalling never deletes your tasks unless you explicitly ask for it. Data folders are
listed in the [README](../README.md#where-your-data-lives) and in Settings → Data.

### Windows

1. **Settings → Apps → Installed apps → Slate → Uninstall**, or run
   `%LOCALAPPDATA%\Slate\uninstall.exe`.
2. Uninstalling removes the app, the Start Menu and desktop shortcuts, and the **autostart
   registration** (`HKCU\Software\Microsoft\Windows\CurrentVersion\Run\Slate` plus its
   Task Manager "Startup apps" state).
3. **Your data**: the uninstaller has a **"Delete the application data"** checkbox, which is
   unticked by default. Tick it to remove `%APPDATA%\app.slate.desktop` and
   `%LOCALAPPDATA%\app.slate.desktop` (database, backups, WebView cache and logs). Leave it
   unticked to keep your tasks for a later reinstall. A silent uninstall
   (`uninstall.exe /S`) keeps data unless you add `/DELETEAPPDATA`.
4. **MSI installs**: remove from *Installed apps* as above. The MSI uninstaller does not remove
   the autostart value or data, so turn off "Launch Slate when I sign in" first, or afterwards
   run `reg delete "HKCU\Software\Microsoft\Windows\CurrentVersion\Run" /v Slate /f`, and
   delete the data folders by hand if you want them gone.
5. **Portable**: turn off autostart in Settings, quit Slate, delete the exe, then optionally
   delete the data folders.

### Linux

Package managers remove only the files they installed. Per-user files (data, autostart
entry) are never touched by root-run package removal.

1. Turn off "Launch Slate when I sign in" (Settings → General) **before** removing Slate, or
   delete `~/.config/autostart/Slate.desktop` afterwards.
2. Remove the app:
   - Debian/Ubuntu: `sudo apt remove slate`
   - Arch: `sudo pacman -Rns slate`
   - AppImage: delete the `.AppImage` file and any `.desktop` file you created for it.
3. Optionally remove your data, including the database, backups, WebView cache and logs:

```sh
rm -rf ~/.local/share/app.slate.desktop ~/.cache/app.slate.desktop
```

Export a JSON backup first if you might want your history later (Settings → Data → Export).

## Building installers

See the README "Build from source" section for prerequisites.

```sh
npm ci
npx tauri build                         # all bundles for the host OS
npx tauri build --bundles nsis,msi      # Windows
npx tauri build --bundles deb,appimage  # Linux
# Windows offline installer (embeds WebView2 runtime installer):
npx tauri build --bundles nsis --config packaging/windows/tauri.offline.conf.json
```

- **Fixed-version WebView2** (fully self-contained, about 180 MB, not updated by Windows):
  download the *Fixed Version* runtime cab from Microsoft, extract it to
  `src-tauri/Microsoft.WebView2.FixedVersionRuntime.x64/` (don't commit it), then
  `npx tauri build --config packaging/windows/tauri.fixed-runtime.conf.json`. Use this only when
  required; the evergreen runtime receives security updates.
- **AppImage tooling** (linuxdeploy) is downloaded from GitHub on the first build. Where FUSE is
  unavailable (containers, CI), set `APPIMAGE_EXTRACT_AND_RUN=1`. On rolling distributions
  (Arch), linuxdeploy's bundled `strip` can fail on newer ELF sections. If it does, build with
  `NO_STRIP=true`.
- **Windows from Linux** (unofficial): Tauri supports cross-compiling the NSIS installer with
  `cargo-xwin` (target `x86_64-pc-windows-msvc`), which downloads the MSVC CRT and Windows SDK
  from Microsoft and needs `nsis`, `lld` and `llvm`. Building with the GNU target also works
  (`rustup target add x86_64-pc-windows-gnu`, `mingw-w64`, `nsis`, then
  `npx tauri build --target x86_64-pc-windows-gnu --bundles nsis`), but it ships
  `WebView2Loader.dll` next to the exe instead of linking it statically. MSI requires Windows
  (WiX). Release builds are made on Windows runners (`.github/workflows/release.yml`).
- Code signing is not configured. Tauri supports `bundle.windows.certificateThumbprint` or
  `signCommand` once a certificate exists.

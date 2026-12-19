# Installing Slate

The basics are in the README. This covers the other download options, uninstalling, and
building the installers yourself.

Nothing is code-signed. Check downloads against the `SHA256SUMS-*.txt` files on the release.

## Windows

Windows 10 (1809+) or 11, x64, with the WebView2 runtime (already there on Windows 11).

- **`Slate_<version>_x64-setup.exe`** (recommended): installs for your user only into
  `%LOCALAPPDATA%\Slate\`, no admin. Adds a Start Menu entry; the desktop shortcut is an
  unticked checkbox on the last page. If WebView2 is missing it downloads Microsoft's
  bootstrapper. Switches: `/S` silent, `/P` passive, `/NS` no desktop shortcut,
  `/D=<path>` install folder (must be last).
- **`Slate_<version>_x64-offline-setup.exe`**: same, with the WebView2 installer bundled
  (about 130 MB bigger) for machines without internet.
- **`Slate_<version>_x64_en-US.msi`**: per-machine into `C:\Program Files\Slate\`, needs admin.
  Always creates a desktop shortcut and doesn't remove the autostart entry on uninstall. Don't
  mix it with the NSIS install.
- **`Slate_<version>_x64-portable.zip`**: just `slate.exe`. Data still goes to `%APPDATA%`.

SmartScreen will say "Windows protected your PC". Click **More info → Run anyway**.

## Linux

You need WebKitGTK 4.1 and GTK 3. The tray needs libayatana-appindicator and a tray host
(built into KDE; GNOME needs the AppIndicator extension).

- **AppImage**: bundles WebKitGTK, built on Ubuntu 22.04 (glibc 2.35+). If it complains about
  `libfuse.so.2`, install `fuse2` / `libfuse2`, or run it with `--appimage-extract-and-run`.
  It doesn't add itself to your menu; use Gear Lever or AppImageLauncher, or copy
  `packaging/linux/slate.desktop`. If you move the file, toggle autostart off and on again.
- **.deb**: `sudo apt install ./Slate_<version>_amd64.deb`. Needs Ubuntu 22.04 / Debian 12 or newer.
- **Arch**: `packaging/arch/PKGBUILD` builds the tagged release from source:

  ```sh
  sudo pacman -S --needed base-devel git rust nodejs npm webkit2gtk-4.1 gtk3 libayatana-appindicator
  cd packaging/arch && makepkg -si
  ```

  To build your local checkout instead, prefix it with
  `SLATE_REPO="file://$(git rev-parse --show-toplevel)" SLATE_REF=branch=main`.

For KDE Wayland quirks (placement, global shortcuts) see [PLATFORM.md](PLATFORM.md).

## Uninstall

Uninstalling keeps your data unless you ask otherwise.

**Windows:** Settings → Apps → Slate → Uninstall. This removes the app, shortcuts and the
autostart entry. Tick "Delete the application data" to also remove your tasks, backups and
logs (`uninstall.exe /S /DELETEAPPDATA` for silent). For the MSI, turn off "Launch Slate when
I sign in" first, or remove it afterwards with
`reg delete "HKCU\Software\Microsoft\Windows\CurrentVersion\Run" /v Slate /f`.

**Linux:** turn off autostart first (or delete `~/.config/autostart/Slate.desktop` after), then
`sudo apt remove slate`, `sudo pacman -Rns slate`, or delete the AppImage. To remove your data:

```sh
rm -rf ~/.local/share/app.slate.desktop ~/.cache/app.slate.desktop
```

## Building installers

```sh
npm ci
npx tauri build                         # everything for this OS
npx tauri build --bundles nsis,msi      # Windows
npx tauri build --bundles deb,appimage  # Linux
npx tauri build --bundles nsis --config packaging/windows/tauri.offline.conf.json   # offline installer
```

- Fixed-version WebView2: extract Microsoft's Fixed Version runtime into
  `src-tauri/Microsoft.WebView2.FixedVersionRuntime.x64/` (ignored by git) and build with
  `--config packaging/windows/tauri.fixed-runtime.conf.json`.
- AppImage: linuxdeploy is downloaded on first build. Without FUSE set
  `APPIMAGE_EXTRACT_AND_RUN=1`. On Arch, if its `strip` fails, use `NO_STRIP=true`.
- Windows from Linux works with the GNU target (`mingw-w64`, `nsis`,
  `npx tauri build --target x86_64-pc-windows-gnu --bundles nsis`), but MSI needs Windows.
  Releases are built on GitHub's Windows runners (`.github/workflows/release.yml`).

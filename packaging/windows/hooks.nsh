; Slate NSIS installer hooks, wired in via bundle.windows.nsis.installerHooks in
; src-tauri/tauri.conf.json. These macros are inserted into Tauri's stock installer.nsi
; (tauri-bundler 2.11). Keep them small: anything bigger belongs in a custom template.

; Finish page: Tauri reuses the MUI "Show Readme" checkbox as "Create desktop shortcut",
; which is ticked by default. Slate lives on the desktop as a widget already, so the
; shortcut is opt-in: the box is shown but unticked. Silent (/S) and passive (/P) installs
; skip the finish page and still create the shortcut unless /NS is passed.
!macro NSIS_HOOK_PREFINISHPAGE
  !define MUI_FINISHPAGE_SHOWREADME_NOTCHECKED
!macroend

; Uninstall: remove the "Launch Slate when I sign in" registration written by
; tauri-plugin-autostart (auto-launch crate). It lives in HKCU and is named after the
; product name. Tauri 2.11's uninstaller already deletes the Run value; we repeat it
; (idempotent) so the guarantee does not depend on the template version, and also drop
; the Task Manager "Startup apps" toggle state that auto-launch keeps in StartupApproved.
; Skipped on updates (/UPDATE) so an in-place upgrade keeps the user's choice.
; User data (%APPDATA%\app.slate.desktop, %LOCALAPPDATA%\app.slate.desktop) is never
; touched here; Tauri removes it only if the user ticks "Delete the application data".
!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $UpdateMode <> 1
    DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "${PRODUCTNAME}"
    DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run" "${PRODUCTNAME}"
  ${EndIf}
!macroend

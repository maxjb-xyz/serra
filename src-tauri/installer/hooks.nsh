; Serra's NSIS installer hooks (Tauri `bundle.windows.nsis.installerHooks`).
;
; The installer runs elevated (per-machine install), so this is where Serra's audio engine gets
; set up: serra-engine-setup copies the APO to Program Files, registers it and enables it on every
; output device. It is safe to run again on updates; it only restarts Windows Audio if something
; changed. A failure never blocks the install: the engine can be turned on later from Settings.

!macro NSIS_HOOK_POSTINSTALL
  DetailPrint "Setting up Serra's audio engine..."
  nsExec::ExecToLog '"$INSTDIR\engine\serra-engine-setup.exe" install'
  Pop $0
  StrCmp $0 "0" +2 0
    DetailPrint "Serra's audio engine wasn't set up (code $0). You can turn it on later in Serra's Settings."
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  ; Stop Serra's bundled OpenRGB server if it was left running, so its files can be removed.
  nsExec::Exec `powershell -NoProfile -Command "Get-Process OpenRGB -ErrorAction SilentlyContinue | Where-Object { $$_.Path -like '$INSTDIR\openrgb\*' } | Stop-Process -Force"`
  Pop $0
  DetailPrint "Removing Serra's audio engine..."
  nsExec::ExecToLog '"$INSTDIR\engine\serra-engine-setup.exe" uninstall'
  Pop $0
!macroend

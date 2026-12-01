; FeatherClip for Windows: per-user installer (no admin rights), built by tools/build-windows.sh
; with makensis. Installs to %LOCALAPPDATA%\Programs\FeatherClip, adds a Start menu entry,
; can start FeatherClip at sign-in (the same Run value as Settings > Launch at startup) and
; registers an uninstaller in Settings > Apps. History and settings in %APPDATA%\FeatherClip
; are kept when uninstalling.
;
; makensis -DVERSION=0.8.0 -DARCH=arm64 -DSOURCE=<folder with FeatherClip.exe> -DOUTPUT=<setup.exe> installer.nsi
Unicode true
ManifestDPIAware true
RequestExecutionLevel user
SetCompressor /SOLID lzma

!include "MUI2.nsh"

Name "FeatherClip"
OutFile "${OUTPUT}"
InstallDir "$LOCALAPPDATA\Programs\FeatherClip"
InstallDirRegKey HKCU "Software\FeatherClip" "InstallDir"
BrandingText "FeatherClip ${VERSION}"
VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "FeatherClip"
VIAddVersionKey "FileDescription" "FeatherClip ${VERSION} setup"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "AGPL-3.0-or-later"

!define UNINSTALL "Software\Microsoft\Windows\CurrentVersion\Uninstall\FeatherClip"
!define MUI_ICON "FeatherClip.ico"
!define MUI_UNICON "FeatherClip.ico"
!define MUI_ABORTWARNING
!define MUI_COMPONENTSPAGE_NODESC
!define MUI_FINISHPAGE_RUN "$INSTDIR\FeatherClip.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Open FeatherClip"

!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

; A running copy holds the program file: close it first (it quits cleanly on taskkill).
!macro CloseRunning
  IfFileExists "$INSTDIR\FeatherClip.exe" 0 +3
  nsExec::Exec '"$INSTDIR\FeatherClip.exe" --quit'
  Sleep 800
  nsExec::Exec 'taskkill /IM FeatherClip.exe'
  Sleep 800
  nsExec::Exec 'taskkill /F /IM FeatherClip.exe'
!macroend

Section "FeatherClip" SectionApp
  SectionIn RO
  !insertmacro CloseRunning
  SetOutPath "$INSTDIR"
  File "${SOURCE}\FeatherClip.exe"
  File "${SOURCE}\LICENSE.txt"
  File "${SOURCE}\LiberationSans-LICENSE.txt"
  WriteUninstaller "$INSTDIR\Uninstall FeatherClip.exe"
  CreateShortcut "$SMPROGRAMS\FeatherClip.lnk" "$INSTDIR\FeatherClip.exe"
  WriteRegStr HKCU "Software\FeatherClip" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL}" "DisplayName" "FeatherClip"
  WriteRegStr HKCU "${UNINSTALL}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTALL}" "Publisher" "FeatherClip"
  WriteRegStr HKCU "${UNINSTALL}" "DisplayIcon" "$INSTDIR\FeatherClip.exe"
  WriteRegStr HKCU "${UNINSTALL}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL}" "UninstallString" '"$INSTDIR\Uninstall FeatherClip.exe"'
  WriteRegDWORD HKCU "${UNINSTALL}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL}" "NoRepair" 1
SectionEnd

Section "Start FeatherClip when I sign in" SectionStartup
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "FeatherClip" '"$INSTDIR\FeatherClip.exe" --background'
SectionEnd

Section "Uninstall"
  !insertmacro CloseRunning
  ExecWait '"$INSTDIR\FeatherClip.exe" --restore-win-v'
  ; "Work over administrator windows": the task and the copy in Program Files (asks for approval).
  IfFileExists "$PROGRAMFILES64\FeatherClip\FeatherClip.exe" 0 +2
    ExecWait '"$INSTDIR\FeatherClip.exe" --remove-admin'
  nsExec::Exec 'schtasks /delete /tn "FeatherClip (administrator)" /f'
  Delete "$SMPROGRAMS\FeatherClip.lnk"
  Delete "$INSTDIR\FeatherClip.exe"
  Delete "$INSTDIR\LICENSE.txt"
  Delete "$INSTDIR\LiberationSans-LICENSE.txt"
  Delete "$INSTDIR\Uninstall FeatherClip.exe"
  RMDir "$INSTDIR"
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "FeatherClip"
  DeleteRegKey HKCU "${UNINSTALL}"
  DeleteRegKey HKCU "Software\FeatherClip"
SectionEnd

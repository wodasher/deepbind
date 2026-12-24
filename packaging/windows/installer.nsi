; Installer for Windows (NSIS 3). Installs for the current user, without
; administrator rights, into a folder where the automatic update can replace
; deepbind.exe.
;
;   makensis -DVERSION=1.2.3 -DEXE=<deepbind.exe> -DICON=<deepbind.ico> \
;            -DOUT=<deepbind-setup.exe> installer.nsi
;
; Silent use: deepbind-setup.exe /S and uninstall.exe /S (exit code 2 when
; Deepbind is running).

Unicode true
!include MUI2.nsh
!include LogicLib.nsh
!include WinVer.nsh
!include x64.nsh

!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\Deepbind"
; Same name as in src/win32/instance.rs.
!define MUTEX "Local\Deepbind.SingleInstance.v1"

Name "Deepbind"
OutFile "${OUT}"
RequestExecutionLevel user
InstallDir "$LOCALAPPDATA\Programs\Deepbind"
SetCompressor /SOLID lzma
ManifestDPIAware true
BrandingText "Deepbind ${VERSION}"

VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "Deepbind"
VIAddVersionKey "CompanyName" "Deepbind"
VIAddVersionKey "FileDescription" "Deepbind installer"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" ""

!define MUI_ICON "${ICON}"
!define MUI_UNICON "${ICON}"
!define MUI_ABORTWARNING
!define MUI_WELCOMEFINISHPAGE_BITMAP "sidebar.bmp"
!define MUI_WELCOMEPAGE_TITLE "Install Deepbind ${VERSION}"
!define MUI_WELCOMEPAGE_TEXT "Deepbind is installed for your user only; no administrator rights are needed. Existing profiles and settings are kept.$\r$\n$\r$\nNewer versions are installed automatically by Deepbind itself."
!define MUI_COMPONENTSPAGE_NODESC
!define MUI_FINISHPAGE_RUN "$INSTDIR\deepbind.exe"
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

; Waits until Deepbind is closed. It is never closed by force: it may be
; holding keys for a macro.
!macro WaitUntilClosed
  ${Do}
    System::Call 'kernel32::OpenMutexW(i 0x100000, i 0, w "${MUTEX}") p .r0'
    ${If} $0 P= 0
      ${ExitDo}
    ${EndIf}
    System::Call 'kernel32::CloseHandle(p r0)'
    ${If} ${Cmd} `MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION \
      "Deepbind is running. Close it (also its icon next to the clock: right-click, Exit), then choose Retry." \
      /SD IDCANCEL IDCANCEL`
      SetErrorLevel 2
      Quit
    ${EndIf}
  ${Loop}
!macroend

Function .onInit
  ${IfNot} ${RunningX64}
  ${OrIfNot} ${AtLeastWin10}
    MessageBox MB_OK|MB_ICONSTOP "Deepbind needs 64-bit Windows 11." /SD IDOK
    SetErrorLevel 3
    Quit
  ${EndIf}
FunctionEnd

Section "Deepbind" SecApp
  SectionIn RO
  !insertmacro WaitUntilClosed
  SetOutPath "$INSTDIR"
  File "/oname=deepbind.exe" "${EXE}"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  CreateShortcut "$SMPROGRAMS\Deepbind.lnk" "$INSTDIR\deepbind.exe"

  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "Deepbind"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\deepbind.exe"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "Publisher" "Deepbind"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${UNINSTALL_KEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1
  ; No DisplayVersion: automatic updates replace only deepbind.exe, so it
  ; would soon be wrong. The app shows its version in Settings.
SectionEnd

Section "Desktop shortcut"
  CreateShortcut "$DESKTOP\Deepbind.lnk" "$INSTDIR\deepbind.exe"
SectionEnd

Section "Uninstall"
  !insertmacro WaitUntilClosed
  Delete "$INSTDIR\deepbind.exe"
  ; Left by an automatic update.
  Delete "$INSTDIR\deepbind.exe.old"
  Delete "$INSTDIR\deepbind.exe.new"
  Delete "$INSTDIR\uninstall.exe"
  ; Only if empty.
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\Deepbind.lnk"
  Delete "$DESKTOP\Deepbind.lnk"
  DeleteRegKey HKCU "${UNINSTALL_KEY}"
  DetailPrint "Profiles and settings are kept in $LOCALAPPDATA\Deepbind."
SectionEnd

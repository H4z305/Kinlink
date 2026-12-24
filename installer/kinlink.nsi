; Kinlink per-user installer. No administrator rights, no startup entry (Start with Windows is a
; setting inside the app and is off by default). Build with scripts\build-release.ps1, which passes
;   /DVERSION=x.y.z /DSRC=<folder with kinlink.exe and kl.exe> /DOUT=<installer path>
; Silent install:   Setup.exe /S /D=C:\Some\Folder          (/D= must come last, without quotes)
; Silent update:    Setup.exe /S /UPDATE [/R] /D=<current install folder>
; Silent uninstall: <folder>\uninstall.exe /S               (add _?=<folder> to wait for it)
; /ID=name keeps a test install apart from a real one (own Start Menu entry and uninstall entry).
Unicode true
!include "MUI2.nsh"
!include "FileFunc.nsh"
!include "LogicLib.nsh"

Name "Kinlink"
OutFile "${OUT}"
RequestExecutionLevel user
InstallDir "$LOCALAPPDATA\Programs\Kinlink"
BrandingText "Kinlink ${VERSION}"
SetCompressor /SOLID lzma
ShowInstDetails nevershow
VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "Kinlink"
VIAddVersionKey "FileDescription" "Kinlink installer"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"

!define UNINST "Software\Microsoft\Windows\CurrentVersion\Uninstall\Kinlink"
!define RUNKEY "Software\Microsoft\Windows\CurrentVersion\Run"
Var Id
Var Update
Var Relaunch

!define MUI_ABORTWARNING
!define MUI_FINISHPAGE_RUN "$INSTDIR\kinlink.exe"
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "Arabic"

Function .onInit
  ${GetParameters} $0
  ${GetOptions} $0 "/ID=" $Id
  StrCpy $Update 0
  StrCpy $Relaunch 0
  ClearErrors
  ${GetOptions} $0 "/UPDATE" $1
  ${IfNot} ${Errors}
    StrCpy $Update 1
  ${EndIf}
  ClearErrors
  ${GetOptions} $0 "/R" $1
  ${IfNot} ${Errors}
    StrCpy $Relaunch 1
  ${EndIf}
FunctionEnd

Section "Kinlink"
  SetOutPath "$INSTDIR"
  ; An update starts while the old window is still closing: wait up to 20 s for it to let go.
  ${If} $Update == 1
    StrCpy $2 0
    ${Do}
      ClearErrors
      FileOpen $1 "$INSTDIR\kinlink.exe" a
      ${IfNot} ${Errors}
        FileClose $1
        ${Break}
      ${EndIf}
      Sleep 500
      IntOp $2 $2 + 1
    ${LoopUntil} $2 >= 40
  ${EndIf}
  File "${SRC}\kinlink.exe"
  ; kl.exe may be running: agents use it as a tool, and a tab in Orca holds it. A running program can't be replaced, but it
  ; can be renamed. The old one goes at the next update, or with the uninstaller.
  Delete "$INSTDIR\kl-old*.exe"
  Delete "$INSTDIR\kl.exe"
  ${If} ${FileExists} "$INSTDIR\kl.exe"
    StrCpy $2 0
    ${Do}
      ClearErrors
      Rename "$INSTDIR\kl.exe" "$INSTDIR\kl-old$2.exe"
      ${IfNot} ${Errors}
        ${Break}
      ${EndIf}
      IntOp $2 $2 + 1
    ${LoopUntil} $2 >= 20
  ${EndIf}
  File "${SRC}\kl.exe"
  File "${SRC}\kinlink-box.tar"
  File "${SRC}\LICENSE.txt"
  File "${SRC}\NOTICE.txt"
  File "${SRC}\THIRD-PARTY-NOTICES.md"
  FileOpen $1 "$INSTDIR\version.txt" w
  FileWrite $1 "${VERSION}"
  FileClose $1
  FileOpen $1 "$INSTDIR\install-id.txt" w
  FileWrite $1 "$Id"
  FileClose $1
  WriteUninstaller "$INSTDIR\uninstall.exe"
  CreateShortcut "$SMPROGRAMS\Kinlink$Id.lnk" "$INSTDIR\kinlink.exe"
  WriteRegStr HKCU "${UNINST}$Id" "DisplayName" "Kinlink$Id"
  WriteRegStr HKCU "${UNINST}$Id" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINST}$Id" "Publisher" "Kinlink"
  WriteRegStr HKCU "${UNINST}$Id" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINST}$Id" "DisplayIcon" "$INSTDIR\kinlink.exe"
  WriteRegStr HKCU "${UNINST}$Id" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${UNINST}$Id" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNINST}$Id" "NoModify" 1
  WriteRegDWORD HKCU "${UNINST}$Id" "NoRepair" 1
  ${If} $Relaunch == 1
    Exec '"$INSTDIR\kinlink.exe"'
  ${EndIf}
SectionEnd

Section "Uninstall"
  FileOpen $1 "$INSTDIR\install-id.txt" r
  ${IfNot} ${Errors}
    FileRead $1 $Id
    FileClose $1
  ${EndIf}
  ; Claude Code must not be left with a status line that calls a program that is gone.
  ${If} $Id == ""
    nsExec::Exec '"$INSTDIR\kl.exe" --home "$APPDATA\Kinlink" claude-usage --off'
    Pop $0
  ${EndIf}
  Delete "$INSTDIR\kinlink.exe"
  Delete "$INSTDIR\kl.exe"
  Delete "$INSTDIR\kinlink-box.tar"
  Delete "$INSTDIR\kl-old*.exe"
  Delete "$INSTDIR\LICENSE.txt"
  Delete "$INSTDIR\NOTICE.txt"
  Delete "$INSTDIR\THIRD-PARTY-NOTICES.md"
  Delete "$INSTDIR\version.txt"
  Delete "$INSTDIR\install-id.txt"
  Delete "$SMPROGRAMS\Kinlink$Id.lnk"
  ; Remove the "Start with Windows" entry only if it points at this install.
  ${If} $Id == ""
    ReadRegStr $0 HKCU "${RUNKEY}" "Kinlink"
    StrLen $2 "$INSTDIR"
    IntOp $2 $2 + 1
    StrCpy $3 $0 $2 1
    ${If} $3 == "$INSTDIR"
      DeleteRegValue HKCU "${RUNKEY}" "Kinlink"
    ${EndIf}
  ${EndIf}
  DeleteRegKey HKCU "${UNINST}$Id"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
SectionEnd

Unicode true
RequestExecutionLevel user
SetCompressor zlib
!include MUI2.nsh
!include x64.nsh
!include FileFunc.nsh
Var Portable
!define UNKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\AnchorDesktop"
!define MUI_ICON "..\assets\icon.ico"
!define MUI_UNICON "..\assets\icon.ico"
!define MUI_ABORTWARNING
Name "Anchor"
OutFile "${OUTPUT}"
InstallDir "$LOCALAPPDATA\Programs\Anchor"
InstallDirRegKey HKCU "${UNKEY}" "InstallLocation"
VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "Anchor"
VIAddVersionKey "FileDescription" "Anchor Setup"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "Anchor"
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\Anchor.exe"
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "SimpChinese"
!insertmacro MUI_LANGUAGE "English"

Function .onInit
  ${GetParameters} $0
  ClearErrors
  ${GetOptions} $0 "/PORTABLE" $1
  IfErrors +2
    StrCpy $Portable "yes"
  ${IfNot} ${RunningX64}
    MessageBox MB_OK|MB_ICONSTOP "Anchor requires 64-bit Windows." /SD IDOK
    Abort
  ${EndIf}
FunctionEnd

Section
  SetShellVarContext current
  SetOutPath "$INSTDIR"
  File /oname=FONT-LICENSE.txt "..\assets\fonts\OFL.txt"
  File /oname=Outfit-OFL.txt "..\assets\fonts\cerulean\Outfit-LICENSE.txt"
  File /oname=DMSans-OFL.txt "..\assets\fonts\cerulean\DMSans-LICENSE.txt"
  File /oname=DMMono-OFL.txt "..\assets\fonts\cerulean\DMMono-LICENSE.txt"
  File /oname=Anchor.exe "${PAYLOAD}"
  File /oname=anchor_report.py "..\plugins\codex\anchor-report\scripts\report.py"
  SetOutPath "$INSTDIR\runtime"
  File "${RUNTIME}\deepseek-harness-sdk-runtime-win-x64.exe"
  File "${RUNTIME}\LICENSE"
  File "${RUNTIME}\THIRD_PARTY_NOTICES.md"
  SetOutPath "$INSTDIR"
  ${If} $Portable == "yes"
    Goto extracted
  ${EndIf}
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateShortCut "$SMPROGRAMS\Anchor.lnk" "$INSTDIR\Anchor.exe"
  CreateShortCut "$DESKTOP\Anchor.lnk" "$INSTDIR\Anchor.exe"
  WriteRegStr HKCU "${UNKEY}" "DisplayName" "Anchor"
  WriteRegStr HKCU "${UNKEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNKEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNKEY}" "DisplayIcon" "$INSTDIR\Anchor.exe"
  WriteRegStr HKCU "${UNKEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegStr HKCU "${UNKEY}" "QuietUninstallString" '"$INSTDIR\Uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNKEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNKEY}" "NoRepair" 1
  extracted:
SectionEnd

Section "Uninstall"
  SetShellVarContext current
  ClearErrors
  Delete "$INSTDIR\Anchor.exe"
  IfErrors 0 +3
    MessageBox MB_OK|MB_ICONEXCLAMATION "Please close Anchor and retry." /SD IDOK
    Abort
  Delete "$INSTDIR\anchor_report.py"
  Delete "$INSTDIR\FONT-LICENSE.txt"
  Delete "$INSTDIR\Outfit-OFL.txt"
  Delete "$INSTDIR\DMSans-OFL.txt"
  Delete "$INSTDIR\DMMono-OFL.txt"
  Delete "$INSTDIR\runtime\deepseek-harness-sdk-runtime-win-x64.exe"
  Delete "$INSTDIR\runtime\LICENSE"
  Delete "$INSTDIR\runtime\THIRD_PARTY_NOTICES.md"
  RMDir "$INSTDIR\runtime"
  Delete "$DESKTOP\Anchor.lnk"
  Delete "$SMPROGRAMS\Anchor.lnk"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  DeleteRegKey HKCU "${UNKEY}"
SectionEnd

Unicode true
!include "LogicLib.nsh"
!include "FileFunc.nsh"
!include "MUI2.nsh"
Name "DeckManager"
OutFile "..\target\release\register.exe"
RequestExecutionLevel user
SilentInstall silent
InstallDir "$LOCALAPPDATA\Programs\DeckManager"
Icon "..\DeckManager.ico"
!define MUI_UNICON "..\DeckManager.ico"
!define REG "Software\Microsoft\Windows\CurrentVersion\Uninstall\DeckManager"
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "PortugueseBR"
VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "DeckManager"
VIAddVersionKey "FileDescription" "DeckManager · Integração com o Windows"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "DeckManager"

Section "Register"
 SetShellVarContext current
 IfFileExists "$INSTDIR\DeckManager.exe" 0 failed
 SetOutPath "$INSTDIR"
 ClearErrors
 WriteUninstaller "$INSTDIR\Uninstall.exe"
 IfErrors failed
 ${GetParameters} $0
 ClearErrors
 ${GetOptions} $0 "/TESTONLY" $1
 IfErrors +2
 Goto done
 ClearErrors
 ${GetOptions} $0 "/UPDATE" $1
 IfErrors +2
 Goto register
 ClearErrors
 CreateShortcut "$SMPROGRAMS\DeckManager.lnk" "$INSTDIR\DeckManager.exe" "" "$INSTDIR\DeckManager.ico"
 IfErrors failed
 ${GetOptions} $0 "/NODESKTOP" $1
 IfErrors desktop
 Delete "$DESKTOP\DeckManager.lnk"
 Goto register
 desktop:
 ClearErrors
 CreateShortcut "$DESKTOP\DeckManager.lnk" "$INSTDIR\DeckManager.exe" "" "$INSTDIR\DeckManager.ico"
 IfErrors failed
 register:
 ClearErrors
 WriteRegStr HKCU "${REG}" "DisplayName" "DeckManager"
 WriteRegStr HKCU "${REG}" "DisplayVersion" "${VERSION}"
 WriteRegStr HKCU "${REG}" "DisplayIcon" "$INSTDIR\DeckManager.exe"
 WriteRegStr HKCU "${REG}" "InstallLocation" "$INSTDIR"
 WriteRegStr HKCU "${REG}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
 WriteRegDWORD HKCU "${REG}" "NoModify" 1
 WriteRegDWORD HKCU "${REG}" "NoRepair" 1
 IfErrors failed
 done:
 SetErrorLevel 0
 Goto finish
 failed:
 SetErrorLevel 1
 finish:
SectionEnd

Section "Uninstall"
 SetShellVarContext current
 ReadRegStr $0 HKCU "${REG}" "InstallLocation"
 StrCmp "$INSTDIR" "$0" 0 stop
 ${GetFileName} "$INSTDIR" $1
 StrCmp "$1" "DeckManager" 0 stop
 IfFileExists "$INSTDIR\DeckManager.exe" 0 stop
 ClearErrors
 Delete "$INSTDIR\DeckManager.exe"
 IfErrors stop
 Delete "$SMSTARTUP\DeckManager - Startup.lnk"
 Delete "$SMPROGRAMS\DeckManager.lnk"
 Delete "$DESKTOP\DeckManager.lnk"
 DeleteRegKey HKCU "${REG}"
 Delete "$INSTDIR\DeckManager.ico"
 Delete "$INSTDIR\LICENSE"
 Delete "$INSTDIR\NOTICE.txt"
 Delete "$INSTDIR\THIRD_PARTY.md"
 Delete "$INSTDIR\Uninstall.exe"
 RMDir /r "$INSTDIR\engines"
 RMDir /r "$INSTDIR\DeckManager.exe.WebView2"
 RMDir "$INSTDIR"
 Goto finished
 stop:
 MessageBox MB_OK "Confira a pasta de instalação e feche o DeckManager pela bandeja antes de desinstalar." /SD IDOK
 Abort
 finished:
SectionEnd

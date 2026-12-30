; Installer: makensis setup\AWBack.nsi, after the programs are in dist. Writes dist\AWBack-setup.exe.
Unicode true
!include MUI2.nsh
!include Sections.nsh
!searchparse /file ..\Cargo.toml 'version = "' VERSION '"'
!define UNINSTALL "Software\Microsoft\Windows\CurrentVersion\Uninstall\AWBack"

Name AWBack
OutFile ..\dist\AWBack-setup.exe
InstallDir $PROGRAMFILES64\AWBack
InstallDirRegKey HKLM "${UNINSTALL}" InstallLocation
RequestExecutionLevel admin
SetCompressor /SOLID lzma

!define MUI_ICON ..\gui\icons\icon.ico
!define MUI_COMPONENTSPAGE_SMALLDESC
!define MUI_FINISHPAGE_RUN $INSTDIR\AWBack-gui.exe
!define MUI_PAGE_CUSTOMFUNCTION_SHOW MirrorChecks
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE Farsi
!insertmacro MUI_LANGUAGE English

LangString CLOUD ${LANG_FARSI} "نسخه ابری: فضای S3 و سرور خودتان"
LangString CLOUD ${LANG_ENGLISH} "Cloud copy: S3 and your own server"
LangString GOOGLE ${LANG_FARSI} "نسخه ابری: گوگل درایو"
LangString GOOGLE ${LANG_ENGLISH} "Cloud copy: Google Drive"
LangString ABOUT_MAIN ${LANG_FARSI} "خود برنامه"
LangString ABOUT_MAIN ${LANG_ENGLISH} "The program itself"
LangString ABOUT_CLOUD ${LANG_FARSI} "حدود ۱۴ مگابایت از اینترنت دریافت می‌شود. بعداً هم از «تنظیمات برنامه» می‌شود گرفت."
LangString ABOUT_CLOUD ${LANG_ENGLISH} "Downloads about 14 MB. You can also get it later in “Program settings”."
LangString ABOUT_GOOGLE ${LANG_FARSI} "حدود ۴۶ مگابایت از اینترنت دریافت می‌شود و بخش بالا را هم در بر دارد."
LangString ABOUT_GOOGLE ${LANG_ENGLISH} "Downloads about 46 MB, which includes the part above."
LangString NO_TOOLS ${LANG_FARSI} "ابزار نسخه ابری دریافت نشد. خود برنامه نصب شده است؛ ابزار را بعداً از «تنظیمات برنامه» بگیرید."
LangString NO_TOOLS ${LANG_ENGLISH} "The tools for the cloud copy were not downloaded. The program itself is installed; get the tools later in “Program settings”."

Section AWBack MAIN
  SectionIn RO
  SetOutPath $INSTDIR
  File ..\dist\AWBack.exe ..\dist\AWBack-gui.exe
  File /r ..\dist\wimlib
  WriteUninstaller $INSTDIR\uninstall.exe
  SetShellVarContext all
  CreateShortcut $SMPROGRAMS\AWBack.lnk $INSTDIR\AWBack-gui.exe
  WriteRegStr HKLM "${UNINSTALL}" DisplayName AWBack
  WriteRegStr HKLM "${UNINSTALL}" DisplayVersion ${VERSION}
  WriteRegStr HKLM "${UNINSTALL}" DisplayIcon $INSTDIR\AWBack-gui.exe
  WriteRegStr HKLM "${UNINSTALL}" InstallLocation $INSTDIR
  WriteRegStr HKLM "${UNINSTALL}" UninstallString '"$INSTDIR\uninstall.exe"'
SectionEnd

!macro GET_TOOLS option
  nsExec::ExecToLog '"$INSTDIR\AWBack.exe" cloud tools ${option}'
  Pop $0
  ${If} $0 != 0
    MessageBox MB_ICONEXCLAMATION $(NO_TOOLS) /SD IDOK
  ${EndIf}
!macroend

Section /o $(CLOUD) TOOLS
  AddSize 39066 ; KB of restic.exe
  !insertmacro GET_TOOLS ""
SectionEnd

Section /o $(GOOGLE) TOOLS_GOOGLE
  AddSize 82448 ; KB of rclone.exe
  !insertmacro GET_TOOLS --google
SectionEnd

!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${MAIN} $(ABOUT_MAIN)
  !insertmacro MUI_DESCRIPTION_TEXT ${TOOLS} $(ABOUT_CLOUD)
  !insertmacro MUI_DESCRIPTION_TEXT ${TOOLS_GOOGLE} $(ABOUT_GOOGLE)
!insertmacro MUI_FUNCTION_DESCRIPTION_END

Function .onInit
  SetRegView 64
  !insertmacro MUI_LANGDLL_DISPLAY
FunctionEnd

; Google Drive needs both tools.
Function .onSelChange
  ${If} ${SectionIsSelected} ${TOOLS_GOOGLE}
    !insertmacro SelectSection ${TOOLS}
  ${EndIf}
FunctionEnd

; Windows mirrors the whole list in Persian, the check marks too; pictures that are mirrored already come out right.
Function MirrorChecks
  ${If} $(^RTL) == 1
    InitPluginsDir
    File /oname=$PLUGINSDIR\checks.bmp checks-rtl.bmp
    System::Call 'comctl32::ImageList_LoadImageW(p 0, w "$PLUGINSDIR\checks.bmp", i 16, i 0, i 0xFF00FF, i 0, i 0x10) p .r0'
    FindWindow $1 "#32770" "" $HWNDPARENT
    GetDlgItem $1 $1 1032
    SendMessage $1 0x1109 2 $0 ; TVM_SETIMAGELIST, TVSIL_STATE
  ${EndIf}
FunctionEnd

Function un.onInit
  SetRegView 64
FunctionEnd

; Backups, their log and the settings stay. Schedules of a copy of AWBack in another folder stay too.
Section Uninstall
  nsExec::ExecToLog `powershell -NoProfile -Command "Get-ScheduledTask 'AWBack*' | Where-Object { $$_.Actions.Execute -like '$INSTDIR\*' } | Unregister-ScheduledTask -Confirm:$$false"`
  Pop $0
  ; What "Program settings" may have told Windows Defender.
  nsExec::ExecToLog `powershell -NoProfile -Command "Remove-MpPreference -ExclusionProcess '$INSTDIR\AWBack.exe','$INSTDIR\wimlib\wimlib-imagex.exe'"`
  Pop $0
  Delete $INSTDIR\AWBack.exe
  Delete $INSTDIR\AWBack-gui.exe
  Delete $INSTDIR\uninstall.exe
  RMDir /r $INSTDIR\wimlib
  RMDir /r $INSTDIR\cloud
  RMDir $INSTDIR
  SetShellVarContext all
  Delete $SMPROGRAMS\AWBack.lnk
  DeleteRegKey HKLM "${UNINSTALL}"
SectionEnd

; Installs the program for the current user, without administrator rights.
; windows.sh passes VERSION, SOURCE and TARGET.
Unicode true
!include MUI2.nsh

!define TITLE "LANGTU LT75 Pro"
!define PROGRAM "langtu-screen.exe"
!define UNINSTALL "Software\Microsoft\Windows\CurrentVersion\Uninstall\langtu-screen"

Name "${TITLE}"
OutFile "${TARGET}"
RequestExecutionLevel user
SetCompressor /SOLID lzma

!define MUI_FINISHPAGE_RUN "$INSTDIR\${PROGRAM}"
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "Russian"

LangString RUNNING ${LANG_ENGLISH} "Close ${TITLE} and try again."
LangString RUNNING ${LANG_RUSSIAN} "Закрой ${TITLE} и повтори."

; Always the same folder, because it is emptied before the files are copied.
Function .onInit
  StrCpy $INSTDIR "$LOCALAPPDATA\Programs\langtu-screen"
FunctionEnd

; A running program cannot be replaced, and a half-replaced one does not start.
!macro STOP_IF_RUNNING
  IfFileExists "$INSTDIR\${PROGRAM}" 0 free
  ClearErrors
  FileOpen $0 "$INSTDIR\${PROGRAM}" a
  IfErrors 0 close
  MessageBox MB_ICONEXCLAMATION "$(RUNNING)" /SD IDOK
  Abort
close:
  FileClose $0
free:
!macroend

Section
  !insertmacro STOP_IF_RUNNING
  ; The folder holds only the program. The settings are in %LOCALAPPDATA%\langtu-screen.
  RMDir /r "$INSTDIR"
  SetOutPath "$INSTDIR"
  File /r "${SOURCE}\*"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  CreateShortcut "$SMPROGRAMS\${TITLE}.lnk" "$INSTDIR\${PROGRAM}"
  WriteRegStr HKCU "${UNINSTALL}" "DisplayName" "${TITLE}"
  WriteRegStr HKCU "${UNINSTALL}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTALL}" "DisplayIcon" "$INSTDIR\${PROGRAM}"
  WriteRegStr HKCU "${UNINSTALL}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegDWORD HKCU "${UNINSTALL}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL}" "NoRepair" 1
SectionEnd

Section "Uninstall"
  IfFileExists "$INSTDIR\${PROGRAM}" +2
    Abort
  !insertmacro STOP_IF_RUNNING
  RMDir /r "$INSTDIR"
  Delete "$SMPROGRAMS\${TITLE}.lnk"
  DeleteRegKey HKCU "${UNINSTALL}"
SectionEnd

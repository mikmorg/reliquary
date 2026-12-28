; The installer is downloaded under a name that carries the invitation:
;   Family archive setup (river-apple-seven-moon at host).exe
; Note that name down, so that the app knows who it is for when it starts.
!macro NSIS_HOOK_POSTINSTALL
  FileOpen $0 "$INSTDIR\invite.txt" w
  FileWriteUTF16LE $0 "$EXEFILE"
  FileClose $0
  ${If} $OneClick = 1
    Call RunMainBinary
  ${EndIf}
!macroend

; A relative opens the file and is in the app: no pages about closing other
; programs, folders and shortcuts, which nobody needs to decide. Opened by hand,
; the installer behaves as it does when it is told to be brief, and starts the
; app at the end. Silent installs and updates come with their own switches.
!macro NSIS_HOOK_PREFINISHPAGE
  Var OneClick
  Function OneClickInit
    ${If} $PassiveMode != 1
      StrCpy $PassiveMode 1
      StrCpy $OneClick 1
      ; Over an earlier one it is an update in place. Otherwise the old program
      ; is removed first, in a window that says "Uninstalling".
      ; An update makes no shortcuts, so it must really be one. An entry left
      ; behind by a program that is gone is not: taken for an update it would
      ; leave nothing to click, and taken for an earlier program its missing
      ; uninstaller would stop everything with an error. It is cleared away.
      ReadRegStr $0 SHCTX "${UNINSTKEY}" "UninstallString"
      ReadRegStr $1 SHCTX "${UNINSTKEY}" "InstallLocation"
      ${If} $0 != ""
        ; the place is written down in quotation marks
        StrCpy $2 $1 1
        ${If} $2 == '"'
          StrCpy $1 $1 -1 1
        ${EndIf}
        ${If} ${FileExists} "$INSTDIR\${MAINBINARYNAME}.exe"
          StrCpy $UpdateMode 1
        ${ElseIf} $1 != ""
        ${AndIf} ${FileExists} "$1\${MAINBINARYNAME}.exe"
          StrCpy $UpdateMode 1
        ${Else}
          DeleteRegKey SHCTX "${UNINSTKEY}"
        ${EndIf}
      ${EndIf}
    ${EndIf}
  FunctionEnd
!macroend
!define MUI_CUSTOMFUNCTION_GUIINIT OneClickInit

!macro NSIS_HOOK_PREUNINSTALL
  ; The app has no "Quit", so it is always running when somebody removes it.
  ; Close it here, or they are asked whether to "kill" it.
  nsis_tauri_utils::KillProcessCurrentUser "${MAINBINARYNAME}.exe"
  Pop $0
  Sleep 800
  Delete "$INSTDIR\invite.txt"
!macroend

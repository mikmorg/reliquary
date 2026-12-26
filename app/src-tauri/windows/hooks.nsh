; The installer is downloaded under a name that carries the invitation:
;   Family archive setup (river-apple-seven-moon at host).exe
; Note that name down, so that the app knows who it is for when it starts.
!macro NSIS_HOOK_POSTINSTALL
  FileOpen $0 "$INSTDIR\invite.txt" w
  FileWriteUTF16LE $0 "$EXEFILE"
  FileClose $0
!macroend
!macro NSIS_HOOK_PREUNINSTALL
  Delete "$INSTDIR\invite.txt"
!macroend

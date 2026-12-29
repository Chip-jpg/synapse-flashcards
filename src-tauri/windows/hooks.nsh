; Hooks for the uninstaller that Tauri builds (bundle.windows.nsis in tauri.conf.json).
;
; Tauri's "Delete the application data" box removes only the folders named after
; the app's identifier. The study data is in %APPDATA%\synapse (see db.rs), so it
; is removed here, and only when all of this is certain:
; - the box was ticked, on a page the user saw (not silent, not passive);
; - this isn't an update. An installer that finds Synapse already there runs its
;   uninstaller in place, with no /UPDATE. Started any other way, an uninstaller
;   first copies itself to a "~nsu" temporary folder and runs from there;
; - this copy of Synapse is the one this Windows user installed.
; Anything uncertain keeps the data.

Var DeleteStudyData

; Decided before the uninstaller removes the registry entry it relies on.
!macro NSIS_HOOK_PREUNINSTALL
  StrCpy $DeleteStudyData 0
  ${GetFileName} "$EXEDIR" $R0
  StrCpy $R0 $R0 4
  ReadRegStr $R1 HKCU "${UNINSTKEY}" "UninstallString"
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
  ${AndIf} $PassiveMode <> 1
  ${AndIfNot} ${Silent}
  ${AndIf} $R0 == "~nsu"
  ${AndIf} $R1 == "$\"$INSTDIR\uninstall.exe$\""
    StrCpy $DeleteStudyData 1
  ${EndIf}
!macroend

; Deletes the files matching `files` directly in `folder`, then the folder if
; that emptied it. A folder that is a link is left alone, so nothing outside the
; data folder is touched (RMDir /r would follow it).
!macro DeleteOwnFiles folder files
  ${GetFileAttributes} "${folder}" "REPARSE_POINT" $R0
  ${If} $R0 == "0"
    Delete "${folder}\${files}"
    RMDir "${folder}"
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $DeleteStudyData = 1
    SetShellVarContext current
    ${GetFileAttributes} "$APPDATA\synapse" "REPARSE_POINT" $R0
    ${If} $APPDATA != ""
    ${AndIf} $R0 == "0"
      ; Only what Synapse writes there: a backup saved in the folder stays.
      Delete "$APPDATA\synapse\synapse.sqlite"
      Delete "$APPDATA\synapse\synapse.sqlite-journal"
      Delete "$APPDATA\synapse\synapse.sqlite-wal"
      Delete "$APPDATA\synapse\synapse.sqlite-shm"
      !insertmacro DeleteOwnFiles "$APPDATA\synapse\assets" "*.*"
      ${GetFileAttributes} "$APPDATA\synapse\import-workspace" "REPARSE_POINT" $R0
      ${If} $R0 == "0"
        !insertmacro DeleteOwnFiles "$APPDATA\synapse\import-workspace\staged-assets" "*.*"
      ${EndIf}
      !insertmacro DeleteOwnFiles "$APPDATA\synapse\import-workspace" "*.sqlite*"
      RMDir "$APPDATA\synapse"
    ${EndIf}
  ${EndIf}

  ; Never let a ticked box pass for deleted data that is still there.
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
  ${AndIf} $PassiveMode <> 1
  ${AndIfNot} ${Silent}
    SetShellVarContext current
    ${If} ${FileExists} "$APPDATA\synapse\*.*"
      MessageBox MB_OK|MB_ICONINFORMATION "Synapse's study data folder is still on this computer:$\n$\n$APPDATA\synapse$\n$\nIf you don't need it any more, delete it yourself."
    ${EndIf}
  ${EndIf}
!macroend

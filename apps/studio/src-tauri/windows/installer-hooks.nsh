; SPDX-License-Identifier: AGPL-3.0-only
; SPDX-FileCopyrightText: 2026 The WeaveSignal contributors
;
; The Windows installer's hooks (tauri.conf.json, bundle > windows > nsis > installerHooks):
; macros the Tauri bundler's installer script inserts where it says `!ifmacrodef NSIS_HOOK_…`.
; Read against the script the pinned Tauri CLI 2.12.4 writes (its bundler's installer.nsi):
; this file is included near the top, after LogicLib and before the script's own variables,
; and a macro's lines are only read where it is inserted, so the hook may use the variables
; the script declares further down.
;
; One hook: uninstalling with "Delete the application data" ticked also removes what the app
; saved in Windows Credential Manager (ADR-0301). Until 1.3.3 the box removed the app's two
; data folders and left every saved sign-in behind.
;
; What the app saves there (src/stations.rs, src/bridge.rs): generic credentials, written by
; the keyring crate under the target name `<account>.<service>`. The service is
; `weavesignal-studio`; the accounts are each station's address (one per station in the list),
; `bridge-show-key` and `bridge-local-password`. Builds from before the app was renamed used
; the service `radstudio-studio`. The service is the END of the name, and Windows' own filter
; takes only a beginning, so every generic credential of this user is read and its ending
; compared here. That also finds entries no list names any more: a station removed by an
; older uninstall, or left by a build whose list is gone.
;
; When it runs: only where the script itself deletes the app's data, on the same two
; conditions (its "Delete app data if the checkbox is selected and if not updating").
;   - The box unticked: $DeleteAppDataCheckboxState is 0. Nothing is removed.
;   - A passive (/P) or silent (/S) uninstall: the page with the box is never shown, the
;     variable stays empty, which compares as 0. Nothing is removed.
;   - The app's own updater: the installer runs with /UPDATE and does not run the
;     uninstaller at all; were it run, $UpdateMode is 1. Nothing is removed.
;   - A newer installer's "Uninstall before installing": it runs this uninstaller with its
;     pages, the box unticked as always. Nothing is removed unless the person ticks the box
;     there, which deletes the list of stations too; the sign-ins then go with it.
;
; The uninstaller is the installed version's own (the installer writes it on every install and
; every update), so this runs for any uninstall once 1.3.4 or later has been installed, and
; never when a 1.3.3 or older uninstaller is the one that runs.
;
; The install mode is currentUser: the uninstaller runs as the person who installed, so the
; credentials it reads are theirs. Under perMachine it could run as an administrator's
; account and would read that account's instead.
;
; Nothing here can stop or fail the uninstall: a call that fails leaves the rest as it was.

!define /ifndef WEAVESIGNAL_CRED_TYPE_GENERIC 1

; The walk over Windows' array below needs the size of a pointer in the installer's own
; process, which NSIS 3 names. Without it the walk would read the wrong places, so a build
; with an NSIS that does not name it stops here.
!ifndef NSIS_PTR_SIZE
  !error "installer-hooks.nsh needs NSIS 3 (NSIS_PTR_SIZE is not defined)"
!endif

; Delete the credential named in $7 when its name ends with `ending`. Uses $8; counts in $9.
!macro WeaveSignalForgetIfEndsWith ending
  StrLen $8 "${ending}"
  IntOp $8 0 - $8
  ; The last characters of the name, as many as the ending has (the whole name when shorter).
  StrCpy $8 $7 "" $8
  ${If} $8 == "${ending}"
    ; BOOL CredDeleteW(LPCWSTR TargetName, DWORD Type, DWORD Flags)
    System::Call 'advapi32::CredDeleteW(w r7, i ${WEAVESIGNAL_CRED_TYPE_GENERIC}, i 0) i .r8'
    ${If} $8 <> 0
      IntOp $9 $9 + 1
    ${EndIf}
  ${EndIf}
!macroend

; Remove every credential the app saved for this user.
;   $0 the call's answer      $1 how many credentials   $2 the array Windows allocated
;   $3 the index              $4 the address of an entry  $5 the credential it points to
;   $6 its type               $7 its target name         $8 scratch   $9 how many were removed
!macro WeaveSignalForgetSignIns
  Push $0
  Push $1
  Push $2
  Push $3
  Push $4
  Push $5
  Push $6
  Push $7
  Push $8
  Push $9
  StrCpy $0 0
  StrCpy $1 0
  StrCpy $2 0
  StrCpy $9 0
  ; BOOL CredEnumerateW(LPCWSTR Filter, DWORD Flags, DWORD *Count, PCREDENTIALW **Credential)
  ; No filter: all of this user's credentials. It answers 0 when there are none.
  System::Call 'advapi32::CredEnumerateW(p 0, i 0, *i .r1, *p .r2) i .r0'
  ${If} $0 <> 0
  ${AndIf} $2 P<> 0
    StrCpy $3 0
    ${While} $3 < $1
      ; The array holds one pointer for each credential.
      IntOp $4 $3 * ${NSIS_PTR_SIZE}
      IntPtrOp $4 $2 + $4
      System::Call '*$4(p .r5)'
      ${If} $5 P<> 0
        ; CREDENTIALW begins: DWORD Flags; DWORD Type; LPWSTR TargetName.
        StrCpy $6 0
        StrCpy $7 ""
        System::Call '*$5(i, i .r6, w .r7)'
        ${If} $6 = ${WEAVESIGNAL_CRED_TYPE_GENERIC}
          !insertmacro WeaveSignalForgetIfEndsWith ".weavesignal-studio"
          !insertmacro WeaveSignalForgetIfEndsWith ".radstudio-studio"
        ${EndIf}
      ${EndIf}
      IntOp $3 $3 + 1
    ${EndWhile}
    System::Call 'advapi32::CredFree(p r2)'
  ${EndIf}
  DetailPrint "Saved sign-ins removed from Windows Credential Manager: $9"
  Pop $9
  Pop $8
  Pop $7
  Pop $6
  Pop $5
  Pop $4
  Pop $3
  Pop $2
  Pop $1
  Pop $0
!macroend

; After the files, the shortcuts and the registry keys are gone, and after the script has
; deleted the app's data on these same two conditions.
!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    !insertmacro WeaveSignalForgetSignIns
  ${EndIf}
!macroend

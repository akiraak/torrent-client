; torrent-client のインストーラー（NSIS）。scripts/build.sh が makensis で作る。
;
;   makensis -DVERSION=<版> -DEXE=<ビルドした exe> -DOUT=<出力する setup の exe> installer/torrent-client.nsi
;
; - 管理者の権限は要らない。ユーザーのフォルダー（%LOCALAPPDATA%\Programs\torrent-client）に入れる
; - 動いているアプリは、exe の --quit で終わらせてから上書きする
; - magnet: と .torrent の関連付けは、exe の --register / --unregister に任せる（書く場所は src-tauri/src/assoc.rs）
; - アンインストールでは、アプリのデータ（一覧、設定、再開用のデータ）と、落としたファイルは消さない

Unicode true
!include "MUI2.nsh"

!define APP "torrent-client"
!define UNINST_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APP}"

Name "${APP}"
OutFile "${OUT}"
RequestExecutionLevel user
InstallDir "$LOCALAPPDATA\Programs\${APP}"
SetCompressor /SOLID lzma

!define MUI_ICON "..\src-tauri\icons\icon.ico"
!define MUI_UNICON "..\src-tauri\icons\icon.ico"
!define MUI_FINISHPAGE_RUN "$INSTDIR\${APP}.exe"

!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "Japanese"

Section
  ; 動いているアプリ（別の場所に置いた exe も含む）を終わらせる
  InitPluginsDir
  SetOutPath "$PLUGINSDIR"
  File "/oname=${APP}.exe" "${EXE}"
  ExecWait '"$PLUGINSDIR\${APP}.exe" --quit'

  CreateDirectory "$INSTDIR"
  StrCpy $0 0
  copy:
    ClearErrors
    CopyFiles /SILENT "$PLUGINSDIR\${APP}.exe" "$INSTDIR\${APP}.exe"
    IfErrors 0 copied
    IntOp $0 $0 + 1
    Sleep 500
    IntCmp $0 20 0 copy 0
    Abort "アプリを上書きできませんでした。トレイの「終了」でアプリを終わらせてから、もう一度試してください。"
  copied:

  SetOutPath "$INSTDIR"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  CreateShortcut "$SMPROGRAMS\${APP}.lnk" "$INSTDIR\${APP}.exe"

  WriteRegStr HKCU "${UNINST_KEY}" "DisplayName" "${APP}"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayIcon" "$INSTDIR\${APP}.exe"
  WriteRegStr HKCU "${UNINST_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINST_KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${UNINST_KEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoRepair" 1

  ExecWait '"$INSTDIR\${APP}.exe" --register'
SectionEnd

Section "Uninstall"
  ExecWait '"$INSTDIR\${APP}.exe" --quit'
  ExecWait '"$INSTDIR\${APP}.exe" --unregister'

  StrCpy $0 0
  del:
    ClearErrors
    Delete "$INSTDIR\${APP}.exe"
    IfErrors 0 deleted
    IntOp $0 $0 + 1
    Sleep 500
    IntCmp $0 20 0 del 0
    Abort "アプリを消せませんでした。トレイの「終了」でアプリを終わらせてから、もう一度試してください。"
  deleted:

  Delete "$SMPROGRAMS\${APP}.lnk"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  DeleteRegKey HKCU "${UNINST_KEY}"
SectionEnd

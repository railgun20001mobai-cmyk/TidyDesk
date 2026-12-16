Unicode True
!include "LogicLib.nsh"

!ifndef VERSION
  !define VERSION "1.0.0"
!endif
!ifndef ICON_FILE
  !define ICON_FILE "..\assets\icon.ico"
!endif
!ifndef OUT_FILE
  !define OUT_FILE "..\dist\TidyDesk_${VERSION}_x64-uninstaller.exe"
!endif

!define UNINST_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\TidyDesk"
!define RUN_KEY "Software\Microsoft\Windows\CurrentVersion\Run"

Name "卸载 TidyDesk ${VERSION}"
OutFile "${OUT_FILE}"
RequestExecutionLevel user
Icon "${ICON_FILE}"
SilentInstall silent
AutoCloseWindow true
ShowInstDetails nevershow

Section
  SetShellVarContext current
  ReadRegStr $0 HKCU "${UNINST_KEY}" "InstallLocation"
  ${If} $0 == ""
    MessageBox MB_OK|MB_ICONINFORMATION "未检测到已安装的 TidyDesk。"
    Goto done
  ${EndIf}

  IfSilent skip_confirm
  MessageBox MB_YESNO|MB_ICONEXCLAMATION "确定要彻底卸载 TidyDesk 并删除所有程序、配置、分类数据与缓存吗？此操作不可恢复。" IDNO cancel
  skip_confirm:

  nsExec::ExecToLog 'taskkill /F /IM tidydesk.exe'
  Pop $1
  Sleep 500

  Delete "$DESKTOP\TidyDesk.lnk"
  Delete "$SMPROGRAMS\TidyDesk.lnk"
  RMDir "$SMPROGRAMS\TidyDesk"

  DeleteRegValue HKCU "${RUN_KEY}" "TidyDesk"
  DeleteRegKey HKCU "${UNINST_KEY}"
  DeleteRegKey HKCU "Software\TidyDesk"
  RMDir /r "$APPDATA\TidyDesk"

  ; 安装目录（$0 来自注册表 InstallLocation）
  RMDir /r "$0"

  IfSilent done
  MessageBox MB_OK|MB_ICONINFORMATION "TidyDesk 已彻底卸载，程序与用户数据均已清除。"

  Goto done

  cancel:
  Goto done

  done:
SectionEnd

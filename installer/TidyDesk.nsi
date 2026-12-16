Unicode True
!include "MUI2.nsh"
!include "LogicLib.nsh"

!ifndef VERSION
  !define VERSION "1.0.0"
!endif
!ifndef APP_EXE
  !define APP_EXE "..\target\release\tidydesk.exe"
!endif
!ifndef ICON_FILE
  !define ICON_FILE "..\assets\icon.ico"
!endif
!ifndef OUT_FILE
  !define OUT_FILE "..\dist\TidyDesk_${VERSION}_x64-setup.exe"
!endif

!define APP_NAME "TidyDesk"
!define UNINST_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\TidyDesk"
!define RUN_KEY "Software\Microsoft\Windows\CurrentVersion\Run"

Name "TidyDesk ${VERSION}"
OutFile "${OUT_FILE}"
InstallDir "$LOCALAPPDATA\Programs\TidyDesk"
InstallDirRegKey HKCU "${UNINST_KEY}" "InstallLocation"
RequestExecutionLevel user
ShowInstDetails show
ShowUninstDetails show
BrandingText "TidyDesk ${VERSION}"
Icon "${ICON_FILE}"
UninstallIcon "${ICON_FILE}"

!define MUI_ICON "${ICON_FILE}"
!define MUI_UNICON "${ICON_FILE}"
!define MUI_ABORTWARNING

!define MUI_WELCOMEPAGE_TITLE "安装或更新 TidyDesk ${VERSION}"
!define MUI_WELCOMEPAGE_TEXT "此向导将把 TidyDesk ${VERSION} 安装到您的电脑。$\r$\n$\r$\n如果检测到已安装旧版本，将直接原地覆盖更新程序文件，并保留原有的配置、分类、应用组、桌面图标缓存与背景图片，无需先卸载旧版本。$\r$\n$\r$\n点击“下一步”继续。"
!insertmacro MUI_PAGE_WELCOME

!define MUI_DIRECTORYPAGE_TEXT_TOP "请选择 TidyDesk 的安装目录。若已安装旧版本，默认会沿用原安装目录以原地更新并保留全部用户数据。"
!define MUI_DIRECTORYPAGE_TEXT_DESTINATION "安装目录"
!insertmacro MUI_PAGE_DIRECTORY

!insertmacro MUI_PAGE_INSTFILES

!define MUI_FINISHPAGE_TITLE "TidyDesk ${VERSION} 已就绪"
!define MUI_FINISHPAGE_TEXT "TidyDesk 已安装或更新完成。$\r$\n$\r$\n原有的配置、分类、应用组、背景与排序数据均已保留。"
!define MUI_FINISHPAGE_RUN "$INSTDIR\tidydesk.exe"
!define MUI_FINISHPAGE_RUN_PARAMETERS "--show"
!define MUI_FINISHPAGE_RUN_TEXT "运行 TidyDesk"
!insertmacro MUI_PAGE_FINISH

!define MUI_UNCONFIRMPAGE_TEXT_TOP "卸载 TidyDesk 会彻底删除程序、配置、分类、应用组、图标缓存、背景图片与全部用户数据，且不可恢复。"
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_UNPAGE_FINISH

!insertmacro MUI_LANGUAGE "SimpChinese"

Section "TidyDesk" SecMain
  SetShellVarContext current

  ; 更新场景：先结束正在运行的面板进程，避免占用 tidydesk.exe
  ${If} ${FileExists} "$INSTDIR\tidydesk.exe"
    nsExec::ExecToLog 'taskkill /F /IM tidydesk.exe'
    Pop $0
    Sleep 400
  ${EndIf}

  SetOutPath "$INSTDIR"

  ; 仅写入/覆盖程序文件与卸载器，不删除任何用户数据文件：
  ; config.json / user_class.json / user_groups.json / cl_data.json /
  ; background/ / desktopICO/ / custom_ico/ / preview/ / tidydesk.log 均原样保留
  File "/oname=tidydesk.exe" "${APP_EXE}"
  WriteUninstaller "$INSTDIR\uninstall.exe"

  ; 若用户此前开启了开机自启，保持启用并更新可执行文件路径
  ReadRegStr $1 HKCU "${RUN_KEY}" "TidyDesk"
  ${If} $1 != ""
    WriteRegStr HKCU "${RUN_KEY}" "TidyDesk" '"$INSTDIR\tidydesk.exe"'
  ${EndIf}

  ; 快捷方式
  CreateShortCut "$SMPROGRAMS\TidyDesk.lnk" "$INSTDIR\tidydesk.exe" "--show" "$INSTDIR\tidydesk.exe,0" 0
  CreateShortCut "$DESKTOP\TidyDesk.lnk" "$INSTDIR\tidydesk.exe" "--show" "$INSTDIR\tidydesk.exe,0" 0

  ; 卸载信息（控制面板 / 设置应用）
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayName" "TidyDesk"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINST_KEY}" "Publisher" "railgun20001mobai-cmyk"
  WriteRegStr HKCU "${UNINST_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayIcon" "$INSTDIR\tidydesk.exe,0"
  WriteRegStr HKCU "${UNINST_KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${UNINST_KEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoRepair" 1
SectionEnd

Section "Uninstall"
  SetShellVarContext current

  ; 先结束正在运行的面板进程，保证安装目录可被彻底删除
  nsExec::ExecToLog 'taskkill /F /IM tidydesk.exe'
  Pop $0
  Sleep 500

  ; 快捷方式
  Delete "$DESKTOP\TidyDesk.lnk"
  Delete "$SMPROGRAMS\TidyDesk.lnk"
  RMDir "$SMPROGRAMS\TidyDesk"

  ; 自启项与卸载注册表
  DeleteRegValue HKCU "${RUN_KEY}" "TidyDesk"
  DeleteRegKey HKCU "${UNINST_KEY}"
  DeleteRegKey HKCU "Software\TidyDesk"

  ; 数据只读回退目录（如曾触发过 %APPDATA%\TidyDesk 回退）
  RMDir /r "$APPDATA\TidyDesk"

  ; 绿色安装目录：程序、配置、分类、应用组、图标/缩略图缓存、背景与日志一并清除
  RMDir /r "$INSTDIR"
SectionEnd

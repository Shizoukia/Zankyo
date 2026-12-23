Unicode true
RequestExecutionLevel admin
!include "MUI2.nsh"
!include "x64.nsh"
!include "LogicLib.nsh"
!ifndef OUT
    !define OUT "..\target\release"
!endif
!define REGKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\Zankyo"
!define PS '"$WINDIR\Sysnative\WindowsPowerShell\v1.0\powershell.exe" -NoLogo -NoProfile -NonInteractive -ExecutionPolicy RemoteSigned'

Name "Zankyo"
!define MUI_ICON "..\assets\Zankyo.ico"
!define MUI_UNICON "..\assets\Zankyo.ico"
OutFile "${OUT}\Zankyo-Setup.exe"
InstallDir "$PROGRAMFILES64\Zankyo"
SetCompressor /SOLID lzma
ShowInstDetails show
ShowUninstDetails show
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_LICENSE "..\LICENSE"
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_UNPAGE_FINISH
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "SimpChinese"
!insertmacro MUI_LANGUAGE "TradChinese"
!insertmacro MUI_LANGUAGE "Japanese"
!insertmacro MUI_LANGUAGE "Korean"

LangString RequiresX64 ${LANG_ENGLISH} "Zankyo requires Windows x64."
LangString RequiresX64 ${LANG_SIMPCHINESE} "Zankyo 需要 x64 版 Windows。"
LangString RequiresX64 ${LANG_TRADCHINESE} "Zankyo 需要 x64 版 Windows。"
LangString RequiresX64 ${LANG_JAPANESE} "Zankyo には x64 版 Windows が必要です。"
LangString RequiresX64 ${LANG_KOREAN} "Zankyo를 사용하려면 x64 버전의 Windows가 필요합니다."
LangString QuitFirst ${LANG_SIMPCHINESE} "请从托盘选择「停止并退出」，再点击重试。"
LangString QuitFirst ${LANG_TRADCHINESE} "請在 Zankyo 系統匣選單中選取「停止並結束」，再按「重試」。"
LangString QuitFirst ${LANG_JAPANESE} "Zankyo のトレイメニューで「停止して終了」を選び、もう一度お試しください。"
LangString QuitFirst ${LANG_KOREAN} "Zankyo 트레이 메뉴에서 ‘중지하고 종료’를 선택한 후 다시 시도하세요."
LangString QuitFirst ${LANG_ENGLISH} "Choose Stop and Quit in the Zankyo tray menu, then retry."
LangString DriverError ${LANG_SIMPCHINESE} "操作未完成，请检查详细日志后重试。"
LangString DriverError ${LANG_TRADCHINESE} "操作未完成，請查看詳細記錄後再試一次。"
LangString DriverError ${LANG_JAPANESE} "操作を完了できませんでした。詳細を確認してやり直してください。"
LangString DriverError ${LANG_KOREAN} "작업을 완료하지 못했습니다. 세부 정보를 확인한 후 다시 시도하세요."
LangString DriverError ${LANG_ENGLISH} "Operation failed. Check the details and try again."
LangString RemoveData ${LANG_SIMPCHINESE} "同时永久删除以下用户的混音设置、场景、预设和快捷键？$\r$\n$0"
LangString RemoveData ${LANG_TRADCHINESE} "也要永久刪除下列使用者的混音設定、場景、預設組和快捷鍵嗎？$\r$\n$0"
LangString RemoveData ${LANG_JAPANESE} "次のユーザーのミキサー設定、シーン、プリセット、ショートカットも完全に削除しますか？$\r$\n$0"
LangString RemoveData ${LANG_KOREAN} "다음 사용자의 믹서 설정, 장면, 프리셋, 단축키도 영구적으로 삭제할까요?$\r$\n$0"
LangString RemoveData ${LANG_ENGLISH} "Also permanently delete settings, scenes, presets and shortcuts for this profile?$\r$\n$0"

!macro CheckHost
    SetRegView 64
    StrCpy $INSTDIR "$PROGRAMFILES64\Zankyo"
    ${IfNot} ${IsNativeAMD64}
        MessageBox MB_ICONSTOP "$(RequiresX64)" /SD IDOK
        Abort
    ${EndIf}
    check_running:
    nsExec::ExecToLog '${PS} -Command "if (Get-Process -Name zankyo -ErrorAction SilentlyContinue | Where-Object SessionId -ne 0) { exit 1 }; exit 0"'
    Pop $0
    ${If} $0 != 0
        MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "$(QuitFirst)" /SD IDCANCEL IDRETRY check_running
        Abort
    ${EndIf}
!macroend

!macro RunScript script action step
    retry_${step}:
    nsExec::ExecToLog '${PS} -File "$INSTDIR\${script}" -Action ${action}'
    Pop $0
    ${If} $0 != 0
        MessageBox MB_RETRYCANCEL|MB_ICONSTOP "$(DriverError)" /SD IDCANCEL IDRETRY retry_${step}
        SetErrorLevel 1
        Abort
    ${EndIf}
!macroend

Section "Zankyo"
    !insertmacro CheckHost
    SetOutPath "$INSTDIR"
    File /oname=Zankyo.exe "${OUT}\zankyo.exe"
    File "..\LICENSE"
    File "service-windows.ps1"
!ifdef DRIVER
    SetOutPath "$INSTDIR\driver"
    File "..\drivers\windows\install.ps1"
    File "..\drivers\windows\LICENSE.Cableloom"
    SetOutPath "$INSTDIR\driver\package"
    File "${DRIVER}\zankyoaudio.sys"
    File "${DRIVER}\zankyoaudio.inf"
    File "${DRIVER}\zankyoaudio.cat"
!endif
    WriteUninstaller "$INSTDIR\Uninstall.exe"
    WriteRegStr HKLM "${REGKEY}" "DisplayName" "Zankyo"
    WriteRegStr HKLM "${REGKEY}" "DisplayVersion" "0.1 Pre-Release"
    WriteRegStr HKLM "${REGKEY}" "DisplayIcon" "$INSTDIR\Zankyo.exe"
    WriteRegStr HKLM "${REGKEY}" "InstallLocation" "$INSTDIR"
    WriteRegStr HKLM "${REGKEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
    WriteRegDWORD HKLM "${REGKEY}" "NoModify" 1
    WriteRegDWORD HKLM "${REGKEY}" "NoRepair" 1
    SetOutPath "$INSTDIR"
!ifdef DRIVER
    !insertmacro RunScript "driver\install.ps1" Install driver
!endif
    SetShellVarContext all
    CreateShortcut "$SMPROGRAMS\Zankyo.lnk" "$INSTDIR\Zankyo.exe"
SectionEnd

Section "Uninstall"
    !insertmacro CheckHost
    ${If} ${FileExists} "$INSTDIR\driver\install.ps1"
        !insertmacro RunScript "driver\install.ps1" Uninstall driver
    ${EndIf}
    !insertmacro RunScript "service-windows.ps1" uninstall monitor
    SetShellVarContext current
    StrCpy $0 "$APPDATA\shizoukia\AudioManager\config"
    DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "AudioManagerEngine"
    Delete "$0\audio.log"
    Delete "$0\audio.1.log"
    Delete "$0\levels"
    Delete "$0\direct-levels"
    Delete "$0\restore-output.json"
    Delete "$0\restore-media.json"
    Delete "$0\status.json"
    Delete "$0\engine.lock"
    Delete "$0\ui.lock"
    Delete "$0\journal.lock"
    ${If} ${FileExists} "$0\mixer.json"
    ${AndIfNot} ${Silent}
        MessageBox MB_YESNO|MB_DEFBUTTON2|MB_ICONQUESTION "$(RemoveData)" IDNO keep_settings
        Delete "$0\mixer.json"
        Delete "$0\restore.json"
    ${EndIf}
    keep_settings:
    RMDir "$0"
    RMDir "$APPDATA\shizoukia\AudioManager"
    RMDir "$APPDATA\shizoukia"
    SetShellVarContext all
    SetOutPath "$TEMP"
    ClearErrors
    Delete /REBOOTOK "$SMPROGRAMS\Zankyo.lnk"
    Delete /REBOOTOK "$INSTDIR\Zankyo.exe"
    Delete /REBOOTOK "$INSTDIR\vst_worker.exe"
    Delete /REBOOTOK "$INSTDIR\LICENSE"
    Delete /REBOOTOK "$INSTDIR\driver\package\zankyoaudio.sys"
    Delete /REBOOTOK "$INSTDIR\driver\package\zankyoaudio.inf"
    Delete /REBOOTOK "$INSTDIR\driver\package\zankyoaudio.cat"
    ${If} ${Errors}
        SetErrorLevel 1
        Abort "$(DriverError)"
    ${EndIf}
    Delete /REBOOTOK "$INSTDIR\driver\LICENSE.Cableloom"
    Delete /REBOOTOK "$INSTDIR\driver\install.ps1"
    Delete /REBOOTOK "$INSTDIR\service-windows.ps1"
    Delete /REBOOTOK "$INSTDIR\Uninstall.exe"
    RMDir /REBOOTOK "$INSTDIR\driver\package"
    RMDir /REBOOTOK "$INSTDIR\driver"
    RMDir /REBOOTOK "$INSTDIR"
    DeleteRegKey HKLM "${REGKEY}"
SectionEnd

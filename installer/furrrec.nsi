!include "MUI2.nsh"

Name "FurrRec 1.1.0"
OutFile "..\releases\FurrRec-v1.1.0-Setup.exe"
InstallDir "$LOCALAPPDATA\Programs\FurrRec"
InstallDirRegKey HKCU "Software\FurrRec" "Install_Dir"
RequestExecutionLevel user
Unicode True
SetCompressor /SOLID lzma

!define MUI_ABORTWARNING
!define MUI_ICON "..\src-tauri\icons\icon.ico"
!define MUI_UNICON "..\src-tauri\icons\icon.ico"
!define MUI_FINISHPAGE_RUN "$INSTDIR\furrrec.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Iniciar o FurrRec agora"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "PortugueseBR"

Section "FurrRec" SecMain
  SetOutPath "$INSTDIR"
  File "..\src-tauri\target\release\furrrec.exe"
  File "..\src-tauri\target\release\WebView2Loader.dll"
  File "..\releases\portable\LEIA-ME.txt"

  WriteRegStr HKCU "Software\FurrRec" "Install_Dir" "$INSTDIR"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\FurrRec" "DisplayName" "FurrRec"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\FurrRec" "DisplayVersion" "1.1.0"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\FurrRec" "Publisher" "Gartuja"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\FurrRec" "DisplayIcon" "$INSTDIR\furrrec.exe,0"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\FurrRec" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\FurrRec" "NoModify" 1
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\FurrRec" "NoRepair" 1

  WriteUninstaller "$INSTDIR\uninstall.exe"

  CreateDirectory "$SMPROGRAMS\FurrRec"
  CreateShortcut "$SMPROGRAMS\FurrRec\FurrRec.lnk" "$INSTDIR\furrrec.exe" "" "$INSTDIR\furrrec.exe" 0
  CreateShortcut "$SMPROGRAMS\FurrRec\Desinstalar FurrRec.lnk" "$INSTDIR\uninstall.exe" "" "$INSTDIR\uninstall.exe" 0
  CreateShortcut "$DESKTOP\FurrRec.lnk" "$INSTDIR\furrrec.exe" "" "$INSTDIR\furrrec.exe" 0
SectionEnd

Section "Uninstall"
  Delete "$INSTDIR\furrrec.exe"
  Delete "$INSTDIR\WebView2Loader.dll"
  Delete "$INSTDIR\LEIA-ME.txt"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"

  Delete "$DESKTOP\FurrRec.lnk"
  Delete "$SMPROGRAMS\FurrRec\FurrRec.lnk"
  Delete "$SMPROGRAMS\FurrRec\Desinstalar FurrRec.lnk"
  RMDir "$SMPROGRAMS\FurrRec"

  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\FurrRec"
  DeleteRegKey HKCU "Software\FurrRec"
SectionEnd

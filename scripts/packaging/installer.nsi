; Per-user installer, so that the built-in updater can replace the program.
Unicode true
Name "PIXEL ${LABEL}"
OutFile "${OUTPUT}"
InstallDir "$LOCALAPPDATA\Programs\PIXEL\${LABEL}"
RequestExecutionLevel user
Icon "${ICON}"
Page directory
Page instfiles
UninstPage uninstConfirm
UninstPage instfiles

!define UNINSTALL "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APP}"

Section
  SetOutPath "$INSTDIR"
  File "/oname=${APP}.exe" "${BINARY}"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  CreateDirectory "$SMPROGRAMS\PIXEL"
  CreateShortcut "$SMPROGRAMS\PIXEL\PIXEL ${LABEL}.lnk" "$INSTDIR\${APP}.exe"
  WriteRegStr HKCU "${UNINSTALL}" "DisplayName" "PIXEL ${LABEL}"
  WriteRegStr HKCU "${UNINSTALL}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTALL}" "Publisher" "Iker's Studio"
  WriteRegStr HKCU "${UNINSTALL}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  ; The Hub opens every kind of .pixel project.
  !if "${APP}" == "pixel-hub"
    WriteRegStr HKCU "Software\Classes\.pixel" "" "PIXEL.Project"
    WriteRegStr HKCU "Software\Classes\PIXEL.Project" "" "PIXEL project"
    WriteRegStr HKCU "Software\Classes\PIXEL.Project\DefaultIcon" "" "$INSTDIR\uninstall.exe,0"
    WriteRegStr HKCU "Software\Classes\PIXEL.Project\shell\open\command" "" '"$INSTDIR\${APP}.exe" "%1"'
    System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
  !endif
SectionEnd

Section "Uninstall"
  !if "${APP}" == "pixel-hub"
    DeleteRegKey HKCU "Software\Classes\PIXEL.Project"
    DeleteRegValue HKCU "Software\Classes\.pixel" ""
    System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
  !endif
  Delete "$INSTDIR\${APP}.exe"
  Delete "$INSTDIR\${APP}.exe.old"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\PIXEL\PIXEL ${LABEL}.lnk"
  RMDir "$SMPROGRAMS\PIXEL"
  DeleteRegKey HKCU "${UNINSTALL}"
SectionEnd

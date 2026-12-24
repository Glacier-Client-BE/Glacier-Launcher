; Included by the Tauri NSIS template (bundle.windows.nsis.installerHooks).
; Its only job is to tell the installer where the side-artwork bitmaps live,
; because the template has no placeholder for more than two images.
!define ART_DIR "${__FILEDIR__}"

; "Open with > Glacier Launcher" for Minecraft content. Only offered, never made
; the default: Minecraft itself opens .mcpack and .mcworld files.
!define CONTENT_CLASS "GlacierLauncher.Content"

!macro GlacierEachContentType Action
  !insertmacro ${Action} ".mcpack"
  !insertmacro ${Action} ".mcworld"
  !insertmacro ${Action} ".mcaddon"
  !insertmacro ${Action} ".mctemplate"
  !insertmacro ${Action} ".mrpack"
!macroend

!macro GlacierOfferType Ext
  WriteRegStr SHCTX "Software\Classes\${Ext}\OpenWithProgids" "${CONTENT_CLASS}" ""
!macroend

!macro GlacierForgetType Ext
  DeleteRegValue SHCTX "Software\Classes\${Ext}\OpenWithProgids" "${CONTENT_CLASS}"
!macroend

!macro NSIS_HOOK_POSTINSTALL
  WriteRegStr SHCTX "Software\Classes\${CONTENT_CLASS}" "" "Minecraft content"
  WriteRegStr SHCTX "Software\Classes\${CONTENT_CLASS}\DefaultIcon" "" "$\"$INSTDIR\${MAINBINARYNAME}.exe$\",0"
  WriteRegStr SHCTX "Software\Classes\${CONTENT_CLASS}\shell\open\command" "" "$\"$INSTDIR\${MAINBINARYNAME}.exe$\" $\"%1$\""
  !insertmacro GlacierEachContentType GlacierOfferType
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  !insertmacro GlacierEachContentType GlacierForgetType
  DeleteRegKey SHCTX "Software\Classes\${CONTENT_CLASS}"
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
!macroend

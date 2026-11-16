; Included by the Tauri NSIS template (bundle.windows.nsis.installerHooks).
; Its only job is to tell the installer where the side-artwork bitmaps live,
; because the template has no placeholder for more than two images.
!define ART_DIR "${__FILEDIR__}"

Unicode true
ManifestDPIAware true
; Add in `dpiAwareness` `PerMonitorV2` to manifest for Windows 10 1607+ (note this should not affect lower versions since they should be able to ignore this and pick up `dpiAware` `true` set by `ManifestDPIAware true`)
; Currently undocumented on NSIS's website but is in the Docs folder of source tree, see
; https://github.com/kichik/nsis/blob/5fc0b87b819a9eec006df4967d08e522ddd651c9/Docs/src/attributes.but#L286-L300
; https://github.com/tauri-apps/tauri/pull/10106
ManifestDPIAwareness PerMonitorV2

!if "{{compression}}" == "none"
  SetCompress off
!else
  ; Set the compression algorithm. We default to LZMA.
  SetCompressor /SOLID "{{compression}}"
!endif

; Keep above !include to stay ahead of any plugin command
; see https://github.com/tauri-apps/tauri/pull/15422#discussion_r3289239624
{{#if signed_plugins_path}}
!addplugindir "{{signed_plugins_path}}"
{{/if}}

!include MUI2.nsh
!include FileFunc.nsh
!include x64.nsh
!include WordFunc.nsh
!include "utils.nsh"
!include "FileAssociation.nsh"
!include "Win\COM.nsh"
!include "Win\Propkey.nsh"
!include "Win\RestartManager.nsh"
!include "StrFunc.nsh"
${StrCase}
${StrLoc}

{{#if installer_hooks}}
!include "{{installer_hooks}}"
{{/if}}

!define WEBVIEW2APPGUID "{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"

!define MANUFACTURER "{{manufacturer}}"
!define PRODUCTNAME "{{product_name}}"
!define VERSION "{{version}}"
!define VERSIONWITHBUILD "{{version_with_build}}"
!define HOMEPAGE "{{homepage}}"
!define INSTALLMODE "{{install_mode}}"
!define LICENSE "{{license}}"
!define INSTALLERICON "{{installer_icon}}"
!define SIDEBARIMAGE "{{sidebar_image}}"
!define HEADERIMAGE "{{header_image}}"
!define UNINSTALLERICON "{{uninstaller_icon}}"
!define UNINSTALLERHEADERIMAGE "{{uninstaller_header_image}}"
!define MAINBINARYNAME "{{main_binary_name}}"
!define MAINBINARYSRCPATH "{{main_binary_path}}"
!define BUNDLEID "{{bundle_id}}"
!define COPYRIGHT "{{copyright}}"
!define OUTFILE "{{out_file}}"
!define ARCH "{{arch}}"
!define ADDITIONALPLUGINSPATH "{{additional_plugins_path}}"
!define ALLOWDOWNGRADES "{{allow_downgrades}}"
!define DISPLAYLANGUAGESELECTOR "{{display_language_selector}}"
!define INSTALLWEBVIEW2MODE "{{install_webview2_mode}}"
!define WEBVIEW2INSTALLERARGS "{{webview2_installer_args}}"
!define WEBVIEW2BOOTSTRAPPERPATH "{{webview2_bootstrapper_path}}"
!define WEBVIEW2INSTALLERPATH "{{webview2_installer_path}}"
!define MINIMUMWEBVIEW2VERSION "{{minimum_webview2_version}}"
!define UNINSTKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\${PRODUCTNAME}"
!define MANUKEY "Software\${MANUFACTURER}"
!define MANUPRODUCTKEY "${MANUKEY}\${PRODUCTNAME}"
!define UNINSTALLERSIGNCOMMAND "{{uninstaller_sign_cmd}}"
!define ESTIMATEDSIZE "{{estimated_size}}"
!define STARTMENUFOLDER "{{start_menu_folder}}"

Var PassiveMode
Var UpdateMode
Var NoShortcutMode
Var WixMode
Var OldMainBinaryName

; ===========================================================================
; Glacier installer UI
;
; One dark, fixed-size window with artwork on the left and the current step
; on the right. Every page is drawn by us (nsDialogs + plain controls); the
; stock NSIS buttons and header are hidden. The window keeps a real title bar
; (so dragging, snapping, the taskbar and Alt+F4 all behave) whose colour is
; set to the page background through DWM, which makes it look frameless.
; All layout numbers below are logical pixels at 96 DPI and are scaled at
; run time.
; ===========================================================================
!ifndef ART_DIR
  !error "installer hooks file missing: set bundle.windows.nsis.installerHooks to installer/hooks.nsh"
!endif

!define WIN_W 720
!define WIN_H 460
!define ART_W 264
!define CX 296
!define CW 392

; Palette (RRGGBB) - same family as the launcher itself.
!define C_BG       0C0E1B
!define C_BGR      1B0E0C
!define C_ART      141A3C
!define C_TEXT     F0F3FC
!define C_DIM      98A0BC
!define C_ACCENT   7289DA
!define C_ACCENT_H 8EA0E0
!define C_FIELD    161A30
!define C_FIELD_H  222952
!define C_FIELD2   2A3158
!define C_SEL      1F2750
!define C_DANGER   D9526A
!define C_DANGER_H E5687E
!define C_WHITE    FFFFFF

; Static-control styles (SS_*), already combined with SS_NOTIFY where clicks matter.
!define FL_LEFT 0x0
!define FL_VMID 0x200
!define FL_PATH 0x8200
!define FL_LINK 0x300
!define FL_BTN  0x301
!define FL_CENTER 0x1

Var Dpi
Var Dlg
Var FontTitle
Var FontSub
Var FontBody
Var FontSmall
Var FontCaps
Var FontBtn
Var FontMar
Var B1
Var B2
Var B3
Var B4
Var B5
Var B6
Var B7
Var B8
Var Hv1
Var Hv2
Var Hv3
Var Hv4
Var Hs1
Var Hs2
Var Hs3
Var Hs4
Var RV0
Var RV1
Var RV2
Var RV3
Var RV6
Var RTitle
Var RSub
Var Installing
Var LaunchAfter

; Scale a logical-pixel number to device pixels: PX <out var> <value>
!macro PX _o _v
  IntOp ${_o} ${_v} * $Dpi
  IntOp ${_o} ${_o} / 96
!macroend

; Create a font: MKFONT <var> <px height> <weight> <face>
!macro MKFONT _var _px _wt _face
  !insertmacro PX $R5 ${_px}
  IntOp $R5 0 - $R5
  System::Call 'gdi32::CreateFontW(i r15, i 0, i 0, i 0, i ${_wt}, i 0, i 0, i 0, i 1, i 0, i 0, i 5, i 0, w "${_face}") p .s'
  Pop ${_var}
!macroend

; Plain label drawn directly on the current page ($Dlg). No click events.
; SLABEL <out hwnd> x y w h text font fg bg style
!macro SLABEL _var _x _y _w _h _text _font _fg _bg _style
  !insertmacro PX $R1 ${_x}
  !insertmacro PX $R2 ${_y}
  !insertmacro PX $R3 ${_w}
  !insertmacro PX $R4 ${_h}
  IntOp $R5 0x54000000 | ${_style}
  System::Call 'user32::CreateWindowExW(i 0, w "STATIC", w "${_text}", i r15, i r11, i r12, i r13, i r14, p $Dlg, p 0, p 0, p 0) p .s'
  Pop ${_var}
  SendMessage ${_var} ${WM_SETFONT} ${_font} 1
  SetCtlColors ${_var} ${_fg} ${_bg}
  System::Call 'user32::SetWindowPos(p ${_var}, p 0, i 0, i 0, i 0, i 0, i 3)'
!macroend

; Clickable label (nsDialogs control, so OnClick works). Same arguments.
!macro NSLABEL _var _x _y _w _h _text _font _fg _bg _style
  !insertmacro PX $R1 ${_x}
  !insertmacro PX $R2 ${_y}
  !insertmacro PX $R3 ${_w}
  !insertmacro PX $R4 ${_h}
  IntOp $R5 0x54000000 | ${_style}
  nsDialogs::CreateControl STATIC $R5 0 $R1 $R2 $R3 $R4 "${_text}"
  Pop ${_var}
  SendMessage ${_var} ${WM_SETFONT} ${_font} 1
  SetCtlColors ${_var} ${_fg} ${_bg}
  System::Call 'user32::SetWindowPos(p ${_var}, p 0, i 0, i 0, i 0, i 0, i 3)'
!macroend

; Round the corners of a control: ROUND <hwnd> <w> <h> <diameter>
!macro ROUND _hwnd _w _h _d
  !insertmacro PX $R1 ${_w}
  !insertmacro PX $R2 ${_h}
  !insertmacro PX $R3 ${_d}
  System::Call 'gdi32::CreateRoundRectRgn(i 0, i 0, i r11, i r12, i r13, i r13) p .s'
  Pop $R4
  System::Call 'user32::SetWindowRgn(p ${_hwnd}, p r14, i 1)'
!macroend

; Move/size a child window: MOVE <hwnd> x y w h
!macro MOVE _hwnd _x _y _w _h
  !insertmacro PX $R1 ${_x}
  !insertmacro PX $R2 ${_y}
  !insertmacro PX $R3 ${_w}
  !insertmacro PX $R4 ${_h}
  System::Call 'user32::SetWindowPos(p ${_hwnd}, p 0, i r11, i r12, i r13, i r14, i 0x14)'
!macroend

; A filled, rounded button. BUTTON <out> x y w h text fg bg diameter
!macro BUTTON _var _x _y _w _h _text _fg _bg _d
  !insertmacro NSLABEL ${_var} ${_x} ${_y} ${_w} ${_h} "${_text}" $FontBtn ${_fg} ${_bg} ${FL_BTN}
  !insertmacro ROUND ${_var} ${_w} ${_h} ${_d}
!macroend

!macro HIDEID _id
  GetDlgItem $R9 $HWNDPARENT ${_id}
  ${If} $R9 <> 0
    ShowWindow $R9 ${SW_HIDE}
  ${EndIf}
!macroend

; Everything the stock NSIS window would show that this design replaces.
!macro HIDE_CHROME
  !insertmacro HIDEID 1
  !insertmacro HIDEID 2
  !insertmacro HIDEID 3
  !insertmacro HIDEID 1028
  !insertmacro HIDEID 1034
  !insertmacro HIDEID 1035
  !insertmacro HIDEID 1036
  !insertmacro HIDEID 1037
  !insertmacro HIDEID 1038
  !insertmacro HIDEID 1039
  !insertmacro HIDEID 1044
  !insertmacro HIDEID 1045
  !insertmacro HIDEID 1046
  !insertmacro HIDEID 1256
!macroend

; Hover feedback for the flat "buttons": HOVER <hwnd var> <state var> <fg> <normal bg> <hover bg>
; ($3 holds the window under the cursor.)
!macro HOVER _hv _hs _fg _n _h
  ${If} ${_hv} <> 0
    ${If} $3 == ${_hv}
      ${If} ${_hs} = 0
        StrCpy ${_hs} 1
        SetCtlColors ${_hv} ${_fg} ${_h}
        System::Call 'user32::InvalidateRect(p ${_hv}, p 0, i 1)'
      ${EndIf}
    ${Else}
      ${If} ${_hs} = 1
        StrCpy ${_hs} 0
        SetCtlColors ${_hv} ${_fg} ${_n}
        System::Call 'user32::InvalidateRect(p ${_hv}, p 0, i 1)'
      ${EndIf}
    ${EndIf}
  ${EndIf}
!macroend

; Shared by the installer and (with the "un." prefix) the uninstaller.
!macro SHELL_FUNCS UN

Function ${UN}ShellInit
  StrCpy $Dpi 96
  System::Call 'user32::GetDpiForWindow(p $HWNDPARENT) i .r0'
  ${If} $0 > 96
    StrCpy $Dpi $0
  ${EndIf}

  !insertmacro MKFONT $FontTitle 28 400 "Segoe UI Semibold"
  !insertmacro MKFONT $FontSub 14 400 "Segoe UI"
  !insertmacro MKFONT $FontBody 14 400 "Segoe UI"
  !insertmacro MKFONT $FontSmall 12 400 "Segoe UI"
  !insertmacro MKFONT $FontCaps 11 400 "Segoe UI Semibold"
  !insertmacro MKFONT $FontBtn 15 400 "Segoe UI Semibold"
  !insertmacro MKFONT $FontMar 14 400 "Marlett"

  ; Resize the outer window so its client area is WIN_W x WIN_H, centred.
  ; Two passes: the second corrects for the title bar and frame sizes.
  !insertmacro PX $1 ${WIN_W}
  !insertmacro PX $2 ${WIN_H}
  StrCpy $5 $1
  StrCpy $6 $2
  System::Call 'user32::GetSystemMetrics(i 0) i .r7'
  System::Call 'user32::GetSystemMetrics(i 1) i .r8'
  IntOp $7 $7 - $5
  IntOp $7 $7 / 2
  IntOp $8 $8 - $6
  IntOp $8 $8 / 2
  System::Call 'user32::SetWindowPos(p $HWNDPARENT, p 0, i r7, i r8, i r5, i r6, i 0x14)'
  System::Alloc 16
  Pop $0
  System::Call 'user32::GetClientRect(p $HWNDPARENT, p r0)'
  System::Call '*$0(i .r7, i .r8, i .r9, i .r10)'
  System::Call 'user32::GetWindowRect(p $HWNDPARENT, p r0)'
  System::Call '*$0(i .r3, i .r4, i .r5, i .r6)'
  System::Free $0
  IntOp $5 $5 - $3
  IntOp $6 $6 - $4
  IntOp $9 $1 - $9
  IntOp $R0 $2 - $R0
  IntOp $5 $5 + $9
  IntOp $6 $6 + $R0
  System::Call 'user32::GetSystemMetrics(i 0) i .r7'
  System::Call 'user32::GetSystemMetrics(i 1) i .r8'
  IntOp $7 $7 - $5
  IntOp $7 $7 / 2
  IntOp $8 $8 - $6
  IntOp $8 $8 / 2
  System::Call 'user32::SetWindowPos(p $HWNDPARENT, p 0, i r7, i r8, i r5, i r6, i 0x14)'

  ; The page area is the whole client area.
  GetDlgItem $0 $HWNDPARENT 1018
  System::Call 'user32::SetWindowPos(p r0, p 0, i 0, i 0, i r1, i r2, i 0x14)'

  SetCtlColors $HWNDPARENT "" ${C_BG}

  ; Dark title bar that blends into the page (Windows 11 honours the colours,
  ; Windows 10 gets the dark frame).
  System::Call 'dwmapi::DwmSetWindowAttribute(p $HWNDPARENT, i 20, *i 1, i 4)'
  System::Call 'dwmapi::DwmSetWindowAttribute(p $HWNDPARENT, i 35, *i 0x${C_BGR}, i 4)'
  System::Call 'dwmapi::DwmSetWindowAttribute(p $HWNDPARENT, i 34, *i 0x${C_BGR}, i 4)'
  System::Call 'dwmapi::DwmSetWindowAttribute(p $HWNDPARENT, i 36, *i 0x${C_BGR}, i 4)'

  !insertmacro HIDE_CHROME
FunctionEnd

Function ${UN}HideChrome
  !insertmacro HIDE_CHROME
FunctionEnd

; Left-hand panel + footer, drawn on the current page ($Dlg).
Function ${UN}BuildSide
  SetCtlColors $Dlg "" ${C_BG}
  !if "${UN}" == ""
    !insertmacro PX $R3 ${ART_W}
    !insertmacro PX $R4 ${WIN_H}
    System::Call 'user32::CreateWindowExW(i 0, w "STATIC", w "", i 0x5000000E, i 0, i 0, i r13, i r14, p $Dlg, p 0, p 0, p 0) p .r1'
    System::Call 'user32::LoadImageW(p 0, w "$PLUGINSDIR\art.bmp", i 0, i 0, i 0, i 0x10) p .r2'
    System::Call 'user32::CopyImage(p r2, i 0, i r13, i r14, i 0x8) p .r2'
    SendMessage $1 0x172 0 $2
  !else
    !insertmacro SLABEL $1 0 0 ${ART_W} ${WIN_H} "" $FontBody ${C_TEXT} ${C_ART} 0
    ; The uninstaller cannot embed bitmaps; show the launcher's own icon instead.
    System::Call 'user32::PrivateExtractIconsW(w "$INSTDIR\${MAINBINARYNAME}.exe", i 0, i 96, i 96, *p .r2, p 0, i 1, i 0) i .r3'
    ${If} $2 <> 0
      !insertmacro PX $R1 84
      !insertmacro PX $R2 144
      !insertmacro PX $R3 96
      System::Call 'user32::CreateWindowExW(i 0, w "STATIC", w "", i 0x50000003, i r11, i r12, i r13, i r13, p $Dlg, p 0, p 0, p 0) p .r1'
      SendMessage $1 0x170 $2 0
    ${EndIf}
    !insertmacro SLABEL $1 0 262 ${ART_W} 40 "${PRODUCTNAME}" $FontTitle ${C_TEXT} ${C_ART} ${FL_CENTER}
  !endif
  !insertmacro SLABEL $1 ${CX} 424 ${CW} 18 "${MANUFACTURER}  |  v${VERSION}" $FontSmall ${C_DIM} ${C_BG} ${FL_LEFT}
FunctionEnd

; Creates the nsDialogs page and the shared decoration. Title/subtitle given in $R8/$R7.
Function ${UN}PageBegin
  Call ${UN}HideChrome
  nsDialogs::Create 1018
  Pop $Dlg
  Call ${UN}BuildSide
  StrCpy $Hv1 0
  StrCpy $Hv2 0
  StrCpy $Hv3 0
  StrCpy $Hv4 0
  StrCpy $Hs1 0
  StrCpy $Hs2 0
  StrCpy $Hs3 0
  StrCpy $Hs4 0
FunctionEnd

Function ${UN}HoverTick
  System::Call 'user32::GetCursorPos(*l .r1)'
  System::Call 'user32::WindowFromPoint(l r1) p .r3'
  !insertmacro HOVER $Hv1 $Hs1 ${C_WHITE} ${C_ACCENT} ${C_ACCENT_H}
  !insertmacro HOVER $Hv2 $Hs2 ${C_TEXT} ${C_FIELD} ${C_FIELD_H}
  !insertmacro HOVER $Hv3 $Hs3 ${C_ACCENT_H} ${C_BG} ${C_BG}
  !insertmacro HOVER $Hv4 $Hs4 ${C_WHITE} ${C_DANGER} ${C_DANGER_H}
FunctionEnd

; Title + subtitle in the content column ($R8 / $R7 set by the caller).
Function ${UN}PageTitles
  !insertmacro SLABEL $0 ${CX} 60 ${CW} 42 "$R8" $FontTitle ${C_TEXT} ${C_BG} ${FL_LEFT}
  !insertmacro SLABEL $0 ${CX} 104 ${CW} 44 "$R7" $FontSub ${C_DIM} ${C_BG} ${FL_LEFT}
FunctionEnd

; Progress page layout, shared by install and uninstall. $R8 / $R7 = title / subtitle.
Function ${UN}ProgressShell
  Call ${UN}HideChrome
  FindWindow $Dlg "#32770" "" $HWNDPARENT
  !insertmacro MOVE $Dlg 0 0 ${WIN_W} ${WIN_H}
  Call ${UN}BuildSide
  Call ${UN}PageTitles
  GetDlgItem $1 $Dlg 1006
  !insertmacro MOVE $1 ${CX} 214 ${CW} 22
  SendMessage $1 ${WM_SETFONT} $FontBody 1
  SetCtlColors $1 ${C_DIM} ${C_BG}
  GetDlgItem $2 $Dlg 1004
  !insertmacro MOVE $2 ${CX} 246 ${CW} 8
  System::Call 'uxtheme::SetWindowTheme(p r2, w "", w "")'
  SendMessage $2 0x409 0 0xDA8972
  SendMessage $2 0x2001 0 0x58312A
  GetDlgItem $3 $Dlg 1016
  ShowWindow $3 ${SW_HIDE}
  GetDlgItem $3 $Dlg 1027
  ShowWindow $3 ${SW_HIDE}
FunctionEnd

!macroend

!insertmacro SHELL_FUNCS ""
!insertmacro SHELL_FUNCS "un."


Name "${PRODUCTNAME}"
BrandingText "${COPYRIGHT}"
OutFile "${OUTFILE}"

; We don't actually use this value as default install path,
; it's just for nsis to append the product name folder in the directory selector
; https://nsis.sourceforge.io/Reference/InstallDir
!define PLACEHOLDER_INSTALL_DIR "placeholder\${PRODUCTNAME}"
InstallDir "${PLACEHOLDER_INSTALL_DIR}"

VIProductVersion "${VERSIONWITHBUILD}"
VIAddVersionKey "ProductName" "${PRODUCTNAME}"
VIAddVersionKey "FileDescription" "${PRODUCTNAME}"
VIAddVersionKey "LegalCopyright" "${COPYRIGHT}"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"

# additional plugins
!addplugindir "${ADDITIONALPLUGINSPATH}"

; Uninstaller signing command
!if "${UNINSTALLERSIGNCOMMAND}" != ""
  !uninstfinalize '${UNINSTALLERSIGNCOMMAND}'
!endif

; Handle install mode, `perUser`, `perMachine` or `both`
!if "${INSTALLMODE}" == "perMachine"
  RequestExecutionLevel admin
!endif

!if "${INSTALLMODE}" == "currentUser"
  RequestExecutionLevel user
!endif

!if "${INSTALLMODE}" == "both"
  !define MULTIUSER_MUI
  !define MULTIUSER_INSTALLMODE_INSTDIR "${PRODUCTNAME}"
  !define MULTIUSER_INSTALLMODE_COMMANDLINE
  !if "${ARCH}" == "x64"
    !define MULTIUSER_USE_PROGRAMFILES64
  !else if "${ARCH}" == "arm64"
    !define MULTIUSER_USE_PROGRAMFILES64
  !endif
  !define MULTIUSER_INSTALLMODE_DEFAULT_REGISTRY_KEY "${UNINSTKEY}"
  !define MULTIUSER_INSTALLMODE_DEFAULT_REGISTRY_VALUENAME "CurrentUser"
  !define MULTIUSER_INSTALLMODEPAGE_SHOWUSERNAME
  !define MULTIUSER_INSTALLMODE_FUNCTION RestorePreviousInstallLocation
  !define MULTIUSER_EXECUTIONLEVEL Highest
  !include MultiUser.nsh
!endif

; Installer icon
!if "${INSTALLERICON}" != ""
  !define MUI_ICON "${INSTALLERICON}"
!endif

; Installer sidebar image
!if "${SIDEBARIMAGE}" != ""
  !define MUI_WELCOMEFINISHPAGE_BITMAP "${SIDEBARIMAGE}"
!endif

; Enable header images for installer and uninstaller pages when either image is configured.
!if "${HEADERIMAGE}" != ""
  !define MUI_HEADERIMAGE
!else if "${UNINSTALLERHEADERIMAGE}" != ""
  !define MUI_HEADERIMAGE
!endif

; Installer header image
!if "${HEADERIMAGE}" != ""
  !define MUI_HEADERIMAGE_BITMAP "${HEADERIMAGE}"
!endif

; Uninstaller header image
!if "${UNINSTALLERHEADERIMAGE}" != ""
  !define MUI_HEADERIMAGE_UNBITMAP "${UNINSTALLERHEADERIMAGE}"
!endif

; Uninstaller icon
!if "${UNINSTALLERICON}" != ""
  !define MUI_UNICON "${UNINSTALLERICON}"
!endif

; Define registry key to store installer language
!define MUI_LANGDLL_REGISTRY_ROOT "HKCU"
!define MUI_LANGDLL_REGISTRY_KEY "${MANUPRODUCTKEY}"
!define MUI_LANGDLL_REGISTRY_VALUENAME "Installer Language"


; Pages, in the order they appear. Everything is drawn by the functions below.
;   1. Reinstall / upgrade choice (only when a previous install exists)
;   2. Welcome + options
;   3. Progress
;   4. Done
Var ReinstallPageCheck
Page custom PageReinstall PageLeaveReinstall
Page custom PageMain PageMainLeave
Page instfiles "" InstShow
Page custom PageFinish

UninstPage custom un.PageConfirm un.PageConfirmLeave
UninstPage instfiles "" un.InstShow
UninstPage custom un.PageDone

; Shortcut choices (set on the options page, defaults applied in .onInit)
Var CreateDesktopShortcut
Var CreateStartMenuShortcut
Var AppStartMenuFolder
Var DeleteAppDataCheckboxState

; Find a previous WiX installation and set $R6 to its uninstall registry key, or to "" if none.
;
; A WiX installer stores the installation info in registry
; using a UUID and so we have to loop through all keys under
; `HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall`
; and check if `DisplayName` and `Publisher` keys match ${PRODUCTNAME} and ${MANUFACTURER}
;
; This has a potential issue that there maybe another installation that matches
; our ${PRODUCTNAME} and ${MANUFACTURER} but wasn't installed by our WiX installer,
; however, this should be fine since the user will have to confirm the uninstallation
; and they can chose to abort it if doesn't make sense.
Function FindWixInstall
  StrCpy $R6 ""
  StrCpy $0 0
  wix_loop:
    EnumRegKey $1 HKLM "SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall" $0
    StrCmp $1 "" wix_loop_done ; Exit loop if there is no more keys to loop on
    IntOp $0 $0 + 1
    ReadRegStr $R0 HKLM "SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\$1" "DisplayName"
    ReadRegStr $R1 HKLM "SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\$1" "Publisher"
    StrCmp "$R0$R1" "${PRODUCTNAME}${MANUFACTURER}" 0 wix_loop
    ReadRegStr $R0 HKLM "SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\$1" "UninstallString"
    ${StrCase} $R1 $R0 "L"
    ${StrLoc} $R0 $R1 "msiexec" ">"
    StrCmp $R0 0 0 wix_loop_done
    StrCpy $R6 "SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\$1"
  wix_loop_done:
FunctionEnd

Function PageReinstall
  ; Uninstall previous WiX installation if exists.
  Call FindWixInstall
  ${If} $R6 != ""
    StrCpy $WixMode 1
    Goto compare_version
  ${EndIf}

  ; Check if there is an existing installation, if not, abort the reinstall page
  ReadRegStr $R0 SHCTX "${UNINSTKEY}" ""
  ReadRegStr $R1 SHCTX "${UNINSTKEY}" "UninstallString"
  ${IfThen} "$R0$R1" == "" ${|} Abort ${|}

  ; Compare this installar version with the existing installation
  ; and modify the messages presented to the user accordingly
  compare_version:
  StrCpy $R4 "$(older)"
  ${If} $WixMode = 1
    ReadRegStr $R0 HKLM "$R6" "DisplayVersion"
  ${Else}
    ReadRegStr $R0 SHCTX "${UNINSTKEY}" "DisplayVersion"
  ${EndIf}
  ${IfThen} $R0 == "" ${|} StrCpy $R4 "$(unknown)" ${|}

  nsis_tauri_utils::SemverCompare "${VERSION}" $R0
  Pop $R0

  ; Read the install choice header through $R5 so a custom language file that only
  ; defines the misspelled `choowHowToInstall` still shows its own text
  ; TODO: remove the `choowHowToInstall` fallback in a future major version
  StrCpy $R5 "$(chooseHowToInstall)"
  ${IfThen} $R5 == "" ${|} StrCpy $R5 "$(choowHowToInstall)" ${|}

  StrCpy $RTitle "$(alreadyInstalled)"

  ; Reinstalling the same version
  ${If} $R0 = 0
    StrCpy $R1 "${PRODUCTNAME} ${VERSION} is already installed. What would you like to do?"
    StrCpy $R2 "$(addOrReinstall)"
    StrCpy $R3 "$(uninstallApp)"
    StrCpy $RSub "$(chooseMaintenanceOption)"
  ; Upgrading
  ${ElseIf} $R0 = 1
    StrCpy $R1 "An $R4 version of ${PRODUCTNAME} is installed. Removing it first gives you a clean install."
    StrCpy $R2 "$(uninstallBeforeInstalling)"
    StrCpy $R3 "$(dontUninstall)"
    StrCpy $RSub "$R5"
  ; Downgrading
  ${ElseIf} $R0 = -1
    StrCpy $R1 "A newer version of ${PRODUCTNAME} is already installed. Installing this older version is not recommended."
    StrCpy $R2 "$(uninstallBeforeInstalling)"
    !if "${ALLOWDOWNGRADES}" == "true"
      StrCpy $R3 "$(dontUninstall)"
    !else
      StrCpy $R3 "$(dontUninstallDowngrade)"
    !endif
    StrCpy $RSub "$R5"
  ${Else}
    Abort
  ${EndIf}

  ; The drawing helpers use the $R registers, so keep the decision in plain variables.
  StrCpy $RV0 $R0
  StrCpy $RV1 $R1
  StrCpy $RV2 $R2
  StrCpy $RV3 $R3
  StrCpy $RV6 $R6

  ; Skip showing the page if passive
  ;
  ; Note that we don't call this earlier at the beginning
  ; of this function because we need to populate some variables
  ; related to current installed version if detected and whether
  ; we are downgrading or not.
  ${If} $PassiveMode = 1
    Call PageLeaveReinstall
  ${Else}
    Call PageBegin
    StrCpy $R8 "$RTitle"
    StrCpy $R7 "$RSub"
    Call PageTitles

    ; What was found, in plain words.
    !insertmacro SLABEL $0 ${CX} 152 ${CW} 84 "$RV1" $FontBody ${C_DIM} ${C_BG} ${FL_LEFT}

    ; Option 1
    !insertmacro NSLABEL $B1 ${CX} 244 ${CW} 44 "" $FontBody ${C_TEXT} ${C_FIELD} ${FL_LINK}
    !insertmacro ROUND $B1 ${CW} 44 12
    !insertmacro NSLABEL $B2 314 255 22 22 "" $FontBody ${C_TEXT} ${C_FIELD2} ${FL_LINK}
    !insertmacro ROUND $B2 22 22 22
    !insertmacro NSLABEL $B3 352 247 322 38 "$RV2" $FontBody ${C_TEXT} ${C_FIELD} ${FL_LINK}

    ; Option 2
    !insertmacro NSLABEL $B4 ${CX} 296 ${CW} 44 "" $FontBody ${C_TEXT} ${C_FIELD} ${FL_LINK}
    !insertmacro ROUND $B4 ${CW} 44 12
    !insertmacro NSLABEL $B5 314 307 22 22 "" $FontBody ${C_TEXT} ${C_FIELD2} ${FL_LINK}
    !insertmacro ROUND $B5 22 22 22
    !insertmacro NSLABEL $B6 352 299 322 38 "$RV3" $FontBody ${C_TEXT} ${C_FIELD} ${FL_LINK}

    !insertmacro BUTTON $B7 ${CX} 358 ${CW} 48 "Continue" ${C_WHITE} ${C_ACCENT} 48
    StrCpy $Hv1 $B7

    ${NSD_OnClick} $B1 PageReinstallClick
    ${NSD_OnClick} $B2 PageReinstallClick
    ${NSD_OnClick} $B3 PageReinstallClick
    ${NSD_OnClick} $B4 PageReinstallClick
    ${NSD_OnClick} $B5 PageReinstallClick
    ${NSD_OnClick} $B6 PageReinstallClick
    ${NSD_OnClick} $B7 PageReinstallClick

    ; First visit, or the second option was not the last choice: pick option 1.
    ${If} $ReinstallPageCheck <> 2
      StrCpy $ReinstallPageCheck 1
    ${EndIf}
    Call PageReinstallPaint
    ${NSD_CreateTimer} HoverTick 40
    nsDialogs::Show
  ${EndIf}
FunctionEnd

Function PageReinstallPaint
  ${If} $ReinstallPageCheck = 1
    SetCtlColors $B1 ${C_TEXT} ${C_SEL}
    SetCtlColors $B3 ${C_TEXT} ${C_SEL}
    SetCtlColors $B2 ${C_ACCENT} ${C_ACCENT}
    SetCtlColors $B4 ${C_TEXT} ${C_FIELD}
    SetCtlColors $B6 ${C_DIM} ${C_FIELD}
    SetCtlColors $B5 ${C_FIELD2} ${C_FIELD2}
  ${Else}
    SetCtlColors $B1 ${C_TEXT} ${C_FIELD}
    SetCtlColors $B3 ${C_DIM} ${C_FIELD}
    SetCtlColors $B2 ${C_FIELD2} ${C_FIELD2}
    SetCtlColors $B4 ${C_TEXT} ${C_SEL}
    SetCtlColors $B6 ${C_TEXT} ${C_SEL}
    SetCtlColors $B5 ${C_ACCENT} ${C_ACCENT}
  ${EndIf}
  System::Call 'user32::InvalidateRect(p $B1, p 0, i 1)'
  System::Call 'user32::InvalidateRect(p $B2, p 0, i 1)'
  System::Call 'user32::InvalidateRect(p $B3, p 0, i 1)'
  System::Call 'user32::InvalidateRect(p $B4, p 0, i 1)'
  System::Call 'user32::InvalidateRect(p $B5, p 0, i 1)'
  System::Call 'user32::InvalidateRect(p $B6, p 0, i 1)'
FunctionEnd

Function PageReinstallClick
  Pop $0
  ${If} $0 == $B7
    SendMessage $HWNDPARENT 0x408 1 0
    Return
  ${EndIf}
  ${If} $0 == $B1
  ${OrIf} $0 == $B2
  ${OrIf} $0 == $B3
    StrCpy $ReinstallPageCheck 1
  ${Else}
    ; Downgrading without uninstalling can be disabled for this installer.
    !if "${ALLOWDOWNGRADES}" == "false"
      ${If} $RV0 = -1
        Return
      ${EndIf}
    !endif
    StrCpy $ReinstallPageCheck 2
  ${EndIf}
  Call PageReinstallPaint
FunctionEnd

Function PageLeaveReinstall
  ${NSD_KillTimer} HoverTick

  ; Bring the decision back into the registers the logic below was written for.
  StrCpy $R0 $RV0
  StrCpy $R2 $RV2
  StrCpy $R3 $RV3
  StrCpy $R6 $RV6
  ; $R1 = 1 when the first choice was selected (passive installs never show the page: 0)
  ${If} $PassiveMode = 1
  ${OrIf} $ReinstallPageCheck = 2
    StrCpy $R1 0
  ${Else}
    StrCpy $R1 1
  ${EndIf}

  ; If migrating from Wix, always uninstall
  ${If} $WixMode = 1
    Goto reinst_uninstall
  ${EndIf}

  ; In update mode, always proceeds without uninstalling
  ${If} $UpdateMode = 1
    Goto reinst_done
  ${EndIf}

  ; $R0 holds whether same(0)/upgrading(1)/downgrading(-1) version
  ; $R1 holds the radio buttons state:
  ;   1 => first choice was selected
  ;   0 => second choice was selected
  ${If} $R0 = 0 ; Same version, proceed
    ${If} $R1 = 1              ; User chose to add/reinstall
      Goto reinst_done
    ${Else}                    ; User chose to uninstall
      Goto reinst_uninstall
    ${EndIf}
  ${ElseIf} $R0 = 1 ; Upgrading
    ${If} $R1 = 1              ; User chose to uninstall
      Goto reinst_uninstall
    ${Else}
      Goto reinst_done         ; User chose NOT to uninstall
    ${EndIf}
  ${ElseIf} $R0 = -1 ; Downgrading
    ${If} $R1 = 1              ; User chose to uninstall
      Goto reinst_uninstall
    ${Else}
      Goto reinst_done         ; User chose NOT to uninstall
    ${EndIf}
  ${EndIf}

  reinst_uninstall:
    HideWindow
    ClearErrors

    ${If} $WixMode = 1
      ReadRegStr $R1 HKLM "$R6" "UninstallString"
      ExecWait '$R1' $0
    ${Else}
      ReadRegStr $4 SHCTX "${MANUPRODUCTKEY}" ""
      ReadRegStr $R1 SHCTX "${UNINSTKEY}" "UninstallString"
      ${IfThen} $UpdateMode = 1 ${|} StrCpy $R1 "$R1 /UPDATE" ${|} ; append /UPDATE
      ${IfThen} $PassiveMode = 1 ${|} StrCpy $R1 "$R1 /P" ${|} ; append /P
      StrCpy $R1 "$R1 _?=$4" ; append uninstall directory
      ExecWait '$R1' $0
    ${EndIf}

    BringToFront

    ${IfThen} ${Errors} ${|} StrCpy $0 2 ${|} ; ExecWait failed, set fake exit code

    ${If} $0 <> 0
    ${OrIf} ${FileExists} "$INSTDIR\${MAINBINARYNAME}.exe"
      ; User cancelled wix uninstaller? return to select un/reinstall page
      ${If} $WixMode = 1
      ${AndIf} $0 = 1602
        Abort
      ${EndIf}

      ; User cancelled NSIS uninstaller? return to select un/reinstall page
      ${If} $0 = 1
        Abort
      ${EndIf}

      ; Other errors? show generic error message and return to select un/reinstall page
      MessageBox MB_ICONEXCLAMATION "$(unableToUninstall)"
      Abort
    ${EndIf}

    ; The NSIS uninstaller was run in place (`_?=`), so it cannot delete itself
    ; and the install directory, clean them up here once the uninstall succeeded
    ; https://nsis.sourceforge.io/Docs/Chapter3.html#:~:text=path%20contains%20spaces.-,3.2.3%20Examples,-installer.exe%20/NCRC
    ${If} $WixMode = 0
    ${AndIf} $4 != ""
      Delete "$4\uninstall.exe"
      RMDir "$4"
    ${EndIf}
  reinst_done:
FunctionEnd


; ---------------------------------------------------------------------------
; 2. Welcome + options
; ---------------------------------------------------------------------------
Function PageMain
  ${IfThen} $PassiveMode = 1 ${|} Abort ${|}
  ${IfThen} ${Silent} ${|} Abort ${|}

  Call PageBegin
  StrCpy $R8 "Install ${PRODUCTNAME}"
  StrCpy $R7 "Version ${VERSION}. One launcher for Minecraft Bedrock and Java."
  Call PageTitles

  !insertmacro SLABEL $0 ${CX} 170 ${CW} 16 "INSTALL LOCATION" $FontCaps ${C_DIM} ${C_BG} ${FL_LEFT}

  ; Path field: background, path text, "Change" link
  !insertmacro SLABEL $0 ${CX} 190 ${CW} 42 "" $FontBody ${C_TEXT} ${C_FIELD} ${FL_LEFT}
  !insertmacro ROUND $0 ${CW} 42 12
  !insertmacro SLABEL $B2 310 190 300 42 "$INSTDIR" $FontBody ${C_TEXT} ${C_FIELD} ${FL_PATH}
  !insertmacro NSLABEL $B3 618 196 62 30 "Change" $FontBody ${C_ACCENT_H} ${C_FIELD} ${FL_BTN}

  ; Shortcut toggles
  !insertmacro NSLABEL $B4 ${CX} 254 22 22 "" $FontMar ${C_WHITE} ${C_FIELD2} ${FL_BTN}
  !insertmacro ROUND $B4 22 22 7
  !insertmacro NSLABEL $B5 330 252 358 26 "Create a desktop shortcut" $FontBody ${C_TEXT} ${C_BG} ${FL_LINK}
  !insertmacro NSLABEL $B6 ${CX} 290 22 22 "" $FontMar ${C_WHITE} ${C_FIELD2} ${FL_BTN}
  !insertmacro ROUND $B6 22 22 7
  !insertmacro NSLABEL $B7 330 288 358 26 "Add to the Start menu" $FontBody ${C_TEXT} ${C_BG} ${FL_LINK}

  !insertmacro BUTTON $B1 ${CX} 350 ${CW} 48 "Install" ${C_WHITE} ${C_ACCENT} 48
  StrCpy $Hv1 $B1

  ${NSD_OnClick} $B1 PageMainClick
  ${NSD_OnClick} $B3 PageMainClick
  ${NSD_OnClick} $B4 PageMainClick
  ${NSD_OnClick} $B5 PageMainClick
  ${NSD_OnClick} $B6 PageMainClick
  ${NSD_OnClick} $B7 PageMainClick
  Call PageMainPaint
  ${NSD_CreateTimer} HoverTick 40
  nsDialogs::Show
FunctionEnd

Function PageMainPaint
  ${If} $CreateDesktopShortcut = 1
    SetCtlColors $B4 ${C_WHITE} ${C_ACCENT}
    SendMessage $B4 ${WM_SETTEXT} 0 "STR:a"
  ${Else}
    SetCtlColors $B4 ${C_FIELD2} ${C_FIELD2}
    SendMessage $B4 ${WM_SETTEXT} 0 "STR:"
  ${EndIf}
  ${If} $CreateStartMenuShortcut = 1
    SetCtlColors $B6 ${C_WHITE} ${C_ACCENT}
    SendMessage $B6 ${WM_SETTEXT} 0 "STR:a"
  ${Else}
    SetCtlColors $B6 ${C_FIELD2} ${C_FIELD2}
    SendMessage $B6 ${WM_SETTEXT} 0 "STR:"
  ${EndIf}
  System::Call 'user32::InvalidateRect(p $B4, p 0, i 1)'
  System::Call 'user32::InvalidateRect(p $B6, p 0, i 1)'
FunctionEnd

Function PageMainClick
  Pop $0
  ${If} $0 == $B1
    SendMessage $HWNDPARENT 0x408 1 0
    Return
  ${EndIf}
  ${If} $0 == $B3
    nsDialogs::SelectFolderDialog "Choose where to install ${PRODUCTNAME}" "$INSTDIR"
    Pop $1
    ${If} $1 != "error"
    ${AndIf} $1 != ""
      ${GetFileName} "$1" $2
      ${If} $2 != "${PRODUCTNAME}"
        StrCpy $1 "$1\${PRODUCTNAME}"
      ${EndIf}
      StrCpy $INSTDIR "$1"
      SendMessage $B2 ${WM_SETTEXT} 0 "STR:$INSTDIR"
    ${EndIf}
    Return
  ${EndIf}
  ${If} $0 == $B4
  ${OrIf} $0 == $B5
    ${If} $CreateDesktopShortcut = 1
      StrCpy $CreateDesktopShortcut 0
    ${Else}
      StrCpy $CreateDesktopShortcut 1
    ${EndIf}
  ${EndIf}
  ${If} $0 == $B6
  ${OrIf} $0 == $B7
    ${If} $CreateStartMenuShortcut = 1
      StrCpy $CreateStartMenuShortcut 0
    ${Else}
      StrCpy $CreateStartMenuShortcut 1
    ${EndIf}
  ${EndIf}
  Call PageMainPaint
FunctionEnd

Function PageMainLeave
  ${NSD_KillTimer} HoverTick
FunctionEnd

; ---------------------------------------------------------------------------
; 3. Progress
; ---------------------------------------------------------------------------
Function InstShow
  StrCpy $Installing 1
  ${If} $UpdateMode = 1
    StrCpy $R8 "Updating ${PRODUCTNAME}"
    StrCpy $R7 "Hold on, this only takes a moment."
  ${Else}
    StrCpy $R8 "Installing ${PRODUCTNAME}"
    StrCpy $R7 "Setting everything up for you."
  ${EndIf}
  Call ProgressShell
FunctionEnd

; The installer was not allowed to finish: bring back the log and a Close button.
Function .onInstFailed
  StrCpy $Installing 0
  FindWindow $Dlg "#32770" "" $HWNDPARENT
  GetDlgItem $1 $Dlg 1016
  !insertmacro MOVE $1 ${CX} 270 ${CW} 132
  ShowWindow $1 ${SW_SHOW}
  SendMessage $1 0x1001 0 0x1B0E0C
  SendMessage $1 0x1026 0 0x1B0E0C
  SendMessage $1 0x1024 0 0xFCF3F0
  GetDlgItem $2 $HWNDPARENT 1
  !insertmacro MOVE $2 ${CX} 414 ${CW} 30
  ShowWindow $2 ${SW_SHOW}
FunctionEnd

!define MUI_CUSTOMFUNCTION_ABORT UserAbort
Function UserAbort
  ; Closing the window mid-install would leave half a program behind.
  ${If} $Installing = 1
    Abort
  ${EndIf}
FunctionEnd

; ---------------------------------------------------------------------------
; 4. Done
; ---------------------------------------------------------------------------
Function PageFinish
  StrCpy $Installing 0
  ${IfThen} $PassiveMode = 1 ${|} Abort ${|}
  ${IfThen} ${Silent} ${|} Abort ${|}

  Call PageBegin
  StrCpy $R8 "You're all set"
  StrCpy $R7 "${PRODUCTNAME} is installed and ready to go."
  Call PageTitles

  !insertmacro SLABEL $0 ${CX} 170 ${CW} 16 "INSTALLED TO" $FontCaps ${C_DIM} ${C_BG} ${FL_LEFT}
  !insertmacro SLABEL $0 ${CX} 190 ${CW} 42 "" $FontBody ${C_TEXT} ${C_FIELD} ${FL_LEFT}
  !insertmacro ROUND $0 ${CW} 42 12
  !insertmacro SLABEL $0 310 190 366 42 "$INSTDIR" $FontBody ${C_TEXT} ${C_FIELD} ${FL_PATH}

  !insertmacro BUTTON $B1 ${CX} 294 ${CW} 48 "Launch ${PRODUCTNAME}" ${C_WHITE} ${C_ACCENT} 48
  !insertmacro BUTTON $B2 ${CX} 350 ${CW} 48 "Close" ${C_TEXT} ${C_FIELD} 48
  StrCpy $Hv1 $B1
  StrCpy $Hv2 $B2
  ${NSD_OnClick} $B1 PageFinishClick
  ${NSD_OnClick} $B2 PageFinishClick
  ${NSD_CreateTimer} HoverTick 40
  nsDialogs::Show
FunctionEnd

Function PageFinishClick
  Pop $0
  ${NSD_KillTimer} HoverTick
  ${If} $0 == $B1
    nsis_tauri_utils::RunAsUser "$INSTDIR\${MAINBINARYNAME}.exe" ""
  ${EndIf}
  ; Next on the last page closes the installer.
  SendMessage $HWNDPARENT 0x408 1 0
FunctionEnd

; ---------------------------------------------------------------------------
; Uninstaller
; ---------------------------------------------------------------------------
Function un.PageConfirm
  ${IfThen} $PassiveMode = 1 ${|} Abort ${|}
  ${IfThen} $UpdateMode = 1 ${|} Abort ${|}

  Call un.PageBegin
  StrCpy $R8 "Uninstall ${PRODUCTNAME}"
  StrCpy $R7 "This removes the launcher from your computer."
  Call un.PageTitles

  !insertmacro NSLABEL $B2 ${CX} 190 22 22 "" $FontMar ${C_WHITE} ${C_FIELD2} ${FL_BTN}
  !insertmacro ROUND $B2 22 22 7
  !insertmacro NSLABEL $B3 330 188 358 26 "$(deleteAppData)" $FontBody ${C_TEXT} ${C_BG} ${FL_LINK}
  !insertmacro SLABEL $0 330 218 358 40 "Your settings, accounts and logs. Worlds and game files are never touched." $FontSmall ${C_DIM} ${C_BG} ${FL_LEFT}

  !insertmacro BUTTON $B1 ${CX} 294 ${CW} 48 "Uninstall" ${C_WHITE} ${C_DANGER} 48
  !insertmacro BUTTON $B4 ${CX} 350 ${CW} 48 "Cancel" ${C_TEXT} ${C_FIELD} 48
  StrCpy $Hv4 $B1
  StrCpy $Hv2 $B4
  StrCpy $DeleteAppDataCheckboxState 0
  ${NSD_OnClick} $B1 un.PageConfirmClick
  ${NSD_OnClick} $B2 un.PageConfirmClick
  ${NSD_OnClick} $B3 un.PageConfirmClick
  ${NSD_OnClick} $B4 un.PageConfirmClick
  ${NSD_CreateTimer} un.HoverTick 40
  nsDialogs::Show
FunctionEnd

Function un.PageConfirmClick
  Pop $0
  ${If} $0 == $B1
    SendMessage $HWNDPARENT 0x408 1 0
  ${ElseIf} $0 == $B4
    SendMessage $HWNDPARENT ${WM_CLOSE} 0 0
  ${Else}
    ${If} $DeleteAppDataCheckboxState = 1
      StrCpy $DeleteAppDataCheckboxState 0
      SetCtlColors $B2 ${C_FIELD2} ${C_FIELD2}
      SendMessage $B2 ${WM_SETTEXT} 0 "STR:"
    ${Else}
      StrCpy $DeleteAppDataCheckboxState 1
      SetCtlColors $B2 ${C_WHITE} ${C_ACCENT}
      SendMessage $B2 ${WM_SETTEXT} 0 "STR:a"
    ${EndIf}
    System::Call 'user32::InvalidateRect(p $B2, p 0, i 1)'
  ${EndIf}
FunctionEnd

Function un.PageConfirmLeave
  ${NSD_KillTimer} un.HoverTick
FunctionEnd

Function un.InstShow
  StrCpy $R8 "Uninstalling ${PRODUCTNAME}"
  StrCpy $R7 "Removing files and shortcuts."
  Call un.ProgressShell
FunctionEnd

Function un.PageDone
  ${IfThen} $PassiveMode = 1 ${|} Abort ${|}
  ${IfThen} $UpdateMode = 1 ${|} Abort ${|}

  Call un.PageBegin
  StrCpy $R8 "${PRODUCTNAME} was removed"
  StrCpy $R7 "Thanks for trying it. You can reinstall any time."
  Call un.PageTitles
  !insertmacro BUTTON $B1 ${CX} 350 ${CW} 48 "Close" ${C_WHITE} ${C_ACCENT} 48
  StrCpy $Hv1 $B1
  ${NSD_OnClick} $B1 un.PageDoneClick
  ${NSD_CreateTimer} un.HoverTick 40
  nsDialogs::Show
FunctionEnd

Function un.PageDoneClick
  Pop $0
  ${NSD_KillTimer} un.HoverTick
  SendMessage $HWNDPARENT 0x408 1 0
FunctionEnd

!define MUI_CUSTOMFUNCTION_GUIINIT GuiInit
Function GuiInit
  InitPluginsDir
  ; Pick the artwork closest to this screen's scaling.
  System::Call 'user32::GetDpiForSystem() i .r0'
  ${If} $0 < 110
    File "/oname=$PLUGINSDIR\art.bmp" "${ART_DIR}\art_100.bmp"
  ${ElseIf} $0 < 135
    File "/oname=$PLUGINSDIR\art.bmp" "${ART_DIR}\art_125.bmp"
  ${ElseIf} $0 < 170
    File "/oname=$PLUGINSDIR\art.bmp" "${ART_DIR}\art_150.bmp"
  ${Else}
    File "/oname=$PLUGINSDIR\art.bmp" "${ART_DIR}\art_200.bmp"
  ${EndIf}
  Call ShellInit
FunctionEnd

; (MUI only generates un.onGUIInit for its own pages, so define it directly.)
Function un.onGUIInit
  Call un.ShellInit
FunctionEnd

;Languages
; PageReinstall reads the misspelled `choowHowToInstall` as a fallback, and makensis warns
; about a language string that is read but never set, so default it to an empty string for
; every language. This runs before the language files are included, so a custom language
; file that only defines the old spelling overrides the default and the fallback shows its
; text. `0` as the language id means the language inserted right above.
; TODO: remove the `choowHowToInstall` fallback in a future major version
{{#each languages}}
!insertmacro MUI_LANGUAGE "{{this}}"
LangString choowHowToInstall 0 ""
{{/each}}
!insertmacro MUI_RESERVEFILE_LANGDLL
{{#each language_files}}
  !include "{{this}}"
{{/each}}

Function .onInit
  StrCpy $CreateDesktopShortcut 1
  StrCpy $CreateStartMenuShortcut 1
  StrCpy $AppStartMenuFolder "${STARTMENUFOLDER}"
  ${GetOptions} $CMDLINE "/P" $PassiveMode
  ${IfNot} ${Errors}
    StrCpy $PassiveMode 1
  ${EndIf}

  ${GetOptions} $CMDLINE "/NS" $NoShortcutMode
  ${IfNot} ${Errors}
    StrCpy $NoShortcutMode 1
  ${EndIf}

  ${GetOptions} $CMDLINE "/UPDATE" $UpdateMode
  ${IfNot} ${Errors}
    StrCpy $UpdateMode 1
  ${EndIf}

  !if "${DISPLAYLANGUAGESELECTOR}" == "true"
    !insertmacro MUI_LANGDLL_DISPLAY
  !endif

  !insertmacro SetContext

  ${If} $INSTDIR == "${PLACEHOLDER_INSTALL_DIR}"
    ; Set default install location
    !if "${INSTALLMODE}" == "perMachine"
      ${If} ${RunningX64}
        !if "${ARCH}" == "x64"
          StrCpy $INSTDIR "$PROGRAMFILES64\${PRODUCTNAME}"
        !else if "${ARCH}" == "arm64"
          StrCpy $INSTDIR "$PROGRAMFILES64\${PRODUCTNAME}"
        !else
          StrCpy $INSTDIR "$PROGRAMFILES\${PRODUCTNAME}"
        !endif
      ${Else}
        StrCpy $INSTDIR "$PROGRAMFILES\${PRODUCTNAME}"
      ${EndIf}
    !else if "${INSTALLMODE}" == "currentUser"
      StrCpy $INSTDIR "$LOCALAPPDATA\${PRODUCTNAME}"
    !endif

    Call RestorePreviousInstallLocation
  ${EndIf}


  !if "${INSTALLMODE}" == "both"
    !insertmacro MULTIUSER_INIT
  !endif

  ; Abort downgrades if they are disabled, in the modes that skip the reinstall page choice:
  ; silent, passive and update
  !if "${ALLOWDOWNGRADES}" == "false"
  ${If} ${Silent}
  ${OrIf} $PassiveMode = 1
  ${OrIf} $UpdateMode = 1
    ; Compare with the same installation the reinstall page would: a WiX one first
    Call FindWixInstall
    ${If} $R6 != ""
      ReadRegStr $R0 HKLM "$R6" "DisplayVersion"
    ${Else}
      ReadRegStr $R0 SHCTX "${UNINSTKEY}" "DisplayVersion"
    ${EndIf}
    nsis_tauri_utils::SemverCompare "${VERSION}" $R0
    Pop $R0
    ; If downgrading
    ${If} $R0 = -1
      ${If} ${Silent}
        System::Call 'kernel32::AttachConsole(i -1)i.r0'
        ${If} $0 <> 0
          System::Call 'kernel32::GetStdHandle(i -11)i.r0'
          System::call 'kernel32::SetConsoleTextAttribute(i r0, i 0x0004)' ; set red color
          FileWrite $0 "$(silentDowngrades)"
        ${EndIf}
      ${Else}
        MessageBox MB_ICONSTOP "$(silentDowngrades)"
      ${EndIf}
      Abort
    ${EndIf}
  ${EndIf}
  !endif
FunctionEnd

Section WebView2
  ; Check if Webview2 is already installed and skip this section
  ${If} ${RunningX64}
    ReadRegStr $4 HKLM "SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\${WEBVIEW2APPGUID}" "pv"
  ${Else}
    ReadRegStr $4 HKLM "SOFTWARE\Microsoft\EdgeUpdate\Clients\${WEBVIEW2APPGUID}" "pv"
  ${EndIf}
  ${If} $4 == ""
    ReadRegStr $4 HKCU "SOFTWARE\Microsoft\EdgeUpdate\Clients\${WEBVIEW2APPGUID}" "pv"
  ${EndIf}

  ${If} $4 == ""
    ; Webview2 installation
    ;
    ; Skip if updating
    ${If} $UpdateMode <> 1
      !if "${INSTALLWEBVIEW2MODE}" == "downloadBootstrapper"
        Delete "$TEMP\MicrosoftEdgeWebview2Setup.exe"
        DetailPrint "$(webview2Downloading)"
        NSISdl::download "https://go.microsoft.com/fwlink/p/?LinkId=2124703" "$TEMP\MicrosoftEdgeWebview2Setup.exe"
        Pop $0
        ${If} $0 == "success"
          DetailPrint "$(webview2DownloadSuccess)"
        ${Else}
          DetailPrint "$(webview2DownloadError)"
          Abort "$(webview2AbortError)"
        ${EndIf}
        StrCpy $6 "$TEMP\MicrosoftEdgeWebview2Setup.exe"
        Goto install_webview2
      !endif

      !if "${INSTALLWEBVIEW2MODE}" == "embedBootstrapper"
        Delete "$TEMP\MicrosoftEdgeWebview2Setup.exe"
        File "/oname=$TEMP\MicrosoftEdgeWebview2Setup.exe" "${WEBVIEW2BOOTSTRAPPERPATH}"
        DetailPrint "$(installingWebview2)"
        StrCpy $6 "$TEMP\MicrosoftEdgeWebview2Setup.exe"
        Goto install_webview2
      !endif

      !if "${INSTALLWEBVIEW2MODE}" == "offlineInstaller"
        Delete "$TEMP\MicrosoftEdgeWebView2RuntimeInstaller.exe"
        File "/oname=$TEMP\MicrosoftEdgeWebView2RuntimeInstaller.exe" "${WEBVIEW2INSTALLERPATH}"
        DetailPrint "$(installingWebview2)"
        StrCpy $6 "$TEMP\MicrosoftEdgeWebView2RuntimeInstaller.exe"
        Goto install_webview2
      !endif

      Goto webview2_done

      install_webview2:
        DetailPrint "$(installingWebview2)"
        ; $6 holds the path to the webview2 installer
        ExecWait "$6 ${WEBVIEW2INSTALLERARGS} /install" $1
        ${If} $1 = 0
          DetailPrint "$(webview2InstallSuccess)"
        ${Else}
          DetailPrint "$(webview2InstallError)"
          Abort "$(webview2AbortError)"
        ${EndIf}
      webview2_done:
    ${EndIf}
  ${Else}
    !if "${MINIMUMWEBVIEW2VERSION}" != ""
      ${VersionCompare} "${MINIMUMWEBVIEW2VERSION}" "$4" $R0
      ${If} $R0 = 1
        update_webview:
          DetailPrint "$(installingWebview2)"
          ${If} ${RunningX64}
            ReadRegStr $R1 HKLM "SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate" "path"
          ${Else}
            ReadRegStr $R1 HKLM "SOFTWARE\Microsoft\EdgeUpdate" "path"
          ${EndIf}
          ${If} $R1 == ""
            ReadRegStr $R1 HKCU "SOFTWARE\Microsoft\EdgeUpdate" "path"
          ${EndIf}
          ${If} $R1 != ""
            ; Chromium updater docs: https://source.chromium.org/chromium/chromium/src/+/main:docs/updater/user_manual.md
            ; Modified from "HKEY_LOCAL_MACHINE\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\Microsoft EdgeWebView\ModifyPath"
            ExecWait `"$R1" /install appguid=${WEBVIEW2APPGUID}&needsadmin=true` $1
            ${If} $1 = 0
              DetailPrint "$(webview2InstallSuccess)"
            ${Else}
              MessageBox MB_ICONEXCLAMATION|MB_ABORTRETRYIGNORE "$(webview2InstallError)" IDIGNORE ignore IDRETRY update_webview
              Quit
              ignore:
            ${EndIf}
          ${EndIf}
      ${EndIf}
    !endif
  ${EndIf}
SectionEnd

Section Install
  SetOutPath $INSTDIR

  !ifmacrodef NSIS_HOOK_PREINSTALL
    !insertmacro NSIS_HOOK_PREINSTALL
  !endif

  !insertmacro CheckIfAppIsRunning "$INSTDIR\${MAINBINARYNAME}.exe" "${PRODUCTNAME}"

  ; Copy main executable
  File "${MAINBINARYSRCPATH}"

  ; Copy resources
  {{#each resources_dirs}}
    CreateDirectory "$INSTDIR\\{{this}}"
  {{/each}}
  {{#each resources}}
    File /a "/oname={{this.[1]}}" "{{no-escape @key}}"
  {{/each}}

  ; Copy external binaries
  {{#each binaries}}
    File /a "/oname={{this}}" "{{no-escape @key}}"
  {{/each}}

  ; Create file associations
  {{#each file_associations as |association| ~}}
    {{#each association.ext as |ext| ~}}
       !insertmacro APP_ASSOCIATE "{{ext}}" "{{or association.name ext}}" "{{association-description association.description ext}}" "$\"$INSTDIR\${MAINBINARYNAME}.exe$\",0" "Open with ${PRODUCTNAME}" "$\"$INSTDIR\${MAINBINARYNAME}.exe$\" $\"%1$\""
    {{/each}}
  {{/each}}

  ; Register deep links
  {{#each deep_link_protocols as |protocol| ~}}
    WriteRegStr SHCTX "Software\Classes\\{{protocol}}" "URL Protocol" ""
    WriteRegStr SHCTX "Software\Classes\\{{protocol}}" "" "URL:${BUNDLEID} protocol"
    WriteRegStr SHCTX "Software\Classes\\{{protocol}}\DefaultIcon" "" "$\"$INSTDIR\${MAINBINARYNAME}.exe$\",0"
    WriteRegStr SHCTX "Software\Classes\\{{protocol}}\shell\open\command" "" "$\"$INSTDIR\${MAINBINARYNAME}.exe$\" $\"%1$\""
  {{/each}}

  ; Create uninstaller
  WriteUninstaller "$INSTDIR\uninstall.exe"

  ; Save $INSTDIR in registry for future installations
  WriteRegStr SHCTX "${MANUPRODUCTKEY}" "" $INSTDIR

  !if "${INSTALLMODE}" == "both"
    ; Save install mode to be selected by default for the next installation such as updating
    ; or when uninstalling
    WriteRegStr SHCTX "${UNINSTKEY}" $MultiUser.InstallMode 1
  !endif

  ; Remove old main binary if it doesn't match new main binary name
  ReadRegStr $OldMainBinaryName SHCTX "${UNINSTKEY}" "MainBinaryName"
  ${If} $OldMainBinaryName != ""
  ${AndIf} $OldMainBinaryName != "${MAINBINARYNAME}.exe"
    Delete "$INSTDIR\$OldMainBinaryName"
  ${EndIf}

  ; Save current MAINBINARYNAME for future updates
  WriteRegStr SHCTX "${UNINSTKEY}" "MainBinaryName" "${MAINBINARYNAME}.exe"

  ; Registry information for add/remove programs
  WriteRegStr SHCTX "${UNINSTKEY}" "DisplayName" "${PRODUCTNAME}"
  WriteRegStr SHCTX "${UNINSTKEY}" "DisplayIcon" "$\"$INSTDIR\${MAINBINARYNAME}.exe$\""
  WriteRegStr SHCTX "${UNINSTKEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr SHCTX "${UNINSTKEY}" "Publisher" "${MANUFACTURER}"
  WriteRegStr SHCTX "${UNINSTKEY}" "InstallLocation" "$\"$INSTDIR$\""
  WriteRegStr SHCTX "${UNINSTKEY}" "UninstallString" "$\"$INSTDIR\uninstall.exe$\""
  WriteRegDWORD SHCTX "${UNINSTKEY}" "NoModify" "1"
  WriteRegDWORD SHCTX "${UNINSTKEY}" "NoRepair" "1"

  ${GetSize} "$INSTDIR" "/M=uninstall.exe /S=0K /G=0" $0 $1 $2
  IntOp $0 $0 + ${ESTIMATEDSIZE}
  IntFmt $0 "0x%08X" $0
  WriteRegDWORD SHCTX "${UNINSTKEY}" "EstimatedSize" "$0"

  !if "${HOMEPAGE}" != ""
    WriteRegStr SHCTX "${UNINSTKEY}" "URLInfoAbout" "${HOMEPAGE}"
    WriteRegStr SHCTX "${UNINSTKEY}" "URLUpdateInfo" "${HOMEPAGE}"
    WriteRegStr SHCTX "${UNINSTKEY}" "HelpLink" "${HOMEPAGE}"
  !endif

  ; Create start menu shortcut
  ${If} $CreateStartMenuShortcut = 1
    Call CreateOrUpdateStartMenuShortcut
  ${EndIf}

  ; Desktop shortcut chosen on the options page (silent/passive installs use the default, 1)
  ${If} $CreateDesktopShortcut = 1
    Call CreateOrUpdateDesktopShortcut
  ${EndIf}

  ; Create desktop shortcut for silent and passive installers
  ; because finish page will be skipped
  !ifmacrodef NSIS_HOOK_POSTINSTALL
    !insertmacro NSIS_HOOK_POSTINSTALL
  !endif

  ; Move straight on to the "done" page (passive installs close right there).
  SetAutoClose true
SectionEnd

Function .onInstSuccess
  ; Check for `/R` flag only in silent and passive installers because
  ; GUI installer has a toggle for the user to (re)start the app
  ${If} $PassiveMode = 1
  ${OrIf} ${Silent}
    ${GetOptions} $CMDLINE "/R" $R0
    ${IfNot} ${Errors}
      ${GetOptions} $CMDLINE "/ARGS" $R0
      nsis_tauri_utils::RunAsUser "$INSTDIR\${MAINBINARYNAME}.exe" "$R0"
    ${EndIf}
  ${EndIf}
FunctionEnd

Function un.onInit
  !insertmacro SetContext

  !if "${INSTALLMODE}" == "both"
    !insertmacro MULTIUSER_UNINIT
  !endif

  !insertmacro MUI_UNGETLANGUAGE

  ${GetOptions} $CMDLINE "/P" $PassiveMode
  ${IfNot} ${Errors}
    StrCpy $PassiveMode 1
  ${EndIf}

  ${GetOptions} $CMDLINE "/UPDATE" $UpdateMode
  ${IfNot} ${Errors}
    StrCpy $UpdateMode 1
  ${EndIf}
FunctionEnd

Section Uninstall

  !ifmacrodef NSIS_HOOK_PREUNINSTALL
    !insertmacro NSIS_HOOK_PREUNINSTALL
  !endif

  !insertmacro CheckIfAppIsRunning "$INSTDIR\${MAINBINARYNAME}.exe" "${PRODUCTNAME}"

  ; Delete the app directory and its content from disk
  ; Copy main executable
  Delete "$INSTDIR\${MAINBINARYNAME}.exe"

  ; Delete resources
  {{#each resources}}
    Delete "$INSTDIR\\{{this.[1]}}"
  {{/each}}

  ; Delete external binaries
  {{#each binaries}}
    Delete "$INSTDIR\\{{this}}"
  {{/each}}

  ; Delete app associations
  {{#each file_associations as |association| ~}}
    {{#each association.ext as |ext| ~}}
      !insertmacro APP_UNASSOCIATE "{{ext}}" "{{or association.name ext}}"
    {{/each}}
  {{/each}}

  ; Delete deep links
  {{#each deep_link_protocols as |protocol| ~}}
    ReadRegStr $R7 SHCTX "Software\Classes\\{{protocol}}\shell\open\command" ""
    ${If} $R7 == "$\"$INSTDIR\${MAINBINARYNAME}.exe$\" $\"%1$\""
      DeleteRegKey SHCTX "Software\Classes\\{{protocol}}"
    ${EndIf}
  {{/each}}


  ; Delete uninstaller
  Delete "$INSTDIR\uninstall.exe"

  {{#each resources_ancestors}}
  RMDir /REBOOTOK "$INSTDIR\\{{this}}"
  {{/each}}
  RMDir "$INSTDIR"

  ; Remove shortcuts if not updating
  ${If} $UpdateMode <> 1
    !insertmacro DeleteAppUserModelId

    ; Remove start menu shortcut
    StrCpy $AppStartMenuFolder "${STARTMENUFOLDER}"
    !insertmacro IsShortcutTarget "$SMPROGRAMS\$AppStartMenuFolder\${PRODUCTNAME}.lnk" "$INSTDIR\${MAINBINARYNAME}.exe"
    Pop $0
    ${If} $0 = 1
      !insertmacro UnpinShortcut "$SMPROGRAMS\$AppStartMenuFolder\${PRODUCTNAME}.lnk"
      Delete "$SMPROGRAMS\$AppStartMenuFolder\${PRODUCTNAME}.lnk"
      RMDir "$SMPROGRAMS\$AppStartMenuFolder"
    ${EndIf}
    !insertmacro IsShortcutTarget "$SMPROGRAMS\${PRODUCTNAME}.lnk" "$INSTDIR\${MAINBINARYNAME}.exe"
    Pop $0
    ${If} $0 = 1
      !insertmacro UnpinShortcut "$SMPROGRAMS\${PRODUCTNAME}.lnk"
      Delete "$SMPROGRAMS\${PRODUCTNAME}.lnk"
    ${EndIf}

    ; Remove desktop shortcuts
    !insertmacro IsShortcutTarget "$DESKTOP\${PRODUCTNAME}.lnk" "$INSTDIR\${MAINBINARYNAME}.exe"
    Pop $0
    ${If} $0 = 1
      !insertmacro UnpinShortcut "$DESKTOP\${PRODUCTNAME}.lnk"
      Delete "$DESKTOP\${PRODUCTNAME}.lnk"
    ${EndIf}
  ${EndIf}

  ; Remove registry information for add/remove programs
  !if "${INSTALLMODE}" == "both"
    DeleteRegKey SHCTX "${UNINSTKEY}"
  !else if "${INSTALLMODE}" == "perMachine"
    DeleteRegKey HKLM "${UNINSTKEY}"
  !else
    DeleteRegKey HKCU "${UNINSTKEY}"
  !endif

  ; Removes the Autostart entry for ${PRODUCTNAME} from the HKCU Run key if it exists.
  ; This ensures the program does not launch automatically after uninstallation if it exists.
  ; If it doesn't exist, it does nothing.
  ; We do this when not updating (to preserve the registry value on updates)
  ${If} $UpdateMode <> 1
    DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "${PRODUCTNAME}"
  ${EndIf}

  ; Delete app data if the checkbox is selected
  ; and if not updating
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    ; Clear the install location $INSTDIR from registry
    DeleteRegKey SHCTX "${MANUPRODUCTKEY}"
    DeleteRegKey /ifempty SHCTX "${MANUKEY}"

    ; Clear the install language from registry
    DeleteRegValue HKCU "${MANUPRODUCTKEY}" "Installer Language"
    DeleteRegKey /ifempty HKCU "${MANUPRODUCTKEY}"
    DeleteRegKey /ifempty HKCU "${MANUKEY}"

    SetShellVarContext current
    RmDir /r "$APPDATA\${BUNDLEID}"
    RmDir /r "$LOCALAPPDATA\${BUNDLEID}"
  ${EndIf}

  !ifmacrodef NSIS_HOOK_POSTUNINSTALL
    !insertmacro NSIS_HOOK_POSTUNINSTALL
  !endif

  ; Move on to the "done" page (passive and update runs skip it and close).
  SetAutoClose true
SectionEnd

Function RestorePreviousInstallLocation
  ReadRegStr $4 SHCTX "${MANUPRODUCTKEY}" ""
  StrCmp $4 "" +2 0
    StrCpy $INSTDIR $4
FunctionEnd

Function Skip
  Abort
FunctionEnd

Function SkipIfPassive
  ${IfThen} $PassiveMode = 1  ${|} Abort ${|}
FunctionEnd
Function un.SkipIfPassive
  ${IfThen} $PassiveMode = 1  ${|} Abort ${|}
FunctionEnd

Function CreateOrUpdateStartMenuShortcut
  ; We used to use product name as MAINBINARYNAME
  ; migrate old shortcuts to target the new MAINBINARYNAME
  StrCpy $R0 0

  !insertmacro IsShortcutTarget "$SMPROGRAMS\$AppStartMenuFolder\${PRODUCTNAME}.lnk" "$INSTDIR\$OldMainBinaryName"
  Pop $0
  ${If} $0 = 1
    !insertmacro SetShortcutTarget "$SMPROGRAMS\$AppStartMenuFolder\${PRODUCTNAME}.lnk" "$INSTDIR\${MAINBINARYNAME}.exe"
    StrCpy $R0 1
  ${EndIf}

  !insertmacro IsShortcutTarget "$SMPROGRAMS\${PRODUCTNAME}.lnk" "$INSTDIR\$OldMainBinaryName"
  Pop $0
  ${If} $0 = 1
    !insertmacro SetShortcutTarget "$SMPROGRAMS\${PRODUCTNAME}.lnk" "$INSTDIR\${MAINBINARYNAME}.exe"
    StrCpy $R0 1
  ${EndIf}

  ${If} $R0 = 1
    Return
  ${EndIf}

  ; Skip creating shortcut if in update mode or no shortcut mode
  ; but always create if migrating from wix
  ${If} $WixMode = 0
    ${If} $UpdateMode = 1
    ${OrIf} $NoShortcutMode = 1
      Return
    ${EndIf}
  ${EndIf}

  !if "${STARTMENUFOLDER}" != ""
    CreateDirectory "$SMPROGRAMS\$AppStartMenuFolder"
    CreateShortcut "$SMPROGRAMS\$AppStartMenuFolder\${PRODUCTNAME}.lnk" "$INSTDIR\${MAINBINARYNAME}.exe"
    !insertmacro SetLnkAppUserModelId "$SMPROGRAMS\$AppStartMenuFolder\${PRODUCTNAME}.lnk"
  !else
    CreateShortcut "$SMPROGRAMS\${PRODUCTNAME}.lnk" "$INSTDIR\${MAINBINARYNAME}.exe"
    !insertmacro SetLnkAppUserModelId "$SMPROGRAMS\${PRODUCTNAME}.lnk"
  !endif
FunctionEnd

Function CreateOrUpdateDesktopShortcut
  ; We used to use product name as MAINBINARYNAME
  ; migrate old shortcuts to target the new MAINBINARYNAME
  !insertmacro IsShortcutTarget "$DESKTOP\${PRODUCTNAME}.lnk" "$INSTDIR\$OldMainBinaryName"
  Pop $0
  ${If} $0 = 1
    !insertmacro SetShortcutTarget "$DESKTOP\${PRODUCTNAME}.lnk" "$INSTDIR\${MAINBINARYNAME}.exe"
    Return
  ${EndIf}

  ; Skip creating shortcut if in update mode or no shortcut mode
  ; but always create if migrating from wix
  ${If} $WixMode = 0
    ${If} $UpdateMode = 1
    ${OrIf} $NoShortcutMode = 1
      Return
    ${EndIf}
  ${EndIf}

  CreateShortcut "$DESKTOP\${PRODUCTNAME}.lnk" "$INSTDIR\${MAINBINARYNAME}.exe"
  !insertmacro SetLnkAppUserModelId "$DESKTOP\${PRODUCTNAME}.lnk"
FunctionEnd

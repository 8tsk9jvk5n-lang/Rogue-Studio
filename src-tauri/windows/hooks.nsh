; Rogue Studio installer hooks (Tauri NSIS).
;
; Game capture of Vulkan games needs OBS's Vulkan layer registered with the
; Vulkan loader, as OBS's own installer does. The installer is per-user, so
; the layer is registered for the current user (HKCU); the loader reads both
; manifests and uses the one that matches each game (64- or 32-bit).

!define ROGUE_VK_KEY "Software\Khronos\Vulkan\ImplicitLayers"
!define ROGUE_VK_DIR "$INSTDIR\obs\data\obs-plugins\win-capture"

!macro NSIS_HOOK_POSTINSTALL
  ; A change to the system's configuration, so the installer says so.
  DetailPrint "Registering OBS's Vulkan layer for game capture of Vulkan games (for this user; removed again when Rogue Studio is uninstalled)."
  ${If} ${FileExists} "${ROGUE_VK_DIR}\obs-vulkan64.json"
    WriteRegDWORD HKCU "${ROGUE_VK_KEY}" "${ROGUE_VK_DIR}\obs-vulkan64.json" 0
  ${EndIf}
  ${If} ${FileExists} "${ROGUE_VK_DIR}\obs-vulkan32.json"
    WriteRegDWORD HKCU "${ROGUE_VK_KEY}" "${ROGUE_VK_DIR}\obs-vulkan32.json" 0
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  DetailPrint "Removing OBS's Vulkan layer registration."
  DeleteRegValue HKCU "${ROGUE_VK_KEY}" "${ROGUE_VK_DIR}\obs-vulkan64.json"
  DeleteRegValue HKCU "${ROGUE_VK_KEY}" "${ROGUE_VK_DIR}\obs-vulkan32.json"
!macroend

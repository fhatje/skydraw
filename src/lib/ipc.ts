import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

import type {
  AppConfig,
  AppRuntimeState,
  DemoScene,
  OverlaySnapshot,
} from "@/schema/annotations";

export interface HitRect {
  x: number;
  y: number;
  w: number;
  h: number;
}

export const EVENT_OVERLAY_UPDATE = "overmark:overlay-update";
export const EVENT_STATUS_UPDATE = "overmark:status-update";
export const EVENT_OVERLAY_CAPTURE_MASK = "overmark:overlay-capture-mask";

export const api = {
  getOverlaySnapshot: () => invoke<OverlaySnapshot>("get_overlay_snapshot"),
  getRuntimeState: () => invoke<AppRuntimeState>("get_runtime_state"),
  getConfig: () => invoke<AppConfig>("get_config"),
  updateConfig: (config: AppConfig) =>
    invoke<AppConfig>("update_config", { config }),
  loadDemoScene: (scene: DemoScene) =>
    invoke<OverlaySnapshot>("load_demo_scene", { scene }),
  clearAnnotations: () => invoke<OverlaySnapshot>("clear_annotations"),
  dismissAnnotation: (id: string) =>
    invoke<OverlaySnapshot>("dismiss_annotation", { id }),
  dismissClickTarget: (id: string) =>
    invoke<OverlaySnapshot>("dismiss_click_target", { id }),
  setOverlayInteractive: (interactive: boolean) =>
    invoke<OverlaySnapshot>("set_overlay_interactive", { interactive }),
  setOverlayHitRegions: (regions: HitRect[]) =>
    invoke<void>("set_overlay_hit_regions", { regions }),
  setOverlayDragging: (dragging: boolean) =>
    invoke<void>("set_overlay_dragging", { dragging }),
  openSettingsWindow: () => invoke<void>("open_settings_window"),
  quitApp: () => invoke<void>("quit_app"),
};

export function onOverlayUpdate(
  cb: (snapshot: OverlaySnapshot) => void
): Promise<UnlistenFn> {
  return listen<OverlaySnapshot>(EVENT_OVERLAY_UPDATE, (event) =>
    cb(event.payload)
  );
}

export function onStatusUpdate(
  cb: (status: AppRuntimeState) => void
): Promise<UnlistenFn> {
  return listen<AppRuntimeState>(EVENT_STATUS_UPDATE, (event) =>
    cb(event.payload)
  );
}

export function onOverlayCaptureMask(
  cb: (masked: boolean) => void
): Promise<UnlistenFn> {
  return listen<boolean>(EVENT_OVERLAY_CAPTURE_MASK, (event) =>
    cb(event.payload)
  );
}

import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

import type {
  AnnotationBatch,
  AppConfig,
  AppRuntimeState,
  CaptureMode,
  DemoScene,
  LocalModelInfo,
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
  applyAnnotationBatch: (batch: AnnotationBatch) =>
    invoke<OverlaySnapshot>("apply_annotation_batch", { batch }),
  loadDemoScene: (scene: DemoScene) =>
    invoke<OverlaySnapshot>("load_demo_scene", { scene }),
  dismissAnnotation: (id: string) =>
    invoke<OverlaySnapshot>("dismiss_annotation", { id }),
  clearAnnotations: () => invoke<OverlaySnapshot>("clear_annotations"),
  setOverlayInteractive: (interactive: boolean) =>
    invoke<OverlaySnapshot>("set_overlay_interactive", { interactive }),
  setOverlayHitRegions: (regions: HitRect[]) =>
    invoke<void>("set_overlay_hit_regions", { regions }),
  setOverlayDragging: (dragging: boolean) =>
    invoke<void>("set_overlay_dragging", { dragging }),
  nudgePromptBar: (dx: number, dy: number) =>
    invoke<void>("nudge_prompt_bar", { dx, dy }),
  setCaptureMode: (mode: CaptureMode) =>
    invoke<AppRuntimeState>("set_capture_mode", { mode }),
  getConfig: () => invoke<AppConfig>("get_config"),
  updateConfig: (config: AppConfig) =>
    invoke<AppConfig>("update_config", { config }),
  selectModel: (
    provider: AppConfig["llm_provider"],
    model: string,
    baseUrl?: string | null
  ) =>
    invoke<AppRuntimeState>("select_model", {
      provider,
      model,
      baseUrl: baseUrl ?? null,
    }),
  discoverLocalModels: () => invoke<LocalModelInfo[]>("discover_local_models"),
  openSettingsWindow: () => invoke<void>("open_settings_window"),
  quitApp: () => invoke<void>("quit_app"),
  togglePromptBar: () => invoke<boolean>("toggle_prompt_bar"),
  submitPrompt: (prompt: string) =>
    invoke<OverlaySnapshot>("submit_prompt", { prompt }),
  cancelPrompt: () => invoke<AppRuntimeState>("cancel_prompt"),
  advanceGuideStep: () => invoke<OverlaySnapshot>("advance_guide_step"),
  toggleGuidePause: () => invoke<AppRuntimeState>("toggle_guide_pause"),
  stopGuide: () => invoke<AppRuntimeState>("stop_guide"),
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

import { z } from "zod";

export const CaptureModeSchema = z.enum(["ask", "watch", "guide"]);
export type CaptureMode = z.infer<typeof CaptureModeSchema>;

export const AnnotationColorSchema = z.enum([
  "amber",
  "coral",
  "cyan",
  "emerald",
  "violet",
]);
export type AnnotationColor = z.infer<typeof AnnotationColorSchema>;

export const NormalizedPointSchema = z.object({
  x: z.number().min(0).max(1000),
  y: z.number().min(0).max(1000),
});
export type NormalizedPoint = z.infer<typeof NormalizedPointSchema>;

export const NormalizedRectSchema = z.object({
  x: z.number().min(0).max(1000),
  y: z.number().min(0).max(1000),
  w: z.number().min(0).max(1000),
  h: z.number().min(0).max(1000),
});
export type NormalizedRect = z.infer<typeof NormalizedRectSchema>;

export const HighlightShapeSchema = z.enum(["box", "circle", "underline"]);
export type HighlightShape = z.infer<typeof HighlightShapeSchema>;

export const ArrowAnnotationSchema = z.object({
  kind: z.literal("arrow"),
  id: z.string(),
  from: NormalizedPointSchema,
  to: NormalizedPointSchema,
  label: z.string().nullable().optional(),
  color: AnnotationColorSchema.default("amber"),
  curve: z.number().min(-1).max(1).nullable().optional(),
  thickness: z.number().min(2).max(16).nullable().optional(),
  pulse_target: z.boolean().default(true),
});
export type ArrowAnnotation = z.infer<typeof ArrowAnnotationSchema>;

export const HighlightAnnotationSchema = z.object({
  kind: z.literal("highlight"),
  id: z.string(),
  rect: NormalizedRectSchema,
  shape: HighlightShapeSchema.default("box"),
  label: z.string().nullable().optional(),
  color: AnnotationColorSchema.default("amber"),
});
export type HighlightAnnotation = z.infer<typeof HighlightAnnotationSchema>;

export const StepBadgeAnnotationSchema = z.object({
  kind: z.literal("step_badge"),
  id: z.string(),
  at: NormalizedPointSchema,
  step: z.number().int().positive(),
  label: z.string().nullable().optional(),
  color: AnnotationColorSchema.default("amber"),
});
export type StepBadgeAnnotation = z.infer<typeof StepBadgeAnnotationSchema>;

export const CalloutAnnotationSchema = z.object({
  kind: z.literal("callout"),
  id: z.string(),
  anchor: NormalizedPointSchema.nullable().optional(),
  preferred_pos: NormalizedPointSchema,
  title: z.string().nullable().optional(),
  body_markdown: z.string(),
  color: AnnotationColorSchema.default("violet"),
  width_px: z.number().int().min(220).max(680).nullable().optional(),
});
export type CalloutAnnotation = z.infer<typeof CalloutAnnotationSchema>;

export const AnnotationSchema = z.discriminatedUnion("kind", [
  ArrowAnnotationSchema,
  HighlightAnnotationSchema,
  StepBadgeAnnotationSchema,
  CalloutAnnotationSchema,
]);
export type Annotation = z.infer<typeof AnnotationSchema>;

export const AnnotationOpSchema = z.enum([
  "replace_all",
  "upsert",
  "remove",
  "clear",
]);
export type AnnotationOp = z.infer<typeof AnnotationOpSchema>;

export const AnnotationBatchSchema = z.object({
  op: AnnotationOpSchema.default("replace_all"),
  annotations: z.array(AnnotationSchema).default([]),
  remove_ids: z.array(z.string()).default([]),
  summary: z.string().nullable().optional(),
  suggested_mode: CaptureModeSchema.nullable().optional(),
  step_completed: z.boolean().nullable().optional(),
  guide_done: z.boolean().nullable().optional(),
  next_instruction: z.string().nullable().optional(),
});
export type AnnotationBatch = z.infer<typeof AnnotationBatchSchema>;

export const SurfaceToneSchema = z.enum(["dark", "light"]);
export type SurfaceTone = z.infer<typeof SurfaceToneSchema>;

export const OverlaySnapshotSchema = z.object({
  annotations: z.array(AnnotationSchema),
  summary: z.string().nullable().optional(),
  interactive: z.boolean(),
  revision: z.number(),
  surface_tone: SurfaceToneSchema.default("dark"),
});
export type OverlaySnapshot = z.infer<typeof OverlaySnapshotSchema>;

export type DemoScene = "ui_walkthrough" | "pdf_math_derivation";

export interface PlatformCapabilities {
  os: string;
  display_server: string;
  click_through_supported: boolean;
  capture_self_exclusion_supported: boolean;
  excluded_apps_supported: boolean;
  notes?: string | null;
}

export interface LocalModelInfo {
  name: string;
  display_name?: string | null;
  description?: string | null;
  provider: AppConfig["llm_provider"];
  base_url: string;
  supports_vision: boolean;
  size_bytes?: number | null;
}

export interface SessionStatus {
  memory_turns: number;
  guide_active: boolean;
  guide_paused: boolean;
  guide_goal?: string | null;
  guide_step: number;
  guide_instruction?: string | null;
  guide_done: boolean;
}

export interface AppRuntimeState {
  capture_mode: CaptureMode;
  capture_active: boolean;
  busy: boolean;
  mic_active: boolean;
  overlay_interactive: boolean;
  annotation_count: number;
  configured_provider: AppConfig["llm_provider"];
  configured_model: string;
  active_model?: string | null;
  status_message?: string | null;
  last_error?: string | null;
  session: SessionStatus;
  platform: PlatformCapabilities;
}

export interface AppConfig {
  llm_provider:
    | "gemini"
    | "open_ai"
    | "anthropic"
    | "open_ai_compatible"
    | "ollama"
    | "codex_cli";
  llm_auth: "api_key" | "local_no_auth" | "o_auth_device_code" | "o_auth_pkce";
  llm_model: string;
  llm_base_url: string | null;
  vision_speed: "fast" | "accurate";

  stt_backend: "local_whisper" | "cloud_open_ai_compatible" | "direct_multimodal_audio";
  whisper_model: string;
  stt_language: string;

  default_capture_mode: CaptureMode;
  watch_interval_ms: number;
  diff_threshold: number;
  send_coordinate_grid: boolean;
  exclude_overlay_from_capture: boolean;
  excluded_apps: string[];

  marker_style: "hand_drawn" | "crisp_vector";
  font_scale: number;

  shortcut_toggle_bar: string;
  shortcut_clear_overlay: string;
  shortcut_toggle_interact: string;
}

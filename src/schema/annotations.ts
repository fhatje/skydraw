import { z } from "zod";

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
  dismiss_on_click: z.boolean().default(false),
  group: z.string().nullable().optional(),
});
export type ArrowAnnotation = z.infer<typeof ArrowAnnotationSchema>;

export const HighlightAnnotationSchema = z.object({
  kind: z.literal("highlight"),
  id: z.string(),
  rect: NormalizedRectSchema,
  shape: HighlightShapeSchema.default("box"),
  label: z.string().nullable().optional(),
  color: AnnotationColorSchema.default("amber"),
  dismiss_on_click: z.boolean().default(false),
  group: z.string().nullable().optional(),
});
export type HighlightAnnotation = z.infer<typeof HighlightAnnotationSchema>;

export const StepBadgeAnnotationSchema = z.object({
  kind: z.literal("step_badge"),
  id: z.string(),
  at: NormalizedPointSchema,
  step: z.number().int().positive(),
  label: z.string().nullable().optional(),
  color: AnnotationColorSchema.default("amber"),
  dismiss_on_click: z.boolean().default(false),
  group: z.string().nullable().optional(),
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
  dismiss_on_click: z.boolean().default(false),
  group: z.string().nullable().optional(),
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
  global_click_dismiss_supported: boolean;
  notes?: string | null;
}

export interface AppRuntimeState {
  overlay_interactive: boolean;
  annotation_count: number;
  status_message?: string | null;
  platform: PlatformCapabilities;
  executable_path: string;
}

export interface AppConfig {
  send_coordinate_grid: boolean;
  exclude_overlay_from_capture: boolean;
  excluded_apps: string[];
  shortcut_clear_overlay: string;
  shortcut_toggle_interact: string;
}

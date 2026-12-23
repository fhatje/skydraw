pub mod demo;
pub mod memory;
pub mod schema;

pub use demo::{build_demo_scene, DemoScene};
pub use memory::{GuideState, MemoryTurn, SessionMemory, SessionStatus};
pub use schema::{
    parse_batch_lenient, Annotation, AnnotationBatch, AnnotationColor, AnnotationOp,
    AnnotationStore, CaptureMode, HighlightShape, NormalizedPoint, NormalizedRect, OverlaySnapshot,
    SurfaceTone,
};

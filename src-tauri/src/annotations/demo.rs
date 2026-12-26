use serde::{Deserialize, Serialize};

use super::schema::{
    Annotation, AnnotationBatch, AnnotationColor, AnnotationOp, HighlightShape, NormalizedPoint,
    NormalizedRect,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DemoScene {
    UiWalkthrough,
    PdfMathDerivation,
}

/// Built-in demo scenes so users and contributors can preview the overlay without an API key.
pub fn build_demo_scene(scene: DemoScene) -> AnnotationBatch {
    match scene {
        DemoScene::UiWalkthrough => AnnotationBatch {
            op: AnnotationOp::ReplaceAll,
            summary: Some("Demo: 2-Step Settings Walkthrough".into()),
            remove_ids: vec![],
            annotations: vec![
                Annotation::Highlight {
                    id: "demo-box-1".into(),
                    rect: NormalizedRect {
                        x: 210.0,
                        y: 265.0,
                        w: 145.0,
                        h: 48.0,
                    },
                    shape: HighlightShape::Box,
                    label: None,
                    color: AnnotationColor::Amber,
                    dismiss_on_click: true,
                    group: Some("demo-step-1".into()),
                },
                Annotation::Arrow {
                    id: "demo-arrow-1".into(),
                    from: NormalizedPoint::new(115.0, 175.0),
                    to: NormalizedPoint::new(212.0, 282.0),
                    label: Some("1. Enable Screen Recording here".into()),
                    color: AnnotationColor::Amber,
                    curve: Some(-0.22),
                    thickness: Some(6.5),
                    pulse_target: true,
                    dismiss_on_click: true,
                    group: Some("demo-step-1".into()),
                },
                Annotation::StepBadge {
                    id: "demo-step-1".into(),
                    at: NormalizedPoint::new(205.0, 260.0),
                    step: 1,
                    label: None,
                    color: AnnotationColor::Amber,
                    dismiss_on_click: true,
                    group: Some("demo-step-1".into()),
                },
                Annotation::Highlight {
                    id: "demo-circle-2".into(),
                    rect: NormalizedRect {
                        x: 615.0,
                        y: 520.0,
                        w: 110.0,
                        h: 52.0,
                    },
                    shape: HighlightShape::Circle,
                    label: None,
                    color: AnnotationColor::Cyan,
                    dismiss_on_click: true,
                    group: Some("demo-step-2".into()),
                },
                Annotation::Arrow {
                    id: "demo-arrow-2".into(),
                    from: NormalizedPoint::new(775.0, 420.0),
                    to: NormalizedPoint::new(708.0, 528.0),
                    label: Some("2. Confirm & restart app".into()),
                    color: AnnotationColor::Cyan,
                    curve: Some(0.24),
                    thickness: Some(6.5),
                    pulse_target: true,
                    dismiss_on_click: true,
                    group: Some("demo-step-2".into()),
                },
                Annotation::StepBadge {
                    id: "demo-step-2".into(),
                    at: NormalizedPoint::new(610.0, 515.0),
                    step: 2,
                    label: None,
                    color: AnnotationColor::Cyan,
                    dismiss_on_click: true,
                    group: Some("demo-step-2".into()),
                },
                Annotation::Callout {
                    id: "demo-tip-ui".into(),
                    anchor: Some(NormalizedPoint::new(355.0, 288.0)),
                    preferred_pos: NormalizedPoint::new(425.0, 195.0),
                    title: Some("Why this setting matters".into()),
                    body_markdown: "Your overlay stays **100% click-through** — you can toggle checkboxes right underneath these arrows.\n\nPress `Cmd/Ctrl + Shift + X` anytime to wipe the screen."
                        .into(),
                    color: AnnotationColor::Emerald,
                    width_px: Some(330),
                    dismiss_on_click: false,
                    group: None,
                },
            ],
        },
        DemoScene::PdfMathDerivation => AnnotationBatch {
            op: AnnotationOp::ReplaceAll,
            summary: Some("Lightboard Demo: Fine-Structure Constant & Derivation".into()),
            remove_ids: vec![],
            annotations: vec![
                Annotation::Highlight {
                    id: "demo-math-eq".into(),
                    rect: NormalizedRect {
                        x: 240.0,
                        y: 380.0,
                        w: 225.0,
                        h: 95.0,
                    },
                    shape: HighlightShape::Circle,
                    label: Some("Dimensionless!".into()),
                    color: AnnotationColor::Cyan,
                    dismiss_on_click: false,
                    group: None,
                },
                Annotation::Arrow {
                    id: "demo-math-arrow".into(),
                    from: NormalizedPoint::new(140.0, 260.0),
                    to: NormalizedPoint::new(265.0, 392.0),
                    label: Some("Coupling strength of light & matter".into()),
                    color: AnnotationColor::Amber,
                    curve: Some(-0.22),
                    thickness: Some(6.5),
                    pulse_target: true,
                    dismiss_on_click: false,
                    group: None,
                },
                Annotation::Callout {
                    id: "demo-math-card".into(),
                    anchor: Some(NormalizedPoint::new(465.0, 425.0)),
                    preferred_pos: NormalizedPoint::new(540.0, 195.0),
                    title: Some("Feinstrukturkonstante α".into()),
                    body_markdown: concat!(
                        "Alle Einheiten kürzen sich exakt weg:\n\n",
                        "$$\\alpha = \\frac{1}{4\\pi\\varepsilon_0} \\frac{e^2}{\\hbar c} \\approx \\frac{1}{137.036}$$\n\n",
                        "**Warum sie so besonders ist:**\n\n",
                        "Sie verknüpft Elektromagnetismus ($e, \\varepsilon_0$), Quantenmechanik ($\\hbar$) und Relativität ($c$) zu einer reinen Zahl!"
                    )
                    .into(),
                    color: AnnotationColor::Emerald,
                    width_px: Some(450),
                    dismiss_on_click: false,
                    group: None,
                },
            ],
        },
    }
}

use std::time::Instant;

use serde::{Deserialize, Serialize};

use super::{Annotation, AnnotationBatch, CaptureMode, NormalizedPoint, NormalizedRect};

const MAX_MEMORY_TURNS: usize = 8;
const POINT_ROI_HALF_EXTENT: f64 = 45.0;

/// Concise summary of a completed user/assistant turn kept in session memory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemoryTurn {
    pub mode: CaptureMode,
    pub user_request: String,
    pub summary: Option<String>,
    pub drawn_items: Vec<String>,
    pub step_number: Option<u32>,
}

/// Active state of a step-by-step Guide walkthrough.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GuideState {
    pub active: bool,
    pub paused: bool,
    pub goal: Option<String>,
    pub current_step: u32,
    pub completed_steps: Vec<String>,
    pub current_instruction: Option<String>,
    pub waiting_for_change: bool,
    pub done: bool,
    /// Target ROI on the 0..1000 grid extracted from the current step's primary annotation.
    pub target_roi: Option<NormalizedRect>,
    /// Compact 160x90 grayscale thumbnail of the screen right after the last Guide step was drawn.
    #[serde(skip)]
    pub baseline_thumb: Option<Vec<u8>>,
    /// Thumbnail captured when a screen change was first noticed, used to wait until the UI settles.
    #[serde(skip)]
    pub pending_change_thumb: Option<Vec<u8>>,
    /// Timestamp of the last Guide turn/advance, used to enforce a >=2.0s cooldown.
    #[serde(skip)]
    pub last_advance_at: Option<Instant>,
}

/// Public snapshot of memory & guide status exposed to the UI.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SessionStatus {
    pub memory_turns: usize,
    pub guide_active: bool,
    pub guide_paused: bool,
    pub guide_goal: Option<String>,
    pub guide_step: u32,
    pub guide_instruction: Option<String>,
    pub guide_done: bool,
}

/// In-memory conversation history and Guide walkthrough state for the active session.
#[derive(Debug, Default)]
pub struct SessionMemory {
    turns: Vec<MemoryTurn>,
    pub guide: GuideState,
}

impl SessionMemory {
    pub fn turns(&self) -> &[MemoryTurn] {
        &self.turns
    }

    pub fn status(&self) -> SessionStatus {
        SessionStatus {
            memory_turns: self.turns.len(),
            guide_active: self.guide.active,
            guide_paused: self.guide.paused,
            guide_goal: self.guide.goal.clone(),
            guide_step: self.guide.current_step,
            guide_instruction: self.guide.current_instruction.clone(),
            guide_done: self.guide.done,
        }
    }

    /// Starts (or restarts) a step-by-step Guide session for a new user goal.
    pub fn start_guide(&mut self, goal: String) {
        self.guide = GuideState {
            active: true,
            paused: false,
            goal: Some(goal),
            current_step: 1,
            completed_steps: Vec::new(),
            current_instruction: None,
            waiting_for_change: false,
            done: false,
            target_roi: None,
            baseline_thumb: None,
            pending_change_thumb: None,
            last_advance_at: None,
        };
    }

    /// Pauses or resumes Guide auto-advance polling without resetting the current walkthrough.
    pub fn set_guide_paused(&mut self, paused: bool) {
        if self.guide.active {
            self.guide.paused = paused;
            self.guide.pending_change_thumb = None;
        }
    }

    /// Stops any active Guide loop without wiping general Ask conversation history.
    pub fn stop_guide(&mut self) {
        self.guide.active = false;
        self.guide.paused = false;
        self.guide.waiting_for_change = false;
        self.guide.target_roi = None;
        self.guide.baseline_thumb = None;
        self.guide.pending_change_thumb = None;
        self.guide.last_advance_at = None;
    }

    /// Records a completed turn in bounded conversation memory and advances Guide state when in Guide mode.
    pub fn record_turn(&mut self, mode: CaptureMode, user_request: &str, batch: &AnnotationBatch) {
        let drawn_items = summarize_annotations(&batch.annotations);
        let mut recorded_step = None;

        if mode == CaptureMode::Guide && self.guide.active {
            if batch.step_completed == Some(true) {
                if let Some(prev) = self.guide.current_instruction.take() {
                    if !prev.trim().is_empty() {
                        self.guide.completed_steps.push(prev);
                    }
                }
                if batch.guide_done != Some(true) {
                    self.guide.current_step = self.guide.current_step.saturating_add(1).max(1);
                }
            } else if self.guide.current_step == 0 {
                self.guide.current_step = 1;
            }

            if batch.guide_done == Some(true) {
                self.guide.done = true;
                self.guide.active = false;
                self.guide.paused = false;
                self.guide.waiting_for_change = false;
                self.guide.target_roi = None;
                self.guide.baseline_thumb = None;
                self.guide.pending_change_thumb = None;
                self.guide.last_advance_at = None;
                self.guide.current_instruction = batch
                    .next_instruction
                    .clone()
                    .or_else(|| batch.summary.clone());
            } else {
                let instr = batch
                    .next_instruction
                    .clone()
                    .or_else(|| batch.summary.clone())
                    .or_else(|| drawn_items.first().cloned());
                self.guide.current_instruction = instr;
                self.guide.target_roi = extract_target_roi(&batch.annotations);
                self.guide.last_advance_at = Some(Instant::now());
                self.guide.waiting_for_change = true;
                self.guide.pending_change_thumb = None;
            }
            recorded_step = Some(self.guide.current_step);
        }

        self.turns.push(MemoryTurn {
            mode,
            user_request: user_request.trim().to_string(),
            summary: batch.summary.clone(),
            drawn_items,
            step_number: recorded_step,
        });

        if self.turns.len() > MAX_MEMORY_TURNS {
            let overflow = self.turns.len() - MAX_MEMORY_TURNS;
            self.turns.drain(0..overflow);
        }
    }

    /// Resets conversation history and any active Guide session (triggered on Clear).
    pub fn clear(&mut self) {
        self.turns.clear();
        self.guide = GuideState::default();
    }
}

fn point_to_roi(pt: NormalizedPoint, half: f64) -> NormalizedRect {
    let x0 = (pt.x - half).clamp(0.0, 1000.0);
    let y0 = (pt.y - half).clamp(0.0, 1000.0);
    let x1 = (pt.x + half).clamp(0.0, 1000.0);
    let y1 = (pt.y + half).clamp(0.0, 1000.0);
    NormalizedRect {
        x: x0,
        y: y0,
        w: (x1 - x0).max(1.0),
        h: (y1 - y0).max(1.0),
    }
    .clamped()
}

fn extract_target_roi(annotations: &[Annotation]) -> Option<NormalizedRect> {
    if let Some(rect) = annotations.iter().find_map(|ann| match ann {
        Annotation::Highlight { rect, .. } => Some(rect.clamped()),
        _ => None,
    }) {
        return Some(rect);
    }

    annotations.iter().find_map(|ann| match ann {
        Annotation::Arrow { to, .. } => Some(point_to_roi(*to, POINT_ROI_HALF_EXTENT)),
        Annotation::StepBadge { at, .. } => Some(point_to_roi(*at, POINT_ROI_HALF_EXTENT)),
        _ => None,
    })
}

fn summarize_annotations(annotations: &[Annotation]) -> Vec<String> {
    annotations
        .iter()
        .filter_map(|ann| match ann {
            Annotation::Arrow { label, .. } => label
                .as_ref()
                .filter(|s| !s.trim().is_empty())
                .map(|l| format!("arrow: {}", l.trim())),
            Annotation::Highlight { label, shape, .. } => label
                .as_ref()
                .filter(|s| !s.trim().is_empty())
                .map(|l| format!("{shape:?}: {}", l.trim())),
            Annotation::StepBadge { step, label, .. } => Some(match label {
                Some(l) if !l.trim().is_empty() => format!("step {step}: {}", l.trim()),
                _ => format!("step {step}"),
            }),
            Annotation::Callout { title, .. } => title
                .as_ref()
                .filter(|s| !s.trim().is_empty())
                .map(|t| format!("note: {}", t.trim())),
        })
        .take(6)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::annotations::{AnnotationColor, AnnotationOp, NormalizedPoint};

    fn sample_batch(
        summary: &str,
        step_completed: Option<bool>,
        guide_done: Option<bool>,
        next_instruction: Option<&str>,
    ) -> AnnotationBatch {
        AnnotationBatch {
            op: AnnotationOp::ReplaceAll,
            annotations: vec![Annotation::Arrow {
                id: "a1".into(),
                from: NormalizedPoint::new(100.0, 100.0),
                to: NormalizedPoint::new(200.0, 200.0),
                label: Some("Click Settings".into()),
                color: AnnotationColor::Amber,
                curve: None,
                thickness: None,
                pulse_target: true,
            }],
            remove_ids: vec![],
            summary: Some(summary.into()),
            suggested_mode: None,
            step_completed,
            guide_done,
            next_instruction: next_instruction.map(str::to_string),
        }
    }

    #[test]
    fn bounds_conversation_memory_to_recent_turns() {
        let mut mem = SessionMemory::default();
        for i in 0..12 {
            let batch = sample_batch(&format!("Answer {i}"), None, None, None);
            mem.record_turn(CaptureMode::Ask, &format!("Question {i}"), &batch);
        }
        assert_eq!(mem.turns().len(), MAX_MEMORY_TURNS);
        assert_eq!(mem.turns().first().unwrap().user_request, "Question 4");
        assert_eq!(mem.turns().last().unwrap().user_request, "Question 11");
    }

    #[test]
    fn guide_tracks_step_progression_and_completion() {
        let mut mem = SessionMemory::default();
        mem.start_guide("Enable Dark Mode".into());
        assert!(mem.guide.active);
        assert_eq!(mem.guide.current_step, 1);

        // Step 1 issued
        let b1 = sample_batch(
            "Open Settings",
            Some(false),
            Some(false),
            Some("Click the gear icon"),
        );
        mem.record_turn(CaptureMode::Guide, "Enable Dark Mode", &b1);
        assert_eq!(mem.guide.current_step, 1);
        assert_eq!(
            mem.guide.current_instruction.as_deref(),
            Some("Click the gear icon")
        );
        assert!(mem.guide.waiting_for_change);
        assert!(mem.guide.last_advance_at.is_some());
        assert_eq!(
            mem.guide.target_roi,
            Some(NormalizedRect {
                x: 155.0,
                y: 155.0,
                w: 90.0,
                h: 90.0,
            })
        );

        // Pausing / resuming preserves the active Guide walkthrough
        mem.set_guide_paused(true);
        assert!(mem.status().guide_paused);
        mem.set_guide_paused(false);
        assert!(!mem.status().guide_paused);

        // Step 1 completed -> advances to Step 2
        let b2 = sample_batch(
            "Toggle Dark Mode",
            Some(true),
            Some(false),
            Some("Enable the Dark Mode switch"),
        );
        mem.record_turn(CaptureMode::Guide, "[auto-advance]", &b2);
        assert_eq!(mem.guide.current_step, 2);
        assert_eq!(mem.guide.completed_steps, vec!["Click the gear icon"]);
        assert_eq!(
            mem.guide.current_instruction.as_deref(),
            Some("Enable the Dark Mode switch")
        );

        // Final step completed -> guide finishes cleanly
        let b3 = sample_batch("Dark Mode is now enabled!", Some(true), Some(true), None);
        mem.record_turn(CaptureMode::Guide, "[auto-advance]", &b3);
        assert!(!mem.guide.active);
        assert!(mem.guide.done);
        assert_eq!(mem.guide.completed_steps.len(), 2);
    }
}

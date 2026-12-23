use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Capture policy mode, dynamically switchable by user or suggested by the model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum CaptureMode {
    /// On-demand capture when the user submits a prompt or dictates.
    #[default]
    Ask,
    /// Adaptive background polling with pixel-diff & settle debounce.
    Watch,
    /// Higher-cadence step-by-step walkthrough mode.
    Guide,
}

/// High-contrast marker palette designed to stay readable on both light and dark UIs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AnnotationColor {
    #[default]
    Amber,
    Coral,
    Cyan,
    Emerald,
    Violet,
}

/// Normalized coordinate on a 0..1000 grid relative to the captured display/region.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct NormalizedPoint {
    pub x: f64,
    pub y: f64,
}

impl NormalizedPoint {
    pub fn new(x: f64, y: f64) -> Self {
        Self { x, y }.clamped()
    }

    pub fn clamped(self) -> Self {
        Self {
            x: self.x.clamp(0.0, 1000.0),
            y: self.y.clamp(0.0, 1000.0),
        }
    }
}

/// Normalized rectangle on a 0..1000 grid.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct NormalizedRect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl NormalizedRect {
    pub fn clamped(self) -> Self {
        let x = self.x.clamp(0.0, 1000.0);
        let y = self.y.clamp(0.0, 1000.0);
        let w = self.w.clamp(0.0, 1000.0 - x);
        let h = self.h.clamp(0.0, 1000.0 - y);
        Self { x, y, w, h }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum HighlightShape {
    #[default]
    Box,
    Circle,
    Underline,
}

fn default_true() -> bool {
    true
}

fn generate_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

/// Canonical visual annotation primitive rendered on the transparent overlay.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Annotation {
    Arrow {
        #[serde(default = "generate_id")]
        id: String,
        from: NormalizedPoint,
        to: NormalizedPoint,
        #[serde(default)]
        label: Option<String>,
        #[serde(default)]
        color: AnnotationColor,
        /// Curvature offset (-1.0..1.0); defaults to a natural arc.
        #[serde(default)]
        curve: Option<f64>,
        /// Stroke width in logical px (defaults to thick marker feel).
        #[serde(default)]
        thickness: Option<f64>,
        #[serde(default = "default_true")]
        pulse_target: bool,
    },
    Highlight {
        #[serde(default = "generate_id")]
        id: String,
        rect: NormalizedRect,
        #[serde(default)]
        shape: HighlightShape,
        #[serde(default)]
        label: Option<String>,
        #[serde(default)]
        color: AnnotationColor,
    },
    StepBadge {
        #[serde(default = "generate_id")]
        id: String,
        at: NormalizedPoint,
        step: u32,
        #[serde(default)]
        label: Option<String>,
        #[serde(default)]
        color: AnnotationColor,
    },
    Callout {
        #[serde(default = "generate_id")]
        id: String,
        /// Optional anchor point on the screen (e.g. a formula in a PDF) connected via leader line.
        #[serde(default)]
        anchor: Option<NormalizedPoint>,
        /// Preferred top-left placement in 0..1000 coordinates (auto-adjusted to avoid overlap).
        preferred_pos: NormalizedPoint,
        #[serde(default)]
        title: Option<String>,
        /// Supports concise Markdown + KaTeX inline ($...$) and block ($$...$$) math.
        body_markdown: String,
        #[serde(default)]
        color: AnnotationColor,
        #[serde(default)]
        width_px: Option<u32>,
    },
}

impl Annotation {
    pub fn id(&self) -> &str {
        match self {
            Self::Arrow { id, .. }
            | Self::Highlight { id, .. }
            | Self::StepBadge { id, .. }
            | Self::Callout { id, .. } => id,
        }
    }

    /// Clamps all normalized coordinates into `[0.0, 1000.0]`, ensures non-empty IDs,
    /// and repairs silently corrupted LaTeX control characters inside math spans.
    pub fn sanitized(mut self) -> Self {
        match &mut self {
            Self::Arrow {
                id,
                from,
                to,
                curve,
                thickness,
                ..
            } => {
                if id.trim().is_empty() {
                    *id = generate_id();
                }
                *from = from.clamped();
                *to = to.clamped();
                if let Some(c) = curve {
                    *c = c.clamp(-1.0, 1.0);
                }
                if let Some(t) = thickness {
                    *t = t.clamp(2.0, 16.0);
                }
            }
            Self::Highlight { id, rect, .. } => {
                if id.trim().is_empty() {
                    *id = generate_id();
                }
                *rect = rect.clamped();
            }
            Self::StepBadge { id, at, .. } => {
                if id.trim().is_empty() {
                    *id = generate_id();
                }
                *at = at.clamped();
            }
            Self::Callout {
                id,
                anchor,
                preferred_pos,
                body_markdown,
                width_px,
                ..
            } => {
                if id.trim().is_empty() {
                    *id = generate_id();
                }
                if let Some(a) = anchor {
                    *a = a.clamped();
                }
                *preferred_pos = preferred_pos.clamped();
                if let Some(w) = width_px {
                    *w = (*w).clamp(220, 680);
                }
                *body_markdown = repair_corrupted_latex_in_math_spans(body_markdown);
            }
        }
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AnnotationOp {
    #[default]
    ReplaceAll,
    Upsert,
    Remove,
    Clear,
}

/// Structured output payload emitted by an LLM provider or demo scene.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnnotationBatch {
    #[serde(default)]
    pub op: AnnotationOp,
    #[serde(default)]
    pub annotations: Vec<Annotation>,
    #[serde(default)]
    pub remove_ids: Vec<String>,
    #[serde(default)]
    pub summary: Option<String>,
    #[serde(default)]
    pub suggested_mode: Option<CaptureMode>,
    /// In Guide mode: true if the user completed the previously instructed step.
    #[serde(default)]
    pub step_completed: Option<bool>,
    /// In Guide mode: true if the overarching goal is now fully achieved.
    #[serde(default)]
    pub guide_done: Option<bool>,
    /// In Guide mode: concise 1-sentence instruction for the current step shown on screen.
    #[serde(default)]
    pub next_instruction: Option<String>,
}

#[derive(Debug, Error)]
pub enum ParseBatchError {
    #[error("failed to parse annotation batch JSON: {0}")]
    InvalidJson(#[from] serde_json::Error),
}

/// Extracts and parses an `AnnotationBatch` even if wrapped in `<think>` tags or Markdown fences.
pub fn parse_batch_lenient(raw: &str) -> Result<AnnotationBatch, ParseBatchError> {
    let cleaned = strip_think_blocks(raw);
    let trimmed = cleaned.trim();
    let candidate = if let Some(stripped) = strip_code_fence(trimmed) {
        stripped
    } else if let (Some(start), Some(end)) = (trimmed.find('{'), trimmed.rfind('}')) {
        if start < end {
            &trimmed[start..=end]
        } else {
            trimmed
        }
    } else {
        trimmed
    };

    let mut batch: AnnotationBatch = match serde_json::from_str(candidate) {
        Ok(parsed) => parsed,
        Err(initial_err) => {
            let repaired = repair_unescaped_latex_backslashes(candidate);
            if repaired != candidate {
                serde_json::from_str(&repaired).map_err(|_| initial_err)?
            } else {
                return Err(initial_err.into());
            }
        }
    };
    batch.annotations = batch
        .annotations
        .into_iter()
        .map(Annotation::sanitized)
        .collect();
    Ok(batch)
}

const LATEX_T_COMMANDS: &[&str] = &[
    "to",
    "theta",
    "tau",
    "times",
    "text",
    "textbf",
    "textit",
    "textrm",
    "texttt",
    "tilde",
    "tan",
    "tanh",
    "top",
    "triangle",
    "tfrac",
    "therefore",
    "textstyle",
];

const LATEX_R_COMMANDS: &[&str] = &[
    "rho",
    "right",
    "rightarrow",
    "Rightarrow",
    "rangle",
    "rceil",
    "rfloor",
    "rm",
    "rvert",
    "rbrace",
    "rbrack",
    "ref",
    "rightharpoonup",
    "rightharpoondown",
    "rightleftharpoons",
];

const LATEX_N_COMMANDS: &[&str] = &[
    "neq",
    "ne",
    "nabla",
    "not",
    "notin",
    "ni",
    "nexists",
    "natural",
    "neg",
    "nmid",
    "newline",
    "nu",
    "nleq",
    "ngeq",
    "nless",
    "ngtr",
    "nparallel",
    "ncong",
    "nsim",
    "nsubset",
    "nsupset",
    "nvdash",
];

/// Fallback JSON repair for local vision models that emit raw LaTeX backslashes
/// (e.g. `\alpha`, `\frac`, `\to`, `\theta`, `\tau`, `\beta`, `\rho`) inside JSON strings.
///
/// Preserves valid JSON escapes (`\\`, `\"`, `\/`, `\n`, `\r`, `\t`, `\uXXXX`) while
/// double-escaping invalid escape sequences and colliding LaTeX commands (`\frac`, `\beta`,
/// `\rho`, `\to`, `\theta`, `\tau`, etc.).
fn repair_unescaped_latex_backslashes(input: &str) -> String {
    let chars: Vec<char> = input.chars().collect();
    let mut out = String::with_capacity(input.len() + 16);
    let mut in_string = false;
    let mut i = 0;

    while i < chars.len() {
        let ch = chars[i];
        if !in_string {
            if ch == '"' {
                in_string = true;
            }
            out.push(ch);
            i += 1;
            continue;
        }

        if ch == '"' {
            in_string = false;
            out.push(ch);
            i += 1;
            continue;
        }

        if ch != '\\' {
            out.push(ch);
            i += 1;
            continue;
        }

        // Inside a JSON string and saw `\`
        let Some(&next) = chars.get(i + 1) else {
            out.push_str("\\\\");
            i += 1;
            continue;
        };

        // Always keep already-escaped backslashes, quotes, slashes, and \uXXXX intact.
        if matches!(next, '\\' | '"' | '/') {
            out.push('\\');
            out.push(next);
            i += 2;
            continue;
        }

        if next == 'u'
            && i + 5 < chars.len()
            && chars[i + 2..i + 6].iter().all(|c| c.is_ascii_hexdigit())
        {
            out.push('\\');
            for &c in &chars[i + 1..i + 6] {
                out.push(c);
            }
            i += 6;
            continue;
        }

        // Collect the ASCII alphabetic identifier following `\` (e.g. `frac`, `to`, `theta`).
        let mut word_end = i + 1;
        while word_end < chars.len() && chars[word_end].is_ascii_alphabetic() {
            word_end += 1;
        }
        let ident: String = chars[i + 1..word_end].iter().collect();

        let is_colliding_latex = match next {
            // `\b` and `\f` are virtually never intentional control chars in annotations;
            // followed by another ASCII letter they are LaTeX commands like `\beta`, `\frac`, `\forall`.
            'b' | 'f' => ident.len() >= 2,
            't' => LATEX_T_COMMANDS.contains(&ident.as_str()),
            'r' => LATEX_R_COMMANDS.contains(&ident.as_str()),
            'n' => LATEX_N_COMMANDS.contains(&ident.as_str()),
            _ => false,
        };

        let is_valid_json_escape = matches!(next, 'b' | 'f' | 'n' | 'r' | 't');

        if is_valid_json_escape && !is_colliding_latex {
            out.push('\\');
            out.push(next);
            i += 2;
        } else {
            // Invalid JSON escape (e.g. \alpha, \psi, \propto) or colliding LaTeX command
            out.push_str("\\\\");
            out.push(next);
            i += 2;
        }
    }

    out
}

/// Repairs control characters (`\x08`, `\x0c`, `\t`, `\r`, `\n`) that were silently produced
/// when valid JSON parsing decoded unescaped LaTeX commands (`\beta`, `\frac`, `\to`, `\rho`,
/// `\neq`, `\right`, etc.) inside `$...$` and `$$...$$` math spans.
///
/// Prose outside math spans and code blocks is left strictly untouched.
fn repair_corrupted_latex_in_math_spans(input: &str) -> String {
    if !input.contains('$') {
        return input.to_string();
    }

    let bytes = input.as_bytes();
    let len = bytes.len();
    let mut out = String::with_capacity(len + 16);
    let mut i = 0;

    while i < len {
        // Leave fenced and inline code spans untouched
        if bytes[i] == b'`' {
            let start = i;
            let mut ticks = 0;
            while i < len && bytes[i] == b'`' {
                ticks += 1;
                i += 1;
            }
            let mut found_close = None;
            let mut j = i;
            while j + ticks <= len {
                if bytes[j..j + ticks].iter().all(|&b| b == b'`') {
                    found_close = Some(j + ticks);
                    break;
                }
                j += 1;
            }
            if let Some(end) = found_close {
                out.push_str(&input[start..end]);
                i = end;
            } else {
                out.push_str(&input[start..i]);
            }
            continue;
        }

        // Preserve escaped dollar signs outside math
        if bytes[i] == b'\\' && i + 1 < len && bytes[i + 1] == b'$' {
            out.push_str("\\$");
            i += 2;
            continue;
        }

        if bytes[i] == b'$' {
            let is_block = i + 1 < len && bytes[i + 1] == b'$';
            let delim_len = if is_block { 2 } else { 1 };
            let content_start = i + delim_len;

            if let Some(content_end) = find_closing_math_delim(input, content_start, is_block) {
                let inner = &input[content_start..content_end];
                out.push_str(if is_block { "$$" } else { "$" });
                out.push_str(&repair_math_span_control_chars(inner, is_block));
                out.push_str(if is_block { "$$" } else { "$" });
                i = content_end + delim_len;
                continue;
            }

            out.push_str(if is_block { "$$" } else { "$" });
            i += delim_len;
            continue;
        }

        // Copy next UTF-8 char
        let ch = input[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }

    out
}

fn find_closing_math_delim(input: &str, start: usize, is_block: bool) -> Option<usize> {
    let bytes = input.as_bytes();
    let len = bytes.len();
    let mut i = start;

    while i < len {
        if bytes[i] == b'\\' {
            i = (i + 2).min(len);
            continue;
        }
        if is_block {
            if i + 1 < len && bytes[i] == b'$' && bytes[i + 1] == b'$' {
                return Some(i);
            }
        } else if bytes[i] == b'$' {
            // Avoid matching `$$` as an inline closing `$`
            if i + 1 < len && bytes[i + 1] == b'$' {
                i += 2;
                continue;
            }
            if i > start {
                return Some(i);
            }
        }
        i += 1;
    }
    None
}

fn repair_math_span_control_chars(inner: &str, is_block: bool) -> String {
    let chars: Vec<char> = inner.chars().collect();
    let mut out = String::with_capacity(inner.len() + 8);
    let block_ends_with_newline = is_block && inner.ends_with('\n');
    let mut i = 0;

    while i < chars.len() {
        let ch = chars[i];
        match ch {
            // Backspace (\b) and Form Feed (\f) are never valid inside KaTeX math.
            '\x08' => {
                out.push_str("\\b");
                i += 1;
            }
            '\x0c' => {
                out.push_str("\\f");
                i += 1;
            }
            '\t' | '\r' | '\n' => {
                let mut word_end = i + 1;
                while word_end < chars.len() && chars[word_end].is_ascii_alphabetic() {
                    word_end += 1;
                }
                let suffix: String = chars[i + 1..word_end].iter().collect();

                let prefix_letter = match ch {
                    '\t' => 't',
                    '\r' => 'r',
                    '\n' => 'n',
                    _ => unreachable!(),
                };

                let mut candidate = String::with_capacity(1 + suffix.len());
                candidate.push(prefix_letter);
                candidate.push_str(&suffix);

                let matches_cmd = match ch {
                    '\t' => LATEX_T_COMMANDS.contains(&candidate.as_str()),
                    '\r' => LATEX_R_COMMANDS.contains(&candidate.as_str()),
                    '\n' => {
                        if !LATEX_N_COMMANDS.contains(&candidate.as_str()) {
                            false
                        } else if suffix.len() == 1 && is_block {
                            // Avoid rewriting real multiline `$$` line breaks before 1-letter
                            // variables like `e`, `u`, `i` right after opening `$$` or `\\`.
                            let after_opening_newline = i == 0 && block_ends_with_newline;
                            let after_latex_linebreak =
                                i >= 2 && chars[i - 1] == '\\' && chars[i - 2] == '\\';
                            !(after_opening_newline || after_latex_linebreak)
                        } else {
                            true
                        }
                    }
                    _ => false,
                };

                if matches_cmd {
                    out.push('\\');
                    out.push(prefix_letter);
                } else {
                    out.push(ch);
                }
                i += 1;
            }
            _ => {
                out.push(ch);
                i += 1;
            }
        }
    }

    out
}

fn strip_think_blocks(input: &str) -> String {
    let mut result = input.to_string();
    while let (Some(start), Some(end)) = (result.find("<think>"), result.find("</think>")) {
        if end > start {
            result.replace_range(start..end + "</think>".len(), "");
        } else {
            break;
        }
    }
    result
}

fn strip_code_fence(input: &str) -> Option<&str> {
    if !input.starts_with("```") {
        return None;
    }
    let after_open = input.find('\n')? + 1;
    let close = input.rfind("```")?;
    if close <= after_open {
        return None;
    }
    Some(input[after_open..close].trim())
}

/// Detected brightness polarity of the captured screen surface behind the overlay.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SurfaceTone {
    #[default]
    Dark,
    Light,
}

/// Snapshot sent to the overlay window whenever annotations change.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct OverlaySnapshot {
    pub annotations: Vec<Annotation>,
    pub summary: Option<String>,
    pub interactive: bool,
    pub revision: u64,
    #[serde(default)]
    pub surface_tone: SurfaceTone,
}

/// In-memory state store managing active annotations and patch semantics.
#[derive(Debug, Default)]
pub struct AnnotationStore {
    annotations: Vec<Annotation>,
    summary: Option<String>,
    interactive: bool,
    revision: u64,
    surface_tone: SurfaceTone,
}

impl AnnotationStore {
    pub fn snapshot(&self) -> OverlaySnapshot {
        OverlaySnapshot {
            annotations: self.annotations.clone(),
            summary: self.summary.clone(),
            interactive: self.interactive,
            revision: self.revision,
            surface_tone: self.surface_tone,
        }
    }

    pub fn set_surface_tone(&mut self, tone: SurfaceTone) {
        self.surface_tone = tone;
    }

    pub fn set_interactive(&mut self, interactive: bool) -> OverlaySnapshot {
        self.interactive = interactive;
        self.revision += 1;
        self.snapshot()
    }

    pub fn is_interactive(&self) -> bool {
        self.interactive
    }

    pub fn apply_batch(&mut self, batch: AnnotationBatch) -> OverlaySnapshot {
        match batch.op {
            AnnotationOp::ReplaceAll => {
                self.annotations = batch
                    .annotations
                    .into_iter()
                    .map(Annotation::sanitized)
                    .collect();
                self.summary = batch.summary;
            }
            AnnotationOp::Upsert => {
                for incoming in batch.annotations.into_iter().map(Annotation::sanitized) {
                    if let Some(existing) = self
                        .annotations
                        .iter_mut()
                        .find(|a| a.id() == incoming.id())
                    {
                        *existing = incoming;
                    } else {
                        self.annotations.push(incoming);
                    }
                }
                if !batch.remove_ids.is_empty() {
                    self.annotations
                        .retain(|a| !batch.remove_ids.iter().any(|id| id == a.id()));
                }
                if batch.summary.is_some() {
                    self.summary = batch.summary;
                }
            }
            AnnotationOp::Remove => {
                self.annotations
                    .retain(|a| !batch.remove_ids.iter().any(|id| id == a.id()));
                if batch.summary.is_some() {
                    self.summary = batch.summary;
                }
            }
            AnnotationOp::Clear => {
                self.annotations.clear();
                self.summary = None;
            }
        }
        self.revision += 1;
        self.snapshot()
    }

    pub fn dismiss(&mut self, id: &str) -> OverlaySnapshot {
        self.annotations.retain(|a| a.id() != id);
        if self.annotations.is_empty() {
            self.summary = None;
        }
        self.revision += 1;
        self.snapshot()
    }

    pub fn clear(&mut self) -> OverlaySnapshot {
        self.annotations.clear();
        self.summary = None;
        self.revision += 1;
        self.snapshot()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamps_out_of_bounds_coordinates() {
        let raw = r#"```json
        {
          "op": "replace_all",
          "annotations": [
            {
              "kind": "arrow",
              "id": "a1",
              "from": { "x": -50, "y": 1200 },
              "to": { "x": 420, "y": 310 },
              "label": "Enable this checkbox",
              "thickness": 99
            }
          ]
        }
        ```"#;

        let batch = parse_batch_lenient(raw).expect("should parse fenced JSON");
        assert_eq!(batch.annotations.len(), 1);
        match &batch.annotations[0] {
            Annotation::Arrow {
                from,
                to,
                thickness,
                ..
            } => {
                assert_eq!(*from, NormalizedPoint { x: 0.0, y: 1000.0 });
                assert_eq!(*to, NormalizedPoint { x: 420.0, y: 310.0 });
                assert_eq!(*thickness, Some(16.0));
            }
            other => panic!("expected arrow, got {other:?}"),
        }
    }

    #[test]
    fn upsert_updates_in_place_and_removes_ids() {
        let mut store = AnnotationStore::default();
        store.apply_batch(AnnotationBatch {
            op: AnnotationOp::ReplaceAll,
            annotations: vec![
                Annotation::StepBadge {
                    id: "s1".into(),
                    at: NormalizedPoint::new(100.0, 200.0),
                    step: 1,
                    label: Some("Open Settings".into()),
                    color: AnnotationColor::Amber,
                },
                Annotation::StepBadge {
                    id: "s2".into(),
                    at: NormalizedPoint::new(300.0, 400.0),
                    step: 2,
                    label: Some("Toggle Switch".into()),
                    color: AnnotationColor::Cyan,
                },
            ],
            remove_ids: vec![],
            summary: Some("Initial".into()),
            suggested_mode: None,
            step_completed: None,
            guide_done: None,
            next_instruction: None,
        });

        let snap = store.apply_batch(AnnotationBatch {
            op: AnnotationOp::Upsert,
            annotations: vec![Annotation::StepBadge {
                id: "s2".into(),
                at: NormalizedPoint::new(320.0, 410.0),
                step: 2,
                label: Some("Done!".into()),
                color: AnnotationColor::Emerald,
            }],
            remove_ids: vec!["s1".into()],
            summary: Some("Updated".into()),
            suggested_mode: Some(CaptureMode::Guide),
            step_completed: None,
            guide_done: None,
            next_instruction: None,
        });

        assert_eq!(snap.annotations.len(), 1);
        assert_eq!(snap.annotations[0].id(), "s2");
        assert_eq!(snap.summary.as_deref(), Some("Updated"));
        assert_eq!(snap.revision, 2);
    }

    #[test]
    fn strips_think_tags_and_generates_missing_ids() {
        let raw = r#"<think>Looking at the checkbox near (320, 440)...</think>
        {
          "op": "replace_all",
          "summary": "Check the box",
          "annotations": [
            {
              "kind": "arrow",
              "from": { "x": 180, "y": 350 },
              "to": { "x": 320, "y": 440 },
              "label": "Enable here"
            }
          ]
        }"#;

        let batch = parse_batch_lenient(raw).expect("should parse output with think tags");
        assert_eq!(batch.annotations.len(), 1);
        assert!(!batch.annotations[0].id().is_empty());
    }

    #[test]
    fn repairs_unescaped_latex_backslashes_without_breaking_json_escapes() {
        let raw = r#"{
          "op": "replace_all",
          "summary": "Herleitung mit \"Quellen\"\nZeile 2",
          "annotations": [
            {
              "kind": "callout",
              "id": "math-1",
              "preferred_pos": { "x": 120, "y": 140 },
              "title": "Formel \u03b1",
              "body_markdown": "Ergebnis:\n$\alpha + \frac{1}{2} \to \theta \cdot \tau \cdot \beta \cdot \rho \propto \psi$\nBereits korrekt: \\frac{3}{4}"
            }
          ]
        }"#;

        let batch = parse_batch_lenient(raw).expect("should repair unescaped LaTeX backslashes");
        assert_eq!(
            batch.summary.as_deref(),
            Some("Herleitung mit \"Quellen\"\nZeile 2")
        );
        match &batch.annotations[0] {
            Annotation::Callout {
                title,
                body_markdown,
                ..
            } => {
                assert_eq!(title.as_deref(), Some("Formel α"));
                assert_eq!(
                    body_markdown,
                    "Ergebnis:\n$\\alpha + \\frac{1}{2} \\to \\theta \\cdot \\tau \\cdot \\beta \\cdot \\rho \\propto \\psi$\nBereits korrekt: \\frac{3}{4}"
                );
            }
            other => panic!("expected callout, got {other:?}"),
        }
    }

    #[test]
    fn repairs_silently_corrupted_latex_when_json_parses_ok() {
        // Contains ONLY valid JSON escapes (\f, \b, \t, \r, \n) — NO invalid \alpha —
        // so serde_json::from_str initially succeeds and corrupts LaTeX into control chars.
        let raw_block = r#"{
          "op": "replace_all",
          "annotations": [
            {
              "kind": "callout",
              "id": "m1",
              "preferred_pos": { "x": 100, "y": 100 },
              "body_markdown": "Ableitung:\n$$\frac{dy}{dx} = 2x$$\nZeile\tmit Tab"
            }
          ]
        }"#;

        let batch = parse_batch_lenient(raw_block).expect("should parse and repair block math");
        match &batch.annotations[0] {
            Annotation::Callout { body_markdown, .. } => {
                assert_eq!(
                    body_markdown,
                    "Ableitung:\n$$\\frac{dy}{dx} = 2x$$\nZeile\tmit Tab"
                );
            }
            other => panic!("expected callout, got {other:?}"),
        }

        let raw_inline = r#"{
          "op": "replace_all",
          "annotations": [
            {
              "kind": "callout",
              "id": "m2",
              "preferred_pos": { "x": 120, "y": 140 },
              "body_markdown": "Formel: $\frac{1}{2} + \beta \to \rho \neq \right)$\nNormaler Text\tohne Schaden"
            }
          ]
        }"#;

        let batch2 = parse_batch_lenient(raw_inline).expect("should parse and repair inline math");
        match &batch2.annotations[0] {
            Annotation::Callout { body_markdown, .. } => {
                assert_eq!(
                    body_markdown,
                    "Formel: $\\frac{1}{2} + \\beta \\to \\rho \\neq \\right)$\nNormaler Text\tohne Schaden"
                );
            }
            other => panic!("expected callout, got {other:?}"),
        }
    }

    #[test]
    fn normalizes_empty_or_whitespace_annotation_ids_to_uuid() {
        let raw = r#"{
          "op": "replace_all",
          "annotations": [
            {
              "kind": "arrow",
              "id": "",
              "from": { "x": 100, "y": 100 },
              "to": { "x": 200, "y": 200 }
            },
            {
              "kind": "callout",
              "id": "   ",
              "preferred_pos": { "x": 300, "y": 300 },
              "body_markdown": "Hi"
            }
          ]
        }"#;

        let batch = parse_batch_lenient(raw).expect("should parse");
        assert_eq!(batch.annotations.len(), 2);
        for ann in &batch.annotations {
            assert!(!ann.id().trim().is_empty());
            assert!(uuid::Uuid::parse_str(ann.id()).is_ok());
        }
        assert_ne!(batch.annotations[0].id(), batch.annotations[1].id());
    }
}

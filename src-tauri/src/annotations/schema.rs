use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use thiserror::Error;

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
        #[serde(default)]
        dismiss_on_click: bool,
        #[serde(default)]
        group: Option<String>,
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
        #[serde(default)]
        dismiss_on_click: bool,
        #[serde(default)]
        group: Option<String>,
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
        #[serde(default)]
        dismiss_on_click: bool,
        #[serde(default)]
        group: Option<String>,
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
        #[serde(default)]
        dismiss_on_click: bool,
        #[serde(default)]
        group: Option<String>,
    },
}

fn normalize_group(group: &mut Option<String>) {
    if let Some(raw) = group {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            *group = None;
        } else if trimmed.len() != raw.len() {
            *raw = trimmed.to_string();
        }
    }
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

    pub fn dismiss_on_click(&self) -> bool {
        match self {
            Self::Arrow {
                dismiss_on_click, ..
            }
            | Self::Highlight {
                dismiss_on_click, ..
            }
            | Self::StepBadge {
                dismiss_on_click, ..
            }
            | Self::Callout {
                dismiss_on_click, ..
            } => *dismiss_on_click,
        }
    }

    pub fn group(&self) -> Option<&str> {
        let raw = match self {
            Self::Arrow { group, .. }
            | Self::Highlight { group, .. }
            | Self::StepBadge { group, .. }
            | Self::Callout { group, .. } => group.as_deref(),
        };
        raw.map(str::trim).filter(|s| !s.is_empty())
    }

    /// Clamps all normalized coordinates into `[0.0, 1000.0]`, ensures non-empty IDs,
    /// normalizes optional groups, and repairs silently corrupted LaTeX control characters
    /// inside math spans.
    pub fn sanitized(mut self) -> Self {
        match &mut self {
            Self::Arrow {
                id,
                from,
                to,
                curve,
                thickness,
                group,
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
                normalize_group(group);
            }
            Self::Highlight {
                id, rect, group, ..
            } => {
                if id.trim().is_empty() {
                    *id = generate_id();
                }
                *rect = rect.clamped();
                normalize_group(group);
            }
            Self::StepBadge { id, at, group, .. } => {
                if id.trim().is_empty() {
                    *id = generate_id();
                }
                *at = at.clamped();
                normalize_group(group);
            }
            Self::Callout {
                id,
                anchor,
                preferred_pos,
                body_markdown,
                width_px,
                group,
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
                normalize_group(group);
            }
        }
        self
    }
}

/// Returns all annotation IDs that should be dismissed for a pass-through click at normalized
/// `(norm_x, norm_y)` coordinates (`0..1000`).
///
/// Only annotations with `dismiss_on_click == true` can trigger a hit. If any directly hit
/// annotation belongs to a non-empty `group`, every annotation sharing that group is dismissed
/// together (deduplicated, preserving annotation order).
pub fn find_dismiss_ids_at(annotations: &[Annotation], norm_x: f64, norm_y: f64) -> Vec<String> {
    if !norm_x.is_finite() || !norm_y.is_finite() {
        return Vec::new();
    }

    let mut directly_hit_ids = std::collections::HashSet::<&str>::new();
    let mut triggered_groups = std::collections::HashSet::<&str>::new();

    for ann in annotations {
        if !ann.dismiss_on_click() {
            continue;
        }
        let hit = match ann {
            Annotation::Highlight { rect, .. } => {
                norm_x >= rect.x - 10.0
                    && norm_x <= rect.x + rect.w + 10.0
                    && norm_y >= rect.y - 10.0
                    && norm_y <= rect.y + rect.h + 10.0
            }
            Annotation::Arrow { to, .. } => (norm_x - to.x).hypot(norm_y - to.y) <= 28.0,
            Annotation::StepBadge { at, .. } => (norm_x - at.x).hypot(norm_y - at.y) <= 26.0,
            Annotation::Callout {
                anchor: Some(a), ..
            } => (norm_x - a.x).hypot(norm_y - a.y) <= 28.0,
            Annotation::Callout { anchor: None, .. } => false,
        };
        if hit {
            directly_hit_ids.insert(ann.id());
            if let Some(g) = ann.group() {
                triggered_groups.insert(g);
            }
        }
    }

    if directly_hit_ids.is_empty() {
        return Vec::new();
    }

    let mut seen = std::collections::HashSet::<&str>::new();
    let mut result = Vec::new();
    for ann in annotations {
        let id = ann.id();
        let in_triggered_group = ann.group().is_some_and(|g| triggered_groups.contains(g));
        if (directly_hit_ids.contains(id) || in_triggered_group) && seen.insert(id) {
            result.push(id.to_string());
        }
    }
    result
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

/// Structured output payload emitted by an MCP client or demo scene.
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

fn normalize_workspace_id(ws: Option<String>) -> Option<String> {
    ws.and_then(|raw| {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        }
    })
}

#[derive(Debug, Clone)]
struct StoredAnnotation {
    annotation: Annotation,
    workspace: Option<String>,
}

/// In-memory state store managing active annotations, workspace ownership, and patch semantics.
#[derive(Debug, Default)]
pub struct AnnotationStore {
    entries: Vec<StoredAnnotation>,
    active_workspace: Option<String>,
    summary_by_workspace: HashMap<Option<String>, String>,
    interactive: bool,
    revision: u64,
    surface_tone: SurfaceTone,
}

impl AnnotationStore {
    fn is_visible_on_active(&self, entry: &StoredAnnotation) -> bool {
        entry.workspace.is_none() || entry.workspace == self.active_workspace
    }

    fn has_visible_annotations(&self) -> bool {
        self.entries.iter().any(|e| self.is_visible_on_active(e))
    }

    pub fn active_workspace(&self) -> Option<&str> {
        self.active_workspace.as_deref()
    }

    /// Updates the currently active desktop workspace.
    /// Returns `true` iff the active workspace actually changed (and bumps `revision`).
    pub fn set_active_workspace(&mut self, ws: Option<String>) -> bool {
        let normalized = normalize_workspace_id(ws);
        if self.active_workspace == normalized {
            return false;
        }
        self.active_workspace = normalized;
        self.revision += 1;
        true
    }

    pub fn visible_annotations(&self) -> Vec<Annotation> {
        self.entries
            .iter()
            .filter(|e| self.is_visible_on_active(e))
            .map(|e| e.annotation.clone())
            .collect()
    }

    pub fn snapshot(&self) -> OverlaySnapshot {
        OverlaySnapshot {
            annotations: self.visible_annotations(),
            summary: self
                .summary_by_workspace
                .get(&self.active_workspace)
                .cloned(),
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

    pub fn apply_batch(
        &mut self,
        batch: AnnotationBatch,
        target_workspace: Option<String>,
    ) -> OverlaySnapshot {
        let target_ws = normalize_workspace_id(target_workspace);
        match batch.op {
            AnnotationOp::ReplaceAll => {
                self.entries.retain(|e| e.workspace != target_ws);
                self.entries.extend(
                    batch
                        .annotations
                        .into_iter()
                        .map(Annotation::sanitized)
                        .map(|annotation| StoredAnnotation {
                            annotation,
                            workspace: target_ws.clone(),
                        }),
                );
                if let Some(summary) = batch.summary {
                    self.summary_by_workspace.insert(target_ws, summary);
                } else {
                    self.summary_by_workspace.remove(&target_ws);
                }
            }
            AnnotationOp::Upsert => {
                for incoming in batch.annotations.into_iter().map(Annotation::sanitized) {
                    let existing_idx = self
                        .entries
                        .iter()
                        .position(|e| {
                            e.annotation.id() == incoming.id() && e.workspace == target_ws
                        })
                        .or_else(|| {
                            self.entries
                                .iter()
                                .position(|e| e.annotation.id() == incoming.id())
                        });
                    if let Some(idx) = existing_idx {
                        self.entries[idx].annotation = incoming;
                        self.entries[idx].workspace = target_ws.clone();
                    } else {
                        self.entries.push(StoredAnnotation {
                            annotation: incoming,
                            workspace: target_ws.clone(),
                        });
                    }
                }
                if !batch.remove_ids.is_empty() {
                    self.entries
                        .retain(|e| !batch.remove_ids.iter().any(|id| id == e.annotation.id()));
                }
                if let Some(summary) = batch.summary {
                    self.summary_by_workspace.insert(target_ws, summary);
                }
            }
            AnnotationOp::Remove => {
                self.entries
                    .retain(|e| !batch.remove_ids.iter().any(|id| id == e.annotation.id()));
                if let Some(summary) = batch.summary {
                    self.summary_by_workspace.insert(target_ws, summary);
                } else if !self.has_visible_annotations() {
                    self.summary_by_workspace.remove(&self.active_workspace);
                }
            }
            AnnotationOp::Clear => {
                self.entries.clear();
                self.summary_by_workspace.clear();
            }
        }
        self.revision += 1;
        self.snapshot()
    }

    /// Returns `true` iff at least one annotation visible on `active_workspace` has
    /// `dismiss_on_click == true`.
    pub fn has_dismiss_on_click(&self) -> bool {
        self.entries
            .iter()
            .filter(|e| self.is_visible_on_active(e))
            .any(|e| e.annotation.dismiss_on_click())
    }

    pub fn has_dismissable(&self) -> bool {
        self.has_dismiss_on_click()
    }

    /// Hit-tests ONLY annotations visible on `active_workspace` at normalized `(norm_x, norm_y)`
    /// coordinates, expands any triggered `group` within `active_workspace`, and removes them.
    /// Returns `Some((dismissed_count, updated_snapshot))` if at least one annotation was removed.
    pub fn dismiss_at(&mut self, norm_x: f64, norm_y: f64) -> Option<(usize, OverlaySnapshot)> {
        let visible = self.visible_annotations();
        let ids = find_dismiss_ids_at(&visible, norm_x, norm_y);
        if ids.is_empty() {
            return None;
        }
        let active_ws = self.active_workspace.clone();
        let before = self.entries.len();
        self.entries.retain(|e| {
            let is_visible = e.workspace.is_none() || e.workspace == active_ws;
            !(is_visible && ids.iter().any(|id| id == e.annotation.id()))
        });
        let removed = before.saturating_sub(self.entries.len());
        if removed == 0 {
            return None;
        }
        if !self.has_visible_annotations() {
            self.summary_by_workspace.remove(&self.active_workspace);
        }
        self.revision += 1;
        Some((removed, self.snapshot()))
    }

    pub fn dismiss(&mut self, id: &str) -> OverlaySnapshot {
        let active_ws = self.active_workspace.clone();
        let has_visible_match = self.entries.iter().any(|e| {
            (e.workspace.is_none() || e.workspace == active_ws) && e.annotation.id() == id
        });
        if has_visible_match {
            self.entries.retain(|e| {
                let is_visible = e.workspace.is_none() || e.workspace == active_ws;
                !(is_visible && e.annotation.id() == id)
            });
        } else {
            self.entries.retain(|e| e.annotation.id() != id);
        }
        if !self.has_visible_annotations() {
            self.summary_by_workspace.remove(&self.active_workspace);
        }
        self.revision += 1;
        self.snapshot()
    }

    /// Removes all annotations matching `ids`. Returns `Some(snapshot)` only if at least one
    /// annotation was actually removed.
    pub fn dismiss_ids(&mut self, ids: &[String]) -> Option<OverlaySnapshot> {
        if ids.is_empty() {
            return None;
        }
        let active_ws = self.active_workspace.clone();
        let has_visible_match = self.entries.iter().any(|e| {
            (e.workspace.is_none() || e.workspace == active_ws)
                && ids.iter().any(|id| id == e.annotation.id())
        });
        let before = self.entries.len();
        if has_visible_match {
            self.entries.retain(|e| {
                let is_visible = e.workspace.is_none() || e.workspace == active_ws;
                !(is_visible && ids.iter().any(|id| id == e.annotation.id()))
            });
        } else {
            self.entries
                .retain(|e| !ids.iter().any(|id| id == e.annotation.id()));
        }
        if self.entries.len() == before {
            return None;
        }
        if !self.has_visible_annotations() {
            self.summary_by_workspace.remove(&self.active_workspace);
        }
        self.revision += 1;
        Some(self.snapshot())
    }

    /// Dismisses `id`; if the target annotation has `dismiss_on_click == true` and a non-empty
    /// `group`, dismisses every annotation sharing that group within the same visibility scope.
    /// Returns `true` if at least one annotation was removed.
    pub fn dismiss_annotation_or_group(&mut self, id: &str) -> bool {
        let target_info = self
            .entries
            .iter()
            .find(|e| self.is_visible_on_active(e) && e.annotation.id() == id)
            .or_else(|| self.entries.iter().find(|e| e.annotation.id() == id))
            .map(|e| {
                let visible_scope = self.is_visible_on_active(e);
                let target_ws = e.workspace.clone();
                let group = if e.annotation.dismiss_on_click() {
                    e.annotation.group().map(str::to_string)
                } else {
                    None
                };
                (visible_scope, target_ws, group)
            });

        let Some((visible_scope, target_ws, group_to_dismiss)) = target_info else {
            return false;
        };

        let active_ws = self.active_workspace.clone();
        let before = self.entries.len();
        if let Some(group) = group_to_dismiss {
            self.entries.retain(|e| {
                let in_scope = if visible_scope {
                    e.workspace.is_none() || e.workspace == active_ws
                } else {
                    e.workspace == target_ws
                };
                if !in_scope {
                    return true;
                }
                e.annotation.id() != id && e.annotation.group() != Some(group.as_str())
            });
        } else {
            self.entries.retain(|e| {
                let in_scope = if visible_scope {
                    e.workspace.is_none() || e.workspace == active_ws
                } else {
                    e.workspace == target_ws
                };
                !(in_scope && e.annotation.id() == id)
            });
        }

        let changed = self.entries.len() != before;
        if changed {
            if !self.has_visible_annotations() {
                self.summary_by_workspace.remove(&self.active_workspace);
            }
            self.revision += 1;
        }
        changed
    }

    pub fn clear(&mut self) -> OverlaySnapshot {
        self.entries.clear();
        self.summary_by_workspace.clear();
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
        store.apply_batch(
            AnnotationBatch {
                op: AnnotationOp::ReplaceAll,
                annotations: vec![
                    Annotation::StepBadge {
                        id: "s1".into(),
                        at: NormalizedPoint::new(100.0, 200.0),
                        step: 1,
                        label: Some("Open Settings".into()),
                        color: AnnotationColor::Amber,
                        dismiss_on_click: false,
                        group: None,
                    },
                    Annotation::StepBadge {
                        id: "s2".into(),
                        at: NormalizedPoint::new(300.0, 400.0),
                        step: 2,
                        label: Some("Toggle Switch".into()),
                        color: AnnotationColor::Cyan,
                        dismiss_on_click: false,
                        group: None,
                    },
                ],
                remove_ids: vec![],
                summary: Some("Initial".into()),
            },
            None,
        );

        let snap = store.apply_batch(
            AnnotationBatch {
                op: AnnotationOp::Upsert,
                annotations: vec![Annotation::StepBadge {
                    id: "s2".into(),
                    at: NormalizedPoint::new(320.0, 410.0),
                    step: 2,
                    label: Some("Done!".into()),
                    color: AnnotationColor::Emerald,
                    dismiss_on_click: false,
                    group: None,
                }],
                remove_ids: vec!["s1".into()],
                summary: Some("Updated".into()),
            },
            None,
        );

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

    #[test]
    fn find_dismiss_ids_at_hits_all_four_kinds_respects_padding_and_expands_groups() {
        let annotations = vec![
            // Step 1 group: highlight + arrow + step_badge
            Annotation::Highlight {
                id: "s1-hl".into(),
                rect: NormalizedRect {
                    x: 200.0,
                    y: 300.0,
                    w: 100.0,
                    h: 50.0,
                },
                shape: HighlightShape::Box,
                label: None,
                color: AnnotationColor::Amber,
                dismiss_on_click: true,
                group: Some("step-1".into()),
            },
            Annotation::Arrow {
                id: "s1-arrow".into(),
                from: NormalizedPoint::new(100.0, 150.0),
                to: NormalizedPoint::new(420.0, 320.0),
                label: None,
                color: AnnotationColor::Amber,
                curve: None,
                thickness: None,
                pulse_target: true,
                dismiss_on_click: true,
                group: Some("step-1".into()),
            },
            Annotation::StepBadge {
                id: "s1-badge".into(),
                at: NormalizedPoint::new(500.0, 300.0),
                step: 1,
                label: None,
                color: AnnotationColor::Amber,
                dismiss_on_click: false, // sibling in step-1 still dismissed via group expansion
                group: Some("step-1".into()),
            },
            // Step 2 group: should stay untouched when step 1 is clicked
            Annotation::Highlight {
                id: "s2-hl".into(),
                rect: NormalizedRect {
                    x: 700.0,
                    y: 600.0,
                    w: 120.0,
                    h: 40.0,
                },
                shape: HighlightShape::Box,
                label: None,
                color: AnnotationColor::Cyan,
                dismiss_on_click: true,
                group: Some("step-2".into()),
            },
            // Standalone dismissable badge
            Annotation::StepBadge {
                id: "solo-badge".into(),
                at: NormalizedPoint::new(600.0, 200.0),
                step: 3,
                label: None,
                color: AnnotationColor::Emerald,
                dismiss_on_click: true,
                group: None,
            },
            // Dismissable callout with anchor
            Annotation::Callout {
                id: "anchor-callout".into(),
                anchor: Some(NormalizedPoint::new(820.0, 250.0)),
                preferred_pos: NormalizedPoint::new(850.0, 120.0),
                title: None,
                body_markdown: "Anchor note".into(),
                color: AnnotationColor::Violet,
                width_px: None,
                dismiss_on_click: true,
                group: None,
            },
            // Persistent highlight (dismiss_on_click: false) must NEVER trigger a hit
            Annotation::Highlight {
                id: "persistent-hl".into(),
                rect: NormalizedRect {
                    x: 50.0,
                    y: 700.0,
                    w: 120.0,
                    h: 60.0,
                },
                shape: HighlightShape::Box,
                label: None,
                color: AnnotationColor::Coral,
                dismiss_on_click: false,
                group: Some("persistent".into()),
            },
        ];

        // 1) Highlight hit inside 10.0 padding (rect x=200..300, y=300..350 -> x=190, y=360 is on pad edge)
        // Expands to entire step-1 group in order while keeping step-2 intact.
        assert_eq!(
            find_dismiss_ids_at(&annotations, 190.0, 360.0),
            vec!["s1-hl", "s1-arrow", "s1-badge"]
        );

        // Just outside 10.0 padding -> miss
        assert!(find_dismiss_ids_at(&annotations, 189.9, 325.0).is_empty());

        // 2) Arrow tip hit within 28.0 Euclidean distance -> expands step-1 group
        assert_eq!(
            find_dismiss_ids_at(&annotations, 420.0 + 28.0, 320.0),
            vec!["s1-hl", "s1-arrow", "s1-badge"]
        );
        // Arrow tip miss at 28.1 and arrow tail (`from`) must not hit
        assert!(find_dismiss_ids_at(&annotations, 420.0 + 28.1, 320.0).is_empty());
        assert!(find_dismiss_ids_at(&annotations, 100.0, 150.0).is_empty());

        // 3) StepBadge hit within 26.0 Euclidean distance
        assert_eq!(
            find_dismiss_ids_at(&annotations, 600.0, 226.0),
            vec!["solo-badge"]
        );
        assert!(find_dismiss_ids_at(&annotations, 600.0, 226.1).is_empty());

        // Sibling badge with dismiss_on_click: false cannot trigger step-1 directly
        assert!(find_dismiss_ids_at(&annotations, 500.0, 300.0).is_empty());

        // 4) Callout anchor hit within 28.0 Euclidean distance
        assert_eq!(
            find_dismiss_ids_at(&annotations, 820.0, 278.0),
            vec!["anchor-callout"]
        );
        assert!(find_dismiss_ids_at(&annotations, 820.0, 278.1).is_empty());

        // 5) Persistent annotation (dismiss_on_click: false) is never dismissed
        assert!(find_dismiss_ids_at(&annotations, 110.0, 730.0).is_empty());

        // 6) Miss in empty space & non-finite coordinates
        assert!(find_dismiss_ids_at(&annotations, 950.0, 950.0).is_empty());
        assert!(find_dismiss_ids_at(&annotations, f64::NAN, 325.0).is_empty());
        assert!(find_dismiss_ids_at(&annotations, 250.0, f64::INFINITY).is_empty());
    }

    #[test]
    fn dismiss_annotation_or_group_handles_grouped_and_single_targets() {
        let mut store = AnnotationStore::default();
        store.apply_batch(
            AnnotationBatch {
                op: AnnotationOp::ReplaceAll,
                annotations: vec![
                    Annotation::Highlight {
                        id: "g1-hl".into(),
                        rect: NormalizedRect {
                            x: 100.0,
                            y: 100.0,
                            w: 80.0,
                            h: 40.0,
                        },
                        shape: HighlightShape::Box,
                        label: None,
                        color: AnnotationColor::Amber,
                        dismiss_on_click: true,
                        group: Some("step-1".into()),
                    },
                    Annotation::StepBadge {
                        id: "g1-sb".into(),
                        at: NormalizedPoint::new(95.0, 95.0),
                        step: 1,
                        label: None,
                        color: AnnotationColor::Amber,
                        dismiss_on_click: true,
                        group: Some("step-1".into()),
                    },
                    Annotation::Highlight {
                        id: "g2-hl".into(),
                        rect: NormalizedRect {
                            x: 400.0,
                            y: 400.0,
                            w: 80.0,
                            h: 40.0,
                        },
                        shape: HighlightShape::Box,
                        label: None,
                        color: AnnotationColor::Cyan,
                        dismiss_on_click: false,
                        group: Some("step-2".into()),
                    },
                    Annotation::StepBadge {
                        id: "g2-sb".into(),
                        at: NormalizedPoint::new(395.0, 395.0),
                        step: 2,
                        label: None,
                        color: AnnotationColor::Cyan,
                        dismiss_on_click: false,
                        group: Some("step-2".into()),
                    },
                ],
                remove_ids: vec![],
                summary: Some("Steps".into()),
            },
            None,
        );

        assert!(store.has_dismissable());

        // Dismissing a dismiss_on_click + grouped target removes the entire group
        assert!(store.dismiss_annotation_or_group("g1-sb"));
        assert!(!store.has_dismissable());
        let visible = store.visible_annotations();
        let remaining: Vec<&str> = visible.iter().map(Annotation::id).collect();
        assert_eq!(remaining, vec!["g2-hl", "g2-sb"]);

        // Dismissing a non-dismiss_on_click target removes only that single ID
        assert!(store.dismiss_annotation_or_group("g2-sb"));
        let visible_after = store.visible_annotations();
        let remaining_after: Vec<&str> = visible_after.iter().map(Annotation::id).collect();
        assert_eq!(remaining_after, vec!["g2-hl"]);

        // Unknown ID returns false without mutating revision
        let rev_before = store.snapshot().revision;
        assert!(!store.dismiss_annotation_or_group("does-not-exist"));
        assert_eq!(store.snapshot().revision, rev_before);
    }

    #[test]
    fn parse_batch_defaults_dismiss_on_click_false_and_normalizes_group() {
        let raw = r#"{
          "op": "replace_all",
          "annotations": [
            {
              "kind": "highlight",
              "id": "h1",
              "rect": { "x": 100, "y": 100, "w": 50, "h": 30 },
              "dismiss_on_click": true,
              "group": "  step-1  "
            },
            {
              "kind": "callout",
              "id": "c1",
              "preferred_pos": { "x": 400, "y": 400 },
              "body_markdown": "Note",
              "group": "   "
            }
          ]
        }"#;
        let batch = parse_batch_lenient(raw).expect("should parse");
        assert!(batch.annotations[0].dismiss_on_click());
        assert_eq!(batch.annotations[0].group(), Some("step-1"));
        assert!(!batch.annotations[1].dismiss_on_click());
        assert_eq!(batch.annotations[1].group(), None);
    }
}

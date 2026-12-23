pub mod codex;
pub mod discovery;
pub mod ollama;
pub mod prompt;

use thiserror::Error;

use crate::annotations::AnnotationBatch;
use crate::capture::CapturedFrame;
use crate::config::{AppConfig, ProviderKind, VisionSpeedProfile};

pub use discovery::{discover_local_models, pick_best_local_model, LocalModelInfo};
pub use prompt::PromptContext;

#[derive(Debug, Error)]
pub enum LlmError {
    #[error("no vision backend detected. Log in with `codex login`, start Ollama/LM Studio, or configure a provider in Settings.")]
    NoLocalModelAvailable,
    #[error("provider {0:?} is not wired yet — select Codex CLI, Ollama, or OpenAI-Compatible (Local) in Settings.")]
    ProviderNotYetImplemented(ProviderKind),
    #[error("network error: {0}")]
    Network(String),
    #[error("provider returned HTTP {status}: {body}")]
    ProviderHttp { status: u16, body: String },
    #[error("unexpected provider response: {0}")]
    InvalidResponse(String),
    #[error("model returned invalid annotation JSON ({error}): {raw_preview}")]
    InvalidAnnotationJson { error: String, raw_preview: String },
}

#[derive(Debug, Clone)]
pub struct VisionResult {
    pub batch: AnnotationBatch,
    pub model_used: String,
    pub provider_used: ProviderKind,
}

/// Runs a vision annotation request using the configured provider, with automatic zero-setup
/// discovery across authenticated Codex CLI, local Ollama, and LM Studio when model is `"auto"`.
pub async fn analyze_screen(
    config: &AppConfig,
    frame: &CapturedFrame,
    ctx: &PromptContext<'_>,
) -> Result<VisionResult, LlmError> {
    let system_prompt = prompt::build_system_prompt(ctx.mode);
    let user_prompt = prompt::build_user_prompt(ctx);

    let needs_auto =
        config.llm_model.trim().is_empty() || config.llm_model.eq_ignore_ascii_case("auto");

    let (provider, base_url, model) = if needs_auto
        && matches!(
            config.llm_provider,
            ProviderKind::CodexCli | ProviderKind::Ollama | ProviderKind::OpenAiCompatible
        ) {
        if config.llm_provider == ProviderKind::CodexCli {
            let codex_models = codex::discover_codex_models();
            let chosen = codex_models
                .into_iter()
                .next()
                .ok_or(LlmError::NoLocalModelAvailable)?;
            (ProviderKind::CodexCli, chosen.base_url, chosen.name)
        } else {
            let models = discover_local_models(config.llm_base_url.as_deref()).await;
            let chosen = pick_best_local_model(&models).ok_or(LlmError::NoLocalModelAvailable)?;
            (chosen.provider, chosen.base_url, chosen.name)
        }
    } else {
        let default_url = match config.llm_provider {
            ProviderKind::Ollama => discovery::DEFAULT_OLLAMA_URL.to_string(),
            ProviderKind::OpenAiCompatible => format!("{}/v1", discovery::DEFAULT_LM_STUDIO_URL),
            _ => String::new(),
        };
        let validated_custom =
            crate::config::normalize_optional_base_url(config.llm_base_url.as_deref())
                .map_err(LlmError::InvalidResponse)?;
        let url = validated_custom.unwrap_or(default_url);
        (config.llm_provider.clone(), url, config.llm_model.clone())
    };

    let accurate_thinking = matches!(config.vision_speed, VisionSpeedProfile::Accurate);

    match provider {
        ProviderKind::CodexCli => {
            let (batch, model_used) = codex::call_codex_vision(
                Some(&model),
                &system_prompt,
                &user_prompt,
                frame,
                accurate_thinking,
            )
            .await?;
            Ok(VisionResult {
                batch,
                model_used,
                provider_used: ProviderKind::CodexCli,
            })
        }
        ProviderKind::Ollama => {
            let batch = ollama::call_ollama_vision(
                &base_url,
                &model,
                &system_prompt,
                &user_prompt,
                frame,
                accurate_thinking,
            )
            .await?;
            Ok(VisionResult {
                batch,
                model_used: model,
                provider_used: ProviderKind::Ollama,
            })
        }
        ProviderKind::OpenAiCompatible => {
            let batch = ollama::call_openai_compatible_vision(
                &base_url,
                None,
                &model,
                &system_prompt,
                &user_prompt,
                frame,
            )
            .await?;
            Ok(VisionResult {
                batch,
                model_used: model,
                provider_used: ProviderKind::OpenAiCompatible,
            })
        }
        other => Err(LlmError::ProviderNotYetImplemented(other)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::annotations::CaptureMode;
    use crate::capture::{encode_rgba_frame, CaptureOptions};
    use image::{DynamicImage, Rgba, RgbaImage};

    /// Run manually with:
    /// `cargo test --manifest-path src-tauri/Cargo.toml live_local_ollama_smoke -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn live_local_ollama_smoke() {
        let rt = tokio::runtime::Runtime::new().expect("tokio runtime");
        rt.block_on(async {
            let models = discover_local_models(None).await;
            println!("Discovered local models: {models:#?}");
            assert!(
                !models.is_empty(),
                "Expected at least one local Codex, Ollama, or LM Studio backend"
            );

            let rgba = RgbaImage::from_pixel(1280, 720, Rgba([245, 245, 248, 255]));
            let frame = encode_rgba_frame(
                DynamicImage::ImageRgba8(rgba),
                &CaptureOptions {
                    max_width: 960,
                    jpeg_quality: 80,
                    draw_coordinate_grid: true,
                },
            )
            .expect("synthetic frame");

            let cfg = AppConfig::default();
            let ctx = PromptContext {
                mode: CaptureMode::Ask,
                user_request: "Zeige mit einem Pfeil auf die Mitte des Bildschirms und schreibe eine kurze Callout-Karte mit der Formel E = mc^2.",
                current_annotations: &[],
                memory_turns: &[],
                guide: None,
                has_grid: true,
                is_auto_advance: false,
            };
            let res = analyze_screen(&cfg, &frame, &ctx)
                .await
                .expect("live vision inference should succeed");

            println!("Model used: {}", res.model_used);
            println!("Returned batch: {:#?}", res.batch);
            assert!(
                !res.batch.annotations.is_empty(),
                "Expected at least one annotation from live model"
            );
        });
    }
}

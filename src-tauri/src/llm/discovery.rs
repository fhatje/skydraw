use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::config::ProviderKind;

pub const DEFAULT_OLLAMA_URL: &str = "http://127.0.0.1:11434";
pub const DEFAULT_LM_STUDIO_URL: &str = "http://127.0.0.1:1234";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalModelInfo {
    pub name: String,
    #[serde(default)]
    pub display_name: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    pub provider: ProviderKind,
    pub base_url: String,
    pub supports_vision: bool,
    pub size_bytes: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct OllamaTagsResponse {
    #[serde(default)]
    models: Vec<OllamaTagEntry>,
}

#[derive(Debug, Deserialize)]
struct OllamaTagEntry {
    name: String,
    size: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct OllamaShowResponse {
    #[serde(default)]
    capabilities: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct OpenAiModelsResponse {
    #[serde(default)]
    data: Vec<OpenAiModelEntry>,
}

#[derive(Debug, Deserialize)]
struct OpenAiModelEntry {
    id: String,
}

fn probe_client() -> Result<reqwest::Client, reqwest::Error> {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_millis(800))
        .timeout(Duration::from_secs(2))
        .build()
}

/// Probes local Ollama, LM Studio, and authenticated Codex CLI with zero configuration.
pub async fn discover_local_models(custom_ollama_url: Option<&str>) -> Vec<LocalModelInfo> {
    let mut found = super::codex::discover_codex_models();

    let Ok(client) = probe_client() else {
        return found;
    };

    let validated_custom = crate::config::normalize_optional_base_url(custom_ollama_url)
        .ok()
        .flatten();
    let ollama_url = validated_custom
        .as_deref()
        .unwrap_or(DEFAULT_OLLAMA_URL)
        .trim_end_matches('/');

    found.extend(probe_ollama(&client, ollama_url).await);
    found.extend(probe_lm_studio(&client, DEFAULT_LM_STUDIO_URL).await);

    // Preserve Codex's speed-tier ordering while placing vision-capable models first.
    found.sort_by(|a, b| {
        let rank = |p: &ProviderKind| match p {
            ProviderKind::CodexCli => 0u8,
            ProviderKind::Ollama => 1u8,
            ProviderKind::OpenAiCompatible => 2u8,
            _ => 3u8,
        };
        b.supports_vision
            .cmp(&a.supports_vision)
            .then_with(|| rank(&a.provider).cmp(&rank(&b.provider)))
    });

    found
}

async fn probe_ollama(client: &reqwest::Client, base_url: &str) -> Vec<LocalModelInfo> {
    let url = format!("{base_url}/api/tags");
    let Ok(resp) = client.get(&url).send().await else {
        return Vec::new();
    };
    if !resp.status().is_success() {
        return Vec::new();
    }
    let Ok(tags) = resp.json::<OllamaTagsResponse>().await else {
        return Vec::new();
    };

    let mut models = Vec::with_capacity(tags.models.len());
    for entry in tags.models {
        let supports_vision = check_ollama_vision(client, base_url, &entry.name).await;
        models.push(LocalModelInfo {
            name: entry.name,
            display_name: None,
            description: None,
            provider: ProviderKind::Ollama,
            base_url: base_url.to_string(),
            supports_vision,
            size_bytes: entry.size,
        });
    }
    models
}

async fn check_ollama_vision(client: &reqwest::Client, base_url: &str, model: &str) -> bool {
    let url = format!("{base_url}/api/show");
    let body = serde_json::json!({ "model": model });
    if let Ok(resp) = client.post(&url).json(&body).send().await {
        if resp.status().is_success() {
            if let Ok(show) = resp.json::<OllamaShowResponse>().await {
                if show.capabilities.iter().any(|c| c == "vision") {
                    return true;
                }
                if !show.capabilities.is_empty() {
                    return false;
                }
            }
        }
    }
    heuristic_is_vision_model(model)
}

async fn probe_lm_studio(client: &reqwest::Client, base_url: &str) -> Vec<LocalModelInfo> {
    let url = format!("{base_url}/v1/models");
    let Ok(resp) = client.get(&url).send().await else {
        return Vec::new();
    };
    if !resp.status().is_success() {
        return Vec::new();
    }
    let Ok(list) = resp.json::<OpenAiModelsResponse>().await else {
        return Vec::new();
    };

    list.data
        .into_iter()
        .filter(|m| !m.id.to_lowercase().contains("embed"))
        .map(|m| {
            let vision = heuristic_is_vision_model(&m.id);
            LocalModelInfo {
                name: m.id,
                display_name: None,
                description: None,
                provider: ProviderKind::OpenAiCompatible,
                base_url: format!("{base_url}/v1"),
                supports_vision: vision,
                size_bytes: None,
            }
        })
        .collect()
}

/// Fallback heuristic when a local OpenAI-compatible server doesn't expose a capabilities list.
pub fn heuristic_is_vision_model(name: &str) -> bool {
    let lower = name.to_lowercase();
    lower.contains("vl")
        || lower.contains("vision")
        || lower.contains("llava")
        || lower.contains("minicpm")
        || lower.contains("pixtral")
        || lower.contains("gemma3")
        || lower.contains("gemma-3")
        || lower.contains("gemma4")
        || lower.contains("qwen3.5")
        || lower.contains("qwen3.6")
        || lower.contains("qwen3.8")
        || lower.contains("qwen2.5-vl")
        || lower.contains("inkling")
        || lower.contains("moondream")
}

/// Picks the best available local model, strongly preferring vision-capable models.
pub fn pick_best_local_model(models: &[LocalModelInfo]) -> Option<LocalModelInfo> {
    models
        .iter()
        .find(|m| m.supports_vision)
        .or_else(|| models.first())
        .cloned()
}

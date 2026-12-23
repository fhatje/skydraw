use std::time::Duration;

use serde::Deserialize;
use serde_json::json;

use crate::annotations::{parse_batch_lenient, AnnotationBatch};
use crate::capture::CapturedFrame;

use super::LlmError;

#[derive(Debug, Deserialize)]
struct OllamaChatResponse {
    message: OllamaMessageResponse,
}

#[derive(Debug, Deserialize)]
struct OllamaMessageResponse {
    content: String,
}

#[derive(Debug, Deserialize)]
struct OpenAiChatResponse {
    choices: Vec<OpenAiChoice>,
}

#[derive(Debug, Deserialize)]
struct OpenAiChoice {
    message: OpenAiChoiceMessage,
}

#[derive(Debug, Deserialize)]
struct OpenAiChoiceMessage {
    content: Option<String>,
}

fn inference_client() -> Result<reqwest::Client, LlmError> {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(120))
        .build()
        .map_err(|e| LlmError::Network(e.to_string()))
}

/// Calls Ollama's native `/api/chat` endpoint with vision image + JSON mode.
/// Respects `think_level` (`false` in Fast mode for snappy 2-5s responses, `"low"` in Accurate mode)
/// and keeps the model warm in memory (`keep_alive: "15m"`).
pub async fn call_ollama_vision(
    base_url: &str,
    model: &str,
    system_prompt: &str,
    user_prompt: &str,
    frame: &CapturedFrame,
    accurate_thinking: bool,
) -> Result<AnnotationBatch, LlmError> {
    let client = inference_client()?;
    let endpoint = format!("{}/api/chat", base_url.trim_end_matches('/'));

    let make_payload = |include_think: bool| {
        let mut body = json!({
            "model": model,
            "stream": false,
            "format": "json",
            "keep_alive": "15m",
            "options": {
                "temperature": 0.15
            },
            "messages": [
                {
                    "role": "system",
                    "content": system_prompt
                },
                {
                    "role": "user",
                    "content": user_prompt,
                    "images": [frame.jpeg_base64]
                }
            ]
        });
        if include_think {
            body["think"] = if accurate_thinking {
                json!("low")
            } else {
                json!(false)
            };
        }
        body
    };

    let mut resp = client
        .post(&endpoint)
        .json(&make_payload(true))
        .send()
        .await
        .map_err(|e| {
            LlmError::Network(format!(
                "Could not reach Ollama at {base_url} ({e}). Make sure Ollama is running."
            ))
        })?;

    // Retry once without `think` if an older Ollama server or non-thinking model rejects it.
    if resp.status().as_u16() == 400 {
        resp = client
            .post(&endpoint)
            .json(&make_payload(false))
            .send()
            .await
            .map_err(|e| LlmError::Network(e.to_string()))?;
    }

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(LlmError::ProviderHttp {
            status: status.as_u16(),
            body,
        });
    }

    let parsed: OllamaChatResponse = resp
        .json()
        .await
        .map_err(|e| LlmError::InvalidResponse(e.to_string()))?;

    parse_batch_lenient(&parsed.message.content).map_err(|e| LlmError::InvalidAnnotationJson {
        error: e.to_string(),
        raw_preview: parsed.message.content.chars().take(280).collect(),
    })
}

/// Calls an OpenAI-compatible `/chat/completions` vision endpoint (LM Studio, vLLM, llama.cpp, etc.).
pub async fn call_openai_compatible_vision(
    base_url: &str,
    api_key: Option<&str>,
    model: &str,
    system_prompt: &str,
    user_prompt: &str,
    frame: &CapturedFrame,
) -> Result<AnnotationBatch, LlmError> {
    let client = inference_client()?;
    let trimmed = base_url.trim_end_matches('/');
    let endpoint = if trimmed.ends_with("/v1") {
        format!("{trimmed}/chat/completions")
    } else {
        format!("{trimmed}/v1/chat/completions")
    };

    let data_url = format!("data:image/jpeg;base64,{}", frame.jpeg_base64);
    let payload = json!({
        "model": model,
        "temperature": 0.2,
        "messages": [
            {
                "role": "system",
                "content": system_prompt
            },
            {
                "role": "user",
                "content": [
                    { "type": "text", "text": user_prompt },
                    { "type": "image_url", "image_url": { "url": data_url } }
                ]
            }
        ]
    });

    let mut req = client.post(&endpoint).json(&payload);
    if let Some(key) = api_key.filter(|k| !k.trim().is_empty()) {
        req = req.bearer_auth(key);
    }

    let resp = req
        .send()
        .await
        .map_err(|e| LlmError::Network(format!("Could not reach {endpoint}: {e}")))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(LlmError::ProviderHttp {
            status: status.as_u16(),
            body,
        });
    }

    let parsed: OpenAiChatResponse = resp
        .json()
        .await
        .map_err(|e| LlmError::InvalidResponse(e.to_string()))?;

    let content = parsed
        .choices
        .into_iter()
        .next()
        .and_then(|c| c.message.content)
        .unwrap_or_default();

    parse_batch_lenient(&content).map_err(|e| LlmError::InvalidAnnotationJson {
        error: e.to_string(),
        raw_preview: content.chars().take(280).collect(),
    })
}

use crate::config::Config;
use crate::os::input::AgentAction;
use base64::{engine::general_purpose::STANDARD, Engine as _};
use reqwest::Client;
use serde_json::{json, Value};

fn chat_endpoint(base_url: &str) -> String {
    let trimmed = base_url.trim().trim_end_matches('/');
    if trimmed.ends_with("/chat/completions") {
        trimmed.to_string()
    } else {
        format!("{trimmed}/chat/completions")
    }
}

pub async fn test_connection(config: &Config) -> Result<String, String> {
    let client = Client::new();
    let url = chat_endpoint(&config.base_url);

    let body = json!({
        "model": config.model_name,
        "messages": [{"role": "user", "content": "Reply with OK"}],
        "max_tokens": 10
    });

    let mut req = client.post(&url).json(&body);
    if !config.api_key.trim().is_empty() {
        req = req.bearer_auth(config.api_key.trim());
    }

    let resp = req.send().await.map_err(|e| format!("Network error: {e}"))?;
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();

    if status.is_success() {
        Ok("Connected!".to_string())
    } else {
        Err(format!("HTTP {status}: {}", text.chars().take(160).collect::<String>()))
    }
}

pub async fn fetch_models(config: &Config) -> Result<Vec<String>, String> {
    let client = Client::new();
    let url = format!("{}/models", config.base_url.trim().trim_end_matches('/'));
    let mut req = client.get(&url);
    if !config.api_key.trim().is_empty() {
        req = req.bearer_auth(config.api_key.trim());
    }
    let resp = req.send().await.map_err(|e| e.to_string())?;
    let val: Value = resp.json().await.map_err(|e| e.to_string())?;
    let models = val["data"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|m| m["id"].as_str().map(|s| s.to_string()))
                .collect()
        })
        .unwrap_or_default();
    Ok(models)
}

pub async fn transcribe_audio(config: &Config, wav_bytes: &[u8]) -> Result<String, String> {
    let client = Client::new();
    let url = chat_endpoint(&config.base_url);
    let audio_b64 = STANDARD.encode(wav_bytes);

    let body = json!({
        "model": config.model_name,
        "messages": [
            {
                "role": "user",
                "content": [
                    {
                        "type": "text",
                        "text": "Transcribe the spoken voice command in this audio clip accurately. Return ONLY the exact spoken words, nothing else."
                    },
                    {
                        "type": "input_audio",
                        "input_audio": {
                            "data": audio_b64,
                            "format": "wav"
                        }
                    }
                ]
            }
        ],
        "max_tokens": 120
    });

    let mut req = client.post(&url).json(&body);
    if !config.api_key.trim().is_empty() {
        req = req.bearer_auth(config.api_key.trim());
    }

    let resp = req.send().await.map_err(|e| format!("Audio API error: {e}"))?;
    let status = resp.status();
    let raw = resp.text().await.map_err(|e| e.to_string())?;
    if !status.is_success() {
        return Err(format!("HTTP {status}: {}", raw.chars().take(160).collect::<String>()));
    }

    let parsed: Value = serde_json::from_str(&raw).map_err(|e| format!("JSON parse: {e}"))?;
    let text = parsed["choices"][0]["message"]["content"]
        .as_str()
        .ok_or_else(|| "Empty transcription".to_string())?;

    Ok(text.trim().trim_matches('"').to_string())
}

pub async fn decide_next_action(
    config: &Config,
    goal: &str,
    history: &[String],
    screenshot_b64: &str,
) -> Result<AgentAction, String> {
    let client = Client::new();
    let url = chat_endpoint(&config.base_url);

    let system_prompt = r#"You are RustDive, a Windows desktop automation agent.
Look at the screenshot and choose the single best next action to accomplish the user's goal.
Coordinates x and y use a normalized 0..1000 grid where (0,0) is top-left and (1000,1000) is bottom-right.
Respond ONLY with raw valid JSON (no markdown fences) matching ONE of these schemas:
{"action":"click","x":500,"y":500}
{"action":"double_click","x":500,"y":500}
{"action":"right_click","x":500,"y":500}
{"action":"type_text","text":"hello"}
{"action":"press_key","key":"enter"}
{"action":"scroll","dy":-3}
{"action":"wait","ms":1000}
{"action":"done","summary":"Task completed"}
Rules: 1) Only return "done" AFTER you can visually verify in the latest screenshot that the goal (including any typed text) is actually finished. 2) Before using "type_text", make sure you have already clicked the target text box in a previous step. 3) To open an app on Windows, press_key "win", then type_text the app name, then press_key "enter"."#;

    let hist_text = if history.is_empty() {
        "None yet".to_string()
    } else {
        history.join(" -> ")
    };

    let body = json!({
        "model": config.model_name,
        "messages": [
            { "role": "system", "content": system_prompt },
            {
                "role": "user",
                "content": [
                    { "type": "text", "text": format!("Goal: {goal}\nPrevious steps: {hist_text}\nReturn next JSON action:") },
                    { "type": "image_url", "image_url": { "url": format!("data:image/jpeg;base64,{screenshot_b64}") } }
                ]
            }
        ],
        "max_tokens": 1024
    });

    let mut attempt = 0;
    let resp = loop {
        let mut req = client.post(&url).json(&body);
        if !config.api_key.trim().is_empty() {
            req = req.bearer_auth(config.api_key.trim());
        }
        let res = req.send().await.map_err(|e| format!("API error: {e}"))?;
        let code = res.status().as_u16();
        if (code == 429 || code == 502 || code == 503) && attempt < 4 {
            attempt += 1;
            println!("[RustDive] Busy/rate-limited ({code}), auto-retrying ({attempt}/4) in 2s...");
            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
            continue;
        }
        break res;
    };

    let status = resp.status();
    let raw = resp.text().await.map_err(|e| e.to_string())?;
    if !status.is_success() {
        return Err(format!("HTTP {status}: {}", raw.chars().take(180).collect::<String>()));
    }

    let parsed: Value = serde_json::from_str(&raw).map_err(|e| format!("JSON parse: {e}"))?;
    let content = parsed["choices"][0]["message"]["content"]
        .as_str()
        .ok_or_else(|| "Empty AI response".to_string())?;

    let clean = content
        .trim()
        .trim_start_matches("```json")
        .trim_start_matches("```")
        .trim_end_matches("```")
        .trim();

    serde_json::from_str::<AgentAction>(clean)
        .map_err(|e| format!("Invalid action JSON ({e}): {clean}"))
}



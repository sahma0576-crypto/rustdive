use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

#[derive(Debug, Serialize, Deserialize, Clone, Default)]
pub struct Config {
    pub provider: String,
    pub base_url: String,
    pub api_key: String,
    pub model_name: String,
}

impl Config {
    pub fn load() -> Self {
        let _ = dotenvy::dotenv();
        
        let config_path = Path::new("config.toml");
        if config_path.exists() {
            if let Ok(content) = fs::read_to_string(config_path) {
                if let Ok(config) = toml::from_str(&content) {
                    return config;
                }
            }
        }

        // Fallback to env vars
        Self {
            provider: std::env::var("RUSTDIVE_PROVIDER").unwrap_or_default(),
            base_url: std::env::var("RUSTDIVE_BASE_URL").unwrap_or_default(),
            api_key: std::env::var("OPENAI_API_KEY")
                .or_else(|_| std::env::var("GEMINI_API_KEY"))
                .or_else(|_| std::env::var("ANTHROPIC_API_KEY"))
                .unwrap_or_default(),
            model_name: std::env::var("RUSTDIVE_MODEL").unwrap_or_default(),
        }
    }

    pub fn save(&self) -> Result<(), Box<dyn std::error::Error>> {
        let content = toml::to_string_pretty(self)?;
        fs::write("config.toml", content)?;
        Ok(())
    }

    pub fn is_valid(&self) -> bool {
        !self.provider.is_empty() && !self.base_url.is_empty() && !self.model_name.is_empty()
    }
}


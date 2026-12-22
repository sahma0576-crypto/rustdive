# RustDive

An open-source, provider-agnostic real-time desktop AI agent written in Rust with voice and text control.

## Features
- Always-on-top floating top-center pill with custom logo
- Supports **Gemini**, **Yudin**, **OpenRouter**, **OpenAI**, and **local Ollama** vision models
- Both **text** and **voice (`Talk` -> `Send Voice`)** commands
- Screen vision (`xcap`) + mouse/keyboard control (`enigo`) with automatic retry and emergency **Stop**

## Quick Start
```bash
cargo run --release
```
On first launch, enter your AI provider, Base URL, API key, and vision-capable model name, then click **Test Connection** -> **Save & Launch**.

---
Copyright (c) 2026 sahma0576-crypto. All Rights Reserved.

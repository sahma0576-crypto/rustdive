# RustDive

An open-source, provider-agnostic real-time desktop AI agent written in Rust.

## Features
- Always-on-top floating top-center pill with custom logo
- Supports **Gemini**, **OpenRouter**, **OpenAI**, and **local Ollama** vision models
- Both **text** and **voice (Talk -> Send Voice)** commands
- Screen vision (xcap) + mouse/keyboard control (enigo) with emergency Stop

## Quick Start
`ash
cargo run --release
`
On first launch, enter your API provider, Base URL, API key, and vision-capable model name, then click **Save & Launch**.

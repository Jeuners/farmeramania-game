#!/bin/bash
# Farmeramania starten (alle Grafiken werden im Spiel selbst gezeichnet, es sind keine Bilddateien nötig).
# Figuren-KI: Ollama auf diesem Rechner. Verbunden wird erst, wenn man im Gespräch „Mit KI reden“ wählt.
# Überschreibbar; FARM_OLLAMA="" blendet die KI ganz aus.
cd "$(dirname "$0")" || exit 1
export FARM_OLLAMA="${FARM_OLLAMA-http://127.0.0.1:11434}"
export FARM_OLLAMA_MODEL="${FARM_OLLAMA_MODEL:-qwen2.5:7b}"
exec cargo run --release -p farm-client

#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
py="${PYTHON:-$PWD/../PERFIT-Bench/.venv/bin/python}"
model="${QWEN_GGUF:-$HOME/.cache/huggingface/hub/models--Qwen--Qwen3-1.7B-GGUF/snapshots/90862c4b9d2787eaed51d12237eafdfe7c5f6077/Qwen3-1.7B-Q8_0.gguf}"
prefix="${LLAMA_PREFIX:-/opt/homebrew}"
if [[ ! -f "$model" ]]; then
  echo "Missing local Qwen3-1.7B-Q8_0.gguf. Set QWEN_GGUF to the pinned local file." >&2
  exit 1
fi
mkdir -p target
dir=$(mktemp -d "$PWD/target/pooled-build.XXXXXXXX")
export TMPDIR="$dir" CLANG_MODULE_CACHE_PATH="$dir/modules"
(
  cd ../LLM-KEE
  bins=(--bin kee-coupled --bin kee-residual --bin kee-carry --bin kee-rewrite --bin kee-halve --bin kee-selector --bin kee-rule-growth --bin kee-duel --bin kee-pooled --bin kee-interaction)
  rustfmt --edition 2024 --check src/bin/kee-duel.rs src/bin/kee-pooled.rs src/bin/kee-interaction.rs
  cargo test --locked --offline --bin kee-duel --bin kee-coupled --bin kee-pooled --bin kee-interaction
  cargo clippy --locked --offline --bin kee-duel --bin kee-pooled --bin kee-interaction -- -D warnings
  cargo build --locked --offline --release "${bins[@]}"
)
clang++ -std=c++17 -O2 -Wall -Wextra -Werror -I"$prefix/include" -L"$prefix/lib" -Wl,-rpath,"$prefix/lib" \
  ../LLM-Runner/tools/qwen_readout.cpp -lllama -lggml -lggml-base -o "$dir/qwen"
"$py" -IB tests/test_duel.py
"$py" -IB tests/test_coupled.py
"$py" -IB tests/test_pooled.py
for round in 1 2; do
  "$py" -IB tools/pooled_trial.py "$model" "$dir/qwen" | tee "$dir/log-$round"
done
folder=$(head -n 1 "$dir/log-1")
repeat=$(head -n 1 "$dir/log-2")
"$py" -IB tests/check_pooled.py "$model" "$dir/qwen" "$folder" "$repeat" | tee "$folder/summary.json"
"$py" -IB tools/interaction_trial.py "$folder"

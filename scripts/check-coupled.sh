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
dir=$(mktemp -d "$PWD/target/coupled.XXXXXXXX")
export TMPDIR="$dir" CLANG_MODULE_CACHE_PATH="$dir/modules"
if [[ $# == 0 ]]; then
  bash scripts/check-recursive.sh | tee "$dir/recursive.log"
  prior=$(grep -m1 "^$PWD/target/recursive\." "$dir/recursive.log")
else
  prior=$1
fi
(
  cd ../LLM-KEE
  rustfmt --edition 2024 --check src/bin/kee-coupled.rs
  cargo test --locked --offline --bin kee-coupled
  cargo clippy --locked --offline --bin kee-coupled -- -D warnings
  cargo build --locked --offline --release --bin kee-coupled
)
clang++ -std=c++17 -O2 -Wall -Wextra -Werror -I"$prefix/include" -L"$prefix/lib" -Wl,-rpath,"$prefix/lib" \
  ../LLM-Runner/tools/qwen_readout.cpp -lllama -lggml -lggml-base -o "$dir/qwen"
"$py" -IB tests/test_coupled.py
"$py" -IB tools/coupled_trial.py "$model" "$prior" "$dir/qwen" | tee "$dir/train.log"
folder=$(head -n 1 "$dir/train.log")
"$py" -IB tools/coupled_score.py "$model" "$prior" "$dir/qwen" "$folder"
"$py" -IB tools/coupled_control.py "$model" "$prior" "$dir/qwen" "$folder"
"$py" -IB tests/check_coupled.py "$folder"
"$py" -IB tools/coupled_rotation.py "$model" "$dir/qwen" "$folder"
"$py" -IB tools/coupled_balanced.py "$model" "$prior" "$dir/qwen" "$folder"
echo "Local review complete: $folder"

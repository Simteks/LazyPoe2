#!/usr/bin/env bash
# Brings the text recognition's models (PP-OCRv6 small, by PaddleOCR, Apache 2.0, as ONNX files by
# RapidOCR; 31 MB) into crates/platform/models, once. The program is built with them inside.
set -euo pipefail
cd "$(dirname "$0")/crates/platform"
mkdir -p models

fetch() { # file, where, SHA-256
  if echo "$3  models/$1" | sha256sum --check --status 2>/dev/null; then return; fi
  echo "Downloading $1"
  curl --fail --location --silent --show-error --output "models/$1.part" \
    "https://www.modelscope.cn/models/RapidAI/RapidOCR/resolve/v3.10.0/onnx/PP-OCRv6/$2/$1"
  if ! echo "$3  models/$1.part" | sha256sum --check --status; then
    rm "models/$1.part"
    echo "$1 isn't the file expected: not kept." >&2
    exit 1
  fi
  mv "models/$1.part" "models/$1"
}

fetch PP-OCRv6_det_small.onnx det 090f04abcd9d9a7498bc4ebf677e4cb9bdce1fe4197ddb7e529f1ef44e1ff94f
fetch PP-OCRv6_rec_small.onnx rec 6f327246b50388f3c176ae304bd95767ea6dc0c9ae92153ef8cbe210b3c14884

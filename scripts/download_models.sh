#!/usr/bin/env bash
# 로컬 추론에 필요한 ONNX 모델/폰트를 내려받고 SHA-256을 검증한다.
# 사용: bash scripts/download_models.sh [DEST_DIR]   (DEST_DIR 기본값: ./data/models)
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
DEST="${1:-$ROOT/data/models}"
FONT_DIR="$ROOT/assets/fonts"
mkdir -p "$DEST/comic-text-detector" "$DEST/manga-ocr" "$DEST/lama" "$FONT_DIR"

fetch() { # url out sha256
  local url="$1" out="$2" sha="$3"
  if [[ -f "$out" ]] && [[ "$(shasum -a 256 "$out" | awk '{print $1}')" == "$sha" ]]; then
    echo "ok (cached): $out"
    return
  fi
  echo "downloading: $url"
  curl -fL --retry 3 -o "$out.tmp" "$url"
  local got
  got="$(shasum -a 256 "$out.tmp" | awk '{print $1}')"
  if [[ "$got" != "$sha" ]]; then
    echo "SHA-256 mismatch for $out: expected $sha got $got" >&2
    rm -f "$out.tmp"
    exit 1
  fi
  mv "$out.tmp" "$out"
  echo "ok: $out"
}

fetch "https://huggingface.co/mayocream/comic-text-detector-onnx/resolve/main/comic-text-detector.onnx" \
  "$DEST/comic-text-detector/comic-text-detector.onnx" \
  "1a86ace74961413cbd650002e7bb4dcec4980ffa21b2f19b86933372071d718f"
fetch "https://huggingface.co/mayocream/manga-ocr-onnx/resolve/main/encoder_model.onnx" \
  "$DEST/manga-ocr/encoder_model.onnx" \
  "15fa8155fe9bc1a7d25d9bb353debaa4def033d0174e907dbd2dd6d995def85f"
fetch "https://huggingface.co/mayocream/manga-ocr-onnx/resolve/main/decoder_model.onnx" \
  "$DEST/manga-ocr/decoder_model.onnx" \
  "ef7765261e9d1cdc34d89356986c2bbc2a082897f753a89605ae80fdfa61f5e8"
fetch "https://huggingface.co/mayocream/manga-ocr-onnx/resolve/main/vocab.txt" \
  "$DEST/manga-ocr/vocab.txt" \
  "5cb5c5586d98a2f331d9f8828e4586479b0611bfba5d8c3b6dadffc84d6a36a3"
fetch "https://huggingface.co/mayocream/manga-ocr-onnx/resolve/main/generation_config.json" \
  "$DEST/manga-ocr/generation_config.json" \
  "012bcb0da9625702d55556b6ed20b1da39de5eba707c5c9ee1575336cfc2a804"
fetch "https://huggingface.co/mayocream/manga-ocr-onnx/resolve/main/preprocessor_config.json" \
  "$DEST/manga-ocr/preprocessor_config.json" \
  "ee6588147df4bcd5ca13110900697f7b43b64f07da18a4427fa0d88eae857326"
fetch "https://huggingface.co/mayocream/lama-manga-onnx/resolve/main/lama-manga.onnx" \
  "$DEST/lama/lama-manga.onnx" \
  "4512adab295ee5a5e02ccd1bdf8d45dccbac88309d9cff1532ffd5de876f02a4"
fetch "https://github.com/google/fonts/raw/main/ofl/notosanskr/NotoSansKR%5Bwght%5D.ttf" \
  "$FONT_DIR/NotoSansKR-Variable.ttf" \
  "194018e6b2b293a7964f037b25c0249ce1418bc9ab3c971060a03aa57861e252"
echo "all models ready under $DEST"

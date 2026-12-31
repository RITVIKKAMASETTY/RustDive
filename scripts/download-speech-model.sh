#!/bin/bash
# Downloads Whisper (190 MB, MIT licence) into models/whisper, for understanding speech on this Mac.
# A file that's already there and correct is kept, so it's safe to run again.
set -euo pipefail

cd "$(dirname "$0")/.."

# A fixed version, so the file can't change without us noticing.
revision=5359861c739e955e79d9a303bcbc70fb988958b1
file=ggml-small.en-q5_1.bin
sum=bfdff4894dcb76bbf647d56263ea2a96645423f1669176f4844a1bf8e478ad30

mkdir -p models/whisper
cd models/whisper

is_correct() {
  echo "$sum  $1" | shasum -a 256 --check --status
}

if ! { [ -f "$file" ] && is_correct "$file"; }; then
  echo "Downloading $file"
  curl --fail --location --silent --show-error --retry 3 --output "$file.part" \
    "https://huggingface.co/ggerganov/whisper.cpp/resolve/$revision/$file"

  if ! is_correct "$file.part"; then
    rm -f "$file.part"
    echo "The checksum of $file is wrong, so it was not kept" >&2
    exit 1
  fi
  mv "$file.part" "$file"
fi

echo "The speech model is ready in models/whisper"

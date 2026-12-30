#!/bin/bash
# Downloads the OmniParser models (about 660 MB) into models/omniparser and checks every file.
# Files that are already there and correct are kept, so it's safe to run again.
set -euo pipefail

cd "$(dirname "$0")/.."

# A fixed version, so the files can't change without us noticing.
revision=7ffdb35e930ada3efb9f22dc7592296ebc96f68b
source=https://huggingface.co/1of2/omniparser-v2-coreml/resolve/$revision
sums=$PWD/scripts/models.sha256

mkdir -p models/omniparser
cd models/omniparser

while read -r sum path; do
  if [ -f "$path" ] && echo "$sum  $path" | shasum -a 256 --check --status; then
    continue
  fi

  echo "Downloading $path"
  mkdir -p "$(dirname "$path")"
  curl --fail --location --silent --show-error --retry 3 --output "$path.part" "$source/$path"

  if ! echo "$sum  $path.part" | shasum -a 256 --check --status; then
    rm -f "$path.part"
    echo "The checksum of $path is wrong, so it was not kept" >&2
    exit 1
  fi
  mv "$path.part" "$path"
done < "$sums"

echo "The models are ready in models/omniparser"

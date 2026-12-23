#!/usr/bin/env bash
# Download the self-contained runtimes the IATI.cloud direct-indexing path needs
# (JRE 17 for Solr, JRE 11 for the bundled post tool, Solr 9.8.1, MongoDB) into
# $IC_DIST, verify pinned checksums, and extract them into $IC_OPT.
# Anonymous public GETs only. Fails closed on any checksum mismatch.
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
. "$HERE/env.sh"
mkdir -p "$IC_DIST" "$IC_OPT"

# name | url | sha256 (pinned) | published checksum url | published checksum algorithm
DEPS=(
"OpenJDK17U-jre_aarch64_mac_hotspot_17.0.21.1_2.tar.gz|https://github.com/adoptium/temurin17-binaries/releases/download/jdk-17.0.21.1%2B2/OpenJDK17U-jre_aarch64_mac_hotspot_17.0.21.1_2.tar.gz|398046289ca1acef2d3800d74c55a31f08b2fee32a17ee7c1c4e4ad7489f8311|https://github.com/adoptium/temurin17-binaries/releases/download/jdk-17.0.21.1%2B2/OpenJDK17U-jre_aarch64_mac_hotspot_17.0.21.1_2.tar.gz.sha256.txt|256"
"OpenJDK11U-jre_aarch64_mac_hotspot_11.0.33.1_1.tar.gz|https://github.com/adoptium/temurin11-binaries/releases/download/jdk-11.0.33.1%2B1/OpenJDK11U-jre_aarch64_mac_hotspot_11.0.33.1_1.tar.gz|207b126d486e57135b8e82cd7679cfa1c87e9f9c5378f7c5c5aa214ee4b3fea5|https://github.com/adoptium/temurin11-binaries/releases/download/jdk-11.0.33.1%2B1/OpenJDK11U-jre_aarch64_mac_hotspot_11.0.33.1_1.tar.gz.sha256.txt|256"
"solr-9.8.1-slim.tgz|https://archive.apache.org/dist/solr/solr/9.8.1/solr-9.8.1-slim.tgz|f954480e0010c4c91c38799cab42fdc587e50e8b55c2c02b3037117b1878df2f|https://archive.apache.org/dist/solr/solr/9.8.1/solr-9.8.1-slim.tgz.sha512|512"
"mongodb-macos-arm64-9.0.9.tgz|https://fastdl.mongodb.org/osx/mongodb-macos-arm64-9.0.9.tgz|7d56e21e2f1bc5557baac54baeb77ee43886f4201dff68a7f202178b67145a7c|https://fastdl.mongodb.org/osx/mongodb-macos-arm64-9.0.9.tgz.sha256|256"
)

for dep in "${DEPS[@]}"; do
  IFS='|' read -r name url pinned sumurl algo <<<"$dep"
  out="$IC_DIST/$name"
  if [[ ! -s "$out" ]]; then
    echo ">> downloading $url"
    start=$(date +%s)
    curl -fL --retry 3 --max-time 1800 -o "$out.part" "$url"
    mv "$out.part" "$out"
    echo "   took $(( $(date +%s) - start )) s"
  fi
  size=$(stat -f %z "$out")
  sha256=$(shasum -a 256 "$out" | awk '{print $1}')
  echo "== $name"
  echo "   url:    $url"
  echo "   size:   $size bytes"
  echo "   sha256: $sha256"
  if [[ -n "$pinned" && "$sha256" != "$pinned" ]]; then
    echo "!! sha256 does not match the pinned value $pinned" >&2; exit 1
  fi
  published=$(curl -fsSL --max-time 120 "$sumurl" | awk '{print $1}' | head -1)
  actual=$(shasum -a "$algo" "$out" | awk '{print $1}')
  if [[ "$published" != "$actual" ]]; then
    echo "!! published sha$algo ($published) does not match the download ($actual)" >&2; exit 1
  fi
  echo "   published sha$algo verified: $sumurl"
done

extract() { # tarball, destination dir, strip-components
  local tarball="$1" dest="$2" strip="$3"
  if [[ -d "$dest" ]]; then echo "   already extracted: $dest"; return; fi
  mkdir -p "$dest"
  tar -xzf "$tarball" -C "$dest" --strip-components "$strip"
  echo "   extracted to $dest"
}
extract "$IC_DIST/OpenJDK17U-jre_aarch64_mac_hotspot_17.0.21.1_2.tar.gz" "$IC_OPT/jre17" 1
extract "$IC_DIST/OpenJDK11U-jre_aarch64_mac_hotspot_11.0.33.1_1.tar.gz" "$IC_OPT/jre11" 1
extract "$IC_DIST/solr-9.8.1-slim.tgz" "$IC_SOLR_DIR" 1
extract "$IC_DIST/mongodb-macos-arm64-9.0.9.tgz" "$IC_MONGO_DIR" 1

"$IC_JRE17_HOME/bin/java" -version 2>&1 | sed 's/^/   jre17: /'
"$IC_JRE11_HOME/bin/java" -version 2>&1 | sed 's/^/   jre11: /'
"$IC_MONGO_DIR/bin/mongod" --version 2>&1 | sed 's/^/   mongod: /' | head -3
ls "$IC_SOLR_DIR/server/solr/configsets/_default/conf" | sed 's/^/   solr _default conf: /'

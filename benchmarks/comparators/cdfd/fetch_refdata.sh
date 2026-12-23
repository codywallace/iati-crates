#!/bin/bash
# Mirror the small reference inputs that the CDFD flattener / grouper / DB importer
# fetch over HTTP at run time, so that benchmark runs can be pinned and offline.
#
#   usage: fetch_refdata.sh <refdata-dir>
#
# Layout written:  <refdata-dir>/<host>/<url path>      (bytes exactly as served)
#                  <refdata-dir>/MANIFEST.tsv            (url, path, bytes, sha256, last-modified, etag)
#
# Anonymous GETs only; nothing is sent besides the request line and curl's default headers.
set -euo pipefail
REF="${1:?usage: fetch_refdata.sh <refdata-dir>}"
mkdir -p "$REF"

LANGS="en fr es pt"
# Union of codelists requested by:
#   iatiflattener/__init__.py  FlattenIATIData.setup_codelists   (Country Region Sector SectorGroup ReportingOrganisation ReportingOrganisationGroup)
#   iatiflattener/group_data.py GroupFlatIATIData.setup_codelists (+ OrganisationType AidType FinanceType FlowType TransactionType)
#   data-backend iatidatacube/import_codelists.py import_codelists (same union)
CODELISTS="Country Region Sector SectorGroup ReportingOrganisation ReportingOrganisationGroup OrganisationType AidType FinanceType FlowType TransactionType"

URLS=(
  "https://codeforiati.org/imf-exchangerates/imf_exchangerates.csv"
  "https://codeforiati.org/imf-exchangerates/currencies.json"
)
for lang in $LANGS; do
  for cl in $CODELISTS; do
    URLS+=("https://codelists.codeforiati.org/api/json/${lang}/${cl}.json")
  done
done

MANIFEST="$REF/MANIFEST.tsv"
printf 'url\tpath\tbytes\tsha256\thttp_status\tlast_modified\tetag\n' > "$MANIFEST"
for url in "${URLS[@]}"; do
  rel="${url#https://}"
  dest="$REF/$rel"
  mkdir -p "$(dirname "$dest")"
  hdr="$(mktemp "$REF/.hdr.XXXXXX")"
  status=$(curl -sS -L --max-time 300 --retry 2 -D "$hdr" -o "$dest.part" -w '%{http_code}' "$url")
  lm=$(grep -i '^last-modified:' "$hdr" | tail -1 | sed -e 's/^[^:]*: *//' | tr -d '\r')
  et=$(grep -i '^etag:' "$hdr" | tail -1 | sed -e 's/^[^:]*: *//' | tr -d '\r')
  rm -f "$hdr"
  if [ "$status" = "200" ]; then
    mv "$dest.part" "$dest"
    bytes=$(wc -c < "$dest" | tr -d ' ')
    sha=$(shasum -a 256 "$dest" | cut -d' ' -f1)
  else
    # keep the status in the manifest (group_data falls back to 'en' on 404); store no body
    rm -f "$dest.part"
    bytes=0; sha="-"
  fi
  printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\n' "$url" "$rel" "$bytes" "$sha" "$status" "$lm" "$et" >> "$MANIFEST"
  echo "$status $bytes $rel"
done
echo "manifest: $MANIFEST"

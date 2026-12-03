#!/usr/bin/env bash
# Writes the proof that what the package issues is valid, into the directory given: every PDF and
# XML it produces for the conformance cases, e-reporting files and life-cycle statuses, with the
# report of each validator on them. Fails if any validator finds anything.
#
#   .github/validation-reports.sh target/validation
#
# Needs: einvoice-validate (with the fr-ctc rules fetched), Java 21, jars/Saxon-HE-12.10.jar and
# jars/xmlresolver-5.3.3.jar, mustang.jar (Mustang-CLI 2.26.0).
set -euo pipefail

out=${1:?the output directory}
rm -rf "$out"
mkdir -p "$out/documents" "$out/mustang" "$out/official"

cargo run -q --all-features --example demo
cargo run -q --all-features --example conformance
cargo run -q --example reporting

cp target/demo/F-2026-00042.pdf target/conformance/*.pdf "$out/documents/"
mkdir -p "$out/documents/xml" "$out/documents/reports"
cp target/conformance/xml/*.xml "$out/documents/xml/"
cp target/reports/*.xml "$out/documents/reports/"

failed=0

# Mustang: veraPDF (PDF/A-3b), the Factur-X schematron, BR-FR Flux 2. Valid, with no remark.
for pdf in target/demo/F-2026-00042.pdf target/conformance/*.pdf; do
  name=$(basename "$pdf" .pdf)
  java -jar mustang.jar --action validate --source "$pdf" --no-notices > "$out/mustang/$name.xml" 2>/dev/null || true
  if ! grep -q '<summary status="valid"/>' "$out/mustang/$name.xml" \
    || grep -qE '\[ID [A-Za-z0-9_-]+\]|<error' "$out/mustang/$name.xml"; then
    echo "FAIL mustang $name"; failed=1
  fi
done

# The official French rules (FNFE-MPE FR CTC), run by einvoice-validator: no finding at all.
validate() {
  local rules=$1; shift
  einvoice-validate --rules "$rules" --format json "$@" > "$out/official/$rules.json" || true
  python3 .github/official_rules.py "$out/official/$rules.json" > "$out/official/$rules.txt" || failed=1
}
validate fr-ctc-factur-x-en16931 target/demo/F-2026-00042.pdf target/conformance/*.pdf
validate fr-ctc-cii-en16931 target/conformance/xml/*.xml
validate fr-ctc-flux10 target/reports/transactions*.xml target/reports/payments.xml
validate fr-ctc-cdar target/reports/status-*.xml

# Saxon-HE, the engine the French stylesheets are compiled for, must find exactly what
# einvoice-validator finds, on the invoices and on variants broken one rule at a time.
sep=":"
case "${OSTYPE:-}" in msys* | cygwin* | win*) sep=";" ;; esac
python3 .github/differential.py --xml target/conformance/xml --work target/differential \
  --saxon-classpath "jars/Saxon-HE-12.10.jar${sep}jars/xmlresolver-5.3.3.jar" > "$out/differential.txt" || failed=1

pdfs=$(ls "$out/mustang" | wc -l)
{
  echo "# Validation of facturx-laravel-rust $(cargo metadata --no-deps --format-version 1 | python3 -c 'import sys,json; print(json.load(sys.stdin)["packages"][0]["version"])')"
  echo
  echo "Commit $(git rev-parse HEAD), $(date -u +%Y-%m-%d)."
  echo
  echo "| Validator | What | Result |"
  echo "|---|---|---|"
  echo "| Mustang 2.26.0 (veraPDF, Factur-X schematron, BR-FR Flux 2) | $pdfs Factur-X PDF | $(grep -l '<summary status="valid"/>' "$out"/mustang/*.xml | wc -l) valid, no remark |"
  for rules in fr-ctc-factur-x-en16931 fr-ctc-cii-en16931 fr-ctc-flux10 fr-ctc-cdar; do
    echo "| einvoice-validator 0.4.0, $rules | $(grep -c '' "$out/official/$rules.txt") documents | $(grep -c '^ok' "$out/official/$rules.txt") with no finding |"
  done
  echo "| Saxon-HE 12.10 against einvoice-validator | invoices and variants broken one rule at a time | $(tail -1 "$out/differential.txt") |"
  echo
  echo "documents/ holds every file validated; mustang/ and official/ the reports, one per file."
} > "$out/SUMMARY.md"
cat "$out/SUMMARY.md"
exit $failed

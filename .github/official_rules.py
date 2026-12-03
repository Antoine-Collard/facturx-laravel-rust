"""Reads the JSON report of `einvoice-validate` and fails unless every document is valid with
no finding at all, every stylesheet of the French rule set ran, and the rules are the expected
version: an empty or partial run must not pass for a clean one.

    python3 .github/official_rules.py report.json
"""

import json
import sys

VERSION = "1.4.0.04"
STYLESHEETS = {
    "fr-ctc-factur-x-en16931": ["FACTUR-X_EN16931", "BR-FR-Flux2-CII"],
    "fr-ctc-cii-en16931": ["EN16931-CII", "BR-FR-Flux2-CII"],
    "fr-ctc-flux10": ["Flux10"],
    "fr-ctc-cdar": ["BR-FR-CDV-CDAR"],
}

with open(sys.argv[1], encoding="utf-8") as file:
    report = json.load(file)

failed = report["rule_set"]["version"] != VERSION
if failed:
    print(f"FAIL rules {report['rule_set']['version']}, expected {VERSION}")
if not report["documents"]:
    print("FAIL no document was validated")
    failed = True
for document in report["documents"]:
    clean = (
        document["status"] == "valid"
        and sum(document["counts"].values()) == 0
        and document["stylesheets_run"] == STYLESHEETS[document["rule_set"]]
    )
    print(f"{'ok  ' if clean else 'FAIL'} {document['rule_set']} {document['path']}")
    if not clean:
        print(json.dumps(document, indent=2, ensure_ascii=False))
        failed = True
sys.exit(1 if failed else 0)

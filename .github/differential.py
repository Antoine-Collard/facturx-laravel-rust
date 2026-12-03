"""Checks that einvoice-validator runs the official French rules as the reference engine does.

The FNFE-MPE publishes its rules (FR CTC 1.4.0.04) as XSLT stylesheets compiled for Saxon. This
script runs each stylesheet of a rule set with Saxon-HE and with einvoice-validator on the same
documents, then compares the findings one by one: rule id, flag, kind and location. The documents
are the issued invoices of the conformance cases, and variants of some of them broken on purpose,
one French rule at a time, each of which must have a fatal finding.

    python3 .github/differential.py --xml target/conformance/xml --work target/differential \
        --saxon-classpath "Saxon-HE-12.10.jar:xmlresolver-5.3.3.jar" [--einvoice einvoice-validate]
"""

import argparse
import json
import os
import re
import shutil
import subprocess
import sys
import xml.etree.ElementTree as ET

RULE_SETS = ["fr-ctc-cii-en16931", "fr-ctc-factur-x-en16931"]
SVRL = "{http://purl.oclc.org/dsdl/svrl}"

# Each variant breaks one rule: (name, pattern, replacement, how many to replace, 0 for all).
MUTATIONS = [
    ("no-pmd-note", r">PMD<", ">AAI<", 1),
    ("bar-value", r">B2B<", ">B3B<", 1),
    ("year-1999", r'(<ram:IssueDateTime>\s*<udt:DateTimeString format="102">)20', r"\g<1>19", 1),
    ("siren-8-digits", r'schemeID="0002">111111118<', 'schemeID="0002">11111111<', 0),
    ("billing-framework", r"(<ram:BusinessProcessSpecifiedDocumentContextParameter>\s*<ram:ID>)[BSM][124]<", r"\g<1>Z9<", 1),
    ("number-with-spaces", r"F-2026-(\d{5})", r"F 2026 \1", 0),
    ("vat-rate", r"<ram:RateApplicablePercent>20</ram:RateApplicablePercent>", "<ram:RateApplicablePercent>21</ram:RateApplicablePercent>", 0),
    ("duplicate-aab", r"(<ram:IncludedNote>(?:(?!</ram:IncludedNote>).)*?<ram:SubjectCode>AAB</ram:SubjectCode>\s*</ram:IncludedNote>)", r"\1\1", 1),
    ("address-scheme", r'schemeID="0225"', 'schemeID="0088"', 0),
    ("currency", r"<ram:InvoiceCurrencyCode>EUR</ram:InvoiceCurrencyCode>", "<ram:InvoiceCurrencyCode>USD</ram:InvoiceCurrencyCode>", 1),
]
# The cases the variants are made from: a mixed B2B invoice, a deposit and a subscription.
BASES = ["b2b-mixed", "deposit", "subscription-direct-debit"]


def bundle(einvoice, rule_set):
    """The stylesheets of a rule set, as (name, path), from its bundle manifest in the cache."""
    directory = subprocess.run(
        [einvoice, "rules", "path", rule_set], capture_output=True, text=True, check=True
    ).stdout.strip()
    with open(os.path.join(directory, "bundle.toml"), encoding="utf-8") as file:
        manifest = file.read()
    stylesheets = []
    for block in manifest.split("[[stylesheet]]")[1:]:
        name = re.search(r'^name = "([^"]+)"', block, re.M).group(1)
        path = re.search(r'^path = "([^"]+)"', block, re.M).group(1)
        stylesheets.append((name, os.path.join(directory, path)))
    return stylesheets


def make_corpus(xml_dir, corpus):
    """The conformance XML, and the broken variants. Returns the names of the variants."""
    os.makedirs(corpus)
    for name in sorted(os.listdir(xml_dir)):
        shutil.copy(os.path.join(xml_dir, name), corpus)
    variants = []
    for base in BASES:
        with open(os.path.join(xml_dir, f"{base}.xml"), encoding="utf-8") as file:
            text = file.read()
        for mutation, pattern, replacement, count in MUTATIONS:
            broken, made = re.subn(pattern, replacement, text, count=count, flags=re.S)
            if made == 0:
                continue
            name = f"{base}--{mutation}.xml"
            with open(os.path.join(corpus, name), "w", encoding="utf-8") as file:
                file.write(broken)
            variants.append(name)
    return variants


def key(stylesheet, kind, rule, flag, location):
    return (stylesheet, kind, rule or "", flag or "", location)


def saxon_findings(classpath, stylesheets, corpus, work):
    """Runs every stylesheet on the whole corpus with Saxon, in one JVM per stylesheet."""
    findings = {name: [] for name in os.listdir(corpus)}
    for stylesheet, path in stylesheets:
        out = os.path.join(work, f"svrl-{stylesheet}")
        shutil.rmtree(out, ignore_errors=True)
        os.makedirs(out)
        subprocess.run(
            ["java", "-cp", classpath, "net.sf.saxon.Transform", f"-s:{corpus}", f"-xsl:{path}", f"-o:{out}"],
            check=True,
        )
        for name in findings:
            root = ET.parse(os.path.join(out, name)).getroot()
            for kind, tag in [("failed-assert", "failed-assert"), ("successful-report", "successful-report")]:
                for element in root.iter(f"{SVRL}{tag}"):
                    findings[name].append(
                        key(stylesheet, kind, element.get("id"), element.get("flag"), element.get("location"))
                    )
    return findings


def einvoice_findings(einvoice, rule_set, corpus):
    """Validates the whole corpus with einvoice-validator: its findings, and the documents whose
    validation stopped short of a complete report."""
    files = [os.path.join(corpus, name) for name in sorted(os.listdir(corpus))]
    run = subprocess.run(
        [einvoice, "--rules", rule_set, "--format", "json", *files], capture_output=True, text=True
    )
    report = json.loads(run.stdout)
    findings, incomplete, refused = {}, [], set()
    for document in report["documents"]:
        name = os.path.basename(document["path"])
        if document["status"] == "error" or document["counts"]["stylesheet_errors"]:
            incomplete.append(name)
        if document["counts"]["fatal"]:
            refused.add(name)
        findings[name] = [
            key(f["stylesheet"], f["kind"], f["id"], f["flag"], f["location"]) for f in document["findings"]
        ]
    return findings, incomplete, refused


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--xml", required=True)
    parser.add_argument("--work", required=True)
    parser.add_argument("--saxon-classpath", required=True)
    parser.add_argument("--einvoice", default="einvoice-validate")
    args = parser.parse_args()

    shutil.rmtree(args.work, ignore_errors=True)
    corpus = os.path.join(args.work, "corpus")
    variants = make_corpus(args.xml, corpus)
    documents = sorted(os.listdir(corpus))
    if len(variants) < 2 * len(MUTATIONS):
        print(f"FAIL only {len(variants)} broken variants could be made")
        return 1

    failed = False
    compared = 0
    for rule_set in RULE_SETS:
        stylesheets = bundle(args.einvoice, rule_set)
        reference = saxon_findings(args.saxon_classpath, stylesheets, corpus, args.work)
        ours, incomplete, refused = einvoice_findings(args.einvoice, rule_set, corpus)
        for name in documents:
            expected, actual = sorted(reference[name]), sorted(ours.get(name, []))
            if name in incomplete:
                print(f"FAIL {rule_set} {name}: einvoice-validator did not complete its report")
                failed = True
            elif expected != actual:
                print(f"FAIL {rule_set} {name}: the findings differ")
                for finding in sorted(set(expected) - set(actual)):
                    print(f"     only Saxon:  {finding}")
                for finding in sorted(set(actual) - set(expected)):
                    print(f"     only einvoice: {finding}")
                failed = True
            compared += 1
        for name in variants:
            if name not in refused:
                print(f"FAIL {rule_set} {name}: a broken invoice has no fatal finding")
                failed = True
        for name in sorted(set(documents) - set(variants)):
            if name in refused:
                print(f"FAIL {rule_set} {name}: an issued invoice has a fatal finding")
                failed = True
        total = sum(len(findings) for findings in reference.values())
        print(f"{rule_set}: {len(documents)} documents ({len(variants)} broken on purpose), {total} findings by Saxon-HE")
    print(f"{'FAIL' if failed else 'ok'}: {compared} validations compared finding by finding")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())

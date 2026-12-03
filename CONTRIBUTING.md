# Contributing

## Checks

Rust 1.99 or later. Every change passes:

```shell
cargo fmt --check
cargo clippy --all-targets --all-features -- -D warnings
cargo clippy --all-targets --no-default-features -- -D warnings
cargo test --all-features
```

`cargo run --example demo --all-features` writes a sample PDF and PNG to `target/demo`, and
`cargo run --example conformance --all-features` writes one PDF per case to `target/conformance`.
CI validates those PDFs with [Mustang](https://github.com/ZUGFeRD/mustangproject) (veraPDF, the
Factur-X schematron and the French BR-FR rules) and fails on any warning; to run it locally:

```shell
java -jar Mustang-CLI-2.26.0.jar --action validate --source target/conformance/b2b-mixed.pdf --no-notices
```

## Rules of the code

- What a customer, an accountant or an end user reads is in French; the API and the docs are in
  English.
- Every error starts with a stable code (`FX-…`, `FR-…`) and says what to do. A new code goes into
  `docs/errors.md`; `tests/ledger.rs` fails otherwise, and also when an environment variable is
  missing from `docs/setup.md`.
- A legal rule in the code names its source: the EN 16931 rule (`BR-…`), the French rule
  (`BR-FR-…`) or the article of law. No rule from memory.
- Comments say why, never what the code already says.

## Releasing

1. Set the version in `Cargo.toml` and the first line of `docs/llms.txt`, and write its section in
   `CHANGELOG.md` (`## X.Y.Z (date)`, then a one-line summary): the release takes its title and
   notes from there.
2. Merge to `main` once CI is green.
3. Push the tag: `git tag -a vX.Y.Z -m X.Y.Z && git push origin vX.Y.Z`.

`.github/workflows/release.yml` then validates every document the package issues
(`.github/validation-reports.sh`), publishes on crates.io through trusted publishing (environment
`crates-io`, which only `v*` tags may deploy to; no token is stored anywhere), and creates the
GitHub release with the validation reports attached. A failing validator stops it before
anything is published.

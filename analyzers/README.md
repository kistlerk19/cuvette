# Analyzers

Forensic parsers read hostile input, so each one runs as its own container with
no network, a read-only filesystem and one read-only evidence object.

Contract, version `vette.analyzer.v1`:

- The only argument is the path of the evidence object.
- Standard output is JSON lines. Each line has `schema`, `analyzer`,
  `analyzer_version`, `input_sha256` and `finding`.
- `input_sha256` is computed by the analyzer from the bytes it read. The caller
  compares it with the ledger before accepting any finding.
- A nonzero exit means the output is discarded.
- Findings are untrusted text taken from evidence. Escape them on display.

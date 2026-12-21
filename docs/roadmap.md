# Roadmap

What Vette will be able to do, in which order, and which product each idea comes from.
[architecture.md](architecture.md) says how it is built.

## What we take from each product

| Product | Its strength | What Vette takes |
|---|---|---|
| Magnet AXIOM | Computers, phones and cloud accounts in one case | One case for every device, artifacts grouped by meaning, connections between people, files and devices |
| Cyber Triage 4.1 | Tells the examiner where to start | Scores with reasons, related items, one timeline across devices |
| Autopsy 4.23 | Thorough work on a disk image, open source | Deleted and embedded files, hash sets, file rules, filters, portable cases |

We take ideas, not code, rule lists or screens. Cyber Triage and AXIOM are closed
products. Autopsy is Apache 2.0, but it is a Java desktop application.

## Rules for every feature

- **A score is a suggestion.** It always shows its reason. An examiner's decision replaces
  it, needs a justification and records who made it.
- **Nothing is hidden silently.** A filter says how many items it left out. "Nothing
  found", "not checked" and "failed to read" are three different answers.
- **Every finding leads back to its source:** the evidence hash, the path or offset, and
  the tool and version that read it.
- **It works offline.** No file, hash or text leaves the installation.

## Build order

This assumes computers before phones.

### 1. Case administration

Being built: [case-administration.md](case-administration.md).

### 2. Evidence through the browser

- Upload a disk image into a case, using the same `vette-core` path as the CLI.
- Check the hashes recorded when the image was made, including those inside E01 files.
  *Autopsy: Data Source Integrity*

### 3. Open a disk image

- An analyzer runner that checks `input_sha256` and records each run as a custody event.
- Browse files with dfVFS, including deleted files the file system still lists. View them
  as text, hex or image.
- Identify files by content, and flag names that don't match. *Autopsy: Extension Mismatch*
- Unpack archives and documents. Flag encrypted files. *Autopsy: Embedded File Extraction,
  Encryption Detection*
- Set known system files aside using the NIST NSRL list. *Autopsy: Hash Lookup*
- Start with user folders, and save choices as a profile. *Autopsy: Triage*
- Recover files from unallocated space. *Autopsy: PhotoRec Carver*

### 4. What happened on it

- Read registry, event logs, browsers and other traces with Plaso.
- Say what a trace means: Prefetch, audit logs and similar sources all become "this program
  ran", with every source listed. *Cyber Triage: Information Artifacts*
- A timeline that folds repeated activity into one row. The row shows the most serious
  score inside it. *Cyber Triage: Timeline Grouping*
- Search across files and artifacts, with saved keyword lists. *Autopsy: Keyword Search*

### 5. What matters

- Score every item: notable, suspicious, known good or not assessed. The case opens on the
  notable ones. *Cyber Triage: Scoring*
- Score from hash sets, file rules the team writes and shares, YARA, and Sigma rules for
  event logs. *Both*
- When an examiner scores an item, suggest others with the same hash, path or program.
  *Cyber Triage: Related Items*
- Tags, comments and MITRE ATT&CK tactics. *Both*

### 6. Report and share

- A report of tagged items, readable without Vette.
- Export in CASE/UCO for other tools. *Autopsy*
- A portable case: tagged items only, with their custody records, for someone who may not
  see the rest. Unlike Autopsy's, the recipient can check it with `vette verify`.

### 7. Several devices in one case

- One timeline for all devices, and a grid of devices by day that shows where the serious
  activity is and which devices were not read. *Cyber Triage: Incident Timeline, Heatmap*
- Files that appear on more than one device. *Autopsy: Common Properties*

### 8. Phones

- Import phone extractions and read them with iLEAPP and ALEAPP.
- Conversations by account, places on an offline map, and a gallery with filters.
  *Autopsy: Communications, Geolocation, Discovery*

### 9. Memory and collected files

- Memory images.
- Output from collection tools such as KAPE. *Cyber Triage*

### 10. Connections

- Link people, accounts, files and devices within a case. *AXIOM: Connections*
- Recognise items and online identities from earlier cases. *Autopsy: Central Repository,
  Personas. Cyber Triage: Previous Incidents.* This needs the first decision below.

### 11. Written summaries

- Summaries of a device or case from a model the agency runs itself, off by default.
- Every time and path in the text is checked against the evidence, and mismatches are
  marked. *Cyber Triage: Embedded Prompts*

## Before real evidence

Steps 2 to 6 can be built and tested with synthetic images. None of them may hold real
evidence until these are done:

1. Signed ledger checkpoints, with keys in an HSM and copies on a separate system.
2. Encryption at rest, and a record of who viewed or exported what.
3. Known results: each analyzer is tested against images whose contents are documented.
4. Offline release: signed artifacts, SBOM, vendored dependencies.

## Left out

| Feature | Why |
|---|---|
| Collecting from live computers *(Cyber Triage Collector, Autopsy's live triage drive)* | Vette starts from evidence already acquired. See Scope in [architecture.md](architecture.md) |
| Online malware scanning *(Cyber Triage)* | It sends hashes or files to a third party. Local hash sets and YARA do part of the job |
| Importing from endpoint security products *(Cyber Triage Enterprise)* | It needs a live connection to another organisation's systems. An exported file could be imported later |
| Unlocking phones | AXIOM depends on Graykey, a separate product, for this |

## Decisions needed

- **Recognising items across cases.** Members of one case can't see another, or know that
  it exists. "Seen before" breaks that rule. One way through: the lead chooses which
  items to share, and others learn only that there is a match and whom to ask.
- **Licences.** Before any of these ships with Vette:

| Component | Licence | Consequence |
|---|---|---|
| dfVFS, Plaso | Apache 2.0 | Fine |
| iLEAPP, ALEAPP | MIT | Fine |
| YARA-X | BSD 3-Clause | Fine, and written in Rust |
| Sigma rules | Detection Rule License 1.1 | Fine, but every match must show the author of its rule |
| The Sleuth Kit | Mostly CPL 1.0 and IBM PL 1.0, some tools GPL | Legal review; check which parts dfVFS brings in |
| PhotoRec | GPL 2.0 | Legal review; keep it a separate program |
| Hayabusa | RPL 1.5, reciprocal | Legal review first. Alternative: run Sigma rules ourselves |
| Volatility 3 | Its own licence | Legal review first |
| MemProcFS | AGPL 3.0 | Legal review first |

## Sources

Read on 21 December 2026: the [Cyber Triage guide](https://docs.cybertriage.com/en/latest/)
and [release history](https://docs.cybertriage.com/en/latest/chapters/history/index.html),
the [Autopsy 4.23 guide](https://sleuthkit.org/autopsy/docs/user-docs/4.23.0/), and the
licence files in each project's repository.

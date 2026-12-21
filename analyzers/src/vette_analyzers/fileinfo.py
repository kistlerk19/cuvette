"""Identify a file by its leading bytes and measure its entropy.

Reference implementation of the analyzer contract in analyzers/README.md.
"""

import hashlib
import json
import math
import sys
from collections import Counter
from pathlib import Path

NAME = "fileinfo"
VERSION = "0.1.0"
CHUNK = 1024 * 1024

SIGNATURES = [
    (0, b"EVF\x09\x0d\x0a\xff\x00", "ewf-e01"),
    (0, b"SQLite format 3\x00", "sqlite"),
    (0, b"\x7fELF", "elf"),
    (0, b"MZ", "dos-pe"),
    (0, b"%PDF-", "pdf"),
    (0, b"PK\x03\x04", "zip"),
    (0, b"\xff\xd8\xff", "jpeg"),
    (0, b"\x89PNG\r\n\x1a\n", "png"),
    (0, b"regf", "windows-registry-hive"),
    (0, b"ElfFile\x00", "windows-evtx"),
    (3, b"NTFS    ", "ntfs-volume"),
    (510, b"\x55\xaa", "boot-sector"),
]


def identify(head: bytes) -> str | None:
    for offset, magic, name in SIGNATURES:
        if head[offset : offset + len(magic)] == magic:
            return name
    return None


def entropy(counts: Counter[int], size: int) -> float:
    """Shannon entropy in bits per byte. Near 8 suggests encryption or compression."""
    if size == 0:
        return 0.0
    return -sum(n / size * math.log2(n / size) for n in counts.values()) + 0.0


def analyze(path: Path) -> dict:
    digest = hashlib.sha256()
    counts: Counter[int] = Counter()
    size = 0
    head = b""
    with path.open("rb") as evidence:
        while chunk := evidence.read(CHUNK):
            head = head or chunk[:512]
            digest.update(chunk)
            counts.update(chunk)
            size += len(chunk)
    return {
        "schema": "vette.analyzer.v1",
        "analyzer": NAME,
        "analyzer_version": VERSION,
        "input_sha256": digest.hexdigest(),
        "finding": {
            "type": "file_identity",
            "format": identify(head),
            "size": size,
            "entropy": round(entropy(counts, size), 4),
        },
    }


def main() -> int:
    if len(sys.argv) != 2:
        print(f"usage: {NAME} EVIDENCE", file=sys.stderr)
        return 2
    print(json.dumps(analyze(Path(sys.argv[1]))))
    return 0


if __name__ == "__main__":
    sys.exit(main())

import json
import subprocess
import sys

import pytest

from vette_analyzers import fileinfo


@pytest.mark.parametrize(
    ("content", "expected"),
    [
        (b"SQLite format 3\x00rest", "sqlite"),
        (b"\xebR\x90NTFS    " + bytes(501), "ntfs-volume"),
        (bytes(510) + b"\x55\xaa", "boot-sector"),
        (b"plain text", None),
        (b"", None),
    ],
)
def test_identifies_format(tmp_path, content, expected):
    path = tmp_path / "evidence"
    path.write_bytes(content)
    assert fileinfo.analyze(path)["finding"]["format"] == expected


def test_entropy_bounds(tmp_path):
    path = tmp_path / "evidence"
    path.write_bytes(bytes(4096))
    assert fileinfo.analyze(path)["finding"]["entropy"] == 0
    path.write_bytes(bytes(range(256)) * 16)
    assert fileinfo.analyze(path)["finding"]["entropy"] == 8


def test_runs_isolated_and_prints_one_json_line(tmp_path):
    path = tmp_path / "evidence"
    path.write_bytes(b"abc")
    command = [sys.executable, "-I", fileinfo.__file__, str(path)]
    output = subprocess.run(command, capture_output=True, check=True, text=True).stdout
    assert output.count("\n") == 1
    assert json.loads(output)["input_sha256"].startswith("ba7816bf")

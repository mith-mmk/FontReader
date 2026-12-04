"""Validate Cargo.toml, git tag/SHA, and extract the CHANGELOG.md section for GitHub Releases."""

import argparse
from pathlib import Path
import re
import subprocess
import sys
import tomllib

SEMVER_RE = re.compile(r"[0-9]+\.[0-9]+\.[0-9]+(?:-[0-9A-Za-z.-]+)?")


def extract_changelog_section(changelog: str, version: str) -> str:
    pattern = re.compile(
        rf"^(## {re.escape(version)}(?: - [0-9]{{4}}-[0-9]{{2}}-[0-9]{{2}})?\r?\n.*?)(?=^## |\Z)",
        re.MULTILINE | re.DOTALL,
    )
    matches = pattern.findall(changelog)
    if len(matches) != 1:
        raise ValueError(f"Expected exactly one CHANGELOG.md section for {version}, found {len(matches)}")
    section = matches[0].strip()
    if re.search(r"\b(TODO|TBD|PLACEHOLDER)\b", section, re.IGNORECASE):
        raise ValueError("Release notes contain an unfinished placeholder")
    if len(section.splitlines()) < 2:
        raise ValueError(f"CHANGELOG.md section for {version} is empty")
    return section + "\n"


def prepare(root: Path, tag: str | None = None, expected_sha: str | None = None) -> str:
    cargo_toml = tomllib.loads((root / "Cargo.toml").read_text(encoding="utf-8"))
    version = cargo_toml["package"]["version"]
    if not SEMVER_RE.fullmatch(version):
        raise ValueError(f"Unsupported Cargo version format: {version!r}")
    if tag is not None:
        if not tag.startswith("v") or tag != f"v{version}":
            raise ValueError(f"Tag {tag!r} must match Cargo version v{version}")
    if expected_sha is not None:
        if tag is None or not re.fullmatch(r"[0-9a-f]{40}", expected_sha):
            raise ValueError("An exact 40-char commit SHA and tag are required")
        for ref in ("HEAD", f"refs/tags/{tag}^{{commit}}"):
            actual = subprocess.check_output(
                ["git", "rev-parse", "--verify", ref], cwd=root, text=True
            ).strip()
            if actual != expected_sha:
                raise ValueError(f"{ref} ({actual}) does not match expected SHA {expected_sha}")
    changelog = (root / "CHANGELOG.md").read_text(encoding="utf-8")
    return extract_changelog_section(changelog, version)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", type=Path, default=Path(__file__).resolve().parents[2])
    parser.add_argument("--tag")
    parser.add_argument("--expected-sha")
    parser.add_argument("--output", type=Path)
    args = parser.parse_args()
    try:
        body = prepare(args.root, args.tag, args.expected_sha)
        if args.output:
            args.output.write_text(body, encoding="utf-8", newline="\n")
        else:
            sys.stdout.write(body)
    except (ValueError, OSError, KeyError, subprocess.CalledProcessError) as exc:
        parser.exit(1, f"Release notes validation failed: {exc}\n")


if __name__ == "__main__":
    main()

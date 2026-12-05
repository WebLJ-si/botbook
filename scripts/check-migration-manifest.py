#!/usr/bin/env python3
"""Read-only migration inventory and proposed ordered-manifest consistency checker."""

from __future__ import annotations

import argparse
import hashlib
import itertools
import json
import re
import sys
from collections import defaultdict
from dataclasses import dataclass
from pathlib import Path, PureWindowsPath
from tempfile import TemporaryDirectory
from typing import Any

MAX_MANIFEST_BYTES = 1024 * 1024
MAX_MIGRATION_BYTES = 1024 * 1024
MAX_INVENTORY_FILES = 4000
MAX_DIRECTORY_ENTRIES = 4000
MAX_DIAGNOSTICS = 40
VERSIONED_SQL = re.compile(r"^(\d+)-.+\.sql$")
PRAGMA_VERSION = re.compile(r"PRAGMA\s+user_version\s*=\s*(\d+)\s*;", re.IGNORECASE)


@dataclass(frozen=True)
class Migration:
    checkout: str
    relative_path: str
    filename: str
    version: int
    pragma_version: int | None
    digest: str


@dataclass(frozen=True)
class Finding:
    fatal: bool
    text: str


def bounded_text(value: object, limit: int = 220) -> str:
    text = str(value).replace("\n", " ").replace("\r", " ")
    return text if len(text) <= limit else text[: limit - 3] + "..."


def scan_checkouts(checkouts: dict[str, Path]) -> tuple[list[Migration], list[Finding]]:
    migrations: list[Migration] = []
    findings: list[Finding] = []
    for label, supplied_root in checkouts.items():
        root = supplied_root.resolve()
        migration_dir = root / "crates/store/migrations"
        if not root.is_dir() or not migration_dir.is_dir():
            findings.append(Finding(True, f"checkout {label}: missing repository or crates/store/migrations"))
            continue
        try:
            migration_dir = migration_dir.resolve(strict=True)
            migration_dir.relative_to(root)
        except (OSError, ValueError):
            findings.append(Finding(True, f"checkout {label}: migrations directory resolves outside the checkout"))
            continue
        try:
            paths = list(itertools.islice(migration_dir.iterdir(), MAX_DIRECTORY_ENTRIES + 1))
        except OSError:
            findings.append(Finding(True, f"checkout {label}: migration directory cannot be read"))
            continue
        if len(paths) > MAX_DIRECTORY_ENTRIES:
            findings.append(Finding(True, f"{label}: migration directory exceeds {MAX_DIRECTORY_ENTRIES} entries"))
            paths = paths[:MAX_DIRECTORY_ENTRIES]
        for path in paths:
            match = VERSIONED_SQL.match(path.name)
            if not match:
                if path.name != "001.sql" and path.suffix.lower() == ".sql" and re.match(r"^\d", path.name):
                    findings.append(Finding(True, f"{label}/{path.name}: malformed numeric migration filename"))
                continue
            if path.is_symlink():
                findings.append(Finding(True, f"{label}/{path.name}: migration symlinks are not followed"))
                continue
            if not path.is_file():
                continue
            if len(migrations) >= MAX_INVENTORY_FILES:
                findings.append(Finding(True, f"inventory exceeds {MAX_INVENTORY_FILES} versioned migrations"))
                return migrations, findings
            try:
                with path.open("rb") as stream:
                    content = stream.read(MAX_MIGRATION_BYTES + 1)
                if len(content) > MAX_MIGRATION_BYTES:
                    findings.append(Finding(True, f"{label}/{path.name}: exceeds {MAX_MIGRATION_BYTES} bytes"))
                    continue
            except OSError:
                findings.append(Finding(True, f"{label}/{path.name}: cannot be read"))
                continue
            versions = [int(value) for value in PRAGMA_VERSION.findall(content.decode("utf-8", errors="replace"))]
            pragma = versions[0] if len(versions) == 1 else None
            migrations.append(
                Migration(
                    checkout=label,
                    relative_path=path.relative_to(root).as_posix(),
                    filename=path.name,
                    version=int(match.group(1)),
                    pragma_version=pragma,
                    digest=hashlib.sha256(content).hexdigest(),
                )
            )
            if pragma is None:
                findings.append(Finding(True, f"{label}/{path.name}: expected exactly one PRAGMA user_version"))
            elif pragma != int(match.group(1)):
                findings.append(
                    Finding(
                        True,
                        f"{label}/{path.name}: filename version {int(match.group(1))} != PRAGMA {pragma}",
                    )
                )
    return migrations, findings


def validate_manifest(
    inventory: list[Migration], manifest: dict[str, Any], checkout_labels: set[str]
) -> list[Finding]:
    findings: list[Finding] = []
    unknown_top_level = set(manifest) - {"base_version", "migrations"}
    if unknown_top_level:
        fields = ", ".join(sorted(unknown_top_level)[:4])
        findings.append(Finding(True, f"manifest has unknown top-level fields: {fields}"))
    base = manifest.get("base_version")
    entries = manifest.get("migrations")
    if not isinstance(base, int) or isinstance(base, bool) or base < 0:
        return [Finding(True, "manifest base_version must be a non-negative integer")]
    if not isinstance(entries, list) or not entries:
        return [Finding(True, "manifest migrations must be a non-empty ordered list")]

    lookup = {(item.checkout, item.relative_path): item for item in inventory}
    seen_versions: set[int] = set()
    expected = base + 1
    for position, entry in enumerate(entries, start=1):
        if not isinstance(entry, dict):
            findings.append(Finding(True, f"manifest item {position}: expected an object"))
            continue
        unknown_fields = set(entry) - {"version", "checkout", "file"}
        if unknown_fields:
            fields = ", ".join(sorted(unknown_fields)[:4])
            findings.append(Finding(True, f"manifest item {position}: unknown fields: {fields}"))
        version = entry.get("version")
        label = entry.get("checkout")
        relative_path = entry.get("file")
        if not isinstance(version, int) or isinstance(version, bool):
            findings.append(Finding(True, f"manifest item {position}: version must be an integer"))
            continue
        if not isinstance(label, str) or label not in checkout_labels:
            findings.append(Finding(True, f"manifest item {position}: checkout is not in the explicit checkout list"))
            continue
        if not isinstance(relative_path, str):
            findings.append(Finding(True, f"manifest item {position}: file must be a relative path inside its checkout"))
            continue
        local_path = Path(relative_path)
        windows_path = PureWindowsPath(relative_path)
        if (
            local_path.is_absolute()
            or windows_path.is_absolute()
            or windows_path.drive
            or ".." in local_path.parts
            or ".." in windows_path.parts
        ):
            findings.append(Finding(True, f"manifest item {position}: file must be a relative path inside its checkout"))
            continue
        if version in seen_versions:
            findings.append(Finding(True, f"manifest has duplicate proposed version {version}"))
        seen_versions.add(version)
        if version != expected:
            findings.append(Finding(True, f"manifest item {position}: expected contiguous version {expected}, got {version}"))
        expected = version + 1
        migration = lookup.get((label, Path(relative_path).as_posix()))
        if migration is None:
            findings.append(Finding(True, f"manifest item {position}: {label}/{bounded_text(relative_path)} is not an inventoried migration"))
            continue
        if migration.version != version:
            findings.append(Finding(True, f"manifest item {position}: proposed version {version} != filename prefix {migration.version}"))
        if migration.pragma_version != version:
            findings.append(Finding(True, f"manifest item {position}: proposed version {version} != SQL PRAGMA {migration.pragma_version}"))
    omitted = sorted({item.version for item in inventory if item.version > base} - seen_versions)
    if omitted:
        listed = ", ".join(map(str, omitted))
        findings.append(Finding(True, f"manifest omits inventoried versions above base {base}: {listed}"))
    return findings


def analyze(inventory: list[Migration], manifest: dict[str, Any], checkout_labels: set[str]) -> list[Finding]:
    base = manifest.get("base_version")
    findings: list[Finding] = []
    by_version: dict[int, list[Migration]] = defaultdict(list)
    for migration in inventory:
        by_version[migration.version].append(migration)
    for version, group in sorted(by_version.items()):
        identities = {(item.filename, item.digest, item.pragma_version) for item in group}
        if len(identities) > 1:
            locations = ", ".join(f"{item.checkout}/{item.filename}" for item in group[:4])
            if len(group) > 4:
                locations += f", +{len(group) - 4} more"
            if isinstance(base, int) and not isinstance(base, bool) and version <= base:
                findings.append(Finding(False, f"historical divergent prefix {version} at/below base {base}: {locations}"))
            else:
                findings.append(Finding(True, f"duplicate conflicting migration prefix {version}: {locations}"))
    findings.extend(validate_manifest(inventory, manifest, checkout_labels))
    return findings


def parse_manifest_bytes(raw: bytes) -> dict[str, Any]:
    if len(raw) > MAX_MANIFEST_BYTES:
        raise ValueError(f"manifest exceeds {MAX_MANIFEST_BYTES} bytes")
    value = json.loads(raw.decode("utf-8"))
    if not isinstance(value, dict):
        raise ValueError("manifest root must be a JSON object")
    return value


def load_manifest(path: Path) -> dict[str, Any]:
    with path.open("rb") as stream:
        raw = stream.read(MAX_MANIFEST_BYTES + 1)
    return parse_manifest_bytes(raw)


def diagnostic_lines(findings: list[Finding]) -> list[str]:
    lines = [
        f"{'ERROR' if item.fatal else 'WARN'}: {bounded_text(item.text)}"
        for item in findings[:MAX_DIAGNOSTICS]
    ]
    if len(findings) > MAX_DIAGNOSTICS:
        lines.append(f"WARN: omitted {len(findings) - MAX_DIAGNOSTICS} additional findings")
    return lines


def self_test() -> None:
    def item(checkout: str, version: int, name: str, digest: str) -> Migration:
        return Migration(checkout, f"crates/store/migrations/{name}", name, version, version, digest)

    good_inventory = [
        item("base", 40, "040-schedule.sql", "same"),
        item("schedule", 40, "040-schedule.sql", "same"),
        item("schedule", 41, "041-webhook.sql", "hook"),
        item("schedule", 42, "042-mail.sql", "mail"),
    ]
    good_manifest = {
        "base_version": 39,
        "migrations": [
            {"version": 40, "checkout": "schedule", "file": "crates/store/migrations/040-schedule.sql"},
            {"version": 41, "checkout": "schedule", "file": "crates/store/migrations/041-webhook.sql"},
            {"version": 42, "checkout": "schedule", "file": "crates/store/migrations/042-mail.sql"},
        ],
    }
    labels = {"base", "schedule"}
    if any(finding.fatal for finding in analyze(good_inventory, good_manifest, labels)):
        raise SystemExit("synthetic valid ordered manifest was rejected")

    short_manifest = {**good_manifest, "migrations": good_manifest["migrations"][:1]}
    if not any("omits inventoried versions above base 39: 41, 42" in f.text and f.fatal for f in analyze(good_inventory, short_manifest, labels)):
        raise SystemExit("manifest omitting inventoried migrations was accepted")

    conflict = good_inventory + [item("node", 40, "040-node-pin.sql", "different")]
    if not any("duplicate conflicting migration prefix 40" in f.text and f.fatal for f in analyze(conflict, good_manifest, labels | {"node"})):
        raise SystemExit("synthetic duplicate migration prefix was not detected")
    many_conflicts = conflict + [item("mailbox", 40, "040-mailbox.sql", "mail"), item("desktop", 40, "040-desktop.sql", "desktop")]
    if not any("+1 more" in f.text for f in analyze(many_conflicts, good_manifest, labels | {"node", "mailbox", "desktop"})):
        raise SystemExit("duplicate-prefix summary omitted bounded additional locations")

    pragma_mismatch = [item("candidate", 40, "040-schedule.sql", "hash")]
    pragma_mismatch[0] = Migration("candidate", pragma_mismatch[0].relative_path, "040-schedule.sql", 40, 41, "hash")
    mismatch_manifest = {"base_version": 39, "migrations": [{"version": 40, "checkout": "candidate", "file": "crates/store/migrations/040-schedule.sql"}]}
    if not any("SQL PRAGMA 41" in f.text and f.fatal for f in analyze(pragma_mismatch, mismatch_manifest, {"candidate"})):
        raise SystemExit("synthetic PRAGMA mismatch was not detected")

    gap_manifest = {"base_version": 39, "migrations": [{"version": 40, "checkout": "schedule", "file": "crates/store/migrations/040-schedule.sql"}, {"version": 42, "checkout": "schedule", "file": "crates/store/migrations/042-mail.sql"}]}
    if not any("expected contiguous version 41" in f.text and f.fatal for f in analyze(good_inventory, gap_manifest, labels)):
        raise SystemExit("synthetic manifest gap was not detected")

    try:
        parse_manifest_bytes(b" " * (MAX_MANIFEST_BYTES + 1))
    except ValueError as error:
        if "exceeds" not in str(error):
            raise SystemExit("oversized manifest returned an unexpected error")
    else:
        raise SystemExit("oversized manifest was accepted")

    if not any("unknown top-level fields" in f.text for f in validate_manifest(good_inventory, {**good_manifest, "future": True}, labels)):
        raise SystemExit("unknown manifest field was accepted")
    entry_with_unknown = {**good_manifest, "migrations": [{**good_manifest["migrations"][0], "digest": "untrusted"}]}
    if not any("unknown fields" in f.text for f in validate_manifest(good_inventory, entry_with_unknown, labels)):
        raise SystemExit("unknown migration-entry field was accepted")

    for unsafe_path in ("../outside.sql", "/outside.sql", r"..\outside.sql", r"C:\outside.sql"):
        unsafe_manifest = {"base_version": 39, "migrations": [{"version": 40, "checkout": "schedule", "file": unsafe_path}]}
        if not any("relative path inside" in f.text for f in validate_manifest(good_inventory, unsafe_manifest, labels)):
            raise SystemExit(f"unsafe manifest path was accepted: {unsafe_path}")

    try:
        parse_checkouts(["same=/first", "same=/second"])
    except ValueError:
        pass
    else:
        raise SystemExit("duplicate checkout label was accepted")
    try:
        parse_checkouts(["one=/same/path", "two=/same/./path"])
    except ValueError:
        pass
    else:
        raise SystemExit("duplicate checkout path under different labels was accepted")

    if bounded_text("x" * 500, 40) != "x" * 37 + "...":
        raise SystemExit("diagnostic text was not truncated")
    if len(diagnostic_lines([Finding(True, "failure")] * (MAX_DIAGNOSTICS + 5))) != MAX_DIAGNOSTICS + 1:
        raise SystemExit("diagnostic list was not count-bounded")

    with TemporaryDirectory(prefix="migration-manifest-self-test-") as temporary:
        root = Path(temporary)
        migration_dir = root / "crates/store/migrations"
        migration_dir.mkdir(parents=True)
        (migration_dir / "001.sql").write_text("PRAGMA user_version = 1;\n", encoding="utf-8")
        (migration_dir / "040-valid.sql").write_text("PRAGMA user_version = 40;\n", encoding="utf-8")
        (migration_dir / "041-bad-pragma.sql").write_text(
            "PRAGMA user_version = 41;\nPRAGMA user_version = 41;\n", encoding="utf-8"
        )
        (migration_dir / "042.sql").write_text("PRAGMA user_version = 42;\n", encoding="utf-8")
        (migration_dir / "044-malformed-pragma.sql").write_text("PRAGMA user_version = invalid;\n", encoding="utf-8")
        outside = root / "outside.sql"
        outside.write_text("PRAGMA user_version = 43;\n", encoding="utf-8")
        (migration_dir / "043-linked.sql").symlink_to(outside)
        _, scan_findings = scan_checkouts({"fixture": root})
        expected_failures = (
            "expected exactly one PRAGMA user_version",
            "malformed numeric migration filename",
            "migration symlinks are not followed",
        )
        for expected_failure in expected_failures:
            if not any(expected_failure in finding.text for finding in scan_findings):
                raise SystemExit(f"synthetic checkout scan missed: {expected_failure}")

    print("PASS: synthetic ordering/collision, bounds, strict fields/paths, symlink, filename/PRAGMA and diagnostic fixtures.")


def parse_checkouts(raw: list[str]) -> dict[str, Path]:
    checkouts: dict[str, Path] = {}
    seen_paths: set[Path] = set()
    for value in raw:
        if "=" not in value:
            raise ValueError("each --checkout must be LABEL=PATH")
        label, path = value.split("=", 1)
        if not re.fullmatch(r"[A-Za-z0-9._-]{1,48}", label) or label in checkouts:
            raise ValueError("checkout labels must be unique and use 1–48 safe ASCII characters")
        resolved_path = Path(path).resolve()
        if resolved_path in seen_paths:
            raise ValueError("checkout paths must be unique")
        seen_paths.add(resolved_path)
        checkouts[label] = resolved_path
    return checkouts


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--checkout", action="append", default=[], metavar="LABEL=PATH", help="explicit checkout to inspect; repeat as needed")
    parser.add_argument("--manifest", type=Path, help="proposed JSON migration order; schema shown in docs/spikes/migration-manifest-checker.md")
    parser.add_argument("--self-test", action="store_true", help="run synthetic collision/order/PRAGMA/gap fixtures only")
    args = parser.parse_args()
    if args.self_test:
        self_test()
        return 0
    if not args.checkout or args.manifest is None:
        parser.error("normal mode requires at least one --checkout LABEL=PATH and --manifest")
    try:
        checkouts = parse_checkouts(args.checkout)
        manifest = load_manifest(args.manifest)
    except (OSError, ValueError, json.JSONDecodeError) as error:
        print(f"invalid migration-check input: {bounded_text(error)}", file=sys.stderr)
        return 2
    inventory, findings = scan_checkouts(checkouts)
    findings.extend(analyze(inventory, manifest, set(checkouts)))
    fatal_count = sum(finding.fatal for finding in findings)
    warnings = len(findings) - fatal_count
    for line in diagnostic_lines(findings):
        print(line)
    if fatal_count:
        print(f"FAIL: {fatal_count} blocking findings; {warnings} historical warnings.")
        return 1
    print(f"PASS: proposed manifest agrees; {warnings} historical divergent prefix warning(s).")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

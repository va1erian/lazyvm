"""Enforce the mechanical parts of the shared agent rules (AGENTS.md).

* Every AGENTS.md / CLAUDE.md in the tree carries the shared rules block, and
  each copy is identical to the master in the root AGENTS.md. With
  `--lazyos <checkout>`, LazyOS's docs/agents/lazyvm.md is compared as well.
* No tracked .rs, .py or .java file is over 500 lines.
* Every `unsafe` block, fn or impl in Rust has a `// SAFETY:` comment within
  the three lines above it.
* No public or default member of `lazy.msg`, or of a class `midlc --java`
  generated other than a codec, names a `lazy.internal` type (docs/msg.md
  section 3): authors see plain types only.

    python tools/check_rules.py [--lazyos ../lazyos] [--sync]

`--sync` rewrites every copy from the master before checking.
"""

from __future__ import annotations

import argparse
import re
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from common import ROOT  # noqa: E402

BEGIN = "<!-- lazyvm-rules:begin -->"
END = "<!-- lazyvm-rules:end -->"
MAX_LINES = 500
UNSAFE = re.compile(r"\bunsafe\s*(\{|fn\b|impl\b|extern\b)")


def rules_block(path: Path) -> str | None:
    """The shared block of an agent file, markers included, or None."""
    text = path.read_text(encoding="utf-8").replace("\r\n", "\n")
    start, end = text.find(BEGIN), text.find(END)
    if start < 0 or end < start:
        return None
    return text[start:end + len(END)]


def tracked_files() -> list[Path]:
    """Tracked and untracked-but-not-ignored files, as git sees them."""
    out = subprocess.run(["git", "ls-files", "-z", "--cached", "--others", "--exclude-standard"],
                         cwd=ROOT, capture_output=True, check=True).stdout.decode()
    return [ROOT / p for p in out.split("\0") if p and (ROOT / p).is_file()]


def check_blocks(files: list[Path], lazyos: Path | None) -> list[str]:
    master = rules_block(ROOT / "AGENTS.md")
    if master is None:
        return ["AGENTS.md: the shared rules block is missing"]
    copies = [f for f in files if f.name in ("AGENTS.md", "CLAUDE.md")]
    if lazyos is not None:
        copies.append(lazyos / "docs" / "agents" / "lazyvm.md")
    errors = []
    for path in copies:
        if not path.is_file():
            errors.append(f"{path}: missing")
            continue
        block = rules_block(path)
        if block is None:
            errors.append(f"{path}: the shared rules block is missing")
        elif block != master:
            errors.append(f"{path}: the shared rules block differs from AGENTS.md")
    return errors


def sync_blocks(files: list[Path], lazyos: Path | None) -> None:
    """Overwrite each copy's block with the master's."""
    master = rules_block(ROOT / "AGENTS.md")
    copies = [f for f in files if f.name in ("AGENTS.md", "CLAUDE.md")]
    if lazyos is not None:
        copies.append(lazyos / "docs" / "agents" / "lazyvm.md")
    for path in copies:
        block = rules_block(path) if path.is_file() else None
        if master is not None and block is not None and block != master:
            text = path.read_text(encoding="utf-8").replace("\r\n", "\n")
            path.write_text(text.replace(block, master), encoding="utf-8", newline="\n")
            print(f"synced {path}")


def check_lengths(files: list[Path]) -> list[str]:
    errors = []
    for path in files:
        if path.suffix in (".rs", ".py", ".java"):
            count = len(path.read_text(encoding="utf-8", errors="replace").splitlines())
            if count > MAX_LINES:
                errors.append(f"{path.relative_to(ROOT)}: {count} lines (limit {MAX_LINES})")
    return errors


def check_safety(files: list[Path]) -> list[str]:
    errors = []
    for path in files:
        if path.suffix != ".rs":
            continue
        lines = path.read_text(encoding="utf-8").splitlines()
        for i, line in enumerate(lines):
            code = line.split("//", 1)[0]
            if UNSAFE.search(code) and "unsafe_code" not in code:
                window = lines[max(0, i - 3):i + 1]
                if not any("SAFETY:" in w for w in window):
                    errors.append(f"{path.relative_to(ROOT)}:{i + 1}: unsafe without // SAFETY:")
    return errors


# What authors see of Messenger: the API, and the generated classes but their codecs; and
# `lazy.os`, which must not show the generated Messenger types either (the owner's rule,
# 2026-12-09: no messenger object reaches a program through it).
AUTHOR_FACING = ("java/lazyrt/src/lazy/msg/", "tests/msg/gen/", "java/lazyapi/src/lazy/os/")
MEMBER = re.compile(r"^\s*(public|protected|default)\s")
INTERNAL = ROOT / "java" / "lazyrt" / "src"
# Each hidden package root, with the sources its wildcard imports expand from.
RUNTIME = {"lazy.internal": INTERNAL}
MESSENGER = {**RUNTIME, "os.lazy": ROOT / "tests" / "msg" / "gen"}


def hidden_names(text: str, local: set[str], roots: dict[str, Path]) -> set[str]:
    """The simple names a file imports from the packages under `roots`, wildcards expanded. A
    type of the file's own package (`local`) shadows a wildcard import (JLS 6.4.1)."""
    prefixes = "|".join(re.escape(p) for p in roots)
    names = set()
    for line in text.splitlines():
        m = re.match(r"^import\s+((" + prefixes + r")\.[\w.]+?)(\.\*)?;", line)
        if m and m.group(3):
            source = roots[m.group(2)] / m.group(1).replace(".", "/")
            names |= {f.stem for f in source.glob("*.java")} - local
        elif m:
            names.add(m.group(1).rsplit(".", 1)[1])
    return names


def leaks(path: Path, roots: dict[str, Path] = RUNTIME) -> list[int]:
    """The lines (from 1) of the Java source `path` whose author-facing signature names a type
    of a package under `roots`, by its qualified or its imported simple name."""
    text = path.read_text(encoding="utf-8")
    local = {p.stem for p in path.parent.glob("*.java")}
    qualified = "|".join(re.escape(p) for p in roots)
    simple = "|".join(sorted(hidden_names(text, local, roots)) or ["$^"])
    hidden = re.compile(r"\b(" + qualified + r")\b|\b(" + simple + r")\b")
    lines = text.splitlines()
    found = []
    # One entry per open brace: whether it opened a public interface's body, where a member
    # needs no modifier to be public (JLS 9.4).
    blocks: list[bool] = []
    for i, line in enumerate(lines):
        code = line.strip()
        if code.startswith(("*", "/*", "//")):
            continue
        in_interface = bool(blocks) and blocks[-1]
        bare = in_interface and code and not code.startswith(("@", "}", "return", "static {"))
        override = i > 0 and lines[i - 1].strip() == "@Override"
        if (MEMBER.match(line) or bare) and not override:
            # The signature: what precedes the body or the initialiser, over as many lines as
            # its parentheses take. An override's is its supertype's, checked where declared.
            signature, j = line, i
            while signature.count("(") > signature.count(")") and j + 1 < len(lines):
                j += 1
                signature += " " + lines[j]
            if hidden.search(re.split(r"[{=]", signature, maxsplit=1)[0]):
                found.append(i + 1)
        head = line.split("{", 1)[0]
        for _ in range(line.count("{")):
            blocks.append(bool(re.search(r"\binterface\b", head)) and ("public" in head or in_interface))
            head = ""
        for _ in range(line.count("}")):
            if blocks:
                blocks.pop()
    return found


def check_author_facing(files: list[Path]) -> list[str]:
    errors = []
    for path in files:
        rel = path.relative_to(ROOT).as_posix()
        if path.suffix != ".java" or not rel.startswith(AUTHOR_FACING) or path.stem.endswith("Codec"):
            continue
        roots = MESSENGER if rel.startswith("java/lazyapi/") else RUNTIME
        for line in leaks(path, roots):
            errors.append(f"{rel}:{line}: an author-facing signature names a {' or '.join(roots)} type")
    return errors


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--lazyos", type=Path, help="a LazyOS checkout to compare too")
    parser.add_argument("--sync", action="store_true", help="copy the master block first")
    args = parser.parse_args()
    files = tracked_files()
    if args.sync:
        sync_blocks(files, args.lazyos)
    errors = check_blocks(files, args.lazyos) + check_lengths(files) + check_safety(files)
    errors += check_author_facing(files)
    for error in errors:
        print(error)
    print(f"check_rules: {'FAIL' if errors else 'PASS'} ({len(files)} files)")
    sys.exit(1 if errors else 0)


if __name__ == "__main__":
    main()

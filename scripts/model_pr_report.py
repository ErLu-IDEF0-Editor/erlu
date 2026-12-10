"""Compare committed .idef0 files at the PR merge base and head using the Rust CLI."""
import argparse
import html
import json
import os
from pathlib import Path
import subprocess
import tempfile


def git(*args):
    return subprocess.check_output(["git", *args])


def validate(args):
    """Return a structured report even when the CLI cannot produce one."""
    result = None
    try:
        result = subprocess.run(args, capture_output=True, check=False)
        entry = json.loads(result.stdout)
        if result.returncode not in (0, 1, 2):
            raise ValueError("unexpected CLI exit code")
        if not isinstance(entry, dict):
            raise ValueError("expected a JSON object")
        if "error" in entry:
            if not isinstance(entry["error"], dict) or not isinstance(entry["error"].get("message"), str):
                raise ValueError("invalid CLI error object")
            return 2, entry
        if result.returncode == 2:
            raise ValueError("CLI failed without an error object")
        if "--base" not in args:
            entry.setdefault("changed_diagrams", [])
        for key in ("diagrams", "changed_diagrams", "diagnostics"):
            if not isinstance(entry.get(key), list) or not all(isinstance(item, dict) for item in entry[key]):
                raise ValueError(f"invalid or missing {key}")
        if type(entry.get("errors")) is not int or entry["errors"] < 0:
            raise ValueError("invalid error count")
        if (result.returncode == 1) != (entry["errors"] > 0):
            raise ValueError("exit code disagrees with error count")
        return result.returncode, entry
    except (OSError, ValueError) as exc:
        error = {"code": "cli_failure", "message": str(exc)}
        if result is not None:
            error.update(returncode=result.returncode,
                         stdout=result.stdout.decode("utf-8", errors="replace"),
                         stderr=result.stderr.decode("utf-8", errors="replace"))
        return 2, {"error": error}


def report(cli, base, head):
    merge_base = git("merge-base", base, head).decode().strip()
    # Diff all paths so a rename across the .idef0 boundary is handled correctly.
    fields = iter(git("diff", "--name-status", "-z", "--find-renames", merge_base, head).split(b"\0"))
    files = []
    status = 0
    with tempfile.TemporaryDirectory() as directory:
        for change in fields:
            if not change:
                break
            left = os.fsdecode(next(fields))
            right = os.fsdecode(next(fields)) if change.startswith(b"R") else left
            old = left if change != b"A" and left.endswith(".idef0") else None
            new = right if change != b"D" and right.endswith(".idef0") else None
            if old is None and new is None:
                continue
            args = [cli, "validate", "--json"]
            for name, rev, filename in [(new, head, "model"), (old, merge_base, "base")]:
                if name is None:
                    continue
                path = Path(directory, filename)
                path.write_bytes(git("show", f"{rev}:{name}"))
                if filename == "base" and new:
                    args.append("--base")
                args.append(str(path))
            code, entry = validate(args)
            entry["file"] = new or old
            if old != new and old and new:
                entry["previous_file"] = old
            if "error" in entry:
                for filename, name in [("model", new), ("base", old)]:
                    if name:
                        entry["error"]["message"] = entry["error"]["message"].replace(str(Path(directory, filename)), name)
            elif not old or not new:
                kind = "added" if new else "removed"
                entry["changed_diagrams"] = [dict(d, change=kind) for d in entry["diagrams"]]
            if not new:
                # Old diagnostics do not belong to the proposed model.
                entry.pop("diagnostics", None)
                entry.pop("errors", None)
            status = max(status, code if new or code == 2 else 0)
            files.append(entry)
    return status, {"base": merge_base, "head": head, "files": files}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for arg in ["cli", "base", "head"]:
        parser.add_argument(arg)
    args = parser.parse_args()
    code, result = report(args.cli, args.base, args.head)
    data = json.dumps(result, ensure_ascii=False, indent=2)
    print(data)
    if summary := os.environ.get("GITHUB_STEP_SUMMARY"):
        with open(summary, "a", encoding="utf-8") as file:
            file.write("## ErLu model review\n<pre>" + html.escape(data) + "</pre>\n")
    raise SystemExit(code)

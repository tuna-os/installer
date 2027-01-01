#!/usr/bin/env python3
"""Say whether a change touches a workflow's paths, as `run=true|false`.

`on.merge_group` takes no `paths:` filter, so a workflow that must run in the
merge queue decides in a job. PATHS holds one glob per line, read like a
`paths:` filter: `*` stops at `/`, `**` does not. The change is BASE...HEAD.
Without a base (workflow_dispatch) or when the diff fails or is empty, the
answer is true.
"""

import os
import re
import subprocess


def pattern(glob):
    parts = re.split(r"(\*\*|\*)", glob)
    return "".join(".*" if p == "**" else "[^/]*" if p == "*" else re.escape(p)
                   for p in parts)


def changed(base, head):
    if not base or not head:
        return None
    # --no-renames lists the old path of a moved file too.
    done = subprocess.run(
        ["git", "diff", "--no-renames", "--name-only", f"{base}...{head}"],
        capture_output=True, text=True)
    return done.stdout.splitlines() if done.returncode == 0 else None


def main():
    globs = [pattern(g) for g in os.environ["PATHS"].split()]
    files = changed(os.environ.get("BASE"), os.environ.get("HEAD"))
    run = not files or any(re.fullmatch(g, f) for g in globs for f in files)
    line = f"run={'true' if run else 'false'}"
    print(line)
    with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as out:
        out.write(line + "\n")


if __name__ == "__main__":
    main()

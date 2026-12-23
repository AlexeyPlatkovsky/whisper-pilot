#!/usr/bin/env python3
"""Name handoff files and keep only the newest ones. Standard library only."""

import argparse
import re
import sys
from datetime import datetime, timedelta
from pathlib import Path

FOLDER = Path("docs/handoffs")
KEEP = 5
STAMP = "%Y-%m-%d_%H-%M-%S"
NAME = re.compile(r"[a-z0-9][a-z0-9.-]*_(\d{4}-\d{2}-\d{2}_\d{2}-\d{2}-\d{2})\.md")


def slug(model):
    """'Opus 5.5' -> 'opus-5.5'. Underscores separate the name's parts, so they become dashes."""
    return re.sub(r"[^a-z0-9.]+", "-", model.lower()).strip("-.") or "unknown"


def written_at(path):
    """Time in a handoff's name, or None when the file is not one of ours."""
    match = NAME.fullmatch(path.name)
    if not match or path.is_symlink() or not path.is_file():
        return None
    try:
        return datetime.strptime(match[1], STAMP)
    except ValueError:
        return None


def handoffs(folder):
    """(time, path) of every handoff in the folder, newest first."""
    return sorted(((time, path) for path in folder.iterdir() if (time := written_at(path))), reverse=True)


def new_path(folder, model, now):
    """Path for a new handoff, always later than the existing ones so that prune keeps it
    even when the clock or the time zone moved back."""
    existing = handoffs(folder)
    if existing:
        now = max(now, existing[0][0] + timedelta(seconds=1))
    return folder / f"{slug(model)}_{now.strftime(STAMP)}.md"


def prune(folder, keep):
    """Delete all but the `keep` newest handoffs and return the deleted paths."""
    if not folder.is_dir():
        return []
    old = [path for _, path in handoffs(folder)[keep:]]
    for path in old:
        path.unlink()
    return old


def positive(value):
    number = int(value)
    if number < 1:
        raise argparse.ArgumentTypeError("must be 1 or more")
    return number


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    path_command = commands.add_parser("path", help="create the folder and print the path for a new handoff")
    path_command.add_argument("--model", required=True, help="short model name, for example opus-5.5")
    prune_command = commands.add_parser("prune", help="delete old handoffs and print their paths")
    prune_command.add_argument("--keep", type=positive, default=KEEP, help=f"how many to keep (default {KEEP})")
    for command in (path_command, prune_command):
        command.add_argument("--project", type=Path, default=Path("."), help="project root (default: current directory)")
    args = parser.parse_args(argv)

    if not args.project.is_dir():
        parser.error(f"no such directory: {args.project}")
    folder = args.project / FOLDER
    try:
        if args.command == "path":
            folder.mkdir(parents=True, exist_ok=True)
            print(new_path(folder, args.model, datetime.now()).as_posix())
        else:
            for path in prune(folder, args.keep):
                print(path.as_posix())
    except OSError as error:
        print(f"handoff: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())

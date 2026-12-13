#!/usr/bin/env python3
"""Run a command in the background and poll its log every few seconds, stopping when it says it
is done — instead of blocking a shell for the whole build.

Usage: poll_until.py --log <path> --done <regex> [--fail <regex>] [--timeout SECONDS] -- <command...>

Prints a line every check so progress is visible, and the last lines of the log when it stops.
"""
import argparse
import os
import re
import subprocess
import sys
import time


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--log", required=True)
    ap.add_argument("--done", default=r"Finished|Successfully")
    ap.add_argument("--fail", default=r"^error(\[|:)|panicked")
    ap.add_argument("--timeout", type=float, default=900)
    ap.add_argument("--every", type=float, default=5)
    ap.add_argument("command", nargs=argparse.REMAINDER)
    a = ap.parse_args()
    command = a.command[1:] if a.command and a.command[0] == "--" else a.command
    if not command:
        raise SystemExit("no command")

    log = open(a.log, "w")
    started = time.monotonic()
    child = subprocess.Popen(command, stdout=log, stderr=subprocess.STDOUT, start_new_session=True)
    done = re.compile(a.done)
    fail = re.compile(a.fail, re.MULTILINE)
    while True:
        time.sleep(a.every)
        text = open(a.log, errors="replace").read()
        elapsed = time.monotonic() - started
        if fail.search(text):
            print(f"failed after {elapsed:.0f}s; log tail:")
            print("\n".join(text.splitlines()[-12:]))
            return 1
        if done.search(text) or child.poll() is not None:
            print(f"done after {elapsed:.0f}s (exit {child.poll()}); log tail:")
            print("\n".join(text.splitlines()[-6:]))
            return 0
        if elapsed > a.timeout:
            print(f"timed out after {elapsed:.0f}s; log tail:")
            print("\n".join(text.splitlines()[-8:]))
            return 1
        print(f"  still running ({elapsed:.0f}s, {len(text)} bytes of log)")


if __name__ == "__main__":
    sys.exit(main())

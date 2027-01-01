#!/usr/bin/env python3
"""One version's section of CHANGELOG.md or HIGHLIGHTS.md."""

import os
import re

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


def unwrap(text):
    """CHANGELOG.md is wrapped at 72 columns, but a release body keeps every
    line break, so each list item and paragraph becomes one line."""
    out = []
    for line in text.split("\n"):
        s = line.strip()
        starts = (not s or s.startswith(("- ", "* ", "#", "|", "```"))
                  or re.match(r"\d+\. ", s))
        if out and out[-1].strip() and not starts:
            out[-1] = out[-1].rstrip() + " " + s
        else:
            out.append(line.rstrip())
    return "\n".join(out)


def changelog_section(version, name="CHANGELOG.md"):
    path = os.path.join(ROOT, name)
    try:
        text = open(path, encoding="utf-8").read()
    except OSError:
        return None
    m = re.search(r"^## %s\s*$(.*?)(?=^## |\Z)" % re.escape(version), text,
                  re.M | re.S)
    return unwrap(m.group(1).strip()) if m else None

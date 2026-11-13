#!/usr/bin/env python3
"""AC-36 helper: canonical fingerprint of a Searchis zip backup (G6 acceptance).

Prints one `ROW <key> <sha256>` per snippet, then `SNIPPETS <n> <sha256>` over every snippet's user-visible fields (key, title, content, kind, sensitive, pinned,
aliases, tags, language, deleted flag, group name path, template digest) sorted by key, and `FILES <n> <sha256>` over
the sorted (path, sha256-of-bytes) of the archived template files. Volatile fields (ids, revisions, timestamps,
usage counters) are excluded, so an export → reset → import → export round trip yields identical fingerprints.
Output carries counts and hashes only.
"""
import hashlib
import json
import sys
import zipfile

with zipfile.ZipFile(sys.argv[1]) as archive:
    data = json.loads(archive.read("backup.json"))
    files = sorted(
        (name, hashlib.sha256(archive.read(name)).hexdigest())
        for name in archive.namelist()
        if name.startswith("templates/") and not name.endswith("/")
    )

groups = {g["id"]: g for g in data["groups"]}


def group_path(group_id):
    names = []
    while group_id:
        group = groups.get(group_id)
        if group is None:
            break
        names.append(group["name"])
        group_id = group.get("parentId")
    return "/".join(reversed(names))


rows = []
for s in data["snippets"]:
    file = s.get("file") or {}
    rows.append(
        [
            s["key"],
            s["title"],
            s["content"],
            s["kind"],
            bool(s.get("sensitive")),
            bool(s.get("pinned")),
            sorted(s.get("aliases") or []),
            sorted(s.get("tags") or []),
            s.get("language"),
            bool(s.get("deletedAt")),
            group_path(s.get("groupId")),
            file.get("sha256"),
            file.get("size"),
        ]
    )
rows.sort(key=lambda r: r[0])
for row in rows:
    print("ROW", row[0], hashlib.sha256(json.dumps(row, ensure_ascii=False).encode()).hexdigest())
print("SNIPPETS", len(rows), hashlib.sha256(json.dumps(rows, ensure_ascii=False, sort_keys=True).encode()).hexdigest())
print("FILES", len(files), hashlib.sha256(json.dumps(files).encode()).hexdigest())

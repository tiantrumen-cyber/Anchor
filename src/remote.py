"""Self-contained Anchor SSH helper. Requests arrive as data on stdin with this code."""
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import threading
import uuid


def panes():
    with subprocess.Popen(["herdr", "pane", "list"], stdin=subprocess.DEVNULL,
                          stdout=subprocess.PIPE, stderr=subprocess.DEVNULL) as proc:
        timer = threading.Timer(5, proc.kill)
        timer.start()
        try:
            data = proc.stdout.read(1048577)
            if len(data) > 1048576:
                proc.kill()
                raise ValueError()
            if proc.wait(timeout=5):
                raise ValueError()
        finally:
            timer.cancel()
    result = []
    for pane in json.loads(data)["result"]["panes"]:
        result.append(dict(id=pane["pane_id"], agent=pane.get("agent") or "",
                           status=pane.get("agent_status") or "",
                           workspace=pane.get("workspace_id") or "",
                           title=pane.get("terminal_title_stripped") or pane.get("terminal_title") or ""))
    return result


def directory(path):
    if path.is_symlink():
        raise ValueError()
    path.mkdir(mode=0o700, exist_ok=True)
    return path


def deploy(home, req):
    anchor = directory(home / ".anchor")
    directory(anchor / "reports")
    skills = directory(directory(home / ".codex") / "skills")
    target = skills / "anchor-report"
    if target.is_symlink() or (target.exists() and not target.is_dir()):
        raise ValueError()
    # Keep backups out of skills so Codex never discovers two copies.
    staging = Path(tempfile.mkdtemp(prefix=".anchor-stage-", dir=str(skills.parent)))
    backup = None
    try:
        (staging / "scripts").mkdir()
        (staging / "SKILL.md").write_bytes(req["skill"].encode("utf-8"))
        (staging / "scripts" / "report.py").write_bytes(req["report"].encode("utf-8"))
        (staging / "REMOTE").write_bytes(b"anchor-report\n")
        if target.exists():
            backup = directory(skills.parent / "anchor-backups") / ("anchor-report-" + uuid.uuid4().hex)
            target.rename(backup)
        try:
            staging.rename(target)
        except OSError:
            if backup and not target.exists():
                backup.rename(target)
            raise
    finally:
        if staging.exists():
            shutil.rmtree(staging)
    return str(backup) if backup else ""


def poll(home, req):
    folder = home / ".anchor" / "reports"
    if folder.parent.is_symlink() or folder.is_symlink():
        raise ValueError()
    if not folder.exists():
        return []
    after = req["after"]
    name = re.compile(r"ax1-[a-f0-9]{32}\.[0-9]{10}\.(started|progress|blocked|finished)\.[a-f0-9]{32}\.json")
    rows = []
    total = 0
    with os.scandir(folder) as entries:
        for entry in entries:
            prefix = entry.name[:20]
            if prefix not in after or not name.fullmatch(entry.name):
                continue
            if int(entry.name.split(".")[1]) <= after[prefix]:
                continue
            try:
                if not entry.is_file(follow_symlinks=False) or entry.stat(follow_symlinks=False).st_size >= 65536:
                    continue
                with open(entry.path, "rb") as stream:
                    raw = stream.read(65536)
                if len(raw) >= 65536:
                    continue
                value = json.loads(raw)
                if not isinstance(value, dict) or value.get("id") != entry.name[:-5]:
                    continue
            except (OSError, ValueError, RecursionError):
                continue
            total += len(raw)
            if total > 2000000:
                raise OverflowError()
            rows.append(value)
    return sorted(rows, key=lambda row: row["id"])


def main(req):
    try:
        if req["op"] == "list":
            value = panes()
        elif req["op"] == "deploy":
            value = deploy(Path.home(), req)
        elif req["op"] == "poll":
            value = poll(Path.home(), req)
        else:
            raise ValueError()
        output = json.dumps(value, ensure_ascii=False, allow_nan=False).encode("utf-8")
        if len(output) > 2097152:
            raise OverflowError()
        sys.stdout.buffer.write(output)
    except OverflowError:
        sys.exit(4)
    except Exception:
        sys.exit(3)

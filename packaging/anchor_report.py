"""Write one stage proposal for Anchor. No network or board access required."""
import argparse
import json
import os
from pathlib import Path
import uuid
import datetime

def main():
    default = os.environ.get("ANCHOR_INBOX")
    if not default and os.name == "nt":
        default = Path(os.environ.get("ANCHOR_DATA_DIR", Path(os.environ["LOCALAPPDATA"]) / "Anchor")) / "updates"
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--inbox", type=Path, default=default, required=not default)
    p.add_argument("--task", type=int, required=True)
    p.add_argument("--summary", required=True)
    p.add_argument("--next", required=True)
    p.add_argument("--status", default="待验收")
    a = p.parse_args()
    if a.task < 1 or not a.summary.strip() or not a.next.strip():
        p.error("Supply a positive task ID, summary and next action.")
    stamp = datetime.datetime.utcnow().strftime("%Y%m%dT%H%M%S")
    key = stamp + "-" + uuid.uuid4().hex
    data = json.dumps(dict(id=key,task_id=a.task,summary=a.summary,next=a.next,status=a.status),ensure_ascii=False).encode("utf-8")
    if len(data)>=65536:
        p.error("Report must be smaller than 64 KiB.")
    a.inbox.mkdir(parents=True, exist_ok=True)
    target = a.inbox / (key + ".json")
    tmp = target.with_suffix(".tmp")
    tmp.write_bytes(data)
    tmp.replace(target)
    print(target)

if __name__ == "__main__":
    main()

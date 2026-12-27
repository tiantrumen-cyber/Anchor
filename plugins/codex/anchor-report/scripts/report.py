"""Submit one stage proposal to the Anchor inbox for manual review."""

import argparse
import json
import os
import re
import socket
import uuid
from datetime import datetime, timezone
from pathlib import Path


PHASES = {"started": "执行中", "progress": "执行中", "blocked": "已阻塞", "finished": "待我确认"}


def nonempty(value):
    if not value.strip():
        raise argparse.ArgumentTypeError("must not be blank")
    return value


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--task", required=True, type=int)
    parser.add_argument("--summary", required=True, type=nonempty)
    parser.add_argument("--next", required=True, type=nonempty)
    parser.add_argument("--status", type=nonempty)
    parser.add_argument("--run-id")
    parser.add_argument("--seq", type=int)
    parser.add_argument("--phase", choices=PHASES)
    parser.add_argument("--inbox", type=nonempty, help="Override ANCHOR_INBOX")
    args = parser.parse_args()
    if not 0 < args.task < 2**64:
        parser.error("--task must be a positive 64-bit unsigned integer")

    inbox = args.inbox or os.environ.get("ANCHOR_INBOX", "").strip()
    remote = (Path(__file__).resolve().parents[1] / "REMOTE").is_file()
    if not inbox and remote:
        inbox = Path.home() / ".anchor" / "reports"
    if not inbox and os.name == "nt" and os.environ.get("LOCALAPPDATA"):
        inbox = Path(os.environ["LOCALAPPDATA"]) / "Anchor" / "updates"
    if not inbox:
        parser.error("Specify --inbox or set ANCHOR_INBOX")

    stamp = datetime.now(timezone.utc).strftime("%Y%m%dT%H%M%S")
    key = stamp + "-" + uuid.uuid4().hex
    if any(x is not None for x in (args.run_id, args.seq, args.phase)):
        if (not re.fullmatch(r"ax1-[a-f0-9]{32}", args.run_id or "")
                or args.seq is None or not 1 <= args.seq < 2**32
                or args.phase is None or (args.seq == 1) != (args.phase == "started")):
            parser.error("Supply --run-id, --seq and --phase together. Start with --seq 1 --phase started.")
        key = f"{args.run_id}.{args.seq:010d}.{args.phase}.{uuid.uuid4().hex}"
        args.status = PHASES[args.phase]
    elif not args.status:
        parser.error("Legacy proposals require --status")
    proposal = dict(id=key, task_id=args.task, summary=args.summary,
                    next=args.next, status=args.status)
    if args.run_id:
        identity = dict(pane=os.getenv("HERDR_PANE_ID", "").strip(),
                        thread=os.getenv("CODEX_THREAD_ID", "").strip() or
                        os.getenv("CODEX_SESSION_ID", "").strip(),
                        host=socket.gethostname())
        if remote and not all(identity.values()):
            parser.error("Missing Herdr pane or Codex session identity in the remote environment")
        proposal["identity"] = identity
    data = json.dumps(proposal, ensure_ascii=False).encode("utf-8")
    if len(data) >= 65536:
        parser.error("Proposal must be smaller than 64 KiB")

    target = Path(inbox) / (key + ".json")
    temp = target.with_suffix(".tmp")
    try:
        target.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
        try:
            with temp.open("xb") as out:
                out.write(data)
            temp.replace(target)
        finally:
            if temp.exists():
                temp.unlink()
    except OSError as error:
        parser.error(str(error))
    print(key)


if __name__ == "__main__":
    main()

"""Save everything stored on the keyboard to data/keyboard-backups/. Read-only. Run: python -m umbra.keyboard.backup"""
import json
import time
from pathlib import Path

from . import keyboard

FOLDER = Path(__file__).resolve().parents[2] / "data" / "keyboard-backups"


def save(kb, label="backup"):
    snapshot = kb.snapshot()
    FOLDER.mkdir(parents=True, exist_ok=True)
    path = FOLDER / ("%s-%s.json" % (label, time.strftime("%Y%m%d-%H%M%S")))
    data = {"info": kb.info, **{name: value.hex() for name, value in snapshot.items()}}
    path.write_text(json.dumps(data, indent=1), encoding="utf-8")
    return path, snapshot


if __name__ == "__main__":
    kb = keyboard.Keyboard()
    kb.open()
    path, _ = save(kb, "original")
    print("salvo em", path)

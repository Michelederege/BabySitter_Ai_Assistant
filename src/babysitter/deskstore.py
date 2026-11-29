"""Pins, reminders, and memories. All of them stay in the personal folder.

Nothing in this file is sent anywhere. A wipe of the personal folder
removes them with the rest of your BabySitter files.
"""

from __future__ import annotations

import json
import uuid
from datetime import datetime
from pathlib import Path

from babysitter.paths import data_dir
from babysitter.privatefile import read_private, write_private

# Saved facts are encrypted on disk with DPAPI, like History (NEXT_ROUND phase 4).
PRIVATE_LISTS = {"memory.json"}


def load_list(name: str) -> list[dict]:
    path = data_dir() / name
    if not path.is_file():
        return []
    try:
        raw = json.loads(read_private(path))
    except (OSError, json.JSONDecodeError, UnicodeError):
        _keep_unreadable(path)
        return []
    if not isinstance(raw, list):
        _keep_unreadable(path)
        return []
    items = [item for item in raw if isinstance(item, dict)]
    # An item with no id (an older file, or one edited by hand) crashed "what
    # are my goals", and removing one such item removed every one of them,
    # since they all matched the empty id. Each gets its own id, saved once.
    seen: set[str] = set()
    changed = False
    for item in items:
        item_id = item.get("id")
        if not isinstance(item_id, str) or not item_id or item_id in seen:
            item["id"] = uuid.uuid4().hex[:10]
            changed = True
        seen.add(item["id"])
    if changed:
        try:
            save_list(name, items)
        except OSError:
            pass  # still usable in memory; the next save writes the ids
    return items


def _keep_unreadable(path: Path) -> None:
    """Move a file that cannot be trusted aside, so the next save does not erase it."""
    if not path.is_file():
        return
    backup = path.with_name(path.name + ".bak")
    # A second unreadable file gets its own dated name. The older copy is never
    # deleted: it may be the only one left of your saved facts.
    stamp = datetime.now().strftime("%Y%m%d-%H%M%S")
    target = backup if not backup.exists() else path.with_name(f"{path.name}.broken-{stamp}")
    try:
        path.replace(target)
    except OSError:
        return


def save_list(name: str, items: list[dict]) -> None:
    path = data_dir() / name
    if name in PRIVATE_LISTS:
        write_private(path, json.dumps(items, indent=2) + "\n")
        return
    path.parent.mkdir(parents=True, exist_ok=True)
    temporary = path.with_suffix(".json.tmp")
    temporary.write_text(json.dumps(items, indent=2) + "\n", encoding="utf-8")
    from babysitter.privatefile import replace_with_retry

    replace_with_retry(temporary, path)


def add_item(name: str, **fields: str) -> dict:
    items = load_list(name)
    item = {"id": uuid.uuid4().hex[:10], **fields}
    items.append(item)
    save_list(name, items)
    return item


def remaining_clock(due: str, now: datetime | None = None, fired: str = "") -> str:
    """Time left until a reminder rings. Empty when it has no clock or was already said."""
    if str(fired or "") == "yes":
        return ""
    text = (due or "").strip()
    if not text:
        return ""
    moment_now = now or datetime.now().astimezone()
    try:
        moment = datetime.fromisoformat(text)
    except ValueError:
        return ""
    if moment.tzinfo is None:
        moment = moment.replace(tzinfo=moment_now.tzinfo)
    seconds = int((moment - moment_now).total_seconds())
    if seconds <= 0:
        return "now"
    days, rem = divmod(seconds, 86400)
    hours, rem = divmod(rem, 3600)
    minutes, secs = divmod(rem, 60)
    if days:
        return f"{days}d {hours}h"
    if hours:
        return f"{hours}:{minutes:02d}:{secs:02d}"
    return f"{minutes}:{secs:02d}"


def reminder_line(item: dict, now: datetime | None = None) -> str:
    """One reminder as it should read on the Reminders page, including the time left."""
    text = " ".join(str(item.get("text") or "").split()) or "Reminder"
    due = str(item.get("due") or "").strip()
    fired = str(item.get("fired") or "")
    clock = ""
    if due:
        try:
            moment = datetime.fromisoformat(due)
            clock = moment.strftime("%a %I:%M %p").replace(" 0", " ")
        except ValueError:
            clock = due
    line = text
    if clock and clock not in text:
        line = f"{clock} — {text}"
    left = remaining_clock(due, now, fired)
    if left:
        line += f" — {left}"
    if fired == "yes":
        line += " — already said"
    return line


def next_reminder_line(items: list[dict], now: datetime | None = None) -> str:
    """The soonest reminder that is still counting, for the line on Home."""
    moment_now = now or datetime.now().astimezone()
    waiting: list[tuple[datetime, dict]] = []
    untimed = 0
    for item in items:
        if str(item.get("fired") or "") == "yes":
            continue
        due = str(item.get("due") or "").strip()
        if not due:
            untimed += 1
            continue
        try:
            moment = datetime.fromisoformat(due)
        except ValueError:
            continue
        if moment.tzinfo is None:
            moment = moment.replace(tzinfo=moment_now.tzinfo)
        waiting.append((moment, item))
    if not waiting:
        if untimed:
            return "A reminder is saved with no clock, so it is not counting down."
        return "No reminder is counting down."
    waiting.sort(key=lambda pair: pair[0])
    _moment, item = waiting[0]
    left = remaining_clock(str(item.get("due") or ""), moment_now)
    words = " ".join(str(item.get("text") or "Reminder").split()) or "Reminder"
    extra = ""
    if len(waiting) > 1:
        more = len(waiting) - 1
        extra = f" {more} more counting down." if more > 1 else " 1 more counting down."
    return f"{words} — {left}{extra}"


def _spoken_length(seconds: int) -> str:
    """1:59:59 as "about 2 hours", 0:29 as "29 seconds": a length a person would say."""
    seconds = max(0, int(seconds))
    if seconds < 60:
        return f"{seconds} second{'s' if seconds != 1 else ''}"
    minutes, secs = divmod(seconds, 60)
    if minutes < 10:
        text = f"{minutes} minute{'s' if minutes != 1 else ''}"
        return text + (f" {secs} second{'s' if secs != 1 else ''}" if secs else "")
    total = round(seconds / 60)
    if total < 60:
        return f"{total} minutes"
    hours, minutes = divmod(total, 60)
    if hours >= 24:
        days = round(hours / 24)
        return f"about {days} day{'s' if days != 1 else ''}"
    text = f"{hours} hour{'s' if hours != 1 else ''}"
    return text + (f" {minutes} minute{'s' if minutes != 1 else ''}" if minutes else "")


def next_reminder_speech(items: list[dict], now: datetime | None = None) -> str:
    """The next reminder as a sentence to say. `next_reminder_line` is the screen's
    short form ("drink water — 1:59:59"); read aloud, the dash and the clock digits
    sounded like a label, not an answer."""
    moment_now = now or datetime.now().astimezone()
    waiting: list[tuple[datetime, dict]] = []
    untimed = 0
    for item in items:
        if str(item.get("fired") or "") == "yes":
            continue
        due = str(item.get("due") or "").strip()
        if not due:
            untimed += 1
            continue
        try:
            moment = datetime.fromisoformat(due)
        except ValueError:
            continue
        if moment.tzinfo is None:
            moment = moment.replace(tzinfo=moment_now.tzinfo)
        waiting.append((moment, item))
    if not waiting:
        if untimed:
            return "You have a reminder saved with no time, so it isn't counting down."
        return "Nothing is counting down."
    waiting.sort(key=lambda pair: pair[0])
    moment, item = waiting[0]
    left = _spoken_length(int((moment - moment_now).total_seconds()))
    words = " ".join(str(item.get("text") or "").split()).rstrip(".")
    lowered = words.lower()
    if lowered in {"", "reminder"}:
        sentence = f"Your next reminder is in {left}."
    elif lowered == "timer" or lowered.startswith("timer"):
        sentence = f"{left[0].upper()}{left[1:]} left on the timer."
    elif lowered == "alarm":
        sentence = f"Your alarm goes off in {left}."
    else:
        if lowered.startswith("to "):
            words = words[3:]
        sentence = f"In {left}: {words}."
    more = len(waiting) - 1
    if more:
        sentence += f" {more} more after that." if more > 1 else " One more after that."
    return sentence


def update_item(name: str, item_id: str, **fields: str) -> bool:
    """Change fields on one saved item. False when it is not there."""
    items = load_list(name)
    for item in items:
        if item.get("id") == item_id:
            item.update(fields)
            save_list(name, items)
            return True
    return False


def restore_item(name: str, item: dict) -> None:
    """Put back an item that was just removed, as it was."""
    items = [entry for entry in load_list(name) if entry.get("id") != item.get("id")]
    items.append(dict(item))
    save_list(name, items)


def pin_kind(pin: dict) -> str:
    """NOTE, LIST, REPLY, FACT, or PICTURE. Older pins have no kind, so it is worked out."""
    kind = str(pin.get("kind") or "").lower()
    if kind in {"note", "list", "reply", "fact", "picture"}:
        return kind
    body = str(pin.get("body") or "")
    lines = [line.strip() for line in body.replace(" | ", "\n").split("\n") if line.strip()]
    if len(lines) >= 2 and all(line[:2].rstrip(".").isdigit() or line.startswith(("-", "•")) for line in lines):
        return "list"
    if " 1. " in f" {body}" and " 2. " in body:
        return "list"
    return "note"


def remove_item(name: str, item_id: str) -> None:
    items = [item for item in load_list(name) if item.get("id") != item_id]
    save_list(name, items)


def hero_path() -> Path:
    return data_dir() / "hero.png"

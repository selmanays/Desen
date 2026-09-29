#!/usr/bin/env python3
"""Generate the data.schema table from the spec (schema/00 §1–§5).

Inputs: the rows of docs/language/schema/01–05, the domain numbers of schema/00
§4.1, the convention catalogue of schema/03 and the function signatures of
05-expressions-types-functions §15. Output: crates/desen-core/src/schema/table.rs,
one SchemaEntry per row in ontology pre-order.

Every row is mapped mechanically by the rules of schema/00. A row or tag that
cannot be mapped stops the generator with an error naming the file, line and
path; the few spec clauses that are knowingly not mappable are listed in
UNMAPPABLE below, and an entry there that no longer matches is an error too.

Usage: tools/gen_schema.py [--check] [--docs DIR]
"""
import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(ROOT, "crates/desen-core/src/schema/table.rs")
DOMAIN_FILES = [
    "01-geometry-layout.md",
    "02-appearance-content.md",
    "03-interaction-input.md",
    "04-state-logic-data.md",
    "05-motion-responsive-system-structure.md",
]
# schema/04 and schema/05 "Okuma": every leaf of domains 11–23 is `no-anim`
# and the tag is not repeated on the rows.
FILES_WITHOUT_ANIMATABLE_LEAVES = {"04-state-logic-data.md", "05-motion-responsive-system-structure.md"}

CLASSES = {
    "leaf": "Leaf", "group": "Group", "alias": "Alias", "mode-group": "ModeGroup",
    "alternative": "Alternative", "readout": "Readout", "handler": "Handler",
    "declaration": "Declaration", "construct": "Construct", "value": "Value",
    "function": "Function", "request": "Request",
}
FLAGS = {"no-anim", "eff", "no-read", "frame", "layout", "static", "env", "gesture", "px only", "global"}
ACTIVATIONS = {"yes": "Yes", "no": "No", "matching-press": "MatchingPress", "inherit": "Inherit"}
HANDLER_TYPE = "action | list<action>"

# Spec clauses whose value is prose rather than the column's notation. The
# column keeps its empty value (schema/00 §1 item 5) and the clause stays in
# `meaning`. Keyed by path, then by tag.
UNMAPPABLE = {
    # "payload: the declared record, or none": depends on the custom event.
    "events.on": {"payload"},
    # "payload, bubbles, builtins, activation: the event's": the keyed event's.
    "events.listen": {"payload", "bubbles", "builtins", "activation"},
    "events.capture": {"payload", "builtins", "activation"},
    # "payload: `{ value: T, previous: T }` with `changes`, otherwise none".
    "logic.when": {"payload"},
    # "payload: the chunk of a `handle<stream<T>>`, `T`".
    "network.stream": {"payload"},
    # Activation differs by phase: "yes for press, …; matching-press for release".
    "interaction.keyboard.key": {"activation"},
    # "activation: like a `key` press".
    "interaction.keyboard.shortcut": {"activation"},
}

errors = []


def fail(where, message):
    errors.append(f"{where}: {message}")


# ---------------------------------------------------------------- text helpers


def split_cells(line):
    """Cells of a markdown table row; `\\|` is a literal pipe."""
    body = line.strip()
    cells, cur, i = [], [], 1
    while i < len(body) - 1:
        c = body[i]
        if c == "\\" and body[i + 1] == "|":
            cur.append("|")
            i += 2
            continue
        if c == "|":
            cells.append("".join(cur).strip())
            cur = []
        else:
            cur.append(c)
        i += 1
    cells.append("".join(cur).strip())
    return cells


def depths(text):
    """For each index: True when it is outside code spans, parentheses, brackets and braces."""
    top, code, depth = [], False, 0
    for c in text:
        if c == "`":
            top.append(False)
            code = not code
            continue
        if not code:
            if c in "([{":
                top.append(False)
                depth += 1
                continue
            if c in ")]}":
                depth = max(0, depth - 1)
                top.append(False)
                continue
        top.append(not code and depth == 0)
    return top


def sentence_end(text, start, top):
    """Index of the top-level `.` that ends the sentence containing `start`."""
    for i in range(start, len(text)):
        if text[i] == "." and top[i] and (i + 1 == len(text) or text[i + 1] == " "):
            return i
    return len(text)


def clause_end(text, start, top, stop_at_semicolon=True):
    end = sentence_end(text, start, top)
    if stop_at_semicolon:
        for i in range(start, end):
            if text[i] == ";" and top[i]:
                return i
    return end


def is_clause_start(text, i):
    before = text[:i].rstrip()
    return before == "" or before[-1] in ".;,"


def unquote(text):
    """The inside of a value written as one code span; other text unchanged."""
    t = text.strip()
    if len(t) >= 2 and t[0] == "`" and t[-1] == "`" and t.count("`") == 2:
        return t[1:-1]
    return t


def plain(text):
    return text.replace("`", "").strip()


def names_list(text):
    """`a`, `b` (note) → [a, b]; a trailing parenthetical note is not a name."""
    t = re.sub(r"\s*\([^()]*\)\s*$", "", plain(text))
    return [n.strip() for n in t.split(",") if n.strip()]


def split_top(text, sep):
    top = depths(text)
    parts, last = [], 0
    for i, c in enumerate(text):
        if c == sep and top[i]:
            parts.append(text[last:i])
            last = i + 1
    parts.append(text[last:])
    return [p.strip() for p in parts if p.strip()]


SEPARATORS = ".;,:"


def clean_meaning(text, cuts):
    """Removes the tag spans and tidies the punctuation they leave behind."""
    parts, last = [], 0
    for start, end in sorted(cuts):
        if start < last:
            continue
        parts.append(text[last:start])
        last = end
    parts.append(text[last:])
    t = re.sub(r"\s+", " ", "".join(parts))
    top = depths(t)
    out, i = [], 0
    while i < len(t):
        if top[i] and (t[i] in SEPARATORS or t[i] == " "):
            j = i
            while j < len(t) and top[j] and (t[j] in SEPARATORS or t[j] == " "):
                j += 1
            run = t[i:j]
            seps = [c for c in run if c in SEPARATORS]
            at_start = not "".join(out).strip()
            at_end = j == len(t)
            followed_by_arrow = t[j:j + 1] == "→"
            # Only runs a removed tag can leave behind are tidied: separators
            # with spaces between them, or at either end. `0..1` stays.
            inside_word = " " not in run
            if (inside_word and not at_start and not at_end) or (
                    len(seps) <= 1 and not at_start and not at_end and not followed_by_arrow):
                out.append(run)
            elif at_start:
                pass
            elif at_end:
                out.append("." if "." in seps else "")
            elif followed_by_arrow:
                out.append(" ")
            else:
                strongest = next(s for s in SEPARATORS if s in seps)
                out.append(strongest + " ")
            i = j
            continue
        out.append(t[i])
        i += 1
    result = "".join(out).strip()
    if result and result[-1] in ",;:":
        result = result[:-1] + "."
    return result


# ------------------------------------------------------------------- sources


def read(path):
    with open(path, encoding="utf-8") as f:
        return f.read()


def domain_numbers(model):
    """schema/00 §4.1: `| 01 | IDENTITY | \\`identity\\` | 13 | EVENTS | \\`events\\` |`."""
    numbers = {}
    for line in model.splitlines():
        for number, segment in re.findall(r"\|\s*(\d\d)\s*\|[^|]+\|\s*`([a-z]+)`", line):
            numbers[segment] = int(number)
    if sorted(numbers.values()) != list(range(1, 24)):
        fail("schema/00 §4.1", f"expected domains 1–23, found {sorted(numbers.values())}")
    return numbers


def convention_ids(interaction):
    return {m.group(1) for m in re.finditer(r"^\| (C\d+) \|", interaction, re.M)}


def function_signatures(l05):
    """05-expressions-types-functions §15: short name → (group, [signature], env)."""
    start = l05.find("## 15. ")
    end = l05.find("## 16. ")
    if start < 0 or end < 0:
        fail("05-expressions-types-functions", "§15 not found")
        return {}
    functions, group = {}, None
    for line in l05[start:end].splitlines():
        m = re.match(r"### 15\.\d+ ([a-z]+)", line)
        if m:
            group = m.group(1)
            continue
        if not line.startswith("- "):
            continue
        last = None
        for m in re.finditer(r"`([^`]+)`|\*env\*", line):
            if m.group(0) == "*env*":
                if last is not None:
                    functions[last][2] = True
                continue
            sig = re.match(r"^([a-z][a-z0-9-]*)\((.*)\) → (.+)$", m.group(1))
            if not sig:
                continue
            name = sig.group(1)
            entry = functions.setdefault(name, [group, [], False])
            if entry[0] != group:
                fail("05-expressions-types-functions §15", f"`{name}` is listed under two groups")
            signature = f"({sig.group(2)}) → {sig.group(3)}"
            if signature not in entry[1]:
                entry[1].append(signature)
            last = name
    return functions


# ------------------------------------------------------------------ the rows


class Row:
    def __init__(self, file, line_no, cells):
        self.file = file
        self.line_no = line_no
        self.path, self.cls, self.type, self.default, self.options, self.notes = cells

    @property
    def where(self):
        return f"schema/{self.file}:{self.line_no} `{self.path}`"


HEADER = ["path", "class", "type", "default", "options", "notes"]


def rows(docs):
    """Every row of every `path | class | type | default | options | notes` table."""
    out = []
    for name in DOMAIN_FILES:
        text = read(os.path.join(docs, "language/schema", name))
        in_table = False
        for number, line in enumerate(text.splitlines(), 1):
            if not line.startswith("|"):
                in_table = False
                continue
            cells = split_cells(line)
            if cells == HEADER:
                in_table = True
                continue
            if not in_table or set(line) <= set("|-: "):
                continue
            where = f"schema/{name}:{number}"
            if len(cells) != 6:
                fail(where, f"expected 6 cells, found {len(cells)}")
                continue
            if cells[1] not in CLASSES:
                fail(where, f"unknown class {cells[1]!r}")
                continue
            m = re.fullmatch(r"`([a-z][a-z0-9.\-]*)`", cells[0])
            if not m:
                fail(where, f"malformed path cell {cells[0]!r}")
                continue
            cells[0] = m.group(1)
            out.append(Row(name, number, cells))
    return out


class Tags:
    """The tags of one notes cell (schema/00 §1 item 5)."""

    def __init__(self, row):
        self.row = row
        self.text = row.notes
        self.top = depths(self.text)
        self.cuts = []
        self.values = {}
        self.flags = set()
        self.written = set()
        self.skipped = set()
        self.consumed = 0

    def take(self, tag, value, start, end):
        if tag in self.values:
            fail(self.row.where, f"tag `{tag}` written twice")
        self.values[tag] = value
        self.written.add(tag)
        self.cuts.append((start, end))

    def unmappable(self, tag):
        self.written.add(tag)
        if tag in UNMAPPABLE.get(self.row.path, set()):
            self.skipped.add(tag)
            return
        fail(self.row.where, f"cannot map tag `{tag}`: {self.text!r}")

    def meaning(self):
        meaning = clean_meaning(self.text, self.cuts)
        # Tidying may only drop separators and spaces, never words.
        kept, last = [], 0
        for start, end in sorted(self.cuts):
            if start >= last:
                kept.append(self.text[last:start])
                last = end
        kept.append(self.text[last:])
        squeeze = lambda s: re.sub(r"[\s.;,:]", "", s)
        if squeeze("".join(kept)) != squeeze(meaning):
            fail(self.row.where, f"meaning lost text: {meaning!r}")
        return meaning


def code_spans(text):
    return [(m.start(), m.end(), m.group(1)) for m in re.finditer(r"`([^`]*)`", text)]


def parse_tags(row):
    tags = Tags(row)
    text, top, cls = tags.text, tags.top, row.cls
    handler = cls == "handler"
    # Code-span tags.
    for start, end, inner in code_spans(text):
        if not is_clause_start(text, start):
            continue
        if inner in FLAGS:
            tags.flags.add(inner)
            if inner != "global":
                tags.cuts.append((start, end))
        elif inner.startswith("range "):
            tags.take("range", inner[len("range "):].strip(), start, end)
        elif inner == "range" and text[end:end + 1] in (" ", ":"):
            clause = text[end:clause_end(text, end, top)]
            ref = re.search(r"as for `([a-z\-]+)`", clause)
            if ref:
                tags.values["range-ref"] = ref.group(1)
            else:
                form = re.search(
                    r"(every (?:field|item) )?((?:integer )?(?:[≥≤>] ?-?[0-9.]+[a-z%]*|-?[0-9.]+[a-z%]*\.\.-?[0-9.]+[a-z%]*))",
                    clause)
                if not form:
                    fail(row.where, f"cannot read the range in {clause!r}")
                else:
                    tags.values["range"] = (form.group(1) or "") + form.group(2)
            tags.written.add("range")
        elif inner.startswith("permission "):
            tags.take("permission", inner[len("permission "):].strip(), start, end)
        elif inner.startswith("bind "):
            kind = inner[len("bind "):].strip()
            if kind not in ("held", "edge"):
                fail(row.where, f"unknown bind kind {kind!r}")
            tags.take("bind", kind, start, end)
        elif inner.startswith("since "):
            tags.take("since", inner[len("since "):].strip(), start, end)
        elif inner.startswith("shorthand "):
            tags.take("shorthand", inner[len("shorthand "):], start, end)
        elif inner.startswith("requires: "):
            tags.take("requires", inner[len("requires: "):], start, end)
        elif inner.startswith("activators: "):
            tags.take("activators", inner[len("activators: "):], start, end)
        elif inner.startswith("alternatives: "):
            tags.take("alternatives", inner[len("alternatives: "):], start, end)
        elif inner.startswith("syntax: "):
            tags.take("syntax", inner[len("syntax: "):], start, end)
        elif inner.startswith("read: "):
            tags.take("read", inner[len("read: "):], start, end)
        elif handler and inner.startswith("key "):
            tags.take("key", inner[len("key "):].strip(), start, end)
        elif cls == "construct" and inner.startswith("op "):
            # A `syntax:` clause, when written, is the column and holds its ops.
            ops = tags.values.setdefault("op", [])
            ops.append(inner)
            tags.written.add("op")
            tags.cuts.append((start, end))
    # Plain-text tags at clause starts.
    for m in re.finditer(r"[a-z][a-z ]*[a-z]", text):
        start = m.start()
        if start < tags.consumed or not top[start] or not is_clause_start(text, start):
            continue
        rest = text[start:]
        if rest.startswith("shorthand `"):
            end = clause_end(text, start, top)
            tags.take("shorthand", text[start + len("shorthand "):end], start, end)
        elif rest.startswith("composite: "):
            end = clause_end(text, start, top)
            tags.take("composite", text[start + len("composite: "):end], start, end)
        elif rest.startswith("requires: "):
            end = clause_end(text, start, top)
            tags.take("requires", text[start + len("requires: "):end], start, end)
        elif rest.startswith("activators: "):
            end = clause_end(text, start, top)
            tags.take("activators", text[start + len("activators: "):end], start, end)
        elif rest.startswith("alternatives: "):
            end = clause_end(text, start, top)
            tags.take("alternatives", text[start + len("alternatives: "):end], start, end)
        elif re.match(r"conventions C\d", rest):
            c = re.match(r"conventions (C\d+(?:, C\d+)*)", rest)
            tags.take("conventions", c.group(1), start, start + c.end())
        elif rest.startswith("syntax: ") and cls in ("construct", "declaration"):
            end = sentence_end(text, start, top)
            read_at = re.search(r"; `?read: ", text[start:end])
            if read_at:
                end = start + read_at.start()
            tags.take("syntax", text[start + len("syntax: "):end], start, end)
        elif rest.startswith("realized by: ") and cls == "construct":
            end = sentence_end(text, start, top)
            tags.take("syntax", text[start:end], start, end)
        elif rest.startswith("read: ") and cls == "construct":
            c = re.match(r"read: `([^`]+)`", rest)
            if not c:
                fail(row.where, "malformed `read:` tag")
            else:
                tags.take("read", c.group(1), start, start + c.end())
        elif re.match(r"since \d+\.\d+\b", rest):
            c = re.match(r"since (\d+\.\d+)", rest)
            tags.take("since", c.group(1), start, start + c.end())
        elif handler:
            parse_handler_tag(tags, start, rest)
    return tags


def parse_handler_tag(tags, start, rest):
    text, top = tags.text, tags.top
    shared = re.match(r"payload((?:, (?:bubbles|builtins|activation))+): ", rest)
    if shared:
        # "payload, bubbles, …: the event's": one clause for several columns.
        tags.unmappable("payload")
        for name in shared.group(1).split(", ")[1:]:
            tags.unmappable(name)
        tags.consumed = start + shared.end()
    elif rest.startswith("arguments"):
        c = re.match(r"arguments `([^`]+)`", rest)
        if c:
            tags.take("arguments", c.group(1), start, start + c.end())
        else:
            tags.unmappable("arguments")
    elif rest.startswith("payload"):
        c = re.match(r"payload (none\b|`[^`]+`)", rest)
        if c and c.group(1) == "none":
            tags.take("payload", None, start, start + c.end())
        elif c:
            tags.take("payload", c.group(1)[1:-1], start, start + c.end())
        else:
            tags.unmappable("payload")
    elif rest.startswith("bubbles"):
        c = re.match(r"bubbles (yes|no)\b", rest)
        if c:
            tags.take("bubbles", c.group(1) == "yes", start, start + c.end())
        else:
            tags.unmappable("bubbles")
    elif rest.startswith("builtins"):
        if rest.startswith("builtins —"):
            tags.take("builtins", [], start, start + len("builtins —"))
        elif rest.startswith("builtins:") or rest.startswith("builtins, "):
            end = sentence_end(text, start, top)
            stop = re.search(r"; activation\b", text[start:end])
            if stop:
                end = start + stop.start()
            value = text[start + len("builtins") + 1:end].strip()
            tags.take("builtins", split_top(value, ";"), start, end)
        else:
            tags.unmappable("builtins")
    elif rest.startswith("activation"):
        c = re.match(r"activation (yes|no|matching-press|inherit)\b", rest)
        if c:
            tags.take("activation", c.group(1), start, start + c.end())
        else:
            tags.unmappable("activation")


# ------------------------------------------------------------------- mapping


def column_type(row, functions):
    cls, raw = row.cls, row.type
    if cls == "function":
        if raw != "→ [L05]":
            fail(row.where, f"function type must point to [L05], found {raw!r}")
        name = row.path.rsplit(".", 1)[1]
        group = row.path.split(".")[2]
        found = functions.get(name)
        if not found:
            fail(row.where, "no signature in 05-expressions-types-functions §15")
            return None, False
        if found[0] != group:
            fail(row.where, f"signature is in group {found[0]!r}")
        return "; ".join(found[1]), found[2]
    if raw == "—":
        return None, False
    spans = re.findall(r"`([^`]+)`", raw)
    if not spans or plain(re.sub(r"`[^`]+`", "", raw).replace(";", "")):
        fail(row.where, f"type cell is not code: {raw!r}")
        return None, False
    return "; ".join(spans), False


def column_default(row):
    raw = row.default
    if raw == "—":
        return "none"
    return unquote(raw)


def parse_arguments(row, text):
    inner = text.strip()
    if not (inner.startswith("(") and inner.endswith(")")):
        fail(row.where, f"arguments must be parenthesized: {text!r}")
        return []
    out = []
    for part in split_top(inner[1:-1], ","):
        m = re.fullmatch(r"([a-z][a-z0-9\-]*): (.+?)(?: = (.+))?", part)
        if not m:
            fail(row.where, f"malformed argument {part!r}")
            continue
        name, ty, default = m.groups()
        out.append({"name": name, "type": ty, "default": default or "none", "required": default is None})
    return out


def map_rows(rows, functions, conventions):
    entries, by_path = [], {}
    for row in rows:
        if row.path in by_path:
            fail(row.where, "duplicate path")
            continue
        tags = parse_tags(row)
        cls = row.cls
        ty, env_from_l05 = column_type(row, functions)
        e = {
            "row": row, "path": row.path, "class": cls, "type": ty,
            "default": column_default(row),
            "static": "static" in tags.flags,
            "bind": tags.values.get("bind", "no"),
            "shorthand": None, "covers_names": [], "covers": [],
            "composite": [], "activators_names": [], "activators": [], "requires": [],
            "alternatives": [],
            "runtime": "resolved" if cls in ("leaf", "mode-group", "readout") else "no",
            "animatable": None,
            "frame": "frame" in tags.flags,
            "layout": "layout" in tags.flags,
            "global": "global" in tags.flags,
            "range": None,
            "key": None, "arguments": [], "payload": None, "bubbles": False, "builtins": [],
            "activation": "no",
            "conventions": [],
            "gesture": "gesture" in tags.flags,
            "permission": tags.values.get("permission"),
            "env": "env" in tags.flags,
            "syntax": None,
            "options": plain(row.options),
            "since": tags.values.get("since", "1.0"),
            "meaning": tags.meaning(),
            "tags": tags,
        }
        if e["global"] and cls != "readout":
            fail(row.where, "the `global` tag is only valid on a readout")
        if "eff" in tags.flags:
            e["runtime"] = "effective"
        if "no-read" in tags.flags:
            e["runtime"] = "no"
        if cls == "construct" and "read" in tags.values:
            e["type"] = tags.values["read"]
            e["runtime"] = "resolved"
        if row.path == "structure.each":
            # schema/00 §3.2: the construct written as a property line.
            e["type"] = "repeat"
        if cls == "handler":
            if ty != HANDLER_TYPE:
                fail(row.where, f"handler type must be `{HANDLER_TYPE}`")
            e["default"] = "none"
        if cls == "function" and e["env"] != env_from_l05:
            fail(row.where, "the `env` tag disagrees with the *env* marks of its signatures")
        # Range: `px only` and `range …` combine as `px, ≥ 0` (schema/00 §13.1).
        forms = []
        if "px only" in tags.flags:
            forms.append("px")
        if "range" in tags.values:
            forms.append(tags.values["range"])
        e["range"] = ", ".join(forms) if forms else None
        if "shorthand" in tags.values:
            parts = plain(tags.values["shorthand"]).split(" → ")
            if len(parts) != 2:
                fail(row.where, f"malformed shorthand {tags.values['shorthand']!r}")
            else:
                e["shorthand"] = parts[0].strip()
                e["covers_names"] = names_list(parts[1])
        if "composite" in tags.values:
            e["composite"] = names_list(tags.values["composite"])
        if "requires" in tags.values:
            e["requires"] = names_list(tags.values["requires"])
        if "activators" in tags.values:
            e["activators_names"] = names_list(tags.values["activators"])
        if "alternatives" in tags.values:
            e["alternatives"] = names_list(tags.values["alternatives"])
        if "conventions" in tags.values:
            e["conventions"] = [c.strip() for c in tags.values["conventions"].split(",")]
            for c in e["conventions"]:
                if c not in conventions:
                    fail(row.where, f"convention {c} is not in the catalogue of schema/03")
        if "syntax" in tags.values:
            e["syntax"] = unquote(tags.values["syntax"].strip())
        elif "op" in tags.values:
            e["syntax"] = ", ".join(tags.values["op"])
        if cls == "handler":
            key = tags.values.get("key")
            e["key"] = None if key in (None, "—") else key
            if "arguments" in tags.values:
                e["arguments"] = parse_arguments(row, tags.values["arguments"])
            if "payload" in tags.values and tags.values["payload"] is not None:
                e["payload"] = unquote(tags.values["payload"])
            e["bubbles"] = tags.values.get("bubbles", False)
            e["builtins"] = tags.values.get("builtins", [])
            e["activation"] = tags.values.get("activation", "no")
            # schema/00 §19.8: every ontology event writes `bubbles` and `activation`.
            if e["key"] is None:
                for needed in ("bubbles", "activation"):
                    if needed not in tags.written:
                        fail(row.where, f"event does not write `{needed}`")
        if cls == "leaf":
            e["animatable"] = "no-anim" not in tags.flags and row.file not in FILES_WITHOUT_ANIMATABLE_LEAVES
        else:
            e["animatable"] = False
        check_leftovers(e)
        entries.append(e)
        by_path[row.path] = e
    return entries, by_path


LEFTOVER = re.compile(
    r"`(no-anim|eff|no-read|frame|layout|static|env|gesture|px only|range [^`]+|bind [a-z]+|"
    r"shorthand [^`]+|activators: [^`]+|alternatives: [^`]+|syntax: [^`]+|permission [^`]+)`"
    r"|(?:^|[.;] )(composite|activators|alternatives|realized by|syntax): "
    r"|(?:^|[.;] )conventions C\d"
    r"|(?:^|[.;,] )(payload|bubbles|builtins|activation|arguments)\b")


def check_leftovers(e):
    """A tag left in `meaning` is a tag the generator failed to read."""
    tags = e["tags"]
    m = LEFTOVER.search(e["meaning"])
    if not m:
        return
    word = next((g for g in m.groups() if g), m.group(0))
    if word.split(" ")[0] in tags.skipped or word in tags.skipped:
        return
    if e["class"] != "handler" and word in ("payload", "bubbles", "builtins", "activation", "arguments"):
        return
    fail(e["row"].where, f"tag left in meaning: {m.group(0)!r} in {e['meaning']!r}")


def parent_of(path):
    return path.rsplit(".", 1)[0] if "." in path else None


def resolve_cover(path, name, by_path):
    """A shorthand's covered name: a child of the group (a sibling for an alias),
    or, when dotted (`min.width`, `rotate.z`), a path under the group's parent."""
    base = path if by_path[path]["class"] == "group" else parent_of(path)
    candidate = f"{parent_of(path)}.{name}" if "." in name else f"{base}.{name}"
    return candidate if candidate in by_path else None


def resolve_activator(path, name, by_path):
    """An activator: a child segment, or a full path (`motion.keyframes`)."""
    for candidate in (f"{path}.{name}", name):
        if candidate in by_path:
            return candidate
    return None


def link(entries, by_path, domains):
    # Pre-order, order and sort keys (schema/00 §5).
    stack, counters = [], {}
    for index, e in enumerate(entries):
        path = e["path"]
        parent = parent_of(path)
        while stack and stack[-1] != parent:
            stack.pop()
        if parent is not None and not stack:
            fail(e["row"].where, "listed outside its parent's subtree (not pre-order)")
            return
        n = counters.get(parent, 0) + 1
        counters[parent] = n
        e["order"] = n
        e["index"] = index
        if parent is None:
            if domains.get(path) != n:
                fail(e["row"].where, f"domain order {n} differs from its number {domains.get(path)} (schema/00 §4.1)")
            e["sort_key"] = [n]
        else:
            e["sort_key"] = by_path[parent]["sort_key"] + [n]
            if by_path[parent]["class"] == "leaf":
                fail(e["row"].where, "a leaf has a child (schema/00 §4.3)")
        stack.append(path)
    # Covers, composites and activators.
    for e in entries:
        path = e["path"]
        where = e["row"].where
        if e["covers_names"] and e["composite"]:
            fail(where, "both a shorthand and a composite")
        covers = []
        for name in e["covers_names"]:
            target = resolve_cover(path, name, by_path)
            if target is None or by_path[target]["class"] != "leaf":
                fail(where, f"shorthand covers {name!r}, which is not a leaf")
            else:
                covers.append(target)
        for name in e["composite"]:
            child = f"{path}.{name}"
            target = by_path.get(child)
            if target is None:
                fail(where, f"composite field {name!r} is not a child")
            elif target["class"] == "leaf":
                covers.append(child)
            elif target["class"] in ("group", "alias") and target["covers_names"]:
                covers.extend(c for c in (resolve_cover(child, n, by_path) for n in target["covers_names"]) if c)
            else:
                fail(where, f"composite field {name!r} is neither a leaf nor a shorthand")
        e["covers"] = sorted(set(covers), key=lambda p: by_path[p]["index"])
        for name in e["activators_names"]:
            target = resolve_activator(path, name, by_path)
            if target is None:
                fail(where, f"activator {name!r} is not a path")
            else:
                e["activators"].append(target)
    # References to a sibling's range ("as for `columns`").
    for e in entries:
        tags = e["tags"]
        if "range-ref" in tags.values:
            sibling = by_path.get(f"{parent_of(e['path'])}.{tags.values['range-ref']}")
            if sibling is None or sibling["range"] is None:
                fail(e["row"].where, "range refers to a sibling without a range")
            else:
                e["range"] = sibling["range"]
    # Group and alias animatability (schema/00 §2, §11 item 2).
    for e in entries:
        if e["class"] in ("group", "alias"):
            e["animatable"] = e["shorthand"] is not None and bool(e["covers"]) and all(
                by_path[c]["animatable"] for c in e["covers"])
    # Tokens (schema/00 §14 item 3): the facet offers a `token` form.
    for e in entries:
        e["tokens"] = re.search(r"\btoken\b(?!')", e["options"]) is not None
    for path, skipped in UNMAPPABLE.items():
        e = by_path.get(path)
        if e is None or e["tags"].skipped != skipped:
            fail(f"UNMAPPABLE[{path!r}]", "stale: the row no longer has these unmappable tags")


# ------------------------------------------------------------------ rendering


def rs(text):
    return '"' + text.replace("\\", "\\\\").replace('"', '\\"') + '"'


def rs_opt(text):
    return "None" if text is None else f"Some({rs(text)})"


def rs_list(items):
    return "&[" + ", ".join(rs(i) for i in items) + "]"


def render(entries):
    lines = [
        "// @generated by tools/gen_schema.py from docs/language/schema and",
        "// docs/language/05-expressions-types-functions.md §15. Do not edit.",
        "",
        "use super::{Activation, Bind, Class, Runtime, SchemaArgument, SchemaEntry};",
        "",
        "/// Every entry in ontology pre-order.",
        "pub(super) static ENTRIES: &[SchemaEntry] = &[",
    ]
    for e in entries:
        args = ", ".join(
            f"SchemaArgument {{ name: {rs(a['name'])}, ty: {rs(a['type'])}, default: {rs(a['default'])}, "
            f"required: {'true' if a['required'] else 'false'} }}" for a in e["arguments"])
        fields = [
            ("path", rs(e["path"])),
            ("class", f"Class::{CLASSES[e['class']]}"),
            ("ty", rs_opt(e["type"])),
            ("default", rs(e["default"])),
            ("is_static", str(e["static"]).lower()),
            ("bind", {"no": "Bind::No", "held": "Bind::Held", "edge": "Bind::Edge"}[e["bind"]]),
            ("shorthand", rs_opt(e["shorthand"])),
            ("covers", rs_list(e["covers"])),
            ("composite", rs_list(e["composite"])),
            ("activators", rs_list(e["activators"])),
            ("requires", rs_list(e["requires"])),
            ("alternatives", rs_list(e["alternatives"])),
            ("runtime", {"no": "Runtime::No", "resolved": "Runtime::Resolved", "effective": "Runtime::Effective"}[
                e["runtime"]]),
            ("animatable", str(e["animatable"]).lower()),
            ("frame", str(e["frame"]).lower()),
            ("layout", str(e["layout"]).lower()),
            ("range", rs_opt(e["range"])),
            ("key", rs_opt(e["key"])),
            ("arguments", f"&[{args}]"),
            ("payload", rs_opt(e["payload"])),
            ("bubbles", str(e["bubbles"]).lower()),
            ("builtins", rs_list(e["builtins"])),
            ("activation", f"Activation::{ACTIVATIONS[e['activation']]}"),
            ("conventions", rs_list(e["conventions"])),
            ("gesture", str(e["gesture"]).lower()),
            ("permission", rs_opt(e["permission"])),
            ("env", str(e["env"]).lower()),
            ("syntax", rs_opt(e["syntax"])),
            ("options", rs(e["options"])),
            ("tokens", str(e["tokens"]).lower()),
            ("since", rs(e["since"])),
            ("order", str(e["order"])),
            ("meaning", rs(e["meaning"])),
        ]
        lines.append("    SchemaEntry {")
        lines += [f"        {name}: {value}," for name, value in fields]
        lines.append("    },")
    lines += ["];", ""]
    lines += [
        "/// The sort-key tuple of each entry of `ENTRIES`, at the same index (schema/00 §5).",
        "pub(super) static SORT_KEYS: &[&[u16]] = &[",
    ]
    lines += ["    &[" + ", ".join(str(n) for n in e["sort_key"]) + "]," for e in entries]
    lines += ["];", ""]
    lines += ["/// The path of each entry of `ENTRIES`, at the same index.", "pub(super) static PATHS: &[&str] = &["]
    lines += [f"    {rs(e['path'])}," for e in entries]
    lines += ["];", ""]
    lines += [
        "/// Every path sorted by bytes, with its index in `ENTRIES`.",
        "pub(super) static BY_NAME: &[(&str, u16)] = &[",
    ]
    lines += [f"    ({rs(e['path'])}, {e['index']})," for e in sorted(entries, key=lambda e: e["path"].encode())]
    lines += ["];", ""]
    lines += ["/// Package-wide readouts marked `global` in the schema.", "pub(super) static GLOBAL_READOUTS: &[&str] = &["]
    lines += [f"    {rs(e['path'])}," for e in sorted(entries, key=lambda e: e["path"].encode()) if e["global"]]
    lines += ["];", ""]
    return "\n".join(lines)


def load_schema(docs):
    """The validated ontology model, shared by generated code and documentation."""
    errors.clear()
    model = read(os.path.join(docs, "language/schema/00-model.md"))
    interaction = read(os.path.join(docs, "language/schema/03-interaction-input.md"))
    l05 = read(os.path.join(docs, "language/05-expressions-types-functions.md"))
    domains = domain_numbers(model)
    functions = function_signatures(l05)
    entries, by_path = map_rows(rows(docs), functions, convention_ids(interaction))
    for name in functions:
        if not any(e["class"] == "function" and e["path"].endswith("." + name) for e in entries):
            fail("05-expressions-types-functions §15", f"`{name}` has no row in schema/04")
    if not errors:
        link(entries, by_path, domains)
    if errors:
        sys.exit("gen_schema: cannot map the spec:\n  " + "\n  ".join(errors))
    if len(entries) > 0xFFFF:
        sys.exit("gen_schema: too many entries for u16 indices")
    return entries, by_path


def main():
    args = sys.argv[1:]
    docs = os.path.join(ROOT, "docs")
    if "--docs" in args:
        docs = args[args.index("--docs") + 1]
    entries, _ = load_schema(docs)
    text = render(entries)
    if "--check" in args:
        current = read(OUT) if os.path.exists(OUT) else ""
        if current != text:
            sys.exit("table.rs is stale; run tools/gen_schema.py")
        return
    with open(OUT, "w", encoding="utf-8") as f:
        f.write(text)


if __name__ == "__main__":
    main()

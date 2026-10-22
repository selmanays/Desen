#!/usr/bin/env python3
"""Generate the property control catalogue from the normative schema.

Usage: python3 tools/gen-property-controls.py [--check]
The catalogue describes input forms; it does not change language or engine rules.
"""
import collections
import os
import re
import runpy
import sys

sys.dont_write_bytecode = True
import importlib.util
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SOURCE = runpy.run_path(str(ROOT / "scripts/paths.py"))["SOURCE"]

spec = importlib.util.spec_from_file_location("desen_schema", SOURCE / "tools/gen_schema.py")
schema = importlib.util.module_from_spec(spec)
spec.loader.exec_module(schema)


DOCS = str(SOURCE / "docs")
OUT = str(ROOT / "docs/property-controls.md")
REFERENCE = "../.desen/sdk/docs"
NUMERIC = {"number", "length", "duration", "angle", "Flex"}
PRIMITIVES = NUMERIC | {
    "boolean", "color", "text", "symbol", "any", "thing", "path", "font",
    "image", "file", "vector", "time", "expr", "datapath", "none",
}
CATEGORIES = {
    "boolean": "Boolean",
    "choice": "Sonlu seçenek",
    "numeric": "Sayı/birim",
    "color": "Renk",
    "text": "Metin",
    "mixed": "Karma",
    "raw": "Ham input",
}


def union_parts(text):
    """Split a type union without splitting nested collection or record types."""
    depth, start, parts = 0, 0, []
    for index, char in enumerate(text):
        if char in "([{<":
            depth += 1
        elif char in ")]}>":
            depth -= 1
        elif char == "|" and depth == 0:
            parts.append(text[start:index].strip())
            start = index + 1
    parts.append(text[start:].strip())
    return parts


def type_definitions():
    """Read named type definitions from their existing spec tables/code blocks."""
    definitions = {}
    paths = [os.path.join(DOCS, "language", "05-expressions-types-functions.md")]
    paths += [os.path.join(DOCS, "language/schema", name) for name in schema.DOMAIN_FILES]
    for path in paths:
        text = schema.read(path)
        for line in text.splitlines():
            if not line.startswith("|"):
                continue
            cells = schema.split_cells(line)
            if len(cells) < 2:
                continue
            name = re.fullmatch(r"`desen::([A-Z][A-Za-z0-9]*)`", cells[0])
            value = schema.unquote(cells[1])
            if name and cells[1].startswith("`") and cells[1].endswith("`"):
                definitions[name[1]] = value
        for block in re.findall(r"^```[^\n]*\n(.*?)^```", text, re.M | re.S):
            declarations = list(re.finditer(r"^([A-Z][A-Za-z0-9]*)\s*=\s*", block, re.M))
            for index, declaration in enumerate(declarations):
                end = declarations[index + 1].start() if index + 1 < len(declarations) else len(block)
                definitions[declaration[1]] = " ".join(block[declaration.end():end].split())
    return definitions


def branches(text, definitions, visited=()):
    """Expand optional/named types, retaining complex branches for raw input."""
    text = text.strip().removeprefix("desen::")
    if text.endswith("?"):
        return branches(text[:-1], definitions, visited)
    if text.startswith("(") and text.endswith(")"):
        return branches(text[1:-1], definitions, visited)
    parts = union_parts(text)
    if len(parts) > 1:
        return [item for part in parts for item in branches(part, definitions, visited)]
    if text in definitions and text not in visited:
        return branches(definitions[text], definitions, visited + (text,))
    return [text]


def writable_value(entry):
    return entry["class"] in {"leaf", "mode-group", "alias"} or (
        entry["class"] == "group" and bool(entry["shorthand"] or entry["composite"]))


def entry_type(entry):
    if entry["composite"]:
        return "record (" + ", ".join(entry["composite"]) + ")"
    return entry["type"] or entry["shorthand"] or "—"


def describe(entry, definitions):
    kinds, choices, literals, complex_types = set(), [], [], []
    for branch in branches(entry_type(entry), definitions):
        if branch == "boolean":
            kinds.add("boolean")
            choices += ["true", "false"]
        elif branch in NUMERIC:
            kinds.add("numeric")
            literals.append("fraction" if branch == "Flex" else branch)
        elif branch in {"color", "text"}:
            kinds.add(branch)
            literals.append(branch)
        elif re.fullmatch(r"[a-z][a-z0-9-]*", branch) and branch not in PRIMITIVES:
            kinds.add("choice")
            choices.append(branch)
        else:
            complex_types.append(branch)
    if not kinds:
        category = "raw"
    elif len(kinds) == 1 and not complex_types:
        category = next(iter(kinds))
    else:
        category = "mixed"
    choices = list(dict.fromkeys(choices))
    literals = list(dict.fromkeys(literals))
    # Values come only from the spec. Numeric example steps are not defaults.
    pieces = [", ".join(f"`{choice}`" for choice in choices)] if choices else []
    if literals:
        pieces.append("giriş: " + ", ".join(f"`{literal}`" for literal in literals))
    if entry["tokens"] and not entry["composite"]:
        pieces.append("uygun token")
    options = entry["options"]
    dynamic = [name for name in ("templates", "slots", "symbols", "things", "assets", "locales", "refs", "ids", "modes")
               if re.search(r"\b" + name + r"\b", options)]
    if dynamic:
        pieces.append("bağlama bağlı: " + ", ".join(f"`{name}`" for name in dynamic))
    if "numeric" in kinds and "steps " in options:
        pieces.append("şemadaki adımlar")
    complex_types = list(dict.fromkeys(complex_types))
    if complex_types:
        remaining = "; ".join(f"`{item}`" for item in complex_types)
    else:
        remaining = "—"
    return category, "; ".join(pieces) or "—", remaining


def cell(text):
    return text.replace("|", "\\|").replace("\n", " ")


def render(entries, definitions):
    properties = [entry for entry in entries if writable_value(entry)]
    descriptions = {entry["path"]: describe(entry, definitions) for entry in properties}
    counts = collections.Counter(descriptions[entry["path"]][0] for entry in properties)
    lines = [
        "---",
        "type: generated",
        "status: current",
        "scope: desen-app",
        "---",
        "",
        "# Property giriş biçimleri",
        "",
        "Bu katalog şemadaki değerleri giriş türlerine ayırır; hiçbir property kaldırılmaz. "
        "Dilde tanımlı bir girişin bugün App arayüzünde tamamlandığı anlamına gelmez. "
        "Uygulanan kontroller [UI kapsamında](version-1.md), runtime sınırı [engine kapsamında](../../../docs/engine-scope.md) anlatılır. "
        "Giriş kontrolü de sıradan Thing ve template tasarımıdır.",
        "",
        "<!-- tools/gen-property-controls.py tarafından şemadan üretilir. Elle düzenlemeyin. -->",
        "",
        "## Kullanım kuralları",
        "",
        "- **Boolean:** `true` / `false` seçilir. Açık/kapalı etiketi kullanılabilir; yazılan değer değişmez.",
        "- **Sonlu seçenek:** type’ın üyeleri dropdown’dan seçilir; örneğin `horizontal` / `vertical`.",
        "- **Sayı/birim:** değer ve gerekiyorsa birim yazılır (`24`, `24px`, `50%`, `200ms`, `45deg`). "
        "Şemadaki geçici `steps` listeleri normatif default veya bugün sunulan bir ölçek değildir. "
        "Token uygunluğu dilin type kuralıdır; bugünkü token desteği engine kapsamına tabidir.",
        "- **Renk:** renk kodu veya uygun token girilir. `Paint` ayrıca gradient kabul ettiği için karma alandır.",
        "- **Metin:** mevcut metin girişi korunur; dropdown serbest metnin yerini almaz.",
        "- **Karma:** sabit üyeler seçilebilir, literal kısmı uygun girişte yazılır. "
        "Örneğin genişlik `fill` / `fit` veya bir length; `focusable` `true` / `false` / `auto` olabilir.",
        "- **Ham input:** list, map, record, referans ve ifade gibi bu turda tek kontrolle tamamlanamayan biçimler mevcut input’ta kalır. "
        "Karma alanların bileşik dalları da korunur.",
        "- **Temizle:** property satırını kaldırır; tasarıma `none` yazmaz. Seçim açılması tasarıma bir değer atamaz.",
        "- Seçenekler Thing bağlamında checker'dan gelir. Screen root'unda `geometry.size`, `.width` ve `.height` için `fill` sunulmaz ve elle yazılırsa reddedilir; child ve template kullanımında korunur.",
        "- Bütün alanlarda mevcut ifade yazımı korunur. Bu belge ilişkili property’leri otomatik doldurmaz; "
        "geçerliliği gerçek checker belirler. Sınıflandırma, her alanın bugünkü engine’de uygulanmış olduğunu söylemez "
        "([engine kapsamı](../../../docs/engine-scope.md)).",
        "",
        "Kaynak: [şema modeli](../../../docs/language/schema/00-model.md) §3.1, §15.2–§15.3 ve "
        "[engine type’ları](../../../docs/language/05-expressions-types-functions.md) §4. "
        "Üretici `gen_schema.py` ile aynı satırları ve etiketleri okur. "
        "Group kısaltmaları ve composite satırlar da ayrı property olarak sayılır; alternatif başlıklar sayılmaz.",
        "",
        "Template instance’larının parameter alanları tasarımın kendi tanımından gelir; sabit ontology path’i değildir. "
        "Aynı giriş ayrımı, her parameter’ın bildirilen type’ına göre uygulanır.",
        "",
        "## Özet",
        "",
        "| Biçim | Satır sayısı |",
        "|---|---:|",
    ]
    lines += [f"| {label} | {counts[key]} |" for key, label in CATEGORIES.items()]
    lines += [f"| **Toplam değer property’si** | **{len(properties)}** |", "", "## Parent ve child sırasıyla bütün değer property’leri", ""]
    domains = list(dict.fromkeys(entry["path"].split(".")[0] for entry in properties))
    for domain in domains:
        lines += [f"### `{domain}`", "", "| Property | Type / kısa yazım | Biçim | Seçim veya literal giriş | Ham input’ta kalan dal |", "|---|---|---|---|---|"]
        for entry in properties:
            if entry["path"].split(".")[0] != domain:
                continue
            category, offered, remaining = descriptions[entry["path"]]
            lines.append(f"| `{entry['path']}` | `{cell(entry_type(entry))}` | {CATEGORIES[category]} | {cell(offered)} | {cell(remaining)} |")
        lines.append("")
    lines += ["## Bu turda ham input gerektiren alanların ayrı listesi", "", "Aşağıdaki alanlar tamamen veya bir dalıyla list/record/map, referans ya da bileşik yapı ister. "
              "Seçilebilir veya literal dalları yukarıdaki tabloda ayrıca gösterilir; hiçbir dal kaldırılmaz.", ""]
    for domain in domains:
        raw = [entry for entry in properties if entry["path"].split(".")[0] == domain and descriptions[entry["path"]][2] != "—"]
        if raw:
            lines += [f"### `{domain}`", ""]
            lines += [f"- `{entry['path']}`: {descriptions[entry['path']][2]}." for entry in raw]
            lines.append("")
    lines += ["## Davranış ve bildirim satırları", "", "Bunlar basit değer property’lerinden ayrıdır. "
              "Olaylar action veya action listesi, bildirimler ad/type/değer satırları, `structure.each` ise repeat yapısı kurar. "
              "Bu turda mevcut girişleri korunur; boolean/enum diye sınıflandırılmaz.", ""]
    for cls, label in (("handler", "Olay/handler"), ("declaration", "Bildirim"), ("construct", "Repeat")):
        subset = [entry for entry in entries if entry["class"] == cls and (cls != "construct" or entry["path"] == "structure.each")]
        lines += [f"### {label} ({len(subset)})", ""]
        lines += [f"- `{entry['path']}`." for entry in subset]
        lines.append("")
    behavior = [entry for entry in entries if entry["class"] in {"handler", "declaration"} or entry["path"] == "structure.each"]
    other = [entry for entry in entries if entry not in properties and entry not in behavior]
    other_counts = collections.Counter(entry["class"] for entry in other)
    lines += ["## Property olmayan ontology satırları", "", "Bu satırlar kaldırılmadı; yukarıdaki değer girişlerine dahil değiller. "
              "Readout’lar ölçülen değerlerdir, function/request satırları çağrı hedefleridir; "
              "değer tutmayan group ve alternative satırları hiyerarşiyi gösterir. "
              "Bütün satırlar [şemanın domain dosyalarında](../../../docs/language/schema/00-model.md#1-dosyalar-ve-satır-biçimi) kalır.", "", "| Şema class’ı | Satır sayısı |", "|---|---:|"]
    lines += [f"| `{cls}` | {count} |" for cls, count in sorted(other_counts.items())]
    lines += ["", f"Kapsam hesabı: **{len(properties)}** değer property’si + **{len(behavior)}** davranış/bildirim satırı + **{len(other)}** diğer satır = **{len(entries)}** ontology satırı.", ""]
    return "\n".join(lines).replace("../../../docs/", REFERENCE + "/")


def main():
    args = sys.argv[1:]
    if args not in ([], ["--check"]):
        sys.exit("usage: python3 tools/gen-property-controls.py [--check]")
    model = schema.read(os.path.join(DOCS, "language/schema/00-model.md"))
    interaction = schema.read(os.path.join(DOCS, "language/schema/03-interaction-input.md"))
    functions = schema.function_signatures(schema.read(os.path.join(DOCS, "language/05-expressions-types-functions.md")))
    entries, by_path = schema.map_rows(schema.rows(DOCS), functions, schema.convention_ids(interaction))
    if not schema.errors:
        schema.link(entries, by_path, schema.domain_numbers(model))
    if schema.errors:
        sys.exit("gen_property_controls: cannot map the spec:\n  " + "\n  ".join(schema.errors))
    text = render(entries, type_definitions())
    if args == ["--check"]:
        current = schema.read(OUT) if os.path.exists(OUT) else ""
        if current != text:
            sys.exit("property-controls.md is stale; run python3 tools/gen-property-controls.py")
    else:
        with open(OUT, "w", encoding="utf-8") as output:
            output.write(text)


if __name__ == "__main__":
    main()

#!/usr/bin/env python3
"""Generate `crates/ferrite-core/assets/base_dictionary.tsv` from upstream data.

Sources (all MIT, see `crates/ferrite-core/assets/licenses/`):
- pinyin-data / pinyin-data.txt (single character readings, tone marked):
  https://github.com/mozillazg/pinyin-data
- phrase-pinyin-data / large_pinyin.txt (phrase pinyin, tone marked):
  https://github.com/mozillazg/phrase-pinyin-data
- jieba / dict.txt (word frequencies):
  https://github.com/fxsjy/jieba

The downloaded files are renamed to `pinyin-data-char.txt`, `large_pinyin.txt`
and `jieba-dict.txt` in the source directory. Usage:

    python scripts/gen_dictionary.py --source-dir <dir> --output <tsv>

The output format is `pinyin<TAB>word<TAB>weight` with unmarked lowercase
pinyin, CJK-only words, positive jieba frequency as weight, at most 32 single
characters and 16 phrases per pinyin key, sorted by weight descending then
word. The generated file is checked in; re-run and compare before replacing
it so the modification stays reproducible.
"""

import argparse
import unicodedata
from collections import defaultdict
from pathlib import Path

MAX_SINGLES_PER_KEY = 32
MAX_PHRASES_PER_KEY = 16


def strip_tone(text: str) -> str:
    normalized = unicodedata.normalize("NFD", text.lower())
    return "".join(ch for ch in normalized if ch.isascii() and ch.isalpha())


def is_cjk_word(word: str) -> bool:
    return bool(word) and all("\u4e00" <= ch <= "\u9fff" for ch in word)


def load_frequencies(path: Path) -> dict[str, int]:
    frequencies: dict[str, int] = {}
    with path.open(encoding="utf-8") as source:
        for line in source:
            parts = line.strip().split(" ")
            if len(parts) >= 2 and parts[1].isdigit():
                frequencies.setdefault(parts[0], int(parts[1]))
    return frequencies


def load_entries(source_dir: Path, frequencies: dict[str, int]):
    entries: dict[str, dict[str, int]] = defaultdict(dict)
    singles = source_dir / "pinyin-data-char.txt"
    with singles.open(encoding="utf-8") as source:
        for line in source:
            line = line.split("#", 1)[0].strip()
            if not line or ":" not in line:
                continue
            code, readings = line.split(":", 1)
            code = code.strip()
            if not code.startswith("U+"):
                continue
            try:
                character = chr(int(code[2:], 16))
            except ValueError:
                continue
            if not is_cjk_word(character):
                continue
            weight = frequencies.get(character, 0)
            if weight <= 0:
                continue
            for reading in readings.strip().split(","):
                key = strip_tone(reading)
                if key and (character not in entries[key] or entries[key][character] < weight):
                    entries[key][character] = weight

    phrases = source_dir / "large_pinyin.txt"
    with phrases.open(encoding="utf-8") as source:
        for line in source:
            line = line.split("#", 1)[0].strip()
            if not line or ":" not in line:
                continue
            word, readings = line.split(":", 1)
            word = word.strip()
            if not is_cjk_word(word):
                continue
            key = "".join(strip_tone(part) for part in readings.strip().split())
            if not key or not key.isascii() or not key.isalpha():
                continue
            weight = frequencies.get(word, 0)
            if weight <= 0:
                continue
            old = entries[key].get(word)
            if old is None or old < weight:
                entries[key][word] = weight
    return entries


def write_dictionary(entries, output: Path) -> tuple[int, int]:
    lines: list[str] = []
    keys = 0
    for key in sorted(entries):
        items = sorted(entries[key].items(), key=lambda item: (-item[1], item[0]))
        singles = [(word, weight) for word, weight in items if len(word) == 1]
        phrases = [(word, weight) for word, weight in items if len(word) > 1]
        combined = singles[:MAX_SINGLES_PER_KEY] + phrases[:MAX_PHRASES_PER_KEY]
        combined.sort(key=lambda item: (-item[1], item[0]))
        for word, weight in combined:
            lines.append(f"{key}\t{word}\t{weight}")
        if combined:
            keys += 1
    output.parent.mkdir(parents=True, exist_ok=True)
    output.write_text("\n".join(lines) + "\n", encoding="utf-8", newline="\n")
    return keys, len(lines)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source-dir", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    frequencies = load_frequencies(args.source_dir / "jieba-dict.txt")
    entries = load_entries(args.source_dir, frequencies)
    keys, pairs = write_dictionary(entries, args.output)
    print(f"wrote {args.output}: {keys} keys, {pairs} entries")


if __name__ == "__main__":
    main()

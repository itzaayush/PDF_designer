"""Edits every paragraph of every test PDF and checks what a second program sees on the page.

    python tools/fidelity/score.py --cli target/release/pdfount-cli.exe --samples <folder> [--out report.json]

Each paragraph gets five edits: one letter changed, a letter the page lacks added, a word deleted, three words
added, a number replaced. The app saves each result; PDFium, which shares no code with the app, then says which
fonts the page uses, whether every letter shows, what moved and which pixels changed. qpdf (through pikepdf)
checks the file. Needs: pip install pypdfium2 pikepdf numpy
"""

import argparse
import collections
import ctypes
import json
import pathlib
import re
import subprocess
import sys
import tempfile

import numpy as np
import pikepdf
import pypdfium2 as pdfium
import pypdfium2.raw as raw

EDITS = ("letter", "new letter", "delete word", "add words", "number")
SCALE = 2.0
SPACES = " \t\r\n\u00a0\u00ad\u200b\ufeff\ufffe\x02"
Char = collections.namedtuple("Char", "text font left top right bottom x y")


def family(name):
    name = re.sub(r"^[A-Z]{6}\+", "", name)
    return re.sub(r"[-, ]?(PS)?(MT)?$", "", re.split(r"[-,]", name)[0]).replace(" ", "").lower()


class Page:
    """One page as PDFium reads and draws it; y grows downwards, in points."""

    def __init__(self, path, index):
        self.doc = pdfium.PdfDocument(path)
        self.page = self.doc[index]
        self.width, self.height = self.page.get_size()
        self.text = self.page.get_textpage()
        self._pixels = None

    def close(self):
        self.text.close()
        self.page.close()
        self.doc.close()

    def pixels(self):
        if self._pixels is None:
            bitmap = self.page.render(scale=SCALE, grayscale=False)
            self._pixels = bitmap.to_numpy()[:, :, :3].astype(np.int16)
        return self._pixels

    def chars(self):
        out = []
        box, x, y = raw.FS_RECTF(), ctypes.c_double(), ctypes.c_double()
        buffer, flags = ctypes.create_string_buffer(256), ctypes.c_int()
        for i in range(raw.FPDFText_CountChars(self.text)):
            text = chr(raw.FPDFText_GetUnicode(self.text, i))
            if text in SPACES or raw.FPDFText_IsGenerated(self.text, i) == 1:
                continue
            raw.FPDFText_GetLooseCharBox(self.text, i, box)
            raw.FPDFText_GetCharOrigin(self.text, i, x, y)
            size = raw.FPDFText_GetFontInfo(self.text, i, buffer, 256, flags)
            font = buffer.value.decode("utf-8", "replace") if size else ""
            out.append(
                Char(text, font, box.left, self.height - box.top, box.right, self.height - box.bottom, x.value, self.height - y.value)
            )
        return out


def inside(char, rect, reach=1.5):
    x, y = (char.left + char.right) / 2, (char.top + char.bottom) / 2
    return rect[0] - reach <= x <= rect[2] + reach and rect[1] - reach <= y <= rect[3] + reach


def blank(page, char):
    """A letter that leaves no ink where the page says it stands."""
    pixels = page.pixels()
    left, right = int(char.left * SCALE), int(char.right * SCALE) + 2
    top, bottom = int(char.top * SCALE), int(char.bottom * SCALE) + 2
    area = pixels[max(top, 0) : bottom, max(left, 0) : right]
    return area.size == 0 or int(area.max()) - int(area.min()) < 20


def draft(kind, text, page_text):
    words = [m for m in re.finditer(r"[^\W\d_]{3,}", text)]
    middle = words[len(words) // 2] if words else None
    if kind == "number":
        m = re.search(r"\d[\d,.]*\d|\d", text)
        if not m:
            return None
        return text[: m.start()] + re.sub(r"\d", lambda d: str((int(d.group()) + 3) % 10), m.group()) + text[m.end() :]
    if middle is None:
        return None
    if kind == "letter":
        at = middle.start() + 1
        pool = [c for c in "aeonrti" if c in text and c != text[at]] or [c for c in text if c.isalpha() and c != text[at]]
        return text[:at] + pool[0] + text[at + 1 :] if pool else None
    if kind == "new letter":
        latin = "zqxjkQZXJKWVYUwvy" if middle.group().isascii() else "थठढझघऔई"
        pool = [c for c in latin if c not in page_text]
        return text[: middle.start() + 1] + pool[0] + text[middle.start() + 1 :] if pool else None
    if kind == "delete word":
        if len(words) < 2:
            return None
        end = middle.end()
        while end < len(text) and text[end] == " ":
            end += 1
        return text[: middle.start()] + text[end:]
    extra = "on the desk " if middle.group().isascii() else "और यह भी "
    return text[: middle.start()] + extra + text[middle.start() :]


def run(cli, groups, folder):
    """The results of each group of steps. A group is made from its document's number; one that fails ends the
    app's run, so the next run starts behind it."""
    script, done = pathlib.Path(folder) / "steps.json", []
    while len(done) < len(groups):
        batch = [make(n) for n, make in enumerate(groups[len(done) :], 1)]
        script.write_text(json.dumps([s for steps in batch for s in steps], ensure_ascii=False), "utf-8")
        output = subprocess.run([cli, "run", "--script", str(script), "--report"], capture_output=True)
        try:
            report = json.loads(output.stdout.decode("utf-8"))["steps"]
        except (ValueError, KeyError):
            done.append([{"error": "crash: " + output.stderr.decode("utf-8", "replace")[-200:]}] * len(batch[0]))
            continue
        for steps in batch:
            results, report = report[: len(steps)], report[len(steps) :]
            done.append(results)
            if any(r["status"] == "error" for r in results):
                break
    return done


def value(step):
    result = step.get("result")
    if isinstance(result, list):
        result = result[0] if result else None
    return result if isinstance(result, dict) else {}


def squeeze(text):
    return re.sub(r"[\s\u00ad]+", "", text)


def judge(before, after_path, index, old, new_text, after_listing, count_before, edited):
    """The findings for one saved edit: an empty list means nobody can tell."""
    faults = []
    after = Page(after_path, index)
    try:
        chars_before, chars_after = before.chars(), after.chars()
        blocks = after_listing.get("paragraphs", [])
        wanted = squeeze(new_text)
        mine = [b for b in blocks if squeeze(b["editor_text"]) == wanted]
        if len(blocks) != count_before or not mine:
            faults.append("split")
        rect = max(mine, key=lambda b: -abs(b["rect"][1] - old["rect"][1]))["rect"] if mine else old["rect"]
        own = [c for c in chars_after if inside(c, rect)]
        expected = collections.Counter(squeeze("".join(c.text for c in chars_before)))
        expected.subtract(squeeze(old["editor_text"]))
        expected.update(wanted)
        got = collections.Counter(squeeze("".join(c.text for c in chars_after)))
        if any(expected[c] != got[c] for c in set(expected) | set(got)):
            faults.append("text")
        fonts = {family(c.font) for c in chars_before}
        strange = sorted({c.font or "(drawn)" for c in own if family(c.font) not in fonts})
        if strange:
            faults.append("font: " + ", ".join(strange))
        if any(blank(after, c) for c in own):
            faults.append("blank")
        rest_before = [c for c in chars_before if not inside(c, old["rect"])]
        rest_after = [c for c in chars_after if not inside(c, rect)]
        grown = max(0.0, (rect[3] - rect[1]) - (old["rect"][3] - old["rect"][1]))
        pushed = False
        if len(rest_before) == len(rest_after):
            for a, b in zip(rest_before, rest_after):
                if a.text != b.text:
                    continue
                if abs(a.x - b.x) > 0.05 or (abs(a.y - b.y) > 0.05 and not (grown and 0 < b.y - a.y <= grown + 1.0)):
                    faults.append("moved")
                    break
                pushed |= b.y - a.y > 0.05
        for c in own:
            if any(
                min(c.right, d.right) - max(c.left, d.left) > 0.8 and min(c.y, d.y) > max(c.y, d.y) - 0.45 * (c.bottom - c.top)
                for d in rest_after
                if abs(c.y - d.y) < 0.45 * (c.bottom - c.top)
            ):
                faults.append("overlap")
                break
        if not pushed:
            a, b = before.pixels(), after.pixels()
            if a.shape == b.shape:
                differs = np.abs(a - b).max(axis=2) > 12
                for r in (old["rect"], rect):
                    x0, y0 = int((r[0] - 3) * SCALE), int((r[1] - 3) * SCALE)
                    x1, y1 = int((r[2] + 3) * SCALE) + 1, int((r[3] + 3) * SCALE) + 1
                    differs[max(y0, 0) : y1, max(x0, 0) : x1] = False
                if differs.any():
                    faults.append(f"pixels: {int(differs.sum())}")
            else:
                faults.append("page size")
    finally:
        after.close()
    try:
        with pikepdf.open(after_path) as pdf:
            problems = pdf.check_pdf_syntax()
        if problems and not edited["had_problems"]:
            faults.append("file: " + str(problems[0])[:80])
    except pikepdf.PdfError as error:
        faults.append(f"file: {error}"[:90])
    return faults


def score(cli, sample, folder, pages):
    with pikepdf.open(sample) as pdf:
        total, had_problems = len(pdf.pages), bool(pdf.check_pdf_syntax())
    rows = []
    for index in range(min(total, pages)):
        def listed(path, page=index + 1):
            return lambda n: [{"tool": "doc_open", "args": {"path": str(path)}}, {"tool": "text_paragraphs", "args": {"doc": n, "page": page}}]

        paragraphs = value(run(cli, [listed(sample)], folder)[0][1]).get("paragraphs", [])
        before = Page(sample, index)
        page_text = "".join(c.text for c in before.chars())
        groups, plan = [], []
        for paragraph in paragraphs:
            for kind in EDITS:
                new = draft(kind, paragraph["editor_text"], page_text)
                if new is None or new == paragraph["editor_text"]:
                    continue
                out = pathlib.Path(folder) / f"{sample.stem}-{index}-{paragraph['paragraph']}-{EDITS.index(kind)}.pdf"
                groups.append(
                    lambda n, page=index + 1, number=paragraph["paragraph"], new=new, out=str(out): listed(sample)(n)
                    + [
                        {"tool": "text_edit", "args": {"doc": n, "page": page, "paragraph": number, "text": new}},
                        {"tool": "doc_save", "args": {"doc": n, "path": out}},
                    ]
                )
                plan.append((paragraph, kind, new, out))
        results = run(cli, groups, folder)
        saved = [p[3] for p in plan if p[3].exists()]
        after = {str(out): value(r[-1]) for out, r in zip(saved, run(cli, [listed(out) for out in saved], folder))}
        for (paragraph, kind, new, out), steps in zip(plan, results):
            step = next((s for s in steps if s.get("error")), steps[min(2, len(steps) - 1)])
            row = {"file": sample.name, "page": index + 1, "paragraph": paragraph["paragraph"], "edit": kind, "text": paragraph["text"][:60]}
            reply = value(step)
            if not out.exists() or step.get("error"):
                row["refused"] = str(step.get("error") or "not saved")[:160]
            else:
                row["match"] = reply.get("font_match") or reply.get("paragraph", {}).get("font_match")
                row["growth"] = out.stat().st_size - sample.stat().st_size
                row["faults"] = judge(before, str(out), index, paragraph, new, after[str(out)], len(paragraphs), {"had_problems": had_problems})
                out.unlink()
            rows.append(row)
        before.close()
    return rows


def table(rows):
    lines = ["| File | Edits | Unnoticeable | Own font | One block | No blanks | Text right | Nothing moved | Largest growth |", "|---|---|---|---|---|---|---|---|---|"]
    files = list(dict.fromkeys(r["file"] for r in rows))
    for name in files + ["**All**"]:
        mine = [r for r in rows if name in (r["file"], "**All**")]
        done = [r for r in mine if "faults" in r]

        def without(*words):
            return sum(not any(f.startswith(w) for w in words for f in r["faults"]) for r in done)

        growth = max((r["growth"] for r in done), default=0) / 1024
        n = len(mine)
        cells = [sum(not r["faults"] for r in done), without("font"), without("split"), without("blank"), without("text"), without("moved", "overlap", "pixels", "page")]
        lines.append(f"| {name} | {n} | " + " | ".join(f"{100 * c / n:.0f}%" if n else "-" for c in cells) + f" | {growth:.0f} KB |")
    return "\n".join(lines)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--cli", required=True)
    parser.add_argument("--samples", required=True, type=pathlib.Path)
    parser.add_argument("--only", default="", help="part of a file name")
    parser.add_argument("--pages", type=int, default=1, help="pages of each file to edit")
    parser.add_argument("--out", type=pathlib.Path)
    parser.add_argument("--least", type=float, default=0, help="fail below this percentage of unnoticeable edits")
    parser.add_argument("--faults", type=int, default=0, help="print this many faulty edits")
    options = parser.parse_args()
    rows = []
    for sample in sorted(options.samples.glob("*.pdf")):
        if options.only in sample.name:
            with tempfile.TemporaryDirectory(prefix="pdfount-score-") as folder:
                rows += score(options.cli, sample.resolve(), folder, options.pages)
    if not rows:
        raise SystemExit("no test PDFs found")
    print(table(rows))
    causes = collections.Counter(f.split(":")[0] for r in rows for f in r.get("faults", [])) + collections.Counter("refused" for r in rows if "refused" in r)
    print("\nFaults:", ", ".join(f"{k} {n}" for k, n in causes.most_common()) or "none")
    for r in [r for r in rows if r.get("faults") or "refused" in r][: options.faults]:
        print(f"  {r['file']} p{r['page']} #{r['paragraph']} {r['edit']}: {r.get('faults') or r['refused']} | {r['text']}")
    if options.out:
        options.out.write_text(json.dumps(rows, ensure_ascii=False, indent=1), "utf-8")
    good = 100 * sum(r.get("faults") == [] for r in rows) / len(rows)
    if good < options.least:
        sys.exit(f"{good:.1f}% unnoticeable, below the accepted {options.least}%")


if __name__ == "__main__":
    sys.stdout.reconfigure(encoding="utf-8")
    main()

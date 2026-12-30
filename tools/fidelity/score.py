"""Edits every paragraph of every test PDF and checks what a second program sees on the page.

    python tools/fidelity/score.py --cli target/release/pdfount-cli.exe --samples <folder> [--out report.json]

Each paragraph gets seven edits: one letter changed, a letter the page lacks added, a word deleted, three words
added, a number replaced, a long sentence added so that rows are pushed down, and a second edit of a file that was
edited, saved and opened again. The app saves each result; PDFium, which shares no code with the app, then says
which fonts the page uses, whether every letter shows, what moved and which pixels changed. qpdf (through pikepdf)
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
import unicodedata

import numpy as np
import pikepdf
import pypdfium2 as pdfium
import pypdfium2.raw as raw

EDITS = ("letter", "new letter", "delete word", "add words", "number", "long text")
AGAIN = "edit again"
SCALE = 2.0
SPACES = " \t\r\n\u00a0\u00ad\u200b\ufeff\ufffe\x02"
Char = collections.namedtuple("Char", "text font left top right bottom x y")


def family(name):
    name = re.sub(r"^[A-Z]{6}\+", "", name)
    return re.sub(r"[-, ]?(PS)?(MT)?$", "", re.split(r"[-,]", name)[0]).replace(" ", "").lower()


def visible(o):
    """The box of a page object that its clips leave to be seen."""
    left, bottom, right, top = o.get_bounds()
    clip = raw.FPDFPageObj_GetClipPath(o.raw)
    x, y = ctypes.c_float(), ctypes.c_float()
    for path in range(max(raw.FPDFClipPath_CountPaths(clip), 0) if clip else 0):
        points = []
        for segment in range(raw.FPDFClipPath_CountPathSegments(clip, path)):
            if raw.FPDFPathSegment_GetPoint(raw.FPDFClipPath_GetPathSegment(clip, path, segment), x, y):
                points.append((x.value, y.value))
        if points:
            left, right = max(left, min(p[0] for p in points)), min(right, max(p[0] for p in points))
            bottom, top = max(bottom, min(p[1] for p in points)), min(top, max(p[1] for p in points))
    return left, bottom, right, top


def is_white(o):
    """Whether a page object is a path filled with white, without an outline."""
    if o.type != raw.FPDF_PAGEOBJ_PATH:
        return False
    mode, stroke, colour = ctypes.c_int(), ctypes.c_int(), [ctypes.c_uint() for _ in range(4)]
    raw.FPDFPath_GetDrawMode(o.raw, mode, stroke)
    raw.FPDFPageObj_GetFillColor(o.raw, *colour)
    return bool(mode.value) and not stroke.value and all(c.value >= 254 for c in colour[:3])


class Page:
    """One page as PDFium reads and draws it; y grows downwards, in points."""

    def __init__(self, path, index):
        self.doc = pdfium.PdfDocument(path)
        self.page = self.doc[index]
        self.width, self.height = self.page.get_size()
        # The visible part of the page starts anywhere.
        self.left, _, _, self.top = self.page.get_cropbox()
        self.text = self.page.get_textpage()
        self._pixels = None
        self._chars = None
        self._crowded = None

    def close(self):
        self.text.close()
        self.page.close()
        self.doc.close()

    def pixels(self):
        if self._pixels is None:
            bitmap = self.page.render(scale=SCALE, grayscale=False)
            self._pixels = bitmap.to_numpy()[:, :, :3].astype(np.int16)
        return self._pixels

    def shapes(self):
        """Lines, boxes and pictures, by kind and place: what shows of them. White paper painted white doesn't."""
        kinds = (raw.FPDF_PAGEOBJ_PATH, raw.FPDF_PAGEOBJ_IMAGE, raw.FPDF_PAGEOBJ_SHADING)
        places = [(o.type, visible(o)) for o in self.page.get_objects(filter=kinds, max_depth=1) if not is_white(o)]
        places = [(kind, box) for kind, box in places if box[0] <= box[2] and box[1] <= box[3]]
        return [(kind, box[0] - self.left, self.top - box[3], box[2] - self.left, self.top - box[1]) for kind, box in places]

    def crowded(self):
        if self._crowded is None:
            self._crowded = crowded(self.chars())
        return self._crowded

    def chars(self):
        if self._chars is None:
            self._chars = self._read()
        return self._chars

    def _read(self):
        out = []
        box, x, y = raw.FS_RECTF(), ctypes.c_double(), ctypes.c_double()
        buffer, flags = ctypes.create_string_buffer(256), ctypes.c_int()
        for i in range(raw.FPDFText_CountChars(self.text)):
            # PDFium reads the hyphen a row ends in as a mark of its own.
            text = chr(raw.FPDFText_GetUnicode(self.text, i)).replace("\x02", "-")
            if text in SPACES or raw.FPDFText_IsGenerated(self.text, i) == 1:
                continue
            raw.FPDFText_GetLooseCharBox(self.text, i, box)
            raw.FPDFText_GetCharOrigin(self.text, i, x, y)
            size = raw.FPDFText_GetFontInfo(self.text, i, buffer, 256, flags)
            font = buffer.value.decode("utf-8", "replace") if size else ""
            place = (box.left - self.left, self.top - box.top, box.right - self.left, self.top - box.bottom)
            out.append(Char(text, font, *place, x.value - self.left, self.top - y.value))
        return out


def inside(char, rect, reach=1.5):
    x, y = (char.left + char.right) / 2, (char.top + char.bottom) / 2
    return rect[0] - reach <= x <= rect[2] + reach and rect[1] - reach <= y <= rect[3] + reach


def blank(page, char):
    """A letter that leaves no ink where the page says it stands."""
    pixels = page.pixels()
    left, right = int(char.left * SCALE), int(char.right * SCALE) + 2
    top, bottom = int(char.top * SCALE), int(char.bottom * SCALE) + 2
    if char.text.isalnum():
        # Every letter has ink just above its baseline, where the rows around it have none.
        top, bottom = int((char.y - 0.4 * (char.bottom - char.top)) * SCALE), int(char.y * SCALE) + 1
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
    latin = middle.group().isascii()
    if kind == "long text":
        extra = (
            "and then the whole team met again in the large room at the end of the hall to agree on what has to come next "
            if latin
            else "और फिर पूरी टीम बड़े कमरे में दोबारा मिली ताकि सब मिलकर तय कर सकें कि आगे का काम कैसे होगा "
        )
    else:
        extra = "on the desk " if latin else "और यह भी "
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


def crowded(chars):
    """How many pairs of letters are printed over each other, or stand in rows too close to read. Letters of one glyph
    (fi, क्ष) and vowel signs don't count."""
    chars = [c for c in chars if not unicodedata.category(c.text).startswith("M")]
    if not chars:
        return 0
    letters = np.array([(c.left, c.right, c.x, c.y, c.bottom - c.top) for c in chars])
    letters = letters[np.argsort(letters[:, 3], kind="stable")]
    left, right, x, y, tall = letters.T
    pairs, step = 0, 256
    for start in range(0, len(chars), step):
        # The letters of this part, and those after them in rows close enough to touch.
        a = slice(start, min(start + step, len(chars)))
        b = slice(start, int(np.searchsorted(y, y[a.stop - 1] + 0.65 * tall[a].max(), "right")))
        shared = np.minimum(right[a][:, None], right[b]) - np.maximum(left[a][:, None], left[b])
        narrower = np.minimum((right - left)[a][:, None], (right - left)[b])
        row = np.abs(y[a][:, None] - y[b]) < 0.65 * tall[a][:, None]
        pairs += int(np.triu(row & (shared > 0.4 * narrower) & (narrower > 0) & (np.abs(x[a][:, None] - x[b]) > 0.01), 1).sum())
    return pairs


def bounds(rects):
    return [min(r[0] for r in rects), min(r[1] for r in rects), max(r[2] for r in rects), max(r[3] for r in rects)]


def meet(a, b, reach):
    return a[0] - reach < b[2] and b[0] < a[2] + reach and a[1] - reach < b[3] and b[1] < a[3] + reach


def drawings(boxes):
    """Which drawing each box belongs to: rules and boxes that touch each other, like those of a table, are one."""
    part = list(range(len(boxes)))
    for i, box in enumerate(boxes):
        for j in range(i):
            if part[i] != part[j] and meet(box, boxes[j], 3.6):
                part = [part[i] if p == part[j] else p for p in part]
    return part


def disturbed(before, after, chars_before, chars_after, old_rect, rect):
    """What changed around the edited paragraph. Rows below it may move down, all by the same amount. A drawing that
    reaches them, such as a table, goes along: what is below the paragraph moves down, what runs past it gets longer.
    Everything else has to stay."""
    faults = []
    rest_before = [c for c in chars_before if not inside(c, old_rect)]
    rest_after = [c for c in chars_after if not inside(c, rect)]
    grown = max(0.0, (rect[3] - rect[1]) - (old_rect[3] - old_rect[1]))
    push, pushed = 0.0, []
    if len(rest_before) == len(rest_after):
        pairs = [(a, b) for a, b in zip(rest_before, rest_after) if a.text == b.text]
        steps = [b.y - a.y for a, b in pairs if abs(b.y - a.y) > 0.05]
        if any(abs(a.x - b.x) > 0.05 for a, b in pairs) or (steps and not (max(steps) - min(steps) < 0.3 and 0 < max(steps) <= grown + 1.0)):
            faults.append("moved")
        elif steps:
            push = steps[0]
            pushed = [a for a, b in pairs if abs(b.y - a.y) > 0.05]
    if after.crowded() > before.crowded():
        faults.append("overlap")
    if any(c.bottom > after.height + 1 or c.right > after.width + 1 for c in chars_after) and not any(
        c.bottom > before.height + 1 or c.right > before.width + 1 for c in chars_before
    ):
        faults.append("off the page")
    free = [old_rect, rect]
    if pushed:
        band = bounds([(c.left, c.top, c.right, c.bottom) for c in pushed])
        free += [band, [band[0], band[1] + push, band[2], band[3] + push]]
        cut = old_rect[3] - 2.8
        shapes, now = before.shapes(), after.shapes()
        part = drawings([s[1:] for s in shapes])
        whole = {p: bounds([s[1:] for s, q in zip(shapes, part) if q == p]) for p in set(part)}
        along = {p for p, box in whole.items() if meet(box, band, 3) or meet(box, old_rect, 3)}
        for (kind, left, top, right, bottom), p in zip(shapes, part):
            underline = bottom - top < 2.2 and old_rect[0] - 3 <= left and right <= old_rect[2] + 3 and old_rect[1] <= top and bottom <= old_rect[3] + 1.5
            if underline:
                continue
            place = (left, top + (push if p in along and top > cut else 0), right, bottom + (push if p in along and bottom > cut else 0))
            if not any(s[0] == kind and all(abs(a - b) < 0.5 for a, b in zip(s[1:], place)) for s in now):
                faults.append("left behind" if p in along else "shape moved")
                break
        free += [[left, top, right, bottom + push] for left, top, right, bottom in (whole[p] for p in along)]
    a, b = before.pixels(), after.pixels()
    if a.shape != b.shape:
        return faults + ["page size"]
    differs = np.abs(a - b).max(axis=2) > 12
    for r in free:
        x0, y0 = int((r[0] - 3) * SCALE), int((r[1] - 3) * SCALE)
        x1, y1 = int((r[2] + 3) * SCALE) + 1, int((r[3] + 3) * SCALE) + 1
        differs[max(y0, 0) : max(y1, 0), max(x0, 0) : max(x1, 0)] = False
    if differs.any():
        faults.append(f"pixels: {int(differs.sum())}")
    return faults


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
        # Hidden text can stand under the paragraph: only letters that were to be seen count.
        if sum(blank(after, c) for c in own) > sum(blank(before, c) for c in chars_before if inside(c, old["rect"])):
            faults.append("blank")
        faults += disturbed(before, after, chars_before, chars_after, old["rect"], rect)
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


def opened(path, page):
    return lambda n: [{"tool": "doc_open", "args": {"path": str(path)}}, {"tool": "text_paragraphs", "args": {"doc": n, "page": page}}]


def attempt(cli, folder, page, tries):
    """Makes, saves and judges edits, each given as (file, its Page, its paragraphs, the paragraph, kind, new text, had problems)."""
    groups, outs = [], []
    for at, (source, _, _, paragraph, kind, new, _) in enumerate(tries):
        out = pathlib.Path(folder) / f"{kind.replace(' ', '-')}-{page}-{at}.pdf"
        outs.append(out)
        groups.append(
            lambda n, source=source, number=paragraph["paragraph"], new=new, out=str(out): opened(source, page)(n)
            + [
                {"tool": "text_edit", "args": {"doc": n, "page": page, "paragraph": number, "text": new}},
                {"tool": "doc_save", "args": {"doc": n, "path": out}},
            ]
        )
    results = run(cli, groups, folder)
    saved = [out for out in outs if out.exists()]
    after = {out: value(r[-1]) for out, r in zip(saved, run(cli, [opened(out, page) for out in saved], folder))}
    rows = []
    for (source, before, paragraphs, paragraph, kind, new, had_problems), out, steps in zip(tries, outs, results):
        step = next((s for s in steps if s.get("error")), steps[min(2, len(steps) - 1)])
        row = {"page": page, "paragraph": paragraph["paragraph"], "edit": kind, "text": paragraph["text"][:60]}
        reply = value(step)
        if not out.exists() or step.get("error"):
            row["refused"] = str(step.get("error") or "not saved")[:160]
        else:
            row["match"] = reply.get("font_match") or reply.get("paragraph", {}).get("font_match")
            row["growth"] = out.stat().st_size - pathlib.Path(source).stat().st_size
            row["faults"] = judge(before, str(out), page - 1, paragraph, new, after[out], len(paragraphs), {"had_problems": had_problems})
        rows.append((row, out, after.get(out, {})))
    return rows


def score(cli, sample, folder, pages):
    with pikepdf.open(sample) as pdf:
        total, had_problems = len(pdf.pages), bool(pdf.check_pdf_syntax())
    rows = []
    for index in range(min(total, pages)):
        paragraphs = value(run(cli, [opened(sample, index + 1)], folder)[0][1]).get("paragraphs", [])
        before = Page(sample, index)
        page_text = "".join(c.text for c in before.chars())
        tries = []
        for paragraph in paragraphs:
            for kind in EDITS:
                new = draft(kind, paragraph["editor_text"], page_text)
                if new is not None and new != paragraph["editor_text"]:
                    tries.append((sample, before, paragraphs, paragraph, kind, new, had_problems))
        first = attempt(cli, folder, index + 1, tries)
        before.close()
        rows += [row for row, _, _ in first]
        second = []
        for (row, out, listing), (_, _, _, _, kind, new, _) in zip(first, tries):
            if kind != "add words" or "faults" not in row:
                continue
            blocks = listing.get("paragraphs", [])
            block = next((b for b in blocks if squeeze(b["editor_text"]) == squeeze(new)), None)
            newer = block and draft("letter", block["editor_text"], page_text)
            if newer:
                second.append((out, Page(str(out), index), blocks, block, AGAIN, newer, had_problems))
        rows += [row for row, _, _ in attempt(cli, folder, index + 1, second)]
        for _, page, *_ in second:
            page.close()
        for path in pathlib.Path(folder).glob("*.pdf"):
            path.unlink()
    return [{"file": sample.name, **row} for row in rows]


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
        cells = [sum(not r["faults"] for r in done), without("font"), without("split"), without("blank"), without("text"), without("moved", "overlap", "off", "left", "shape", "pixels", "page")]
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
    kinds = {k: [r for r in rows if r["edit"] == k] for k in (*EDITS, AGAIN)}
    print("\nBy edit:", ", ".join(f"{k} {100 * sum(r.get('faults') == [] for r in mine) / len(mine):.0f}%" for k, mine in kinds.items() if mine))
    print("Faults:", ", ".join(f"{k} {n}" for k, n in causes.most_common()) or "none")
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

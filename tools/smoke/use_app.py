"""Uses the finished app once, as a person would: opens a PDF, clicks into the text, types, saves and quits. Then a second
PDF program looks for the new words in the file.

    pip install pypdfium2
    python tools/smoke/use_app.py path/to/pdfount[.exe]
"""

import json
import os
import pathlib
import secrets
import socket
import subprocess
import sys
import tempfile
import time

import pypdfium2 as pdfium

LINES = ["The first test page of PDFount has", "seven rows of plain words, so that", "a click in the middle of the window", "always lands on some of them. Then", "one more word is typed, the file is", "saved, and another program reads it", "to see if the word has arrived."]


def document():
    rows = "".join(f"({line}) Tj 0 -30 Td " for line in LINES)
    content = f"BT /F1 20 Tf 30 230 Td {rows}ET"
    objects = [
        "<</Type/Catalog/Pages 2 0 R>>",
        "<</Type/Pages/Kids[3 0 R]/Count 1>>",
        "<</Type/Page/Parent 2 0 R/MediaBox[0 0 400 270]/Contents 4 0 R/Resources<</Font<</F1 5 0 R>>>>>>",
        f"<</Length {len(content)}>>\nstream\n{content}\nendstream",
        "<</Type/Font/Subtype/Type1/BaseFont/Helvetica/Encoding/WinAnsiEncoding>>",
    ]
    out, places = "%PDF-1.7\n", []
    for number, body in enumerate(objects, 1):
        places.append(len(out))
        out += f"{number} 0 obj\n{body}\nendobj\n"
    table = "".join(f"{place:010} 00000 n \n" for place in places)
    return f"{out}xref\n0 6\n0000000000 65535 f \n{table}trailer\n<</Size 6/Root 1 0 R>>\nstartxref\n{len(out)}\n%%EOF\n".encode()


class App:
    def __init__(self, exe, pdf, folder):
        token, port = secrets.token_hex(32), 4391
        env = dict(os.environ, PDFCRAFT_CONFIG_DIR=str(folder / "settings"))
        self.process = subprocess.Popen([exe, "--control", str(port), "--control-token", token, str(pdf)], env=env)
        self.lines = self.until(lambda: self.connect(port), 90)
        self.call("auth", token=token)

    def connect(self, port):
        if self.process.poll() is not None:
            raise SystemExit(f"the app ended at once, with exit code {self.process.returncode}")
        try:
            connection = socket.create_connection(("127.0.0.1", port), 60)
        except OSError:
            return None
        return connection.makefile("rw", encoding="utf-8", newline="\n")

    def call(self, method, **params):
        self.lines.write(json.dumps({"id": 1, "method": method, "params": params}) + "\n")
        self.lines.flush()
        reply = json.loads(self.lines.readline())
        if not reply.get("ok", True) or reply.get("error"):
            raise SystemExit(f"{method}: {reply}")
        return reply.get("result")

    def state(self):
        return self.call("ui.state")

    @staticmethod
    def until(ready, seconds):
        end = time.monotonic() + seconds
        while time.monotonic() < end:
            found = ready()
            if found:
                return found
            time.sleep(0.1)
        raise SystemExit("the app did not get there in time")


def main():
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as folder:
        folder = pathlib.Path(folder)
        pdf = folder / "first.pdf"
        pdf.write_bytes(document())
        started = time.monotonic()
        app = App(sys.argv[1], pdf, folder)
        try:
            app.until(lambda: app.state()["active"], 60)
            print(f"opened a PDF after {time.monotonic() - started:.1f} s")
            app.call("ui.click", label="Edit")
            time.sleep(1)
            left, top, right, bottom = app.state()["active"]["viewport"]
            app.call("ui.click", x=(left + right) / 2, y=(top + bottom) / 2)
            time.sleep(1)
            app.call("ui.type", text="zebra")
            app.call("ui.key", key="Enter", command=True)
            app.until(lambda: app.state()["documents"][0]["dirty"], 20)
            app.call("ui.key", key="S", command=True)
            app.until(lambda: not app.state()["documents"][0]["dirty"], 20)
            app.call("ui.quit")
            app.process.wait(30)
        finally:
            app.process.kill()
        text = pdfium.PdfDocument(str(pdf))[0].get_textpage().get_text_range()
        if "zebra" not in text or "first test page" not in text:
            raise SystemExit(f"the saved file reads: {text!r}")
        print("typed a word, saved it, and found it in the file")


main()
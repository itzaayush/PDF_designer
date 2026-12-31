<p align="center">
  <img src="docs/images/banner.svg" alt="PDFount. Edit a PDF. Keep its fonts." width="100%">
</p>

<p align="center">
  PDFount is a PDF editor for Windows and Apple Silicon Macs.<br>
  Click on the text, type, and the page still looks like the original: same font, same size, same layout.<br>
  It is free, needs no account, and works without the internet.
</p>

<p align="center">
  <a href="#get-pdfount"><b>Get PDFount</b></a> ·
  <a href="#how-exact-is-it">How exact is it?</a> ·
  <a href="#what-it-does">What it does</a> ·
  <a href="#shortcuts">Shortcuts</a> ·
  <a href="#questions">Questions</a>
</p>

<p align="center">
  <img src="docs/images/before-after.png" alt="A page before and after an edit. The second paragraph has new words in the same font, and nothing else on the page moved." width="100%">
</p>
<p align="center"><sub>Only the second paragraph was retyped. This is the saved file, drawn by a different PDF program.</sub></p>

## How exact is it?

A PDF usually carries only the letters its text used. When you type a new one, most editors switch to another font. PDFount looks for the right letter first, and tells you what it found **before** you type.

| It says | The new letters come from |
|---|---|
| **Exact** | The font in the PDF, or the same font on your computer |
| **Close match** | A free font drawn to the same widths, so lines stay where they are |
| **Substitute** | The nearest similar font. PDFount asks first, and names the font that would make it exact |

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/app-dark.png">
  <img src="docs/images/app-light.png" alt="PDFount with a paragraph open for typing. The panel beside the page says: Calibri, Exact." width="100%">
</picture>

What you see while you type is what gets saved. When a paragraph grows, what is below it moves down, tables and pictures included.

**Measured, not promised.** A script makes real edits to PDFs from Word, Excel and Edge, and a second PDF program checks every saved page: the fonts, each letter, and everything around the edit. In the latest run, 99% of 808 edits left no trace. The editor PDFount is based on scored 48% on the same files.

Documents made by others are harder. On pages of 19 public PDFs from LaTeX, InDesign, Google Docs, tax offices and more, 89% of 2,122 edits left no trace. In 8%, PDFount said what stood in the way, such as a letter that is in no font. 3% left a fault you could see, almost half of them after adding a long sentence. You can [run it yourself](tools/fidelity/score.py).

## What it does

| | |
|---|---|
| **Read** | Tabs, search, bookmarks, two pages side by side, smooth zoom |
| **Edit** | Text in its own font, bold and italic included. Pictures, links, headers, page numbers and watermarks. Things snap into line as you drag them |
| **Comment** | Highlights, notes, stamps and drawings that other PDF apps can read |
| **Pages** | Reorder, rotate, split and combine files |
| **Forms** | Fill them, make them, and sign by hand or with a certificate |
| **Protect** | Passwords, and redaction that really removes what is underneath |

Your files are safe with it. Work is copied every ten seconds in case of a crash, 200 steps can be undone, and **Restore original** brings back the file as it was before PDFount first changed it.

## Get PDFount

Open the [latest finished build](https://github.com/itzaayush/PDF_designer/actions/workflows/build.yml?query=is%3Asuccess+branch%3Amain), click the first run in the list, and find the files under **Artifacts** at the bottom. GitHub asks you to sign in first.

**Windows 10 or 11 (64-bit)**

1. Download **PDFount-Windows** and unzip it.
2. Run `PDFount-Setup.exe`. Windows shows *Windows protected your PC* the first time, because the app has no paid publisher signature. Choose **More info**, then **Run anyway**. No administrator password is needed.

**PDFount-Windows-Portable** is the same app without installing: unzip it anywhere, and it keeps its settings beside itself.

**Mac with Apple Silicon (M1 or newer), macOS 11 or later**

1. Download **PDFount-Mac**, unzip it, open `PDFount.dmg` and drag PDFount to Applications.
2. Open it once. macOS stops it, because the app has no Apple developer signature. Go to **System Settings → Privacy & Security**, scroll down and choose **Open Anyway**.

To open PDFs with it by default, use *Open with* on any PDF file and choose PDFount.

## Shortcuts

On a Mac, press <kbd>⌘</kbd> where this table shows <kbd>Ctrl</kbd>.

| Keys | |
|---|---|
| <kbd>Ctrl</kbd> <kbd>K</kbd> | Find any tool or command by name |
| <kbd>Ctrl</kbd> <kbd>O</kbd> · <kbd>Ctrl</kbd> <kbd>S</kbd> · <kbd>Ctrl</kbd> <kbd>P</kbd> | Open, save, print |
| <kbd>Ctrl</kbd> <kbd>Z</kbd> · <kbd>Ctrl</kbd> <kbd>Shift</kbd> <kbd>Z</kbd> | Undo, redo |
| <kbd>Ctrl</kbd> <kbd>F</kbd> · <kbd>Ctrl</kbd> <kbd>Shift</kbd> <kbd>H</kbd> | Find, replace |
| <kbd>Ctrl</kbd> <kbd>B</kbd> · <kbd>Ctrl</kbd> <kbd>I</kbd> · <kbd>Ctrl</kbd> <kbd>U</kbd> | Bold, italic, underline |
| <kbd>Ctrl</kbd> <kbd>0</kbd> · <kbd>Ctrl</kbd> <kbd>1</kbd> · <kbd>Ctrl</kbd> <kbd>2</kbd> | Whole page, actual size, full width |
| <kbd>Alt</kbd> while dragging | Move freely, without snapping |

## Questions

<details>
<summary><b>Does it send my documents anywhere?</b></summary>
<br>
No. Everything happens on your computer. PDFount has no account, no tracking and no cloud, and it never goes online by itself. <i>Check for updates</i> opens this page in your browser.
</details>

<details>
<summary><b>Which PDFs can it not edit exactly?</b></summary>
<br>
Scans and text that was turned into drawings are pictures, not text. Text recognition makes a scan searchable; it does not make it editable in its own font. If a font is not in the PDF and not on your computer, new letters come from a close match, and PDFount says so. Word export keeps the words and simple formatting, not the exact layout.
</details>

<details>
<summary><b>Can it edit Hindi?</b></summary>
<br>
Yes. Vowel signs and joined letters stay correct, on the page and when you copy the text. Text recognition is for English; with the free <a href="https://tesseract-ocr.github.io/tessdoc/Installation.html">Tesseract</a> installed it also reads Hindi and nine more Indian languages.
</details>

<details>
<summary><b>Something went wrong.</b></summary>
<br>
Please <a href="https://github.com/itzaayush/PDF_designer/issues/new">report it</a> and say what you did. Leave out anything private: a made-up PDF that shows the problem is best.
</details>

## Build it yourself

With [Rust](https://rustup.rs) installed, `cargo run --release -p pdfcraft` starts the app. The installers come from `packaging/windows/package.ps1` and `packaging/macos/package.sh`. How it looks and why is in the [design guide](docs/design.md), and what it is meant to do is in the [product plan](docs/prd.md).

## Credits and licence

PDFount is a modified version of [PdfCraft](https://github.com/storytold/pdfcraft) by the ArtCraft Team and the PdfCraft contributors. It is not affiliated with or endorsed by them. Fonts, icons and libraries are listed in [ATTRIBUTION.md](ATTRIBUTION.md) and [NOTICE](NOTICE).

Free to use, change and share under the [MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE) licence, whichever you prefer.

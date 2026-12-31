<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/banner-dark.svg">
    <img src="docs/images/banner.svg" alt="PDFount. Edit a PDF. Keep its fonts." width="100%">
  </picture>
</p>

<p align="center">
  PDFount is a PDF editor for Windows and Apple Silicon Macs.<br>
  Click on the text, type, and the page still looks like the original: same font, same size, same layout.
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/facts-dark.svg">
    <img src="docs/images/facts-light.svg" alt="Free and open source. No account. Works offline. Windows and Mac.">
  </picture>
</p>

<p align="center">
  <a href="#get-pdfount"><b>Get PDFount</b></a> ·
  <a href="#how-exact-is-it">How exact is it?</a> ·
  <a href="#what-it-does">What it does</a> ·
  <a href="#make-it-yours">Make it yours</a> ·
  <a href="#shortcuts">Shortcuts</a> ·
  <a href="#questions">Questions</a> ·
  <a href="#under-the-hood">Under the hood</a>
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/edit-dark.gif">
    <img src="docs/images/edit-light.gif" alt="PDFount at work on a quarterly report. The word nine is retyped as eleven, and six becomes a longer phrase. The card beside the page says Calibri, Exact. The paragraph takes a third row, everything below it moves down, and the file is saved." width="100%">
  </picture>
</p>
<p align="center"><sub>PDFount itself, recorded while it runs. Only the pointer was drawn in.</sub></p>

<table>
  <tr>
    <td width="33%" valign="top"><b>The font stays</b><br>New letters come from the font the text was set in, bold and italic included.</td>
    <td width="33%" valign="top"><b>You know before you type</b><br>A card beside the page names the font and says how exact the result will be.</td>
    <td width="33%" valign="top"><b>The page stays</b><br>What you did not touch stays where it was. What is below a longer paragraph moves down.</td>
  </tr>
</table>

## How exact is it?

A PDF usually carries only the letters its text used. When you type a new one, most editors switch to another font. PDFount looks for the right letter first, and tells you what it found **before** you type.

| It says | The new letters come from |
|---|---|
| <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/exact-dark.svg"><img src="docs/images/exact-light.svg" alt="Exact" height="26"></picture> | The font in the PDF, or the same font on your computer |
| <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/close-dark.svg"><img src="docs/images/close-light.svg" alt="Close match" height="26"></picture> | A free font drawn to the same widths, so lines stay where they are |
| <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/substitute-dark.svg"><img src="docs/images/substitute-light.svg" alt="Substitute" height="26"></picture> | The nearest similar font. PDFount asks first, and names the font that would make it exact |

<details>
<summary><b>Which fonts have a close match?</b></summary>
<br>
Six free families come with PDFount, each drawn to the widths of a common font: Liberation Sans for Arial and Helvetica, Liberation Serif for Times New Roman and Times, Liberation Mono for Courier New and Courier, Carlito for Calibri, Caladea for Cambria, and Gelasio for Georgia.
<br><br>
Aptos, the font Word has used since 2023, has no free twin. Documents in Aptos are exact when Aptos is on your computer; it is a <a href="https://learn.microsoft.com/en-us/typography/font-list/aptos">free download from Microsoft</a>.
</details>

What you see while you type is what gets saved. When a paragraph grows, what is below it moves down, tables and pictures included.

<p align="center">
  <img src="docs/images/before-after.png" alt="A page before and after an edit. The second paragraph has new words in the same font, and nothing else on the page moved." width="100%">
</p>
<p align="center"><sub>Only the second paragraph was retyped. This is the saved file, drawn by a different PDF program.</sub></p>

### Measured, not promised

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/scores-dark.svg">
    <img src="docs/images/scores-light.svg" alt="On documents from Word, Excel and Edge, 99% of PDFount's 808 edits left no trace; the editor it is based on reached 48% on the same files. On pages of 19 public PDFs, 89% of 2,122 edits left no trace, in 8% PDFount said what stood in the way, and 3% left a fault you could see." width="100%">
  </picture>
</p>

A script makes real edits to PDFs from Word, Excel and Edge, and a second PDF program checks every saved page: the fonts, each letter, and everything around the edit. In the latest run, 99% of 808 edits left no trace. The editor PDFount is based on scored 48% on the same files.

Documents made by others are harder. On pages of 19 public PDFs from LaTeX, InDesign, Google Docs, tax offices and more, 89% of 2,122 edits left no trace. In 8%, PDFount said what stood in the way, such as a letter that is in no font. 3% left a fault you could see, almost half of them after adding a long sentence. You can [run it yourself](tools/fidelity/score.py).

## What it does

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/tour-dark.gif">
    <img src="docs/images/tour-light.gif" alt="A walk through PDFount. A sentence is highlighted, a number in a table is blacked out for good, a page is turned on its side, and typing the word water finds the watermark tool." width="100%">
  </picture>
</p>
<p align="center"><sub>Highlight a sentence, black out a number for good, turn a page, and find any tool by its name.</sub></p>

| | |
|---|---|
| **Read** | Tabs, search, bookmarks, two pages side by side, smooth zoom |
| **Edit** | Text in its own font, bold and italic included. Pictures, links, headers, page numbers and watermarks. Things snap into line as you drag them |
| **Comment** | Highlights, notes, stamps and drawings that other PDF apps can read |
| **Pages** | Reorder, rotate, split and combine files |
| **Forms** | Fill them, make them, and sign by hand or with a certificate |
| **Protect** | Passwords, and redaction that really removes what is underneath |

Your files are safe with it. Work is copied every ten seconds in case of a crash, 200 steps can be undone, and **Restore original** brings back the file as it was before PDFount first changed it.

## Make it yours

<p align="center">
  <img src="docs/images/looks.gif" alt="The start page of PDFount in each of its six accent colours, first in the light look and then in the dark one." width="100%">
</p>

PDFount comes in a light and a dark look and follows your computer's setting unless you choose one. There are six accents: Verdigris, Ocean, Violet, Berry, Moss and Slate. Whichever you pick, **Exact** stays verdigris, so its meaning never changes. Both are under **Preferences → Appearance**.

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
| <kbd>Ctrl</kbd> <kbd>Enter</kbd> · <kbd>Esc</kbd> | Keep what you typed, or leave the text as it was |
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

## Under the hood

PDFount is written in Rust, and its window is drawn with [egui](https://github.com/emilk/egui). The code is one workspace: the app, a command-line tool that never opens a window, and a crate for each part of the work.

**Build it yourself.** With [Rust](https://rustup.rs) 1.95 or newer:

```sh
# Start the app
cargo run --release -p pdfcraft

# The engine's tests, then the window's
cargo test --locked -p pdfcraft-fonts -p pdfcraft-edit -p pdfcraft-engine
cargo test --locked -p pdfcraft-ui-egui -p pdfcraft

# Check that every font, icon and picture is credited
cargo xtask assets
```

The installers come from `packaging/windows/package.ps1` and `packaging/macos/package.sh`.

**Score it yourself.** The numbers above come from [`tools/fidelity/score.py`](tools/fidelity/score.py). On Windows, with Python:

```sh
pip install pypdfium2 pikepdf numpy
cargo build --release --locked -p pdfcraft-cli
./tools/fidelity/make-samples.ps1 -Out samples -Only edge
python tools/fidelity/score.py --cli target/release/pdfount-cli.exe --samples samples
```

Leave out `-Only edge` to add the Word and Excel files; that needs Office.

**Checked on every push.** [GitHub builds](https://github.com/itzaayush/PDF_designer/actions/workflows/build.yml) the Windows installer, the portable zip and the Mac disk image, runs the tests on both systems, scores the edits, and then installs the Windows app and edits a PDF with it.

<details>
<summary><b>Where things are</b></summary>
<br>

| Folder | What is in it |
|---|---|
| `apps/pdfcraft` | The app, built as `pdfount` |
| `apps/pdfcraft-cli` | The command-line tool, built as `pdfount-cli` |
| `crates/engine` | The one door every window and tool goes through: documents and commands |
| `crates/ui-egui` | The window. Its colours are in `src/look/verdigris.json` |
| `crates/cos`, `filters`, `crypt`, `content`, `model`, `geom` | Reading and writing the file: objects, compression, passwords, the drawing commands of a page |
| `crates/fonts`, `edit`, `organize`, `create`, `region`, `optimize` | Changing a document: fonts, headers and watermarks, pages, new files, cut-outs, smaller files |
| `crates/render`, `annot`, `compare`, `measure`, `ocr`, `a11y` | Drawing pages, comments, comparing two files, measuring, text recognition, the accessibility check |
| `crates/forms`, `js`, `xfa`, `xfdf`, `sign` | Forms and their scripts, form data, signatures |
| `crates/redact`, `audit`, `preflight` | Redaction, checking that nothing is left under it, PDF/A |
| `crates/export`, `print` | Word, HTML and RTF, and printing |
| `crates/platform`, `automation` | What Windows and macOS provide, and control by scripts, which is off unless you turn it on |
| `crates/testkit`, `oracle`, `tools/` | Test files, other programs that check PDFount's output, the scoring and smoke tests |
| `vendor/` | [Four libraries](vendor/README.md) kept as copies, with fixes |
| `assets/`, `packaging/` | Fonts, icons and the app icon; the installers |

</details>

How it looks and why is in the [design guide](docs/design.md), and what it is meant to do is in the [product plan](docs/prd.md).

## Credits and licence

PDFount is a modified version of [PdfCraft](https://github.com/storytold/pdfcraft) by the ArtCraft Team and the PdfCraft contributors. It is not affiliated with or endorsed by them. Fonts, icons and libraries are listed in [ATTRIBUTION.md](ATTRIBUTION.md) and [NOTICE](NOTICE).

Free to use, change and share under the [MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE) licence, whichever you prefer.

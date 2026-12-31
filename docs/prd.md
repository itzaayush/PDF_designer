# PRD: PDFount

## 1. Product overview

### 1.1 Document title and version

- PRD: PDFount, in the repository [PDF_designer](https://github.com/itzaayush/PDF_designer)
- Version: 1.0, 31 December 2026
- Status: approved and in development. 9.3 says what is finished and what is not, and 7.3 has the measured results.
- New since 0.1: the name, your decisions (9.8), our own measurements in place of PdfCraft's, and the real state of every phase.

### 1.2 Product summary

PDFount is a private PDF editor for Windows and Mac. Its main job is the one that fails in most editors: you click on text in a PDF, type, and the result keeps the same font, size, colour, spacing and layout, so nobody can see that the file was edited. Around that it reads, organises, comments, fills, signs and protects PDFs, and lets you move and restyle what is on the page.

It is built on PdfCraft, the open-source PDF editor from the makers of FilmCraft, in the way Cutkala was built on FilmCraft. PdfCraft already reads, searches, organises, comments, fills forms, signs, redacts and prints. Its weak part was exactly the one you care about: on our test files, 48% of its edits left no visible trace. The new editing engine reaches 99% on the same files, and the app has its own design.

Wondershare PDFelement is the reference for how editing should feel. It is not decompiled (8.5 explains why, and why that is not needed). The work runs in parallel lanes, each owning its own part of the code, and every build is scored by an automatic test that edits real-world PDFs and checks that nothing else on the page moved.

## 2. Goals

### 2.1 Business goals

- Replace Wondershare PDFelement for your own PDF editing, on both of your computers.
- Own the app fully, using only code that is free to modify.
- Have a working Windows and Mac build at the end of every phase.
- Keep the plan, the progress and the test scores in the [GitHub repository](https://github.com/itzaayush/PDF_designer), so the state of the project is always visible.

### 2.2 User goals

- Fix a word, a number, a date or a name, and see no other change on the page.
- Know before typing whether the result will be exact, and why not when it is not.
- Type more or less text and have the paragraph reflow as it would in Word, without breaking what is around it.
- Move, resize, align and restyle text and pictures, and add new text that matches what is already there.
- Scroll, zoom and type without stutter on both Windows and Mac.
- Do all of it offline, with no account.

### 2.3 Non-goals

- Decompiling, disassembling or copying PDFelement, Acrobat or any other closed app.
- Cloud features, accounts, online signing workflows or a cloud AI assistant.
- Phone, tablet, web and Linux releases. The base supports some of them, but they are not tested here.
- Matching every Acrobat Pro feature: Preflight, PDF/X, print production and authoring XFA forms stay out.
- Word, Excel and PowerPoint export that keeps the layout, in version 1.
- Paid code-signing certificates in version 1 (9.8).
- Treating text that is stored as drawings or as a picture as if it were live text (4.4 says what happens instead).

## 3. User personas

### 3.1 Key user types

- Document owner who edits PDFs made by other people and other programs.

### 3.2 Basic persona details

- **Document owner**: Receives PDFs made in Word, Excel, PowerPoint, browsers and scanners, usually without the original file. Needs to correct or update them and send them on looking untouched. Works on a Windows laptop and an M2 MacBook. Has used PDFelement for this and was let down by other editors that change the font or the layout. This description is an assumption from your message; correct it if your documents are different.

### 3.3 Role-based access

- **Owner**: Full access. There are no accounts or other roles.

## 4. Functional requirements

- **Format-keeping text editing** (Priority: High)

  - Click any text, type, delete or paste, and the edit follows the format rules in 4.2.
  - The text reflows inside its own box, as a paragraph does in Word. A mode that changes one line only comes after version 1.
  - Works in multi-column pages, table cells, lists, headers and footers, and on rotated pages.

- **Font matching** (Priority: High)

  - Every new letter is found by the steps in 4.1, in order.
  - No silent font change, and never a blank where a letter should be.
  - Fonts taken from the computer are added to the PDF with only the letters used, and only when the font's maker allows it.

- **Edit check** (Priority: High)

  - Selecting a paragraph shows its font and one of three labels: Exact, Close match or Substitute.
  - Close match and Substitute name the font used and what to install for an exact result.

- **Find and replace** (Priority: High)

  - Replace one match or all of them with the same format rules. The result says how many were changed, on which pages, and how many were left alone.

- **File safety** (Priority: High)

  - The original bytes stay in the file, saves cannot leave a half-written file, and one command restores the original.
  - Autosave and recovery after a crash.

- **Own design** (Priority: High)

  - One modern look for the whole app, dark and light, described in 5.4.

- **Smoothness** (Priority: High)

  - Scrolling, zooming and typing meet the targets in 7.3 on both computers.

- **Windows and Mac fit** (Priority: High)

  - Each system's own shortcuts, menus, file dialogs, trackpad gestures and sharp text on high-resolution screens.
  - Opens PDFs from Explorer and Finder, and can be set as the default PDF app.

- **Reading and navigation** (Priority: High, inherited from PdfCraft)

  - Continuous, single and two-page views, search, bookmarks, thumbnails, tabs and a command palette.

- **Pages** (Priority: High, inherited)

  - Rotate, delete, reorder, insert, extract, split and combine.

- **Design tools** (Priority: Medium)

  - Move, resize, align and distribute text boxes and pictures, with snap guides and rulers.
  - Add text in any font, size and colour. Taking the style of the paragraph next to it comes after version 1.
  - Add, replace and crop pictures. Shapes, links, headers, footers, page numbers, watermarks and backgrounds.

- **Comments, forms and signing** (Priority: Medium, inherited)

  - Highlights, notes and stamps. Fill and create forms. Drawn, typed and certificate signatures.

- **Protect** (Priority: Medium, inherited)

  - Passwords, permissions and redaction that removes the content underneath.

- **Hindi and other Indian scripts** (Priority: Medium)

  - Edit Devanagari text with its vowel signs and joined letters intact.

- **Scans** (Priority: Medium)

  - Recognise the text of a scanned page, so that it can be searched and copied. Correcting words on the picture comes after version 1.

- **Convert and print** (Priority: Low for convert, inherited for print)

  - Export pages as pictures and text. Word export stays as PdfCraft has it, marked "basic layout".

### 4.1 Where a new letter comes from

A PDF usually carries only the letters its text used, not the whole font. Typing a letter that is not in that set is the reason editors change the font. The app goes down this list and stops at the first step that works.

| Step | Source of the letter | Result | Label |
|---|---|---|---|
| 1 | The font already inside the PDF has it | Identical | Exact |
| 2 | Another copy of the same font in the PDF has it, for example on another page | Identical | Exact |
| 3 | The same font is installed on the computer, and its maker allows editable embedding | Identical. Only the letters used are added to the file | Exact |
| 4 | A bundled free font drawn to the same letter widths | Lines stay where they are. Letter shapes differ slightly | Close match |
| 5 | The nearest free font of the same kind, weight and slant | Visible on a close look | Substitute, asked first |

- Step 4 pairs: Liberation Sans for Arial and Helvetica, Liberation Serif for Times New Roman and Times, Liberation Mono for Courier New and Courier, Carlito for Calibri, Caladea for Cambria, and Gelasio for Georgia. All are under the SIL Open Font License and come with the app.
- Step 3 is the one PdfCraft lacked, and the one that matters most for Office documents (8.4).
- Letters that were already in the paragraph always keep their own font. Only the new letter can come from steps 2 to 5.
- A word made bold or italic goes down the same list for the bold or italic face of its own family. PdfCraft took Helvetica Bold for it, whatever the font was, and split the paragraph.
- Aptos, Word's default font since 2023, has no free twin. Aptos documents are exact when Aptos is installed from [Microsoft's free download](https://learn.microsoft.com/en-us/typography/font-list/aptos). The app does not read Office's private font cache.

### 4.2 What stays the same after an edit

| Part | Rule |
|---|---|
| Font, size, colour and opacity | Unchanged unless you change them |
| Letter spacing, word spacing, stretch, and raised or lowered text | Taken from the row being edited |
| Rows the edit does not reach | Keep their original drawing commands, so kerning and justification stay exactly as they were |
| Line breaks | Kept when the new text is within 2% of the old width, with the difference spread across the row. Beyond that, the paragraph reflows inside its own box |
| Alignment, indents, line spacing, bullets and hanging indents | Kept |
| A sentence with a link, a formula or a footnote mark in it | Stays one paragraph, also when the file draws or tags these pieces apart |
| Letters and symbols the file gives no meaning for | Stay in their row and move with it |
| A paragraph that grows | Pushes down what is directly under it in the same column, together with its underlines, highlights and links. It never prints over anything, and says so when the page is full |
| Everything outside the edited paragraph and what it pushed | Not one pixel changes |
| Tags, links, bookmarks, form fields and layers | Kept |
| The file | The original bytes stay, and the change is added after them |


### 4.3 Feature map against PDFelement

The middle column is PdfCraft's own description of itself in [its feature review](https://github.com/storytold/pdfcraft/blob/main/docs/target-app-parity.md) and [format list](https://github.com/storytold/pdfcraft/blob/main/docs/file-format-parity.md).

| Area on [PDFelement's site](https://pdf.wondershare.com/) | PdfCraft today | Plan |
|---|---|---|
| Edit text "without layout loss" | Partial. Latin paragraphs, font often replaced, paragraphs can split | The main work, phases 1 and 2 |
| Edit pictures and objects | Add, replace and crop pictures, move several items on one page. No align, guides or shape editing | Phase 4 |
| Organise, merge, compare | Present | Kept |
| Read and annotate | Present | Kept, redesigned |
| Forms | Fill and create | Kept |
| Protect and redact | Passwords, redaction, sanitising | Kept |
| Sign with certificates | Present. No cloud sending or tracking | Kept, cloud left out |
| Compress | Reduce File Size and an optimiser | Kept |
| OCR in 26 languages | Built-in engine reads unaccented Latin only. An installed Tesseract adds 12 languages, without Hindi | Reads English on its own; with Tesseract installed, also Hindi and nine more Indian languages |
| Convert to and from Office | Word and PowerPoint export are basic, no Excel. Office files open through an installed LibreOffice | After version 1 |
| AI summary, translate, chat | None | Not planned |
| Batch work | Combine, create and OCR many files, plus a command-line tool | Kept |
| Phone, web and cloud | Not relevant | Not planned |

### 4.4 Honest limits

No editor can do these exactly, PDFelement and Acrobat included. The app says what it will do before you type.

| Case | What the app does |
|---|---|
| The letter is missing, the font is not installed, and it has no twin | Offers Close match or Substitute, and names the font to install for an exact result |
| The font's maker forbids embedding | Existing letters are reused. New letters use a stand-in. The font is never copied into the file |
| Text stored as drawings (outlined text, some logo fonts) | It is no longer text. Text recognition makes it searchable, not editable in its own font |
| Scanned page | Text recognition makes it searchable. Correcting words on the picture comes after version 1 |
| Signed PDF | Says that the change breaks the signature, and that Save as keeps the signed file as it is |
| PDF with editing restrictions | Respects them, and asks for the owner password |
| More text than the page has room for | Prints nothing over anything. Says that the page is full and keeps your text open, so that you can shorten it, make it smaller or widen its box |

## 5. User experience

### 5.1 Entry points & first-time user flow

- The start page offers Open, recent files and a drop area. Dropping a PDF anywhere in the window opens it.
- Double-clicking a PDF in Explorer or Finder opens it in a tab, and "Open with" works on both systems.
- In Edit, the side panel says what to do until something is selected. Then its font card says Exact, Close match or Substitute, and what that means for this text.

### 5.2 Core experience

- **Open**: The first page appears at once, and the rest loads while you read.

  - No waiting for a long file before you can start.

- **Click**: In Edit, a paragraph lights up under the pointer. One click places the caret in it.

  - What you can edit is visible before you commit to anything.

- **Check**: The side panel names the font and shows its label.

  - You know the result before typing, not after saving.

- **Type**: Letters appear in the document's own font as you type, and the box grows or reflows live.

  - The preview is the result. Nothing changes on save.

- **Leave**: A click outside applies the edit as one undo step.

  - A wrong edit costs one Ctrl+Z or Cmd+Z.

- **Save**: Save adds the change to the file, and a short notice confirms it. Restore original brings back the first version.

  - The file you were sent can always be recovered.

### 5.3 Advanced features & edge cases

- A letter that would need a Substitute font is not applied until you agree. Escape leaves the paragraph untouched.
- Replace all is one undo step, and says how many matches were changed and how many were left alone.
- Text on a rotated page, and text that is itself rotated, is edited upright and written back rotated.
- On a page that mixes live text and a scan, the live text stays editable, and text recognition reads only the picture.
- A file changed on disk by another program is reported before a save overwrites it.
- Very large files open page by page, and tools that would need the whole file say how long they will take.

### 5.4 UI/UX highlights

- The look is called Verdigris, after the green-blue of old type metal. It is not Cutkala's: cool porcelain surfaces, islands that float over a calm canvas, green for "exact" and coral for the caret.
- Light, dark or following the system, with six accent colours.
- Tools are grouped by task: Read, Edit, Comment, Pages, Forms and Protect. Unfinished PdfCraft tools are hidden instead of shown as "coming soon".
- Every command is in the command palette (Ctrl+K or Cmd+K) and has the system's usual shortcut.
- The Mac gets a real menu bar and trackpad pinch and scroll. Windows gets its own title bar buttons and file dialogs.
- Movements take 90 to 200 ms, can be interrupted, and never happen while you type or scroll.
- The [README](https://github.com/itzaayush/PDF_designer#readme) shows it.

## 6. Narrative

A supplier sends a twelve-page PDF made in Word, and one figure and one date in it are wrong. You open it, click the paragraph, and the panel says "Calibri, Exact". You type the new figure. The line is a little longer now, so the paragraph reflows inside its box and the table below stays where it was. On page nine the heading uses a font that is not on your computer; the panel says "Close match" and tells you which font would make it exact, so you decide with open eyes. You save and send it on, and the first version is one command away if you need it. The same file, opened on the MacBook that evening, behaves the same way.

## 7. Success metrics

### 7.1 User-centric metrics

- Ten of your own PDFs edited and sent without opening PDFelement.
- In 20 side-by-side pairs of pages labelled Exact, you cannot pick the edited page at 100% zoom in at least 18.
- A first edit within three clicks of opening a file.

### 7.2 Business metrics

- No subscription or paid licence needed for personal use.
- Every phase ends with a Windows and a Mac build that you approve.
- Every build publishes its scores.

### 7.3 Technical metrics

Measured on 30 and 31 December 2026 on the Windows laptop with the scoring tool of 9.5: 11 PDFs made with Word, Excel and Edge, 779 edits for PdfCraft and 808 for PDFount (it can also edit the Hindi file, which PdfCraft refused).

| Measure | PdfCraft | PDFount | Target |
|---|---|---|---|
| Edits that leave no visible trace | 48% | 99% | 95% or more, and 90% in every file |
| Edited text in its own font | 75% | 100% | 100% of edits labelled Exact |
| Paragraph still one block after save and reopen | 76% | 100% | 99% or more |
| No letter drawn as nothing | 92% | 100% | 100% |
| Text on the page equals the text in the file | 98% | 100% | 100% |
| Nothing else moved, overlapped or changed | 74% | 99% | 99% or more |
| Largest growth of the file after one edit | Not comparable: it adds no font | 21 KB | Under 100 KB |
| Typing in a paragraph | Not measured | In the next frame for 199 of 200 letters | The letter shows in the next frame |
| Scrolling a 200-page text PDF | Not measured | 1 of 900 steps late | Under 1% of frames late |
| First page of a 100-page PDF | Not measured | 0.2 s | Within 0.5 s |
| Window on screen at the second start | Not measured | 1.3 s, and 2.4 s the first time: not reached | Within 1 s |
| Work lost in a crash | Up to a minute | 10 seconds at most | 10 seconds at most |

- The two cases left in 100 are long additions to the last row of a table, where the row gets taller as it should but the judge expects its bottom line to stay, and one paragraph in two columns.
- With none of these fonts installed, 76% of the edits still use the document's own font. Almost all others use the twin with the same letter widths, and for fonts without a twin (Verdana, Segoe UI, Nirmala UI) the app asks first. Nothing else on the page moves in either case.
- While you type, no pixel of the paragraph differs from the saved page by more than 4 of 255 steps of grey, when the PDF carries its fonts. For the few that only name Helvetica or Times, the letters stand in the same places and their shapes differ slightly until you leave the paragraph.
- 306 edits on pages turned by 90, 180 and 270 degrees put every letter exactly where the upright page has it.

**Documents made by others.** The same tool then edited a page or two from each of 19 public PDFs, made with fourteen programs: LaTeX, InDesign, FrameMaker, Distiller, Adobe's form designer, Word 365, Acrobat's Word plug-in, Google Docs, LibreOffice, OpenOffice, Cairo, Antenna House, Workiva and htmldoc. They are papers, tax forms, a central bank's minutes, a shareholder letter, standards and a UN report.

| Result of an edit | PDFount of 30 December, 2,389 edits | PDFount now, 2,122 edits |
|---|---|---|
| A visible fault, such as text over text or a lost letter | 13.7% | 2.8% |
| No fault | 78.7% | 89.2% |
| PDFount said what stood in the way: a letter is in no font here, the page is full, or only a close match exists | 7.5% | 8.0% |

- There are fewer edits now because a sentence that used to be several boxes is one.
- 28 of the 59 faults that are left come from adding a long sentence. Of all other edits, 2% show a fault. An old manual and a mathematics script have almost half of the 59.
- What these documents showed, and the made-up ones had not, is in the second table of 8.4. Your own documents are the next check (9.8).

## 8. Technical considerations

### 8.1 Integration points

- **Base**: [PdfCraft](https://github.com/storytold/pdfcraft) in Rust, MIT or Apache-2.0. The latest release is 0.23.2 of 2 December 2026 (commit `1955e56`). PDFount starts from its `main` branch (commit `58b8651` of 29 December 2026), version 0.24.0 in progress, which has a month of extra editing fixes.
- **Names**: The crates keep their `pdfcraft-*` names, so upstream fixes still apply, as Cutkala kept `filmcraft-*`. Everything a person sees carries our name.
- **Brand**: The ArtCraft name and logos are trademarks, and [their licence](https://github.com/storytold/pdfcraft/blob/main/docs/brand/LICENSE-brand.txt) requires forks to remove them. We remove them, keep the licence files, `NOTICE` and `ATTRIBUTION.md`, and say "based on PdfCraft by the ArtCraft team".
- **Drawing and interface**: PdfCraft's page renderer (the `hayro` crates), egui for the interface, and wgpu, which uses Direct3D 12 on Windows and Metal on the Mac.
- **Fonts on the computer**: `C:\Windows\Fonts` and the per-user font folder on Windows; `/System/Library/Fonts`, `/Library/Fonts` and `~/Library/Fonts` on the Mac. Single font files and collections (`.ttc`).
- **Font rights**: The embedding setting inside each font ([`fsType` in the OpenType specification](https://learn.microsoft.com/en-us/typography/opentype/spec/os2#fstype)). [Microsoft states](https://learn.microsoft.com/en-us/typography/fonts/font-faq) that an app which follows these rules may embed Windows fonts in documents, and that most Microsoft fonts are set to "editable embedding".
- **Stand-in fonts**: [craft-fonts](https://github.com/storytold/craft-fonts), PdfCraft's optional font collection, with its Latin set of 18 families.
- **Design code**: The window, the look and the font card are PDFount's own, described in the [design guide](https://github.com/itzaayush/PDF_designer/blob/main/docs/design.md). They are drawn with the interface library that PdfCraft shares with FilmCraft.
- **Checking tools**: qpdf for file validity, and a second renderer (PDFium or Poppler) to confirm that other apps see the same page.
- **Builds**: Every push to the [GitHub repository](https://github.com/itzaayush/PDF_designer) is tested and built for Windows and for Apple Silicon by GitHub: an installer and a portable zip for Windows, a `.dmg` for the Mac. The app is then installed and used once: a PDF is opened, edited and saved, and a second PDF program reads the result.
- **This laptop, checked on 30 December 2026**: Rust is installed. Microsoft Word is installed, so real Word-made test PDFs can be produced here. Arial, Calibri, Cambria, Georgia, Verdana, Times New Roman, Tahoma, Segoe UI, Consolas and Nirmala UI (Hindi) are in the Windows font folder; Cambria and Nirmala UI are collection files. Aptos is present only in Office's private cache. LibreOffice and Tesseract were not found in their usual folders.

### 8.2 Data storage & privacy

- PDFs stay where you keep them. The app has no account, no telemetry and no cloud processing.
- The app makes no network connection on its own. Update checks happen only when you ask, and downloads for text recognition only after you agree.
- A font taken from the computer goes only into the PDF you are editing, with only the letters used. Nothing is uploaded or bundled.
- Autosave and crash-recovery files stay in the app's data folder, and password-protected PDFs stay encrypted there.
- PdfCraft's agent control features (MCP server and control channel) stay off unless you turn them on.
- Your own test PDFs are used on your computers only and are never committed to GitHub.

### 8.3 Scalability & performance

| Job | Method | Why |
|---|---|---|
| Drawing pages | Keep PdfCraft's tiles and render pool: visible pages first, then neighbours and thumbnails | It already scrolls 500-page files; measure before changing |
| Typing | Only the open paragraph is redrawn per key. The page under it is a stored picture with that paragraph removed | A keypress must never wait for a heavy page |
| Finding installed fonts | An index built once in the background from each font's name record, then kept on disk | PdfCraft reads whole font files under a fixed allowance, which runs out before a normal Windows font folder is covered |
| Scrolling and zoom | Frame times measured by a script on the laptop | Smoothness that is not measured gets lost |
| Sharp text | Pages drawn at the screen's pixel density, compared with a reference picture before any change | [Users find text softer than in Acrobat](https://github.com/storytold/pdfcraft/issues/350) |
| Saving | Changes are appended, and added fonts are cut to the letters in use | Fast saves and small files |
| Large files | Pages load as they are needed | A long report must open as fast as a short one |
| Slow tools | Text recognition, combining and exports run in the background with progress and Cancel | The window never freezes |

### 8.4 What the research found in PdfCraft

Everything here comes from PdfCraft's repository on 30 December 2026: its documents, its source and its issue list. It had 2,942 open issues that day; 373 of them mention "edit text". The table lists what was weak at the start; 9.3 says what is fixed.

Worth keeping:

- Rows that an edit does not reach keep their original drawing commands. This is the right foundation for exact editing, and it is already there.
- Saves that append to the file and cannot leave it half-written, undo that survives a save, autosave and crash recovery.
- Opening damaged files: 963 of 983 files of a public test collection render, with no crashes.
- Reading, search, page tools, comments, forms, signatures, redaction, printing and a command palette.
- Every feature is also a command that tests can run without the window, which is what makes the automatic scoring in 9.5 possible.
- Signed and notarised packaging scripts for both systems, as a model.

To fix:

| Weak point | Evidence | Effect on your files | Fix | Phase |
|---|---|---|---|---|
| Installed fonts are refused unless they declare a free licence, and collection files are not read | [text_fonts.rs](https://github.com/storytold/pdfcraft/blob/58b865115e42fe941dddc5390461ee21bd1e87f5/crates/engine/src/text_fonts.rs), [issue 2077](https://github.com/storytold/pdfcraft/issues/2077): 4 font families pass on Windows 11, while 98 allow editable embedding | A Word or Excel PDF in Calibri, Arial or Cambria cannot take a new letter in its own font | Step 3 of 4.1 | 1 |
| Browser-made PDFs lose their font even when text is only deleted | [Issue 1388](https://github.com/storytold/pdfcraft/issues/1388) | Anything printed from Chrome, Edge or Google Docs turns to Helvetica | Correct the reuse check | 1 |
| A missing letter is written anyway and shows as nothing, without a warning | [Issue 6149](https://github.com/storytold/pdfcraft/issues/6149), [issue 11727](https://github.com/storytold/pdfcraft/issues/11727) | A printed page loses letters while search still finds them | The font itself decides what it holds, and every test edit compares drawn text with stored text | 1 |
| The wrong stand-in: a thin Japanese serif letter inside bold Latin text, or Helvetica that is not stored in the file | [Issue 10352](https://github.com/storytold/pdfcraft/issues/10352), issue 1388 | One odd letter, or a look that changes from viewer to viewer | Steps 4 and 5 of 4.1 | 1 |
| A font added from a file is stored whole | [Proposal 11548](https://github.com/storytold/pdfcraft/pull/11548) | Megabytes added for one word | Store only the letters used | 1 |
| An edited paragraph comes back as one box per line | [Issue 9622](https://github.com/storytold/pdfcraft/issues/9622), [issue 9767](https://github.com/storytold/pdfcraft/issues/9767) | The second edit garbles the text | Group rows by tolerance, not exact equality | 2 |
| In tagged PDFs an edit splits the paragraph, damages the tags and can delete text | [Issue 11478](https://github.com/storytold/pdfcraft/issues/11478) | Silent loss of text in Word and LibreOffice exports | Nest the paragraph marker correctly | 2 |
| A paragraph that grows prints over the next one, and only text moves, not underlines, highlights or links | [Issue 9923](https://github.com/storytold/pdfcraft/issues/9923) | Overlapping lines after adding a few words | Push what is below, with its marks | 2 |
| Paragraphs are guessed from positions, and headings, columns and table cells get joined | [Issue 8541](https://github.com/storytold/pdfcraft/issues/8541), [issue 7190](https://github.com/storytold/pdfcraft/issues/7190) | The wrong block opens for editing | Fixes driven by the test files, plus split and join by hand | 2 |
| Edits on rotated pages move other lines | [Issue 10763](https://github.com/storytold/pdfcraft/issues/10763) | Scans and landscape pages | Do the layout in the page's own direction | 2 |
| Since 0.23 the interface stutters and is misaligned for many users | [Issue 8908](https://github.com/storytold/pdfcraft/issues/8908), [issue 8829](https://github.com/storytold/pdfcraft/issues/8829) | The app does not feel smooth | Own design, with frame times checked on every build | 3 |
| Hindi edits are refused or break the joined letters | [Issue 11145](https://github.com/storytold/pdfcraft/issues/11145), [issue 7099](https://github.com/storytold/pdfcraft/issues/7099) | Hindi documents cannot be edited | Shape whole words with the complete font | 5 |

Found later, when public documents were edited, and fixed since:

| Weak point | Where it showed | Effect |
|---|---|---|
| The table of letter widths was trusted, though the font holds only the letters in use | Every LaTeX file and most files of Adobe's programs | A new letter was drawn as nothing, or only in some viewers |
| A link, a formula or a footnote mark cut its sentence into boxes | Cairo, LaTeX, InDesign, and tagged files from Word and form designers | Words printed over each other |
| Rows of two columns, and bullets of lists side by side, were taken for a table | Tax forms, reports, papers | An edit on the left moved text on the right |
| Boxes that browsers paint through a clip were measured as large as the page | Cairo | A line of text disappeared, and rules got longer |
| First rows that stand further in or further out were boxes of their own | Books, forms, minutes | Paragraphs did not reflow as one |
| Numbered entries ran into each other | Tables of contents | Two entries in one row |
| The sides of a box that is drawn piece by piece stayed when its bottom moved | Antenna House | An open corner below the text |
| Rows that end early to make the others even were taken for typed lines | InDesign | One word alone in the middle of a sentence |
| The editor could draw only some kinds of fonts | LaTeX, InDesign, Distiller, form designers | While typing, the paragraph looked like another font. The saved page was right |
| Colours for printing were only estimated | Distiller, Antenna House, spot colours in general | While typing, print black was too dark, and a spot colour could turn white |
| Symbols without a stated meaning were ignored | Mathematics | A symbol was lost or stayed behind |

Several fixes exist as open proposals in PdfCraft: [installed fonts](https://github.com/storytold/pdfcraft/pull/4456), [keeping the typeface](https://github.com/storytold/pdfcraft/pull/7263), [missing letters](https://github.com/storytold/pdfcraft/pull/6152), [bold stand-ins](https://github.com/storytold/pdfcraft/pull/10353), [whole paragraphs](https://github.com/storytold/pdfcraft/pull/9768), [tagged paragraphs](https://github.com/storytold/pdfcraft/pull/11479), [pushing neighbours](https://github.com/storytold/pdfcraft/pull/10227) and [small fonts on save](https://github.com/storytold/pdfcraft/pull/11548). They overlap, and one author marks his own as not ready. Six of these and two more ([letter widths](https://github.com/storytold/pdfcraft/pull/11075), [font policy](https://github.com/storytold/pdfcraft/pull/7150)) were adapted, with credit in the commit messages. The text layout itself was written anew.

### 8.5 How PDFelement and Acrobat do it

Both apps explain their method in their own help pages, and neither has a hidden trick.

- [Adobe](https://helpx.adobe.com/acrobat/desktop/edit-documents/edit-text-in-pdfs/modify-text.html): "To edit text using a specific font, you must have that font installed on your computer. If the font isn't installed but is embedded in the PDF, you can only change the text's color or size."
- [Wondershare](https://pdf.wondershare.com/how-to/edit-pdf-text.html): "If the font is installed: you can usually keep the original typeface, size, color, and spacing. If the font is embedded but unavailable for editing: the editor may restrict what can be changed or substitute another font." It also advises to "keep the replacement text close to the original length".

So the result you like in PDFelement comes from three things: reusing the letters already in the file, using the same font from the computer, and choosing a similar font when neither works. The PDF format and the font rules behind this are public standards. Steps 2 and 4 of 4.1 go further than either description.

PDFelement is not reverse engineered, for four reasons:

- Its [licence](https://www.wondershare.com/company/end-user-license-agreement.html) says in section 3.2 that the user "may not reverse engineer, decompile, disassemble, or otherwise attempt to discover the source code".
- REA's own [disclaimer](https://github.com/morluto/rea/blob/main/DISCLAIMER.md) excludes "copying proprietary software or reproducing its protected code and assets".
- PdfCraft is a clean-room project. Code traced back to a decompiled app would put our free licence in doubt and could never be offered back.
- It is not needed, as the quotes above show. This is the same decision as for Insta360 Studio in the Cutkala plan.

What is done instead is a black-box comparison, which is allowed:

- You make the same 20 reference edits in PDFelement by hand and save the files. Those PDFs are your own documents.
- The scoring tool reads which fonts and line positions they contain, exactly as it does for our own output.
- The assistant that writes code never runs PDFelement and never reads its installed files.

This shows where PDFelement's result is better than ours and by how much, which is all the project needs from it.

### 8.6 Potential challenges

- **Documents of other kinds**: Made-up files hid eleven kinds of fault that 19 public documents showed (8.4). Other documents will show more, and each one becomes a test.
- **Young, fast-moving base**: PdfCraft calls itself alpha and about 50% ready for real work, and it changes every day. We pin one commit, change only what we need, and take upstream fixes at phase boundaries.
- **Overlapping proposals**: The open fixes touch the same functions. Adapting them is real work, not a merge.
- **Paragraphs do not exist in a PDF**: The file stores positioned letters, so paragraphs are always a guess. The guess can be made very good, never perfect.
- **Font rights**: The app follows each font's embedding setting. As with Word, you remain responsible for a font's licence when you share a PDF that contains it.
- **Borrowed renderer**: Pages are drawn on the processor by a library PdfCraft does not own. Its sharpness and speed limit ours, and replacing it is outside this plan.
- **Mac from a Windows laptop**: GitHub builds and tests the Mac app, but only the MacBook shows how it feels.
- **Unsigned builds**: Windows SmartScreen and macOS Gatekeeper warn at the first start until the app is signed.
- **Cost of parallel work**: Lanes that touch the same file conflict, and each lane needs its own build folder on disk. The rules in 9.4 keep this small.

### 8.7 Approaches considered

Base:

| Approach | Gain | Cost | Verdict |
|---|---|---|---|
| A. Build on PdfCraft | A complete PDF app on both systems from day one, free licence, same family as Cutkala's base | Large, young codebase with a weak text editor | Chosen by you |
| B. A free PDF library with our own interface | Mature page drawing | The best-known library with editing (MuPDF) is AGPL, and the permissive one (PDFium) has no text editing layer. The whole app must be built first | Not needed |
| C. A web-technology app | Fast interface work | The common web PDF libraries view and annotate but cannot edit existing text, and the app would be heavier | Not chosen |

Exact text editing:

| Approach | Gain | Cost | Verdict |
|---|---|---|---|
| A. Fix PdfCraft's editing engine in place, scored by automatic test edits | Keeps the good foundation, reuses open fixes, and proves each step | Careful work in a large crate | Done |
| B. Reverse engineer PDFelement | Would show one app's code | Forbidden by its licence, puts our licence in doubt, and is not needed | Left out by the AI assistant |
| C. Convert to Word, edit, convert back | Simple to build | Loses the layout, which is the problem to solve | Not chosen |
| D. Cover the old text and type over it | Works on anything | The old text stays in the file, backgrounds break, and search finds both | Only for scans and outlined text, labelled |

Running the work:

| Approach | Gain | Cost | Verdict |
|---|---|---|---|
| A. Parallel lanes that each own part of the code, behind one automatic gate | Shorter wall-clock time, and lanes cannot break each other unnoticed | Shared files need rules, and the gate must exist first | Recommended |
| B. One task after another, as in Cutkala | Simplest | Slowest, and testing waits until the end | Used for Phase 0 only |

## 9. Milestones & sequencing

### 9.1 Order of work

The core came first: exact text editing, then the new design, then the installers. The parts that can wait are listed under "After version 1" in 9.3.

### 9.2 Team size & composition

- 2: you (decisions, real documents, MacBook checks) and the AI assistant (design, code, tests), which ran up to three helper agents side by side.

### 9.3 Phases and status

| Phase | What it brought | State |
|---|---|---|
| 0. Base | The fork under its own name, trimmed to what the app needs, and the scoring tool | Done |
| 1. Exact text | Edits written where the text stands, in its own font, with room made for what grows, and shown while typing as they are saved | Done |
| 2. Look | A new window and a new look, light and dark, with the font card in the side panel | Done |
| 3. Safety | Restore original, recovery within 10 seconds, 200 undo steps, the signature notice, no connection of its own | Done |
| 4. Arranging | Snap guides, align and distribute | Done |
| 5. Installers | Windows installer, portable zip and Mac disk image, with tests and scores on every push | Done. GitHub also installs and uses the Windows app on every push, and the Mac app when it has an Apple Silicon Mac free. The first time was on 31 December: it opened, edited and saved a PDF there |
| 6. Final checks | The finished app used by a script like a person: open, edit, save, undo, recover, sign, scan. Public documents from fourteen programs edited and scored | Done on Windows. Open: your own PDFs, and how it feels on your MacBook |

| Stories of section 10 | State |
|---|---|
| GH-001 to GH-008, GH-010 to GH-012, GH-015 to GH-029, GH-031 to GH-037 | Done |
| GH-013 Find and replace | Partly: the result counts changed and skipped matches with their pages, but does not say which were exact |
| GH-038 Proof for every build | Partly: GitHub scores the PDFs it can make itself (from Edge). The Word and Excel files are scored on the laptop |
| GH-009 One line only, GH-014 New text in its neighbour's style, GH-030 Correcting a scan | After version 1 |

- **After version 1**

  - Correcting words on scanned pages, a mode that changes one line only, splitting or joining paragraphs by hand, new text that takes the style of the paragraph next to it, and a drawn bold for fonts that have none.
  - Word export that keeps the layout (a [large open proposal](https://github.com/storytold/pdfcraft/pull/9136) exists in PdfCraft), signing certificates for the installers, and summaries by a model that runs on the computer.

### 9.4 Parallel development

| Lane | Folder it owned | What it did |
|---|---|---|
| Engine | `crates/edit`, `crates/fonts`, `crates/engine` | Text editing in place, fonts, Hindi |
| Design | `crates/ui-egui` | The window, the look, the font card, the start page and the dialogs |
| Interface tests | `crates/ui-egui/tests` | The inherited tests, brought to the new design |
| Main | Everything else | Safety, arranging, packaging, GitHub, driving the finished app, documents |

- **One lane, one branch, one working folder.** Each lane worked in its own copy of the repository (a git worktree).
- **Written briefs.** Each helper got a brief with its goal, its files, its tests and what it must not touch, so that it could start again from the brief alone.
- **One gate.** A lane was merged when its tests passed and no score went down.
- **What slowed it down.** Compiling three copies on one laptop used up its memory, so the installers and the full tests moved to GitHub's machines.

### 9.5 Testing plan

The scoring tool ([score.py](https://github.com/itzaayush/PDF_designer/blob/main/tools/fidelity/score.py)) is the centre of the plan. For every paragraph of every test file it makes seven edits: change one letter, add a letter the page did not have, delete a word, add three words, replace a number, add a long sentence, and edit a saved file again. It saves, reads the file with a second PDF program (PDFium) and checks:

1. The edited text is in its own font.
2. The paragraph is still one block.
3. Nothing overlaps, and rows the edit did not reach are where they were.
4. No pixel changed outside the paragraph and what it pushed.
5. The text a search finds is the text the page shows.
6. The file is valid (qpdf).

| Check | Proves | When |
|---|---|---|
| Tests | Every fix has a test that fails without it | Every push, on Windows and Mac |
| Scores | The rules of 4.1 and 4.2, with 95% as the least | Every push, on PDFs made with Edge. On the laptop also Word and Excel, and public documents from other programs |
| Installed and used | The installer and the disk image work: open, edit, save, and a second program reads the result | Every push on Windows. On the Mac when GitHub has one free |
| Real use | The finished app, driven with clicks and keys through the stories | Before a version, on the laptop |
| Real timings | The speed rows of 7.3 | Before a version, on the laptop |
| Your documents | What made-up files cannot show | You, with ten real PDFs |
| MacBook | How it feels: pinch, scroll, sharpness | You |

- Tests are added only for behaviour a change introduces or fixes. A test was removed only when the part of the screen it clicked through no longer exists.

### 9.6 Tracking

- **Plan and status**: this document, as `docs/prd.md` in the repository. The tables in 9.3 say what is done.
- **Builds, tests and scores**: the [Actions page](https://github.com/itzaayush/PDF_designer/actions) of the repository. Each run has the score table in its summary and the apps under Artifacts.
- **Problems and wishes**: [GitHub issues](https://github.com/itzaayush/PDF_designer/issues).
- **Commits**: one finished change per commit, in the Conventional Commits style.

### 9.7 Name

**PDFount**: *fount* is the printer's word for a complete set of type, which is what the app is about, and the first three letters say what it opens. On 30 December 2026 the Apple stores of the US, India and the UK had no app of that name, GitHub had no repository, and pdfount.com and pdfount.app were free. This is not a trademark check. The repository keeps its name.

### 9.8 Decisions

| Question | Decision |
|---|---|
| Name | Something of its own, about PDF, not Lipikala: PDFount |
| Hindi | In version 1 |
| Editing | As exact as in PDFelement |
| Mac | Apple Silicon only |
| Signing | Not answered: unsigned, with a one-time warning at the first start |
| PDFelement comparison | Not answered: skipped |
| Your documents | Open: ten real PDFs of the kinds you edit most would be the best next test. They stay on your computers |

## 10. User stories

Stories GH-001 to GH-021 are the editing core. The rest cover design tools, the inherited tools, the platforms and the proof.

### 10.1. Open a PDF

- **ID**: GH-001
- **Description**: As the owner, I want to open a PDF in the way I am used to on each system so that I can start at once.
- **Acceptance criteria**:

  - A PDF opens by drag and drop, by the file dialog, from the recent list, and by double-click in Explorer and Finder.
  - The first page of a 100-page PDF is visible within 0.5 seconds.
  - A damaged file opens repaired with a notice, or is refused with the reason.

### 10.2. Fix a typo in the same font

- **ID**: GH-002
- **Description**: As the owner, I want to change letters that the document's font already has so that the result is identical in style.
- **Acceptance criteria**:

  - The edited row uses the same font as before, read back from the saved file.
  - Size, colour and spacing of the row are unchanged.
  - The label shows Exact before typing starts.

### 10.3. Type a letter the PDF does not carry

- **ID**: GH-003
- **Description**: As the owner, I want new letters taken from the same font on my computer so that Office documents stay in their own typeface.
- **Acceptance criteria**:

  - With the font installed and embedding allowed, the new letter is drawn in that font and the label shows Exact.
  - Fonts in collection files (`.ttc`) are found.
  - The saved file grows by less than 100 KB for a one-word edit.

### 10.4. Use a close match

- **ID**: GH-004
- **Description**: As the owner, I want a stand-in with the same letter widths when the font is not available so that lines do not move.
- **Acceptance criteria**:

  - For Arial, Helvetica, Times New Roman, Times, Courier New, Courier, Calibri, Cambria and Georgia, the paired font of 4.1 is used.
  - The label shows Close match and names both fonts.
  - Line breaks of the paragraph are the same as before the edit when the text length is unchanged.

### 10.5. Never change the font silently

- **ID**: GH-005
- **Description**: As the owner, I want to be asked before any other font is used so that I am never surprised after saving.
- **Acceptance criteria**:

  - A Substitute is applied only after I confirm, and cancelling leaves the paragraph untouched.
  - No edit produces a font that is not stored in the file.
  - Letters that were in the paragraph before keep their font in every case.

### 10.6. Never lose a letter

- **ID**: GH-006
- **Description**: As the owner, I want every typed letter to be visible so that a printed page matches what search finds.
- **Acceptance criteria**:

  - For every test edit, the text read from the rendered page equals the text stored in the file.
  - A letter no available font can draw is refused with the letter named.

### 10.7. See the result before typing

- **ID**: GH-007
- **Description**: As the owner, I want a label on the selected paragraph so that I know what kind of result to expect.
- **Acceptance criteria**:

  - Selecting a paragraph shows its font name and Exact, Close match or Substitute within 100 ms.
  - The label is a word with an icon, not a colour alone.
  - Close match and Substitute name the font that would make the edit exact.

### 10.8. Reflow a paragraph

- **ID**: GH-008
- **Description**: As the owner, I want a paragraph to rewrap when I add or remove words so that it reads like the original.
- **Acceptance criteria**:

  - Alignment, indents, line spacing and justification are the same as before.
  - Rows the edit does not reach keep their position to within 0.01 point.
  - Text that differs by less than 2% in width keeps its line breaks.

### 10.9. Change only one line

- **ID**: GH-009
- **Description**: As the owner, I want a Line mode so that a tight layout cannot shift.
- **Acceptance criteria**:

  - In Line mode no other row of the page changes position.
  - A row that would run past its box is shown as too long before it is applied.

### 10.10. Make room for more text

- **ID**: GH-010
- **Description**: As the owner, I want a growing paragraph to push what is under it so that nothing overlaps.
- **Acceptance criteria**:

  - Paragraphs directly below in the same column move down by the amount added, and keep their gaps.
  - Their underlines, highlights and links move with them.
  - When the page has no room, nothing is overprinted and the app offers to shrink the text or resize the box.

### 10.11. Keep a paragraph whole

- **ID**: GH-011
- **Description**: As the owner, I want an edited paragraph to stay one paragraph so that the next edit works the same way.
- **Acceptance criteria**:

  - After save and reopen, an edited paragraph is one block in at least 99% of test edits.
  - A second edit to the same paragraph loses no text.

### 10.12. Change the formatting

- **ID**: GH-012
- **Description**: As the owner, I want to restyle selected text so that I can design as well as correct.
- **Acceptance criteria**:

  - Font, size, colour, bold, italic, underline, letter spacing, line spacing and alignment apply to a selection or a whole paragraph.
  - Bold and italic come from the text's own family (4.1), and the rows stay where they are. Ctrl+B, Ctrl+I and Ctrl+U do what the buttons do.
  - Each change shows live and is one undo step.
  - Text outside the selection keeps its formatting.

### 10.13. Find and replace

- **ID**: GH-013
- **Description**: As the owner, I want to replace a term everywhere so that I do not edit forty pages by hand.
- **Acceptance criteria**:

  - Each replacement follows 4.1 and 4.2.
  - The result lists exact, close-match and skipped matches with their pages.
  - No replacement writes a blank, and the whole action is one undo step.

### 10.14. Add text that matches

- **ID**: GH-014
- **Description**: As the owner, I want new text to take the style around it so that additions look original.
- **Acceptance criteria**:

  - A new text box starts with the font, size and colour of the nearest paragraph.
  - It snaps to that paragraph's left edge and line spacing.

### 10.15. Edit tables and lists

- **ID**: GH-015
- **Description**: As the owner, I want to edit a table cell or a list item so that the rest of the table or list stays put.
- **Acceptance criteria**:

  - Text in one cell does not join the cell beside it.
  - A list item keeps its bullet or number and its hanging indent.
  - Editing one item does not change the others.

### 10.16. Edit rotated text

- **ID**: GH-016
- **Description**: As the owner, I want to edit landscape and rotated pages so that scans and wide tables work too.
- **Acceptance criteria**:

  - On pages rotated by 90, 180 and 270 degrees, the edited row stays on its baseline and the other rows do not move.
  - Right-aligned text keeps its right edge.

### 10.17. Keep the structure

- **ID**: GH-017
- **Description**: As the owner, I want tags, links and bookmarks kept so that the file still works for screen readers and navigation.
- **Acceptance criteria**:

  - After an edit in a tagged PDF, each row still has its own tag and no tag contains another row's text.
  - Links and bookmarks on the page still point to the same places.

### 10.18. Undo and redo

- **ID**: GH-018
- **Description**: As the owner, I want deep undo so that I can try things safely.
- **Acceptance criteria**:

  - At least 200 steps can be undone and redone in order, also after a save.
  - One visit to a paragraph is one step, and the menu names it.

### 10.19. Save without risk

- **ID**: GH-019
- **Description**: As the owner, I want saves that can never damage the file I was sent.
- **Acceptance criteria**:

  - A save that is interrupted leaves the previous file intact.
  - "Restore original" brings back the file exactly as it was first opened, byte for byte.
  - qpdf accepts every saved test file.

### 10.20. Recover after a crash

- **ID**: GH-020
- **Description**: As the owner, I want my work back after a crash so that I lose almost nothing.
- **Acceptance criteria**:

  - After a forced quit, at most the last 10 seconds of edits are lost.
  - Recovery is offered at the next start and can be declined.

### 10.21. Respect signed and protected files

- **ID**: GH-021
- **Description**: As the owner, I want clear warnings on signed and restricted PDFs so that I do not break them by accident.
- **Acceptance criteria**:

  - Editing a signed PDF warns that the signature will be broken and offers a copy.
  - A PDF that forbids editing asks for the owner password and stays read-only without it.
  - A password-protected PDF is saved encrypted with the same settings.

### 10.22. Arrange what is on the page

- **ID**: GH-022
- **Description**: As a designer, I want to move, resize and align items so that I can rework a layout.
- **Acceptance criteria**:

  - Text boxes and pictures move and resize by dragging, with guides that snap to edges and centres of other items.
  - Align and distribute work on two or more selected items.
  - Arrow keys move by 1 point, and by 10 with Shift.

### 10.23. Work with pictures

- **ID**: GH-023
- **Description**: As a designer, I want to add, replace and crop pictures so that I can update logos and figures.
- **Acceptance criteria**:

  - A replaced picture keeps the position and size of the old one.
  - Pictures are stored without being compressed again.

### 10.24. Add page furniture

- **ID**: GH-024
- **Description**: As a designer, I want headers, footers, page numbers and watermarks so that documents look finished.
- **Acceptance criteria**:

  - Each can be added to a page range, changed later and removed completely.
  - A preview shows the result before it is applied.

### 10.25. Read comfortably

- **ID**: GH-025
- **Description**: As a reader, I want smooth scrolling and sharp text so that long documents are pleasant.
- **Acceptance criteria**:

  - Scrolling a 200-page text PDF keeps late frames under 1% on both computers.
  - Text is sharp within 150 ms after a zoom ends.
  - Search highlights every match and steps through them.

### 10.26. Organise pages

- **ID**: GH-026
- **Description**: As the owner, I want to reorder, rotate, delete, extract, split and combine pages.
- **Acceptance criteria**:

  - Each action works on a multiple selection and is one undo step.
  - Combined files keep their links, form fields and bookmarks.

### 10.27. Comment and highlight

- **ID**: GH-027
- **Description**: As a reviewer, I want highlights, notes and stamps so that I can mark a document without changing it.
- **Acceptance criteria**:

  - Comments appear in a list, can be replied to and deleted.
  - Other PDF apps show the same comments.

### 10.28. Fill and sign

- **ID**: GH-028
- **Description**: As the owner, I want to fill forms and sign so that I do not need to print.
- **Acceptance criteria**:

  - Every field type of a standard form can be filled and saved.
  - A drawn, typed or picture signature can be placed and flattened.
  - A certificate signature validates in another PDF app.

### 10.29. Protect and redact

- **ID**: GH-029
- **Description**: As the owner, I want passwords and true redaction so that private content stays private.
- **Acceptance criteria**:

  - A password-protected file opens in other PDF apps with that password.
  - Redacted text cannot be found by search or copy in the saved file.

### 10.30. Correct a scanned page

- **ID**: GH-030
- **Description**: As the owner, I want to correct words on a scan so that I do not have to retype the page.
- **Acceptance criteria**:

  - Text recognition makes the page searchable without changing the picture.
  - A corrected word covers the old one in the paper's colour and is labelled approximate.

### 10.31. Edit Hindi

- **ID**: GH-031
- **Description**: As the owner, I want to edit Hindi text so that vowel signs and joined letters stay correct.
- **Acceptance criteria**:

  - किताब stays किताब after an edit, on screen and in the saved file.
  - Conjuncts, nukta and the reph are drawn as the font defines them.
  - Copying the edited text gives the letters in typing order.

### 10.32. Export and print

- **ID**: GH-032
- **Description**: As the owner, I want pictures, text and paper copies of my pages.
- **Acceptance criteria**:

  - Pages export as PNG and JPEG at a chosen resolution, and as plain text in reading order.
  - Printing uses the system's print dialog on both systems.
  - Word export is offered with the note "basic layout".

### 10.33. Keep everything private

- **ID**: GH-033
- **Description**: As the owner, I want my documents to stay on my own computers.
- **Acceptance criteria**:

  - Every version 1 feature works with the network off.
  - The app makes no outgoing connection unless I ask for an update check or agree to a download.
  - No account or sign-in exists, and agent control is off by default.

### 10.34. Choose the look

- **ID**: GH-034
- **Description**: As the owner, I want a modern look in dark and light so that the app is pleasant all day.
- **Acceptance criteria**:

  - Dark, light and automatic can be chosen, with at least six accent colours.
  - Text reaches a contrast of 4.5 to 1 in both looks.
  - With "Reduce motion" on, movements become plain fades.

### 10.35. Feel at home on each system

- **ID**: GH-035
- **Description**: As the owner, I want the app to behave like a Windows app on Windows and a Mac app on the Mac.
- **Acceptance criteria**:

  - The Mac has a menu bar with Cmd shortcuts, pinch to zoom and two-finger scroll; Windows uses Ctrl shortcuts and its own window buttons.
  - Text is sharp at 100%, 150% and 200% display scaling.
  - The app can be set as the default for PDF files on both systems.

### 10.36. Install and update

- **ID**: GH-036
- **Description**: As the owner, I want a normal installer for each system so that setup takes a minute.
- **Acceptance criteria**:

  - Every push to `main` produces a Windows installer, a portable zip and a Mac `.dmg` as downloads.
  - Installing needs no developer tools and no administrator rights on Windows.
  - The first-start warning for unsigned builds is explained in the README.

### 10.37. Reach every tool quickly

- **ID**: GH-037
- **Description**: As the owner, I want a command palette so that I never hunt through menus.
- **Acceptance criteria**:

  - Ctrl+K or Cmd+K finds every command by name.
  - Tools that are not finished do not appear.

### 10.38. See proof for every build

- **ID**: GH-038
- **Description**: As the owner, I want each build scored on real edits so that I can trust it without testing everything myself.
- **Acceptance criteria**:

  - Every push runs the six checks of 9.5 on every test file and publishes the table.
  - A change that lowers any accepted score cannot be merged.
  - The same tool scores my PDFelement reference edits for comparison.

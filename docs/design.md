# How PDFount looks, and why

PDFount changes the words in a PDF in the font they were set in. The look comes from that promise: a type foundry, calm
and exact. The document is the brightest thing in the window, and everything else keeps out of its way.

## Principles

1. **The page comes first.** Tools stand around it on a quiet canvas. Nothing covers it unless you asked for it.
2. **Show what is useful now.** Six modes, five to eight tools in each, the rest under More. The panel on the right shows
   what is selected and nothing else.
3. **Say it plainly.** Short sentences, no jargon. A question names what will happen and offers both ways out.
4. **Never by colour alone.** A state has an icon and a word as well.
5. **One filled button in a view**, for the most likely next step.

## Colours

The theme is called Verdigris, after the green-blue patina of old type metal. Surfaces are cool porcelain with a trace of
green, never cream and never pure grey. Dark is made with the same care as light.

| Colour | What it means |
|---|---|
| Verdigris | Exact: the new letters come from the text's own font. It is also the first of the six accents |
| Amber | Close match: another font with the same widths stands in |
| Rose | Substitute: another font that looks different would stand in, so PDFount asks first |
| Coral | The one place being edited: the caret, the guides, the dot of an unsaved file |
| Accent | What is chosen and what to press. Six to choose from; the meaning of "exact" stays verdigris in all of them |

Text stands out from its background by at least 4.5 to 1, and the edges of controls by 3 to 1. A test checks this for
every accent, light and dark.

## Type

- **Figtree** for the interface: 13 points for controls, 12 for notes.
- **Bricolage Grotesque** for titles and the start page. Its ink traps are a detail from metal type.
- Numbers that change while you watch are all equally wide, so nothing beside them moves.

## Parts

- **Islands** hold tools and panels: round corners, a hairline, and a soft shadow only where they float over the page.
- **The mode switch** is one pill, with a highlight that slides to the mode you pick.
- **The font card** opens the panel for a paragraph: "Aa" in its own font, the font's name, Exact, Close match or
  Substitute, one sentence, and how to make it exact.
- **Frames** around paragraphs are hairlines that get stronger under the pointer.
- **The page and zoom bar** floats at the lower edge of the page.
- **Cards** on the start page show the top of a file's first page.
- **Dialogs** have a plain title in line with their text. While one is open, everything behind it dims alike.
- **Empty lists** say in one line what will appear there.

## Motion

Things move for 90 to 200 milliseconds, quickly at first and then slowing down, and only to show where something came
from. A movement can be turned back at any moment. Nothing moves while you type or scroll. With reduced motion, things
fade in place. A window in which nothing happens draws nothing.

## Where it lives

| What | File |
|---|---|
| Colours and accents | `crates/ui-egui/src/look/verdigris.json` |
| Sizes, gaps, corners and type sizes | `crates/ui-egui/src/look/sizes.json` |
| How the framework's parts are drawn | `crates/ui-egui/src/look.rs` |
| The parts PDFount draws itself | `crates/ui-egui/src/kit.rs` |
| The window | `crates/ui-egui/src/chrome.rs` and `chrome/` |

Code takes colours, sizes and type from these files. To see a change, make pictures of every screen without opening a
window:

```text
cargo run -p pdfcraft-ui-egui --example shots -- <out folder> <folder of PDFs> --theme both
```

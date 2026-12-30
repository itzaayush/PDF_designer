//! The question before typed letters are set in another font than the text around them. It names the letters, the font
//! that would stand in and the one to install, and the document stays as it is until it is answered.

use craft::ui::dialog::{DialogId, DialogResult, PromptChoice, StandardPrompt};
use pdfcraft_engine::{DocId, Edit, FontCheck, FontMatch};

use crate::PdfCraftApp;
use crate::i18n::fmt;
use crate::panels::font_card::{letters_said, stand_in_name};

/// An edit that waits for the answer.
pub(crate) struct Waiting {
    dialog: DialogId,
    doc: DocId,
    edit: Edit,
}

impl PdfCraftApp {
    /// What `edit` of the document in tab `i` needs another font for, when that font only resembles the text's own and
    /// nobody has agreed to it.
    pub(crate) fn needs_substitute(&self, i: usize, edit: &Edit) -> Option<FontCheck> {
        let Edit::EditTextBlock { page, block, text, style } = edit else { return None };
        // A font the person picked is no stand-in.
        let picked =
            style.resource.is_some() || style.family.is_some() || style.ranges.iter().any(|range| range.resource.is_some() || range.family.is_some());
        if style.allow_substitute || picked {
            return None;
        }
        let doc = self.session.get(self.views.get(i)?.id)?;
        let check = doc.text_font_check(*page, *block, Some(text)).ok()?;
        if check.matches != FontMatch::Substitute || check.stand_in.is_none() {
            return None;
        }
        // Letters the paragraph had before are nothing new.
        let before = doc.text_blocks(*page).get(*block).and_then(|paragraph| doc.text_font_check(*page, *block, Some(&paragraph.editor_text)).ok());
        let new = |letter: &char| before.as_ref().is_none_or(|before| !before.missing.contains(letter));
        check.missing.iter().any(new).then_some(check)
    }

    /// Asks whether `edit` may use the font `check` names. The paragraph stays open with what was typed meanwhile.
    pub(crate) fn ask_substitute(&mut self, i: usize, edit: Edit, check: &FontCheck) {
        let (Some(view), Edit::EditTextBlock { page, block, .. }) = (self.views.get_mut(i), &edit) else { return };
        if let Some(typed) = view.session.applied_editor.take_if(|typed| (typed.page, typed.block) == (*page, *block)) {
            view.session.line_editor = Some(typed);
        }
        view.session.pending_text_open = None;
        let doc = view.id;
        if self.prompts.substitute.is_some() {
            return;
        }
        let font = if check.font.is_empty() { tl!("this font").to_owned() } else { check.font.clone() };
        let letters = letters_said(&check.missing);
        let other = stand_in_name(check).unwrap_or_default();
        let said = |text: &str| fmt(text, &[("font", &font), ("letters", &letters), ("other", &other)]);
        let one = check.missing.len() == 1;
        let title = if one { tl!("Set {letters} in another font?") } else { tl!("Set some letters in another font?") };
        let offer = if one {
            tl!("PDFount can set it in {other} instead. It will look a little different from the text around it.")
        } else {
            tl!("PDFount can set them in {other} instead. They will look a little different from the text around them.")
        };
        let prompt = StandardPrompt::custom(said(tl!("This document’s {font} has no {letters}, and {font} is not on this computer.")))
            .title(said(title))
            .paragraph(said(offer))
            .note(said(tl!("For an exact match, keep the original, install {font} and make the change again.")))
            .button(PromptChoice::Proceed, tl!("Use it"))
            .button(PromptChoice::Alternate, tl!("Keep the original"))
            .instance("substitute-font");
        let dialog = self.dialogs.open(prompt);
        self.prompts.substitute = Some(Waiting { dialog, doc, edit });
    }

    /// Takes the answer: the change with its stand-in font, the paragraph as it was, or back to typing.
    pub(crate) fn substitute_pass(&mut self, ctx: &egui::Context) {
        let Some(waiting) = self.prompts.substitute.as_ref() else { return };
        let (dialog, doc) = (waiting.dialog, waiting.doc);
        let Some(result) = self.dialogs.take_by_id::<StandardPrompt>(dialog) else {
            if self.session.get(doc).is_none() {
                self.dialogs.cancel_by_id(ctx, dialog);
                self.prompts.substitute = None;
            }
            return;
        };
        let choice = match result {
            DialogResult::Ok(answer) => answer.choice,
            _ => PromptChoice::Cancel,
        };
        let Some(Waiting { edit, .. }) = self.prompts.substitute.take() else { return };
        let Some(i) = self.asking_tab(doc) else { return };
        let Some(view) = self.views.get_mut(i) else { return };
        if choice == PromptChoice::Cancel {
            if let Some(typed) = view.session.line_editor.as_mut() {
                typed.focus = true;
            }
            return;
        }
        let Edit::EditTextBlock { page, block, text, mut style } = edit else { return };
        let open = view.session.line_editor.take_if(|typed| (typed.page, typed.block) == (page, block));
        if choice == PromptChoice::Proceed {
            style.allow_substitute = true;
            view.session.applied_editor = open;
            self.active = Some(i);
            self.apply_edit(ctx, Edit::EditTextBlock { page, block, text, style });
        }
        ctx.request_repaint();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A page whose paragraph is in a font that is neither installed nor known, with only the letters it uses.
    fn app() -> Result<(PdfCraftApp, egui::Context), Box<dyn std::error::Error>> {
        let objects = [
            "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 300 200] >>".to_owned(),
            "<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>".to_owned(),
            "<< /Length 47 >>\nstream\nBT /F1 14 Tf 30 120 Td (Printed letters) Tj ET\nendstream".to_owned(),
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".to_owned(),
        ];
        let mut bytes = b"%PDF-1.7\n".to_vec();
        let mut at = Vec::new();
        for (index, object) in objects.iter().enumerate() {
            at.push(bytes.len());
            bytes.extend(format!("{} 0 obj\n{object}\nendobj\n", index + 1).bytes());
        }
        let start = bytes.len();
        bytes.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).bytes());
        at.iter().for_each(|offset| bytes.extend(format!("{offset:010} 00000 n \n").bytes()));
        bytes.extend(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{start}\n%%EOF\n", objects.len() + 1).bytes());
        let ctx = egui::Context::default();
        let mut app = PdfCraftApp::for_unit_tests();
        app.set_option(&ctx, "language", "en")?;
        app.open_bytes(&ctx, "a.pdf", None, bytes)?;
        Ok((app, ctx))
    }

    fn text(app: &PdfCraftApp) -> String {
        app.session.get(app.views[0].id).map(|doc| doc.text_blocks(0)[0].text.clone()).unwrap_or_default()
    }

    fn typed(text: &str) -> Edit {
        Edit::EditTextBlock { page: 0, block: 0, text: text.into(), style: Default::default() }
    }

    #[test]
    fn letters_the_font_lacks_wait_for_an_answer_and_others_do_not() -> Result<(), Box<dyn std::error::Error>> {
        let (mut app, ctx) = app()?;
        assert!(app.apply_edit(&ctx, typed("Printed words")), "letters the font has need no question");
        assert!(app.prompts.substitute.is_none());

        // Devanagari is neither in the font nor in its twin: another face would draw it.
        let hindi = typed("Printed \u{915}");
        assert!(app.needs_substitute(0, &hindi).is_some_and(|check| check.missing == ['\u{915}']));
        assert!(!app.apply_edit(&ctx, hindi));
        assert!(app.prompts.substitute.is_some(), "the question is asked");
        assert_eq!(text(&app), "Printed words", "nothing changes before the answer");
        Ok(())
    }

    #[test]
    fn an_agreed_font_and_a_picked_one_are_not_asked_about() -> Result<(), Box<dyn std::error::Error>> {
        let (app, _) = app()?;
        let mut agreed = typed("Printed \u{915}");
        if let Edit::EditTextBlock { style, .. } = &mut agreed {
            style.allow_substitute = true;
        }
        assert!(app.needs_substitute(0, &agreed).is_none());
        let mut picked = typed("Printed \u{915}");
        if let Edit::EditTextBlock { style, .. } = &mut picked {
            style.resource = Some("F1".into());
        }
        assert!(app.needs_substitute(0, &picked).is_none());
        Ok(())
    }
}

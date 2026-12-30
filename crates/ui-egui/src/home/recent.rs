//! The files opened before, as cards: the top of the first page, the name, and how much is in it.

use craft::theme::TypeRole;
use craft::ui::contract::{Show as _, ShowContainer as _};
use craft::ui::display::Divider;
use craft::ui::menu::{Menu, MenuItem};
use craft::ui::primitives::textures::{Priority, TextureState, ThumbRequest};
use craft::ui::shell::ThumbKey;
use craft::ui::style::UiTokens;
use egui::epaint::RectShape;
use egui::{Align2, Color32, CornerRadius, Rect, Sense, Ui, Vec2, pos2, vec2};

use super::first_pages::{self, FirstPages};
use crate::RecentFile;
use crate::i18n::fmt;
use crate::kit::{Board, Brush, Lit, Spot, Weight, mix};
use crate::panels::human_size;

/// The least width of a card. As many as fit stand in a row and share what is left.
const LEAST: f32 = 180.0;

/// What someone did with a card.
pub(super) enum Did {
    Open(String),
    Remove(String),
    #[cfg(not(target_arch = "wasm32"))]
    Reveal(String),
    Clear,
}

/// The round button at `button` that takes something off the page. It shows over its own thing only (`over`, 0 to 1), and
/// while the keyboard is at it.
pub(super) fn way_off(brush: &Brush, button: Rect, over: f32, lit: Lit) {
    let shown = if lit.focused { 1.0 } else { over };
    if shown <= 0.0 {
        return;
    }
    let t = brush.tokens();
    let c = &t.color;
    let radius = button.height() / 2.0;
    let brush = brush.faded(shown);
    brush.fill(button, radius, mix(c.surface.panel, c.state.hover, lit.hover));
    brush.edge(button, radius, t.stroke.thin, c.line.border);
    brush.icon(Rect::from_center_size(button.center(), Vec2::splat(t.size.icon.glyph_sm)), "close", c.text.normal);
    if lit.focused {
        brush.ring(button, radius);
    }
}

/// The cards of `files`, the last opened first.
pub(super) fn cards(ui: &mut Ui, files: &[RecentFile]) -> Option<Did> {
    let brush = Brush::new(ui);
    let t = brush.tokens().clone();
    let gap = t.space.pad.regular;
    let width = ui.available_width();
    let columns = ((width + gap) / (LEAST + gap)).floor().max(1.0);
    let (across, columns) = ((width - gap * (columns - 1.0)) / columns, columns as usize);
    let picture = vec2(across, across * f32::from(first_pages::SHAPE.1) / f32::from(first_pages::SHAPE.0));
    let pad = t.space.pad.control;
    let (name, note) = (t.typography.label.line_height, t.typography.caption.line_height);
    let card = vec2(across, picture.y + pad * 2.0 + name + note);
    let rows = files.len().div_ceil(columns);
    let place = |at: usize| {
        let min = pos2((at % columns) as f32 * (card.x + gap), (at / columns) as f32 * (card.y + gap));
        Rect::from_min_size(min, card)
    };
    let about = |file: &RecentFile| {
        let pages = crate::i18n::trn(crate::i18n::current(), file.pages as u64, "{n} page", "{n} pages");
        format!("{pages} · {}", human_size(file.size))
    };
    let spots: Vec<Spot> =
        files.iter().enumerate().map(|(at, file)| Spot::new(place(at), format!("{}, {}", file.name, about(file))).tip(file.path.clone())).collect();
    let side = t.size.control.sm;
    let corners: Vec<Spot> = files
        .iter()
        .enumerate()
        .map(|(at, file)| {
            let corner = place(at).right_top() + vec2(-t.space.gap.inline - side / 2.0, t.space.gap.inline + side / 2.0);
            let said = fmt(tl!("Remove {name} from Recent"), &[("name", &file.name)]);
            Spot::new(Rect::from_center_size(corner, Vec2::splat(side)), said.clone()).tip(said)
        })
        .collect();

    let (rect, _) = ui.allocate_exact_size(vec2(width, card.y * rows as f32 + gap * rows.saturating_sub(1) as f32), Sense::hover());
    let out = Board::new(tl!("Recent"), rect.size(), &spots).list().menus().deletable().show_at(ui, rect);
    let removes = Board::new(tl!("Remove from Recent"), rect.size(), &corners).show_at(ui, rect);

    let ctx = ui.ctx().clone();
    let (store, source) = (first_pages::store(&ctx), FirstPages::of(files));
    let request = ThumbRequest::for_cell(picture.x, ctx.pixels_per_point());
    let c = &t.color;
    let radius = t.shape.radius.panel;
    let view = ui.clip_rect();
    for (at, file) in files.iter().enumerate() {
        let face = place(at).translate(rect.min.to_vec2());
        if !face.intersects(view) {
            continue;
        }
        let (Some(lit), Some(remove)) = (out.lit.get(at), removes.lit.get(at)) else { continue };
        let over = lit.hover.max(remove.hover);
        brush.shadow(face, radius, over * 3.0);
        brush.fill(face, radius, if lit.pressed { mix(c.surface.panel, c.state.pressed, 0.5) } else { mix(c.surface.panel, c.surface.raised, over) });

        let top = Rect::from_min_size(face.min, picture);
        let round = CornerRadius { sw: 0, se: 0, ..UiTokens::corner(radius) };
        let state = store.state(&ctx, &source, &ThumbKey::Recent(file.path.as_str().into()), &request, Priority::VISIBLE);
        match (state.shown(), &state) {
            (Some(texture), _) => {
                // A page wider than the picture stands at its top; its paper goes on under it.
                let size = texture.size_vec2();
                let page = Rect::from_min_size(top.min, vec2(top.width(), (size.y / size.x.max(1.0) * top.width()).min(top.height())));
                brush.painter.rect_filled(top, round, Color32::WHITE);
                brush.painter.add(RectShape::filled(page, round, Color32::WHITE).with_texture(texture.id, texture.uv()));
            }
            (None, TextureState::Loading { .. }) => {
                brush.painter.rect_filled(top, round, crate::kit::ink(c.surface.raised));
                crate::chrome::strip::page_on_its_way(&brush, top.shrink2(vec2(top.width() * 0.08, 0.0)));
            }
            _ => {
                brush.painter.rect_filled(top, round, crate::kit::ink(c.surface.sunken));
                brush.icon(Rect::from_center_size(top.center(), Vec2::splat(t.size.icon.lg * 1.4)), "file-text", c.line.mark);
            }
        }
        brush.fill(Rect::from_min_size(top.left_bottom(), vec2(top.width(), t.stroke.thin)), 0.0, c.line.divider);
        brush.edge(face, radius, t.stroke.thin, mix(c.line.border, c.line.button_edge, over));
        if lit.focused {
            brush.ring(face, radius);
        }

        let words = top.left_bottom() + vec2(pad, pad);
        let room = face.width() - pad * 2.0;
        brush.text(words, Align2::LEFT_TOP, &file.name, brush.font(TypeRole::Label, Weight::Medium), c.text.normal, room);
        brush.text(words + vec2(0.0, name), Align2::LEFT_TOP, &about(file), brush.font(TypeRole::Caption, Weight::Regular), c.text.muted, room);

        if let Some(corner) = corners.get(at) {
            way_off(&brush, corner.rect.translate(rect.min.to_vec2()), over, *remove);
        }
    }

    let path = |at: Option<usize>| at.and_then(|at| files.get(at)).map(|file| file.path.clone());
    if let Some(path) = path(removes.picked).or_else(|| path(out.deleted)) {
        return Some(Did::Remove(path));
    }
    if let Some(path) = path(out.picked) {
        return Some(Did::Open(path));
    }
    let mut did = None;
    if let Some(path) = path(out.menu) {
        Menu::context(tl!("Recent file"), &out.response).show(ui, |ui, _| {
            let mut row = |ui: &mut Ui, label: &'static str, does: Did| {
                if MenuItem::new(label).show(ui).ran {
                    did = Some(does);
                }
            };
            row(ui, tl!("Open"), Did::Open(path.clone()));
            #[cfg(not(target_arch = "wasm32"))]
            row(ui, tl!("Show in folder"), Did::Reveal(path.clone()));
            row(ui, tl!("Remove from Recent"), Did::Remove(path.clone()));
            Divider::horizontal().show(ui);
            row(ui, tl!("Clear Recent Files"), Did::Clear);
        });
    }
    did
}

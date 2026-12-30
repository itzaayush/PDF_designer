//! The parts PDFount draws itself: a painter that speaks in the theme's colours and type, movement by the theme's
//! times, a board of pressable places, and islands. The framework's components do the rest.

use std::sync::Arc;

use craft::behavior::overlay::{Align, Side};
use craft::behavior::{Cursor, CursorIcon, CursorPriority, IconId, Metrics, MotionKind, NavShape, PartKey, Playback, Roving, Sense};
use craft::theme::{Rgba, Tokens, TypeRole};
use craft::ui::contract::overlay::{Anchor, Place};
use craft::ui::contract::{
    Access, Animate as _, Bind, BindMut, BodyCx, BodyLayout, Common, Component, Container, ContainerProps, Cx, Focus as _, Interpolate, MeasureCx,
    Mount, NoValue, Outcome, Overlay, Pad, PartsCx, Pointer as _, Props, Role, ShellPane, Show as _, ShowContainer as _, Sizing, spec,
};
use craft::ui::primitives::textures::CachedTexture;
use craft::ui::primitives::{IconSpec, paint_icon};
use craft::ui::runtime::cursor;
use craft::ui::runtime::env::Env;
use craft::ui::runtime::focus::KeyUse;
use craft::ui::runtime::keys::Intent;
use craft::ui::shell::ShellRegion;
use craft::ui::style::{ComponentStyle, DataColor, Flags, StyleCx, SurfaceKind, UiTokens};
use egui::epaint::ClippedShape;
use egui::layers::ShapeIdx;
use egui::{
    Align2, Color32, Context, FontFamily, FontId, Id, LayerId, Painter, Pos2, Rect, Response, Shape, Stroke, StrokeKind, Ui, Vec2, pos2, vec2,
};

// ───────────────────────────────────────────────────────────────────────────── movement

/// How long the parts of the window take to move, in milliseconds.
pub(crate) mod time {
    /// A colour or an ink changing under the pointer.
    pub const FADE: f32 = 110.0;
    /// A marker sliding to the chosen place.
    pub const SLIDE: f32 = 180.0;
    /// A panel or an island arriving.
    pub const ARRIVE: f32 = 200.0;
}

/// A value on its way to a target.
#[derive(Clone, Copy)]
struct Way<T> {
    from: T,
    to: T,
    since: f64,
}

/// Fast at first, slowing down at the end.
fn ease_out(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

/// `to`, approached over `millis` from wherever the value under `id` is now, so a movement can be turned back at any
/// moment. The first call starts at `to`. With reduced motion a movement jumps to its end and a fade still runs.
pub(crate) fn glide<T: Interpolate>(ui: &Ui, id: Id, to: T, millis: f32, kind: MotionKind) -> T {
    let ctx = ui.ctx();
    let still = Way { from: to, to, since: f64::NEG_INFINITY };
    let kept = ctx.data(|d| d.get_temp::<Way<T>>(id));
    if Env::of(ui).motion.mode.playback(kind) != Playback::Run {
        if kept.is_none_or(|way| way.to != to || way.from != to) {
            ctx.data_mut(|d| d.insert_temp(id, still));
        }
        return to;
    }
    let now = ctx.input(|i| i.time);
    let mut way = kept.unwrap_or_else(|| {
        ctx.data_mut(|d| d.insert_temp(id, still));
        still
    });
    let at = |way: &Way<T>| T::lerp(way.from, way.to, ease_out(((now - way.since) * 1000.0 / f64::from(millis)) as f32));
    if way.to != to {
        way = Way { from: at(&way), to, since: now };
        ctx.data_mut(|d| d.insert_temp(id, way));
    }
    if (now - way.since) * 1000.0 >= f64::from(millis) {
        return to;
    }
    ctx.request_repaint();
    at(&way)
}

/// `on` as 0 to 1, faded between.
pub(crate) fn fade(ui: &Ui, id: Id, on: bool) -> f32 {
    glide(ui, id, f32::from(u8::from(on)), time::FADE, MotionKind::Fade)
}

// ───────────────────────────────────────────────────────────────────────────── the board

/// One pressable place of a [`Board`].
pub(crate) struct Spot {
    /// From the board's top left corner.
    pub rect: Rect,
    /// What a screen reader says, and what automation finds.
    pub name: String,
    pub description: Option<String>,
    pub tip: Option<String>,
    pub enabled: bool,
    pub selected: bool,
}

impl Spot {
    pub fn new(rect: Rect, name: impl Into<String>) -> Self {
        Self { rect, name: name.into(), description: None, tip: None, enabled: true, selected: false }
    }

    pub fn description(mut self, text: impl Into<String>) -> Self {
        self.description = Some(text.into());
        self
    }

    pub fn tip(mut self, text: impl Into<String>) -> Self {
        self.tip = Some(text.into());
        self
    }

    pub fn enabled(mut self, on: bool) -> Self {
        self.enabled = on;
        self
    }

    pub fn selected(mut self, on: bool) -> Self {
        self.selected = on;
        self
    }
}

/// How a place of the board is to be painted now.
#[derive(Clone, Copy, Default)]
pub(crate) struct Lit {
    /// 0 to 1.
    pub hover: f32,
    pub pressed: bool,
    /// The keyboard is at it.
    pub focused: bool,
}

const SPOT: PartKey = PartKey::new("spot");

#[derive(Clone, Debug, PartialEq, ComponentStyle)]
pub(crate) struct BoardStyle {
    #[style(metrics)]
    metrics: Metrics,
}

/// Pressable places: one Tab stop, whose arrows, Home and End go between them, and Enter, Space or a click picks one. It
/// paints nothing: the caller paints each place with what [`BoardOutput`] says.
#[derive(Component, Props)]
pub(crate) struct Board<'a> {
    #[common]
    common: Common,
    size: Vec2,
    spots: &'a [Spot],
    role: Role,
    spot_role: Role,
    deletes: bool,
    menus: bool,
    lit: Vec<Lit>,
    picked: Option<usize>,
    menu: Option<usize>,
    deleted: Option<usize>,
}

/// What happened on a [`Board`] in this pass.
pub(crate) struct BoardOutput {
    pub response: Response,
    pub lit: Vec<Lit>,
    pub picked: Option<usize>,
    /// The place whose context menu was asked for last.
    pub menu: Option<usize>,
    /// The place Delete was pressed on.
    pub deleted: Option<usize>,
}

impl Outcome for BoardOutput {
    type Value = NoValue;

    fn response(&self) -> &Response {
        &self.response
    }
}

impl<'a> Board<'a> {
    /// A group of buttons named `label`.
    pub fn new(label: &str, size: Vec2, spots: &'a [Spot]) -> Self {
        let lit = vec![Lit::default(); spots.len()];
        Board {
            common: Common::new(),
            size,
            spots,
            role: Role::GROUP,
            spot_role: Role::BUTTON,
            deletes: false,
            menus: false,
            lit,
            picked: None,
            menu: None,
            deleted: None,
        }
        .label(label.to_owned())
    }

    /// The places are the pages of a switch.
    pub fn tabs(mut self) -> Self {
        (self.role, self.spot_role) = (Role::TAB_LIST, Role::TAB);
        self
    }

    /// The places are the entries of a list.
    pub fn list(mut self) -> Self {
        (self.role, self.spot_role) = (Role::LIST_BOX, Role::LIST_ITEM);
        self
    }

    /// One of the places is chosen.
    pub fn choices(mut self) -> Self {
        (self.role, self.spot_role) = (Role::RADIO_GROUP, Role::RADIO_BUTTON);
        self
    }

    /// Delete on a place is reported.
    pub fn deletable(mut self) -> Self {
        self.deletes = true;
        self
    }

    /// The places have a context menu: [`BoardOutput::menu`] says of which.
    pub fn menus(mut self) -> Self {
        self.menus = true;
        self
    }

    /// Shows the board at `rect`.
    pub fn show_at(self, ui: &mut Ui, rect: Rect) -> BoardOutput {
        let salt = ("board", self.common.label.as_str().to_owned());
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect).id_salt(salt));
        self.show(&mut child)
    }
}

impl Component for Board<'_> {
    const ROLE: Role = Role::GROUP;
    const ALT_ROLES: &'static [Role] = &[Role::TAB_LIST, Role::RADIO_GROUP, Role::LIST_BOX];
    const OVERLAYS: bool = false;
    const KEYS: KeyUse = KeyUse::of(craft::behavior::Input::Pointer).with_deletes();
    type Style = BoardStyle;
    type Output = BoardOutput;

    fn style(_: &StyleCx<'_>, _: BoardStyleKey) -> BoardStyle {
        BoardStyle { metrics: Metrics::new() }
    }

    fn sense(&self) -> Sense {
        Sense::HOVER
    }

    fn measure(&mut self, _: &MeasureCx<'_, Self>) -> Vec2 {
        self.size
    }

    fn parts(&mut self, rect: Rect, cx: &mut PartsCx<'_, Self>) {
        for (at, spot) in self.spots.iter().enumerate() {
            let mut part = cx.part(SPOT.at(at as u64), spot.rect.translate(rect.min.to_vec2()));
            if let Some(tip) = &spot.tip {
                part = part.tooltip(tip.clone());
            }
            if !spot.enabled {
                continue;
            }
            let sense = Sense::CLICK | Sense::FOCUS;
            part = part.sense(if self.menus { sense | Sense::CONTEXT_CLICK } else { sense }).focusable();
            if self.deletes {
                part = part.deletes();
            }
            if spot.selected {
                part.flags(Flags::CHECKED).selected();
            }
        }
        cx.roving(Roving::new(NavShape::Flat));
    }

    fn update(&mut self, cx: &mut Cx<'_, Self>) {
        for (at, _) in self.spots.iter().enumerate().filter(|(_, spot)| spot.enabled) {
            let part = SPOT.at(at as u64);
            // A right click is a click of the part too, but it asks for the menu and picks nothing.
            if self.menus && cx.part_context_menu(part).is_some() {
                self.menu = Some(at);
            } else if cx.part_activated(part).is_some() {
                self.picked = Some(at);
            }
        }
        if self.deletes
            && let Some(at) = cx.active_part().and_then(|part| part.index)
            && cx.intents().take_where(|intent| matches!(intent, Intent::Delete { .. })).is_some()
        {
            self.deleted = Some(at as usize);
        }
    }

    fn access(&self, access: &mut Access, _: &Cx<'_, Self>) {
        if self.role != Self::ROLE {
            access.role(self.role);
        }
        for (at, spot) in self.spots.iter().enumerate() {
            let node = access.node(SPOT.at(at as u64), self.spot_role);
            node.name = craft::ui::contract::Name::Text(spot.name.clone());
            node.enabled = spot.enabled;
            node.description = spot.description.clone();
            node.flags.set(if self.spot_role == Role::RADIO_BUTTON { Flags::CHECKED } else { Flags::SELECTED }, spot.selected);
        }
    }

    fn finish(mut self, cx: Cx<'_, Self>) -> BoardOutput {
        let active = cx.active_part().filter(|_| cx.focus_visible()).and_then(|part| part.index).map(|at| at as usize);
        for (at, spot) in self.spots.iter().enumerate() {
            let part = cx.part(SPOT.at(at as u64));
            let (hovered, pressed) = (part.hovered && spot.enabled, part.press.phase.button_down());
            let hover = cx.presence_keyed("hover", &at, hovered, (), spec::HOVER).t;
            self.lit[at] = Lit { hover, pressed: pressed && hovered, focused: active == Some(at) };
        }
        let _ = cx.exiting::<()>("hover", spec::HOVER);
        // The open menu is about the place it was opened on, for as long as it is open.
        let kept = cx.response.id.with("menu");
        let ctx = cx.response.ctx.clone();
        if let Some(at) = self.menu {
            ctx.data_mut(|d| d.insert_temp(kept, at));
        }
        let menu = self.menu.or_else(|| ctx.data(|d| d.get_temp(kept)));
        BoardOutput { response: cx.response.clone(), lit: self.lit, picked: self.picked, menu, deleted: self.deleted }
    }
}

// ───────────────────────────────────────────────────────────────────────────── islands

/// A region of the window on an island's surface at `rect`. F6 goes to it, and a screen reader says its `label` there.
pub(crate) fn island<R>(ui: &mut Ui, key: &'static str, label: &str, rect: Rect, body: impl FnMut(&mut Ui, &mut BodyCx<'_>) -> R) -> Option<R> {
    let brush = Brush::new(ui);
    brush.island(rect, brush.tokens().shape.radius.panel, false);
    region(ui, key, label, rect, body)
}

/// A region of the window at `rect` with no surface of its own.
pub(crate) fn region<R>(ui: &mut Ui, key: &'static str, label: &str, rect: Rect, body: impl FnMut(&mut Ui, &mut BodyCx<'_>) -> R) -> Option<R> {
    ShellRegion::pane(ShellPane::new(key).at(rect)).id_salt(("region", key)).label(label.to_owned()).show(ui, body).inner
}

#[derive(Clone, Debug, Default, PartialEq, ComponentStyle)]
pub(crate) struct FloatStyle {
    #[style(metrics)]
    metrics: Metrics,
}

/// An island over the pages, on a layer of its own: what is under it neither lights up nor takes a press. It is as
/// large as what is in it.
#[derive(Component, Props)]
#[component(container, unregistered)]
pub(crate) struct Float {
    #[common]
    common: Common,
    #[container]
    props: ContainerProps,
    open: Bind<'static, bool>,
}

impl Float {
    /// An island named `label` in the middle of the lower edge of `area`, or of its upper one.
    pub fn new(label: &str, area: Rect, lower: bool) -> Self {
        let edge = if lower { area.bottom() } else { area.top() };
        let hung = Rect::from_min_max(pos2(area.left(), edge), pos2(area.right(), edge));
        let side = if lower { Side::Above } else { Side::Below };
        let place = Place::anchored(Anchor::Rect(hung), side, Align::Center).covering_anchor();
        let overlay = Overlay::floating().modeless().body_scroll(false).bounds(area).place(place);
        let props = ContainerProps::new()
            .mount(Mount::Layer(overlay))
            .surface(SurfaceKind::Floating)
            .pad(Pad::Tight)
            .sizing(Sizing::Content)
            .layout(BodyLayout::row());
        Float { common: Common::new(), props, open: Bind::given(true) }.label(label.to_owned()).id_salt(("float", label.to_owned()))
    }
}

impl Component for Float {
    const ROLE: Role = Role::GROUP;
    const PARTS: bool = false;
    const STOPS: bool = false;
    type Style = FloatStyle;
    type Output = Response;

    fn style(_: &StyleCx<'_>, _: FloatStyleKey) -> FloatStyle {
        FloatStyle::default()
    }

    fn sense(&self) -> Sense {
        Sense::empty()
    }

    fn finish(self, cx: Cx<'_, Self>) -> Response {
        cx.response.clone()
    }
}

impl Container for Float {
    fn open(&mut self) -> Option<BindMut<'_, bool>> {
        Some(self.open.reborrow())
    }
}

/// What a layer has been given to paint since this was taken. The framework has no setting for a few of its shapes;
/// they are finished here, by place, once it has painted them. A shape that is not recognised keeps its look.
#[derive(Clone, Copy)]
pub(crate) struct Painted {
    layer: LayerId,
    from: usize,
}

impl Painted {
    /// From here on, in the layer `ui` paints to.
    pub fn from_here(ui: &Ui) -> Self {
        let layer = ui.layer_id();
        Self { layer, from: ui.ctx().graphics(|g| g.get(layer).map_or(0, |list| list.next_idx().0)) }
    }

    /// Runs `change` over every shape. The paint lists are locked meanwhile: no `Context` inside.
    pub fn each(self, ctx: &Context, mut change: impl FnMut(&mut Shape)) {
        ctx.graphics_mut(|graphics| {
            let Some(list) = graphics.get_mut(self.layer) else { return };
            for at in self.from..list.next_idx().0 {
                list.mutate_shape(ShapeIdx(at), |ClippedShape { shape, .. }| walk(shape, &mut change));
            }
        });
    }
}

impl Painted {
    /// Moves what is painted below `top` further down by `by`: an empty list says so right under the field before it.
    pub fn lower(self, ctx: &Context, top: f32, by: f32) {
        ctx.graphics_mut(|graphics| {
            let Some(list) = graphics.get_mut(self.layer) else { return };
            for at in self.from..list.next_idx().0 {
                list.mutate_shape(ShapeIdx(at), |clipped| {
                    walk_clipped(clipped, &mut |clip, shape| {
                        let bounds = shape.visual_bounding_rect();
                        if bounds.is_positive() && bounds.top() >= top {
                            shape.translate(vec2(0.0, by));
                            clip.max.y += by;
                        }
                    });
                });
            }
        });
    }

    /// Lets what was cut at the sides of `room` show `by` points past them. The framework cuts a grid of pages at its own
    /// edges, through the insert buttons that stand on the edges of the outer pages.
    pub fn past_sides(self, ctx: &Context, room: Rect, by: f32) {
        ctx.graphics_mut(|graphics| {
            let Some(list) = graphics.get_mut(self.layer) else { return };
            for at in self.from..list.next_idx().0 {
                list.mutate_shape(ShapeIdx(at), |clipped| {
                    walk_clipped(clipped, &mut |clip, _| {
                        if (clip.left() - room.left()).abs() < 1.0 {
                            clip.min.x -= by;
                        }
                        if (clip.right() - room.right()).abs() < 1.0 {
                            clip.max.x += by;
                        }
                    });
                });
            }
        });
    }
}

/// Fields drawn since `painted` was taken lose their strong edge: where there are many, their fill and their mark tell
/// them, and a box round each makes a fence of them. The one with the focus keeps its ring.
pub(crate) fn quiet_fields(ui: &Ui, painted: Painted) {
    let line = Env::of(ui).tokens.color.line;
    let at = |color: Rgba| ink(color).gamma_multiply(ui.opacity());
    let (strong, quiet) = (at(line.control_edge), at(line.border));
    painted.each(ui.ctx(), |shape| {
        if let Shape::Rect(rect) = shape
            && rect.stroke.color == strong
        {
            rect.stroke.color = quiet;
        }
    });
}

/// The framework's scroll bars as this app draws them. At rest one is a line as dark as text: it becomes a soft, round
/// thumb a shade off what is under it, and gets stronger under the pointer and in the hand.
pub(crate) fn soften_bar(shape: &mut Shape, t: &Tokens) {
    let Shape::Rect(bar) = shape else { return };
    let size = bar.rect.size();
    let (across, along) = (size.min_elem(), size.max_elem());
    if across > t.size.handle.sm + 0.5 || along < across * 3.0 {
        return;
    }
    let c = &t.color;
    let tones = [(c.text.faint, c.state.pressed), (c.text.muted, c.line.mark), (c.text.normal, c.text.faint)];
    let Some((_, soft)) = tones.into_iter().find(|(was, _)| bar.fill == ink(*was)) else { return };
    bar.fill = ink(soft);
    // The line at rest grows inwards from the edge it lies along.
    if across <= t.stroke.thick + 0.5 {
        let more = t.size.handle.sm - across;
        if size.x < size.y { bar.rect.min.x -= more } else { bar.rect.min.y -= more }
    }
    bar.corner_radius = UiTokens::corner(bar.rect.size().min_elem() / 2.0);
}

/// A check box takes the corners of a field, which makes a circle of one so small, like a radio button: its corners become
/// those of a small box. What tells it from a radio button is `radius.control`: more than half a mark, which is a radio
/// button's.
pub(crate) fn square_check(shape: &mut Shape, t: &Tokens) {
    if let Shape::Rect(check) = shape
        && check.corner_radius == UiTokens::corner(t.shape.radius.control)
        && (check.rect.width() - check.rect.height()).abs() < 0.5
        && check.rect.width() <= t.shape.radius.control * 2.0 + 0.5
    {
        check.corner_radius = UiTokens::corner(check.rect.width() * 0.28);
    }
}

/// The fields of a dialog stand in columns: their edge is a quiet one. A check box keeps its strong edge, which is all
/// that shows it.
fn quiet_field(shape: &mut Shape, t: &Tokens) {
    if let Shape::Rect(field) = shape
        && field.stroke.color == ink(t.color.line.control_edge)
        && field.rect.width() > field.rect.height() * 1.5
    {
        field.stroke.color = ink(t.color.line.button_edge);
    }
}

/// The chosen row of a list, or the row of a menu under the pointer or the keyboard, is lit with square corners in a round
/// popup or dialog: they become round.
fn round_lit_row(shape: &mut Shape, t: &Tokens) {
    let state = &t.color.state;
    if let Shape::Rect(row) = shape
        && row.corner_radius == egui::CornerRadius::ZERO
        && [state.hover, state.pressed, state.selected, state.selected_hover].into_iter().any(|lit| row.fill == ink(lit))
        && (t.typography.label.line_height..=t.size.control.md * 2.0).contains(&row.rect.height())
    {
        row.corner_radius = UiTokens::corner(t.shape.radius.control - t.space.gap.tight / 2.0);
    }
}

/// Finishes what the open dialogs and popovers painted: their scroll bars ([`soften_bar`]), the lit rows of menus
/// ([`round_lit_row`]), and where a dialog's title stands. The framework centres the title in a strip along the top edge
/// and keeps the whole padding of the body under it, which leaves the title high up and far from its text. The strip is
/// low (`size.bar.dialog_title`), and the title comes down here to stand as far from the top as from the side, in line
/// with the text.
pub(crate) fn finish_layers(ctx: &Context, t: &Tokens) {
    let strip = t.size.bar.dialog_title;
    let down = t.space.pad.dialog + (t.typography.heading.line_height - strip) / 2.0;
    let by = vec2(t.space.gap.tight, down);
    let layers: Vec<LayerId> = ctx.memory(|memory| memory.layer_ids().filter(|layer| layer.order != egui::Order::Background).collect());
    for layer in layers {
        let mut under: Option<Rect> = None;
        ctx.graphics_mut(|graphics| {
            let Some(list) = graphics.get_mut(layer) else { return };
            for at in 0..list.next_idx().0 {
                list.mutate_shape(ShapeIdx(at), |clipped| {
                    walk_clipped(clipped, &mut |clip, shape| {
                        soften_bar(shape, t);
                        round_lit_row(shape, t);
                        square_check(shape, t);
                        quiet_field(shape, t);
                        // A shadow is cut by the layer of what casts it, where that is no larger: it shows in the corners only.
                        if let Shape::Rect(shadow) = shape
                            && shadow.blur_width > 0.0
                        {
                            *clip = clip.expand(shadow.blur_width);
                        }
                        match shape {
                            Shape::Rect(rect) if is_strip(rect, strip) => under = Some(rect.rect),
                            Shape::Text(title) if under.is_some_and(|strip| strip.contains(title.visual_bounding_rect().center())) => {
                                title.pos += by;
                                *clip = clip.union(clip.translate(by));
                                under = None;
                            }
                            _ => {}
                        }
                    });
                });
            }
        });
    }
}

/// Whether `rect` is the strip behind a dialog's title: as high as one, round at the top only.
fn is_strip(rect: &egui::epaint::RectShape, height: f32) -> bool {
    let corner = rect.corner_radius;
    (rect.rect.height() - height).abs() <= 1.5 && rect.rect.width() > height * 4.0 && corner.nw > 0 && corner.sw == 0
}

fn walk_clipped(clipped: &mut ClippedShape, change: &mut dyn FnMut(&mut Rect, &mut Shape)) {
    match &mut clipped.shape {
        Shape::Vec(shapes) => shapes.iter_mut().for_each(|shape| change(&mut clipped.clip_rect, shape)),
        Shape::PaintChunk(chunk) => Arc::make_mut(chunk).iter_mut().for_each(|inner| walk_clipped(inner, change)),
        shape => change(&mut clipped.clip_rect, shape),
    }
}

/// The pointer over an edge that can be dragged sideways.
pub(crate) fn resize_cursor(ui: &Ui) {
    cursor::request(ui.ctx(), Cursor::System(CursorIcon::ResizeHorizontal), CursorPriority::Part);
}

fn walk(shape: &mut Shape, change: &mut dyn FnMut(&mut Shape)) {
    match shape {
        Shape::Vec(shapes) => shapes.iter_mut().for_each(|shape| walk(shape, change)),
        Shape::PaintChunk(shapes) => Arc::make_mut(shapes).iter_mut().for_each(|clipped| walk(&mut clipped.shape, change)),
        shape => change(shape),
    }
}

// ───────────────────────────────────────────────────────────────────────────── painting

/// The weight a line of text is set in.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Weight {
    Regular,
    Medium,
}

/// A painter that takes the theme's colours and type.
#[derive(Clone)]
pub(crate) struct Brush {
    pub painter: Painter,
    pub env: Env,
}

impl Brush {
    pub fn new(ui: &Ui) -> Self {
        Self { painter: ui.painter().clone(), env: Env::of(ui) }
    }

    pub fn tokens(&self) -> &Tokens {
        self.env.tokens.tokens()
    }

    /// The same brush with everything at `opacity`.
    pub fn faded(&self, opacity: f32) -> Self {
        let mut brush = self.clone();
        brush.painter.multiply_opacity(opacity);
        brush
    }

    pub fn fill(&self, rect: Rect, radius: f32, color: impl Into<Ink>) {
        self.painter.rect_filled(rect, UiTokens::corner(radius), color.into().0);
    }

    pub fn edge(&self, rect: Rect, radius: f32, width: f32, color: impl Into<Ink>) {
        self.painter.rect_stroke(rect, UiTokens::corner(radius), Stroke::new(width, color.into().0), StrokeKind::Inside);
    }

    /// A dashed edge: here something can be dropped.
    pub fn dashes(&self, rect: Rect, radius: f32, width: f32, color: impl Into<Ink>) {
        const STEPS: u8 = 8;
        let rect = rect.shrink(width / 2.0);
        let radius = (radius - width / 2.0).clamp(0.0, rect.size().min_elem() / 2.0);
        let inner = rect.shrink(radius);
        let corners = [inner.right_top(), inner.right_bottom(), inner.left_bottom(), inner.left_top()];
        let mut path = Vec::with_capacity(4 * (usize::from(STEPS) + 1) + 1);
        for (corner, start) in corners.into_iter().zip([-0.25, 0.0, 0.25, 0.5]) {
            path.extend((0..=STEPS).map(|step| {
                let turn = std::f32::consts::TAU * (start + 0.25 * f32::from(step) / f32::from(STEPS));
                corner + Vec2::angled(turn) * radius
            }));
        }
        path.extend(path.first().copied());
        self.painter.extend(Shape::dashed_line(&path, Stroke::new(width, color.into().0), width * 4.0, width * 3.0));
    }

    /// The ring round what the keyboard is at.
    pub fn ring(&self, rect: Rect, radius: f32) {
        let t = self.tokens();
        let stroke = Stroke::new(t.stroke.focus, ink(t.color.line.focus));
        self.painter.rect_stroke(rect.expand(1.0), UiTokens::corner(radius + 1.0), stroke, StrokeKind::Outside);
    }

    /// The soft shadow under something lifted by `by` points.
    pub fn shadow(&self, rect: Rect, radius: f32, by: f32) {
        if by <= 0.0 {
            return;
        }
        let shade = ink(self.tokens().color.surface.shadow);
        let shadow = egui::Shadow { offset: [0, (by * 1.5).round() as i8], blur: (by * 6.0).round().min(255.0) as u8, spread: 0, color: shade };
        self.painter.add(shadow.as_shape(rect, UiTokens::corner(radius)));
    }

    /// An island: a panel's surface with a hairline, and a soft shadow where it really floats over something.
    pub fn island(&self, rect: Rect, radius: f32, floating: bool) {
        let c = self.tokens().color.clone();
        if floating {
            self.shadow(rect, radius, 4.0);
        }
        self.fill(rect, radius, c.surface.panel);
        self.edge(rect, radius, 1.0, c.line.border);
    }

    /// The font of `role`, in `weight`.
    pub fn font(&self, role: TypeRole, weight: Weight) -> FontId {
        let size = self.tokens().typography.get(role).size;
        let family = match (role, weight) {
            (TypeRole::Mono, _) => FontFamily::Monospace,
            (_, Weight::Regular) => FontFamily::Proportional,
            (_, Weight::Medium) => FontFamily::Name(crate::fonts::MEDIUM.into()),
        };
        FontId::new(size, family)
    }

    /// The typeface of headings, `size` points high.
    pub fn heading(&self, size: f32) -> FontId {
        FontId::new(size, FontFamily::Name(crate::fonts::HEADING.into()))
    }

    /// The typeface of the start page's largest words, `size` points high.
    pub fn display(&self, size: f32) -> FontId {
        FontId::new(size, FontFamily::Name(crate::fonts::DISPLAY.into()))
    }

    /// One line of text, cut with an ellipsis at `width`. Returns where it stands.
    pub fn text(&self, at: Pos2, anchor: Align2, text: &str, font: FontId, color: impl Into<Ink>, width: f32) -> Rect {
        let galley = self.line(text, font, color.into().0, width);
        let rect = anchor.anchor_size(at, galley.size());
        self.painter.galley(rect.min, galley, Color32::PLACEHOLDER);
        rect
    }

    /// A line of text laid out, at most `width` wide. Its figures are all as wide as each other, so a number that changes
    /// does not move what is beside it.
    pub fn line(&self, text: &str, font: FontId, color: Color32, width: f32) -> Arc<egui::Galley> {
        self.lines(text, font, color, width, 1)
    }

    /// Text laid out in at most `rows` rows of `width`, the last cut with an ellipsis.
    pub fn lines(&self, text: &str, font: FontId, color: Color32, width: f32, rows: usize) -> Arc<egui::Galley> {
        let mut format = egui::TextFormat::simple(font, color);
        format.font_features.push(*b"tnum", 1);
        let mut job = egui::text::LayoutJob::single_section(text.to_owned(), format);
        job.wrap =
            egui::text::TextWrapping { max_width: width.max(0.0), max_rows: rows.max(1), break_anywhere: rows <= 1, overflow_character: Some('…') };
        self.painter.layout_job(job)
    }

    /// The width `text` takes on one line.
    pub fn width(&self, text: &str, font: FontId) -> f32 {
        self.line(text, font, Color32::PLACEHOLDER, f32::INFINITY).size().x
    }

    pub fn icon(&self, rect: Rect, name: &'static str, color: impl Into<Ink>) {
        let glyph = IconSpec::svg(IconId::new(name)).data_color(DataColor::new(color.into().0));
        paint_icon(&self.painter, &self.env.tokens, self.env.direction, rect, &glyph);
    }

    /// The whole of `texture` in `rect`, with round corners.
    pub fn picture(&self, rect: Rect, radius: f32, texture: &CachedTexture) {
        let shape = egui::epaint::RectShape::filled(rect, UiTokens::corner(radius), Color32::WHITE).with_texture(texture.id, texture.uv());
        self.painter.add(shape);
    }

    /// The room a chip with `word`, and an icon before it, takes.
    pub fn chip_size(&self, word: &str, icon: Option<&str>) -> Vec2 {
        let t = self.tokens();
        let side = if icon.is_some() { t.size.icon.sm + t.space.gap.tight } else { 0.0 };
        let words = self.width(word, self.font(TypeRole::Caption, Weight::Medium));
        vec2(words + side + t.space.pad.chip * 2.0, t.typography.caption.line_height + t.space.gap.tight * 1.5)
    }

    /// A word on a pill: a state, never told by its colour alone.
    pub fn chip(&self, rect: Rect, word: &str, icon: Option<&'static str>, soft: impl Into<Ink>, text: impl Into<Ink>) {
        let t = self.tokens();
        let (soft, text) = (soft.into(), text.into());
        self.fill(rect, rect.height() / 2.0, soft);
        let mut left = rect.left() + t.space.pad.chip;
        if let Some(icon) = icon {
            let side = t.size.icon.sm;
            self.icon(Rect::from_center_size(pos2(left + side / 2.0, rect.center().y), Vec2::splat(side)), icon, text);
            left += side + t.space.gap.tight;
        }
        self.text(pos2(left, rect.center().y), Align2::LEFT_CENTER, word, self.font(TypeRole::Caption, Weight::Medium), text, rect.right() - left);
    }

    /// A key's name on a small cap, its right edge at `right`. Returns where it stands.
    pub fn key(&self, right: Pos2, text: &str) -> Rect {
        let c = self.tokens().color.clone();
        let galley = self.line(text, self.font(TypeRole::Caption, Weight::Medium), ink(c.text.faint), f32::INFINITY);
        let rect = Align2::RIGHT_CENTER.anchor_size(right, galley.size() + vec2(12.0, 4.0));
        self.fill(rect, 5.0, c.surface.control);
        self.painter.galley(rect.center() - galley.size() / 2.0, galley, Color32::PLACEHOLDER);
        rect
    }
}

/// A colour for painting: a token of the theme, or a colour already mixed.
#[derive(Clone, Copy)]
pub(crate) struct Ink(pub Color32);

impl From<Rgba> for Ink {
    fn from(color: Rgba) -> Self {
        Ink(crate::look::color(color))
    }
}

impl From<Color32> for Ink {
    fn from(color: Color32) -> Self {
        Ink(color)
    }
}

/// The colour of a token.
pub(crate) fn ink(color: Rgba) -> Color32 {
    crate::look::color(color)
}

/// `a` going over into `b`.
pub(crate) fn mix(a: Rgba, b: Rgba, t: f32) -> Color32 {
    ink(a).lerp_to_gamma(ink(b), t)
}

/// The largest rectangle of `aspect` (width by height) in the middle of `room`.
pub(crate) fn fit(room: Rect, aspect: f32) -> Rect {
    let size = if room.width() / room.height().max(1.0) > aspect {
        vec2(room.height() * aspect, room.height())
    } else {
        vec2(room.width(), room.width() / aspect.max(0.01))
    };
    Rect::from_center_size(room.center(), size)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_keeps_its_shape_in_any_room() {
        let room = Rect::from_min_size(Pos2::ZERO, vec2(160.0, 90.0));
        let portrait = fit(room, 0.75);
        assert!((portrait.height() - 90.0).abs() < 0.01 && (portrait.width() - 67.5).abs() < 0.01);
        assert_eq!(portrait.center(), room.center());
        let wide = fit(Rect::from_min_size(Pos2::ZERO, vec2(100.0, 100.0)), 2.0);
        assert!((wide.width() - 100.0).abs() < 0.01 && (wide.height() - 50.0).abs() < 0.01);
    }

    #[test]
    fn a_check_box_has_corners_and_a_radio_button_is_round() {
        use craft::theme::{Appearance, Contrast, Mode, Size, TextSize, resolve_sized};
        let look = Appearance {
            mode: Mode::Light,
            contrast: Contrast::Standard,
            size: Size::Comfortable,
            text_size: TextSize::default(),
            reduced_motion: false,
        };
        let t = resolve_sized(&crate::look::theme("verdigris").unwrap(), look, None, &crate::look::sizes()).tokens;
        for side in [t.size.icon.sm, t.size.icon.md] {
            let roundness = |corner: egui::CornerRadius| {
                let mut shape = Shape::rect_filled(Rect::from_min_size(Pos2::ZERO, Vec2::splat(side)), corner, Color32::WHITE);
                square_check(&mut shape, &t);
                let Shape::Rect(drawn) = shape else { unreachable!() };
                f32::from(drawn.corner_radius.nw) / side
            };
            assert!(roundness(UiTokens::corner(t.shape.radius.control)) < 0.35, "a check box {side} wide");
            assert!(roundness(egui::CornerRadius::from(side / 2.0)) > 0.45, "a radio button {side} wide");
        }
    }
}

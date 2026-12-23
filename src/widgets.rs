//! Colours, icons and the small parts that every page is made of.
use super::*;

pub const BACKGROUND: Color32 = Color32::from_rgb(0x0C, 0x0D, 0x10);
pub const SIDE: Color32 = Color32::from_rgb(0x10, 0x11, 0x15);
pub const CARD: Color32 = Color32::from_rgb(0x15, 0x17, 0x1C);
pub const SURFACE: Color32 = Color32::from_rgb(0x1E, 0x21, 0x28);
pub const LINE: Color32 = Color32::from_rgb(0x28, 0x2B, 0x34);
pub const STRONG_LINE: Color32 = Color32::from_rgb(0x4A, 0x4F, 0x5C);
pub const TEXT: Color32 = Color32::from_rgb(0xF4, 0xF3, 0xF0);
pub const MUTED: Color32 = Color32::from_rgb(0xA2, 0xA6, 0xB2);
pub const ACCENT: Color32 = Color32::from_rgb(0xFF, 0x8A, 0x4C);
pub const ACCENT_TEXT: Color32 = Color32::from_rgb(0x1E, 0x0D, 0x04);
pub const SELECTED: Color32 = Color32::from_rgb(0x38, 0x25, 0x1C);
pub const DANGER: Color32 = Color32::from_rgb(0xFF, 0x9C, 0x8C);
pub const AMBER: Color32 = Color32::from_rgb(0xFF, 0xCB, 0x66);
pub const GOOD: Color32 = Color32::from_rgb(0x7F, 0xD0, 0x8F);

/// Characters of Windows' own icon font.
pub mod icon {
    pub const ADD: &str = "\u{E710}";
    pub const BACK: &str = "\u{E72B}";
    pub const CHECK: &str = "\u{E73E}";
    pub const CHEVRON: &str = "\u{E76C}";
    pub const CHEVRON_DOWN: &str = "\u{E70D}";
    pub const COPY: &str = "\u{E8C8}";
    pub const DOWNLOAD: &str = "\u{E896}";
    pub const FOLDER: &str = "\u{E8B7}";
    pub const GAME: &str = "\u{E7FC}";
    pub const HIDE: &str = "\u{ED1A}";
    pub const INFO: &str = "\u{E946}";
    pub const PC: &str = "\u{E7F4}";
    pub const PICTURE: &str = "\u{E8B9}";
    pub const PLAY: &str = "\u{E768}";
    pub const REFRESH: &str = "\u{E72C}";
    pub const REPAIR: &str = "\u{E90F}";
    pub const SAVE: &str = "\u{E74E}";
    pub const SEARCH: &str = "\u{E721}";
    pub const SETTINGS: &str = "\u{E713}";
    pub const SHIELD: &str = "\u{EA18}";
    pub const SLIDERS: &str = "\u{E9E9}";
    pub const SPEED: &str = "\u{EC4A}";
    pub const STAR: &str = "\u{E734}";
    pub const STAR_FULL: &str = "\u{E735}";
    pub const VIEW: &str = "\u{E7B3}";
    pub const WARNING: &str = "\u{E7BA}";
}

pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}

fn icons(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("icons".into()))
}

/// Windows' own fonts, so nothing has to be shipped.
pub fn set_fonts(ctx: &egui::Context) -> Result<()> {
    let mut fonts = egui::FontDefinitions::empty();
    let read = |file: &str| fs::read(package::system_dir().join(r"..\Fonts").join(file)).map_err(|e| format!("{file}: {e}"));
    let icon_font = read("SegoeIcons.ttf").or_else(|_| read("segmdl2.ttf"))?; // Windows 10 has only the second one
    for (name, bytes) in [("text", read("segoeui.ttf")?), ("semibold", read("seguisb.ttf")?), ("icons", icon_font)] {
        fonts.font_data.insert(name.into(), Arc::new(egui::FontData::from_owned(bytes)));
    }
    let family = |first: &str| vec![first.to_string(), "icons".into()];
    fonts.families.insert(FontFamily::Proportional, family("text"));
    fonts.families.insert(FontFamily::Monospace, family("text"));
    fonts.families.insert(FontFamily::Name("semibold".into()), family("semibold"));
    fonts.families.insert(FontFamily::Name("icons".into()), family("icons"));
    ctx.set_fonts(fonts);
    Ok(())
}

pub fn set_style(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|style| {
        style.text_styles.values_mut().for_each(|font| *font = FontId::proportional(14.0));
        style.interaction.selectable_labels = false;
        style.spacing.item_spacing = Vec2::ZERO;
        style.spacing.interact_size = Vec2::ZERO;
        style.spacing.scroll = egui::style::ScrollStyle { bar_width: 8.0, ..egui::style::ScrollStyle::floating() };
        let visuals = &mut style.visuals;
        visuals.override_text_color = Some(TEXT);
        visuals.panel_fill = BACKGROUND;
        visuals.window_fill = SURFACE;
        visuals.window_stroke = Stroke::new(1.0, LINE);
        visuals.extreme_bg_color = Color32::TRANSPARENT; // behind scroll bars
        visuals.disabled_alpha = 1.0; // only the buttons fade, so short waits don't make the window flicker
        visuals.selection.bg_fill = SELECTED;
        visuals.selection.stroke = Stroke::new(1.0, ACCENT);
        let widgets = &mut visuals.widgets;
        for (widget, border) in [(&mut widgets.inactive, LINE), (&mut widgets.hovered, STRONG_LINE), (&mut widgets.active, TEXT), (&mut widgets.open, ACCENT)] {
            widget.bg_fill = STRONG_LINE; // scroll bars
            widget.weak_bg_fill = SURFACE; // drop-down lists
            widget.bg_stroke = Stroke::new(1.0, border);
            widget.corner_radius = CornerRadius::same(8);
            widget.expansion = 0.0;
        }
    });
}

pub struct Look {
    pub fill: Color32,
    pub border: Color32,
    pub text: Color32,
    pub font: FontId,
    pub padding: Vec2,
    pub radius: u8,
    pub icon: &'static str,
}

pub fn plain(padding: Vec2) -> Look {
    Look { fill: SURFACE, border: LINE, text: TEXT, font: FontId::proportional(14.0), padding, radius: 9, icon: "" }
}

pub fn primary(padding: Vec2) -> Look {
    Look { fill: ACCENT, border: ACCENT, text: ACCENT_TEXT, font: semibold(14.0), ..plain(padding) }
}

/// 0 to 1 while the mouse comes over something or the keyboard reaches it.
fn glow(ui: &Ui, response: &Response) -> f32 {
    ui.ctx().animate_bool_with_time(response.id.with("glow"), response.hovered() || response.has_focus(), 0.12)
}

/// A button, or with `selected` one option of a group. `name` is what screen readers say.
pub fn button(ui: &mut Ui, text: &str, name: &str, look: Look, selected: Option<bool>) -> Response {
    let mut job = egui::text::LayoutJob::default();
    let format = |font: FontId| egui::TextFormat { font_id: font, color: Color32::PLACEHOLDER, valign: Align::Center, ..Default::default() };
    if !look.icon.is_empty() {
        job.append(look.icon, 0.0, format(icons(look.font.size + 1.0)));
    }
    if !text.is_empty() {
        job.append(text, if look.icon.is_empty() { 0.0 } else { 9.0 }, format(look.font));
    }
    let galley = ui.painter().layout_job(job);
    let (rect, response) = ui.allocate_exact_size(galley.size() + 2.0 * look.padding + Vec2::splat(2.0), Sense::click());
    let enabled = ui.is_enabled();
    response.widget_info(|| match selected {
        Some(selected) => WidgetInfo::selected(accesskit::Role::RadioButton, enabled, selected, name),
        None => WidgetInfo::labeled(accesskit::Role::Button, enabled, name),
    });
    let glow = glow(ui, &response);
    let (mut fill, mut border) = (look.fill.lerp_to_gamma(Color32::WHITE, 0.07 * glow), look.border.lerp_to_gamma(STRONG_LINE, if look.border == LINE { glow } else { 0.0 }));
    let mut opacity = 1.0;
    match selected {
        Some(true) => (fill, border) = (SELECTED, ACCENT),
        Some(false) => {}
        None if !enabled => opacity = 0.45,
        None if response.is_pointer_button_down_on() => opacity = 0.75,
        None => {}
    }
    if response.has_focus() {
        border = TEXT;
    }
    let fade = |color: Color32| color.gamma_multiply(opacity);
    ui.painter().rect(rect, look.radius, fade(fill), Stroke::new(1.0, fade(border)), StrokeKind::Inside);
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, fade(look.text));
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A button that shows only a picture; its name appears under the mouse.
pub fn icon_button(ui: &mut Ui, icon: &'static str, name: &str, color: Color32) -> bool {
    let look = Look { icon, text: color, font: FontId::proportional(16.0), ..plain(vec2(11.0, 10.0)) };
    button(ui, "", name, look, None).on_hover_text(name).clicked()
}

pub fn small_button(ui: &mut Ui, icon: &'static str, label: &str) -> bool {
    button(ui, label, label, Look { icon, ..plain(vec2(15.0, 8.0)) }, None).clicked()
}

pub fn pill(ui: &mut Ui, text: &str, name: &str, selected: bool) -> bool {
    button(ui, text, name, Look { font: FontId::proportional(13.0), ..plain(vec2(13.0, 6.0)) }, Some(selected)).clicked() && !selected
}

/// Tabs as plain words; a line marks the open one.
pub fn tab_bar<T: Copy + PartialEq>(ui: &mut Ui, tabs: &[(T, &str)], open: T) -> Option<T> {
    let mut chosen = None;
    let bar = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = vec2(26.0, 0.0);
        for (tab, label) in tabs {
            let galley = ui.painter().layout_no_wrap((*label).into(), semibold(14.5), Color32::PLACEHOLDER);
            let (rect, response) = ui.allocate_exact_size(galley.size() + vec2(0.0, 22.0), Sense::click());
            let is_open = *tab == open;
            response.widget_info(|| WidgetInfo::selected(accesskit::Role::RadioButton, ui.is_enabled(), is_open, *label));
            let color = if is_open { TEXT } else { MUTED.lerp_to_gamma(TEXT, glow(ui, &response)) };
            ui.painter().galley(rect.center() - galley.size() / 2.0, galley, color);
            let mark = ui.ctx().animate_bool_with_time(response.id.with("open"), is_open, 0.15);
            if mark > 0.0 {
                let line = Rect::from_center_size(rect.center_bottom(), vec2(rect.width() * mark, 3.0));
                ui.painter().rect_filled(line, 2, ACCENT);
            }
            if response.has_focus() {
                ui.painter().rect_stroke(rect.expand2(vec2(8.0, -4.0)), 6, Stroke::new(1.0, TEXT), StrokeKind::Inside);
            }
            if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && !is_open {
                chosen = Some(*tab);
            }
        }
    });
    ui.painter().hline(ui.max_rect().x_range(), bar.response.rect.bottom() + 1.0, Stroke::new(1.0, LINE));
    chosen
}

/// An entry of the menu on the left edge.
pub fn nav_item(ui: &mut Ui, icon: &str, label: &str, selected: bool, mark: bool) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 66.0), Sense::click());
    response.widget_info(|| WidgetInfo::selected(accesskit::Role::RadioButton, ui.is_enabled(), selected, label));
    let glow = glow(ui, &response);
    let inner = rect.shrink2(vec2(8.0, 2.0));
    let fill = if selected { SELECTED } else { SURFACE.gamma_multiply(glow) };
    ui.painter().rect_filled(inner, 12, fill);
    let color = if selected { ACCENT } else { MUTED.lerp_to_gamma(TEXT, glow) };
    ui.painter().text(inner.center() - vec2(0.0, 9.0), egui::Align2::CENTER_CENTER, icon, icons(20.0), color);
    ui.painter().text(inner.center() + vec2(0.0, 16.0), egui::Align2::CENTER_CENTER, label, FontId::proportional(11.5), if selected { TEXT } else { color });
    if mark {
        ui.painter().circle_filled(inner.center() + vec2(13.0, -19.0), 4.0, ACCENT);
    }
    if response.has_focus() {
        ui.painter().rect_stroke(inner, 12, Stroke::new(1.0, TEXT), StrokeKind::Inside);
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// A picture with a title and a short text. With `opens` it can be clicked.
pub struct Tile<'a> {
    pub icon: &'a str,
    pub color: Color32,
    pub title: &'a str,
    pub text: String,
    pub opens: bool,
}

/// Tiles of equal size side by side. Returns the clicked one.
pub fn tiles(ui: &mut Ui, columns: usize, height: f32, tiles: &[Tile]) -> Option<usize> {
    const GAP: f32 = 12.0;
    let width = (ui.available_width() - GAP * (columns - 1) as f32) / columns as f32;
    let mut clicked = None;
    for (row, line) in tiles.chunks(columns).enumerate() {
        if row > 0 {
            ui.add_space(GAP);
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = GAP;
            for (i, tile) in line.iter().enumerate() {
                if paint_tile(ui, vec2(width, height), tile) {
                    clicked = Some(row * columns + i);
                }
            }
        });
    }
    clicked
}

fn paint_tile(ui: &mut Ui, size: Vec2, tile: &Tile) -> bool {
    let (rect, response) = ui.allocate_exact_size(size, if tile.opens { Sense::click() } else { Sense::hover() });
    let name = format!("{}: {}", tile.title, tile.text);
    let role = if tile.opens { accesskit::Role::Button } else { accesskit::Role::Label };
    response.widget_info(|| WidgetInfo::labeled(role, ui.is_enabled(), &name));
    let glow = if tile.opens { glow(ui, &response) } else { 0.0 };
    let border = if response.has_focus() { TEXT } else { LINE.lerp_to_gamma(STRONG_LINE, glow) };
    ui.painter().rect(rect, 14, CARD.lerp_to_gamma(SURFACE, glow), Stroke::new(1.0, border), StrokeKind::Inside);

    let badge = Rect::from_center_size(pos2(rect.left() + 36.0, rect.center().y), Vec2::splat(40.0));
    ui.painter().rect_filled(badge, 11, tile.color.gamma_multiply(0.14));
    ui.painter().text(badge.center(), egui::Align2::CENTER_CENTER, tile.icon, icons(18.0), tile.color);

    let left = badge.right() + 14.0;
    let width = rect.right() - left - if tile.opens { 34.0 } else { 16.0 };
    let title = one_line(ui, tile.title, semibold(14.5), TEXT, width);
    let mut job = egui::text::LayoutJob::simple(tile.text.clone(), FontId::proportional(13.0), MUTED, width);
    job.wrap.max_rows = 3;
    let body = ui.painter().layout_job(job);
    let is_cut = body.elided;
    let top = (rect.center().y - (title.size().y + 3.0 + body.size().y) / 2.0).max(rect.top() + 12.0);
    let below = pos2(left, top + title.size().y + 3.0);
    ui.painter().galley(pos2(left, top), title, TEXT);
    ui.painter().galley(below, body, MUTED);
    if tile.opens {
        let at = pos2(rect.right() - 18.0 + 3.0 * glow, rect.center().y);
        ui.painter().text(at, egui::Align2::CENTER_CENTER, icon::CHEVRON, icons(12.0), MUTED.lerp_to_gamma(ACCENT, glow));
    }
    let response = if is_cut { response.on_hover_text(&tile.text) } else { response };
    tile.opens && response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

pub fn text(ui: &mut Ui, text: &str, font: FontId, color: Color32) -> Response {
    ui.add(egui::Label::new(RichText::new(text).font(font).color(color)).wrap())
}

pub fn note(ui: &mut Ui, content: &str) {
    text(ui, content, FontId::proportional(13.0), MUTED);
}

pub fn icon_text(ui: &mut Ui, icon: &str, size: f32, color: Color32) {
    ui.label(RichText::new(icon).font(icons(size)).color(color));
}

/// Things side by side, centred on a line of this height.
pub fn line(ui: &mut Ui, height: f32, content: impl FnOnce(&mut Ui)) {
    ui.scope(|ui| {
        ui.spacing_mut().interact_size.y = height;
        ui.horizontal(|ui| {
            ui.spacing_mut().interact_size.y = 0.0;
            content(ui);
        });
    });
}

/// One line that ends in "…" when it does not fit.
pub fn one_line(ui: &Ui, text: &str, font: FontId, color: Color32, width: f32) -> Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(text.into(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width);
    ui.painter().layout_job(job)
}

/// A texture that fills the rectangle, cut off evenly where its shape differs. `zoom` 1 shows as much as fits.
pub fn cover(ui: &Ui, texture: &egui::TextureHandle, rect: Rect, zoom: f32, radius: u8, tint: Color32) {
    let size = texture.resolution_vec2();
    let shown = rect.size() / (rect.size() / size).max_elem() / zoom;
    let uv = Rect::from_center_size(pos2(0.5, 0.5), shown / size);
    egui::Image::new(texture).uv(uv).corner_radius(radius).tint(tint).paint_at(ui, rect);
}

/// Bands of colour that blend into each other; `stops` are heights from 0 to 1.
pub fn vertical_gradient(ui: &Ui, rect: Rect, stops: &[(f32, Color32)]) {
    let mut mesh = egui::Mesh::default();
    for (i, (height, color)) in stops.iter().enumerate() {
        let y = rect.top() + rect.height() * height;
        mesh.colored_vertex(pos2(rect.left(), y), *color);
        mesh.colored_vertex(pos2(rect.right(), y), *color);
        if i > 0 {
            let n = 2 * i as u32;
            mesh.add_triangle(n - 2, n - 1, n);
            mesh.add_triangle(n - 1, n, n + 1);
        }
    }
    ui.painter().add(mesh);
}

pub fn warning(ui: &mut Ui, title: &str, title_size: f32, body: &str, color: Color32) {
    let frame = Frame::new().fill(BACKGROUND.lerp_to_gamma(color, 0.13)).stroke(Stroke::new(1.0, color.gamma_multiply(0.55))).corner_radius(14).inner_margin(Margin::symmetric(20, 16));
    frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        let (left, size) = (ui.max_rect().left(), title_size * 1.6);
        let content = ui.horizontal(|ui| {
            ui.add_space(size + 16.0);
            ui.vertical(|ui| {
                text(ui, title, semibold(title_size), TEXT);
                ui.add_space(3.0);
                text(ui, body, FontId::proportional(13.5), TEXT.lerp_to_gamma(color, 0.35));
            });
        });
        ui.painter().text(pos2(left, content.response.rect.center().y), egui::Align2::LEFT_CENTER, icon::WARNING, icons(size), color);
    });
    ui.add_space(12.0);
}

pub fn card(ui: &mut Ui, title: &str, content: impl FnOnce(&mut Ui)) {
    Frame::new().fill(CARD).stroke(Stroke::new(1.0, LINE)).corner_radius(14).inner_margin(Margin { left: 22, right: 22, top: 18, bottom: 20 }).show(ui, |ui| {
        ui.set_width(ui.available_width());
        if !title.is_empty() {
            text(ui, title, semibold(15.5), TEXT);
            ui.add_space(4.0);
        }
        content(ui);
    });
    ui.add_space(14.0);
}

/// A label with its explanation on the left and a control on the right.
pub fn row(ui: &mut Ui, label: &str, help: &str, control_width: f32, control: impl FnOnce(&mut Ui)) {
    ui.add_space(10.0);
    let full = ui.available_rect_before_wrap();
    let texts = ui.vertical(|ui| {
        ui.set_max_width(full.width() - control_width - 24.0);
        if help.is_empty() {
            ui.add_space(8.0); // beside the middle of the control
        }
        text(ui, label, FontId::proportional(14.0), TEXT);
        if !help.is_empty() {
            ui.add_space(2.0);
            text(ui, help, FontId::proportional(12.5), MUTED);
        }
    });
    let height = texts.response.rect.height().max(36.0);
    let area = Rect::from_min_size(texts.response.rect.min.min(full.min), vec2(full.width(), height));
    ui.expand_to_include_rect(area);
    let mut side = ui.new_child(UiBuilder::new().id_salt(label).max_rect(area).layout(Layout::right_to_left(Align::Center)));
    control(&mut side);
    let below = area.bottom() - ui.cursor().top();
    ui.add_space(below.max(0.0) + 4.0);
}

/// A `row` with a drop-down list. Returns a newly chosen entry.
pub fn choice_row(ui: &mut Ui, label: &str, help: &str, shown: &str, options: &[String], current: Option<usize>) -> Option<usize> {
    const WIDTH: f32 = 230.0;
    let mut chosen = None;
    row(ui, label, help, WIDTH, |ui| {
        ui.spacing_mut().button_padding = vec2(12.0, 7.0);
        let combo = egui::ComboBox::from_id_salt("choice").width(WIDTH).selected_text(shown).truncate();
        let combo = combo.show_ui(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
            for (i, option) in options.iter().enumerate() {
                if ui.selectable_label(current == Some(i), option).clicked() && current != Some(i) {
                    chosen = Some(i);
                }
            }
        });
        combo.response.accessible_name(label);
    });
    chosen
}

pub fn show_dialog(ctx: &egui::Context, dialog: &mut Dialog, action: &mut Option<Action>) {
    let frame = Frame::new().fill(CARD).stroke(Stroke::new(1.0, STRONG_LINE)).corner_radius(16).inner_margin(Margin::symmetric(28, 24));
    let modal = egui::Modal::new(egui::Id::unique("dialog")).backdrop_color(Color32::from_black_alpha(0xB3)).frame(frame);
    modal.show(ctx, |ui| {
        ui.set_width(420.0);
        text(ui, &dialog.title, semibold(20.0), TEXT);
        ui.add_space(10.0);
        egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| text(ui, &dialog.text, FontId::proportional(14.0), Color32::from_rgb(0xC6, 0xC8, 0xD0)));
        ui.add_space(22.0);
        ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
            let padding = vec2(20.0, 10.0);
            let mut safe = button(ui, t(dialog.yes), t(dialog.yes), primary(padding), None);
            if safe.clicked() {
                *action = Some(Action::Answer(true));
            }
            if let Some(no) = dialog.no {
                ui.add_space(10.0);
                safe = button(ui, t(no), t(no), plain(padding), None);
                if safe.clicked() {
                    *action = Some(Action::Answer(false));
                }
            }
            if !dialog.shown {
                safe.request_focus();
                dialog.shown = true;
            }
        });
    });
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        *action = Some(Action::Answer(false));
    }
}

/// What the app is doing or just did, over the bottom edge of the window.
pub fn toast(ctx: &egui::Context, status: &str, busy: bool, progress: Option<f32>) {
    let area = egui::Area::new(egui::Id::unique("toast")).anchor(egui::Align2::CENTER_BOTTOM, vec2(42.0, -22.0)).order(egui::Order::Foreground).interactable(false);
    area.show(ctx, |ui| {
        let frame = Frame::new().fill(SURFACE).stroke(Stroke::new(1.0, STRONG_LINE)).corner_radius(12).inner_margin(Margin::symmetric(18, 11));
        frame.show(ui, |ui| {
            ui.set_max_width(560.0);
            line(ui, 20.0, |ui| {
                if busy {
                    ui.add(egui::Spinner::new().size(15.0).color(ACCENT));
                } else {
                    icon_text(ui, icon::INFO, 14.0, ACCENT);
                }
                ui.add_space(11.0);
                let label = ui.add(egui::Label::new(RichText::new(status).size(13.5)).truncate());
                ui.ctx().accesskit_node_builder(label.id, |node| node.set_live(accesskit::Live::Polite)); // read out when it changes
                if let Some(progress) = progress {
                    ui.add_space(16.0);
                    let (bar, response) = ui.allocate_exact_size(vec2(160.0, 6.0), Sense::hover());
                    response.widget_info(|| {
                        let mut info = WidgetInfo::labeled(accesskit::Role::ProgressIndicator, true, t("İndirme"));
                        info.value = Some(f64::from(progress * 100.0));
                        info
                    });
                    ui.painter().rect_filled(bar, 3, STRONG_LINE);
                    ui.painter().rect_filled(bar.with_max_x(bar.left() + bar.width() * progress.clamp(0.0, 1.0)), 3, ACCENT);
                }
            });
        });
    });
}

/// A store cover, and not a program's square icon.
pub fn is_portrait(texture: &egui::TextureHandle) -> bool {
    let size = texture.resolution_vec2();
    size.y > size.x
}

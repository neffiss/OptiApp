//! Colours, icons and the small parts that every page is made of.
use super::*;
use rune::{Cursor, El, Icon, Spring, SpringPair, SurfaceFit, TextStyle, Transition, TxHandler, color, icon as picture};
use rune_kit::{Button, ButtonVariant, ControlSize, Dialog as Modal, IconButton, IconButtonVariant, PaletteFocus, PaletteSeed, Progress, Select, SelectAppearance, SelectOption, Spinner};

fn rgb(hex: &str) -> Color {
    color::hex(hex).unwrap_or(Color::WHITE)
}

/// What the kit's own palette does not have.
pub struct Colors {
    pub accent: Color,
    pub danger: Color,
    pub amber: Color,
    pub good: Color,
}

pub fn colors() -> Colors {
    Colors { accent: rgb("#FF8A4C"), danger: rgb("#FF9C8C"), amber: rgb("#FFCB66"), good: rgb("#7FD08F") }
}

pub fn theme() -> Kit {
    Kit::from_palette_focus(PaletteSeed { bg: rgb("#0B0B0D"), fg: rgb("#F4F3F0"), accent: colors().accent }, PaletteFocus::Accent)
}

/// Line drawings on a 16 by 16 grid.
pub mod icon {
    use rune::Icon;
    macro_rules! icons {
        ($($name:ident $path:literal)*) => { $(pub static $name: Icon = Icon {
            name: concat!("optiapp-", stringify!($name)),
            view: 16.0,
            body: concat!(r#"<path d=""#, $path, r#"" stroke="currentColor" stroke-width="1.25" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#),
        };)* };
    }
    icons! {
        ADD "M8 3.5V12.5M3.5 8H12.5"
        BACK "M9.5 4L5.5 8L9.5 12"
        CHECK "M3.5 8.5L6.5 11.5L12.5 5"
        CHEVRON "M6.5 4L10.5 8L6.5 12"
        CHEVRON_DOWN "M4 6.5L8 10.5L12 6.5"
        COPY "M6 6H13V13H6ZM10 6V3H3V10H6"
        DOWNLOAD "M8 2.5V10M5 7.2L8 10.2L11 7.2M3 13.5H13"
        FOLDER "M2.5 3.5H6.5L8 5.5H13.5V12.5H2.5Z"
        GAME "M5 4.5H11C13 4.5 14.5 7 14.5 10.5C14.5 12.6 12.5 12.6 11.5 11L10.8 10H5.2L4.5 11C3.5 12.6 1.5 12.6 1.5 10.5C1.5 7 3 4.5 5 4.5ZM5.5 6.2V8.2M4.5 7.2H6.5M10.5 7.2H10.51"
        HIDE "M2 8C3.5 5 5.5 4 8 4C10.5 4 12.5 5 14 8C12.5 11 10.5 12 8 12C5.5 12 3.5 11 2 8ZM3 13L13 3"
        INFO "M8 2A6 6 0 1 1 7.99 2M8 7.5V11M8 5H8.01"
        PC "M2 3H14V10.5H2ZM8 10.5V13.5M5 13.5H11"
        PICTURE "M2.5 3H13.5V13H2.5ZM2.5 11L6 7.5L9 10.5L10.5 9L13.5 12M10 6H10.01"
        PLAY "M5 3.5L12.5 8L5 12.5Z"
        PULSE "M2 8.5H5L6.5 4L9.5 12L11 8.5H14"
        REFRESH "M13 8A5 5 0 1 1 11.5 4.4M11.8 1.8V4.7H8.9"
        SAVE "M3 3H11L13 5V13H3ZM5.5 3V6H10V3M5.5 13V9.5H10.5V13"
        SEARCH "M7 3A4 4 0 1 1 6.99 3M10 10L13 13"
        SETTINGS "M8 5.9A2.1 2.1 0 1 1 7.99 5.9M8 3.7A4.3 4.3 0 1 1 7.99 3.7M8 1.8V3.7M8 12.3V14.2M1.8 8H3.7M12.3 8H14.2M3.6 3.6L4.95 4.95M11.05 11.05L12.4 12.4M3.6 12.4L4.95 11.05M11.05 4.95L12.4 3.6"
        SHIELD "M8 2L13 4V8C13 11 11 13 8 14C5 13 3 11 3 8V4Z"
        SLIDERS "M2.5 5H8M11 5H13.5M9.5 3.5A1.5 1.5 0 1 1 9.49 3.5M2.5 11H5M8 11H13.5M6.5 9.5A1.5 1.5 0 1 1 6.49 9.5"
        SPEED "M3 12A6 6 0 1 1 13 12M8 9L10.8 6"
        VIEW "M2 8C3.5 5 5.5 4 8 4C10.5 4 12.5 5 14 8C12.5 11 10.5 12 8 12C5.5 12 3.5 11 2 8ZM8 6.2A1.8 1.8 0 1 1 7.99 6.2"
    }
    pub use rune_kit::glyphs::{STAR, STAR_FILLED as STAR_FULL, WARNING};
}

pub fn font(size: f32) -> TextStyle {
    TextStyle::new(size, 400.0)
}

pub fn semibold(size: f32) -> TextStyle {
    TextStyle::new(size, 600.0)
}

pub fn medium(size: f32) -> TextStyle {
    TextStyle::new(size, 500.0)
}

/// Fades in where another page stood. That one goes at once, so their texts never lie over each other.
pub fn page_change() -> Transition {
    Transition::asymmetric(Transition::opacity(), Transition::none()).springs(SpringPair::new(Spring::new(0.3, 0.0), Spring::NONE))
}

/// Comes up into its place, a little after the parts before it.
pub fn rise(part: El, turn: usize) -> El {
    let enter = Transition::offset(0.0, 16.0).combined(Transition::opacity());
    let motion = SpringPair::new(Spring::new(0.42, 0.0), Spring::NONE); // what leaves makes room at once
    part.transition(Transition::asymmetric(enter, Transition::opacity()).springs(motion)).enter_delay(turn.min(8) as f32 * 0.04)
}

/// The mark behind the chosen one of several; it glides to the next one. `group` names the several.
pub fn mark(group: &str, radius: f32, fill: Color) -> El {
    el().absolute(0.0, 0.0).w_full().h_full().radius(radius).fill(fill).matched(format!("mark-{group}")).matched_in_place().matched_motion(Spring::new(0.35, 0.12))
}

/// Of buttons and fields.
pub const HEIGHT: f32 = 34.0;

fn in_accent(button: Button) -> Button {
    let ink = rgb("#1E0D04");
    button.skin_with(move |s| s.fill(colors().accent).ink(ink).icon(ink))
}

/// Does this when pressed.
pub fn go(action: Action) -> TxHandler {
    TxHandler::new(move |s: &mut App, tx: &mut Tx| s.act(action.clone(), tx))
}

/// Text that continues on the next line.
pub fn words(content: impl Into<String>, style: TextStyle, color: Color) -> El {
    text(content.into()).font(style).color(color).wrap()
}

/// Text that ends in "…" when it does not fit.
pub fn one_line(content: impl Into<String>, style: TextStyle, color: Color) -> El {
    text(content.into()).font(style).color(color).truncate()
}

pub fn dot(size: f32, color: Color) -> El {
    el().size(size, size).radius(size / 2.0).fill(color)
}

/// A picture with a title and a short text. With an action it can be clicked.
pub struct Tile {
    pub icon: &'static Icon,
    pub color: Color,
    pub title: String,
    pub text: String,
    pub action: Option<Action>,
}

/// Tiles of equal size side by side.
pub fn tiles(k: &Kit, columns: usize, height: f32, list: Vec<Tile>) -> El {
    el().w_full().equal_columns(columns).gap(12.0).children(list.into_iter().enumerate().map(|(i, t)| rise(tile(k, height, t), i)))
}

fn tile(k: &Kit, height: f32, tile: Tile) -> El {
    let badge = row().size(38.0, 38.0).center().radius(10.0).fill(tile.color.alpha(0.13)).shrink_by(0.0).child(picture(tile.icon, 18.0).color(tile.color));
    let texts = col().grow(1.0).min_w(0.0).gap(3.0);
    let texts = texts.child(one_line(tile.title.clone(), semibold(14.0), k.c.text_base)).child(words(tile.text.clone(), font(12.5), k.c.text_muted).max_lines(3).help_when_truncated(tile.text.clone()));
    let body = row().min_w(0.0).min_h(height).px(16.0).py(12.0).gap(14.0).center_y().radius(12.0).fill(k.c.layer_01).border(1.0, k.c.border_muted).child(badge).child(texts);
    let name = format!("{}: {}", tile.title, tile.text);
    match tile.action {
        Some(action) => {
            let arrow = picture(&icon::CHEVRON, 14.0).color(k.c.text_faint);
            body.child(arrow).key(format!("tile-{}", tile.title)).role("button").label(name).cursor(Cursor::Pointer).hover(k.c.hover).hover_border(tile.color.alpha(0.45)).press_scale(0.985).on_press(go(action))
        }
        None => body.label(name),
    }
}

pub fn warning(k: &Kit, title: &str, title_size: f32, body: &str, color: Color) -> El {
    let texts = col().grow(1.0).min_w(0.0).gap(4.0).child(words(title, semibold(title_size), k.c.text_base)).child(words(body, font(13.0), k.c.text_base.mix(color, 0.35)));
    let sign = picture(&icon::WARNING, title_size * 1.5).color(color);
    row().w_full().px(18.0).py(15.0).gap(16.0).center_y().radius(12.0).fill(k.c.page.mix(color, 0.1)).border(1.0, color.alpha(0.4)).child(sign).child(texts)
}

/// A framed group; `parts` stand below each other.
pub fn card(k: &Kit, title: &str, parts: impl IntoIterator<Item = El>) -> El {
    let frame = col().w_full().px(20.0).py(18.0).gap(12.0).radius(12.0).fill(k.c.layer_01).border(1.0, k.c.border_muted);
    let frame = if title.is_empty() { frame } else { frame.child(words(title, semibold(15.0), k.c.text_base)) };
    frame.children(parts)
}

pub fn note(k: &Kit, content: &str) -> El {
    words(content, font(13.0), k.c.text_muted)
}

/// A label with its explanation on the left and a control on the right.
pub fn option(k: &Kit, label: &str, help: &str, control: El) -> El {
    let texts = col().grow(1.0).min_w(0.0).gap(2.0).child(words(label, medium(13.5), k.c.text_base));
    let texts = if help.is_empty() { texts } else { texts.child(words(help, font(12.5), k.c.text_muted)) };
    row().w_full().py(4.0).gap(24.0).center_y().child(texts).child(control.shrink_by(0.0))
}

/// A line of buttons.
pub fn buttons(list: impl IntoIterator<Item = Option<El>>) -> El {
    row().w_full().flex_wrap().gap(8.0).center_y().children(list.into_iter().flatten())
}

/// One of several options, as a small rounded button.
pub fn pill(k: &Kit, group: &str, content: &str, name: &str, selected: bool, action: Action) -> El {
    let color = if selected { k.c.page } else { k.c.text_muted };
    let pill = row().key(format!("pill-{name}")).h(30.0).px(13.0).center().radius(15.0).border(1.0, k.c.border_base).press_scale(0.96).role("radio").label(name).checked(selected);
    let pill = if selected { pill.child(mark(group, 15.0, k.c.text_base)) } else { pill };
    let pill = pill.child(text(content.to_string()).font(medium(12.5)).color(color)).cursor(Cursor::Pointer).on_press(go(action));
    if selected { pill } else { pill.hover(k.c.hover) }
}

/// A picture that fills its element, cut off evenly where its shape differs.
pub fn cover(pixels: &Pixels) -> El {
    el().absolute(0.0, 0.0).w_full().h_full().pixels_fit(pixels, SurfaceFit::Fill)
}

/// A store cover, and not a program's square icon.
pub fn is_portrait(pixels: &Pixels) -> bool {
    let (width, height) = pixels.size();
    height > width
}

impl App {
    /// While a job runs, buttons that would start another one are off.
    pub fn is_off(&self, action: &Action) -> bool {
        self.busy && action.needs_idle()
    }

    fn styled(&self, variant: ButtonVariant, icon: Option<&'static Icon>, label: &str, action: Action) -> El {
        let fill = self.kit.c.layer_03; // stands out on a card
        let off = action.clone();
        let button = Button::new(label).variant(variant).control_size(ControlSize::Large).disabled(self.is_off(&action)).on_press(go(action));
        let button = icon.into_iter().fold(button, Button::icon);
        let button = match variant {
            ButtonVariant::Submit => in_accent(button),
            ButtonVariant::Neutral => button.skin_with(move |s| s.fill(fill)),
            _ => button,
        };
        let button = button.build(&self.kit).h(HEIGHT).press_scale(0.97);
        if variant == ButtonVariant::Submit && !self.is_off(&off) { button.shadow(4.0, 18.0, colors().accent.alpha(0.3)) } else { button }
    }

    /// The most useful step on a page.
    pub fn primary(&self, icon: &'static Icon, label: &str, action: Action) -> El {
        self.styled(ButtonVariant::Submit, Some(icon), label, action)
    }

    pub fn button(&self, icon: &'static Icon, label: &str, action: Action) -> El {
        self.styled(ButtonVariant::Neutral, Some(icon), label, action)
    }

    pub fn plain_button(&self, label: &str, action: Action) -> El {
        self.styled(ButtonVariant::Neutral, None, label, action)
    }

    pub fn danger_button(&self, label: &str, action: Action) -> El {
        self.styled(ButtonVariant::Danger, None, label, action)
    }

    pub fn quiet_button(&self, icon: &'static Icon, label: &str, action: Action) -> El {
        self.styled(ButtonVariant::GhostMuted, Some(icon), label, action)
    }

    /// A button that shows only a picture; its name appears under the mouse.
    pub fn icon_button(&self, icon: &'static Icon, name: &str, action: Action) -> El {
        let button = IconButton::new(icon).variant(IconButtonVariant::Neutral).control_size(ControlSize::Large).label(name).help(name);
        button.disabled(self.is_off(&action)).on_press(go(action)).build(&self.kit).size(HEIGHT, HEIGHT).press_scale(0.94)
    }

    /// An `option` with a drop-down list. `pick` turns the chosen entry into an action.
    pub fn choice(&self, layer: &mut Vec<El>, label: &'static str, help: &str, shown: &str, options: &[String], current: Option<usize>, pick: impl Fn(usize) -> Action + Clone + 'static) -> El {
        let entries: Vec<_> = options.iter().enumerate().map(|(i, o)| SelectOption::new(i.to_string(), o)).collect();
        let id = current.map(|c| c.to_string());
        let list = Select::options(format!("choice-{label}"), &entries).current(id.as_deref()).placeholder(shown).label(label);
        let list = list.appearance(SelectAppearance::Field).control_size(ControlSize::Large).width(230.0);
        let list = list.open_state(self.lists.get(label).unwrap_or(&self.closed_list), move |s: &mut App| s.lists.entry(label).or_default());
        let list = list.on_choose(move |s: &mut App, id, tx| {
            if let Ok(i) = id.parse() {
                s.act(pick(i), tx);
            }
        });
        let list = if self.busy { list.disabled(true) } else { list };
        option(&self.kit, label, help, list.build(&self.kit, layer))
    }

    pub fn show_dialog(&self, layer: &mut Vec<El>) {
        let Some(dialog) = &self.dialog else { return };
        let k = &self.kit;
        let answer = |label: &str, yes: bool, variant: ButtonVariant| {
            let button = Button::new(label).variant(variant).control_size(ControlSize::Large).on_press(go(Action::Answer(yes)));
            if variant == ButtonVariant::Submit { in_accent(button) } else { button }.build(k).h(HEIGHT)
        };
        let no = dialog.no.map(|no| answer(t(no), false, ButtonVariant::Neutral).autofocus());
        let yes = answer(t(dialog.yes), true, ButtonVariant::Submit);
        let yes = if no.is_none() { yes.autofocus() } else { yes };
        let footer = row().w_full().justify_end().gap(8.0).children(no).child(yes);
        let modal = Modal::alert("dialog", dialog.title.clone()).open(true).fit().width(460.0).close_label(t("Kapat"));
        modal.child(col().w_full().px(16.0).pb(16.0).child(words(dialog.text.clone(), font(13.5), k.c.text_muted))).footer(footer).on_close_tx(|s: &mut App, tx| s.act(Action::Answer(false), tx)).build(k, layer);
    }

    /// What the app is doing or just did, over the bottom edge of the window.
    pub fn toast(&self) -> Option<El> {
        if self.status.is_empty() || (!self.busy && self.status_since.elapsed() >= TOAST) {
            return None;
        }
        let k = &self.kit;
        let accent = colors().accent;
        let sign = if self.busy { Spinner::new().size(15.0).color(accent).build(k) } else { picture(&icon::INFO, 15.0).color(accent) };
        let toast = row().max_w(620.0).px(16.0).py(11.0).gap(11.0).center_y().radius(10.0).fill(k.c.layer_03).border(1.0, k.c.border_strong).shadow(8.0, 24.0, Color::BLACK.alpha(0.45));
        let toast = toast.role("status").label(self.status.clone()).child(sign).child(one_line(self.status.clone(), medium(13.0), k.c.text_base));
        let toast = match self.progress {
            Some(part) => toast.child(el().w(160.0).shrink_by(0.0).child(Progress::new(Some(part)).color(accent).build(k).label(t("İndirme")))),
            None => toast,
        };
        let motion = Transition::offset(0.0, 24.0).combined(Transition::opacity());
        Some(row().key("toast").pin(Some(0.0), None, Some(0.0), Some(22.0)).justify_center().transition(motion).child(toast))
    }
}

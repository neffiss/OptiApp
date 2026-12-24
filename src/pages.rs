//! The pages: the library, one game, the PC and the app's own settings.
use super::*;
use crate::core::compat_list::Support;
use crate::system::{Level, size_text};
use crate::widgets::*;
use rune::{Cursor, Edge, Icon, Key, KeyEvent, PhysicalInput, ScrollSpec, Spring, Transition, icon as picture};
use rune_kit::{Dialog as Modal, ScrollBar, TextInput};
use std::f32::consts::PI;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Page {
    Library,
    Game,
    System,
    Settings,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tab {
    Overview,
    OptiScaler,
    Libraries,
    Speed,
    Care,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Filter {
    All,
    Favorites,
    Installed,
    Supported,
    Hidden,
}

/// What the pages show about the selected game; read again after every job.
#[derive(Default)]
pub struct Details {
    pub libraries: Vec<Library>,
    pub entries: Vec<core::ini::Entry>, // all of OptiScaler's settings
    pub occupied: Vec<(&'static str, String)>,
    pub profile: Profile,
    pub gpu: usize,
    pub vram: vram::State,
    pub small_pools: bool, // of an Unreal Engine 5 game
    pub can_undo_setup: bool,
    pub backups: Vec<String>,
    pub measurements: Vec<Measurement>,
    pub crashes: Option<std::result::Result<Vec<Crash>, String>>, // None: still looking
}

impl Details {
    pub fn read(game: &Game) -> Self {
        let documents = win::documents().unwrap_or_default();
        let local = win::user_folder(game.prefix.as_deref()).unwrap_or_default().join("AppData").join("Local");
        Details {
            libraries: libraries::list(game),
            entries: if game.installed.is_some() { core::ini::entries(game.dir()) } else { Vec::new() },
            occupied: installer::occupied(game.dir()),
            profile: play::load_profile(&data("profiles.txt"), &game.exe),
            gpu: play::gpu_choice(&game.exe),
            vram: vram::read(game.dir()),
            small_pools: vram::has_small_pools(&game.root, &local),
            can_undo_setup: setup::can_undo(&data("setup.txt"), &game.exe),
            backups: care::backups(&care::backup_dir(&documents, &game.name)),
            measurements: play::load_measurements(&data("fps.txt"), &game.exe),
            crashes: None,
        }
    }
}

/// "DLSS · Kalite (1.5x)": the settings that are not on their default.
fn code_text(code: &str) -> String {
    let Some(choices) = settings::from_code(code) else { return t("OptiScaler kurulu değildi").into() };
    let changed = SETTINGS.iter().zip(choices).filter_map(|(s, c)| s.choices.get(c.filter(|c| *c > 0)?).map(|c| format!("{}: {}", t(s.label), t(c.0))));
    let text = changed.collect::<Vec<_>>().join(" · ");
    if text.is_empty() { t("Varsayılan ayarlar").into() } else { text }
}

/// The choice a setting is on now.
pub fn choice_text(setting: &Setting, values: &core::ini::Values) -> String {
    setting.current(values).map_or_else(|| tf("Özel: {0}", &[&setting.values(values).join(", ")]), |c| t(setting.choices[c].0).into())
}

fn played_text(last: u64) -> String {
    match system::now().saturating_sub(last) / 86400 {
        0 => t("Son 24 saatte oynandı").into(),
        1 => t("1 gün önce oynandı").into(),
        days => tf("{0} gün önce oynandı", &[&days.to_string()]),
    }
}

/// A cover in the library and on the game's page counts as the same picture.
fn cover_id(exe: &Path) -> String {
    format!("cover-{}", exe.display())
}

pub const BAND: f32 = 40.0; // the title bar
const SIDE: f32 = 196.0; // the menu on the left
const EDGE: f32 = 8.0; // around the framed page
const MARGIN: f32 = 28.0; // inside it
const GAP: f32 = 18.0; // between covers

/// The space around a page's content.
fn body(parts: impl IntoIterator<Item = El>) -> El {
    col().w_full().px(MARGIN).pt(26.0).pb(76.0).gap(14.0).children(parts.into_iter().enumerate().map(|(i, part)| rise(part, i)))
}

fn title(k: &Kit, title: &str, below: &str) -> El {
    let title = col().w_full().pb(4.0).gap(4.0).child(text(title.to_string()).font(semibold(26.0)).color(k.c.text_base).role("heading"));
    if below.is_empty() { title } else { title.child(note(k, below)) }
}

/// The parts that say something, in one line.
fn joined(parts: Vec<String>) -> String {
    parts.into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join("  ·  ")
}

impl App {
    pub fn view(&self, cx: &mut Cx<App>) -> El {
        let k = &self.kit;
        let mut layer = Vec::new();
        let width = cx.window_width() - SIDE - EDGE - 2.0; // of the framed page
        let page = match self.page {
            Page::Library => self.library_page(width - 2.0 * MARGIN),
            _ => {
                let content = match (self.page, self.selected_game()) {
                    (Page::System, _) => self.system_page(),
                    (Page::Game, Some(game)) => self.game_page(game, width, &mut layer),
                    _ => self.settings_page(&mut layer),
                };
                // Each page and game keeps its own position.
                let place = if self.page == Page::Game { self.selected.display().to_string() } else { format!("{:?}", self.page) };
                col().key(place).transition(page_change()).w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec::default()).child(content).scroll_bar(k)
            }
        };
        let page = col().grow(1.0).min_w(0.0).h_full().radius(12.0).clip_rounded(12.0).fill(k.c.bg_base).border(1.0, k.c.border_muted).child(page);
        self.show_dialog(&mut layer);
        self.show_key_dialog(&mut layer);
        let main = row().w_full().grow(1.0).min_h(0.0).child(self.nav()).child(row().grow(1.0).min_w(0.0).h_full().pb(EDGE).pr(EDGE).child(page));
        let name = text("OptiApp").font(semibold(13.5)).color(k.c.text_base);
        let band = row().w_full().h(BAND).pl(cx.chrome_insets().leading + 21.0).gap(9.0).center_y().window_drag().child(dot(8.0, colors().accent)).child(name);
        // The window takes on some of the open game's colour.
        let aura = if self.page == Page::Game { self.tint(&self.selected) } else { colors().accent };
        let root = col().w_full().h_full().fill(k.c.page).radial_gradient([0.0, 0.0], 620.0, [(0.0, aura.alpha(0.17)), (1.0, aura.alpha(0.0))]).child(band).child(main).children(self.toast()).children(layer);
        root.on_button(|s: &mut App, button, tx| button == PointerButton::Back && s.go_back(tx))
    }

    pub fn key_down(&mut self, key: &KeyEvent, tx: &mut Tx) -> bool {
        key.key == Key::Escape && self.go_back(tx)
    }

    fn go_back(&mut self, tx: &mut Tx) -> bool {
        let is_open = self.page == Page::Game && self.dialog.is_none() && !self.choosing_key;
        if is_open {
            self.act(Action::Page(Page::Library), tx);
        }
        is_open
    }

    fn nav(&self) -> El {
        let k = &self.kit;
        let is_games = matches!(self.page, Page::Library | Page::Game);
        let item = |icon: &'static Icon, label: &str, selected: bool, news: bool, page: Page| {
            let color = if selected { k.c.text_base } else { k.c.text_muted };
            let item = row().key(format!("nav-{label}")).w_full().h(36.0).px(11.0).gap(11.0).center_y().radius(8.0).role("tab").label(label).checked(selected).cursor(Cursor::Pointer).press_scale(0.98);
            let item = if selected { item.child(mark("page", 8.0, k.c.layer_02).border(1.0, k.c.border_muted)) } else { item };
            let item = item.child(picture(icon, 17.0).color(if selected { colors().accent } else { color })).child(text(label.to_string()).font(medium(13.5)).color(color));
            let item = if news { item.child(rune::spacer()).child(dot(7.0, colors().accent)) } else { item };
            let item = if selected { item } else { item.hover(k.c.hover) };
            item.on_press(go(Action::Page(page)))
        };
        let list = col().w(SIDE).h_full().shrink_by(0.0).px(10.0).pb(EDGE).gap(3.0);
        let list = list.child(item(&icon::GAME, t("Oyunlar"), is_games, false, Page::Library)).child(item(&icon::PC, t("Bilgisayar"), self.page == Page::System, false, Page::System));
        let list = list.child(item(&icon::SETTINGS, t("Ayarlar"), self.page == Page::Settings, self.new_app.is_some(), Page::Settings));
        list.child(rune::spacer()).child(row().px(11.0).pb(6.0).child(text(format!("OptiApp {}", env!("CARGO_PKG_VERSION"))).font(font(11.5)).color(k.c.text_faint)))
    }

    /// Asks for the new menu key.
    fn show_key_dialog(&self, layer: &mut Vec<El>) {
        if !self.choosing_key {
            return;
        }
        let k = &self.kit;
        let catcher = row().key("key-catcher").w_full().h(64.0).center().gap(10.0).radius(10.0).fill(k.c.layer_01).border(1.0, colors().accent).focusable(true).no_focus_ring().autofocus().label(t("Bir tuşa bas…"));
        let catcher = catcher.child(text(t("Bir tuşa bas…")).font(medium(15.0)).color(k.c.text_base)).on_physical_input(|s: &mut App, input, tx| {
            let PhysicalInput::Key { key, pressed: true, repeat: false, text, .. } = input else { return false };
            let name = format!("{key:?}");
            if name == "Escape" {
                s.act(Action::ChooseKey(false), tx);
            } else if let Some(key) = keys::number(&name, text.as_deref()) {
                s.key_pressed(key);
                s.settle(tx);
            }
            true
        });
        let modal = Modal::new("choose-key", t("Menü tuşu")).open(true).fit().width(420.0).close_label(t("Vazgeç")).description(t("Menüyü açacak tuşa bas. Vazgeçmek için Esc'ye bas."));
        modal.child(col().w_full().px(16.0).pb(16.0).child(catcher)).on_close_tx(|s: &mut App, tx| s.act(Action::ChooseKey(false), tx)).build(k, layer);
    }

    // ---- Library ----

    pub fn is_hidden(&self, game: &Game) -> bool {
        self.hidden.contains(&core::lower(&game.exe))
    }

    fn matches(&self, game: &Game, filter: Filter) -> bool {
        match filter {
            Filter::Hidden => self.is_hidden(game),
            _ if self.is_hidden(game) => false,
            Filter::All => true,
            Filter::Favorites => self.favorites.contains(&core::lower(&game.exe)),
            Filter::Installed => game.installed.is_some(),
            Filter::Supported => game.installed.is_none() && !game.upscalers.is_empty(),
        }
    }

    /// Places in the list of the games that the filter and the search leave.
    pub fn shown_games(&self) -> Vec<usize> {
        let search = self.search.text.trim().to_lowercase();
        let shown = |r: &Row| self.matches(&r.game, self.filter) && r.game.name.to_lowercase().contains(&search);
        self.rows.iter().enumerate().filter(|(_, r)| shown(r)).map(|(i, _)| i).collect()
    }

    fn library_page(&self, full: f32) -> El {
        let k = &self.kit;
        let search = TextInput::new(&self.search).placeholder(t("Oyun ara")).label(t("Oyun ara")).leading_icon(&icon::SEARCH).width(Some(230.0)).height(HEIGHT);
        let search = search.on_edit(|s: &mut App| &mut s.search).on_change(|s: &mut App, tx| s.settle(tx)).build(k);
        let top = row().w_full().gap(8.0).center_y().child(text(t("Oyunların")).font(semibold(26.0)).color(k.c.text_base).role("heading")).child(rune::spacer());
        let top = top.child(search).child(self.icon_button(&icon::REFRESH, t("Yenile"), Action::Refresh)).child(self.button(&icon::ADD, t("Oyun ekle"), Action::AddGame));

        let mut line = row().w_full().flex_wrap().gap(8.0).center_y();
        for (filter, label) in [(Filter::All, "Tümü"), (Filter::Favorites, "Favoriler"), (Filter::Installed, "Kurulu"), (Filter::Supported, "Kurulabilir"), (Filter::Hidden, "Gizli")] {
            let count = self.rows.iter().filter(|r| self.matches(&r.game, filter)).count();
            if count > 0 || filter == Filter::All || filter == self.filter {
                line = line.child(pill(k, "filter", &format!("{}  {count}", t(label)), t(label), self.filter == filter, Action::Filter(filter)));
            }
        }
        let outdated = self.rows.iter().filter(|r| r.game.outdated()).count();
        if outdated > 0 {
            let label = tf("{0} oyunu {1} sürümüne güncelle", &[&outdated.to_string(), &package::latest().unwrap_or_default()]);
            line = line.child(rune::spacer()).child(self.primary(&icon::DOWNLOAD, &label, Action::UpdateAll));
        }
        let header = col().w_full().px(MARGIN).pt(22.0).pb(14.0).gap(14.0).child(top).child(line);

        let shown = self.shown_games();
        if shown.is_empty() {
            let nothing = match (self.search.text.trim().is_empty(), self.busy) {
                (false, _) => t("Aramana uyan oyun yok."),
                (true, true) => "",
                (true, false) => t("Burada oyun yok. \"Oyun ekle\" ile bir oyunun .exe dosyasını seçebilirsin."),
            };
            return col().key("games").w_full().h_full().child(header).child(row().px(MARGIN).pt(24.0).child(note(k, nothing)));
        }
        let columns = ((full + GAP) / (158.0 + GAP)).floor().max(1.0);
        let width = ((full - GAP * (columns - 1.0)) / columns).floor();
        let count = shown.len();
        let shown = std::rc::Rc::new(shown);
        let for_keys = shown.clone();
        let build = move |s: &App, i: usize| shown.get(i).and_then(|i| s.rows.get(*i)).map_or_else(el, |row| s.game_card(row, width));
        let grid = col().key("covers").w_full().gap(GAP).virtual_grid(count, (width, width * 1.5 + 48.0), move |s: &App, i| for_keys.get(i).and_then(|i| s.rows.get(*i)).map(|r| r.game.exe.to_string_lossy()).unwrap_or_default(), build).virtual_grid_cols(columns as usize);
        let grid = grid.on_visible_rows(|s: &mut App, range| {
            s.visible = range;
            s.load_covers();
            true
        });
        let list = col().key("library").w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec::default()).child(col().w_full().px(MARGIN).pt(8.0).pb(76.0).gap(22.0).children(self.spotlight()).child(grid));
        col().key("games").transition(page_change()).w_full().h_full().child(header).child(list.scroll_bar(k))
    }

    /// The game played last, large, while nothing is searched for or left out.
    fn spotlight(&self) -> Option<El> {
        let spotlight = self.spotlight.as_ref().filter(|_| self.filter == Filter::All && self.search.text.trim().is_empty())?;
        let game = self.rows.iter().map(|r| &r.game).find(|g| g.exe == spotlight.exe)?;
        let k = &self.kit;
        let tint = self.tint(&game.exe);
        let layer = || el().absolute(0.0, 0.0).w_full().h_full().radius(14.0);
        let frame = row().key("spotlight").w_full().h(226.0).radius(14.0).clip_rounded(14.0).items_end().fill(k.c.page.mix(tint, 0.14)).shadow(10.0, 44.0, tint.alpha(0.2));
        let frame = frame.children(spotlight.art.as_ref().map(|p| cover(p).key("art")));
        let dark = |alpha: f32| Color::BLACK.alpha(alpha);
        let frame = frame.child(layer().linear_gradient(PI / 2.0, [(0.0, dark(0.82)), (0.5, dark(0.45)), (1.0, dark(0.05))])).child(layer().border(1.0, Color::WHITE.alpha(0.1)));
        let when = text(game.last_played.map(played_text).unwrap_or_default()).font(medium(12.5)).color(Color::WHITE.alpha(0.75));
        let name = one_line(&game.name, semibold(30.0), Color::WHITE).role("heading");
        let list = [self.primary(&icon::PLAY, t("Oyunu başlat"), Action::PlayGame(game.exe.clone())), self.plain_button(t("Oyunun sayfası"), Action::Select(game.exe.clone()))];
        let texts = col().grow(1.0).min_w(0.0).px(24.0).pb(22.0).gap(10.0).child(when).child(name).child(self.chips(game)).child(buttons(list.map(Some)));
        Some(frame.child(texts))
    }

    /// The colour of a game's cover, or the app's own.
    fn tint(&self, exe: &Path) -> Color {
        self.rows.iter().find(|r| r.game.exe == exe).and_then(|r| r.tint).unwrap_or(colors().accent)
    }

    fn game_card(&self, row: &Row, width: f32) -> El {
        let k = &self.kit;
        let game = &row.game;
        let height = width * 1.5;
        let tint = row.tint.unwrap_or(k.c.text_faint);
        let art = el().size(width, height).radius(10.0).clip_rounded(10.0).fill(k.c.layer_01).matched(cover_id(&game.exe));
        let art = match &row.cover {
            Cover::Ready(Some(pixels)) if is_portrait(pixels) => art.child(cover(pixels).group_scale(1.06)),
            Cover::Ready(Some(pixels)) => art.child(rune::row().absolute(0.0, 0.0).size(width, height).center().child(el().size(48.0, 48.0).pixels(pixels))),
            Cover::Ready(None) => art.child(rune::row().absolute(0.0, 0.0).size(width, height).center().child(picture(&icon::GAME, 40.0).color(k.c.text_faint))),
            Cover::Unloaded | Cover::Loading => art,
        };
        let badge = |symbol: &'static Icon, color: Color| rune::row().size(27.0, 27.0).center().radius(13.5).fill(Color::BLACK.alpha(0.78)).child(picture(symbol, 14.0).color(color));
        let shade = el().absolute(0.0, 0.0).size(width, height).linear_gradient(PI, [(0.55, Color::BLACK.alpha(0.0)), (1.0, Color::BLACK.alpha(0.6))]).group_opacity(0.0, 1.0);
        let frame = el().absolute(0.0, 0.0).size(width, height).radius(10.0).border(1.0, k.c.border_base).group_border(tint.alpha(0.9));
        let play = rune::row().size(40.0, 40.0).center().radius(20.0).fill(colors().accent).child(picture(&icon::PLAY, 18.0).color(Color::BLACK)).hover_scale(1.08).press_scale(0.94);
        let play = play.key("play").focusable(false).role("button").label(tf("Başlat: {0}", &[&game.name])).cursor(Cursor::Pointer).group_opacity(0.0, 1.0).on_press(go(Action::PlayGame(game.exe.clone())));
        let mut art = art.child(shade).child(frame).child(rune::row().pin(None, None, Some(10.0), Some(10.0)).child(play));
        if self.favorites.contains(&core::lower(&game.exe)) {
            art = art.child(rune::row().pin(None, Some(8.0), Some(8.0), None).child(badge(&icon::STAR_FULL, colors().accent)));
        }
        if !game.anti_cheats.is_empty() {
            art = art.child(rune::row().pin(Some(8.0), Some(8.0), None, None).child(badge(&icon::SHIELD, colors().danger)));
        }
        let (line, color) = match (&game.installed, game.badge()) {
            (Some(installed), badge) => (badge, if game.outdated() || !installed.damaged.is_empty() { colors().amber } else { colors().good }),
            (None, badge) if badge.is_empty() => (size_text(game.size), k.c.text_faint),
            (None, badge) => (badge, k.c.text_muted),
        };
        let name = one_line(&game.name, medium(13.5), k.c.text_base).help_when_truncated(&game.name);
        let texts = col().w(width).pt(8.0).gap(2.0).child(name).child(one_line(&line, font(12.0), color).help_when_truncated(&line));
        let glow = el().absolute(8.0, 14.0).size(width - 16.0, height - 16.0).radius(14.0).shadow(8.0, 38.0, tint.alpha(0.6)).group_opacity(0.0, 1.0);
        let card = col().w(width).radius(10.0).role("button").label(&game.name).cursor(Cursor::Pointer).hover_group().child(glow).child(art).child(texts).on_press(go(Action::Select(game.exe.clone())));
        if game.anti_cheats.is_empty() { card } else { card.help(tf("Hile koruması var: {0}", &[&game.anti_cheat_names()])) }
    }

    // ---- One game ----

    fn game_page(&self, game: &Game, width: f32, layer: &mut Vec<El>) -> El {
        let tabs = [
            (Tab::Overview, t("Genel")),
            (Tab::OptiScaler, "OptiScaler"),
            (Tab::Libraries, t("DLSS dosyaları")),
            (Tab::Speed, t("Performans")),
            (Tab::Care, t("Çökme ve kayıtlar")),
        ];
        let tabs: Vec<_> = tabs.into_iter().filter(|(tab, _)| cfg!(windows) || *tab != Tab::Speed).collect();
        let content = match self.tab {
            Tab::Overview => self.overview(game, width),
            Tab::OptiScaler => self.optiscaler_page(game, layer),
            Tab::Libraries => vec![self.libraries_page(game)],
            Tab::Speed => self.speed_page(layer),
            Tab::Care => self.care_page(game),
        };
        let content = body(content).key(format!("{:?}", self.tab)).transition(page_change()).pt(6.0);
        col().w_full().child(self.hero(game)).child(col().w_full().px(MARGIN).pt(10.0).child(self.tab_bar(&tabs))).child(content)
    }

    /// Tabs as plain words; a line marks the open one.
    fn tab_bar(&self, tabs: &[(Tab, &str)]) -> El {
        let k = &self.kit;
        let item = |tab: &Tab, label: &str| {
            let is_open = *tab == self.tab;
            let word = text(label.to_string()).font(medium(13.5)).color(if is_open { k.c.text_base } else { k.c.text_muted });
            let line = el().w_full().h(2.0).children(is_open.then(|| mark("tab", 1.0, colors().accent)));
            let word = row().h(34.0).px(10.0).center().radius(7.0).child(word);
            let word = if is_open { word } else { word.hover(k.c.hover) };
            col().key(format!("tab-{label}")).gap(2.0).role("tab").label(label).checked(is_open).cursor(Cursor::Pointer).child(word).child(line).on_press(go(Action::Tab(*tab)))
        };
        let bar = row().w_full().gap(4.0).children(tabs.iter().map(|(tab, label)| item(tab, label)));
        col().w_full().pb(6.0).child(bar).child(el().w_full().h(1.0).fill(k.c.border_muted))
    }

    fn hero(&self, game: &Game) -> El {
        let k = &self.kit;
        let base = k.c.bg_base;
        let poster = self.rows.iter().find(|r| r.game.exe == game.exe).and_then(|r| match &r.cover {
            Cover::Ready(Some(pixels)) if is_portrait(pixels) => Some(pixels),
            _ => None,
        });
        let shade = |stops: &[(f32, Color)]| el().absolute(0.0, 0.0).w_full().h_full().linear_gradient(PI, stops);
        let hero = col().w_full().h(300.0).justify_between().px(MARGIN).pt(16.0).pb(14.0).clip_rounded(0.0);
        let tint = self.tint(&game.exe);
        let hero = hero.child(shade(&[(0.0, base.mix(tint, 0.2)), (1.0, base)])).children(self.hero.as_ref().map(|p| cover(p).key("art")));
        let hero = hero.child(shade(&[(0.0, Color::BLACK.alpha(0.3)), (0.35, base.alpha(0.25)), (0.75, base.alpha(0.86)), (1.0, base)]));

        let back = row().key("back").h(32.0).pl(8.0).pr(13.0).gap(6.0).center_y().radius(8.0).fill(Color::BLACK.alpha(0.6)).border(1.0, Color::WHITE.alpha(0.1)).role("button").label(t("Geri")).cursor(Cursor::Pointer);
        let back = back.child(picture(&icon::BACK, 15.0).color(k.c.text_base)).child(text(t("Oyunların")).font(medium(13.0)).color(k.c.text_base)).hover(k.c.layer_03).on_press(go(Action::Page(Page::Library)));

        let facts = self.chips(game).child(one_line(self.facts(game), font(13.0), k.c.text_base.alpha(0.8)).ml(8.0));
        let name = text(game.name.clone()).font(semibold(34.0)).color(k.c.text_base).wrap().max_lines(2).role("heading");
        let texts = col().grow(1.0).min_w(0.0).gap(12.0).child(name).child(facts).child(self.hero_buttons(game));
        // The cover flies here from the library.
        let poster = poster.map(|p| {
            let picture = el().size(136.0, 204.0).shrink_by(0.0).radius(10.0).clip_rounded(10.0).child(cover(p)).child(el().absolute(0.0, 0.0).w_full().h_full().radius(10.0).border(1.0, Color::WHITE.alpha(0.14)));
            picture.shadow(10.0, 36.0, tint.alpha(0.35)).matched(cover_id(&game.exe)).matched_motion(Spring::new(0.45, 0.1))
        });
        hero.child(row().w_full().child(back)).child(row().w_full().gap(24.0).items_end().children(poster).child(texts))
    }

    /// Which technologies the game has.
    fn chips(&self, game: &Game) -> El {
        let k = &self.kit;
        let chip = |tech: &str, found: bool| {
            let color = if found { k.c.text_base } else { k.c.text_faint };
            let chip = row().h(24.0).px(8.0).gap(5.0).center_y().radius(6.0).fill(Color::BLACK.alpha(0.55)).border(1.0, if found { colors().good.alpha(0.5) } else { k.c.border_muted });
            let chip = if found { chip.child(picture(&icon::CHECK, 12.0).color(colors().good)) } else { chip };
            chip.child(text(tech.to_string()).font(semibold(11.5)).color(color)).help(tf(if found { t("{0} dosyası oyunda bulundu") } else { t("{0} dosyası bulunamadı") }, &[tech]))
        };
        row().w_full().gap(7.0).center_y().children(["DLSS", "FSR", "XeSS"].map(|tech| chip(tech, game.upscalers.contains(&tech)))).child(chip("FG", !game.frame_gen.is_empty()))
    }

    /// The most useful step first, in colour; the rest beside it.
    fn hero_buttons(&self, game: &Game) -> El {
        let supported = !game.upscalers.is_empty();
        let install = match &game.installed {
            Some(_) if game.outdated() => Some((tf("{0} sürümüne güncelle", &[&package::latest().unwrap_or_default()]), None)),
            Some(i) if !i.damaged.is_empty() => Some((t("Onar").into(), Some(i.tag()))),
            Some(_) => None,
            None if supported => Some((t("OptiScaler'ı kur").into(), None)),
            None => Some((t("Yine de kur").into(), None)),
        };
        let play = t("Oyunu başlat");
        let (first, second) = match install {
            Some((label, version)) if supported || game.installed.is_some() => (self.primary(&icon::DOWNLOAD, &label, Action::Install(version)).key("install"), Some(self.button(&icon::PLAY, play, Action::Play).key("play"))),
            other => (self.primary(&icon::PLAY, play, Action::Play).key("play"), other.map(|(label, version)| self.button(&icon::DOWNLOAD, &label, Action::Install(version)).key("install"))),
        };
        let favorite = self.favorites.contains(&core::lower(&game.exe));
        let (star, star_name) = if favorite { (&icon::STAR_FULL, t("Favorilerden çıkar")) } else { (&icon::STAR, t("Favorilere ekle")) };
        let (eye, eye_name) = if self.is_hidden(game) { (&icon::VIEW, t("Gizlemeyi kaldır")) } else { (&icon::HIDE, t("Gizle")) };
        let small = [("star", star, star_name, Action::Favorite), ("hide", eye, eye_name, Action::Hide), ("folder", &icon::FOLDER, t("Klasörü aç"), Action::OpenFolder)];
        // With keys the keyboard's place does not move to another button when one appears or goes.
        buttons([Some(first), second].into_iter().chain(small.map(|(key, icon, name, action)| Some(self.icon_button(icon, name, action).key(key)))))
    }

    /// Store, size and when it was last played.
    fn facts(&self, game: &Game) -> String {
        joined(vec![game.store.to_string(), size_text(game.size), game.last_played.map(played_text).unwrap_or_default()])
    }

    fn warnings(&self, game: &Game) -> Vec<El> {
        let k = &self.kit;
        let mut list = Vec::new();
        if !game.anti_cheats.is_empty() {
            let why = t("OptiScaler ile online oynarsan hesabın banlanabilir. Yalnızca çevrimdışı ve hile koruması kapalıyken kullan.");
            list.push(warning(k, &tf("Hile koruması var: {0}", &[&game.anti_cheat_names()]), 17.0, why, colors().danger));
        }
        let works = game.listed.as_ref().is_some_and(|l| l.support == Support::Yes);
        if game.upscalers.is_empty() && !works {
            let why = t("OptiScaler büyük ihtimalle çalışmaz. Kurmadan önce oyunun grafik ayarlarına bak: bu seçeneklerden biri yoksa kurma.");
            list.push(warning(k, t("Bu oyunda DLSS, FSR ya da XeSS bulunamadı"), 19.0, why, colors().amber));
        } else if !game.upscalers.is_empty() && game.frame_gen.is_empty() {
            let why = t("Görüntü ölçekleme çalışabilir. FG için tek yol OptiScaler menüsündeki OptiFG; deneysel ve yalnızca DirectX 12 oyunlarında var.");
            list.push(warning(k, t("Kare üretimi (FG) bulunamadı"), 15.0, why, colors().amber));
        }
        list
    }

    fn setup_card(&self) -> El {
        let k = &self.kit;
        let undo = self.details.can_undo_setup.then(|| self.button(&icon::REFRESH, t("Önceki ayarlarıma dön"), Action::UndoSetup));
        let what = t("Ekran kartına, belleğine, ekranına ve oyunun dosyalarına bakıp uygun ayarları önerir. Önce listeyi görürsün, sen onaylamadan hiçbir şey değişmez.");
        card(k, t("Tek tuşla ayarla"), [note(k, what), buttons([Some(self.button(&icon::SLIDERS, t("Bana göre ayarla"), Action::SetUp)), undo])])
    }

    /// What OptiScaler's wiki says about the game.
    fn wiki_card(&self, game: &Game) -> Option<El> {
        let k = &self.kit;
        let listed = game.listed.as_ref()?;
        let (color, support) = match listed.support {
            Support::Yes => (colors().good, t("OptiScaler bu oyunda çalışıyor.")),
            Support::WithMod => (colors().amber, t("Yalnızca ek bir modla çalışıyor.")),
            Support::OneSystem => (colors().amber, t("Yalnızca Windows'ta ya da yalnızca Linux'ta çalışıyor.")),
            Support::No => (colors().danger, t("OptiScaler bu oyunda çalışmıyor.")),
        };
        let mut parts = vec![row().w_full().gap(9.0).center_y().child(dot(8.0, color)).child(words(support, medium(13.5), k.c.text_base))];
        if !listed.inputs.is_empty() {
            parts.push(words(tf("Oyunda açılacak seçenek: {0}", &[&listed.inputs]), font(13.0), k.c.text_base));
        }
        if !listed.note.is_empty() {
            parts.push(words(&listed.note, font(13.0), k.c.text_base));
        }
        parts.push(note(k, &tf("OptiScaler wiki'sindeki \"{0}\" kaydından. Oyuncular yazıyor, İngilizce.", &[&listed.name])));
        parts.push(buttons([Some(self.plain_button(t("Wiki sayfasını aç"), Action::OpenAddress(listed.address.clone())))]));
        Some(card(k, t("Uyumluluk"), parts))
    }

    fn overview(&self, game: &Game, width: f32) -> Vec<El> {
        let Colors { accent, danger, amber, good } = colors();
        let muted = self.kit.c.text_muted;
        let details = &self.details;
        let (color, optiscaler) = match &game.installed {
            Some(i) if !i.damaged.is_empty() => (danger, t("Dosyaları değişmiş ya da silinmiş, çalışmayabilir. Oyun güncellenmiş olabilir.").into()),
            Some(i) if game.outdated() => (amber, tf("{0} kurulu, {1} çıktı. Güncellerken ayarların korunur.", &[&i.version, &package::latest().unwrap_or_default()])),
            Some(i) => (good, tf("{0} kurulu. Oyunda {1} tuşuyla menüyü aç.", &[&i.version, &keys::name(i.menu_key())])),
            None if game.upscalers.is_empty() => (muted, t("Kurulu değil.").into()),
            None => (accent, t("Kurulu değil, bu oyuna kurulabilir.").into()),
        };
        let files = match &details.libraries[..] {
            [] => t("Güncellenebilecek dosya yok.").to_string(),
            list => list.iter().map(|l| format!("{} {}", l.label, l.version.map(libraries::version_text).unwrap_or_default())).map(|l| l.trim().to_string()).collect::<Vec<_>>().join(", "),
        };
        let speed = match details.measurements.first() {
            Some(m) => tf("Son ölçüm: ortalama {0} FPS, %1 düşük {1}.", &[&format!("{:.0}", m.average), &format!("{:.0}", m.low)]),
            None => t("FPS'i ölç; güç planı, HDR ve ekran hızını oyuna göre ayarla.").into(),
        };
        let dll = game.installed.as_ref().map(|i| i.dll.as_str());
        let (crash_color, crashes) = match &details.crashes {
            None => (muted, t("Raporlara bakılıyor…").to_string()),
            Some(Err(e)) => (muted, e.clone()),
            Some(Ok(list)) => match list.first() {
                None => (good, t("Son 30 günde çökme yok.").into()),
                Some(crash) => (danger, tf("Son çökme {0}: {1}", &[&win::local_text(crash.time), crash::explain(crash, dll).0])),
            },
        };
        let saves = match details.backups.first() {
            Some(backup) => tf("Son yedek: {0}", &[backup]),
            None => t("Henüz yedek yok.").into(),
        };
        let (shield, anti_cheat) = match (game.anti_cheats.is_empty(), &self.anti_cheat_list) {
            (false, _) => (danger, game.anti_cheat_names()),
            (true, Some(_)) => (good, t("Bulunamadı. Her koruma tespit edilemez, online oynarken dikkatli ol.").into()),
            (true, None) => (muted, t("Oyun dosyalarında yok. Çevrimiçi liste alınamadı.").into()),
        };
        let tile = |icon: &'static Icon, color: Color, title: &str, text: String, tab: Option<Tab>| Tile { icon, color, title: title.into(), text, action: tab.map(Action::Tab) };
        let list = vec![
            tile(&icon::SLIDERS, color, "OptiScaler", optiscaler, Some(Tab::OptiScaler)),
            tile(&icon::PICTURE, accent, t("DLSS dosyaları"), files, Some(Tab::Libraries)),
            tile(&icon::SPEED, accent, t("Performans"), speed, Some(Tab::Speed)),
            tile(&icon::PULSE, crash_color, t("Çökmeler"), crashes, Some(Tab::Care)),
            tile(&icon::SAVE, accent, t("Oyun kayıtları"), saves, Some(Tab::Care)),
            tile(&icon::SHIELD, shield, t("Hile koruması"), anti_cheat, None),
        ];
        let list: Vec<Tile> = list.into_iter().filter(|tile| cfg!(windows) || !matches!(tile.action, Some(Action::Tab(Tab::Speed)))).collect();
        let mut parts = self.warnings(game);
        parts.extend(cfg!(windows).then(|| self.setup_card()));
        parts.extend(self.wiki_card(game));
        parts.push(tiles(&self.kit, if width > 900.0 { 3 } else { 2 }, 96.0, list));
        parts
    }

    // ---- OptiScaler ----

    fn optiscaler_page(&self, game: &Game, layer: &mut Vec<El>) -> Vec<El> {
        let k = &self.kit;
        let mut parts = Vec::new();
        if let Some(installed) = &game.installed {
            if !cfg!(windows) {
                let line = installer::launch_option(&installed.dll, game.store != "Epic" && game.store != "GOG");
                let copy = self.button(&icon::COPY, t("Kopyala"), Action::CopyCode(line.clone()));
                parts.push(card(k, t("Başlatma seçeneği"), [note(k, t(LAUNCH_HELP)), option(k, &line, "", copy)]));
            }
            if !installed.damaged.is_empty() {
                let why = tf("Değişen ya da silinen: {0}. Bunu genellikle bir oyun güncellemesi yapar. Onarınca ayarların korunur.", &[&installed.damaged.join(", ")]);
                parts.push(warning(k, t("OptiScaler'ın dosyaları bozulmuş"), 15.0, &why, colors().danger));
            }
            parts.extend(self.settings(&installed.settings, layer));
            let without = self.button(&icon::PLAY, t("OptiScaler'sız başlat"), Action::PlayWithout);
            let list = [self.button(&icon::REFRESH, t("Yeniden kur"), Action::Install(Some(installed.tag()))), without, self.danger_button(t("Kaldır"), Action::Remove)];
            let about = t("OptiScaler'sız başlatınca dosyaları oyun kapanana kadar devre dışı kalır, ama klasörde durur. Online oynayacaksan kaldır. Kaldırınca oyunun orijinal dosyaları geri yüklenir.");
            parts.push(card(k, t("Kurulum"), [self.version_choice(Some(installed), layer), note(k, about), buttons(list.map(Some))]));
        } else {
            parts.extend(self.warnings(game));
            let what = t("Oyunun DLSS, FSR ya da XeSS seçeneğini istediğin teknolojiyle değiştirir. Örneğin DLSS'i olmayan bir ekran kartında DLSS'li oyunu FSR ile açar. Kurunca ayarları burada çıkar.");
            parts.push(card(k, t("OptiScaler ne yapar?"), [note(k, what), self.version_choice(None, layer)]));
        }
        parts.extend(self.wiki_card(game));
        let occupied: Vec<&str> = self.details.occupied.iter().map(|(name, _)| *name).collect();
        if let (Some((name, owner)), None) = (self.details.occupied.first(), &game.installed) {
            let owner = if owner.is_empty() { t("oyunun ya da başka bir modun") } else { owner };
            let free = installer::DLL_NAMES.iter().find(|n| !occupied.contains(n)).copied().unwrap_or_default();
            let why = tf("Sahibi: {0}. OptiScaler'ı {1} adıyla kurarsan ikisi birlikte çalışabilir. Adı \"Gelişmiş\" altında seç.", &[owner, free]);
            parts.push(warning(k, &tf("{0} dosyası zaten var", &[name]), 15.0, &why, colors().amber));
        }
        parts.extend(self.advanced(game));
        parts
    }

    /// Picking a version installs it.
    fn version_choice(&self, installed: Option<&core::Installed>, layer: &mut Vec<El>) -> El {
        let versions = self.versions.clone();
        let newest = package::latest().map_or_else(|| t("En yeni kararlı").into(), |v| tf("En yeni kararlı ({0})", &[&v]));
        let options: Vec<String> = [newest].into_iter().chain(versions.iter().cloned()).collect();
        let current = installed.and_then(|i| if i.pinned { versions.iter().position(|v| *v == i.version).map(|p| p + 1) } else { Some(0).filter(|_| !self.is_old(i)) });
        let shown = installed.map_or(t("Sürüm seç"), |i| &i.version);
        let help = t("Seçince hemen kurulur, ayarların korunur. Seçtiğin sürüm, sen değiştirene kadar güncellenmez. Nightly sürümler denenmemiştir.");
        self.choice(layer, t("Sürüm"), help, shown, &options, current, move |i| Action::Install(i.checked_sub(1).map(|i| versions[i].clone() + installer::PINNED)))
    }

    fn is_old(&self, installed: &core::Installed) -> bool {
        package::latest().is_some_and(|latest| latest != installed.version)
    }

    fn settings(&self, values: &core::ini::Values, layer: &mut Vec<El>) -> [El; 3] {
        let k = &self.kit;
        let icons = [&icon::PICTURE, &icon::SLIDERS, &icon::SPEED];
        let presets = icons.iter().zip(&PRESETS).enumerate().map(|(i, (icon, p))| {
            let action = Some(Action::Preset(i)).filter(|a| !self.is_off(a));
            Tile { icon, color: colors().accent, title: t(p.label).into(), text: t(p.help).into(), action }
        });
        let mut rows = vec![note(k, t("Hemen kaydedilir. Oyun açıksa yeniden başlatınca geçerli olur."))];
        for setting in &SETTINGS {
            let current = setting.current(values);
            let shown = choice_text(setting, values);
            let options: Vec<String> = setting.choices.iter().map(|c| t(c.0).into()).collect();
            rows.push(self.choice(layer, t(setting.label), t(setting.help), &shown, &options, current, move |i| Action::Choose(setting, i)));
        }
        let copy = self.other_installed().next().is_some().then(|| self.button(&icon::COPY, t("Diğer oyunlara uygula"), Action::CopySettings));
        rows.push(buttons([Some(self.button(&icon::REFRESH, t("Varsayılana dön"), Action::ResetSettings)), copy]));
        [words(t("Hazır ayarlar"), semibold(15.0), k.c.text_base), tiles(k, 3, 100.0, presets.collect()), card(k, t("Ayarlar"), rows)]
    }

    /// Things most people never need stay folded away.
    fn advanced(&self, game: &Game) -> Vec<El> {
        let k = &self.kit;
        let symbol = if self.advanced { &icon::CHEVRON_DOWN } else { &icon::CHEVRON };
        let mut parts = vec![row().w_full().child(self.quiet_button(symbol, t("Gelişmiş"), Action::Advanced))];
        if !self.advanced {
            return parts;
        }
        let names = installer::DLL_NAMES.iter().enumerate().map(|(i, name)| Some(pill(k, "dll", name, name, i == self.dll, Action::Dll(i))));
        let what = t("OptiScaler, oyunun zaten yüklediği bir Windows dosyasının adını alarak çalışır. Menü oyunda açılmıyorsa başka bir ad dene.");
        parts.push(card(k, t("Yükleme adı"), [note(k, what), buttons(names), words(t(DLL_HELP[self.dll]), font(13.0), k.c.text_base)]));
        if let Some(installed) = &game.installed {
            let code = TextInput::new(&self.code).placeholder("OPTI1-…").label(t("Gelen kod")).width(Some(210.0)).height(HEIGHT);
            let code = code.on_edit(|s: &mut App| &mut s.code).build(k);
            let apply = (!self.code.text.trim().is_empty()).then(|| self.button(&icon::CHECK, t("Uygula"), Action::ApplyCode));
            let copy = self.button(&icon::COPY, t("Kodumu kopyala"), Action::CopyCode(settings::to_code(&installed.settings)));
            let what = t("Kodu bir arkadaşına gönder ya da ondan gelen kodu yapıştır. Kod yalnızca yukarıdaki ayarları içerir.");
            parts.push(card(k, t("Ayarları paylaş"), [note(k, what), buttons([Some(copy), Some(code), apply])]));
            parts.push(self.entry_list());
        }
        let change = if game.installed.is_none() { self.plain_button(t("Değiştir"), Action::ChangeExe) } else { el() };
        parts.push(card(k, t("Oyun dosyası"), [option(k, &game.exe.to_string_lossy(), "", change)]));
        parts
    }

    /// All of OptiScaler's settings, with its own explanations.
    fn entry_list(&self) -> El {
        let k = &self.kit;
        let search = TextInput::new(&self.entry_search).placeholder(t("Ayar ara")).label(t("Ayar ara")).leading_icon(&icon::SEARCH).width(None).height(HEIGHT);
        let search = search.on_edit(|s: &mut App| &mut s.entry_search).on_change(|s: &mut App, _| s.entries_shown = ENTRIES).build(k);
        let wanted = self.entry_search.text.trim().to_lowercase();
        let matches = |e: &&core::ini::Entry| [&e.section, &e.key, &e.help].iter().any(|text| text.to_lowercase().contains(&wanted));
        let found: Vec<_> = self.details.entries.iter().filter(matches).collect();
        let what = t("Açıklamalar OptiScaler'ın kendi dosyasından, İngilizce. Bilmediğin bir ayarı \"auto\" olarak bırak.");
        let mut rows = vec![note(k, what), search];
        rows.extend(found.iter().take(self.entries_shown).map(|e| self.entry_row(e)));
        match found.len() {
            0 => rows.push(note(k, t("Aramana uyan ayar yok."))),
            count if count > self.entries_shown => rows.push(buttons([Some(self.plain_button(&tf("Daha fazla göster ({0})", &[&(count - self.entries_shown).to_string()]), Action::MoreEntries))])),
            _ => {}
        }
        card(k, t("Bütün ayarlar"), rows)
    }

    fn entry_row(&self, entry: &core::ini::Entry) -> El {
        let k = &self.kit;
        let name = core::ini::name(&entry.section, &entry.key);
        let set = |value: &str| Action::SetEntry(entry.section.clone(), entry.key.clone(), value.into());
        let label = format!("{}  ·  {}", entry.key, entry.section);
        let control = if self.editing.as_ref() == Some(&name) {
            let (section, key) = (entry.section.clone(), entry.key.clone());
            let field = TextInput::new(&self.entry_value).label(&label).width(Some(210.0)).height(HEIGHT).on_edit(|s: &mut App| &mut s.entry_value);
            let field = field.on_submit(move |s: &mut App, tx| s.act(Action::SetEntry(section.clone(), key.clone(), s.entry_value.text.to_string()), tx)).build(k);
            row().gap(8.0).child(field).child(self.button(&icon::CHECK, t("Kaydet"), set(&self.entry_value.text)))
        } else if entry.help.to_lowercase().contains("true or false") && ["auto", "true", "false"].contains(&entry.value.to_lowercase().as_str()) {
            row().gap(6.0).children(["auto", "true", "false"].map(|value| pill(k, &name, value, &format!("{}: {value}", entry.key), entry.value.eq_ignore_ascii_case(value), set(value))))
        } else {
            let shown: String = entry.value.chars().take(28).collect();
            self.plain_button(&shown, Action::EditEntry(name.clone(), entry.value.clone())).label(&format!("{label}: {}", entry.value))
        };
        option(k, &label, &entry.help, control).key(name)
    }

    // ---- The other tabs ----

    fn libraries_page(&self, game: &Game) -> El {
        let k = &self.kit;
        let title = t("Oyunun DLSS, FSR ve XeSS dosyaları");
        if self.details.libraries.is_empty() {
            return card(k, title, [note(k, t("Bu oyunda güncellenebilecek bir dosya yok."))]);
        }
        let about = if cfg!(windows) { t("Yeni sürümler genellikle daha net görüntü verir. NVIDIA, AMD ve Intel'in resmî GitHub sayfalarından indirilir, onların lisansları geçerlidir. Oyunun dosyaları yedeklenir.") } else { t("Güncelleme yalnızca Windows'ta var, çünkü indirilen dosyanın imzasını Windows denetliyor.") };
        let mut rows = vec![note(k, about)];
        for library in &self.details.libraries {
            let version = library.version.map(libraries::version_text).unwrap_or_default();
            let path = library.path.strip_prefix(&game.root).unwrap_or(&library.path);
            let (state, color) = if library.replaced { (t("güncellendi, yedeği var"), colors().good) } else { (t("oyunun kendi dosyası"), k.c.text_muted) };
            rows.push(option(k, format!("{}  {version}", library.label).trim(), &path.to_string_lossy(), text(state).font(font(13.0)).color(color)));
        }
        let restore = self.details.libraries.iter().any(|l| l.replaced).then(|| self.button(&icon::REFRESH, t("Oyunun dosyalarını geri yükle"), Action::RestoreLibraries));
        let update = cfg!(windows).then(|| self.primary(&icon::DOWNLOAD, t("En yeni sürüme güncelle"), Action::UpdateLibraries));
        rows.push(buttons([update, restore]));
        card(k, title, rows)
    }

    fn speed_page(&self, layer: &mut Vec<El>) -> Vec<El> {
        let k = &self.kit;
        let what = t("Oyunu aç, \"Ölçümü başlat\"a bas ve hemen oyuna dön. 5 saniye sonra başlar, 1 dakika ölçer. Sonuçları karşılaştırmak için hep aynı yerde ölç. Intel'in PresentMon aracını kullanır, Windows bu yüzden yönetici izni ister.");
        let mut rows = vec![note(k, what), buttons([Some(self.primary(&icon::SPEED, t("Ölçümü başlat"), Action::Measure))])];
        let list = &self.details.measurements;
        let best = list.iter().take(8).map(|m| m.average).fold(1.0, f64::max);
        for (i, m) in list.iter().take(8).enumerate() {
            let mut line = tf("Ortalama {0} FPS  ·  %1 düşük {1}", &[&format!("{:.0}", m.average), &format!("{:.0}", m.low)]);
            if m.vram > 0 {
                line += &format!("  ·  {} VRAM", size_text(m.vram << 20));
            }
            if let Some(older) = list.get(i + 1) {
                line += &format!("  ·  {}", tf("öncekine göre {0}", &[&play::change(older.average, m.average)]));
            }
            let part = |value: f64, alpha: f32| el().absolute(0.0, 0.0).w_frac((value / best) as f32).h(8.0).radius(4.0).fill(colors().accent.alpha(alpha)).transition(Transition::move_edge(Edge::Leading)).enter_delay(0.15);
            let bar = el().w_full().h(8.0).radius(4.0).clip_rounded(4.0).fill(k.c.layer_03).child(part(m.average, if i == 0 { 0.5 } else { 0.28 })).child(part(m.low.min(m.average), if i == 0 { 1.0 } else { 0.5 }));
            rows.push(col().w_full().pt(6.0).gap(6.0).child(words(line, semibold(14.0), k.c.text_base)).child(bar).child(note(k, &joined(vec![m.time.clone(), code_text(&m.code)]))));
        }
        let speed = card(k, t("FPS ölçümü"), rows);

        let profile = self.details.profile;
        let switch = [t("Değiştirme"), t("Aç")].map(String::from);
        let (power, hdr) = (usize::from(profile.power), usize::from(profile.hdr));
        let rates: Vec<u32> = [0].into_iter().chain(self.rates.iter().rev().copied()).collect();
        let rate_text = |rate: u32| if rate == 0 { t("Değiştirme").to_string() } else { format!("{rate} Hz") };
        let options: Vec<String> = rates.iter().map(|r| rate_text(*r)).collect();
        let current = rates.iter().position(|r| *r == profile.rate);
        let while_open = [
            note(k, t("Oyunu buradaki \"Oyunu başlat\" düğmesiyle açınca uygulanır, oyun kapanınca eski hâline döner.")),
            self.choice(layer, t("Yüksek performans güç planı"), t("İşlemcinin yavaşlamasını önler. Dizüstünde pili daha hızlı bitirir."), &switch[power], &switch, Some(power), move |i| Action::Profile(Profile { power: i == 1, ..profile })),
            self.choice(layer, "HDR", t("Yalnızca HDR destekleyen monitörlerde çalışır."), &switch[hdr], &switch, Some(hdr), move |i| Action::Profile(Profile { hdr: i == 1, ..profile })),
            self.choice(layer, t("Ekran yenileme hızı"), t("Ana monitörün hızı."), &rate_text(profile.rate), &options, current, move |i| Action::Profile(Profile { rate: rates[i], ..profile })),
        ];
        let options = [t("Windows karar versin"), t("Güç tasarruflu kart"), t("Güçlü kart")].map(String::from);
        let gpu = self.details.gpu;
        let help = t("İki ekran kartlı bilgisayarlarda oyunun hangisini kullanacağını belirler. Windows'un kendi ayarıdır.");
        let gpu = self.choice(layer, t("Bu oyunun kartı"), help, &options[gpu], &options, Some(gpu), Action::Gpu);
        vec![speed, self.vram_card(layer), card(k, t("Oyun açıkken"), while_open), card(k, t("Ekran kartı"), [gpu])]
    }

    fn vram_card(&self, layer: &mut Vec<El>) -> El {
        let k = &self.kit;
        let state = &self.details.vram;
        let options = [t("Kapalı"), t("Akıllı (önerilen)"), t("Hafif (en çok 4096)"), t("Dengeli (en çok 2048)"), t("En fazla (en çok 1024)"), t("Aşırı (en çok 512)")].map(String::from);
        let current = vram::LIMITS.iter().position(|l| *l == state.limit).unwrap_or(0);
        let help = t("Akıllı, bellekte yer varken hiçbir şeye dokunmaz; dolmaya yaklaşınca yeni yüklenen büyük dokuları küçültür, oyunun ayırıp boş bıraktığı belleği de bilgisayarın belleğine (RAM, en fazla 0,7 GB) taşır. Ötekilerde bundan büyük dokuların en ayrıntılı hâline bellek ayrılmaz; yakındaki yüzeyler bulanıklaşır. Unreal Engine 5 oyunlarında Dengeli, gölgelere ve geometriye ayrılan belleği de yarıya, En fazla ve Aşırı çeyreğe indirir. Bunun için oyunu önce bir kez açmış olman gerekir. Gölgeler bozulur ya da nesneler geç belirirse bir hafifini seç.");
        let mut rows = vec![
            note(k, t("OptiApp'in kendi yöntemi, OptiScaler gerekmez. DirectX 11, DirectX 12 ve Vulkan oyunlarında çalışır ve yenidir: görüntü bozulursa ya da oyun açılmazsa Kapalı'yı seç. Online oyunlarda kullanma.")),
            self.choice(layer, t("Ne kadar küçülsün"), help, &options[current], &options, Some(current), Action::Vram),
        ];
        match state.last {
            _ if state.limit == 0 => {}
            None => rows.push(note(k, t("Oyunu bir kez açınca kazancı burada görürsün. Açtığın hâlde görünmüyorsa oyun OpenGL ya da eski bir DirectX sürümü kullanıyor olabilir."))),
            Some((0, 0)) if state.limit == vram::SMART => rows.push(note(k, t("Son oyunda bellek dolmaya yaklaşmadı, hiçbir doku küçültülmedi."))),
            Some((saved, 0)) if state.limit == vram::SMART => rows.push(note(k, &tf("Son oyunda en çok {0} yer açıldı. Bunun için hiçbir doku küçültülmedi.", &[&size_text(saved << 20)]))),
            Some((_, 0)) => rows.push(note(k, t("Son oyunda küçültülecek doku çıkmadı. Daha küçük bir sayı dene ya da oyunun doku kalitesini yükselt."))),
            Some((saved, count)) => {
                let result = tf("Son oyunda {0} doku küçültüldü, en çok {1} yer açıldı.", &[&count.to_string(), &size_text(saved << 20)]);
                let sign = picture(&icon::CHECK, 16.0).color(colors().good);
                rows.push(row().w_full().gap(9.0).center_y().child(sign).child(words(result, semibold(14.0), k.c.text_base)));
            }
        }
        if self.details.small_pools {
            rows.push(note(k, t("Unreal'ın gölge ve geometri belleği de küçültüldü.")));
        }
        card(k, t("VRAM tasarrufu"), rows)
    }

    fn care_page(&self, game: &Game) -> Vec<El> {
        let k = &self.kit;
        let sources = if cfg!(windows) { t("Oyun seçilince ve kapanınca son 30 günün raporlarına kendiliğinden bakılır: Windows kayıtları, Unreal ve Unity raporları. Nedenler tahmindir.") } else { t("Oyun seçilince ve kapanınca Unreal ve Unity'nin son 30 gündeki raporlarına kendiliğinden bakılır. Nedenler tahmindir.") };
        let mut rows = vec![note(k, sources)];
        match &self.details.crashes {
            None => rows.push(note(k, t("Raporlara bakılıyor…"))),
            Some(Err(e)) => rows.push(note(k, e)),
            Some(Ok(crashes)) if crashes.is_empty() => {
                let sign = picture(&icon::CHECK, 16.0).color(colors().good);
                rows.push(row().w_full().gap(9.0).center_y().child(sign).child(text(t("Bu oyun için çökme raporu yok.")).font(font(13.5)).color(k.c.text_base)));
            }
            Some(Ok(crashes)) => rows.extend(self.crash_list(game, crashes)),
        }
        let mut saves = vec![note(k, t("Kayıtları Belgeler klasöründeki OptiApp Saves içine kopyalar. Kayıtların yeri PCGamingWiki verisini kullanan Ludusavi listesinden bulunur."))];
        for backup in self.details.backups.iter().take(5) {
            let button = self.plain_button(t("Geri yükle"), Action::RestoreSaves(backup.clone())).label(tf("Geri yükle: {0}", &[backup]));
            saves.push(option(k, backup, "", button));
        }
        saves.push(buttons([Some(self.button(&icon::SAVE, t("Kayıtları şimdi yedekle"), Action::BackUpSaves))]));
        vec![card(k, t("Çökmeler"), rows), card(k, t("Oyun kayıtları"), saves)]
    }

    fn crash_list(&self, game: &Game, crashes: &[Crash]) -> Vec<El> {
        let k = &self.kit;
        let mut rows = Vec::new();
        let dll = game.installed.as_ref().map(|i| i.dll.as_str());
        for (i, crash) in crashes.iter().take(5).enumerate() {
            let (what, advice) = crash::explain(crash, dll);
            let evidence = note(k, &joined(vec![win::local_text(crash.time), crash::evidence(crash)]));
            if i == 0 {
                rows.extend([warning(k, what, 16.0, advice, colors().danger), evidence]);
            } else {
                rows.push(col().w_full().gap(2.0).child(words(what, medium(13.5), k.c.text_base)).child(evidence));
            }
        }
        if crashes.len() > 1 {
            let newest = crash::explain(&crashes[0], dll).0;
            let same = crashes.iter().filter(|c| crash::explain(c, dll).0 == newest).count();
            rows.push(note(k, &tf("{0} çökme bulundu, {1} tanesi sonuncuyla aynı türden.", &[&crashes.len().to_string(), &same.to_string()])));
        }
        if dll.is_some() {
            rows.push(note(k, t("Emin olmak için oyunu OptiScaler'sız başlat ve aynı yerinde tekrar dene.")));
            rows.push(buttons([Some(self.button(&icon::PLAY, t("OptiScaler'sız başlat"), Action::PlayWithout))]));
        }
        rows
    }

    // ---- The PC and the app ----

    fn system_page(&self) -> El {
        let k = &self.kit;
        let (problems, fine): (Vec<_>, Vec<_>) = self.checks.iter().partition(|c| c.level == Level::Problem);
        let summary = match (self.checks.is_empty(), problems.len()) {
            (true, _) => String::new(),
            (_, 0) => t("Düzeltilecek bir şey bulunmadı.").into(),
            (_, n) => tf("{0} şey oyunlarını etkileyebilir.", &[&n.to_string()]),
        };
        let page = body([title(k, t("Bilgisayarın"), &summary)]);
        if self.checks.is_empty() {
            return page;
        }
        let page = if problems.is_empty() {
            page
        } else {
            let rows = problems.iter().map(|check| {
                let link = check.link.map_or_else(el, |(label, address)| self.plain_button(t(label), Action::OpenAddress(address.into())));
                option(k, &check.title, &check.text, link)
            });
            page.child(card(k, t("Bakmaya değer"), rows))
        };
        let good = fine.iter().map(|c| {
            let (icon, color) = if c.level == Level::Good { (&icon::CHECK, colors().good) } else { (&icon::INFO, k.c.text_muted) };
            Tile { icon, color, title: c.title.to_string(), text: c.text.clone(), action: None }
        });
        let help = tf("{0} yer kaplıyor. Sürücü güncellemesinden sonra başlayan takılmalarda temizle. Oyunların ilk açılışı bir kez yavaşlar.", &[&size_text(self.shader_cache)]);
        let shaders = option(k, t("Shader önbelleği"), &help, self.plain_button(t("Önbelleği temizle"), Action::CleanShaders));
        page.child(tiles(k, 2, 78.0, good.collect())).child(card(k, "", [shaders]))
    }

    fn settings_page(&self, layer: &mut Vec<El>) -> El {
        let k = &self.kit;
        let mut page = body([title(k, t("Ayarlar"), t("Bütün oyunlar için geçerli."))]);
        if let Some(version) = &self.new_app {
            let label = tf("OptiApp {0} çıktı, indir", &[version]);
            page = page.child(buttons([Some(self.primary(&icon::DOWNLOAD, &label, Action::OpenAddress("https://github.com/neffiss/OptiApp/releases/latest".into())))]));
        }
        let english = ENGLISH.load(Ordering::Relaxed);
        let languages = [("Türkçe", false), ("English", true)].map(|(name, is_english)| pill(k, "language", name, name, english == is_english, Action::English(is_english)));
        let key = self.plain_button(&tf("{0} (değiştir)", &[&keys::name(self.menu_key)]), Action::ChooseKey(true));
        let mut rows = vec![
            option(k, t("Dil"), "", row().gap(8.0).children(languages)),
            option(k, t("Menü tuşu"), t("Oyunda OptiScaler menüsünü açan tuş. Kurulu olan bütün oyunlarda değişir."), key),
        ];
        if self.tray.is_some() {
            let options = [t("Kapansın"), t("Saatin yanında kalsın")].map(String::from);
            let current = usize::from(self.stay_in_tray);
            rows.push(self.choice(layer, t("Pencereyi kapatınca"), t("Saatin yanındaki simgeye sağ tıklayıp oyunlarını başlatabilirsin."), &options[current], &options, Some(current), |i| Action::StayInTray(i == 1)));
        }
        let latest = match package::latest() {
            Some(latest) => tf("Son OptiScaler sürümü: {0}", &[&latest]),
            None if self.version_check_failed => t("Yeni sürüm kontrol edilemedi").into(),
            None => String::new(),
        };
        let about = option(k, t("Resmî olmayan OptiScaler yöneticisi"), &latest, self.plain_button(t("GitHub sayfası"), Action::OpenAddress("https://github.com/neffiss/OptiApp".into())));
        page.child(card(k, "", rows)).child(card(k, &format!("OptiApp {}", env!("CARGO_PKG_VERSION")), [about]))
    }
}

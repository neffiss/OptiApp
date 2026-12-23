//! The pages: the library, one game, the PC and the app's own settings.
use super::*;
use crate::settings::PRESETS;
use crate::system::{Level, size_text};
use crate::widgets::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Page {
    Library,
    Game,
    System,
    Settings,
}

#[derive(Clone, Copy, PartialEq)]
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
    pub occupied: Vec<(&'static str, String)>,
    pub profile: Profile,
    pub gpu: usize,
    pub backups: Vec<String>,
    pub measurements: Vec<Measurement>,
    pub crashes: Option<std::result::Result<Vec<Crash>, String>>, // None: still looking
}

impl Details {
    pub fn read(game: &Game) -> Self {
        let documents = win::documents().unwrap_or_default();
        Details {
            libraries: libraries::list(game),
            occupied: installer::occupied(game.dir()),
            profile: play::load_profile(&data("profiles.txt"), &game.exe),
            gpu: play::gpu_choice(&game.exe),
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

fn played_text(last: u64) -> String {
    match system::now().saturating_sub(last) / 86400 {
        0 => t("Son 24 saatte oynandı").into(),
        days => tf("{0} gün önce oynandı", &[&days.to_string()]),
    }
}

/// The space around a page's content.
fn body(ui: &mut Ui, top: i8, content: impl FnOnce(&mut Ui)) {
    Frame::new().inner_margin(Margin { left: 32, right: 32, top, bottom: 70 }).show(ui, |ui| {
        ui.set_width(ui.available_width());
        content(ui);
    });
}

fn title(ui: &mut Ui, title: &str, below: &str) {
    text(ui, title, semibold(28.0), TEXT);
    ui.add_space(2.0);
    text(ui, below, FontId::proportional(14.0), MUTED);
}

impl App {
    pub fn nav(&self, ui: &mut Ui, action: &mut Option<Action>) {
        ui.add_space(14.0);
        let is_games = matches!(self.page, Page::Library | Page::Game);
        if nav_item(ui, icon::GAME, t("Oyunlar"), is_games, false) {
            *action = Some(Action::Page(Page::Library));
        }
        if nav_item(ui, icon::PC, t("Bilgisayar"), self.page == Page::System, false) {
            *action = Some(Action::Page(Page::System));
        }
        if nav_item(ui, icon::SETTINGS, t("Ayarlar"), self.page == Page::Settings, self.new_app.is_some()) {
            *action = Some(Action::Page(Page::Settings));
        }
    }

    // ---- Library ----

    fn is_hidden(&self, game: &Game) -> bool {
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

    pub fn library_page(&self, ui: &mut Ui, action: &mut Option<Action>) {
        let header = Frame::new().inner_margin(Margin { left: 32, right: 32, top: 24, bottom: 14 });
        header.show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                text(ui, t("Oyunların"), semibold(28.0), TEXT);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if button(ui, t("Oyun ekle"), t("Oyun ekle"), Look { icon: icon::ADD, ..plain(vec2(15.0, 9.0)) }, None).clicked() {
                        *action = Some(Action::AddGame);
                    }
                    ui.add_space(8.0);
                    if icon_button(ui, icon::REFRESH, t("Yenile"), TEXT) {
                        *action = Some(Action::Refresh);
                    }
                    ui.add_space(8.0);
                    let mut search = self.search.clone();
                    let edit = egui::TextEdit::singleline(&mut search).hint_text(RichText::new(t("Oyun ara")).color(MUTED)).desired_width(210.0);
                    let edit = ui.add(edit.margin(Margin { left: 36, right: 10, top: 10, bottom: 10 }).background_color(SURFACE)).accessible_name(t("Oyun ara"));
                    ui.painter().text(edit.rect.left_center() + vec2(18.0, 0.0), egui::Align2::CENTER_CENTER, icon::SEARCH, FontId::new(14.0, FontFamily::Name("icons".into())), MUTED);
                    if edit.changed() {
                        *action = Some(Action::Search(search));
                    }
                });
            });
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let filters = [(Filter::All, "Tümü"), (Filter::Favorites, "Favoriler"), (Filter::Installed, "Kurulu"), (Filter::Supported, "Kurulabilir"), (Filter::Hidden, "Gizli")];
                for (filter, label) in filters {
                    let count = self.rows.iter().filter(|r| self.matches(&r.game, filter)).count();
                    if (count > 0 || filter == Filter::All || filter == self.filter) && pill(ui, &format!("{}  {count}", t(label)), t(label), self.filter == filter) {
                        *action = Some(Action::Filter(filter));
                    }
                }
                let outdated = self.rows.iter().filter(|r| r.game.outdated()).count();
                if outdated > 0 {
                    let label = tf("{0} oyunu {1} sürümüne güncelle", &[&outdated.to_string(), &package::latest().unwrap_or_default()]);
                    if button(ui, &label, &label, Look { icon: icon::DOWNLOAD, font: semibold(13.0), ..primary(vec2(13.0, 6.0)) }, None).clicked() {
                        *action = Some(Action::UpdateAll);
                    }
                }
            });
        });

        let search = self.search.trim().to_lowercase();
        let shown: Vec<&Row> = self.rows.iter().filter(|r| self.matches(&r.game, self.filter) && r.game.name.to_lowercase().contains(&search)).collect();
        egui::ScrollArea::vertical().id_salt("library").auto_shrink(false).show(ui, |ui| {
            Frame::new().inner_margin(Margin { left: 32, right: 32, top: 4, bottom: 70 }).show(ui, |ui| {
                const GAP: f32 = 20.0;
                let full = ui.available_width();
                ui.set_width(full);
                if shown.is_empty() {
                    let nothing = match (search.is_empty(), self.busy) {
                        (false, _) => t("Aramana uyan oyun yok."),
                        (true, true) => "",
                        (true, false) => t("Burada oyun yok. \"Oyun ekle\" ile bir oyunun .exe dosyasını seçebilirsin."),
                    };
                    ui.add_space(30.0);
                    text(ui, nothing, FontId::proportional(14.0), MUTED);
                }
                let columns = ((full + GAP) / (150.0 + GAP)).floor().max(1.0);
                let width = (full - GAP * (columns - 1.0)) / columns;
                for line in shown.chunks(columns as usize) {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = GAP;
                        line.iter().for_each(|row| self.game_card(ui, row, width, action));
                    });
                    ui.add_space(GAP - 2.0);
                }
            });
        });
    }

    fn game_card(&self, ui: &mut Ui, row: &Row, width: f32, action: &mut Option<Action>) {
        let game = &row.game;
        let (rect, response) = ui.allocate_exact_size(vec2(width, width * 1.5 + 50.0), Sense::click());
        response.widget_info(|| WidgetInfo::labeled(accesskit::Role::Button, ui.is_enabled(), &game.name));
        if response.clicked() {
            *action = Some(Action::Select(game.exe.clone()));
        }
        if response.gained_focus() {
            response.scroll_to_me(None);
        }
        if !ui.is_rect_visible(rect) {
            return;
        }
        self.wanted.borrow_mut().push(game.exe.clone());
        let is_near = response.hovered() || response.has_focus();
        let glow = ui.ctx().animate_bool_with_time(response.id.with("glow"), is_near, 0.15);
        let art = Rect::from_min_size(rect.min, vec2(width, width * 1.5));
        ui.painter().rect_filled(art, 12, CARD);
        match &row.cover {
            Cover::Ready(Some(texture)) if is_portrait(texture) => cover(ui, texture, art, 1.0 + 0.05 * glow, 12, Color32::WHITE),
            Cover::Ready(Some(texture)) => {
                egui::Image::new(texture).paint_at(ui, Rect::from_center_size(art.center(), Vec2::splat(48.0)));
            }
            Cover::Ready(None) => {
                ui.painter().text(art.center(), egui::Align2::CENTER_CENTER, icon::GAME, FontId::new(38.0, FontFamily::Name("icons".into())), STRONG_LINE);
            }
            Cover::Unloaded | Cover::Loading => {}
        }
        let border = if response.has_focus() { TEXT } else { LINE.lerp_to_gamma(ACCENT, glow) };
        ui.painter().rect_stroke(art, 12, Stroke::new(1.0 + glow, border), StrokeKind::Inside);

        let badge = |center: Pos2, symbol: &str, color: Color32| {
            ui.painter().circle_filled(center, 14.0, Color32::from_black_alpha(0xC8));
            ui.painter().text(center, egui::Align2::CENTER_CENTER, symbol, FontId::new(14.0, FontFamily::Name("icons".into())), color);
        };
        if self.favorites.contains(&core::lower(&game.exe)) {
            badge(art.right_top() + vec2(-22.0, 22.0), icon::STAR_FULL, ACCENT);
        }
        if !game.anti_cheats.is_empty() {
            badge(art.left_top() + vec2(22.0, 22.0), icon::SHIELD, DANGER);
        }

        let (line, color) = match (&game.installed, game.badge()) {
            (Some(_), badge) => (badge, if game.outdated() { AMBER } else { GOOD }),
            (None, badge) if badge.is_empty() => (size_text(game.size), STRONG_LINE.lerp_to_gamma(MUTED, 0.6)),
            (None, badge) => (badge, MUTED),
        };
        let name = one_line(ui, &game.name, semibold(14.0), TEXT, width);
        let line = one_line(ui, &line, FontId::proportional(12.5), color, width);
        let is_cut = name.elided || line.elided;
        ui.painter().galley(art.left_bottom() + vec2(1.0, 8.0), name, TEXT);
        ui.painter().galley(art.left_bottom() + vec2(1.0, 28.0), line, TEXT);
        let mut hover: Vec<String> = Vec::new();
        if is_cut {
            hover.push(game.name.clone());
            hover.push(game.badge());
        }
        if !game.anti_cheats.is_empty() {
            hover.push(tf("Hile koruması var: {0}", &[&game.anti_cheat_names()]));
        }
        hover.retain(|h| !h.is_empty());
        let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
        if !hover.is_empty() {
            response.on_hover_text(hover.join("\n"));
        }
    }

    // ---- One game ----

    pub fn game_page(&self, ui: &mut Ui, game: &Game, action: &mut Option<Action>) {
        self.hero(ui, game, action);
        body(ui, 8, |ui| {
            let tabs = [
                (Tab::Overview, t("Genel")),
                (Tab::OptiScaler, "OptiScaler"),
                (Tab::Libraries, t("DLSS dosyaları")),
                (Tab::Speed, t("Performans")),
                (Tab::Care, t("Çökme ve kayıtlar")),
            ];
            if let Some(tab) = tab_bar(ui, &tabs, self.tab) {
                *action = Some(Action::Tab(tab));
            }
            ui.add_space(20.0);
            match self.tab {
                Tab::Overview => self.overview(ui, game, action),
                Tab::OptiScaler => self.optiscaler_page(ui, game, action),
                Tab::Libraries => self.libraries_page(ui, game, action),
                Tab::Speed => self.speed_page(ui, action),
                Tab::Care => self.care_page(ui, game, action),
            }
        });
    }

    fn hero(&self, ui: &mut Ui, game: &Game, action: &mut Option<Action>) {
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 262.0), Sense::hover());
        let small_cover = self.rows.iter().find(|r| r.game.exe == game.exe).and_then(|r| match &r.cover {
            Cover::Ready(texture) => texture.as_ref(),
            _ => None,
        });
        match (&self.hero, small_cover) {
            (Some(texture), _) => cover(ui, texture, rect, 1.0, 0, Color32::WHITE),
            // No wide picture: the small one, enlarged and dimmed, still sets the mood.
            (None, Some(texture)) if is_portrait(texture) => cover(ui, texture, rect, 1.0, 0, Color32::from_gray(0x70)),
            _ => vertical_gradient(ui, rect, &[(0.0, Color32::from_rgb(0x3A, 0x26, 0x1E)), (1.0, BACKGROUND)]),
        }
        vertical_gradient(ui, rect, &[(0.0, Color32::from_black_alpha(0x50)), (0.35, BACKGROUND.gamma_multiply(0.25)), (0.75, BACKGROUND.gamma_multiply(0.86)), (1.0, BACKGROUND)]);

        let inner = rect.shrink2(vec2(32.0, 16.0));
        let mut top = ui.new_child(UiBuilder::new().id_salt("hero-top").max_rect(inner).layout(Layout::left_to_right(Align::Min)));
        let back = Look { icon: icon::BACK, fill: Color32::from_black_alpha(0x90), border: Color32::from_white_alpha(0x18), ..plain(vec2(13.0, 7.0)) };
        if button(&mut top, t("Oyunların"), t("Geri"), back, None).clicked() {
            *action = Some(Action::Page(Page::Library));
        }

        // From the bottom up: buttons, facts and the name.
        let strip = |bottom: f32, height: f32| Rect::from_x_y_ranges(inner.x_range(), inner.bottom() - bottom - height..=inner.bottom() - bottom);
        let place = |rect: Rect, name: &str| UiBuilder::new().id_salt(name).max_rect(rect).layout(Layout::left_to_right(Align::Center));
        let mut buttons = ui.new_child(place(strip(0.0, 44.0), "hero-buttons"));
        buttons.spacing_mut().item_spacing.x = 10.0;
        self.hero_buttons(&mut buttons, game, action);

        let mut facts = ui.new_child(place(strip(58.0, 26.0), "hero-facts"));
        {
            let ui = &mut facts;
            let mut chip = |tech: &str, found: bool| {
                let opacity = if found { 1.0 } else { 0.5 };
                let frame = Frame::new().fill(Color32::from_black_alpha(0x80)).stroke(Stroke::new(1.0, if found { GOOD.gamma_multiply(0.6) } else { LINE })).corner_radius(7).inner_margin(Margin::symmetric(9, 3));
                let shown = frame.show(ui, |ui| {
                    line(ui, 18.0, |ui| {
                        if found {
                            icon_text(ui, icon::CHECK, 11.0, GOOD);
                            ui.add_space(6.0);
                        }
                        ui.label(RichText::new(tech).font(semibold(12.0)).color(TEXT.gamma_multiply(opacity)));
                    });
                });
                shown.response.on_hover_text(tf(if found { t("{0} dosyası oyunda bulundu") } else { t("{0} dosyası bulunamadı") }, &[tech]));
                ui.add_space(7.0);
            };
            for tech in ["DLSS", "FSR", "XeSS"] {
                chip(tech, game.upscalers.contains(&tech));
            }
            chip("FG", !game.frame_gen.is_empty());
            ui.add_space(8.0);
            ui.label(RichText::new(self.facts(game)).size(13.0).color(TEXT.gamma_multiply(0.8)));
        }
        let mut job = egui::text::LayoutJob::simple(game.name.clone(), semibold(38.0), TEXT, inner.width());
        job.wrap.max_rows = 2;
        let name = ui.painter().layout_job(job);
        let area = Rect::from_min_size(pos2(inner.left(), strip(94.0, 0.0).top() - name.size().y), name.size());
        ui.interact(area, ui.scope_id().with("name"), Sense::hover()).widget_info(|| WidgetInfo::labeled(accesskit::Role::Heading, true, &game.name));
        ui.painter().galley(area.min, name, TEXT);
    }

    /// The most useful step first, in colour; the rest beside it.
    fn hero_buttons(&self, ui: &mut Ui, game: &Game, action: &mut Option<Action>) {
        let padding = vec2(22.0, 11.0);
        let supported = !game.upscalers.is_empty();
        let install = match &game.installed {
            Some(_) if game.outdated() => Some(tf("{0} sürümüne güncelle", &[&package::latest().unwrap_or_default()])),
            Some(_) => None,
            None if supported => Some(t("OptiScaler'ı kur").into()),
            None => Some(t("Yine de kur").into()),
        };
        let install_first = install.is_some() && (supported || game.installed.is_some());
        let mut install_button = |ui: &mut Ui, look: Look| {
            if let Some(label) = &install
                && button(ui, label, label, Look { icon: icon::DOWNLOAD, ..look }, None).clicked()
            {
                *action = Some(Action::Install);
            }
        };
        if install_first {
            install_button(ui, primary(padding));
        }
        let look = if install_first { plain(padding) } else { primary(padding) };
        let play = button(ui, t("Oyunu başlat"), t("Oyunu başlat"), Look { icon: icon::PLAY, ..look }, None).clicked();
        if !install_first {
            install_button(ui, plain(padding));
        }
        if play {
            *action = Some(Action::Play);
        }
        let favorite = self.favorites.contains(&core::lower(&game.exe));
        let (symbol, name, color) = if favorite { (icon::STAR_FULL, t("Favorilerden çıkar"), ACCENT) } else { (icon::STAR, t("Favorilere ekle"), TEXT) };
        if icon_button(ui, symbol, name, color) {
            *action = Some(Action::Favorite);
        }
        let (symbol, name) = if self.is_hidden(game) { (icon::VIEW, t("Gizlemeyi kaldır")) } else { (icon::HIDE, t("Gizle")) };
        if icon_button(ui, symbol, name, TEXT) {
            *action = Some(Action::Hide);
        }
        if icon_button(ui, icon::FOLDER, t("Klasörü aç"), TEXT) {
            *action = Some(Action::OpenFolder);
        }
    }

    /// Store, size and when it was last played.
    fn facts(&self, game: &Game) -> String {
        let facts = [Some(game.store.to_string()), Some(size_text(game.size)), game.last_played.map(played_text)];
        facts.into_iter().flatten().filter(|f| !f.is_empty()).collect::<Vec<_>>().join("  ·  ")
    }

    fn warnings(&self, ui: &mut Ui, game: &Game) {
        if !game.anti_cheats.is_empty() {
            let why = t("OptiScaler ile online oynarsan hesabın banlanabilir. Yalnızca çevrimdışı ve hile koruması kapalıyken kullan.");
            warning(ui, &tf("Hile koruması var: {0}", &[&game.anti_cheat_names()]), 18.0, why, DANGER);
        }
        if game.upscalers.is_empty() {
            let why = t("OptiScaler büyük ihtimalle çalışmaz. Kurmadan önce oyunun grafik ayarlarına bak: bu seçeneklerden biri yoksa kurma.");
            warning(ui, t("Bu oyunda DLSS, FSR ya da XeSS bulunamadı"), 20.0, why, AMBER);
        } else if game.frame_gen.is_empty() {
            let why = t("Görüntü ölçekleme çalışabilir. FG için tek yol OptiScaler menüsündeki OptiFG; deneysel ve yalnızca DirectX 12 oyunlarında var.");
            warning(ui, t("Kare üretimi (FG) bulunamadı"), 16.0, why, AMBER);
        }
    }

    fn overview(&self, ui: &mut Ui, game: &Game, action: &mut Option<Action>) {
        self.warnings(ui, game);
        let details = &self.details;
        let (color, optiscaler) = match &game.installed {
            Some(i) if game.outdated() => (AMBER, tf("{0} kurulu, {1} çıktı. Güncellerken ayarların korunur.", &[&i.version, &package::latest().unwrap_or_default()])),
            Some(i) => (GOOD, tf("{0} kurulu. Oyunda {1} tuşuyla menüyü aç.", &[&i.version, &win::key_name(i.menu_key())])),
            None if game.upscalers.is_empty() => (MUTED, t("Kurulu değil.").into()),
            None => (ACCENT, t("Kurulu değil, bu oyuna kurulabilir.").into()),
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
            None => (MUTED, t("Raporlara bakılıyor…").to_string()),
            Some(Err(e)) => (MUTED, e.clone()),
            Some(Ok(list)) => match list.first() {
                None => (GOOD, t("Son 30 günde çökme yok.").into()),
                Some(crash) => (DANGER, tf("Son çökme {0}: {1}", &[&win::local_text(crash.time), crash::explain(crash, dll).0])),
            },
        };
        let saves = match details.backups.first() {
            Some(backup) => tf("Son yedek: {0}", &[backup]),
            None => t("Henüz yedek yok.").into(),
        };
        let (shield, anti_cheat) = match (game.anti_cheats.is_empty(), &self.anti_cheat_list) {
            (false, _) => (DANGER, game.anti_cheat_names()),
            (true, Some(_)) => (GOOD, t("Bulunamadı. Her koruma tespit edilemez, online oynarken dikkatli ol.").into()),
            (true, None) => (MUTED, t("Oyun dosyalarında yok. Çevrimiçi liste alınamadı.").into()),
        };
        let list = [
            Tile { icon: icon::SLIDERS, color, title: "OptiScaler", text: optiscaler, opens: true },
            Tile { icon: icon::PICTURE, color: ACCENT, title: t("DLSS dosyaları"), text: files, opens: true },
            Tile { icon: icon::SPEED, color: ACCENT, title: t("Performans"), text: speed, opens: true },
            Tile { icon: icon::REPAIR, color: crash_color, title: t("Çökmeler"), text: crashes, opens: true },
            Tile { icon: icon::SAVE, color: ACCENT, title: t("Oyun kayıtları"), text: saves, opens: true },
            Tile { icon: icon::SHIELD, color: shield, title: t("Hile koruması"), text: anti_cheat, opens: false },
        ];
        let columns = if ui.available_width() > 860.0 { 3 } else { 2 };
        if let Some(i) = tiles(ui, columns, 98.0, &list) {
            *action = Some(Action::Tab([Tab::OptiScaler, Tab::Libraries, Tab::Speed, Tab::Care, Tab::Care, Tab::Overview][i]));
        }
    }

    // ---- OptiScaler ----

    fn optiscaler_page(&self, ui: &mut Ui, game: &Game, action: &mut Option<Action>) {
        if let Some(installed) = &game.installed {
            self.settings(ui, &installed.settings, action);
            card(ui, t("Kurulum"), |ui| {
                note(ui, t("Kaldırınca oyunun orijinal dosyaları geri yüklenir."));
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if small_button(ui, icon::REFRESH, t("Yeniden kur")) {
                        *action = Some(Action::Install);
                    }
                    ui.add_space(8.0);
                    let look = Look { text: DANGER, ..plain(vec2(15.0, 8.0)) };
                    if button(ui, t("Kaldır"), t("Kaldır"), look, None).clicked() {
                        *action = Some(Action::Remove);
                    }
                });
            });
        } else {
            self.warnings(ui, game);
            card(ui, t("OptiScaler ne yapar?"), |ui| {
                note(ui, t("Oyunun DLSS, FSR ya da XeSS seçeneğini istediğin teknolojiyle değiştirir. Örneğin DLSS'i olmayan bir ekran kartında DLSS'li oyunu FSR ile açar. Kurunca ayarları burada çıkar."));
            });
        }
        let occupied: Vec<&str> = self.details.occupied.iter().map(|(name, _)| *name).collect();
        if let (Some((name, owner)), None) = (self.details.occupied.first(), &game.installed) {
            let owner = if owner.is_empty() { t("oyunun ya da başka bir modun") } else { owner };
            let free = installer::DLL_NAMES.iter().find(|n| !occupied.contains(n)).copied().unwrap_or_default();
            let why = tf("Sahibi: {0}. OptiScaler'ı {1} adıyla kurarsan ikisi birlikte çalışabilir. Adı \"Gelişmiş\" altında seç.", &[owner, free]);
            warning(ui, &tf("{0} dosyası zaten var", &[name]), 16.0, &why, AMBER);
        }
        self.advanced(ui, game, action);
    }

    fn settings(&self, ui: &mut Ui, values: &core::ini::Values, action: &mut Option<Action>) {
        let presets: Vec<Tile> = [icon::PICTURE, icon::SLIDERS, icon::SPEED].iter().zip(&PRESETS).map(|(icon, p)| Tile { icon, color: ACCENT, title: t(p.label), text: t(p.help).into(), opens: true }).collect();
        text(ui, t("Hazır ayarlar"), semibold(15.5), TEXT);
        ui.add_space(10.0);
        if let Some(preset) = tiles(ui, 3, 104.0, &presets) {
            *action = Some(Action::Preset(preset));
        }
        ui.add_space(14.0);
        card(ui, t("Ayarlar"), |ui| {
            note(ui, t("Hemen kaydedilir. Oyun açıksa yeniden başlatınca geçerli olur."));
            ui.add_space(4.0);
            for setting in &SETTINGS {
                let current = setting.current(values);
                let shown = current.map_or_else(|| tf("Özel: {0}", &[&setting.values(values).join(", ")]), |c| t(setting.choices[c].0).into());
                let options: Vec<String> = setting.choices.iter().map(|c| t(c.0).into()).collect();
                if let Some(chosen) = choice_row(ui, t(setting.label), t(setting.help), &shown, &options, current) {
                    *action = Some(Action::Choose(setting, chosen));
                }
            }
            ui.add_space(16.0);
            ui.horizontal(|ui| {
                if small_button(ui, icon::REFRESH, t("Varsayılana dön")) {
                    *action = Some(Action::ResetSettings);
                }
                ui.add_space(8.0);
                if self.other_installed().next().is_some() && small_button(ui, icon::COPY, t("Diğer oyunlara uygula")) {
                    *action = Some(Action::CopySettings);
                }
            });
        });
    }

    /// Things most people never need stay folded away.
    fn advanced(&self, ui: &mut Ui, game: &Game, action: &mut Option<Action>) {
        let symbol = if self.advanced { icon::CHEVRON_DOWN } else { icon::CHEVRON };
        let look = Look { icon: symbol, fill: Color32::TRANSPARENT, border: Color32::TRANSPARENT, text: MUTED, font: semibold(14.0), ..plain(vec2(6.0, 8.0)) };
        if button(ui, t("Gelişmiş"), t("Gelişmiş"), look, None).clicked() {
            *action = Some(Action::Advanced);
        }
        ui.add_space(8.0);
        if !self.advanced {
            return;
        }
        card(ui, t("Yükleme adı"), |ui| {
            note(ui, t("OptiScaler, oyunun zaten yüklediği bir Windows dosyasının adını alarak çalışır. Menü oyunda açılmıyorsa başka bir ad dene."));
            ui.add_space(12.0);
            ui.scope(|ui| {
                ui.spacing_mut().item_spacing = Vec2::splat(8.0);
                ui.horizontal_wrapped(|ui| {
                    for (i, name) in installer::DLL_NAMES.iter().enumerate() {
                        if pill(ui, name, name, i == self.dll) {
                            *action = Some(Action::Dll(i));
                        }
                    }
                });
            });
            ui.add_space(12.0);
            text(ui, t(DLL_HELP[self.dll]), FontId::proportional(13.5), TEXT);
        });
        if let Some(installed) = &game.installed {
            card(ui, t("Ayarları paylaş"), |ui| {
                note(ui, t("Kodu bir arkadaşına gönder ya da ondan gelen kodu yapıştır. Kod yalnızca yukarıdaki ayarları içerir."));
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if small_button(ui, icon::COPY, t("Kodumu kopyala")) {
                        *action = Some(Action::CopyCode(settings::to_code(&installed.settings)));
                    }
                    ui.add_space(8.0);
                    let mut code = self.code.clone();
                    let edit = egui::TextEdit::singleline(&mut code).hint_text(RichText::new("OPTI1-…").color(MUTED)).desired_width(190.0).char_limit(40);
                    if ui.add(edit.margin(Margin::symmetric(10, 8)).background_color(SURFACE)).accessible_name(t("Gelen kod")).changed() {
                        *action = Some(Action::Code(code));
                    }
                    ui.add_space(8.0);
                    if !self.code.trim().is_empty() && small_button(ui, icon::CHECK, t("Uygula")) {
                        *action = Some(Action::ApplyCode);
                    }
                });
            });
        }
        card(ui, t("Oyun dosyası"), |ui| {
            row(ui, &game.exe.to_string_lossy(), "", 130.0, |ui| {
                ui.add_enabled_ui(game.installed.is_none(), |ui| {
                    if small_button(ui, "", t("Değiştir")) {
                        *action = Some(Action::ChangeExe);
                    }
                });
            });
        });
    }

    // ---- The other tabs ----

    fn libraries_page(&self, ui: &mut Ui, game: &Game, action: &mut Option<Action>) {
        card(ui, t("Oyunun DLSS, FSR ve XeSS dosyaları"), |ui| {
            if self.details.libraries.is_empty() {
                note(ui, t("Bu oyunda güncellenebilecek bir dosya yok."));
                return;
            }
            note(ui, t("Yeni sürümler genellikle daha net görüntü verir. NVIDIA, AMD ve Intel'in resmî GitHub sayfalarından indirilir, onların lisansları geçerlidir. Oyunun dosyaları yedeklenir."));
            ui.add_space(8.0);
            for library in &self.details.libraries {
                let version = library.version.map(libraries::version_text).unwrap_or_default();
                let path = library.path.strip_prefix(&game.root).unwrap_or(&library.path);
                let (state, color) = if library.replaced { (t("güncellendi, yedeği var"), GOOD) } else { (t("oyunun kendi dosyası"), MUTED) };
                row(ui, format!("{}  {version}", library.label).trim(), &path.to_string_lossy(), 200.0, |ui| {
                    ui.label(RichText::new(state).size(13.0).color(color));
                });
            }
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                let label = t("En yeni sürüme güncelle");
                if button(ui, label, label, Look { icon: icon::DOWNLOAD, ..primary(vec2(16.0, 9.0)) }, None).clicked() {
                    *action = Some(Action::UpdateLibraries);
                }
                ui.add_space(8.0);
                if self.details.libraries.iter().any(|l| l.replaced) && small_button(ui, icon::REFRESH, t("Oyunun dosyalarını geri yükle")) {
                    *action = Some(Action::RestoreLibraries);
                }
            });
        });
    }

    fn speed_page(&self, ui: &mut Ui, action: &mut Option<Action>) {
        card(ui, t("FPS ölçümü"), |ui| {
            note(ui, t("Oyunu aç, \"Ölçümü başlat\"a bas ve hemen oyuna dön. 5 saniye sonra başlar, 1 dakika ölçer. Sonuçları karşılaştırmak için hep aynı yerde ölç. Intel'in PresentMon aracını kullanır, Windows bu yüzden yönetici izni ister."));
            ui.add_space(12.0);
            let label = t("Ölçümü başlat");
            if button(ui, label, label, Look { icon: icon::SPEED, ..primary(vec2(16.0, 9.0)) }, None).clicked() {
                *action = Some(Action::Measure);
            }
            let list = &self.details.measurements;
            let best = list.iter().take(8).map(|m| m.average).fold(1.0, f64::max);
            for (i, m) in list.iter().take(8).enumerate() {
                ui.add_space(16.0);
                let mut line = tf("Ortalama {0} FPS  ·  %1 düşük {1}", &[&format!("{:.0}", m.average), &format!("{:.0}", m.low)]);
                if let Some(older) = list.get(i + 1) {
                    line += &format!("  ·  {}", tf("öncekine göre {0}", &[&play::change(older.average, m.average)]));
                }
                text(ui, &line, semibold(14.5), TEXT);
                ui.add_space(5.0);
                let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), 8.0), Sense::hover());
                let part = |value: f64| bar.with_max_x(bar.left() + bar.width() * (value / best) as f32);
                ui.painter().rect_filled(bar, 4, SURFACE);
                ui.painter().rect_filled(part(m.average), 4, ACCENT.gamma_multiply(if i == 0 { 0.55 } else { 0.3 }));
                ui.painter().rect_filled(part(m.low.min(m.average)), 4, ACCENT.gamma_multiply(if i == 0 { 1.0 } else { 0.55 }));
                ui.add_space(4.0);
                note(ui, &format!("{}  ·  {}", m.time, code_text(&m.code)));
            }
        });
        card(ui, t("Oyun açıkken"), |ui| {
            note(ui, t("Oyunu buradaki \"Oyunu başlat\" düğmesiyle açınca uygulanır, oyun kapanınca eski hâline döner."));
            let profile = self.details.profile;
            let switch = [t("Değiştirme"), t("Aç")].map(String::from);
            let power = usize::from(profile.power);
            if let Some(chosen) = choice_row(ui, t("Yüksek performans güç planı"), t("İşlemcinin yavaşlamasını önler. Dizüstünde pili daha hızlı bitirir."), &switch[power], &switch, Some(power)) {
                *action = Some(Action::Profile(Profile { power: chosen == 1, ..profile }));
            }
            let hdr = usize::from(profile.hdr);
            if let Some(chosen) = choice_row(ui, "HDR", t("Yalnızca HDR destekleyen monitörlerde çalışır."), &switch[hdr], &switch, Some(hdr)) {
                *action = Some(Action::Profile(Profile { hdr: chosen == 1, ..profile }));
            }
            let rates: Vec<u32> = [0].into_iter().chain(self.rates.iter().rev().copied()).collect();
            let rate_text = |rate: u32| if rate == 0 { t("Değiştirme").to_string() } else { format!("{rate} Hz") };
            let options: Vec<String> = rates.iter().map(|r| rate_text(*r)).collect();
            let current = rates.iter().position(|r| *r == profile.rate);
            if let Some(chosen) = choice_row(ui, t("Ekran yenileme hızı"), t("Ana monitörün hızı."), &rate_text(profile.rate), &options, current) {
                *action = Some(Action::Profile(Profile { rate: rates[chosen], ..profile }));
            }
        });
        card(ui, t("Ekran kartı"), |ui| {
            let options = [t("Windows karar versin"), t("Güç tasarruflu kart"), t("Güçlü kart")].map(String::from);
            let gpu = self.details.gpu;
            let help = t("İki ekran kartlı bilgisayarlarda oyunun hangisini kullanacağını belirler. Windows'un kendi ayarıdır.");
            if let Some(chosen) = choice_row(ui, t("Bu oyunun kartı"), help, &options[gpu], &options, Some(gpu)) {
                *action = Some(Action::Gpu(chosen));
            }
        });
    }

    fn care_page(&self, ui: &mut Ui, game: &Game, action: &mut Option<Action>) {
        card(ui, t("Çökmeler"), |ui| {
            note(ui, t("Oyun seçilince ve kapanınca son 30 günün raporlarına kendiliğinden bakılır: Windows kayıtları, Unreal ve Unity raporları. Nedenler tahmindir."));
            ui.add_space(12.0);
            let crashes = match &self.details.crashes {
                None => return note(ui, t("Raporlara bakılıyor…")),
                Some(Err(e)) => return note(ui, e),
                Some(Ok(crashes)) if crashes.is_empty() => {
                    line(ui, 20.0, |ui| {
                        icon_text(ui, icon::CHECK, 15.0, GOOD);
                        ui.add_space(10.0);
                        text(ui, t("Bu oyun için çökme raporu yok."), FontId::proportional(14.0), TEXT);
                    });
                    return;
                }
                Some(Ok(crashes)) => crashes,
            };
            let dll = game.installed.as_ref().map(|i| i.dll.as_str());
            for (i, crash) in crashes.iter().take(5).enumerate() {
                let (what, advice) = crash::explain(crash, dll);
                let time = win::local_text(crash.time);
                if i == 0 {
                    warning(ui, what, 17.0, advice, DANGER);
                    note(ui, &format!("{time}  ·  {}", crash::evidence(crash)));
                } else {
                    ui.add_space(12.0);
                    text(ui, what, semibold(14.0), TEXT);
                    note(ui, &format!("{time}  ·  {}", crash::evidence(crash)));
                }
            }
            if crashes.len() > 1 {
                let newest = crash::explain(&crashes[0], dll).0;
                let same = crashes.iter().filter(|c| crash::explain(c, dll).0 == newest).count();
                ui.add_space(14.0);
                note(ui, &tf("{0} çökme bulundu, {1} tanesi sonuncuyla aynı türden.", &[&crashes.len().to_string(), &same.to_string()]));
            }
            if dll.is_some() {
                ui.add_space(14.0);
                note(ui, t("Emin olmak için OptiScaler'ı kaldırıp oyunun aynı yerinde tekrar dene."));
            }
        });
        card(ui, t("Oyun kayıtları"), |ui| {
            note(ui, t("Kayıtları Belgeler\\OptiApp Saves klasörüne kopyalar. Kayıtların yeri PCGamingWiki verisini kullanan Ludusavi listesinden bulunur."));
            ui.add_space(4.0);
            for backup in self.details.backups.iter().take(5) {
                row(ui, backup, "", 140.0, |ui| {
                    if button(ui, t("Geri yükle"), &tf("Geri yükle: {0}", &[backup]), plain(vec2(13.0, 7.0)), None).clicked() {
                        *action = Some(Action::RestoreSaves(backup.clone()));
                    }
                });
            }
            ui.add_space(10.0);
            if small_button(ui, icon::SAVE, t("Kayıtları şimdi yedekle")) {
                *action = Some(Action::BackUpSaves);
            }
        });
    }

    // ---- The PC and the app ----

    pub fn system_page(&self, ui: &mut Ui, action: &mut Option<Action>) {
        body(ui, 24, |ui| {
            let (problems, fine): (Vec<_>, Vec<_>) = self.checks.iter().partition(|c| c.level == Level::Problem);
            let summary = match (self.checks.is_empty(), problems.len()) {
                (true, _) => String::new(),
                (_, 0) => t("Düzeltilecek bir şey bulunmadı.").into(),
                (_, n) => tf("{0} şey oyunlarını etkileyebilir.", &[&n.to_string()]),
            };
            title(ui, t("Bilgisayarın"), &summary);
            ui.add_space(18.0);
            if self.checks.is_empty() {
                return;
            }
            if !problems.is_empty() {
                card(ui, t("Bakmaya değer"), |ui| {
                    for check in &problems {
                        row(ui, &check.title, &check.text, 190.0, |ui| {
                            if let Some((label, address)) = check.link
                                && small_button(ui, "", t(label))
                            {
                                *action = Some(Action::OpenAddress(address));
                            }
                        });
                    }
                });
            }
            let good: Vec<Tile> = fine.iter().map(|c| Tile { icon: if c.level == Level::Good { icon::CHECK } else { icon::INFO }, color: if c.level == Level::Good { GOOD } else { MUTED }, title: &c.title, text: c.text.clone(), opens: false }).collect();
            tiles(ui, 2, 82.0, &good);
            ui.add_space(14.0);
            card(ui, "", |ui| {
                let help = tf("{0} yer kaplıyor. Sürücü güncellemesinden sonra başlayan takılmalarda temizle. Oyunların ilk açılışı bir kez yavaşlar.", &[&size_text(self.shader_cache)]);
                row(ui, t("Shader önbelleği"), &help, 190.0, |ui| {
                    if small_button(ui, "", t("Önbelleği temizle")) {
                        *action = Some(Action::CleanShaders);
                    }
                });
            });
        });
    }

    pub fn settings_page(&self, ui: &mut Ui, action: &mut Option<Action>) {
        body(ui, 24, |ui| {
            title(ui, t("Ayarlar"), t("Bütün oyunlar için geçerli."));
            ui.add_space(18.0);
            if let Some(version) = &self.new_app {
                let label = tf("OptiApp {0} çıktı, indir", &[version]);
                if button(ui, &label, &label, Look { icon: icon::DOWNLOAD, ..primary(vec2(18.0, 10.0)) }, None).clicked() {
                    *action = Some(Action::OpenAddress("https://github.com/neffiss/OptiApp/releases/latest"));
                }
                ui.add_space(16.0);
            }
            card(ui, "", |ui| {
                row(ui, t("Dil"), "", 200.0, |ui| {
                    let english = ENGLISH.load(Ordering::Relaxed);
                    for (name, is_english) in [("English", true), ("Türkçe", false)] {
                        if pill(ui, name, name, english == is_english) {
                            *action = Some(Action::English(is_english));
                        }
                        ui.add_space(8.0);
                    }
                });
                row(ui, t("Menü tuşu"), t("Oyunda OptiScaler menüsünü açan tuş. Kurulu olan bütün oyunlarda değişir."), 200.0, |ui| {
                    let choosing = CHOOSING_KEY.load(Ordering::Relaxed);
                    let label = if choosing { t("Bir tuşa bas…").into() } else { tf("{0} (değiştir)", &[&win::key_name(self.menu_key)]) };
                    let border = if choosing { ACCENT } else { LINE };
                    let response = button(ui, &label, &label, Look { border, ..plain(vec2(15.0, 8.0)) }, None);
                    let window_left = ui.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::WindowFocused(false))));
                    if choosing && (response.clicked_elsewhere() || window_left) {
                        *action = Some(Action::ChooseKey(false));
                    } else if response.clicked() {
                        *action = Some(Action::ChooseKey(true));
                    }
                });
                let options = [t("Kapansın"), t("Saatin yanında kalsın")].map(String::from);
                let current = usize::from(self.stay_in_tray);
                if let Some(chosen) = choice_row(ui, t("Pencereyi kapatınca"), t("Saatin yanındaki simgeye sağ tıklayıp oyunlarını başlatabilirsin."), &options[current], &options, Some(current)) {
                    *action = Some(Action::StayInTray(chosen == 1));
                }
            });
            card(ui, &format!("OptiApp {}", env!("CARGO_PKG_VERSION")), |ui| {
                let latest = match package::latest() {
                    Some(latest) => tf("Son OptiScaler sürümü: {0}", &[&latest]),
                    None if self.version_check_failed => t("Yeni sürüm kontrol edilemedi").into(),
                    None => String::new(),
                };
                row(ui, t("Resmî olmayan OptiScaler yöneticisi"), &latest, 200.0, |ui| {
                    if small_button(ui, "", t("GitHub sayfası")) {
                        *action = Some(Action::OpenAddress("https://github.com/neffiss/OptiApp"));
                    }
                });
            });
        });
    }
}

//! The parts of the window below a game's name, and the page about the PC.
use super::*;
use crate::settings::PRESETS;
use crate::system::{Level, size_text};

#[derive(Clone, Copy, PartialEq)]
pub enum Tab {
    OptiScaler,
    Libraries,
    Play,
    Care,
    Fps,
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

fn note(ui: &mut Ui, content: &str) {
    text(ui, content, FontId::proportional(13.0), MUTED);
}

fn small_button(ui: &mut Ui, label: &str) -> bool {
    button(ui, label, label, plain(vec2(16.0, 8.0)), None).clicked()
}

/// A label with its explanation on the left and a drop-down list on the right. Returns a newly chosen entry.
fn choice_row(ui: &mut Ui, label: &str, help: &str, shown: &str, options: &[String], current: Option<usize>) -> Option<usize> {
    const CONTROL: f32 = 230.0;
    ui.add_space(10.0);
    let full = ui.available_rect_before_wrap();
    let texts = ui.vertical(|ui| {
        ui.set_max_width(full.width() - CONTROL - 24.0);
        text(ui, label, FontId::proportional(14.0), TEXT);
        ui.add_space(2.0);
        text(ui, help, FontId::proportional(12.0), MUTED);
    });
    let area = Rect::from_x_y_ranges(full.x_range(), texts.response.rect.y_range());
    ui.expand_to_include_rect(area);
    let mut side = ui.new_child(UiBuilder::new().id_salt(label).max_rect(area).layout(Layout::right_to_left(Align::Center)));
    side.spacing_mut().button_padding = vec2(12.0, 7.0);
    let mut chosen = None;
    let combo = egui::ComboBox::from_id_salt("choice").width(CONTROL).selected_text(shown).truncate();
    let combo = combo.show_ui(&mut side, |ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
        for (i, option) in options.iter().enumerate() {
            if ui.selectable_label(current == Some(i), option).clicked() && current != Some(i) {
                chosen = Some(i);
            }
        }
    });
    combo.response.accessible_name(label);
    chosen
}

/// "DLSS · Kalite (1.5x)": the settings that are not on their default.
fn code_text(code: &str) -> String {
    let Some(choices) = settings::from_code(code) else { return t("OptiScaler kurulu değildi").into() };
    let changed = SETTINGS.iter().zip(choices).filter_map(|(s, c)| s.choices.get(c.filter(|c| *c > 0)?).map(|c| format!("{}: {}", t(s.label), t(c.0))));
    let text = changed.collect::<Vec<_>>().join(" · ");
    if text.is_empty() { t("Varsayılan ayarlar").into() } else { text }
}

/// "3 gün önce oynandı"
fn played_text(last: u64) -> String {
    match system::now().saturating_sub(last) / 86400 {
        0 => t("Son 24 saatte oynandı").into(),
        days => tf("{0} gün önce oynandı", &[&days.to_string()]),
    }
}

impl App {
    /// Store, size and when it was last played.
    pub fn facts(&self, game: &Game) -> String {
        let played = game.last_played.map(played_text);
        let facts = [Some(game.store.to_string()), Some(size_text(game.size)), played];
        facts.into_iter().flatten().filter(|f| !f.is_empty()).collect::<Vec<_>>().join("  ·  ")
    }

    /// A crash of the last day, shown on every tab.
    pub fn crash_notice(&self, ui: &mut Ui, game: &Game, colors: [Color32; 4]) {
        let Some(Ok(crashes)) = &self.details.crashes else { return };
        let Some(crash) = crashes.first().filter(|c| c.time + 86400 > system::now()) else { return };
        let (what, advice) = crash::explain(crash, game.installed.as_ref().map(|i| i.dll.as_str()));
        warning(ui, &tf("Oyun çöktü: {0}", &[what]), 17.0, advice, 0.0, colors);
    }

    pub fn tabs(&self, ui: &mut Ui, game: &Game, action: &mut Option<Action>) {
        ui.add_space(18.0);
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(8.0);
            ui.horizontal_wrapped(|ui| {
                let tabs = [
                    (Tab::OptiScaler, "OptiScaler"),
                    (Tab::Libraries, "DLSS / FSR / XeSS"),
                    (Tab::Play, t("Başlatma")),
                    (Tab::Care, t("Çökme ve kayıtlar")),
                    (Tab::Fps, t("FPS ölçümü")),
                ];
                for (tab, label) in tabs {
                    if pill(ui, label, label, self.tab == tab, 14.0, vec2(14.0, 8.0)) {
                        *action = Some(Action::Tab(tab));
                    }
                }
            });
        });
        match self.tab {
            Tab::OptiScaler => self.optiscaler_page(ui, game, action),
            Tab::Libraries => self.libraries_page(ui, game, action),
            Tab::Play => self.play_page(ui, action),
            Tab::Care => self.care_page(ui, game, action),
            Tab::Fps => self.fps_page(ui, action),
        }
    }

    pub fn settings(&self, ui: &mut Ui, values: &core::ini::Values, action: &mut Option<Action>) {
        card(ui, t("OptiScaler ayarları"), |ui| {
            note(ui, t("Bu oyunun ayarları. Hemen kaydedilir, oyun açıksa yeniden başlatınca geçerli olur."));
            ui.add_space(12.0);
            ui.scope(|ui| {
                ui.spacing_mut().item_spacing = Vec2::splat(8.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(t("Hazır ayarlar:")).size(13.0).color(MUTED));
                    for (i, preset) in PRESETS.iter().enumerate() {
                        let response = button(ui, t(preset.label), t(preset.label), plain(vec2(14.0, 6.0)), None);
                        if response.on_hover_text(t(preset.help)).clicked() {
                            *action = Some(Action::Preset(i));
                        }
                    }
                });
            });
            ui.add_space(6.0);
            for setting in &SETTINGS {
                let current = setting.current(values);
                let shown = current.map_or_else(|| tf("Özel: {0}", &[&setting.values(values).join(", ")]), |c| t(setting.choices[c].0).into());
                let options: Vec<String> = setting.choices.iter().map(|c| t(c.0).into()).collect();
                if let Some(chosen) = choice_row(ui, t(setting.label), t(setting.help), &shown, &options, current) {
                    *action = Some(Action::Choose(setting, chosen));
                }
            }
            ui.add_space(18.0);
            ui.horizontal(|ui| {
                if small_button(ui, t("Varsayılana dön")) {
                    *action = Some(Action::ResetSettings);
                }
                ui.add_space(8.0);
                if self.other_installed().next().is_some() && small_button(ui, t("Diğer oyunlara uygula")) {
                    *action = Some(Action::CopySettings);
                }
            });
        });
        card(ui, t("Ayarları paylaş"), |ui| {
            note(ui, t("Kodu bir arkadaşına gönder ya da ondan gelen kodu yapıştır. Kod yalnızca yukarıdaki ayarları içerir."));
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                if small_button(ui, t("Kodumu kopyala")) {
                    *action = Some(Action::CopyCode(settings::to_code(values)));
                }
                ui.add_space(8.0);
                let mut code = self.code.clone();
                let edit = egui::TextEdit::singleline(&mut code).hint_text(RichText::new("OPTI1-…").color(MUTED)).desired_width(190.0).char_limit(40);
                if ui.add(edit.margin(Margin::symmetric(10, 8)).background_color(SURFACE)).accessible_name(t("Gelen kod")).changed() {
                    *action = Some(Action::Code(code));
                }
                ui.add_space(8.0);
                if !self.code.trim().is_empty() && small_button(ui, t("Uygula")) {
                    *action = Some(Action::ApplyCode);
                }
            });
        });
    }

    fn libraries_page(&self, ui: &mut Ui, game: &Game, action: &mut Option<Action>) {
        card(ui, t("Oyunun DLSS, FSR ve XeSS dosyaları"), |ui| {
            if self.details.libraries.is_empty() {
                note(ui, t("Bu oyunda güncellenebilecek bir dosya yok."));
                return;
            }
            note(ui, t("Yeni sürümler genellikle daha net görüntü verir. NVIDIA, AMD ve Intel'in resmî GitHub sayfalarından indirilir, onların lisansları geçerlidir. Oyunun dosyaları yedeklenir."));
            ui.add_space(12.0);
            for library in &self.details.libraries {
                let version = library.version.map(libraries::version_text).unwrap_or_default();
                let state = if library.replaced { t("güncellendi, yedeği var") } else { t("oyunun kendi dosyası") };
                text(ui, &format!("{} {version}  ·  {state}", library.label), FontId::proportional(14.0), TEXT);
                let path = library.path.strip_prefix(&game.root).unwrap_or(&library.path);
                text(ui, &path.to_string_lossy(), FontId::proportional(12.0), MUTED);
                ui.add_space(8.0);
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let label = t("En yeni sürüme güncelle");
                if button(ui, label, label, primary(vec2(16.0, 8.0)), None).clicked() {
                    *action = Some(Action::UpdateLibraries);
                }
                ui.add_space(8.0);
                if self.details.libraries.iter().any(|l| l.replaced) && small_button(ui, t("Oyunun dosyalarını geri yükle")) {
                    *action = Some(Action::RestoreLibraries);
                }
            });
        });
    }

    fn play_page(&self, ui: &mut Ui, action: &mut Option<Action>) {
        card(ui, t("Ekran kartı"), |ui| {
            note(ui, t("İki ekran kartlı bilgisayarlarda oyunun hangisini kullanacağını belirler. Windows'un kendi ayarıdır."));
            let options = [t("Windows karar versin"), t("Güç tasarruflu kart"), t("Güçlü kart")].map(String::from);
            let gpu = self.details.gpu;
            if let Some(chosen) = choice_row(ui, t("Bu oyunun kartı"), t("Oyun açıksa yeniden başlatınca geçerli olur."), &options[gpu], &options, Some(gpu)) {
                *action = Some(Action::Gpu(chosen));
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
    }

    fn care_page(&self, ui: &mut Ui, game: &Game, action: &mut Option<Action>) {
        card(ui, t("Çökmeler"), |ui| {
            note(ui, t("Oyun seçilince ve kapanınca son 30 günün raporlarına kendiliğinden bakılır: Windows kayıtları, Unreal ve Unity raporları. Nedenler tahmindir."));
            ui.add_space(12.0);
            let crashes = match &self.details.crashes {
                None => return note(ui, t("Raporlara bakılıyor…")),
                Some(Err(e)) => return note(ui, e),
                Some(Ok(crashes)) if crashes.is_empty() => return note(ui, t("Bu oyun için çökme raporu yok.")),
                Some(Ok(crashes)) => crashes,
            };
            let dll = game.installed.as_ref().map(|i| i.dll.as_str());
            let newest = crash::explain(&crashes[0], dll).0;
            let same = crashes.iter().filter(|c| crash::explain(c, dll).0 == newest).count();
            if crashes.len() > 1 {
                text(ui, &tf("{0} çökme bulundu, {1} tanesi sonuncuyla aynı türden.", &[&crashes.len().to_string(), &same.to_string()]), FontId::proportional(14.0), TEXT);
            }
            for crash in crashes.iter().take(5) {
                let (what, advice) = crash::explain(crash, dll);
                ui.add_space(14.0);
                text(ui, &format!("{}  ·  {what}", win::local_text(crash.time)), semibold(15.0), TEXT);
                text(ui, advice, FontId::proportional(14.0), TEXT);
                note(ui, &crash::evidence(crash));
            }
            if dll.is_some() {
                ui.add_space(14.0);
                note(ui, t("Emin olmak için OptiScaler'ı kaldırıp oyunun aynı yerinde tekrar dene."));
            }
        });
        card(ui, t("Oyun kayıtları"), |ui| {
            note(ui, t("Kayıtları Belgeler\\OptiApp Saves klasörüne kopyalar. Kayıtların yeri PCGamingWiki verisini kullanan Ludusavi listesinden bulunur."));
            ui.add_space(12.0);
            for backup in self.details.backups.iter().take(5) {
                ui.horizontal(|ui| {
                    if small_button_named(ui, t("Geri yükle"), &tf("Geri yükle: {0}", &[backup])) {
                        *action = Some(Action::RestoreSaves(backup.clone()));
                    }
                    ui.add_space(12.0);
                    text(ui, backup, FontId::proportional(14.0), TEXT);
                });
                ui.add_space(8.0);
            }
            if small_button(ui, t("Kayıtları şimdi yedekle")) {
                *action = Some(Action::BackUpSaves);
            }
        });
    }

    fn fps_page(&self, ui: &mut Ui, action: &mut Option<Action>) {
        card(ui, t("FPS ölçümü"), |ui| {
            let help = "Oyunu aç, \"Ölçümü başlat\"a bas ve hemen oyuna dön. 5 saniye sonra başlar, 1 dakika ölçer. Sonuçları karşılaştırmak için hep aynı yerde ölç. Intel'in PresentMon aracını kullanır, Windows bu yüzden yönetici izni ister.";
            note(ui, t(help));
            ui.add_space(12.0);
            let label = t("Ölçümü başlat");
            if button(ui, label, label, primary(vec2(16.0, 8.0)), None).clicked() {
                *action = Some(Action::Measure);
            }
            let list = &self.details.measurements;
            for (i, m) in list.iter().take(10).enumerate() {
                ui.add_space(14.0);
                let mut line = tf("Ortalama {0} FPS  ·  %1 düşük {1}", &[&format!("{:.0}", m.average), &format!("{:.0}", m.low)]);
                if let Some(older) = list.get(i + 1) {
                    line += &format!("  ·  {}", tf("öncekine göre {0}", &[&play::change(older.average, m.average)]));
                }
                text(ui, &line, semibold(15.0), TEXT);
                note(ui, &format!("{}  ·  {}", m.time, code_text(&m.code)));
            }
        });
    }

    pub fn system_page(&self, ui: &mut Ui, action: &mut Option<Action>) {
        Frame::new().inner_margin(Margin { left: 32, right: 32, top: 28, bottom: 24 }).show(ui, |ui| {
            ui.set_width(ui.available_width());
            text(ui, t("Bilgisayarın"), semibold(30.0), TEXT);
            ui.add_space(4.0);
            let problems = self.checks.iter().filter(|c| c.level == Level::Problem).count();
            let summary = if problems == 0 { t("Düzeltilecek bir şey bulunmadı.").to_string() } else { tf("{0} şey oyunlarını etkileyebilir.", &[&problems.to_string()]) };
            text(ui, &summary, FontId::proportional(14.0), MUTED);
            for (i, check) in self.checks.iter().enumerate() {
                let (mark, color) = match check.level {
                    Level::Good => ("✓", Color32::from_rgb(0x7F, 0xD0, 0x8F)),
                    Level::Info => ("•", MUTED),
                    Level::Problem => ("⚠", Color32::from_rgb(0xFF, 0xCB, 0x66)),
                };
                ui.push_id(i, |ui| {
                    card(ui, &format!("{mark}  {}", check.title), |ui| {
                        text(ui, &check.text, FontId::proportional(13.0), if check.level == Level::Problem { color } else { MUTED });
                        if let Some((label, address)) = check.link {
                            ui.add_space(10.0);
                            if small_button(ui, t(label)) {
                                *action = Some(Action::OpenAddress(address));
                            }
                        }
                    });
                });
            }
            card(ui, t("Shader önbelleği"), |ui| {
                note(ui, &tf("{0} yer kaplıyor. Sürücü güncellemesinden sonra başlayan takılmalarda temizle. Oyunların ilk açılışı bir kez yavaşlar.", &[&size_text(self.shader_cache)]));
                ui.add_space(12.0);
                if small_button(ui, t("Önbelleği temizle")) {
                    *action = Some(Action::CleanShaders);
                }
            });
            card(ui, "OptiApp", |ui| {
                note(ui, &tf("Sürüm {0}", &[env!("CARGO_PKG_VERSION")]));
                let options = [t("Kapansın"), t("Saatin yanında kalsın")].map(String::from);
                let current = usize::from(self.stay_in_tray);
                if let Some(chosen) = choice_row(ui, t("Pencereyi kapatınca"), t("Saatin yanındaki simgeye sağ tıklayıp oyunlarını başlatabilirsin."), &options[current], &options, Some(current)) {
                    *action = Some(Action::StayInTray(chosen == 1));
                }
            });
        });
    }
}

fn small_button_named(ui: &mut Ui, label: &str, name: &str) -> bool {
    button(ui, label, name, plain(vec2(12.0, 6.0)), None).clicked()
}

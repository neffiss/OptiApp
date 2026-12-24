//! "Set up for me": suggests settings from the graphics card, its memory, the screen and the game's files, and can take them back.
use crate::core::{Game, Result, ini, installer, lower};
use crate::settings::{self, PRESETS, SETTINGS, Setting};
use crate::strings::{t, tf};
use crate::{pages, vram};
use std::fs;
use std::path::Path;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Vendor {
    Nvidia,
    Amd,
    Intel,
}

pub struct Card {
    pub name: String,
    pub vendor: Vendor,
    pub memory: u64, // in GB; 0: unknown
}

/// What fits this PC, whatever the settings are now: each choice is the label of a setting and of its choice.
/// The game's own choice stays when there is no reason to change it.
/// shortcut: the memory stands for the card's speed too; add a list of cards if the suggestions miss for some.
pub fn wanted(card: &Card, pixels: u64, upscalers: &[&str]) -> Vec<(&'static str, &'static str)> {
    let upscaler = match card.vendor {
        Vendor::Nvidia if card.name.contains("RTX") => upscalers.contains(&"DLSS").then_some("DLSS"), // without the game's file it may not start
        Vendor::Nvidia | Vendor::Amd => Some("FSR 3.1 / FSR 4"),
        Vendor::Intel => Some("XeSS"),
    };
    let preset = match pixels.checked_div(card.memory).unwrap_or(0) {
        ..=260_000 => None, // 1080p with 8 GB
        ..=400_000 => Some(0), // 1440p with 10 GB
        ..=700_000 => Some(1), // 4K with 16 GB
        _ => Some(2),
    };
    let mut list: Vec<_> = upscaler.map(|u| (SETTINGS[0].label, u)).into_iter().collect();
    list.extend(preset.into_iter().flat_map(|p: usize| PRESETS[p].choices));
    list
}

#[derive(Default)]
pub struct Plan {
    pub choices: Vec<(&'static Setting, usize)>,
    /// Turns the smart VRAM saver on.
    pub vram: bool,
    /// Why something is missing from the plan.
    notes: Vec<String>,
}

impl Plan {
    /// Only what differs from the settings now.
    pub fn new(game: &Game, card: &Card, pixels: u64) -> Result<Plan> {
        let (dir, mut plan) = (game.dir(), Plan::default());
        let values = ini::read(dir);
        if game.installed.is_some() && !values.is_empty() {
            for (label, choice) in wanted(card, pixels, &game.upscalers) {
                let setting = SETTINGS.iter().find(|s| s.label == label).ok_or(label)?;
                let choice = setting.choices.iter().position(|c| c.0 == choice).ok_or(choice)?;
                if setting.current(&values) != Some(choice) {
                    plan.choices.push((setting, choice));
                }
            }
        } else if !game.upscalers.is_empty() {
            plan.notes.push(t("OptiScaler kurulu değil. Kurduktan sonra yeniden basarsan onun ayarlarını da öneririm.").into());
        }
        // A limit that the player chose stays.
        if vram::read(dir).limit == 0 && card.memory < 16 && installer::is_x64(&game.exe)? {
            if !game.anti_cheats.is_empty() {
                plan.notes.push(t("Hile koruması olduğu için VRAM tasarrufunu önermiyorum.").into());
            } else if let Some(name) = vram::blocked_by(dir) {
                plan.notes.push(tf("{0} başka bir moda ait olduğu için VRAM tasarrufunu önermiyorum.", &[name]));
            } else {
                plan.vram = true;
            }
        }
        Ok(plan)
    }

    pub fn is_empty(&self) -> bool {
        self.choices.is_empty() && !self.vram
    }

    pub fn notes(&self) -> String {
        self.notes.join("\n")
    }

    /// One line per change, with the setting before and after.
    pub fn text(&self, dir: &Path) -> String {
        let values = ini::read(dir);
        let line = |label: &str, old: &str, new: &str| format!("•  {label}: {old} → {new}");
        let mut lines: Vec<String> = self.choices.iter().map(|(s, c)| line(t(s.label), &pages::choice_text(s, &values), t(s.choices[*c].0))).collect();
        if self.vram {
            lines.push(line(t("VRAM tasarrufu"), t("Kapalı"), t("Akıllı (önerilen)")));
        }
        lines.join("\n")
    }

    /// `set_vram` turns the VRAM saver on or off. The settings before are in `undo_file` first, one line per game: program,
    /// whether the VRAM saver was turned on, then section, name and value of each changed line, separated by tabs.
    pub fn apply(&self, game: &Game, undo_file: &Path, set_vram: &dyn Fn(u32) -> Result<()>) -> Result<()> {
        let values = ini::read(game.dir());
        let mut line = format!("{}\t{}", game.exe.display(), u8::from(self.vram));
        for (section, key, _) in self.choices.iter().flat_map(|(s, _)| s.keys) {
            line += &format!("\t{section}\t{key}\t{}", values.get(&ini::name(section, key)).map_or("auto", |v| v));
        }
        save(undo_file, &game.exe, Some(&line))?;
        let all = || {
            if self.vram {
                set_vram(vram::SMART)?;
            }
            self.choices.iter().try_for_each(|(setting, choice)| setting.choose(game.dir(), *choice))
        };
        let result = all();
        if result.is_err() {
            let _ = undo(game, undo_file, set_vram); // the first error says more; when this fails too, the button for it stays
        }
        result
    }
}

fn is_of(line: &str, exe: &Path) -> bool {
    line.split('\t').next().is_some_and(|p| p.to_lowercase() == lower(exe))
}

fn save(file: &Path, exe: &Path, new: Option<&str>) -> Result<()> {
    let old = fs::read_to_string(file).unwrap_or_default();
    let text: String = old.lines().filter(|l| !is_of(l, exe)).chain(new).map(|l| format!("{l}\r\n")).collect();
    file.parent().map_or(Ok(()), fs::create_dir_all)?;
    Ok(fs::write(file, text)?)
}

pub fn can_undo(file: &Path, exe: &Path) -> bool {
    fs::read_to_string(file).is_ok_and(|text| text.lines().any(|l| is_of(l, exe)))
}

/// Puts back what `Plan::apply` changed; other settings stay as they are now.
pub fn undo(game: &Game, file: &Path, set_vram: &dyn Fn(u32) -> Result<()>) -> Result<()> {
    let text = fs::read_to_string(file)?;
    let Some(line) = text.lines().find(|l| is_of(l, &game.exe)) else { return Ok(()) };
    let parts: Vec<&str> = line.split('\t').skip(1).collect();
    if parts.first() == Some(&"1") {
        set_vram(0)?;
    }
    let lines: Vec<_> = parts.get(1..).unwrap_or_default().chunks_exact(3).map(|c| (c[0], c[1], c[2])).collect();
    // OptiScaler may have been removed since then.
    if !lines.is_empty() && !ini::read(game.dir()).is_empty() {
        ini::set(game.dir(), &lines)?;
        settings::adapt(game.dir())?; // or updated
    }
    save(file, &game.exe, None)
}

//! The OptiScaler settings that can be changed from the app. Values are the ones OptiScaler.ini documents.
use crate::core::{Result, ini, installer, package};
use std::path::Path;

pub struct Setting {
    pub label: &'static str,
    pub help: &'static str,
    /// Section, name and documented default of every line this setting writes. "auto" where the default varies.
    pub keys: &'static [(&'static str, &'static str, &'static str)],
    /// What the user sees, and the value for each key.
    pub choices: &'static [(&'static str, &'static [&'static str])],
}

pub const SETTINGS: [Setting; 11] = [
    Setting {
        label: "Görüntü ölçekleyici",
        help: "Düşük çözünürlüklü görüntüyü büyüten teknoloji. DLSS yalnızca NVIDIA RTX kartlarda çalışır.",
        // The same choice for DirectX 12, 11 and Vulkan games; plain "xess" needs an Intel card in DirectX 11.
        keys: &[("Upscalers", "Dx12Upscaler", "auto"), ("Upscalers", "Dx11Upscaler", "auto"), ("Upscalers", "VulkanUpscaler", "auto")],
        choices: &[
            ("Otomatik", &["auto", "auto", "auto"]),
            ("DLSS", &["dlss", "dlss", "dlss"]),
            ("FSR 3.1 / FSR 4", &["fsr31", "fsr31", "fsr31"]),
            ("FSR 2.2", &["fsr22", "fsr22", "fsr22"]),
            ("XeSS", &["xess", "xess_12", "xess"]),
        ],
    },
    Setting {
        label: "Görüntü kalitesi",
        help: "Oyunun içindeki kalite seçiminin yerine geçer. Düşük kalite daha çok FPS verir.",
        keys: &[("UpscaleRatio", "UpscaleRatioOverrideValue", "1.3"), ("UpscaleRatio", "UpscaleRatioOverrideEnabled", "false")],
        choices: &[
            ("Oyunun ayarı", &["auto", "auto"]),
            ("Tam çözünürlük (1.0x)", &["1.0", "true"]),
            ("Ultra kalite (1.3x)", &["1.3", "true"]),
            ("Kalite (1.5x)", &["1.5", "true"]),
            ("Dengeli (1.7x)", &["1.7", "true"]),
            ("Performans (2.0x)", &["2.0", "true"]),
            ("Ultra performans (3.0x)", &["3.0", "true"]),
        ],
    },
    Setting {
        label: "DLSS modeli",
        help: "Hangi harflerin çalıştığı oyundaki DLSS sürümüne bağlı. Görüntü bozulursa Otomatik'e dön.",
        keys: &[("DLSS", "RenderPresetForAll", "0"), ("DLSS", "RenderPresetOverride", "false")],
        choices: &[
            ("Otomatik", &["auto", "auto"]),
            ("Preset E", &["5", "true"]),
            ("Preset J", &["10", "true"]),
            ("Preset K", &["11", "true"]),
            ("Preset L", &["12", "true"]),
            ("Preset M", &["13", "true"]),
        ],
    },
    Setting {
        label: "Kare üretimi (FG)",
        help: "İlk ad oyunun kendi kare üretimi: onu oyunun ayarlarından da aç, yoksa FPS artmaz. OptiFG yalnızca kendi FG'si olmayan DirectX 12 oyunları için.",
        keys: &[("FrameGen", "FGInput", "nofg"), ("FrameGen", "FGOutput", "nofg"), ("FrameGen", "Enabled", "false")],
        choices: &[
            ("Kapalı", &["auto", "auto", "auto"]),
            ("DLSS FG → FSR FG", &["dlssg", "fsrfg", "true"]),
            ("DLSS FG → XeSS FG", &["dlssg", "xefg", "true"]),
            ("DLSS FG → FSR FG (Nukem)", &["nukems", "nukems", "true"]),
            ("FSR FG → FSR FG", &["fsrfg", "fsrfg", "true"]),
            ("FSR FG → XeSS FG", &["fsrfg", "xefg", "true"]),
            ("OptiFG → FSR FG", &["upscaler", "fsrfg", "true"]),
            ("OptiFG → XeSS FG", &["upscaler", "xefg", "true"]),
        ],
    },
    Setting {
        label: "OptiFG yazı düzeltmesi",
        help: "OptiFG kullanırken oyundaki yazılar ve göstergeler bozuluyorsa aç. Oyun çökerse kapat.",
        keys: &[("OptiFG", "HUDFix", "false")],
        choices: &[("Kapalı", &["auto"]), ("Açık", &["true"])],
    },
    Setting {
        label: "Keskinlik",
        help: "Bulanık görüntüyü netleştirir.",
        keys: &[("Sharpness", "Sharpness", "0.3"), ("Sharpness", "OverrideSharpness", "false"), ("CAS", "Enabled", "false")],
        choices: &[
            ("Otomatik", &["auto", "auto", "auto"]),
            ("Hafif", &["0.2", "true", "true"]),
            ("Orta", &["0.4", "true", "true"]),
            ("Yüksek", &["0.7", "true", "true"]),
        ],
    },
    Setting {
        label: "FPS sınırı",
        help: "Yalnızca NVIDIA Reflex destekleyen oyunlarda, Reflex açıkken çalışır.",
        keys: &[("Framerate", "FramerateLimit", "0.0")],
        choices: &[
            ("Sınırsız", &["auto"]),
            ("30", &["30.0"]),
            ("60", &["60.0"]),
            ("90", &["90.0"]),
            ("120", &["120.0"]),
            ("138", &["138.0"]),
            ("144", &["144.0"]),
            ("165", &["165.0"]),
            ("240", &["240.0"]),
        ],
    },
    Setting {
        label: "V-Sync",
        help: "Görüntü yırtılmasını önler, gecikmeyi biraz artırır.",
        keys: &[("V-Sync", "ForceVsync", "auto"), ("V-Sync", "OverrideVsync", "false")],
        choices: &[("Oyunun ayarı", &["auto", "auto"]), ("Açık", &["true", "true"]), ("Kapalı", &["false", "true"])],
    },
    Setting {
        label: "FPS göstergesi",
        help: "Oyunun üstünde FPS'i gösterir. Oyunda Page Up tuşu da açıp kapatır.",
        keys: &[("Menu", "FpsOverlayType", "0"), ("Menu", "ShowFps", "false")],
        choices: &[
            ("Kapalı", &["auto", "auto"]),
            ("Yalnızca FPS", &["0", "true"]),
            ("Basit", &["1", "true"]),
            ("Ayrıntılı", &["2", "true"]),
            ("Ayrıntılı ve grafik", &["3", "true"]),
        ],
    },
    Setting {
        label: "Göstergenin yeri",
        help: "FPS göstergesinin ekrandaki köşesi.",
        keys: &[("Menu", "FpsOverlayPos", "0")],
        choices: &[("Sol üst", &["auto"]), ("Sağ üst", &["1"]), ("Sol alt", &["2"]), ("Sağ alt", &["3"])],
    },
    Setting {
        label: "NVIDIA kart gibi görün",
        help: "AMD ve Intel kartlarda oyunun DLSS seçeneğini açar. Oyun açılmazsa ya da dokular bozulursa kapat.",
        keys: &[("Spoofing", "Dxgi", "auto")],
        choices: &[("Otomatik", &["auto"]), ("Açık", &["true"]), ("Kapalı", &["false"])],
    },
];

pub struct Preset {
    pub label: &'static str,
    pub help: &'static str,
    /// Label of a setting and its choice.
    pub choices: &'static [(&'static str, &'static str)],
    frame_gen: bool,
}

pub const PRESETS: [Preset; 3] = [
    Preset {
        label: "Kalite",
        help: "Kalite (1.5x), otomatik keskinlik, FG kapalı.",
        choices: &[("Görüntü kalitesi", "Kalite (1.5x)"), ("Keskinlik", "Otomatik")],
        frame_gen: false,
    },
    Preset {
        label: "Dengeli",
        help: "Dengeli (1.7x), hafif keskinlik, FG kapalı.",
        choices: &[("Görüntü kalitesi", "Dengeli (1.7x)"), ("Keskinlik", "Hafif")],
        frame_gen: false,
    },
    Preset {
        label: "En yüksek FPS",
        help: "Performans (2.0x), orta keskinlik ve oyunda varsa FG. Gecikme biraz artar.",
        choices: &[("Görüntü kalitesi", "Performans (2.0x)"), ("Keskinlik", "Orta")],
        frame_gen: true,
    },
];

impl Preset {
    /// `game_frame_gen` is what the game itself ships; without any, frame generation stays off.
    pub fn apply(&self, dir: &Path, game_frame_gen: &[&str]) -> Result<()> {
        let frame_gen = match () {
            () if self.frame_gen && game_frame_gen.contains(&"DLSS FG") => "DLSS FG → FSR FG",
            () if self.frame_gen && game_frame_gen.contains(&"FSR FG") => "FSR FG → FSR FG",
            () => "Kapalı",
        };
        for (label, choice) in self.choices.iter().chain([&("Kare üretimi (FG)", frame_gen)]) {
            let setting = SETTINGS.iter().find(|s| s.label == *label).ok_or(*label)?;
            setting.choose(dir, setting.choices.iter().position(|c| c.0 == *choice).ok_or(*choice)?)?;
        }
        Ok(())
    }
}

/// Settings as a short text to send to a friend: one character per setting, "-" for a value that is not in our lists.
/// Only positions in our own lists are sent, so a code can never write anything else into the file.
const CODE: &str = "OPTI1-";

pub fn to_code(values: &ini::Values) -> String {
    let letter = |s: &Setting| s.current(values).and_then(|c| char::from_digit(c as u32, 36)).unwrap_or('-');
    CODE.chars().chain(SETTINGS.iter().map(letter)).collect::<String>().to_uppercase()
}

/// The choice for each setting, or None when the text is not a valid code.
pub fn from_code(code: &str) -> Option<Vec<Option<usize>>> {
    let code = code.trim().to_uppercase();
    let letters: Vec<char> = code.strip_prefix(CODE)?.chars().collect();
    let choice = |(letter, setting): (&char, &Setting)| match letter {
        '-' => Some(None),
        _ => letter.to_digit(36).map(|d| d as usize).filter(|c| *c < setting.choices.len()).map(Some),
    };
    (letters.len() == SETTINGS.len()).then(|| letters.iter().zip(&SETTINGS).map(choice).collect())?
}

/// After another version was installed: its names for the values that OptiScaler 10 renamed.
pub fn adapt(dir: &Path) -> Result<()> {
    let values = ini::read(dir);
    for setting in &SETTINGS {
        let now = setting.values(&values);
        if now.iter().any(|v| ["fsr31", "fsr31_12", "nukems"].contains(v)) {
            setting.write(dir, &now)?;
        }
    }
    Ok(())
}

fn same(a: &str, b: &str) -> bool {
    match (a.parse::<f64>(), b.parse::<f64>()) {
        (Ok(a), Ok(b)) => (a - b).abs() < 0.001, // OptiScaler saves 0.4 as 0.400000
        _ => a.eq_ignore_ascii_case(b),
    }
}

impl Setting {
    /// The values now in the file, by their names before OptiScaler 10; a missing line means "auto", as in OptiScaler.
    pub fn values<'a>(&self, values: &'a ini::Values) -> Vec<&'a str> {
        let read = |(section, key, _): &(&str, &str, &str)| match values.get(&ini::name(section, key)).map_or("auto", |v| v.as_str()) {
            v if v.eq_ignore_ascii_case("ffx") || v.eq_ignore_ascii_case("fsr31") => "fsr31",
            v if v.eq_ignore_ascii_case("ffx_12") || v.eq_ignore_ascii_case("fsr31_12") => "fsr31_12",
            v if v.eq_ignore_ascii_case("nvngxfg") || v.eq_ignore_ascii_case("nukems") => "nukems",
            v => v,
        };
        let mut now: Vec<&str> = self.keys.iter().map(read).collect();
        if self.keys[0].1 == "FGInput" && now[0] == "nukems" && now[1] == "auto" {
            now[1] = "nukems"; // version 10 leaves the output on "auto"
        }
        now
    }

    /// Which choice the file has, or None for a combination made elsewhere, such as in OptiScaler's own menu.
    pub fn current(&self, values: &ini::Values) -> Option<usize> {
        let now = self.values(values);
        let equal = |i: usize, wanted: &str| {
            let real = |value| if same(value, "auto") { self.keys[i].2 } else { value };
            same(real(wanted), real(now[i]))
        };
        // While its on/off lines are off, the other values of a setting have no effect.
        let switches: Vec<usize> = (0..self.keys.len()).filter(|i| self.keys[*i].2 == "false").collect();
        let no_frame_gen = (0..self.keys.len()).any(|i| self.keys[i].2 == "nofg" && equal(i, "nofg"));
        if no_frame_gen || (!switches.is_empty() && switches.iter().all(|i| equal(*i, "false"))) {
            return Some(0);
        }
        // OptiScaler's menu saves the upscaler only for the DirectX version of the game; the other lines stay "auto".
        let is_upscaler = self.keys[0].0 == "Upscalers" && now.iter().any(|v| !same(v, "auto"));
        let matches = |choice: &[&str]| (0..now.len()).all(|i| equal(i, choice[i]) || (is_upscaler && choice[i] != "auto" && same(now[i], "auto")));
        self.choices.iter().position(|(_, choice)| matches(choice))
    }

    pub fn choose(&self, dir: &Path, choice: usize) -> Result<()> {
        self.write(dir, self.choices[choice].1)
    }

    pub fn write(&self, dir: &Path, values: &[&str]) -> Result<()> {
        let is_v10 = installer::version(dir).is_some_and(|v| package::is_v10(&v));
        let name = |key: &str, value| match value {
            "nukems" if is_v10 => if key == "FGInput" { "nvngxfg" } else { "auto" },
            _ => value,
        };
        let lines: Vec<_> = self.keys.iter().zip(values).map(|((section, key, _), value)| (*section, *key, name(key, *value))).collect();
        ini::set(dir, &lines)
    }
}

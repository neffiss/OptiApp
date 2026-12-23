//! Interface text. The Turkish text in the code is the key; the tests fail when one has no English entry.
use std::sync::atomic::{AtomicBool, Ordering};

pub static ENGLISH: AtomicBool = AtomicBool::new(false);

pub fn t(turkish: &'static str) -> &'static str {
    if !ENGLISH.load(Ordering::Relaxed) {
        return turkish;
    }
    EN.iter().find(|(key, _)| *key == turkish).map_or(turkish, |(_, english)| english)
}

/// Like `t`, with `{0}`, `{1}`… replaced by the arguments.
pub fn tf(turkish: &'static str, args: &[&str]) -> String {
    let (mut out, mut rest) = (String::new(), t(turkish));
    while let Some(i) = rest.find('{') {
        out += &rest[..i];
        out += args[usize::from(rest.as_bytes()[i + 1] - b'0')];
        rest = &rest[i + 3..];
    }
    out + rest
}

pub const EN: &[(&str, &str)] = &[
    // Window
    ("Oyunların", "Your games"),
    ("Oyun ekle", "Add game"),
    ("Yenile", "Refresh"),
    (
        "OptiScaler ile online oynarsan hesabın banlanabilir. Yalnızca çevrimdışı ve hile koruması kapalıyken kullan.",
        "Playing online with OptiScaler can get your account banned. Only use it offline with the anti-cheat turned off.",
    ),
    ("Bu oyunda DLSS, FSR ya da XeSS bulunamadı", "No DLSS, FSR or XeSS found in this game"),
    (
        "OptiScaler büyük ihtimalle çalışmaz. Kurmadan önce oyunun grafik ayarlarına bak: bu seçeneklerden biri yoksa kurma.",
        "OptiScaler most likely won't work. Check the game's graphics settings first, and don't install if none of these options is there.",
    ),
    ("Kare üretimi (FG) bulunamadı", "No frame generation (FG) found"),
    (
        "Görüntü ölçekleme çalışabilir. FG için tek yol OptiScaler menüsündeki OptiFG; deneysel ve yalnızca DirectX 12 oyunlarında var.",
        "Upscaling can still work. The only way to get FG is OptiFG in the OptiScaler menu, which is experimental and limited to DirectX 12 games.",
    ),
    ("Kaldır", "Remove"),
    ("Klasörü aç", "Open folder"),
    ("Değiştir", "Change"),
    ("Oyun dosyası", "Game file"),
    ("Yükleme adı", "Load as"),
    (
        "OptiScaler, oyunun zaten yüklediği bir Windows dosyasının adını alarak çalışır. Menü oyunda açılmıyorsa başka bir ad dene.",
        "OptiScaler works by taking the name of a Windows file the game already loads. If the menu doesn't open in the game, try another name.",
    ),
    ("Menü tuşu", "Menu key"),
    (
        "Oyunda OptiScaler menüsünü açan tuş. Kurulu olan bütün oyunlarda değişir.",
        "The key that opens the OptiScaler menu in a game. Changes it in every game where OptiScaler is installed.",
    ),
    ("Resmî olmayan OptiScaler yöneticisi", "Unofficial OptiScaler manager"),
    ("İndirme", "Download"),

    // File name help
    (
        "Windows'un DirectX görüntü katmanı. DirectX 10, 11 ve 12 oyunlarının neredeyse hepsi yükler.\nNe zaman: İlk bunu dene. ReShade de bu adı kullanıyorsa başka bir ad seç.",
        "Windows' DirectX display layer. Almost every DirectX 10, 11 and 12 game loads it.\nWhen: Try this first. Pick another name if ReShade already uses this one.",
    ),
    (
        "Windows'un ses ve zamanlayıcı kitaplığı. Grafik teknolojisinden bağımsızdır, birçok oyun yükler.\nNe zaman: Vulkan oyunlarında ve Xbox / Microsoft Store oyunlarında.",
        "Windows' sound and timer library. Many games load it, whatever graphics technology they use.\nWhen: For Vulkan games and Xbox / Microsoft Store games.",
    ),
    (
        "Dosyaların sürüm bilgisini okuyan küçük bir Windows kitaplığı.\nNe zaman: Xbox / Microsoft Store oyunlarında ya da dxgi.dll başka bir moda aitse.",
        "A small Windows library that reads file version information.\nWhen: For Xbox / Microsoft Store games, or when dxgi.dll belongs to another mod.",
    ),
    (
        "Windows'un hata ayıklama kitaplığı. Çökme raporu hazırlayan oyunlar yükler.\nNe zaman: dxgi, winmm ve version işe yaramadıysa.",
        "Windows' debugging library. Games that create crash reports load it.\nWhen: If dxgi, winmm and version didn't work.",
    ),
    (
        "DirectX 12'nin kendisi. Yalnızca DirectX 12 oyunları yükler.\nNe zaman: DirectX 12 oyununda DLSS çöküyorsa. DirectX 11 ve Vulkan oyunlarında seçme.",
        "DirectX 12 itself. Only DirectX 12 games load it.\nWhen: If DLSS crashes in a DirectX 12 game. Don't pick it for DirectX 11 or Vulkan games.",
    ),
    (
        "Windows'un internet kitaplığı. Çevrimiçi servislere bağlanan bazı oyunlar yükler.\nNe zaman: Yedek seçenek, daha yaygın adlar işe yaramadıysa.",
        "Windows' internet library. Some games that connect to online services load it.\nWhen: A fallback if the more common names didn't work.",
    ),
    (
        "Windows'un web istekleri (HTTP) kitaplığı. Sunucuyla konuşan bazı oyunlar yükler.\nNe zaman: Yedek seçenek, wininet.dll de işe yaramadıysa.",
        "Windows' web request (HTTP) library. Some games that talk to a server load it.\nWhen: A fallback if wininet.dll didn't work either.",
    ),

    // Game list and details
    ("Kurulu", "Installed"),
    ("Kurulabilir", "Ready to install"),
    ("Destek bulunamadı", "No support found"),
    ("Tanınmayan koruma", "Unknown anti-cheat"),
    ("{0} dosyası oyunda bulundu", "{0} file found in the game"),
    ("{0} dosyası bulunamadı", "No {0} file found"),
    (
        "OptiScaler {0} kurulu. Oyunda {1} tuşuyla menüyü aç.",
        "OptiScaler {0} is installed. Press {1} in the game to open its menu.",
    ),
    ("Oyunda bulunan: {0}. OptiScaler kurulabilir.", "Found in the game: {0}. OptiScaler can be installed."),
    ("Hile koruması var: {0}", "Anti-cheat found: {0}"),
    (
        "Hile koruması bulunamadı. Yine de online oynuyorsan dikkatli ol, her koruma tespit edilemeyebilir.",
        "No anti-cheat found. Still be careful if you play online, as not every anti-cheat can be detected.",
    ),
    (
        "Oyun dosyalarında hile koruması bulunamadı. Çevrimiçi liste alınamadığı için VAC gibi korumalar kontrol edilemedi.",
        "No anti-cheat found in the game files. The online list couldn't be loaded, so protections such as VAC were not checked.",
    ),
    ("Yeniden kur", "Reinstall"),
    ("{0} sürümüne güncelle", "Update to {0}"),
    (
        "OptiScaler {0} kurulu, yeni sürüm {1} çıktı. Güncellerken ayarların korunur.",
        "OptiScaler {0} is installed and {1} is out. Updating keeps your settings.",
    ),
    ("{0} oyunu {1} sürümüne güncelle", "Update games to {1} ({0})"),
    ("Son OptiScaler sürümü: {0}", "Latest OptiScaler: {0}"),
    ("Yeni sürüm kontrol edilemedi", "Couldn't check for a new version"),
    ("{0} güncelleniyor…", "Updating {0}…"),
    ("Bazı oyunlar güncellenemedi:", "Some games couldn't be updated:"),
    ("{0} oyun OptiScaler {1} sürümüne güncellendi.", "Games updated to OptiScaler {1}: {0}"),
    ("OptiScaler'ı kur", "Install OptiScaler"),
    ("Yine de kur", "Install anyway"),

    // OptiScaler settings
    ("OptiScaler ayarları", "OptiScaler settings"),
    (
        "Bu oyunun ayarları. Hemen kaydedilir, oyun açıksa yeniden başlatınca geçerli olur.",
        "Settings for this game. Saved right away; if the game is running, they apply after a restart.",
    ),
    ("Özel: {0}", "Custom: {0}"),
    ("Kaydedildi: {0}. Oyun açıksa yeniden başlat.", "Saved: {0}. Restart the game if it's running."),
    ("Varsayılana dön", "Reset to defaults"),
    ("Ayarlar varsayılana dönsün mü?", "Reset the settings?"),
    ("Bu listedeki ayarlar sıfırlanır. Menü tuşu ve diğer ayarlar değişmez.", "The settings in this list are reset. The menu key and other settings stay the same."),
    ("Ayarlar varsayılana döndü.", "Settings reset."),
    ("Diğer oyunlara uygula", "Apply to other games"),
    ("Ayarlar diğer oyunlara uygulansın mı?", "Apply these settings to your other games?"),
    (
        "Bu listedeki ayarlar, OptiScaler kurulu diğer bütün oyunlarındaki ayarların yerine geçer.",
        "The settings in this list replace those of every other game where OptiScaler is installed.",
    ),
    ("Uygula", "Apply"),
    ("Sıfırla", "Reset"),
    ("Ayarlar değiştirilmedi.", "Settings not changed."),
    ("Ayarlar {0} oyuna uygulandı.", "Settings applied to other games: {0}"),
    ("Oyunu başlat", "Start game"),
    ("{0} başlatılıyor…", "Starting {0}…"),
    ("Oyun ara", "Search games"),
    ("Aramana uyan oyun yok.", "No game matches your search."),
    ("Görüntü ölçekleyici", "Upscaler"),
    (
        "Düşük çözünürlüklü görüntüyü büyüten teknoloji. DLSS yalnızca NVIDIA RTX kartlarda çalışır.",
        "The technology that enlarges a lower-resolution picture. DLSS only works on NVIDIA RTX cards.",
    ),
    ("Otomatik", "Automatic"),
    ("Görüntü kalitesi", "Image quality"),
    (
        "Oyunun içindeki kalite seçiminin yerine geçer. Düşük kalite daha çok FPS verir.",
        "Replaces the quality option in the game. Lower quality gives more FPS.",
    ),
    ("Oyunun ayarı", "Set by the game"),
    ("Tam çözünürlük (1.0x)", "Full resolution (1.0x)"),
    ("Ultra kalite (1.3x)", "Ultra quality (1.3x)"),
    ("Kalite (1.5x)", "Quality (1.5x)"),
    ("Dengeli (1.7x)", "Balanced (1.7x)"),
    ("Performans (2.0x)", "Performance (2.0x)"),
    ("Ultra performans (3.0x)", "Ultra performance (3.0x)"),
    ("DLSS modeli", "DLSS model"),
    (
        "Hangi harflerin çalıştığı oyundaki DLSS sürümüne bağlı. Görüntü bozulursa Otomatik'e dön.",
        "Which letters work depends on the game's DLSS version. Go back to Automatic if the picture looks wrong.",
    ),
    ("Kare üretimi (FG)", "Frame generation (FG)"),
    (
        "İlk ad oyunun kendi kare üretimi: onu oyunun ayarlarından da aç, yoksa FPS artmaz. OptiFG yalnızca kendi FG'si olmayan DirectX 12 oyunları için.",
        "The first name is the game's own frame generation: turn it on in the game too, or FPS won't rise. OptiFG is only for DirectX 12 games without their own FG.",
    ),
    ("OptiFG yazı düzeltmesi", "OptiFG text fix"),
    (
        "OptiFG kullanırken oyundaki yazılar ve göstergeler bozuluyorsa aç. Oyun çökerse kapat.",
        "Turn on if text and gauges in the game look garbled with OptiFG. Turn off if the game crashes.",
    ),
    ("Kapalı", "Off"),
    ("Açık", "On"),
    ("Keskinlik", "Sharpness"),
    ("Bulanık görüntüyü netleştirir.", "Makes a blurry picture crisper."),
    ("Hafif", "Low"),
    ("Orta", "Medium"),
    ("Yüksek", "High"),
    ("FPS sınırı", "FPS limit"),
    (
        "Yalnızca NVIDIA Reflex destekleyen oyunlarda, Reflex açıkken çalışır.",
        "Only works in games that support NVIDIA Reflex, with Reflex turned on.",
    ),
    ("Sınırsız", "No limit"),
    ("V-Sync", "V-Sync"),
    ("Görüntü yırtılmasını önler, gecikmeyi biraz artırır.", "Prevents screen tearing, adds a little delay."),
    ("FPS göstergesi", "FPS display"),
    (
        "Oyunun üstünde FPS'i gösterir. Oyunda Page Up tuşu da açıp kapatır.",
        "Shows the FPS on top of the game. Page Up also turns it on and off in the game.",
    ),
    ("Yalnızca FPS", "Only FPS"),
    ("Basit", "Simple"),
    ("Ayrıntılı", "Detailed"),
    ("Ayrıntılı ve grafik", "Detailed with graph"),
    ("Göstergenin yeri", "FPS display position"),
    ("FPS göstergesinin ekrandaki köşesi.", "The corner of the screen for the FPS display."),
    ("Sol üst", "Top left"),
    ("Sağ üst", "Top right"),
    ("Sol alt", "Bottom left"),
    ("Sağ alt", "Bottom right"),
    ("NVIDIA kart gibi görün", "Appear as an NVIDIA card"),
    (
        "AMD ve Intel kartlarda oyunun DLSS seçeneğini açar. Oyun açılmazsa ya da dokular bozulursa kapat.",
        "Unlocks the game's DLSS option on AMD and Intel cards. Turn off if the game won't start or textures look wrong.",
    ),

    // Status and dialogs
    ("Oyunlar aranıyor…", "Looking for games…"),
    ("{0} oyun bulundu.", "Games found: {0}"),
    (
        "Oyun bulunamadı. Soldaki düğmeyle oyunun .exe dosyasını ekleyebilirsin.",
        "No games found. Use the button on the left to add a game's .exe file.",
    ),
    ("İşlem sürüyor, bitince kapatabilirsin.", "Still working. You can close the app when it's done."),
    ("İşlem tamamlanamadı", "Something went wrong"),
    ("Tamam", "OK"),
    ("Vazgeç", "Cancel"),
    ("Devam et", "Continue"),
    (
        "Dosyalara yazılamadı. Oyun açıksa kapat. Sorun sürerse OptiApp'i yönetici olarak çalıştır.",
        "Couldn't write to the files. Close the game if it's running. If that doesn't help, run OptiApp as administrator.",
    ),
    ("Oyunun .exe dosyasını seç", "Choose the game's .exe file"),
    ("Oyun", "Game"),
    ("Oyun inceleniyor…", "Checking the game…"),
    ("{0} eklendi.", "{0} added."),
    ("OptiScaler'ın son sürümü alınıyor…", "Getting the latest OptiScaler version…"),
    (
        "Bu dosya 64 bit bir oyun değil. OptiScaler yalnızca 64 bit oyunlarda çalışır.",
        "This file isn't a 64-bit game. OptiScaler only works with 64-bit games.",
    ),
    (
        "Bu klasörde elle kurulmuş bir OptiScaler var ({0}). Önce klasördeki Remove_OptiScaler.bat ile onu kaldır.",
        "This folder has a manually installed OptiScaler ({0}). Remove it first with Remove_OptiScaler.bat in that folder.",
    ),
    ("OptiScaler hesabının banlanmasına yol açabilir.", "OptiScaler can get your account banned."),
    ("Klasörde zaten {0} var", "The folder already has {0}"),
    (
        "ReShade gibi başka bir moda ait olabilir. OptiScaler kuruluyken o dosya devre dışı kalır, kaldırınca geri gelir.",
        "It may belong to another mod such as ReShade. It stays disabled while OptiScaler is installed and comes back when you remove it.",
    ),
    ("Kurulum iptal edildi.", "Installation canceled."),
    ("Bir tuşa bas…", "Press a key…"),
    ("{0} (değiştir)", "{0} (change)"),
    ("Menüyü açacak tuşa bas. Vazgeçmek için Esc'ye bas.", "Press the key that should open the menu. Press Esc to cancel."),
    (
        "{0} tuşunu OptiScaler başka bir iş için kullanıyor. Başka bir tuşa bas.",
        "OptiScaler uses {0} for something else. Press another key.",
    ),
    ("Menü tuşu ayarlanıyor…", "Setting the menu key…"),
    ("Menü tuşu: {0}. Oyun açıksa yeniden başlat.", "Menu key: {0}. Restart the game if it's running."),
    ("Kuruluyor…", "Installing…"),
    ("{0}: OptiScaler {1} kuruldu. Oyunda {2} tuşuna bas.", "{0}: OptiScaler {1} installed. Press {2} in the game."),
    ("Onay bekleniyor…", "Waiting for confirmation…"),
    ("OptiScaler kaldırılsın mı?", "Remove OptiScaler?"),
    (
        "OptiScaler ve bu oyundaki ayarları silinir. Oyunun orijinal dosyaları geri yüklenir.",
        "OptiScaler and its settings for this game are deleted. The game's original files are restored.",
    ),
    ("Kaldırma iptal edildi.", "Removal canceled."),
    ("Kaldırılıyor…", "Removing…"),
    ("{0}: OptiScaler kaldırıldı.", "{0}: OptiScaler removed."),

    // Errors from core.rs
    ("Oyunun dosyaları kullanımda. Oyunu kapatıp tekrar dene.", "The game's files are in use. Close the game and try again."),
    (
        "Bu klasörde eski bir yedek var: {0}. Kurmadan önce onu başka bir yere taşı.",
        "This folder has an old backup: {0}. Move it somewhere else before installing.",
    ),
    ("İndirilemedi. İnternet bağlantını kontrol et. ({0})", "Couldn't download. Check your internet connection. ({0})"),
    ("Geçersiz kayıt: {0}", "Invalid record: {0}"),
    ("Beklenmeyen sürüm adı: {0}", "Unexpected version name: {0}"),
    ("İndirme adresi ya da SHA-256 özeti doğrulanamadı.", "The download address or SHA-256 hash couldn't be verified."),
    ("İndirilen dosyanın SHA-256 özeti tutmuyor.", "The downloaded file's SHA-256 hash doesn't match."),
    ("Arşiv açılamadı: {0}", "Couldn't open the archive: {0}"),
    ("Arşivde OptiScaler.dll yok.", "The archive has no OptiScaler.dll."),
];

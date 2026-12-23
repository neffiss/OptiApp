I love using OptiScaler, but installing it by hand in every game is a chore. So I designed a small app that does it for you.

**New in 1.1**
- Change OptiScaler settings from the app, without opening the game: upscaler, image quality, DLSS model, frame generation, sharpness, FPS limit, V-Sync and FPS display.
- Apply one game's settings to all your other games, or reset them.
- Start a game from the app, and search your games.
- The whole app is rewritten in Rust. Games you set up with 1.0 keep working and can be updated or removed as before.

- OptiApp uses [OptiScaler](https://github.com/optiscaler/OptiScaler) and does not change it. It downloads the official files and puts them in your game's folder, so you get the same performance as with a manual install.
- AI was used to make this app.
- OptiApp is unofficial. The OptiScaler team does not make or support it.

**Features**
- Finds your Steam, Epic and GOG games. You can add other games yourself.
- Installs, updates and removes OptiScaler with one click.
- Shows whether a game has DLSS, FSR, XeSS or frame generation files, and warns you when none are found.
- Warns you when it finds an anti-cheat in a game.
- Lets you use any key you like to open the OptiScaler menu, except a few that OptiScaler or the app needs.
- Explains what each load name (`dxgi.dll`, `winmm.dll` and others) is for.
- Tells you when a new OptiScaler version is out, and keeps your settings when you update.
- Backs up the game files it replaces and restores them when you remove OptiScaler.
- Checks that the OptiScaler download is the official, unmodified file.
- Works in English and Turkish. No installer, ads or telemetry.

**How to use:** download `OptiApp.exe`, run it, choose your game and press **Install OptiScaler**. In the game, turn on DLSS, FSR or XeSS and press the menu key shown in the app.

**Before you start**
- Do not use it in online games. Anti-cheat software may ban your account.
- The app is not signed yet, so Windows may show a "Windows protected your PC" warning. It is built by GitHub from the source code in this repository.
- **Only tested on Windows 11 (64-bit).**
- Version 1.0 was tested with the Black Myth: Wukong Benchmark Tool on an RTX 3080. The new settings in 1.1 have not been tried in a real game yet. If one causes a problem, press **Reset to defaults**.

---

## Türkçe

OptiScaler'ı severek kullanıyorum ama her oyuna elle kurmak çok uğraştırıcı. Ben de bunu senin yerine yapan küçük bir uygulama tasarladım.

**1.1 ile gelenler**
- OptiScaler ayarlarını oyunu açmadan uygulamadan değiştir: görüntü ölçekleyici, görüntü kalitesi, DLSS modeli, kare üretimi, keskinlik, FPS sınırı, V-Sync ve FPS göstergesi.
- Bir oyunun ayarlarını diğer bütün oyunlarına uygula ya da varsayılana döndür.
- Oyunu uygulamadan başlat, listede oyun ara.
- Uygulamanın tamamı Rust ile yeniden yazıldı. 1.0 ile kurduğun oyunlar çalışmaya devam eder, eskisi gibi güncellenip kaldırılabilir.

- OptiApp, [OptiScaler](https://github.com/optiscaler/OptiScaler) teknolojisini kullanır ve onda hiçbir değişiklik yapmaz. Resmî dosyaları indirip oyunun klasörüne koyar, yani elle kurulumla aynı performansı alırsın.
- Yapımında yapay zekâ kullanılmıştır.
- OptiApp resmî değildir. OptiScaler ekibi yapmıyor ve desteklemiyor.

**Özellikler**
- Steam, Epic ve GOG oyunlarını bulur. Diğer oyunları kendin ekleyebilirsin.
- OptiScaler'ı tek tıkla kurar, günceller ve kaldırır.
- Oyunda DLSS, FSR, XeSS veya kare üretimi dosyası olup olmadığını gösterir, hiçbiri yoksa uyarır.
- Oyunda hile koruması bulursa uyarır.
- OptiScaler menüsünü istediğin tuşla açmanı sağlar (OptiScaler'ın veya uygulamanın kullandığı birkaç tuş hariç).
- Yükleme adlarının (`dxgi.dll`, `winmm.dll` ve diğerleri) ne işe yaradığını açıklar.
- Yeni OptiScaler sürümü çıkınca haber verir, güncellerken ayarlarını korur.
- Değiştirdiği oyun dosyalarını yedekler, OptiScaler'ı kaldırınca geri yükler.
- İndirdiği OptiScaler dosyasının resmî ve değiştirilmemiş olduğunu kontrol eder.
- Türkçe ve İngilizce çalışır. Kurulum programı, reklam ve veri toplama yok.

**Kullanımı:** `OptiApp.exe` dosyasını indirip çalıştır, oyununu seç ve **OptiScaler'ı kur**'a bas. Oyunda DLSS, FSR veya XeSS'i aç ve uygulamada yazan menü tuşuna bas.

**Başlamadan önce**
- Online oyunlarda kullanma. Hile koruması hesabını banlayabilir.
- Uygulama henüz imzalı değil, bu yüzden Windows "Windows bilgisayarınızı korudu" uyarısı gösterebilir. Dosyayı GitHub, bu depodaki kaynak koddan derler.
- **Yalnızca Windows 11'de (64 bit) test edildi.**
- 1.0 sürümü Black Myth: Wukong Benchmark Tool ile RTX 3080'de denendi. 1.1 ile gelen ayarlar henüz gerçek bir oyunda denenmedi. Biri sorun çıkarırsa **Varsayılana dön**'e bas.

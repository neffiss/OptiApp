I love using OptiScaler, but installing it by hand in every game is a chore. So I designed a small app that does it for you.

![Your games as a wall of covers](https://raw.githubusercontent.com/neffiss/OptiApp/v1.2.0/docs/en/library.png)

![The page of one game](https://raw.githubusercontent.com/neffiss/OptiApp/v1.2.0/docs/en/game.png)

![OptiScaler presets and settings of a game](https://raw.githubusercontent.com/neffiss/OptiApp/v1.2.0/docs/en/settings.png)

![Crash analysis](https://raw.githubusercontent.com/neffiss/OptiApp/v1.2.0/docs/en/crash.png)

"Demo Game" in the pictures is a small test program.

**New in 1.2**
- **New look:** your games as a wall of covers with filters and search, and a clear page for each game. It uses less memory than before while you browse.
- **Automatic crash analysis:** when a game closes with a crash, the app finds the report and explains the likely cause.
- **DLSS, FSR and XeSS files:** update a game's own files to the newest official version, or restore the originals.
- **FPS test:** average FPS and 1% low, compared with your earlier results.
- **Per-game profile:** high performance power plan, HDR, refresh rate and graphics card.
- **Saves:** back up and restore saved games.
- **PC check** with shader cache cleaning.
- Presets, a code to share your settings, favorites, hidden games, an icon next to the clock and a notice when a new OptiApp is out.
- Finds Xbox, EA, Ubisoft and Battle.net games too, and shows each game's size and when you last played it.
- Warns you before installing when another mod already uses a load name.

- OptiApp uses [OptiScaler](https://github.com/optiscaler/OptiScaler) and does not change it. It downloads the official files and puts them in your game's folder, so you get the same performance as with a manual install.
- AI was used to make this app.
- OptiApp is unofficial. The OptiScaler team does not make or support it.

**Features**
- Finds your Steam, Epic, GOG, Xbox, EA, Ubisoft and Battle.net games. You can add other games yourself.
- Installs, updates and removes OptiScaler with one click.
- Changes each game's main OptiScaler settings without opening the game.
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
- Version 1.0 was tested with the Black Myth: Wukong Benchmark Tool on an RTX 3080. The features added in 1.1 and 1.2 were tested with small test programs, not with real games yet. EA, Ubisoft and Battle.net support has not been tried with an installed game.

---

## Türkçe

OptiScaler'ı severek kullanıyorum ama her oyuna elle kurmak çok uğraştırıcı. Ben de bunu senin yerine yapan küçük bir uygulama tasarladım.

![Oyunların kapaklarıyla listesi](https://raw.githubusercontent.com/neffiss/OptiApp/v1.2.0/docs/tr/library.png)

![Bir oyunun sayfası](https://raw.githubusercontent.com/neffiss/OptiApp/v1.2.0/docs/tr/game.png)

![Bir oyunun OptiScaler ayarları](https://raw.githubusercontent.com/neffiss/OptiApp/v1.2.0/docs/tr/settings.png)

![Çökme analizi](https://raw.githubusercontent.com/neffiss/OptiApp/v1.2.0/docs/tr/crash.png)

Görüntülerdeki "Demo Game" küçük bir test programıdır.

**1.2 ile gelenler**
- **Yeni arayüz:** Oyunların kapaklarıyla dizilir, filtreleyip arayabilirsin; her oyunun düzenli bir sayfası var. Oyunlar arasında gezinirken eskisinden az bellek kullanır.
- **Otomatik çökme analizi:** Oyun çökerek kapanınca uygulama raporu bulur ve olası nedeni açıklar.
- **DLSS, FSR ve XeSS dosyaları:** Oyunun kendi dosyalarını en yeni resmî sürüme güncelle ya da eskisini geri yükle.
- **FPS ölçümü:** Ortalama FPS ve %1 düşük, önceki sonuçlarınla karşılaştırmalı.
- **Oyuna özel profil:** yüksek performans güç planı, HDR, ekran hızı ve ekran kartı.
- **Kayıtlar:** Oyun kayıtlarını yedekle ve geri yükle.
- **Bilgisayar kontrolü** ve shader önbelleği temizleme.
- Hazır ayarlar, ayar paylaşma kodu, favoriler, oyun gizleme, saatin yanında simge ve yeni OptiApp çıkınca haber.
- Xbox, EA, Ubisoft ve Battle.net oyunlarını da bulur; oyunların boyutunu ve en son ne zaman oynandığını gösterir.
- Yükleme adını başka bir mod kullanıyorsa kurmadan önce uyarır.

- OptiApp, [OptiScaler](https://github.com/optiscaler/OptiScaler) teknolojisini kullanır ve onda hiçbir değişiklik yapmaz. Resmî dosyaları indirip oyunun klasörüne koyar, yani elle kurulumla aynı performansı alırsın.
- Yapımında yapay zekâ kullanılmıştır.
- OptiApp resmî değildir. OptiScaler ekibi yapmıyor ve desteklemiyor.

**Özellikler**
- Steam, Epic, GOG, Xbox, EA, Ubisoft ve Battle.net oyunlarını bulur. Diğer oyunları kendin ekleyebilirsin.
- OptiScaler'ı tek tıkla kurar, günceller ve kaldırır.
- Her oyunun başlıca OptiScaler ayarlarını oyunu açmadan değiştirir.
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
- 1.0 sürümü Black Myth: Wukong Benchmark Tool ile RTX 3080'de denendi. 1.1 ve 1.2 ile gelen özellikler gerçek oyunlarda değil, küçük test programlarıyla denendi. EA, Ubisoft ve Battle.net desteği kurulu bir oyunla denenmedi.

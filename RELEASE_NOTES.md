I love using OptiScaler, but installing it by hand in every game is a chore. So I designed a small app that does it for you.

![Your games as a wall of covers](https://raw.githubusercontent.com/neffiss/OptiApp/098a0164733a1d9750db81835d3322663c6574e1/docs/en/library.png)

![The page of one game](https://raw.githubusercontent.com/neffiss/OptiApp/098a0164733a1d9750db81835d3322663c6574e1/docs/en/game.png)

![OptiScaler presets and settings of a game](https://raw.githubusercontent.com/neffiss/OptiApp/098a0164733a1d9750db81835d3322663c6574e1/docs/en/settings.png)

![Crash analysis](https://raw.githubusercontent.com/neffiss/OptiApp/098a0164733a1d9750db81835d3322663c6574e1/docs/en/crash.png)

![PC check](https://raw.githubusercontent.com/neffiss/OptiApp/098a0164733a1d9750db81835d3322663c6574e1/docs/en/pc.png)

![Settings of the app](https://raw.githubusercontent.com/neffiss/OptiApp/098a0164733a1d9750db81835d3322663c6574e1/docs/en/app.png)

"Demo Game" in the pictures is a small test program.

**New in 1.3**
- **Linux support (new, please report problems):** finds your Steam games, and Epic and GOG games installed with Heroic. After installing OptiScaler it shows the launch option that Proton needs, with a button to copy it.
- **New look, drawn with [Rune](https://github.com/anomalyco/rune):** your last played game with its artwork on top, pages in the colour of each game's cover, and smooth transitions. It uses less memory than 1.2.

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

**How to use:** on Windows, download and run `OptiApp.exe`. On Linux, download and extract `OptiApp-linux-x64.tar.gz` and run `OptiApp`. Choose your game and press **Install OptiScaler**. In the game, turn on DLSS, FSR or XeSS and press the menu key shown in the app.

**Before you start**
- Do not use it in online games. Anti-cheat software may ban your account.
- The app is not signed yet, so Windows may show a "Windows protected your PC" warning. It is built by GitHub from the source code in this repository.
- **On Windows, only tested on Windows 11 (64-bit).**
- **On Linux, only tested on a virtual Ubuntu 22.04 screen with a made-up game,** not with a real game yet. Updating DLSS files, the FPS test, power plan, HDR, refresh rate and graphics card choice only exist on Windows.
- Version 1.0 was tested with the Black Myth: Wukong Benchmark Tool on an RTX 3080. The features added since then were tested with small test programs, not with real games yet. EA, Ubisoft and Battle.net support has not been tried with an installed game.

---

## Türkçe

OptiScaler'ı severek kullanıyorum ama her oyuna elle kurmak çok uğraştırıcı. Ben de bunu senin yerine yapan küçük bir uygulama tasarladım.

![Oyunların kapaklarıyla listesi](https://raw.githubusercontent.com/neffiss/OptiApp/098a0164733a1d9750db81835d3322663c6574e1/docs/tr/library.png)

![Bir oyunun sayfası](https://raw.githubusercontent.com/neffiss/OptiApp/098a0164733a1d9750db81835d3322663c6574e1/docs/tr/game.png)

![Bir oyunun OptiScaler ayarları](https://raw.githubusercontent.com/neffiss/OptiApp/098a0164733a1d9750db81835d3322663c6574e1/docs/tr/settings.png)

![Çökme analizi](https://raw.githubusercontent.com/neffiss/OptiApp/098a0164733a1d9750db81835d3322663c6574e1/docs/tr/crash.png)

![Bilgisayar kontrolü](https://raw.githubusercontent.com/neffiss/OptiApp/098a0164733a1d9750db81835d3322663c6574e1/docs/tr/pc.png)

![Uygulamanın ayarları](https://raw.githubusercontent.com/neffiss/OptiApp/098a0164733a1d9750db81835d3322663c6574e1/docs/tr/app.png)

Görüntülerdeki "Demo Game" küçük bir test programıdır.

**1.3 ile gelenler**
- **Linux desteği (yeni, sorunları bildir lütfen):** Steam oyunlarını ve Heroic ile kurulan Epic ve GOG oyunlarını bulur. OptiScaler'ı kurunca Proton'un istediği başlatma seçeneğini kopyalama düğmesiyle gösterir.
- **[Rune](https://github.com/anomalyco/rune) ile çizilen yeni arayüz:** En üstte son oynadığın oyun ve görseli, her oyunun kapak renginde sayfalar ve yumuşak geçişler. 1.2'den az bellek kullanır.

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

**Kullanımı:** Windows'ta `OptiApp.exe` dosyasını indirip çalıştır. Linux'ta `OptiApp-linux-x64.tar.gz` dosyasını indir, aç ve `OptiApp`'i çalıştır. Oyununu seç ve **OptiScaler'ı kur**'a bas. Oyunda DLSS, FSR veya XeSS'i aç ve uygulamada yazan menü tuşuna bas.

**Başlamadan önce**
- Online oyunlarda kullanma. Hile koruması hesabını banlayabilir.
- Uygulama henüz imzalı değil, bu yüzden Windows "Windows bilgisayarınızı korudu" uyarısı gösterebilir. Dosyayı GitHub, bu depodaki kaynak koddan derler.
- **Windows'ta yalnızca Windows 11'de (64 bit) test edildi.**
- **Linux'ta yalnızca sanal bir Ubuntu 22.04 ekranında, uydurma bir oyunla denendi;** henüz gerçek bir oyunla denenmedi. DLSS dosyalarını güncelleme, FPS ölçümü, güç planı, HDR, ekran hızı ve ekran kartı seçimi yalnızca Windows'ta var.
- 1.0 sürümü Black Myth: Wukong Benchmark Tool ile RTX 3080'de denendi. Sonradan gelen özellikler gerçek oyunlarda değil, küçük test programlarıyla denendi. EA, Ubisoft ve Battle.net desteği kurulu bir oyunla denenmedi.

![OptiApp: one-click setup, VRAM saver, OptiScaler manager, crash analysis, FPS test and save backups](https://raw.githubusercontent.com/neffiss/OptiApp/v1.4.0/docs/banner.png)

I love using OptiScaler, but installing it by hand in every game is a chore. So I designed a small app that does it for you.

![Your games as a wall of covers](https://raw.githubusercontent.com/neffiss/OptiApp/v1.4.0/docs/en/library.png)

![The page of one game](https://raw.githubusercontent.com/neffiss/OptiApp/v1.4.0/docs/en/game.png)

![The settings that one-click setup suggests](https://raw.githubusercontent.com/neffiss/OptiApp/v1.4.0/docs/en/setup.png)

![The VRAM saver of a game](https://raw.githubusercontent.com/neffiss/OptiApp/v1.4.0/docs/en/vram.png)

![OptiScaler presets and settings of a game](https://raw.githubusercontent.com/neffiss/OptiApp/v1.4.0/docs/en/settings.png)

![Crash analysis](https://raw.githubusercontent.com/neffiss/OptiApp/v1.4.0/docs/en/crash.png)

![PC check](https://raw.githubusercontent.com/neffiss/OptiApp/v1.4.0/docs/en/pc.png)

![Settings of the app](https://raw.githubusercontent.com/neffiss/OptiApp/v1.4.0/docs/en/app.png)

"Demo Game" in the pictures is a small test program.

**Fixed in 1.4.1:** the buttons on the "This PC" page that open Windows settings (display, Game Mode, graphics, storage) did nothing. They work now.

**New in 1.4**
- **VRAM saver (Windows):** OptiApp's own way to make DirectX 11, DirectX 12 and Vulkan games use less video memory. It is not based on OptiScaler and works without it. "Smart" changes nothing you can see while there is room, and steps in when the memory fills up. In the first room of Meltdown Crew on an RTX 3080, the "Strongest" setting used 1.6 GB instead of 2.5 GB. How much you gain depends on the game. [How it works and what we measured](https://github.com/neffiss/OptiApp#vram-saver)
- **One-click setup (Windows):** suggests settings that fit your graphics card, its memory, your screen and the game. You see the list first, and one button brings your earlier settings back.
- **Notes from the OptiScaler wiki:** what players wrote about each game: whether it works, which option to turn on and what to watch out for.
- **Choose the OptiScaler version:** an older stable one or an untested Nightly for a game.
- **Repair:** notices when a game update changed or deleted OptiScaler's files, and puts them back without losing your settings.
- **Start without OptiScaler,** to see whether a problem comes from it.
- **All OptiScaler settings** in a list you can search.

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
- Do not use OptiScaler or the VRAM saver in online games. Anti-cheat software may ban your account.
- The app is not signed yet, so Windows may show a "Windows protected your PC" warning. It is built by GitHub from the source code in this repository.
- **On Windows, only tested on Windows 11 (64-bit).**
- **On Linux, only tested on a virtual Ubuntu 22.04 screen with a made-up game,** not with a real game yet. Updating DLSS files, the FPS test, power plan, HDR, refresh rate and graphics card choice, the VRAM saver and one-click setup only exist on Windows.
- Version 1.0 was tested with the Black Myth: Wukong Benchmark Tool on an RTX 3080. The VRAM saver was tried in a few single-player games on the same RTX 3080, not on AMD or Intel cards. If the picture breaks or a game does not start, choose Off. The other features added since then, one-click setup too, were tested with small test programs, not with real games yet. EA, Ubisoft and Battle.net support has not been tried with an installed game.

---

## Türkçe

OptiScaler'ı severek kullanıyorum ama her oyuna elle kurmak çok uğraştırıcı. Ben de bunu senin yerine yapan küçük bir uygulama tasarladım.

![Oyunların kapaklarıyla listesi](https://raw.githubusercontent.com/neffiss/OptiApp/v1.4.0/docs/tr/library.png)

![Bir oyunun sayfası](https://raw.githubusercontent.com/neffiss/OptiApp/v1.4.0/docs/tr/game.png)

![Tek tuşla ayarın önerdiği ayarlar](https://raw.githubusercontent.com/neffiss/OptiApp/v1.4.0/docs/tr/setup.png)

![Bir oyunun VRAM tasarrufu](https://raw.githubusercontent.com/neffiss/OptiApp/v1.4.0/docs/tr/vram.png)

![Bir oyunun OptiScaler ayarları](https://raw.githubusercontent.com/neffiss/OptiApp/v1.4.0/docs/tr/settings.png)

![Çökme analizi](https://raw.githubusercontent.com/neffiss/OptiApp/v1.4.0/docs/tr/crash.png)

![Bilgisayar kontrolü](https://raw.githubusercontent.com/neffiss/OptiApp/v1.4.0/docs/tr/pc.png)

![Uygulamanın ayarları](https://raw.githubusercontent.com/neffiss/OptiApp/v1.4.0/docs/tr/app.png)

Görüntülerdeki "Demo Game" küçük bir test programıdır.

**1.4.1 ile düzelen:** Bilgisayar sayfasında Windows ayarlarını açan düğmeler (ekran, Oyun Modu, grafik, depolama) hiçbir şey yapmıyordu. Artık çalışıyorlar.

**1.4 ile gelenler**
- **VRAM tasarrufu (Windows):** DirectX 11, DirectX 12 ve Vulkan oyunlarının ekran kartı belleğini daha az kullanması için OptiApp'in kendi yöntemi. OptiScaler'a dayanmaz ve onsuz çalışır. "Akıllı", yer varken görüntüde hiçbir şeyi değiştirmez, bellek dolmaya yaklaşınca devreye girer. RTX 3080'de Meltdown Crew'un ilk odasında "En fazla" ayarı 2,5 GB yerine 1,6 GB kullandı. Kazanç oyuna göre değişir. [Nasıl çalışır, neler ölçtük](https://github.com/neffiss/OptiApp/blob/main/README.tr.md#vram-tasarrufu)
- **Tek tuşla ayarla (Windows):** Ekran kartına, belleğine, monitörüne ve oyuna uygun ayarları önerir. Önce listeyi görürsün, tek düğmeyle önceki ayarlarına dönersin.
- **OptiScaler wiki notları:** Oyuncuların her oyun için yazdıkları: çalışıp çalışmadığı, hangi seçeneğin açılacağı ve nelere dikkat edileceği.
- **OptiScaler sürümünü seçme:** Oyun için eski bir kararlı sürüm ya da denenmemiş bir Nightly.
- **Onarma:** Oyun güncellemesi OptiScaler'ın dosyalarını değiştirir ya da silerse fark eder, ayarlarını koruyarak yerine koyar.
- **OptiScaler'sız başlatma:** Sorunun ondan gelip gelmediğini görmen için.
- **Bütün OptiScaler ayarları** aramalı bir listede.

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
- OptiScaler'ı ve VRAM tasarrufunu online oyunlarda kullanma. Hile koruması hesabını banlayabilir.
- Uygulama henüz imzalı değil, bu yüzden Windows "Windows bilgisayarınızı korudu" uyarısı gösterebilir. Dosyayı GitHub, bu depodaki kaynak koddan derler.
- **Windows'ta yalnızca Windows 11'de (64 bit) test edildi.**
- **Linux'ta yalnızca sanal bir Ubuntu 22.04 ekranında, uydurma bir oyunla denendi;** henüz gerçek bir oyunla denenmedi. DLSS dosyalarını güncelleme, FPS ölçümü, güç planı, HDR, ekran hızı, ekran kartı seçimi, VRAM tasarrufu ve tek tuşla ayar yalnızca Windows'ta var.
- 1.0 sürümü Black Myth: Wukong Benchmark Tool ile RTX 3080'de denendi. VRAM tasarrufu aynı RTX 3080'de birkaç tek kişilik oyunda denendi, AMD ve Intel kartlarda denenmedi. Görüntü bozulur ya da oyun açılmazsa Kapalı'yı seç. Tek tuşla ayar dâhil, sonradan gelen diğer özellikler gerçek oyunlarda değil, küçük test programlarıyla denendi. EA, Ubisoft ve Battle.net desteği kurulu bir oyunla denenmedi.

# OptiApp: Windows ve Linux için VRAM tasarrufu ve OptiScaler yöneticisi

![OptiApp: one-click setup, VRAM saver, OptiScaler manager, crash analysis, FPS test and save backups](docs/banner.png)

[English](README.md)

OptiApp, [OptiScaler](https://github.com/optiscaler/OptiScaler) için resmî olmayan bir Windows ve Linux yöneticisidir. OptiScaler'ı oyunlarına kurar, günceller ve kaldırır; elle dosya kopyalaman gerekmez. OptiScaler; DLSS, FSR ya da XeSS destekleyen bir oyunda başka bir görüntü ölçekleyici kullanmanı sağlar, örneğin AMD ve Intel ekran kartlarında DLSS yerine FSR 4 ya da XeSS. Kare üretimi (FG) de ekleyebilir.

OptiScaler'ı severek kullanıyorum ama her oyuna elle kurmak çok uğraştırıcı, ben de bu küçük uygulamayı tasarladım. OptiScaler'da hiçbir değişiklik yapmaz: resmî dosyaları indirip oyunun klasörüne koyar, yani elle kurulumla aynı performansı alırsın. Yapımında yapay zekâ kullanılmıştır.

OptiApp, OptiScaler kurucusu olarak başladı. Artık kendi teknolojisi de var: ekran kartının belleğini dolduran oyunlar için [VRAM tasarrufu](#vram-tasarrufu). OptiScaler'a dayanmaz ve onsuz çalışır.

OptiApp'i OptiScaler ekibi yapmıyor ve desteklemiyor. OptiApp sorunlarını onlara değil, buraya bildir.

![Oyunların kapaklarıyla listesi](docs/tr/library.png)

![Bir oyunun sayfası](docs/tr/game.png)

![Tek tuşla ayarın önerdiği ayarlar](docs/tr/setup.png)

![Bir oyunun VRAM tasarrufu](docs/tr/vram.png)

![Bir oyunun OptiScaler ayarları](docs/tr/settings.png)

![Çökme analizi](docs/tr/crash.png)

![Bilgisayar kontrolü](docs/tr/pc.png)

![Uygulamanın ayarları](docs/tr/app.png)

Görüntülerdeki "Demo Game" küçük bir test programıdır.

## Neler yapar

- Steam, Epic, GOG, Xbox, EA, Ubisoft ve Battle.net oyunlarını bulur. Linux'ta Steam oyunlarını ve Heroic ile kurulan Epic ve GOG oyunlarını bulur. Diğer oyunları `.exe` dosyasını seçerek ekleyebilirsin.
- Oyunda DLSS, FSR, XeSS ve kare üretimi dosyası olup olmadığını gösterir.
- Oyunda hile koruması varsa uyarır.
- Oyuncuların [OptiScaler wiki'sinde](https://github.com/optiscaler/OptiScaler/wiki/Compatibility-List) oyun için yazdıklarını gösterir: çalışıp çalışmadığı, hangi seçeneğin açılacağı ve nelere dikkat edileceği.
- OptiScaler'ın son kararlı sürümünü resmî GitHub sayfasından indirir ve SHA-256 özetini doğrular.
- Değiştirdiği her oyun dosyasını yedekler, OptiScaler'ı kaldırınca geri yükler.
- OptiScaler menüsünü açan tuşu seçtirir; Insert tuşu olmayan klavyeler için.
- Her oyunun başlıca OptiScaler ayarlarını oyunu açmadan değiştirir: görüntü ölçekleyici, görüntü kalitesi, DLSS modeli, kare üretimi, keskinlik, FPS sınırı, V-Sync ve FPS göstergesi. Ayarları diğer oyunlarına uygulayabilir ya da varsayılana döndürebilirsin. Diğer bütün ayarlar aramalı bir listededir.
- **Tek tuşla ayarla (yeni, Windows):** Ekran kartına, belleğine, ana monitörüne ve oyunun dosyalarına bakıp OptiScaler ayarlarını ve VRAM tasarrufunu önerir. Bir şey değişmeden önce listeyi görürsün, tek düğmeyle önceki ayarlarına dönersin. OptiScaler ayarları için önce OptiScaler kurulu olmalı.
- Bu ayarlar için hazır seçenekler ve arkadaşınla paylaşabileceğin kısa bir kod sunar.
- Oyunlarını başlatır, saatin yanındaki simgeden de. Listede arayabilir, filtreleyebilir, favori seçebilir ve oyun gizleyebilirsin.
- Yeni OptiScaler sürümü çıkınca haber verir ve ayarlarını koruyarak günceller.
- Oyun için eski bir kararlı sürümü ya da denenmemiş bir Nightly sürümü seçtirir, sen değiştirene kadar o sürümde kalır.
- Oyun güncellemesi OptiScaler'ın dosyalarını değiştirir ya da silerse fark eder ve ayarlarını koruyarak onarır.
- Sorunun OptiScaler'dan gelip gelmediğini görmen için oyunu OptiScaler'sız başlatır.

OptiScaler dışında da işe yarar (bazıları [yalnızca Windows'ta](#linux)):

- **Çökmeler:** Oyunu seçince ve oyun kapanınca son 30 günün çökme raporlarını kendiliğinden bulur ve olası nedeni açıklar. Windows kayıtlarını, Unreal ve Unity oyunlarının raporlarını okur. Nedenler tahmindir.
- **DLSS, FSR ve XeSS dosyaları:** Oyunun kendi dosyalarını en yeni resmî sürüme günceller, istersen eskisini geri yükler.
- **Oyun açıkken:** Yüksek performans güç planına geçer, HDR'ı açar ya da ekran hızını değiştirir; oyun kapanınca geri alır. Her oyunun ekran kartını da seçebilirsin.
- **VRAM tasarrufu (yeni):** DirectX 11, DirectX 12 ve Vulkan oyunlarının kullandığı ekran kartı belleğini OptiApp'in kendi yöntemiyle azaltır. [Nasıl çalışır?](#vram-tasarrufu)
- **FPS ölçümü:** Bir dakika boyunca ortalama FPS'i, %1 düşük değerini ve oyunun kullandığı VRAM'i ölçer, öncekilerle karşılaştırır. FPS'i Intel'in PresentMon aracı ölçer.
- **Kayıtlar:** Ludusavi listesindeki oyunların kayıtlarını yedekler ve geri yükler.
- **Bilgisayar kontrolü:** Sürücü, ekran hızı, GPU zamanlaması, Oyun Modu, bellek, diskler, Visual C++ ve DirectX dosyaları. Shader önbelleğini de temizleyebilir.

**OptiScaler'ı ve VRAM tasarrufunu online oyunlarda kullanma.** Hile koruması hesabını banlayabilir. OptiApp her korumayı tespit edemez.

## VRAM tasarrufu

Oyun ekran kartındakinden fazla bellek isteyince Windows bir kısmını bilgisayarın çok daha yavaş belleğine taşır ve oyun takılmaya başlar. VRAM tasarrufu oyunun o noktaya gelmesini önlemeye çalışır. OptiScaler gerekmez, her oyun için Performans sayfasından seçilir.

**Akıllı (önerilen)**, yer varken görüntüde hiçbir şeyi değiştirmez, bellek doldukça iki şey yapar:

1. **Dokuları küçültür.** Oyunlar her dokuyu birkaç boyutta tutar. Yeni yüklenen dokuların en büyük boyutuna bellek ayrılmaz: oyun kullanabileceği belleğin %70'ini doldurunca 2048, %80'inde 1024, %95'inde 512 pikselden büyük olanlara. Önceden yüklenmiş dokular olduğu gibi kalır.
2. **Boş belleği taşır (DirectX 12).** Bazı oyunlar büyük bloklar ayırıp çoğunu boş bırakır. %80'den sonra, boş kalan parçalar bilgisayarın belleğine (RAM) taşınır, en fazla 0,7 GB. Bu sıkıştırma değil taşımadır: RAM kullanımın aynı miktarda artar. Ne kadar yer açacağı oyuna bağlıdır, birçok oyunda hiç açmayabilir.

**Hafif, Dengeli, En fazla ve Aşırı** dokuları her zaman 4096, 2048, 1024 ya da 512 pikselle sınırlar, yakındaki yüzeylerin keskinliği azalır. Hafif dışındakiler ayrıca oyuna kartın belleğini daha az gösterir, Unreal Engine 5 oyunlarında gölgelere ve geometriye daha az bellek ayırır.

10 GB'lık tek bir RTX 3080'de ölçtüklerimiz:

| Oyun ya da program | Ayar | Korumasız | Korumayla |
|---|---|---|---|
| Monster Hunter Wilds demosu, birer turun ortalaması | En fazla | 7,5 GB | 5,5 GB |
| Monster Hunter Wilds demosu, birer turun ortalaması | Aşırı | 7,5 GB | 5,3 GB, gözle görülür bulanık |
| Meltdown Crew, ilk oda | En fazla | 2,5 GB | 1,6 GB |
| Standard Procedures, menü, DirectX 12 | En fazla | 1163 MB | 844 MB |
| Standard Procedures, menü, Vulkan | En fazla | 933 MB | 677 MB |
| Kartı taşıran test programı, DirectX 12 | Akıllı | kare başına 76 ms | yaklaşık 6 ms |
| Kartı taşıran test programı, DirectX 11 | Akıllı | kare başına 72 ms | yaklaşık 6 ms |

Boş belleği taşımak Monster Hunter Wilds demosunda 704 MB yer açtı. Oyunda dururken ortalama, taşımayla da taşımasız da 72 FPS'ti. Bu, kartın dolmasını beklemeyen bir deneme sürümüydü.

Bilmen gerekenler:

- Wilds'ta En fazla ile gelen kazancın çoğu, oyunun kendi doku ayarını düşürmesinden geldi. Sen yeniden yükseltene kadar oyun o ayarda kalır.
- Akıllı, kartı kendi başına dolduran gerçek bir oyunda ve AMD ya da Intel kartlarda henüz denenmedi. Ortalama FPS'i ölçtük, kısa takılmaları değil.
- Oyun bir parçayı tam taşındığı anda kullanmaya başlarsa görüntü bir saniyeye kadar bozulabilir. Biz görmedik. Görüntü bozulursa ya da oyun açılmazsa Kapalı'yı seç ve [bildir](https://github.com/neffiss/OptiApp/issues).
- DirectX 10 ya da daha eskisini ve OpenGL kullanan oyunlarda etkisi yoktur.
- Online oyunlarda kullanma: hile koruması hesabını banlayabilir.

## Kurulum ve kaldırma

**Windows:** Yalnızca Windows 11'de (64 bit) test edildi. [Releases sayfasından](https://github.com/neffiss/OptiApp/releases/latest) `OptiApp.exe` dosyasını indirip çalıştır. Uygulama henüz imzalı değil, bu yüzden Windows "Windows bilgisayarınızı korudu" uyarısı gösterebilir.

Kaldırmak için önce OptiScaler kurduğun her oyunun OptiScaler sekmesindeki **Kaldır** düğmesini kullan. DLSS, FSR ya da XeSS dosyalarını güncellediysen onları da geri yükle, VRAM tasarrufunu açtığın oyunlarda da kapat. Sonra `OptiApp.exe` dosyasını ve `%LOCALAPPDATA%\OptiApp` klasörünü sil. Kayıt yedeklerin sen silene kadar `Belgeler\OptiApp Saves` klasöründe kalır.

### Linux

**Linux desteği yeni.** Yalnızca sanal bir Ubuntu 22.04 ekranında, uydurma bir Steam oyunuyla denendi; henüz gerçek bir oyunla denenmedi. Çalışan ve çalışmayan şeyleri [buradan](https://github.com/neffiss/OptiApp/issues) bildirebilirsin.

[Releases sayfasından](https://github.com/neffiss/OptiApp/releases/latest) `OptiApp-linux-x64.tar.gz` dosyasını indir, aç ve `OptiApp`'i çalıştır. 64 bit bir bilgisayar, OpenSSL 3 ve libxkbcommon gerekir; güncel masaüstü dağıtımlarında ikisi de bulunur.

Proton, aksi söylenmedikçe kendi dosyalarını yükler. OptiScaler'ı kurunca uygulama `WINEDLLOVERRIDES=dxgi=n,b %command%` gibi bir satır ve onu kopyalayan bir düğme gösterir. Steam'de bunu oyunun **Özellikler > Başlatma Seçenekleri** alanına yapıştır. Heroic'te oyunun ayarlarında ortam değişkeni olarak ekle.

Şunlar yalnızca Windows'ta var: DLSS, FSR ve XeSS dosyalarını güncelleme, VRAM tasarrufu, tek tuşla ayar, FPS ölçümü, güç planı, HDR, ekran hızı, ekran kartı seçimi, Windows'un çökme kayıtları ve bilgisayar kontrolünün çoğu.

Uygulama verilerini `~/.local/share/OptiApp` klasöründe tutar.

Gizlilik, kod imzalama ve derleme bilgileri [İngilizce sayfada](README.md).

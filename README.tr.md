# OptiApp: Windows ve Linux için OptiScaler kurucu ve yönetici

[English](README.md)

OptiApp, [OptiScaler](https://github.com/optiscaler/OptiScaler) için resmî olmayan bir Windows ve Linux yöneticisidir. OptiScaler'ı oyunlarına kurar, günceller ve kaldırır; elle dosya kopyalaman gerekmez. OptiScaler; DLSS, FSR ya da XeSS destekleyen bir oyunda başka bir görüntü ölçekleyici kullanmanı sağlar, örneğin AMD ve Intel ekran kartlarında DLSS yerine FSR 4 ya da XeSS. Kare üretimi (FG) de ekleyebilir.

OptiScaler'ı severek kullanıyorum ama her oyuna elle kurmak çok uğraştırıcı, ben de bu küçük uygulamayı tasarladım. OptiScaler'da hiçbir değişiklik yapmaz: resmî dosyaları indirip oyunun klasörüne koyar, yani elle kurulumla aynı performansı alırsın. Yapımında yapay zekâ kullanılmıştır.

OptiApp'i OptiScaler ekibi yapmıyor ve desteklemiyor. OptiApp sorunlarını onlara değil, buraya bildir.

![Oyunların kapaklarıyla listesi](docs/tr/library.png)

![Bir oyunun sayfası](docs/tr/game.png)

![Bir oyunun OptiScaler ayarları](docs/tr/settings.png)

![Çökme analizi](docs/tr/crash.png)

![Bilgisayar kontrolü](docs/tr/pc.png)

![Uygulamanın ayarları](docs/tr/app.png)

Görüntülerdeki "Demo Game" küçük bir test programıdır.

## Neler yapar

- Steam, Epic, GOG, Xbox, EA, Ubisoft ve Battle.net oyunlarını bulur. Linux'ta Steam oyunlarını ve Heroic ile kurulan Epic ve GOG oyunlarını bulur. Diğer oyunları `.exe` dosyasını seçerek ekleyebilirsin.
- Oyunda DLSS, FSR, XeSS ve kare üretimi dosyası olup olmadığını gösterir.
- Oyunda hile koruması varsa uyarır.
- OptiScaler'ın son kararlı sürümünü resmî GitHub sayfasından indirir ve SHA-256 özetini doğrular.
- Değiştirdiği her oyun dosyasını yedekler, OptiScaler'ı kaldırınca geri yükler.
- OptiScaler menüsünü açan tuşu seçtirir; Insert tuşu olmayan klavyeler için.
- Her oyunun başlıca OptiScaler ayarlarını oyunu açmadan değiştirir: görüntü ölçekleyici, görüntü kalitesi, DLSS modeli, kare üretimi, keskinlik, FPS sınırı, V-Sync ve FPS göstergesi. Ayarları diğer oyunlarına uygulayabilir ya da varsayılana döndürebilirsin.
- Bu ayarlar için hazır seçenekler ve arkadaşınla paylaşabileceğin kısa bir kod sunar.
- Oyunlarını başlatır, saatin yanındaki simgeden de. Listede arayabilir, filtreleyebilir, favori seçebilir ve oyun gizleyebilirsin.
- Yeni OptiScaler sürümü çıkınca haber verir ve ayarlarını koruyarak günceller.

OptiScaler dışında da işe yarar (bazıları [yalnızca Windows'ta](#linux)):

- **Çökmeler:** Oyunu seçince ve oyun kapanınca son 30 günün çökme raporlarını kendiliğinden bulur ve olası nedeni açıklar. Windows kayıtlarını, Unreal ve Unity oyunlarının raporlarını okur. Nedenler tahmindir.
- **DLSS, FSR ve XeSS dosyaları:** Oyunun kendi dosyalarını en yeni resmî sürüme günceller, istersen eskisini geri yükler.
- **Oyun açıkken:** Yüksek performans güç planına geçer, HDR'ı açar ya da ekran hızını değiştirir; oyun kapanınca geri alır. Her oyunun ekran kartını da seçebilirsin.
- **FPS ölçümü:** Intel'in PresentMon aracıyla bir dakika boyunca ortalama FPS'i ve %1 düşük değerini ölçer, öncekilerle karşılaştırır.
- **Kayıtlar:** Ludusavi listesindeki oyunların kayıtlarını yedekler ve geri yükler.
- **Bilgisayar kontrolü:** Sürücü, ekran hızı, GPU zamanlaması, Oyun Modu, bellek, diskler, Visual C++ ve DirectX dosyaları. Shader önbelleğini de temizleyebilir.

**OptiScaler'ı online oyunlarda kullanma.** Hile koruması hesabını banlayabilir. OptiApp her korumayı tespit edemez.

## Kurulum ve kaldırma

**Windows:** Yalnızca Windows 11'de (64 bit) test edildi. [Releases sayfasından](https://github.com/neffiss/OptiApp/releases/latest) `OptiApp.exe` dosyasını indirip çalıştır. Uygulama henüz imzalı değil, bu yüzden Windows "Windows bilgisayarınızı korudu" uyarısı gösterebilir.

Kaldırmak için önce OptiScaler kurduğun her oyunun OptiScaler sekmesindeki **Kaldır** düğmesini kullan. DLSS, FSR ya da XeSS dosyalarını güncellediysen onları da geri yükle. Sonra `OptiApp.exe` dosyasını ve `%LOCALAPPDATA%\OptiApp` klasörünü sil. Kayıt yedeklerin sen silene kadar `Belgeler\OptiApp Saves` klasöründe kalır.

### Linux

**Linux desteği yeni.** Yalnızca sanal bir Ubuntu 22.04 ekranında, uydurma bir Steam oyunuyla denendi; henüz gerçek bir oyunla denenmedi. Çalışan ve çalışmayan şeyleri [buradan](https://github.com/neffiss/OptiApp/issues) bildirebilirsin.

[Releases sayfasından](https://github.com/neffiss/OptiApp/releases/latest) `OptiApp-linux-x64.tar.gz` dosyasını indir, aç ve `OptiApp`'i çalıştır. 64 bit bir bilgisayar, OpenSSL 3 ve libxkbcommon gerekir; güncel masaüstü dağıtımlarında ikisi de bulunur.

Proton, aksi söylenmedikçe kendi dosyalarını yükler. OptiScaler'ı kurunca uygulama `WINEDLLOVERRIDES=dxgi=n,b %command%` gibi bir satır ve onu kopyalayan bir düğme gösterir. Steam'de bunu oyunun **Özellikler > Başlatma Seçenekleri** alanına yapıştır. Heroic'te oyunun ayarlarında ortam değişkeni olarak ekle.

Şunlar yalnızca Windows'ta var: DLSS, FSR ve XeSS dosyalarını güncelleme, FPS ölçümü, güç planı, HDR, ekran hızı, ekran kartı seçimi, Windows'un çökme kayıtları ve bilgisayar kontrolünün çoğu.

Uygulama verilerini `~/.local/share/OptiApp` klasöründe tutar.

Gizlilik, kod imzalama ve derleme bilgileri [İngilizce sayfada](README.md).

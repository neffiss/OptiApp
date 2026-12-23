# OptiApp

[English](README.md)

OptiApp, [OptiScaler](https://github.com/optiscaler/OptiScaler) için resmî olmayan bir Windows yöneticisidir. OptiScaler'ı oyunlarına kurar, günceller ve kaldırır; elle dosya kopyalaman gerekmez.

OptiScaler'ı severek kullanıyorum ama her oyuna elle kurmak çok uğraştırıcı, ben de bu küçük uygulamayı tasarladım. OptiScaler'da hiçbir değişiklik yapmaz: resmî dosyaları indirip oyunun klasörüne koyar, yani elle kurulumla aynı performansı alırsın. Yapımında yapay zekâ kullanılmıştır.

OptiApp'i OptiScaler ekibi yapmıyor ve desteklemiyor. OptiApp sorunlarını onlara değil, buraya bildir.

## Neler yapar

- Steam, Epic ve GOG oyunlarını bulur. Diğer oyunları `.exe` dosyasını seçerek ekleyebilirsin.
- Oyunda DLSS, FSR, XeSS ve kare üretimi dosyası olup olmadığını gösterir.
- Oyunda hile koruması varsa uyarır.
- OptiScaler'ın son kararlı sürümünü resmî GitHub sayfasından indirir ve SHA-256 özetini doğrular.
- Değiştirdiği her oyun dosyasını yedekler, OptiScaler'ı kaldırınca geri yükler.
- OptiScaler menüsünü açan tuşu seçtirir; Insert tuşu olmayan klavyeler için.
- Her oyunun başlıca OptiScaler ayarlarını oyunu açmadan değiştirir: görüntü ölçekleyici, görüntü kalitesi, DLSS modeli, kare üretimi, keskinlik, FPS sınırı, V-Sync ve FPS göstergesi. Ayarları diğer oyunlarına uygulayabilir ya da varsayılana döndürebilirsin.
- Oyunlarını başlatır, listede arama yapar.
- Yeni OptiScaler sürümü çıkınca haber verir ve ayarlarını koruyarak günceller.

**OptiScaler'ı online oyunlarda kullanma.** Hile koruması hesabını banlayabilir. OptiApp her korumayı tespit edemez.

## Kurulum ve kaldırma

**Yalnızca Windows 11'de (64 bit) test edildi.**

[Releases sayfasından](https://github.com/neffiss/OptiApp/releases/latest) `OptiApp.exe` dosyasını indirip çalıştır. Uygulama henüz imzalı değil, bu yüzden Windows "Windows bilgisayarınızı korudu" uyarısı gösterebilir.

Kaldırmak için önce OptiScaler kurduğun oyunlarda **Kaldır** düğmesini kullan. Sonra `OptiApp.exe` dosyasını ve `%LOCALAPPDATA%\OptiApp` klasörünü sil.

Gizlilik, kod imzalama ve derleme bilgileri [İngilizce sayfada](README.md).

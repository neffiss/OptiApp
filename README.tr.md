# OptiApp

[English](README.md)

OptiApp, [OptiScaler](https://github.com/optiscaler/OptiScaler) için resmî olmayan bir Windows yöneticisidir. OptiScaler'ı oyunlarına kurar, günceller ve kaldırır; elle dosya kopyalaman gerekmez.

OptiApp'i OptiScaler ekibi yapmıyor ve desteklemiyor. OptiApp sorunlarını onlara değil, buraya bildir.

## Neler yapar

- Steam, Epic ve GOG oyunlarını bulur. Diğer oyunları `.exe` dosyasını seçerek ekleyebilirsin.
- Oyunda DLSS, FSR, XeSS ve kare üretimi dosyası olup olmadığını gösterir.
- Oyunda hile koruması varsa uyarır.
- OptiScaler'ın son kararlı sürümünü resmî GitHub sayfasından indirir ve SHA-256 özetini doğrular.
- Değiştirdiği her oyun dosyasını yedekler, OptiScaler'ı kaldırınca geri yükler.
- OptiScaler menüsünü açan tuşu seçtirir; Insert tuşu olmayan klavyeler için.
- Yeni OptiScaler sürümü çıkınca haber verir ve ayarlarını koruyarak günceller.

**OptiScaler'ı online oyunlarda kullanma.** Hile koruması hesabını banlayabilir. OptiApp her korumayı tespit edemez.

## Kurulum ve kaldırma

Windows 11, 64 bit. Windows 10'da denenmedi.

Releases sayfasından `OptiApp.exe` dosyasını indirip çalıştır.

Kaldırmak için önce OptiScaler kurduğun oyunlarda **Kaldır** düğmesini kullan. Sonra `OptiApp.exe` dosyasını ve `%LOCALAPPDATA%\OptiApp` klasörünü sil.

Gizlilik, kod imzalama ve derleme bilgileri [İngilizce sayfada](README.md).

---
type: record
status: historical
scope: trials
---

# Release card authoring ve yayın kanıtı

Bu kayıt 10 Ekim üretimini ve 21 Ekim history/adoption aktarımının yerel kanıtlarını korur; güncel kapı veya kanal sonucu değildir. Çalışma deposunun artifacts/private kanıtları bağımsız kaynak klonuna dahil olmayabilir. Güncel kullanım [repo rehberindedir](../README.md).

**21 Ekim sürüm kimliği dönüşümü.** Bu belgedeki tarihli Desen ürün numaraları kurucunun açık isteğiyle `0.x` geliştirme kataloğuna eşlendi. Bu yeni kimliklerle yeniden test veya public yayın yapılmış sayılmaz; hash, tarih ve ham kanıtlar özgün baytları anlatır. [Dönüşüm kaydı ve özgün belge hash’leri](../../../../../artifacts/20261021-development-versioning/history-document-originals/catalog.json) eski kimlikleri korur.

## Korunan eski kaynak ve kanıtlar

Eski `project/` artık etkin tasarım kaynağı değildir. Bütün kaynak ve geçmişi operasyonu yapan makinenin `original-project-exports/release-card` arşivinde, özel kurtarma kopyası da aynı makinenin recovery alanında korunur. `original-project-exports.json` dosya/hash makbuzu arşivin orijinal yedekle eşliğini; `adopted-history-preservation.json` history makbuzu hesaba alınan değişmez geçmişi gösterir. Bunlar operatörün kanıt kimlikleridir; bu bağımsız repoda bir parent klasör veya kurtarma yedeği aranmaz.

Eski `target/` kanıtlarının yeni konumu:

| Eski ad | Korunan dosya |
| --- | --- |
| `target/package-created-ui-publish.png` | Operatör arşivindeki `legacy-target/package-created-ui-publish.png` |
| `target/package-created-ui-run.png` | Operatör arşivindeki `legacy-target/package-created-ui-run.png` |
| `target/npm-beta7-public-pull-proof.json` | Operatör arşivindeki `legacy-target/npm-beta7-public-pull-proof.json` |

Tam eski/yeni yol eşliği operatörün `target-retirement-pathmap.json` makbuzundadır. Aşağıdaki tarihsel metindeki `target/` adları bu eski konumu anlatır. Arşiv adları taşınabilir kaynak reposunun dosya bağımlılıkları değildir.

## 10 Ekim aşamasının tarihsel kanıtı

- Tam kontrol kapısı geçti; üç kendini yeniden kurma testi, 33 npm testi ve ayrı macOS pencere smoke kontrolü başarılıydı. Bağımsız inceleme kaynak, kayıt geçmişi ve ekran kanıtlarını doğruladı.
- Chrome'da New project, page/Thing ekleme, sağ panelden görünüm ve tıklama davranışı oluşturma yapıldı.
- App'in Save project seçicisinde bu proje kökü seçildi; gerçek `desen.package` ve `history/` oluştu.
- App Publish `desen/release-card@0.0.1` yayımladı; Copy command gerçek yerel makbuzdan üretildi.
- Yeni npm CLI ile boş geliştirici klasörüne çekilen iki kaynak dosyası, App'in kaydettiği kaynakla byte olarak aynıydı.
- Hazırlanan 0.1.0-dev.6 tarball'ı npm ile makinedeki `desen` komutuna kuruldu; `desen run` çekilmiş tasarımı açtı. Gerçek tarayıcı tıklaması butonu yeşile ve metni “Çalışıyor — tekrar dene”ye çevirdi. Ekran kanıtları `target/package-created-ui-publish.png` ve `target/package-created-ui-run.png` içindedir. 0.1.0-dev.6 public npm'de yayımlandı; resmi kurulumdaki 17 dosya test edilen tarball ile aynıydı. Yayımlanan npm sürümüyle boş klasöre yapılan çekiş App kaynağıyla byte olarak aynıydı ve gerçek checker geçti.
- Repo kökü düzeni 0.1.0-dev.7 ile doğrulandı: 36 npm testi ve bağımsız inceleme geçti; üç yeni regresyon eski commit'te başarısızdı. 0.1.0-dev.7 npm'de yayımlandı; `beta` etiketi ve paket özeti doğrulandı. Resmi kurulumun 17 dosyası test edilen paketle aynıydı. Boş klasöre gerçek `release-card@0.0.2` çekişi yalnız `desen.package/` ve `bindings.json` üretti. Kaynaklar App'ten yayımlanan arşivle byte olarak aynıydı; `desen check` geçti. Geliştirici binding iskeletinin boş değerleri korunur. Kanıt `target/npm-beta7-public-pull-proof.json` içindedir.

Eski `/npm-trial/` statik runtime ve elle hazırlanmış kaynak örneği kaldırıldı. Kurucunun eski değişiklikleriyle kayıt geçmişinin tamamı depo dışındaki `DesenProject-backups/release-card-20261010-130033/` yedeğinde korunur. Eski betik binding endpoint'ini kendisi yazıyordu; bu, geliştirici bağlantısıydı ve npm `run` tarafından bulunmuş bir App adresi değildi.

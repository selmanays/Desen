# App içinde oluşturulan yayın denemesi

Örnek boş **New project** ile App arayüzünde oluşturuldu. Paket kimliği bu pencerede `desen/release-card` olarak yazıldı; görünüm ve buton davranışı Properties panelinden kuruldu. Tasarım dosyaları sonradan elle tamamlanmadı.

## Tasarımcı

1. Port 8000'de App'i aç.
2. **Open project** ile `trials/release-card/project/` klasörünü seç.
3. Başlığı veya rengi değiştir. **Save now** aynı klasöre kaydeder; otomatik kayıt da aynı geçmişi kullanır.
4. **Publish** içinde kayıtlı revision'ı seçip yayımla. **Copy command** çıktısını geliştiriciye ver.

```text
project/
  desen.package/
    package.dsn
    pages/release-card.dsn
  history/
    index.json
    revisions/
    objects/
```

`history/` kayıt mekanizmasının geçmişidir; tasarım kaynağına veya yayın arşivine katılmaz. Kaynak iki `.dsn` dosyasıdır. Buton gövdesi ve metni ayrı Thing'lerdir. Tıklama butonun kendi durumunu değiştirir; rengi yeşil, metni “Çalışıyor — tekrar dene” olur. Bu örnek harici backend istemez; ilk çekişin binding iskeletinde API ve actions boş kalır.

## Geliştirici

App'ten kopyalanan komutu kendi reposunda çalıştır:

```sh
desen pull desen/release-card --registry "http://127.0.0.1:8000/"
desen run
```

Yerel yayın adresi aynı cihazdaki servis içindir. Public servis kurulduğunda `https://desen.run/` varsayılanından yayın çekilir ve App yalnız `desen pull desen/release-card` gösterir. `desen.app` editörün adresidir; yayın servisi değildir.

Yeni çekiş doğrudan repo kökünde `desen.package/` ve `bindings.json` üretir. Paket sahibinin ve adının kaydı `package.dsn` içindedir; fazladan kimlik klasörü oluşturulmaz. `desen run` adresini terminale yazar. 8000 doluysa geliştirici açıkça `--port 3000` seçebilir.

## Bu turun kanıtı

- Tam kontrol kapısı geçti; üç kendini yeniden kurma testi, 33 npm testi ve ayrı macOS pencere smoke kontrolü başarılıydı. Bağımsız inceleme kaynak, kayıt geçmişi ve ekran kanıtlarını doğruladı.
- Chrome'da New project, page/Thing ekleme, sağ panelden görünüm ve tıklama davranışı oluşturma yapıldı.
- App'in Save project seçicisinde bu proje kökü seçildi; gerçek `desen.package` ve `history/` oluştu.
- App Publish `desen/release-card@1.0.0` yayımladı; Copy command gerçek yerel makbuzdan üretildi.
- Yeni npm CLI ile boş geliştirici klasörüne çekilen iki kaynak dosyası, App'in kaydettiği kaynakla byte olarak aynıydı.
- Hazırlanan beta.6 tarball'ı npm ile makinedeki `desen` komutuna kuruldu; `desen run` çekilmiş tasarımı açtı. Gerçek tarayıcı tıklaması butonu yeşile ve metni “Çalışıyor — tekrar dene”ye çevirdi. Ekran kanıtları `target/package-created-ui-publish.png` ve `target/package-created-ui-run.png` içindedir. Beta.6 public npm'de yayımlandı; resmi kurulumdaki 17 dosya test edilen tarball ile aynıydı. Yayımlanan npm sürümüyle boş klasöre yapılan çekiş App kaynağıyla byte olarak aynıydı ve gerçek checker geçti.
- Repo kökü düzeni beta.7 ile doğrulandı: 36 npm testi ve bağımsız inceleme geçti; üç yeni regresyon eski commit'te başarısızdı. Beta.7 npm'de yayımlandı; `beta` etiketi ve paket özeti doğrulandı. Resmi kurulumun 17 dosyası test edilen paketle aynıydı. Boş klasöre gerçek `release-card@1.0.1` çekişi yalnız `desen.package/` ve `bindings.json` üretti. Kaynaklar App'ten yayımlanan arşivle byte olarak aynıydı; `desen check` geçti. Geliştirici binding iskeletinin boş değerleri korunur. Kanıt `target/npm-beta7-public-pull-proof.json` içindedir.

Eski `/npm-trial/` statik runtime ve elle hazırlanmış kaynak örneği kaldırıldı. Kurucunun eski değişiklikleriyle kayıt geçmişinin tamamı depo dışındaki `DesenProject-backups/release-card-20261010-130033/` yedeğinde korunur. Eski betik binding endpoint'ini kendisi yazıyordu; bu, geliştirici bağlantısıydı ve npm `run` tarafından bulunmuş bir App adresi değildi.

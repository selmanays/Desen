# App → yayın → npm denemesi

Bu örnek, Desen App’in kendi tasarımından bağımsızdır. Kartın görünümü, buton şablonu ve yanıtı gösteren davranışlar Desen dosyalarında tasarlanmıştır. Screen ölçüsü tasarımda 960 × 640 px olarak yazılıdır. `../saved-project/`, App’in gerçek kayıt akışıyla oluşturulmuş, geçmişiyle birlikte açılabilen örnektir.

## Tasarımcı tarafı

1. App’i `http://127.0.0.1:8000/` adresinde aç.
2. **Open project** ile `trials/release-card/saved-project` klasörünü seç. İçindeki `.desen` alt klasörünü seçme; proje kökü tasarım ve geçmişi birlikte içerir.
3. `release-card` page’ini aç. Kartın başlığını veya rengini Properties panelinden değiştir; butonun gövde ve metin Thing’lerini Templates altında inceleyebilirsin.
4. **Save now** ile aynı projeye kaydet. Yeniden klasör seçilmez; otomatik kayıt da bu konumu kullanır.
5. **Publish** aç; kayıtlı revision’ı seçip **Publish selected revision** düğmesine bas. **Copy command** ile geliştiriciye verilecek komutu kopyala. Kimlik `desen/npm-release-trial` olarak kalmalı.

Tuval tasarım gösterimidir; gerçek HTTP çağrısını aşağıdaki çalışan uygulamada dene. `samples/inspectRelease.dsn`, tasarım ortamının örnek verisidir; çalışan uygulama binding üzerinden gerçek yayın bilgisini okur.

`design.desen/` ilk kaynak örneğidir ve geçmiş içermez. Bunu açarsan ilk **Save project**, yeni proje deposu için bir kez **boş klasör** ister. Dolu kaynak klasörünü seçmek `choose an empty store folder` hatası verir. İlk kayıttan sonra sonraki açılışlarda tasarım ve `history/` klasörlerini içeren proje kökünü seç.

## Geliştirici tarafı

Komutu doğrudan terminalde kullanmak için bir kez `npm install --global desen@beta` kurulur. Geliştirici kendi reposunda App'in verdiği tek komutu çalıştırır:

```sh
desen pull desen/npm-release-trial --registry "http://127.0.0.1:8000/"
```

Bu adres mevcut yerel deneme içindir; başka cihazda çalışan geliştiriciye public HTTPS servis adresi gerekir. Tasarım `desen/npm-release-trial.desen/`, bağlantı iskeleti `desen/bindings.json` içine gelir. Backend endpoint'lerini kurmak ilk çekişin önkoşulu değildir.

Çekişten sonra aynı klasörde:

```sh
desen run
```

Terminalin verdiği adresi tarayıcıda aç. Komut kurulu npm paketinin web engine'ini kullanır; App'i veya registry'yi başlatmaz. Varsayılan port 8000'dir; aynı cihazda bu portu kullanan App sunucusunu önce kapat. Başka package veya bağlantı dosyası için `--package` ve `--bindings`, geliştiricinin kendi ortamındaki port seçimi için `--port` kullanılabilir. `desen/bindings.json` varsa otomatik kullanılır; yoksa görünüm bağlantısız açılır. Bu örneğin **Yayın bilgisini oku** çağrısı için geliştirici bu dosyada gerçek `inspectRelease` endpoint'ini kurar; ilk görünüm bunu beklemez.

`--registry` çekiş seçeneği `1.0.0-beta.4` ile geldi. `run` içeren `1.0.0-beta.5` npm’de `beta` etiketiyle yayımlandı. Doğrudan npm’den kurulan komut, `target/handoff-npm-developer` içindeki gerçek çekişi App/registry kapalıyken tarayıcıda açtı. Arşiv hash’i hazırlanan paketle eşleşti; 29 npm testi ve bağımsız inceleme geçti. Görsel kanıt: `target/npm-run-proof.png`. Kartın backend çağrısı için endpoint kurulmadı; bu doğrulama ilk görünümü kapsar.

## Otomatik entegrasyon kontrolü

Yalnız bu depodaki deneme düzeneği için:

```sh
node trials/release-card/consumer.mjs
```

Komut, kurulu gerçek `desen@1.0.0-beta.3` paketini kullanır. Tasarımı npm CLI ile çeker; `inspectRelease` contract’ını mevcut 8000 yayın servisine bağlar; checker’dan geçirir ve geliştirici build’ini kaydeder. Yayın arşivinin SHA-256 değerini doğrular. npm paketindeki web runtime’ını aynı sunucuda hazırlar.

Kurulu paket kaldırılırsa tekrar hazırlamak için:

```sh
npm install --prefix target/npm-beta-consumer --no-audit --no-fund --save-exact desen@1.0.0-beta.3
```

Ardından `http://127.0.0.1:8000/npm-trial/` adresini aç. **Yayın bilgisini oku** düğmesi gerçek HTTP isteği gönderir; paket kimliğini, tasarım sürümünü ve engine gereksinimini gösterir.

Tasarımda başlığı değiştirip yeniden kaydet/yayınla; aynı komutu tekrar çalıştır ve deneme sayfasını yenile. Yeni tasarım görünmeli; geliştiricinin `bindings.json` bağlantıları korunmalı.

## Dosyalar

- Açılacak kayıtlı proje: `trials/release-card/saved-project/`
- Bu projenin tasarımı: `trials/release-card/saved-project/npm-release-trial.desen/`
- Kalıcı geçmişi: `trials/release-card/saved-project/history/`
- Geçmişsiz başlangıç kaynağı: `trials/release-card/design.desen/`
- Geliştirici çalışma alanı: `target/release-card-consumer/`
- Çekilen tasarım: `target/release-card-consumer/desen/npm-release-trial.desen/`
- Geliştirici bağlantıları: `target/release-card-consumer/desen/bindings.json`
- Çalışan npm örneği: `target/app-web/npm-trial/`

`desen@1.0.0-beta.3`, engine ve geliştirici araçlarının npm sürümüdür. Kartın yayın sürümü ayrı olarak Desen registry tarafından verilir. Bu deneme yereldir; `desen.run` sunucusu kurulunca gerçek dağıtım ayrıca doğrulanacak.

Otomatik hazırlık için `node trials/release-card/consumer.mjs --publish-fixture`, kaynak örneği doğrudan yerel registry’ye yayımlar. Bu seçenek App’in elle kayıt/yayın kontrolünün yerine geçmez.

## Doğrulama — 10 Ekim 2026

Gerçek npm checker’ı tasarımı diagnosticsiz kabul etti. Yerel registry’de `1.0.0` yayımlanıp çekildi; metin değişikliğiyle `1.0.1` yayımlanıp tekrar çekildi. Binding dosyası byte olarak korundu. Tarayıcıdaki npm runtime’ında butona basınca gerçek servis yanıtındaki `1.0.1` göründü; sample dosyası `1.0.0` taşıyor. Arşiv hash’i ve çekilen beş kaynak dosyası doğrulandı. Son koşunun teknik çıktısı `target/release-card-consumer/evidence.json` içindedir.

Sonraki Chrome kontrolünde kurucunun değiştirdiği başlık (“Tasarımı yayına taşı 2”) App'in **Save project** akışıyla boş `saved-project/` klasörüne kaydedildi. Aynı proje kökü tekrar açıldı; değişiklikler korundu ve **Save now** ikinci seçici açmadan çalıştı. **Publish selected revision**, yerel registry’de `1.0.2` yayımladı. Gerçek npm CLI bu sürümü çekti; checker, arşiv hash’i, beş kaynak dosyası ve binding korunması doğrulandı. Engine ve App kaynakları değiştirilmedi. Kurucunun kendi denemesi ayrı kabul adımıdır.

Tek komutun canlı kontrolünde kayıtlı örneğin bir test kopyası App’te açıldı. Publish, `desen/npm-release-trial@1.0.3` yayımladı; Copy command, makbuzdaki kimlik ve gerçek `http://127.0.0.1:8000/` adresinden üretilen komutu panoya yazdı. Hazırlanan `desen@1.0.0-beta.4` tarball’ı standart global npm kurulumu ile `desen` komutunu sağladı. Bu tek komut boş `target/handoff-developer/` reposuna tasarımı ve bağlantı iskeletini çekti; kurucunun değiştirdiği başlık korundu ve checker geçti. Kurucunun kayıtlı proje geçmişi değiştirilmedi. Ekran kanıtı `target/handoff-proof.png` içindedir. Tam kapı ve macOS pencere testi geçti; üç tam yeniden kurma 904 saniyede tamamlandı. `1.0.0-beta.4`, npm’de `beta` etiketiyle yayımlandı. npm’den global kurulumdan sonra aynı komut `target/handoff-npm-developer/` adlı ikinci boş repoda da geçti. Beş kaynak dosyası ilk çekişle byte olarak aynıydı; checker geçti ve npm arşiv hash’i hazırlanan tarball ile eşleşti.

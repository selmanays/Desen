---
type: implementation
status: current
scope: desen-app
---

# Hesaplar ve projeler

App girişten sonra hesabın projelerini listeler; seçilen projeyi kaynak ve kalıcı geçmişiyle açar. Kayıt ve yetki App backend'ine aittir. Engine hesap, e-posta veya App kimliği bilmez; tasarım genel contract ve geliştirici `bindings.json` dosyasıyla bağlanır.

## Açma ve düzenleme

- New project hesabın sunucu projesini oluşturur. Proje listesinden açmak mevcut projenin server history'sini yükler.
- Open project seçilen kaynak paketini **yeni** hesap projesine aktarır; klasörün geçmişini hesaba taşımaz. Web klasör seçicisinde `package.dsn` dosyasını doğrudan taşıyan iç `desen.package/` seçilir. Hata/iptal önceki belgeyi korur.
- Try demo aynı `editor-workspace` template'ini ayrı Page'de ve bellekteki belgeyle kullanır; hesap/dosya işlemleri yoktur. Yeni mount boş belge başlatır; bunun için backend/engine demo modu yoktur.
- Kaydetme ve autosave son sunucu revision'ını esas alır. Son düzenlemeden 500 ms sonra genel `now(16ms)` saatiyle otomatik kayıt başlar; yeni değişiklik süreyi yeniden başlatır. Başarı yalnız kalıcı kayıt makbuzudur. Çakışma veya hata taslağı korur.
- Çakışan Save sonrasında **Review remote changes** gerçek uzak revision'ı okur; ortak identity temelli merge ayrık değişiklikleri korur, çakışan alanlar açık **Keep mine / Take theirs** kararı ister. **Apply merge** aynı canlı editörde tek Undo adımıdır; önceki yerel Undo geçmişini silmez. Sonraki Save okunan uzak revision'la korunur. Yeni editör aynı kaydedilmiş birleşimi ve bütün dosya byte'larını açar ([A3 otomatik kabulü](tests.md#2-kasım--a3-birleştirme-ve-kayıt-kapanışı)); salt inceleme veya seçim henüz belgeyi değiştirmez.
- Canlı AI checkpoint kullanan istemci normal Save isteğine doğrulanmış editor/job/sequence/live-revision bağını ekler. Başarılı Store makbuzu worker'a gider; başarısız Save veya yalnız uygulanmış bildirim core journal'ı acknowledge etmez. İlk başarılı makbuz işi o projeye bağlar. [Teslim sözleşmesi](ai-providers.md#doğrulanmış-checkpoint-teslimi) backend teyidiyle UI kabulünü ayırır.
- Restore eski kaydı çalışma belgesine getirir; sonraki kayıtları silmeden yeni revision oluşturur. Oturum undo'su bellektedir, yeniden açılışta durable history'nin yerine geçmez.
- Export özel ZIP'i hazırlar; Download ZIP ikinci kullanıcı tıklamasıyla genel `system.file.save` kullanır. Export edilen kaynak ve history birlikte taşınabilir; yeniden UI importu history migration değildir.
- Çıkış özel mount'ları ve devam eden istekleri kapatır. Hesaplar birbirinin özel proje/history/export verisini açamaz. Superadmin rolü başka hesabın özel verisini açma izni değildir.

Sayfa değişimi genel `navigate` kullanır. Listeye geçiş mevcut editörü örter; Back aynı mount'a dönünce belge ve undo korunur. Pop/unmount edilmiş editöre Forward yeni oturumla bulut kaydını açar. Bu yaşam döngüsü için App'e özel motor yolu bulunmaz.

## Özel ZIP indirmesi

Backend'in `export-link` cevabı `name` ve `url` taşır; ZIP byte'ları JSON/base64 olarak editör state'ine alınmaz. Export bağlantıyı hazırlar, Download ZIP ikinci gesture'da genel `system.file.save(name: …, url: …)` çağırır. Web save picker desteklendiğinde ve macOS'ta shell dosyayı hedefe akıtır; web indirme fallback'i tarayıcıya teslim eder, diske kayıt makbuzu vermez. iOS file-save henüz desteklenmez.

Bağlantı tek hesap oturumuna, projeye ve kayıt revision'ına bağlı özel capability'dir. Beş dakikada sona erer; çıkış veya oturumun geçersizleşmesi erişimi kaldırır. Proje revision'ı değişirse yeni bağlantı hazırlanır. İndirme hesap cookie'si/kimlik bilgisi veya referrer göndermez, redirect izlemez; grant'ın kendisi sırdır. Public URL HTTPS'tir; yerel HTTP yalnız genel loopback ve tam media-origin izniyle çalışır. Bu yol yanıt/bellek bütçesini büyütmez veya history budamaz; ZIP mevcut export sınırlarına sığmalıdır.

## Tasarım kaynağı ve geliştirici kopyası

App, Run, Docs ve Release card'ın düzenlenebilir tasarımları App backend'inin hesap projeleridir. Kanonik konum monorepoda `apps/desen-app/storage/`, bağımsız App reposunda kendi `storage/` dizinidir. İlk uygulamadaki repo kökü `storage/app/` konumu hatalı sahiplikti; fiziksel veri yeni App köküne taşındı, byte eşliği ve dört projenin yeni kökten işlemleri [operasyon rehberindeki makbuzlarla](deployment.md#sahiplik-düzeltmesinin-tamamlanması) doğrulandı. Kaynak ve `history/` birlikte korunur. Gerçek Save → Publish → normal pull, uygulama tüketici kopyasını üretir; bu kopya tasarımcı geçmişi taşımaz. Çalışan editör kendi açık tasarımını değiştirdiğinde kendisini yerinde değiştirmez.

## Geçmişi koruyan operatör aktarımı

[adoption.rs](../src/adoption.rs) kaynak deposunun bütün revision/object ve son kaynak eşliğini doğrulayarak hesabın storage'ına aktarır. UI importundan farklıdır ve servis yazmaları durdurularak kullanılır:

```sh
desen-app-server adopt-project --root APP_STORAGE_ROOT --email OWNER_EMAIL --source PROJECT_DIR --project-id HEX32 --name NAME
```

`APP_STORAGE_ROOT` etkin ve doğrulanmış App veri köküdür; bekleyen taşıma sırasında tahmin edilmez. Açık kimlikle aynı kaynak yeniden yürütüldüğünde ek proje/revision oluşturulmaz; farklı hedef veya geçmiş çakışması reddedilir. `--metadata FILE` yalnız gerçek name/targets kaydını aktarır. Kaynak depo değişmez; history dosyaları elle üretilmez. Doğrulama/geri dönüş ve gerçek kök düzeni [operasyon rehberindedir](deployment.md).

Davranış kanıtları [backend testlerinde](../tests/app.rs), kaynak/geçmiş aktarımı [adoption testlerinde](../tests/adoption.rs), UI davranışı [App testlerinde](tests.md) bulunur. Bu belgeler işaretlenmemiş [insan kutularını](human-run.md) kabul edilmiş saymaz.

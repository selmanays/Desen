---
type: record
status: historical
scope: desen-app
---

# 21 Ekim kaynak ve storage geçişinin kanıtı

Bu kayıt kaynak/storage aktarımını, gerçek Save/Publish aşamalarını, sahiplik düzeltmesini ve son yerel doğrulamayı kendi kanıtlarıyla korur. Önceki kapı durumları kendi aşamasına aittir; tamamlanan bağımsız kapı ve normal runtime sonucu son bölümde ayrıdır. Yerel kanıt dosyaları kaynak klonuna dahil olmayabilir. Bugünkü çalışma tarifi [operasyon rehberindedir](../deployment.md).

**21 Ekim sürüm kimliği dönüşümü.** Bu kayıttaki Desen ürün numaraları kurucunun açık isteğiyle `0.x` geliştirme kataloğuna eşlendi. Bu yeni kimliklerle yeniden test veya public yayın yapılmış sayılmaz; hash, tarih ve ham kanıtlar özgün baytları anlatır. [Dönüşüm kaydı ve özgün belge hash’leri](../../../../artifacts/20261021-development-versioning/history-document-originals/catalog.json) eski kimlikleri korur.

## 21 Ekim yerel geçiş kaydı

İlk adoption/arşiv ve Save makbuzları eski repo kökü storage yollarıyla üretilmiş tarihsel kanıttır. Sahiplik düzeltmesinin tamamlanması altta kendi makbuzlarıyla ayrıca kaydedilir; eski kanıtların konumu veya sonucu geriye dönük değiştirilmez.

App, Run, Docs ve Release card kayıtlı projeleri aynı hesap storage'ına history korunarak alındı. Eski değişmez history dosyalarının korunan sayısı sırasıyla 2801, 481, 188 ve 7'dir; [byte eşitliği makbuzu](../../../../artifacts/20261021-source-architecture/adopted-history-preservation.json) bunu kaynak HEAD'leriyle bağlar. Sayılar yeni kayıtları veya mutable history index'inin değişmezliğini iddia etmez.

Eski üç staging projesi ve trial `project/` dizini, orijinal özel yedekleriyle dosya/hash eşliği doğrulandıktan sonra `artifacts/original-project-exports/` altına arşivlendi. [Arşiv manifesti](../../../../artifacts/20261021-source-architecture/original-project-exports.json) her eski/yeni konumu ve dosyayı kaydeder. Etkin düzenleme kaynağı hesap projesidir; uygulama köklerindeki paketler yayımlanmış normal pull tüketicileridir. Kurtarma yedekleri korunur.

App'in URL export değişikliği gerçek editörde 35 UI eylemi ve Save/Publish akışıyla kaydedildi; kalıcı revision `r0000000000001392`, yeni yerel yayın `desen/playground@0.0.10` oldu. Normal CLI pull, check ve register tamamlandı. [Akış kaydı](../../../../artifacts/20261021-source-architecture/export-url-real-save-publish.json) ilk koşunun başarılı tool çıkışını, korunmuş Save snapshot'ını ve sonraki reddedilen replay'i ayırır: başarılı ilk stdout logu yanlışlıkla replay çıktısıyla değiştirildiği için tam ham log korunmuş sayılmaz. Bu kanıt açığı saklanmaz.

Daha sonraki gerçek Save/Publish ve normal pull sonucu App `0.1.0`, storage HEAD'i `r0000000000001395` oldu. [Son proje akışı](../../../../artifacts/20261021-source-architecture/local-project-flow-final.json), dört projenin açma/history ve cookie'siz ZIP işlemlerini; arşivdeki her committed dosyanın byte eşliğini kaydeder. App tüketicisi kaydedilen kaynakla aynıdır. Run, Docs ve Release card'da ise normal yayın sürümü satırı kayıtlı kaynak sürümünden farklı olabilir; bütün tüketiciler storage kaynağıyla koşulsuz byte eşittir denmez.

Release card yerel normal Publish → `desen/release-card@0.1.0` pull → gerçek API bindings → check/register yolundan geçti. Run ve Docs kendi yayımlanmış tüketici paketlerini kullanır. Gerçek macOS pencere kontrolü [native-window.log](../../../../artifacts/20261021-source-architecture/native-window.log) içinde `smoke: ok` ile tamamlandı. Bu yerel sonuçlar public deployment, yeni npm yayını veya kurucu insan kabulü değildir. Son genel kapı hâlâ çalışıyor; `check: ok` alınmadan kapanış kaydı yazılmaz.

### Sahiplik düzeltmesinin tamamlanması

[Beş konumluk plan](../../../../tools/storage/owner-layout.json) uygulanarak App, registry, teslim ve iki sır dosyası kendi sahiplerine taşındı. Durdurma önkoşulu, özel yedek, dosya/hash eşliği, izinler ve tekrar doğrulama [relocation makbuzunda](../../../../artifacts/20261021-source-architecture/owner-storage-correction/relocation.json) ve [sonuç kontrolünde](../../../../artifacts/20261021-source-architecture/owner-storage-correction/verified-after-move.json) kayıtlıdır. App kökü `0700`, iki sır dosyası `0600` kaldı. Kurtarma kopyası `.private/recovery/20261021-owner-storage-correction/` altında korundu. Eski kökün `.DS_Store` dosyası da hash'iyle kanıta alındı; boş root `storage/` kaldırıldı.

Yeni App kökünden dört projenin açma/history ve cookie'siz ZIP işlemleri geçti; arşivlerdeki bütün committed dosyaların byte eşliği [yeni kök akış makbuzunda](../../../../artifacts/20261021-source-architecture/local-project-flow-owner-layout.json) ve [ham logda](../../../../artifacts/20261021-source-architecture/local-project-flow-owner-layout.log) doğrulandı. Taşıma sırasında yeni Save veya kaynak değişikliği yapılmadı; App `0.1.0`/`r0000000000001395` kaldı. Önceki gerçek Save/Publish ve native pencere kanıtının kapsamı korunur; bunlar fiziksel taşıma sonrası tekrar koşulmuş sayılmaz. Genel kapının son sonucu hâlâ bekleniyor.

## Son bağımsız kapı ve normal ürün runtime'ı

21 Ekim 2026, 23:18 İstanbul: önceki aşamalarda beklenen son kontroller tamamlandı. Bu bölüm yukarıdaki eski koşuların sonucunu değiştirmez. Makbuzların ortak yerel kanıt kimliği `artifacts/20261021-source-architecture/direct-independence/` alanıdır; bağımsız App klonunda bu operatör kanıt arşivi bulunmayabilir.

- App'in kendi tam kapısı `app-gate-result.json` ve `app-gate.log` ile çıkış `0`, `check: ok`: release kabulünde 14 script, 6 source ve 143 web testi geçti. Gözlem alınan 97 App girdi dosyasında sonradan değişiklik yoktu; bu gözlem kapının başlangıç snapshot'ı diye sunulmaz. Kabul CLI'ı `panic=unwind` profiliyle ayrıca sabitlendi.
- `production-build.json`, ayrı normal `panic=abort` release build'inin başarısını ve program/runtime hash'lerini tutar. `normal-runtime-http.json`, 8000 origin'inde App/Docs/Run tarafından sunulan sürümlü JS/WASM dosyalarının bu normal çıktılarla byte eşliğini doğrular. Runtime kanıt programları arşivinden çalıştırılmadı.
- `normal-runtime-browser.json` ve üç JPEG, gerçek tarayıcıda giriş ekranı→Try demo→Thing ekleme→`verification-card` adı verme, Docs workflow içeriği ve Run görünümünü kaydeder. Yalnız bellekteki demo değişti; kayıtlı hesap projeleri ve kullanıcının mevcut sekmesi korundu. Bu deneme insan kabulü değildir.
- `production-project-flow.json`, dört gerçek projenin açma/history ve cookie'siz ZIP dosyalarının storage baytlarıyla eşliğini doğrular; çıkış `204`, ardından proje isteği `401` oldu. App `0.1.0`/`r0000000000001395` kaldı. Diğer üç tüketicide yalnız yayın sürümü satırı farkına ilişkin önceki sınır korunur.
- `production-pulls.json`, dört yeni normal pull'un tüketici kaynaklarıyla eşliğini ve history içermemesini kaydeder. Kaynak kontrolü ve sahibinin gerçek backend bindings'iyle kontrol geçti; ilk üretilen boş şablon ayrı saklandı. `consumer-and-native-results.json`, ayrı gerçek macOS pencere koşusunun da çıkış `0` olduğunu kaydeder.

Başarısız veya kesilmiş eski kapılar ve ilk doğrulama yardımcısı logları korundu. Sonuç özeti derleme sonrasında yazılmıştır; derlenen SDK/Rust/DSN veya kapı kaynaklarını değiştirmez. Yeni public deployment, npm yayını, merge/push veya insan kabulü bu kaydın kapsamı değildir.

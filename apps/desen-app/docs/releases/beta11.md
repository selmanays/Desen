---
type: record
status: historical
scope: desen-app
---

# Geliştirme teslimi 0.1.0-dev.11 — tarihsel makbuz

Bu tarihsel makbuz yalnız aşağıdaki tarih ve kaynak sürümünü doğrular; bugünkü etkin sürüm, kapsam veya insan kabulü değildir. Güncel işlemler [operasyon rehberinde](../deployment.md), kabul [insan koşusundadır](../human-run.md).

**21 Ekim sürüm kimliği dönüşümü.** Bu kayıttaki Desen ürün numaraları kurucunun açık isteğiyle `0.x` geliştirme kataloğuna eşlendi. Bu yeni kimliklerle yeniden test veya public yayın yapılmış sayılmaz; hash, tarih ve ham kanıtlar özgün baytları anlatır. [Dönüşüm kaydı ve özgün belge hash’leri](../../../../artifacts/20261021-development-versioning/history-document-originals/catalog.json) eski kimlikleri korur.

11 Ekim 2026. Bağımsız dağıtımın katalog kimliği `0.1.0-dev.11`, ayrı dil/runtime uyumluluğu `1.0.0`; özgün etkin konum `/srv/desen/releases/live-20261011-beta11`. Beş servis çalışıyordu; önceki teslim geri dönüş için korunuyordu.

## Sayfalar ve gezinme

App'te giriş, projeler ve editör; Docs'ta kurulum, iş akışı ve bindings gerçek Page'lerdir. Template'ler ortak parçaları taşır. Mount, state, odak ve geri olayı ortak core'da; URL/geçmiş uyarlaması web shell'dedir. Başlatma ayarları HTML verisindedir, adreslere eklenmez.

Canlı App'te proje açma → Back → Forward ve Docs'ta içerik değiştirme → Back → Forward, aynı `timeOrigin` ve tek paket yüklemesiyle geçti.

[App geçmişi](../../../../artifacts/legacy-target/live-navigation-proof/app-live-history-beta11.json), [Docs geçmişi](../../../../artifacts/legacy-target/live-navigation-proof/docs-live-history-beta11.json), [yenileme](../../../../artifacts/legacy-target/live-navigation-proof/app-deep-reload-beta11.json).

Canlı denemede proje açmanın `Replace` kullanması listeyi geçmişten siliyordu; tasarımın normal `Push` akışı düzeltildi. Bu geçiş, örtülmüş destination'ların yapısal bakımını atlayan genel engine kusurunu da açığa çıkardı. Bakım bütün mounted destination köklerini işler; işlem sınırı artırılmadı. Yeni regression eski uygulamada R7202 ile başarısız, güncelde başarılı: [kanıt](../../../../artifacts/legacy-target/live-navigation-proof/covered-maintenance-receipt.json).

## Gerçek kayıt, yayın ve çekiş

Üç proje `selmanaycom@gmail.com` süper admin hesabına bağlıdır:

| Proje | Yayın | Hesap kaydı | Dosya |
| --- | --- | ---: | ---: |
| App | `desen/playground@0.0.5` | 330 | 32 |
| Run | `desen/run-site@0.0.2` | 2 | 3 |
| Run Docs | `desen/run-docs@0.1.0` | 2 | 9 |

Tasarım değişiklikleri gerçek App işlemleriyle kaydedildi; geçmiş elle yazılmadı. Hesap kaydı, durable revision, sabit public yayın, yeni Mac çekişi ve aktif VPS kaynağı bütün dosyalarda birebir eşit. Yerel kaynak yalnız normal yayın sürümü alanında farklıdır. İlk App kaydı ve kullanıcının mevcut deneme projesi baş 11 korunmuştur. [Salt okunur eşitlik denetimi](../../../../artifacts/legacy-target/live-navigation-proof/final-beta11-account-deployed-equality.json).

## Dağıtım ve kontroller

Apple Silicon macOS ve x64 GNU/Linux'ta resmi HTTPS installer yeni dizinlere kuruldu. PATH'te Node/npm/Cargo/rustc olmadan üç projenin normal `pull` ve `check` işlemleri geçti. İki platformun web dosyaları aynı Linux WASM derlemesidir; native CLI baytları kendi platformlarının sınanmış binary'siyle eşleşir. [Mac](../../../../artifacts/legacy-target/live-navigation-proof/mac-beta11-install-consume.json), [Linux](../../../../artifacts/legacy-target/live-navigation-proof/linux-beta11-install-consume.log), [arşiv/kaynak denetimi](../../../../artifacts/legacy-target/live-navigation-proof/beta11-archive-source-audit.json).

[Son tam kapı](../../../../artifacts/legacy-target/live-navigation-proof/full-gate-beta11-final.log) `check: ok`: 1300 core, 137 App arayüz testi ve üç release yeniden kurma geçti. Native pencere testi geçti.

Derleme snapshot'ından sonra yalnız iki eski fixture yeni Page stack'ine uyarlandı; aktif editör kimlikleri ve eski editörün undo/redo korunması sınandı. Ürün kaynakları değişmedi; fark [ayrı makbuzdadır](../../../../artifacts/legacy-target/live-navigation-proof/fixture-delta-beta11.json). Son kapı bu fixture'ları da kapsar. Bağımsız inceleme tamamlandı.

Public npm hâlâ `0.1.0-dev.7`; 0.1.0-dev.11 adapter/SDK kaynakta hazırdır. Yeni npm yüklemesi, Git push veya merge yapılmadı. Windows/mobil canlı kabulü yapılmadı; insan kontrol kutuları kurucu adına işaretlenmedi. Önceden sonraya bırakılan ilk panel maliyeti, nadir hareket sıçraması ve normal IME bulgusu [kurucu sorularında](../../.desen/sdk/docs/founder-questions.md) açık kalır.

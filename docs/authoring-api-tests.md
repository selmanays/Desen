---
type: guide
status: current
scope: core
---

# Yazarlık API testleri

Bu rehber genel core/editor ve CLI testlerinin kapsamını ve yeni mimariye aktarımın doğrulama durumunu gösterir. App arayüzü, hesap/provider bağlantıları ve insan kabulü kendi uygulama kasasına aittir; framework testleri App kaynağını yüklemez.

## Kaynak kapsamı

| Kaynak | Yeni test tanımı | Sınadığı davranış |
| --- | --- | --- |
| [authoring/tests.rs](../crates/desen-core/src/authoring/tests.rs) | 65 | Revision, tam aday Apply, bağlam, assets/notlar, bounds/UTF-8/base64, NFC duplicate key, type/veri ayrımı, güvenli ID, command trace replay, yapısal `review` bulguları (adsız `rename` de engelleyici `unnamed-add`'dir ve checkpoint kapatmaz, adlı `rename` kapatır; adsız kaydın identity'si op'undan gelir: `add`'de placement hedefi, `rename`'de hedefi, `create`'te yok, kullanılmayan üst düzey `target` okunmaz), rename/move sonrası köken takibi ve `WorkScope`: açılış doğrulaması ve kilidi, `new`/`selection`/`existing` kabul ve retleri, page rename'inden sonra kapsamın genişlememesi, her komut türünde bulgu kümesi = yapısal fark; kapsam süzgeçli seçenekler (seçim kapsamında yalnız kapsam içi hedef/yerleşim/komut, sunulan delete'ler = preview'ın kabul ettikleri; `new` modunda yeni page ve sahip olunan node'a ekleme, taban satırı yok); `outline` özeti ve `subtree` canonical satırları ile `unknown-identity`; checkpoint günlüğü: iki geçerli Apply iki checkpoint ve `after`, inceleme engeli ile yazılmayan node'daki yeni hata bekler ve sonraki Apply ikisini tek checkpoint'te kapatır, `open` sıfırlar, kapsamda yalnız kabul edilen işlemler; açılan belgedeki D1007 hatası veya desteklenmeyen kullanım varken ilgisiz Apply kabul edilir ama checkpoint kapanmaz (`not-runnable` tanılarıyla), onu gideren Apply ikisini kapatır; `change-set` sonu çalıştırılamazken reddeder; her checkpoint ve `change-set` replay ile kabul edilmiş dosyaları verir |
| [editor/builder/tests.rs](../crates/desen-core/src/editor/builder/tests.rs) | 15 | Mevcut checker ile tipli sorular, scope, stale cevaplar, ayrı draft ve kısmi kurucu sınırları |
| [editor/command.rs](../crates/desen-core/src/editor/command.rs) | 4 | Command dönüşümü; type, symbol ve authored sıra korunması |
| [runtime history](../crates/desen-core/src/runtime/tests/history.rs) | 2 | State/derived/copy/watcher/persistence/history ve belge Apply/Undo boyunca sıra |
| [syntax normal](../crates/desen-core/src/syntax/normal.rs) | 1 | İç içe action adındaki hole |
| [authored_transactions](../crates/desen-core/tests/authored_transactions.rs) | 1 | Atomik ve tek komutun aynı map sıralı belgeyi üretmesi |
| [CLI api](../crates/desen-cli/src/api.rs) | 2 | Sınırlı satır okuma ve I/O hataları |
| [CLI authoring_api](../crates/desen-cli/tests/authoring_api.rs) | 3 | Gerçek stdio sürecinde oturum, UTF-8 toparlama ve argüman sınırı |
| [CLI authoring_mcp](../crates/desen-cli/tests/authoring_mcp.rs) | 19 | MCP stdio lifecycle, ortak API, kimlikler, stale revision, `outline` okumasının ve `changes` günlüğünün API ile aynılığı; araç şemasında `add`/`create`/`rename` için zorunlu ad, adsız `add`/`create`/`rename` oturuma ulaşmadan `invalid-tool-input` ve revision ile dosyalar değişmez, adlı `rename` geçer; araç açıklamasında önce politika, kimlik bilgisi kuralı, kullanım ve host notu; talimatta ontoloji kuralları ve üç mod; `2025-06-18` ve desteklenmeyen sürümde `2025-11-25`; `prompts` yeteneği, `desen-work` listesi, tam kapsam JSON'u ve isteği veren mesaj, geçersiz argümanda `-32602` |
| [desen-agent tests](../crates/desen-agent/src/tests.rs) | 19 | Yayımlanmış referansta her bölüm ve satır tam bir kez, eksik, yinelenen veya ters başlıkta kapalı hata; rehberde literal'leri `structure.spread`'e toplatan talimat yok; talimat politikayı, üç modu ve kullanımı taşır; mod metinleri, yalnız `{mode}` ile açılan core oturumunun varsayılan `additions`'ını adlar ve Page'i yalnız `new`'de adlar; araç şeması enum'larını ve adlı türleri (`NAMED_KINDS`) core'dan alır, host dışlaması `open`'ı listeden çıkarır ve reddeder, `add`/`create`/`rename` adı doğrulanır; araç açıklaması politika, kullanım ve host notudur; MCP adım makinesi: notification değiştirmez, başlatma kapısı, tek bekleyen çağrı ve isteğin özgün metni, iki sürümde aynı sonuç biçimi, reddedilen girdi çağrısız araç sonucu; `desen-work` prompt'u bağlam mesajıdır; bağlam mesajı her modda tam kapsamı verir ve o kapsamla açılan core oturumu aynı `WorkScope`'u okur; mesaj kendi kapsamının gerçek `additions`'ını adlar; kapsam kurucusu core'un okuyucusuyla aynı sonucu verir ve core'un reddettiğini reddeder |

Toplam **131 yeni test tanımı** vardır. Bu kaynak sayımıdır; başarı sayısı değildir. Genel editor testleri ve framework kapısı ayrıca korunur. [Kısmi kurucu ve protokol](authoring-api.md) yetkili kapsamdır; tam §8.6 desteği iddia edilmez.

## Yeni mimari doğrulaması — 22 Ekim 2026

Taban `8fdf227b`, donor framework kaynağı `6273e171`'dir. App fixture/import ve eski CLI sürüm davranışı taşınmadı. Kaynak manifesti ve test-only patch `artifacts/authoring-ai-migration/framework/` alanındadır.

| Kontrol | Durum |
| --- | --- |
| Kurulu Rust 1.90 ile 32 sahipli Rust dosyasının biçimlendirilmesi | Geçti; Cargo çalıştırmadı |
| Root koordinasyonunda `cargo check --locked --offline -p desen-core -p desen-cli --tests` | Geçti, 23.39 saniye; `artifacts/authoring-ai-migration/core-check.log` |
| Yeni testlerin runtime koşusu ve tam framework kapısı | Geçti: ikinci tam kapı `exit 0`, `check: ok`. İlk koşunun dağıtım sürümü uyuşmazlığı aktif npm/distribution `0.2.0-dev.1` ile düzeltildi; eski durma kaydı korundu. `artifacts/authoring-ai-migration/framework-gate.log` |
| Tabanda 7 assertion karşı kanıtı | Geçti: exact `8fdf227b` + yalnız test yamasıyla beş komutta yedi amaçlanan assertion başarısızlığı (`1+1+1+1+3`). Sıfır test ve derleme hatası kabul edilmedi; `artifacts/authoring-ai-migration/base-counterproof/results.json` |
| Yeni yüzey isteyen kalan 55 testin taban kanıtı | Aynı public-surface probe yeni core ile `exit 0`, taban core ile beklenen `E0432`/`E0599` ve `exit 1` verdi: authoring Session, Builder ve command serializer yüzeyleri yok. `framework/public-surface-{positive,negative}.json` makbuzları ortak yüzey yokluğunu kanıtlar; 55 ayrı runtime assertion başarısızlığı değildir |
| Release mimari ölçüm | Geçti: unwind profili, 1 test, `exit 0`; test 24.96 saniye, derleme dahil 576.297 saniye. `artifacts/authoring-ai-migration/architecture-metrics.{log,json}` |
| Gerçek macOS pencere smoke | Geçti: `DESEN_WINDOW=1`, genel `native-tests` fixture; gerçek pencere ve kalıcılık kontrolü, `exit 0`, derleme dahil 24.896 saniye. `artifacts/authoring-ai-migration/native-macos-smoke.{log,json}` |
| SDK/CLI `0.2.0` teslimi ve bağımsız tüketici doğrulaması | SDK arşivinin kaynak/lock incelemesi geçti: 32 Rust hash eşleşmesi, App kaynağı ve dış ürün bağımlılığı yok (`framework/sdk-review.json`). Bağımsız tüketicinin kabulü App kasasında izlenir |

İlk taban denemesi sıfır test çalıştırdığı için guard tarafından durduruldu; geçerli karşı kanıt sayılmaz ve `base-counterproof/attempt1/` içinde korundu. Test yaması daha sonra root çalışma dizininden açık `--directory` ile uygulandı; arşive göre gözlenen tek fark yamanın kendisidir. Koşu öncesi/sonrası 32 aday Rust dosyasının hash'i ve yalıtılmış taban kaynak ağacı değişmedi (`repair.json`, `repair-after.json`).

Taban deneyi tamamlandıktan sonra yalnız yalıtılmış `base-counterproof/build-cache` kaldırıldı; `lsof` ve süreç kontrolünde kullanıcı kalmadığı doğrulandı. Kaynak arşivi, test yaması, ham loglar, sonuç/hash makbuzları, test/CLI programları ve public-surface core/frame kütüphaneleri sabitlenmiş kopyalarıyla korunur (`framework/base-cache-cleanup.json`). Yeni ölçüm ve native çalıştırılabilirleri de log/makbuzlarıyla sabitlendi; followup sırası `exit 0` ile bitti.

Eski dalda alınmış koşular yalnız o kaynakları doğrular; yeni koşu yerine gösterilmez. Eksik API nedeniyle derlenememe ile gerçek assertion başarısızlığı ayrı kaydedilir. Genel aktarım durumu [mimari taşıma kaydındadır](authoring-ai-migration.md).

## Harici ajan stdio denemesi — 22 Ekim

Kurulu SDK’dan gelen CLI 0.2.0 ile ajan tarafından yazılan stdio istemcisi 219 MCP yanıtı ve 5 doğrudan API kaydı aldı. Manifest/boş Page tohumu sonrasındaki altı öğeli mobil giriş benzeri taslak ordinary API işlemleri ve 23 typed skaler değerle üretildi; preview ayrılığı, tam aday Apply, aradaki değişiklikten sonra stale reddi ve dosyaları aynı içerikle yeniden açma geçti. Check valid/runnable ve sıfır diagnostic verdi. [Ham taşıma, kaynak ve hash makbuzu](../artifacts/authoring-ai-migration/external-agent-smoke/report.json) korunur. Bu, Cursor/IDE, canlı sağlayıcı/model, etkileşimli giriş, render veya tam typed builder kabulü değildir; hesap/Save/Publish kullanılmadı. İlk istemci tür varsayımı hatası ayrıca saklandı.

## Koşu sınırı

Framework kökünden `sh scripts/check.sh`, belge/harita bakımı için ayrı `sh scripts/check-maintenance.sh` çalıştırılır. Uygulama kendi workspace'i ve pinli SDK'sıyla sınanır; framework kapısına bağlanmaz. Gerçek MCP istemcisi kabulü stdio testlerinden ayrıdır. Provider oturumu, hesap kotası ve canlı model sonucu bu core testlerinin kanıtı değildir.

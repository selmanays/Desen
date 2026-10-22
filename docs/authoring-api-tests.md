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
| [authoring/tests.rs](../crates/desen-core/src/authoring/tests.rs) | 26 | Revision, tam aday Apply, bağlam, assets/notlar, bounds/UTF-8/base64, NFC duplicate key, type/veri ayrımı, güvenli ID ve command trace replay |
| [editor/builder/tests.rs](../crates/desen-core/src/editor/builder/tests.rs) | 15 | Mevcut checker ile tipli sorular, scope, stale cevaplar, ayrı draft ve kısmi kurucu sınırları |
| [editor/command.rs](../crates/desen-core/src/editor/command.rs) | 4 | Command dönüşümü; type, symbol ve authored sıra korunması |
| [runtime history](../crates/desen-core/src/runtime/tests/history.rs) | 2 | State/derived/copy/watcher/persistence/history ve belge Apply/Undo boyunca sıra |
| [syntax normal](../crates/desen-core/src/syntax/normal.rs) | 1 | İç içe action adındaki hole |
| [authored_transactions](../crates/desen-core/tests/authored_transactions.rs) | 1 | Atomik ve tek komutun aynı map sıralı belgeyi üretmesi |
| [CLI api](../crates/desen-cli/src/api.rs) | 2 | Sınırlı satır okuma ve I/O hataları |
| [CLI authoring_api](../crates/desen-cli/tests/authoring_api.rs) | 3 | Gerçek stdio sürecinde oturum, UTF-8 toparlama ve argüman sınırı |
| [CLI authoring_mcp](../crates/desen-cli/tests/authoring_mcp.rs) | 8 | MCP stdio lifecycle, ortak API, kimlikler ve stale revision |

Toplam **62 yeni test tanımı** vardır. Bu kaynak sayımıdır; başarı sayısı değildir. Genel editor testleri ve framework kapısı ayrıca korunur. [Kısmi kurucu ve protokol](authoring-api.md) yetkili kapsamdır; tam §8.6 desteği iddia edilmez.

## Yeni mimari doğrulaması — 22 Ekim 2026

Taban `8fdf227b`, donor framework kaynağı `6273e171`'dir. App fixture/import ve eski CLI sürüm davranışı taşınmadı. Kaynak manifesti ve test-only patch `artifacts/authoring-ai-migration/framework/` alanındadır.

| Kontrol | Durum |
| --- | --- |
| Kurulu Rust 1.90 ile 32 sahipli Rust dosyasının biçimlendirilmesi | Geçti; Cargo çalıştırmadı |
| Root koordinasyonunda `cargo check --locked --offline -p desen-core -p desen-cli --tests` | Geçti, 23.39 saniye; `artifacts/authoring-ai-migration/core-check.log` |
| Yeni testlerin runtime koşusu ve tam framework kapısı | Geçti: ikinci tam kapı `exit 0`, `check: ok`. İlk koşunun dağıtım sürümü uyuşmazlığı aktif npm/distribution `0.2.0-dev.1` ile düzeltildi; eski durma kaydı korundu. `artifacts/authoring-ai-migration/framework-gate.log` |
| Tabanda 7 assertion karşı kanıtı | Geçti: exact `8fdf227b` + yalnız test yamasıyla beş komutta yedi amaçlanan assertion başarısızlığı (`1+1+1+1+3`). Sıfır test ve derleme hatası kabul edilmedi; `artifacts/authoring-ai-migration/base-counterproof/results.json` |
| Yeni yüzey isteyen kalan 55 testin taban kanıtı | Aynı public-surface probe yeni core ile `exit 0`, taban core ile beklenen `E0432`/`E0599` ve `exit 1` verdi: authoring Session, Builder ve command serializer yüzeyleri yok. `framework/public-surface-{positive,negative}.json` makbuzları ortak yüzey yokluğunu kanıtlar; 55 ayrı runtime assertion başarısızlığı değildir |
| Release mimari ölçüm | Çalışıyor: ayrı `architecture_metrics --ignored --nocapture`, unwind profili; sonuç henüz yok |
| Gerçek macOS pencere smoke | Ölçümün ardından tek sırada `DESEN_WINDOW=1` ile çalışacak; henüz sonuç yok |
| SDK/CLI `0.2.0` teslimi ve bağımsız tüketici doğrulaması | Bekliyor; kurulu eski SDK değiştirilmez |

İlk taban denemesi sıfır test çalıştırdığı için guard tarafından durduruldu; geçerli karşı kanıt sayılmaz ve `base-counterproof/attempt1/` içinde korundu. Test yaması daha sonra root çalışma dizininden açık `--directory` ile uygulandı; arşive göre gözlenen tek fark yamanın kendisidir. Koşu öncesi/sonrası 32 aday Rust dosyasının hash'i ve yalıtılmış taban kaynak ağacı değişmedi (`repair.json`, `repair-after.json`).

Eski dalda alınmış koşular yalnız o kaynakları doğrular; yeni koşu yerine gösterilmez. Eksik API nedeniyle derlenememe ile gerçek assertion başarısızlığı ayrı kaydedilir. Genel aktarım durumu [mimari taşıma kaydındadır](authoring-ai-migration.md).

## Koşu sınırı

Framework kökünden `sh scripts/check.sh`, belge/harita bakımı için ayrı `sh tools/development/check.sh` çalıştırılır. Uygulama kendi workspace'i ve pinli SDK'sıyla sınanır; framework kapısına bağlanmaz. Gerçek MCP istemcisi kabulü stdio testlerinden ayrıdır. Provider oturumu, hesap kotası ve canlı model sonucu bu core testlerinin kanıtı değildir.

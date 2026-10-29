---
type: guide
status: current
scope: core
---

# Testler rehberi

Desen testleri dilin ve genel motorun kurallara uymasını; App testleri bu altyapıyla yapılmış uygulamanın doğru çalışmasını sınar. Aynı sonucun otomatik test, canlı platform denemesi ve insan kabulü üç ayrı kanıttır. Test sayısı bu belgede sabit tutulmaz; gerçek koşunun makbuzu hangi kaynak ve testlerin çalıştığını gösterir.

## Hangi kontrol ne için?

| İş | Kontrol |
| --- | --- |
| Desen altyapısını kapatma | `sh scripts/check.sh`; bitişte `check: ok` gerekir |
| Uygulama değişikliğini kapatma | Uygulamanın kendi kökünde `sh scripts/check.sh`; [App test rehberi](../apps/desen-app/docs/tests.md) |
| App arayüzü | App workspace'inde `cargo test -p desen-app-tests --test app_web`; [App test rehberi](../apps/desen-app/docs/tests.md) |
| Gerçek macOS pencere köprüsü | `DESEN_WINDOW=1 cargo test -p desen-shell-macos --features native-tests --test smoke` |
| iOS gerçek platform yolu | [App insan/platform rehberi](../apps/desen-app/docs/human-run.md), [platform kararı](decisions/native-shell-publication.md) |
| Motor hız/bellek mimarisi | Aşağıdaki release ölçümü; uygulamaya özel bütçe değildir |
| Belge haritası ve bağlantılar | `python3 -B tools/knowledge/check.py`; [belge standardı](documentation.md) |
| Belge/sahiplik/ortak araç değişikliği | `sh scripts/check-maintenance.sh`; ayrı monorepo bakım kapısı |
| Deneme API'si | İlgili `apps/trials/` README'sindeki bağımsız kontrol |

Çalıştırılacak dar test ilgili kaynağın yanındadır; [kaynak haritası](source-map.md) ilk dosyayı gösterir. Yeni bir başarısızlık veya kaynak değişikliği yokken aynı uzun başarılı koşu tekrar edilmez. Gerekli son kapı, App web ve gerçek pencere kontrolü bundan muaf tutulmaz.

## Desen altyapı kapısı

[scripts/check.sh](../scripts/check.sh) yalnız altyapı komut listesinin yetkili kaynağıdır. App/Docs/Run ve deneme workspace'leri kendi kapılarını çalıştırır; kök Cargo workspace uygulamaları içermez. Altyapı kapısı:

1. Genel şema, tanı, Unicode ve matematik gibi üretilen kaynakların uyumunu kontrol eder. Uygulamaya ait property kataloğu ve belge portföyü uygulama/knowledge kontrolüne aittir.
2. Cargo biçimini ve bütün hedeflerin linter'ını hata düzeyinde çalıştırır.
3. Core testlerini debug, altyapı workspace testlerini release profilde çalıştırır. Assertion'lar açık kalır. `#[ignore]` testler kendiliğinden çalışmış sayılmaz.
4. WebAssembly ürününü, macOS taşınabilir derlemeyi, iOS cihaz/simülatör hedeflerini ve geliştirme feature'larının platform linter'ını denetler.
5. Dağıtım ve genel deployment araçlarının Python kontrollerini; npm ve web shell'in JavaScript kontrollerini çalıştırır. Uygulamaya ait hazırlık ve bilgi kasalarının denetimi kendi sahibinde kalır.

Npm hazırlığı ve build, public npm yüklemesi değildir. Pencere/simülatör/cihaz adımları kapının yeşil olmasından çıkarılmaz. `DESEN_WINDOW=1` verilmemiş smoke'un “skipped” sonucu canlı pencere kanıtı değildir.

Cursor smoke, PAGE geçişinden önce FIELD girdisinin gerçek cevabını ve view’un AppKit IBeam durumunu bekler. Core yalnız cursor değişince istek gönderdiğinden başlangıç imlecini varsaymaz; exact Pointer→IBeam, cursorUpdate/cache restore ve 15 saniyelik sınır korunur. Pencere koşusu ve tam kapı makbuzu ayrıca değerlendirilir.

26 Ekim son framework koşusu gerçek macOS close/quit yolları dahil `check: ok`, exit 0 verdi: 3968 passed, 0 failed, 10 ignored; 779 kaynak girdisi önce/sonra eşittir. 63 gerçek harness çağrısının program/CLI pin bağları [son makbuzda](../artifacts/claude-agent-token-handoff/codex-takeover/final-framework-04-native/receipt.json) tutulur. Bu sonuç App kapısı veya insan kabulü değildir.

## Callback sonucunun tip denetimi

28 Ekim dar düzeltmesi: `sum` callback’inin metin sonucu D2601, optional number sonucu D2301; `tree-map` callback’inde kaynaktan bağlı record N yerine number D2406 üretir. Üçü de [aynı test baytlarıyla tabanda](../artifacts/claude-agent-token-handoff/codex-takeover/architecture-completion/callback-result-constraints/red-2/run.json) gerçek assertion RED’idir: eski ürün hiç diagnostic üretmedi; compile/startup veya capability yokluğu değildir. Number/Any, presence ile daraltılmış optional ve tree identity olumlu kontrolleri [GREEN3](../artifacts/claude-agent-token-handoff/codex-takeover/architecture-completion/callback-result-constraints/green-1/run.json) içinde geçti. [Aynı retained programla core](../artifacts/claude-agent-token-handoff/codex-takeover/architecture-completion/callback-result-constraints/all-core-1/receipt.json) 1691 pass/0 fail/4 mevcut ignored, exit0 ve 784 owned kaynak eşliği verdi. [Biçim/lint](../artifacts/claude-agent-token-handoff/codex-takeover/architecture-completion/callback-result-constraints/lints-2/receipt.json) geçti; ilk lint’in artık kullanılmayan helper hatası ayrı değişmez kayıtta durur. Bu dar native sonuç denetimidir; Key/Ord/alias denetimi, typed lambda kurucusu, A1 bütünü, son framework kapısı ve SDK/App teslimi değildir.

## Overload bound ve alias denetimi

28 Ekim [son BASE5](../artifacts/claude-agent-token-handoff/codex-takeover/architecture-completion/generic-type-bounds/red-2/run.json) üzerinde beş gerçek assertion RED’i: sırasız record elemanı ve record callback key’i için `sort` diagnostic üretmedi; number/duration alias çağrılarını D2601 ile reddetti; named optional list çağrısında gerekli D2301 yerine D2601 üretti. Beşinci testin sonraki modular optional dalı GREEN kontrolüdür. [Aynı test baytlarıyla GREEN5](../artifacts/claude-agent-token-handoff/codex-takeover/architecture-completion/generic-type-bounds/green-1/run.json), boolean/symbol/optional sayı sıralama ve `unique`/`group-by` record key olumlu kontrollerini de korudu. [Aynı retained programla core](../artifacts/claude-agent-token-handoff/codex-takeover/architecture-completion/generic-type-bounds/all-core-1/receipt.json) 1696 pass/0 fail/4 mevcut ignored, exit0; 784 owned input önce/sonra eş. [Son lint](../artifacts/claude-agent-token-handoff/codex-takeover/architecture-completion/generic-type-bounds/lints-2/receipt.json) ve schema üretici eşliği geçti.

Key bound’u [schema imza notasyonundan](language/schema/00-model.md#32-classa-göre-type-default-ve-options) gelir; function adına özel checker/editor dalı veya bütün K’lere yasak eklenmez. Native receiver alias açılımı kullanılır, bind’in 16 ve diğer builder helper’ların mevcut derinlik sınırları değiştirilmez. Tree R optional kök davranışı bu kaynak diliminde değiştirilmedi; typed callback kurucusu, diğer A1 maddeleri, son framework kapısı ve SDK/App teslimi açık kalır.

## Kurulum sözleşmesi

Tam altyapı kapısından önce Python 3.11+, Node.js 22+ ve Rustup komutları PATH'te bulunmalıdır. Rust sürümü, `rustfmt`/`clippy` component'leri ve `wasm32-unknown-unknown`, `aarch64-apple-ios-sim`, `aarch64-apple-ios` hedefleri [rust-toolchain.toml](../rust-toolchain.toml) tarafından tanımlanır. Node alt sınırı npm paketinin `engines.node` alanından okunur. Varsayılan konumda kurulu Rustup için `. "$HOME/.cargo/env"` açık shell'in PATH'ini hazırlar; profil dosyasını değiştirmez.

`python3 -B scripts/preflight.py` yalnız kurulu araçları sorgular; eksik araç/component/hedef varsa nedenini yazıp başarısız olur. Tam kapı bunu ilk adımda çalıştırır ve `RUSTUP_AUTO_INSTALL=0` ile devam eder. Eksikliği gidermek ayrı bir kurulum işidir; agent mevcut kurulum/indirme iznini ayrıca gözetir. Native Apple uygulamasını derlemek veya canlı pencere/simülatör/cihaz kontrolü yapmak uygun Xcode araçlarını ve kabul edilmiş lisansı da gerektirir; target'ın kurulu olması canlı kabul değildir.

Bakım kapısı Python 3.11+ ister; uygulama SDK'sını kurmak, Node veya Rust derlemek zorunda değildir. Kurulmamış SDK'ya dosya/klasör bağlantısı uygulamanın kendi kilit envanterinden denetlenir. Dosyanın başlığını veya satırını görmeyi gerektiren fragment denetimi kurulum yokken ayrı `unverified_sdk_fragments` listesinde kalır. Kurulu SDK'da hedef dosyanın hash'i ve fragment'in gerçek içeriği denetlenir; uygulamanın ürün kapısı yine kendi SDK kurulumunu doğrular.

## Genel test sahipliği

| Alan | Ne kanıtlar? | Kaynak/test alanı |
| --- | --- | --- |
| Dil | Parse/format round-trip, canonical metin, tanı konumu, type/isim kuralları ve page/template ayrımı | `crates/desen-core/src/syntax/`, `check/`, `types/`, `diag/`; `crates/desen-core/tests/` |
| Editor modeli | Genel komutlar, atomik grup, ret halinde değişmeme, seçeneklerin tip uyumu | `crates/desen-core/src/editor/`, `eval/`; Tasks tüketici kanıtı `apps/trials/tasks/tests/` |
| Yazarlık ve agent hattı | Yazarlık oturumu, kapsam, sunulan method'lar ve checkpoint'ler; ortak rehberin referansı ve kuralları, tek araç tanımı ve agent ad kuralı, MCP yaşam döngüsü, `desen-work` bağlam mesajı; `--package` IDE host'unun açılışı (çalışma dizinindeki paket dahil; durdurulmuş kaydın geçici klasörü yanında açılmaz), yalnız değişen dosyaları yalnız sahibine açık geçici klasörden, değiştirmede ad değiş tokuşuyla yolu hiç boş bırakmadan yazan, eşzamanlı içeriği (bırakmadan hemen önce yerinde yazılan özgün dosya dahil) ezmeyen, geri değiş tokuş edilemeyen veya geri konamayan dosyayı kurtarma makbuzuyla adlayan ve değişen klasörleri sync edip son çıktı kümesini diskle doğrulamadan ve yazdığı klasörü yeniden açmadan onaylamayan disk korumalı kaydı, taze açılışın reddedeceği dosyayı checkpoint'e almayan, checkpoint'leri ve bekleyen işlemleri tek kodlanmış ölçüyle tutan, kapanamayacak kuyruğu kabulden önce reddeden ve kaydedilen checkpoint'i onaylayan günlük; adsız kaydı, kabul eden çalıştırmanın izinden (ara adımı tek başına geçersiz atomik batch dahil) izlenip adlı `rename` veya silmeyle kapanan inceleme ([sayılar](authoring-api-tests.md)) | `crates/desen-core/src/authoring/`, `crates/desen-agent/`, `crates/desen-cli/src/host.rs` ve `host/`; süreç düzeyi `crates/desen-cli/tests/authoring_mcp.rs` ve `authoring_package.rs` |
| Çalışma anı | State, reaktivite, transaction, watcher, mount, keyed each, canvas yalıtımı ve dosya/handle ömrü | `runtime/`, `reactive/`, `value/`, `binding/` |
| Geometri ve metin | Yerleşim, space dönüşümü, font/Unicode/grapheme ve şekillenmiş metin | `layout/`, `paragraph/`, `text/`, `unicode/` |
| Motor girdi/çıktısı | Hit-test, focus, input, clipboard, touch/seçim, resize/rotate, kare ve semantics | `crates/desen-core/src/engine/tests/`, `interaction/` |
| Renderer | Draw part'lar, damage, compositing ve referans piksel sonuçları; `tests/images.rs` premultiplied görüntü, crop/örnekleme, transform/clip, opacity, resource ömrü ve bozuk resource reddini sınar | `crates/desen-render-cpu/` |
| Shell | Mesaj/wire, tick, platform input/IME/ağ/depo, yükleme ve güncelleme politikası | `crates/desen-shell*/`; web JavaScript testleri `crates/desen-shell-web/web/tests/` |
| Kalıcı store | Revision, atomic kayıt, kurtarma ve genel dosya sınırı | `crates/desen-store/` |
| CLI ve registry | Güvenli pull/register/run, archive bütünlüğü, immutable yayın ve build uyumu | `crates/desen-cli/`, `services/registry/` |
| Araçlar | Hazırlık/kurulum, proxy ve belge/source map doğruluğu | `tools/`, uygulamaya ait araçlar `apps/<uygulama>/` |

App'e özel isim, template sayısı, panel düzeni veya App kaynak paketi bekleyen doğrulama App'in kabul alanına aittir. Genel davranış için genel fixture kullanılır; ürün crate'leri App paketine/testine bağımlı olmaz. Testi taşımak assertion, bütçe veya feature kaldırma gerekçesi değildir.

Tüketici CLI beklentileri App, Run ve trials workspace'lerinde doğrudan test edilir; kök CLI bunları feature veya `#[path]` ile içermez. Genel macOS/iOS smoke fixture'ları kendi shell'lerinin `tests/` alanındadır ve `native-tests` geliştirme feature'ını kullanır. App UI kabulü ayrı uygulama kapısındadır. Klasör taşımak veya uygulamayı kök kapıdan ayırmak kapsam kaldırmak değildir; her değişen sahip kendi gerekli kontrolünü tamamlar.

## Platform kanıtının sınırı

Core'a sentetik mesaj vermek platformun o mesajı gerçekten ürettiğini kanıtlamaz. Simülatör seçicisini doğrudan çağırmak gerçek dokunma/klavye kanıtı değildir. Aynı şekilde simülatörün geçmesi fiziksel telefonun insan kabulü değildir. Kaynak, profile/build ayarları, ortam, yapılan gerçek adım ve sonuç ayrı kaydedilir.

Mobil metin seçiminin genel regresyonları `crates/desen-core/src/engine/tests/touch_selection.rs` içindedir; UIKit menü/oturum köprüsü kendi shell testleriyle doğrulanır. CJK ve renkli emoji çizimi, bütün IME/dil/cihazların kabulü veya App Store/TestFlight teslimi dar seçim testinden çıkarılmaz. [21 Ekim kabul sınırı](decisions/native-shell-publication.md) ve App'in işaretlenmemiş insan kutuları geçerlidir.

## Mimari ölçüm

```sh
cargo test --release -p desen-core --lib architecture_metrics -- --ignored --nocapture
```

Kaynak [metrics.rs](../crates/desen-core/src/engine/tests/metrics.rs), ölçümün ayrıntılı anlamı ve sınırları [performans belgesindedir](performance.md#ölçüm). Farklı tasarımlarda ve ölçeklerde yükleme, mount, değişiklik ve sessiz kareyi; deterministik iş sayılarını ve tutulan/bırakılan belleği raporlar. Süre sınırı koymaz. Ayırıcı sayımı RSS veya motorun bayt odası değildir; aynı süreçteki önbellekler ve profiller ölçüm karşılaştırmasında belirtilir.

Diğer genel ölçümler kendi testlerinde `--ignored` ile seçilir. Desen App'in seçim, kayıt veya kare süresi Desen mimarisinin ölçüsü değildir; 16 Ekim'den beri takip edilmez. Sayılar davranış doğruluğunun veya insan deneyiminin yerine geçmez.

## Yeni regresyon ve kanıt

Yeni test taban commit'te amaçlanan davranış yüzünden başarısız olmalı, adayda geçmelidir. Kaynak kopyasının Git kimliği çalışma dizininden doğrulanır; taban ve aday farklı çıktıları yanlışlıkla paylaşmamalı. Tanı için build cache'i kopyalanmaz. Debug tanı build'lerinde `CARGO_INCREMENTAL=0` kullanılır; release veya ürün bütçesi gevşetilmez.

Gerekli patch, log, kaynak hash'i ve sabitlenmiş program `artifacts/` manifestinde korunur. Sonuç “bekleniyor”, “çalıştırılmadı”, “başarısız” veya gerçek başarılı sonuç olarak yazılır. Yeni kayıtlar geldikten sonra geri dönüş eski kullanıcı storage'ını geri yüklemez.

## 16–17 Ekim'de kaldırılanlar

Kurucu App hız ölçümlerini ve App'in kendi arayüzünden tam kendini baştan kurma test hattını kaldırdı. Bu hat sessizce tekrar kapıya eklenmez. **App'in kendi içinde oluşturulup düzenlenebilir olması ürün ilkesidir ve kaldırılmadı.** Güncel authoring, küçük package kurma ve işlev testleri korunur; aynı şey tam self-rebuild kabulü olarak sunulmaz.

Eski test kataloğu ve kaldırılan test adları [tarihsel kayıtta](archive/tests-before-source-reorganization.md) korunur. Yeni işler bu eski sayılardan veya backlog'dan seçilmez. Kurucunun park ettiği konular yalnız [kurucu sorularında](founder-questions.md) kalır.

## 28 Ekim — A4 native data temeli

[69 dar kontrol](../artifacts/claude-agent-token-handoff/codex-takeover/architecture-completion/parallel-20261028/integration/a4-data-and-file-lifecycle/sixth-composition69/narrow/run.json) 57 core +11 Apple +1 native test olarak geçti; kaynak önce/sonra eşti. Yeni kaynakta [76 birleşik kontrol](../artifacts/claude-agent-token-handoff/codex-takeover/architecture-completion/parallel-20261028/integration/a4-data-and-file-lifecycle/checker-interface-and-oracle76-2/narrow/run.json) 64 core +11 Apple +1 native test, 76 pass/0 fail ve exit0 verdi, [tam core](../artifacts/claude-agent-token-handoff/codex-takeover/architecture-completion/parallel-20261028/integration/a4-data-and-file-lifecycle/core-lib-interface-fixed/receipt.json) aynı retained programla 1929 pass/0 fail/4 mevcut ignored, exit0 verdi ve [1192 kaynak/test girdisi ve gerçek harness bağları](../artifacts/claude-agent-token-handoff/codex-takeover/architecture-completion/parallel-20261028/integration/a4-data-and-file-lifecycle/current76-core-root-audit.json) ile doğrulandı. [İlk tam core](../artifacts/claude-agent-token-handoff/codex-takeover/architecture-completion/parallel-20261028/integration/a4-data-and-file-lifecycle/core-lib-first-composition/receipt.json) 1922 pass/7 fail/4 mevcut ignored, exit101 olarak değişmez korunur; bu koşu PASS değildir.

Beş eski oracle yeni desteği yanlışlıkla unsupported saymayacak biçimde taşındı: iki authoring kontrolü gerçek `upper`/R7403 konumunu ve checkpoint engelini korur; compiler kontrolü geçerli `data.binding`'i kabul ederken diğer gerçek R7403 beklentilerini korur; binding kontrolü artık geçerli page/store/clear/stream/multipart örneğini kabul eder, eksik entry `unbound`/R7302 denetimini tutar; stream action kabul edilirken contract'taki geçersiz stream alias'ı `LoadFailure::Check` kalır. İki mevcut artımlı checker testinin beklenen 2 ve1 kökü değiştirilmedi: `Read::Pagination` aynı lexical resolver'dan gerçek parametre akışını kaydeder; nested/warm source parametreleri ve whole-check oracle'ı korunur. Bunlar yeni assertion RED'i gibi sayılmaz.

[Native harness](../artifacts/claude-agent-token-handoff/codex-takeover/architecture-completion/parallel-20261028/integration/a4-data-and-file-lifecycle/native-all47-sdk-min/narrow/run.json) gerçek logda 46 pass/0 fail/1 mevcut ignored ve exit0 verdi; dış sayım makbuzunun exit1'i değiştirilmez, sınıflaması [ayrı root sınıflaması](../artifacts/claude-agent-token-handoff/codex-takeover/architecture-completion/parallel-20261028/integration/a4-data-and-file-lifecycle/native-all47-sdk-min-classification.json) ile ayrıca bağlanır. [Aynı retained pinle mevcut 8000 kontrolü](../artifacts/claude-agent-token-handoff/codex-takeover/architecture-completion/parallel-20261028/integration/a4-data-and-file-lifecycle/native-existing-8000-control/receipt.json) bir gerçek test geçti; yeni sunucu/port açılmadı. [Beş Apple SDK çapraz nesne/archive kontrolü](../artifacts/claude-agent-token-handoff/codex-takeover/architecture-completion/parallel-20261028/integration/a4-data-and-file-lifecycle/native-sdk-cross-metadata/receipt.json) exit0'dır; simulator/cihaz runtime veya insan kabulü değildir.

### 29 Ekim — Native cookie sahipliği ve kalıcı kabul

[Gerçek parent BASE3](../artifacts/claude-agent-token-handoff/codex-takeover/architecture-completion/parallel-20261028/integration/a4-data-and-file-lifecycle/cookie3-parent-base-red/root-classification.json), son client kapandıktan sonra session cookie kaybı ve iki host-only header assertion’ında başarısızdır. [Gerçek çalışan prefix01 BASE2](../artifacts/claude-agent-token-handoff/codex-takeover/architecture-completion/parallel-20261028/integration/a4-data-and-file-lifecycle/cookie-transport04-semantic-base/root-classification.json), aynı tam test dosyasıyla gerçek NSURLSession head’inde başlık sızıntısı ve kalıcı onay öncesi kabul assertion’larında 2 fail/exit101 verdi. Bu ikinci taban Git HEAD değildir; özgün çalışan prefix01 producer’ıdır. İlk hata sonrasındaki next-request, redirect ve store-failure kollarının tümüne RED denmez.

[Son 13 dar kontrol](../artifacts/claude-agent-token-handoff/codex-takeover/architecture-completion/parallel-20261028/integration/a4-data-and-file-lifecycle/cookie-final13/narrow/run.json) 13 pass/0 fail/exit0; [tam Apple library](../artifacts/claude-agent-token-handoff/codex-takeover/architecture-completion/parallel-20261028/integration/a4-data-and-file-lifecycle/cookie-apple-all-final/actual-program-binding.json) 59 pass/0 fail/1 mevcut ignored verdi. [Aynı son programla mevcut 8000 HTTP kontrolü](../artifacts/claude-agent-token-handoff/codex-takeover/architecture-completion/parallel-20261028/integration/a4-data-and-file-lifecycle/cookie-existing-8000-final/receipt.json) bu ignored testi ayrıca gerçek çalıştırdı. [Strict Apple/macOS Clippy](../artifacts/claude-agent-token-handoff/codex-takeover/architecture-completion/parallel-20261028/integration/a4-data-and-file-lifecycle/cookie-transport04-clippy-2/receipt.json), [fmt](../artifacts/claude-agent-token-handoff/codex-takeover/architecture-completion/parallel-20261028/integration/a4-data-and-file-lifecycle/cookie-format-final/receipt.json), [macOS delegate encoding](../artifacts/claude-agent-token-handoff/codex-takeover/architecture-completion/parallel-20261028/integration/a4-data-and-file-lifecycle/cookie-macos-delegate-final/receipt.json) ve [beş SDK object/archive metadata kontrolü](../artifacts/claude-agent-token-handoff/codex-takeover/architecture-completion/parallel-20261028/integration/a4-data-and-file-lifecycle/cookie-sdk-cross-metadata/receipt.json) geçti. Tam owned kaynak önce/sonra eşliği ve gerçek executable pinleri korunur.

İki transport testi yalnız private NSURLSession protocolClasses üzerinden gerçek Foundation callback/task/completion zincirini, public send/take yolunu ve gerçek byte saklayan kontrollü backend’i kullanır. Doğrudan Desen callback’i/acceptance pump çağırmaz; port veya global protocol açmaz. Kalıcı codec session-only/expiry/deletion kurallarını korur; başarısız write receipt’i sonraki başarıyla değiştirilmez. Bu fixture’lar gerçek DNS/TCP/TLS, OS Keychain, process restart, WebSocket transport, cihaz veya insan kabulü değildir. Interface sonrası diğer 21 semantik BASE, App/yeni SDK ve son framework/App kapıları açık kalır.

### 29 Ekim — Son native temel koşusu

[Birleşik son koşu](../artifacts/claude-agent-token-handoff/codex-takeover/architecture-completion/parallel-20261028/integration/a4-data-and-file-lifecycle/final-native-foundation-suites/receipt.json), 05:34–05:44 UTC / 08:34–08:44 İstanbul aralığında core/CLI/Apple/native bütün hedeflerde 2335 pass/0 fail/5 mevcut ignored ve exit0 verdi. Önceki 76 kontrol aynı koşuda tam birer kez geçti; core 1924 pass/0 fail/4 mevcut ignored verdi. [Gerçek 25 program/CLI child bağları](../artifacts/claude-agent-token-handoff/codex-takeover/architecture-completion/parallel-20261028/integration/a4-data-and-file-lifecycle/final-native-foundation-suites/actual-program-bindings.json) ve [1192 owned girdinin bağımsız hash/mode denetimi](../artifacts/claude-agent-token-handoff/codex-takeover/architecture-completion/parallel-20261028/integration/a4-data-and-file-lifecycle/final-native-foundation-root-audit.json) korunur. Önceki 1929 core sonucundan beşlik düşüş [aynı sources.rs dosyasının ikinci modül kaydının kaldırılmasıdır](../artifacts/claude-agent-token-handoff/codex-takeover/architecture-completion/parallel-20261028/integration/a4-data-and-file-lifecycle/source-test-registration-deduplication.json): beş canonical test ve bütün önceki özgün test adları son koşuda kaldı; assertion veya ignore gevşetilmedi.

[Son fmt](../artifacts/claude-agent-token-handoff/codex-takeover/architecture-completion/parallel-20261028/integration/a4-data-and-file-lifecycle/format-native-foundation-final-2/receipt.json) ve [beş paketin bütün hedeflerinde strict Clippy](../artifacts/claude-agent-token-handoff/codex-takeover/architecture-completion/parallel-20261028/integration/a4-data-and-file-lifecycle/clippy-native-foundation-final/receipt.json) exit0 verdi. [macOS gerçek Foundation delegate method encoding kontrolü](../artifacts/claude-agent-token-handoff/codex-takeover/architecture-completion/parallel-20261028/integration/a4-data-and-file-lifecycle/native-macos-delegate-encoding-final/actual-program-binding.json), [aynı son Apple programıyla mevcut 8000 HTTP kontrolü](../artifacts/claude-agent-token-handoff/codex-takeover/architecture-completion/parallel-20261028/integration/a4-data-and-file-lifecycle/native-existing-8000-final-2/receipt.json) ve [web HTTP 18 kontrolü](../artifacts/claude-agent-token-handoff/codex-takeover/architecture-completion/parallel-20261028/integration/a4-data-and-file-lifecycle/web-http-current-final/receipt.json) geçti. İlk HTTP denemesinde URL ortam değişkeni eksikti; [ayrı sınıflama](../artifacts/claude-agent-token-handoff/codex-takeover/architecture-completion/parallel-20261028/integration/a4-data-and-file-lifecycle/native-existing-8000-final-classification.json) bu değişmez koşuyu ürün RED'i saymaz. Canlı pencere, cihaz, yeni SDK/App teslimi ve son framework/App kapıları bu sonuçlardan çıkarılmaz.

[Orijinal BASE48](../artifacts/claude-agent-token-handoff/codex-takeover/architecture-completion/parallel-20261028/integration/a4-data-and-file-lifecycle/original-base48-import-fixed/narrow/run.json) başarısızlıkları kısmen yeni capability/admission sınırındadır; bütün derin davranışların RED'i değildir. Bu temel koşunun cutoff’unda cookie BASE’i açıktı; sonraki cookie dilimi yukarıda ayrı doğrulandı. Interface sonrası 21 semantik BASE **açık** kalır. App/yeni SDK teslimi, son framework/App kapıları ve A4 bütünü tamamlanmış sayılmaz; test/bütçe/sınır gevşetilmedi.

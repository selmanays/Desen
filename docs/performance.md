---
type: plan
status: planned
scope: core
---

# Performans mimarisi

Son güncelleme: 2026-11-04

İlke [decisions.md](decisions.md) #18'dedir: engine sadece görüneni ve değişeni hesaplar, tasarımcı hiçbir performans ayarı yapmaz. Bu doküman ilkenin nasıl gerçekleneceğini söyler. Kabul edilmiş bir tasarımdır; spec değişiklikleri engine'le birlikte, yol haritasının adımlarında girer. O zamana kadar geçerli kurallar spec'tekilerdir.

## 4 Kasım — Canlı bölge bellek sayımı

A8 son App koşusunun gerçek native örneği, her kirli canlı bölgede bütün tutulmuş duyuru değerlerinin tekrar sayıldığını gösterdi. Aynı collect batch’inde bu iş kareseldi. Kirli kümenin gerçek alt/üst byte farkı artık her başarılı eklemede güncellenir; tam değer sayımı batch sonunda bir kez ve tamamlanan task sonunda yapılır. Paylaşılan bellek bütçesi, duyuru içeriği/sırası ve yinelenen işaretin davranışı değişmez.

[Yeni tek regresyonun C5 tabanı](../artifacts/claude-agent-token-handoff/codex-takeover/a8-closure-20261103/accounting-fix/base-run-3/receipt.json) gerçek iş sayacı assertion’ında reddedildi; [aynı test baytlarıyla ardıl](../artifacts/claude-agent-token-handoff/codex-takeover/a8-closure-20261103/accounting-fix/green-run/receipt.json) 32/128/512 bölge, tam Least/Most eşliği ve N duyuruyu doğruladı. Aynı derlemede 25 ilgili kontrol geçti. Bunlar assertions/overflow açık opt0 tanı koşularıdır. Ardından aynı testin bulunduğu [son normal tam framework](../artifacts/claude-agent-token-handoff/codex-takeover/a8-closure-20261103/framework-gate-4/receipt.json), doğrulanmış SDK0.9.1 ve kendi son App/tek213 UI/aynı8000 teslimi de geçti; [A8 kaydı](tests.md#3-kasım--a8-etkileşim-ve-erişilebilirlik-doğrulaması) son kaynak bağlarını taşır. İlk yanlış manifestli test startup’ı ve kesilen önceki App makbuzu başarı sayılmaz.


## 3 Kasım — A6 seçili kaynak doğrulaması

Tembel maddeleşme gerçek kaynak hücrelerini korur; kullanılmayan saf derived, template parameter, each item/index ve bind-alias graph adresleri ilk gerçek tüketiciye kadar kurulmaz. Yeniden kurma değer çalıştırmaz, UID veya mount sırası tüketmez. Gözlemci state, geçmiş, istek, timer, girdi ve native kaynak sahiplerini değer çalıştırmadan karşılaştırır.

Layout’ın gerçek yerel ölçüm sertifikası, dokunulan düğümler ve önceki yerleşen pencere; kaynak okuma, readout, görünürlük ve çizim hazırlığının frontier’ını verir. Bağımsız dyadic doğrusal ölçümde prefix güncellenir; coupled/non-dyadic veya sertifikasız geometride tam canonical yol korunur. Kamera, kırpma ve tek gerçek boyut değişiminde 32/128/512 satırlı düz ve iç içe tasarımlar tam referansla eş kaldı. Çizim sırası tam kardeş bucket’ının gerçek mixed-z kararını ve kaynak sırasını korur; gizli kardeşler, signed-zero, fixed katman ve ghost sırası için eşik büyütülmedi.

Gerçek lifecycle.update hedefleri ve listener sırası, Graph’ın structure sürümüne bağlı yeniden kurulabilir cache’tir. Yalnız gerçek sahipler tutulur; rollback, remount, navigation ve listener detach geçerliliği yeniler. İki uzak listener’ın yerel güncellemesinde gerçek sibling-order taraması üç ölçekte de sıfırdır. Cull edilmiş ama daha önce ölçülmüş hedefin yeni konumu, tam bir callback, sessiz karede tekrar olmaması ve yeni mount kimliği bağımsız beklenen günlüklerle doğrulandı; bu yardımcılar ayrıca BASE diye sunulmaz.

[61 kritik kontrol](../artifacts/claude-agent-token-handoff/codex-takeover/a6-closure-20261102/critical7-scoped-current/receipt.json), [geniş üç-mod karşılaştırması](../artifacts/claude-agent-token-handoff/codex-takeover/a6-closure-20261102/critical7-wide-oracle/receipt.json) ve strict Clippy seçili1089 girdide geçti. İlk üç frontier BASE/GREEN’i aynı test dosyasıyla; sonraki callback maliyet BASE’leri [tam korunmuş kaynakla](../artifacts/claude-agent-token-handoff/codex-takeover/a6-closure-20261102/scoped-BASE-source.json) bağlıdır. Ek toplam iş/safety kontrolleri ve eş anlamlı lint düzeltmeleri dosya bayt sınırı yaratır; bütün dosyalar için aynı-bayt çifti iddiası yoktur.

SDK0.7.0, `Layout::node` için native prefix’i yansıtan sahip olunan `NodeLayout` değerini getirir. `Scene::layout_update_targets` gerçek native hedefleri bildirebilir; bilinmeyen Scene tam yolu korur. Bunlar tasarımcıya performans ayarı eklemez. Son framework kapısı, gerçek native/Wasm ölçümü, değişmez SDK0.7.0 ve App’in kendi kapısı ile aynı8000 teslimi tamamlandı; [A6 kabul kaydı](tests.md#3-kasım--a6-seçili-kaynak-doğrulaması) özgün kapsamı kapatır. Bu, bütün performans yol haritası için evrensel O(1) iddiası değildir.

### Son kapının yakaladığı düzeltmeler

İlk tam framework kapısı 2409 Core kontrolü geçti/2 ret/4 mevcut ignored ile durdu; `check: ok` yoktur. Yerel tahmini yerleşim, gerçek ölçüm kaydı olmayan culled satıra `measured` yazıyordu; native `Info.live` koşulu canonical yolla eşitlendi. Referans motorun toplu cache retirement’ında kalan reader boşlukları aynı sıra ve geri bağlantılarla sıkıştırılır; normal unlink eşiği değişmedi.

Sessiz karede yalnız diagnostic cache silmesinin ürettiği source-owner ipuçları, gerçek bekleyen olaylardan ayrı gözlenir. Kuyruklar alınmaz/silinmez; boş semantic sınırdan gelen yayın provenance’ı, Graph değişim/clock/gerçek owner activity damgasıyla sınırlıdır. Gerçek insert aynı owner’a birleşse de, touch, sonuç invalidation ve tüketim görünür kalır. Aynı sahibin aynı temiz bağa yeniden atanması mutasyon değildir.

Hareket belleği aynı mesaj akışıyla önce yalnız Normal motorda gerçek thread allocator üzerinden sınanır; sonra tam üç-mod oracle çalışır. Özgün active `held<=warm` sınırı iki fazda da, ölçekler arası native delta sınırı Normal fazında korunur. Üç referansın toplamına kasıtlı cache silme defterleri de girer; bu toplam native maddeleşme sayısı diye sunulmaz. Isınma noktası, ölçekler, rezervler, mesajlar ve sayısal eşikler değişmedi. [Son tanı koşusu](../artifacts/claude-agent-token-handoff/codex-takeover/a6-closure-20261102/critical13-native-memory-scope/receipt.json) optimizasyonsuz üç kontrolü geçti; Normal delta32/128/512’de10801 istenen bayttır. Bu sayım RSS veya bütün Engine heap’i değildir; [kapsam kararı](../artifacts/claude-agent-token-handoff/codex-takeover/a6-closure-20261102/motion-measurement-scope-decision.json) eski ham retleri korur. Son normal/release Core, tam framework ve App kapıları bu düzeltmeleri geçti; önceki ham retler değişmez tutulur.

### 3 Kasım — Gerçek native/Wasm ölçümü

[Son kaynak ölçümü](../artifacts/claude-agent-token-handoff/codex-takeover/a6-closure-20261102/final-architecture-measurements/receipt.json), gerçek release Core programında altı vaka × üç tekrar ve vaka başına on değişimi geçti. Aynı altı public WebShell trace’i son ürün Wasm’ında üçer kez oynatıldı; 18 tekrarın wire ve tam piksel çıktısı eşti. Bunlar Core süresi/istenen thread baytları ile WebShell CPU/wire/linear memory kapsamlarını birbirine veya App hızına dönüştürmez.

Ölçüm listelerinin root’u `fit`; child scroller’ın `fill` yüksekliği içerik ölçümünde `fit` olur. Sınırsız fit scroller gerçek tüm içeriği ölçerek kutusunu büyütür (schema01 L4/L13; schema03 S3/S5). 10.000 kartta düz fixture 10.001, zengin fixture 60.001 Frame parçası üretir; bütün kartlar gerçek scroller penceresindedir. Bu tasarımda çizim yürüyüşü ve muhafazakâr aktif-frontier bucket/sort hazırlığı N ile artar; sıralamanın her adımının semantik olarak zorunlu olduğu iddia edilmez. Sonlu viewport’taki 32/128/512 yerel frontier regresyonları bu ayrı tam-content fixture ile karıştırılmaz. Fixture, bütçe veya eşik değiştirilmedi; önceki “orta kart ekran dışında” açıklaması düzeltildi.

## Neden

27 Eylül ölçümleri [build-log.md](build-log.md)'dedir (11:24): 10.000 öğede açılış 3,8 sn, kaydırma 371 ms, bellek 1,2 GB. Engine her mount edilmiş thing için iş yapıyordu; sanallaştırma yerleşimi ve çizimi atlıyor, öğeleri kurmayı atlamıyordu. Aşağıdaki yol haritası bu daha büyük işi kapsar.

## Ölçüm

Desen'in hızı ve belleği, tek bir uygulamaya bağlı olmadan, farklı biçimde yazılmış tasarımlarla ve birden çok ölçekte ölçülür. Desen App (editör) Desen ile yapılmış bir uygulamadır; onun hızı Desen'in ölçüsü değildir ve 16 Ekim'den beri takip edilmez.

- **Mimari ölçüm testi** (`crates/desen-core/src/engine/tests/metrics.rs`):

  ```bash
  cargo test --release -p desen-core --lib architecture_metrics -- --ignored --nocapture
  ```

  - **Tasarımlar ve ölçekler.**
    - Anahtarlı kart listesi ve kart başına yedi Thing'li aynı liste: 1.000 ve 10.000 öğe.
    - Az Thing'li, türetilmiş değerleri büyük bir liste: 10.000 ve 100.000 öğe.
  - **Adımlar.** Yükleme (paketi okuma, denetim ve derleme), açılış (mount, kareler duruluncaya kadar), bir düğmeye on tıklama ve sessiz bir kare. Her tıklama ortadaki kartın bir değerini ve sayacı yazar. Bu fixture’de root `fit` olduğu için scroller içerik yüksekliğine büyür; orta kartın ekran dışında olduğu varsayılmaz.
  - **Raporlananlar.**
    - Süreler ortanca, %90 ve en kötü değer olarak verilir; eşik konmaz. Her vaka üç kez koşar: değişiklik için 30 süre (üç tekrar × on tıklama), diğer adımlar için üç süre vardır; üç sürede %90 en kötü değerle aynıdır. Ortanca ve %90, sıralı süreler arasında (N−1)·q'nun yuvarlandığı sıradaki değerdir. Süre kare çıktılarını toplamayı ve sayan ayırıcının maliyetini içerir; doğrulama ve özet hesabı süreye girmez. Altı vaka ve tekrarları aynı süreçte ve thread'de koşar; yeni bir motor kurmak süreç önbelleklerini boşaltmaz, önbellekler paylaşılabilir. Ayrı, soğuk bir süreçte ölçüm yapılmıyor.
    - Makineden bağımsız sayılar: mount edilen Thing, karedeki parça ve hasar sayısı; değişiklik için yalnız ilk tıklamadan.
    - Bellek: thread'in ayırıcı sayımının koşunun başındaki sayıma göre net farkı. Yüklemeden, açılıştan ve on tıklamadan sonra, testin kendi tamponları bırakılmışken alınır; motor gittikten sonra kalan da raporlanır. Yalnız ilk tekrarınki basılır. Koşudan önce tutulan önbellekleri, işlemin bellek ayak izini (RSS) ve motorun bayt odasını ölçmez.
    - Davranış özeti: yükleme cevabının ve her kare çıktısının özeti. Diğer cevaplar ve motorun iç durumu girmez. Test onu aynı derlemenin üç tekrarında karşılaştırır; iki derlemeyi basılan özetlere bakan kişi karşılaştırır.
  - **Kendi kontrolleri.** Yükleme başarılıdır ve hiç tanı yoktur, açılış çizer, her tıklama kendi değerini yazar ve sayacı bir artırır, kareler en çok 16 tick'te durulur, sessiz kare hiçbir şey çizmez. Thing ve parça sayıları ile özet üç tekrarda aynıdır; bellek karşılaştırılmaz.
- **Diğer genel ölçümler.**
  - `runtime/tests/lists.rs` (`measure_keyed_list`): çalışma anının liste uzunluğuyla ölçeklenmesi.
  - `layout/tests/perf.rs` (`layout_5000_nodes`): yerleşim.
  - `editor/tests.rs` (`measure_the_option_sets`): belge düzenleme modelinin seçenek kümeleri ve soru başına süresi.
  - `crates/desen-shell-web/tests/lists.rs` (`list_times`) ve `tools/performance/web-scroll.mjs`: web kabuğu ve WebAssembly'de kaydırma.

- **Aynı altı vakanın gerçek Wasm karşılaştırması.** Native ölçümün üç saf tasarım üreticisi `metrics/fixtures.rs` içinde tek kaynaktır. Geliştirme örneği `crates/desen-shell-web/examples/architecture_trace.rs`, aynı arşiv/seed7/800×600 ortamı ve on gerçek tıklamayı public WebShell üzerinden çalıştırıp gerçek wire ve tam mevcut piksel SHA’sını üretir. Native kontrol her yazıyı ve 16tick durulma/sessiz kare kurallarını korur. `tools/performance/architecture-wasm.mjs` aynı mesajları son ürün Wasm C ABI’sinde altı vaka × üç tekrar olarak oynatır; wire/piksel ve tekrar özetlerini tam eş karşılaştırır. Ürün ABI’sine, feature’ına, bütçesine veya bağımlılığına yeni alan eklemez.
  - Wasm süreleri decode/core/CPU/wire çağrısını kapsar; native Core-only süreyle aynı kapsam diye sunulmaz. JS doğrulama ve piksel hash’i bu sürenin dışındadır.
  - Wasm bellek gözlemi linear memory byteLength’tir; native özel allocator/Work sayacı, Engine’in tutulan heap’i veya RSS değildir. Bu özel sayaçlar mevcut native ölçümde ayrı kalır.
  - Komutlar ve yeni çıktı dizini sözleşmesi [araç sahibinde](../tools/performance/README.md) tanımlıdır. Aracın bulunması koşunun geçtiği veya fiziksel platform/App kabulü anlamına gelmez.

- **Doğruluk ve iş sayaçları.**
  - Motor testlerindeki sayaçlar, bir değişikliğin kaç düğümü okuduğunu, kaç hesap ve ayırma yaptığını sayar.
  - Bildirimli ve tam yol karşılaştırmaları ile sayan ayırıcı testleri, kazancın davranışı değiştirmediğini gösterir.

Hedef ölçekler 10.000 ve 100.000 öğedir, native ve WebAssembly'de ([engineering.md](engineering.md)).


## 31 Ekim — 0.5.1 native/Wasm kesiti

30 Ekim23:11–23:12UTC /31 Ekim02:11–02:12İstanbul’da, derleyici çalışmazken aynı altı vaka × üç tekrar ve vaka başına on değişiklik doğrulandı. [Native Core](../artifacts/claude-agent-token-handoff/codex-takeover/architecture-completion/parallel-20261028/coordinator-reviews/final051-post-gate-native-and-artifact-20261030/architecture-metrics/receipt.json)1/0, [son ürün Wasm’ı](../artifacts/claude-agent-token-handoff/codex-takeover/architecture-completion/parallel-20261028/coordinator-reviews/final051-post-gate-native-and-artifact-20261030/wasm-six-by-three/result.json)18 replay ile native public wire ve tam piksel hash’lerine eş çıktı. Programlar normal release Cargo artifact’ları ve1440 aynı kaynak girdisiyle bağlıdır.

| Tasarım | Öğeler | Native Core değişiklik ortancası (ms) | Wasm değişiklik ortancası (ms) |
|---|---:|---:|---:|
| Liste | 1.000 | 4,80 | 8,02 |
| Liste | 10.000 | 60,96 | 97,51 |
| Zengin liste | 1.000 | 16,04 | 24,87 |
| Zengin liste | 10.000 | 204,33 | 307,02 |
| Türetilmiş liste | 10.000 | 3,86 | 4,85 |
| Türetilmiş liste | 100.000 | 40,77 | 47,90 |

Native sayan ayırıcı/Core kapsamıyla Wasm’ın decode/Core/CPU çizimi/wire kapsamı farklıdır; linear memory, native heap veya RSS değildir. Bu altı fit-root fixture yeni culled yeniden-ölçüm dalının özel kanıtı değildir; o dalın aynı testli iki BASE/GREEN’i [ayrı kayıtlıdır](tests.md#30-ekim--culled-öğenin-yeniden-ölçülen-boyutunun-korunması). Süre eşiği/ürün bütçesi değişmedi; App hızı ve tüm mount yol haritasının tamamlanması iddia edilmez. Önceki0.5.0 kesiti aşağıda korunur.

## 30 Ekim — Son native/Wasm ölçümü

Son normal release kaynakta altı vaka × üç tekrar ve vaka başına on gerçek değişiklik tamamlandı. Native Core ölçümü 1/0; public native WebShell oracle’ı ve son ürün Wasm’ının wire/tam piksel karşılaştırması exit0 verdi. [Ham koşular ve kaynak/program bağları](../artifacts/claude-agent-token-handoff/codex-takeover/architecture-completion/parallel-20261028/coordinator-reviews/a6-final05-actual-six-case-measurements-20261030/receipt.json), [sonuç özeti](../artifacts/claude-agent-token-handoff/codex-takeover/architecture-completion/parallel-20261028/coordinator-reviews/a6-final05-actual-six-case-measurements-20261030/independent-summary.json).

| Tasarım | Öğeler | Native Core değişiklik ortancası (ms) | Wasm değişiklik ortancası (ms) |
|---|---:|---:|---:|
| Liste | 1.000 | 4,73 | 7,95 |
| Liste | 10.000 | 60,80 | 95,92 |
| Zengin liste | 1.000 | 16,03 | 24,48 |
| Zengin liste | 10.000 | 203,03 | 303,09 |
| Türetilmiş liste | 10.000 | 3,82 | 4,88 |
| Türetilmiş liste | 100.000 | 40,51 | 48,06 |

Sütunlar eşit maliyet kapsamı değildir: native süre sayan ayırıcıyla Core akışını; Wasm süre decode/Core/CPU çizimi/wire üretimini içerir. Linear memory byteLength özel native heap veya RSS sayılmaz. Tek süreçte cache paylaşımı ve üç tekrarlama yöntemi yukarıdaki gibidir; bunlar zaman garantisi, uygulama hızı veya gelecekteki bütün mount yol haritasının tamamlanması değildir. Eşik, assertion veya ürün bütçesi gevşetilmedi.

## Son beş günün mekanizmaları (11–16 Ekim)

Hepsi genel motor mekanizmasıdır. Kaynak denetiminde (16 Ekim) ürün kodunda bir uygulamanın adına, rolüne, yoluna ya da ona göre ayarlanmış bir sabite bağlı istisna bulunmadı. Tutulan çizimlerin ortak oda sınırı motorun tuttuğu baytlardan hesaplanır; App ayarı değildir. Derlenmiş belge ve denetim önbelleklerinin giriş sayıları sabit ve geneldir.

- **Kare işi değişenle orantılı** (9043c583, 22daf454, bf298b1b, 872f657e, 1710a1ae):
  - graph, okuması bayatlayan Thing'i bildirir;
  - layout ve semantics yalnız bildirilenleri doğrular;
  - id indeksi yalnız id taşıyabilen Thing'lerde yeniden kurulur;
  - çizim ve semantics değişmeyen girdileri yeniden kullanır;
  - ad araması katman indeksinden yapılır.
- **Tutulan çizimler ve ortak oda** (bb12d96f … d767df18):
  - `expand`'in açtığı ağaçlar tutulur ve yalnız değerler değişince yerinde güncellenir;
  - motorun odası (graph slotları, program, motorun tek başına tuttuğu sonuçlar, Thing tabloları) aşağıdan sayılır;
  - kayıtlar yukarıdan tartılır ve en son kullanılan önce odaya sığdırılır;
  - sınırlar sayan ayırıcıyla ve mutasyonlarla sınandı.
- **Bırakılan handle'lar** (16 Ekim, e0375f32): görev sonunda defter toplamadan önce, hiçbir state'in tutmadığı bir handle'ı tutan çizim önbellekten bırakılır. Böylece isteğin sonucu ve dosya baytları çizim yüzünden yaşamaz. Defterin kendi kuralı aynıdır: yalnız başka tutucusu kalmamış, bitmiş bir handle toplanır. Bir çizime doğrudan verilen dosya referansları bu düzeltmenin kapsamı dışındadır ve ayrıca doğrulanmadı.
- **Çizimin ortam okumaları** (f4bc9ea2): tutulan bir çizim, kaydettiği her ortam okuması aynı değeri aynı kaynaktan veriyorsa yeniden kullanılır.
- **Dosya başına denetim** (d95a933d, e3177afd, 66e7c375, ded4d4e3, cdc9efd7):
  - bir düzenlemeden sonra yalnız değişen dosyalar hazırlanır, yazdırılır ve hash'lenir;
  - başka dosyaları okuyan yürüyüşler, okudukları aynıysa yeniden kullanılır;
  - sonuç tam denetimle karşılaştırılarak sınanır.
- **Değerlendirme ve çalışma anı** (ebf344d8, 962e4cb7, 94c95150, 21906d08, b460bab6, 71a0a498, 36fb3c31):
  - gereksiz ayırma yapılmaz;
  - alan okumaları izlenir;
  - bakım yalnız kirli yolları yürür;
  - değişmeyen kaynak dosyaları korunur.
- **Çizici ve web** (e0e28ae9, 5dd30dc8, 606f26c6, d146a108, 75657894, f1be4754):
  - maske ve kaynak birleşimi yeniden kullanılır;
  - parçalı hasar için hazırlık bir kez yapılır;
  - Worker'da sunum;
  - değişmez web runtime'ı.

## 29 Ekim — Yeni native doğrulama dilimi

Genel kirli layout senkronizasyonu, görünmeyen çizim payload’ının bırakılması ve focus/capture/text-selection retention’ı; tembel memo payload’ı, sibling bucket hazırlığı, paylaşılan dependency snapshot ve soğuk graph slotları son native kaynakta uygulanmıştır. Özgün Git tabanındaki 19 gerçek iş/bellek/geometri assertion’ı ve son tüm core koşusu [test makbuzunda](tests.md#29-ekim--native-library-ve-artımlı-çizim-entegrasyonu) kayıtlıdır. Eşik veya ürün bütçesi büyütülmedi. Bu dilim tüm mount/maddeleşme yol haritasını, web/telefon/App teslimini veya insan kabulünü kapatmaz; aşağıdaki kalan model ve planlar ayrıca sürer.

## Emekliye ayrılan App ölçümleri

5–16 Ekim aşama kayıtları Desen App'in seçim, kayıt ve editöre dönüş süreleriyle ve App'in kendini baştan kurduğu test hattıyla ölçülüyordu. 16 Ekim kurucu kararıyla bu ölçümler ve hedefler kaldırıldı. 17 Ekim'de App panellerinin taklidinde kare sürelerini basan `playground_frame_times` da kaldırıldı. Kayıtların tam metni git geçmişindedir (`git show f4bc9ea2:docs/performance.md`), ham kanıtlar `target/` altında durur.

## Model: mount ve maddeleşme

- **Mount dilin kavramıdır ve anlamı değişmez** ([language/07](language/07-runtime.md) §8). Mount edilmiş bir thing'in state'i, watcher'ları, timer'ları, lifecycle'ı, aramaları, Tab sırası ve semantics tree'deki yeri vardır; ekranda olsun olmasın.
- **Maddeleşme engine'in önbelleğidir.** Engine bir thing için kurduğu her şeyi (hücreler, graph node'ları, layout node'u, şekillenmiş metin, draw part'lar, semantics node'u) istediği an atıp yeniden kurabilir. Planlanan kural (07 §5.9): kurmak hiçbir değer çalıştırmaz, başarısız olabilecek hiçbir şeyi değerlendirmez, `uid()` ya da sıra numarası tüketmez. Her message akışı için sonuç, her şeyi her an maddeleşmiş tutan bir engine'inkiyle bit bit aynıdır.
- **Yerleşim terimleri** (schema/03 S7): her scroller'ın içindeki `each` kopyaları her layout'ta ya *yerleşir* ya da *ayıklanır*. Ayıklanan öğe yerini tutar ama yerleşmez, çizilmez, isabet almaz ve semantics diff'ine girmez. Focus, erişilebilirlik imleci, bir capture ya da metin seçimi tutan öğe *tutulur* ve nerede olursa olsun yerleşir.

## 1 Kasım — Yerel ölçüm ardılı

Tek değişen öğenin gerçek ölçümünde topology hazırlığı, prefix güncellemesi ve projected geometry okumasını birleştiren genel ardıl uygulandı. Dyadic ve birbirinden bağımsız doğrusal ölçümlerde yerel yol; diğer geometride tam canonical çözüm korunur. [Uygulama makbuzu](../artifacts/claude-agent-token-handoff/codex-takeover/sdk053/completion-audit-20261101/Core14-local-solver-adopt1/receipt.json) GREEN veya A6 kapanışı değildir; geniş yol haritası ve son normal doğrulama açık kalır.

## 29 Ekim — Tutulan görünür çizim sınırı

Yerleşim/sıra/ghost değişiminde hazırlanan sparse paint frontier, görünümün yalnız renk gibi boya değeri değişirken ayıklanmış sibling’leri yeniden dolaşmasını önler. Gerçek `DRAW_VISITS` yerinde kaldı; hazırlık işi `PAINT_ORDER_WORK`, yeni kapasite Pipeline’ın kendi heap hesabındadır. Mevcut 32/128/512 ölçekli üç modlu hareket/iş/bellek kontrolü [239 kontrolün](../artifacts/claude-agent-token-handoff/codex-takeover/architecture-completion/parallel-20261028/integration/a5-library-and-embedded/current-critical-exact239-exec0-2/receipt.json) içinde geçti. Bu optimizasyonsuz tanı doğrulamasıdır; normal profil/son kapılar ve aşağıdaki geniş yol haritası bütünü henüz kapanmadı.

## Kararlar

1. **Her scroller ayıklar; tasarımcı performans ayarı yapmaz.** Mevcut güvenli ayıklama yolu artık her scroller tarafından kullanılır; eski `scroll.virtualization` satırı geçiş uyumluluğu için okunur, optimizasyonu açıp kapatmaz ([S7](language/schema/03-interaction-input.md#09--scroll--viewport)). Satırın dil yüzeyinden kaldırılması ve aşağıdaki daha geniş boyut ağacı/kenar bütçesi adımları ayrı kalan işlerdir. Üç modlu gerçek cache boşaltma, hareket ve iş/bellek kontrollerinin 30 Ekim dilimi [test rehberinde](tests.md#30-ekim--vektör-bind-ve-cache-doğruluğu) kayıtlıdır; son release/Wasm/platform ölçümleri ayrıdır.
2. **Spec'in değişen yerleri sadece geometri ve erişilebilirliktir.** Tasarımın davranışı değişmez. Değişiklikler aşağıdaki listededir.
3. **Kaydırma ekseninde boyutlar 1/64 px'e yuvarlanır.** Böylece öğe konumları O(log N)'lik bir ağaçla toplanır ve determinizm bozulmaz (07 §14).
4. **Pencere kenarındaki öğeler kare başına bütçeyle doldurulur.** Görünen alan her zaman tamdır.
5. **Semantics tree'nin anlamı aynı kalır, diff'i görünenleri ve ekran dışındaki içeriği ayrı taşır** ([web.md](web.md)). Duyurular ve ilişkiler tree üzerinde karar verilir. Scroller'lar birer node'dur ve bounds scroller'a görelidir; böylece bir kaydırma karesi yalnızca bir node'u ve giren ya da çıkan öğeleri değiştirir.
6. **Maliyet sınırları spec'e karmaşıklık garantisi olarak girer (yeni 07 §18).** Mesajsız bir kare O(1)'dir. Bir kare O(değişen + tasarımın istediği iş + yerleşimi değişen öğeler + log N) iş yapar. Bir kopyayı mount etmek O(1)'dir. Ayıklanmış bir öğe, tanımının üretmeyeceği değerler dışında O(1) bellek tutar. Sayısal hedefler [engineering.md](engineering.md)'deki ölçüm kapılarıdır.
7. **Doğruluk bir oracle ile korunur.** Her kayıtlı message akışı üç modda çalışır: her şeyi maddeleştiren, normal ve her karede her şeyi atan. Bu üç modun state'i, Frame'leri, semantics diff'leri, request'leri ve diagnostic'leri bit bit aynı olmalıdır.

## Spec değişiklikleri

Yol haritasının 3. adımında girer.

| | Değişiklik | Yer |
|---|---|---|
| 1 | Her scroller ayıklar; `scroll.virtualization` silinir, kalan satırı D2102'dir. | schema/03 S7 |
| 2 | Boyut ve aralıklar 1/64 px'e yuvarlanır. Bir öğenin ölçülmüş boyutu yerleştiği boyuttur, ölçüm sırasına bağlı değildir. Ölçülmemiş öğe, kendi satırlarının sabitlediği boyutu grup ortalamasından önce kullanır. | S7 |
| 3 | Tutulan öğeler pencere dışında da yerleşir. | S7 |
| 4 | Pencere kenarı MARGIN_ITEMS bütçesiyle dolar; kalan iş R7205 değildir. | S7, 07 §7.5 |
| 5 | Ayıklanan öğe `lifecycle.update` almaz; property'leri okunduğunda değerlendirilir. | S7, 07 §5.4 |
| 6 | Ayıklanan öğenin descendant'ları hiç yerleşmemiş gibi okunur. | S7 |
| 7 | `scroll S to start` ve `end` o uçtaki öğeleri önce yerleştirir; ayıklanmış bir öğedeki snap noktası tahmini kutusundan alınır. | S7, 06 §2.5 |
| 8 | Sanal öğeler üstündeki `fit` grid kolonu o ana kadar ölçülenlerle boyutlanır. | S7, schema/01 L8 |
| 9 | Semantics diff'i sadece görünen node'ları taşır. Scroller'lar node'dur, bounds scroller'a görelidir, `index` görünen kardeşleri sayar. | schema/05 A1, A2, A6; 09 §5.9 |
| 10 | Görünmeyen bir thing'i adlandıran `assist` o thing'e uygulanır. | 06 §8 |

## Yol haritası

| Adım | İş |
|---|---|
| 0 | 10.000 ve 100.000 öğelik liste ölçümleri, native ve WebAssembly'de. Bugünün rakamları kaydedilir. |
| 1 | Ölçülen düzeltmeler: atanmamış property'ler için node yok, property kimlikleri, metni ancak gerekince şekillendirmek, karesel algoritmaların giderilmesi. (Tamam: seçim değişimi 80 ms'den 2,5 ms'ye, 10.000 öğede bir düzenleme 1,8 sn'den 88 ms'ye indi.) |
| 2 | Oracle: üç modda aynı akışı çalıştıran test düzeneği. |
| 3 | Spec değişiklikleri ve `scroll.virtualization`'ın kaldırılması. |
| 4 | Her scroller'da ayıklama, boyut ağacı, tutulan öğeler, kenar bütçesi. |
| 5 | Sadece yerleşen ve görünen thing'ler için sunum (layout, metin, çizim, semantics). |
| 6 | Semantics diff'inin yeni biçimi: görünen node'lar, ekran dışı içerik alanları ([web.md](web.md)) ve sıra değişince kaymayan bir kardeş referansı. |
| 7–11 | Kopyaların adres olarak tutulması; tablolar, planlar ve overlay'ler; kolon olarak değerlendirilen watcher'lar; geçici scope'lar; tembel indeksler. |
| 12 | Kapalı ekranlar ve görünmeyen alt ağaçlar da önbellekten düşer. |
| 13 | Telefon ve WebAssembly ölçümleri; sabitlerin ayarı; ölçüm kapılarının dondurulması. |

1–6. adımlar 10.000 öğelik listeleri akıcı yapar. 7–12. adımlar 100.000 öğede açılışı ve belleği sınırlar. Projeksiyon: 10.000 öğede kaydırma karesi 371 ms'den 1–2 ms'ye, bir alanı düzenlemek 1,8 sn'den 0,3 ms'nin altına, bellek 1,2 GB'tan birkaç MB'a iner.

## Açık sorular

- FOLLOW_UP_TRANSACTIONS (100), büyük bir listede her satırın mount'ta çalışan watcher'larını keser. Bir maintenance'ın yarattığı round'ların ayrı bir bütçesi olmalı mı?
- VIRTUALIZATION_MARGIN, MARGIN_ITEMS ve 1/64 px telefondaki ölçümlerle kesinleşir.
- `existence.mounted` ile süzülen bir listede `set-size` kaynağı mı, mount edilenleri mi sayar?
- Kaydırmayan ama kesen kapsayıcılarda ayıklama.
- 1 milyon ve üstü öğe: `bindings.json`'dan bilinen bir toplam ve sayfaların bellekten düşmesi.

## Native kaynak karelerinin bellek sahipliği

FrameSnapshot/FrameStore, native Layer, glyph/image katalogları ve builder buffer’ları bir ortak seen kümesiyle sayılır. Gerçek alias/COW/son kullanıcı bırakma ve builder capture/release ölçümleri alt/üst sınırları doğrular; var olan eşik veya tolerans büyütülmedi. Bu, native paint/frame sahiplerinin alt toplamıdır; bütün Engine/World veya RSS bütçesi değildir. [Doğrulama](tests.md#29-ekim--native-kaynak-kare-bileşimi).

## Native source semantics sahipliği — 29 Ekim

Native kare alt toplamı semantics cache'ini içermez. `native_source_semantics_heap_bytes` yalnız Engine → Instances → child Engine projection/cache ve bekleyen SemanticsDiff payload kapasitelerinin gerçek sahipliğini sayar; tam Engine room veya süreç RSS'i değildir. Cache ilk gerçek child çıktısında kurulur, son owner kalkınca bırakılır. [281 ilgili kontroldeki](tests.md#29-ekim--kaynak-yenileme-ve-native-semantics) mevcut glyph ömrü kontrolü bu alt/üst ölçümü gerçek ayırıcı farkıyla karşılaştırdı.

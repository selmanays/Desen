---
type: guide
status: current
scope: desen-app
---

# App testleri

Bu testler Desen ile yapılmış App'in doğru çalışmasını sınar; App hız hedefi veya genel motorun performans ölçüsü değildir. Komut, kaynak kimliği, profil ve gerçek sonuç birlikte kaydedilir. Genel kapı ve platform/insan kanıt ayrımı [Desen test rehberinde](../.desen/sdk/docs/tests.md) tanımlıdır.

## 1 Kasım — SDK 0.5.3 son App kapısı

Normal Publish0.5.4 → pull ile alınan 72 dosyada [tam App kapısı](../artifacts/ai-design-migration/final053-app-gate-sd-20261031-5/receipt.json) `check: ok`/exit0 verdi: Rust sonuç satırlarında 473 geçti, 0 hata ve 12 mevcut ignored; 212 `app_web` testi dahildir. 1.198 App/SDK girdisi ve bütün tüketici kaynakları önce/sonra eşittir. Gerçek harness/listeler ve [CLI/backend çocuk bağları](../artifacts/ai-design-migration/final053-app-gate-sd-20261031-5/actual-child-bindings.json) korunur; kurulu967 SDK dosyası değişmez.

Önceki dört başarısız kapı ile sıfır-alan tanısı korunur; eski byte API yardımcıları ve mevcut authored tasarıma ait model envanterleri güncellendi, assertion ve sınırlar gevşetilmedi. Son normal backend/CLI/registry ve tarayıcı asset'leri aynı8000'de [gerçekten etkinleştirildi](../../../artifacts/claude-agent-token-handoff/codex-takeover/sdk053/normal053-activation2/receipt.json). Bu otomatik kontrol, fiziksel platform insan kabulü veya kurucunun ertelediği Claude canlı kontrolü değildir.

## 31 Ekim — SDK 0.5.2 ve yeni arayüz

72 dosyalı son adayda mevcut 212 `app_web` testi 212 geçti/0 hata/0 ignore, exit0 verdi; 1.192 App/SDK girdisi, aday ve gerçek harness önce/sonra eşittir. Özgün layout assertion’ı ve üç-pass sınırı değişmedi. Onaylı Layers tek satır/ellipsis ile genel koordinat/guard ifadelerinden kurulan caption alanı, ilk açılıştaki geçici konum zincirini giderir; Core’da App adı/role istisnası, sahte ölçü veya bütçe artışı yoktur. [Tam 212 makbuzu](../../../artifacts/claude-agent-token-handoff/codex-takeover/sdk052/caption-space-full-AppWeb212-actual2/receipt.json).

Gerçek PNG/JPEG kaynak baytlarının App handler/store → Save → yeniden açma → Publish → CLI kütüphanesi pull kontrolü de 1/0/0 geçti; ayrı CLI child iddiası değildir. [Görüntü makbuzu](../../../artifacts/claude-agent-token-handoff/codex-takeover/sdk052/source-image052-release-actual1/receipt.json). Canlı hesabın normal register/pull/check çağrıları ayrıca gerçek `0d8bd7dc…` CLI çocuklarıyla geçti; 72 kaynak ve 29 binding eşliği [yayınlamada](publishing.md#31-ekim--72-dosyalı-yerel-teslim) bağlıdır.

Bu 212 sonucu manifest’in yayımdan önceki0.5.3 adayına aittir; normal Publish yalnız sürüm metadata’sını0.5.4’e taşıdı. Son yayımlanmış kaynakta tam App kapısı ayrıca koşulacak; eski tam kapı veya bu dar sonuç onun yerine geçirilmez. İnsan/gerçek fiziksel platform ve ertelenmiş Claude kabulü ayrı kalır.

## 26 Ekim son yerel kapı

Son 0.5.3 tam App kapısı 2026-10-26 20:15:11–21:11:59Z (26.10 23:15:11–27.10 00:11:59 İstanbul) exit 0 / `check: ok` verdi: 443 Rust sonucu geçti, 0 hata, 12 mevcut ignore; 183 `app_web` testi dahildir. 222 App girdisi ve 66 yayın dosyası koşu öncesi/sonrası eşittir; gerçek harness/child pinleri hash/boyut/555 moduyla okundu ([ham makbuz](../artifacts/ai-design-migration/self-tokens-english/app-gate-3/receipt.json), [bağımsız denetim](../artifacts/ai-design-migration/self-tokens-english/app-gate-3/independent-audit.json)). Gerçek 8000 tarayıcısında ilk metadata dolumu, 9 koleksiyon, İngilizce Accounts/Chat ve Esc→Select→Tokens doğrulandı; tam kaynak fresh GET/r2322 byte eşit kaldı ([canlı kontrol](../artifacts/ai-design-migration/self-tokens-english/live/receipt.json)). İnsan kabulü ve ertelenmiş Claude canlı sınaması ayrıdır.

Üç yeni regresyon: App’in gerçek stil tokenlarıyla renk/boşluk değişimi, iki Undo/Redo, gerçek hesap Save ve yeni runtime’ın piksel/ölçüsü; App-owned İngilizce kontroller; ilk koleksiyon metadata dolumu ve değişikliksiz Save. İlk ikisinin test function byte’ları, üçüncü eklenince de aynıdır. Eksik-token/etiket ve metadata tuple assertion RED sınırları ayrı tutulur; reddedilmiş startup/araç yolu denemeleri davranış RED sayılmaz ([dar denetim](../artifacts/ai-design-migration/self-tokens-english/final-control/narrow-independent-audit.json)).

Önceki 0.5.1 kesiti:

Son 0.5.1 tam App kapısı 14:55:00–15:49:45Z (17:55:00–18:49:45 İstanbul) exit 0 / `check: ok` verdi: 440 Rust sonucu geçti, 0 hata, 12 mevcut ignore; 180 `app_web` testi dahildir. 213 App girdisi ve 57 yayın dosyası koşu öncesi/sonrası eşittir ([ham makbuz](../artifacts/ai-design-migration/account-menu-recovery/app-gate-2/receipt.json), [bağımsız denetim](../artifacts/ai-design-migration/account-menu-recovery/app-gate-2/independent-audit.json)). İlk 0.5.1 koşusunun eski Layers envanteri beklentisi ayrı ret olarak korunur; yalnız tam beklenen authored ağaç listesi güncellendi, eşitlik/derinlik/instance-kenarı assertion’ları kaldırılmadı.

Önceki 0.5.0 kesiti:

Yayımlanmış ve normal pull ile alınmış 0.5.0/57 kaynakta 11:15:15–12:20:40Z (14:15:15–15:20:40 İstanbul) tam App kapısı exit 0 / `check: ok` verdi: 437 Rust test sonucu geçti, 0 hata, 12 mevcut ignore; 11 Python testi, fmt/clippy, sürüm/SDK ve katalog kontrolü de geçti. `app_script` 16/0/1, `app_source` 6/0/0 ve `app_web` 177/0/0’dır. 213 kaynak girdisi önce/sonra eşittir; 17 gerçek harness çağrısı ve 19 benzersiz harness/child pini SHA-256, boyut ve 555 moduyla bağımsız okundu ([ham makbuz](../artifacts/ai-design-migration/shared-agent-s9/published-app-gate-9/receipt.json), [bağımsız denetim](../artifacts/ai-design-migration/shared-agent-s9/published-app-gate-9/independent-audit.json)). Önceki başarısız koşular değişmezdir.

Giriş sonrası gerçek CUA kontrolü ortak 10-model menüsü, Ayarla, sohbet, input odağı/Esc ve Tokens aç/kapat işlemlerini aynı 8000’de doğruladı; kaynak r2316/57 byte eşit kaldı. Bu kontrol yeni canlı inference, checkpoint mutasyonu veya insan kabulü değildir ([makbuz](../../../artifacts/claude-agent-token-handoff/codex-takeover/s9-delivery/publish-20261026/live-authenticated-ui-receipt.json)).

## Girişler

App kökünden, kilitli SDK kurulduktan sonra:

```sh
sh scripts/check.sh
```

Dar UI kontrolü aynı App workspace'inde çalışır:

```sh
CARGO_PROFILE_RELEASE_PANIC=unwind cargo test --offline --locked --release -p desen-app-tests --test app_web
```

Genel macOS shell kontrolü SDK'ya aittir; çıktı yine App'in kendi target alanına gider:

```sh
CARGO_TARGET_DIR="$PWD/target" DESEN_WINDOW=1 cargo test --offline --locked --manifest-path .desen/sdk/Cargo.toml -p desen-shell-macos --features native-tests --test smoke
```

App workspace testleri kendi kapısında release profilde çalışır; aynı uzun başarılı senaryo yeni gerekçe olmadan ikinci kez debug'da koşulmaz. `#[ignore]` authoring/digest veya `DESEN_WINDOW=1` olmadan skipped smoke çalışmış kabul edilmez. Normal ürün build'ine App fixture'ı eklenmez.

| Kaynak | Kapsam |
| --- | --- |
| [Backend entegrasyonu](../tests/app.rs) | Hesap/oturum yetkisi, proje kaydı, çatışma, history, export, yayın sahibi ve hedefler |
| [Adoption](../tests/adoption.rs) | Bütün store/revision/object baytları, metadata, tekrar ve çatışma; UI importundan ayrı migration |
| [app_web](../tests/acceptance/tests/app_web.rs) | Yeni/açık proje, demo, Page/Template/Layers, seçim, Properties, jestler, undo, Save/history ve Publish |
| [app_authoring](../tests/acceptance/tests/app_authoring.rs) | Görünür editör kontrollerinden tasarım değişikliği ve gerçek Save; elle çalışan koşucular açık ortam/hesap ister |
| [app_script](../tests/acceptance/tests/app_script.rs) | Küçük tasarımları aynı editor komutları ve görünür kontrollerle kuran sürücü; ret ve kapsam koruması |
| [app_digest](../tests/acceptance/tests/app_digest.rs) | Aynı kaynak için belirlenimli senaryo/şema özetleri; tanı amacıyla açık koşu |
| [app_model](../tests/acceptance/tests/app_model.rs), [app_source](../tests/acceptance/tests/app_source.rs) | App'in genel model üzerindeki compile/eval/runtime/canvas/package beklentileri ve kaynak corpus round-trip/check doğrulamaları |
| [app_macos](../tests/acceptance/tests/app_macos.rs) | Native ortak oturumla ekransız açılış ve yüklenen kaynak saklama |
| [app_pixels](../tests/acceptance/tests/app_pixels.rs) | Web/macOS yollarının aynı yoğunluklarda pikselleri |
| [native smoke](../.desen/sdk/crates/desen-shell-macos/tests/smoke.rs) | Genel shell sürücüsünün gerçek macOS pencere yolu; ayrı küçük fixture ile açılış, IME/pano, çizim, zamanlayıcı, kapanış |
| [iOS geliştirme fixture'ları](../.desen/sdk/crates/desen-shell-ios/tests/fixtures/native-input.desen) | Gerçek platform girdi/menü/lifecycle gözlemi; otomatik simülatör ve fiziksel insan kabulü ayrı |

`tests/acceptance/tests/model/` ve diğer App'e özel kaynaklar uygulamanın sahibindedir. CLI subprocess beklentileri `tests/acceptance/cli/` altındaki `cli_check` ve `cli_deployment_bindings` hedeflerinde doğrudan çalışır; `DESEN_CLI` test edilecek gerçek çalıştırıcıdır. App kapısı bunu kendi `target/release/desen` çıktısına bağlar. Binding kabulü App'in kendi `scripts/bindings.py app <çıktı>` üreticisini çağırır; çağrı uyarlaması yeni test veya başarılı runtime koşusu sayılmaz. Kök CLI bu dosyaları feature veya `#[path]` ile içermez. Genel native smoke ve fixture'lar shell sahibindedir; `native-tests` kanonik feature, `app-tests` yalnız uyumluluk alias'ıdır. Test sahipliğini düzeltmek assertion, beklenti, süre veya kapsam kaldırma gerekçesi değildir.

Kilit için `python3 -B scripts/bootstrap-sdk.py --verify` kullanılır; büyük JSON dosyasının tamamı agent bağlamına alınmaz. 21 Ekim'de kendi tam kapısı çıkış `0` ve `check: ok` ile bitti; release kabulünde 14 script, 6 source ve 143 web testi geçti. [Tarihli sonuç](archive/source-architecture-2026-10-21.md#son-bağımsız-kapı-ve-normal-ürün-runtimeı) kabul testinin CLI'ını, ayrı normal ürün build'ini ve gerçek runtime denemesini ayırır; önceki export veya eski kök kapı sonuçları bu başarıya taşınmaz.

## 26 Ekim fiziksel hedef seçimi

57 dosyalı kayıtlı adayın beşinci tam App koşusunda backend 182, model 39 ve önceki tamamlanan gruplar geçti; `app_script` 14 passed/1 failed/1 ignored ile durdu. Token manager içindeki bir fiziksel tıklama yanlış hedefe gidiyordu; bu tam kapı başarısı değildir ([özgün ret](../artifacts/ai-design-migration/shared-agent-s9/candidate-app-gate-5/receipt.json)).

Sürücü sıfır alanlı kutuyu tıklanabilir sayıyordu. Yeni genel fixture eski `spot()` üzerinde gerçek assertion-red verdi; yalnız pozitif alan guard'ı eklendiğinde sonraki kardeşin örttüğü alt öğeye tıklama ayrıca reddedildi. Aynı test gövdesi, mevcut bağımsız expanded-tree oracle'ının kaynak sırasını gerçek semantics bounds'larıyla birleştiren düzeltmede geçti: 1 passed/0 failed; 208 kaynak girdisi ve 57 aday dosyası önce/sonra eşittir ([RED](../artifacts/ai-design-migration/shared-agent-s9/zero-area-red-1/receipt.json), [ara ret](../artifacts/ai-design-migration/shared-agent-s9/zero-area-green-1/receipt.json), [GREEN](../artifacts/ai-design-migration/shared-agent-s9/zero-area-green-2/receipt.json)). Sıfır alan, örtülü child, görünen sibling ve gerçek Layers/Properties seçim assertion'ları korunur. Semantics reading-order, clip veya z sırası ürünün [canvas seçim sözleşmesi](version-1.md) yerine kullanılmaz. Dar başarı tam App kapısı, normal Publish/pull veya insan kabulü değildir.

Altıncı tam koşu ve sonraki dar fiziksel review de başarısız kaldı; özgün makbuzlar korunur. Accessibility ağacı bütün görünen çizimleri içermediğinden bağımsız kaynak sırası, public `Tree::shown/bounds_of` geometrisiyle tamamlandı. Merkez noktası bir child altında kalabildiği için helper merkez ve gerçek kutunun kenar iç noktaları arasından üstteki CanvasNode’a ait bir nokta arar; sahte boyut, ad/role istisnası veya editor hover/selection state’i kullanmaz. İlk sıfır-alan regresyonunun ham test gövdesi değişmedi. Son yardımcı yayımlanmış 0.5.0/57 kaynakta yukarıdaki tam App kapısında doğrulandı.

Son fiziksel review’de instance içindeki bir parent’ın sol kenarından 1 px içerideki tıklama runtime hiyerarşisine girmedi; log resize olayını doğrudan kaydetmediğinden resize bölgesi açıklaması yalnız olası nedendir. Seçim sözleşmesine göre instance içindeki descendant’a basıp her çift tıklamada tek runtime kenarı girmek aynı hedefi seçer. Oracle bu yolu kullanır; instance dışında hedefin kendi açık noktası gerekir. İlk seçim, bütün ara runtime kenarları, son Layers/Properties ve sıfır-alan assertion’ları değişmedi. Yedinci kapı ret olarak korunur; sekizinci koşu daha sonra token-field sıfır genişliği sınırında reddedildi. Dokuzuncu koşu aşağıdaki genel kök-caption düzeltmesiyle geçti.

## 25 Ekim toolbar, canlı teslim ve token modalı adayı

57 dosyalı genel authoring API kaynağında debug `app_web` koşusu 177 geçti/0 hata verdi; 207 App girdisi önce/sonra aynıydı. Toolbar’ın sekiz yeni, canlı teslimin üç ve token modalının üç testi eski yayımlanmış kaynakta gerçek located assertion RED verdi. RED’in ilk UI-yokluğu sınırı sonraki bütün güvenlik dallarının semantic RED’i sayılmaz. Son raw test baytları ve gerçek harness log/hash/pinleri [manifestte](../artifacts/ai-design-migration/shared-agent-s9/ui-1/manifest.json) bağlanır.

Canlı testler: iki parça model bitmeden görünür → gerçek Save/ACK → tek belge Undo/Redo; ikinci işin sequence=1 teslimi; gerçek backend’in kabul ettiği applied yanıtı kaybolduktan sonra aynı body ile idempotent retry ve komutların tekrarlanmaması. Token testleri boş collection/gerçek entry/değer, mode alias/not koruması, duplicate ret, focus trap ve input Undo’sunu sınar. Eski yedi UI beklentisi gerçek template envanteri ve işlem öncesi/sonrası belgeyle düzeltildi; assertion veya bütçe kaldırılmadı. Görsel render’lar incelendi.

26 Ekim tam aday kapısı backend’in 182 testini geçti, iki eski authoring sürücü assertion’ı Add sonrasında kaldırılmış toolbar düğmesini aradığı için durdu. Sürücü artık Add modunun görünür istem alanını doğrular; gerçek layer ekleme, tek source child/iki expanded copy, seçim, silme ve kaydedilmiş dosya assertion’ları aynıdır. İlgili hedefte 8 geçti/0 hata/9 mevcut ignored sonucu alındı; eski başarısız kapı makbuzu korunur. Bu dar düzeltme tam kapı kabulü değildir.

Sonraki tam aday kapısında dört eski model envanteri beklentisi yeni authored tasarımla uyuşmadı. Canvas/template sayıları, sıralı locals/handler listeleri ve Layers ağacı gerçek 57 dosyadan doğrulanarak güncellendi; document-change handler değeri artık sabit indeks yerine exact türüyle bulunur. Assertion, ignore ve bütçeler korunur. İlgili app_model hedefi 39 geçti/0 hata verdi; 208 kaynak girdisi önce/sonra eşittir ([dar makbuz](../artifacts/ai-design-migration/shared-agent-s9/model-layout-2/receipt.json)). Önceki başarısız kapılar korunur; bu sonuç tam App kapısı veya yayın kabulü değildir.

[Binding üreticisinin](../scripts/bindings.py) iki Python testi tabanda gerçek assertion RED, aynı baytlarla GREEN verdi: `ai-applied` uç noktası ve `preference` parametresinin genel `header:Prefer` eşlemesi. Yeni binding 28 eski action’dan yalnız ai-start parametre eşlemesini değiştirir ve ai-applied ekler. Gerçek CLI aday contract’ıyla bunu check etti. İlk statik per-action header varsayımlı yanlış test tasarımı reddedilmiş ayrı ham kayıt olarak korunur.

`app_model` (canvas ve expression metinleri dahil), `app_source`, script answer-key ve iki CLI kabulü aynı açık aday kökünü seçer. Eski compile-time `include_str!` ve dört sabit consumer yolu bu seçimden kaçtığı için çalışma anında seçilmiş kaynaktan okumaya çevrildi; test assertion/ignore/bütçeleri korunur. Ignored gerçek hesap/operator koşuları bu otomatik kapsam iddiasına dahil değildir. Kesilmiş ilk aday kapının tam sonucu yoktur. Parser/template kontrolleri gerçek authored envanterle karşılaştırılır. `DESEN_APP_TEST_SOURCE` açıkça aday paketi seçti; consumer ve gerçek yayın yerine geçmez. Son normal App kapısı, published-source `app_web`, canlı 8000 ve insan kabulü ayrı kalır.

## 25 Ekim ortak agent hattı — dar kapsam

Dört lib ve bir HTTP regresyonu güncel SDK 0.3.0 üzerinde geçti: paylaşılan rehber/araç, engelleyici review ile öneri reddi, host’un seçimini gerçek Claude MCP Session’ına bağlaması ve aynı Session’da kapsam içi edit. Yeni gerçek zincir testi WorkScope’u elle kurmaz; HTTP mode/roots girişinden başlar ve modelin aldığı Work bağlamını da denetler.

Taban makbuzları ayrıdır: review testi gerçek literal-spread kabul hatasında; rehber testi eksik ortak politika satırında; eski MCP testi ret-kodu sınırında; HTTP ve yeni uçtan uca testler henüz desteklenmeyen mode/roots nedeniyle 400→201 assertion’ında düştü. Sonraki scope/replay dallarına tabanda ulaşıldığı iddia edilmez. Ham loglar ve pinli harnessler artifacts/claude-agent-token-handoff/codex-takeover/s8 devir kaydında tutulur. Bu dar GREEN tam App kapısı, gerçek sağlayıcı veya insan kabulü değildir. Aynı kaynakta geniş backend koşusu 111 lib + 59 entegrasyon = 170 test, 0 hata ile geçti; 204 App girdisi önce/sonra eşittir ([backend makbuzu](../artifacts/ai-design-migration/shared-agent-s8/backend-1/receipt.json)). SDK verify ayrıca kurulu içeriği doğruladı.

## 25 Ekim canlı cursor ve kalıcı Save teyidi

Aynı son HTTP test baytları 1a8009ff tabanında ilk paketin ikinci kümülatif paketle değiştirilmesi assertion'ında RED verdi. GREEN'de gerçek authenticated HTTP/selection → scoped model Session → applied hash kontrolü → revision-guarded Store Save → aynı Session acknowledge → sonraki paket zinciri geçti. Başarısız Save ACK etmez; provider I/O'su blokluyken gerçek receipt kuyrukta kalır. İlk komut yeniden oynatılmaz; son Session model Completed sonrasında son Save'i de alır. Bildirim tekrarı, yanlış dosya/proje, Cancel/Stale ve pending son durum dalları GREEN kapsamıdır, o dallarda ayrı taban RED iddiası yoktur. Test host dosyalarını gerçek Session sonucundan alır; tarayıcı run-commands uygulaması kanıtı değildir.

117 lib + 61 entegrasyon = 178 backend testi, 0 hata; 206 App kaynak girdisi önce/sonra eşittir ([koşu](../artifacts/ai-design-migration/shared-agent-s8/backend-5/receipt.json)). Gerçek harness/server-child pinleri, aynı baytlı RED/GREEN ve kaynak restore kaydı [manifestte](../artifacts/ai-design-migration/shared-agent-s8/live-checkpoints-2/manifest.json) korunur. UI/tek Undo, app_web, son App kapısı, canlı sağlayıcı/8000 ve insan kabulü ayrıdır.

## 25 Ekim checkpoint yayın katmanı

Gerçek authenticated HTTP işi modelin Completed olayında beklerken ilk doğrulanmış checkpoint ve iki progress kaydı görüldü. Aynı sorgu teslimi tüketmez. Kabul edilmiş `?` kuyruğu son doğrulanmış dosya hash'lerini değiştirmez; biriken transcript mevcut job byte sınırında ResourceLimit ile durur. Son test baytları yalnız test farkları olan tabanda checkpoint-yok assertion'ında düştü; sonraki pending/bütçe dalları GREEN kapsamıdır, o dallarda ayrı taban RED iddiası yoktur. İlk unnamed-add fixture'ı ortak araç tarafından doğru reddedildi; pending denemesi mevcut property'ye hole yazarak kuruldu, araç kuralı gevşetilmedi. Başarısız deneme logları korunur.

Aynı ürün kodunda 117 lib + 60 entegrasyon = 177 backend testi, 0 hata ile geçti; 205 App girdisi önce/sonra eşittir ([backend makbuzu](../artifacts/ai-design-migration/shared-agent-s8/backend-4/receipt.json)). Dar RED/GREEN, gerçek harness ve server-child pinleri [yayın katmanı manifestinde](../artifacts/ai-design-migration/shared-agent-s8/live-checkpoints-1/manifest.json) toplanır. Teslim hâlâ kümülatiftir; iki checkpoint'i arka arkaya uygulama, host cursor/Save/core acknowledge ve yeni UI bu aşamanın kabulü değildir. Tam App gate, app_web, gerçek sağlayıcı ve insan kabulü verilmez.

## 25 Ekim katalog ve hazırlık regresyonları

Altı test 3fd55fd7 üretim tabanında gerçek assertion ile düştü: seri katalog, sağlıklı sağlayıcıyı gizleyen hata, login kataloğunun tekrar okunması, Claude admission/worker konuşmasının yeniden kurulması, disconnect sonrası eski HTTP satırı ve ChatGPT’nin ikinci katalog isteği. Altısı da yeni kaynakta geçti. Kanal testi süre hız hedefi koymaz; ilk sorgu bloke iken ikincinin girdiğini denetler. Revocation testi gerçek adapter disconnect → HTTP JSON sınırını kullanır. Taban denemesinde E0433/0-test olan ilk revocation makbuzu reddedilmiş olarak korunur; sonraki gerçek assertion RED onun yerine ayrı kayıttır. Altılı birleşik taban koşusu ayrıca yalnız test farklarıyla yapıldı; üretim dosyaları geri yüklenip byte eşliği doğrulandı. Son geniş backend kaynağında 117 lib + 59 entegrasyon = 176 test, 0 hata ile geçti; 204 App girdisi önce/sonra eşittir ([son makbuz](../artifacts/ai-design-migration/shared-agent-s8/backend-3/receipt.json)). İlk geniş koşudaki tek timeout-fixture hatası korunur; tek kullanımlık login aktarımı tüketildikten sonra aynı taze keşif timeout assertion’ı geçmiştir. Bu tam App/UI kapısı veya canlı model kabulü değildir.

## 23 Ekim hesap kotası — 0.4.0

Yeni üç authenticated HTTP, beş provider ve iki kota UI testi eski üretimde assertion ile düştü; DTO/default seam bazının sınırı ve pinler [kota backend kanıtında](../artifacts/ai-design-migration/ai-account-quotas-backend-1/red.json) açıktır. Yeni backend 163/163, fmt/clippy/SDK; kota UI 19/19 geçti. Genel Layers Add için aynı yeni test eski/yalnız setter kaynaklarında red, tam DSN’de green; dört mevcut Add ve 19 AI testiyle 24/24 geçti ([üçlü karşıkanıt](../artifacts/ai-design-migration/layer-add-example-context-1/manifest.json)).

Sürücü yeni test sayısını büyütmeden aynı gerçek partial r2168→son aday fixture’ında eski Add/derin Select retlerini ve final 237-adım canonical green’i ayırır; özgün 8 test geçti/9 ignored kaldı. Eski sürücüde geçen spekülatif test çıkarıldı; başarısız ilk kurulum ve erratumlar [donmuş manifestte](../artifacts/ai-design-migration/authoring-driver-parent-selection-1/manifest.json) korunur. Gerçek Save/r2313→Publish0.4→Save/r2314→23 seçimli fresh reopen→normal pull tamamlandı. İlk normal a50 backend’de gerçek Claude kota/Refresh/Escape/Return ve token ledger eşitliği [canlı UI makbuzundadır](../artifacts/ai-design-migration/provider-failures/account-quotas-live-ui-1/live-ui.json); güncel da71 backend’de Refresh, %17/%6 ve ledger eşitliği [ayrı makbuzdadır](../artifacts/ai-design-migration/provider-failures/account-quotas-disconnect-live-ui-1/live-ui.json), Escape/Return orada tekrarlanmadı. ChatGPT’nin SIWC kota toplayıcısı tamamlanmadı. İlk authoritative tam App kapısı bağlantı-iptali inceleme bulgusu nedeniyle derleme sırasında operatörce durduruldu: exit130, 165 kaynak before/after aynı; assertion hatası veya başarı diye sunulmaz ([iptal](../artifacts/ai-design-migration/account-quotas-app-gate-1/operator-cancellation.json)). Son sınırdaki private gerçek-Arc guard’ı iki deterministik yarışla red→green verdi: Claude A hazır/B bekliyor ve ChatGPT hazır/Claude bekliyor sırasında gerçek disconnect; eski satır JSON’a dönmez. 1dce58db bazına yalnız DTO/constructor seam’i eklendi, yeni guard attachments/filter red’de yoktur; test üç dosyası red/green byte eşittir ([pinli karşıkanıt](../artifacts/ai-design-migration/provider-failures/account-quota-revocation-1/manifest.json)). Düzeltmeyle strict backend 165/165 geçti (107 lib, 6 adoption, 7 auth HTTP, 22 AI HTTP, 23 App; fmt/clippy/SDK, 42 girdi eşit; [yeşil makbuz](../artifacts/ai-design-migration/ai-account-quotas-disconnect-backend-1/green.json)). Tam App kapısının ikinci koşusu check: ok verdi: 19 Rust test grubunda 404 passed, 0 failed, 12 ignored; dokuz Python testi, sürüm/SDK/üretilen katalog kontrolü, fmt ve clippy geçti; 165 kaynak girdisi önce/sonra byte eşittir ([sonuç](../artifacts/ai-design-migration/account-quotas-app-gate-2/result.json), [log](../artifacts/ai-design-migration/account-quotas-app-gate-2/check.log)). Aşağıdaki 391 sonucu önceki 0.3.0 teslimidir.

## 23 Ekim kullanım ve Claude hazırlığı

[Birleşik backend](../artifacts/ai-design-migration/ai-usage-backend-1/validation.json) 155/155 geçti: lib100, adoption6, authHTTP7, AIHTTP19, App23; clippy/fmt/SDK ve 37 girdi eşitliği doğrulandı. Dört MCP hazırlık testi gerçek eski constructor’da assertion-red→green verdi ([karşıkanıt](../artifacts/ai-design-migration/provider-failures/claude-mcp-readiness-fix-1/manifest.json)). Usage testlerinin ilk/corrected-hybrid farkı [kullanım notunda](ai-usage.md#kanıt-durumu) korunur.

Yeni dört modal testi eski 51 dosyada assertion-red, son 53 dosyada green; eski root-disable karşıkoşusu polling assertion’ında düştü. Son 17 AI UI testi Tab/Esc/focus, geç yanıt ve modal açıkken işin tamamlanmasını kapsadı ([pinli kanıt](../artifacts/ai-design-migration/ai-usage-modal-1/ui-proof/final-validation.json)). Bu dar debug karşıkanıtı tam release kapısı değildir.

Authoring sürücüsü kaynak kimliklerini genel ThingRef parser’ıyla ayırır; fiziksel all_layer_rows oracle’ı korunur. Aynı test gövdeleriyle exact iki assertion-red→iki green, 436 adımlı r1807→53 fixture kaynak eşitliği ve mevcut 8 test geçti, 9 ignored kaldı ([sabit program/kaynak](../artifacts/ai-design-migration/authoring-driver-source-identity-1/manifest.json)). Gerçek hesapta 436 kalan UI adımı, Save/Publish/Save, 23 selection-only fresh reopen ve normal pull tamamlandı ([teslim](../artifacts/ai-design-migration/ai-usage-modal-install-1/installation.json)); yanlış zero-act operator guard’ı ürün hatası sayılmaz, özgün failure korunur.

Normal 99cb0965 pakette gerçek Sonnet iyileştirme ve boş sayfadan form, ardından GPT-6.1-Sol iyileştirme koşuları App Apply→Saved→fresh reopen geçti. Canlı token modalı gerçek hesap verisini gösterdi; [AI kapsamı](ai-design.md#23-ekim-güncel-çalışma) kanıtları bağlar. Son 53 dosyalı tüketicide ilk authoritative release kapısı kaynak eşitliğiyle çalıştı; model34/39 geçti, kalan beş ret yeni template/handler envanterini eski haliyle bekliyordu. Aynı pinli programlarla source ve web’de altı ek envanter assertion reddi korundu. Altı mevcut test dosyasında yalnız gerçek 19-template/23-workspace listeleri ve authored lowering beklentileri güncellendi; assertion, ignore veya test sayısı, 61-katman kontrolleri ve ürün kaynağı değişmedi ([kaynak/pin/karşıkoşular](../artifacts/ai-design-migration/usage-readiness-consumer-expectations-1/manifest.json)). İkinci tam kapıda kaynak161 girdisi değişmeden model39, script15, source6 ve web158/160 geçti; iki ret hover hedefinin viewport dışında kalması ve örnek sayfa seçiminde ad alanının düzenlemeye girmesiyle ilgilidir. Üçüncü tam kapı exit0 ve check: ok verdi: 391 Rust test sonucu passed, 12 ignored; dokuz Python testi, fmt/clippy, sürüm/SDK ve üretilen katalog kontrolü geçti. 161 kaynak girdisi önce/sonra byte eşittir. Model39, source6, script15 ve web160 geçti; 17 AI UI bu web toplamına dahildir. İki web fixture’ında bağımsız press ayrı click serisine taşındı, geçen sürenin timer/HTTP yanıtları normal frame’de işlenmeden yeni hedef tıklanmaz; kasıtlı double_press korundu; hover sabit kaydırma yerine gerçek settled bounds ile görünür yapıldı. Eski programda aynı iki ret, yeni programda tam160 geçişi ve assertion/sınır eşitliği [ayrı karşıkanıtta](../artifacts/ai-design-migration/usage-readiness-web-interaction-1/manifest.json) korunur. Önceki envanter manifestindeki proposal/published kaynak-haritası etiketi [dar erratumda](../artifacts/ai-design-migration/usage-readiness-web-interaction-1/source-map-erratum.json) düzeltilir; donmuş özgün manifest korunur. Ignored gerçek hesap/operator ve özel fixture koşuları otomatik kapıda çalışmış sayılmaz; bu aşamada açıkça çalıştırılan gerçek authoring ve 436-adımlı fixture makbuzları ayrıdır. [Tam sonuç](../artifacts/ai-design-migration/usage-readiness-app-gate-3/result.json), [ham log](../artifacts/ai-design-migration/usage-readiness-app-gate-3/check.log) ve [ilk başarısız kapı](../artifacts/ai-design-migration/usage-readiness-app-gate-1/result.json) ve [ikinci ret](../artifacts/ai-design-migration/usage-readiness-app-gate-2/result.json) korunur. Test profili panic=unwind, çalışan 99cb normal backend panic=abort’tur; yeni framework kapısı veya insan kabulü iddia edilmez.

## 22 Ekim yazarlık/AI taşıması

SDK 0.2.0 ile bağımsız tam kapı üçüncü koşuda çıkış 0 ve check: ok verdi: 347 Rust testi geçti, 10 test ignored kaldı; ayrıca dokuz Python testi geçti. Model 39, script 14, source 6 ve web 156 testi kapsanır. [Kabul manifesti](../artifacts/ai-design-migration/acceptance/manifest.json), ham logları, ilk iki başarısız koşuyu, değişmeyen 155 kaynak dosyasını ve çalıştırıcıları App’in kendi artifacts alanında korur.

Yeni 13 AI UI testi gerçek eski 37 dosyayla aynı test programında assertion hatası verdi; bir Python regresyonu da tabanda düştü. 84 backend tanımı için ortak eksik-API derleme kanıtı vardır; bu exact base App kaynağını güncel SDK bağımlılıklarıyla sınar, 84 runtime hatası değildir. Testler canlı model, normal panic=abort runtime, gerçek Cursor veya insan kabulü sayılmaz; [AI kapsamı](ai-design.md) açık işleri taşır.

Main fc6a2629 sonrasında generator tools/ altına taşındı. [Ayrı yol/kaynak makbuzu](../artifacts/ai-design-migration/workflow-placement.json) mevcut 156 girdinin 153’ünün, bütün 144 Rust/test/DSN/Cargo/binding/SDK girdisinin ve 631 SDK dosyasının değişmediğini doğrular. Yeni generator --check ve dokuz Python testi geçti. Yukarıdaki 347-test kapısı ve normal build kendi önceki 155 girdisinin tarihli kanıtıdır; yeni dosya yollarında tam Rust kapısı tekrar koşmuş sayılmaz.

## 22 Ekim sağlayıcı hata ayrımı

Dört yeni regresyon 83d87913 taban üretim kodunda gerçek assertion hatası verdi; aynı koşuda önceki 66 unit testi geçti. Dar düzeltmeden sonra 70 unit + 51 backend entegrasyon testi (121 toplam), clippy ve 13 AI UI testi geçti. OpenAI akış dışı içerik/bozuk completed zarfı/server_error ayrımı ile Claude assistant.error gizliliği kapsanır. [Yerel kanıt manifesti](../artifacts/ai-design-migration/provider-failures/manifest.json) logları, kaynak farkını ve pinli test programlarını korur. Normal panic=abort backend ayrıca derlenip aynı 8000’de etkinleştirildi; runtime ve oturum durumu [AI notunda](ai-design.md) izlenir. Tarihli 347-test tam kapısı yeniden koşmuş veya gerçek model kabulü tamamlanmış sayılmaz.

## 22 Ekim model rehberi ve çift yönlü iletişim

Claude stdin yazılırken stdout drenajı aynı toplam byte sınırı içinde sürer. Yeni büyük giriş/çıktı testi 31633972 tabanında gerçek Timeout ile düştü (3,09 saniye, exit 101); düzeltmeden sonra bütün 71 unit + 51 backend entegrasyon testi (122 toplam), clippy ve 13 AI UI testi geçti. [Backpressure kanıtı](../artifacts/ai-design-migration/provider-failures/backpressure/red.json) taban kaynağını ve test programını, [güncel kontroller](../artifacts/ai-design-migration/provider-failures/guidance/backend.json) ayrı koşuları korur. Bu regresyon genel pipe kilitlenmesini kanıtlar; önceki canlı 301 saniyelik timeout'un nedeni olduğunu kanıtlamaz.

İki sağlayıcının model rehberi aynı kilitli SDK API belgesi ve identity/command bölümlerinden derlenir; SDK düzenlenmez. Normal panic=abort backend aynı kaynakla ayrıca derlendi ve aynı 8000 sunucusunda etkinleşti ([runtime manifesti](../artifacts/ai-design-migration/provider-failures/guidance/runtime/manifest.json), [etkinleştirme](../artifacts/ai-design-migration/provider-failures/guidance/runtime/activation.json)). Tarihli tam App kapısı yeniden koşmuş sayılmaz; canlı tasarım sonucu ve insan kabulü [AI kapsamından](ai-design.md) ayrı izlenir.

## 22 Ekim güvenli ret tanısı

Yeni iki regresyon 344bd95c taban üretim kodunda gerçek assertion hatası verdi; önceki akış dışı içerik testi aynı koşuda geçti. Düzeltme sonrasında 73 unit + 51 backend entegrasyon testi (124 toplam), clippy ve format kontrolü geçti; 169 kaynak girdisi koşu öncesi/sonrası byte eşittir. [Tanı kanıtı](../artifacts/ai-design-migration/provider-failures/unexpected-content-diagnostics/README.md) taban/green loglarını, kaynak farklarını ve çalıştırıcıları korur. Sonuç canlı başarı veya tarihli tam App/UI kapısının yeni koşusu değildir.

ChatGPT akış dışı HTTP200'de bilinen kodu korur, fakat UnexpectedContentType ret türünü değiştirmez. Tek bounded okuma, bilinmeyen kod/metin gizliliği, eksik/yarım/SSE benzeri/HTML/okuma hatası durumları sınanır. Worker sabit ret aşaması logları mevcut kontrolleri ve Failure sonuçlarını değiştirmez; bunun için aynı ifadeyi yineleyen yeni test eklenmedi. Ayrı normal panic=abort derlemede SDK verify önce/sonra geçti ve 84 girdi değişmedi ([build manifesti](../artifacts/ai-design-migration/provider-failures/unexpected-content-diagnostics/runtime/manifest.json)); sonraki [yerel etkinleştirme](../artifacts/ai-design-migration/provider-failures/diagnostics-activation-1/activation.json) ayrı makbuzdur.

## 22 Ekim başlıksız SSE uyumu

İki yeni regresyon ac0337c2 tabanında gerçek runtime hatası verdi: başlıksız stream UnexpectedContentType, ilk BOM taşıyan normal stream InterruptedStream oldu. Düzeltmeyle 75 unit + 51 backend entegrasyon testi (126 toplam) ve clippy geçti. [Kaynak ve test kanıtları](../artifacts/ai-design-migration/provider-failures/absent-content-type-stream/README.md) red/green logları ve pinli test programlarını korur.

Tek byte fragmentler, boş satır/comment/id/retry/BOM başlangıçları, tool sonucu sonrası stateless devam ve Completed aynı adapter akışında sınanır; tam stream byte bütçesi ve bir byte taşma denetlenir. Bunlar sentetik provider fixture'larıdır. Açık yanlış/boş/geçersiz başlık aynı ret kontrollerini korur. Önceki başlıksız bozuk SSE kontrolü framing sonrası parser-next reddiyle sürer; başarıya çevrilmedi. Gerçek ChatGPT üretimi bu testlerden ayrı doğrulanır.

## 22 Ekim private işlem ret tanısı

Üç yeni regresyon 5f2771af taban worker üzerinde derleme hatası olmadan gerçek assertion ile düştü. Yeni kodla 78 unit + 51 backend entegrasyon testi (129 toplam), clippy ve format geçti; 84 ürün/test girdisi önce/sonra byte eşittir. [Tanı kanıtı](../artifacts/ai-design-migration/provider-failures/worker-failure-diagnostics/green.json) pinli test programlarını ve taban koşusunu ayrı korur.

Gerçek Jobs akışında sıfır araç çağrısı, reddedilen apply ve kabul edilmiş fakat kaynağı değiştirmeyen apply ayrılır; başarılı üretim log yazmaz. Keyfi method, çağrı/revision kimliği, prompt ve kaynak metninin stderr’e taşınmadığı denetlenir. Bunlar gerçek sağlayıcı başarısı değildir; App’in önceki UI/tam kapısı yeniden koşmuş sayılmaz.

## 22 Ekim ilk araç çağrısı politikası

Yeni regresyon 90b22a67 tabanında gerçek assertion ile düştü; güncel 79 lib unit testi, clippy ve format geçti ([pinli kanıt](../artifacts/ai-design-migration/provider-failures/initial-authoring-tool-choice/green.json)). İki ayrı üretimde required → auto → auto, gerçek tool sonuçlarının stateless korunması, Completed ve tam altı istek/no-retry denetlenir. Önceki 51 backend entegrasyon testi bu aşamada yeniden koşulmadı; yeni tam App/UI kapısı veya canlı başarı iddiası yoktur.

## 22 Ekim Responses yanıt biçimi tanısı

İki yeni regresyon 85f78266 tabanında gerçek assertion ile düştü; 81 güncel lib unit testi, clippy ve format geçti. Akışta tamamlanmış function call ile boş terminal output, prose/refusal, hata/EOF ve her turda tek/redakte özet ayrılır ([pinli kanıt](../artifacts/ai-design-migration/provider-failures/responses-shape-diagnostics/manifest.json)). Önceki 51 entegrasyon ve tam App/UI kapısı bu aşamada yeniden koşulmadı. Normal panic=abort aday ayrıca derlendi; etkinleştirilmedi, açık 8000 oturumu korundu. Bunlar canlı tasarım kabulü değildir.

## 22 Ekim akış öğeleri ve Claude talimat sınırı

İki yeni OpenAI regresyonu ve bir gerçek alt süreç Claude regresyonu, düzeltme öncesi üretim kaynağında assertion ile düştü. Son ortak kaynakla 84 lib unit testi, clippy ve format geçti; 84 girdi önce/sonra eşittir ([son ortak koşu](../artifacts/ai-design-migration/provider-failures/streamed-output-items/green.json), [kaynak kesiti](../artifacts/ai-design-migration/provider-failures/streamed-output-items/regression-source-cutoff.json), [Claude tabanı](../artifacts/ai-design-migration/provider-failures/claude-system-prompt-boundary-v1/red.json)). Akışta paralel bitiş, son Completed öncesi yürütmeme, stateless tam çıktı, tutarsız/eksik/tekrar öğe, EOF/hata ve toplam byte sınırı denetlenir. Claude testi gerçek Jobs/alt süreç sınırında sistem rehberi ile private designer stdin ayrımını ve geçerli öneriyi doğrular. Normal panic=abort a1d42dc7 ürün derlemesinde SDK verify önce/sonra geçti, 84 girdi eşit kaldı; paket aynı 8000’de etkinleşti ([build manifesti](../artifacts/ai-design-migration/provider-failures/streamed-output-items/runtime/manifest.json)). Aynı son kaynakla 51 yeni backend entegrasyon testi de geçti: adoption 6, ai_auth_http 7, ai_http 15, app 23; 84 girdi önce/sonra eşittir ([ayrı entegrasyon koşusu](../artifacts/ai-design-migration/provider-failures/streamed-output-items/integrations.json)). Bu aşamada 84 lib + 51 entegrasyon = 135 backend testi geçmiştir. Bunlar canlı tasarım veya tam App/UI kabulü değildir.

## 22 Ekim kaynak sınırı ayrımı

Yeni tek regresyon 224be7d0 üretim kaynağında gerçek assertion ile düştü. Güncel 33 OpenAI testi, clippy/format geçti; aynı pinli test programında bütün 85 lib testi ayrıca geçti. SSE byte sınırı +1, tek event bütçesi ve iki HTTP turunda biriken 5 toplam / 3 son tur olayı ayrılır; hata türü, HTTP bilgisi, ret kararları ve gerçek sayaçlar korunur ([dar kanıt](../artifacts/ai-design-migration/provider-failures/resource-limit-diagnostics/manifest.json), [85 lib koşusu](../artifacts/ai-design-migration/provider-failures/resource-limit-full-unit-1/manifest.json)). Bu aşamada normal ürün derlemesi, 51 entegrasyon, UI/tam App kapısı yeniden koşulmadı; o aşamada etkin a1d paketinde yeni sayaçlar yoktu.

## 22 Ekim kısa authoring rehberi

Ortak rehbere pinli 03-things §9 ve mevcut API ile kısa transaction kurma politikası eklendi; SDK değiştirilmedi. Altı Thing için gerçek mevcut CLI/Session ile 14 komut, 2731 byte son apply isteği ve tek accepted apply, valid/runnable sonucu verdi ([çevrimdışı kanıt](../artifacts/ai-design-migration/provider-failures/compact-authoring-proof-1/manifest.json)). Üç preview aynı accepted revision’daki komut önekini genişletir; kimlikler gerçek adaydan okunur. Bu kayıt modele, App replay/Apply/Save’e veya görsele başarı vermez.

Son rehber kaynağıyla 85 lib testi, clippy, format ve SDK verify geçti; 85 derleme girdisi önce/sonra eşittir. Önceki 51 backend entegrasyonu bu aşamada yeniden koşulmadı. Normal panic=abort 6d248d5a ayrıca derlendi ([kaynak ve build kanıtı](../artifacts/ai-design-migration/provider-failures/compact-authoring-guidance-1/manifest.json)); yeni kaynak sınırı sayaçları da içerir. Aynı 8000’de yalnız backend çalıştırıcısı değişti, altı argv ve üç public HTML doğrulandı ([aktivasyon](../artifacts/ai-design-migration/provider-failures/compact-guidance-activation-1/activation.json)). Canlı iki model ve tam App/UI kabulü bekler.

## 22 Ekim ham araç ve tamamlanan kaynak rehberi

Üç custom raw regresyonu 8270d04f üretim kaynağında gerçek assertion ile düştü: ham SDK isteği ve stateless devam, leksik kimlik/JSON sınırı, Completed/Done tutarsızlıkları denetlenir. Ek legacy function çağrısı kontrolü yeni custom adapter üzerinde gerçekten düştü; bu ilan edilmemiş çağrı artık Completed’a çevrilmez. İki Timeout/ResourceLimit worker regresyonu, üretim worker’ı aynı 8270d04f baytlarında kalırken custom taşıma hibritinde assertion ile düştü; bütün checkout’un eski tabanda olduğu iddia edilmez. Kabul edilmiş/reddedilmiş gerçek Session işlemleri, sıfır çağrı, gizlilik, iptal ve önerisiz Failure sonucu korunur.

Son ortak kaynakta Thing tanımı ile dokuz özgün temel property satırı pinli SDK’dan rehbere alındı. Thing adlarının hazır bileşen üretmediği ve valid/runnable sonucunun görünür tasarımı kanıtlamadığı açıklandı; forma özel örnek, davranış veya ret ölçütü eklenmedi. Son 90 lib testi, clippy, format ve SDK verify geçti; üç yeni schema referansıyla 88 derleme girdisi önce/sonra eşittir ([son kaynak kontrolü](../artifacts/ai-design-migration/provider-failures/authoring-thing-reference-1/validation.json)). Önceki 51 entegrasyon ve tam App/UI kapısı bu aşamada yeniden koşulmadı. Normal panic=abort 401b2543 derlemesi de tamamlandı; 88 girdi değişmedi ([ürün manifesti](../artifacts/ai-design-migration/provider-failures/authoring-thing-reference-1/runtime/manifest.json)). Aynı 8000’de yalnız backend değişti; altı komut ve üç HTML girişi doğrulandı ([aktivasyon](../artifacts/ai-design-migration/provider-failures/thing-reference-activation-1/activation.json)). Bu normal paketle gerçek panelde ChatGPT 18 araç çağrısı ve bir private apply sonrasında yine ham SSE sınırında durdu ([makbuz](../artifacts/ai-design-migration/provider-failures/thing-reference-live-browser-1/chatgpt-resource-limit.json)). Claude Haiku ise Completed → gerçek App Apply → otomatik r7 kaydı → yeniden açılış yolunda görünür sade prototip verdi ([UI](../artifacts/ai-design-migration/provider-failures/thing-reference-live-browser-1/claude-haiku-ui-receipt.json), [history/mirror byte denetimi](../artifacts/ai-design-migration/provider-failures/thing-reference-live-browser-1/durable-save-reopen-audit.json)). Bunlar bitmiş mobil ürün, işlevsel login veya insan kabulü değildir.

## 22 Ekim akış bütçesinin birimleri

İki yeni regresyon 155d0f48 tabanında gerçek assertion ile düştü: aynı raw SDK apply girdisinin 4096’dan fazla nonempty delta ile kesilmesi ve ikinci HTTP turundaki beşinci output öğesinin sızması ([red ve kaynak sınırı](../artifacts/ai-design-migration/provider-failures/stream-output-item-accounting-1/manifest.json)). Az/çok parçalı akış aynı Session apply, typed trace, canonical kaynak ve replay sonucunu verir. Terminal-only, done ve added/done/terminal yollarında bütün türlerin global sayımı, sınırdaki dört öğe ve beşinci öğenin reddi denetlenir. Tamamlanmamış rezervasyon ve biriken retained context senaryoları ilk RED’den sonra eklendi; yalnız son GREEN kapsamındadır. Unknown olay, boş delta ve comment wire hesabında kalır; fiziksel olay guard’ının kaldırılması açık bir [kaynak politikası değişikliğidir](decisions/ai-stream-budget-units.md).

Son 92 lib testi, clippy, format ve SDK verify geçti; 88 derleme girdisi önce/sonra eşittir. Önceki 51 backend entegrasyonu ve tam App/UI kapısı bu aşamada yeniden koşulmadı. Normal panic=abort 40e5c643 paketi de aynı 88 girdiyle derlendi ([ürün manifesti](../artifacts/ai-design-migration/provider-failures/stream-output-item-accounting-1/runtime/manifest.json)). Aynı 8000’de etkinleşti; altı komut ve üç HTML girişi doğrulandı ([aktivasyon](../artifacts/ai-design-migration/provider-failures/output-item-accounting-activation-1/activation.json)). Bu paketle GPT-6.1-Sol, kayıtlı r7 tasarımını iyileştirip Completed verdi; gerçek App Apply sonrasında mobil form görünür oldu, Saved göründü ve taze yeniden açılışta aynı görünüm korundu ([tek gerçek UI koşusu](../artifacts/ai-design-migration/provider-failures/output-item-accounting-live-browser-1/chatgpt-ui-receipt.json)). Bu; genel güvenilirlik, input/backend login işlevi veya insan kabulü değildir.

## Doğruluk ve kabul

Yeni regresyon taban kaynakta gerçek davranış hatasıyla düşmeli. Store/history testlerinde sadece son dosyayı karşılaştırmak yetmez: revision zinciri, object hash/baytları, metadata ve sahiplik de korunur. UI Save ile kaynak/paket eşitliği, dosyayı elle yazıp history ekleyerek taklit edilmez.

Agentın geçti dediği kontrol kurucunun [insan kutularını](human-run.md) işaretlemez. Simülatör sonucu fiziksel iPhone sonucu değildir. Pencere koşusunun süreleri tanı içindir; App hız ölçümü olarak değerlendirilmez. Açık iOS/IME/font ve ticari mobil sınırlar [platform kararında](../.desen/sdk/docs/decisions/native-shell-publication.md) kalır.

16 Ekim'de kaldırılan tam kendi-arayüzünden self-rebuild hattı ve App hız kapıları geri getirilmez. App'in kendi içinde yapılabilirliği hedefi korunur; mevcut authoring ve küçük paket testleri tam self-rebuild kanıtı diye sunulmaz.

## 26 Ekim OpenAI transcript doğrulaması

Üç yeni test aynı son ham baytlarla 4b883a42 tabanında gerçek assertion RED verdi: tamamlanmış assistant metninin Progress olmaması, kabul edilmiş araç işi sonrası transcript’in boş kalması ve bitmemiş assistant mesajının reddedilmemesi. Sonraki bozuk-content/text dalları GREEN kapsamıdır; ayrı taban RED iddiası yoktur. Beş dar kontrol, iki mevcut output sırası/namespace testi dahil, 0 hatayla geçti. İlk GREEN’de yanlış Network hata sınıfı yakalandı; üretim kodu MalformedResponse’a düzeltildi, test gevşetilmedi.

Son kaynakta 120 lib + 61 entegrasyon = 181 backend testi, 0 hata; 206 App girdisi önce/sonra eşittir. Gerçek loglar, RED/GREEN harnessleri, backend server-child bağı ve kaynak restore bilgisi [manifestte](../artifacts/ai-design-migration/shared-agent-s8/openai-transcript-1/manifest.json) korunur. Bu backend sonucu son App kapısı, app_web, canlı sağlayıcı veya insan kabulü değildir.

## 26 Ekim terminal iş bırakma yarışı

Yeni gerçek worker testi, terminal canlı işin release yanıtı dönmesine rağmen kapasiteyi kısa süre tutmasını tabanda ResourceLimit assertion RED ile gösterdi. Aynı test baytlarıyla düzeltme GREEN; normal ve panic cleanup kapanışı completion sinyalini bırakır. 121 lib + 61 entegrasyon = 182 backend testi, 0 hata; 207 App girdisi önce/sonra eşittir. [Makbuz](../artifacts/ai-design-migration/shared-agent-s8/release-capacity-1/manifest.json) gerçek log/harness/server-child bağını korur. Bu sonuç son App kapısı veya canlı sağlayıcı kabulü değildir.


26 Ekim: yayımlanmış 0.5.0 üzerinde sekizinci App kapısı backend 182, model 39 ve app_script 15 testi geçirdi; fiziksel sayfa incelemesi token-field için hedef bulamadığından kapı PASS değildir. Tam incelemenin bütün Layers/Properties ve instance-kenarı kontrolleri ortak `Driver::check_workspace` metoduna taşındı. `CARGO_PROFILE_RELEASE_PANIC=unwind cargo run --release --offline --locked -p desen-app-tests --example review_workspace -- templates/token-field.dsn` aynı kontrolü tek çalışma alanında teşhis eder; normal kabul testi bütün çalışma alanlarını dolaşmayı sürdürür. Bu komut yeni regresyon testi veya tam kapı yerine geçmez.

Tek-workspace tanısı token-field/input/text için gerçek width=0, height=15.024 ölçtü ve exit 1 verdi; pinli özgün ret korunur. Bağımsız kökler artık expanded kaynak ağacından hedeflere alınır ve var olan gerçek tuval başlığı fiziksel olarak tıklanır. Caption yoksa veya erişilemiyorsa hata sürer. Sıfır alanlı child hedefleri ve diğer çocukların strict hit kontrolleri değişmez; bütün kaynak satırları Layers/Properties üzerinden denetlenir. Bu genel düzeltme ürün kaynağına sahte örnek veya ölçü eklemez.

İlk dar düzeltme token-field üzerinde exit 0 verdi. Statik inceleme sonrasında kök hedef kimliğindeki yinelenen açılış köşeli parantez de düzeltildi; caption yolu bu hatayı gizleyebildiği için ilk GREEN son kaynak kanıtı sayılmaz. Son kaynakla dar kontrol ve tam kapı ayrıca koşulur.

Son helper ile token-field, token-manager, token-value-cell ve toolbar çalışma alanlarının aynı tam fiziksel incelemesi ayrı ayrı exit 0 verdi; 213 App girdisi önce/sonra eşittir ([dar makbuz](../artifacts/ai-design-migration/shared-agent-s9/workspace-probe-final/receipt.json)). Bu çalışma alanlarında caption ve erişilebilir fiziksel hedeflerin gerçek Layers/Properties sonuçları denetlendi. Sıfır-alan test gövdesi ilk RED dosyasının baytlarıyla birebir kaldı. Dokuzuncu tam App koşusu aynı yardımcıyla exit 0 / `check: ok` verdi; eski ret makbuzları korunur.

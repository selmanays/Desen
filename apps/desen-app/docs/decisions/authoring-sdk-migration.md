---
type: decision
status: current
scope: desen-app
---

# AI için kaynak SDK bağlantısı

App backend genel authoring ve agent yeteneklerini kendi koduna kopyalamaz; sürüm ve hash ile sabitlenmiş kaynak SDK’yı tüketir. Güncel pin 0.9.1’dır. App ortak agent hattını kullanır; son tam kapı ve insan kabulü ayrı kanıtlardır. Tüketici tasarımı yalnız gerçek Save → Publish → pull ile değişir. Aşağıdaki eski pin ve bekleme cümleleri kendi tarihli teslimlerini anlatır.

## 4 Kasım — A8 bellek sayımı düzeltmesi: SDK 0.9.1

Canlı bölge batch’inde tekrar eden tam bellek sayımını gideren genel düzeltme seçili `52f7465f` kaynağından kuruldu. Her başarılı dirty eklemesinde gerçek küme byte farkı hemen hesaplanır; bütün tutulmuş değerler batch sonunda bir kez sayılır. Bellek bütçesi, task duyurusu ve mevcut Web/native platform sınırı değişmez.

Arşiv SHA-256 `0a1fa917211540e13395064c47eef49ae372332bb82097fc6c9072a282287bd1`, 16,367,005 bayt; kurulu içerik `dc5c81e789504de3c6e7037221e85d0e837b92c05e0c3f2a054e3838e5288c7f`. Bütün1067 dosyanın hash/boyut/mod ve alias bağı bootstrap verify ile doğrulandı. Offline kilitte yalnız13 yerel Desen paketi0.9.0→0.9.1 değişti;243 dış kayıt, eski immutable SDK ve consumer72/binding29 aynıdır. App backend0.6.0 kalır. [Gerçek kurulum](../../artifacts/ai-design-migration/a8-closure-20261103/pin2/receipt.json).

Son upstream tam framework kapısı `check: ok` verdi; aynı son kaynağın22 iOS kontrolü ve2 gerçek UIKit programı ayrı doğrulandı. Kendi [tam App kapısı](../../artifacts/ai-design-migration/a8-closure-20261103/app-gate2/receipt.json)474/0/12, tek213 UI ve gerçek CLI/backend child bağıyla geçti. [Aynı8000 normal teslimi](../deployment.md#4-kasım--a8-normal-teslimi) tamamlandı; fiziksel insan kabulü verilmedi. Save/Publish/history veya consumer elle düzenlenmedi. Önceki0.9.0 App koşusu kaynak düzeltmesi için kesildi;236 tamamlanmış pass tam kapı kabulü sayılmaz, ham exit143 makbuzu korunur.

## 3 Kasım — A8 için SDK 0.9.0

Genel etkileşim, gerçek host dosya grant’i ve native/Web semantics/Assist üreticileri seçili kaynak `c5f736ad` üzerinden kuruldu. Arşiv SHA-256 `f02ba2c67e0b2bd3463fed05a6e52413cbe1ef4bd27e3d75d31bedabf9d8a055`, 16,365,278 bayt; kurulu içerik `d27b0ed2deb40af4f07911c695f13186be55570aadf5ed1404bf6327ca800471`. Bütün1067 dosyanın hash/boyut/mod ve kaynak/alias bağı, bağımsız arşiv denetimi ve App’in bootstrap verify kontrolü geçti. Offline kilitte yalnız13 yerel Desen paketi0.8.0→0.9.0 değişti;243 dış kayıt, eski kurulu SDK ve consumer72/binding29 korunur. App backend bağımsız0.6.0 kalır. [Kurulum makbuzu](../../artifacts/ai-design-migration/a8-closure-20261103/pin/receipt.json).

Küçük seçili dosyanın inline byte’ları gerçek shell izninin yerine geçmez. Kurucunun açık onayıyla Web dışına dosya sürükleme unsupported olarak bütünüyle reddedilir; karışık text+file sessiz metin fallback’i yapmaz. Dosya alma, Engine içi sürükleme, gerçek text dış aktarımı ve native çoklu dosya aktarımı korunur. Geçici dosya kopyasıyla OS başarı iddiası üretilmez. Genel semantics görünümü, mevcut App tasarımını ikinci bir kaynak olarak değiştirmeden aynı SDK’dan tüketilir. API/auth/provider binding backend’de kalır; Save/Publish/history veya consumer’a elle düzenleme yapılmadı.

Upstream framework ve platform kanıtları kendi makbuzlarında korunur. Kurulum tek başına App’in son tam kapısı,213 UI, aynı8000 normal program teslimi veya fiziksel insan kabulü değildir; kendi son kapı ve teslim kaydı ayrıca tamamlanır.

## 3 Kasım — A7 için SDK 0.8.0

Onaylı Noto coverage ve OpenMoji16 görünümü, gerçek Mono700, R7215 metin hata yalıtımı, authored image/media ve GPU üreticileri seçili kaynak `efe10e94` üzerinden kuruldu. Arşiv SHA-256 `b7b1476babf717cab6c31a4058dcc99bedd18df34797b4afdf96a4a0982d7f68`, 16,287,528 bayt; kurulu içerik `678b04050987f83419342ebe87c92570d42114f7de87054e3a8b88bdddfdb2a3`. Bütün1048 dosyanın hash/boyut/mod ve kaynak/alias bağı ile bootstrap verify geçti. Offline kilitte yalnız yerel Desen paketleri0.7.0→0.8.0 değişti;243 dış kayıt, eski kurulu SDK ve consumer72/binding29 korunur. App backend bağımsız0.6.0 kalır. [Kurulum makbuzu](../../artifacts/ai-design-migration/a7-closure-20261103/pin/receipt.json).

Paket fontları yeni family UI’sı yaratmaz; var olan `sans`, `mono`, `emoji` seçimleri ve package font yolu korunur. Google Sans primary geometrisi değişmez; Unicode16 emoji görünümü kurucunun onayladığı OpenMoji’dir. Tam lisans/attribution dosyası native dağıtım ve immutable web namespace’inde taşınır; App’in normal `scripts/web.sh` hazırlığı da `THIRD-PARTY-NOTICES.txt` dosyasını kopyalar. Engine/Wasm kopyası veya consumer tasarımı ikinci source olarak düzenlenmez.

Framework, gerçek native/Metal/Wasm ve gerçek Chrome video kontrolü ayrı upstream makbuzlara bağlıdır. Kurulumdan sonra kendi [App kapısı](../../artifacts/ai-design-migration/a7-closure-20261103/app-gate3/receipt.json) 474/0/12 ve tek213 UI ile geçti; gerçek CLI/backend child ve değişmez1279 kaynak bağı vardır. Normal üç program ve aynı8000 teslimi [güncel kayıttadır](../deployment.md#3-kasım--a7-normal-teslimi). Fiziksel insan kabulü verilmedi. Save/Publish/history veya A8 entegrasyonu yapılmadı.

## 3 Kasım — A6 için SDK 0.7.0

Doğrulanmış seçili A6 kaynağı `e852fa8e` App’e kuruldu: arşiv SHA-256 `a4941c8a1a5e3c6808334d8c3278480ca219418f0e85dd3dc93fba7a468590eb`, 9.862.770 bayt; kurulu içerik `cbe9653df3778f1c66458359fcdbfe6a92af2e92e166505d1586a1088688eebc`. Bütün 977 dosya, alias ve bootstrap verify geçti. Offline kilitte yalnız 13 yerel Desen paketi 0.6.0’dan0.7.0’a geçti; 243 dış kayıt birebir aynı. Eski kurulu SDK, consumer 72/binding 29 ve App backend’in bağımsız 0.6.0 sürümü korunur. [Kurulum makbuzu](../../artifacts/ai-design-migration/a6-closure-20261102/pin/receipt.json).

Seçili framework’ün [tam kapısı](../../../../artifacts/claude-agent-token-handoff/codex-takeover/a6-closure-20261102/framework-gate-2/receipt.json) `check: ok` verdi; 1.089 girdi önce/sonra eş. Gerçek native ölçüm ve 18 Wasm tekrarı tam wire/piksel eşliğini korudu. Bu benchmark’ın fit root listeleri tüm içerik yüksekliğine büyür; sonlu viewport’taki yerel frontier kabulü ayrıca sınandı. SDK’nın dondurulmuş performans notundaki “orta kart ekran dışında” açıklaması bu fixture için geçerli değildir; güncel upstream notunda düzeltildi. Kurulu snapshot değiştirilmez.

App’in kendi tam kapısı474/0/12, tek213 UI ve ek tek CLI child gözlemiyle kabul edildi; aynı8000 normal program teslimi de tamamlandı. [Kendi App kaydı](../tests.md#3-kasım--a6-sdk-ve-app-kapanışı) ham ret/bileşik kabul ve source/program bağlarını ayırır; kurulum tek başına insan kabulü değildir. Tasarım/history değişikliği, Save/Publish veya ikinci source yoktur. A7/A8 üreticileri bu SDK’da yoktur.

## 2 Kasım — A1 otomatik kabulü ve canlı teslim

SDK0.6.0 ile aynı testin gerçek eski-SDK RED/GREEN’i, tam App/framework kapıları ve aynı8000 normal program teslimi tamamlandı. [App kapanışı](../tests.md#2-kasım--a1-kurucu-sdk-ve-app-kapanışı) gerçek kaynak/program/child bağlarını taşır. Eski0.5.3 dosyaları, consumer72/binding29 ve hesap geçmişi korunur; diğer beş iş veya insan kabulü kapanmış sayılmaz.

## 2 Kasım — A1 için SDK 0.6.0

Görünür hazır tree kökü olmadan literal record/list ve callback kurulması ortak native API’de tamamlandı. App mevcut soru/işlem panelini kullanır; tasarım, binding ve kaydedilmiş hesap kaynağı değiştirilmez. Yeni yetenek nedeniyle framework/SDK0.6.0, CLI/npm0.6.0-dev.1’dir; App backend0.6.0 bağımsız sürümünü korur.

Kurucunun devrettiği yerel kurulum yetkisiyle kaynak commit’i `8200a8df` olan arşiv kuruldu: SHA-256 `441e1ed0c04d24b4537439550467b3e23a4aaf91e80afd538707d723820205b3`,9.781.961 bayt; kurulu içerik `e526dc71f43ea94eca858d84adceb23392088bc58b1b7df011e2413d7d6af9b4`. Bütün967 dosya/arşiv/kaynak bağı ve yerel bootstrap verify kontrolü geçti; eski0.5.3 kurulu dosyaları korunur. [Arşiv denetimi](../../../../artifacts/claude-agent-token-handoff/codex-takeover/a1-closure-20261102/archive-verified.json), [App kurulum makbuzu](../../artifacts/ai-design-migration/a1-closure-20261102/pin/receipt.json).

Seçilmiş SDK kaynağı yalnız A1 ve gerekli sürüm/belge kesitidir; A4–A8’in bekleyen kirli üreticileri paketlenmedi. Altı tree kontrolü ve bütün debug Core geçti; [tam framework sonucu](../../../../artifacts/claude-agent-token-handoff/codex-takeover/a1-closure-20261102/framework-gate/receipt.json) ile [App kabul/kapı kayıtları](../../artifacts/ai-design-migration/a1-closure-20261102/) kendi gerçek sonuçlarıyla değerlendirilir. Kurulum tek başına bu kapıların veya fiziksel insan kabulünün başarısı değildir.

## 1 Kasım — Son pin ve normal program kapanışı

Aynı0.5.3 pininde App'in son tam kapısı ve212 arayüz testi geçti; [güncel sonuç](../tests.md#1-kasım--sdk-053-son-app-kapısı) kendi kaynağına bağlıdır. Yeni backend/CLI/registry aynı8000'de etkinleşti; consumer72/binding29 ve hesap Save/r2324 korunur. Eski0.5.2 programı yeni kaynak için PASS sayılmadı; önceki bütün ham ret makbuzları ve kurulu SDK'lar değişmez.

## 31 Ekim — Güncel referans düzeltmesi: SDK 0.5.3

Kurucunun devrettiği yerel SDK kurulum yetkisiyle doğrulanmış 0.5.3 arşivi kuruldu. Kaynak commit’i `9df87113`; arşiv `desen-source-sdk-00504dad525f17a0da000320db6251ca769c4c93e0a2463ee164f212e243b17a.tar.gz`, SHA-256 `664d16c97caf788874c7ed2ebcd99261597bcdf7b9407e2ce776f15eee5d9f53`, 9.777.740 bayttır. Bütün 967 dosyanın içerik/boyut/modu ve kaynak/transform bağlantısı doğrulandı; App’in kendi bootstrap verify kontrolü geçti. Eski kurulu SDK değişmedi; 72 tüketici dosyası ve 29 binding korunur. [Kurulum](../../../../artifacts/claude-agent-token-handoff/codex-takeover/sdk053/pin-app-20261031/receipt.json), [arşiv bağı](../../../../artifacts/claude-agent-token-handoff/codex-takeover/sdk053/archive-053-verified.json).

Bu düzeltme agent’a derlenerek verilen referansta App scope ve checkpoint bağlantısını artık planlı gibi anlatmaz; modelden önce bağlanan aynı private Session/WorkScope ve canlı Apply/Save/ACK yolunu tanımlar. Kurucu üreticileri ile tarihli dar kohortlar ayrılır; yeni dil/UX kararı veya sınırsız gramer kabulü eklenmez. Ortak agent’ın 23 testi geçti; bu, yeni App programının veya son tam kapıların geçtiği anlamına gelmez.

İlk son App kapısı, eski package test yardımcısının `FileRef::bytes()` sonucunu doğrudan byte dizisi saymasında E0308 ile durdu: 1.198 girdi önce/sonra eş, exit101 ve 0 test; davranış RED’i değildir. Yardımcı bellekte gerçek byte bulunduğunu açıkça ister; eksik byte boş değer sayılmaz. Eski byte eşliği assertion’ları korunur. [Ham başarısız kapı](../../artifacts/ai-design-migration/final053-app-gate-sd-20261031/receipt.json); [ayrı uyumluluk sınıflaması](../../../../artifacts/claude-agent-token-handoff/codex-takeover/sdk053/App-gate1-file-API-compatibility/classification.json). Ardıl tam App kapısı ayrı makbuzla çalıştırılır.

İkinci koşu, önceki layout tanısından kalan iki `eprintln!` nedeniyle sıkı Clippy’de durdu; yine 0 testtir. Yalnız isteğe bağlı tanı bloğu ve ona ait alanlar kaldırıldı; 212 testin tanımları, bütün assertion sayımları ve sınırlar korunur, lint kuralı kapatılmaz. [İkinci ham ret](../../artifacts/ai-design-migration/final053-app-gate-sd-20261031-2/receipt.json), [tanı kodu sınıflaması](../../../../artifacts/claude-agent-token-handoff/codex-takeover/sdk053/App-gate2-trace-cleanup/classification.json).

Üçüncü koşu aynı byte API’sinin eski oracle/script çağrılarında derleme hatası verdi; 0 testtir. App’in bütün ilgili tüketicileri ayrıca tarandı: test eşliği iki tarafta da gerçek byte ister, `none == none` başarı sayılmaz; canonical dosya aktarımı eksik byte için açık hata döndürür. Test adları/assertion’ları korunur; ürün kodu ve kurulu SDK değiştirilmez. [Üçüncü ham ret](../../artifacts/ai-design-migration/final053-app-gate-sd-20261031-3/receipt.json), [tam tüketici uyumu](../../../../artifacts/claude-agent-token-handoff/codex-takeover/sdk053/App-gate3-file-content-compatibility/classification.json).

Dördüncü tam App koşusu 230 geçti/4 eski model beklentisi başarısız/11 mevcut ignored ile durdu; PASS değildir. Yeni authored tasarımın tam sıralı envanterleri güncellendi. Açılış kontrolü bütün belge ve storage eşliğini korur; yalnız sahne emekliliğinin Exit etkisine izin verir. Dar model hedefi 39/0 geçti. [Ham kapı](../../artifacts/ai-design-migration/final053-app-gate-sd-20261031-4/receipt.json), [model sonucu](../../../../artifacts/claude-agent-token-handoff/codex-takeover/sdk053/model-and-unreached-tests2/app_model/receipt.json).

Eski script fallback'i gerçek genişliği sıfır olan bir metne pan yapıyordu. Sonlu pozitif alan guard'ı yalnız fiziksel hedef seçimine eklendi; bütün kaynak öğelerinin Layers/Properties kontrolleri, 20 pan ve nokta örnekleme sınırları korundu. Aynı workspace review ve bütün mevcut script hedefi 16 geçti/0 hata/1 mevcut ignored verdi; 1.198 girdi önce/sonra eşittir. [Ölçülen hata](../../../../artifacts/claude-agent-token-handoff/codex-takeover/sdk053/canvas-reveal-diagnostic1/receipt.json), [workspace kontrolü](../../../../artifacts/claude-agent-token-handoff/codex-takeover/sdk053/canvas-reveal-current1/receipt.json), [tam script hedefi](../../../../artifacts/claude-agent-token-handoff/codex-takeover/sdk053/model-and-unreached-tests3/app_script/receipt.json).

212 arayüz testinin ayrı ön koşusu, aynı paketi iki kez bekletmemek için Root tarafından SIGINT ile birleştirildi; exit -2 ve kaynak eşliği korunur. Assertion hatası, davranış RED'i veya PASS değildir. Arayüz, piksel, kaynak ve CLI hedeflerinin tamamı değiştirilmemiş yetkili `scripts/check.sh` son App koşusunda çalışır; hiçbir test/assertion/ignore/bütçe azaltılmadı. [Birleştirme kaydı](../../../../artifacts/claude-agent-token-handoff/codex-takeover/sdk053/model-and-unreached-tests3/consolidation-stop.json), [özgün kısmi koşu](../../../../artifacts/claude-agent-token-handoff/codex-takeover/sdk053/model-and-unreached-tests3/app_web/receipt.json).

Offline App kilidinde yalnız 13 yerel Desen paketi 0.5.2’den 0.5.3’e geçti; 243 üçüncü taraf kayıt birebir aynı kaldı. [Kilit farkı](../../../../artifacts/claude-agent-token-handoff/codex-takeover/sdk053/App-offline-lock-update1/receipt.json). Tam framework/native/App kapıları ve yeni normal backend teslimi ayrı ardıl koşuda tamamlanır; önceki 212 aday sonucu yeni pinin son App kapısı sayılmaz. Mevcut normal tasarım yayını 0.5.4 ve Save/r2324 kaynakları değişmedi.

## Önceki yerel teslim — 22 Ekim 2026

- SDK 0.2.0; arşiv 8.361.095 byte, yalnız birinci taraf Desen kaynakları.
- Kaynak SHA-256: 6c87ff8c742e5dcb052e2ab3a876871854ea1da16911a25cc94a01237ac7e73a.
- Kurulu içerik SHA-256: cef6208fbf46e7ae598ff73ddf331aed940849ebf51b119fbc417ab75cdb65f3.
- Arşiv SHA-256: 0b80822ad4af478c658720c6fb60870ffe35b0e6a2c03098412fbc3de4dfe09e.
- Hedef yalnız App içindeki .desen/dependencies/source-cef6208fbf46e7ae598ff73ddf331aed940849ebf51b119fbc417ab75cdb65f3; .desen/sdk yönetilen alias olur.
- Atomik pin aracı App manifest yollarını, desen-source.lock.json ve desen-source.json provenansını aynı işlemde yeniler. Arşiv bütün dosya hash/byte envanterini taşır; bootstrap --verify doğrular.

Kurucu 22 Ekim’de yerel SDK kurulumunu açıkça onayladı. Atomik pin güncellemesi tamamlandı; bootstrap --verify bütün envanteri doğruladı. App Cargo.lock önceden onaylanmış auth bağımlılıklarıyla offline üretildi; yeni bağımlılık çözümlemesi ve App kapısı ayrıca sınanıyor. Ağ indirmesi veya global kurulum yapılmadı. Daha önce onaylanan App-only OpenID Connect kütüphane sınırı [ayrı karardadır](ai-auth-dependencies.md). Kurulumun kendisi App kapısı veya canlı sağlayıcı başarısı değildir. [AI sözleşmesi](../ai-providers.md), [arayüz ve gerçek tasarım teslimi](../ai-design.md).


## Güncel yerel pin — 25 Ekim 2026

Kurucu mevcut SDK 0.3.0 arşivinin kurulmasını ana Codex sohbetinde açıkça onayladı. Codex kurulumu tamamladı; yerel `bootstrap-sdk.py --verify` tüm dosya envanterini ve yönetilen alias’ı doğruladı.

- Arşiv: `desen-source-sdk-a05c7ab020d87c832629dd0e749366ab136e88cdcc83e14a0241a665d7114869.tar.gz`; 8.661.794 bayt.
- Arşiv SHA-256: `b6eb41d43f2acf1fdb187226bd2d3ac51a864d2ad9fe1a894838a23227d25406`.
- Kaynak SHA-256: `735d043ae26c63ba0f2d00cfab39e946c90dfaace8f8a17fe54ed7b7c80068a2`.
- Kurulu içerik SHA-256: `a05c7ab020d87c832629dd0e749366ab136e88cdcc83e14a0241a665d7114869`.
- App’in `.desen/dependencies/source-a05c7ab020d87c832629dd0e749366ab136e88cdcc83e14a0241a665d7114869` kaynağı değişmez; `.desen/sdk` bu kuruluma işaret eder.

Cargo kilidi offline güncellendi; yalnız 10 Desen bağımlılığının sürümü 0.2.0’dan 0.3.0’a geçti. 243 üçüncü taraf paket kaydı birebir korundu. Ağ indirmesi, global kurulum veya kullanıcı verisi taşıması yapılmadı. Bu pin tek başına S8/S9 entegrasyonu, tam App kapısı veya canlı kabul değildir; bunlar hâlâ açıktır. Önceki 0.2.0 teslimi ve ham kanıtları korunur.

## 0.4.0 yetenek teslimi — 25 Ekim 2026

Kurucu somut ilk 0.4.0 arşivini ayrıca onayladı. Bu arşiv App’e kuruldu; bootstrap verify 668 dosyayı ve alias’ı doğruladı. Arşiv `desen-source-sdk-f7ec117c50beacc7669002f5ad12482e59f7afae796cfbc287126836df2c2acd.tar.gz`, SHA-256 `16f7840d6bc6504e67d2e717f79b7189c226586b6553e7831eef01c302da8c2e`, 8.702.391 bayttır. Native token alt-değer referansı, genişletilmiş DTCG ve history yeteneklerini taşır. Kurulu içerik kimliği dosya adındaki `f7ec…`dir; kaynak ve önceki SDK’lar yerinde düzenlenmez.

Offline Cargo güncellemesi yalnız 11 yerel Desen paketini 0.3.0’dan 0.4.0’a taşıdı; 243 üçüncü taraf kaydı birebir eşittir. Bu kurulum tam App kapısı veya canlı UI kabulü değildir. Tanı tablosu mesajı da yenilenmiş ayrı `8ee67625…` arşivi henüz kurulmadı; ona ilişkin somut soru bekler. Framework son kapısı o yeni kaynak için geçti, bu ilk kurulu arşive otomatik tam kaynak eşliği iddia edilmez.

## 29 Ekim — Genel görüntü kaynak kabulü adayı

Kurucu özgün PNG/JPEG baytlarını taşıyan genel değişmez image değerini onayladı. Yeni `cli_source_image_adoption` kabul adayı gerçek App handler/storage üzerinde guarded Save, stale Save reddi, taze Open, kayıtlı revision’ın Publish’i ve normal CLI pull yolunu sınamak için eklendi. Test kendi geçici hesabını/verisini normal API ile kurar; source veya designer history elle üretilmez. Paket asset’i genel `add-asset` komutuyla içeri alınır; seçili-page agent scope’u sessizce genişletilmez.

Canonical tek kaynak beklenen metinde `content.image: portrait` olarak yazılır; komutun hedef leaf’i `content.image.source` kalır. Özgün PNG/JPEG byte ve Save/Open/Publish/pull assertion’ları korunur. Bu adayın ilk çalıştırma sınırı 30 Ekim kaydında aşağıdadır. Kurulu SDK değişmez ve önceki pinindedir; yeni upstream yeteneklerin App testine/arayüzüne taşınması için ayrıca hazırlanıp somut arşiv/hash ile onaylanacak SDK gerekir. Native state codec’i tek başına App Save/yeniden açma veya canlı 8000 kabulü değildir. [Kaynak kabul testi](../../tests/acceptance/cli/source_image_adoption.rs), [test kapsamı](../tests.md).


## 30 Ekim — genel kurucu ve merge için çevrimdışı App adayı

Yeni upstream CLI `cfcc2ea8…` ile868 normal komut, atomik preview/apply, final check/review, bağımsız checkpoint/change-set ve disposable host kaydı geçti. Eski consumer baseline’daki D2301 normal komutla giderildi; final diagnostics/unsupported boş ve review engelleyici değildir. Genel collection-domain düzeltmesi yapısal fill/fit’i length tokenı saymaz; strict ve gerçek sayısal literal korumaları kalır. Consumer’ın tüm kaynak hash/byte/mode envanteri değişmedi; hesap projesine yazılmadı. [Gerçek aday makbuzu](../../artifacts/ai-design-migration/architecture-contract-20261030/receipt.json).

Bu sonuç gerçek App UI etkileşimi, hesap Save/history, Publish/pull veya App gate değildir. Kurulu0.4.0 SDK değişmez; son upstream kaynak için yeni somut SDK onayı, App kabul testleri ve canlı8000 teslimi beklenir. Görüntü kaynak kabulünün ilk koşusu aşağıdaki dar sınırdadır.

30 Ekim’de son 29 UI/merge kabul gövdesi, mevcut yayımlanmış consumer ve değişmez0.4.0 SDK üzerinde gerçek owning App workspace’inde derlendi. 29’u da eksik görünür kontrol assertion’ında düştü; compile/startup hatası veya bütün derin davranışların RED’i denmez. Önce taslaktaki `appearance.opacity` → `existence.opacity`, gerçek existence grubunun açılması ve mevcut mutable Engine receiver uyumu düzeltildi; beklenti değerleri ve akışlar gevşetilmedi. [Gerçek BASE makbuzu](../../../../artifacts/claude-agent-token-handoff/codex-takeover/architecture-completion/parallel-20261028/integration/a5-library-and-embedded/a2-app-current04-base29/receipt.json) ve aynı dizindeki `first-failure-boundaries.json` ilk sınırları ayrı kaydeder. Adaydaki 29 pozitif kontrol, yeni SDK ve gerçek hesap teslimi hâlâ bekler.

Test-only mevcut CLI kütüphanesi için App kilidi çevrimdışı tamamlandı; yalnız `desen-app-tests` dependency kaydı ve yerel `desen-cli` eklendi, 243 üçüncü taraf paket kaydı birebir korundu. SDK arşivi/kurulu kaynağı, consumer ve gerçek hesap/history değiştirilmedi. Source-image kabulü aynı değişmez0.4.0 SDK’da ayrıca çalıştı. İlk geçici dizin izin hatası fixture startup hatasıydı; 0700 owner diziniyle düzeltildi, ürün RED’i sayılmadı. Gerçek sonraki BASE, authoring apply içindeki yeni genel add-asset dosya biçiminin R7006 reddinde durdu. Save/Open/Publish/PNG-JPEG/pull dallarına ulaşılmış RED veya olumlu App kabulü denmez; yeni SDK ile pozitif koşu bekler. [Gerçek sınır](../../../../artifacts/claude-agent-token-handoff/codex-takeover/architecture-completion/parallel-20261028/integration/a5-library-and-embedded/a2-app-source-image04-base1-valid/receipt.json).

## 30 Ekim — Onaylı 0.5.0 pin kurulumu

Kurucu somut 0.5.0 arşivini ayrıca onayladı; atomik pin kurulumu ve App’in yerel `bootstrap-sdk.py --verify` kontrolü 967 dosyayı ve alias’ı doğruladı. Arşiv `desen-source-sdk-15f2bf6cd25c3396fa9f399d9e1643caa062e865437145fbe9b16cf82cff6a8e.tar.gz`, SHA-256 `ed3bc2680a0813d42272fb53842b3c8c892632ded3c40833be2a131385d8c944`, 9.770.904 bayttır. Kaynak SHA-256 `3ef07183bd74a7ffb13c5ee99742087577c2055c450d66e62368c0bed0afd2c0`; kurulu içerik dosya adındaki `15f2…` kimliğidir. [Gerçek kurulum makbuzu](../../../../artifacts/claude-agent-token-handoff/codex-takeover/sdk05/pin-app-20261030/receipt.json).

Eski0.4.0 SDK’nın bütün dosya baytları, consumer ve bindings değişmedi. Framework kaynağı `d5516c89` ile kaydedilip onaylı uzak dala gönderildi; tam framework, gerçek native/Wasm ölçümü, Metal/medya ve macOS pencere kontrolleri kendi makbuzlarında geçti. Bunlar App’in pozitif29, source-image, hesap Save/Publish/pull veya son App kapısı yerine geçmez.

Offline Cargo güncellemesi tamamlandı: yalnız yerel Desen paketleri, yeni geometry/GPU kayıtları ve App0.6.0 kimliği değişti; 243 üçüncü taraf paket kaydı birebir korundu. Yerel sürüm kontrolü geçti. Yayımlanan tasarım paketi ayrı sürümlenir; Publish interface/engine gereksinimine göre hesaplar, consumer manifest’i elle değiştirilmez. [Cargo kilidi makbuzu](../../../../artifacts/claude-agent-token-handoff/codex-takeover/sdk05/pin-app-20261030/offline-lock-update1/receipt.json).

App’in kendi hedefinde yeni SDK’dan derlenen CLI `9fcade3b…` ile868 komut, atomik preview/apply/check/review ve disposable host Save tekrar geçti; consumer bayt/modları değişmedi. [SDK05 aday makbuzu](../../artifacts/ai-design-migration/architecture-contract-sdk05-20261030/receipt.json). Şemadan üretilen katalog da aynı SDK’ya taşındı:338 değer property’si korunur, function sayısı107 ve toplam ontology816’dır. Bunlar hesap Save/history, Publish/pull, pozitif29 UI veya son App kapısı değildir; bu işler ve gerçek8000 teslimi ayrıca sürer.

İlk gerçek App29 koşusu19 geçti/10 başarısızdı; aynı retained harness ve aynı assertion’larla, genel authoring API’den verilen11 tasarım komutundan sonra27 geçti/2 başarısız oldu. Bu düzeltme seçim değişiminde temiz satırları gereksiz uyandırmayı kaldırır, yalnız gerçek taslağı tutan satırı temizler; DTCG child `imported` olayını parent’ın ayrı `change` olayına taşır ve hata metinlerine gerçek erişilebilir ad ekler. Follow-up ve event-depth bütçeleri değiştirilmedi. Eski başarısız makbuzlar korundu. [27/2 koşusu](../../../../artifacts/claude-agent-token-handoff/codex-takeover/sdk05/app29-flow-fix-actual1/receipt.json), [11 komutun authoring makbuzu](../../artifacts/ai-design-migration/architecture-contract-sdk05-flow-fix-20261030/receipt.json).

Source-image adoption’ın gerçek App handler/store → guarded Save → reopen → Publish → normal CLI pull fonksiyonlarıyla özgün PNG/JPEG baytlarını koruyan kontrolü1 geçti/0 başarısız, exit0;1192 sahipli kaynak önce/sonra eş. CLI kütüphanesi aynı test sürecindedir; ayrı CLI child çalışmış sayılmaz. [Gerçek görüntü makbuzu](../../../../artifacts/claude-agent-token-handoff/codex-takeover/sdk05/source-image05-release-actual1/receipt.json). Bu disposable account/store kanıtıdır; canlı hesabın yayını değildir.

Kalan iki App29 hatasının fixture sınırı ayrıldı:05§6.3, `@name` aramasını bağımsız root içinde tutar;08§8.4 explicit yerel düzenlemenin başka node’da diagnostic bırakmasına izin verir. Pozitif cross-root taşıma fixture’ında referans veren readback child hedefle birlikte taşınır; özgün `@first`, yorum, gerçek roots-arası taşıma ve sıfır-checker-error assertion’ları korunur. Eski dışarıda kalan referans ayrıca D1007 assertion’ıyla sınanır. Diğer hata projected preview kontrolünü host-only `Engine.find` ile arayan test yordamıdır. Preview testi gerçek semantics bounds/density üzerinden aynı pointer Move/Down/Up akışına geçirildi; counter0→1→2, source ve savedDocument assertion’ları korunur. Bu fixture etkileşim düzeltmesi yeni executable ile doğrulanmadan başarılı sayılmaz.

Geniş retained AppWeb koşusu212 testte207 geçti/5 başarısız, exit101 ve sahipli kaynak/adayı önce/sonra eş çıktı. Bu yeni Rust fixture düzeltmelerinden önceki `9952551f…` executable’dır; son App kapısı değildir. [Tam ham sonuç](../../../../artifacts/claude-agent-token-handoff/codex-takeover/sdk05/app-web-all-retained879-diagnostic1/receipt.json). Property-row görüntüsü, `refused` örneğinin yeni düğmeler yüzünden viewport dışında kaldığını gösterir; test gerçek canvas wheel akışıyla her örneği görünür alana aldıktan sonra aynı kırmızı piksel eşiklerini sınar. Layers dimmed kontrolünün boş piksel alanı için kimlik/bounds/görüntü tanısı eklendi. Dördüncü ayrı konu, demo/layer-row/page-item/property-row açılışlarında1/3/1/6 karelikR7205’tir: sonunda settle olur fakat üç-pass sınırını aşar; sınır artırılmaz ve henüz kök neden doğrulanmadı. Opt-in test tanısı yalnız public layout frame/content/culled/measured farklarını kaydeder; motor bütçesi ve assertion’lar değişmez.

Düzeltmelerin879 komutluk birleşik aktarımı,11 komutla adım adım düzeltilmiş adayla72 dosyanın hash/boyut/modunda birebir eş üretir. [Birleşik normal API makbuzu](../../artifacts/ai-design-migration/architecture-contract-sdk05-final879-20261030/consumer-actual1/receipt.json), [eşlik kontrolü](../../artifacts/ai-design-migration/architecture-contract-sdk05-final879-20261030/sequential-composed-equivalence.json). Canlı hesap GET’i normal authoring jar ile401 döndü; jar veya hesap değiştirilmedi. Taze gerçek GET, revision-guarded Save, Publish, normal pull ve8000 teslimi bekler; mevcut bu kaynak hazırlıkları onun yerine geçmez.

Yeni fixture executable’ı `5b125b4f…` ile özgün29 özellik kontrolünün tamamı ve property-row piksel kontrolü geçti. Eklenen Layers kontrolüyle31 testte30 geçti/1 başarısızdır; sahipli1192 kaynak ve72 dosyalı aday önce/sonra eşittir. Kalan Layers örneğinin son satırı800px test viewport’unun altında kalmıştır; test mevcut gerçek `layer_row` kaydırmasıyla her satırı görünür alana getirecek biçimde düzeltildi, yeni executable doğrulaması bekler. [Gerçek30/1 ve ayrı layout izi](../../../../artifacts/claude-agent-token-handoff/codex-takeover/sdk05/app-web-fixture-corrections-actual2/receipt.json).

Ayrı layout koşusuR7205’i yeniden üretti. İz, culled öğelerin geçersiz ölçüm sonrası gerçek boyuttan grup tahminine dönmesini ve örnek konumlarının tekrar değişmesini gösterir; henüz kesin kök neden/GREEN değildir. S7(6) culled bounds’un tahmini kutu olmasını korur; tüm bounds okumalarını zorla ölçüme çevirmek önerilmiyor. S7(2) uyarınca değiştirilip gerçek ölçülen öğenin boyutunun sonraki layout’ta tutulmasını ayıran genel Core regresyonu hazırlanıyor. Üç-pass sınırı ve bütün mevcut assertion’lar korunur; kurulu SDK’ya yazılmaz.

## 31 Ekim — Onaylı 0.5.1 düzeltme pini

Kurucu somut arşivi ayrıca onayladı. Atomik pin kurulumu ve App’in kendi `bootstrap-sdk.py --verify` kontrolü 967 dosyayı ve yönetilen alias’ı doğruladı. Arşiv `desen-source-sdk-c4de072c27413809e12f59f980f0a2fca0021ad3ed54c223886992d54a8982cc.tar.gz`, SHA-256 `1d31c050419cacb6aa6e508ff95f0d15191f319d99b928dcd56e05082d6a696f`, 9.773.042 bayttır. Kaynak SHA-256 `58ba25ee1e7122827ec8335ecd011b95f42075ee21d428c0ffedb0a45caf236e`; kurulu içerik kimliği `c4de072c…`, kaynak commit’i `bbfcedfb`dir. [Kurulum makbuzu](../../../../artifacts/claude-agent-token-handoff/codex-takeover/sdk051/pin-app-20261031/receipt.json).

S7’nin gerçek yeniden ölçülmüş culled öğe boyutunu saklama düzeltmesini taşır. Aynı testli iki Core BASE/GREEN, tam framework `check: ok`, gerçek Metal/image ve native/Wasm kontrolleri upstream kayıtta geçti. Eski 0.5.0 SDK’nın tüm hash/boyut/modları, consumer ve bindings değişmedi. Yeni kurulu SDK da değişmezdir; hesap/history taşınmadı, yeni harici bağımlılık indirilmedi.

Offline App kilidi yalnız 13 yerel Desen paketini 0.5.0’dan 0.5.1’e taşıdı; 243 üçüncü taraf paket kaydı birebir korundu. Aşağıdaki dar testler yeni 0.5.1 executable’ıyla çalıştırıldı; son App kapısı ve gerçek Save→Publish→pull/8000 teslimi henüz bekler. Pin kurulumunun kendisi bu kabuller değildir; eski tanı makbuzları korunur.


Yeni 0.5.1 App programıyla 31 dar arayüz kontrolü 31/0/0 ve gerçek PNG/JPEG kaynak baytlarının kayıt→yeniden açma→yayın→normal pull kontrolü 1/0/0 geçti; 1.192 girdi önce/sonra eşittir. Ayrı özgün layout kontrolü 0/1 verdi: demo, layer-row, page-item ve property-row ilk açılışında birer R7205 frame kaldı. Üç pass ve bütün assertion’lar korunur. Bu yüzden App teslimi henüz kabul edilmedi; kalan genel neden araştırılıyor. [31 kontrol ve özgün layout reddi](../../../../artifacts/claude-agent-token-handoff/codex-takeover/sdk051/app-web051-critical-actual1/receipt.json), [gerçek görüntü kaydı/pull](../../../../artifacts/claude-agent-token-handoff/codex-takeover/sdk051/source-image051-release-actual1/receipt.json).

İzole caption karşılaştırması, normal API ile yalnız `layer-row/template` üzerinde `wrapping: off` ve `overflow: ellipsis` kurdu. Özgün layout testi bu adayda yine reddedildi (demo düzeldi, diğer üç ilk açılış kaldı); İlk karşılaştırma sırasında bu tasarım onaylanmış veya canlıya alınmış değildi; aşağıdaki 31 Ekim kurucu onayı tek satır davranışını kapsar, teslim hâlâ bekler. [Karşılaştırma](../../../../artifacts/claude-agent-token-handoff/codex-takeover/sdk051/layer-line-layout-comparison1/receipt.json). Tanı helper’ı yalnız opt-in izde uyarıdan hemen sonraki karenin public layout farkını da gösterir; test gövdesi, assertion ve pass sınırı aynıdır.


31 Ekim devamında normal0.5.1 backend opt3/LTO/codegen1/panic-abort ile derlendi;1.192 sahipli girdi önce/sonra eş ve program `4a30eea6…` olarak sabitlendi. Henüz8000’de etkinleştirilmedi. [Gerçek normal derleme](../../../../artifacts/claude-agent-token-handoff/codex-takeover/sdk051/normal051-backend-release-compile1/receipt.json).

Anchor satırlarıyla yapılan izole aday özgün layout kontrolünü geçse de iki mevcut caption yerleşimi kontrolünde reddedildi (38 kontrolde36/2); bu aday teslim edilmiyor. Caption üyeliğini geometri yerine mounted kaynak düğümünden kuran ardıl aday iki caption kontrolünü korudu, fakat dört ilk açılış taşması da kaldı. Kurucunun ayrıca onayladığı ikincil Layers şablon adında tek satır/ellipsis değişikliği demo taşmasını giderdi; diğer üç açılış henüz açıktır. [Geometri koruma](../../../../artifacts/claude-agent-token-handoff/codex-takeover/sdk051/eager-caption-geometry-control-actual1/receipt.json), [üç taşmanın sürdüğü gerçek koşu](../../../../artifacts/claude-agent-token-handoff/codex-takeover/sdk051/eager-caption-line-layout-actual1/receipt.json). Pass ve assertion sınırları değişmedi; kaynak/consumer/hesap/history’ye bu adaylar henüz teslim edilmedi.

## 31 Ekim — 0.5.2 pini ve devredilen SDK kurulum yetkisi

Kurucu doğrulanmış, yerelde üretilen proje SDK’larının kurulumu için yeniden soru istemedi; bu yetki yerel AGENTS’e işlendi. 0.5.2 arşivi SHA-256 `fca82e430a187339d8f02ff74729dcd1d6f7c5cf4ed4d35cb502b9f9517b3bfa`, 9.775.261 bayt; kurulu kimlik `cd03417877f0e47429dba5e8a3575536924ec33ed29afed4c9970dbfe65e18c3`, kaynak commit’i `ec18e0ef`tir. Kurulum ve bootstrap verify 967 dosya/alias’ı doğruladı; önceki SDK’nın hash/boyut/modu, consumer ve bindings korundu. Offline kilitte yalnız 13 yerel Desen sürümü değişti; 243 üçüncü taraf kayıt birebir aynı kaldı. [Kurulum](../../../../artifacts/claude-agent-token-handoff/codex-takeover/sdk052/pin-app-20261031/receipt.json), [kilit karşılaştırması](../../../../artifacts/claude-agent-token-handoff/codex-takeover/sdk052/offline-lock-update1/receipt.json).

Bu patch, aynı culling üyeliğinde gereksiz anchoring pass’ini kaldırır. Upstream aynı testli gerçek BASE/GREEN ve 2.373 Core/0 hata/4 mevcut ignore geçti. Yeni Web çıktısı altı örnek × üç tekrarda önceki 0.5.1 native referansın gerçek wire/pikselleriyle eşleşti; bu, yeni 0.5.2 native/full framework veya App kapısı değildir. Onaylı Layers tek satır/ellipsis adayında 38 mevcut UI/caption, özgün layout ve görüntü kayıt/pull kontrolleri yeni App programıyla doğrulanacak. Canlı Save→Publish→pull/8000 teslimi ve son kapılar henüz bekler.

## 31 Ekim — Son aday ve gerçek yayın

SDK0.5.2 ile son72 dosyalı adayda 212 arayüz testi, özgün üç-pass layout/caption kontrolleri dahil212/0/0 geçti. PNG/JPEG gerçek kaynak baytlarının kayıt/yeniden açma/yayın/kütüphane pull kontrolü1/0/0’dır. Mevcut test/assertion/bütçeler korunur; önceki retler değişmez tutulur. [Son kanıt ve sınırları](../tests.md#31-ekim--sdk-052-ve-yeni-arayüz).

Gerçek hesap Save/r2323 → Publish0.5.4 → normal CLI register/pull/check ve8000 geçişi tamamlandı; yalnız canonical yayın sürümü guarded Save/r2324 ile benimsendi. Kurulu SDK değişmezdir;29 developer binding byte’ı korundu. [Yayın ve canlı kaynak bağı](../publishing.md#31-ekim--72-dosyalı-yerel-teslim). Son tam framework/App kapıları ve fiziksel insan kabulü ayrıca izlenir; aday212 sonucu bu kabullerin yerine geçmez.

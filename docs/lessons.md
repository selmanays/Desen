---
type: record
status: current
scope: core
---

# Lessons

Yaptığım hatalardan çıkan dersler: neyi neden yanlış anladığım ve doğrusunu söyleyen kaynak. En yeni ders en üsttedir.

**21 Ekim sürüm kimliği dönüşümü.** Bu belgedeki tarihli Desen ürün numaraları kurucunun açık isteğiyle `0.x` geliştirme kataloğuna eşlendi. Bu yeni kimliklerle yeniden test veya public yayın yapılmış sayılmaz; hash, tarih ve ham kanıtlar özgün baytları anlatır. [Dönüşüm kaydı ve özgün belge hash’leri](records/development-version-migration/README.md) eski kimlikleri korur.



## 4 Kasım — Yeni fixture önce gerçek dilde doğrulanır

Runtime test helper’ının manifest entry’si kaynak identity’si değil thing adıdır; each bağlamı açık `as $item` ister. Mevcut yardımcı ve örnek önce okunur, yeni fixture gerçek CLI ile syntax/check ön kontrolünden geçirilir. Startup tanısı davranış RED’i değildir. Gerçek sayaç veya assertion’a ulaşılmadan pahalı koşu regresyon kanıtı diye sunulmaz.


## 2026-11-03 — Trusted browser olayı gerçek OS dosya aktarımı değildir

CDP’nin trusted drag olayını macOS native pano kabulüne fazla yaklaştırdım. Chromium InputHandler, CDP mouse yolunda internal drag controller ile native panoyu atlayabilir. Gerçek fareyle iki dosyada0 alınması bu farkı ortaya çıkardı; CUA’daki2File sonuçları native OS GREEN diye kullanılmaz. Kaynak → gerçek native pano → alıcı byte’ı ayrı izlenir. Native source Files doğru olsa bile browser’ın desteklemediği transport geçmez; temporary FileSystem kopyasıyla bu sınırı kapatmış sayma. Raw retleri koru, desteklenmeyen platform için kurucuya açık kapsam kararı getir. [Ham sınır ve soru](founder-questions.md#2026-11-03--webin-gerçek-macos-dosya-dışa-aktarım-sınırı).

## 2026-11-03 — Native selector ve gizli drag frame gerçek API ile sınanır

Derlenen native bridge, public selector’ın gerçekten çalıştığını kanıtlamaz. NSAccessibilityElement üst sınıfının uygulamadığı legacy selector’a gitme; sunulan action listesini ve modern selector admission’ını aynı gerçek Core snapshot’ından üret. AppKit’te nil contents görüntüyü gizler, fakat sıfır NSDraggingItem frame setter’ı exception üretir. Çoklu dosyada gerçek preview rect’ini yalnız metadata olarak paylaş, görüntüyü tek item’da tut; hidden preview’da gerçek native view bounds ve nil contents kullan. Gerçek public program/OS stack, aynı test baytlı çift ve byte kabulü ayrı kaydedilir. [A8 doğrulaması](tests.md#3-kasım--a8-etkileşim-ve-erişilebilirlik-doğrulaması).

## 2026-11-03 — Decoder fixture’ını ve gerçek süreç sahibini ölç

H.264 fixture’ı tek ve byte-uniform kırmızı kare sandım; gerçek tasarım100ms seek istiyordu ve kayıplı dosya beş ayrı100ms örnek taşıyordu. Ham iki browser reddi korunur. Doğru oracle gerçek authored seek’te bağımsız gerçek decoder’dır; bütün capture baytları ve2× smooth örneklemenin tam tamponu kesin eşit kalır. Ayrıca macOS `/bin/ps` setuid-root olduğu için effective UID0 olsa da real UID501 sahibidir. Süreç izleyici PID+real UID+başlangıç/parent bağını korur; effective UID/PGID/exec geçişini ayrıca kaydeder. Sistem okuyucusunu başka kullanıcı veya yeni yetki onayı sayma; reddedilmiş eski makbuzu yeniden yazma.

## 2026-11-03 — Renderer sözleşmesini ve geniş koşunun profilini önce doğrula

A7 oracle’ında CPU’nun analitik coverage’ını Metal’in4×4 coverage’ıyla birebir eşit istedim; [09§3.6](language/09-engine-publish-security.md#36-determinizm) farklı renderer piksellerine izin veriyordu. Yanlış fixture reddi korunur; ürün sampler’ı veya tolerans/bütçe değiştirilmez. Her renderer kendi full referansıyla exact sınanır; gerçek Frame/resource ve boya zinciri ayrıca bağlanır. TextPart sayısı da sözleşme değildir; gerçek glyph sahipleri sınanır.

Aynı işte tam Core’u yanlışlıkla optimizasyonsuz dar-tanı profiliyle başlattım.88 kontrol0fail sonrasında yalnız kimliği/hash/cwd doğrulanmış kendi test programımı kestim; derleyici kesilmedi. Kesilmiş koşu tam PASS/FAIL veya RED sayılmaz; normal sahip profili son kapıda zorunludur. [Kesilme kaydı](../artifacts/claude-agent-token-handoff/codex-takeover/a7-closure-20261103/core-suite-font-current1/interruption-result.json) ve ham log değişmez. Komutun gerçek parser’ı da çağrıdan önce okunur: installer testi eksik `--version` ile reddedildi, ürün arayüzü doğruydu.

## 2026-11-03 — Kapanış metninin girintisini de doğrula

Python kodunu fonksiyon içine taşırken çok satırlı metnin içine eklenen dört boşluk Markdown başlıklarını kod bloğuna çevirdi. AST doğrulaması ve byte eş CLI geri okuması doğru belge anlamını tek başına kanıtlamaz. Üretilen bölümün gerçek başlık/link kontrolünü de yap; bağımlı operatörü yalnız önceki komutun başarılı çıkışından sonra başlat. İlk bakım reddi ve eski makbuzlar korunur.

## 2026-11-02 — Test önkoşulu ve iç senaryo sayısını ayır

A4’ün mevcut8000 kontrolünde zorunlu `DESEN_HTTP_TEST_URL` ortamını vermedim; test request göndermeden reddedildi. Sonra özel Web helper’ının18 iç senaryosunu Node’un tek test dosyası sayısıyla karıştırıp başarılı koşuyu operator assertion’ında durdurdum. Önce testin gerçek giriş önkoşulu ve raporlayıcı protokolü okunur; product/assertion/süre değiştirilmez. [İlk ham ret ve düzeltme](../artifacts/claude-agent-token-handoff/codex-takeover/a4-closure-20261102/existing8000-setup-classification.json) ile [Web sayım değerlendirmesi](../artifacts/claude-agent-token-handoff/codex-takeover/a4-closure-20261102/web-http-evaluation.json) ayrıdır; tamamlanmış89 kontrol ve başarılı Web tekrar koşulmadı.


## 2026-11-01 — Yeşil kapıyı özellik envanterinin yerine koyma

Sekiz işin geliştirmesinin tamamlandığını, son kapılar ve genel kapsam matrisi üzerinden fazla geniş bildirdim. Özgün görev maddelerini gerçek üretici yollarıyla karşılaştırınca authored medya, paket fontu ve platform semantics köprülerinin hâlâ eksik olduğu görüldü. Bir adapter’ın veya Frame türünün tek başına bulunması, tasarımdan o adapter’a giden üreticinin varlığı değildir. Kapanışta her özgün madde gerçek kaynak → protokol → platform → gözlenen sonuç zinciriyle eşlenir; geçerli eski kapılar bu açıkların kanıtı diye kullanılmaz.

## 2026-11-01 — Web runtime giriş dosyasını servis geçişinden önce doğrula

Normal program hazırlığında14 public JS/Wasm dosyasını doğrulayıp zorunlu `index.html` girişini atladım. Derleme ve test kapıları geçtiği halde gerçek CLI kurulumu `installed web runtime is incomplete` ile reddetti. Koruma eski program profiline döndü; veri/history eski yedekten geri yazılmadı. Aynı framework-hash bağlı giriş dosyası eklendi, gerçek CLI mevcut dolu8000'de dinleyiciye kadar ulaşıp AddressInUse ile reddedildi; sonra ayrı kontrollü geçiş tamamlandı. Program derlemesi, tam çalışabilir runtime paketi kabulü değildir; giriş dosyası ve HTML yapılandırması canlı servis durdurulmadan sınanır. [Özgün başarısız geçiş](../artifacts/claude-agent-token-handoff/codex-takeover/sdk053/normal053-activation1/failure.json), [ayrı tamamlayıcı ve gerçek CLI](../artifacts/claude-agent-token-handoff/codex-takeover/sdk053/normal053-web-entry-completion1/receipt.json), [başarılı ardıl geçiş](../artifacts/claude-agent-token-handoff/codex-takeover/sdk053/normal053-activation2/receipt.json).

## 2026-10-31 — Yeni çalışma diskinde geçici klasörü önce oluştur

SD taşımasından sonra TMPDIR yolunu ayarlayıp klasörünü oluşturmadan agent derlemesini başlattım. Rust geçici dizin oluşturamadığı için testler başlamadan durdu; bu ürün davranışı RED’i değildir. Önce gerçek çalışma/geçici klasörleri oluşturulup üç diskin rezervi doğrulanır, sonra Cargo başlar. Eski ret makbuzu korunur; aynı kaynak ve testler ayrı ardıl koşuda 23/0 geçti. [Ret sınıflaması](../artifacts/claude-agent-token-handoff/codex-takeover/sdk053/shared-agent-current1/classification.json), [aynı kaynaklı ardıl koşu](../artifacts/claude-agent-token-handoff/codex-takeover/sdk053/shared-agent-current2/receipt.json).

## 2026-10-31 — Aynı SDK, ayrı workspace’te aynı build cache’i demek değildir

App sunucusunun normal release derlemesinden sonra SDK CLI derlemesinin Core cache’ini paylaşacağını varsayıp yalnız 250 MB çıktı rezervi ayırdım. CLI, kendi SDK manifestiyle Core’u yeniden derledi; volume boşluğu 10,39 GB’den 9,02 GB’ye indi. Bu farkı yalnız build dosyalarının fiziksel boyutu diye sunmam. Yeni Cargo başlamadan önce gerçek rezerv ölçülür; workspace/feature/profil kimliği farklıysa tam olası çıktı hesaba katılır. Süren derleyici kesilmez, kapanınca yalnız kesin eski cache dosyaları noFD/hash kontrolleriyle emekliye ayrılır; source, SDK, pin ve kullanıcı verisi korunur. [Gerçek CLI koşusu](../artifacts/claude-agent-token-handoff/codex-takeover/sdk052/normal052-cli-release-compile1/receipt.json) ve [405 dosyalık kapanmış cache temizliği](../artifacts/claude-agent-token-handoff/codex-takeover/sdk052/closed-cache-retirement-20261031/retirement.json).

CLI’nin yalnız development dependency olduğu App workspace’inde `-p desen-cli` seçmek de paketi bulmaz. Yetkili App kapısındaki gibi kurulu SDK manifesti açıkça seçilir; önceki package-selection ret makbuzu ürün regresyonu sayılmaz.

## 2026-10-31 — Çalışma koşulunu ve native desteği önce doğrula

Schema kabulü native yerleştirme desteği değildir; desteklenen alt küme ve gerçek property okuyucusu adaydan önce incelenir. Standalone Layout fixture’ında `Scroll::default().virtualization` false kaldığı için ilk probe pahalı derleme sonrası GREEN çıktı; bunu RED saymadım. Düzeltilen açık koşulla gerçek üyelik/geometri assertion’ı tabanda reddedildi. Koşunun immutable envanteri bağımsız App notlarını da içeriyorsa onları koşu sırasında değiştirmemek gerekir; ilk kontrol yalnız iki App notu yüzünden source-equal guard’ını geçemedi. [Ham ilk koşunun sınıflaması](../artifacts/claude-agent-token-handoff/codex-takeover/architecture-completion/parallel-20261028/integration/a5-library-and-embedded/virtual-anchor-membership-base1/classification.json).

## 2026-10-30 — Wire sürüm hatasının üreticisini okumadan sınıflama

Bir Drop testindeki `Version(4)` hatasını gerçek veri yolunu okumadan eski Wasm dosyasına bağladım. Test sabit wire4 baytlarını güncel native decoder’a veriyordu; Wasm okumuyordu. Açıklamayı düzelttim, kapı sırasını değiştirmedim. Önce gerçek çağrı/ham girdi ve program kimliği incelenir; yalnız kanıtlanan üretici düzeltilir. Güncel JS encoder aynı Drop gövdesini üretti; yalnız sürüm başlığı yenilenir, bütün davranış assertion’ları korunur. [Gerçek sınır ve üretici](../artifacts/claude-agent-token-handoff/codex-takeover/architecture-completion/parallel-20261028/coordinator-reviews/drop-wire-version-fixture-migration-20261030/actual-js-producer.json).

## 2026-10-30 — Çakışma metninden kaynak kuyruğu silme

Bir artifact taslağında DOTALL regex ile conflict marker ayıklaması mevcut dosyaların kalan yöntemlerini de silecek bir patch üretti. Root bunu uygulamadan önce per-file numstat/preimage incelemesiyle reddetti; çalışma kaynağından yöntem silinmedi. Eski paket değişmeden saklandı. Güncel kaynak üstünde küçük açık ekler, tam pre/post hash ve her Rust dosyasında parse kontrolü kullanılır; regex ile kör conflict çözülmez. [Reddedilen artifact](../artifacts/claude-agent-token-handoff/codex-takeover/architecture-completion/parallel-20261028/coordinator-reviews/a8-timers-current-ready-20261030/manifest.json) ve [düzeltilmiş paket](../artifacts/claude-agent-token-handoff/codex-takeover/architecture-completion/parallel-20261028/coordinator-reviews/a8-timers-current-direct-fix-20261030/manifest.json) farklı kayıtlardır.

## 2026-10-29 — Paralel taslakları teslimin yerine koyma

Çok sayıda derlenmemiş paketi biriktirip entegrasyonu sona bırakmak sekiz başlığın gerçek kapanışını geciktirdi. Yanlış property adı ve yinelenen fixture satırı gibi erken yakalanabilecek hatalar pahalı birleşik koşulara kaldı. Önceki kısa süre tahminleri bu entegrasyon yükünü yeterince ölçmedi.

Her mevcut başlıkta dar çalışan dilim, gerçek taban sınırı ve birleşik regresyon sonucu tamamlanır; App sunumu ve son kapılar ayrı açık kalem olarak görünür tutulur. Yeni bağımsız hedef/taslak kampanyası açmak yerine mevcut başarısızlıklar kapatılır. Test veya kaynak miktarı tamamlanma ölçüsü değildir; assertion, bütçe, ürün sınırı ve vizyon korunur. [Kurucunun geri bildirimi](founder-questions.md#2026-10-29--sekiz-açık-neden-günlerdir-kapanmadı-vizyon-korunuyor-mu).

## 2026-10-29 — Test hedefini ve gerçek kimlik yolunu koşudan önce bağla

Exact ad bekleyen koşucuya prefix vermek 0 test üretti; CPU integration testlerini `--lib` ile seçmek de doğru harness değildir. Gerçek programın `--list` çıktısı, Cargo target kind ve tam test adı birlikte bağlanır; 0-test/compile retleri RED veya PASS olmaz. `pages/` kaynak yolu ile `screens/` runtime kimliğini ters hatırladım: değişiklikten önce normal compiler kimlik zinciri ve Dil 08 §6.2 okunur. Testin geometry record ve `bool` gibi geçersiz authored satırları da davranış RED’i değildir; aynı assertion ve pixel değerleri korunarak canonical fixture ayrı koşuda doğrulanır. `$VAR` tire içermez, literal olmayan state default'u yazılı type ister ve template içi runtime adımı `/.` taşır. Input, Tick'te işlenir; `Frame=None` önceki gerçek kareyi tutar. Intrinsic `fit` ölçmek için varsayılan cross-axis stretch açıkça kaldırılır; boolean operand'ları gerçek authored flow'a göre yerleşir. Bu fixture hataları için motorun kuralı veya test assertion'ı değiştirilmez. [İlk-sınır matrisi](../artifacts/claude-agent-token-handoff/codex-takeover/architecture-completion/parallel-20261028/coordinator-reviews/a7-canonical-base95-first-boundaries-20261029/first-boundaries.json) ve ham retler ayrı tutulur; formatting farkı varsa aynı byte iddiası yapılmaz.

## 2026-10-29 — CLI yazımını tam geri okumayla doğrula

Uzun Obsidian eval yazımından sonra bir `ü` harfinin iki replacement character’a döndüğünü tam geri okuma yakaladı; exit0 ve JavaScript’in kendi iç kontrolü yeterli değildi. Bozulmayı küçük bağlam korumalı CLI düzeltmesiyle giderdim. Notun tamamını komut argümanında taşımak yerine küçük kesin değişiklik ve ASCII-escaped argüman kullan; ardından Obsidian’dan bütün güncel metni geri okuyup beklenen byte’larla ve gerçek Git diff’iyle eşleştir. [Düzeltme makbuzu](../artifacts/claude-agent-token-handoff/codex-takeover/architecture-completion/parallel-20261028/integration/a4-data-and-file-lifecycle/final-owner-note-receipt.json) özgün denemeyi başarılı yazım varsaymaz.

## 2026-10-28 — Karşı kanıt gerçek üretici ve geçerli fixture ister

Eksik variables klasörü ve native komutun desteklemediği raw entry Set, merge davranışının RED'i değildir; fixture'ı normal dosya/builder akışıyla kurup aynı son assertion'ları tabanda yeniden çalıştır. Metadata ücretini ve kaynak satırı seçimini yalnız genel başarıdan çıkarma: gerçek eski producer/projeksiyon yolunu geri getirip hedef assertion'ın düştüğünü gör. Geçici kaynak denemesi sonunda byte ve mode birebir geri dönmeli; eski mtime'ı geri koymak Cargo'nun farklı prefix programını güncel sanmasına yol açabilir. Gerçek yazım mtime'ını koru ve son kaynak/program bağını doğrula. İlk compile/fixture retleri değişmez kalır. 29 Ekim’de system transport taslağında ilk panic’leri ayırmadan dört hatayı R7403 diye sınıfladım; iki kök girdi D2301/D2602 idi. Ardından başka dilden `as` ve terminal `network.response` için `pending` varsaydım. Dil 05 §11 ve 04/06 event sözleşmesini okuyup gerçek interpolation ve ikinci isteğin terminal cevabı fixture’ına döndüm. Aynı adlı impl method ile serbest helper’ı ayırmadan regex seçmek de compile/0-test üretti; `^fn` ve byte doğrulaması gerekir. [Son aynı-gövde çift](../artifacts/claude-agent-token-handoff/codex-takeover/architecture-completion/parallel-20261028/integration/a5-library-and-embedded/system25-canonical-final-pair/pair.json) ve ayrı ilk-sınır düzeltmesi bu yanlış sınıflamayı ham kayıtları değiştirmeden daraltır. [A3 kanıt sınırı](authoring-api-tests.md#28-ekim--a3-native-merge-ve-kayıt) tam kapının yerine geçmez.

## 2026-10-28 — Native sahip ve erken ücret aynı yoldan doğrulanmalı

Keşif cevabında eski state cache'ini değiştirmemek yeterli değildir: caller'ın verdiği gerçek immutable owner aynen dönmelidir. Örnek AST denetiminde aynı `contains` assertion'ını tekrarlamak belirli dalın taşındığını kanıtlamaz; kaynak ve checker bağı birlikte okunur. Printer/index guard'ı tek başına yetmez: compaction da aynı traversal'ı kullanmalı, bozuk child edge'ini düşürüp geçerliymiş gibi sunmamalıdır. Eşleme/path/copy tahsisi öncesi gerçek iş kesilir; Format/Resolver ancestor'ları aynı JSON depth sınırını taşır. [A2 karşı kanıtları ve son koşular](authoring-api-tests.md#28-ekim--a2-native-token-mode-ve-kaynak-seçimi) bu sınırları ayrı gösterir.

## 2026-10-28 — Disk rezervini derlemeden önce koru

Kurucu yaklaşık 40 GB yer açmışken bu çalışmada eski test programları, yedek clone’ları ve compiler çıktıları birikti; gerçek boş alan 2,8 GB’a kadar indi. Küçük temizliklerle derlemeye devam etmek yanlıştı. Yeni Cargo öncesi en az 15 GB gerçek volume rezervi gerekir; daha büyük çıktı daha fazla rezerv ister. Tek profil/target kullan, kapanmış deneyin yeniden üretilebilir cache’ini geciktirmeden temizle, yalnız değişen kanıtları yedekle. Program/hash/log/kaynak kanıtını ve kullanıcı verisini koru; APFS eş kopyaları birlikte değerlendirilmeden tahsis toplamını fiziksel alan sayma. [Operatör ve makbuzlar](../artifacts/claude-agent-token-handoff/codex-takeover/architecture-completion/disk-recovery-20261028/) eski denemeleri değiştirmeden tutulur. [Çalışma kuralı](engineering.md#derleme-ve-disk-rezervi) artık açık rezerv eşiği içerir.

## 2026-10-28 — Atanabilirlik kapsama kanıtı değildir

İlk pattern analizinde gradual atamayı bütün raw type-test input’larının içerilmesi sandım. Extra alanı projekte eden bir cast, optional alanı bozuk olan özgün input üzerinde başka bir testin sonucunu garanti etmez; any→T de fallible’dır. Ayrıca bir yönde cast olmaması simetrik literal eşliğinin yokluğu değildir. İnceleme bu iki yeni kararı ve eski Compare’ın failed union varsayım sızıntısını yakaladı. Native equality/type-test sahibiyle kanıtı paylaş, varsayımları aktif recursion stack’inde tut; kanıtlanmayan structural bölgeyi mümkün bırak. [Son BASE9/GREEN9 ve korunan ara aday](authoring-api-tests.md#28-ekim--a1-native-pattern-matrix) bu ayrımı açıkça kaydeder; ilk GREEN8 tam kabul sayılmaz.

## 2026-10-28 — İç taslak dış grameri göremez

Interpolation gramerini yalnız Text Draft’ın çocuklarında kontrol ettim; reference-call başladığında aktif Draft Arguments olur, dış şablon frame.browser.builder’da kalır. İnceleme son Use’ta reddedilecek literal argument’ın ara adımda sunulabildiğini yakaladı. Ortak Frame kabulünde tam projected satırı native formatter’dan geçir; constructor tanıkları ve gerçek cevaplar aynı guard’ı kullansın. [Dördüncü regresyon](authoring-api-tests.md#28-ekim--a1-metin-şablonları) görünür text referansını koruyup yasak literal input’u baştan eler. İlk GREEN33 ve inceleme makbuzu değiştirilmedi; geçersiz belge yazımı olmuş gibi raporlanmaz.

## 2026-10-28 — APFS tahsisini gerçek boş alan sanma

Soğuk kanıttaki üç dosyanın native sıkıştırma pilotu decoded byte/mode/owner/mtime/ACL/xattr sözleşmesini korudu; Finder creation time farkı ayrıca kayıtlıydı. st_blocks 176 MB azalsa da gerçek boş alan 112 MB azaldı; toplu işlem yapılmadı. Paylaşılan APFS blokları kaynak kopyası değiştirilince hemen boşalmaz. Sonraki native private-size ölçümü 1.941 adayda sıfır bildirdi; allocated toplamından fiziksel reclaim çıkarılmaz. Önce native özel blok/gerçek df ve küçük pilot sonucu ölçülür; başarısız pilot genişletilmez. [Operatör ve değişmez makbuzlar](../artifacts/claude-agent-token-handoff/codex-takeover/architecture-completion/disk-recovery-20261028/) tutulur; unique kanıt, sıcak target veya kullanıcı verisi silinmedi. ENOSPC’den sonra dar core tanısı opt1/assertion’ları koruyan ayrı debug0 profilinde sürdü; bu son normal kapının yerine geçmez.

## 2026-10-28 — Root’tan bağlı tipi tanıkla genişletme

Görünür root tanığını normal matcher’dan geçirmenin yeterli olduğunu varsaydım; ilk GREEN 17/18 ile reddedildi. Tree R’den gelen Node, sonraki RichNode tanığıyla optional alanlı başka bir tipe join ediliyordu. Son native guard da aynı genişlemiş tipi kullandığı için boşluğu tek başına yakalayamaz. N root’tan çözülünce sabit kalmalı; scope referansı join öncesi beklenene atanmalı, width subtype korunmalı ve synthetic seed’in exact-domain eşdeğerliği gevşetilmemeli. [Aynı son regresyonlar](authoring-api-tests.md#28-ekim--a1-bağımlı-birden-fazla-root) doğru Node sorusunu ve native Wrong/Root reddini birlikte korur.

## 2026-10-28 — Örnek alanı generic map değildir

Sabit örnek kurucusunun ilk kontrolünde yalnız kök kapsamını açmakla saf çağrıların kurulacağını varsaydım; ilk GREEN 5/6 ile reddedildi. `structure.example` record alanları root parameter’larının tipiyle denetlenir ([03 §6](language/03-things.md#6-structureexample)); generic `map<any>` tanığı bu bilgiyi vermez. Alan tablosunu native checker ile paylaş; saf çağrıyı gerçek alanında uçtan uca doğrula. Kapsam sorgusu özgün Value adresini izler: örnek yürüyüşünde list/record değerlerini kopyalamak iç hole capture’ını kaybettirir. Bu yürüyüşü özgün değer referanslarıyla yap; diğer owned helper çağrılarının clone semantiğini değiştirme. Katalog testinin tabanda nerede durduğunu sonraki davranış dallarının kanıtı diye genişletme.

## 2026-10-28 — Callback metadata’sı scalar tip değildir

Callback girişini `any` olarak scalar seçeneklerle birleştirince `sort` enum seçeneklerini sildim; lambda taşıyan argument paketini bağımsız list gibi formatlayınca da sözdizimi bağlamını kaybettim. İlk GREEN 8/12 ile reddedildi. Callback alternatiflerini ayrı metadata’da tut; taslağı kendi Call/Apply Frame’iyle göster, public gövde ipucunu private tamamlanma tanığından ayrı çıkar. [Aynı dört regresyon ve kabul sınırı](authoring-api-tests.md#28-ekim--a1-lambda-ve-callback-gövdeleri) korundu; ham başarısız koşu değiştirilmedi.

## 2026-10-27 — Örtük alias adı yerel state değildir

İndeks testlerinde `$index`'i normal state adı sandım; bu ad yalnız `structure.each` alias'ıdır (D1005). İlk altı testin üçü bu geçersiz fixture'da, üçü gerçek eksik katalog assertion'ında durdu. Ham makbuzu koruyup ayrı sınıfladım; `$position` ile tabanı yeniden koştum. Fixture adını seçmeden önce görünür ad ve reserved alias kuralını oku; bütün failure'ları tek başlıktan aynı davranış RED'i diye sınıflama.

## 2026-10-27 — RED fixture önce dil kuralına uymalı

**28 Ekim ek doğrulama.** Eksik builtin’in ilk RED’i yanlış `appearance.opacity` path’ini, uygulanmamış `lower()` çağrısını ve D3804 üreten template örneğini gizledi. Native katalog/diagnostic sahibi doğrulandı; hiçbir assertion azaltılmadan düzeltilen son test baytları gerçek tabanda yeniden koşturuldu. Büyük payload’da `expect_err` başarılı değeri bütün Debug çıktısıyla loglayıp 64 MB kayıt üretti; önce `is_err` assertion’ı, sonra yalnız error code okunması aynı sınırı korur ve payload dökümünü önler. Ham kayıt değiştirilmedi.

Alias regresyonlarının dördünde default'a `= none` yazdım; dil bunu D0120 ile reddeder. Ham koşu gerçek bir assertion failure olsa da hedef davranışa ulaşmaz. O kayıtları ayrı reddettim, kendi yeni başlamış GREEN derlememi somut fixture hatası nedeniyle durdurdum ve beklentileri değiştirmeden geçerli typed başlangıç değerleriyle tabanı yeniden koştum. D0120 gibi ortak başlangıç hatalarını davranış RED'i sayma; actual logu incelemeden sonraki koşuyu başlatma. Call fixture’ında da pointer handler’ın tam yolu `interaction.pointer.click`, atama ise `set lv = v` olmalıdır. İlk D0102 raw kaydı korundu; geçerli örneklerle ayrı BASE yeniden alındı. Generic çağrı fixture’ında `list` bir açık elemanla başlar; boş değer `[]` atomudur. None döndüren constant-call ifadesi ile literal none yasağı da aynı şey değildir; beklentiyi spec §5.9 ve schema §15.3 ile doğrula, ham ara makbuzu değiştirme. Private generic witness’ta da contextual literal fitting ile gerçek domain tipini karıştırma: literal `0` duration’a, Number da Angle’a atanabilir; M domain’i yine gerçek tip eşliği ister. Ortak equivalent ile seed’i doğrula, son normal tuple guard’ını koru.

## 2026-10-27 — Resolved size, layout bounds değildir

Self gezgini testinde Screen width'e `self.geometry.size.height` okumayı doğrudan uygun sandım. Schema bu okumanın type'ını `length | fill | fit` tutar; laid-out ölçü bounds readout'udur. İlk BASE bu dala ulaşmadan eksik self kökünde durdu; GREEN'den önce örneği gerçek text type'lı `self.identity.name` olarak düzelttim ve aynı son dokuz testi tabanda yeniden koştum. Schema'nın input/read anlamını okumadan örnekteki sayıya dayanarak daha dar type varsayma.

## 2026-10-27 — Tip DAG yollarını baştan açma

Record referans keşfinde ancestor-cycle kontrolünün yeterli olduğunu düşündüm. Döngüsüz fakat paylaşılan alt tipler, küçük bir kaynaktan üstel sayıda farklı yol üretebilir; kod incelemesinde yakalandı, büyük fixture çalıştırılmadı ve draft teslim edilmedi. Görünür seed'in doğrudan alanlarını keşfet; derin yolu kademeli iste. Süreyi veya keyfî bir derinlik sınırını bu mimari düzeltmenin yerine koyma.

## 2026-10-27 — Regresyon örneğinin başlangıcı geçerli olmalı

Record/bind kurucu testlerinde instance argument'ını aynı Thing'in henüz oluşmamış state'ine bağladım; record state'inin tipini de yazmadım. D3004/D2411 ile örnek hazırlığında düşen test amaçlanan record/bind davranışının RED'i değildir. Ham makbuzdaki `accepted/base_red` bayrağı bunu kendi başına ayırmaz. Host state'i ancestor'a alınır, record tipi açık yazılır; önce gerçek parse/check ile geçerli başlangıç doğrulanır, sonra aynı testler Git tabanında yeniden koşulur. Özgün log/makbuz değiştirilmez; [sınıflama](../artifacts/claude-agent-token-handoff/codex-takeover/architecture-completion/builder-record/classification-cohort-2.json) ayrı kalır.

## 2026-10-26 — Özelliği sunmak, ürünün onu kullanması değildir

Token düzenleyicisinin çalışmasını App’in kendi tasarımının tokenlarla kurulmuş olmasıyla ayırmadım; yayımdaki 57 dosyada hiç `var()` yoktu. Özellik desteği ve kendi ürünümüzde kullanımı ayrı kaynak ve davranış kanıtı ister. Geliştirme belgelerinin Türkçe olması ürün arayüzünü Türkçe yazma yetkisi değildir: App’e ait UI metni İngilizce, kullanıcı içerikleri kendi dilinde kalır.

## 2026-10-26 — tanı derlemesinin profilini koru

Tek-workspace review örneği release kapısının `CARGO_PROFILE_RELEASE_PANIC=unwind` ortamını almadan derlendi; aynı kilitli SDK için gereksiz ikinci profil derlemesi oluştu. Yeni tanı komutlarında kapının profil ve kaynak ortamını açıkça koru. Son canlı operatörün izole Cargo manifest’i de ana workspace’in LTO/codegen profilini devralmadığı için aynı 255 kilitli pakete ait yaklaşık 0,5 GB ek çıktı üretti. Yeni izole koşuda yalnız panic ortamı değil sahibiyle bütün etkin profil eşliği baştan denetlenir; bu kapalı koşunun ek çıktıları fingerprint bağımlılığı/kimliği ve açık dosya kontrolüyle temizlendi. İlk temizlik denetimi yalnız fingerprint bağımlılık grafiğine baktı; aynı `libdesen_shell_web.rlib/dylib` adlarını kullanan farklı profil, eski çıktıları ezmişti. Pilot bağımlılıkları bırakılınca eski fingerprint bu hash’siz çıktının iç kimliğinin değiştiğini göremedi ve sonraki derleme E0463/0 test ile durdu. Bu davranış RED’i sayılmadı; açık dosya/kimlik denetimiyle yalnız iki yeniden üretilebilir library kaldırılıp normal App profiliyle üretildi. Bundan sonra gerçek artifact yolları ve hash’siz crate-type çakışmaları da baştan denetlenir. Bu, test assertion’larını veya bütçelerini değiştirmez; sıcak target kopyalanmaz ve tamamlanmış cache kimliği kontrolsüz silinmez.

## 2026-10-26 — Başarı satırını tam eşlemedim

Pencere koşucusu alt programın `smoke: ok` metnini üst koşunun başarı satırıyla karıştırdı; exit101 nedeniyle genel sonuç yine reddedildi. Başarı marker’ı koşucunun kendi tam son satırıyla eşleşmeli; ayrıca sıfır exit, bütün alt koşular ve kaynak/pin eşliği gerekir. Özgün başarısız makbuz değiştirilmez; sınıflama ayrı kaydedilir ([ham koşu ve sınır](../artifacts/claude-agent-token-handoff/codex-takeover/native-window-20261026/classification.json)).

## 2026-10-26 — Uzun gece kontrolünde makine baskısını yeterince yönetmedim

Boş disk alanı yaklaşık 3,8 GB’a inerken uzun App release kontrolünü başlattım; son tamamlanmış işlem 01:33:59 İstanbul’dur. Makine yeniden başladı, kontrolün son makbuzu yoktur ve başarılı sayılmaz. macOS raporunda watchdog zaman aşımı vardır; bunun tek nedeninin derleyici olduğu kanıtlanmış değildir. Aynı ağır koşuyu körlemesine yeniden başlatmam: mevcut derleyici/servisleri, gerçek boş alanı, swap ve yükü kontrol eder; bu makinede `CARGO_BUILD_JOBS=1`, `RUST_TEST_THREADS=1`, `CARGO_INCREMENTAL=0` ve düşük süreç önceliğiyle sürdürürüm. Test kapsamı, assertion ve ürün bütçeleri değişmez. Koşu başlangıç envanteri ve ara sonuçlar diske erkenden yazılır; kesilen ham log değiştirilmez ([kurtarma kaydı](../artifacts/claude-agent-token-handoff/codex-takeover/recovery-20261026/recovery.json)).

## 2026-10-24 — Devreden kanıtı kapanış snapshot'ına almadım

S4b kapanışından sonra sabitlediğim `base-prefix-test` CLI child'ı için ilerleme kaydı "S4c kapanış snapshot'ına girer" diyordu. S4c paketini klasör listesinden kurdum ve bu kaydı denetlemedim; binary ile pin makbuzu snapshot manifestinde yoktu ve eksiği Codex buldu. Var olan snapshot değiştirilmez; eksik ayrı, doğrulanmış bir ek pakette korunur. Kapanış paketini kurmadan önce önceki aşamalardan o snapshot'a devredilen kalemleri kayıtlardan çıkarır, her birini manifestte yol ve hash'le ararım ([ilerleme kaydı](../artifacts/claude-agent-token-handoff/progress.json)).

## 2026-10-24 — Önbellek silmede döngü değişkeniyle `rm` kullandım

S4c kanıtının kabul edilmiş altı önbelleğini tek silme adımında, literal bir listeyi dolaşan döngüde `rm -rf -- "$T"` ile sildim. Korumalar (kanıt klasörü altında olma, bağlantı olmama, kaynak kökü işareti, boş `lsof`) çalıştı ve doğru klasörler silindi; yine de yolun değişkenden gelmesi kurucunun kuralını çiğner: boş ya da yanlış bir değer korumayı aşarsa silme başka yere gider. Silinecek her yolu `rm` komutunda literal metin olarak tek tek yazarım; denetim ayrı adımda kalır ([ilerleme kaydı](../artifacts/claude-agent-token-handoff/progress.json)).

## 2026-10-24 — Kanıt beklentisine kısa test adı yazdım, koşucu hep 0 döndü

S4b kanıtında iki süreç hatası yaptım. libtest lib testlerini tam modül yoluyla adlar (`authoring::tests::…`); kısa adla yazdığım beklenti, satır ve kaynak denetimlerinden önce reddedildi. Özgün makbuzları korudum, hash'e bağlı ekler ekledim. Her `rc`'yi yazıp `echo done` ile biten koşucu da bir kanıt başarısız olsa bile 0 ile çıktı. Beklentiye tam libtest adını yazarım; her makbuzu kendi çıkışıyla değerlendiririm; koşucu sıfır olmayan çıkışı iletir.

## 2026-10-24 — Bilgi veren prompt'u host yaptırımı gibi yazdım

S4b'de `desen-work` prompt'unun mesajını "kapsamı oturum uygular" diye anlattım ve agent planındaki IDE bağlantısını tablodan düşürdüm. Mesaj yalnız modu, tam kapsamı ve isteği gösterir; oturum kapsamı ancak `open` onu aldığında uygular, işin `WorkScope`'unu model çağrısından önce bağlamak planlıdır ([agent.md](agent.md) madde 8). Bir metni "bugün" ya da "plan" diye yazmadan önce onu gerçekten uygulayan kod yolunu bulurum; yol yoksa plan kalır.

## 2026-10-23 — İki kanıt ağacına tek hedef klasör verdim

S3 taban ve düzeltme öncesi kanıt ağaçları aynı `CARGO_TARGET_DIR`'ı paylaştı. Düzeltme öncesi ağacın dosyaları tabandan az önce derlenen binary'den eskiydi; Cargo 0,05 saniyede bitirip taban executable'ını çalıştırdı (aynı SHA-256). Kanıt betiği beklenmeyen satırı yakalayıp [reddetti](../artifacts/claude-agent-token-handoff/s3-workscope/prefix-red-attempt1-stale-binary/NOTE.json). Her kaynak kökü kendi hedef klasörünü kullanır; betik artık başka bir köke ait hedef klasörü reddeder.

## 2026-10-23 — Repo içindeki kopyada `git apply` hiçbir şey uygulamadı

S2c düzeltme öncesi kanıt ağacını repo içindeki bir artifacts alt klasöründe kurup yamayı orada `git apply` ile uyguladım. Git alt klasörden çalışınca o klasörün dışındaki bütün yolları yok saydı ve exit 0 verdi; ağaç HEAD olarak kaldı, RED yanlış satırda düştü ve [reddedildi](../artifacts/claude-agent-token-handoff/s2bc-review-warnings/prefix-red-attempt1-unpatched-tree/NOTE.json). Kanıt ağacı `patch -p1 -d` ile kurulur ve dosya hash'leri beklenen önceki kaynakla karşılaştırılmadan kullanılmaz.

## 2026-10-23 — Filtreleri tek argüman olarak geçirip boş test koşusu aldım

S2b/S2c kanıt betiğini zsh'ten tırnaksız `$F` ile çağırdım; zsh değişkeni kelimelere bölmediği için dört test filtresi tek boşluklu filtre olarak gitti. GREEN ve RED `running 0 tests` ile exit 0 verdi; ikisi de kanıt değildir ve [geçersiz kayıtla](../artifacts/claude-agent-token-handoff/s2bc-review-warnings/invalid-empty-filter-1/INVALID.json) ayrıldı. Kanıt koşusu artık beklenen test sayısını denetler; çalışan test sayısı beklenenden farklıysa başarı sayılmaz.

## 2026-10-23 — Çalışan workflow ajanına mesajla ikinci yazıcı açtım

Mola sınırını iletmek için workflow içinde çalışan S2c ajanına SendMessage gönderdim. Ajan oturum düzeyinde kayıtlı olmadığından mesaj ona ulaşmadı; aynı transcript'ten ikinci bir kopya başladı ve iki yazıcı aynı `authoring/review.rs` ile `authoring/mod.rs` dosyalarını değiştirdi. Asıl ajan çakışmayı görüp yazmayı durdurdu; workflow'u durdurup tek yazıcı bıraktım, kalan kopya iki parçayı tek API'de birleştirdi. Workflow ajanına mesajla ulaşılmaz: sınır workflow başlamadan prompt'a yazılır, gerekirse workflow aşama sınırında durdurulur. Aynı dosyaya tek sahip ve tek Cargo kuralı ajan kopyaları için de geçerlidir ([mola kaydı](../artifacts/claude-agent-token-handoff/progress.json)).

## 2026-10-23 — Makbuz saatini tahminle yazdım

Devir makbuzu `progress.json`'a 10:27 ve 10:58 saatlerini saat çıktısı olmadan yazdım; gerçek gözlem 10:56'ydı. Bu gözlem Codex'in [denetim kaydında](../artifacts/claude-agent-token-handoff/supervisor.json) ve `progress.json`'ın `corrections` alanındadır. Makbuzdaki saat ve süreler yalnız `date -u` ve `ps etime` çıktısından alınır; tahmin yazılmaz. [Düzeltme kaydı](../artifacts/claude-agent-token-handoff/progress.json) korunur.

## 2026-10-23 — UI adımından kaynak değişikliği çıkarma

Authoring sürücüsünde expanded runtime kopyasını ikinci authored child saydım; gerçek Add durdu. Sonra kaynak eşitken planın sıfır UI adımı üreteceğini varsaydım; yalnız 23 Page/Template seçimi yapan başarılı yeniden açılışı yanlış reddettim. Kaynak kimliği genel ThingRef parser’ıyla ayrılır; fiziksel katman oracle’ı korunur. Mutasyon, adım sayısından değil canonical before/after eşitliğinden anlaşılır. Yanlış operator kontrolü sonrası tamamlanmış Save/Publish yeniden oynatılmaz; doğrulanan mevcut yayından devam edilir. [Sürücü karşıkanıtı](../apps/desen-app/artifacts/ai-design-migration/authoring-driver-source-identity-1/manifest.json) ve [özgün operator reddi](../apps/desen-app/artifacts/ai-design-migration/ai-usage-modal-resume-1/delivery-failure.json) ayrı korunur.

Kanıt manifestinde de öneri paketi hash’ini yayımlanmış paket hash’i diye taşıdım. Sürüm değiştiğinde bütün kaynak haritası yeniden hesaplanır; iki kimlik birbirinin yerine yazılmaz. Donmuş yanlış makbuz değiştirilmez; [dar düzeltme](../apps/desen-app/artifacts/ai-design-migration/usage-readiness-web-interaction-1/source-map-erratum.json) özgün ret ve geçerli kimliği birlikte korur. Yeni aktivasyon hazırlığında da candidate_source_after alanını published source sanan yanlış guard’ı servis işlemi başlamadan yakaladım. Alan adını değil onu üreten kodu ve iki gerçek kaynak haritasını denetle; proposal before/after eşitliği ile published consumer before/after eşitliği ayrı kontrollerdir ([hazırlık düzeltmesi](../apps/desen-app/artifacts/ai-design-migration/provider-failures/account-quotas-disconnect-activation-1/source-map-guard-erratum.json)).

## 2026-10-22 — Tanı sonucunu cleanup hatasına kaybettirme

Claude karşılaştırma aracında finally içindeki killpg çağrısı EPERM verdi; cleanup hatası yakalanmadığı için süreç belleğindeki sayaçlar sonuç dosyasına yazılamadı. Model sonucunu bu koşudan çıkaramadım ve çağrıyı otomatik tekrarlamadım. Çocuk süreç kimliği ve dar ara sonuç önceden kalıcılaştırılır; cleanup başarısızlığı ayrı, sınırlı hata kaydı olur ve eldeki sonucu kaybettirmez. Reap edilmiş süreç grubu yeniden sinyallenmez; ham sağlayıcı/auth içeriği tanı kurtarma adına saklanmaz. [Asıl hata makbuzu](../apps/desen-app/artifacts/ai-design-migration/provider-failures/claude-grammar-guidance-trace-1/failure.json) özgün operator ve boş sonucu korur.

## 2026-10-22 — Servisi durdurmadan başlatıcının gerçek argümanlarını doğrula

Çalışan portföyün komutunu doğruladım ama yeniden başlatırken config dosyasını varsaydığım --profile seçeneğiyle verdim; başlatıcı yalnız konumsal argüman kabul ediyordu. İlk başlatma hiçbir alt servis açmadan reddedildi; gerçek parser okunup doğru argv ile aynı portta açıldı, ilk hata logu korundu. Durdurmadan önce çalıştırılacak argv de mevcut çalışan komut veya gerçek parser ile karşılaştırılmalı; yalnız programın ve profilin doğru olduğunu bilmek yetmez.

## 2026-10-22 — CLI çıkış kodunu yazma kanıtı sayma

Obsidian eval içinde üst düzey await kullandım; CLI exit0 ile JavaScript hatası döndürdü ve not değişmedi. Tam geri okuma eşitlik kontrolü bunu yakaladı. Async işlem desteklenen fonksiyon içinde çalıştırılır; komut metni ve gerçek geri okuma birlikte denetlenir, exit0 tek başına yazma kanıtı değildir. Süreç kontrolünde de unresolved argv0 eşitliği macOS Python launcher’ını yanlış reddetti; wrapper’ın gerçek gömülü native yolu ve kalan argümanların tam eşliği ayrıca doğrulandı. Yanlış kontrol sonucu ürün veya test hatası sayılmaz.

## 2026-10-22 — Aynı teslimin sürüm bilgilerini birlikte kontrol et

Authoring için Cargo/SDK/CLI ürününü `0.2.0` yaptım; aynı native binary’yi paketleyen etkin npm/distribution metadatasını eski `0.1.0` hattında bıraktım. Rust testleri geçse de gerçek paketleme kapısı base version eşitliğinde durdu. Bağımsız ürünler aynı numarayı taşımak zorunda değildir; aynı teslimin native sürümü ile paketleme base sürümü tutarlı olmalıdır. Etkin metadata `0.2.0-dev.1` hazırlanırken eski değişmez release kayıtları korunur. Kaynak: [sürümleme standardı](versioning.md).

## 2026-10-22 — Test-only patch gerçekten uygulanmış ve test gerçekten koşmuş olmalı

Git deposunun ignored altındaki source snapshot’ta `git apply` çalıştırdım; Git üst depoyu keşfetti ve cwd dışındaki patch yollarını sessizce atlayarak exit0 verdi. İlk negatif koşu guard’ı sıfır test yakaladı; bu başarı değildir. İzole hedef açıkça seçilir, yalnız test farkı arşiv tabanıyla karşılaştırılır; executable test listesi, koşan test sayısı ve amaçlanan assertion birlikte denetlenir. İlk başarısız hazırlık makbuzu/logu değiştirilmeden saklanır.

App karşıtkanıtında metadata dosyasına gerekli lib önekini vermedim; derleyici AI API’si yokluğuna gelmeden dosya adında durdu. Guard bu koşuyu reddetti. Doğru adla taze base App kaynağı derlenip aynı probe pozitif 0, negatif yalnız E0432/E0433 verdi. Derleyici/bağımlılık hatası davranış kanıtı değildir; güncel SDK ile base App kaynağı karşılaştırması da tam base bağımlılık kapanışı veya 84 ayrı runtime hatası diye sunulmaz.

## 2026-10-22 — 401 veren istemciyi belirlemeden yeniden giriş isteme

Yazarlık aracının private cookie jar’ı 401 verdiğinde kullanıcıdan tarayıcıya yeniden girmesini istedim. İki istemcinin oturumları ayrıydı; bu adım aracı yenilemedi. Önce hangi oturumun kullanıldığını belirle, sonra normal yetkili giriş akışını o istemcide yenile. Tarayıcı sırrını okumak veya yeni hesap oluşturmak çözüm değildir. App’in [yerel yazarlık akışı](../apps/desen-app/docs/ai-design.md) ilgili uygulama kasasındadır.


## 2026-10-22 — Arama sonucunu veya eski okumayı yeni mesajın okuması sayma

Gerçek Claude denemesi, güçlü görünen bir giriş kuralına rağmen takipte yalnız dosya adlarının okunabildiğini gösterdi. README cevap içerince dört tüketici son yetkili içerik adımını da atladı. Talimat, yeni başarılı içerik okumasını ve README'nin kendisi yetkili olduğunda da aramadan sonra yeniden okumayı açıkça söyler. Başarı, araçların varlığından veya modelin kendi makbuzundan çıkarılmaz; gerçek tool çağrısı ve sonucu incelenir. [Denemeler](records/nginx-and-agent-verification.md) ilk eksikleri ve tekrarları ayrı tutar; örnek başarı bütün gelecekteki çağrıların garantisi değildir.

## 2026-10-22 — Yeşil belge kapısını bütün planın kabulü sayma

Bağlantı/metadata kontrolü geçti diye ilk planın her maddesini tamamlanmış bildirdim. Inline komutların yanlış çalışma kökü, çalışmayan dil örnekleri, eksik Bases görünümleri, uygulama target'larını atlayan ölçüm ve hiç alınmamış ayrı kanıt yedeği bu kapıdan görünmüyordu. Kapanış, ilk plan ve sonraki kurucu düzeltmelerinden madde bazında çıkarılır; her iddia kendi gerçek kontrolüne bağlanır. Tarihsel kanıt aynı kaynakta kaldığı hash ile gösterilir; yeni test veya insan kabulü gibi sunulmaz. [Tekrar denetim](records/source-architecture-plan-audit.md) bu boşlukları ve kalan çevre sınırlarını ayrı tutar.

## 2026-10-22 — Araç kurulumunu zorunlu çalışma davranışı sanma

Obsidian CLI erişimini ve kasaları kurdum, fakat her oturum/mesajda kullanma şartını AGENTS girişlerine zorunlu kural olarak yazmadım. Buna rağmen planı tamamlandı diye bildirdim. Erişilebilir araç, agentın kullanacağı anlamına gelmez. Giriş talimatı, tetikleyici, doğru kasa doğrulaması, değişiklikle birlikte güncelleme ve gerçek geri okuma birlikte uygulanıp sınanır. Yeni kuralın açık eski sohbete kendiliğinden yüklendiğini veya bütün modelleri teknik olarak zorladığını iddia etme. Kaynak: [kurucunun itirazı](founder-questions.md#2026-10-22--obsidian-her-agent-mesajında-neden-kullanılmadı).

## 2026-10-22 — Kapanış belgesi de temiz kaynak denetiminin girdisidir

Kapanışa App'in yerel runtime manifestini ekledim; çalışma ağacında var olan bağlantı temiz klonda yoktu. Denetim kök build kanıtını ayırırken uygulamanın kendi build alanını ayıramıyordu. Yerel kanıt, sahip köküyle sınıflandırılır ve yokluğu açıkça bildirilir; sıradan eksik belge/kaynak bağlantısı hata kalır. Son belge değişikliğinden sonra da temiz kaynak kapısını çalıştır. [Başarısız ilk kapanış denemesi](../artifacts/20261022-audit-fixes/final-clean-source/result.json) sonucu değiştirilmeden korunur.

## 2026-10-22 — Kurulum kimliğini yerleştirilen baytlardan türet

SDK dizinini dönüşüm öncesi kaynak hash'iyle adlandırdım; Git köken kaydı değiştiğinde kaynak aynı kalırken kurulan envanter farklılaşabiliyordu. İkinci geçerli teslim ilk dizine çakıştı. Yeni teslimlerin dizini bütün kurulan dosyaları ve provenansı kapsayan tam `installed_sha256` ile adlandırılır; önceki kilitler ve değişmez SDK kopyaları korunur. [İki gerçek revision'lı regresyon](../artifacts/20261022-audit-fixes/sdk-installed-identity/results.json) eski davranışta düşer ve yeni kimlikle iki teslimi aynı tüketicide doğrular.

## 2026-10-22 — Klasör düzeni çalışma ve hata sınırlarını tek başına kanıtlamaz

Son kaynak incelemesi Shell'in hâlâ AST yorumladığını, SDK pin aracının kurulumdan önce etkin dosyaları değiştirdiğini ve salt okunur doğrulamanın alias onardığını gösterdi. Ayrı ürün klasörleri bu davranışları güvenli yapmaz. Sınır, gerçek çağrı yolu ve başarısız işlemde kalan durum üzerinden doğrulanmalı. Özel veriyi sahibine taşırken o sahibin Git dışlama kuralını da gerçek Git dosya keşfiyle kontrol et; önemli eşleme kayıtlarının yalnız yerel ignored kanıtta kalmadığını temiz klondan doğrula.

Framework biçim kapısı App workspace'ini kapsamaz. App'in tam kapısı önceki sürüm düzenlemesindeki tek assertion'ın satır biçimini yakaladı; sahibinin `cargo fmt --all` komutu uygulandı. [İlk başarısız App koşusu](../artifacts/20261022-audit-fixes/app-gate-attempt-1/result.json) korundu; sonraki App sonucu ayrı koşuya aittir. Odaklı test başarısını o ürünün tam kapısı sayma.

## 2026-10-22 — Üretilen çıktıya SDK'nın salt okunur iznini taşıma

Yerel teslim yardımcısındaki `shutil.copy2`, SDK'nın `0444` iznini npm'in üretilen web dosyalarına taşıdı; sonraki npm build yazamayınca tam kapı başarısız oldu. On iki çıktı dosyasına yalnız sahibinin yazma izni verildi, SHA'ları korundu; yardımcı `copyfile` ve `0644` kullanıp symlink hedefini reddedecek şekilde düzeltildi. Üretilen çıktıların izinlerini kendi yaşam döngülerine göre kur; kurulu SDK'nın salt okunurluğunu koru. [İzin makbuzu](../artifacts/20261021-development-versioning/generated-npm-output-permissions.json) ve [ilk başarısız kapı](../artifacts/20261021-development-versioning/framework-gate-attempt-1/framework-gate.log) ayrı tutulur; yeniden koşunun başarısı eski sonucu değiştirmez.

## 2026-10-21 — Eşleme girdisini hash'li kopyayla koru

Sürüm göçünün ilk belge adımında eşleme dosyasının hash'i kaydedildi, ayrı kopyası alınmadı. Envanter sonradan genişleyince uygulanan eski girdi değişmez kaynağından okunamaz oldu; sabit beş kimlik ve özgün envanter bilgisiyle aynı baytlar geri kuruldu, kaydedilmiş SHA-256 birebir eşleşti ve iki girdi de hash'li kopyayla korundu. Her dönüşümden önce girdinin dosya kopyasını da sabitle. [Katalog](../artifacts/20261021-development-versioning/history-document-originals/catalog.json) geri kurmanın zamanını ve sınırını açıkça kaydeder.

## 2026-10-21 — Yerel yayın numarasını resmî ürün sürümü sanma

Desen ve referans uygulamalar geliştirme aşamasındayken yerel paketlere resmî ürün çıkışını çağrıştıran major numaraları verildi. Yerel Publish veya optimize build, resmî ürün çıkışı değildir. Kurucu ilgili ürün için açıkça istemedikçe bütün etkin ürün kimlikleri `0.MINOR.PATCH` kalır; agent her işlemde otomatik bump yapmaz. Normal geliştirme geçmişi yeniden numaralamaz; kurucunun ayrıca istediği tarihçe göçü özgün yedek, kimlik/hash eşlemesi ve ayrı doğrulama gerektirir. Kaynak: [sürümleme standardı](versioning.md).

## 2026-10-21 — Doğrulama yardımcısında sözleşmeyi varsayma

Docs JSON yanıtını nesne sandım; `read-document` sözleşmesi metin döndürüyordu. Yeni pull'un boş binding şablonunu da hazır backend bağlantısı saydım. İki doğrulama varsayımı sözleşmeye göre düzeltildi: metin yanıtı denetlendi, boş şablon ayrıca korunup sahibinin gerçek bindings'iyle kaynak/bağlantı kontrolleri ayrıldı. Ürün kaynağı değişmedi; [ilk HTTP](../artifacts/20261021-source-architecture/direct-independence/normal-runtime-http-attempt-1.json) ve [ilk pull](../artifacts/20261021-source-architecture/direct-independence/production-pulls-attempt-1.json) başarısız kayıtları saklandı. Yardımcıyı yazmadan önce dönüş tipini ve üretilen dosyanın rolünü oku.

Sürüm geçişinin ilk API yardımcısı dosya alanlarını sözleşmeye aykırı gönderdi; istek `400` ile kayıt başlamadan reddedildi. Alanlar düzeltilip ayrı deneme yapıldı; [başarısız ilk kayıt](../artifacts/20261021-development-versioning/project-migration-attempt-1/project-version-migration.json) mutasyon veya başarılı Save diye gösterilmez.

## 2026-10-21 — Veriyi kaynak sahibinden ayırma

Kurucu App'i kendi reposu ve backend'iyle birlikte konumlandırmışken kalıcı hesap/proje verisini repo kökünde ortak `storage/` içine taşıdım. Derleme çıktısından çıkarmak yetmedi; App'in kendi verisini başka kaynak alanına sızdırarak asıl sahiplik kararını ihlal ettim. App, registry ve CLI teslimi kendi sahiplerinin storage alanını ve ayrı yapılandırma kökünü kullanır; sırlar sahibinin `.private/` dizinindedir, sabitlenmiş SDK'ya yazılmaz. Testlerin geçmesi bu mimari kararı değiştirmez veya yanlış klasörlemeyi onaylamaz. Fiziksel taşıma tamamlanmadan olmuş gibi belge yazma. Kaynak: [düzeltilmiş sahiplik kararı](decisions/source-and-knowledge-architecture.md#kalıcı-veri-sınırı).

## 2026-10-21 — Yeniden denemeden önce önceki koşunun sonucunu oku

Asenkron authoring derlemesi bekliyor sanılarak aynı işlem yeniden çalıştırıldı. İlk koşu Save/Publish ile tamamlanmıştı; ikinci koşu yayımlanan manifest sürümü değiştiği için düzenleme başlamadan reddedildi. Başarılı ilk koşunun stdout logu aynı dosya adına yönlendirilerek yanlışlıkla değiştirildi; tool çıkışı, gerçek Save snapshot'ı ve yayın/pull kayıtları korundu. Önce önceki işlemin tamamlanma durumunu ve logunu oku. Her denemeye ayrı log adı ver; bitmiş veri işlemini gözlem yapmadan tekrarlama. [Gerçek sonuç ve log sınırı](../artifacts/20261021-source-architecture/export-url-real-save-publish.json) ayrı kaydedildi.

## 2026-10-21 — Yeni fixture'ı derlemeden önce dil denetiminden geçir

App'e bağımlı mimari ölçümler genel fixture'a ayrılırken kaynak normal `desen check` ile doğrulanmadan pahalı test derlemesi başlatıldı. Yasak template adı `handle` dört ölçümü hataya düşürdü; ad `grip` yapıldı. Fixture değişince önce dil/checker doğrulaması yap. Geçersiz kaynak yüzünden ölçüm veya cache assertion'ını gevşetme; eksilen geometri readout kapsamını genel fixture'da koru. Kaynak: 21 Ekim test sahipliği aktarımı ve metrics fixture düzeltmesi.

## 2026-10-21 — Dizin dışlamasını konumuna bağla

Belge tarayıcısında ilk geçişteki eski kök `storage/` alanını dışlamak için her derinlikte aynı adlı klasörü atladım; `tools/storage/README.md` de taranmıyordu. Yeni rehber sayıya eklenmeyince fark edildi. Veri/cache sahipliğini tam konumla ayır; aynı adın farklı kaynak alanındaki anlamını varsayma. Tarama düzeltildi, storage aracının rehberi normal link denetimine girdi.

## 2026-10-21 — Taşıma önkoşulunu ayrı çağrıyla doğrula

**Hata.** Servis durdurma kontrolü “still listens” ile başarısız oldu; aynı shell komutunda `set -e` olmadığı için sonraki satırdaki storage taşıması yine ilerledi. Eski PID'ye güvenildi; gerçek yerel supervisor farklıydı. Sonradan gerçek supervisor durduruldu. Dört hedefin ve yedeğin dosyaları taşıma makbuzuyla eşit, eski kökler yok ve bekleyen transaction bulunmadığı doğrulandı; tam revision/object/source anlam denetimi de 14 store, 1935 revision ve 55375 object referansında tamamlandı.

**Kural.** Veri taşıma önkoşulu ve mutation ayrı araç çağrıları olsun; gerçek dönüş kodu ve dinleyici/süreç durumu doğrulanmadan sonraki adım başlamasın. Eski PID'yi aktif süreç sayma. Tutarlı byte yedeği, dosya/hash manifesti ve aktarım makbuzu veri hareketinden önce zorunludur. Kaynak: 21 Ekim storage aktarımı ve root doğrulama makbuzları.

## 2026-10-21 — Manifest anahtarını tam adıyla düzenle

**Hata.** `version.workspace` için metin değiştirme `rust-version.workspace` alt dizisini de eşledi; App manifestinin MSRV alanına paket sürümü `0.1.0` yazıldı. Derlemeden önce kaynak okumada yakalanıp gerçek Rust alt sürümüyle düzeltildi.

**Kural.** Manifest değişikliğini anahtar/değer olarak veya tam satır sınırıyla yap; benzer anahtar alt dizilerini küresel değiştirme. Çıkan manifesti Cargo metadata ile doğrula. Kaynak: 21 Ekim uygulama manifestlerini bağımsızlaştırma.

## 2026-10-21 — Tasarımcı kaydı ile geliştirici tüketicisini ayır

**Hata.** App'in tasarımı eski `app/project/`, backend'i eski `services/app/` ve siteler ayrı köklerde büyüdü. İlk yeniden düzenleme önerisinde `project/` ile tüketici paketin farkı ve `deploy/` sorumluluğu açık anlatılmadı. README/spec özetleri de güncel Page/template kuralını ve son kayıt/yayın kapsamını tekrar ederken eski ifadeler taşıdı.

**Kural.** Önce ürün sahipliğini ve yaşam döngüsünü yaz: backend storage'ındaki düzenlenebilir proje → gerçek Save/Publish → geliştirici reposundaki normal pull. Uygulama kendi backend/test/belgesini yanında taşır; genel motor yalnız genel sözleşmeleri bilir. Bir özet ikinci yetkili kurala dönüşmez; spec, uygulanan kapsam, plan ve tarihçe ayrı işaretlenir. Kaynak: kurucunun 21 Ekim repo/Obsidian/storage kararları ve [sahiplik kararı](decisions/source-and-knowledge-architecture.md).

## 2026-10-21 — Test koordinatını ölçüldüğü viewport ile bağla

Root normal giriş ekranından ölçülen iki alan noktasını klavye açıldıktan sonra da kullandırdı. Gerçek tanılama ilk paste’in geçtiğini, klavyenin viewport’u874×402’den874×222’ye indirdiğini ve OTHERy250.3333 dokunuşunun odağı kapattığını gösterdi. Tek “paste dropped” satırından hangi test aşamasının çalıştığı da çıkarılamaz. İlk focus konumunu ve düzenleme konumlarını ayrı, gerçek settled alan sınırları ve viewport ile doğrula; menüde aynı noktaların yeniden kullanımını da tara. App’in ortalamasını varsayan sabit fark ekleme; test hatası için ürünün ticket korumasını değiştirme. Yarışın Down/Up→LATE sırası, assertion ve süreleri aynı kalmalı. Kaynak: M480/M488 ham logları ve `supervisor-M488-paste-diagnostic-cause.json`.

Devam eden ölçüm, parola klavyesinde874×178 üçüncü viewport’u da gösterdi. “Klavye açık” tek ölçü demek değildir; alanı yeniden odaklamak yeni klavye yerleşimi başlatabilir. Uzun basmadan önce hedef oturum ve gerçek klavye yerleşimi hazır olmalı. Hazırlık tap’inin seçimi önceden genişletmesi regresyonu gizlemesin: asıl hold öncesi collapsed seçim Core’dan doğrulansın. Kaynak: M498–M501 ham kayıtları.

## 2026-10-21 — Ortak Cargo alanında kaynağın tazeliğini varsayma

Root C2 ve X çalışma ağaçlarını aynı Cargo alanında seri derletti, fakat farklı kaynakların ortak paket parmak izleri ve eski mtimeları yüzünden C2 rlib’leri X build’inde fresh sayıldı. Clippy ayrı metadata profiliyle geçti; çalıştırılabilir derleme kaynakta bulunan token alanlarını göremedi. Aynı hedef alanını kullanırken önceki ağacın daha yeni çıktısını kaynak hash’iyle eşleştir; uyuşmazlıkta kaynağı/API’yi değiştirmek yerine yalnız ilgili paket/hedef/profilin yeniden üretilebilir çıktısını standart Cargo komutuyla geçersiz kıl. Bütün target’ı silme veya yeni cache kopyası açma; kanıt paketlerini dışarıda koru. Başlatma komutunda ayrıca zsh’nin komut dizesini ayrı argümanlara bölmediğini gözden kaçırdım; ortamı komut dizesinde taşımak yerine gerçek `env` argümanları kullan. Kaynak: M473–M475, X2/X3 ham logları ve gerçek sim dev fingerprint’leri.

## 2026-10-21 — Test kaynağının Git kökenini çalışma dizininden doğrula

Root, C2 regresyonunu görev klasöründeki düz kaynak kopyasında çalıştırmayı önerdi. Test sarmalayıcısı kimliği Git'ten aldığı için bu kopya üstteki Main deposunun HEAD'ini kaydedecekti. Koşudan önce fark edildi; C2 commitinden temiz, ayrı bir Git worktree hazırlandı. Kanıt üretmeden önce `git --show-toplevel`, HEAD, tree ve yalnız test değişikliğini doğrula; alt klasördeki `git apply --check` başarısını kaynak kökeni kanıtı sayma. Kaynak: M456–M457 ve `ios-smoke-accept.sh`.

## 2026-10-21 — Dokunma sayacına hareket türü varsayma

Root, bir Down/Up artışını araç çağrısını görmeden hazırlık tap’i saydı; ardından olmayan ikinci artışı hold kabulü için şart koştu. Ham sayaç hareket türünü veya araçtaki çağrı sırasını tek başına kanıtlamaz. Ekran, gerçek kontrol çağrısı ve olay aralığı birlikte bağlanmalı; kanıtlanmamış hazırlık dokunuşu varsayımı geri çekilmeli. Kaynak: M437–M442 ve `supervisor-M442-ui-mapping-correction.json`. İlk ayrı menü kaybolması bulgusu bu düzeltmeyle kapanmaz.

## 2026-10-21 — Geçmiş tam UI grubunu gerekçesiz tekrar koşma

Root, tam kapıda ürün profilinde zaten çalışan14 App script testini ayrı zincire debug olarak yeniden ekledi. Yeni kaynak değişikliği veya hata yokken ikinci PageReview aynı uzun kabulü tekrarladı. `docs/tests.md` ve `scripts/check.sh` tam UI gezisini ürün profilinde, Core kapsamını ayrıca debug'da tanımlar. Gerekli ayrı App web ve gerçek macOS pencere kontrolünü koru; yinelenen koşuyu yeni kapsam diye sunma. Durdurulan tekrarın gerçek kısmi sonucu ve çıkışı saklanmalı, geçmiş release14/14 makbuzu profil ve kaynak piniyle ayrı bağlanmalı; test/assertion/ignore değişmemeli. Kaynak: M428 ve bağımsız gereklilik incelemesi.

Kaynak sınırı çalışmasında aynı hata bağımsız App `debug --all-targets` koşusunda tekrarlandı: geniş review yaklaşık 35 dakika gereksiz yinelendi. Ek debug turu 13/14 ve `interrupted` sonucu korunarak durduruldu; kök kapının asıl release UI kapsamı kesilmedi. Bağımsız kanıt, tam web grubunun 143 testi, PNG üreten yollar ve gerçek demo akışı üzerinden doğrulanıyor; yarım tekrar başarılı tam koşu sayılmıyor.

1 Kasım’da bilinen kalan üreticiler dururken optimizasyonsuz Core’un tamamını erken başlatarak aynı sıralama hatasını yaptım. Derleme bittikten sonra yalnız kendi tanı test child’ı kimlik/hash/argv ve log tanıtıcısıyla doğrulanıp durduruldu; exit−2 ve kısmi log korunur. Aynı sabit programla77 dar kontrol çalıştırıldı. Optimizasyonsuz profil dar davranış tanısı içindir; geniş tam koşu son normal kaynak kapısına bırakılır. Test/assertion/bütçe azaltılmaz; kesilen koşu PASS veya davranış RED’i sayılmaz. [Makbuz](../artifacts/claude-agent-token-handoff/codex-takeover/sdk053/completion-audit-20261101/Core10-full-diagnostic-deferral1/preflight.json).

Core13’te geniş üç-modlu oracle da kalan üreticilerden önce optimizasyonsuz profilde başlatıldı. Yalnız kendi test child’ı doğrulanıp ertelendi; child exit kodu ayrıca kaydedilmediği için uydurulmaz. Dar kontroller tamamlandı, geniş matris son normal kapıda zorunlu kaldı. Ayrıca pahalı derlemeden önce canonical fixture CLI kontrolünü yap: gereksiz default `key` D3304 uyarısı, amaçlanan davranış RED’i değildir.

## 2026-10-21 — Ortak mesaj değişikliğinde platform testlerini de tara

Root token değişikliğinin ana tüketicilerini kontrol etti, fakat macOS exact selector listesi ile feature üzerinden eklenen iOS teardown çağrısını ilk taramada kaçırdı. Tam kapıdan önce yalnız ürün çağrılarını değil platformun test/include kaynaklarını ve güncel wire belgelerini de aynı sözleşmeye göre tara. Eksik assertion veya çağrıyı kaldırma; gerçek yeni selector/argümanla hizala. Kaynak: M417–M418 bağımsız taraması, `platform/tests.rs::view_methods_match_appkit` ve `apps/desen-app/tests/acceptance/native/ios_smoke.rs::menu_teardown`.

## 2026-10-21 — Değişmeyen oturum için yeni mesaj bekleme

Root, aynı toplu işte A→B→A sonrasında seçimi yeni bir TextInput request’inden okumayı kabul etti. Gerçek koşuda24test geçti, bu beklenti başarısız oldu: son A oturumu öncekiyle aynıysa motor gereksiz Update üretmez. Davranış regresyonu gerçek input.selection readout’undan ölçülmeli; mesaj gelmesini zorlamak için ürün davranışı değiştirilmemeli veya assertion atlanmamalı. Düzeltilen ölçüm de tabanda yanlış tam seçimi yakalamalı.

## 2026-10-21 — Menü komutunu oturum ömründen ayrı değerlendirme

**Hata.** Aynı batch’te readonly açılınca eski menü tokenıyla yeniden seçim/callout bekleyen testi yönlendirdim. Mevcut `TextInput::set_config` bu geçişte Leave commit üretip düzenleme oturumunu bitiriyor; `sync_editing` oturum revizyonunu artırıyor. Tokenın oturum bağı gözden kaçtı.

**Kural.** Yeni komut beklentisini güncel alan bayraklarıyla birlikte odak ve oturum ömrüne göre kur. Eski tokenı geçerli yapmak için epoch korumasını gevşetme. Baştan readonly alan ve sonradan biten oturum farklı test koşullarıdır. Kaynak: M407, `interaction/text_edit.rs::set_config` ve `engine/input.rs::sync_editing`.

## 2026-10-21 — İzin kısayolunun kapsamını varsayma

**Hata.** CUA izin kartlarında Command–Return kısayolunu tek seferlik izin saydım. Sonraki gözlemde Claude modu `Accept edits` olmuştu; tam geçiş anı ölçülmedi. Modu hemen `Manual` yaptım ve doğruladım.

**Kural.** Kartın kısayolundan izin kapsamı çıkarma; açık `Allow once` seçeneğini kullan, ardından modu doğrula. Genel düzenleme/Auto/Bypass izni verme. Kaynak: M395 CUA izin kartları ve düzeltici Manual gözlemi.

## 2026-10-20 — Ajanın ürettiği disk yükünü kullanıcıya devretme

**Hata.** Kendi çalışma alanları ve Xcode cihaz sembol önbellekleri ölçülmeden kullanıcıdan kişisel dosyalarını silerek yer açmasını istedim. İki dar temizlik adımında22GB ajan/geliştirme önbelleği bulundu.

**Kural.** Önce kendi geçici/cache alanlarını, aktif süreçleri ve gerçek disk kullanımını ölç; gerekli kaynak, kayıt ve kanıtları koruyarak temizliği üstlen. İş bitince araçları ve regenerable build cache’lerini açık/birikmiş bırakma. Kaynak: kurucunun20Ekim disk uyarısı ve M374 gerçek temizlik makbuzları.

## 2026-10-20 — Kaynak koruması yalnız bildirim vermemeli

**Hata.** İzole normal build başlarken disk alanına baktım; 8 GB RAM'li makinede swap baskısını yeterince hesaba katmadım. Alan 1 GB'ın altına düşünce gözlem yalnız bildirdi; 350 MB'a kadar build sürdü ve UI denetimi geçici olarak çalışmadı.

**Kural.** Ağır build öncesi disk, RAM/swap ve diğer compiler süreçlerini birlikte ölç. Tehlikeli alan sınırında yalnız kendi build'ini doğrudan durduran koruma kullan; geç uyarı için insan veya ajan yanıtını bekleme. Test ve ürün ayarlarını gevşetme. Kaynak: M363–M366 ham build, disk ve kesinti kayıtları.

## 2026-10-20 — İnsan devri, yanıt gözleminin sürekliliğini kanıtlamaz

**Hata.** Gerçek gövde önkontrolü geçince gözlemin insanın tıklamasına kadar turlar arasında süreceğini varsaydım. Yayın gerçekleşti; sonraki okumada tampon kesilmişti ve ham yanıt yoktu. Kesilmenin tam nedeni kanıtlanmadı.

**Kural.** Geri alınamayan eylemde gözlem ve insan tıklaması aynı kesintisiz gözlem aralığında tutulmalı veya süreklilik ayrıca doğrulanmalı. Eksik makbuz için yayın tekrarlanmaz. Kaynak: M358 önkontrolü ve M361 gerçek gözlem kaydı.

## 2026-10-20 — Yayın sonrası kayıt davranışını autosave ile birlikte oku

**Hata.** Yayın onay notuna hesabın r1'de kalacağını yazdım; yayın yanıtının belge sürümünü değiştirerek genel autosave'i tetikleyebildiğini atladım. Gerçek ekranda r2 ve Saved göründü; elle Save yapılmadı.

**Kural.** Elle Save yapılmaması, kaydın veya kalıcı geçmişin oluşmadığını kanıtlamaz. Böyle bir iddiadan önce bütün authored akıştaki otomatik kaydı ve gerçek kalıcı revizyonları doğrula; doğrulamadıysan yalnız elle Save yapılmadığını söyle. Kaynak olası mekanizmayı açıklar; ölçülmeyen revizyon gövdesi veya nedensellik için kesinlik iddiası kurma. Kaynak: C2 playground.dsn 100–124, 284–304, 325–331; M361 bağımsız inceleme.

## 2026-10-20 — Sözdizimi kontrolü isim çakışmasını yakalamaz

**Hata.** R2 preflight’ta `meta(path)` fonksiyonu daha sonra aynı isimli metadata sözlüğüyle ezildi. Üç statik inceleme ve AST ayrıştırması bunu kaçırdı; giriş dosyaları yazıldıktan sonra `TypeError` verdi. Asıl R2 başlamadı.

**Kural.** Çalıştırma betiklerinde modül düzeyindeki fonksiyon adlarını veri atamalarıyla paylaşma; AST sözdizimi kontrolüne ad bağlama çakışmasını da kat. Kısmi durumu ölçmeden başarısız denemeyi tekrar etme. Kaynak: M339 gerçek preflight stderr ve M340.

## 2026-10-20 — Denetimi somut teslim adımları etrafında tut

**Hata.** Yayın denetimini çok sayıda küçük yönerge ve kayıt adımına böldüm; hazırlık, gerçek teslim ilerlemesinden daha görünür oldu.

**Kural.** Geçmiş başarılı kapıları yeni gerekçe olmadan tekrarlama. Aktif adımın somut paketini bitir, eksik gerçek korumaları kapat ve tek final incelemeyle ilerle. Testleri veya kabul şartlarını azaltma. Kaynak: kurucunun 20 Ekim süre sorusu ve M337.

Kaynak sınırı işinde kurucunun ilerleyen çalışmayı yönlendiren sorusuna yanıt verirken turu bitirip asıl işi bıraktım. Durum veya açıklama sorusunu kısa ara yanıtla karşıla; kullanıcı açıkça durdurmadıkça yetkilendirilmiş işi sürdür. Soruyu cevaplamak teslimin tamamlanması değildir.

## 2026-10-20 — Geri alınamayan adımdan önce kanıtın gövdesini de doğrula

**Hata.** Tek Publish yanıtını yakalama yolunu yalnız Network response olayının görünmesiyle hazır saydım. Gerçek 201 yanıtı ve yayın başarıyla görüldü; fakat tamamlanmış istek abort ile kapanınca CDP gövdeyi vermedi. Sonradan gereken `outputs` alanı eksik kaldı.

**Kural.** Geri alınamayan adım öncesinde aynı taşıma akışında gövdenin saklanıp dar alanlarla okunabildiğini doğrula; yalnız durum kodu yetmez. Eksik kanıtı ikinci yazma işlemiyle üretme veya koddan varsayarak gerçek makbuz diye sunma. Başarılı yayını, eksik makbuz kanıtından ayrı kaydet. Kaynak: M330 gerçek olay ve public N kontrolü.

## 2026-10-20 — Klasör seçiminin gerçek yol dönüşümünü doğrula

**Hata.** N yayın handoff’unda dış proje klasörünü seçilecek kök olarak kabul ettim. Canlı eski App dosyaları doğrudan parse ederken web runtime yalnız seçilen klasör adını çıkarıyor; paket yolları `desen.package/` önekiyle kaldı ve import durdu.

**Kural.** Dosya seçicinin gerçek göreli yol dönüşümünü çalışan UI’ın parse sözleşmesiyle birlikte oku. Bu akışta iç `desen.package` klasörü seçilir. İlk başarısız kanıt ve frozen handoff korunur; prosedür ayrı kayıtta düzeltilir. Kaynak: M327 hata kaydı ve M328 prosedür düzeltmesi.

## 2026-10-20 — Denetim betiğinde gerçek kayıt biçimini kullan

**Hata.** Bağımsız denetimde dış komut çıktısını tek JSON, preflight config değerini düz hash ve paket kimliğini dosyanın ilk satırı sandım. Gerçek kayıtta JSON sonrası çıkış satırı, config nesnesi ve `desen 1` başlığı vardı; doğru sonuçlara yanlış başarısızlık yazdım.

**Kural.** Önce dar ham örneği ve üreticinin biçimini oku; sonra gerçek alanı, türü ve değeri karşılaştır. Denetim beklentisi hatasını ürün hatasından ayır; ilk notu koru, düzeltmenin nedenini ve ham verinin değişmediğini son makbuzda yaz. M372’de de profilin geniş keychain grubunu somut bundle kimliğine daraltan sözleşmeyi atladım ve Mach-O platformunu metin IOS bekledim; gerçek değer2 idi. Ürün değişmeden denetim düzeltildi. Kaynaklar: M323, M325 ve M372 ilk/son root denetim makbuzları; bundle/preflight.rs daraltma kuralı.

## 2026-10-20 — Uyumluluk testinde iki sürümün gerçek API sözleşmesini oku

**Hata.** Test sürücüsünde düz hedef yanıtını `targets` zarfı içinde bekledim; boş kaydedilen iki değerin eşitliği hedeflerin korunduğu izlenimini verdi. Eski registry'den de yalnız yeni sürümde bulunan ayrı arşiv yolunu istedim; 422 yanıtı gerçek arşiv okunabilirliğini ölçmedi.

**Kural.** Yanıt biçimi çalıştırılan sürümün sözleşmesinden doğrulanır. Başarılı HTTP yanıtı, gerçek değer, tür ve anahtarlar birlikte karşılaştırılır; iki eksik değer kanıt sayılmaz. Eski ve yeni taşıma yolları açıkça ayrılır; gerçek arşiv baytları metadata hash'iyle doğrulanır. Kaynak referansı binary kökenini kanıtlamıyorsa bu sınır yazılır; başarısız kayıt korunur.

## 2026-10-20 — Public URL ile yerel bağlantı adresini ayır

**Hata.** Sentetik uyumluluk sürücüsünde HTTP loopback adresini yalnız HTTPS kabul eden `--public-url` seçeneğine verdim. Registry veri testleri başlamadan çıkış 2 ile durdu.

**Kural.** Public adres yapılandırması yerel taşıma adresi değildir. Yerel test, registry'nin var olan gerçek dinleme adresi varsayılanını kullanır; HTTPS denetimi gevşetilmez, uydurma bir public adres verilmez. Yardımcı betik argümanları da çalıştırılan sürümün sözleşmesine göre doğrulanır; başarısız ilk koşu korunur.

## 2026-10-19 — Shell kontrolü çağıranın durumunu değiştirmemeli

**Hata.** `free_port` içindeki `for port` değişkenini yerel sandım. POSIX shell işlevi çağıranın `port` değerini 8084 yaptı; aday için ayrılan 18180–18182 yerine mevcut Docs yanıtı okundu. Host düzeltmesi tek başına sorunu çözmedi.

**Kural.** Yalnız doğrulama yapan shell işlevi çağıranın değişkenlerine dokunmaz; subshell ile yalıtılır. İsteği ve süreci başlatmadan önce gerçek test portu açıkça denetlenir ve makbuza yazılır. Başarısız kayıtlar korunur; ürün kodu veya kabul beklentisi gevşetilmez.

## 2026-10-19 — Loopback kontrolünde yapılandırılmış Host'u koru

**Hata.** Public origin ile açılan çalıştırıcıyı loopback URL'sine otomatik `Host: 127.0.0.1:port` yollayarak yokladım. Doğru çalışan Host kontrolü 403 verdi; aday hazırlığı durdu.

**Kural.** Bağlanılan adres ile yapılandırılmış HTTP otoritesi ayrıdır. Yerel kontrolde gerçek origin'den türetilen Host gönderilir; origin denetimi gevşetilmez. Başarısız hazırlığın kayıtları korunur, aynı sonuç başarı diye yeniden yazılmaz.

## 2026-10-19 — Tam test komutunun yardımcı araçlarını da doğrula

**Hata.** Yalıtılmış Rust ortamında `cargo` ve `rustc` çalışmasını yeterli saydım. Toolchain içinde `rustdoc` kopyalanmış olsa da temiz PATH'te çağrı yolu yoktu; 174 testten sonra belge testleri başlamadan komut durdu.

**Kural.** Önkontrol, tam test komutunun çağırdığı yardımcı araçların aynı temiz ortamda bulunup çalıştığını da doğrular. Bir dosyanın kopyada bulunması çağrılabildiğini kanıtlamaz. Eksik çağrı yolu mevcut araca bağlanır; belge testleri atlanmaz, başarısız koşunun kayıtları korunur.

## 2026-10-19 — Yalıtımı ölçerken işin gerektirdiği erişimi de ölç

**Hata.** Yeni derleme hesabının özel verilere erişemediğini doğruladım; üst dizin zincirinin kendi HOME'una ve onaylı kaynaklara geçiş verdiğini önceden ölçmedim. Hesap kurulsa da ilk derleme önkontrolü bu nedenle durdu.

**Kural.** Bir yalıtılmış hesabı hazırlamadan önce hem yasak erişim hem gerekli okuma/geçiş zinciri denetlenir. İşini yapamayan hesap hazır ortam sayılmaz. Mevcut izinleri genişletmek önceki onayın dışındaysa izinler sessizce değiştirilmez; en dar değişiklik somut olarak sunulur.

## 2026-10-19 — Seçenek adını görmek, argümanını doğrulamaz

**Hata.** Yeni derleme hesabının kurulumunda `useradd --key CREATE_MAIL_SPOOL=no` argümanını, `--help` içinde `--key` bulunduğu için uygun saydım. Sunucu anahtarı reddetti; kurulum durdu.

**Kural.** Bir seçeneğin varlığı değerinin geçerli olduğunu kanıtlamaz. Mutasyondan önce kurulu aracın kendi belgesindeki anlam ve desteklenen değerler doğrulanır. Başarısız komutun kısmi durumu ölçülmeden yeniden denenmez; statik inceleme gerçek uygulama sonucu sayılmaz.

## 2026-10-19 — Yönetim mesajını göndermeden önce metnini doğrula

**Hata.** Claude'a hazırladığım yönlendirmeyi yapıştırıp giriş alanını tekrar okumadan gönderdim. Karşıya ilgisiz bir metin ulaştı; yapıştırma çağrısının tamamlanması doğru metnin gönderildiğini kanıtlamıyordu. Farkın nedeni doğrulanmadı.

**Kural.** Düzenlenebilir giriş alanına metni doğrudan yazabiliyorsam bunu kullanırım. Göndermeden hemen önce alanın tam metnini hazırladığım mesajla karşılaştırırım; eşit değilse göndermem. Gönderimden sonra doğru oturumda aynı mesajın alındığını da kontrol ederim.

## 2026-10-19 — Platformun ömrünü kapanışın kabul şartı sanma

**Hata.** iOS menü teardown testinde, menü göstermiş her görünümün 5 saniyede serbest kalmasını kabul şartı saydık ve onu geçirmek için birçok teşhis koşusu yaptık. 09 §5.10 madde 4 bunu istemez. Düz UIKit de son menüyü gösteren görünümü bir sonraki menüye kadar tutuyordu.

**Kural.** Kabul şartı normatif metinden ve shell'in sahip olduğu kaynaklardan çıkarılır. Kapanış, test görünümü hâlâ tutarken sınanır: model bitmiş, link boş, köprü ve interaction çıkmış, odak bırakılmış olmalı; eski eylem hiçbir yere ulaşmamalı; HTTP, sürüm sorgusu ve metin oturumu kapanmış olmalı. Platformun görünümü ne zaman bıraktığı ayrıca yazılır, şart sayılmaz. Gözlemle doğrulanmayan bir şart koyduğumu fark edince önce normu okurum.

## 2026-10-19 — Gizli alanın değerini hash'lemek onu gizlemez

**Hata.** iOS gözlem satırına açık metin oturumunun kod noktası sayısını, seçimini ve değerin tuzsuz sha256 önekini ekledim. Bunu parola alanı için ayırmadım. Gözlem açıkken parola alanında uzunluk ve kısa bir değerin kolayca çözülebilen hash'i loglanabilirdi.

**Kural.** Gizli (`secure`) bir oturumda hiçbir şey okunmaz ya da hesaplanmaz; gözlem `none` yazar. Hash, uzunluk ve seçim de değerden sızan bilgidir. Gözlem kapalıyken bu alanlar hesaplanmaz. Testler yalnız zararsız fixture metniyle yapılır; gerçek kimlik bilgisiyle test yapılmaz.

## 2026-10-18 — iOS dağıtım kuralından bütün tasarım güncellemelerine yasak çıkarma

**Hata.** App Review §2.5.2'den hareketle ilk native iOS dağıtımında güncellemeleri bütünüyle mağazadan yapmayı önerdim. Bu, Desen'in normatif kaynak yayını ve sonraki açılışta yükleme modelini gereksiz daralttı; yorumlanan kod indirilmesine koşullu izin veren güncel Apple sözleşmesi §3.3.1(B)'yi kontrol etmedim.

**Kural.** Platformun teknik olanaklarını, sözleşme koşullarını ve somut inceleme sonucunu ayrı söyleyeceğim. [Desen §7.4](language/09-engine-publish-security.md) korunur; native motor/shell değişikliği ile uyumlu paket yayını ayrılır. [Apple sözleşmesi](https://developer.apple.com/support/terms/apple-developer-program-license-agreement/) ve inceleme kuralları birlikte değerlendirilir. Her arayüz güncellemesi yasak veya her Desen paketi serbest denmez; henüz denenmemiş iOS akışına kabul garantisi verilmez.

## 2026-10-18 — Caret geometrisini caret boyamasıyla karıştırma

**Hata.** Aralık seçiminin hareket eden ucunda caret geometrisi gerekli olduğu için siyah caret'i de boyamaya devam ettim. Kurucu tutamaç sürüklemesinde bu çizgiyi gördü.

**Kural.** Aralık varken caret geometrisi uç ve oturum hesaplarına hizmet eder; boyama izni vermez. Ortak çekirdek yalnız seçim tek konumken dikey caret boyar. Seçim rengi, iki tutamaç ve tek caret'e geri dönüş ayrı doğrulanır.

## 2026-10-18 — Aynı piksele dokunan test parmak toleransını kanıtlamaz

**Hata.** Çift ve üç dokunuşu otomatik testte hep aynı noktaya gönderdim. Sayımın 10 device px sınırı, yoğunluğu 3 olan telefonda ayrı dokunuşlar arasında yalnız 3,33 viewport px bırakıyordu. Dikey caret yakınındaki aynı küçük hareket de sürükleme claim'ine dönüşebiliyordu. Kurucu telefonda çift dokunuşun kararsız, üçünün etkisiz olduğunu bildirdi.

**Kural.** Ardışık dokunuşların konum toleransını, tek temasın sürükleme eşiğinden ayrı sınayacağım. Farklı temas kimlikleri, yoğunluklar, kaymış basışlar ve temas içi küçük hareketler testte bulunmalı. Motor regresyonu, yeni telefon sonucunun yerine geçmez.

## 2026-10-18 — Seçim yardımcılarını normal içerik sırasına gömme

**Hata.** Seçim dairelerini metinle birlikte boyadım. Üst Thing'in daha sonra çizilen border'ı dairelerin üzerinden geçti; motorun seçim kontrolleri bu görsel kusuru kapatmadı.

**Kural.** Kurucunun onayladığı iki seçim dairesi normal tasarımın üstündeki ortak etkileşim katmanında çizilir. Metin, seçim rengi ve dikey caret normal sırasında kalır. Gerçek owner/ancestor clip ve efekt zinciri ile sahne layer önceliği korunur; ayrı yardımcı katmanın tek bir opacity grubuyla aynı sonucu verdiği söylenmez. Görüntü ve isabet aynı kurala dayanır; border, kırpma ve üst layer ayrıca sınanır. Önceki cihazın genel başarı yanıtı sonraki UI değişikliğinin kabulü değildir.

## 2026-10-18 — Tutamaç alanını büyütürken metin dokunuşunu koru

**Hata.** Büyüyen parmak hedefi, caret satırındaki olağan dokunuşu tutamaç sürüklemesi sanıyordu. Mevcut klavye etkinleştirme testi bunu yakaladı.

**Kural.** Görünür daire tutulabilir kalır; yalnız genişletilmiş alan gerçek metin satırına gelirse normal dokunuşa öncelik verir. Karar aynı boyanmış origin, scroll ve dönüşümden alınır; boş satırlar da metin satırıdır. Sonraki dikey caret kararı da olağan tap'i korur: press yalnız aday kurar, SLOP aşılınca sürükleme claim edilir; tek caret için mavi daire çizilmez.

## 2026-10-18 — Metin kaydırmasını isabetten önce sınırla

**Hata.** Autoscroll, kısa metnin sol kenarında geçici olarak negatif offset üretiyordu. İsabet bu geçersiz offset ile yapılıyor, sınırlandırma sonra geliyordu; yakındaki seçim ucu yanlış karaktere sıçrıyordu. Yeni daraltma ve uç geçişi testi bunu ortaya çıkardı.

**Kural.** Metin geometrisi oluşturulurken offset gerçek içerik sınırlarına alınır. Sıfır offset zaten geçerlidir; kaydırılmayan metnin bütün satırları her çizimde yeniden taranmaz. İsabet, caret ve çizim aynı geçerli geometriyi kullanır; testte metni kenardan uzaklaştırarak kusur gizlenmez.

## 2026-10-18 — Reddedilen native seçimi tamamlanmış sayma

**Hata.** Dar model/geometri testleri ve tek başarılı masaüstü hareketi, native seçim adayının telefonda kullanılabildiğini göstermedi. İlk dokunuş, tutamaç sürükleme ve seçim sunumu için tekrarlanan cihaz retlerine rağmen çalışma yeni adaylarla uzadı. V4 de fiziksel kabul almadı; kurucu native seçim çalışmasını iptal etti.

**Kural.** İnsan reddini test başarısıyla kapatma. İptal edilen adayın kaynak ve kanıtlarını koru; geçerli sözleşmeyi açıkça son seçilen tabana döndür. Native seçim denemesini geri alırken önceden çalışan OS klavyesi, IME ve edit menüsünü de kaldırma. Aşağıdaki native deney dersleri tarihsel bulgulardır; güncel ürün kararı [kurucu kaydındadır](founder-questions.md).

## 2026-10-18 — Native seçimin yalnız görünmesini sınamak yetmez

**Hata.** Tutamaç clipping'i giderilen adayda Core seçim rengini boyamaya devam ediyordu. C17 native aralık yönünü sıralıyor, salt seçim cevabı da native hit yetkisini kapatıp açıyordu. İlk async oturum mevcut klavye adaptörünü atlayıp yeni projection'ı doğrudan odaklıyordu. Kurucu çift seçim rengi, kararsız tutamaç ve ikinci dokunuşta açılan klavye bildirdi.

**Kural.** Sunum devri caret ve seçim boyamasını birlikte kapsamalı; model/geometri korunmalı. Kabul edilen native seçimin yönü ve eşdeğer DOM uçları gereksiz değiştirilmemeli. Seçim cevabı bir metin mutasyonu değildir. İlk touch, Core kararıyla hazırlanmış mevcut klavye hostunda kalmalı; projection ancak doğrulanmış kullanıcı hareketinde devralmalı. Core press veya uzun basma sırasında da oturum açabilir; yalnız bırakma sonrasını sınamak yetmez. Odak kaybından kalan temas yeni hareket izni üretemez. Tek başarılı masaüstü hareketi, ardışık native sürükleme veya ilk iOS dokunuşunun kabulü değildir.

## 2026-10-18 — Native metin hedefini gerçek tarayıcıda doğrula

**Hata.** Metin span'larını pointer hedefi dışında bırakıp yalnız boş üst kutuyu etkinleştirdim. DOM/model kontrolleri geçtiği halde gerçek Chromium çift tıklaması kelime seçmiyordu. Aynı sekmede geçici span hedeflemesi `beta` kelimesini seçti; bu karşılaştırma ürün düzeltmesi değildir.

**Kural.** Native hareket gerçek metne ulaşmalıdır. DOM hedef kutularını Core'un verdiği hit geometrisine karşı doğrula; taşan veya ölçülemeyen projection'a native yetki verme. Yardımcıları kesen yeni clip veya ikinci hedef kararı ekleme. Native yetki kapanınca alt span'ların pointer yetkisini de kaldır; üst kutunun `none` olması yetmez. Gerçek kelime seçimini ve telefon tutamaçlarını ayrıca doğrula.

## 2026-10-18 — Metin viewport'u native yardımcıların sınırı değildir

**Hata.** Core metnini content box içinde tutan otomatik clip'i native yardımcıların DOM atalarına da uyguladım. Telefonda seçim uçları satırda kesildi. Geometri sonradan hazır olduğunda düzenleme öğesini asenkron değiştiren yol da ilk dokunuş ve IME sürekliliğini korumuyordu.

**Kural.** Otomatik metin viewport'u ile gerçek sahne clipping'ini protokolde ayır. Native yardımcılar ilkinden taşabilir; gerçek sahne clipping'i ve hit kararı korunur. Geometri güncellemesi sürmekte olan düzenleme öğesini değiştiremez; geçiş güncel core oturumu ve gerçek kullanıcı hareketiyle doğrulanır. Model testi, fiziksel platform kabulünün yerini tutmaz.

## 2026-10-17 — Canvas çizimi platform metin yardımcılarını dışlamaz

**Hata.** Native metin düzenleme köprüsünü yeterince değerlendirmeden özel dokunmatik seçim tutamaçlarını çözüm seçtim. Anlatımda da `input` sözcüğünü hazır bir bileşen varmış gibi kullandım. Telefonda kelime seçilse de uçlar tutulup sürüklenemedi; core testleri platform kabulünü göstermedi.

**Kural.** Yapı taşı Thing, davranış ise yeteneklerinin bileşimidir. Core metin modelini korumak işletim sisteminin menü ve seçim yardımcılarını yeniden yazmayı gerektirmez. Platform köprüsü değerlendirilirken tasarımcının davranışı ve gerçek cihaz sınırları birlikte ele alınır. Canvas çizimi, gizli DOM klavye elemanı veya `TextInput` adlı bir iç model bu köprünün tamamlandığına kanıt değildir. Native seçim varsayılanı 18 Ekim'de iptal edildi.

## 2026-10-17 — Paket README’sine geçici yayın durumu yazma

**Hata.** 0.1.0-dev.16 arşivindeki README, paket hazırlanırken hâlâ 0.1.0-dev.14’ün yayında olduğunu ve cihaz kabulünün beklediğini söylüyordu. Arşiv onaylandıktan sonra yayın ve fiziksel kabul tamamlandı; npm sayfasında eski açıklama kaldı.

**Kural.** Paket README’si kalıcı yetenek ve kurulum bilgisini anlatsın; değişen yayın/kabul durumu makbuzda tutulsun. Kaynak README düzeltildi. Yayımlanmış 0.1.0-dev.16 arşivi, onaylı hash’iyle korunur; belge düzeltmesi sonraki pakete girer.

## 2026-10-17 — İnsan kontrolünün adresini doğrula

**Hata.** Ana `desen.app` adresindeki kapanma bildirimi, geçici adayın adresi doğrulanmadan yeni adaya atfedildi. Kullanıcı özel tanı adresini açınca aynı aday iki mobil tarayıcıda çalıştı; gözlem kodu olmayan sürümde de doğrulandı.

**Kural.** İnsan kontrolünü sürüme bağlamadan önce adresi veya görünür sürüm işaretini doğrula. Tanı gözlemcisinin zamanlama etkisini ayrıca ayır; son kabulü gözlem kodu olmayan dosyalarla yap.

## 2026-10-17 — Eski ve yeni kaynak kıyasının derleme çıktıları ayrılmalı

**Hata.** Aynı Cargo alanında eski ve yeni kaynak için oluşturulan test ikilileri aynı adı kullandı. Tam kapı eski davranışı çalıştırdı; bağımlılık dosyası eski kaynak yolunu, ikili hash'i de farklı çıktıyı gösterdi. Kaynak değişmemişti.

**Kural.** Farklı kaynak kıyaslarını ayrı derleme alanlarında tut. Sabit kanıt ikilisini, kaynak ve bağımlılık kaydını koru; tam kontrolde çalıştırılan çıktının gerçekten adaydan geldiğini doğrula. Eski çıktı ve fingerprint bu kez silinmeden kanıt alanına taşındı; yalnız aday testi yeniden derlenecek.

## 2026-10-17 — Odak almak, telefon klavyesinin açıldığını kanıtlamaz

**Hata.** Worker cevabından sonra gelen DOM odağını, gerçek iOS denemesi olmadan kesin ilk dokunuş kusuru gibi anlattık. Tahmin kullanan bir önerinin ödününü de başka yol kalmadığını göstermeden kurucu onayına sunduk.

**Kural.** Dokunmanın core'a ulaşması, DOM odağı ve yazılım klavyesinin görünmesi ayrı kanıtlardır. Chromium dokunma emülasyonu ile masaüstü yazı yazılması iOS klavyesini sınamaz. Önce gerçek platformda kusuru göster; ölçülmemiş sıklığa "nadir", incelenmemiş seçeneklere "imkânsız" deme. Safari web sayfasını native WKWebView uygulamasıyla karıştırma. Ağır tanı kaydı olay sırasını değiştirip kusuru gizleyebilir; son kabulü aynı ürün dosyaları ve gözlem kodu olmayan sayfayla yap.


## 2026-10-17 — Paylaşılan depoda `git stash` kullanılmaz

**Hata.** Dokunma testinin tabanda düştüğünü göstermek için kaynak değişikliklerini `git stash push` ile ayırmak istedim. zsh, dosya listesini tutan değişkeni bölmediği için stash boş kaldı. Ardından çalıştırdığım `git stash pop`, bütün worktree'lerin paylaştığı stash listesindeki başkasına ait bir kaydı ("zoom investigation tests preserved…") benim ağacıma uygulamaya çalıştı. Kayıt silinmedi; sızan iki dosyayı yalnız kendi ağacımda geri aldım.

**Kural.** Paylaşılan depoda geçici ayırma için stash kullanılmaz. Değişiklik bir yama dosyasına yazılır, boş olmadığı ve geri alındığı denetlenir (`git apply --check -R`), test sonrası aynı yama geri uygulanır ve diff hash'i karşılaştırılır. zsh'te dosya listeleri değişkene konmaz, komuta açıkça yazılır.

## 2026-10-16 — Bir uygulamanın skoru mimarinin kabul ölçüsü değildir

**Hata.** Aşama kazançlarını genel tasarımlarda ve farklı ölçeklerde yeterince doğrulamadan, Desen App'in editöre dönüş, seçim ve kayıt sürelerini ana başarı ölçüsü yaptım. Kurucu bu sürelerin mimarinin değil, Desen ile yapılmış bir uygulamanın kendi testine ait olduğunu sonra öğrendi. İş tek bir uygulamanın senaryosuna göre önceliklendi.

**Kural.** Mimari, tek bir uygulamadan bağımsız ve farklı biçimde yazılmış tasarımlarla, birden çok ölçekte ölçülür (`crates/desen-core/src/engine/tests/metrics.rs`). Bir uygulamanın süresi, ancak açıkça o uygulamanın kabulü olarak ve kurucunun kararıyla izlenir. Bir sayının neyi ölçtüğü, hedef yapılmadan önce kurucuya söylenir.

## 2026-10-16 — Test fixture'ı da geçerli bir Desen olmalı

**Hata.** Çizim anahtarı testinin fixture'larında iki dil kuralını çiğnedim:
- `existence.mounted` içinde `self` okudum. Spec 05 bunu yasaklar (D3004). Çok-ajanlı karşı-inceleme yakaladı.
- Kökleri ekran yapmadım. Manifestin `entry: home` girdisi bu yüzden D6106 verdi. Belge hep Error taşıdığı için takip reddedildi ve aday kendi testinde düştü. Sonuç sıfırdan açılışla eşit olduğu için oracle hatayı göstermedi. Codex buldu.

**Kural.** Yeni bir testin her fixture'ı gerçek checker'la sınanır; test de fixture'ın diagnostic vermediğini doğrular. Bir fixture yazılmadan önce kullandığı her satırın normatif kuralı okunur.

## 2026-10-16 — Anlık CPU değeri süren yük değildir

**Hata.** Bir sürecin `ps` ile alınan %CPU örneğini (%262) süren bir yük gibi raporladım. Codex toplam CPU süresine baktı: o süreç bir çekirdeğin ortalama ~%29'unu kullanıyordu.

**Kural.** Süren yük, toplam CPU süresinin geçen süreye oranıyla raporlanır. Anlık örnek yalnız anlık bir değer olarak yazılır.

## 2026-10-15 — Bir okumanın karşılaştırması, okunanı aynı kuralla bulmalı

**Hata.** Başka bir dosyanın kökünden okunanı yalnız dosya ve kök adıyla kaydettim. Yeniden kullanımda kökü ilk eşleşmeyle buldum; oysa model aynı adın son ekran kökünü kullanıyordu. Bir sayfada aynı adlı iki kök olunca, yeniden kullanılan denetim bütün denetimden farklı olabilirdi. Önceki tabanda bu durum dosya okumasıyla yakalanıyordu; hatayı benim değişikliğim getirdi. Çok-ajanlı karşı-inceleme buldu.

**Kural.** Bir okuma, yürüyüşün okuduğu şeyi tam olarak tanımlamalı. Tanımlayamıyorsa, örneğin iki kök aynı adı taşıyorsa, okuma eşleşmez ve yürüyüş yeniden yapılır. Yeni bir yeniden kullanma kuralı commit'ten önce karşı-incelemeden geçer.

## 2026-10-15 — Arka planda başlayan süreç Ctrl-C almaz

**Hata.** Mutasyon koşusunu `nohup … &` ile başlattım ve SIGINT ile durdurmak istedim. Arka plandaki süreç SIGINT'i yok saydı ve bir sonraki mutasyona geçti. SIGTERM ile kapattığımda ağaçta mutasyonlu bir dosya ve yetim bir cargo süreci kaldı. Dosyayı bilinen anchor'la geri aldım ve ağacın kaydedilen diff'le aynı olduğunu doğruladım.

**Kural.** Uzun koşan betiklerin, adımlar arasında denetlenen bir durma dosyası olur. Bir koşu yalnız o dosyayla durdurulur. Durduktan sonra ağaç kaydedilen diff'le karşılaştırılır.

## 2026-10-15 — Hayatta kalan mutasyon eşdeğerlik kanıtı değildir

**Hata.** Denetimde yürüyüşlerin yeniden kullanımında iki mutasyon hayatta kaldı. İkisini kod okumasına dayanarak "eşdeğer" diye raporladım:
- R8, dosya okumalarını kaydetmiyordu. Gerekçem, ad okumalarının da dosyayı denetlemesiydi; bu bütün okuma yolları için bir ispat değildi.
- R11, ortak `replay` yolunu değiştiriyordu. Hem yeniden kullanılan denetim hem verify'ın sıfırdan referansı o yoldan geçtiği için, ikisinin eşitliği değişikliği yakalayamazdı.

Bunu Codex gösterdi.

**Kural.**
- Hayatta kalan bir mutasyon ya yapıyla öldürülebilir hâle getirilir ya da kanıt sınırıyla açık bırakılır.
  - Yapıyla: her mekanizmanın tek başına gerekli olduğu bir yapı kurulur. Örneğin ad okuması yalnız çözümlemeyi, dosya okuması içeriği denetler.
  - Oracle'la: değiştirilen koddan bağımsız bir referans eklenir. Örneğin olgular, `replay` dışında doğrudan yazılarak karşılaştırılır.
- Bir oracle, sınadığı kodla aynı yolu paylaşıyorsa o yoldaki hatayı göremez.

## 2026-10-15 — Kendi işlerimiz ölçüm kapısını bekletmesin

**Hata.** Yük kapılı bir ölçüm üç saati aşkın bekledi.
- Beklemenin başında kendi tasarım iş akışımızın ajanları çalışıyordu.
- Makinede macOS depolama servisleri ve tarayıcı da yüksekti.
- Bekleme süresince dakika dakika kayıt yoktu; nedeni sonradan tam ayrıştırılamadı.

**Kural.**
- Kapı, beklerken her 5 dakikada yükü ve en meşgul süreçleri kaydeder.
- Bir ölçüm kapıda beklerken bu kampanyanın iş akışı ya da derlemesi başlatılmaz; derlemeler ve mutasyonlar ölçümden önce biter.
- Başka uygulamalar ve macOS servisleri kapatılmaz; uzayan bir bekleyişin nedeni kanıtıyla bildirilir.

## 2026-10-15 — Bütünün testi parçayı sınamaz

**Hata.** Üç hata yaptım:
- Tek tek ölçülmeyen parçaların "bütün tartının testlerinde sınandığını" yazdım. Oysa o testlerin payı en az 87 KB'tı ve küçük bir parçanın eksik sayılmasını örtüyordu: iki mutasyon hayatta kaldı. Üçüncüsü, kayıtta hep boş kalan bir listenin sayımıydı; onu ancak listeyi dolduran bir test yakalar.
- Boş yuva düzeltmesini yalnız test yardımcısının yolundan sınadım. Motorun kendi yolu, hiçbir şey tutulmayınca sığdırmaya varmadan dönüyordu.
- Bir commit'i Clippy koşmadan yaptım.

İlk ikisini bağımsız inceleme buldu.

**Kural.**
- Bir parça iddiası, o parçayı tek başına bırakan bir ölçümle sınanır; bütünün testi yalnız bütünü sınar.
- Bir düzeltme ürünün kendi yolundan sınanır.
- Her commit'ten önce fmt, Clippy ve testler koşar.

## 2026-10-14 — Uyarlanmış tabanı adıyla raporla

**Hata.** Yeni testlerin "temel sürümde assertion ile düştüğünü" yazdım. Oysa testler tabanda, eksik API'leri boş ya da 0 döndüren stub'larla koştu. Bir test kendi assertion'ına varmadan yardımcıda panikledi; çoğu da yalnız tabanda kayıt tutulmadığı için ön koşulda düştü. Bunu Codex gösterdi.

**Kural.** Taban kanıtı neyin üzerinde koştuğunu söyler: değişmemiş taban mı, stub'lı taban mı. Her düşüşün yeri (test gövdesi, yardımcı, stub) ve mesajı sınıflanıp saklanır. Taban kanıtı testin özellik olmadan geçmediğini gösterir. Mutasyon yalnız denenen hatanın bir testçe yakalandığını gösterir; her testin ya da assertion'ın ayrı bir hata yakaladığını göstermez.

## 2026-10-14 — Bir sınırın her parçası sayılır, her parçası sınanır

**Hata.** Bağımsız inceleme, sınırları doğruladığımı söylediğim turda dört açık daha buldu:
- **Üst sınır eksik saydı.** Programın tartısı, checker'ın kaydettiği çağrı tiplerini saymıyordu. Kaydın `mounted` kümesi de "en az" sayılıyordu.
- **Hash tablosu varsayımı.** Hash tablosunun "en çok" sayımı `capacity()`'den kovaları buluyordu. Oysa silmeler kovaları bırakır, `capacity()` düşer.
- **Spec ihlali.** Takip edilen kaydın ortam okumalarını "yalnız büyür" diye bıraktım; spec, kaydın yalnız kullandığı alanlara bağlı olduğunu söyler. İlk düzeltmem okumaları graph bağlarından çıkardı ve iki yönde açık verdi. Mount'ta okunup sonra atılan ya da yeniden hesaplanan düğümlerin alanları kayboldu; eksik bildirim, ortam değişince çizimin bayat kalması demektir. Geri alıp yalnız bir yönü korumak da çözüm değildi.
- **unsafe kuralı.** Sayan ayırıcıyı `desen-core`'a koydum ve onun `forbid(unsafe_code)` kuralını test derlemesinde gevşettim; 09 §1 ve engineering.md'ye aykırıydı.

Ayrıca dokümana kayıtlı koşusu olmayan bir sayı ve tek örnekli bir ayak izi yazdım. Bir ölçüm ikilisini de iki çalışma ağacının paylaştığı hedef dizininde derledim: Cargo öbür ağacın çekirdeğini yeniden kullandı ve "son kod" ikilisi temel kodla bağlandı. Bunu ancak iki sürümün sayıları birebir aynı çıkınca fark ettim.

**Kural.**
- Bir sınır iddiası, yapının her alanını ve kabın her doluluk geçmişini (silme dahil) kapsar; her biri ayırıcıyla sınanır.
- Bir güvenlik kuralı test kolaylığı için gevşetilmez; araç kuralın dışında, ayrı bir crate'te durur.
- Bir bağımlılık kümesi daraltılırken iki şart ayrı ayrı sınanır: hiçbir bağımlılık kaçmaz ve kullanılmayan bildirilmez. Mount'un okudukları kalıcıdır; ağacın okudukları, okuduğu düğümlerden bağımlılık kapanışıyla bulunur.
- Dokümandaki her sayının kayıtlı bir koşusu olur; gürültülü ölçüm tekrarlanır ve aralıkla yazılır.
- Her ölçüm ikilisinin derleme kaydında, ölçülen crate'lerin doğru ağaçtan derlendiği kontrol edilir.

## 2026-10-14 — Sınırı ölçerek doğrula, kanıtı saklayarak say

**Hata.** Dört hata yaptım:
- **Alt sınır fazla saydı.** Motorun odasını "alt sınır" diye yazdım. Oysa thread genelinde paylaşılan motor tiplerini de sayıyordu; ayırıcıyla ölçünce oda, bırakılınca geri gelenden fazla çıktı.
- **Oracle gevşedi.** Bu düzeltme sırasında testteki eşiği ürünün "en az" sayımı yerine "en çok" sayımla hesapladım. Bunu Codex yakaladı.
- **Formül iki kopyaydı.** Odanın formülü üründe ve testte ayrı ayrı yazılıydı; testteki kopya ürünü denetlemiyordu.
- **Mutasyon kanıtı eksikti.** Mutasyon sonucunda "hayatta kaldı" derken çıkış kodunu ve test özetini istemedim, çıktıyı da saklamadım. Bunu da Codex gösterdi.

**Kural.**
- Bir alt ya da üst sınır iddiası, ayırıcının gerçekten verdiği baytla iki yandan ölçülür.
- Bir testin eşiği, ürünün kullandığı sınır tarafıyla aynı sayımı kullanır.
- Ürün formülünün test kopyası yazılmaz; test aynı fonksiyonu çağırır.
- Bir mutasyon ancak çıkış kodu 0, her test özeti "ok" ve test sayısı temel koşuyla aynıysa "hayatta kaldı" sayılır. Her koşunun tam çıktısı saklanır.

## 2026-10-14 — Bir tutucunun bıraktığı, belleğin bıraktığı değildir

**Hata.** Kayıt tartısını simetrik tuttum: güncelleme yaptığını ekleyip yerini aldığını düşüyordu. Değer başka bir tutucuda (scope, parametre hücresi) yaşamaya devam ederken iki kez düşüldü, tartı tuttuğunun altına indi. Bunu Codex buldu. Aynı hesap "yeni program eskisinin yerini tutar" diyordu; oysa değişmeyen thing'ler eski programın literal'lerini tutmayı sürdürüyordu. Ayrıca motor odasını tam değer tartımıyla hesapladım ve App'te bunun her task'ta 17,5 ms tuttuğunu ancak ölçünce gördüm.

**Kural.** Bir üst sınırdan yalnız gerçekten serbest kalan düşülür: Rc sayısı yalnız bırakılanı gösteriyorsa. Alt sınıra tahmini ek pay konmaz; yalnız kesin tutulan baytlar sayılır. Bir doğruluk mekanizmasının maliyeti, iddia edilmeden önce App'te ölçülür.

## 2026-10-13 — Kod okumasından çıkan eşdeğerliği kanıt diye yazma

Font notunda, engine sıfır ağırlıklı varyasyonları atladığı için `opsz`/`GRAD` verisini çıkarmanın çıktıyı "bit bit değiştirmeyeceğini" kesin bir sonuç gibi yazdım. Codex bunun yalnız kod okumasından çıkan bir çıkarım olduğunu, somut dönüşüm ve eşdeğer çıktı doğrulaması bulunmadığını gösterdi. Bir dönüşümün çıktıyı değiştirmediği ancak dönüşüm gerçekten yapılıp bütün girdilerde eskiyle karşılaştırılınca söylenir. O zamana kadar "beklenir" yazılır, neyin doğrulanmadığı da belirtilir. Tahmini sayılar tahmin diye işaretlenir.

## 2026-10-13 — Derleme önbelleğini ölçüm kanıtından ayır

Eski deney derlemelerini ve büyüyen debug önbelleğini biriktirdik; disk dolunca Claude'nin araçları da durdu. Yalıtılmış derleme, doğru karşılaştırma için gereklidir; bütün Cargo önbelleğini kopyalamak ve çalışma bitince saklamak değildir. Kaynak, log, hash ve sabitlenmiş kanıt programlarını koru; kullanılmayan derleme çıktılarını çalışma sonunda temizle. `target/` yerel hesap ve yayın verisi de içerir, bütünü silinmez.

## 2026-10-13 — Yüzeyi devretmeden gerçek worker desteğini ve ölçüyü doğrula

İlk worker yüzeyi adayında desteği yalnız ana tarafta sınadım; devredilmiş yüzey geri alınamaz. Ayrıca pencereyi değiştirirken fiziksel kutuyu farklı DPR ile birleştirmek yanlış raster ölçüsü verdi. Gerçek worker desteği devirden önce sorgulanmalı; CSS ölçüsü aynı kareye ait DPR ile kullanılmalı. Node regresyonlarını gerçek tarayıcıdaki pencere değişimiyle tamamla; geçersiz fixture veya yanlış helper yüzünden düşen test temel sürüm kanıtı sayılmaz.

## 2026-10-12 — Tanı çalışmasını teslimin yerine koyma

Performans tanısını uzatıp kaynakta hazır Demo ve Run/Docs'un canlı teslimini beklettim. Kurucu süreci kapatmamı istedi. Tanı sonucunu ürün kazanımı sayma; sonuç vermeyen denemeleri bırak, kalan teslimleri doğrula ve başarısız bütçeleri açıkça raporla.

## 2026-10-11 — Derlenen kaynağı doğrula

Tanı kopyasıyla paylaşılan Cargo hedefi eski binary'yi `fresh` saydı; yeni kaynak ölçüme hazır sanıldı. Ölçümden önce gerçek kaynak yolları doğrulanınca hata bulundu ve ürün yeniden derlendi; eski binary ile ölçüm yapılmadı. Tanı kopyasına ayrı hedef ver. Kabul binary'sinin kaynak yollarını ve hash'lerini doğrula; `fresh` veya dosya tarihi tek başına kanıt değildir.

## 2026-10-11 — Ölçümün gerçek başlangıcını doğrula

Eski WASM hareket betiği hesap girişinden önceki açılışı varsayıyordu; ilk tick `R7302` verdi. Bu koşuyu ölçüm sayma veya tanıyı susturma. Her iki sürüme aynı olağan binding cevaplarını ver; açılan kaynak dosyalarını, Page'i ve seçilen Thing'in Properties adını ayrıca doğrula. Tek tıklamanın hata vermemesi seçimin kanıtı değildir; eski native sonuçlar bu eksik doğrulama nedeniyle tanısal olarak kalır.

## 2026-10-11 — Kaynak paketini lint sonucu gelmeden dondurma

Dar testler geçince son lint koşusunu beklemeden dağıtım kaynağını dondurdum; lint düzeltmesi eski paketi geçersiz kıldı. Ortak şablona taşınan App'in bazı eski test yolları da ancak bütün core testleri çalışınca bulundu. Etkin sunucu değişmedi, eski hazırlık korundu ve derleme durduruldu. Kaynağı bütün ilgili testler ve lint geçtikten sonra dondur; her yeni paket ayrı hash ve dosya adı taşımalı.

## 2026-10-11 — Geri dönüşü korunmuş sayfalarla sınama

Proje açarken listeyi `replace` ile kaldırdım; tarayıcı Geri eski belgeye çıktı ve runtime yeniden başladı. Listeyi normal `navigate` ile koruyan test, ortak bakımın yalnız öndeki ağacı dolaştığını da ortaya çıkardı: arkadaki kirli yapılar R7202 döngüsünde kalıyordu. Bakım bütün mount edilmiş sayfaları kapsamalı; Geri testi aynı belge, mount ve Undo geçmişinin korunduğunu da doğrulamalı. İşlem limiti artırılmaz, kirli iş gizlenmez.

## 2026-10-11 — Operatör kayıtlarını servis kullanıcısıyla oluştur

İlk yayın sahipliği kayıtlarını root ile oluşturdum; `0600` dosyaları App servisi okuyamadı ve gerçek hesap yayını 503 verdi. Üretim sahiplik ve rol komutlarını servisin `desen` kullanıcısıyla çalıştır. İzni genişletme: mevcut iki kaydın yalnız dosya sahibini düzeltirken içerik hash'i ve `0600` korundu; ardından gerçek hesap yayını ayrıca sınanmalı.

## 2026-10-11 — Sayfa yapısını gerçek navigation ile doğrula

İlk canlı tasarımda giriş, projeler ve editörü aynı screen içinde template/mounted değişimiyle kurdum. Bu yapı gerçek sayfa geçmişini temsil etmiyordu; kurucu bağımsız ekranların Page olmasını hatırlattı. Ayrı Page ve genel destination/route kullan; template'i paylaşılan parçalar için ayır. Back/Forward'u yalnız tek bir hareketle sınama: yenileme, iptal ve aynı tick'teki diğer navigation isteklerini de gerçek shell sınırında doğrula.

## 2026-10-11 — Karşılaştırma yardımcısının maliyetini de ölç

Cloud trace karşılaştırması her gözlenmiş kayıt zamanı için tüm metni tekrar tarıyordu; uzun UI koşusu ilerledikçe testin kendi maliyeti büyüdü. Aynı metadata öneklerini ve tam sayı tokenlarını tek taramada eşleştir; kaynak, hash, kimlik ve engine zamanlarını koru. Regresyon ve bağımsız eşdeğerlik incelemesi geçmeden bu değişikliği test güvencesi sayma.

## 2026-10-11 — Yayın sahipliği kararı kalıcı kayıtla aynı kilitte olmalı

Registry'nin örnek içi Mutex'i, ayrı süreçteki operator yayınının hesap sahipliği kabulü ile Store commit'i arasına girmesini önlemiyordu. Store'un daha sonra aldığı kilit de erken sahiplik kaydını korumuyordu. Her kimlik için ortak dosya kilidi, güncel yayını okuma, sahiplik kararı ve kalıcı kayıt boyunca tutulmalı; aynı süreci paylaşan tek Registry testi yeterli değildir.

## 2026-10-10 — Güvenli session canvas maskelemesini kanıtlamaz

`secure-entry` için shell'in password alanı ve değersiz semantics node'u çalışıyordu; canvas ham karakter gliflerini çiziyordu. I8'in her grapheme için `•` kuralı ortak paragraf şekillendirmesinde uygulanmalı. Güvenli giriş testi frame'deki glif ve outline'ları, çok byte'lı caret sınırlarını, odaktan ayrılmayı ve ilk düzenlemenin kaydırmasını birlikte doğrulamalı.

## 2026-10-10 — Dağıtımı gerçek tarayıcı başlıklarıyla doğrula

Sunucuda düz HTTP kontrolünün geçmesi, HTTPS tarayıcısının çalıştığını göstermedi. Modül isteğinin gerçek Origin'i yerel CLI adresiyle uyuşmadı; nginx'in varsayılan HTTP/1.0 isteği de hesap API'sinde reddedildi. Genel public origin tanımı ve açık upstream HTTP/1.1 gerekir. Yükleme, giriş ve kayıt gerçek tarayıcıyla doğrulanmadan dağıtımı tamamlanmış sayma. Üretilmiş docs yanıtlarının web sunucusu tarafından okunabilir izinleri de sınanmalı.

Autosave için `debounce` önerirken spec'teki tanımı çalışan engine desteği sandım; gerçek Load denetimi R7403 verdi. Checker'ın geçmesi runtime desteğini kanıtlamaz; zamanlama aynı engine'de hem bekleme hem sonraki kayıtla sınanmalı. 12 Ekim bakım testi de Screen geçişini açık `instant` yazmadığı için launch'ta R7403 verdi; bu koşu davranış veya kaynak kanıtı sayılmadı. Fixture, desteklenen geçişi iki Screen'e açıkça yazarak düzeltildi.

Yerel yayında eski registry binary'si `system.file.save` çağrısının yeni `file` içerik türünü reddetti. Kaynak testi, çalışan aracın güncel olduğunu kanıtlamaz; yayında kullanılan CLI, registry ve runtime aynı son kaynaktan derlenmeli.

Yayın sonrası yeniden kurma testi, araçların yazdığı sürüm numarasını tasarımcının yeni taslağından bekledi. Ham kaynağın canonical denetimi korunmalı; yeniden kurma yalnız yayın sürümünü yeni taslağın `0.0.0` değerine ayırmalı. Tasarım dosyaları, kimlik ve engine karşılaştırması gevşetilmemeli.

## 2026-10-10 — Çekişi taşırken atomik güncellemeyi yeniden kanıtla

Eski npm çekişindeki dosya dosya yerleştirmeyi Rust’a taşımak, spec 09 §11’deki atomik klasör değişimini sağlamıyordu. Bağımsız inceleme bunu yakaladı. Tam paket önce hazırlanmalı; işletim sistemi klasörleri tek işlemle değiştirmeli. Binding geçici dosyası kendi hedef diskinde hazırlanmalı; kurulum checksum’u da seçilen manifest arşiviyle eşleşmeli.

## 2026-10-10 — Canlı kayıt yazımıyla kaynak testlerini çakıştırma

App'in kayıtlı kökünü yeniden açarken aynı kaynak klasörünü okuyan tam kontrolü çalıştırdım. Tarayıcının geçici `.crswap` dosyaları paket testlerine denk geldi. Gerçek kayıt ve yeniden açılış tamamlandıktan sonra kaynakları doğrulayıp kontrolü çalıştır; geçici dosyayı yok sayarak paket kuralını gevşetme.

## 2026-10-10 — Klasör okuyucusunu işletim sistemi dosyalarıyla sınama

Proje açma testleri temiz klasörlerle geçti; gerçek klasördeki gizli metadata güvenli yol kontrolüne takıldı. Paket spec'i bu girişleri zaten dışlar. Dosya taraması ile açık kaynak anahtarı doğrulaması ayrı tutulmalı; açma, ilk kayıt ve yeniden kayıt gizli dosyaları okumadan ve silmeden çalışmalı.

## 2026-10-10 — Çekişe gereksiz kimlik klasörleri ekleme

Paket sahibini ve adını kaynak klasörünün üstüne iki katman olarak ekledim; `desen` sahibiyle iç içe iki `desen` klasörü oluştu. Kimlik zaten manifest'tedir. Kurucu repo kökünde standart kaynak klasörünü seçti; çoklu tasarım için açık hedef seçimi yeterlidir.

## 2026-10-10 — Hazırlanmış örneği arayüzden oluşturulmuş sayma

Dosyalarını elle yazdığım örneği App'te düzenlemek, kaydetmek ve yayımlamak; boş projeden App'te oluşturulabileceğinin kanıtı değildi. Üstelik örneğin dolu sample sonucunu yazan bir App denetimi yoktu. Eski statik runtime kopyasını aynı sunucuda bırakmak da npm `run` ile karıştırılmasına yol açtı. Yeni deneme gerçekten New project'ten başlamalı; tasarım dosyaları sonradan elle tamamlanmamalı ve eski runtime kopyaları sunulmaya devam etmemeli.

## 2026-10-10 — Paket çekmek çalıştırmak değildir

Kopyalanan komutla pull başarılı olunca geliştirici akışını hazır saydım; npm paketinde tasarımı çalıştıracak komut henüz yoktu. Çekiş kanıtı çalışma kanıtının yerine geçmez. Bu akışın kabulü, yayımlanan npm sürümünün çekilmiş tasarımı gerçek tarayıcıda çalıştırmasını da kapsamalı.

## 2026-10-10 — İlk çekişe backend bağlantı adımlarını yükleme

Geliştiriciye tasarımı çekmeyi anlatırken binding düzenleme ve build kaydını aynı başlangıç tarifine ekledim. İlk pull bunları istemiyordu; yayın adresini ortam değişkeniyle kurma ve elle komut yazma yükünü de kullanıcıya bıraktım. Yayın sonucu kopyalanabilir komutu sunmalı; geliştirici tasarımı tek komutla alıp bağlantıları kendi çalışma aşamasında kurmalı. Standart global npm kurulumu doğrudan `desen` komutunu sağlar.

## 2026-10-10 — Kaynak paketi kayıtlı proje diye sunma

Örneği yalnız `.desen` kaynaklarıyla hazırladım; kullanıcı aynı klasöre kaydedebileceğini bekledi. İlk kayıt boş depo istedi ve kaynak klasörünü reddetti. Spec'teki kaynak açma ile geçmişli proje açma ayrımını okuyup gerçek Save, yeniden açma ve Publish akışlarıyla örneği hazırlamalıydım. Örnek artık App'in oluşturduğu proje kökünü ve kardeş `history/` klasörünü içeriyor; sonraki kayıtta seçici açılmadığı doğrulandı.

## 2026-10-10 — Örnek paketin App'te açılışını da doğrula

Bağımsız npm örneğini `.dsn` dosyalarıyla hazırlayıp checker, yayın ve runtime akışını doğruladım; App'te açılış tamamlanmadan hazır diye sundum. Kurucu kartı editörde göremedi. Chrome'da gerçek Open project, klasör seçimi ve okuma izniyle kart açıldı; page, template, katmanlar ve Properties paneli görüldü. Runtime'ın çalışması, tasarımcının aynı paketi App'te açabildiğinin yerine geçmez.

## 2026-10-10 — Hareket ölçümü gerçek düzenleme oturumunu açmalı

App boş başlamaya geçince eski WASM hareket betiği kaynak projeyi açmadan ölçüyordu. İlk panelin bulunduğunu da doğrulamıyordu. Betik artık gerçek Open project eylemiyle paketi açar ve seçili koşulda Properties panelini doğrular. Başlangıç akışı değişince performans fixture'ını da kontrol et; eski betiğin çalışması doğru senaryoyu ölçtüğünü kanıtlamaz.

## 2026-10-09 — Şemada bulunmak çalışan davranışın kanıtı değildir

Yeni proje penceresine focus-scope ve autofocus satırları yazdım; gerçek engine bağlantıları henüz uygulanmamıştı. Ayrıca entry türünü okumadan Thing referansı kullandım. Satırlar kaldırıldı; App mevcut enabled, state history ve klavye handler'larıyla pencere etkileşimini tanımlar. Property türünü checker ile, işlevini gerçek girdiyle doğrula.

Yeni template'in test beklentilerini tararken Core'un ayrı biçim testindeki eski template sayısını atladım; sonradan eklediğim klavye handler'larının tam listesi de eski kaldı. Tam kapıyı tekrarlatmadan önce bütün tüketici testlerini ve son kaynak değişikliklerini birlikte kontrol et.

## 2026-10-09 — Test, tasarımın metin seçimini gizlememeli

Yerinde adlandırma testinin Ctrl+A yardımcısı, çift tıklamada yazılmış `input.selection` aralığının düzenleme modeline ulaşmadığını gizledi. Canlı denemede yeni metin eski ada eklendi. Genel bind bağlantısı düzeltildi; test artık çift tıklama sonrası doğrudan yazar. Kullanıcının yapmayacağı bir yardımcı adımla eksik davranışı tamamlama.

## 2026-10-09 — Teknik açma yollarını ayrı ürün seçenekleri yapma

Geçmişsiz kaynak ve sürümlü depo açmayı iki ayrı buton olarak sundum. Bunlar farklı proje türleri değil; tek açma akışı seçilen klasördeki geçmişi yüklemeli, yoksa yalnız dosyaları açmalı. Altyapı ayrımını tasarımcının seçim yapmak zorunda olduğu bir ayrım haline getirme.

## 2026-10-09 — İlk kayıt kesilince yeniden deneme mümkün olmalı

İlk depo oluşturma kesilince geride kalan dosyalar boş klasör şartına takılıyor, yeniden kayıt denemesini engelliyordu. İlk yazımdan önce sahiplik kaydı oluşturuldu; tamamlanmamış kayıt yalnız sahip olduğu dosyaları temizleyip güncel snapshot ile yeniden denenebilir. Commit edilmiş geçmiş bu temizliğin dışında kalır.

## 2026-10-09 — Çalışma kopyasının sahipliğini doğrula

Depodaki güncel dosya kopyasını eşitlerken ilk sürüm dışarıdan eklenen dosyaları korumuyordu. Geçmişin sahip olmadığı dosya varsa eşitleme başlamadan işlem reddedilir; kullanıcının dosyası ve son commit edilmiş kopya korunur. Klasör seçimini, içindeki her dosyayı değiştirme yetkisi sayma.

## 2026-10-09 — Kalıcı yazmadan önce tam cevap sınırını hesapla

İlk kontrol yalnız dosya byte'larını sayıyordu. Kalıcı commit sonrasında makbuz alanlarıyla cevap sınırı aşılırsa başarı tasarıma teslim edilemiyordu. Şimdi `create` ve `write` tam okuma cevabının dosya ve makbuz maliyetini yazmadan önce kontrol eder. Kalıcı değişiklik yapıp sonra yalnız cevap boyutundan dolayı başarısızlık bildirme.

## 2026-10-08 — Shell testi çalışan App'i güncellemez

Kısayol turunda native shell testini çalıştırdım ama App'in release dosyasını yeniden derlemedim; kullanıcı macOS'ta eski engine'i denedi. Ayrıca smoke testi Cmd girdisini gerçek key-window yolundan geçirmiyordu. Güncel release derlemesini açıp Cmd+Z, Cmd+Shift+Z, Backspace ve Delete'i etkin pencerede denedim. Test başarısını çalışan ürünün güncelliği veya sınanmayan platform yolu için kanıt sayma.

## 2026-10-08 — Farklı işlemlerin bütçelerini karıştırma

Deneme raporunda ilk panel ve ilk Add için kapıların tanımlamadığı hız hedefleri yazıldı. Kaydı düzelttim. Seçim ve property kaydının ortanca bütçelerini ilk kurulumun bütçesi veya kurucunun kararı gibi sunma.

## 2026-10-08 — Test düzeneğinin erişim yolunu önce doğrula

Yeni performans testinde readout'u `Leaf::of` ile okumaya çalıştım; bu API readout sınıfını kabul etmez. Alan adını düzeltmek de erişim yolunu düzeltmedi ve gereksiz yeniden derleme doğurdu. Bu hataları regresyon kanıtı saymadım. Test çağrılarını kaynak ve mevcut geçen testlerle doğrula; eski sürüm test düzeneğinden değil, gerçek davranış veya iş miktarı assertion'ından dolayı başarısız olmalı.

Parametre paylaşımı denemesinin ilk fixture'ı da checker kurallarına uymadı; bu başarısızlık kanıt sayılmadı. Pahalı test derlemesinden önce örnek paketi gerçek checker'dan geçir. Deneme anlamlı hız kazancı vermediği için ürün koduna alınmadı.

History dosya testindeki ilk `as file` yazımı da parser hatası verdi; bu koşu eski sürümün davranışına karşı kanıt değildir. Geçerli `match` daraltmasıyla test yenilendi: eski checker `file?` history snapshot'ını D2410 ile reddederken güncel test aynı dosya referansının geri geldiğini doğrular. Eski sürümün hangi assertion ve hata türüyle başarısız olduğunu ham kayıttan kontrol et.

Node tanı izinde Performance API işaretlerinin dışa aktarıldığı varsayımı da tutmadı; bu izi kare gecikmesinin nedeni için kanıt saymadım. Saat eşleşmesini küçük, App içermeyen gerçek bir bellek büyüme iziyle ayrıca doğruladım. Gözlem aracının beklenen çıktısını pahalı senaryodan önce denetle.

## 2026-10-08 — Ölçüm sayısını ham kayıttan aktar

`a85f76e` commit notunda eski kaydırma p95 aralığının alt değerini ham sonuçtan farklı yazdım. Belge ve sonraki commit notu düzeltildi. Sayıları doğrudan saklanan sonuçtan aktar; uç değerleri veya yoğun yükteki koşuları çıkarmadan raporla.

## 2026-10-08 — Karşılaştırmanın temel kaynağı sabit olmalı

Alpha dönüşümü denemesinin ilk geniş kıyasında iki yol da değiştirilmiş ürün dosyasını okuyordu; bu sonuç geçersizdi. Eski kaynağın sabit kopyasıyla kıyası tekrar yaptım; başka görüntülerdeki yavaşlamayı görünce denemeyi üründen çıkardım. Temel kaynak, binary ve derleme seçeneklerini ölçümden önce doğrula; eşit piksel çıktısı tek başına hız kazancı değildir.

## 2026-10-07 — İfade normal biçimi ile tip bağlamı aynı şey değildir

Performans için normalleştirilmiş ifade düğümlerini doğrudan paylaşmayı denedim. Tip bilgisi düğüm adresine bağlı olduğundan farklı kaynak bağlamlarında paylaşım güvenli kabul edilemez; bu denemeyi teslimden önce çıkardım. Değişmez veri paylaşımı, bağlama bağlı checker bilgilerini birbirine taşımamalı. Belge seçimi ve sabit şema paylaşımı bu denemeden bağımsızdır.

## 2026-10-06 — Mount, kaynak seçiminin sırasını değiştirmez

Layers'ı genişletirken kaynak satırında önce mount edilmiş node'u aradım; bu, aynı Thing'in sonraki örneğini seçtirebilirdi. §8.2 madde 5 ilk mevcut CanvasNode'u ister; mount yalnız çizilip çizilmediğini belirler. İlk örnekte kapalı, sonraki örnekte açık instance vakası artık test edilir.

## 2026-10-06 — Gizlenen tutamaç jesti kapatmaz

Instance seçiminde `handles: false` yalnız köşe kutularını gizliyordu; etkin eksen resize/rotate bölgelerini, imleçlerini ve jestlerini koruyordu. Görünümle etkileşimi birlikte sınamak gerekir. Kurucunun önceki isteğiyle App instance ve instance içi seçimlerde `axis: none` yazdı. Sonraki isteği instance kökünde tutamaçları geri açtı; `axis: none` yalnız instance içindeki Thing'lere uygulanır. Genel engine davranışı değişmez.

## 2026-10-05 — Tek seçim karesi sürekli girdi deneyimini kanıtlamaz

Native seçim süresi, web'de sürekli girdi ve yüksek ekran yoğunluğunun çizim maliyetini göstermiyordu. Gerçek WASM’i ve input→engine→çizici→sunum yolunu profille; #13’te yazılı Worker sınırının kodda bulunduğunu da doğrula. Ortanca, üst dilim ve tek kare sıçramalarını ayrı raporla.

## 2026-10-05 — Süreyi yazdırmak hız kapısı değildir

Seçim ve yeniden açma testleri süreyi yazdırıyor ama sınırı doğrulamıyordu. Testin yeşil olması bütçenin karşılandığını göstermiyordu. Ölçülen değeri sınırla karşılaştır; sistem yükünde çıkan yüksek sonucu da kaydet. Hücre sayacının ortak ifade alt ağaçlarını baştan sayması profilde görüldü; tam sayımla eşitliği koruyarak değişen alanları saymak gerekir.

## 2026-10-05 — Gerçek kapsayıcı ölçümüne tahmin karıştırma

İç içe sanal listede dış öğenin `fit` ölçüsünü alt öğelerin ortalamasından hesaplayıp ölçülmüş diye saklamak, kaydırınca tekrar tekrar düzeltme gerektiriyordu. Düz liste ve zoom testleri bunu yakalamadı; Properties kaydırma akışı yakaladı. Gerçek ölçüm aynı sanallaştırma alanındaki içeriğe dayanmalı; bunun için pencere dışındaki öğeleri çizmek veya geçiş sınırını artırmak gerekmez.

## 2026-10-05 — Hover bağlantısı arayüzden de kurulabilmeli

İlk hover bağlantısı `@name[key]` kullanıyordu. Tam tasarım geçerliydi, fakat arayüzden kurulurken `structure.each` henüz yazılmadığı için referans reddedildi. Etikete açık bir identity verip mevcut dinamik referansı kullandım; kontrolü gevşetmeden adım adım kurulum düzeldi. Canlı görünümün doğru olması, kendini yeniden kurma kanıtının yerini tutmaz.

## 2026-10-05 — App kontrolünün gövdesi ve metni ayrı düzenlenebilmeli

Gövde ve metni aynı Thing’de kurmak geçerli Desen sözdizimiydi, fakat kurucunun istediği App tasarım pratiğini karşılamıyordu. Kontrollere ayrı child metin ekle; örnek buton metnini genel tut, instance’ın argument kullanımını görünür kıl. Araç seçimi gibi tekrar kullanılabilir etkileşimi Screen’de bırakma; template’in kendi bağlanabilir state’i ve özel olaylarıyla kur.

## 2026-10-05 — İmleç isteği platformda görünür kalmalı

Önceki native test motorun gönderdiği imleci ve oluşturulan nesneyi kontrol ediyordu. AppKit’in `ActiveAlways` ile `CursorUpdate` birleşiminde bildirimi kapattığını kaçırdı. Test artık gerçek view’ın tracking ayarını da denetler; cursor update’in saklanan imleci yeniden uygulaması sınanır.

## 2026-10-05 — Kontrol sürerken kaynak paketi değiştirme

Son girinti düzeltmesini tam kontrol sürerken yaptım; yeniden kurma koşusu böylece güncel paketin kanıtı olmaktan çıktı. Kontrolün okuduğu kaynaklar koşu boyunca sabit kalmalı. Hız ölçümü de başka ağır testlerle aynı anda alınmamalı. Son paket için kontrolü yeniden başlattım.

## 2026-10-05 — Hover düzeltirken etiketin yerini değiştirme

Etiketin dolgu kutusu tutamacı örtüyordu. Tıklama alanını metne daraltmak yerine yazıyı 4 px’ten 24 px’e uzaklaştırdım; kurucu eski yerini istedi. Ayrıca görünür ölçüyü yoğunluğa bölmek Retina’da çizgiyi ve tutamacı inceltti. Kamera ölçeği ile fiziksel ekran yoğunluğu farklıdır; App’in görünür ölçüsü renderer’ın yoğunluk dönüşümünü ikinci kez uygulamamalıdır.

## 2026-10-05 — Hover’ı gerçek pointer hareketiyle bütün köşelerde denetle

Önceki kontrol alt sağ köşeye giriş/çıkışı ve zorlanmış hover örneğini doğruladı. Üst köşedeki isim örtüşmesini ve aynı parent içinde hareket ederken konum okumasının eski kalmasını kaçırdı. Canlı hover, dört köşenin bütün bölgelerinde ve iki ekran yoğunluğunda sınanmalı; hover düzeltmesi isimden seçim davranışını da korumalıdır. Genel pointer okumasının bağımlılığını düzeltmek gerekir; App’e zorla yenileme eklemek sorunu örter.

## 2026-10-05 — Seçim filtresini davranış yalıtımıyla birlikte değerlendir

Frame’in seçilememesini `passthrough` filtresiyle açıkladım ama filtrenin düzenleme yalıtımıyla çeliştiğini belirtmedim. Handler’ların çalışmaması tek başına yeterli değildir: App kaynak davranış property’sini kendi seçim kuralına taşıdığında da tasarımın çalışma davranışı düzenlemeyi etkiler. 08 §9.3 madde 7 ile §9.4 madde 1 birlikte okunmalıdır.

## 2026-10-05 — Yeniden kullanılacak parçayı kendi template’inde göster

Tutamaçları seçim template’inin inline Thing’leri olarak bıraktım; ayrı normal/hover örnekleri yoktu. Kurucu bunları bağımsız template ve instance olarak istedi. Çizim ve iki görünüm kendi template’inde, yerleşim ve kullanım bağlantısı parent instance’ında tutulur; engine çizim eklemez.

## 2026-10-05 — Geçişi yalnız çapraz yönde sınama

Resize’den rotate’e geçiş testinde yalnız çapraza yakın hareketi denedim. İki eksende birden dışarı çıkmayı bekleyen kare bölge, yatay ve dikey yaklaşımda boşluk bırakıyordu; kurucu canlı denemede yakaladı. Test artık bu yönleri ve bir ekseni Thing kenarının içinde kalan yaklaşımları da iki ekran yoğunluğunda denetler.

## 2026-10-05 — Etkileşim alanını engine ölçüsüyle sabitleme

Tutamaçları rahatlatmak için engine sabitlerini büyütmeyi önerdim. Kurucu iki davranışın algılama alanlarını tasarımcının yönetmesi gerektiğini düzeltti. Engine genel hit-test’i yürütür; alanın ölçüsü ve uzaklığı tasarım property’lerinde yazılır.

## 2026-10-05 — Cursor adını doğrulamak görünürlüğü doğrulamaz

Döndürme testinde `rotate` isteği kontrol edildi; web’de yerleşik karşılığı olmayan imlecin görseli eksikti. Test artık gerçek web shell ve renderer üzerinden görünür bitmap’i de denetler. Canlı tarayıcı bağlantısı kurulamadığında bunu işlevin canlı doğrulaması gibi sunmamak gerekir.

## 2026-10-05 — Tıklanabilir etikette kaydırma yolunu koru

İsim etiketini tıklanabilir yapınca kaydırmanın scroller’a ulaşmasını önce kontrol etmedim; test hatasını örtü hesabına bağlayan ilk teşhisim yanlıştı. Etiket scroller’ın kardeşiyken wheel ona ulaşmıyordu. Çözüm App ağacında etiketi scroller’ın `absolute` child’ı yapmaktır ([schema/03 S2](language/schema/03-interaction-input.md)); test aracının tıklama ve kaydırma mantığı değiştirilmedi. Ayrıca seçim rengi isteğini her durumda mavi diye yorumladım; kurucu yalnız seçiliyken mavi olmasını netleştirdi. Bu koşul App’in boolean template parametresinde tutulur.

## 2026-10-05 — Önbelleğin gerçek çağrı yolunu ölç

Komut hazırlama önbelleğinin birim testte çalışması, App'in kaydetme yolunda kullanılacağını göstermedi. Typed state dönüşümü aynı belgeyi yeniden oluşturduğu için kimlik değişiyor, önbellek bulunmuyordu. Bütün alanlar doğrulandıktan sonra değişmeyen değer korununca önbellek çağrı yolunda da bulundu. Performans sonucunu çağrı yolunda ölç; doğrulamayı değiştirme.

## 2026-10-05 — Son hareketin ölçüm sırası

Resize end, son pointer hareketinin layout ölçüsünden önce çalışabilir. İlk konum hesabım eski boyutu kullandı; min/max ve başlangıca geri dönme testleri bunu yakaladı. Konum gerçek yerleşmiş boyuttan türetilmeli; son ölçüm mevcut layout checkpoint’inde, aynı belge/seçim kaydıyla tamamlanmalı. Boyut ve konum taslaklarını ayırmak başlangıca dönüşte eski ifadeleri korur.

## 2026-10-04 — Geçici derlemeyi zamanında temizle

Regresyonları eski sürümde doğrulayan ayrı derlemeyi testlerden sonra hemen temizlemedim; sonraki kontrol disk alanı yüzünden durdu. Derlemeden önce alanı ölçmek, işi biten geçici kopyayı kaldırmak ve gerektiğinde artımlı derleme önbelleğini kapatmak gerekir. Kaynak dosyaları ve test kapsamı değiştirilmez.

## 2026-10-04 — Test kaynağı ürün derlemesinden ayrı olmalı

İlk kaynak taraması native smoke kodunun test amaçlı olmasını yeterli saydı; oysa normal macOS binary’sine de giriyordu. App yerleşimine bağlı beklentiler App test alanına taşındı ve açık geliştirme derlemesine ayrıldı. Kaynak sınırı yalnız klasör adıyla değil, normal derlemenin gerçek bağımlılık kaydıyla doğrulanmalıdır.

Test dosyasını taşıyınca eski adına bakan koruma filtresi bazı testleri listeden düşürdü. Bağımsız inceleme bunu yakaladı; yeni App kaynakları da filtreye alındı. Taşınan testlerin fonksiyon listeleri ve üretilen belge bağlantıları ayrıca kontrol edildi.

## 2026-10-04 — Geçen test yanlış kuralı da koruyabilir

Editörün kendini kurma testi, görünür canvas kutusunu Screen boyutu sayan eski kuralı da yeniden üretiyordu. Test ve spec'in uyuşması, kuralın vizyonla uyuştuğunu kanıtlamaz. Sonsuz alanda kamera ile tasarım Thing'inin ölçüsü ayrıdır; kurucu Screen root'ta `fill` değerini de geçersiz kıldı. Eski kapsam cümleleri güncel özellikleri anlatmalı; tarihsel kararlar yeni kuralın yerini alamaz.

Seçeneklerin tamamlanabilmesi hedefini bütün olası devamları hesaplama talebi gibi yorumlayan bendim. Bu yöntemi kurucuya atfetmek ve hedefi belirsiz diye anlatmak yanlıştı. Kanıt, aynı editörle tam tasarımın adım adım kurulmasıdır.

## 2026-10-04 — Ara template’in event’i ve state ömrü

Accordion template’inin kendi `edit` event’ini aynı isimle yukarı iletmek event’i tekrar kendisine gönderdi; mevcut testler R7203 ile yakaladı. Ara template farklı event adlarıyla panelin mevcut komut yoluna bağlandı. Ayrıca kapatmak için unmount kullanmak satırın geçersiz taslağını kaybettirirdi; schema/01 E1’in mevcut visibility davranışı state’i koruyarak grubu kapatır.

## 2026-10-04 — Doğru değer, çizilen metni kanıtlamaz

Seçim testi belgenin ve input’un değerini doğruluyordu; ilk karede metnin çizilmediğini yakalamadı. Regresyon artık ikinci bir tıklama yapmadan gerçek harfleri ve pikselleri kontrol ediyor. Koşullu bir kontrolün Layers’ta bulunması da görsel örnek yerine geçmez: renk önizlemesinin dolu ve boş durumları template’in kendi örneklerinde gösterilmelidir.

## 2026-10-04 — İşlev testi görsel uyumu kanıtlamaz

Property seçicisini input üzerine ayrı beyaz bir düğme olarak koydum; kenarlığı örtüyor ve alanın yüksekliğine uymuyordu. İşlev ve yeniden kurma testleri geçtiği halde bu görüntüyü hazır saydım. Kontrol, input’un kendi çocuğu olarak onun kutusuna hizalanmalı; aynı tasarımın yazı, kenarlık ve boşlukları canlı görünümde ayrıca kontrol edilmelidir.

## 2026-10-03 — Kapalı seçicilerde gereksiz izleyici

Property satırlarına koşulsuz seçim izleyicisi eklemek, Thing değişince yüzlerce follow-up çalıştırdı ve testte R7202 üretti. Yalnız açık menünün eski Thing’i gösterdiğini izlemek yeterlidir. İşlem bütçesi korunur; seçim kontrolü sadece açıldığında metadata okur.

## 2026-09-28 — Spec'teki bir varsayılan, tasarımın gerçeği sanıldı

**Ne oldu.** Canvas'ta `fill` boyutlu bir kökü 1280×800'lük bir "önizleme ortamı"na göre çizdim; macOS penceresi de hep 1280×800 açılıyordu. Kurucu bunun mimariye aykırı olduğunu söyledi: çalışan bir tasarım açıldığı ekrana göre davranır, kökün boyutu kendi özelliklerinden gelir, uydurma bir ekran boyutu olmaz.

**Neden saptım.** Spec'te (07 §17) "canvas DEFAULT_ENVIRONMENT'ı kullanır" yazıyordu. Bir varsayılanı, bir tasarım kuralı gibi kabul ettim ve "bu değer gerçekte neyi temsil ediyor?" diye sormadım.

**Doğrusunu söyleyen kural vardı.** 08 §10 madde 8: gömülü bir tasarım, onu gösteren thing'in içeriğini kendi ekranı sayar. Canvas da aynıdır: `fill` bir kök canvas alanını sıradan scroller kuralıyla doldurur, sabit boyutlu bir kök kendi boyutunda kalır, çizilen ekran da çizildiği boyutu okur. Pencere ise açıldığı ekranın kullanılabilir alanıyla açılır.

**Güncel ayrım (4 Ekim).** Çalışan gömülü uygulama ile sonsuz alandaki tasarım örneği aynı ortam değildir. Tasarım örneği kendi root ölçüsünü viewport olarak kullanır; Screen root'ta `fill` geçersizdir ([08](language/08-document-editor.md) §9.3).

**Ders.**
- Spec'teki bir varsayılan, bir kararın gerekçesi değildir. Gerçek bir değerin yerine duruyorsa (ekran, pencere, veri), o gerçek değer aranır.
- Aynı soruyu başka bir yerde çözen bir kural varsa (gömülü paketin ekranı), yeni bir değer uydurmadan önce o kural uygulanır.

## 2026-09-28 — Sunum sorunu editöre ait kutularla çözülmeye çalışıldı

**Ne oldu.** Çizilen ekranın canvas'ta sınırı görünmüyordu. Önce ekranın etrafına kenarlıklı bir "çerçeve" önerdim, sonra görünmez ve seçilemeyen bir "önizleme penceresi". Kurucu ikisini de reddetti: canvas'ta sadece tasarımcının thing'leri vardır; kök de onlardan biridir, seçilir ve özellikleri görünür.

**Neden saptım.** Görsel bir sorunu, tasarımcının thing'inin kendi özelliklerinin canvas'ta ne anlama geldiğini sormak yerine, editöre yeni bir kavram ekleyerek çözmeye çalıştım.

**Doğrusu.** Kök doğrudan canvas'a çizilir ve kendi boyutuyla yerleşir; `fill` ise onu gösteren canvas alanını doldurur (bir üstteki ders).

**Ders.** Canvas'ta bir sorun çıktığında önce tasarımcının thing'ine ve onun kendi özelliklerine bakılır. Editöre kutu, çerçeve ya da tasarımcının seçemeyeceği bir katman eklemek çözüm değildir.

## 2026-09-28 — Proje açmak, tasarımın durağan bir değerine yazıldı

**Ne oldu.** S1c'de editör kendi package'ını açtı, ama canvas'ta çizilen editör de kendi package'ını açıp kendini yeniden çizdi. Editörler iç içe dört kat indi, en içteki canvas boş kaldı. Kurucu bunun olamayacağını gösterdi.

**Neyi neden yanlış yaptım.**
- S1c'nin görev tanımında belgeyi durağan bir değer olarak tarif ettim: "belge, package'ın kendisidir". Canvas'ın bir tasarımı çizerken onun state'ini ve türetilmiş değerlerini de hesapladığını düşünmedim. Bu yüzden çizilen her editör aynı değeri hesaplayıp projeyi yeniden "açtı".
- Tüneli görünce modeli sorgulamak yerine onu "gerçek bir sonuç, hile değil" diye açıkladım.

**Doğrusu.** Proje açmak çalışan editörün bir eylemidir: bugün açılışta, ileride Open Project ile. Canvas hiçbir eylemi, açılış olayını ya da handler'ı çalıştırmaz ([language/08](language/08-document-editor.md) §9.1 madde 3). Bu yüzden çizilen bir editörde proje açık değildir ve canvas'ı boştur. İç editörün bir proje açması ancak canlı bir önizlemede, çalışırken mümkündür.

**Ders.**
- Bir şeyin olması (proje açmak, veri yüklemek) bir eylemdir; tasarımın durağan bir değerine yazılırsa, tasarım her çizildiğinde o şey yeniden olur.
- Tuhaf bir sonuç (kendini dört kez çizen bir editör) modeli sorgulama işaretidir, açıklanacak bir özellik değildir.

## 2026-09-28 — Page eklemek, bir thing eklemek sanıldı

**Ne oldu.** Kurucu, playground'da "+ Page"e basınca yeni bir thing eklenmiş gibi hissedildiğini fark etti: yeni page seçiliyor, Properties paneli açılıyor ve köşede yeni thing'lere çizilen küçük kare çıkıyordu. İlk açıklamamda bunların çoğunu "bilinçli" saydım ve sadece kareyi gizlemeyi önerdim. Kurucu öneriyi doğru bulmadı.

**Neyi neden yanlış anladım.** Page'i bir thing sandım. Playground page'i belgenin en üstündeki bir thing olarak saklıyor; [playground-v1.md](../apps/desen-app/docs/version-1.md) de "Page'ler de thing'dir ve aynı kurala uyar" diyordu. Davranışı açıklarken sadece bu ikisine baktım. İkisi aynı kısa yolu tarif ettiği için birbirini doğruladı ve ben de davranışı tasarımın gereği sandım.

**Doğrusunu söyleyen doküman vardı.** Editör spec'i ([language/08](language/08-document-editor.md) §8.2–§8.3) page'i bir thing olarak değil, projenin bir birimi olarak tanımlar:
- her screen ve template kendi page'idir;
- page'i `create` ekler ve `open` gibi açar; `open` seçimi kaldırır;
- page `delete` ile silinir.

Page'in bir root thing'i vardır, ama page o thing değildir. Bu komut seti normatiftir. playground-v1.md'nin kısa yolu onunla çelişiyordu ve çelişki hiçbir yerde işaretlenmemişti. 08'e ancak kurucu itiraz edince baktım.

**Aynı gün ikinci hata: sayfanın root satırı.** Düzeltirken 08'in "Layers page dosyasının belge ağacını gösterir" cümlesini mekanik uyguladım ve page'in root'unu Layers'ın en üstüne koydum. Kurucu her sayfanın içinde sayfa adında bir thing çıktığını ve onu seçince bütün ayarların boş göründüğünü fark etti. 08'de page bir screen dosyasıdır ve root'u tasarımcının tasarladığı ekrandır. Playground'da ise page'in root'u sonsuz canvas'ın kendisidir; tasarımcının koyduğu bir şey değildir. Spec'in bir cümlesini, anlattığı kavramın bu editörde karşılığı olup olmadığını sormadan uyguladım.

**Ders.**
- Bir davranışa "bilinçli" demeden önce normatif spec'e bakılır: editör için language/08, dil için language/, engine için language/09. Kod ile uygulama dokümanı (playground-v1.md gibi) birbirini doğruluyor diye doğru sayılmaz; ikisi aynı kısa yoldan türemiş olabilir.
- Spec'e bakmak yetmez: bir kuralın bu editördeki karşılığı sorulur. Tasarımcıya sadece tasarımcının tasarladığı şeyler gösterilir; editörün kendi altyapısı (canvas, sayfanın taşıyıcısı) gösterilmez.
- Bir uygulama dokümanı spec'ten bilerek ayrılıyorsa, ayrıldığı yerde bunu ve nedenini yazar.
- Bir şeyin bir thing'den oluşması, onun canvas'a eklenen bir thing gibi davranacağı anlamına gelmez.

**Düzeltme.** "+ Page" artık 08'deki `create` gibi çalışıyor: page adıyla doğuyor, açılıyor ve hiçbir şey seçilmiyor. Page yaşam kuralına uymuyor ve açık bir komutla siliniyor. Page canvas'ın kendisi: seçilmiyor ve Layers'ta görünmüyor ([playground-v1.md](../apps/desen-app/docs/version-1.md), Pages panel).

## 30 Ekim — Native olay sözleşmesini ABI testinden çıkarmama

AppKit’e gerçek basış yerine o anki dragged olayını vermiştim. Callback ABI testlerinin geçmesi, API’nin olay/offset/lifecycle sözleşmesini veya gerçek alıcıya aktarımı kanıtlamadı. Native bridge’de önce resmi olay sözleşmesini oku; aynı gerçek basışın sahipliğini, terminalini ve alıcı sonucunu ayrıca doğrula. [Apple sözleşmesi](https://developer.apple.com/documentation/appkit/nsview/begindraggingsession%28with%3Aevent%3Asource%3A%29).


## 31 Ekim — Tanı fixture’ını pahalı derlemeden önce doğrulama

Küçük ayırıcı Desen örneğini native CLI ile kontrol etmeden Core derlemesini başlattım; yanlış tekrar anahtarı ve referans yolu yüzünden gereksiz bir derleme oldu. Önce aynı üreticinin `check` çağrısıyla fixture’ın tam baytlarını doğrula, sonra davranış koşusunu başlat. Parse/startup assertion’ı veya makbuzun `accepted` bayrağı semantik RED değildir. Sonraki heterojen cold-list izinde görülen R7205, S7 ve 07 §7.5’in izin verdiği sınırlı devirdi; bunu evrensel ilk-frame yakınsama garantisi veya kanıtlanmış Core hatası sayma. Mevcut App assertion’ları ayrıca korunur.

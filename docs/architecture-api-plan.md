---
type: plan
status: current
scope: core
---

# Desen mimarisi ve API geliştirme planı

Kurucunun iki [vizyon değerlendirmesinden](archive/vision-assessment-2026-10-15.md) çıkan ve 19 Ekim’de onayladığı dört aşama korunur. 22 Ekim kaynak düzeni bu hedefi değiştirmez: insan ve farklı modeller aynı çalıştırılabilir ürünü geliştirecek, insanın aradaki değişiklikleri korunacaktır. Tarihli değerlendirmeler bugünkü kabul değildir. Bu belge hedefleri ve tarihli ilerlemeyi; [API sözleşmesi](authoring-api.md) uygulanan yüzeyi, [taşıma kaydı](authoring-ai-migration.md) yeni dalın durumunu tanımlar.

## 2 Kasım — Sekiz işin kayıtlı durumu ve ilk seçim

Kurucu işleri tek tek seçiyor. Aşağıdaki tablo önceki öncelik sırasını korur; A1–A5 satırları2 Kasım, A6/A7 satırları3 Kasım’ın gerçek kapanışıyla güncellendi. A8 yüzdesi 1 Kasım’da sunulan yaklaşık mühendislik tahminidir; yeni test sonucu veya ölçülmüş tamamlanma yüzdesi değildir.

| Önceki öncelik | İş | Yaklaşık tamamlanma | Kalan ana kapanış |
| --- | --- | --- | --- |
| 1 | A6 — Büyük tasarımlarda performans | Tamamlandı (3 Kasım) | Tembel maddeleşme, tam üç-mod eşliği, native frontier ve lifecycle; SDK0.7.0, tam framework/App ve aynı8000 teslimi [kapalıdır](tests.md#3-kasım--a6-seçili-kaynak-doğrulaması). Evrensel O(1) veya fiziksel insan kabulü iddiası yoktur. |
| 2 | A7 — Görüntü, medya ve GPU çizimi | Tamamlandı (3 Kasım) | Onaylı font/Unicode16, hata yalıtımı, native/Metal/Wasm/gerçek Chrome ve SDK0.8.0/App/aynı8000 [kapalıdır](tests.md#3-kasım--a7-metin-font-ve-medya-doğrulaması). Desteklenmeyen codec/platform ve insan kabulü iddiası yoktur. |
| 3 | A8 — Etkileşim ve erişilebilirlik | %85–90 | Gerçek platformlar arası sürükleme, touch ve erişilebilirlik kapanışları. |
| 4 | A1 — Ortak değer kurucu | Tamamlandı (2 Kasım) | Native API, seçili kaynak SDK0.6.0 ve App kabulü kapalı; [kayıt](authoring-api-tests.md#2-kasım--a1-kapanışı). Diğer işlerin bekleyen üreticileri bu teslimde yoktur. |
| 5 | A3 — Birleştirme ve güvenli kayıt | Tamamlandı (2 Kasım) | Özgün geliştirme ve otomatik kabul kapalı; [güncel kanıt](authoring-api-tests.md#2-kasım--a3-kapanışının-app-bağlantısı). Ortak son teslim ve insan kabulü ayrıdır. |
| 6 | A4 — Veri kaynakları yaşam döngüsü | Tamamlandı (2 Kasım) | Mevcut SDK0.6.0 üzerinde92 Rust kontrolü ve18 Web senaryosu, aynı8000 ve App kullanımı doğrulandı; [kayıt](tests.md#2-kasım--a4-veri-kaynakları-kapanışı). Tarihsel BASE sınırları korunur. |
| 7 | A5 — Kütüphaneler ve bağımlılıklar | Tamamlandı (2 Kasım) | Güncel SDK0.6.0’da130 Core ve3 App preview kontrolüyle kimlik/yalıtım/override/hot reload doğrulandı; [kayıt](tests.md#2-kasım--a5-kütüphane-ve-embedded-kapanışı). |
| 8 | A2 — App kurucu ve token arayüzü | Tamamlandı (2 Kasım) | Yayımlanmış ortak API üzerinde özgün App entegrasyonu ve34 güncel kontrol kapalı; [App kaydı](../apps/desen-app/docs/tests.md#2-kasım--a2-app-kurucu-ve-token-kapanışı). A1 yeni SDK ve ortak son teslim ayrıdır. |

**İlk seçilen ve kapatılan iş A3'tür.** [Native merge ve kayıt kanıtı](authoring-api-tests.md#28-ekim--a3-native-merge-ve-kayıt) 107 dar kontrol içerir. App'te de gerçek scratch backend, görünür çakışma kararı, aynı canlı editör, tek merge Undo/Redo ve gerçek revision ile Save akışı için [mevcut test](../apps/desen-app/tests/acceptance/tests/app_web/account.rs) vardır. Bunlar yeniden yazılmadı; güncel kaynak/koşu bağlantısı kuruldu ve yeniden açma kontrolü eklendi. Eski nottaki “App açık” cümlesi bütün App kodunun eksik olduğu anlamında okunmaz.

A3 kurucunun açık talimatıyla tek başına yürütüldü ve kapandı: mevcut App testi güçlendirildi, gerçek kayıt yeni editörde yeniden açıldı; üç dar kontrol, fmt ve strict Clippy geçti. Yeni ürün kodu/SDK veya diğer yedi iş uygulanmadı. Güncel kirli Core'un ortak son SDK/framework/App teslimi ve insan kabulü bu A3 kapanışıyla tamamlanmış sayılmaz.

**A2 de kurucunun ayrı onayıyla kapandı.** Mevcut28 özgün A2 kontrolü ve6 ek token/İngilizce/stil kontrolü34/34 geçti;1198 girdi eş, aynı8000'de14 runtime dosyası ile paket/binding byte eşliği doğrulandı. Eski axis-rename desteklenmiyor notu düzeltildi; yeni ürün/SDK veya diğer işlerin üreticileri uygulanmadı.

**A1 de kurucunun ayrı onayıyla kapandı.** Görünür hazır tree kökü olmadan literal record/list ve callback oluşturma ortak native kurucudan, mevcut App paneline SDK0.6.0 ile teslim edildi. Gerçek eski-SDK arayüz RED’i, aynı test baytlarıyla GREEN, Core debug/release, tam framework ve App kapıları, aynı8000 varlık eşliği ve kaynak/arşiv bağları [güncel kayıttadır](authoring-api-tests.md#2-kasım--a1-kapanışı). Toplam A1/A2/A3 kapalıdır; diğer beş iş ve onların ortak son teslimi ayrı kalır.

**A4 de kurucunun ayrı onayıyla kapandı.** Data/source identity, kapılı argument, reload/retry, pagination, optimistic overlay, sample, stream/multipart ve credential/cookie yaşam döngüsü mevcut0.6.0 üreticileri üzerinde doğrulandı. Yeni ürün kodu veya SDK gerekmedi; gerçek güncel kontroller ve tarihsel BASE sınırları [test kaydındadır](tests.md#2-kasım--a4-veri-kaynakları-kapanışı). A1/A2/A3/A4 kapalı, diğer dört iş açıktır.

**A5 de kurucunun ayrı onayıyla kapandı.** Dependency pin/alias/vendor kimliği, lexical type/asset sahipliği, embedded yalıtım ve parameters/environment/modes/data/statuses, parent input/focus/frame/Core semantics ve source hot reload mevcut0.6.0 üreticileri üzerinde doğrulandı. [130 Core ve3 gerçek App preview kontrolü](tests.md#2-kasım--a5-kütüphane-ve-embedded-kapanışı) yeni kod/test/SDK gerektirmedi. A1–A5 kapalıdır; A6/A7/A8 ve onların ortak son teslimi açıktır.

**A6 da kurucunun ayrı onayıyla kapandı.** Tembel kaynak hücreleri, tam source/future/state/çıktı üç-mod oracle’ı, gerçek yerel boyut prefix’i, görünür/değişen frontier ve lifecycle hedef/sıra cache’i SDK0.7.0’a teslim edildi. Son framework, gerçek native/Wasm ölçümü, kendi App kapısı213 UI ve aynı8000 normal program bağları [test kaydındadır](tests.md#3-kasım--a6-seçili-kaynak-doğrulaması). A1–A6 kapanışı korunur.

**A7 de kurucunun ayrı onayıyla kapandı.** Onaylı Noto/OpenMoji16, R7215 yalıtımı, gerçek CPU/Metal/Wasm/Chrome kontrolü ve SDK0.8.0/App/aynı8000 otomatik teslimi [kayıtlıdır](tests.md#3-kasım--a7-metin-font-ve-medya-doğrulaması). A1–A7 kapalıdır:7/8. Son aday A8 — etkileşim ve erişilebilirliktir; kurucu onayı gelmeden başlanmaz.

## Dört onaylı aşama

| Aşama | Taşınan dilim | Açık kabul/hedef |
| --- | --- | --- |
| 1. Keşfedilebilir API | Genel Session, JSON stdin/stdout CLI ve MCP; yetenek, inspect, check, format, seçenek, preview/apply | Gerçek Cursor benzeri istemcide kabul. Schema’da bulunmak, engine desteği veya global geçerli seçenek olmakla karıştırılmaz. Node zorunlu olmaz. |
| 2. Ortak tam değer kurucu | Checker kullanan kısmi typed draft: skaler/scope, koşul, list, state/action ve unary contract | Match, lambda/function, bind, declaration/type ve genel dil adaptörü uygulanmıştır; App Properties aynı genel kurucuyu kullanır. Bütün gramer birleşimlerinde sınırsız tamamlanabilirlik veya son kabul iddiası değildir. |
| 3. İnsan değişikliğini koruma | Revision reddi, tam aday preview/apply, atomik transaction ve tek Undo altyapısı | Identity temelli üç yönlü merge ve görünür kararlar uygulanmıştır. App aynı-owner ve tek Undo akışı son test/kabul kayıtlarından izlenir; yalnız eski öneri reddi merge sayılmaz. |
| 4. Gerçek pilot | Aynı API ve binding kullanan akışın altyapısı | İki canlı model + gerçek veri: form → karşılaştırma → onay; arada insan düzenlemesi; üçüncü/dördüncü değişiklik ve desteklenen iki ortam. Betik veya test transport’u model üretim kanıtı değildir. |

Kurucu App içinde kendi ChatGPT/Claude hesabı ve gerçek model seçimini ayrıca onayladı. Hesap girişi, sağlayıcı taşıması, lease, kota, HTTP, sıradan Desen arayüzü ve insan kabulü [App kasasına](../apps/desen-app/docs/ai-design.md) aittir. Ajan döngüsü (rehber, araç tanımı, MCP yaşam döngüsü, doğrulanmış değişiklik kümesi, çalışma bağlamı ve yazma kapsamı) IDE ile ortak genel framework işidir ([ortak agent hattı](decisions/shared-agent-pipeline.md)); App bu ortak hattın istemcisidir; modelden önce private Session kapsamı bağlanır. Genel Desen planı App backlog’unu çoğaltmaz. Sağlayıcı erişimi veya abonelik izni kodla verilmiş sayılmaz.

## Korunan mimari

Tek belge modeli ve genel editor komutları kullanılır. API ikinci parser/checker/tasarım ağacı kurmaz. Değer taslağı kabul edilmiş belgeden ayrıdır; literal/ad/metin dışında kaynak yazarak kurucuyu atlamak tam typed üretim sayılmaz. Global seçenek garantisi aynı checker ile doğrulanır; sıradan komutun yerel geçerlilik kuralı korunur.

Öneri canlı belge sahibinin sürümüyle karşılaştırılır; ayrı CLI’ın eski kayıt klasörünü değiştirmesi insan düzenlemesini korumaz. Note, asset, override ve ilgisiz kaynaklar korunur. Save/history hesap veya genel store sahibinin gerçek akışıdır. Framework App’i/hesabı tanımaz; App bağımsız workspace ve immutable SDK kullanır. Kaynak/test/veri sınırları [güncel sahiplik kararındadır](decisions/source-and-knowledge-architecture.md).

## 31 Ekim — Güncel teslim ve kapanış

Özgün A1–A8 üreticileri [güncel kapsam matrisinde](engine-scope.md#özgün-a1a8-çalışma-kaynağı-ve-teslim-sınırı) kaynak ve kabul sınırlarıyla ayrılır. SD taşıması tamamlandı. Son0.5.3 kaynak için tam framework ve native/Wasm/Metal/medya/pencere kontrolleri [geçti](tests.md#1-kasım--son-kaynakta-otomatik-doğrulama); aynı SDK'nın App tam kapısı ve normal8000 teslimi [App kaydındadır](../apps/desen-app/docs/tests.md). Normal tasarım Save/r2323 → Publish0.5.4 → pull ve canonical Save/r2324 korunur; SDK ve servis geçişi tasarım geçmişini yeniden yazmadı. Export/reapply, son Git kaydı ve doğrulanmış küçük kanıt deltası bu not güncellemesinden sonra ayrıca tamamlanacaktır; henüz tamamlanmış sayılmaz; kesilmiş eski kapılar PASS yapılmaz.

Aşağıdaki 27–29 Ekim ilerleme paragrafları kendi tarihli kohortlarını anlatır; “açık” cümleleri bugünkü backlog olarak yeniden uygulanmaz. Sınırsız gramer/ortam garantisi ve fiziksel platform insan kabulü uydurulmaz; Claude canlı kontrolünün insan ertelemesi korunur. Güncel disk tabanı 10 GB’dır; doğrulanmış yerel SDK kurulum yetkisi 31 Ekim’de devredilmiştir. Eski 15 GB ve arşiv-başına onay kayıtları tarihseldir. Yeni Claude işi veya otomasyon açılmaz.

## 27 Ekim 2026 — Yetkilendirilmiş uygulama sırası

Kurucu genel mimari ve App sunumundaki bütün eksiklerin vizyondan sapmadan sırasıyla giderilmesini istedi ([soru ve karar](founder-questions.md#2026-10-27--genel-mimarinin-ve-app-sunumunun-kalanları)). Codex aynı checkout/dalda tek entegrasyon sahibidir; yeni Claude işi veya periyodik otomasyon yoktur. Kapsam aşağıdaki sırayla, gerçek bağımlılıklar korunarak yürütülür:

| Dilim | Uygulanacak ve ayrı doğrulanacak kapsam |
| --- | --- |
| A1 | Ortak tipli değer kurucu: record/map, function/lambda, match/narrowing, bind, declaration/type, runtime readout keşfi ve genel dil adaptörü. Aynı checker ve taslak/Apply sınırı korunur. |
| A2 | App'in aynı kurucuyu kullanması; DTCG dosya aktarımı, token group/entry metadata/sırası, katman taşıma/sıralama, renk seçici ve yetenek keşfi. Çalışan preview ve güvenli axis rename için gereken genel altyapı da tamamlanır. |
| A3 | Identity temelli üç yönlü merge/görünür çakışmalar ve kayıt engine gereksiniminin yeniden hesaplanması. |
| A4 | Genel data/source, reload, stream, pagination, multipart ve credential yaşam döngüsü; stale/cancel/retry koruması. |
| A5 | Runtime dependency/library, embedded kaynak ve override bütünlüğü. |
| A6 | Büyük liste performansı: üç modlu oracle, otomatik ayıklama, tembel maddeleşme ve ölçüm; ayar/bütçe gevşetmesi yok. |
| A7 | Genel asset/image/media, uçtan uca görsel efektler ve GPU renderer. |
| A8 | Kalan navigation/motion, timer, drag/drop/reorder/touch ve platform semantics/assistive köprüleri. |
| A9 | Güncel Türkçe belgeler, son framework ve App kapıları, gerçek port 8000 kontrolü, kaynak export/reapply, düzenli onaylı dal push'u ve küçük doğrulanmış external evidence delta. |

**A7 CPU görüntü ilerlemesi; bütünü tamamlanmadı.** Decode edilmiş Frame image resource'ları CPU renderer'da çizilir; crop, smooth/pixelated örnekleme, projective clip, group opacity ve damage davranışı doğrulandı. Aynı son test baytları tabanda yedi gerçek piksel assertion RED'i, yeni kaynakta 7/7 GREEN verdi; renderer paketi 85/85, fmt ve Clippy geçti. Bu dilim engine asset/decode, media, efektlerin uçtan uca tamamlanması veya GPU kabulü değildir. [Kapsam](engine-scope.md#renderer-ve-shell) ve [testler](tests.md) ayrı sınırları korur.

**A1 native tip ilerlemesi.** Gerçek type alias/alan/contract ve mevcut parameter/local/derived entry tipleri ortak kurucudan düzenlenir; özel `part: "type"` seçimi entry identity’sini korur. Normal checker/formatter, açık sibling seed’i, default yokluğu, WorkScope ve revision guard aynı yoldadır. Son sekiz API testi BASE’te eksik target/part assertion’larında reddedildi; yeni kaynakta 8/8 ve aynı retained programla core 1751/0/4 mevcut ignored verdi. [Kabul sınırı](authoring-api-tests.md#28-ekim--a1-native-tip-kurma): genel declaration entry kurma, bütün çok-hole/composite tanıkları ve SDK/App sunumu kapanmadı. Fmt/Clippy ve güncel ortak agent 23/23 geçti; belge bakımı ve commit/export/yedek kapanışı ayrı kayıttır.

**A1 ilerleme; bütünü tamamlanmadı.** Tipli/named record ve map, adsız record/join alanları, checker kapsamlı koşul soruları, presence ve handler kökleri, bütün event ve doğrudan record referansları, declared yazma hedefi/indeks bağlamı ve ayrı kademeli record gezgini uygulandı. Her dilimin gerçek taban sınırı ve korunmuş kontrol dalları [test rehberindedir](authoring-api-tests.md). Source/handle/file alan kataloğu, `self`/`parent` ve parametresiz capability gezintisi ile named/optional receiver, literal, karşılaştırma, `??`, `in`, finite-match ve tree-children denetimleri ortak kurallara bağlandı. Ardından index/selector operand'ları aynı sorulara bağlandı; iç içe gezinme, selector overlap'ı, Back/Cancel ve birleşik derinlik korundu. Son dokuz test tabanda katalog yokluğu RED'i, aynı baytlarla GREEN; aynı harness ile core 1671 pass/0 fail/4 mevcut ignored verdi ([kanıt](authoring-api-tests.md#27-ekim--a1-tipli-index-ve-selector-operandları)).

**A1 çağrı ilerlemesi.** Parameterized readout/payload yolları ve concrete function imzalarının zorunlu argument paketi aynı kurucuya bağlandı; zero-argument geçişi, farklı parametre tipleri ve read-only sonuç sınırı da altılı kohortta doğrulandı. Son kaynak core 1677 pass/0 fail/4 mevcut ignored verdi; [kanıt](authoring-api-tests.md#27-ekim--a1-somut-çağrı-argument-paketleri).

**A1 ilk generic ilerlemesi.** List/collection ve numeric çağrılar gerçek cevaplardan tip prototipi alır; boş list serbest T’yi tanığa bağlamaz, duration/angle soruları bütün açık argument’larda yenilenir. Beş test aynı son baytlarla tabanda RED/yeni kaynakta GREEN, core 1682 pass/0 fail/4 mevcut ignored; [sınırlar ve kanıt](authoring-api-tests.md#28-ekim--a1-genel-çağrı-tip-prototipleri).

**A1 iç hole ilerlemesi.** Koşul/list argument’larında toplu native hole query, private witness sahipliği, presence daraltması ve M/N domain eşliği eklendi. Üç regresyon aynı son baytlarla tabanda RED; yeni kaynakta önceki beş kontrolle 8/8 ve core 1685/0/4 mevcut ignored. [Kanıt ve kalan sınır](authoring-api-tests.md#28-ekim--a1-çağrı-içi-hole-prototipleri).

**A1 argument kuyruğu ilerlemesi.** Plain/Lit optional/variadic argument’lar aynı gezginde mevcut cevapları koruyarak birer birer eklenir. Use/Back/Cancel ve minimum çağrının Browse akışı değişmez; default’lar AST’ye yazılmaz. Üç son regresyon aynı baytlarla tabanda RED/yeni kaynakta GREEN; core 1688/0/4 mevcut ignored. [Kanıt](authoring-api-tests.md#28-ekim--a1-isteğe-bağlı-ve-değişken-argumentlar).

**A1 callback ilerlemesi.** Normal property call’larında lambda gövdesi ve parametreleri ortak checker’dan gelir; serbest sonuç değişkeni tanığa kilitlenmez. Scalar/callback alternatifi, `sort` sonrasına order ekleme ve gerçek lexical adlar dört API akışında doğrulandı; core 1700/0/4 mevcut ignored. [Kabul sınırı](authoring-api-tests.md#28-ekim--a1-lambda-ve-callback-gövdeleri).

**A1 başlangıç/sabit ilerlemesi.** Başlangıç değeri native nonreactive kapsamını, sabit örnek alanı native sabitlik denetimini kullanır. Üç son API testi tabanda aynı baytlarla RED (önceki cell seçeneği yokluğu; sabit örnek kökünde kapsam capture yokluğu; Any gövdede tipli toplama seçeneği yokluğu), yeni kaynakta dört kontrolle 7/7 ve core 1703/0/4 mevcut ignored verdi. [Kabul sınırları](authoring-api-tests.md#28-ekim--a1-başlangıç-ve-sabit-örnek-kapsamı) korunur.

**A1 native kök ilerlemesi.** Tek ilk açık Plain root için görünür binding tanığı, gerçek tuple reddinden sonra ve public tipi bağlamadan denenir. Literal-static root capture ve mevcut text’ten private input tanığı ortak kurucudadır. İki yeni API testi aynı baytlarla tabanda RED; yeni kaynakta önceki yedi kontrolle 9/9 ve core 1705/0/4 mevcut ignored. [Sınırlar](authoring-api-tests.md#28-ekim--a1-native-kök-bağlamı): çoklu root ve optional tree bütünü, tüm literal/text gramerleri kabulü değildir.

**A1 tree presence ilerlemesi.** Zorunlu native R lookup shape’i ile present değer tipi ayrıldı; optional kök alias dahil D2301, bozuk tree shape D2601 kalır. Kurucu aynı matcher ile optional root’u sunmaz. Dört son test gerçek tabanda RED, yeni kaynakta önceki on bir kontrolle 15/15; aynı programla core 1709/0/4 mevcut ignored. [Dar kapsam](authoring-api-tests.md#28-ekim--a1-tree-kökünün-presence-denetimi), çoklu root veya bütün tree/generic kurma kabulü değildir.

**A1 bağımlı çoklu root ilerlemesi.** İlk saf root private pivot olarak native değişkenleri bağlar; sonraki saf root’lar yalnız o değişkenler çözülmüşse normal matcher’dan tamamlanır. R’den bağlı N sabittir; RichNode alt tipi Node soru tipini genişletmez. Dört son test gerçek tabanda RED; yeni kaynakta önceki on beş kontrolle 19/19 ve core 1713/0/4 mevcut ignored. [Sınırlar](authoring-api-tests.md#28-ekim--a1-bağımlı-birden-fazla-root): bağımsız T/U, nested root ve genel domain tanıklarının bütünü henüz kapanmadı.

**A1 operatör ilerlemesi.** Operatör kurma, native checker sahibinin aritmetik/sıralama kuralları ve doğrudan type prototype’larını kullanır. Sol/sağ operand tipi ayrı sorulur; açık kullanıcı tipi fixed hint’tir, private tamamlanma tanığı değildir. Serbest `any` callback gövdesinde unary numeric/Flex, mantık/eşitlik, asimetrik ölçekleme/bölme, time aritmetiği, list toplama, sıralama, üyelik ve `??` biçimleri kurulabilir. Sonuç tipi gerçek cevaplardan native checker’da hesaplanır. Operatör tanığı önce aynı declared tipli görünür referansı kullanır; boş literal veya none ile tipi daraltmaz; `none` daraltmasıyla normal kural gevşetilmez. Eski bilinen numeric `+`/`-` etiketleri korunur. [On bir regresyon ve sınırları](authoring-api-tests.md#28-ekim--a1-operatör-kurma) önceki on dokuz kontrolle 30/30; aynı programla core 1724/0/4 mevcut ignored verdi. Bu bütün operand/domain/text gramerlerinin, A1’in, SDK veya App tesliminin kapanışı değildir.

**A1 metin şablonu ilerlemesi.** `text template` seçeneği `add text`, `add expression`, `finish` sorularını kullanır. Ham literal metin ayrı giriş durumudur; ifade parçaları aynı kurucunun public Any hole’larıdır. Boş literal parçaları atılır, komşuları birleştirilir; expression-child yolu canonical AST parça indeksine çevrilir. Native interpolation tipi ve yazıcının iç text literal yasağı korunur; boolean/duration veya doğrudan text literal bu ifade sorusunda sunulmaz. Literal escape/NFC mevcut producer’dan gelir. İç reference/call frame’leri yalnız kendi argument’ını değil tam projekte edilen satırın yazılabilirliğini doğrular; böylece son Use’ta reddedilecek literal argument baştan sunulmaz, geçerli görünür text referansı kalır. [Dört API akışı](authoring-api-tests.md#28-ekim--a1-metin-şablonları) 34/34 ve aynı programla core 1728/0/4 mevcut ignored verdi. Bütün function/domain/grammar tanıkları, match, A1 bütünü ve SDK/App teslimi açık kalır.

**A1 match ilerlemesi.** `match subject`, `match tuple` ve `match guards` aynı tipli kurucudadır. Subject ve kol gövdeleri ordinary Draft, pattern’ler ayrı literal/tuple/alternative durumudur; type-test/symbol kataloğu ve uyumluluk/kapsam aynı native checker’dan, pattern grameri native yazıcıdan gelir. Tuple bileşenleri ayrı sorulur, Cartesian menü üretilmez. Pending/fallback gövdeleri generated private tanıklardır; native kapsam gerçek kollarla tamamlandığında fallback kaldırılır, Finish yalnız authored AST’yi yargılar. Native kol Cx’i optional/type-test/presence daraltmasını ve önceki kolların record alan önerilerini sağlar. [Altı API akışı](authoring-api-tests.md#28-ekim--a1-match-kurma) son baytlarla BASE6 eksik-seçenek RED’i, GREEN6 ve core 1734/0/4 mevcut ignored verdi. Bu native tuple usefulness, bütün domain tanıkları, runtime/live, genel A1 ve SDK/App kabulü değildir.

**A1 native pattern ilerlemesi.** Native subject/tuple kapsamı ve usefulness aynı sembolik satır analizini kullanır; Cartesian çarpım/256 kombinasyon reddi yoktur. Gerçek boolean/symbol/none atomları ve açık tip bölgeleri korunur; alternatifler tek sütunda tutulur. Type-test kapsama kanıtı fallible any atamasını veya bilinmeyen optional ek alanı garanti saymaz; normal assignment değişmez. Literal eşliği native equality temsilcileriyle, named type karşılaştırmasının varsayımları yalnız aktif recursion stack’iyle yargılanır. [Dokuz regresyon](authoring-api-tests.md#28-ekim--a1-native-pattern-matrix) aynı test baytlarıyla BASE9/GREEN9; aynı programla core 1743/0/4 mevcut ignored verdi. Partial structural type-test birleşimlerinde kanıtlanmayan bölge mümkün kalır; bare source/handle runtime sınırı, tüm genel kurucu ve SDK/App kabulü kapanmadı.

**A1 ilerlemesi; bütünü tamamlanmadı.** Yedi declaration gramerinin [23 regresyonuna](authoring-api-tests.md#28-ekim--a1-declaration-ve-referans-kapsamı) ek olarak, genel dil adaptörü, composite root, keyed readout, literal ve persistence key dilimi [32 son testte gerçek BASE/GREEN](authoring-api-tests.md#28-ekim--a1-dil-adaptörü-ve-native-sınırlar) verdi. Cold hazırlama/yeni kaynak üretimindeki erken budget denetimi dört ek semantik karşı kanıtla düzeltildi; 39 kontrol ve aynı programla core-lib 1810/0/4 mevcut ignored geçti. Genel gramer/tanık ve dinamik bind yalıtımı, SDK/App teslimi gereklidir.

**28 Ekim tarihli kalanlar.** Bu paragrafın önceki açık listesi sonraki A1–A8 entegrasyonlarıyla güncellendi; güncel üretici ve kalan teslim/kabul ayrımı üstteki 31 Ekim bölümündedir. Dar kohortlar tek başına bütün gramerin, son kapıların veya insan kabulünün kanıtı değildir. App tasarımı genel API → guarded Save → Publish → normal pull ile teslim edilir; App-owned metinler İngilizcedir.

## 28 Ekim 2026 — Paralel Codex oturumları

Kurucu kalan işlerin ayrı oturumlarda paralel geliştirilmesini istedi. A1–A8 ayrı Codex oturumlarında kod/test paketleri olarak hazırlanır; bu ana oturum A9 entegrasyon, gerçek BASE/GREEN koşuları ve teslim sahibidir. Önceki sırayla yürütme ifadesi bağımlılık sırası olarak korunur; bağımsız kod hazırlığı paraleldir. Yeni Claude işi veya periyodik otomasyon açılmaz.

Her oturum aynı sabit Git tabanını ve kendi dosya sahipliğini kullanır. Çalışan ortak kaynağı, açık vault notlarını, kurulu SDK'yı veya canlı projeyi eşzamanlı değiştirmez: yalnız kendine ayrılan kanıt dizininde aday kaynak, tests/production patch'leri, belge önerisi ve entegrasyon gereksinimi üretir. Ortak giriş dosyaları ve paylaşılan tip değişiklikleri ana entegratöre bildirilir. Uygulama arayüzü genel API → guarded Save → Publish → pull sözleşmesiyle teslim edilir.

Makinede tek Cargo ve yeni derlemeden önce en az 15 GB gerçek boş alan kuralı sürer. Yan oturumlar Cargo/test/derleme, cache kopyası, temizlik, yeni checkout/worktree, SDK kurulumu veya port açmaz. Ana oturum bağımsız dar regresyonları gruplayıp önce gerçek taban assertion RED, ardından aynı testlerle GREEN ve son kapıları çalıştırır. Derlenmemiş paket PASS değildir; kapsam/test/bütçe gevşetilmez. Yeni SDK arşivinin ayrı onayı ve insanın ertelediği Claude canlı kontrolü korunur.

Güncel oturum kimliği, sahiplik, bağımlılık ve paket durumu [koordinasyon kaydındadır](../artifacts/claude-agent-token-handoff/codex-takeover/architecture-completion/parallel-20261028/contract.json). Kaynaklar tek entegratörle commitlenir; doğrulanan commitler onaylı uzak çalışma dalına gönderilir ve yalnız yeni gerekli kanıt deltası korunur.

**A2 native core dilimi doğrulandı; App bütünü açık.** Ortak axis/mode rename, authored source seçimi/gerçek dosya bağlamı, saf token codec ve capabilities adaptörü aynı native sahiplerle uygulanmıştır. Printer/index/compaction topology guard'ı ve mevcut VM/JSON sınırları korunur. [Gerçek BASE, semantik ara tabanlar ve son core kanıtları](authoring-api-tests.md#28-ekim--a2-native-token-mode-ve-kaynak-seçimi) tam framework veya App kapısı değildir. App Properties/token/katman/renk arayüzü ve preview teslimi, A1 kalanları ve A3–A9 kapsamı sürer.

**A3 native core/CLI dilimi doğrulandı; App aynı-owner teslimi açık.** Identity temelli üç yönlü merge, görünür native fragment/kararlar, saf `merge-package`, gerçek kaynaktan `engine` gereksinimi ve token/revision/sequence/disk korumalı host kabulü uygulandı. Mevcut writer'ın dayanıklılık kontrolleri ile scope/policy ve authored source seçimi korundu. [Dar ve tam core/CLI kanıtı](authoring-api-tests.md#28-ekim--a3-native-merge-ve-kayıt) son framework/App kapısı değildir. A3'ün canlı App aynı belge sahibi/tek Undo arayüzü, A1/A2 App teslimi ve A4–A9 kapsamı sürer.


**A4 native temel dilimi; bütün A4 açık.** Data/source identity ve readonly aktarım, tuple/reload/cancel/stale yanıt koruması, optimistic overlay, pagination, açık sample backend, tipli stream/multipart ve credential nedenselliği ortak native sahiplerle uygulanmıştır. [29 Ekim son temel koşuları](tests.md#29-ekim--son-native-temel-koşusu) 2335 pass/0 fail/5 mevcut ignored, aynı koşuda önceki 76 kontrol ve core 1924 pass/0 fail/4 mevcut ignored verdi; fmt, strict Clippy ve gerçek native HTTP/protocol kontrolleri geçti. Beş tekrar test modülü kaydının kaldırılması özgün testleri veya assertion’ları azaltmadı. Cookie session ömrü, persistent codec, host-only başlık ve head/redirect kalıcı kabulü son native dilimde doğrulandı ([kanıt ve sınırlar](tests.md#29-ekim--native-cookie-sahipliği-ve-kalıcı-kabul)). Interface sonrası 21 kontrolün dördü gerçek eski producer ile assertion RED ve son kaynakla bağlı GREEN verdi; [ayrı kanıt ve sınırları](tests.md#29-ekim--credential-nedenselliğinde-dört-semantik-kontrol) korunur. Diğer 17 semantik BASE, App/yeni SDK teslimi ve bütün A4 kabulü açık kalır. A5–A9 veya insan kabul kutuları bu temel nedeniyle kapanmaz.

**A5/A6 native entegrasyon dilimi; bütünü açık.** Vendored library/embedded native load/type/runtime izolasyonu, package asset sahipliği/codec, sample planı ve genel kirli layout/çizim/graph sahipliği uygulandı. [Gerçek BASE ve son koşular](tests.md#29-ekim--native-library-ve-artımlı-çizim-entegrasyonu) ayrı sınırlara sahiptir. Native parent system transport ayrıca [483 canonical kontrolle](tests.md#29-ekim--embedded-system-isteklerinin-parent-taşınması) doğrulandı. Host input/focus/render/semantics ve canlı source yeniden yükleme, kalan platform/SDK/App teslimleri ve bütün A5/A6 kabulü devam eder. A7 görüntü anlamı kurucunun 29 Ekim onayıyla uygulanacaktır; bu kayıt hazır GPU/medya teslimi değildir.

## Pilot sonrası genel sıra

1. Data binding/source yaşam döngüsü; sonra pagination, stream ve credential sözleşmeleri. İptal, stale yanıt, hata ve retry gerçek veriyle sınanır; sırlar belgeye girmez.
2. Token/değişken/mode; kurucu 23 Ekim'de token sistemini öne aldı ([token kararı](decisions/design-tokens.md)). Sonra sürümlü dependency/library ve override.
3. Genel asset/image çözümü ve genişleyen görsel kapsam; paket bütünlüğü ve gerçek renderer çıktısı.
4. Platform semantics/assistive köprüleri ve kalan klavye/touch/ortam davranışları.

Her biri ayrı normatif inceleme ve teslimdir; ilk dört aşamaya tamamlanmış özellik diye eklenmez. GPU renderer hedefi ve ticari mobil yayın önkoşulu korunur; CPU pilotu yerine geçmez. Browser authoring SDK ve dış sohbet adapter’ları ortak API üstüne gelir; kayıpsız protokol dönüşümü varsayılmaz.

Kabul, farklı authored tasarımlar ve yeni testlerin tabanda başarısızlığıyla gösterilir. İş/bellek sayıları ve süre dağılımları genel mimariyi ölçer; App hız bütçesi veya kaldırılan yeniden-kurma hattı geri getirilmez. Framework, App ve bakım kapıları ayrı çalışır. [Test rehberi](authoring-api-tests.md) gerçek koşuları bildirir; canlı model, native/insan kabulü, Git push ve public yayın ayrıca kalır.

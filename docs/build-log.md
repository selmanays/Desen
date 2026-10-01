# Build log

MVP'nin inşası sırasında yapılanların kısa kaydı. En yeni kayıt en üsttedir.

## 2026-10-02

**01:40 — Hızlı seçenek denetimi, kurucu ilkelerinin geri alınması ve 908 adımlık yeniden oynatma (çalışma dalı).**
- Kurucunun Codex dönemi röntgenini okuyunca yazdığı söz üzerine ("tüm bulgularını önerilerini uygula … vizyonumuzu ve hedefimizi koruyan, performansı bozulmamış MVP2") dal Codex başından (`d5ca4c4`) kuruldu. `AGENTS.md`'ye kurucu ilkeleri geri yazıldı; kurucunun vermediği "ilkeler çatışırsa kendin karar ver" kuralı çıkarıldı ([soru](founder-questions.md), [ders](lessons.md)).
- Her ham seçimi sınayan sınırsız tamamlanabilirlik araması, checker'daki üç prob bayrağı, 84 iç test ve 11 karar belgesi silindi (Codex başına göre −6,4 bin, +1,7 bin satır). Yerine hızlı tür ve yapı denetimi geldi ([karar](decisions/quick-option-check.md); 08 §8.6 madde 4). Çıkmaz mümkündür ve sayılır: 12 gerçek satırda 1200 rastgele yürüyüşün 167'si (yüzde 13,9) çıkmazda bitti, bitirilen her değer global geçerli. Numaralı konsolda `b`, deneme editöründe `Back` bir adım geri alır; `Cancel` taslağı iptal eder.
- 908 adımlık MVP 1 yeniden oynatması (905 geçerli adım, 3 tipli ret) seçeneklerle sonuna kadar geçti (release, test süresi 35 dk, 13 752 soru, 349 literal giriş, 446 ad, 0 kod girişi) ve çıkan package özgün playground'a eşit (editörün yazmadığı üç gereksiz `state.local` tipi hariç, 08 §8.10 madde 3). Oynatmanın bulduğu üç boşluk giderildi, her biri öncekinde kırılan bir testle korunur: `structure.example` örneğinin adı (`thing`) sembol sayılıp D1005 alıyordu, kardeş dalın `let` adı çakışma sayılıyordu, noktalı bir record key'i (`geometry.position`) ad olarak reddediliyordu. Test yardımcılarının eksikleri de giderildi; `DESEN_REPLAY_FROM=N` uzun oynatmada başarısız adıma bir dakikada ulaştırır.
- Hız (aynı konteyner, 5 tur dönüşümlü, medyan, ms): seçim geçişi main 21,8, Codex başı 13,6, bu dal 13,4; commit 112,7 / 96,3 / 88,8; playground'ı yeniden açma 59,4 / 57,2 / 52,4. Konteyner kurucunun Mac'inden yavaştır; mutlak bütçe (16 / 50 / 100 ms) Mac'te ayrıca ölçülür, bütçeler gevşetilmedi.
- Kapı (konteynerde): fmt, clippy `-D warnings`, `cargo test --workspace` (1822 geçti, 1 kırık: root olarak çalışırken macOS izin testi), wasm derlemesi, `cargo check -p desen-shell-macos --target wasm32-unknown-unknown`, altı node paketi, arşiv denetimi, üç UI yeniden kurma kanıtı (release, 642 sn) ve 908 adımlık yeniden oynatma geçti. Python 3.11'de iki üreteç denetimi (`gen_normalization`, `gen_math`) ve macOS izin testi `main`'de de aynı biçimde kırılır; ortam farkıdır. Eski kapıdaki 53 dakikalık test adımı 7 dakikaya indi.
- Canlı web: son wasm ile başsız Chromium'da deneme editörü (yeni proje, değer kurma, `Back`, `Cancel`, geçersiz literalin reddi, `Apply value`) ve playground (şablon açma, katman seçimi, Properties) çalıştı; konsolda hata yok. macOS penceresi bu Linux ortamında açılamaz; kurucunun Mac'inde elle denenir.
- Açık: H0 ve H4 insan kabulü; member yolunda uyan yaprağı olmayan gruba inmek çıkmazların büyük kısmıdır (115/167), önceden elemek ayrı iş; normatif checker'daki editör yardımcıları ([karar](decisions/quick-option-check.md)). Dalın `main`'e girmesi kurucunun elle denemesine ve açık onayına bağlıdır.

## 2026-10-01

**13:57 — Somut container tanığının arama sırası (çalışma dalı).**
- Sonlu record/map/list tanığı, aynı checker ve tür döngüsü işaretiyle derin member gezinmesinden önce denenir. Read/lambda/call devamları, `any` hint'leri ve public seçenekler korunur. Dil kuralı değişmedi; karar (kaldırıldı).
- Final 84 özel kontrol 1,05 sn geçti. Birebir test dosyası tam `f776b2b` ürününde derlendi: 83 geçti, yeni assertion beş yerine en çok dört gramer ziyareti beklediği için kırıldı (1,03 sn). Core all-target clippy 26,12 sn geçti; fmt/diff temiz. 662 arşiv dosyası test değişmeden önce byte eşit doğrulandı. İlk test aynı-tip okumayı kabul edip tabanda iki ziyaret bulduğu için değiştirilmiştir; bu ilk sonuç hız kanıtı değildir.
- Bağımsız `callable_port_review`: final kaynak/test sekiz hata türünde PASS; test/build çalıştırmadı. Kanıt: `structural-order/`. Önceki tam replay 75/908'e ulaştı ve 25 dakikayı aşınca yeni kodu derlemek için durduruldu; kabul sayılmadı. Yeni tam replay, toplu kapı, release ölçümleri, güncel canlı shell ve insan kabulü açık.

**13:06 — Hesaplanmış receiver ve açık member adı (çalışma dalı).**
- İndeks, çağrı ve record receiver’ları aynı typed kurucudan mevcut member navigasyonuna gider. Map/any alan adları NAME girişidir; keyword alanları korunur. Bind için aynı `$` kökü ve bildirilen hücre tipi denetlenir. Özel record adayları kendi seçilmiş alanlarıyla kapanır; public taslak açık kalır.
- Yedi public kontrol 12,31 sn, 83 mevcut özel kontrol 1,39 sn ve normatif örnek testi 0,46 sn geçti. Birebir canonical test, tam `5b97f61` kaynağında derlenip yedi assertion ile kırıldı (35,55 sn); 660 tracked dosya byte eşit. Fmt/diff temiz. Bağımsız `callable_port_review`: final kaynak/doc sekiz hata türünde PASS. Kanıt: `computed-read/`; [karar](decisions/computed-read-receivers.md).
- 08 §8.6.1 madde 3’te form listesi ve receiver/member NAME açıklaması birlikte güncellendi. Full replay ve clippy derlemeleri tamamlanmadan sona erdi; geçmiş sayılmadı. Tam entegrasyon, release, canlı shell ve insan kabulü açık.

**12:20 — Kapalı çağrının required argument'larını denetlemek (çalışma dalı).**
- Tamamlanmış Call'ın özel tanığı normal signature solver'ın gerçek argument'lar için `finish` sonucunu ister. Eksik `trim()` kapandıktan sonra başka record alanlarıyla onarılamaz. Açık çağrı ve optional signature argument'ını atlama aynı kalır; normal kaynak checker değişmedi.
- Final 83 özel kontrol 1,00 sn'de geçti. Birebir test dosyası tam `29cd0b4` kaynakta derlendi: 82 geçti, yeni eksik arite assertion'ı kırıldı (0,66 sn). Test dışındaki 659 arşiv dosyası byte eşit; fmt/diff temiz. Bağımsız `callable_port_review`, sekiz hata türünde final kaynak PASS. Kanıt: `closed-call/`; karar (kaldırıldı).
- Dil kuralı değişmedi. Bu ara aşama tam replay, entegrasyon kapısı, release veya insan kabulü değildir.

**11:46 — Bind için bildirilen hücre tipini korumak (çalışma dalı).**
- Bind argument'ı normal expression denetimi ve `$` kökü şartından geçer; optional bağlantı veya narrowing, son hücrenin bildirilmiş tipini değiştirmez. Ortak Member/Index çözümlemesi optional alias'ları açar; normal alan okuması optional sonucunu korur. Yazma izinleri ve R7002/R7012 kuralları değişmedi.
- Altı yeni public checker kontrolü, dokuz mevcut parameter kontrolü ve bütün normatif örneklerin testi geçti. Birebir final test dosyası tam `2d3edd3` kaynakta derlendi: iki kontrol geçti, dört regresyon assertion ile kırıldı (0,01 sn). 658 arşiv dosyasının byte eşitliği doğrulandı. Fmt/diff temiz. Bağımsız `product_docs` sekiz hata türünde final kaynak PASS; yakaladığı optional alias kusuru giderildi.
- 03 §4.3 madde 4 ve 05 §9 madde 4 aynı mevcut kuralı açıklar; [karar](decisions/declared-bind-types.md). Kanıt: `.work/review-evidence/mvp2-20260930/declared-bind/`. Aynı toplu koşudaki computed-read testleri uzun arama nedeniyle durduruldu; geçmiş sayılmadı. Tam replay, entegrasyon kapısı, release ölçümleri, güncel canlı shell ve insan kabulü açık.

**10:22 — Sonraki generic argument'ın gerçek kabul alanı (çalışma dalı).**
- Önceki T/U/K binding'i sonraki argument için kesin type sınırı olmaz; bound shape özel hint olarak kalır. N/M seçenekleri mevcut binder'ı kullanır; M ve tree N/R sınırları korunur. Bütün gerçek prefix ve tamamlanan satır aynı solver/checker yolundan geçer.
- Final 81 özel kontrol 0,70 sn, 10 public çağrı 26,73 sn, yeni normatif örnek dahil gerçek checker 0,08 sn ve clippy 24,27 sn geçti. Birebir test dosyası tam `746c4cf` ürününde derlendi: 79 geçti, iki yeni assertion kırıldı. 657 arşiv dosyasında test dışında fark yoktur; fmt/diff ve generator eşitliği temiz. İlk clippy çalışmasında geçici harness kaydı eksikti; kayıt geri konup final clippy geçti.
- Sekiz hata türünde bağımsız `callable_port_review`: final kaynak PASS. Kanıt: `generic-domains/`; [karar](decisions/generic-argument-domains.md). 05 §5.1, §14.3 örneği ve 08 §8.6 madde 10 birlikte açıklaştırıldı; sonraki incelemede genel cümle M'nin sabit kalan türünü dışlayacak şekilde daraltıldı. Open tanılaması 203,47 sn sonra somut computed receiver seçimi eksikliği bildirdi; kabul değildir. Tam replay, toplu kapı, hız, canlı shell ve insan kabulü açık.

**09:47 — Tamamlanmış ifadenin gerçek tanığını kullanmak (çalışma dalı).**
- Tamamlanmış Call/Text/Index/Unary/Binary aynı güncel checker context/scope ile doğrulanır; operandları yeniden aranmadan mevcut devamına verilir. Açık parçalar, Record/Control/Repeat ve public seçenekler korunur. Ölçülmüş yararı olmayan önceki sıralama denemesi geri alındı.
- Final 78 özel kontrol geçti; aynı test dosyası tam `9ffb806` ürününde derlendi: 77 geçti, yeni işlem sayısı assertion'ı kırıldı (üç yerine bir ziyaret). 656 arşiv dosyasında test dışında fark yoktur. 10 public çağrı 7,86 sn, normatif örnekler 0,08 sn ve clippy 26,51 sn geçti; fmt/diff ve generator eşitliği temiz.
- Sekiz hata türünde bağımsız `callable_port_review`: final kaynak PASS. Kanıt: `completed-values/`; karar (kaldırıldı). Dil kuralı değişmedi. Tam replay, toplu kapı, release ölçümleri, güncel canlı shell ve insan kabulü açık.

**09:03 — Ayrı MVP2 insan denemesi ve contract başlangıcı (çalışma dalı).**
- H0/H4 denemeleri ayrı listede, bütün işaretler boş. Boş proje smoke'u Tasks kabulünden ayrıldı; ekran rolü ve entry açık adımlar. İki binding, tek port ve editor/designed geçiş komutları somutlaştırıldı. MVP1 insan işaretleri değişmedi.
- `trials/tasks/seed.desen` mevcut Tasks contract'ını byte byte korur; manifestten yalnız entry çıkarıldı. Page/Thing/davranış yoktur. Güncel CLI checker geçti; canonical format uygulandı. Yeni artifact mevcut API'yi kullanır, yeni engine regresyonu veya insan kabulü değildir.
- Sekiz hata türünde bağımsız `product_docs`: final PASS, kaynak incelemesi. Kanıt: `human-plan/`. Tam replay, toplu kapı ve güncel canlı shell kabulü bekler.

**08:51 — Koşulun gerçek gramer prefix'i (çalışma dalı).**
- Koşulun test ve olumlu kol tanıkları yerleştirildikten sonra mevcut quote denetimi çalışır; onarılamayan interpolation quote'u sonraki kolu aratmaz. Gerçek AST, normalleşme, tür/scope ve interpolation dışındaki literal metin korunur. İlk sayı property fixture'ı doğru içerik metni fixture'ıyla düzeltildi.
- Final 75 özel kontrol 0,59 sn, 13 public control/action 18,68 sn, normatif örnekler 0,08 sn geçti. Aynı final test dosyası tam `19ca9ec` ürününde derlendi: 74 kontrol geçti, yeni assertion kırıldı (0,60 sn; yedi yerine üç tanık). 653 arşiv dosyasında test dışı fark yoktur. Core all-target clippy, fmt/diff ve generator eşitlikleri temiz.
- Sekiz hata türünde bağımsız `callable_port_review`: PASS, kaynak incelemesi. Kanıt: `conditional-grammar/`; karar (kaldırıldı). Dil kuralı değişmedi. Tam 908 adım, toplu kapı, release ölçümleri, canlı shell ve insan kabulü bekler.

**08:45 — Değişmeyecek metin sonucu (çalışma dalı).**
- Etkin metin formunun gerçek dış prefix'i erken denetlenir; kesin uyumsuz sonuç interpolation devamlarını aratmaz. Gelecek generic/variadic/lambda/tree bağları, açık `any` container'ları ve literal tarih normalleşmesi korunur. İlk normalleşme itirazı düzeltildi; kaynak checker değişmedi.
- 73 özel kontrol 0,58 sn, 10 public çağrı kontrolü 7,76 sn, normatif örnekler 0,08 sn geçti. Birebir final test dosyası tam `cb9588b` ürününde derlendi: 72 kontrol geçti, yeni assertion kırıldı (0,64 sn; eski arama dört tanık, güncel bir tanık). 652 arşiv dosyasında test dışı fark yoktur. Clippy, fmt/diff ve generator eşitlikleri temiz.
- Sekiz hata türünde bağımsız `callable_port_review`: PASS, kaynak incelemesi. Kanıt: `text-results/`; karar (kaldırıldı). Generic genişleme ve tarih testleri iki sürümde de geçen korumalardır. Durdurulan teşhis koşusu kabul sayılmadı. Tam 908 adım, toplu kapı, release ölçümleri, canlı shell ve insan kabulü bekler.

**07:39 — Gerçek codec ve sabit çağrı prefix’i (çalışma dalı).**
- Desteklenen text codec’leri genel metadata’dan özel tanıklar verir; JSON gerçek serializer’dan gelir. Tam unsupported format sabit present sonuç sayılmaz; optional seçim ve mevcut R7403 yolu korunur. Sabit sonuç gereken çağrı gerçek prefix gramerini sınar; state okuması/koşul sonradan sabit olmaz. Hole içeren literal normalleşmeleri açık kalır. İlk `any` proxy probu bağımsız incelemedeki geçerli `Number + Any` örneği nedeniyle geri alındı.
- Final 70 özel kontrol 0,58 sn, bütün 10 public çağrı kontrolü 7,52 sn, normatif örnekler 0,08 sn geçti. Clippy 14,70 sn, fmt/diff ve generator eşitliği temiz. Birebir final test dosyası tam `2c5eea1` ürününde derlendi: 66 kontrol geçti, dört yeni regresyon assertion ile kırıldı (66,77 sn); eski koşul araması 2.093 gereksiz tanık denedi. Arşivlenen 651 dosyadan yalnız test dosyasının değiştiği doğrulandı.
- Son gerçek-prefix kaynak için sekiz hata türünde `callable_port_review`: PASS. Kanıt: `codec-witnesses/`; karar (kaldırıldı). Schema 00 §15.2 ve schema 04 `parse` facet’i birlikte güncellendi. Tam 908 adım, toplu kapı, release ölçümleri, canlı shell ve insan kabulü bekler.

**06:26 — Generic symbol girişinin gerçek domain tanığı (çalışma dalı).**
- Symbol formu ve ad girişinin özel denetimi gerçek tür/sonuç ipucundaki yazılmış etiketleri dener. Named/list/map/record çözümü tekrar ziyaret edilen türde durur; fresh tanığı ve public ad listesi korunur. Girilen gerçek ad bütün checker’dan geçer; tanık tasarıma yazılmaz.
- Final 65 özel kontrol 0,40 sn, üç public symbol kontrolü 2,09 sn ve normatif örnekler geçti; clippy 25,07 sn, fmt/diff ve generator eşitliği temiz. Birebir biçimlenmiş test dosyası tam `a76f2bc` ürününde derlendi: 64 kontrol geçti, yeni generic domain regresyonu assertion ile kırıldı (0,48 sn). Fresh ad koruması iki sürümde de geçer.
- Sekiz hata türünde bağımsız `callable_port_review`: PASS, kaynak incelemesi. Kanıt: `symbol-witness/`; karar (kaldırıldı). Gerçek ilk derived list bütün metin, record ve sıralama lambda seçimleriyle 31,99 sn’de geçti. Bu tek satırın kanıtıdır; tam 908 adım, toplu kapı, release, canlı shell ve insan kabulü bekler.

**06:18 — Tamamlanamayacak metin quote’unu erken eleme (çalışma dalı).**
- Çağrı ve sequence’in gerçek prefix’i interpolation içindeki sabit text literal ve tırnak isteyen sabit record adını erken eler. Doğrudan literal segment, iç text’in normalleşmesi, Hole ve boş tuple/match devamları korunur. Bütün printer’la erken ret denemesi gerçek izle geri alındı; ilk inceleme PASS’i geçersizdir. Kaynak gramer ve final checker değişmedi.
- Final 63 özel kontrol 0,40 sn, printer koruması 0,00 sn, 13 public control 17,25 sn ve normatif örnekler 0,08 sn’de geçti. Aynı biçimlenmiş 63 test dosyası tam `0454632` ürününde derlendi: 62 kontrol geçti, yeni quote regresyonu assertion ile kırıldı (0,41 sn); dört yeni koruma iki sürümde de geçer. Clippy 26,01 sn, fmt/diff ve schema/katalog eşitliği temiz. Çağrı setindeki dokuz kontrol geçti; uzun literal-overload koşusu durduruldu ve geçmiş sayılmadı.
- Son quote-only kaynak için sekiz hata türünde bağımsız `callable_port_review`: PASS. Yerel kanıt: `call-grammar/`; karar (kaldırıldı). İlk derived replay 28,68 sn’de sonraki gerçek eksikliği bildirdi: generic record alanındaki symbol formu sunulmuyor. Bu ayrı aşamadır. Tam replay, toplu kapı, release, canlı shell ve insan kabulü bekler.

**04:59 — Eksik yapının gerçek prefix ile denetlenmesi (çalışma dalı).**
- Açık record'un özel ad/alan tanıkları yazılmış sonuç biçimini izler; yanlış bir alan diğer alanların bütün devamlarını aratmaz. Tipli record'un eksik required alanları ve açık match'in gelecekteki wildcard kolu özel probda Hole kalır. Aktif parça ve public seçenek listesi korunur; final kaynak checker gevşetilmez.
- Final 59 özel kontrol 0,40 sn'de geçti. Birebir dosya tam `b606d8b` ürününde derlendi: 52 kontrol geçti, yedi yeni regresyon assertion ile kırıldı (0,45 sn). Üç ek koruma iki sürümde de geçti. Son all-target clippy, fmt/diff ve iki generator kontrolü temiz. Geniş API kontrolünün bulduğu açık-match `!=` hatası da düzeltmeden sonra 1,51 sn'de geçti. Önceki 15 interface kontrolü 53,89 sn ve gerçek Desen tüketicisi 20,94 sn'de geçti; bunlar release hız kabulü değildir.
- Sekiz hata türünde bağımsız `callable_port_review`: PASS, son kaynak incelemesi `prefixes.rs` dahil. Yerel kanıt: `record-names/`; karar (kaldırıldı). Uzun constant-call koşusu durduruldu, geçmiş sayılmadı. Tam playground replay'inin çağrı araması, toplu kapı, release ölçümleri, canlı shell ve insan kabulü bekler.

**03:34 — Eksik çağrı ve hesaplanmamış özel değerin ayrılması (çalışma dalı).**
- Bir eksik çağrı artık yalnız kendi uyumlu overload prefix'ini erteler; ilgisiz tip hatası kalır. Bağlanmış sonuç türü, gerçek gelecekteki argument olasılıkları, sabit gramer, `none` ve uygulanmamış/ortam bağımlı çağrı sınırı ayrı korunur. Türü bilinen özel tanık, hesaplanmamış değeri yüzünden `any` yapılmaz. Literal içindeki D6203 yalnız completion probe'da ertelenir; normal kaynak denetimi değişmez.
- 49 özel kontrol 0,47 sn, 15 public kontrol 92,44 sn ve gerçek Desen tüketicisi 25,04 sn'de geçti. Final test dosyası tam `4a4eac5` ürününde derlendi: 45 kontrol geçti, dört yeni regresyon assertion ile kırıldı (0,81 sn); dört ek koruma iki sürümde de geçer. Normatif örnekler, clippy, fmt/diff ve schema/katalog eşitlikleri temiz. Bunlar optimizasyonsuz hedefli kontrollerdir; release hız kabulü değildir.
- Sekiz hata türünde bağımsız `callable_port_review`: PASS, kaynak incelemesi. Yerel kanıt: `unfinished-calls/`; karar (kaldırıldı). Gerçek replay önceki çağrı prefix'ini geçti; açık record'da alan adı tanığı araması hâlâ sürüyor. Durdurulan uzun koşu kabul veya taban kırılması sayılmadı. Toplu kapı, release ölçümleri, canlı shell ve insan kabulü bekler.

**02:37 — Kısa okuma ve binary prefix denetimi (çalışma dalı).**
- Özel tanık araması gerçek member okumalarını seviye seviye ve container/call kurmadan önce dener. Yol geçmişleri bağımsızdır. Binary prefix gerçek unresolved sağ operand korunarak dış ifadede sınanır; kesin uyumsuzlukta sağ taraf aranmaz. Kaynak `any` kuralları ve sunulan seçenekler değişmedi.
- 41 özel kontrol 0,43 sn, 15 public kontrol 49,14 sn ve gerçek Desen tüketicisi 20,57 sn’de geçti. Final 41 test dosyası tam `229637b` ürününde derlendi: 39 kontrol geçti, iki yeni regresyon assertion ile kırıldı (0,49 sn). Üç yeni koruma iki sürümde de geçer. Clippy, fmt/diff, normatif örnekler ve schema/katalog eşitlikleri temiz.
- Sekiz hata türüne bağımsız `callable_port_review`: PASS, kaynak incelemesi. Yerel kanıt: `read-prefix/`; karar (kaldırıldı). Tam replay hâlâ eksik dış çağrının ilgisiz tip hatasını ertelemesine takılıyor; bu ayrı incelenir. Toplu kapı, release ölçümleri, canlı shell ve insan kabulü bekler.

**01:38 — İç içe değer kurmada gerçek sonuç biçimi (çalışma dalı).**
- Dış sonuç ipuçları iç çağrı ve lambda boyunca korunur. Açık record tanıkları yalnız yazılmış türlerden gelir; her map değeri özgün eleman Hole’uyla denetlenir. Genel member okumaları, lambda-only `never` imzası ve gerçek sabit çağrının optional sonucunu daraltma sınırı korunur. Geçersiz conditional prefix ikinci dalı aratmaz.
- Final 36 özel kontrol 0,74 sn, 15 public kontrol 54,86 sn ve gerçek Desen tüketicisi 23,09 sn’de geçti (optimizasyonsuz hedefli koşular; release hız kabulü değildir). Normatif örnek kapısı, core all-target clippy, fmt, schema/katalog eşitlikleri temiz. Aynı 36 test dosyası tam `6c4dad2` ürün kaynaklarında derlendi: 26 koruma geçti, 10 yeni regresyon assertion ile kırıldı; timeout veya derleme hatası kanıt sayılmadı.
- Bağımsız sekiz hata türü kaynak incelemesi `callable_port_review`: PASS. Kanıt: yerel `result-shapes/`; karar (kaldırıldı). Dil kuralı değişmedi; 08 §8.6’nın tamamlanabilir seçenek şartı uygulanır. Tam 908 adımlı playground replay’i henüz geçmedi; toplu kapı, release ölçümleri, canlı shell ve insan kabulü bekler.

## 2026-09-30


**23:49 — Tipli parameter, persistence ve custom event kurma (çalışma dalı).**
- Üç bildirim mevcut değer kurucusunu kullanır; taslak atomik kalır. Required/optional/bind, payload record ve gerçek local/benzersiz persistence key kuralları checker’dan gelir. İç içe sabit çağrı tamamlanabilirliği, kapsam ve type denetimini koruyan özel sonuç probuyla düzeltilir.
- Final 15 public kontrol 38,74 sn, 26 özel builder kontrolü 0,07 sn ve gerçek Desen tüketicisi 19,52 sn’de geçti. Normatif örnekler, clippy/fmt ve schema/katalog eşitlikleri temiz. Birebir 12 public regresyon, tüketici ve beş uyumlu özel regresyon tam `3f167e3` ürün kaynaklarında derlenerek assertion ile kırıldı. Üç public koruma kontrolü ve owner/context kontrolü iki sürümde de geçti; yeni özel API’leri sınayan dört ek kontrol için taban kırılması iddia edilmez.
- Sekiz hata türü için bağımsız `file_stage_review` (bildirimler) ve `callable_port_review` (tamamlanabilirlik): PASS. Kanıt: yerel `declaration-values/`; karar (kaldırıldı). Tam playground replay’i, toplu kapı ve insan kabulü ayrıca bekler.

**22:18 — Uygulanmamış embedded capability sınırı (çalışma dalı).**
- `structure.package` configuration key’leri ile invoked/requested handler’ları (capture/listen dahil) mevcut R7403 yükleme kapısından reddedilir. Düzenlenebilir belge, forced örnekler ve aynı adlı sıradan veri korunur; runtime spread’in mevcut R7015 kuralı ikinci kez yazılmaz.
- Dört yeni regresyon güncel kaynakta geçti ve 8c46a2e ürün kaynaklarında derlenerek assertion ile kırıldı. İki koruma kontrolü hem tabanda hem güncel kaynakta geçti; bunlar yeni hata iddiası değildir. Normatif örnekler, clippy, format ve üretici eşitlikleri geçti.
- Bağımsız sekiz hata türü incelemesi `archive_codec_review`: PASS. Kanıt: yerel `embedded-capability-refusal/`. [Karar](decisions/embedded-capability-refusal.md); MVP2’nin toplu kapısı ve insan kabulü ayrıca bekler.

**17:47 — Trial editöründe gerçek arşiv aç/kaydet (çalışma dalı).**
- Bütün eylemler sıradan `.dsn` tasarımıdır; genel file handle ve codec API’lerini kullanır. Check hatalı belge düzenlenir, parse hatalı dosya byte’ları korunur; aynı package’ın gerçek son parsed/saved snapshot’ı salt okunur katkı verir.
- Sekiz pointer/metin testi 13,33 sn’de geçti; norm örnekleri, core clippy/fmt ve canonical `.dsn` kontrolü temiz. Engine davranışı eklenmedi; aynı mevcut parent engine’de çalışan yeni ürün artifact’inin kanıtıdır (prototip kararındaki ayrım).
- Sekiz hata türüne bağımsız file_stage_review: PASS. İncelemenin bulduğu partial-open, path çakışması ve son iyi sürüm eksikleri giderildi. Canlı shell panelleri, tam entegrasyon kapısı ve H0/H4 insan kabulü bekliyor.

**17:03 — Dosya map’i için genel archive codec’i (çalışma dalı).**
- `archive-files`/`unarchive-files` mevcut DSNPKG1 codec’ini kullanır; asset/vendor/embedded byte’ları korunur. Opak dosya boş içerik sayılmaz. İçerik determinizmi ile yeni file referansının kimliği ayrı tanımlandı.
- Final 5 çekirdek testi 0,01 sn, 2 gerçek tasarım/typed-call testi 0,17 sn; 99 norm örneği, clippy, formatter ve iki generator geçti. Aynı 7 test tam `1dfbb96` tabanında derlenerek assertion ile kırıldı.
- Sekiz hata türü için bağımsız `archive_codec_review`: PASS. Yerel kanıt: `.work/review-evidence/mvp2-20260930/archive-codecs/h1-*`. Tam kapı, editor dosya UI’si ve H0/H4 insan kabulü ayrı bekliyor.

**15:07 — Genel file.save için binary içerik (çalışma dalı).**
- `content: text | file` gerçek byte’ları mevcut request/handle yoluyla kaydeder; erişilemeyen byte’lar R7005’tir. Shell protokolü değişmedi.
- 10 sistem dosyası testi ve normatif örnekler, core clippy/fmt geçti. Final iki test `1dfbb96` tabanında derlenip `text?`/`file` checker assertion’ında kırıldı; taze derleme kaydı korundu.
- Sekiz hata türünde bağımsız file_stage_review: PASS. İncelemenin bulduğu iki eski kapsam cümlesi ve R7005 tablosu birlikte düzeltildi.

**15:01 — Biçimli metin argümanlarının tamamlanabilirliği (çalışma dalı).**
- Options facet'indeki genel `text format iso-time` metadata'sı gerçek codec tanığını özel aramada kullanır; tasarımcının metni aynen kalır, kaynakta örnek değer üretilmez.
- Dört initializer, 16 özel builder ve bütün normatif örnek kontrolleri geçti; core clippy/fmt ve şema/katalog eşzamanlaması geçti. Birebir yeni test `8649e07` tabanında `time` seçeneği eksikliği assertion'ıyla kırıldı.
- Sekiz hata türüne bağımsız callable_port_review: PASS. Son toplu kapı ve insan kabulü bekliyor.

**14:46 — Tam arşivi normal shell’de çalıştırma yolu (çalışma dalı).**
- `trial.sh editor/designed` yalnız 8000’i kullanır; `prepare` canlı listener açmaz. Tasarımcının bütün arşiv byte’ları ve açık binding dosyası aynen korunur; taze staging eski girdiyi ezmez.
- Script 32 ve gerçek archive helper 3 test geçti; final yeni dört script/üç helper testi `1dfbb96` tabanında assertion ile kırıldı. CLI clippy/fmt geçti. Checker bozuk tasarımı, gerçek codec bozuk arşivi reddeder.
- Sekiz hata türüne file_stage_review: PASS; incelemede bulunan staging ve zayıf base assertion düzeltildi. Tam kapı/canlı açılış/H0–H4 insan kabulü ayrı bekliyor.

**14:42 — Container argument alternatifleri (çalışma dalı).**
- Overload’ın record/list alternatifleri kaynak union’ına zorlanmadan korunur. Aynı form altındaki bütün gerçek biçimler seçilebilir; checker imzaları değişmedi.
- Birebir iki final test `62970a1` tabanında formun bulunamamasıyla kırıldı; güncel iki özel test, beş dinamik alıcı testi (0,11 sn), ilgili çağrı/action/form testleri ve core clippy geçti. Taban için debug derleme yalnız bu nitel assertion kanıtında kullanıldı; hız kapısı release kalır.
- Sekiz hata türüne bağımsız callable_port_review: PASS. İlk testlerin yasak source union’ı oluşturma hatası incelemede düzeltildi; son tam kapı bekliyor.

**14:20 — Emit payload gramerinin seçeneklere taşınması (çalışma dalı).**
- 01 §6.9’daki record payload sınırı, tamamlanamaz çağrı/okuma araması başlamadan uygulanır. Record alanlarında iki form da korunur; engine’in grameri değişmedi.
- Birebir final özel test `4269af5` tabanında gerçek seçenek assertion’ında kırıldı; güncel test ve sekiz public Emit/Let testi geçti (0,00 / 0,23 sn). Dinamik alıcı çağrısının ayrı tamamlanabilirlik sorunu ve son kapı bekliyor.
- Sekiz hata türü için bağımsız inceleme: callable_port_review, PASS. Önceki grameri atlayan inceleme kabul kaydı olarak kullanılmadı.

**13:33 — Genel dosya açma/kaydetme (H1 önkoşulu, çalışma dalı).**
- `system.file.open/save` mevcut transaction ve handle yoluna bağlandı; native gerçek panel/yazma callback'leri, web gerçek writable API kullanır. Opak dosyanın eksik byte'ı tamamlanmaz; AST binary içerik yalnız mevcut byte snapshot'ı taşır.
- Core 8, web 9, native 11 kontrol ve clippy geçti. Başlangıç 8ba28c1'de core/web/native kontrolleri assertion ile kırıldı; sıkıştırılmış ilerleme regresyonu ayrıca düzeltme öncesi shell'lerde yanlış update'i yakaladı. Kanıt: `docs/mvp2-system-files.md`, yerel `system-files/` kayıtları. Son native dosyasının 11 senaryosu da 8ba28c1 ürün kaynaklarında derlendi ve ayrı çalıştırmalarda assertion ile kırıldı; kaynak farkı yalnız test harness kaydıdır. Final tekrar kanıtı 30 Eylül 21:58’de tamamlandı (`system-files/desen-system-files-native-base-final.log`).
- Sekiz hata türüne bağımsız `file_stage_review`: PASS. Tam birleşme kapısı ve yeni canlı panel/insan kabulü henüz yapılmadı; MVP1 insan işaretleri korunur.

Commit kimliği verilen MVP2 kayıtları, ayrı çalışma aşamalarının kanıtlarını sonradan tamamlar; saatleri integration commit saatidir. İlk taban kırılması ve hedefli test sonuçları ilgili commit ve inceleme kayıtlarından aktarılmıştır; bu belge işi testleri yeniden çalıştırmaz. Bağımsız inceleme ajan kabulüdür. MVP2’nin son toplu kapısı, B2 kabulü ve H0 insan oturumu bekliyor.

**09:59 — Numaralı konsolda handler key devamı (çalışma dalı).**
- Konsol gerçek key taslağını değer taslağına geçirir; yalnız son Apply belgeyi değiştirir. İptalde özgün export korunur.
- İki final test pre-KEY `9eba2af` tabanında gerçek seçenek assertion’larında kırıldı; bu kanıt handler seçeneğinin eklenmesini de kapsar. Core cache’i yeniden kurulduktan sonra 10 CLI testi ve clippy geçti. Önceki parent’taki CLI derleme hatası assertion kanıtı sayılmadı.
- Sekiz hata türü için bağımsız kaynak incelemesi: product_docs; engel yok. Norm kuralı değişmedi; tam workspace kapısı ayrı bekliyor.

**09:16 — Tasks ve bağımsız ikinci ekranın tipli replay’i (çalışma dalı).**
- Tasks’ın yapısı ve 21 davranış satırı yalnız gerçek seçenek/ad/literal girişleriyle kuruldu: 1.267 sorgu, 70 literal, 24 ad, 0 kod girişi. Bağımsız canonical fixture eşit; özgün kabul senaryosunun tüm tick/CPU çıktıları iki binding ile aynı.
- Final testler 5b13a1a ürününde geçti: Tasks 199,50 sn; Scorecard 1,42 sn. Scorecard 166 sorguda state/derived/text template ve gerçek pointer, semantics, glyph/CPU değişimini doğrular. Bu süreler hız bütçesi kabulü değildir.
- Birebir test kaynakları f05a1c2/02a9e7d tabanlarında gerçek `<event>`/`<text template>` seçenek assertion’larında kırıldı. Sekiz hata türü için bağımsız inceleme: mvp2_controls_audit; engel yok. Playground replay’i, H0 ve son kapı ayrı bekliyor.

**09:06 — Özel aritmetik test ön kontrolü (`5b13a1a`, çalışma dalı).**
- Eksik operandın olası sonuçları gerçek arithmetic/test ilişkisiyle sınanır; normal source D6203 tanısı ve gerçek any yolları korunur.
- f108fe9 tabanında assertion kırıldı; 83 hedefli test, clippy/fmt geçti. Sekiz hata türü için bağımsız inceleme: root; engel yok.

**08:49 — Dinamik Thing ID alıcısı (`8ba28c1`, çalışma dalı).**
- Text/text? ID aynı lexical kapsamda kurulur; ardından gerçek capability/üye/call metadata’sı kullanılır. Kimlik bulunmazsa gerçek none korunur.
- da27ac0 tabanında 5 API ve Desen tüketici assertion’ı kırıldı; 16 hedefli test, runtime A/B/missing/none tüketicisi, clippy/fmt geçti. Sekiz hata türü için bağımsız inceleme: root; engel yok.

**08:45 — Overload prefix argument geçerliliği (`5bb4556`, çalışma dalı).**
- Daha uzun imza, mevcut argument’ları gerçek parameter kapsamıyla kabul etmeden özel probe’u erteleyemez; kurtarma any kanıt sayılmaz.
- eea9a9f tabanında assertion kırıldı; 75 hedefli test, clippy/fmt geçti. Sekiz hata türü için bağımsız inceleme: root; engel yok.

**08:30 — Açık symbol literal kurucusu (`9d1b933`, çalışma dalı).**
- Açık symbol/any ve subject Match pattern’ı aynı ad girişini kullanır; kapalı enum ve inferred local kısıtı korunur. Tanık source’a yazılmaz.
- f05a1c2 tabanında 3 API ve tüketici assertion’ı kırıldı; 73 ilgili API/spec ve 30 bridge testi, clippy geçti. Sekiz hata türü için bağımsız inceleme: root; engel yok.

**08:12 — Lexical Let ve custom Emit kurucuları (`5df3e0c`, çalışma dalı).**
- Let kapsamı ve Emit payload’ı aynı action checker/tek Set modelindedir; required alanlar tasarımcı tarafından kurulur.
- 5a2a6a0 tabanında 8 API ve consumer assertion’ı kırıldı; 8 API ve gerçek runtime consumer geçti (115,32 sn); clippy temiz. Hız kabulü değil. Sekiz hata türü için bağımsız inceleme: root; engel yok.

**08:12 — Çağrı argument’ının probe tipi (`1a21384`, çalışma dalı).**
- Özel probe eksik argument’ı seçilmiş overload’ın gerçek parameter tipiyle sınar; normal source checker değişmez.
- 22c4847 tabanında assertion kırıldı; 74 probe/checker/call/operator/nested testi ve clippy geçti. Sekiz hata türü için bağımsız inceleme: root; engel yok.

**08:05 — Yinelenen seçenek köprüsü spec cümleleri (`5a7b834`, çalışma dalı).**
- 08 §8.6.1’deki iki soru/seçim/kurucu listesi tam key-aware kapsamla birleştirildi; hiçbir form veya terim kaldırılmadı.
- Gerçek checker’ın normatif örnek testi ve eski/yeni terim envanteri kontrolü geçti. Yalnız belge düzeltmesi; yeni regresyon yok. Sekiz hata türü için bağımsız inceleme: root; engel yok.

**08:05 — Tasks kabul senaryosunun paylaşılması (`d487544`, çalışma dalı).**
- Test yardımcısı package, binding ve ortamı çağırandan alır; aynı bütün tick çıktısı ve CPU piksellerini verir. Özgün senaryo değişmedi.
- Mevcut iki-backend kabulü 0,49 sn’de geçti; senaryo/input/backend bloklarının byte hash’leri aynı. Test refactor’u; yeni base-fail iddiası yok. Sekiz hata türü için bağımsız inceleme: root; engel yok.

**07:59 — Çözülmüş record event payload okumaları (`179bdd6`, çalışma dalı).**
- Event field metadata’sı korunur; diğer record/union alanları gerçek checker üyelerinden gelir ve gerekli narrowing ister.
- 3f39749 tabanında 3 assertion kırıldı; izole taban+düzeltme snapshot’ı ve clippy geçti. Sekiz hata türü için bağımsız inceleme: root; engel yok.

**07:59 — Tamamlanmış overload’ın probe sonucu (`485ced9`, çalışma dalı).**
- Daha uzun overload bulunması tamamlanmış geçerli çağrıyı eksik saymaz; gerçek eksik prefix ertelemesi korunur.
- 8461f19 tabanında assertion kırıldı; 73 probe/checker/call/operator/nested testi ve clippy geçti. Sekiz hata türü için bağımsız inceleme: root; engel yok.

**07:29 — Typed replay’de lambda adlarının kanıt sınırı (`6722091`, çalışma dalı).**
- Yalnız bound lambda adları karşılaştırmada eşlenir; diğer adlar/değerler aynı kalır. Source introspection eşitliği veya MVP1 byte kapısı gevşetilmez.
- Ayrı karar belgesi; yeni ürün testi yok. Capture/referans karşı örnekleri ve gerçek runtime/çizim kanıtı B2’de gerekli. Sekiz hata türü için bağımsız inceleme: root; engel yok.

**07:29 — Kısmi aritmetiğin gerçek sonuç kısıtı (`d8b21fa`, çalışma dalı).**
- Bilinen operand ve hole, çevrenin beklenen tipine tamamlanamıyorsa ortak checker ilişkisi erken eler; normal kaynak diagnostic’i değişmez.
- 757d522 tabanında assertion kırıldı; 5 probe, 51 checker ve 16 call/operator/nested testi, clippy geçti. Sekiz hata türü için bağımsız inceleme: root; engel yok.

**07:28 — Optional parameter omission tüketicileri (`e9089ad`, çalışma dalı).**
- Canvas, expand, runtime ve editor aynı TypeEnv/None atanabilirliğini kullanır; eksik optional argument için değer yazılmaz.
- 8fe1a3d tabanında 4 assertion kırıldı; dört consumer ve beş checker regresyonu, clippy geçti. Sekiz hata türü için bağımsız inceleme: root; engel yok.

**07:28 — Genel handler key taslakları (`ae9cfa2`, çalışma dalı).**
- Filtreler, handle subscription, trigger ve custom/listener prefix’leri gerçek kapsamda kurulur; finish-key yalnız LineRef verir.
- 9eba2af tabanında son 9 assertion kırıldı; 9 yeni ve 14 mevcut bridge testi, clippy ve schema/katalog kontrolleri geçti. Sekiz hata türü için bağımsız inceleme: root; engel yok.

**07:24 — Açık record ve map değerlerini seçerek kurma (çalışma dalı).**
- `any` konumundaki record/list değerleri ve `map<T>` literal’leri aynı genel taslakta kurulur. Map key’i text, değeri gerçek item type’ıdır; join edilecek önceki record’lardan yalnız alan adları sunulur. Önceki match kolunun okuması kendi narrowing kapsamında çözülür.
- Architecture ajanı sekiz hata türünde bağımsız onay verdi; bulduğu scope açığı ayrı assertion ile kapatıldı. Dört API testi, sıradan Desen tüketicisi ve ilgili mevcut kurucu testleri geçti; clippy/fmt temiz. Dört test exact parent `50a58b6` tabanında assertion ile kırıldı; tüketici exact `9d6f80a` tabanında “Choice not offered” assertion’ını verdi. Tam kapı ve release ölçümleri toplu aşamada yapılacak.

**07:11 — Parameter alias’larının checker tüketicileri (`50a58b6`, çalışma dalı).**
- Entry, instance, navigation ve example omission aynı None atanabilirliğini kullanır; required alias gerekli kalır.
- 7cb27cf tabanında 4 assertion kırıldı; beş parameter regresyonu ve clippy geçti. Dependency resolver sınırı açık kaldı. Sekiz hata türü için bağımsız inceleme: root; engel yok.

**07:11 — Parameter optional alias kuralı (`61cb0eb`, çalışma dalı).**
- Alias zincirindeki optional ve authored any aynı D3010 kuralını kullanır; çözülemeyen ad uydurma optional sayılmaz.
- a3101c9 tabanında Maybe assertion’ı kırıldı; required/no-default/unknown karşı örnekleriyle regresyon ve clippy geçti. Sekiz hata türü için bağımsız inceleme: root; engel yok.

**06:58 — İmkânsız değer biçimlerini erken eleme (`3761514`, çalışma dalı).**
- Record/list biçimi ve gerçek eksik çağrı imzası whole-property checker ile yoklanır; diagnostic mesajına göre ikinci solver kurulmaz.
- 9eba2af tabanında 4 assertion kırıldı; 131 test ve clippy geçti. Korunan nested map/sum senaryosu değişmeden 0,88 sn’de geçti. Sekiz hata türü için bağımsız inceleme: root; engel yok.

**06:34 — Tekrar, indeks ve metin şablonu (`9d6f80a`, çalışma dalı).**
- Structure.each kaynak/alias/inline key’i ve index/text parçaları aynı modeldedir; tür ve kapsamı checker belirler.
- 9eba2af tabanında 5 API ve tüketici assertion’ı kırıldı; repeat/call/declaration/alias/control ve consumer testleri, clippy geçti. Sekiz hata türü için bağımsız inceleme: root; engel yok.

**06:23 — Tasks yapısal replay için bağımsız oracle (`02a9e7d`, çalışma dalı).**
- Canonical beklenen kaynak ayrı static fixture’dır; production cover helper beklenen sonucu üretmez. 173 kurulan/21 kalan satır sınırı korunur.
- 9eba2af tabanında assertion kırıldı (71,41 sn); yeni bağımsız karşılaştırma geçti (40,88 sn). Sekiz hata türü için bağımsız inceleme: product_docs; engel yok.

**06:16 — Tam property probe’unda lexical kapsam (`9eba2af`, çalışma dalı).**
- Property AST’si kendi lambda/dal kapsamını kurar; aktif hole local’leri ikinci kez eklenmez. Declaration belgesi ve initializer index’i korunur.
- 4e731ee tabanında doğrudan ve nested assertion kırıldı; 10 call ve 9 declaration geçti. Uzun kanıt sonraki shape aşamasında tamamlandı. Sekiz hata türü için bağımsız inceleme: root; engel yok.

**06:15 — Seçenek sorgusunda ortak checker hazırlığı (`985d9e4`, çalışma dalı).**
- Model ve immutable engine type’ları paylaşılır; özel kapsamlar ayrı kalır. Var olan bütün seçenekler ve bütçeler korunur.
- b8ed946 tabanında 4 assertion kırıldı; checker 64, typed API 51 ve bridge 13 geçti. Süre değil hazırlama/arama sayıları ölçüldü. Sekiz hata türü için bağımsız inceleme: root (30 Eylül 08:41 yeniden kaynak incelemesi); engel yok.

**06:12 — Control flow, Invoke ve Reload kurucuları (`27a9231`, çalışma dalı).**
- If/Match, pattern çeşitleri, named contract Invoke ve gerçek source Reload aynı taslaktadır. Boş action listesinin uyarısı seçeneği geçersiz kılmaz.
- 62191d8 tabanında 13 API ve tüketici assertion’ı kırıldı; 14 yeni ve ilgili mevcut testler, clippy geçti. Sekiz hata türü için bağımsız inceleme: root; engel yok.

**05:27 — Named Match pattern kapsamı (`3914374`, çalışma dalı).**
- Optional ve finite primitive sınıflandırması mevcut alias genişletmesini kullanır; named object coverage bilgisi korunur.
- 5a4add9 tabanında 3 assertion kırıldı; yalnız bu checker düzeltmesini taşıyan snapshot’ta üçü geçti. Sekiz hata türü için bağımsız inceleme: root; engel yok.

**05:22 — Koleksiyon ve interpolation alias’ları (`9ee210c`, çalışma dalı).**
- List/map ve optional alias’ları tekrar/indeks öncesinde çözülür; primitive alias interpolation’da asıl tipini korur.
- fbe332c tabanında D2406/D2506/D2504 assertion’ı kırıldı; regresyon, 51 checker testi ve clippy geçti. Sekiz hata türü için bağımsız inceleme: root; engel yok.

**05:12 — Üç declaration değerinin kurucusu (`b8ed946`, çalışma dalı).**
- Local, derived ve binding entry’leri aynı taslakta ad/tür/ifade seçer; önceki initializer kapsamı özel belgede gerçek checker ile korunur.
- 5a4add9 tabanında 8 API ve bir bridge assertion’ı kırıldı; 8 API, son 13 bridge, clippy ve fmt geçti. Sekiz hata türü için bağımsız inceleme: root; engel yok.

**05:03 — Canlı backend denemesinin durum kaydı (`8bbd4be`, çalışma dalı).**
- Web/macOS’ta iki binding biçimi ve web hata/yeniden deneme kontrolü kaydedildi; eski proje byte ve archive hash’i geri dönüşte aynı kaldı.
- Canlı runtime 5a4add9; belirlenimli tick/piksel kabulünden ayrı kanıt. B2, H0 ve son toplu kapı bekliyor. Sekiz hata türü için bağımsız inceleme: mvp2_controls_audit; engel yok.

**04:56 — Loopback denemesinde DNS beklemesi (`0a1d0d8`, çalışma dalı).**
- Sayısal loopback adresi reverse DNS’e sokulmadan aynı HTTP listener başlar; ek port açılmaz.
- 9027687 tabanında DNS çağrısı assertion’ı kırıldı; 28 portsuz test ve gerçek 8000 HEAD/GET kontrolü geçti. Sekiz hata türü için bağımsız inceleme: mvp2_controls_audit; engel yok.

**04:53 — Konsola package resources aktarımı (`9027687`, çalışma dalı).**
- Konsol gerçek Folder ile Editor kurar; seçilen font ve export edilen asset’in özgün byte’ları aynı snapshot’tan gelir.
- fbe332c tabanında font seçimi assertion’ı kırıldı; 8 executable test ve clippy geçti. Sekiz hata türü için bağımsız inceleme: product_docs (30 Eylül yeniden kaynak incelemesi); engel yok.

**04:45 — Gerçek package font envanteri (`fbe332c`, çalışma dalı).**
- Ayrılmış family’ler, package ve doğrudan dependency fontları aynı checker süzgecinden geçer; immutable resources taslak baseline’ında korunur.
- 041a4aa tabanında 5 assertion kırıldı; alias/checker/package/bridge testleri ve clippy geçti. Renderer kapsamı genişlemedi. Sekiz hata türü için bağımsız inceleme: root; engel yok.

**04:24 — Konsol yanlışlarının ders kaydı (`5a4add9`, çalışma dalı).**
- İki ayrı tamamlanmış komutu birleştirme ve tüketilmiş legacy dosyayı attachment olarak tutma hataları lessons’a işlendi.
- Belge aşaması; yeni ürün testi veya dil kuralı yok. Kaynak ve davranış kanıtları bağımsız incelendi. Sekiz hata türü için bağımsız inceleme: architecture_code; engel yok.

**04:23 — Çağrı ve lambda kurucuları (`55fbad2`, çalışma dalı).**
- Call ve callable read aynı imza denetimini kullanır; lambda adları normatif `x<n>`/`i<n>` olur. İmza default’u kaynağa yazılmaz.
- 26bc816 tabanında 10 API ve bir tüketici assertion’ı kırıldı; 53 kurucu, 50 checker ve 12 bridge testi, clippy geçti. Sekiz hata türü için bağımsız inceleme: root; engel yok.

**04:23 — HEAD hata cevabında gövde yokluğu (`f59721c`, çalışma dalı).**
- Başarılı ve reddedilmiş HEAD cevapları aynı JSON writer’dan yalnız header üretir; GET/POST gövdeleri korunur.
- 6ea8b2b tabanında 3 wire assertion’ı kırıldı; 27 portsuz test geçti. Sekiz hata türü için bağımsız inceleme: root (30 Eylül 08:41 yeniden kaynak incelemesi); engel yok.

**04:23 — Tasks ve API için tek origin (`d9ef6b7`, çalışma dalı).**
- Web dosyaları ve demo API tek 8000 listener’ını kullanır; prepare sunucu açmaz. Paylaşılan archive slotunun yedeği açıkça gereklidir.
- dd729f4 tabanında 8 assertion kırıldı; 24 portsuz Python ve 10 core testi, archive byte karşılaştırması geçti. Sekiz hata türü için bağımsız inceleme: root (30 Eylül 08:41 yeniden kaynak incelemesi); engel yok.

**04:06 — Tasks için iki CLI diagnostic biçimi (`b712dc8`, çalışma dalı).**
- Text ve JSON checker çıktıları tam boş diagnostic ister; eski üç R7403 beklentisi runtime desteğine göre kaldırıldı.
- 26bc816 tabanında iki assertion gerçek R7403 ile kırıldı; güncel checker ve spec örnekleri geçti. Sekiz hata türü için bağımsız inceleme: mvp2_controls_audit; engel yok.

**04:06 — Canlı referanslar sabit değer değildir (`cfea468`, çalışma dalı).**
- SourceRef ve HandleRef, container içine konulunca da ortak sabitlik denetiminden geçmez; sayısal sıfır geçerli kalır.
- 9a87daf tabanında nested-reference assertion’ı kırıldı; düzeltmeyle geçti. Sekiz hata türü için bağımsız inceleme: architecture_code; engel yok.

**04:06 — Konsolda canonical export ve tek eksen (`5949401`, çalışma dalı).**
- Tüketilen legacy kaynaklar FileKind ile ayrılır; x/y değişikliği gerçek tek Place komutundan oluşur, asset byte’ları korunur.
- c8ded90 tabanında iki assertion kırıldı; 7 executable test ve clippy geçti. Sekiz hata türü için bağımsız inceleme: root (30 Eylül 08:41 yeniden kaynak incelemesi); engel yok.

**04:06 — Numaralı seçenek konsolu (`b4d776b`, çalışma dalı).**
- Konsol aynı Query/Pick/taslağı kullanır; yalnız literal/ad girişi serbesttir. Uygulama ve export açıktır, iptal belgeyi değiştirmez.
- 26bc816 tabanında 5 executable assertion kırıldı; 5 test ve clippy geçti. H0 insan oturumu bekliyor. Sekiz hata türü için bağımsız inceleme: root (30 Eylül 08:41 yeniden kaynak incelemesi); engel yok.

**04:06 — Tasks’ın tam package kabulü (`52d98fb`, çalışma dalı).**
- Sunum değerleri tasarımda açık yazıldı. İki backend biçiminin bütün tick çıktıları ve CPU pikselleri aynı senaryoda karşılaştırılır.
- 75ad967 tabanında iki R7019 assertion’ı kırıldı; 6 hedefli test ve clippy geçti. Sekiz hata türü için bağımsız inceleme: product_docs (30 Eylül yeniden kaynak incelemesi); engel yok.

**03:54 — Contract action handle yaşam döngüsü (`db66ac1`, çalışma dalı).**
- Invoke, cancellation, terminal cevap, refreshes ve reference ömrü transaction düzenine bağlandı; ordinary record handle’a dönüşmez.
- 1c1ace0 tabanında 11 assertion kırıldı; 11 handle ve 15 source testiyle mevcut runtime/eval/compiler testleri geçti. Sekiz hata türü için bağımsız inceleme: root (30 Eylül 08:41 yeniden kaynak incelemesi); engel yok.

**03:53 — Source cevabında state sınırı rollback kanıtı (`87d72f6`, çalışma dalı).**
- LIVE_CELLS’i aşan cevap önceki source alanlarını korur; açık reload ile yeni cevap alınır. Ürün kodu değişmedi.
- f884555 tabanında public Engine assertion’ı kırıldı; 1c1ace0 üzerinde geçti. Sekiz hata türü için bağımsız inceleme: root (30 Eylül 08:41 yeniden kaynak incelemesi); engel yok.

**03:53 — Contract source yaşam döngüsü (`f153d19`, çalışma dalı).**
- Source kimliği, gerçek mount ömrü, argüman değişimi, reload, bayat cevap reddi ve transaction rollback ortak runtime yolunda işler.
- f884555 tabanında 14 public Engine assertion’ı kırıldı; 14 yeni ve mevcut canvas/runtime/compiler/eval testleri geçti. Sekiz hata türü için bağımsız inceleme: root (30 Eylül 08:41 yeniden kaynak incelemesi); engel yok.

**03:52 — Native bindings yükleme (`6d1baa1`, çalışma dalı).**
- Seçilen binding’in gerçek byte’ları bütün archive adaylarına aktarılır; okunamayan dosya pencere açılmadan reddedilir.
- 22545c8 tabanında 5 assertion kırıldı; 112 unit, AppKit ve 5 binding testi, clippy geçti. Sekiz hata türü için bağımsız inceleme: root (30 Eylül 08:41 yeniden kaynak incelemesi); engel yok.

**03:52 — Native HTTP taşıması (`b28222a`, çalışma dalı).**
- NSURLSession gerçek response task’larını ortak session kuyruğuna verir; timeout, cancellation ve geç callback ömrü korunur.
- f884555 tabanında 7 assertion kırıldı; 112 native unit testi, AppKit ve 7 portsuz transport testi, clippy geçti. Sekiz hata türü için bağımsız inceleme: root (30 Eylül 08:41 yeniden kaynak incelemesi); engel yok.

**03:52 — Tipli unary ve binary operatörler (`4abfa53`, çalışma dalı).**
- Operandlar gerçek checker ile kurulur; and/or sağ tarafı doğru dal olgularını taşır. Özel tanıklar kaynağa girmez.
- 10f624c tabanında 5 API ve tüketici assertion’ı kırıldı; 43 kurucu ve 11 bridge testi, clippy geçti. Sekiz hata türü için bağımsız inceleme: root; engel yok.

**03:51 — Okuma navigasyonunun Desen köprüsü (`cb4efcc`, çalışma dalı).**
- Read seçimi ve terminal değer ayrı kalır; tüketici event ve daraltılmış record okumalarını kurup çalıştırır.
- 7ca60d7 tabanında tüketici `<read>` assertion’ı kırıldı; 10 bridge testi ve clippy geçti. Sekiz hata türü için bağımsız inceleme: root; engel yok.

**03:51 — State action’larının Desen köprüsü (`149d0ce`, çalışma dalı).**
- Mevcut set/toggle/increment biçimleri aynı kayda aktarılır; sıradan Desen tüketicisinin ürettiği tasarım click ile state değiştirir.
- a586a5a tabanında tüketici assertion’ı kırıldı; 9 bridge, 6 action ve 2 container testi geçti. Sekiz hata türü için bağımsız inceleme: root; engel yok.

**03:50 — Desen seçenek ve taslak köprüsü (`b2dbdee`, çalışma dalı).**
- Altı saf function aynı Query/Choice/ValueDraft’ı açar; baseline, source ve her adım yeniden doğrulanır. Yalnız run-command yazar.
- a7797a6 tabanında 8 assertion kırıldı; 8 bridge ve 28 schema testi, clippy ve üreticiler geçti. Sekiz hata türü için bağımsız inceleme: root; engel yok.

**03:49 — Mode-group ve alias altında okuma (`047a4b4`, çalışma dalı).**
- Navigasyon schema child’larını izler; terminal okuma yine checker tarafından süzülür.
- 6ed97de tabanında geçerli geometry.position.x okumasının seçenek assertion’ı kırıldı; düzeltmeyle geçti. Sekiz hata türü için bağımsız inceleme: product_docs; engel yok.

**03:49 — Kapsamlı üye okumaları (`91b5c74`, çalışma dalı).**
- Receiver navigasyonu kaynak yazmaz; gerçek property/event kapsamı, narrowing ve kendi leaf’ini okuma sınırı korunur.
- 8d79023 tabanında 5 assertion kırıldı; yeni ve mevcut draft/action/container testleri geçti. Sekiz hata türü için bağımsız inceleme: product_docs; engel yok.

**03:49 — Optional sayısal alias zinciri (`ce4e111`, çalışma dalı).**
- Alias ve optional dış katmanları aynı cycle guard ile çözülür; inline ve named optional hedefler eşdeğerdir.
- 36cfef5 tabanında Maybe assertion’ı kırıldı; 7 action testi ve clippy geçti. Sekiz hata türü için bağımsız inceleme: root (30 Eylül 08:41 yeniden kaynak incelemesi); engel yok.

**03:49 — Increment için sayısal alias’lar (`5dac047`, çalışma dalı).**
- Sayısal alias hedefleri ortak TypeEnv üzerinden kendi gerçek operand tipini kullanır.
- e158eb3 tabanında increment seçimi ve D2501 assertion’ları kırıldı; 6 action testi ve clippy geçti. Sekiz hata türü için bağımsız inceleme: root (30 Eylül 08:41 yeniden kaynak incelemesi); engel yok.

**03:49 — State yazma action’ları (`4c3d7d1`, çalışma dalı).**
- Set, toggle, açık miktarlı increment ve action listesi aynı taslakta lexical hedef seçer.
- f053251 tabanında 5 assertion kırıldı; 5 yeni test, gerçek click sonucu ve ilgili eski testler geçti. Sekiz hata türü için bağımsız inceleme: root (30 Eylül 08:41 yeniden kaynak incelemesi); engel yok.

**03:49 — Kurulan container içinde reaktif ifadeler (`ca7134c`, çalışma dalı).**
- Plain veri ile expression node ayrımı korunur; list/record içindeki okumalar gerçek state değişiminde yeniden hesaplanır.
- a7797a6 tabanında iki runtime assertion kırıldı; ikisi ve 23 kurucu testi, clippy geçti. Sekiz hata türü için bağımsız inceleme: root (30 Eylül 08:41 yeniden kaynak incelemesi); engel yok.

**03:49 — İlk tipli record/list/koşul taslakları (`f13d587`, çalışma dalı).**
- Ara seçimler belge dışında kalır; gerçek checker’dan geçen tamamlanmış taslak tek Set üretir.
- b342cfe ürün tabanında 5 assertion kırıldı; 18 builder, 5 form ve 54 editor testi, clippy geçti. Sekiz hata türü için bağımsız inceleme: architecture_code; engel yok.

**03:46 — Gerçek metin sınırlarıyla otomatik ayıklama.**
- Taşan metnin gerçek glyph sınırları kullanılır; tasarımcıya kırpma ayarı ekletmeden görünmez satırlar ayıklanır. CPU tam çizim ve hit karşılaştırması aynı sonucu zorunlu tutar. Ölçülmemiş alt öğenin semantics geometrisi `none` kalır; gerçek kaydırma onu ölçüp görünür yapar.
- Root ve ayrı controls ajanı sekiz hata türünü inceledi. Yeni ayıklama ve boş semantics assertion'ları eski tabanlarda kırıldı. Spec'in değişen bütün geometri cümleleri commit gövdesinde listelenir; ilke dengesi ayrı karar belgesindedir.
- Tam kapı geçti: workspace, üç arayüzden yeniden kurma testi (470,27 sn), WASM/macOS ve 171 JS testi. Sakin release medyanları seçim 5,04 ms, değer kaydetme 46,91 ms, yeniden açma 23,88 ms; sınırlar değişmedi. Canlı web/macOS'ta template örnekleri, layer seçimi ve Properties kaydırması geçti. Kayıtlı proje önceden yedeklendi.

**02:52 — Bütün örnek package'ları için zorunlu geçerlilik.**
- Optional boolean gözlemleri örnek kaynaklarda ve replay tablolarında açık karşılaştırılır. Eski satır kapsam testi hatalı package'ı atlayabiliyordu; yeni test bütün örnek package'larının checker'dan hatasız geçmesini zorunlu tutar. Mevcut satır sayısı eşiği değiştirilmedi.
- Architecture ajanı sekiz hata türünü bağımsız inceledi. Yeni assertion 1955400 tabanında D2303 ile kırıldı; güncel kaynaklarla geçti. İlk örnek düzeltmesi toplu kapıdan geçti; son bütün örnek package testi ikinci toplu kapıda da geçti, metin ayıklamasının son kapısı ayrı sürüyor.

**02:52 — Spec örneklerinin gerçek checker kapısı.**
- Normatif dil ve genel dil belgesindeki 99 kod örneği gerçek checker'dan geçer; tam dosya, type ve kapsam gerektiren parçaların bağlamı açık fixture kayıtlarında tutulur. Bilinmeyen fence türü ve girintili örnek sessizce atlanmaz.
- Eski key("Enter") örnekleri açık press ile düzeltildi; düzenleme/drop izinleri ve approaching açıklaması güncel yokluk kuralıyla eşzamanlı hale getirildi. Bütün değişen cümleler commit gövdesinde listelenir.
- Root ajanının bağımsız incelemesi ilk tarayıcıda atlanan girintili örnekleri buldu; bu açık kapanınca sekiz hata türü onaylandı. Eski Enter ve girintili key örneği mutation testinde D2701 ile kırıldı; 99 örnek geçti. Toplu kapı `/tmp/desen-gate-review-fixes-final.log` içinde geçti.

**02:50 — Kurucu kararlarının ve kaçırılan kuralların kaydı.**
- Üç kararın kurucuya ait olduğu founder-questions'ta açık yazılır. Sekiz olay filtresinin örtük seçimi ve fill→fit dönüşümünün gözden kaçması lessons'a eklenir; mvp'nin eski ölçüm ve ayıklama durumu güncellenir.
- Root ajanı sekiz hata türünü bağımsız inceledi. Belge aşaması ürün davranışı değiştirmez; toplu kapı `/tmp/desen-gate-review-fixes-final.log` içinde geçti.

**02:50 — Sticky kenarlarının tasarımdan okunması.**
- Sticky için üst kenar seçen motor kararı kaldırıldı. Altı edge ve offset açık property'lerden gelir; edge eksikse ortak R7019 ilişki uyarısı verilir ve sticky yer değiştirmesi yapılmaz. Yazılmamış sayısal offset sıfır etki taşır, ham değer yazılmaz.
- Root ajanı sekiz hata türünü bağımsız inceledi ve onayladı. Beş regresyon eski tabanda kırıldı; schema/katalog, layout ve engine testleri geçti. Toplu kapı `/tmp/desen-gate-review-fixes-final.log` içinde geçti; hız bütçeleri son aşamada ölçülecek.

**02:50 — Yazılmamış focusable kararının kaldırılması.**
- `focusable` yoksa ham ve etkili değer atanmamış kalır; yalnız tasarımın açık `auto` seçimi editable text koşuluna göre çözülür. Statik erişilebilirlik denetimi dinamik bir input türünü uydurmaz.
- Root ajanı sekiz hata türünü bağımsız inceledi; üç regresyon önceki tabanda kırıldı, güncel core ve örnek kontrolleri geçti. Toplu kapı `/tmp/desen-gate-review-fixes-final.log` içinde geçti; genel süre ölçümleri son toplu aşamada.

**02:50 — Optional gözlemlerin ortak checker tipi.**
- Henüz ölçülmemiş 25 gözlem runtime ve canvas ile aynı optional type'ı taşır. Checker boş boolean için bir yön seçmez; tasarım karşılaştırmayı veya `??` dalını açıkça kurar. macOS örneğinin yazılmamış visible kısıtı `!= false` ile düzeltilir.
- Root ajanı sekiz hata türünü bağımsız inceledi ve onayladı. Üç yeni regresyon eski tabanda assertion ile kırıldı; readout, katalog ve schema kontrolleri geçti.
- Toplu kapı geçti (`/tmp/desen-gate-review-fixes-final.log`): workspace, üç UI yeniden kurma testi (700,77 sn), WASM/macOS ve 171 JS testi. Son metin ayıklaması ayrı aşamadır; süre bütçeleri toplu son kontrolden sonra ölçülecek.

**02:11 — Sticky altında ayıklama doğruluğu.**
- Sticky ancestor'ın henüz bilinmeyen son yerleşimi, görünür child'ın ekran dışı sayılmasına neden oluyordu. S7'nin genel kuralı uygulandı: dışarıda olduğu kanıtlanamayan alt ağaç korunur; iç scroller kendi koordinatını kullanır.
- İlke dengesi ve maliyeti [ayrı karar belgesinde](decisions/sticky-culling-proof.md) kayıtlıdır. Root ajanı sekiz hata türünü bağımsız inceledi; engel bulmadı. Yeni layout ve CPU/hit regresyonları eski tabanda assertion ile kırıldı.
- Tam kapı geçti: workspace, üç arayüzden yeniden kurma testi (634,78 sn), WASM/macOS kontrolü ve 171 JavaScript testi. Kanıt `/tmp/desen-gate-sticky.log` içinde; hız bütçeleri ayrı, son toplu doğrulamadan sonra ölçülecek.

**01:42 — Kısa ajan kuralları ve bağımsız aşama incelemesi.**
- `AGENTS.md` standart adıyla korundu; tarihçe ve durum ayrıntıları kaynak belgelere bırakıldı. Desen'in amacı genel arayüz tasarımıdır; editörün kendini kurması bunun kanıtıdır.
- İlke çatışmasını vizyon belgelerinden çözme ve gerekçeyi ayrı karar belgesine yazma; kural değişince eski spec cümlelerini commit gövdesinde listeleme kuralları eklendi. Her aşama tek konu olacak ve birleşmeden önce ayrı ajan sekiz hata türünü inceleyecek.
- Bağımsız inceleme: root ajanı sekiz hata türünü kontrol etti; ürün davranışı veya dil kuralı değişmedi. `git diff --check` temiz. Ürün testleri değişmedi; bu belge aşaması için tekrar çalıştırılmadı.

**00:55 — Ek manuel adımların kurucu kabulü.**
- Kurucu “manuel adım ok” diyerek önceki kabulün dışında kalan 16 yeni adımı ayrıca onayladı. Güncel kısa koşunun 74 adımı ve 18 görsel kontrol kabul kaydında işaretli.
- İnsan koşusu ve güncel durum belgeleri eşzamanlı güncellendi. Ürün kodu değişmedi; MVP2 değer kurucu taslağı ayrı kalır.

**00:49 — Bağımsız inceleme sonrası MVP1 tabanının düzeltmesi.**
- İlk yerleşim öncesi geometri `none`; ham property tipi optional. Gerçek controller gözlemleri üretilir, pointer/caret okumaları ilgili değişimde yenilenir. Desteklenen 54 readout ve desteklenmeyen 25 readout sınırı açık tutulur; gerçeklemediğimiz transform atamaları R7403 bildirir.
- S7 ayıklaması sıfır boyutlu öğenin taşan çocuklarını korur. Tam yerleşim referansıyla geometri, CPU pikselleri, input, bind, request ve diagnostic karşılaştırılır. Tembel mount ve üç modlu oracle bu aşamaya dahil değildir.
- Kurucunun kararları uygulanır: sekiz olay filtresinde düğme/phase açık yazılır; ortamsız kök fill/yüzde R7005 verir; yazılmamış özellik işlem yapmaz. Katalog şemadan üretilir ve diagnostic ayrıntısı birleştirmesi geneldir. Property adları korunur.
- `sh scripts/check.sh` geçti: workspace, üç tam arayüzden yeniden kurma testi (584,62 sn), WASM, macOS çapraz kontrol ve 171 JavaScript testi. Yeni regresyonların taban commit’te kırılması doğrulandı. Sıralı release medyanları seçim 7,58 ms / 16, commit 48,24 ms / 50, yeniden açma 23,66 ms / 100; commit sınırına yakın, bütçeler değişmedi.
- Yeni derleme web 8000 ve macOS’ta canlı denendi: boş Page, Thing ekleme, ad/ölçü düzenleme ve border eksikliği/tamamlama. Web’in mevcut Diagnostics penceresi ve macOS’un stderr kanalı aynı R7019 uyarısını verdi; açık kırmızı/solid/inside değerleriyle border çizildi.
- Kurucunun eski insan işaretleri korundu; 16 yeni adım işaretsizdir. MVP2 değer kurucu taslağı ayrı yerel commit’te korunur; bu düzeltme MVP2’nin tamamlandığı anlamına gelmez. Belgeler gerçek doğrulama kapsamıyla güncellendi.

## 2026-09-29

**22:10 — MVP1 düzeltmelerinin kabulü ve MVP2 başlangıcı.**
- Kurucu MVP2'ye başlamayı onayladı. Boş/çok köklü Page, bağımsız Template ve örnek başına ekran ortamı düzeltmeleri MVP2 tabanına alındı.
- Engine eksik tasarım değerini tamamlamıyor; gerekli eşlikçiler `requires` metadata'sından R7019 ile bildiriliyor. Padding gibi sayısal etkilerin sıfır katkısı ve onaylanan ortak etkileşim süreleri korunuyor. `scroll.virtualization` yerine mevcut S7 ayıklaması bütün scroller'larda otomatik.
- Son tam kapı geçti; üç arayüzden kendini kurma testi 480,26 saniyede tamamlandı. Release ölçümleri: seçim 5,82 ms, commit 46,98 ms, yeniden açma 24,95 ms. Yeni yokluk regresyonları taban commit'te kırıldı. Web 8000 ve macOS'ta border eksikliği/tamamlama canlı doğrulandı.
- Kurucunun 58 kısa adım ve 18 görsel kontrol işareti korundu; sonradan eklenen insan adımları açık bırakıldı. MVP2'nin ilk işi genel tipli değer kurucu; kontroller Desen tasarımıyla bu modeli kullanacak.

**15:59 — MVP 1: çizilen ekranın ortamı örneğe ait.**
- Kurucu örnek başına ekran ortamını seçti. `desen::Example.environment` type’ı, checker ve compiler desteği eklendi. `expand` önce örneğin, sonra scope’un ortamını uygular; viewport dış pencereden veya dıştaki çizimden devralınmaz.
- `expand` kökteki `fill`, yüzdeli boyut ve min/max boyutlarını örneğin viewport’unda çözer. Child’lar kendi parent’larına göre yerleşir, kaynak geometry korunur. Viewport yokken kök `fill` `fit` olur; viewport okumaları ve yüzdeli kök boyutları R7005 bildirir. Gizli ekran boyutu veya çizimin etrafında ek katman yoktur.
- Playground workspace ölçüsünü çizime aktarmıyor. Mevcut `empty` ve `in-use` örnekleri kendi `structure.example` değerlerinde 1200×800 masaüstü ortamını taşıyor; aynı Properties satırında düzenlenir. Gerçek çalışan editör pencereyi izlemeye devam ediyor. Yeni backend veya sunucu eklenmedi.
- Yeni resize testi önce eski kodda kırıldı: çizim 1040×800’den 760×700’e düşüyordu. Düzeltmeyle resize ve Properties paneli altında sabit kaldı. Ayrı örnekler, scope override’ı, yüzdeler, child fill, eksik/geçersiz ortam ve iç içe çizimlerin yalıtımı da doğrulandı.
- `sh scripts/check.sh` bütünüyle geçti: core’da 1072, playground’da 57 normal test; üç uzun arayüzden kurma testi 363,09 saniyede; WASM, macOS çapraz kontrol ve 171 JavaScript testi temiz. Editör arayüzünden yeni örnek ortamıyla kendini kurma ve tekrar kurma kanıtı korundu.
- Sıralı release ölçümleri: seçim 5,24 ms / 16 ms, commit 42,19 ms / 50 ms, yeniden açma 21,99 ms / 100 ms. Bütçeler aynı. Tarayıcıda 1600×1000 → 1400×900 resize, Properties açıkken sabit Screen çerçevesi ve hatasız konsol doğrulandı; test viewport override’ı kaldırıldı.
- Dil belgeleri, MVP ve kapsamı, kararlar, hata dersleri, kurucu soruları, insan kontrol listesi ve ajan notları güncellendi. Önceki canvas/content-box kararı tarihsel hata olarak işaretlendi. Düzeltme yerel `codex/page-workspaces` dalında; güncel önizleme 8004 portunda.

**15:02 — MVP 1: bağımsız Template tanımı geri getirildi.**
- Kurucu, Template'in page'den bağımsız tekrar kullanılabilir thing veya bileşim olduğunu hatırlattı. Önceki uygulamada onu page rolüne çevirmek ajanın eklediği yanlış ürün kararıydı; kurucunun talebi değildi.
- `Package.pages` boş veya çok root'lu çalışma alanlarını, `Package.templates` ayrı `templates/<name>.dsn` tanımlarını tutuyor. Aynı adlı Page ve Template bağımsızdır. Template `structure.instance` ile kullanılır; tanımın düzenlenmesi bütün instance'larına yansır. Tanımı yeniden adlandırmak dosyayı, root'u ve instance referanslarını birlikte günceller.
- Pages ve Templates ayrı listeler; + Template yalnız root ve template işaretini yaratır. Template içinde + Thing root'a child ekler. Önizlemenin (40, 40) sunum konumu dosyaya geometry veya placement olarak yazılmaz. Boş Page, bağımsız root'lar, Screen ve ayrı Entry korunur. Arayüz yine sıradan `.dsn` tasarımıdır.
- Kontrollerin tüm adımları tamamlandı: üreticiler, fmt, clippy, workspace testleri, WASM derlemesi, macOS shell'in WASM kontrolü ve 171 JavaScript testi geçti. Ayrı tanımın iki sayfadaki instance'ları, editör komutuyla değişiklik yayılımı, aynı adlı Page/Template, yeniden adlandırma ve hayali root silme/yeniden adlandırma reddi regression'larla doğrulandı.
- Uzun arayüz testleri 614 adımda editörü kaynakla yorumlar dışında byte byte aynı kurdu; kurulan editör kendini tekrar kurdu. İki kurulumun 18.693 tick çıktısı ve gezinmenin 410 çıktısı aynı. Üç uzun test 362,61 saniyede geçti. İnsan kısa koşusu 58 adımdır.
- Son test sürücüsü düzeltmeleri ayrı doğrulandı: kaydırılmış başlıklar görünür alan sınırı sayılmıyor. Templates gerçek erişilebilir grup sınırından, Layers bu sabit grubun alt kenarından bulunuyor. 51. adımın ekleme hatası hızlı testte önce üretildi, sonra geçti; ardından üç uzun test yeniden çalıştırıldı. Tıklama, seçim, kaynak eşitliği ve çizim kontrolleri korunuyor.
- Release performans kapıları geçti: seçim medyanı 4,31 ms (sınır 16), commit medyanı 40,25 ms (sınır 50), playground'u yeniden açma 19,23 ms (sınır 100). Ölçümler sırayla alındı; bütçeler değişmedi. Tarayıcıda ayrı Templates listesi ve `layer-row` tanımının örnekleri doğrulandı.
- Düzeltme yerel `codex/page-workspaces` dalındadır; önizleme 8004 portundadır. Kurucunun görsel kabulü ve kısa insan koşusu ayrı kabul adımlarıdır.

**14:19 — MVP 1: page, thing ve screen birbirinden ayrıldı.**

> Tarihsel kayıt: bu uygulamanın Template kısmı aynı gün kurucu tarafından düzeltildi. Aşağıdaki ilk maddede kurucuya atfedilen Template kararı ajanın yanlış yorumudur; tek `pages` kaynak modeli ve eski `templates/` içe alma yaklaşımı güncel değildir. Güncel ayrım yukarıdaki düzeltmedir.

- Kurucunun kararı: page boş bir çalışma alanıdır; otomatik thing üretmez. Tasarımcı üst düzey bir thing'e `structure.screen: true` yazar; `structure.template: true` diğer bağımsız roldür. Aynı thing iki rolü taşıyamaz. Entry ayrıca seçilir. Bu çalışma editör backend'i kurmaz; arayüz `.dsn`, parser/checker/compiler/runtime ve typed komutlar genel Desen engine altyapısıdır.
- Kaynak modelinin tek doğrusu `pages/<ad>.dsn`: `page <ad>`, optional `placements`, ardından sıfır veya daha çok bağımsız thing ağacı. Her root'un kendi scope'u vardır; page lexical veya runtime parent değildir. Screen/template indeksleri kaynaklardan türetilir. `expand` canonical root identity'sini alır ve ordinary root'un `each` kopyaları dahil bir liste döndürür. Page'e bağlı olmayan runtime screen identity'si korunur.
- `create page` ve New project boş page açar; `add area` sıradan root ekler. Page ve thing yeniden adlandırması ayrıdır. `place` sadece canvas metadata'sını, `set-entry` sadece manifest'i değiştirir. Root'lar page'ler arasında taşınabilir; taşınan root'un placement'ı ve referansları korunur. Kendi root'unun örneklerince kullanılan bir alt ağacı başka scope'a taşımak sessiz veri kaybı yerine açıkça reddedilir.
- Playground'da + Page, + Thing, Page name, Entry ve Canvas X/Y kontrolleri sıradan Desen tasarımıdır. Root'lar doğrudan canvas'a çizilir; adlarına tıklanarak seçilir. Boyutsuz bir thing'e geometry uydurulmaz; seçim noktası ve adı onu seçilebilir kılar. Add dünya koordinatını yazar; çizim scroller'ın pan/zoom dönüşümünü izler. Properties konumu seçili root'un kendi page'inden okur.
- Eski `screens/` ve `templates/` kaynakları okuyucuda tek yönlü içe alınır; düzenlenebilir Package yalnız `pages` içerir. `format-package` yeni biçimi üretir; CLI `fmt` eski dosyaları yerinde biçimler, klasör taşımaz. Playground, örnekler, deneme paketi, shell fixture'ları ve normatif belgeler yeni biçime taşındı.
- Yeni regression'lar boş/mixed page, bağımsız scope, root `each`/instance, rol ve entry ayrımı, case-sensitive export adları, placement kaynak konumu, taşıma ve optional root `parent` davranışını kapsıyor. Pan/zoom, boş root başlığından seçim ve page/thing adlarının bağımsızlığı gerçek shell girdileriyle denendi. Tarayıcıda da boş projeden iki thing eklenip page adı değiştirildi, birine Screen rolü ve ayrı Entry verildi.
- Kapı: `scripts/check.sh` bütünüyle yeşil; formatter ve üreticiler, clippy, bütün workspace testleri, WASM derlemesi, macOS shell'in WASM kontrolü ve web shell'in 171 JavaScript testi geçti. 603 arayüz adımıyla kurulan editör kaynakla yorumlar dışında byte byte aynı; aynı görünümü veriyor ve kendini tekrar kuruyor. Üç uzun test birlikte 337,91 saniyede geçti. İnsan koşusu 63 adıma güncellendi.
- Uzun testin eski varsayımları da düzeltildi: test kaynak kimliği ile runtime kimliğini ayırıyor, seçtiği canvas kopyasının kimliğini koruyor, pencere dışında kalan çizimi gerçek wheel girdisiyle görünür yapıyor ve passthrough root'u başlığından seçiyor. Son seçimin kaynağı, Properties değerleri ve çerçevesi denetlenmeye devam ediyor. İki kısa regression bu kontrolleri uzun yeniden kurma koşusundan önce de çalıştırıyor.
- Release performans kapıları da geçti: seçim değişimi medyanı 4,29 ms (sınır 16), commit medyanı 38,52 ms (sınır 50), playground'u yeniden açma 17,93 ms (sınır 100). Ölçümler aynı Mac'te, testler sırayla çalıştırılarak alındı; bütçeler değiştirilmedi.
- Çalışma yerel `codex/page-workspaces` dalında; ana klasör ve GitHub değişmedi. Kurucunun görsel değerlendirmesi ve kısa insan koşusu hâlâ ayrı kabul adımlarıdır.

**09:20 — MVP 1, aşama 12: playground'da layout bir sonraki kareye kalmıyor.**
- Kurucunun gördüğü tekrar eden R7205 başsız bir testte yeniden üretildi (`the_editors_layout_settles_in_every_frame`): geniş pencerede açılış, playground page'ini açmak, kesirli pencere boyutları (web shell'in mantıksal boyutu cihaz pikseli ÷ density), canvas'ın birçok noktasında ctrl+wheel zoom, wheel ve shift+wheel kaydırma, canvas'ta ve Layers'ta seçim, her page'i açmak; hiçbir karede R7205 yok. Temel commit'te zoom'lardan sonraki bir kaydırma (`pan (-90, 60)`) kırıyor ve kareler bitmiyor: her kare R7205 veriyor ve bir sonrakini istiyor.
- Zincir: kaydırma root'ları taşıyor (pass 1) → overlay'in `$titled`'ı root'ların `bounds(viewport)`'unu okuyor, `name`'in `position.y`'si `$title.box.y − overlay.y − kendi bounds(viewport).height` (pass 2) → ad taşınınca kendi bounds'u değişiyor ve `y` yeniden hesaplanıyor (pass 3) → … Engine bounds'un boyunu dönüştürülmüş köşelerin farkından alıyordu (`(y + h) − y`); bu fark `y`'ye göre son bitte değişiyor. Ad her pass'te 1 ulp'lik iki değer arasında gidip geliyordu (−83.70600529986957 ↔ −83.70600529986959): 3 pass bitmiyor, her kare R7205.
- Engine düzeltmesi: sadece ölçekleyen ve taşıyan bir matrix bir kutunun köşesini taşıyor, boyunu ölçekliyor; taşınan kutu boyunu birebir koruyor (`Matrix::apply_rect`; `geometry.space.bounds`, `.content` ve `.convert` onu kullanıyor). Döndüren ya da perspektifli bir matrix'te köşelerin sınır kutusu aynı. Schema/01 G13 zaten "o space'teki settled border box" diyor.
- Tasarım düzeltmesi: ad artık kendi yüksekliğini okumuyor. Overlay'in sol altına hizalı (`geometry.position.alignment: bottom-left`, schema/01 G5) olduğu için alt kenarıyla yerleşiyor; `y` root'un üstü eksi overlay'in content box'ının altı. Görünüm aynı: ad root'un sol üst köşesinin hemen üstünde, 4 px alt padding'iyle. mvp.md bunu söylüyor.
- Sapma: incelemede önerilen `geometry.position.anchor.to: @{$title.root}` (schema/01 G6, G7) adı aritmetiksiz yerleştirirdi, ama bu engine anchor leaf'lerini layout'a okumuyor (ad overlay'in köşesinde kaldı); anchor'ı bağlamak bu aşamanın dışında, bu yüzden hizalama kullanıldı.
- Testler: yeni playground testi, `a_thing_placed_by_its_own_height_settles` (engine) ve `a_translated_box_keeps_its_size` temel commit'te başarısız, dalda geçiyor; iki düzeltmeden her biri tek başına playground testini geçiriyor. Test sürücüsü her diagnostic kodunu tutuyor, piksellerini karenin boyutuna göre ayarlıyor, istenen pencerede açabiliyor ve Layers satırını pencerenin kendi yüksekliğinde arıyor. Test bir adım 200 karede oturmazsa da başarısız. Yeniden kurma testleri ve insan koşusu değişmedi.
- Kapı: bu container'da `gen_normalization.py` (unicodedata 14), `gen_math_reference.py --check` (main'de de) ve root olarak macOS storage testi kırık; gerisi yeşil. Release medyanları (5 koşu), dal / temel: seçim değişimi 7,77 / 8,10 ms, commit 62,9 / 64,9 ms, yeniden açmak 29,4 / 30,5 ms. `playground_commit_times`'ın 50 ms kapısı bu container'da iki tarafta da aşılıyor.

**08:05 — MVP 1, aşama 11: kapalı tool-button ve template olarak Properties paneli.**
- `tool-button`'ın yeni `$enabled: boolean = true` parameter'ı var: root'un `existence.enabled`'ı ondan geliyor, kapalıyken yazı soluk. Page'i `inactive`, `active` ve "Delete" yazılı soluk `disabled` örneklerini gösteriyor. Toolbar'daki Delete koşulunu kendi `existence.enabled` satırı yerine `enabled` argument'ıyla veriyor. Dil değişmedi.
- Yeni `templates/properties-panel.dsn`: başlık, Name satırı ve satırlar; tek örneği `selected`. Örnek, örnek projenin `featured` kartını editörün gösterdiği gibi gösteriyor: argument satırı, birkaç satır, bir key satırı ve reddedilmiş `structure.template` satırı. Bir test aynı kartı çalışan editörde seçip satırları, sırayı, metinleri ve reddin nedenini örnekle karşılaştırıyor.
- Playground'daki panel artık bu template'in instance'ı. Satırları ve değerlerini playground hesaplıyor; satırların `run` ve `pend` event'lerini template `edit`, `pending` ve `rename` olarak yukarı iletiyor, instance onları eskisi gibi `run-command` ile işliyor. Görünüm, key'ler, kaydırma ve mount etme aynı; `in-use`'da seçim yok.
- Sapma: template'in içi kapalı olduğu için panelin örneği bir satırın state'ini veremiyor. Bu yüzden `property-row`'un `$heldFor`'u artık mount olurken `$refusal`'dan başlıyor: ret alarak mount olan satır onu gösteriyor. Çalışan editörde böyle bir mount yok; davranış değişmedi. Reddedilen metin örnekte satırın gösterilen metni olarak veriliyor.
- Testler yeni identity'lere geçti (`…/properties-panel/.row[…]`, `.name`, `.title`; panelin parçaları template page'inde). Page sayısı dokuz, playground page'inde 28 thing. Yeni testler: `disabled` soluk, çalışan Delete kapalıyken soluk ve açıkken koyu, `properties-panel` page'i örneğini satırlarıyla çiziyor. İnsan koşusu yeniden üretildi (56 adım); görsel kontrole iki page eklendi.
- Kapı ve süreler: kapı yeşil; bu container'da `gen_normalization.py` (Python'un unicodedata'sı 14) ve `gen_math_reference.py` main'de de kırık, macOS storage testi root olarak kırık. Release medyanları (5 koşu), dal / main: seçim değişimi 7,65 / 7,54 ms, commit 66,1 / 66,5 ms, yeniden açmak 36,3 / 39,3 ms.

**08:02 — MVP 1, aşama 10b: sabit nokta, görsel kareler, insan koşusu, dokümanların kapanışı.**
- `the_rebuilt_playground_browses_like_the_original`: UI'la kurulan package X'te ve K'da `browse` senaryosu her tick çıktısında aynı (kare, piksel, semantics, request, girdi sonucu, schedule, diagnostic); sadece `load:` satırı farklı. X'te tek bir rengi değiştirmek testi ilk tick'te kırıyor.
- `the_rebuilt_playground_rebuilds_itself`: X'te başlatılan playground'da betik X'i byte byte yeniden kuruyor (X2 = X). K'daki ve X'teki kurulum 13.760 tick çıktısında aynı: kare, CPU renderer'ın pikselleri, semantics, request, girdi sonucu, schedule ve diagnostic. Plan schedule'ı ve maliyet diagnostic'lerini dışarıda bırakmaya izin veriyordu; gerek kalmadı.
- Sürücü her tick'i bir satırla izliyor ve her kareyi çiziyor; K'daki koşu 80 s'den yaklaşık 290 s'ye çıktı. Üç test K'daki koşuyu paylaşıyor; X'in kurulumu onun yanında başlıyor (X, K'nın yorumsuz hali; sonda K'daki koşunun tam onu bıraktığı kontrol ediliyor). check.sh üçünü release'te tek satırda çalıştırıyor: bu container'da 305 s.
- Görsel kareler (`target/engine-tests/`): `rebuild-launch.png`, sekiz `rebuild-page-<ad>.png`, `rebuild-selected-selection.png` (Layers'tan seçilen çizili `select`'in çerçevesi) ve `rebuild-entered-instance.png` (`in-use`'daki Pages satırına ikinci tıklama içindeki `name`'e giriyor). Açılan page ve çerçevenin yeri kontrol ediliyor.
- Yeni [mvp1-human-run.md](mvp1-human-run.md): kurucunun kısa koşusu ve görsel kontrol listesi. Kısa koşu (55 adım) tam betikten kesiliyor (`short_run.rs`): New project, `tool-button` ve toolbar'ın alt ağacı; editor'ün state'ini okuyan altı satır (`$tool`, `$picked`, …) yazılmıyor ve listede adlandırılıyor. Bir test onu ekransız editörde oynatıp sonucu K'yla karşılaştırıyor ve dokümandaki listenin güncel olduğunu kontrol ediyor (dev'de 10 s); öbürü çalışan playground'un arayüzünde oynatıyor (17 s).
- Dokümanlar: mvp.md'ye Başarı ölçütü ve durumu; MVP dışı birleşen işe göre (page silmek MVP 1'de); Delete butonu sezgisel arayüzde Delete/Backspace'e taşınacak; `check-value` adın type'ını `run-command`'a bırakıyor; bu aşamada salt okunur satır yok. mvp-2.md MVP 1'i bekliyor. founder-questions: "Desen arayüzü…" sonucunu yazıyor, Delete sorusu karara bağlandı. language/README, agent.md ve mvp-subset.md'deki eski cümleler düzeldi.
- Plandan sapmalar: insan koşusu :8004 değil, script'in varsayılanı :8000 (lead'in talimatı); liste `DESEN_REBUILD_SCRIPT`'in çıktısı değil, betikten üretilen Türkçe bir blok; `selected` örneği olmadığı için seçim karesi toolbar düğmesinde; fazladan `rebuild-entered-instance.png`. Canlı ajan koşusu lead'in.
- Açık kalanlar: zamanlama kapıları check.sh'ta değil; bu container'da seçim değişimi 8,7, yeniden açmak 29, commit 62 ms (hedef 50). Çizilen editor'ün seçili hali kurucunun onayını bekliyor.
- Kapı: bu container'da `gen_math_reference.py --check` main'de de kırık (girdileri platformun libm'ine bağlı), macOS storage testi root olarak kırık, unicode üreticileri Python 3.14 istiyor. Gerisi yeşil.

**06:55 — MVP 1, aşama 10a: playground kendi UI'ıyla kendini yeniden kuruyor.**
- Yeni test `the_playground_rebuilds_itself_through_its_own_ui`: aşama 6'nın betiği (478 adım) çalışan playground'da bir insanın ya da agent'ın yapacağı gibi oynatılıyor. Sürücü (`playground_rebuild/driver.rs`) sadece 09 protokolünü konuşuyor: Load, Launch, Tick ve Input (pointer, wheel, SelectAll, metin, Enter) gönderiyor; sadece tick çıktısını okuyor: diff'lerden kurduğu semantics ağacı, focus, request'ler ve diagnostic'ler. Kontrolleri rol ve erişilebilir adla ya da semantics id'sinin sonuyla buluyor (`/layer[…]`, satırın key'i); Layers'ı ve Properties'i satır pencereye girene kadar wheel'le kaydırıyor; board'un altındakileri sadece canvas aşamasında görüyor.
- Her adımdan sonra kişinin gördüğü kontrol ediliyor: alanın metni, hiçbir satırın altında hata olmaması, düzenlenen thing'in Layers satırının vurgusu, Add'den sonra yeni `thing-<n>`'nin seçili olması ve Select'in geri gelmesi. Üç hata adımı tam olarak `check-value`'nun hatasını ya da reddin nedenini gösteriyor ve Layers'ı değiştirmiyor. Bir page'den çıkarken Layers K'nın adlarının sırasını izliyor.
- Betikten sonra her page açılıyor: Layers K'nın thing'leri (identity'leriyle), her thing Layers'tan yeniden seçilip Properties'te belgenin metnini gösteriyor; canvas'ta semantics ağacının gösterdiği root ve en çok üç node tıklanıyor, vurgu ve Properties kontrol ediliyor. Sonunda `$document` bir kez okunuyor: `format-package`'ı, notlar hariç, K'yla byte byte aynı (C1').
- Engine'e ek: `Engine::state(identity, ad)`, bir thing'in gördüğü state'i protokol dışında okuyor; sürücü onu sadece sondaki okuma için kullanıyor. Plan 10a'yı sadece test sayıyordu; `$document`'ı okumanın başka yolu yoktu.
- UI'da boşluk bulunmadı: betiğin her adımı UI'la yapılabiliyor. Canvas'ta tıklanabilen node'u semantics ağacı gösteren page'ler sınırlı: `example-name`, `node-view` ve `selection-mark`'ın çizdiği her şey girdiyi geçiriyor ya da ağaçta yok; playground'un, `page-item`'ın ve `property-row`'un root'unun rolü olmadığı için ağaçta düğümü yok ve canvas'ta tıklanmıyor.
- Süre: dev'de bir dakikanın üstünde (ilk sürüm 75 s), bu yüzden check.sh onu release'te kendi satırında çalıştırıyor; bu container'da release'te 80 s (adımlar ve page kontrolleri), 7.971 input, 13.760 tick. Bir adımı atlamak, Package input'unun adını değiştirmek, Add'in Select'e dönmemesi, satır hatalarını gizlemek ve satırın belgeyi yazmaması testi adımı ya da farklı satırı adıyla kırıyor.

**04:45 — MVP 1, aşama 8b: her template'in örnekleri; Layers template'leri adlandırıyor; çizilen editor kullanımda.**
- Template page'leri durumlarını yan yana gösteriyor: tool-button `inactive`, `active`; page-item `page`, `current`, silmeyi bir kez daha soran `deleting`; layer-row `thing`, `selected`, `nested`, `instance`, soluk `undrawn`; property-row `written`, `empty`, `read-only`, `invalid`, `refused`, `name`, `key`. `invalid` `check-value`'nun, `refused` `run-command`'ın gerçek mesajını tutuyor; bir core testi ikisini de editörün kendisinden alıp karşılaştırıyor.
- Layers satırı yatay: thing'in adı ve instance'sa template'inin soluk adı (`format-value`). Hiçbir örneğin mount edilmiş node'unu çizmediği thing'in satırı soluk (`$sources`).
- Playground root'unun örnekleri `empty` ve `in-use`. `in-use`'un state'i küçük bir örnek proje (`home` screen'i, `card` template'i) tutuyor: `get(parse-package({…}), ["document"])` sabit bir çağrı, çünkü member erişimi sabit değil (05 §5.9). Çizilen editor Pages, Layers, iç canvas'ında `home` ve Properties'i dolu gösteriyor. Seçili kart kapalı bir grubun içinde, belge thing'i olarak seçili: çizim yerleşim görmediği için canvas node'unun çerçevesi yerine konamaz.
- `$nodes` üzerindeki doğrusal `find`/`some` taramaları map'lere döndü (`$origins`, `$firsts`); seçim değişiminde yaklaşık 3 ms kazandırdı. 08 §8.2 madde 5, §9.5 madde 4 ve mvp.md: Layers satırı thing'i çizen ilk örnekteki node'u seçer.
- Plandan sapmalar: `selected` örneği yok; üç örnekle seçim değişimi 37, commit 214 ms oldu ve `in-use` Properties panelini zaten gösteriyor. tool-button'un kapalı hali örnek olamıyor: `existence.enabled` bir leaf, örnek onu yazamıyor (açık soru). Örnek satırları formatter'ın tek satırında, uzun.
- Zamanlama kapıları kırık (bu container, dal / temel): seçim değişimi 17,9–19,1 / 7,5–10,3 ms; commit 133–150 / 49–50 ms; playground'u yeniden açmak 148–150 / 15,5–16,2 ms. Nedeni iç canvas değil, `in-use`'un çizilen Properties paneli: yaklaşık 1.230 thing, her belge değişiminde baştan `expand` ediliyor ve engine mount edilmiş her thing için kare başına iş yapıyor (performance.md 3–5. adımlar yok). Seçim olmadan `in-use` 7,8 ve 58 ms.
- Testler: on yeni test temel commit'te başarısız, dalda geçiyor; `add_inside_a_closed_thing_selects_the_new_document_thing` pin. Örnek adımı artık playground root'unun identity'sinde (`[empty]`), mevcut testler buna göre güncellendi.
- Durma çözüldü (8b2, lead'in kararı): `in-use` örnek projesini tutuyor ama seçim yok; çizilen editor Pages, Layers ve `home`'u gösteriyor, Properties paneli çizilmiyor. Seçili editörü çizen örnek artık yok (`selected`'ın yerini tutan da buydu); scroller'lar ekran dışını ayıklayınca (performance.md 4. adım) geri gelecek. Beş test seçimsiz hale göre yeniden yazıldı; hepsi 8b commit'inde başarısız. Bu container'da medyanlar (8b2 / 8b / 8b öncesi): seçim değişimi 9,9–12,6 / 24–26 / 7,6–10,1 ms; commit 65–80 / 135–154 / 53–57 ms; playground'u yeniden açmak 34–37 / 164–230 / 19–22 ms. Commit bu container'da 8b öncesi gibi 50 ms'nin üstünde; 8b öncesine göre fark commit'te 12–23, yeniden açmada yaklaşık 15 ms.

**04:03 — MVP 1, aşama 9: örneklerin adları canvas'ta.**
- Adı olan her örneğin adı, Figma'daki frame başlıkları gibi, root'unun sol üst köşesinin hemen üstünde görünüyor (08 §9.5 madde 3). Ad yeni `templates/example-name.dsn`'in bir instance'ı: overlay'deki `name`, adı olan her örnek için bir tane; 11 px, #6B6B6B, girdiyi altına geçiriyor, alt padding'i 4 px.
- Yeri root'un çizildiği kutudan, overlay'in kutusundan ve adın kendi yüksekliğinden geometry readout'larıyla okunuyor; sabit bir konum yok. Kutular viewport space'inde okunuyor: overlay'i space olarak vermek, açılışta adı olan bir page açıldığında overlay'in ilk layout'undan önce R7011 veriyor (schema/00 §10 madde 8). Canvas kaydırılınca ve zoom yapılınca ad aynı karede root'u izliyor, kendi boyutu değişmiyor.
- Ad açık page'in bir thing'i değil: o page'in Layers'ında ve Properties'inde yok, isabet almıyor; ona tıklamak altındaki node'u seçiyor, altında bir şey yoksa seçimi kaldırıyor. Record biçimindeki bir örneğin ve örneği olmayan bir root'un adı yok. Editor'ün kendi page'i açıkken `name` sıradan bir thing olarak Layers'ta görünüyor.
- Plandan sapmalar: örnek adları `$canvases`'ı değiştirmeden overlay'de eşleniyor (`examples()` ikinci kez çağrılıyor, index'le eşleniyor), çünkü aşama 8b root'u aynı anda değiştiriyor. `$titled` `list<any>` tipli: checker filtrelenmiş bir list'in elemanlarını daraltmıyor. Plandaki `y - 18` yerine adın okunan yüksekliği ve template'in 4 px alt padding'i var.
- Testler: iki yeni playground testi temel commit'te başarısız, dalda geçiyor. Yeni page ve overlay thing'i yüzünden page ve thing sayıları testlerde güncellendi; Layers paneli bir satır kısaldığı için `layer_row` odaklı bir alan varken beklemeden kaydırıyor ve seçim zamanlaması her satırı basmadan önce görünür yapıyor. Bu container'da seçim değişimi medyanı dalda 7,1–7,3, temelde 6,5–8,1 ms; commit dalda 51–53, temelde 47–50 ms (farkın bir kısmı yeni template dosyası).

**03:20 — MVP 1, aşama 6: yeniden kurma betiği ve komut düzeyindeki kâhin (durdu, 6b'de çözüldü).**
- Yeni test `playground_rebuild`: playground'un kendi package'ından (K), yeni bir projeden başlayıp onu UI'ın eylemleriyle yeniden kuran betiği üretiyor, playground'un durumunda `run-command` ile oynatıyor ve `format-package`'ı, yorumlar hariç, K'yla byte byte karşılaştırıyor. Betik K'yı ve playground'un durumunu birlikte yürüyor; UI'ın zaten gösterdiği bir satıra ya da ada eylem yazmıyor. Kapsama bekçisi hiçbir eylemin kuramadığı her node'u adıyla söylüyor; kendi testi variables, package dışı bir dosya, satırı olmayan bir argument ve key, `check-value`'nun reddettiği bir değerle. İki küçük package da (Rect parameter'ı ve list biçimli örnekler; birbirinin instance'ını kuran iki template) byte byte yeniden kuruluyor. `DESEN_REBUILD_SCRIPT` betiği numaralı bir liste olarak yazıyor.
- Durdu: bekçi K'nın iki satırını UI'ın kuramadığını buldu. Properties satırı değeri önce `check-value` ile okuyor; o da adları `any` sayınca iki geçerli satırı reddediyor: `screens/playground.dsn#playground@state.derived` (`entries($a ?? {})`, D2601) ve `templates/property-row.dsn#property-row/field@input.commit` (`"{slice($a, 0, 1)}"`, D2504). Spec bu hataları üretiyor (05 §12, §14.2); 05 §15.9 sadece D2507'yi muaf tutuyor. Ayrıca normatif 08 §8.9 madde 3 satırın metni `parse-value` ile okuduğunu söylüyor, mvp.md ve playground `check-value` diyor. Çözüm (6b, lead'in kararı): `check-value` bir adın bilinmeyen type'ından doğan hiçbir diagnostic'i bildirmez. Checker'da çözülemeyen bir node'a bağlı sonuç da (member, dal, `??`, aritmetik, formunu ya da type variable'ını onun seçtiği çağrı) bilinmez ve her type'a uyar; adlardan bağımsız hatalar yine bildirilir. 05 §15.9, 10 §2.5 madde 4 ve 08 §8.9 madde 3 (satır `check-value` ile okur) bunu söylüyor.
- Betik 429 adım, K byte byte yeniden kuruluyor, 29 not (107 yorum satırı) atılıyor. Bu container'da üretim yaklaşık 3,5 s, oynatma 3,3 s. Üç test 6b'den sonra yeşil; engine'e ek, minimal cover'ın sabit testinin dışa açılması ve 6b'nin checker değişikliği.
- Plandan sapmalar: Pages ve Layers seçimi playground'daki gibi `$page` ve `$selection`'ı yazıyor, komut çalıştırmıyor; `delete` ve `add area` kullanılmıyor; editor'ün reddettiği bir satır bir sonrakinden sonra, satırı henüz olmayan bir satır sonraki turda deneniyor.

**03:08 — MVP 1, aşama 8a: canvas her örneği çiziyor; seçim işareti bir template.**
- Canvas açık page'i `examples(document, page)`'in her elemanı için bir `expand` ile çiziyor; her çizimin scope'u aynı, sadece `example` değişiyor. Root'lar örnek sırasıyla soldan sağa, üstleri hizalı, aralarında 80 px, canvas'ın başından 40 px içeride diziliyor (workspace yatay flow, `alignment: start`; yerleşim geçici, 08 §9.5). Board'un boyut satırı yok, root'ların etrafında editöre ait kutu yok.
- `fill` bir root: canvas iki eksende kaydırıldığı için her örnekte content box'ın hem genişliğini hem yüksekliğini alıyor (schema/03 S3); ikinci örnek pencerenin sağ kenarının ötesinde başlıyor ve kaydırınca görünüyor.
- Tıklama node'u tıklanan örnekte seçiyor (`$drawing`: isabet eden node'u tutan çizim); çerçeve sadece onun etrafında. Layers ağacı bir kez gösteriyor ve ilk örnekteki node'u seçiyor. Name satırıyla yeniden adlandırma seçimi aynı örnekte tutuyor.
- Yeni `templates/selection-mark.dsn`: çerçeve ve boyutsuz node'un küçük karesi, `frame` ve `point` örnekleriyle. Overlay'deki `selection` onun bir instance'ı; sadece bir canvas node'u seçiliyken mount ediliyor.
- Plandan sapmalar: `$drawn` (örnek adı + ağaç) yazılmadı, okuyan yok; aşama 9 ekler. Board'da `key $root.id` yok, çünkü default key zaten o (D3304). Overlay thing'i plandaki gibi `visible` değil `mounted` ile gizleniyor.
- Testler: yedi yeni test (altı playground, bir core playground) ve yeniden yazılan `the_overlay_frames_the_selected_canvas_node` temel commit'te başarısız, dalda geçiyor. Sayfa ve template sayıları (7 page, 6 template) ve `overlay/selection` adı testlerde güncellendi. Seçim değişimi medyanı dalda 5,9–6,4, temelde 6,0–6,6 ms; commit dalda 44–46, temelde 41–45 ms.

**02:31 — MVP 1, aşama 5: yeni proje.**
- Sidebar'ın başında Project paneli var: `Package` input'u (başlangıçta `desen/project-1`) ve New project butonu. Buton kutudaki kimlikle en küçük app'i kuruyor: `package.dsn` ve boş `screens/screen-1.dsn`. Dosyaları `parse-package` ile okuyup `check` ile kontrol ediyor; hata yoksa belgeyi değiştiriyor, açılış page'ini açıyor, seçimi kaldırıyor. Hata varsa, ya da metin başka bir kimlik olarak okunuyorsa (arkasında yorum olan bir kimlik gibi), hiçbir şey değişmiyor ve neden input'un altında görünüyor. Kayıt yok; yenilemek editor'ün kendi package'ını açıyor.
- Spec: yeni 08 §8.11 proje açmayı ve yeni projeyi komut değil, çalışan editor'ün eylemi olarak tanımlıyor. 08 §8.1 madde 1, §8.3, 05 §15.9 `run-command`, agent.md ve mvp.md bu istisnayı söylüyor.
- Engine: `check` function'ı bu build'de yoktu (R7403). Artık var: checker'ın diagnostic'leri, required engine ve `bindings` verilirse deploy check. Maliyeti canonical byte'lar ÷ 16.
- Plandan sapma: el `$pending = []` yazmıyor. Seçimi `none` yapmak `$source`'u değiştiriyor ve `logic.when($source, changes)` bekleyen satırları zaten düşürüyor.
- Testler: yedi yeni test (üç playground, bir core playground, üç `check`) ve `the_drawn_editor_starts_no_project` (pin) temel commit'te başarısız, dalda geçiyor. Project paneli Layers'ı aşağı ittiği için test yardımcısı Layers satırını görünene kadar kaydırıyor ve önce bir wheel dizisi kadar bekliyor (schema/03 S8); `lowers_the_playground` ve `layers_show_the_open_page_tree_root_first` yeniden yazıldı. Bu container'da seçim değişimi medyanı dalda 5,4–5,5, temelde 5,2–5,3 ms; commit dalda 39–43, temelde 35–36 ms (daha büyük playground belgesi).

**01:09 — MVP 1, aşama 4: argument, key ve bekleyen satırlar.**
- Properties artık schema/00 §17'nin bütün satırlarını gösteriyor. Name'den sonra instance'ın template'indeki her parameter için bir argument satırı var; parameter'ı olmayan yazılmış bir argument'ın da satırı var, silinebilsin diye. Keyed her path'in (`events.on`, `logic.when`, filter argument'ı olan event'ler) bir key satırı var: `events.on.<custom-event>` gibi etiketli, input'u sadece key kısmını alıyor.
- Key satırı `parse-key` ile okuyor. Parse hatası, path'in key biçimi gibi başlamayan bir metin ve thing'de zaten bulunan bir key (D0106) satırın altında görünüyor; aksi halde canonical key'le boş bir bekleyen satır açılıyor. Bekleyen satır bir değer commit edince üyeyi `set` ediyor ve sıradan bir satır oluyor; seçim thing'den ayrılınca ya da thing yeniden adlandırılınca düşüyor. Satırlar key metinleriyle eşli, seçim değişince yerinde kalıyor.
- Spec: schema/00 §17 madde 5 playground'un bütün satırları gösterdiğini, madde 3 keyed path'leri ve key kısmı kuralını söylüyor; 05 §15.9 `check-value`'nun tek segmentli bir key'i `any` type'lı bir argument olarak okuduğunu yazıyor. mvp.md ve mvp-subset.md güncel.
- İlk sürüm seçim değişimini bu container'da yaklaşık 0,8 ms büyüttü: yazılmış her key keyed her path için ayrı ayrı süzülüyordu. Sabit satırların key'leri bir map'te; keyed üyeler seçim başına bir kez bulunuyor. Seçim değişimi medyanı dalda yaklaşık 5,9, temelde 5,5 ms (gürültü içinde); commit dalda 41, temelde 38 ms. Commit farkı satırlardan değil, her commit'te kontrol edilen ve çizilen daha büyük playground belgesinden.
- Testler: yedi yeni playground testi temel commit'te başarısız, dalda geçiyor; `check_value_reads_an_argument_without_its_type` pin. Üç core testi (`lowers_the_playground`, `entries_keep_the_assignable_rows`, `the_property_row_checks_what_the_designer_commits`) aşamaya göre yeniden yazıldı.

**00:20 — MVP 1, aşama V2: canvas'ın content box'ı.**
- Yeni readout `geometry.space.content(space)`: bir thing'in settled content box'ı, yani bounds'un padding'lerle içeri çekilmiş hali, istenen space'te; border onu değiştirmez, scroller'ınki kaymaz ([schema/01](language/schema/01-geometry-layout.md) G13, L1). Her thing için var.
- Mount sırasında, ilk layout'undan önce okunan bir thing'in `bounds`'u ve `content`'i artık R7011 değil, schema/00 §10.7'deki sıfır boyutlu rect; `fixed` bir thing için viewport origin'inde. Değer aynı karenin layout pass'lerinde oturuyor.
- Playground'da `$viewport` (1280×800) ve board'un iki boyut satırı kalktı. Editor canvas'ın content box'ını `@workspace.geometry.space.content(local)` ile okuyup `expand`'e viewport olarak veriyor. `fill` bir root canvas'ı sıradan scroller kuralıyla dolduruyor (1280×800 pencerede 960×720). Pencere değişince root ve çizim aynı karede izliyor.
- Safe area: bir kutu için verilen viewport, `safe-area` vermezse inset taşımaz; canvas ve embedded package'lar aynı kurala uyuyor ([08](language/08-document-editor.md) §9.1 madde 3, §10 madde 8).
- `expand` artık engine'in bütün environment'ına değil, sadece çiziminin okuduğu readout'lara ayrı ayrı bağlı. Properties'te yazmaya başlamak (modality değişimi) canvas'ı yeniden açmıyor; modality okuyan bir çizim onu izliyor. İç içe canvas'larda da böyle.
- Testler: yeni testler temel commit'te başarısız ya da derlenmiyor (`Layout::content` yok), dalda geçiyor. Bu container'da seçim değişimi medyanı dalda 5,1–7,8 ms, temelde 5,2–5,3 ms; commit medyanı dalda 33–36 ms, temelde 35–37 ms.

## 2026-09-28

**23:36 — MVP 1, aşama 3: page ve thing oluşturmak, yeniden adlandırmak, silmek.**
- Pages başlığında + Screen ve + Template var: `create` engine'in adıyla bir page doğuruyor ve açıyor, seçim kalkıyor. Açık page'in satırındaki "×" eski playground'daki gibi bir kez daha soruyor ve page'i tek bir `delete` ile siliyor; sonra açılış page'i açılıyor. Son page silinmiyor. Kurucunun istediği bu özellik bir yeniden yazımda kaybolmuştu.
- Properties'in başında Name satırı var: `rename`. Page'in root'unu yeniden adlandırmak page'i yeniden adlandırıyor; 08 §8.10 madde 5 bunu yazıyor. Toolbar'daki Delete düzenlenen thing'i siliyor, root'ta kapalı. `types.dsn` kalktı.
- Spec: 08 §8.2 madde 2 ve 05 §15.9 aynı şeyi söylüyor: açık page silinince açılış page'i açılır ve seçim kalkar. Engine başka bir page'in seçili thing'ini tutuyordu; artık kaldırıyor. Başka bir page'in adına yeniden adlandırmak artık "harf büyüklüğü" hatası değil, "zaten var" diyor.
- Testler: sekiz yeni playground testi ve iki genişleyen core testi temel commit'te başarısız, dalda geçiyor. Bu container'da seçim değişimi medyanı temelde 5,4, dalda 5,4–5,8 ms; commit temelde 34, dalda 38–41 ms. Engine aynı; fark playground'un büyüyen belgesinden.

**23:20 — MVP 1, aşama V: uydurma ekran boyutu yok (engine kısmı; playground kısmı durdu).**
- `expand` bir engine'den çağrılınca `scope.environment`'ın eksik alanları o engine'in environment'ını alıyor (editor'de cihazınki) ve environment değişince çizim yeniden hesaplanıyor; engine yoksa DEFAULT_ENVIRONMENT. İç içe canvas dıştaki çizimin environment'ını alıyor. `expand` artık *env* ([08](language/08-document-editor.md) §9.1 madde 3 ve 7, [05](language/05-expressions-types-functions.md) §14.5, [07](language/07-runtime.md) §17).
- Canvas'ta global readout'lar sadece `"*"` ile zorlanıyor; schema/00 §10 madde 5 ve 9, 08 §9.1 madde 3 aynı şeyi söylüyor. Aşama 0'ın incelemesindeki atıf ve mvp.md boşlukları kapandı.
- Durdu: playground canvas'ın content box'ını sayı olarak okuyamıyor. `bounds` border box'ı veriyor; padding leaf'leri `length` okunuyor ve length'ten number'a dönüşüm yok; `responsive.container` sadece canvas'ın child'ı olan board üzerinden okunabiliyor, o da `$canvas`'tan doğuyor. Bu yüzden `$viewport` ve board'un iki satırı yerinde; bunun için dile genel bir content-box okuması (`geometry.space.content`) ekleniyor (aşama V2). Satırlar silinince `fill` bir root'un canvas'ın content box'ını zaten doldurduğu denendi (1280×800 pencerede 960×720).
- Testler: yeni üç test temel commit'te başarısız, dalda geçiyor. Seçim değişimi medyanı bu container'da dalda 5,7–6,6 ms, temelde 5,8–5,9 ms.

**22:50 — MVP 1, aşama 2: checker önbelleği ve commit süresi.**
- Her `run-command` belgenin tamamını iki kez kontrol ediyordu, canvas yeni belgeyi bir kez daha. Checker artık son dört belgenin sonucunu thread başına tutuyor; bir commit yeni belgeyi bir kez kontrol ediyor. 08 §8.1 madde 3'ün dosya başına önbelleği sonra gelecek. Anahtar canonical metin ve yazıldığı haliyle belgenin kendisi: yalnız metin, normal formda olmayan belgeyi (D6202) normal formuyla karıştırırdı; yalnız belge, anahtarları başka sırada yazılmış bir record'u. Canvas'ın derleme önbelleği de artık böyle.
- `run-command`'ın maliyeti önbellekten bağımsız, kontrol edilen canonical metnin byte'ları ([05](language/05-expressions-types-functions.md) §15.9, §14.8).
- Yeni `playground_commit_times`: açık page'in root'una 20 yeni renk commit ediliyor, kapı medyan ≤ 50 ms. Mac'te commit medyanı yaklaşık 20 ms, seçim değişimi 2,9 ms. Bulut container'ında commit temel commit'te 48–65 ms, dalda 34–47 ms.
- Testler: dört core testi ve bir playground testi. Temel commit'te önbelleği olmayan bir sayaçla üç core testi ve `playground_commit_times` başarısız; `the_check_cache_tells_documents_apart` önbelleğin anahtarını koruyor ve orada `checked` olmadığı için derlenmiyor.

**22:30 — macOS penceresi açıldığı ekranın boyutunda.**
- `--size` verilmezse pencere artık sabit 1280×800 değil, açıldığı ekranın kullanılabilir alanıyla (menü çubuğu ve Dock hariç) açılıyor; önceki bir çalıştırmadan kaydedilmiş pencere boyutu varsa o geliyor. Kurucunun kuralı: çalışan bir tasarım açıldığı ekrana göre davranır, uydurma bir ekran boyutu olmaz.
- Duman testi sabit koordinatlarla çalıştığı için `--smoke` artık `--size` istiyor; test 1280×800'ü kendisi veriyor.

**22:15 — MVP 1, aşama 7b: `expand` adlı örnekleri çiziyor.**
- `scope.example` root'un bir örneğini adıyla seçiyor; `none` ana örnek, bilinmeyen bir ad R7005. Adlı bir örnek root'un adımına ekleniyor (`#tab[active]`), bu yüzden altındaki her node'un id'si onu taşıyor; `source` taşımıyor ([08](language/08-document-editor.md) §6.2 madde 2, §9.1 madde 1).
- Örneğin argument'ları `scope.arguments`'ın, `states` ve `forced`'u scope'unkilerin altına giriyor; yollar tam runtime identity'ye çevriliyor. Check hatalı bir `structure.example` satırı bütünüyle yok sayılıyor. `none` olmayan `scope.example` için R7403 kalktı.
- Editor'de yeni bir instance'ın argument'ları ana örnekten geliyor. Bir thing'in ya da page'in rename'i ve bir thing'in move'u (`-<n>` ekiyle) örnek yollarını yeniden yazıyor; copy key'leri korunuyor. State ve parameter rename'i bu engine'de olmadığı için onların yeniden yazımı da yok.
- Playground değişmedi; örnekleri 8a'da çizecek. Testler: yeni on test temel commit'te başarısız (biri "pin"), dalda geçiyor. Seçim değişimi medyanı bu container'da temelde 5,2–5,3 ms, dalda 5,2–5,5 ms.

**21:35 — MVP 1, aşama 7a: adlı örnekler (dil, checker, saklanan biçim).**
- `structure.example` record biçimini koruyor ve adlı örneklerin list biçimini kazandı: her örnek bir `desen::Example` (`name`, `arguments`, `states`, `forced`). İlk örnek ana örnek; spec'te yeni bir instance'ın required argument'ları ondan gelir ([03](language/03-things.md) §6), engine'de 7b'de. `arguments`, `states` ve `forced` `none` olabilir. Mevcut dosyaların hiçbiri değişmedi; schema'daki satır type'ı değiştiği için schema digest'i değişti.
- Checker list biçimini bir scope gibi kontrol ediyor: argument'lar parameter'lara, `states` page dosyasındaki `state.local` entry'lerine, `forced` readout'ların type'larına göre. Yeni kodlar: D3805 (aynı adlı iki örnek) ve D3806 uyarısı (page'in uygulayamadığı bir key); D3804 her örnek için ayrı; `none` bir değer sayılmıyor.
- Yeni document function `examples(document, root)` örneklerin adlarını yazıldığı sırayla veriyor; record, örneksiz root ve check hatalı satır için `[none]` ([05](language/05-expressions-types-functions.md) §15.9). Örneklerin çizimi, identity adımı (`#tool-button[active]`) ve canvas'taki yerleşimi 08 §6.2, §9.1 ve §9.5'e yazıldı; `expand` onları 7b'de çizecek. O zamana kadar `none` olmayan bir `scope.example` R7403.
- 08 §9.1'deki örnek scope'u yeni bir madde değil, madde 1'in paragrafı: böylece §9.1 madde 2–7'ye verilen onlarca referans aynı kaldı.

**21:20 — MVP 1, aşama 1: E1'in komut yüzeyi düzeltildi.**
- `run-command` artık açık page'in dosyasını alıyor (`page`) ve komuttan sonra açık olan page'i döndürüyor. `create` ve `rename` adsız verilirse engine'in adını alıyor ([05](language/05-expressions-types-functions.md) §15.9, [08](language/08-document-editor.md) §8.7 madde 2). Yeni `escape-identity` bir identity parçasını 08 §6.1 madde 3'ün kaçışıyla yazıyor.
- `desen::Command` 08 §8.3'te "Komut değeri" olarak yazıldı; 08 §8.1 madde 5 yenilendi.
- Add tek komut ve satır yazmıyor: tıklanan thing'in içine ya da page'in root'una bir thing ekliyor; konum satırları kalktı. Add seçiliyken Layers'ta bir satıra basmak o thing'in içine ekliyor; canvas'ta çizilmeyen thing'lere de böyle ulaşılıyor.
- `$page` açık page'in dosyasını tutuyor ve her komut onu alıp güncelliyor. Properties satırları canonical key metnini (`$key`) alıyor ve hedefi `escape-identity` ile yazıyor.
- Testler: yeni beş test temel commit'te başarısız, dalda geçiyor. Seçim değişimi medyanı Mac'te yaklaşık 2,9 ms.

**20:20 — MVP 1, aşama 0: canvas paket dosyalarını okumuyor.**
- Canvas'ta forced olmayan `data.package.files` artık boş (`{}`); çizilen bir tasarım, çalışan editor'ün dosyalarını okuyup kendini açamıyor. `data.schema.*` canvas'ı çizen engine'in schema'sı ([08](language/08-document-editor.md) §9.1 madde 3, [schema/00](language/schema/00-model.md) §10 madde 5).
- Testler: 1342 test geçti; seçim değişimi medyanı yaklaşık 2,9 ms.

**18:40 — E1: açık projede Add ve yazılabilir Properties, sadece bellekte.**
- Dilde yeni bir document function var: `run-command(document, command, selection)` bir editor komutunu belgeye uygular ve sonraki belgeyi, komutun bıraktığı seçimi ya da reddin nedenini döndürür ([05](language/05-expressions-types-functions.md) §15.9). Komut yeni `desen::Command` değeridir ([08](language/08-document-editor.md) §8.3). Core'un B1a komut modeli üstünde çalışır; ikinci bir komut gerçeklemesi yok. Engine'in taşımadığı komutlar reddediliyor, yok sayılmıyor.
- Playground belgeyi sadece bununla değiştiriyor. Add tıklanan thing'in içine ya da page'in root'una bir thing doğuruyor; `free` bir parent'ta tıklanan noktaya konuyor. Properties satırları `set` ve `remove` çalıştırıyor, reddin nedeni satırın altında görünüyor. Instance içindeki bir thing template dosyasında düzenleniyor.
- Hiçbir şey saklanmıyor ve sayfa yenilenince değişiklikler kayboluyor; bunun için kod yok: belge `state.persistence`'ı olmayan sıradan bir state. Çalışan editor yüklediği programı çalıştırdığı için düzenleme onu etkilemiyor. Çizilen editor hâlâ proje açmıyor.
- Checker'da bir satırı ilgilendiren kurallar (D3013, D3302, D3012, D3801 …) artık satırın identity'sini taşıyor ([10](language/10-diagnostics.md) §2.2 madde 4). Önce thing'inkini taşıdıkları için bir `set` bu hataları kendi hatası saymıyordu.
- Seçim değişimi medyanı yaklaşık 2,9 ms. Bir commit release'te yaklaşık 26 ms, Add yaklaşık 38 ms: her komut belgenin tamamını iki kez kontrol ediyor, canvas yeni belgeyi bir kez daha derliyor.
- Bu adımda yok: "+ Page" (`create`), silme, undo ve redo, kaydetme ve publish.

**17:00 — S1c düzeltmeleri: çizilen editor proje açmıyor.**
- Kurucunun kararı: proje açmak çalışan editor'ün işi. Playground kendi package'ını açılışta, `lifecycle.mount`'ta açıyor. `$document` artık `desen::Package` tipli bir `state.local`; default'u tipin zero value'su, yani boş package. Canvas'ta hiçbir şey çalışmadığı için çizilen editor proje açmıyor: iç içe editor'ler ve R7213 kalktı.
- Kurucunun kararıyla page'in root'u canvas'a doğrudan, 40 px içeride çiziliyor; etrafında editor'e ait bir kutu yok. Root'un `fill` boyutu önizleme viewport'unu (1280×800) dolduruyor; aynı değer `expand`'e de gidiyor ([08](language/08-document-editor.md) §9.3 madde 6).
- İsabet, tasarımın `interaction.pointer.passthrough`'u true olan node'ları atlıyor; çizilen editor'ün overlay'i artık canvas'ını örtmüyor (08 §9.4 madde 1).
- 08 §9.1 madde 7 iç içe canvas'ları tanımlıyor; 07 §16'daki EMBED_DEPTH onları da sınırlıyor.
- Çizilen editor'de page satırı kalmadığı için instance'ın içine girmek, playground'a bir screen ekleyen bir test package'ında deneniyor.

**15:10 — S1c: playground kendi package'ını gösteriyor.** Editor'ün kendi package'ını açmasının üçüncü aşaması.
- Açılışta boş bir sayfa yok: playground kendi belgesini `data.package.files`'tan okuyor, entry screen'ini açıyor ve canvas'ta kendi tasarımını `expand` ile çiziyor. Altı page dosyalarıyla listeleniyor; bir template page'i example'ıyla çiziliyor.
- Seçim 08 §8.2 ve §9.4'teki gibi: instance'a ilk tıklama root'unu seçiyor, ikincisi içine giriyor. Layers page dosyasının ağacını olduğu gibi gösteriyor; tasarımın kendi canvas'ı da sıradan bir thing. Properties düzenlenen node'un satırlarını ifadeleriyle birlikte salt okunur gösteriyor.
- Eski karalama modeli kalktı: `Document`, saklanan belge, Add, yaşam kuralı, "+ Page" ve page silme. Görüntüleyici hiçbir şey saklamıyor. Düzenleme sonraki aşama.
- Engine: canvas'ta çağrılan `expand` bir canvas daha açıyor; kendini çizen editor sonsuza inmesin diye en çok EMBED_DEPTH (4) canvas iç içe açılıyor, sonraki R7213. Spec bunu söylemiyor; okuma lead'in onayında.
- macOS'un pencere testi yazma, IME ve kayıt denediği için playground'un eski halini kendi package'ı olarak kullanıyor.

**13:55 — S1b: `expand` geldi.** Editor'ün kendi package'ını açmasının ikinci aşaması.
- `expand(document, root, scope)` bir screen'i ya da template'i canvas'ın çizeceği `desen::CanvasNode` ağacı olarak açıyor ([08](language/08-document-editor.md) §9.1–§9.2). İkinci bir evaluator yok: runtime canvas kipinde package'ı çalıştırır gibi mount ediyor; handler, trigger ve lifecycle event hiç çalışmıyor.
- Node id'leri runtime identity'leri; headless bir koşunun identity'leriyle birebir aynı.
- Scope'un her alanı etkili: argument'lar, state'ler, data ve status'ler, zorlanmış readout'lar, mode'lar, environment, saat ve `uid` seed'i. Data source'lar ve sample'lar, dependency'lerin template'leri de canvas'ta açılıyor.
- Hatalı belgeler §11.1'deki gibi derleniyor; derlenen belgeler içeriklerine göre önbelleğe alınıyor.
- Playground'un bütün page'leri diagnostic'siz açılıyor; Tasks ekranının listesi `scope.statuses` ile dört durumu arasında geçiyor.
- S1a'nın kabul edilen üç spec metni 05 §15.9, 08 §6.3 ve 08 §10'a girdi. `check` hâlâ R7403.

**12:10 — S1a: package belgeleri değer oldu.** Editor'ün kendi package'ını açmasının üç aşamasından ilki.
- `parse-package` bir package'ın dosyalarını `desen::Package` değerine, `format-package` belgeyi yeniden dosyalara çeviriyor ([05](language/05-expressions-types-functions.md) §15.9). Belge [08](language/08-document-editor.md) §1'in bütün alanlarını adıyla ve sırasıyla taşıyor: asset'ler, dependency'ler ve embedded klasörler dahil. `format-package` line map'i de veriyor (§6.3).
- Yeni global readout `data.package.files` çalışan package'ın archive'ındaki dosyaları veriyor ([schema/04](language/schema/04-state-logic-data.md)). Bir tasarım kendi belgesini `parse-package(self.data.package.files).document` ile okuyor.
- Runtime'da `file` değerleri var; `name`, `type` ve `size` okunuyor.
- Playground ve tasks package'ları kendi belgelerinden byte byte geri yazılıyor. Loader, `desen check` ve `parse-package` artık aynı okuyucuyu kullanıyor; asset ve vendor path'leri de D6001 ve D6005 alıyor.
- `check` ve `expand` hâlâ R7403; `expand` S1b'de geliyor.

**10:50 — Page eklemek artık bir thing eklemek değil.** Kurucu "+ Page"in yeni bir thing eklenmiş gibi hissettirdiğini fark etti. Playground page'i bir thing gibi seçiyor ve yaşam kuralını page'e de uyguluyordu; editör spec'i ise page'i projenin bir birimi sayar ([08](language/08-document-editor.md) §8.2–§8.3). Artık:
- "+ Page" page'i adıyla ("Page 2") doğuruyor ve hiçbir şey seçmeden açıyor; bir page'e tıklamak onu açıp seçimi kaldırıyor.
- Boş page kalıyor; açık page'in satırındaki "×" onu iki basışta siliyor, son page silinmiyor.
- Page canvas'ın kendisi: seçilmiyor ve Layers'ta görünmüyor. İlk denemede page'in root'unu Layers'a koymuştum; kurucu yakaladı, kaldırıldı.

Kapı yeşil. Hataların dersi [lessons.md](lessons.md)'de.

**10:34 — Isınma.**
- Mac gece macOS 27 ve Xcode 27'ye güncellendi; lisans onaylanınca bütün kapı yeni sistemde geçti.
- `web/` klasörü `crates/desen-shell-web/web/`'e taşındı; her platformun shell'i artık kendi crate'inde.
- Sayfa adresindeki `?bindings=`, `?package=` ve `?wasm=` sadece sayfanın kendi origin'ini gösterebiliyor. Bir link'le uygulamaya başka bir backend, tasarım ya da engine verilemez.

## 2026-09-27

**22:39 — Gecenin dört dalı birleşti.**
- **21:21, macOS shell (2. parti).** Klavye, IME, pano, imleç, menüler, platform ayarları ve değişikliklerinin izlenmesi eklendi. Bir karenin ekrana aktarılması release'te 2560×1600 px'te 16–28 ms'den yaklaşık 1 ms'ye indi; kayıtlar artık ana thread'i bekletmiyor.
- **21:32, MVP 2 A2 ve A3.** Core'da saf bir binding adapter var: `bindings.json`'ı okuyor, D4501–D4513'ü dosyadaki yerleriyle bildiriyor, request kuruyor, cevabı tipli JSON'la çözüyor ve hataları eşliyor. Checker D4001–D4010'u bildiriyor; cevap anahtarı hâlâ tam üç R7403 veriyor.
- **21:58, MVP 2 B1a.** Core'un `editor` modülü yapısal komutları ve seçenek setlerini taşıyor. Tasks ekranının yapısı seçerek kuruluyor (50 satır; 21 satır B1b'ye kaldı) ve 2.000 seçimlik rastgele yürüyüş hiç hata eklemiyor.
- **22:39, scroll'un eksikleri kapandı.** Gösterme, focus'u uygulayan layout'ta anchoring'den sonra hesaplanıyor; focus'un gittiği ayıklanmış bir öğe önce yerleşiyor (S7 madde 7, S13 madde 3, 06 §7.8). Tasarımın yazdığı zoom da görünümün merkezini koruyor; aynı anda yazılan offset olduğu gibi uygulanıyor (S6).

**23:32 — Runtime eksikleri kapandı; yoldaki işler bitti.**
- Aynı task'ta silinen bir öğenin anahtarına yapılan yeniden adlandırma artık spec'teki gibi: yeniden adlandırılan kopya anahtarı alıyor, silinenin kopyası unmount oluyor (07 §9 madde 5).
- Controlled'dan uncontrolled'a geçen bir bind leaf son değerini tutuyor (schema/00 §9.3 madde 5). Geri alınan bir handler bu değeri kirletemiyor (07 §4.3). Bıraktığı transaction'daki built-in yazma kalıcı (07 §4.1 madde 4).
- Tek yönlü `edge` leaf'lerde (focus, `input.selection`) kullanıcının yaptığı değişiklik artık etkili (schema/00 §9.2 madde 3).
- Her biri bağımsız incelemeden, mutasyon testlerinden ve deneme kapısından geçti; playground çıktıları birebir aynı.
- Kalan küçük durumlar "Bilinen eksikler"de. Kurucunun isteğiyle burada durdum; MVP 2'nin A4 aşaması ve performans yol haritasının 2–6. adımları, kurucu "devam" deyince başlayacak.

**20:23 — Metin girişinin üç eksiği kapandı.**
- Her task'ın sonunda odaktaki input, task'ın değere ve satırlara yazdıklarıyla eşitleniyor; environment task'ı da dahil.
- Satırlar son layout'tan değil, o anki değerlerinden okunuyor. Bir satırla biten session commit'ini onu bitiren task'ta yapıyor (06 §9.3 madde 3).
- Core bir composition'ı kendisi bitirince session `reset: true` taşıyor (09 §6.1 madde 5).
- Playground çıktıları değişmedi, deneme kapısı yeşil.
- Kalan iki sınır durumu "Bilinen eksikler"de.

**17:36 — MVP 2 A1, web HTTP taşıması birleşti.**
- `http` request'i sınıra ve web wire'ına eklendi (etiket 15; eski fixture'lar baytı baytına aynı).
- Web shell request'i fetch ile gönderiyor: head gelene kadar timeout, `http-cancel`, `credentials: omit`, önbellek yok, sıralı response parçaları, multipart ve WebSocket. Sadece https ve loopback http gidiyor.
- `?bindings=` load mesajıyla iletiliyor; verilmezse yükleme yolu aynı.
- Playground'un çıktıları değişmedi (deneme kapısı yeşil). Canlı denemede GET 200, POST 201, 409, timeout ve iptal doğru.
- İnceleme testleri 19 kasıtlı bozmayla sınadı; 16'sını yakaladılar. Core yanıtları A4'e kadar okumuyor; macOS'un HTTP gönderimi A4'ten önce ayrı bir adım.

**16:13 — macOS shell'in temeli ve MVP 2'nin S0 aşaması birleşti.** 1.091 test geçiyor, `scripts/check.sh` ve deneme kapısı yeşil.
- **macOS shell (1. parti).**
  - AppKit'e hiçbir kütüphane olmadan, doğrudan Objective-C runtime'ı üzerinden bağlanıyor. Bağımsız bir inceleme bütün `unsafe` blokları doğru buldu: çağrı imzaları, bellek, ana thread ve ömürler.
  - Pencere, Retina, ekranın yenilenme hızında tick, mouse, trackpad (kaydırma fazları ve momentum) ve pinch zoom çalışıyor. Tasarım diskte saklanıyor.
  - Gizli bir pencere uygulamayı web'deki gibi askıya alıyor. Güncellenen bir uygulamada yeni paket açılıyor. Sistem saati geri alınsa da engine'in saati donmuyor.
  - Playground'un ilk karesi web shell'inkiyle baytı baytına aynı.
  - İki shell'in ortak parçası `desen-shell` crate'ine ayrıldı.
  - Core'a trackpad pinch zoom'u eklendi. Enter native shell'de activation tuşu değil, Space öyle (06 §6.7).
  - Ölçüm: tam pencere bir kare release'te yaklaşık 21 ms. Bunun 7 ms'si yeni görüntünün ekrana aktarılması; ikinci partide yeniden kullanılan bir buffer'la düşecek.
- **MVP 2, S0.**
  - Tasks'ın cevap anahtarı, iki `bindings.json`, yerel API, `scripts/trial.sh` ve deneme kapısı kuruldu. `desen check` cevap anahtarında tam olarak üç R7403 veriyor.
  - Deneme kapısını iki ajan bilerek bozmaya çalıştı: playground dosyası, kareler, kayıt baytları, kayıt anahtarı, schema satırları, devre dışı testler ve package kimliği. Kapı her birini yakaladı.
  - Son denemede, kapının kendi kopyasını "hep ok de" diye değiştiren bir commit kapıyı atlatabildi. Bu yüzden kapı artık main'in checkout'undan çalışıyor ve dalı yargılıyor.
  - Yedeklenen tasarım yeni kodla hatasız yükleniyor ve baytı baytına aynı geri yazılıyor.

**13:54 — Performans yol haritasının 1. adımı tamam.** Dört dal birleşti; 1.000 test geçiyor. Ölçümler release build'de, native:

| | Önce | Sonra |
|---|---|---|
| Playground: panel açılışı (1.196 thing kurulur) | 60 ms | 31 ms |
| Playground: seçim değişimi | 70–80 ms | 2,5 ms |
| Playground: Enter ile commit | 7,6 ms | 5,6 ms |
| 10.000 öğe: açılış | 3,8 sn | 0,37 sn |
| 10.000 öğe: bir öğeyi düzenlemek | 0,85–1,8 sn | 88 ms |
| 10.000 öğe: kaydırma karesi | 371 ms | 133 ms |

- **Property modeli:** Atanamayan property'ler artık reaktif node yaratmıyor; thing başına node sayısı 58'den 14,5'e düştü. Property'ler string yerine derlemede doğrulanan sayısal kimliklerle taşınıyor.
- **Metin:** Sadece gereken an şekilleniyor; şekillenmiş metin paylaşılan, sınırlı bir önbellekte tutuluyor. Panel açılışında şekillenen paragraf 792'den 72'ye indi.
- **Algoritmalar:** Anahtar eşleştirme, reaktif graf ve state hücresi sayımı karesel olmaktan çıktı; 10.000 öğede ölçümler artık doğrusal büyüyor.
- **Playground:** Satırlar path'le anahtarlanıyor ve seçim değişince yerinde kalıyor.
- **Doğrulama:** Her dalda çıktıların birebir aynı kaldığı, kare, piksel ve semantics özetleriyle doğrulandı.
- **Kalan:** 10.000 öğede kaydırma hâlâ O(N). Engine her karede bütün thing'leri yokluyor. Bunu yol haritasının 4–6. adımları çözer.

**13:40 — MVP 2 onaylandı, S0 başladı** ([mvp-2.md](mvp-2.md)). Kurucu küçük uygulama denemesini onayladı. Uygulama içi tarayıcıdaki playground kaydı `.work/backup/`'a yedeklendi. S0; iskeleti, yerel API'yi, deneme scriptini ve playground'u koruyan kapıları kuruyor. Ardından ikinci bir ajan, playground'u bilerek bozarak kapıların bunu yakaladığını kanıtlayacak. A1, macOS shell'in temeli birleşince; A4, performans dalgasının son ajanı birleşince başlayacak.

**13:27 — macOS shell başladı.** Kurucu onayladı. İkinci bir shell, core'un web'e özgü varsayım taşımadığını sürekli kanıtlayacak. AppKit'e hiçbir kütüphane olmadan, doğrudan Objective-C runtime'ı üzerinden bağlanılıyor (decisions.md #6). İlk parti temeli kuruyor: pencere, piksellerin ekrana basılması, ekranın yenilenme hızında tick, package yükleme ve launch, mouse ve trackpad (web'in veremediği kaydırma fazları ve momentum dahil), boyut ve Retina ölçeği, diskte kalıcılık. İkinci parti klavyeyi, IME ile metin girişini, panoyu, imleci, menüleri ve platform ayarlarını ekleyecek.

**13:21 — Web'de içerik kararı** ([web.md](web.md)). Kurucunun sorusu üzerine arama motorlarının ve ajanların sayfaları nasıl okuduğu kaynaklarıyla araştırıldı ve bağımsız olarak sorgulandı. Sorunun kaynağı tembellik değil, canvas ve içeriksiz sunucu yanıtı. Sunucuda gerçek HTML zorunlu oldu; tarayıcı devralırken içerik azalmıyor; sonuç sayfalarının URL'i var; font'lar wasm'dan çıkıyor. Performans tasarımının sayfada aramayı erteleyen D12 kararı geri çekildi.

**12:56 — 5. dalga birleşti.** 961 test geçiyor, `scripts/check.sh` yeşil.
- **Layout artık derinlikte üstel değil.** Baseline'lar layout başına bir kez çözülüyor. Ölçülen boyutlar layout sonuna kadar saklanıyor. Bir flow çocuklarını sadece okuduğu kadar ölçüyor. Eskiden 64 seviye iç içe baseline satırı 60 saniyede bitmiyordu; şimdi 256 seviye yaklaşık 0,5 ms sürüyor. Her flow ve hizalama türü 256 derinlikte zaman sınırıyla test ediliyor. Sonuçların değişmediği, bütün layout sahnelerinin ve 1.500 rastgele ağacın çıktısının birebir karşılaştırılmasıyla ve basit bir referans çözücüye karşı rastgele testlerle doğrulandı.
- **Metin girişi.** Focus bir layout task'ında kaybolunca IME'nin bitmiş metni artık kaybolmuyor. Aynı türden dört hata daha düzeldi: bir outcome'un yarısı hesaplanıp atılıyordu. Yapıştırmanın `position`'ı son pointer konumunu veriyor.

**12:08 — Tembel maddeleşmenin tasarımı kabul edildi** ([performance.md](performance.md)). Üç yaklaşım yazıldı ve üç mercekten (anlam, ölçek, vizyon) değerlendirildi. Kazanan tasarımda "mount" dilin kavramı olarak kalıyor ve anlamı değişmiyor. Engine'in bir thing için kurduğu her şey, gözlenemeyen bir önbellek oluyor. `scroll.virtualization` kalkıyor ve her scroller otomatik olarak ayıklıyor. Maliyet sınırları spec'e karmaşıklık garantisi olarak giriyor. Reddedilen tasarım, ekran dışındaki öğeleri uyutuyordu; aramaların `none` dönmesi ve lifecycle'ın kaydırmaya bağlı olması tasarımın anlamını değiştiriyordu. Spec değişiklikleri engine'le birlikte, yol haritasının adımlarında girecek.

**11:24 — Performans araştırması.** Playground'da seçim karesi yaklaşık 60 ms sürüyordu. Ölçüm, profil ve 100–10.000 öğelik liste testleriyle incelendi:
- Karenin %73'ü engine'in her thing'in yaklaşık 50 property'sini okumasıydı. Bu okumaların %88'i atanmamış property'lerdi ve her biri kalıcı bir reaktif node yaratıyordu. Layout %1, çizim %2 sürüyordu.
- Üç yerel düzeltmenin prototipi kareyi, piksel aynı kalarak 70 ms'den 32 ms'ye indirdi. Panel satırlarını path'e göre anahtarlamak seçim değişimini 80 ms'den 5 ms'ye indirdi.
- Büyük listelerde engine ölçeklenmiyor. 1.000 öğede kaydırma karesi 16 ms, 10.000'de 371 ms; tek bir öğeyi düzenlemek karesel büyüyor. Üç sebebi var: sanallaştırma öğeleri kurmayı atlamıyor; engine her karede bütün thing'leri yokluyor; anahtar eşleştirmede karesel kod var.
- Temel sağlam: reaktif çekirdek, anahtarlı kimlik, frame modeli ve core ile renderer arasındaki ayrım.

Kararlar (decisions.md #13, #18–#20): performans mimarinin garantisidir ve tasarımcı hiçbir performans ayarı yapmaz; GPU renderer ticari mobil yayından önce şarttır ve web'de core bir Worker'da çalışır; görselleri core arayüzü bekletmeden çözer; web'de semantics tree DOM'a yansıtılır. Ölçülen düzeltmeler uygulanıyor ve genel tembel maddeleşmenin tasarımı hazırlanıyor.

**09:35 — 4. dalga birleşti.** 941 test geçiyor, `scripts/check.sh` yeşil.
- **Statik bilgi kanalı.** Checker her ifade node'u için statik bilgileri (tip testleri, `??`'nin hedef tipi, çağrının seçilen overload'u ve sonuç tipi) node adresiyle kaydediyor. `compile::Program` bunları taşıyor, evaluator `Env::statics` ile okuyor. Bununla şunlar spec'teki gibi çalışıyor: `any ?? b` cast'i, record ve map ayrımıyla `put`, `merge` ve `delete-at`, boş `sum`'ın zero value'su ve checker'ın seçtiği overload'un runtime'da çalışması.
- **Sabit çağrılar.** Engine'in taşımadığı bir function'ın sabit çağrısı artık panelde yanlış bir D2605 vermiyor (örneğin `upper("a")`).
- **Emit kuyruğu.** Enter ve ayrılma commit'leri ve clipboard komutları built-in event olarak kuyruğa giriyor; engine kuyruğu boşalana kadar işliyor (06 §4.8, §9.3).
- **R7403.** Load kapısı gerçeklenmeyen yapıları R7403 ile bildiriyor. `desen check` de aynı kapıyı çalıştırıyor, bu yüzden `docs/samples` örnekleri artık R7403 hatalarıyla çıkıyor.
- **Tarayıcıda bulunan bir playground hatası.** `any ?? text` cast'i spec'teki gibi çalışınca, `identity.metadata: { label: 5 }` Layers satırını R7006 ile boş bırakıyordu. Spec'e göre etiket sadece text'tir (schema/01 I3); playground artık text olmayan bir değerde sıradaki adı gösteriyor. Testi eklendi.
- **THING_DEPTH.** Runtime 256'dan derin thing'leri mount etmiyor (R7214); engine her scene'de aynı sınırı uyguluyor ve layout'taki sessiz kesme kalktı. Tam derinlikte bir ağacın layout, boya ve isabet testi 1 MiB stack'te (wasm'ın stack'i) test ediliyor.

**08:30 — 3. dalga birleşti.** 920 test geçiyor, `scripts/check.sh` yeşil. Playground tarayıcıda yeniden denendi: açılış, seçim, panel kaydırma ve Tab'la odağın gösterilmesi çalışıyor.
- **Runtime:** Kardeşler child sırasıyla unmount oluyor. Live state sınırı (R7206) her commit'te denetleniyor ve aşan transaction bütünüyle geri alınıyor. Aralıklar süre, açı ve `every item` biçimlerini okuyor. `increment` time üzerinde çalışıyor. Lifecycle listener'ları çalışıyor. Built-in event'ler için emit kuyruğu hazır.
- **Load:** Başarısız her load tek bir R7401 ve sebebinin konumlu diagnostic'lerini veriyor. Engine'in gerçeklemediği bir yapıyı kullanan package artık runtime'da R7005'le değil, load'da reddediliyor.
- **Checker ve evaluator:** Adlı type'lı union'lar, `symbol | symbol`, `check-value`'nun konumları ve kodları, iç içe `none` type'ı düzeldi. İkinci, kullanılmayan sabit evaluator'ı silindi.
- **Syntax, renderer, CLI:** `0% + N` katlanıyor. Renderer glyph'leri spec'teki gibi tam konumlarında çiziyor ve derin katmanları iteratif geziyor.
- **Semantics:** Core artık semantics diff'ini üretiyor (09 §5.9): rol, ad, state'ler, bounds, `activate` action'ı; ekleme, güncelleme ve silme.
- **Scroll:** Anchoring (S13) çalışıyor. Scroll modeli f64'e geçti; büyük offset'lerde wheel delta'ları kaybolmuyor.

Spec'e dört karar eklendi (Açık kararlar'da): THING_DEPTH ve R7214, R7403, overload seçiminin statik olması ve `inside`'ın Rect formunun önce gelmesi.

**07:00 — 3. dalga başladı.** Yedi ajan ayrı worktree'lerde çalışıyor:
- İncelemenin kalan 26 küçük bulgusu: runtime, load, eval ve types, check, syntax, renderer ve CLI.
- MVP kapsamında olup eksik kalan iki engine parçası: semantics diff ve scroll anchoring (S13).
- Engine'in gerçeklemediği bir yapıyı kullanan package artık runtime'da R7005'le değil, load'da R7401'le reddedilecek. R7005'in anlamı "domain dışı argüman"dır.

**06:50 — mvp.md'nin kuralları tarayıcıda tek tek denendi.** Hepsi yazıldığı gibi çalışıyor:
- **Açılış temizliği:** Yeni doğmuş thing seçiliyken sayfa kapanınca bir sonraki açılışta o boş thing yok oluyor.
- **Pages:** "+ Page" boş bir Page 2 doğurup açıyor. Page 1'e dönülünce boş Page 2 yok oluyor.
- **Hatalı değer:** `existence.opacity: abc` input'un altında "Expected `number?`, found the symbol `abc`." hatasını ve kırmızı kenarlığı gösteriyor, değer atanmıyor. `0.5` yazılınca kare yarı saydam oluyor.
- **Silme:** Input'u boşaltmak ya da `none` yazmak property'yi siliyor.
- **Etiket:** `identity.metadata: { label: "Header" }` Layers satırını "Header" yapıyor.
- **Seçim:** Canvas'ta bir thing'e tıklamak onu seçiyor, boş alana tıklamak seçimi kaldırıyor. Seçim yokken panel kapanıyor, canvas genişliyor ve toolbar yeni ortaya kayıyor.
- **Yaşam kuralı:** Property almamış yeni thing, seçim ondan ayrılınca yok oluyor.
- **Tıklamadan önce commit:** Enter'a basmadan yazılan değer, boş alana tıklanınca önce doğru thing'e atanıyor, sonra seçim kalkıyor.
- **Canvas:** Wheel dikey, shift+wheel yatay kaydırıyor. ctrl+wheel imlecin altındaki noktayı sabit tutarak zoom yapıyor.
- **Kalıcılık:** Sayfa yenilenince thing'ler geri geliyor.

Bir kusur bulunup düzeltildi. Zoom'lu ya da kaydırılmış canvas'ta doğum noktası `182.2903527312764` gibi ham değerlerle yazılıyordu; artık tam piksele yuvarlanıyor (mvp.md'ye eklendi).

**06:00 — Playground tarayıcıda çalışıyor.** `scripts/playground.sh` ile açılıyor. Tarayıcıda denenip doğrulananlar:
- **Açılış:** Pages ve Layers panelleri, canvas ve Add/Select toolbar'ı çiziliyor. Metinler Google Sans ile, input değerleri mono fontla çiziliyor.
- **Add:** Tool'a tıklanıyor, sonra canvas'a tıklanınca yeni doğmuş thing ekleniyor. Tıklanan noktada doğum işareti çıkıyor, Layers'ta `thing-1` seçili geliyor ve tool Select'e dönüyor.
- **Properties paneli:** `data.schema`'dan üretiliyor, sanallaştırılmış olarak kayıyor ve scrollbar'ı görünüyor.
- **Değer yazma:** `geometry.size: 120` Enter'la atanıyor ve doğum noktası `geometry.position.x`/`.y` olarak kendiliğinden yazılıyor. `appearance.fill.color: #0D99FF` ile mavi kare, `appearance.border.radius: 24` ile köşeler yuvarlanıyor.
- **Seçimi bırakmak:** Boş alana tıklayınca seçim kalkıyor ve panel kapanıyor.
- **İç içe thing:** Karenin içine tıklanınca `thing-2`, Layers'ta `thing-1`'in altında bir kademe içeride doğuyor.
- **Kalıcılık:** Sayfa yenilenince tasarım `localStorage`'dan geri geliyor.
- **Performans (native release):** Panel açılışı 57 ms, tekerlekle kaydırma 5,5 ms, commit 7,5 ms. Tarayıcıda 50 ms'yi aşan bir iş yok.

**05:50 — İnceleme.** Birleşen kod dört alanda tarandı ve 18 doğrulanmış bulgu çıktı. Bunların 16'sı üç ajana düzeltmeye verildi. Kalan ikisi engine'e bağlı; biri web shell bağlantısıydı ve engine ajanı onu kapattı.

**05:15 — 2. dalga birleşti: dil ve runtime tamam.**
- `eval`: ifadeler, operatörler, `match`, cast'ler, function kütüphanesi. Playground'un kendi ifadeleri gerçek dosyalardan okunup doğru sonuç veriyor.
  - CLDR, tzdb, tam büyük-küçük harf dönüşümü, markdown ve URL gerektiren function'lar R7005 ile başarısız oluyor. Bunlar raporlandı.
- `check`: checker, `check-value`, `desen check` ve `desen fmt`. `desen check playground.desen` hatasız, `desen fmt` hiçbir dosyayı değiştirmiyor. Örnek sample'larda sadece iki doğru uyarı çıkıyor (etiketsiz listbox ve input).
- `runtime`: şunların hepsi çalışıyor:
  - thing ağacı, template'ler ve instance'lar, `each` reconciliation, spread ve öncelik
  - action'lar, event dispatch ve custom event'ler, watcher'lar, transaction ve savepoint'ler
  - persistence (SHA-256 adres, JSON blob), launch
  - Ekransız playground testleri: açılış, Add, yaşam kuralı, property yazma ve yeniden açılışta geri gelme, Pages paneli.
  - Seçim değişince yaklaşık 1.200 thing'lik panel 8,6 ms'de yeniden kuruluyor.
- `paragraph`: paragraf düzeni, font registry, layout ölçümü, input ve etkileşim adaptörleri.
- Lexer'da bir hata bulundu ve düzeltildi: interpolation içindeki bir parantezde metin yazılabiliyordu (D0017).
- **Disk.** Ajanların build dizinleri diski doldurdu. Birleşen worktree'ler kaldırıldı ve dev build'lerde debug bilgisi azaltıldı; şu an 13 GB boş.

**04:35 — Engine ajanı başladı (3. dalga).**
- Önce runtime'dan bağımsız kısmı kuruyor: mesaj ve frame döngüsü, paragraflı layout, paint, hit-testing ve çıktılar.
- Runtime main'e gelince onu bu yapıya bağlayacak; ardından input yönlendirmesini ve readout'ları ekleyecek.
- Son adımda web shell'e bağlayacak ve playground'u ekransız uçtan uca çalıştıracak.

Evaluator ile paragraf düzeninin ara hali main'e birleştirildi. Schema'daki bütün options facet'leri §15.2 notasyonunda yazıldı, 513 satır notu İngilizceye çevrildi.

**04:15 — Çizim zinciri uçtan uca çalışıyor.** Runtime olmadan, playground'un iskeleti elle verilen property değerlerinden çizildi ve pikseller doğru yerlerde çıktı: kenar çubuğu, canvas, köşeleri yuvarlatılmış toolbar, properties panel, 1 ve 2 density. Zincir: property değerleri → layout → paint → CPU renderer. Engine'e bu arada şunlar eklendi: property'leri layout ve paint girdilerine çeviren eşleme, hit-testing (06 §4.12), etkin cursor (P3–P5) ve web shell'in CPU renderer bağlantısı.

**03:55 — Engine'in ilk parçaları ve yapıştırma.**
- Engine'in mesaj akışı hazır: aynı pointer'ın ardışık move'ları ve progress'ler birleşiyor, zaman geri gitmiyor.
- `load` adımları hazır: hash, archive, header, engine gereksinimi ve parse. Playground arşivden okunuyor.
- Yapıştırılan içerik artık mod+v `key` input'unun `clipboard` alanıyla geliyor (09 §4.4). Wire biçimi 2. sürüme geçti.
- `desen serve --package` paketi her istekte yeniden arşivliyor. `scripts/playground.sh` build edip sunuyor.

**03:45 — 2. dalga başladı.**
- `eval`: ifade anlamı ve function kütüphanesi.
- `check`: checker, `check-value`, `desen check` ve `desen fmt`.
- `runtime`: thing ağacı, template ve instance'lar, `each`, spread, action'lar, event'ler, watcher'lar, transaction'lar, persistence ve launch.
- `paragraph`: paragraf düzeni ve diğer modüllere adaptörler.

Bu dalganın ortak arayüzleri önce yazıldı:
- `eval::Env`: evaluator ile runtime arasındaki sınır.
- `Value::Thing`: runtime'daki thing referansı.
- `types::lower`: belge tip node'larını ve schema tip metinlerini semantik tiplere çeviriyor. Schema'daki 288 leaf tipinin hepsi okunuyor.

**03:40 — 1. dalga birleşti.**
- `syntax`: bütün gramer, belge modeli, note'lar ve canonical printer. Playground ve örneklerdeki 42 `.dsn` bloğu birebir round-trip ediyor. 1.500 rastgele belge ve 3.000 bozulmuş metinde panic yok.
- `schema`: 785 entry, schema/00 §2'deki bütün alanlar, §19 lint'i.
- `base`: deterministik math (1 ulp içinde), SHA-256, JSON, ECMAScript sayı metni, SplitMix64, `DSNPKG1`.
- `unicode`: NFC, grapheme ve kelime sınırları. Resmî Unicode 16 conformance testlerinin hepsi ve Node Intl.Segmenter ile birebir karşılaştırma geçiyor. Satır kırma UAX #14'e göre çalışıyor.
- `text`: TrueType ve variable font okuma, Google Sans 400–700 düz ve italic, kerning ve mark konumları (CoreText ile aynı sonuç), shaping.
- `render`: CPU renderer. Anti-aliasing, katmanlar, köşe yuvarlama, kenarlıklar, gradient'ler, gölgeler ve glyph'ler çalışıyor. Tam kare 8,2 ms, damage'lı yeniden çizim 0,25 ms.
- `shell`: wasm C ABI'si, ikili wire biçimi (Rust ve JS birebir), tarayıcı katmanı (pointer, klavye, IME, clipboard, storage, cursor) ve `desen serve`.

**03:35 — Layout, paint ve etkileşim birleşti.**
- `layout`: bütün flow'lar (grid ve wrap dahil), boyutlar, min/max, konumlar, scroll, zoom, virtualization ve space dönüşümleri. 76 test. 5352 node'luk bir ağaç 0,79 ms'de yerleşiyor.
- `paint`: Frame üretimi, kararlı id'ler, damage, pixel snapping, glyph resource yaşam döngüsü ve scrollbar'lar. 48 test.
- `interaction`: tuş adları ve chord'lar, pointer jest makinesi (click sayımı, SLOP, claim'ler), focus ve Tab sırası, wheel/scroll/zoom, metin düzenleme modeli (C17, IME, undo). 107 test.
- Eksik bırakılanlar raporlandı: anchor'lar, touch, typeahead, snapping ve momentum.

**02:52 — Etkileşim ajanı başladı.** Pointer jest makinesi, tuş adları ve chord'lar, focus ve Tab sırası, wheel/scroll/zoom ve metin düzenleme modeli (C17), saf ve test edilebilir bileşenler olarak yazılıyor.

**02:50 — Reaktif graf tamam.** Runtime'ın temeli: versiyonlu cell'ler, lazy derived node'lar, dinamik bağımlılık, eşit sonuçta okuyucuları kirletmeme, döngü tespiti (R7010), savepoint'le geri alma (07 §4–§5). 9 test.

**02:47 — Tip modeli tamam.** Normal form, atanabilirlik ve eşdeğerlik (05 §3.7–§3.8), zero value'lar (§2.3), `desen::` engine tipleri (§4).

**02:45 — Layout ve paint ajanları başladı.** Layout: box model, flow'lar, scroll ve zoom. Paint: Frame üretimi, kararlı id'ler, damage, pixel snapping.

**02:40 — 1. dalga başladı.** Yedi ajan ayrı git worktree'lerinde paralel çalışıyor:
- `syntax`: lexer, parser, belge modeli, note'lar, canonical printer, NFC.
- `schema`: `data.schema`'nın bütün entry'leri ve lint.
- `base`: deterministik math, SHA-256, JSON, SplitMix64, `DSNPKG1` archive.
- `unicode`: UAX #29 (grapheme, kelime), UAX #14 (satır kırma).
- `text`: TrueType ve variable font okuma, outline'lar, shaping, kerning.
- `render`: CPU renderer.
- `shell`: web shell'in platform katmanı, JS katmanı, `desen serve`.

**02:35 — M0 tamam.** Cargo workspace (Rust 1.90.0, 2024 edition), crate iskeleti, `desen-frame` sınır tipleri (09 §3–§6), spec'ten üretilen `data.schema` sırası ve diagnostic registry'si (10 §6). `scripts/check.sh` yerel kapıdır: generator kontrolleri, fmt, clippy, testler ve wasm build'i.

**02:20 — Doküman düzeltmeleri başladı.** Sample ve playground incelemesinin bulduğu çelişkiler üç kümede düzeltiliyor (editor komutları, dil anlamı, MVP ve engine sınırı), ardından bütün dokümanlarda çelişki taraması yapılıyor.

## Sıradaki işler

Bir sonraki oturumda ilk bakılacaklar. Yapılanlar buradan silinir.
- **React karşılaştırması.** Aynı playground React'le yazılır ve aynı ölçümlerle karşılaştırılır ([founder-questions.md](founder-questions.md), 2026-09-28).
- **iOS planı.** Önce core'a dokunmatik girdi, sonra iOS shell'i. Rust'ın iOS target'larını indirmek onay ister.
- **MVP2 B1b:** Kurucu başlangıcı onayladı. Korunmuş tipli değer kurucu taslağını doğrulanmış tabana uyarla; kalan kontrol, rastgele akış ve performans kanıtlarını tamamla ([mvp-2.md](mvp-2.md)). Performans yol haritasının 0. ve 2–6. adımları ayrı işlerdir ([performance.md](performance.md)).
- **İndirme onayları:** font'lar ve Unicode `LineBreak.txt` (aşağıda, Açık kararlar).

## Bilinen eksikler

Spec'e göre engine'in henüz yapmadığı ya da geç yaptığı şeyler. Her biri düzeltilecek; kapananlar buradan silinir.
- **Metin girişi.** Bir task'ın watcher'larının odaktaki input'a yazdıkları ancak sonraki task'ta modele ulaşıyor; eşitleme settle'dan önce çalışıyor. Bir handler'ın yazdığı satırlar, aynı task'ın built-in düzenlemesine henüz yansımıyor. Pencere focus kaybının etkileri environment task'ında değil, hemen ardındaki task'ta çalışıyor (06 §5.11 madde 2).
- **Bind leaf'ler.** Bir satırın bıraktığı `scroll.offset`'e scroll tuşları (S9), pinch'in başladığı andaki scroller seçimi ve sürükleyerek kaydırma hâlâ son layout'taki kaynağa göre davranıyor; wheel doğru. Engine tasarımın offset yazımını değerin değişmesinden anlıyor: offset'i ve zoom'u ayrı task'larda ama aynı layout'tan önce yazmak "aynı task'ta" sayılıyor, offset'i aynı değere yazmak ise görülmüyor (S6). Hiçbiri playground'da oluşmuyor.
- **macOS IME.** Tek bir tuş basışında yazma, composition ve yeniden yazma arka arkaya gelirse shell hem bir `key` hem bir `insert` gönderebiliyor (09 §6.3 madde 1). Nadir.
- **Gösterme.** Bir layout task'ının içinde yapılan bir focus hareketi bir frame geç gösterilir (06 §7.8). Bugün bunu yapan bir kod yolu yok.
- **Optional'ı adlandıran type'lar.** `type Maybe = text?` ile yazılan bir alan ya da parameter contract'ta ve binding adapter'da optional. Record literal'lerinin checker'ı, runtime cast'i ve template parameter'ları onu henüz required sayıyor (05 §3.3 madde 1).

## Açık kararlar (sabah onayın gereken)

- **THING_DEPTH (07 §8.7).** Layout 256'dan derin thing'leri spec'te karşılığı olmadan sessizce atlıyordu. Yerine bir sınır kondu: 256'dan derine düşecek bir thing mount edilmez ve R7214 verilir. RECURSION_DEPTH ve EMBED_DEPTH ile aynı kalıptır.
- **R7403 (09 §7.3).** Language 1'in bir kısmını gerçekleyen bir engine build'i, gerçeklemediği bir yapıyı kullanan package'ı load'da reddeder ve her kullanımı konumuyla bildirir; `desen check` de aynı kullanımları gösterir. Liste mvp-subset.md'dedir. Bu yüzden `docs/samples` örnekleri ilk engine'de açılmaz.
- **Overload seçimi (05 §14.2).** Seçim statiktir ve runtime checker'ın seçtiği overload'u çalıştırır. Bir overload argument'larını kendi çağrısıymış gibi kontrol eder. `inside`'ın Rect formu artık önce gelir; önceki sırada hiç seçilemiyordu, çünkü her Rect aynı zamanda bir Point'tir.
- **Spec netleştirmeleri.** Engine yazılırken spec'in sustuğu yerler, uygulamanın okumasıyla dolduruldu: R7206'nın neyi geri aldığı (built-in yazımları dahil), listener'ların ne zaman bağlanıp ayrıldığı, cell sayımı, semantics diff'inin uygulanma sırası ve sadece focus değişince de gittiği, adlandırılmış type'lı union'lar, `0% + 5`. A1 ile A4 çelişiyordu: artık presentational bir node descendant'larının metniyle sadece role'ü içerikle adlandırılıyorsa adlanır (ARIA'daki gibi).
- **Semantics'te iki boşluk (MVP dışı, sonra karar).** Bir node'un hangi assist action'larını listelediği ve custom action'ların etiketiyle nasıl taşınacağı tanımsız. `level`, `position`, `set-size`, `orientation`, `shortcut`, `language` ve `value.*` satırlarının SemanticsNode'da nerede taşınacağı da tanımsız. Önerim: action'lar capability'ye göre listelensin ve custom'lar için `{ name, label }` alanı eklensin; satırlar `states` içinde, satır adıyla taşınsın.
- **`any ?? []` tuzağı (05 §12 madde 3).** `a ?? b`'de `a` `any` ise `a`'nın değeri `b`'nin tipine cast edilir. Beklenen tip yoksa `[]`'in tipi `list<never>`'dır, bu yüzden `let $x = $any ?? []` dolu her list'te R7006 verir. Spec şimdi bunu açıkça yazıyor. Önerim: bu konumda `never` elemanlı bir literal'in hedefi `list<any>` ve `map<any>` olsun.
- **Referans biçimi.** `§` sadece başlık numarasıdır; bir madde `§8.7 madde 3`, İngilizce metinde `§8.7 item 3` diye anılır (language/README.md). Mevcut 33 referans bu biçime getirildi.

- **Web'de native edit menüsü (U9.4).** Tarayıcı kendi context menüsünü istek üzerine açamıyor. 09 §5.10'a göre web shell `edit-menu` isteğini yok sayıyor; kopyala, kes ve yapıştır tuş chord'larıyla ve tarayıcının Edit menüsüyle çalışıyor. İki yol var:
  - Tarayıcının menüsünü odaktaki metin alanında kendiliğinden açmasına izin vermek. Bu durumda tasarımın `prevent`'i web'de menüyü iptal edemez.
  - Kısıtı decisions.md #15'e not olarak eklemek.
- **Shadow token'ı.** tokens.md artık shadow token'ını `list<Shadow>` type'lı bir leaf token'ı olarak tanımlıyor. `appearance.effect.shadow` birden çok gölge taşıyan bir leaf olduğu için bu seçildi. Tek bir `Shadow` token'ı da listenin elemanı olabiliyor. U7.2 "composite token bir group'a verilir" diyordu; shadow bu açıdan istisna oldu. Onayın gerekiyor.
- **mvp.md örneği.** Properties panel örneğindeki `manipulation.draggable [true]` satırı `[move]` oldu. Bu satırın type'ı `move | copy | link` olduğu için `true` geçersizdi.
- **language.md'de iki netleştirme.** Anlam değişmedi, onaylanmış metin daha kesin hale geldi:
  - Satır kırma eşikleri açıkça yazıldı: 4'ten fazla eleman ya da 2 seviyeden derin iç içelik. U10'daki kuralın aynısı.
  - Tarihsel `none`/schema default açıklaması, 29–30 Eylül yokluk kararıyla değişti: açık `none` daha zayıf tasarım kaynağını kullanabilir; kaynak yoksa ham değer `none` kalır, başarısız kazanan ifade ise daha zayıf kaynakla örtülmez.

- **Font'lar.** İnternetten indirmeden, diskteki açık lisanslı dosyalar kullanıldı. `sans` için Google Sans variable font'ları seçildi (SIL OFL 1.1): ağırlıklar 400–700, düz ve italic. `mono` için Liberation Mono 1.04 kullanıldı; lisansı Liberation 1.x lisansıdır ve 700 ağırlığı yoktur. Tam OFL metni ve daha iyi bir mono font için indirme onayı gerekiyor.
- **Unicode verisi.** Spec Unicode 16.0.0'ı sabitliyor. Resmî UCD dosyaları diskte yok, bu yüzden veriler şöyle toplandı:
  - Normalizasyon: Python 3.14'ün `unicodedata`'sı. Bu doğrudan 16.0.0'dır.
  - Grapheme ve kelime sınırları: macOS ICU'sundan alındı ve Node 24'ün ICU 77'siyle (Unicode 16.0) birebir karşılaştırılıyor.
  - Satır kırma (`Line_Break`): macOS ICU'sundan, 16.0'da atanmış karakterlerle sınırlı olarak alındı. Ancak macOS ICU'su Unicode 17.0'dır ve bu veri 16.0 karşılığıyla doğrulanamıyor.

  Resmî `LineBreak.txt` ve test dosyalarını indirme onayı gerekiyor. Generator ara dosyaları UCD biçiminde yazıyor, bu yüzden resmî dosyalar geldiğinde kod değişmez.

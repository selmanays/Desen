# Performans mimarisi

Son güncelleme: 2026-09-30

İlke [decisions.md](decisions.md) #18'dedir: engine sadece görüneni ve değişeni hesaplar, tasarımcı hiçbir performans ayarı yapmaz. Bu doküman ilkenin nasıl gerçekleneceğini söyler. Kabul edilmiş bir tasarımdır; spec değişiklikleri engine'le birlikte, yol haritasının adımlarında girer. O zamana kadar geçerli kurallar spec'tekilerdir.

29 Eylül düzeltmesi: mevcut S7 ayıklaması bütün scroller’larda otomatik çalışır; `scroll.virtualization` şemadan kaldırıldı. Bu değişiklik aşağıdaki boyut ağacını, tembel mount önbelleğini veya yeni semantics biçimini tamamlamaz. Mevcut `each` kapsamı ve mount yaşamı korunur. Boş ölçüden sonra büyüyen içerik yeniden ölçülür; görünen bir kopyanın gerçek ölçümü aynı kapsamdaki iç içe kopyaları da içerir. Böylece her ağaç seviyesi için yeni layout pass’i gerekmez.

Aynı günkü varsayılan düzeltmesinde açık property sayısı artınca commit ölçümü 52 ms ile 50 ms sınırını aştı. Profil, sabit schema tipleri ve fonksiyon imzalarının her kontrolde yeniden ayrıştırıldığını gösterdi. Checker artık bu değişmeyen metinlerin ayrıştırılmış biçimini thread başına saklar; tasarımın kendi tipleri bu önbelleğe girmez. Bütçe ve test senaryosu korundu; commit medyanı 46,98 ms oldu.

MVP 2 typed seçenek adaylarının kapsam kontrolleri aynı baseline belgenin `Model` ve `PackageTypes` hazırlığını paylaşır. Her kapsam kontrolü yine yeni bir checker kullanır; koşul olguları ve lambda local’leri başka adaya taşınmaz. Declaration taslağının geçici belgesi kendi modeliyle kontrol edilir. Sabit engine type tablosu thread başına bir kez kurulur; kopyaları salt okunur veriyi paylaşır ve açık bir kayıt değişikliği önce kopyayı ayırır. Tasarımın kendi türleri bu sabit tabloya girmez. Properties ağacının yalnız seçenek varlığını sorduğu yerde arama ilk kanıtlanan değerde biter; ucuz list/record tanıkları önce denenir. Farklı literal girişlerinin ürettiği eşit özel tanıklar da yalnız bir kez denenir. Değerden bağımsız satır-konumu kuralları package checker ile aynı yardımcıdan okunur; bulunduğu yerde hiçbir değer kabul etmeyen satır için tanık aranmaz. Editör ayrı bir key/role tablosu tutmaz. Kullanıcıya verilen bütün seçeneklerin listesi ve sırası değişmez. Adaylar ve son komut aynı checker’dan geçer; seçenek veya kabul bütçesi kaldırılmaz.

Tamamlama araması, seçilen record/list biçiminin geniş türünü çevresindeki gerçek ifadenin checker’ına sorar. Henüz seçilmeyen alan ve item değerleri özel tür tanığında `any` kalır; bu tanık belgeye yazılmaz. Biçim bağlama uymuyorsa alanların bütün değer kombinasyonları denenmez. Eksik function argument’ı gerçek imzanın aritesinden anlaşılır. Geçerli ve tamamlanmış bir overload, daha uzun başka bir overload bulunduğu için eksik sayılmaz; D2601 tür hatası tek başına kontrolü ertelemez. Daha uzun overload, mevcut argümanlarını kendi parametre bağlamında hatasız kabul etmelidir; geçersiz argümandan dönen kurtarma `any` türü bu kabulün kanıtı değildir. Çağrı sonucunun mevcut erken kontrolü de bu ayrımı kullanır. Özel tamamlama tanığı, declaration ve iç içe değer seçimlerinde o anda denenmekte olan ağaçla denetlenir; açık belge değişmez. Bir aritmetik operand henüz hole ise sonuç tanığı, beklenen türle uyuşan bir tamamlamanın varlığını checker’ın kendi operand/sonuç ilişkisiyle sınar. Çağrı içindeki eksik ifade de seçilen gerçek overload’ın parametre türüyle denetlenir; ilk geçişte çıkan `any`, bu bağlam bilgisini silmez. Test konumundaki eksik aritmetik de aynı olası sonuç kümesini gerçek boolean/presence kuralıyla denetler; hiçbir sonuç test olamıyorsa başka operand çağrıları aranmaz. Gerçek `any` sonucunu açık bırakan yollar korunur. Eşitlikteki eksik aritmetik de aynı olası sonuç kümesini checker’ın mevcut tür-örtüşmesi kuralıyla sınar; hiçbir çift örtüşmüyorsa başka operand çağrıları aranmaz. Bu olası sonuçlar, `??`, üyelik ve iç içe işlem/çağrı dahil bütün üst ifadede aynı checker ile yeniden denetlenir. Her özel denemenin scope, tür ve çağrı bilgisi ayrıdır; sonuç tanığı kaynak hole’larını veya belgeyi tamamlamaz. Normal belgenin eksik-node tanıları aynı kalır; editör ayrı bir operatör tablosu tutmaz.

Tamamlama tanıkları iki sırayla aranır: önce mevcut literal, okuma ve container yolları; bunlar yetmezse açık hole’larda function çağrıları da denenir. Kullanıcının seçtiği çağrı iki geçişte de korunur. Bu sıra yalnız özel aramanındır; sunulan seçenekleri, recursive tür korumasını veya son checker denetimini değiştirmez. Aynı çağrı taramasında aynı sonuç türünün aynı taslak/kapsamda aldığı checker cevabı paylaşılır; fonksiyonların ve argüman aramasının sırası korunur. Çağrı sonuçları ve `N`/`M` tür alanları checker’ın gerçek imzalarından gelir; `lit` parametresi aynı imzanın zorunlu literal biçimini taşır. Tamamlanan argümanlar, record alanları, list item’ları ve action/kontrol dalları özel tanığın güncel ağacında tutulur; sonraki tür kontrolü eski prefix’i görmez. Instance argümanı aynı checker argument kuralıyla denetlenir. Açık dış dalın `any` türü, iç operatörün kendi beklenen türünü silmez; bu yerel bağlam da aynı tür tanığıyla erken kontrol edilir.

Bağımsız inceleme düzeltmesinde mevcut S7 için tam yerleşim referansı eklendi. Layout testleri subtree geometrisini; engine testleri aynı input akışında CPU piksellerini, tıklama hedeflerini, bind sonuçlarını, request ve diagnostic’leri karşılaştırır. Sıfır boyut, taşan çocuklar, clip, fixed içerik, border ve metin taşması kapsanır. Bu testler aşağıdaki üç modlu maddeleşme oracle’ını tamamlamaz; ayıklanan öğelerin layout/lifecycle sonuçları S7’ye göre farklı kalır.

30 Eylül önceki ölçümleri seçim 7,58 ms, commit 48,24 ms, yeniden açma 23,66 ms ile sınırların içinde. Açık taşan sıradan metin artık gerçek glyph outline sınırlarıyla otomatik ayıklanır; tasarımcıdan clipping istenmez. Font/glif sınırı ve son content box ölçümleri önbellekte tutulur; metin veya şekillendirme stili değişince ilgili ölçü yenilenir. Boya ile aynı sayı dönüşümü ve gerçek ekran yoğunluğu/zoom üzerinden baseline yuvarlaması hesaba katılır. Tam yerleşim referansı, kaydırma/zoom/yoğunluk ve metin değişiminde CPU piksellerini ve isabetleri karşılaştırır; ayıklamanın gerçekten gerçekleştiğini de doğrular. Boya üreticisi veya alt ağacın dönüşümü bilinmiyorsa S7 alt ağacı korumaya devam eder. Bu iyileştirme boyut ağacını ve tembel mount'u tamamlamaz. Son sakin ölçümler seçim 5,04 ms, commit 46,91 ms, yeniden açma 23,88 ms ile sınırları geçti; tam kapı ve canlı web/macOS kontrolü build-log'da kayıtlıdır.

Sticky ancestor altında ilk akış konumuyla ayıklamak görünür `each` torunlarını kaybettiriyordu. Dünya dönüşümü sticky kaydırması kesinleşene kadar bilinmeyen tutulur; torunlar ölçülüp yerleşir. Tam yerleşim ve CPU piksel/hit-test referansı bu davranışı doğrular. Pencere dışındaki bazı torunların da yerleşmesi kalan otomatik performans işidir; [karar gerekçesi](decisions/sticky-culling-proof.md) bu tercihi kaydeder.

## Neden

Ölçümler [build-log.md](build-log.md)'dedir (27 Eylül, 11:24). Bugünkü engine her mount edilmiş thing için iş yapar. Sanallaştırma sadece yerleşimi ve çizimi atlar, öğeleri kurmayı atlamaz. Bu yüzden 10.000 öğelik bir listede açılış 3,8 sn, bir kaydırma karesi 371 ms, bellek 1,2 GB'tır.

## Model: mount ve maddeleşme

- **Mount dilin kavramıdır ve anlamı değişmez** ([language/07](language/07-runtime.md) §8). Mount edilmiş bir thing'in state'i, watcher'ları, timer'ları, lifecycle'ı, aramaları, Tab sırası ve semantics tree'deki yeri vardır; ekranda olsun olmasın.
- **Maddeleşme engine'in önbelleğidir.** Engine bir thing için kurduğu her şeyi (hücreler, graph node'ları, layout node'u, şekillenmiş metin, draw part'lar, semantics node'u) istediği an atıp yeniden kurabilir. Yeni kural (07 §5.9): kurmak hiçbir değer çalıştırmaz, başarısız olabilecek hiçbir şeyi değerlendirmez, `uid()` ya da sıra numarası tüketmez. Her message akışı için sonuç, her şeyi her an maddeleşmiş tutan bir engine'inkiyle bit bit aynıdır.
- **Yerleşim terimleri** (schema/03 S7): her scroller'ın içindeki `each` kopyaları her layout'ta ya *yerleşir* ya da *ayıklanır*. Ayıklanan öğe yerini tutar ama yerleşmez, çizilmez, isabet almaz ve semantics diff'ine girmez. Focus, erişilebilirlik imleci, bir capture ya da metin seçimi tutan öğe *tutulur* ve nerede olursa olsun yerleşir.

## Kararlar

1. **Her scroller ayıklar; `scroll.virtualization` kalkar.** Sadece hız için var olan bir ayar tasarımcıya açılmaz (#18, #15).
2. **Spec'in değişen yerleri sadece geometri ve erişilebilirliktir.** Tasarımın davranışı değişmez. Değişiklikler aşağıdaki listededir.
3. **Kaydırma ekseninde boyutlar 1/64 px'e yuvarlanır.** Böylece öğe konumları O(log N)'lik bir ağaçla toplanır ve determinizm bozulmaz (07 §14).
4. **Pencere kenarındaki öğeler kare başına bütçeyle doldurulur.** Görünen alan her zaman tamdır.
5. **Semantics tree'nin anlamı aynı kalır, diff'i görünenleri ve ekran dışındaki içeriği ayrı taşır** ([web.md](web.md)). Duyurular ve ilişkiler tree üzerinde karar verilir. Scroller'lar birer node'dur ve bounds scroller'a görelidir; böylece bir kaydırma karesi yalnızca bir node'u ve giren ya da çıkan öğeleri değiştirir.
6. **Maliyet sınırları spec'e karmaşıklık garantisi olarak girer (yeni 07 §18).** Mesajsız bir kare O(1)'dir. Bir kare O(değişen + tasarımın istediği iş + yerleşimi değişen öğeler + log N) iş yapar. Bir kopyayı mount etmek O(1)'dir. Ayıklanmış bir öğe, tanımının üretmeyeceği değerler dışında O(1) bellek tutar. Sayısal hedefler [engineering.md](engineering.md)'deki ölçüm kapılarıdır.
7. **Doğruluk bir oracle ile korunur.** Her kayıtlı message akışı üç modda çalışır: her şeyi maddeleştiren, normal ve her karede her şeyi atan. Bu üç modun state'i, Frame'leri, semantics diff'leri, request'leri ve diagnostic'leri bit bit aynı olmalıdır.

## Spec değişiklikleri

İlk satır uygulandı; kalanlar ilgili engine değişiklikleriyle girer.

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
| 3 | Otomatik S7 ayıklaması ve `scroll.virtualization` kaldırılması tamamlandı; diğer spec değişiklikleri bekliyor. |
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

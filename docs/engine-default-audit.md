# MVP2 öncesi: engine varsayılanları incelemesi

Tarih: 2026-09-30 · Durum: bağımsız incelemenin bulduğu kusurlar düzeltildi ve doğrulandı

Bölüm 2–3 ilk incelemenin bulgularını korur; güncel kodun tarifi değildir. 791 şema kaydının default’u `none` oldu. Tek kaldırma, kurucunun onayladığı `scroll.virtualization` oldu. Bölüm 7 ilk kapının kanıtını, bölüm 8 sonradan bulunan açıkları kaydeder.

## 1. Kesin mimari karar

**Engine’de tasarım değerlerini tamamlayan hiçbir varsayılan olmayacak.** Renk, font, boyut, konum, akış, davranış veya başka bir property için eksik tanımı engine’in seçtiği değerle tamamlamak mimari hatadır. Kurucunun sonraki açıklaması: padding gibi tanımlanmamış sayısal etkiler hesaplamaya sıfır katkı yapar; ham property atanmamış kalır. Ayrıca platformun açıklamadığı ayarlar için çift tıklama/caret/wheel ortak etkileşim sabitlerinin korunması onaylandı. Bunlar renk, font veya mode seçmek için istisna değildir.

Tasarımcıya her seferinde bütün metin property’lerini tek tek ayarlatmak da hedef değil. Kurucunun tarif ettiği ilerideki backend fonksiyonları, metin gibi bir yapı oluşturma işlemini kolaylaştıracak ve değerleri açıkça tanımlayacak. Engine bu tanımları çalıştıracak. Bu kolaylaştırıcı işlevler bu turda geliştirilmiyor.

Template, token, parametre veya başka bir tasarım kaynağında **tasarımcının tanımladığı** değeri çözmek, engine’in kendiliğinden değer seçmesi değildir. Kaynağın gerçekten o alanı sağlaması şarttır. Eksik değer, `false`, sıfır veya boş metinle eşitlenmez.

Tasarım kaynaklarında yazılmış değer, atanmamışlık ve hesaplamadaki sıfır katkı ayrı durumlardır. Mevcut spec ve kod bu kararın karşısında doğruluk gerekçesi sayılamaz.

## 2. Ölçülen envanter

Normatif beş schema tablosu, mevcut `tools/gen_schema.py` okuyucusuyla okundu. Ürün kodu üreten adım çalıştırılmadı.

| Kayıt türü | Toplam | `none` dışı default | `none` |
|---|---:|---:|---:|
| Leaf | 289 | 192 | 97 |
| Mode-group | 5 | 5 | 0 |
| **Atanabilir değer alanı** | **294** | **197** | **97** |
| Readout | 79 | 68 | 11 |

**197 atanabilir değer alanında engine’in hazır değeri var.** Readout’larda ayrıca 68 hazır sonuç var; bunlar property ataması olmasa da gerçek veri yokken sonuç üretme yolları olarak incelemeye dahil.

`none` olan 97 alanı otomatik olarak “temiz” sayamayız. Örneğin `content.vector.fill` şemada none olsa da source’un currentColor eksikliği için siyah tarif ediliyor. İkinci aşamadaki çizim, tip dönüştürme ve diğer fallback’ler ayrıca bulunmalı.

Bütün leaf/mode/readout default’ları, path ve parent–child düzeniyle [katalogda](property-catalog.md) görülebilir. Sayım **schema kayıtları** içindir; record alanı, function/request argümanı, renderer sabiti ve shell fallback’lerinin toplam sayısı değildir.

### Domain bazında none dışı default’lar

| Domain | Leaf/mode | Readout |
|---|---:|---:|
| [identity](property-catalog.md#domain-identity) | 2 | 0 |
| [existence](property-catalog.md#domain-existence) | 4 | 0 |
| [geometry](property-catalog.md#domain-geometry) | 26 | 4 |
| [layout](property-catalog.md#domain-layout) | 17 | 0 |
| [appearance](property-catalog.md#domain-appearance) | 19 | 1 |
| [content](property-catalog.md#domain-content) | 41 | 7 |
| [interaction](property-catalog.md#domain-interaction) | 12 | 11 |
| [manipulation](property-catalog.md#domain-manipulation) | 8 | 3 |
| [scroll](property-catalog.md#domain-scroll) | 15 | 2 |
| [input](property-catalog.md#domain-input) | 9 | 3 |
| [state](property-catalog.md#domain-state) | 1 | 2 |
| [logic](property-catalog.md#domain-logic) | 0 | 0 |
| [events](property-catalog.md#domain-events) | 0 | 0 |
| [actions](property-catalog.md#domain-actions) | 0 | 0 |
| [data](property-catalog.md#domain-data) | 2 | 4 |
| [network](property-catalog.md#domain-network) | 0 | 0 |
| [navigation](property-catalog.md#domain-navigation) | 4 | 2 |
| [motion](property-catalog.md#domain-motion) | 18 | 0 |
| [responsive](property-catalog.md#domain-responsive) | 0 | 22 |
| [accessibility](property-catalog.md#domain-accessibility) | 9 | 1 |
| [system](property-catalog.md#domain-system) | 0 | 5 |
| [lifecycle](property-catalog.md#domain-lifecycle) | 0 | 0 |
| [structure](property-catalog.md#domain-structure) | 10 | 1 |
| **Toplam** | **197** | **68** |

### Renk dışındaki doğrulanmış örnekler

| Alan | Mevcut engine/schema tercihi |
|---|---|
| `existence.visible/enabled/mounted`, `.opacity` | true / true / true / 1 |
| `geometry.position`, `.x/y/z` | relative; 0 / 0 / 0 |
| `layout.flow` | vertical |
| `geometry.size.width/height` | fit |
| `content.text.font/weight/size` | sans / 400 / 14 |
| `content.text.value` | Boş metin |
| `scroll.axis`, `scroll.zoom.value/min/max` | vertical; 1 / 1 / 1 |
| `input.editable`, `.readonly`, `.required` | true / false / false |
| `data.pagination.threshold/edge` | 400 / end |
| `navigation.transition`, `.duration`, `.easing` | push / 300ms / ease-in-out |
| `motion.transition.easing` | ease |
| `structure.example`, `.spread` | Boş record |

Bunlar önerilen değerler değildir; kaldırılması veya açık tanım/kaynak modeliyle yeniden ele alınması gereken mevcut davranışlardır.

## 3. Doğrulanan kod yolları

| Katman / kaynak | Bulgu | Düzeltme kapsamı |
|---|---|---|
| [Schema model §6, §8, §12–15](language/schema/00-model.md) | Default tipin bir sabiti; atanmama ve değerlendirme hatasında kullanılıyor. Activator etkinliği de default’tan farklı olmaya bağlı. | Sadece birkaç rengi silmek yetmez. Yokluk, etkinleşme, optional tip, seçenek ve kaynak sözleşmeleri birlikte değişmeli. |
| [Üretilmiş schema tablosu](../crates/desen-core/src/schema/table.rs) | 197 leaf/mode, 68 readout için none dışı default. | Kaynak spec ve generator çıktısı birlikte güncellenmeli; üretilmiş tabloya tek başına yama yapılmamalı. |
| [Runtime props](../crates/desen-core/src/runtime/props.rs) | `leaf_info` default’u parse ediyor; `resolve_leaf` atanmamış leaf’te onu döndürüyor. `assigned` başarısız kaynağı diagnostic sonrası default’a düşürüyor. `finish` aralık işleminde default’u kullanıyor. | Atanmama, değerlendirme hatası, açık değer ve tasarımdaki alt kaynak ayrımı korunmalı; hatayı hazır değerle örten yol kaldırılmalı. |
| [Style dönüşümü](../crates/desen-core/src/engine/style.rs) | `Style::DEFAULT`; visible true, relative, fit, x/y 0, padding/gap 0, stretch, shrink 1, span 1, zoom 1 gibi fallback’ler. | Schema default’u kalkınca aynı varsayım burada yeniden üretilmemeli. |
| [Text stil dönüşümü](../crates/desen-core/src/engine/text.rs) | `TextStyle::default()`; sans, varsayılan weight/size, sıfır tracking ve hizalama/wrapping fallback’leri. | Eksik typography tanımları engine’in font/ölçü seçmesiyle tamamlanmamalı. |
| [Çizim](../crates/desen-core/src/engine/draw.rs) | Siyah text, mavi seçim, gri scrollbar; caret kalınlığı ve scrollbar kalınlığı için sayısal fallback’ler. | Renk ve sayısal sabitler dahil, görünümü tamamlayan bütün yollar denetlenmeli. |
| [Layout başlangıç modeli](../crates/desen-core/src/layout/style.rs), [text başlangıç modeli](../crates/desen-core/src/text/paragraph/style.rs) | Style/TextStyle başlangıç değerleri alt katmanda da var. | Boş yapı oluşturmanın tasarım değerini doldurmaya dönüşüp dönüşmediği her alan için kontrol edilmeli. |
| [Runtime globals](../crates/desen-core/src/runtime/globals.rs) | `default_environment()` içinde 1280×800, density 1, Linux/web, light, en, UTC ve başka hazır ortam değerleri var. | Gerçek shell verisi, açık örnek verisi ve test fixture’ı ayrılmalı. Eksik ortam için engine’in gerçekmiş gibi değer üretmesi kaldırılmalı. |
| [Scope okumaları](../crates/desen-core/src/runtime/scope.rs) | Readout zorlanmamışsa schema default’una dönülebilen yol var. | “Ölçülmedi/bilinmiyor” durumunu gerçek gözlem gibi sunmama sözleşmesi kurulmalı. |
| [Instance oluşturma](../crates/desen-core/src/editor/tree.rs) | `instance_arguments`, ana örnek argümanı yoksa `zero_value` ile gerekli argüman başlatabiliyor. | Tasarımdaki değeri kullanma ile engine’in sıfır değer uydurması ayrılmalı; ikincisi eksikliği kapatmamalı. |
| [Mount](../crates/desen-core/src/runtime/mount.rs) | Parametre/state başlangıcı, tanımlı default ve zero-value yolları. | Tasarımcının açık başlangıç değeri korunmalı; bulunmayan veya başarısız değeri engine tamamlamamalı. Ayrıntılı yollar düzeltmede test edilmeli. |
| [Runtime spec §17](language/07-runtime.md) | Shell’den gelmeyen kullanıcı ayarları için caret blink, multi-click, scroll-line gibi fallback sabitleri tarifli. | Rapor dışında bırakılmadı. Gerçek platform girdisi yokken ne raporlanacağı ele alınmalı; Kurucu bu alanların ortak etkileşim sabitlerini korumayı ayrıca onayladı; gerçek platform verisi geldiyse o kullanılır. |

Bu kaynaklar ve değerler mevcut kod/metinde görüldü. Her yol için çalışma zamanı senaryosu bu dokümantasyon turunda çalıştırılmadı. **Bütün repo’da başka fallback kalmadığı iddia edilmiyor.** Düzeltmenin ilk kapısı kalan kullanımları çağrı yollarıyla tamamlamak olacak; salt `Default` veya `unwrap_or` metin araması tek başına semantik kanıt değildir.

### Önceki viewport düzeltmesiyle ilişki

`default_environment()` içinde 1280×800 bulunması, önceki pencere sızıntısının yeniden oluştuğunu tek başına kanıtlamaz. Canvas’ın viewport’u örnek/scope’tan alma düzeltmesi ayrı bir yoldu. Bu rapor hazır ortam nesnesinin hâlâ engine’de bulunduğunu kaydeder; hangi çağrılarda etkili olduğu düzeltmede doğrulanmalı. Aynı şekilde runtime’da gerçek shell’den gelen genişlik bir varsayım değildir.

## 4. Property ilişkileriyle birlikte düzeltme

Birbirine bağlı alanlar [ilişki raporunda](property-relationships.md) 23 domain için incelendi. Varsayılanları kaldırırken bu kurallar birlikte ele alınmalı:

1. **Eksikliği belirle:** İlgili yapı için gerekli alanlar var mı? Border genişliği var ama tasarım kaynaklarının hiçbirinde boya yoksa eksik.
2. **Kaynağı çöz:** Template/token/instance/spread/parametre değeri gerçekten o alanı sağlıyor mu? Yalnız bir nesnenin var olması yeterli değil.
3. **Etkinliği tanımla:** Bugünkü “default’tan farklıysa aktif” kuralı yeni modelde kullanılamaz. Group’un etkinliği ve zorunlu eşlikçileri genel schema ilişkisinden gelmeli.
4. **Bağlamı denetle:** Mod, parent/child, Screen/Template rolü, kaynak türü ve dinamik durum kısıtları korunmalı.
5. **Eksikliği göster:** Engine değer seçmeden tipli diagnostic vermeli. Editör ve ajan aynı sonuca ulaşmalı.
6. **Çizimi açıkça belirle:** Eksik grubun çizilmemesi veya çalıştırmanın engellenmesi gibi sonuçlar uygulama öncesi netleştirilmeli; sessiz fallback çözüm olarak kullanılamaz.

`none` yazıp sonra başka katmanda onu siyaha, fit’e veya varsayılan fonta çevirmek düzeltme değildir. Eksik tanımın görünür sonucu ve veri modeli katmanlar boyunca korunmalı.

## 5. MVP2 öncesi düzeltme sırası

| Sıra | İş | Bitiş kanıtı |
|---|---|---|
| 1 | Bu katalogdaki default’ları ve yukarıdaki kod yollarını tamamla; record/request/function/ortam/renderer fallback’lerini de izle. | Her tasarım tamamlayıcı değerin kaynağı ve kullanıldığı yol belli. |
| 2 | Eksik değer, etkin grup, gerekli eşlikçi ve kaynak önceliğinin genel sözleşmesini güncelle. | Border’a veya editör bileşenine özel koşul olmadan farklı domain’ler açıklanabiliyor. |
| 3 | Normatif spec, schema metadata, resolver, checker, options ve çizim/layout yollarını birlikte düzelt. | Hiçbir katman eksik tasarım değerini varsayılanla tamamlamıyor. |
| 4 | Mevcut Desen tasarımlarının hangi hazır değerlere dayandığını raporla; gerekli tanımları tasarımda açıkça ele al. | Tasarımlara eski görünümü korumak adına topluca gizli değer enjekte edilmiyor; değişiklikler görülebilir. |
| 5 | Yanlış davranışı bekleyen testleri ayır ve yeni ilkeye göre doğrula. | Önce eksikliği gösteren regresyonlar, sonra genel kapı ve kendini kurma senaryosu. |
| 6 | Property kontrollerini ilişki/eksiklik modeliyle birlikte tasarla. | İnsan ve ajan aynı seçenek/diagnostic’leri kullanıyor; kontroller Desen ile kuruluyor. |

İlerideki backend oluşturma fonksiyonlarının ayrıntıları ayrı çalışmadır. Bu rapor onları MVP2 öncesi gizlice ekleme veya yeni editör backend’i geliştirme izni değildir.

## 6. Kabul ölçütleri

- Rengi tanımlanmamış etkin border siyaha dönmez; aynı ilke text, seçim, scrollbar ve diğer görsel alanlara uygulanır.
- Eksik font, ölçü, akış, davranış veya ortam değeri engine’in sabitiyle tamamlanmaz.
- Açık sıfır, false ve boş liste korunur; atanmamışla karıştırılmaz.
- Tasarımcının template/token/parametre tanımı geçerli bir kaynaktır; engine tarafından üretilen zero value onun yerine geçmez.
- Değerlendirme hatası varsayılanla örtülmez.
- Bütün yollar `.dsn`, typed komut, ajan, web/native ve canvas örneklerinde aynı genel kuralları izler.
- Mevcut otomatik testlerin geçmesi bu mimari kararın karşılandığı şeklinde sunulmaz; ilgili testlerin varsayımları da denetlenir.

## 7. Tamamlanan düzeltme ve doğrulama

- Schema, resolver, ortam, instance argümanları ve desteklenen çizim yolları eksik tasarım değeri üretmez. Başarısız kazanan ifade daha zayıf kaynakla örtülmez. Gerçek platform veya açık örnek ortamı kullanılır; ürünün hazır headless ortamı kaldırıldı.
- Gerekli eşlikçiler normatif `requires` metadata’sından okunur; eksiklik R7019 uyarısıdır. İlgili işlem uygulanmaz, diğer geçerli özellikler çalışır. Desteklenmeyen font R7403 verir; sans ile değiştirilmez.
- Editörün `.dsn` tanımları gereken görünüm ve davranış değerlerini açıkça taşır. Ürün kodunda otomatik property doldurma veya yeni diagnostic arayüzü yoktur.
- `sh scripts/check.sh` geçti: workspace testleri, üç tam UI yeniden kurma testi, WASM derlemesi ve shell JavaScript kontrolleri. Dört yeni projection regresyonu güncel kodda geçti ve taban commit’te başarısız oldu; ham yokluk ve başarısız kaynak regresyonları da aynı şekilde doğrulandı.
- Web’de port 8000 üzerinde ve macOS shell’de yeni page/Thing, ad değiştirme, yalnız border genişliği verme ve açık boya/style/alignment ile tamamlama canlı denendi. Web’in mevcut Diagnostics paneli R7019 gösterdi; macOS’un mevcut diagnostic çıktısı aynı uyarıyı verdi. Eksik renk tasarıma yazılmadı.
- Release ölçümleri: seçim değişimi medyan 5,82 ms (sınır 16), property commit medyan 46,98 ms (sınır 50), editörü yeniden açma 24,95 ms (sınır 100). İlk 52 ms commit ölçümü sonrasında sabit schema tipleri/imzaları için genel checker önbelleği eklendi; bütçe değiştirilmedi.
- Kurucunun eski 58 adım ve 18 görsel kontrol işareti korundu. Açık değer girişleriyle eklenen yeni insan adımları işaretlenmedi.

Bu sonuç desteklenen MVP alt kümesine aittir. Kurucu MVP2 başlangıcını onayladı ve düzeltme main’e birleşti. Sonradan bulunan aşağıdaki açıklar bu ilk doğrulamanın sınırıdır. MVP2 kontrolleri ve henüz desteklenmeyen dil özellikleri tamamlanmış sayılmaz.

## 8. Bağımsız incelemenin bulduğu açıklar

30 Eylül düzeltmesi tam kapıyı geçti; üç arayüzden yeniden kurma testi 584,62 saniyede tamamlandı. Release medyanları: seçim 7,58 ms, commit 48,24 ms, yeniden açma 23,66 ms. Sınırlar değişmedi; commit 50 ms sınırına yakın. Yeni regresyonların taban commit’te kırıldığı doğrulandı.

Yeni release derlemesi web 8000 ve macOS’ta canlı denendi: boş Page, Thing ekleme, ad/ölçü düzenleme, eksik border ve açık değerlerle tamamlama çalıştı. Web mevcut Diagnostics penceresinde, macOS mevcut stderr kanalında R7019 bildirdi; native için yeni pencere eklenmedi. Kurucu 30 Eylül’de 16 yeni insan adımını ayrıca onayladı; [kabul kaydı](mvp1-human-run.md) güncellendi.

- İlk yerleşim öncesinde ve hiç ölçülmemiş alt ağaçlarda geometri `none`; hayali sıfır kutu veya ortam yok. Önceki gerçek ölçüm korunabilir.
- Ham property okumaları checker’da optional. Hover/focus/keyboard gibi gerçek controller gözlemleri kendi üreticisinden gelir; ölçülmüş `false`/`0`, ölçülmemiş `none` ile karıştırılmaz. Pointer ve caret okuyucuları ilgili gözlem değişince yenilenir.
- Ayıklama sıfır boyutlu bir öğenin taşan alt ağacını da hesaba katar. Tam yerleşim referansı geometri, CPU pikselleri, input hedefleri, bind, request ve diagnostic sonuçlarını karşılaştırır. Üç modlu maddeleşme oracle’ı ve tembel mount ayrı işlerdir.
- Kurucunun kararları uygulandı: sekiz olay filtresinde düğme/phase açık yazılır; ortamsız kök `fill`/yüzde R7005 verir; yazılmamış aç/kapat alanı işlem yapmaz. `click` primary tanımıyla kalır. Sayısal sıfır katkısı, hazır renk/font/mode üretme izni değildir.
- Katalog şemadan üretilir; farklı diagnostic ayrıntılarını birleştirme bütün kodlar için ortaktır. Yeni insan adımları kurucunun 30 Eylül onayıyla ayrıca kabul edildi. İki `editable` adı korunur; olası kilit adı yalnız kurucunun park ettiği bir sorudur.
- 79 readout’un 54’ü desteklenir; kalan 25 kullanım R7403 ile bildirilir. Desteklenmeyen bir özellik sessiz bir sonuç üretmemelidir; bu sınır [mvp-subset.md](mvp-subset.md)’de tutulur.

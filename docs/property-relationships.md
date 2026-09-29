# Property ilişkileri ve eksik yapılandırma

Tarih: 2026-09-29 · Durum: ilişki incelemesi ve çalışma dalında doğrulanan MVP projection kuralları

[Giriş türleri](property-controls.md) · [797 kayıtlık katalog](property-catalog.md)

**Kullanıcının ilkesi:** Bir property eklemek, ilişkili tasarım değerlerini kendiliğinden seçip belgeye yazmak değildir. Örneğin border kalınlığı verilmiş ama boyası tanımlanmamışsa engine bu eksikliği fark etmelidir. Bu ilke bütün property’lerin ilişki incelemesine uygulanır.

**Kurucunun son ve kesin düzeltmesi:** Engine’de hiçbir tasarım tamamlayıcı varsayılan olmayacak. İlke yalnız renk için değildir; padding gibi tanımlanmamış sayısal etkilerin sıfır katkısı ham property ataması değildir. İlerideki backend fonksiyonları kolay oluşturma işlemlerinin değerlerini açıkça tanımlayacak; engine eksik olanı seçmeyecek. [Varsayılanlar raporu](engine-default-audit.md) bütün kapsamı ve kod bulgularını toplar. Eksiklik genel engine diagnostic akışında R7019 uyarısıdır; eksik işlem uygulanmaz, Thing’in geçerli özellikleri korunur. Editör için yeni popup davranışı eklenmez.

Burada **Mevcut** denilen, normatif dilde yazan kuraldır; mevcut MVP engine’inin bütün bu kuralları uyguladığı iddiası değildir. **Yeni öneri** henüz dile veya koda eklenmemiştir. Runtime desteği [MVP alt kümesi](mvp-subset.md) ile ayrıca doğrulanır.

## 1. Tip kontrolü yeterli değil

Her değer alanı şu sorularla incelenmeli:

| Soru | İlişki türü | Örnek |
|---|---|---|
| Bu ayar ne zaman etkili? | Etkinleşme / mod koşulu | `input.type` olmadan input ayarları; grid seçilmeden grid ayarları. |
| Etkin olduğunda neye ihtiyaç duyuyor? | Zorunlu eşlikçi / record alanı | Border genişliği için boya; Gradient için kind ve stops. |
| Başka bir ayarla birlikte geçerli mi? | Çakışma / yalnız biri | Gömülü package ile content/children; file.save için content veya url. |
| Hangi kaynak kazanıyor? | Öncelik / kapsam | Leaf override, shorthand, composite token, template, spread. |
| Değer diğerine göre sınırlanıyor mu? | Değerler arası kısıt | Zoom min/max/value; input selection ile metin uzunluğu. |
| Nerede kullanılabilir? | Yapısal bağlam | Screen işareti yalnız page kökünde; parametre bildirimi root’ta. |
| Hedef veya kaynak uygun mu? | Tipli referans / yetki | Bind için yazılabilir hedef; anchor için geçerli Thing; gesture gerektiren request. |
| Eksiklik mi, kasıtlı yokluk mu? | Atanmamış / nötr / türetilmiş | Border rengi eksikliği ile sıfır genişlik; erişilebilirlik durumunun input’tan türemesi. |
| Başka alana gerçekten bağımlı mı? | Bağımsız birlikte kullanım | Fill katmanları; border radius’un bordersız da kullanılması. |

Aynı parent altında olmak zorunlu bağımlılık demek değildir. Bir parent dışındaki ilişki de kaçırılmamalı: `manipulation.reorderable` parent Thing’in değil, kendi Thing’inin `layout.flow` değeriyle ilişkilidir; child grow/shrink ise parent’ın flow’una bağlıdır.

<a id="border"></a>

## 2. Border: mevcut durum ve istenen fark

### İnceleme başlangıcındaki dil

[Appearance şemasında](language/schema/02-appearance-content.md) border genişlikleri `0`, boya `#000000`, stil `solid`, hizalama `inside` varsayılıyordu. İnceleme başlangıcında yalnız `appearance.border.width: 1` siyah border üretiyordu. Çalışma dalında eksik boya/style/alignment R7019 üretir ve border çizilmez. Renk satırı yokluğu bugünkü tip kontrolünde hata değildir.

İki otomatik davranış ayrıdır:

- **Belgeye renk satırı eklemek:** tasarımcının yapmadığı bir seçimi belgeye yazar.
- **Renk satırı eklemeden siyah çizmek:** schema default’u kullanır; belge değişmese de eksik boya tanımını görünmez kılar.

Kullanıcının örneği ikinci durumu da ele almamızı gerektirir. Yalnız editörde otomatik satır eklemeyi kapatmak yeterli olmaz.

### Kodda doğrulanan bulgular

2026-09-29’da ürün kodu değiştirilmeden incelendi:

| Yer | Bulgu |
|---|---|
| [Üretilmiş schema tablosu](../crates/desen-core/src/schema/table.rs) | `appearance.border.color`, `content.text.fill`, `content.text.stroke.color` için default `#000000`. Ayrıca `content.text.selection.color` için `#0D99FF40`, `scroll.scrollbar.color` için `#80808099`. |
| [Runtime property çözümlemesi](../crates/desen-core/src/runtime/props.rs) | `leaf_info` schema default’unu parse ediyor. `resolve_leaf`, hiçbir kaynak atamadığında bu değeri döndürüyor. Başarısız bir kaynak da diagnostic sonrasında default’a düşebiliyor. |
| [Border çizim hazırlığı](../crates/desen-core/src/engine/style.rs) | `visuals`, en az bir kenar genişliği > 0 ise çözülen `appearance.border.color` ile Border kuruyor. Boyanın tasarımdan geldiği kontrol edilmiyor. |
| [Text ve scrollbar çizimi](../crates/desen-core/src/engine/draw.rs) | Siyah text ve mavi seçim rengi başlangıç değerleri ayrıca kodda yazılı. Scrollbar renginde de sabit gri fallback var. Yalnız schema default’unu değiştirmek bu yolları düzeltmez. |
| [Appearance/content şeması](language/schema/02-appearance-content.md) | Vector source’un `currentColor` eksikliği ve Shape label boyası için de siyah fallback tarif ediliyor. Bunlar normatif metin bulgusu; bu inceleme ilgili bütün renderer yollarının uygulandığını iddia etmiyor. |

Bu liste doğrulanmış örneklerdir; bütün renderer ve platform kodlarında başka hiçbir gizli renk olmadığının kanıtı değildir. **İlk incelemede ihlal runtime–çizim zincirinde de vardı; bu yollar çalışma dalında düzeltildi.**

### İstenen yeterlilik kontrolü

En az bir kenarın etkin genişliği sıfırdan büyükken border için **tasarımdan gelen geçerli bir Paint kaynağı** bulunmalı. Kaynak yalnız yerel `appearance.border.color` satırı olmak zorunda değildir:

- Geçerli template tanımı veya instance override’ı;
- Border composite token’ının gerçekten sağladığı `color` alanı;
- Geçerli bir spread kaynağı;
- Parametre/state/koşul üzerinden o durumda boya sağlayan ifade.

Yalnız schema default’una düşmek bu yeni yeterlilik koşulunu karşılamaz. Renk alanı olmayan bir composite token da boyayı sağlamış sayılmaz. Kaynak seçimi Desen’in mevcut kapsam ve öncelik kurallarını izler; ikinci bir çözümleme sırası kurulmaz.

| Durum | İstenen değerlendirme |
|---|---|
| Yalnız radius verilmiş | Eksik border boyası değildir. Radius fill, clipping, gölge ve hit-test şeklini de belirler. |
| Bütün genişlikler sıfır | Çizilecek border yok; boya zorunluluğu tetiklenmez. |
| Genişlik > 0, boya yalnız schema default’undan | **Eksik boya tanımı** bildirilmeli. |
| Genişlik > 0, açık siyah / renk token’ı / Gradient | Boya tanımlı; tür ve alt alan kontrolleri ayrıca yapılır. |
| Genişlik > 0, açık tamamen şeffaf renk | Tanımlı ve kasıtlı boya; eksik sayılmaz. |
| Genişlik yerelde, renk template’te | Mevcut kaynak çözümlemesi o rengi seçiyorsa tamamdır; yeni renk satırı gerekmez. |
| Composite token yalnız width taşıyor | Token varlığı yeterli değildir; boya hâlâ eksik. |
| Renk ifadesi bir dalda `none`, daha zayıf kaynakta boya var | O durum için seçilen alt kaynak değerlendirilir. |
| Renk ifadesi bir dalda `none`, geriye yalnız schema default’u kalıyor | Genişlik o durumda > 0 ise eksiklik. |
| Renk ifadesi başarısız | Geçerli tanım sayılmaz; ifade hatası ve onun etkisi görünür kalmalı. |
| Renk var, genişlik sıfır | Tek başına eksiklik değil; başka bir durum için hazırlanmış olabilir. |

**Kurucunun kararı (29 Eylül):** Eksiklik genel engine doğrulamasının uyarısıdır ve mevcut diagnostic akışında görünür. Editöre yeni kontrol veya pencere davranışı eklenmez. Engine eksik alanı değer uydurarak tamamlamaz.

## 3. Genel engine modeli önerisi

### 3.1 Değerin kaynağını kaybetmemek

Bugünkü `class`, `type`, `range`, `static`, `bind`, `covers`, `composite`, `activators` ve `options` bilgileri başlangıçtır. `activators` bir grubun ne zaman etkili olduğunu söyler; etkinleştiğinde hangi **açık tanımların** gerektiğini tek başına söylemez.

Değer çözümlemesi ilişki kontrolüne şu ayrımı sağlayabilmeli:

1. Kazanan tasarım kaynağı ve onun belge konumu;
2. Kaynağın sağladığı leaf/record alanları;
3. Çözülen değer;
4. Atanmamış olma, başka tanımlı kaynaktan türeme veya değerlendirme hatası. Mevcut schema default’una düşme bu incelemede tespit edilen, kaldırılacak yoldur; hedef modelin geçerli kaynak türü değildir.

Bu bilgiler tasarım dosyasına yeni property satırları olarak yazılmaz. Mevcut engine bu bilgilerin bir bölümünü içeriyorsa kullanılır; eksik olan bölüm genel çözümleme modelinde tamamlanır. Her frame’de bütün belgeyi tarayan ayrı kontrol önerilmiyor: bağımlı kaynak değişince ilgili ilişkiler yeniden değerlendirilir.

### 3.2 İlişkilerin tek kaynağı

**Uygulama:** Gerekli eşlikçi leaf path’leri normatif schema’da `requires` listesidir ve `data.schema.entries` ile tasarıma/ajana açılır. Runtime projection bu listeyi çözülen değerlerle denetler. Desteklenmeyen domain’lerin ilişki incelemesi aşağıda gelecekteki uygulama için korunur; bütün ontology’nin çizim desteği olduğu anlamına gelmez.

Bir ilişki tanımı şu bilgileri ifade edebilmeli:

| Bilgi | Örnek |
|---|---|
| Uygulandığı path’ler ve bağlam | Border genişlikleri ve boya; aynı Thing. |
| Ne zaman devreye girdiği | En az bir çözülmüş genişlik > 0. |
| Sağlanması gereken koşul | Geçerli, schema default’u dışından gelen boya tanımı. |
| Kabul edilen kaynaklar | Mevcut template/override/composite/spread/ifade çözümlemesi. |
| Sorunun hedefi ve ilgili alanlar | Genişliğin kaynağı; tamamlanması gereken boya alanı. |
| Kontrol zamanı | Statik olarak kanıtlanabiliyorsa checker; dinamikse ilgili örnek/runtime durumu. |
| Sonuç ve düzeltme yolu | Eksiklik mesajı; boya seçicisini açma. Renk seçip uygulama değil. |

UI component adına, Thing adına veya “bu editörün border düğmesi”ne bakılmaz. Aynı koşul dosyadan, komuttan, ajandan veya farklı bir Desen editöründen gelen tasarımda aynı sonucu vermeli. Önce mevcut `activators`, coverage ve checker kuralları kullanılmalı; onları tekrar eden ayrı bir ilişki sistemi yazılmamalı.

### 3.3 Statik, dinamik ve geçici eksiklik

- **Statik kanıt:** Sabit genişlik var ve hiçbir tasarım kaynağında boya yok. Checker bunu çizim beklemeden gösterebilir.
- **Dinamik durum:** Genişlik/renk state’e, token mode’una veya koşula bağlı. Checker her çalıştırılabilir durumu kanıtlayamaz. İlgili bağımlılıklar değiştiğinde çözülen durum kontrol edilir; tek örneğin başarılı olması tüm durumların kanıtı sayılmaz.
- **Örnekler:** Her `structure.example` kendi argüman/state/ortamında değerlendirilir. Sorun aynı kaynak satırında olsa da hangi örnekte görüldüğü söylenir. Dış editör penceresi sonuçlara karışmaz.
- **Düzenleme:** Formda tamamlanmamış giriş ile çalıştırılabilir tasarımın geçerliliği ayrı ele alınmalı. Mevcut komutların geçerlilik sözleşmesi korunmalı; gerekirse taslak değer kurma davranışı genel editor modelinde tasarlanmalı. Belgeyi doğrudan yazarak checker atlanmaz.
- **Düzeltme:** Mesaj ilişkili alana yönlendirir. Otomatik renk, font, içerik, hedef, state veya viewport üretmez. Bir ilişki diğerini etkinleştirerek zincirleme gizli atamalar yapmaz.

## 4. Bütün domain’ler için ilişki incelemesi

Aşağıdaki başlıklar [katalogdaki](property-catalog.md) 23 domain’in tamamını kapsar. Dal adı o dalın child’larını da kapsar; leaf’e özel durumlar ayrıca yazılmıştır. Her kayda ayrıca tip, aralık, sabitlik, kaynak önceliği ve okunabilirlik/atanabilirlik kuralları uygulanır. Her property’ye zorla bir eşlikçi bulunmaz; bağımsız alanlar da açıkça ayrılır.

<a id="rel-identity"></a>

### 01 · identity

| Alanlar | Mevcut ilişki / değerlendirme |
|---|---|
| `name`, `id` | Name sibling’ler arasında tekildir; id ile hedef/seçim çözülür. Id’nin küresel tekilliği zorunlu değildir; belirsiz hedef ayrı sorundur. |
| `role`, `tags`, `metadata` | Araç verisi. Role bir görünüm veya davranış etkinleştirmez; `accessibility.role` yerine geçmez. Metadata’nın label alanı metindir; diğer alanlar veri tipine göre kontrol edilir. |

<a id="rel-existence"></a>

### 02 · existence

| Alanlar | Mevcut ilişki / değerlendirme |
|---|---|
| `visible`, `enabled`, `mounted`, `opacity` | Ayrı anlamlar: görünmezlik, etkileşim izni, yaşam süresi ve boyama opaklığı. Opacity 0, input’u veya semantics’i kapatmaz; visible false state’i yok etmez. |
| `mounted` | Screen kökünde yazılamaz; oluşmadan değerlendirildiği için kendi state’ini/self’ini okuyamaz. Koşullu varlık, referansların optional olmasını etkiler. |
| `visible`, `conditional` | İfade ile kontrol edilen görünürlüğe show/hide uygulanmasının kısıtı vardır. Conditional ayrı property değildir. |

<a id="rel-geometry"></a>

### 03 · geometry

| Alanlar | Mevcut ilişki / değerlendirme |
|---|---|
| `position`, `x/y`, `alignment` | Mode containing box’ı ve flow katılımını belirler; parent flow da x/y ve alignment’ın anlamını değiştirir. |
| `position.anchor.*` | `to` etkinleştirir; relative/sticky’de etkisizdir. Aktif anchor x/y/alignment’ın önüne geçer. Kendine/descendant’a anchor ve döngüler kontrol edilir. Point hedefi boyut eşleme için Thing boyutu sağlamaz. |
| `position.sticky.*` | Sticky mode kenar listesini gerektirir; eksikse genel diagnostic verilir ve kaydırma yapılmaz. Boş liste hiçbir kenara takılmaz. Yazılmış `offset` uygulanır; eksik sayısal etki sıfırdır. Ancestor scroller yoksa relative gibi davranır. |
| `size.*` | Width/height, min/max, fit/fill ve aspect-ratio birlikte çözülür. Min, max’a üstün gelir; min > max bugün otomatik olarak yeni bir hata değildir. Aspect-ratio en az bir fit ekseniyle etkili olur. |
| `transform.*`, `space.*` | Translate/origin/ölçü yüzdelerinin referans kutusu; rotate/skew birimi; scale sayısı ayrıdır. Space referansı geçerli ve yerleşmiş Thing ister. |
| Root ölçüsü | Örnek/scope viewport’una bağlı `fill` ve yüzdeler ortam yoksa R7005 verir; yerine boyut veya `fit` seçilmez. Root fit veya açık px değeri varsa sırf viewport yok diye eksik boyut istenmez. |

<a id="rel-layout"></a>

### 04 · layout

| Alanlar | Mevcut ilişki / değerlendirme |
|---|---|
| `flow.wrap.*`, `flow.grid.*` | Yalnız ilgili flow seçiliyken etkili. Grid Track tipleri, adet ve span tam sayı sınırları ayrı kontrol edilir. |
| `distribution.*`, `child.*` | Grow/shrink/basis parent flow’a ve child position’a; span parent grid’e bağlı. Free flow’da gap/alignment/justification/distribution etkisizdir. |
| `direction` | Mantıksal start/end, akış, klavye gezinmesi, text ve diğer domain’leri etkiler. Fiziksel x/y otomatik aynalanmaz. |
| Padding, gap, fit/fill | Ölçüm ve mevcut alanı birlikte belirler. Padding yazmak renk, içerik veya flow satırı eklemeyi gerektirmez. |

<a id="rel-appearance"></a>

### 05 · appearance

| Alanlar | Mevcut ilişki / yeni inceleme |
|---|---|
| `fill.color/gradient/image/material` | Bağımsız katmanlar; birlikte bulunabilirler. Image source etkinleştirir. Stretch fit altında alignment etkisizdir. |
| `border.width.*`, `border.color` | **Yeni yeterlilik kuralı:** etkin genişlik varsa tasarımdan boya gelmeli. [Border ayrıntısı](#border). |
| `border.style/alignment/radius.*` | Stil/hizalama mevcut stroke’u biçimler. Radius, stroke olmadan da kutu şeklini belirler; boya zorunluluğu radius’tan türetilmez. Shorthand ve composite coverage hesaba katılır. |
| `effect.shadow/filter/mask` | Shadow color zorunlu; Filter amount sınırı kind’a bağlı; mask uygun vector/image/Gradient ister. Listelerin sırası anlamlı. |
| `effect.backdrop-blur`, `fill.material` | Material verilince backdrop-blur etkisiz; iki bağımsız etkin bulanıklık gibi sunulmaz. |
| `clipping`, `overflow` | Scroller etkin clipping’i sağlar; overflow salt okunur. İkinci bir overflow ayarı icat edilmez. |
| `Gradient`, `Stop` alanları | Kind/stops ve her stop’un at/color alanı mevcut tipte zorunlu. Boş stops listesi dilde mümkündür ve boyamaz; “en az iki stop” yeni zorunluluk olarak eklenmez. |

<a id="rel-content"></a>

### 06 · content

| Alanlar | Mevcut ilişki / yeni inceleme |
|---|---|
| `text.*` | Value veya input değeri içerik verir. Font, weight, italic, size, line-height, tracking ve wrapping ölçümü birlikte etkiler. Run stillerinin kaynak önceliği var. Boş metin geçerli. |
| `text.stroke.*`, `text.decoration.*` | Stroke width, decoration line etkinleştirir. Text stroke’un tasarım kaynağı olmadan siyaha düşmesi de renk ilkesine aykırıdır. Decoration’ın tasarımdan gelen text boyasını kullanması ayrı bir kaynak ilişkisidir. |
| Text boyası/font default’ları | Text’in tasarım kaynağı olmadan siyah çizilmesi mevcut ihlaldir. Font, size ve diğer otomatik görsel tercihler de kaynaklarıyla denetlenmeli; mevcut oldukları gerekçesiyle doğru sayılmamalı. |
| `text.selection.*`, input | Selection enabled/scope/color aynı aktivasyona indirgenemez; scope container’a, color input’a da etki eder. Text input’ta value/max-lines/overflow/selection enabled/scope; line input’ta wrapping etkisizdir. |
| `image.*`, `fill.image.*` | Source, durum ve doğal ölçüyle ilişkilidir; fit/crop/alignment birbirini etkiler. Kaynak eklemek bilinmeyen bir URL/asset uydurmaz. |
| `vector.*` | Source varsa path etkisizdir. Fill ve stroke ayrı; stroke width/color ilişkisi ayrıca değerlendirilir. Asset’in kendi boyası varsa yok sayılıp gereksiz renk istenmez. |
| `video.*`, `audio.*` | Source etkinleştirir; time bilinen duration ile sınırlanır. Playing/muted/volume/rate/loop, yükleme ve oynatma durumuyla birlikte değerlendirilir. Kaynak yokken ayarlar etkin medya üretmez. |
| `canvas` / Shape | Kind alanı zorunlu; diğer alanların anlamı kind’a bağlı. Boş liste geçerli. Label/picture/curve içerik ihtiyacını, kasıtlı boş şekilden ayıracak yeni eksiklik politikası ayrıca kararlaştırılmalı. |
| `embedded.*` | Geçerli kaynak ve yükleme durumu; `structure.package` ile aynı şey değildir. |

Bir Thing birden çok content türü taşıyabilir; bunu yanlışlıkla tek içerik türü seçimine çevirmeyiz. Kaynak: [appearance/content kuralları](language/schema/02-appearance-content.md).

<a id="rel-interaction"></a>

### 07 · interaction

| Alanlar | Mevcut ilişki / değerlendirme |
|---|---|
| Pointer/gesture/keyboard handler’ları | Key/filter tipleri, event payload’ı, bubbling, built-in ve gesture bağlamı birlikte değerlendirilir. Readout’ları ayrı ayarlar değildir. |
| `focus.*` | Focusable auto, enabled/visible/input ve etkileşim yapısıyla çözülür. Focused bind hedefi doğru tipte ve yazılabilir olmalı. |
| `focus-scope.*` | Kendi activator’ları vardır. Wrap için navigation; follows-focus için navigation/typeahead ilişkisi incelenir. Restore Thing/previous/skip farklı biçimlerdir. |
| `cursor.custom.*` | Yalnız custom modunda; image ve hotspot birlikte imleci tanımlar. Image eksikse bugünkü dil default cursor gösterir; bunun yeni eksiklik mesajı gerektirip gerektirmediği default incelemesine dahildir. |

<a id="rel-manipulation"></a>

### 08 · manipulation

| Alanlar | Mevcut ilişki / değerlendirme |
|---|---|
| `draggable`, `droppable`, `payload` | Effect veya accepts etkinleştirir; payload veri tipine uygun olmalı. Draggable, Thing’i hareket ettirmek değildir. |
| `movable`, `resizable`, `rotatable` | Axis/enabled etkinleştirir; bounds/step ilgili davranışın ayarıdır. Engine hareketi bildirir, tasarım sonuç değerini yazar; handler’a otomatik state/geometry eylemi eklenmez. |
| `selectable`, `selection.*` | Öğe id’si, en yakın selection scope, single/multiple ve value/values birlikte değerlendirilir. Mode’a uymayan değer alanı etkisiz olabilir. |
| `selection.value/values` | İki yönlü bağın tam tipi text? / list<text>; values seçim sırasını korur. Required ve follows-focus bağımsız kontrol olarak görünse de scope davranışına bağlıdır. |
| `editable` | Input ve doğrudan düzenleme davranışlarını etkiler; existence.enabled ve input.readonly ile aynı şey değildir. |
| `reorderable.*`, clipboard | Reorder flow’u horizontal/vertical/wrap/grid olmalı; across için grup eşleşmesi var. Kalıcı sıra veri değişikliğiyle sağlanır. Clipboard handler’ları veri ve event bağlamına bağlıdır. |

<a id="rel-scroll"></a>

### 09 · scroll

| Alanlar | Mevcut ilişki / değerlendirme |
|---|---|
| `scrollable`, `axis`, `offset`, `extent` | Scrollable etkinleştirir; offset eksen ve içerik sınırlarına göre çözülür. Extent readout’tur. Text input kendi kaydırmasını yönetir. |
| `zoom.*` | Min/max etkinleştirir, value o aralıkta çözülür; max < min durumunda bugünkü runtime max’ı min’e getirir. Yeni hata politikası ayrıca karardır. Zoom offset’i de etkiler. |
| `pan.*` | Drag/bounds etkinleştirir; scroller gerekir. Unbounded pan, normal içerik sınırı kuralını değiştirir. |
| `snap.*` | Mode scroller’da; align/stop descendant’ta. Stop için aynı Thing’de align gerekir. Parent–child arasında ilişkidir. |
| `scrollbar.*`, `overscroll.chain`, `momentum` | Scroller’a bağlı; momentum salt okunur. Platform davranışları yeni tasarımcı ayarına dönüşmez. |
| `virtualization` | Mevcut şema ile performans kararı uyumsuz. Yeni UI ayarı önerilmiyor; [rehber §6](property-controls.md) kaydı. |

<a id="rel-input"></a>

### 10 · input

| Alanlar | Mevcut ilişki / değerlendirme |
|---|---|
| `type`, diğer input alanları, `commit` | Line/multiline seçimi input’u etkinleştirir. Sırf placeholder veya caret rengi vermek input yapmaz. |
| `value`, `selection` | Bind leaf’ler. Selection start/end metnin grapheme sayısı ve sırasıyla sınırlıdır. Yazılabilir hedef ile sıradan ifade farklı davranır. |
| `editable`, `readonly`, `required`, `secure-entry` | Birbirinin yerine geçmez. Readonly/değiştirilemezlik, focus, IME, selection ve erişilebilirlik durumlarıyla ilişkili. |
| `validation.*` | Error ifadesi, required ve value geçerliliğe; touched kullanıcı oturumuna bağlı. Valid/touched doğrudan atanmaz. |
| `formatting.*`, `keyboard-type`, `autocomplete` | Mask multiline’da etkisiz. Max-length grapheme sayısına uygulanır. Keyboard ve autocomplete veri tipini veya doğrulama kuralını kendiliğinden kurmaz. |
| `placeholder`, `placeholder-fill`, `caret.*` | Boş değer/focus/düzenleme bağlamı. Caret konumu/bounds readout; rengi/kalınlığı ayar. Placeholder-fill’in renk seçeneği sınırı korunur. |

07–10 kaynak: [interaction/input kuralları](language/schema/03-interaction-input.md).

<a id="rel-state"></a>

### 11 · state

Local ve derived bildirimlerinin ad, tip, başlangıç/ifade ve scope ilişkileri; derived değere yazma yasağı; persistence/history için aynı Thing’in uygun local state’leri; mode için bildirilmiş axis ve o axis’in mode’ları incelenir. Binding, external, variables, default ve synchronization ayrı scalar property’ler değildir. Token’ın tüm mode değerleri type/range kontrolüne dahildir. Undo/redo hedefi bir history kaydına bağlıdır.

<a id="rel-logic"></a>

### 12 · logic

Koşulun beklenen tipi, dalların ortak sonuç tipi, match kapsamı ve operand’lar birlikte belirlenir. `logic.when` tetiklediği eylemlerle ayrı bir handler’dır; fonksiyonlar property değildir. Timer’lar duration, handle ve iptal/yaşam süresiyle ilişkilidir. 106 fonksiyonun argüman kontrolü mevcut imzadan ve fonksiyon sözleşmesinden gelir; hepsi için serbest metin veya tek bir “çalıştır” boolean’ı oluşturulmaz.

<a id="rel-events"></a>

### 13 · events

Custom event adı/payload tipi, emit argümanı, on/listen hedefi ve capture için bubbling birlikte kontrol edilir. Stop yalnız uygun yayılım bağlamında; prevent yalnız built-in davranışı olan olayda anlamlıdır. Handler key çakışması, aynı olayın farklı yazımlarıyla da oluşabilir. Event tanımlamak kendiliğinden handler veya eylem yaratmaz.

<a id="rel-actions"></a>

### 14 · actions

Set/toggle/increment/add/remove hedefi yazılabilir ve işleme uygun tipte olmalı; hedef seçilince değer tipi daralır. Show/hide hesaplanan görünürlükle; focus focusable hedefle; scroll uygun scroll hedefiyle; navigate/open Screen parametreleriyle; invoke contract/request argümanlarıyla; cancel handle’la ilişkilidir. Bir eylem seçimi eksik hedef/operand’ları otomatik doldurmaz. Copy/open-url gibi eylemlerde gesture koşulu da korunur.

<a id="rel-data"></a>

### 15 · data

Binding, contract data üyesini ve zorunlu argümanlarını ister; source durumu/değeri bunun sonucudur. Pagination source tarafından etkinleşir; kaynak sayfalanabilirliği, scroll alanı/ekseni, edge, threshold ve devam durumu birlikte çalışır. Schema/package readout’ları atanmaz. Query/filter/map/sort/tree/aggregate kavramları ifadeler ve sözleşmelerle gerçekleşir; bağımsız checkbox değildir.

<a id="rel-network"></a>

### 16 · network

Response/stream handler’ları uygun handle’a bağlıdır. Request/websocket/upload/download/external kavramları contract, bindings ve sistem istekleriyle gerçekleşir. Tasarım property paneline backend URL’si veya sunucu ayarı eklemeyi gerektirmez. Bu sınıflandırma editör backend’i geliştirme kararı değildir.

<a id="rel-navigation"></a>

### 17 · navigation

Route yalnız Screen kökünde sabit metindir; adlandırdığı parametrelerin tipi ve hedef Screen ile uyuşur. Navigate/open hedefin zorunlu parametrelerini tamamlar. Transition tek moddur; push.from yalnız push için anlamlıdır. Navigation transition, overlay enter/exit motion’ıyla karıştırılmaz. Current/history readout; back handler’dır.

11–17 kaynak: [state/logic/data kuralları](language/schema/04-state-logic-data.md), [state ve contract](language/04-state-data-contract.md), [davranışlar](language/06-behavior.md).

<a id="rel-motion"></a>

### 18 · motion

| Alanlar | Mevcut ilişki / değerlendirme |
|---|---|
| `transition.properties`, PathMap’ler | Yalnız izin verilen animatable path ve onun tipinde değer. Bind/static/no-anim alanlar uygun değil. |
| `transition.enter/exit` | From/to etkinleştirir; duration/delay/easing ilgili hareketi biçimler. Aktif olmayan grupta yalnız süre yazmak hareket üretmez. |
| `animation.*`, `keyframes` | From/to/keyframes etkinleştirir. Eksik uç değeri bugünkü dilde çözülmüş değerden gelebilir; iki uç mutlaka yazılacak diye yeni kural konmaz. |
| `timeline.clock/progress` | Progress modunda duration/delay/repeat/alternate/play etkisizdir; clock modunda progress.value etkisizdir. |
| `spring`, `easing`, süre/tekrar | Spring bounce spring eğrisince kullanılır. Clock animation’ın çalışması etkinlik, pozitif duration/repeat, play ve görünür/mounted durumuna bağlıdır. |
| Reduced motion | Mevcut erişilebilirlik incelemesiyle bağlantılıdır. Hareket eksikliği ile kasıtlı durdurma aynı şey değildir. |

<a id="rel-responsive"></a>

### 19 · responsive

Viewport, container, pointer/input, platform, preference ve density okumaları ortama bağlı readout’lardır. Gerçek uygulamada shell ortamından; canvas’ta örnek/scope ortamından gelir. Designer örneği değiştirir; readout’a property yazmaz. Conditional, diğer alanların değer ifadesidir. Açık viewport gerektiren okumada eksik ortam yakalanır; dış editör ölçüsüyle doldurulmaz.

<a id="rel-accessibility"></a>

### 20 · accessibility

| Alanlar | Mevcut ilişki / değerlendirme |
|---|---|
| `role`, `label`, `description`, relations | Erişilebilir adın kaynak sırası ve role türetme kuralları vardır. Her Thing’e ayrıca label yazmak zorunlu değildir; geçerli içerik veya labelled-by ad sağlayabilir. |
| `state.*` | Selected/disabled/readonly/required/invalid uygun capability’lerden türeyebilir. Checked/pressed mixed kabul eder. Eksik explicit satır her zaman eksik state değildir. |
| `state.has-popup`, `relations.controls` | Popup türü ile hedefi ilişkilidir; tab için controls eksikliği mevcut kontroldür. Target id ve erişilebilirlik ilişkileri doğrulanır. |
| `value.*`, `semantics.*`, `reading-order` | Role, sayısal değer/aralık, heading/list konumu ve orientation bağlamları birlikte değerlendirilir. Yeni min/max tutarlılık kontrolleri normatif kuralla karıştırılmamalı. |
| `semantics.hidden/modal/merge` | Semantics ağacını etkiler; hidden altında focusable öğe mevcut diagnostic konusudur. |
| `live-region.*`, `state.busy` | Politeness role’den türeyebilir; atomic bildirimin kapsamını, busy zamanlamasını belirler. |
| `actions.*` | Custom action ad/etiketi, invoke payload’ı ve built-in olay davranışları bağlantılıdır. Handler listesi yalnız role adına bakılarak uydurulmaz. |

<a id="rel-system"></a>

### 21 · system

Request’ler tipli argüman, izin, gesture ve platform desteğiyle birlikte değerlendirilir. `file.save` için content/url’dan tam biri, `share.open` için text/url/files içinden en az biri gerekir. Recording stop uygun handle ister. Window title yalnız Screen kökünde; focused/fullscreen/permission değerleri readout’tur. Fullscreen değiştirme ayrı bir request’tir. Eksik izin ile eksik tasarım parametresi ayrı sorunlardır.

<a id="rel-lifecycle"></a>

### 22 · lifecycle

Create/mount/appear/disappear/update/suspend/destroy handler’ları Thing’in yaşam süresine bağlıdır. Payload/bubbling/built-in kuralları ordinary pointer event gibi varsayılamaz. Canvas örneği bu handler’ları çalıştırmaz; görünüm incelemek gerçek uygulama yaşam döngüsünü başlatmaz.

<a id="rel-structure"></a>

### 23 · structure

| Alanlar | Mevcut ilişki / değerlendirme |
|---|---|
| `screen`, `template`, `instance` | Farklı yapısal roller; birbirlerinin yerine geçmezler. Screen page kökü, Template bağımsız tanım, instance o tanıma referanstır. Screen/Template işaretlerinin birlikte kullanımı geçersiz. |
| `parameters`, instance argümanları | Gerekli parametreler, tipler, default’lar ve bind kısıtları. Bir template seçebilmek, argümanları geçerli biçimde tamamlayabilmeye bağlıdır. Mevcut instance oluşturma davranışının otomatik başlangıç argümanları ayrıca §5’te incelenir. |
| `slot.placeholder/fill`, children | Placeholder template’te; fill instance’ın doğrudan çocuğunda; hedef isim ve default slot kuralları. Placeholder children fallback içeriğidir. |
| `each`, `recursion` | Kaynak list/map, scope alias’ları, key kararlılığı/tekilliği. Screen/Template kökünde repeat kısıtı; recursion’da koşul veya repeat ile sınırlandırma. |
| `example` | Root bağlamı, tekil ad, parametre tipleri, sabit değerler; state/forced hedeflerinin tanım alt ağacında bulunması. Ortam ölçüsü örneğe ait. |
| `spread` | İzin verilen path, coverage, kaynak önceliği; static ve yasak hedefler ayrı kontrol edilir. Bilinmeyen anahtarlar sessizce tasarım kararı oluşturmaz. |
| `package.*` | Source etkinleştirir; entry kaynakta var olmalı; parameters/modes/data/statuses o kaynağın sözleşmesine göre. Children/content/instance/placeholder ile birlikte kullanılamaz. |
| `package.environment/system` | Ortam override’ları ve request izni; canvas örneğiyle canlı embedded package viewport kuralları farklıdır. |

18–23 kaynak: [motion/structure kuralları](language/schema/05-motion-responsive-system-structure.md), [Thing ve template modeli](language/03-things.md), [editor ve canvas](language/08-document-editor.md).

## 5. Default ve otomatik değer denetimi

Yeni ilkeyi tek border kontrolüyle kapatamayız. **Her atanabilir alan** ve readout/fallback yolu [varsayılanlar raporunun](engine-default-audit.md) kapsamındadır. Aşağıdaki ayrım default’lara istisna yaratmaz; hangi değerin nereden geldiğini gösterir:

| Durum | Örnek | Yaklaşım |
|---|---|---|
| Sayısal etkinin yokluğu | Padding, border width veya rotation atanmamış | Ham değer `none` kalır; hesaplamaya sıfır katkı yapar. Açık sıfır ve boş liste ayrı tasarım değerleridir. |
| Tasarımdan gelen seçim | Template boyası, token rengi, parametreyle gelen değer | Yerel satır olmasa da geçerli tanım olabilir. Kaynağın gerçekten ilgili alanı sağlaması gerekir. |
| Başka capability’den türeyen anlam | Input’tan erişilebilir required/disabled; scroller’dan clipping | Yeniden aynı değeri yazdırmak yerine türetmenin kaynağını göster. |
| Tasarımdan gelmeyen sabit renk | Border/text siyahı, seçim mavisi, scrollbar grisi | Kurucunun ilkesine aykırı; genel kaynak/yeterlilik çözümünde kaldırılmalı. Rengi başka bir sabitle değiştirmek çözüm değildir. |
| Diğer görsel/işlevsel default’lar | Font, size, custom cursor fallback’i | Engine tasarım adına seçmeyecek. Tanımlı gerçek kaynak veya eksik tanım durumu kullanılmalı. |
| Mevcut otomatik yapı değerleri | Fit ölçü, relative position, text wrapping | Aynı düzeltme kapsamındadır. Kolay oluşturma işi ilerideki açık tanım üreten fonksiyonlara aittir; kullanılabilirlik gerekçesi engine default’una izin vermez. |
| Instance argümanlarının kaynağı | `set(structure.instance, T)` ana örnekte açıkça tanımlanmış argümanları kullanır | Engine sıfır değer üretmez. Eksik zorunlu argüman eksik kalır; örnek D3804 ile bildirilir. [Sözleşme](language/schema/05-motion-responsive-system-structure.md). |

**Şema–karar farkları:** Tasarım kaynağı olmadan kullanılan bütün property default’ları mimariye aykırı. `scroll.virtualization`, kurucunun onayıyla kaldırıldı; mevcut S7 ayıklaması her scroller’da otomatik. Şema default’ları `none` oldu; desteklenen projection yolları eksik tasarım değeri üretmeden çalışır.

**Uyumluluk:** Genişlik verip default siyaha güvenen mevcut tasarımlar yeni kuraldan etkilenir. Yeni davranışın dil sürümü ve geçiş politikası belirlenmeli; “uyumluluk” gerekçesiyle bütün belgelere otomatik siyah satırı yazmak kullanıcı ilkesini ihlal eder. Normatif schema, checker, resolver, diagnostic, editor options ve testler uygulamada birlikte güncellenmelidir. [Şema sürüm sözleşmesi](language/schema/00-model.md) dikkate alınır.

## 6. Kabul örnekleri

Bu liste bütün dil için hedef ölçütleri içerir. Desteklenen MVP yollarının gerçekleşen doğrulaması [varsayılanlar raporundadır](engine-default-audit.md); desteklenmeyen domain’lerin tamamı test edilmiş sayılmaz.

1. Border genişliği verildiğinde belgeye boya satırı eklenmez; yalnız default boyası kalan durum eksik gösterilir.
2. Aynı eksiklik `.dsn`, typed komut, ajan ve alternatif Desen editöründen gelince aynı sonuç alınır.
3. Template/composite/spread’den geçerli boya geliyorsa yerel renk yeniden istenmez. Width-only composite eksikliği gizleyemez.
4. Radius-only, width 0 ve açık şeffaf boya yanlış eksiklik üretmez.
5. Koşullu width/paint ile her ilgili token mode’u ve örnek durumunda aynı kaynak kuralları uygulanır. Dış editör penceresi sonucu değiştirmez.
6. Aktif olmayan grubun ayarı, yanlış mod, yapısal çakışma ve eksik eşlikçi farklı mesajlarla açıklanır. Mevcut D2105 bir uyarıdır; yeni eksiklik bununla otomatik eşitlenmez.
7. Gradient/Shadow/Keyframe/request/parametre içindeki zorunlu alanlar da aynı tipli form ve diagnostic yaklaşımıyla görünür olur.
8. Bir düzeltme önerisini göstermek tasarım adına değer seçmez. Başka bir geçerli kaynaktan gelen değer veya bilinçli `false`/sıfır silinmez.
9. Editörün panelleri ve mesaj sunumu Desen tasarımıyla kurulur; ilişkilerin geçerliliği genel engine modelinden gelir.

**Güncel sonuç:** Bütün şema kayıtları sınıflandırıldı ve her domain ilişkiler açısından incelendi. Desteklenen capability’lerin `requires` metadata’sı, R7019 uyarısı ve eksik işlemin uygulanmaması engine’de doğrulandı. Mesajlar mevcut diagnostic kanalından gelir. Yeni property kontrolleri ve desteklenmeyen domain’lerin runtime uygulaması bu aşamanın dışındadır.

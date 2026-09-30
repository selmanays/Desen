# Property girişleri: sınıflandırma ve tasarım kararları

> Güncel sayılar çalışma dalındaki 801 şema kaydına aittir. Tek kaldırma, kurucunun onayladığı `scroll.virtualization` oldu.
Tarih: 2026-09-29 · Durum: güncel envanter ve MVP2 kontrol önerileri

Amaç, tasarımcının her property’yi hangi kontrolle düzenleyebileceğini belirlemek. **Değerin tipi, nereden geldiği ve başka property’lerle ilişkisi ayrı bilgilerdir.** Bir boolean alan da koşulla hesaplanabilir; doğru tipte bir değer de eksik bir yapılandırmanın parçası olabilir.

- [Tam katalog](property-catalog.md): 23 domain, parent–child sırasıyla bütün 801 şema kaydı; tip, kontrol, seçenek, aralık ve bağlam kısıtları.
- [Property ilişkileri](property-relationships.md): etkinleşme, birlikte gereken alanlar, çakışmalar, değer kaynağı ve engine kontrolü. Border örneği burada.
- [Engine varsayılanları raporu](engine-default-audit.md): mevcut default/fallback yolları ve MVP2 öncesi düzeltme kapsamı.

Tipler ve kurallar [normatif şemadan](language/schema/00-model.md) alınmıştır. **MVP2 arayüz kontrolleri öneridir; henüz uygulanmadı.** B1b çekirdeğinin uygulanmış değer, action ve key taslakları ile kalan kabul adımları [MVP2 durumunda](mvp-2.md) listelenir; bu çekirdek desteği insan arayüzü kontrollerinin tamamlandığı anlamına gelmez. Desteklenen capability’lerin `requires` ilişkileri ve R7019 eksiklik uyarısı engine’de uygulanmıştır. Şemada bulunmak mevcut engine’de çalışmak anlamına gelmez; uygulama kapsamı [MVP alt kümesindedir](mvp-subset.md).

**Kesin mimari sınır:** Engine hiçbir eksik tasarım değerini varsayılanla tamamlayamaz; bu yalnız renklerle sınırlı değildir. İlk incelemede 197 leaf/mode alanında bulunan hazır değerler çalışma dalında kaldırıldı. Padding gibi sayısal etkilerin sıfır katkısı ham property ataması değildir. [Düzeltme durumu](engine-default-audit.md). İlerideki backend oluşturma fonksiyonları bir işlemin property’lerini açıkça tanımlayarak kullanımı kolaylaştıracak; engine değer seçmeyecek.

## 1. Önce neyi sınıflandırıyoruz?

| Şema sınıfı | Sayı | Tasarımcıya nasıl sunulmalı? |
|---|---:|---|
| `leaf` | 288 | Kendi tipine uygun değer kontrolü; bağlam izin veriyorsa atanır. |
| `mode-group` | 5 | Tek mod seçimi; seçilen modun ayarları altında açılır. |
| `group` | 115 | 29’u shorthand, 2’si composite kabul eder; kalanları bölüm başlığıdır. |
| `alias` | 8 | Birden fazla leaf’i birlikte düzenleyen kısayol. Ayrı saklanan değer değildir. |
| `alternative` | 42 | Parent modunun seçenekleri. Ayrı ayrı boolean alanlar değildir. |
| `readout` | 79 | Hesaplanan durum/gösterge; ifadelerde veri kaynağı. Atanamaz. |
| `handler` | 59 | Olay, varsa filtre/anahtar ve yapılacak eylemler. |
| `declaration` | 7 | State, parametre, özel event ve veri bağlantısı bildirim formları. |
| `construct` | 71 | Dil/yapı işlemleri. Yalnız `structure.each` property satırı olarak yazılır. |
| `value` | 6 | Uygun değer alanındaki sabit seçenek; bağımsız property değildir. |
| `function` | 110 | İfade kurucusunda fonksiyon ve tipli argümanları. |
| `request` | 11 | Eylem kurucusunda sistem isteği ve tipli parametreleri. |
| **Toplam** | **801** | **399 kayıt satırla atanabilir; bu sayı kısayol, olay ve bildirimleri de içerir.** |

Örnek: `geometry.position` bir tek seçim alanıdır. `relative`, `absolute`, `fixed`, `sticky` onun değerleridir. `geometry.position.sticky.edges` ise sticky seçiminin altındaki gerçek yapılandırma alanıdır.

## 2. Değer kategorileri

Sayılar yalnız **288 leaf + 5 mode-group = 293 değer alanını** sayar. Alias, shorthand, readout ve record içindeki alanlar tekrar sayılmamıştır. Birleşik tip tek kategoride sayılır; örneğin `boolean | auto`, saf boolean toplamına girmez.

| Kategori | Sayı | Örnek | Önerilen kontrol |
|---|---:|---|---|
| Boolean | 51 | `existence.visible`, `input.readonly` | Aç/kapat. Atama bulunmaması ayrıca gösterilir. |
| Tek seçim | 58 | `layout.flow`, `appearance.border.style` | Az seçenek için düğme grubu; uzun listede aranabilir seçici. |
| Çoklu seçim | 3 | `geometry.position.sticky.edges`, `manipulation.droppable.accepts`, `scroll.pan.drag` | Birden çok işaret; sonuç bir listedir. |
| Sayı | 35 | `existence.opacity`, `content.text.weight` | Sayısal giriş; yalnız anlamlı ve tanımlı sınır varsa ek kaydırıcı. |
| Birimli ölçü | 36 | `geometry.position.x`, `layout.distribution.padding.top` | Sayı + px/%; `px only` alanında yüzde sunulmaz. |
| Açı | 6 | `geometry.transform.rotate.z` | Açı girişi; `deg`. |
| Süre | 11 | `motion.transition.duration` | Sayı + ms/s. |
| Renk | 5 | `appearance.fill.color`, `input.caret.color` | Renk seçici, hex ve alfa. |
| Boya | 6 | `appearance.border.color`, `content.text.fill` | Renk veya gradient; satırın seçenek kısıtı geçerli. |
| Metin | 15 | `content.text.value`, `input.placeholder` | İçeriğe göre tek/çok satırlı metin. Route, maske ve path data ayrıca doğrulanır. |
| Ad/etiket | 2 | `identity.role`, `structure.slot.placeholder` | Geçerli ad veya mevcut symbol. Serbest metinle aynı sözdizimi değildir. |
| Referans | 12 | `structure.instance`, `accessibility.relations.controls` | Template, Thing, font, asset, kaynak, slot veya locale seçici. |
| Liste | 10 | `appearance.effect.shadow`, `motion.keyframes` | Eleman ekle/kaldır/sırala; her elemanın kendi kontrolü. |
| Form | 17 | `scroll.offset`, `structure.package.environment` | Tipli alt alanlar veya anahtar/değer düzenleyici. |
| Birleşik | 23 | `geometry.size.width`, `interaction.focus.focusable` | Önce değer biçimi, sonra o biçimin kontrolü. |
| Serbest veri | 1 | `manipulation.payload` | Veri türü ve uygun değer/form; tek bir metin kutusuna indirgenmez. |
| Klavye kısayolu | 1 | `accessibility.semantics.shortcut` | Modifier’lar + tuş. |
| Örnek formu | 1 | `structure.example` | Örnek listesi; ortam, argüman, state ve readout önizlemeleri. |

**“Çoktan seçmeli” iki farklı şey olabilir:** `border.style` seçeneklerden yalnız birini alır; `droppable.accepts` birkaçını aynı anda alabilir. Bir `list` de otomatik olarak checkbox grubu değildir: gölgelerde, filtrelerde, çizgi deseninde ve keyframe’lerde sıra anlam taşır.

### Basit görünüp ayrı ele alınması gerekenler

| Alan | Ayrım |
|---|---|
| `accessibility.state.selected: boolean?` | `false` ile hiç atanmamış olmak farklıdır; atanmamış değer başka capability’den türeyebilir. |
| `accessibility.state.checked`, `.pressed` | `true`, `false`, `mixed`; ayrıca atamayı kaldırma. İki durumlu switch yetmez. |
| `interaction.focus.focusable` | `auto`, `true`, `false`. Atanmamış değer `none` kalır; gerçek input capability’si focus uygunluğunu türetebilir. |
| `interaction.pointer.hovered` | Boolean **readout**; tasarımcı hover durumunu property olarak açıp kapatmaz. Bir örnekte zorlamak ayrı önizleme verisidir. |
| `interaction.focus.focused` | Boolean **bind leaf**; yazılabilir hedefle gerçek focus değişimlerini iki yönlü takip edebilir. |
| `structure.screen` | Boolean, sabit ve yalnız page kökünde geçerli. Açılması geometri veya entry yaratmaz. |
| `structure.template` | Tipi boolean olsa da template kökünde `true` zorunludur; her Thing’de serbest bir switch değildir. |
| `geometry.size.width/height` | Ölçü + `fill/fit`; tek sayısal alan yeterli değildir. |
| `content.text.size` / `.line-height` | İlki px anlamlı `number`; ikincisi font boyutunun çarpanı. İkisine aynı birim menüsü konmaz. |
| `layout.flow.grid.columns/rows` | Tam sayı adedi veya sıralı track listesi. Track: ölçü, `fit`, `fr`. |
| `motion.animation.repeat` | Sayı veya `infinite`; sayı kesirli de olabilir. |
| `identity.role` / `accessibility.role` | İlki serbest araç etiketi; ikincisi tanımlı semantik rol kümesi. |
| `appearance.fill.*` | Renk, gradient, image ve material bağımsız katmanlardır; birbirini zorunlu olarak dışlayan tek seçim grubu değildir. |

## 3. Her kontrolün ortak davranışı

1. **Saklanan değer ile sonuç ayrı görünmeli.** “Açıkça verildi”, “template/token’dan geliyor”, “ifade hesaplıyor”, “eksik” bilgisi ayırt edilmeli. Engine default’u geçerli bir tasarım kaynağı değildir.
2. **Temizlemek başka, kapatmak başka.** Temizleme `remove` komutudur. `false`, `0`, `[]`, `""` gerçek değerlerdir. Property satırının tüm değerine `none` yazılmaz; izin verilen ifade dalları ve optional record alanları ayrı kurallardır.
3. **Değer kaynağı tipten bağımsızdır.** Uygun yerde sabit, token, parametre/state okuması, readout, koşul veya fonksiyon seçilebilir. Sonucun beklenen tipe uyması gerekir. `static` alanlara bu menünün tamamı sunulmaz.
4. **Binding ayrı bir anlam taşır.** `bind` leaf’te tam tipe uyan yazılabilir hedef seçimi iki yönlüdür. Aynı değeri döndüren sıradan ifade tek yönlüdür. UI bu farkı açıklamalı.
5. **Aralıklar engine’den gelir.** Negatif konuma izin varken negatif border kalınlığına izin yoktur. Şemadaki `steps` listeleri geçicidir; sayıları kapalı enum’a çevirmeyiz, uydurma slider sınırı koymayız.
6. **Referanslar bağlama göre listelenir.** Template, Screen, Thing, slot, contract üyesi ve token listeleri ayrı kaynaklardır. Örneğin bir template seçildiğinde argüman kontrolleri o template’in parametre tiplerinden türetilir.
7. **Grup alt alanı otomatik yaratmaz.** “Border ekle” bir tasarımcı iş akışıdır; tek başına renk seçildiği anlamına gelmez. Bir formun açılması, alanların kendiliğinden belgeye yazılmasına dönüşmez.
8. **Kontroller de Desen tasarımıdır.** Genel schema ve komutlar engine’de; panel, seçici ve form Thing/template’lerle tasarlanır. İnsan ve ajan [aynı typed seçenekleri](language/08-document-editor.md) kullanır. Bu katalog ikinci bir options modeli değildir.

## 4. Birleşik değerlerin alt alanları

Bu bölümdeki `Gradient.stops` gibi adlar **tipin record alanlarıdır**; yeni ontology property path’leri değildir. Örneğin `appearance.fill.gradient.offset` diye property satırı açılamaz. Form, `appearance.fill.gradient` değerinin içini düzenler.

### 4.1 Görsel değerler

| Tip | Alt alanların sınıflandırılması |
|---|---|
| `Paint` | Renk **veya** `Gradient`. |
| `Gradient` | `kind`: linear/radial/angular; `stops`: zorunlu Stop listesi; `angle`: açı; `center.x/y`: ölçü; `radius`: ölçü; `offset`: sayı. Son dört alan record tipinde optional; seçilen gradient türünün gerektirdiği alanlar zorunludur ve formda gösterilir. |
| `Stop` | `at`: zorunlu 0..1 sayı; `color`: zorunlu renk. |
| `Shadow` | `color`: zorunlu renk; `x/y/blur/spread`: optional sayı, px anlamında; `inset`: optional boolean. Blur ≥ 0; offset ve spread negatif olabilir. |
| `Filter` | `kind`: tür seçimi; `amount`: türüne göre sayı/çarpan/oran/derece. Grayscale/sepia/invert 0..1; brightness/contrast/saturate ≥ 0; hue-rotate serbest derece anlamlı sayı. |
| `Border` | Composite token’ın `width`, `color`, `style` alanları. Form doğrudan leaf satırlarını düzenleyebilir; group’a record literal yazamaz. Renk yeterliliği [ilişki belgesinde](property-relationships.md#border). |
| `Typography` | Composite token: font referansı, weight/size/line-height sayıları. Form leaf satırlarına; token/uygun ifade composite satırına gider. |
| `RunStyle` | Font; weight/size sayıları; italic boolean; tracking ölçü; fill boya; background renk; decoration tek seçim. Alanlar optional. |
| `Run` | Zorunlu start/end metin indeksleri; optional kind, link ve RunStyle alanları. Stil önceliği run → run-styles → yerleşik stil → Thing stilidir. |
| `Shape` | Zorunlu kind: rect/ellipse/line/curve/label/picture. x/y/width/height/x2/y2/radius/stroke-width/size/weight/opacity sayıları; data/label metin; font/picture referans; fill/stroke boya. Geçerli alanlar türe göre sunulur; optional alanlar otomatik yazılmaz. |

### 4.2 Geometri ve hareket

| Tip | Alt alanların sınıflandırılması |
|---|---|
| `Point` | x/y sayıları. `scroll.offset` için içerik koordinatı; cursor hotspot için görsel koordinatı. |
| `Size` / `Rect` | width/height; Rect ayrıca x/y. Genel kullanımı px; `content.image.crop` normalize koordinatlar kullanır. |
| `TextRange` | start/end tam sayı grapheme indeksleri; end dahil değil. |
| `Track` | px/% ölçü, `fit` veya fr katsayısı. |
| `Easing` | Hazır eğri veya x1/y1/x2/y2 sayıları. Yalnız x1/x2 0..1 ile sınırlı; y değerleri aşabilir. |
| `PathMap` | Animasyon yapılabilen path’i seç, değerini o path’in tipiyle düzenle. Bind/static/no-anim alanlar uygun hedef değildir. |
| `Keyframe` | Zorunlu at (0..1), values (PathMap); optional easing. Sabit listedeki at değerleri azalmayan sırada. |

### 4.3 Bildirimler, eylemler ve veri

| Alan | Form |
|---|---|
| `state.local` | Ad, gerekiyorsa tip, başlangıç değeri. |
| `state.derived` | Ad, gerekiyorsa tip, hesaplayan ifade. Sonuç yazılabilir state değildir. |
| `structure.parameters` | Ad, zorunlu tip, tasarımcının açıkça tanımladığı izin verilen sabit başlangıç değeri; template’te ayrıca bind tipi. |
| `state.persistence` | Aynı Thing’in local state seçimi + saklama anahtarı. |
| `state.history` | Aynı Thing’in geri alınacak local state’leri. |
| `data.binding` | Contract data üyesi + o üyenin tipli çağrı argümanları. |
| `events.custom` | Event adı; payload yok veya record tipi. |
| Handler | Olay seçimi; varsa tuş, phase, button, hedef event veya koşul; sonra sıralı eylemler. |
| Action | İşlem seçimi; hedef ve operand’lar. `set` hedefi seçilince değer tipi o hedeften gelir. |
| Function/request | İmzaya göre argümanlar; optional alanlar atlanabilir. Lambda gövdesi de tipli ifade kurucusudur. |
| `structure.each` | Liste/map kaynağı, öğe/indeks adları, gerekiyorsa kararlı key. |
| Instance argümanları | Template’in bildirdiği tipten kontroller; `bind T` için yazılabilir T hedefi. Sabit ontology envanterine yeni path eklenmez. |
| Map/`any` | Anahtarın sözleşmesi biliniyorsa ona göre; bilinmiyorsa veri türü seçilip o türde değer kurulur. |

### 4.4 Örnekler ve ekran ortamı

`structure.example` kısa biçimde parametre record’u, tam biçimde `Example` listesi taşır. Her örnek:

| Alan | Kontrol |
|---|---|
| `name` | Zorunlu, root içinde tekil symbol adı. |
| `arguments` | Root parametreleri ve her birinin sabit değer kontrolü. |
| `states` | Tanım alt ağacındaki local state seçimi ve tipine uygun sabit değer. |
| `forced` | Thing veya `*`, sonra readout ve o tipte sabit önizleme değeri. Gerçek property ataması değildir. |
| `environment` | Aşağıdaki kısmi ortam formu. |

| Ortam alanları | Kontrol |
|---|---|
| `viewport.width/height` | Mantıksal ekran ölçülerinin sayıları; viewport veriliyorsa ikisi de gerekir. |
| `viewport.safe-area.top/right/bottom/left` | Sayısal inset’ler. |
| `density` | Sayı. |
| `pointer` | coarse / fine / no-pointer. |
| `input.touch/hover/keyboard` | Boolean. |
| `input.modality` | pointer / touch / keyboard. |
| `platform.os`, `.shell` | OS seçenekleri; web/native. |
| `preference.color-scheme`, `.direction`, `.contrast` | light/dark; ltr/rtl; standard/more. |
| `preference.locale`, `.time-zone`, `.text-scale` | Locale symbol, zaman dilimi metni, sayısal ölçek. |
| `preference.reduced-motion`, `.reduced-transparency` | Boolean. |
| `window.focused/fullscreen` | Boolean. |

Ortam record’u kısmi olabilir. Canvas viewport’u yalnız örnek veya açık scope verisinden gelir; editör penceresinden alınmaz. Viewport olmadan kök `fill`, yüzde kök boyutları ve viewport okumaları R7005 ile eksik ortamı bildirir; engine başka bir boyut veya `fit` seçmez. Diğer atlanmış ortam alanları mevcut dil kuralına göre çağıran ortamı izler. Çalışan Screen gerçek pencereyi kullanır.

Örnek değerleri sabittir; uyumlu token’lar ve izin verilen sabit saf çağrılar kullanılabilir. Bu alanlara canlı state/event okumaları eklenmez. [Kaynak: ortam ve örnek modeli](language/08-document-editor.md).

## 5. Tasarım önerisi

1. **Önce basit değer kontrolü**, yanında mevcut değer kaynağı. Koşul/ifade/binding kurucu ihtiyaç olduğunda açılır.
2. **Parent başlığı altında ilgili child’lar.** Modu seçmek diğer modların ayarlarını otomatik silmez. Bağlam dışındaki açık ayar neden etkisiz olduğunu gösterebilir.
3. **Eksik ilişki aynı yerde görünür.** “Border kalınlığı var; boya tanımlanmamış” mesajından boya alanına gidilir. Editör renk seçmez.
4. **Aynı görünüm farklı kaynağı saklamaz.** Atanmamış boya, açık siyah ve token’dan gelen siyah ayrı kaynak bilgisi taşır.
5. **Değer oluşturma sırasında geçici eksiklik gösterilebilir.** Renk seçmeden kalınlık giren tasarımcı engellenmemeli. Engine eksik işlemi uygulamaz ve mevcut diagnostic kanalında uyarır. MVP2’de bunun kontrol içindeki sunumu ayrıca tasarlanır.

## 6. Uygulamadan önce açık kalan noktalar

| Konu | Bulgu / öneri |
|---|---|
| Bağımlı alan eksikliği | Tasarım kaynağı olmayan renk üretmek mimariye aykırı. Border, text, seçim ve scrollbar renklerinde mevcut bulgular [ilişki modeline](property-relationships.md) işlendi. Kurucunun kararı: genel engine uyarısı ve mevcut diagnostic akışı; bu aşamada ek editör kontrolü yok. |
| Varsayılanlar | Karar kesin: engine tasarım değeri tamamlayan hiçbir default kullanmayacak. Padding gibi sayısal etkilerin sıfır katkısı kaynak değerinden ayrıdır. Tipler, etkinleşme, eksiklik ve fallback yolları [MVP2 öncesi raporda](engine-default-audit.md) birlikte ele alınır. |
| `scroll.virtualization` | Kurucunun onayıyla kaldırıldı. Mevcut S7 ayıklaması her scroller’da otomatik; tasarımcı kontrolü değil. |
| `input.placeholder-fill` | Tipi Paint?; options yalnız color. Katalog bu dar seçenek kümesini korur. Gradient arayüzü istenirse genel seçenek sözleşmesi de ele alınmalı. |
| Token’sız değerler | Şemadaki hazır adımlar geçici. Sayı/renk girişi ve token seçimini birlikte öneriyorum; hazır palet ve adım setleri henüz karar değil. |
| Renk gösterimi | Renk seçici + hex + alfa önerisi. Dil 3/4/6/8 haneli hex kabul eder; canonical yazım alfa durumuna göre 6/8 hanelidir. |
| Uygulama sırası | Önce varsayılanların ve ilişki/eksiklik modelinin MVP2 öncesi düzeltmesi; sonra genel typed seçenek modeli, Desen ile kontrol template’leri ve insan denemesi. |

Katalog normatif şemayla senkrondur. MVP2 öncesi engine düzeltmesi [varsayılanlar raporunda](engine-default-audit.md) kaydedilir; bu doğrulama yeni MVP2 kontrollerinin tamamlandığı anlamına gelmez.

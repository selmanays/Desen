---
type: specification
status: current
scope: core
---

# data.schema: appearance and content

Bu belge property’lerin yetkili dil tanımıdır; arayüz kontrolü ve engine şeması buradan beslenir. Tablodaki bir yeteneğin tanımlı olması, bugünkü runtime’da tamamlandığını göstermez.

Bu dosya ontology'nin 05 APPEARANCE ve 06 CONTENT alanlarının bütün `data.schema` satırlarını ve bu satırlara ait kuralları verir: bir thing'in kutusunun nasıl boyandığı (fill, border, effect, clipping, overflow) ve thing'in ne gösterdiği (text, image, vector, video, audio, canvas, embedded content). Entry kaydı, class'lar, `none` kuralı, default'lar, shorthand, composite ve coverage, activation, bind leaf'ler, readout'lar, path map'ler, value range'ler ve options facet'i [00-model](00-model.md)'dedir; burada tekrarlanmaz, sadece bu alanlardaki sonuçlar yazılır.

## Okuma

- Her ontology kategorisi bir tablodur. Satırlar ontology sırasıyla yazılır; bu sıra satırların `order`'ı ve canonical property sırasıdır ([00-model](00-model.md)). Bütün satırların `since` değeri `"1.0"`'dır. Tabloda olmayan bir path bilinmeyen path'tir (D2102).
- Notes etiketleri (`no-anim`, `eff`, `layout`, `px only`, `range …`, `shorthand`, `composite`, `activators`, `bind edge`, `key`, `payload`, `bubbles`, `builtins`, `activation`, `conventions`) [00-model](00-model.md) §1'dedir. `default` sütunundaki `—`, entry'nin değer tutmadığını söyler; default'u `none`'dır.
- Options sütunu [00-model](00-model.md) §15.2'nin biçimleriyle yazılır. Satırlar adlandırılmış bir ölçeğe bağlı değildir: `token T` type'ı uyan her token'ı sunar ([00-model](00-model.md) §15.4). Her ayarlanabilir satırda ifade türleri de ayrıca sunulur. Record alanlarının seçenekleri bu dosyanın alan tablolarındadır.
- Token'ı olmayan bir package'a sunulacak default değerler açık bir sorudur ([00-model](00-model.md) §15.4). Sabit `steps …` listeleri bu yüzden geçici yer tutuculardır, normatif değer değildir: `tracking`, `max-lines`, `volume`, `rate`, `content.image.crop`, `content.vector.stroke.dash` satırlarınınkiler ve `Gradient`, `Stop`, `Shadow`, `Filter` ile `Shape` alanlarınınkiler.
- Bu alanlarda static leaf ve declaration yoktur. Bind leaf'ler `content.video.time` ve `content.audio.time`'dır; tek handler `content.text.link`'tir.
- Tablolardaki büyük harfli type adları `desen::` namespace'indedir; kaynakta `desen::Paint` diye yazılır. `Paint`, `Gradient`, `Stop`, `Shadow`, `Filter`, `Blend`, `Border`, `Typography`, `Run`, `RunStyle`, `TextRange`, `TextMetrics`, `Shape` ve `MediaStatus` bu dosyada tanımlıdır (Type'lar). `Size`, `Rect` ve `LoadStatus` [05-expressions-types-functions](../05-expressions-types-functions.md)'da, `Align` [01-geometry-layout](01-geometry-layout.md)'tadır. Alanların anlamı bu dosyadadır.
- Büyük harfli sabit adları (SLOP, AUTOSCROLL, TOUCH_SELECTION_HANDLE, BUNDLED_FONTS, MATERIAL_BLUR, BLUR_SIGMA) [07-runtime](../07-runtime.md)'ın engine sabitleri tablosundadır. Bir sabit bir platform kullanıcı ayarına karşılık geliyorsa environment mesajındaki değer geçerlidir ve sabit sadece fallback'tir ([07-runtime](../07-runtime.md)). Kodlar [10-diagnostics](../10-diagnostics.md)'te tanımlıdır.


## Type'lar

```
Paint       = color | Gradient
Gradient    = { kind: linear | radial | angular, stops: list<Stop>, angle: angle?,
                center: { x: length, y: length }?, radius: length?, offset: number? }
Stop        = { at: number, color: color }
Shadow      = { color: color, x: length?, y: length?, blur: length?, spread: length?,
                inset: boolean? }
Filter      = { kind: brightness | contrast | saturate | grayscale | sepia | invert | hue-rotate,
                amount: number }
Blend       = normal | multiply | screen | overlay | darken | lighten
            | color-dodge | color-burn | hard-light | soft-light | difference
            | exclusion | hue | saturation | hue-saturation | luminosity
Border      = { width: length?, color: Paint?, style: (solid | dashed | dotted)? }
Typography  = { font: font?, weight: number?, size: length?, line-height: number?,
                tracking: length? }
RunStyle    = { font: font?, weight: number?, italic: boolean?, size: length?,
                tracking: length?, fill: Paint?, background: color?,
                decoration: (underline | strikethrough | overline)? }
Run         = { start: number, end: number, kind: symbol?, link: text?,
                font: font?, weight: number?, italic: boolean?, size: length?,
                tracking: length?, fill: Paint?, background: color?,
                decoration: (underline | strikethrough | overline)? }
TextRange   = { start: number, end: number }
TextMetrics = { lines: number, width: number, height: number, baseline: number }
Shape       = { kind: rect | ellipse | line | curve | label | picture,
                x: length?, y: length?, width: length?, height: length?,
                x2: length?, y2: length?, radius: length?, data: text?,
                label: text?, font: font?, size: length?, weight: number?,
                picture: image?, fill: Paint?, stroke: Paint?,
                stroke-width: length?, opacity: number? }
MediaStatus = empty | loading | ready | playing | ended | blocked | error
```

- Union üyelerinin sırası options sırasıdır. `Blend` W3C Compositing and Blending Level 1'in sırasıdır; `hue-saturation`, W3C'nin `color` blend mode'udur ([00-model](00-model.md) §19).
- Optional bir alanın yazılmadığındaki değeri, alanların anlamı ve seçenekleri Appearance alanları ve Content alanları tablolarındadır; `Border` ve `Typography`'nin alanları PA0'dadır.
- `Border` ve `Typography`, `appearance.border` ve `content.text` group'larının composite type'larıdır (PA0); bir collection onları `variables border: desen::Border` diye bildirebilir ([02-package](../02-package.md) §8.2).

---

## 05 APPEARANCE

### Fill

| path | class | type | default | options | notes |
|---|---|---|---|---|---|
| `appearance` | group | — | — | — | Domain: how the thing's box is painted. No shorthand. |
| `appearance.fill` | group | — | — | — | The paint layers of the box (PA3). No shorthand. |
| `appearance.fill.color` | leaf | `color?` | `none` | token color | A solid layer. `none` paints nothing. |
| `appearance.fill.gradient` | leaf | `Gradient?` | `none` | token Gradient; record | A gradient layer above the color (PA11). |
| `appearance.fill.image` | group | — | — | assets image; text | shorthand `(image \| file \| text)?` → `source`. activators: `source`. A background image layer above the gradient. It never affects size. |
| `appearance.fill.image.source` | leaf | `(image \| file \| text)?` | `none` | assets image; text | A package or dependency image, a `file`, or an `https` URL, loaded as `content.image.source` (IM1). The layer paints nothing until the image is ready. |
| `appearance.fill.image.fit` | leaf | `cover \| contain \| stretch \| tile` | `cover` | enum cover, contain, stretch, tile | `tile` repeats the image at its natural size, with one tile at the `alignment` point. |
| `appearance.fill.image.alignment` | leaf | `Align` | `center` | enum of Align | Where the image sits for `contain` and `tile`, and which part `cover` keeps. No effect with a literal `stretch` (D2105). |
| `appearance.fill.material` | leaf | `(thin \| regular \| thick)?` | `none` | enum thin, regular, thick | A backdrop material beneath the color layer (PA7). |

### Border

| path | class | type | default | options | notes |
|---|---|---|---|---|---|
| `appearance.border` | group | — | — | token | composite: `width`, `color`, `style` (PA0). A stroke along the box edge (PA4). |
| `appearance.border.width` | group | — | — | token length | shorthand `length` → `top`, `end`, `bottom`, `start`. The stroke width per side. |
| `appearance.border.width.horizontal` | alias | — | — | token length | shorthand `length` → `start`, `end`. |
| `appearance.border.width.vertical` | alias | — | — | token length | shorthand `length` → `top`, `bottom`. |
| `appearance.border.width.top` | leaf | `length` | `0` | token length | `px only`, `range ≥ 0`. |
| `appearance.border.width.end` | leaf | `length` | `0` | token length | `px only`, `range ≥ 0`. The right side in `ltr`. |
| `appearance.border.width.bottom` | leaf | `length` | `0` | token length | `px only`, `range ≥ 0`. |
| `appearance.border.width.start` | leaf | `length` | `0` | token length | `px only`, `range ≥ 0`. The left side in `ltr`. |
| `appearance.border.color` | leaf | `Paint` | `#000000` | token Paint; record | One paint for every side. A gradient spans the bounds (PA2). |
| `appearance.border.style` | leaf | `solid \| dashed \| dotted` | `solid` | enum solid, dashed, dotted | PA4. |
| `appearance.border.alignment` | leaf | `inside \| center \| outside` | `inside` | enum inside, center, outside | Where the stroke band lies relative to the box edge (PA4). |
| `appearance.border.radius` | group | — | — | token length | shorthand `length` → `top-start`, `top-end`, `bottom-end`, `bottom-start`. Corner radii (PA1). |
| `appearance.border.radius.top` | alias | — | — | token length | shorthand `length` → `top-start`, `top-end`. |
| `appearance.border.radius.end` | alias | — | — | token length | shorthand `length` → `top-end`, `bottom-end`. |
| `appearance.border.radius.bottom` | alias | — | — | token length | shorthand `length` → `bottom-end`, `bottom-start`. |
| `appearance.border.radius.start` | alias | — | — | token length | shorthand `length` → `top-start`, `bottom-start`. |
| `appearance.border.radius.top-start` | leaf | `length` | `0` | token length | `range ≥ 0`. px, or `%` of the shorter side of the bounds. |
| `appearance.border.radius.top-end` | leaf | `length` | `0` | token length | `range ≥ 0`. As `top-start`. |
| `appearance.border.radius.bottom-end` | leaf | `length` | `0` | token length | `range ≥ 0`. As `top-start`. |
| `appearance.border.radius.bottom-start` | leaf | `length` | `0` | token length | `range ≥ 0`. As `top-start`. |

Kenarlar ve köşeler mantıksaldır ([00-model](00-model.md) §7.6): `start` ve `end` effective direction'a göre aynalanır; `appearance.border.width.left` ve `appearance.border.radius.top-left` gibi fiziksel path'ler D2102'dir.

### Effect

| path | class | type | default | options | notes |
|---|---|---|---|---|---|
| `appearance.effect` | group | — | — | — | Effects of the thing. No shorthand. |
| `appearance.effect.shadow` | leaf | `list<Shadow>` | `[]` | token; list of (token Shadow; record) | Outer and inset shadows; the first paints on top (PA5). A single `Shadow` value is D2406, with the fix-it `[ … ]`. |
| `appearance.effect.blur` | leaf | `length` | `0` | token length | `px only`, `range ≥ 0`. Gaussian blur radius in px of the thing's layer (PA7). |
| `appearance.effect.backdrop-blur` | leaf | `length` | `0` | token length | `px only`, `range ≥ 0`. Blur radius in px of what is painted behind the thing, inside its shape (PA7). No effect while `appearance.fill.material` is set (D2105). |
| `appearance.effect.blend` | leaf | `Blend` | `normal` | enum of Blend | How the thing's layer composites onto what is behind it (PA12). |
| `appearance.effect.filter` | leaf | `list<Filter>` | `[]` | list of record | Color filters on the layer, in list order (PA12). |
| `appearance.effect.mask` | leaf | `(vector \| image \| Gradient)?` | `none` | assets vector; assets image; token Gradient; record | An alpha mask stretched to the bounds (PA8). |

### Clipping

| path | class | type | default | options | notes |
|---|---|---|---|---|---|
| `appearance.clipping` | leaf | `boolean` | `false` | bool | `eff`: true on every scroller ([03-interaction-input](03-interaction-input.md)). Clips the content and the children to the box shape (PA6). |

### Overflow

| path | class | type | default | options | notes |
|---|---|---|---|---|---|
| `appearance.overflow` | readout | `{ x: boolean, y: boolean }` | `{ x: false, y: false }` | read | `layout`. Whether the content or any in-flow or absolute child reaches beyond the content box on each axis, clipped or not (PA6). |

### Appearance alanları

Type'lar yukarıdadır (Type'lar); alanların aralıkları [00-model](00-model.md) §13'tedir. "Yazılmazsa", alan yazılmadığında geçerli değerdir; `required` alan yazılmak zorundadır. `Blend`'in üyeleri options sırasıdır; `hue-saturation`, W3C'nin `color` blend mode'udur.

**Gradient**

| Alan | Yazılmazsa | Options | Anlamı |
|---|---|---|---|
| `kind` | required | enum linear, radial, angular | Geometrisi (PA11). |
| `stops` | required | list of record | Gradient boyunca renkler. |
| `angle` | `180deg` | steps 0deg, 45deg, 90deg, 135deg, 180deg, 225deg, 270deg, 315deg; token angle | "Yukarı doğru"dan saat yönünde: `180deg` yukarıdan aşağı akar. |
| `center` | `{ x: 50%, y: 50% }` | record; `x` and `y`: steps 0%, 25%, 50%, 75%, 100% | `radial` ve `angular`'ın merkezi; `%` boya kutusuna göredir. |
| `radius` | `100%` | steps 25%, 50%, 75%, 100%, 150%; token length | `radial` yarıçapı; `100%` merkezden boya kutusunun en uzak köşesine olan mesafedir. |
| `offset` | `0` | steps -1, -0.5, 0, 0.5, 1 | Gradient'i kutusunun içinde kaydırır (PA11). |

**Stop**

| Alan | Yazılmazsa | Options | Anlamı |
|---|---|---|---|
| `at` | required | steps 0, 0.25, 0.5, 0.75, 1 | Gradient boyunca konum, 0'dan 1'e. |
| `color` | required | token color | |

**Shadow**

| Alan | Yazılmazsa | Options | Anlamı |
|---|---|---|---|
| `color` | required | token color | Onsuz bir record D2407'dir. |
| `x` | `0` | steps -8, -4, -2, -1, 0, 1, 2, 4, 8, 12, 16, 24; token ±length | px cinsinden yatay offset. Fizikseldir, hiç aynalanmaz. |
| `y` | `0` | steps -8, -4, -2, -1, 0, 1, 2, 4, 8, 12, 16, 24; token ±length | px cinsinden dikey offset, aşağı doğru. |
| `blur` | `0` | token length | px cinsinden blur yarıçapı. |
| `spread` | `0` | steps -8, -4, -2, -1, 0, 1, 2, 4, 8; token ±length | Şeklin px cinsinden büyümesi; negatif değer küçültür. |
| `inset` | `false` | bool | Şeklin dışı yerine içi. |

**Filter**

| Alan | Yazılmazsa | Options | Anlamı |
|---|---|---|---|
| `kind` | required | enum brightness, contrast, saturate, grayscale, sepia, invert, hue-rotate | PA12. |
| `amount` | required | by `kind`: brightness, contrast, saturate: steps 0, 0.5, 0.75, 1, 1.25, 1.5, 2; grayscale, sepia, invert: steps 0, 0.25, 0.5, 0.75, 1; hue-rotate: steps 0, 45, 90, 135, 180, 225, 270, 315 | brightness, contrast ve saturate için bir çarpan (1 değiştirmez); grayscale, sepia ve invert için bir kesir (0 değiştirmez); hue-rotate için derece. |

### Boya modeli

**PA0. Composite group'lar.** Bu dosyanın iki group'u [00-model](00-model.md) §7.3'teki composite token'ı alır. Composite type'ları çocuklarının satırlarından türer ve `desen::Border` ile `desen::Typography` adlarını taşır (Type'lar):

| Group | `composite` | Composite type | Coverage |
|---|---|---|---|
| `appearance.border` | `width, color, style` | `{ width: length?, color: Paint?, style: (solid \| dashed \| dotted)? }` | 6: dört `width.*` leaf'i, `color`, `style` |
| `content.text` | `font, weight, size, line-height, tracking` | `{ font: font?, weight: number?, size: length?, line-height: number?, tracking: length? }` | 5 |

`width` alanı `appearance.border.width`'in shorthand'i gibi `px only`'dir. Aynı thing'de `appearance.border.width: 2` (coverage 4) ya da `appearance.border.color: #FF0000` (1), `appearance.border: var(border.default)` satırını kendi leaf'leri için geçer. Composite token, type'ı group'un composite type'ına atanabilen bir token'dır; collection'ının adı önemli değildir ([02-package](../02-package.md), [00-model](00-model.md) §15.4). Shadow token'ı `appearance.effect.shadow`'a doğrudan verilir.

**PA1. Kutu şekli.** Şekil, bounds'un dört köşe radius'uyla yuvarlanmış halidir. Bir kenardaki iki komşu radius'un toplamı o kenardan uzunsa dört radius da, dört kenar üzerinden hesaplanan en küçük `kenar ÷ (o kenarın iki radius'unun toplamı)` çarpanıyla küçültülür. Şekli fill katmanları, border, gölgeler, clipping ve mask kullanır; hit-test de bu şekille yapılır ([06-behavior](../06-behavior.md)). `%` radius bounds'un kısa kenarına göredir.

**PA2. Boya kutuları.** Bir gradient ve bir paint içindeki `%`, kullanıldığı yerin boya kutusuna yayılır:
- `appearance.fill.*`, `appearance.border.color`, `appearance.effect.mask`: thing'in bounds'u;
- `content.text.fill`, `content.text.stroke.color`, bir `Run.fill`: text kutusu, yani content box genişliğinde ve görünen satırların yüksekliğinde, text'in dikey konumundaki dikdörtgen (TX11);
- `content.vector.fill`, `content.vector.stroke.color`: vector'ün çizildiği dikdörtgen;
- bir `Shape`'in `fill`'i ve `stroke`'u: shape'in kendi sınırları.

**PA3. Fill katmanları.** Alttan üste material, `color`, `gradient`, `image` sırasıyla boyanır; her biri kutu şekline kırpılır. Katmanlar bağımsızdır: biri diğerini sıfırlamaz. Image katmanı image `ready` olana kadar hiçbir şey boyamaz (IM1) ve density variant kuralına uyar (IM2).

**PA4. Border.**
- Her kenarın bandı o kenarın genişliğindedir. `inside`'da band bounds'un içinde, kenardan içeri doğrudur; `center`'da kenarın üstünde ortalanır; `outside`'da bounds'un dışındadır.
- Band şeklin radius'larını izler. `inside` bandın dış konturu kutu şeklidir ve iç radius'ları max(0, radius − komşu kenar genişliği)'dir. `center` ve `outside` bantlarda dış radius'lar genişliğin yarısı ya da tamamı kadar büyür.
- Border layout'u, content box'ı ve hit-test'i değiştirmez ve children'ın üstünde boyanır. Thing'in kendi clipping'i kendi border'ını hiçbir zaman kırpmaz.
- `dashed`, kenar genişliğinin 3 katı uzunlukta çizgiler ve 2 katı boşluklar çizer; `dotted`, genişlik çapında yuvarlak noktalar ve genişlik kadar boşluklar çizer. Desen her köşede yeniden başlar.
- Draw part'lara indirilirken genişliklerin device pixel'e yuvarlanması [09-engine-publish-security](../09-engine-publish-security.md)'dedir.

**PA5. Gölgeler.**
- Her gölge kutu şeklidir: `x` ve `y` kadar kaydırılır, `spread` kadar büyütülür (radius'lar da `spread` kadar büyür ve 0'ın altına inmez; radius'u 0 olan köşe köşeli kalır), sonra σ = `blur` ÷ 2 olan bir Gauss ile bulanıklaştırılır.
- Dış gölge sadece şeklin dışında, fill katmanlarının altında boyanır. Inset gölge sadece şeklin içinde, fill katmanlarının üstünde boyanır; `spread`'i içteki deliği küçültür.
- Listedeki ilk gölge en üstte boyanır.
- Gölgeler layout'u, bounds'u ve hit-test'i etkilemez; boyanan alana (damage) sayılır.
- Focus ring, `spread`'i olan ve `blur`'u olmayan bir gölgedir.

**PA6. Clipping ve overflow.**
- `appearance.clipping: true` thing'in içeriğini, in-flow children'ını ve absolute children'ını şekline kırpar; boyamada da hit-test'te de. Thing'in kendi gölgeleri, kendi border'ı ve fixed descendant'ları kırpılmaz.
- Bir scroller, bu leaf'in resolved değeri ne olursa olsun bütün children'ını kırpar ve `self.appearance.clipping` onda `true` okur ([03-interaction-input](03-interaction-input.md)).
- Overflow sadece bildirilir: `appearance.overflow` bir readout'tur ve ikinci bir kırpma yolu yoktur.

**PA7. Material, blur ve efektler.**
- `appearance.fill.material` şeklin arkasında boyanmış olanı MATERIAL_BLUR'un o kalınlık için verdiği yarıçapla bulanıklaştırır ve doygunluğunu MATERIAL_BLUR'un doygunluk çarpanıyla artırır ([07-runtime](../07-runtime.md)). Rengi yoktur; tasarım material'i `appearance.fill.color` ile tonlar, o da material'in üstünde boyanır.
- `appearance.effect.backdrop-blur` şeklin arkasını verilen yarıçapla bulanıklaştırır ve doygunluğu değiştirmez.
- `effect.blur`, `effect.filter`, `effect.blend` ve `effect.mask` thing'in katmanına uygulanır: thing ve subtree'si, fixed descendant'lar hariç.
- Her blur px cinsinden bir yarıçaptır; Gauss'un σ'sı BLUR_SIGMA'dır.

**PA8. Mask.** Mask bounds'a gerilir ve katmanın alfası mask'ın alfasıyla çarpılır: bir vector'ün dolu şekli (asset'in kendi fill kurallarıyla), bir image'ın alfa kanalı (IM2'nin variant seçimiyle), bir gradient'in renklerinin alfası. Başka bir thing mask olamaz.

**PA9. Bir thing'in boyama sırası**, alttan üste:
1. dış gölgeler;
2. `fill.material`, yoksa `effect.backdrop-blur`;
3. `fill.color`;
4. `fill.gradient`;
5. `fill.image`;
6. inset gölgeler;
7. içerik: image, video, vector, canvas, text (CO1);
8. children ([06-behavior](../06-behavior.md));
9. border.

Embedded content her core katmanının üstünde shell tarafından birleştirilir (EM1).

**Metin etkileşim yardımcıları istisnası.** I3'ün touch seçim daireleri, uç çubukları ve sürüklemede uçlar birleşince kalan tek seçim caret'i, kendi sahne layer'ının normal Thing içeriği ve border'ları tamamlandıktan sonra ortak etkileşim katmanında boyanır. Normal yanıp sönen caret, metin ve seçim vurgusu normal içerik sırasında kalır; tek caret'in altında daire çizilmez. Yardımcılar owner ve ancestor'ların gerçek transform ve clip zincirini korur; otomatik metin viewport'u daireleri kırpmaz, çubuklar ve geçici seçim caret'i normal caret gibi kırpılır. Üst sahne layer'ının önüne geçmezler. Bu, normal Thing ve children sırasını değiştirmez.

**PA10. Katmanlar.** Şunlardan biri doğruysa thing kendi katmanıdır: `existence.opacity` 1'in altında, `effect.blur` 0'ın üstünde, bir backdrop var (material ya da backdrop blur), `effect.blend` `normal`'dan farklı, `effect.filter` boş değil, `effect.mask` var, transform birim değil, ya da effective `appearance.clipping` true. Opacity, clipping, blur ve mask katmana bütün olarak uygulanır; subtree'nin üst üste binen parçaları ayrı ayrı solmaz. Core bu modeli draw part'lara indirir; Frame'deki biçimi [09-engine-publish-security](../09-engine-publish-security.md)'dedir.

PA9'daki metin tutamaçları ayrı etkileşim katmanındadır. Owner/ancestor zincirinin transform, gerçek clip, opacity, blur, filter ve blend'i bu katmana da uygulanır; backdrop ikinci kez çizilmez. Normal içerik ile yardımcılar ayrı birleştirilir; ikisinin opacity'sinin tek bir isolated group içinde uygulanmasıyla aynı sonuç verdiği varsayılmaz. PA10'un normal içerik için birlikte birleştirme kuralı değişmez.

**PA11. Gradient geometrisi.**
- `linear`: gradient çizgisi boya kutusunun merkezinden `angle` doğrultusunda geçer ve uzunluğu `L = |W·sin(angle)| + |H·cos(angle)|`'dir. s konumu çizginin başından `(s + offset) × L` uzaktadır.
- `radial`: `center` çevresinde çemberler; s konumu `(s + offset) × radius` yarıçapındadır.
- `angular`: `center` çevresinde, `angle`'dan başlayıp saat yönünde; u tur kesrindeki renk `(u − offset) mod 1` konumundaki renktir.
- `linear` ve `radial`'da ilk stop'tan önceki konumlar ilk stop'un, son stop'tan sonrakiler son stop'un rengini alır.
- Stop'lar `at`'e göre stabil sıralanır; aradaki renkler premultiplied sRGB'de doğrusal interpolate edilir. Aynı konumdaki iki stop keskin bir kenar yapar. Stop'u olmayan gradient hiçbir şey boyamaz; tek stop düz renk boyar.
- `offset` gradient'i kutusunun içinde kaydırır: bir shimmer `offset`'i −1'den 1'e götürür ([05-motion-responsive-system-structure](05-motion-responsive-system-structure.md)).

**PA12. Filter ve blend.** `effect.filter` W3C Filter Effects Level 1'in, `effect.blend` W3C Compositing and Blending Level 1'in formülleriyle hesaplanır. Filter'lar liste sırasıyla uygulanır.

---

## 06 CONTENT

**CO1. İçerik.**
- İçerik thing'in content box'ına yerleşir ve children'ın altında boyanır.
- Bir thing birden fazla içerik türü taşıyabilir. Sırası alttan üste image, video, vector, canvas, text'tir; embedded content hepsinin üstündedir.
- Her içerik türünün fit boyutu [01-geometry-layout](01-geometry-layout.md)'tadır; birden fazla tür varsa içerik fit boyutu her eksende en büyükleridir.
- Konumu olan içerik (canvas shape'leri, `content.vector.path`) content box'ın sol üst köşesinden ölçülen px'tir. Koordinatlar fizikseldir, aynalanmaz.
- Text property'leri miras alınmaz: her thing kendi text'ini biçimler. Package genelindeki tipografi `content.text` composite'ine verilen composite token'larla yapılır (PA0).

### Text

| path | class | type | default | options | notes |
|---|---|---|---|---|---|
| `content` | group | — | — | — | Domain: what the thing shows. No shorthand. |
| `content.text` | group | — | — | token | composite: `font`, `weight`, `size`, `line-height`, `tracking` (PA0). Text shaped by the core. |
| `content.text.value` | leaf | `text` | `""` | text | The displayed text. `""` is no text, with a fit size of 0. On a text input the input's value is displayed instead (D2105, TX14). |
| `content.text.runs` | leaf | `list<Run>` | `[]` | list of record | conventions C18. Styled ranges of the displayed text (TX6); a run with `link` is a link run (TX12). Usually the `runs` of a `parse(…)` block, or `highlight(…)` ([05-expressions-types-functions](../05-expressions-types-functions.md)). |
| `content.text.run-styles` | leaf | `map<RunStyle>` | `{}` | map; known keys `bold`, `italic`, `code`, `link`, `strikethrough`, the kinds `highlight` produces and the kinds used in `runs` (record) | The style of each run `kind` (TX6). |
| `content.text.font` | leaf | `font` | `sans` | token font; assets font | The font family (TX1). |
| `content.text.weight` | leaf | `number` | `400` | token number | `range 1..1000`. TX2. |
| `content.text.italic` | leaf | `boolean` | `false` | bool | TX3. |
| `content.text.size` | leaf | `length` | `14` | token length | `px only`, `range ≥ 0`. The font size in px; at 0 no glyphs are drawn. |
| `content.text.line-height` | leaf | `number?` | `none` | token number | `range ≥ 0`. A multiple of `size`; `none` is the face's natural line height (TX5). |
| `content.text.tracking` | leaf | `length` | `0` | steps -2%, -1%, 0, 1%, 2%, 5%, 10%; token length | Space added after each grapheme except the last of each line; px, or `%` of the grapheme's `size` (TX5). |
| `content.text.alignment` | leaf | `start \| center \| end \| left \| right \| justify` | `start` | enum start, center, end, left, right, justify | Horizontal alignment of the lines in the content box (TX8). |
| `content.text.vertical-alignment` | leaf | `top \| center \| bottom` | `top` | enum top, center, bottom | Where the block of visible lines sits when the content box is taller (TX11). |
| `content.text.fill` | leaf | `Paint` | `#000000` | token Paint; record | The glyph paint. A gradient spans the text box (PA2). |
| `content.text.stroke` | group | — | — | — | activators: `width`. An outline of the glyphs. No shorthand. |
| `content.text.stroke.width` | leaf | `length` | `0` | token length | `px only`, `range ≥ 0`. The outline width, centered on the glyph outlines (TX7). |
| `content.text.stroke.color` | leaf | `Paint` | `#000000` | token Paint; record | The outline paint. |
| `content.text.decoration` | group | — | — | enum underline, strikethrough, overline | shorthand `(underline \| strikethrough \| overline)?` → `line`. activators: `line`. A line drawn with the text (TX7). |
| `content.text.decoration.line` | leaf | `(underline \| strikethrough \| overline)?` | `none` | enum underline, strikethrough, overline | Which line. |
| `content.text.decoration.color` | leaf | `color?` | `none` | token color | `none` uses the text fill, or its first stop for a gradient. |
| `content.text.decoration.style` | leaf | `solid \| dashed \| dotted \| wavy` | `solid` | enum solid, dashed, dotted, wavy | TX7. |
| `content.text.decoration.thickness` | leaf | `length?` | `none` | token length | `px only`, `range ≥ 0`. `none` uses the face's metric (TX7). |
| `content.text.wrapping` | leaf | `words \| characters \| off` | `words` | enum words, characters, off | TX9. |
| `content.text.max-lines` | leaf | `number?` | `none` | steps 1, 2, 3, 4, 5, 6, 8, 10; token number | `range integer ≥ 1`. At most this many lines are visible (TX10). |
| `content.text.overflow` | leaf | `visible \| clip \| ellipsis \| middle-ellipsis` | `visible` | enum visible, clip, ellipsis, middle-ellipsis | TX10. |
| `content.text.truncated` | readout | `boolean` | `false` | read | `layout`. True while `overflow` cuts or shortens the text. |
| `content.text.metrics` | readout | `TextMetrics` | `{ lines: 0, width: 0, height: 0, baseline: 0 }` | read | `layout`. The visible lines (TX11). |
| `content.text.selection` | group | — | — | bool | shorthand `boolean` → `enabled`. End-user selection of displayed text (TX13). Not a behavior group: `scope` acts on containers and `color` on text inputs, whatever `enabled` is. |
| `content.text.selection.enabled` | leaf | `boolean` | `false` | bool | `no-anim`. conventions C18. The thing's displayed text can be selected and copied. |
| `content.text.selection.color` | leaf | `color` | `#0D99FF40` | token color | The highlight behind the thing's selected graphemes: its part of the window selection, and its own selection when it is a text input (TX13, TX14). |
| `content.text.selection.scope` | leaf | `boolean` | `false` | bool | `no-anim`. Set on a container: a selection that starts inside it may extend over every selectable text inside it (TX13). |
| `content.text.selection.range` | readout | `TextRange?` | `none` | read | The thing's own part of the window selection, or `none`. |
| `content.text.editing` | readout | `boolean` | `false` | read | True while the thing is a text input that is focused, has `input.editable` true and `input.readonly` false, and is effectively `manipulation.editable`. It then displays the live edit buffer, IME preedit included ([03-interaction-input](03-interaction-input.md)). |
| `content.text.link` | handler | `action \| list<action>` | — | actions | `key —`. payload `{ url: text, start: number, end: number }`; bubbles yes; builtins: `open url` for `https`, `mailto` and `tel`; activation yes. A link run was activated (TX12). |
| `content.text.focused-run` | readout | `number?` | `none` | read | The index in `content.text.runs` of the link run that has keyboard focus, or `none` (TX12). |

### Text kuralları

**TX1. Font family.**
- `content.text.font` bir family adlandırır: package'ın bir font klasörü, bir dependency'nin family'si (`ui::inter`) ya da engine'in family'lerinden biri, `sans`, `mono` ya da `emoji`. Bu üç ad her `font` konumunda engine'in family'lerini gösterir; hiçbir package onları tanımlayamaz (D6003). Font dosyaları [02-package](../02-package.md)'dadır.
- Engine family'lerinin face'leri ve kapsadıkları karakterler BUNDLED_FONTS sabitidir: `sans` dört ağırlıkta düz ve italic, `mono` iki ağırlıkta düz, `emoji` tek bir `COLR` v0 face'tir. Byte'ları her engine version'ı için sabittir; değişmeleri yeni bir engine minor'ü gerektirir.
- Platform font'ları hiçbir zaman kullanılmaz ve hinting hiçbir zaman çalışmaz.

**TX2. Weight eşleme** (CSS font matching). İstenen weight w, family'nin düz face'leri arasında şu sırayla aranır; ilk bulunan kullanılır:
- 400 ≤ w ≤ 500: w'den 500'e kadar artan, sonra w'nin altı azalan, sonra 500'ün üstü artan;
- w < 400: w ve altı azalan, sonra w'nin üstü artan;
- w > 500: w ve üstü artan, sonra w'nin altı azalan.

Bold hiçbir zaman sentezlenmez.

**TX3. Italic.** `italic: true` iken, family'de TX2'nin seçtiği weight'in italic face'i varsa o kullanılır; yoksa seçilen düz face 12° eğilir (sentetik oblique).

**TX4. Fallback ve renkli glyph'ler.**
- Her grapheme cluster, cluster'daki her code point için glyph'i olan zincirdeki ilk font'la şekillenir: istenen family, sonra `sans`, sonra `emoji`. Yedek family'de TX2 ve TX3 aynen uygulanır.
- Yerleşik family’nin sabit fiziksel coverage kaynakları engine version verisidir. Önce family’nin bütün face’lerinden seçilen global TX2/TX3 primary, sonra her coverage kaynağının kendi gerçek ağırlık/stillerine TX2/TX3 uygulanarak seçilen face denenir; tekrar eden face atlanır. Bu kaynakların tamamı sonraki family’den önce gelir. Coverage kaynağına olmayan weight etiketi verilmez; bold sentezlenmez.
- Emoji sunumlu bir cluster önce `emoji`'yi dener. Emoji sunumu, U+FE0F içeren bir dizi ya da varsayılan sunumu emoji olan bir code point'tir.
- Zincirdeki hiçbir font cluster'ı kapsamıyorsa istenen family'nin `.notdef` glyph'i çizilir.
- `COLR` v0 glyph'leri kendi palet renkleriyle boyanır; palet indeksi `0xFFFF` olan katman text'in fill'ini kullanır. Stroke renkli glyph'lere uygulanmaz.
- Şekillendirme başarısız olur veya font işleme güvenlik sınırına ulaşırsa R7215 raporlanır. Kaynak text korunur; başarısız paragraph/run ya da Canvas label eski veya kısmi glyph/metric yayımlamaz. Başka geçerli içerik çalışmayı sürdürür. Hata sessiz font ya da uydurma glyph ikamesiyle gizlenmez; yukarıdaki gerçek coverage fallback kuralı bundan ayrıdır.

**TX5. Size, line height, tracking.**
- `line-height: none` doğal satır yüksekliğidir: face'in `hhea` tablosundaki (ascender − descender + line gap) × `size` ÷ units per em. Bir m sayısı `m × size` verir. px biçimi yoktur: 16 boyutta 24 px, `24 / 16` yazılır.
- Fazla satır yüksekliği glyph'lerin üstüne ve altına eşit bölünür (half-leading).
- Bir satırda farklı `size` ya da face'li parçalar varsa (run'lar, fallback), her parçanın half-leading kutusu kendi size'ı ve face'iyle hesaplanır ve baseline'lar hizalanır. Satırın yüksekliği bu kutuları kapsayan en küçük yüksekliktir.
- `tracking` her satırın son grapheme'i dışındaki her grapheme'den sonra eklenir; `%`'si o grapheme'in size'ına göredir.

**TX6. Run'lar.**
- Bir run, görüntülenen text'in `[start, end)` grapheme'lerini biçimler. Text dışına taşan run'lar kırpılır, boş run'lar yok sayılır. Run'lar çakışırsa listede sonra gelen run alan alan kazanır.
- Bir stil alanının değeri, ilk eşleşen kazanır: run'ın kendi alanı; `run-styles[kind]`'in alanı; kind'ın yerleşik stili; thing'in text stili.
- Yerleşik kind stilleri: `bold` → weight 700; `italic` → italic true; `code` → font `mono`; `link` → decoration `underline`; `strikethrough` → decoration `strikethrough`. Başka hiçbir kind'ın yerleşik stili yoktur.
- Bir run'ın decoration'ı thing'in `decoration.color`, `.style` ve `.thickness` değerleriyle çizilir; `color` `none` ise run'ın fill'iyle.
- `background`, run'ın her satırdaki glyph'lerinin arkasına satır yüksekliğince boyanır.
- Satır kırma, bidi, seçim ve hit-test run sınırlarında kesintisiz çalışır.

**TX7. Glyph boyası ve decoration.**
- Fill glyph'leri boyar; stroke fill'in üstüne, decoration'lar ikisinin de üstüne, kapsadıkları text boyunca boyanır.
- Underline'ın konumu ve varsayılan kalınlığı face'in `post` tablosundan, strikethrough'unki `OS/2` tablosundan gelir; overline ascender'dadır ve underline kalınlığını kullanır.
- `dashed` ve `dotted` decoration'lar border desenini (PA4) kalınlıkla çizer. `wavy`, dalga boyu kalınlığın 4 katı, tepeden tepeye yüksekliği kalınlığın 2 katı olan bir sinüs eğrisidir.

**TX8. Yön ve hizalama.** Paragrafın base direction'ı thing'in effective `layout.direction`'ıdır ([01-geometry-layout](01-geometry-layout.md)); bidi yeniden sıralaması UAX #9'a uyar. `start` ve `end` base direction'ı izler; `left` ve `right` hiçbir zaman aynalanmaz. `justify`, `\n` ile biten satırlar ve son satır dışındaki her satırı kelime aralıklarından esnetir; bu satırlar `start`'a hizalanır.

**TX9. Satır kırma.** Satırlar content box genişliğinde kırılır; fit ölçülürken available width'te ([01-geometry-layout](01-geometry-layout.md)). `\n` her zaman kırar.
- `words`: UAX #14 fırsatlarında; kendi satırına sığmayan bir kelime grapheme'ler arasında kırılır.
- `characters`: herhangi iki grapheme arasında.
- `off`: sadece `\n`'de.

**TX10. Sınırlar ve taşma.**
- Görünen satırlar, content box yüksekliğine sığan ve en çok `max-lines` kadar olan satırlardır. En az bir satır her zaman görünür. Yükseklik `fit` ve `max-lines` `none` iken her satır görünür.
- `overflow`, görünen satırların ötesindeki text'e ve kırılamayan bir satırda content box genişliğini aşan text'e ne olacağını söyler:
  - `visible`: her satır çizilir, content box'ın dışında da;
  - `clip`: sadece görünen satırlar çizilir, content box'a kırpılarak;
  - `ellipsis`: sadece görünen satırlar çizilir; sonuncusu sığana kadar sonundan grapheme'ler silinir ve "…" ile (U+2026, son görünen grapheme'in stilinde) biter;
  - `middle-ellipsis`: tek görünen satırda ortadan grapheme'ler silinir ve yerine "…" konur; birden fazla görünen satırda `ellipsis` gibidir.
- `fit` yüksekliği sadece görünen satırları sayar.
- Tek satırlık kısaltma `wrapping: off` (ya da `max-lines: 1`) ile `overflow: ellipsis` olarak yazılır. `overflow` `wrapping`'i değiştirmez.

**TX11. Dikey yerleşim ve metrics.** Görünen satırların bloğu `vertical-alignment`'a göre content box'ın üstünde, ortasında ya da altında durur. `metrics` görünen satırları anlatır: `lines` sayılarını, `width` en genişinin genişliğini, `height` toplam yüksekliklerini, `baseline` content box'ın üstünden ilk baseline'ı. `truncated`, `overflow` bir şey kestiğinde ya da kısalttığında true'dur.

**TX12. Link'ler.**
1. `link` alanı olan bir run bir **link run**'ıdır. Hangi link run'ların Tab durağı olduğu, Tab sırasındaki yerleri ve bir link durağı odaklıyken focus ile tuşlar [06-behavior](../06-behavior.md) §7.9'dadır. Bir pointer press hiçbir zaman bir link run'a focus vermez.
2. **Etkinleştirme.** Konumu bir link run'ın üstünde olan bir `interaction.pointer.click`'in built-in'i, click'in handler'larından sonra ve click `prevent` edilmediyse, aynı task'ta ayrı bir dispatch olarak `content.text.link`'i dispatch eder. Touch'ta click tap'in ardından gelir ([06-behavior](../06-behavior.md)). Odaklı bir link durağında Enter, key zincirinin link adımıdır. Hedef text'in thing'idir; `event.url` run'ın `link`'i, `event.start` ve `event.end` run'ın aralığıdır.
3. **Yerleşik davranış.** `url`'in scheme'i `https`, `mailto` ya da `tel` ise `open url`'dir ([06-behavior](../06-behavior.md)); başka scheme'ler, `http` dahil, hiçbir şey yapmaz. `content.text.link`'in handler değerindeki `prevent` bunu iptal eder. Etkinleştiren input bir activation input'u olduğundan açma bir gesture chain içindedir.
4. **Ring, imleç ve semantics.** Odaklı link run'ın ring'ini tasarım çizer, örneğin `focused-run`'dan hesaplanan bir run `background`'u ile. Pointer bir link run'ın üstündeyken imleç `pointer`'dır ([03-interaction-input](03-interaction-input.md)). Semantics tree'de her link run, text node'unun çocuğu olan bir `link` node'udur ve etkinleştirilmesi `content.text.link`'i dispatch eder ([05-motion-responsive-system-structure](05-motion-responsive-system-structure.md)).

**TX13. Pencere text seçimi.**
1. Bir pencerede en çok bir text seçimi vardır; her text input'un `input.selection`'ından ayrıdır. Seçim iki text konumudur, anchor ve focus. Bir text konumu, `content.text.selection.enabled`'ı true olan bir thing ile bir grapheme indeksidir.
2. **Scope.** Seçimin başladığı thing'in `selection.scope`'u true olan en yakın ancestor-or-self'i seçimin scope'udur. Scope yoksa anchor ve focus aynı thing'dedir; varsa focus, scope içindeki seçilebilir herhangi bir thing'de olabilir.
3. **Seçilen text.** Text thing'leri scope'un subtree'sinde reading order'la sıralanır ([05-motion-responsive-system-structure](05-motion-responsive-system-structure.md)). Seçilen text, iki uç thing'de anchor ile focus arasındaki grapheme'ler ve aradaki thing'lerin bütün text'idir. Gizli, culled ve exit oynayan thing'ler hiçbir şey katmaz. `selection.range` her thing'in kendi seçili alt aralığıdır.
4. **Pointer.** Seçilebilir text’in seçili boyanmış aralığındaki tek, shift’siz primary mouse/pen press seçimi korur; gerçek sürükleme M2’nin aynı basış snapshot’ını kullanır, kısa ve prevent edilmemiş click normal anchor/caret konumunu uygular. İptal seçimi bozmaz. Diğer press seçimi temizler ve anchor’u pointer’ın altına koyar; shift mevcut seçimin focus’unu uzatır. `count` 2 bir kelimeyi (UAX #29), 3 olan paragrafı (thing'in text'inde iki `\n` arası) seçer. Olağan SLOP sonrası text-selection claim’i AUTOSCROLL ile sürer ([06-behavior](../06-behavior.md)). Başka yere press ya da bir text input’un focus alması pencere seçimini temizler.
5. **Touch.** Seçilebilir text üstünde long-press kontağın altındaki kelimeyi seçer ve iki seçim tutamacı gösterir (TOUCH_SELECTION_HANDLE). Tutamaçları core, PA9–PA10'daki ortak etkileşim katmanında boyar; sürüklenerek uçlar ayarlanır. `long-press` ve `context` [06-behavior](../06-behavior.md)'daki gibi gelir. Başka bir yere tap seçimi temizler. Input'un iki/üç dokunuş ve tek caret sürükleme kuralları ayrı olarak I3'tedir.
6. **Klavye.** mod+a, var olan bir pencere seçimini scope'una, scope yoksa thing'ine genişletir ve tüketilir. Pencere seçimi yokken mod+a burada tüketilmez. Zincirdeki yeri [06-behavior](../06-behavior.md)'dadır.
7. **Kopyalama.** Kopyalanan text, her thing'in seçili text'inin sırayla `"\n"` ile birleşimidir. Clipboard event'leri ve default'ları [03-interaction-input](03-interaction-input.md)'tadır.
8. **Boyama.** Her thing seçili grapheme'lerini kendi `selection.color`'ıyla boyar.
9. **Değişiklikler.** Bir uç thing'in görüntülenen text'i değişirse o uç yeni grapheme sayısına kıskaçlanır. Bir uç thing unmount olursa, effectively görünmez olursa ya da `selection.enabled`'ı false olursa seçim temizlenir.
10. **Edit menü.** Seçilebilir text'te shell platformun native edit menüsünü, touch'ta selection callout'unu gösterir. Menü `interaction.pointer.context`'in ve touch long-press'in built-in'idir ve `prevent` onu iptal eder. Kuralları [06-behavior](../06-behavior.md), shell tarafı [09-engine-publish-security](../09-engine-publish-security.md)'dedir.

**TX14. Text input'larda text.** `input.type`'ı `line` ya da `multiline` olan bir thing bir text input'tur ([03-interaction-input](03-interaction-input.md)).
- Text stil leaf'leri input'un görüntülenen değerine uygulanır. `runs` ve `run-styles` o değeri biçimler; `link` alanı orada etkisizdir ve link durağı yoktur.
- `value`, `max-lines`, `overflow`, `selection.enabled` ve `selection.scope` etkisizdir; `line` input'ta `wrapping` de etkisizdir. `input.type` bir literal ise bunlar D2105'tir. `truncated` false okur.
- Input kendi seçimini `selection.color` ile boyar. Kaydırma, caret ve düzenleme kuralları [03-interaction-input](03-interaction-input.md)'tadır.

### Image

| path | class | type | default | options | notes |
|---|---|---|---|---|---|
| `content.image` | group | — | — | assets image; text | shorthand `(image \| file \| text)?` → `source`. activators: `source`. An image in the content box. |
| `content.image.source` | leaf | `(image \| file \| text)?` | `none` | assets image; text | A package or dependency image, a picked, dropped or pasted `file`, or an `https` URL (IM1). |
| `content.image.fit` | leaf | `cover \| contain \| stretch \| natural` | `cover` | enum cover, contain, stretch, natural | `cover` fills and crops, `contain` fits inside, `stretch` distorts, `natural` draws at the natural size (IM3). |
| `content.image.alignment` | leaf | `Align` | `center` | enum of Align | Where the image sits for `contain` and `natural`, and which part `cover` keeps. No effect with a literal `stretch` (D2105). |
| `content.image.crop` | leaf | `Rect?` | `none` | record x, y, width, height: steps 0, 0.25, 0.5, 0.75, 1 | `range`: every field 0..1. The source region used before fitting, in fractions of the natural size (IM3). |
| `content.image.sampling` | leaf | `smooth \| pixelated` | `smooth` | enum smooth, pixelated | Bilinear, area-averaging when shrinking; or nearest-neighbor. |
| `content.image.status` | readout | `LoadStatus` | `empty` | read | IM1. |
| `content.image.natural-size` | readout | `Size?` | `none` | read | The logical size of the image once it is `ready`, otherwise `none` (IM2). |

### Image kuralları

**IM1. Kaynaklar ve status.** Aynı kurallar `appearance.fill.image.source`'a da uygulanır.
- `none`: status `empty`'dir.
- **Package ya da dependency image'ı** (`logo`, `ui::logo`): thing mount olduğu task'ta core tarafından çözülür; hiç `loading` olmaz, `ready`'dir. Format ve sınırlar [02-package](../02-package.md)'dadır.
- **`file`**: kullanıcının seçtiği, bıraktığı ya da yapıştırdığı bir dosya; değerin atandığı task'ta core tarafından çözülür ve `ready` ya da `error` olur.
- **`text`**: bir `https` URL'i. Shell onu credential, cookie ve `Referer` olmadan bir GET ile, sadece `bindings.json` `media` origin'lerinden getirir ([09-engine-publish-security](../09-engine-publish-security.md)); cevap gelene kadar `loading`, sonra `ready` ya da `error`'dır. Başka bir scheme ya da izinli olmayan bir origin `error`'dır; literal olarak yazılmış `https` olmayan bir URL D2108'dir.
- Sadece PNG ve JPEG çözülür. Çözülemeyen ya da [02-package](../02-package.md)'daki boyut sınırlarını aşan bir dosya veya cevap `error`'dır.
- Kaynak değişince status yeni kaynağa göre baştan başlar. `ready` olmayan bir image hiçbir şey boyamaz.

**IM2. Density variant'ları.** Bir package image'ının `@2x` ve `@3x` variant'ları olabilir ([02-package](../02-package.md)).
- Boyarken core, density'si `self.responsive.density`'ye eşit ya da ondan büyük olanların en küçüğünü, böyle biri yoksa en yüksek density'liyi kullanır. Density değişince seçim yeniden yapılır.
- `natural-size` mantıksal boyuttur: en düşük density'li variant'ın piksel boyutu ÷ density'si. Dosyalar ve URL'ler density 1'dir: 1 image pikseli 1 mantıksal px'tir.
- Bu kural bir image boyayan her yerde geçerlidir: `content.image`, `appearance.fill.image`, `appearance.effect.mask`, `Shape.picture`.

**IM3. Yerleştirme.**
- `crop` önce uygulanır: kaynağın `x`, `y`, `width` ve `height` kesirleriyle seçilen bölgesi, kaynağın içinde kalacak biçimde kıskaçlanır. Alanı 0 olan bir crop hiçbir şey çizmez. Fit, alignment ve thing'in içerik fit boyutu kırpılmış bölgenin mantıksal boyutunu kullanır; `natural-size` kırpılmamış boyuttur.
- Sonra `fit` ve `alignment` uygulanır. Image her zaman content box'a kırpılarak çizilir.

### Vector

| path | class | type | default | options | notes |
|---|---|---|---|---|---|
| `content.vector` | group | — | — | assets vector | shorthand `vector?` → `source`. activators: `source`, `path`. A vector drawing. |
| `content.vector.source` | leaf | `vector?` | `none` | assets vector | An SVG-subset asset ([02-package](../02-package.md)), scaled into the content box keeping its aspect ratio, centered (VE1). |
| `content.vector.path` | leaf | `text?` | `none` | text | SVG path data in px from the content box's top-left, not scaled (VE2). No effect while `source` is set (D2105). |
| `content.vector.fill` | leaf | `Paint?` | `none` | token Paint; record | For `source`: the value of `currentColor`, `none` giving `#000000`; the asset's other colors stay. For `path` and `boolean`: the fill, `none` giving no fill. |
| `content.vector.stroke` | group | — | — | — | The stroke of `path` and of the `boolean` result. No shorthand. |
| `content.vector.stroke.color` | leaf | `Paint?` | `none` | token Paint; record | `none` is no stroke. A `source` keeps its own strokes. |
| `content.vector.stroke.width` | leaf | `length?` | `none` | token length | `px only`, `range ≥ 0`. For `path` and `boolean`, `none` gives 1 when a color is set. For `source`, a set value replaces every stroke width in the asset. |
| `content.vector.stroke.cap` | leaf | `butt \| round \| square` | `butt` | enum butt, round, square | |
| `content.vector.stroke.join` | leaf | `miter \| round \| bevel` | `miter` | enum miter, round, bevel | The miter limit is 4. |
| `content.vector.stroke.dash` | leaf | `list<length>` | `[]` | list of steps 1, 2, 3, 4, 6, 8 | `px only`, `range`: every item ≥ 0. Alternating dash and gap lengths in px; `[]`, or a list of zeros, is solid. |
| `content.vector.boolean` | leaf | `(union \| subtract \| intersect \| exclude)?` | `none` | enum union, subtract, intersect, exclude | Combines the vector shapes of the children into one shape (VE3). |
| `content.vector.winding` | leaf | `nonzero \| evenodd` | `nonzero` | enum nonzero, evenodd | The fill rule of `path` and of the `boolean` result. A `source` keeps its own rules. |

### Vector kuralları

**VE1. Kaynak.** Bir `source` asset'i viewBox'ının en-boy oranı korunarak content box'a sığdırılır ve ortalanır. Asset'in `currentColor`'u `fill`'dir; `stroke.width` set ise asset'teki her stroke genişliğinin yerini alır. Asset'in diğer renkleri, stroke'ları ve fill kuralları kalır.

**VE2. Path.** `path`, SVG path data'sıdır: `M L H V C S Q T A Z` komutları, mutlak ve göreli. Parse edilemeyen bir literal D2108'dir; runtime'da parse edilemeyen bir değer hiçbir şey çizmez. Arc bayrakları tek `0` veya `1` rakamıdır; bitişik SVG flag/koordinat yazımı aynı grammar ile okunur. `2`, işaretli veya ondalıklı flag geçersizdir.

**VE3. Boolean.**
- `content.vector.boolean` set iken thing'in children'ının vector şekilleri, child sırasıyla tek bir şekilde birleştirilir. Bir child'ın şekli, çizildiği yerde kendi `source`'unun dolu şekli, `path`'i ya da kendi `boolean` sonucudur ve thing'in local space'ine çevrilir. Vector içeriği olmayan bir child hiçbir şey katmaz.
- `subtract` ilk şekilden diğerlerini çıkarır. Sonuç, bulunduğu yerde bu thing'in `fill`, `stroke` ve `winding` değerleriyle çizilir.
- Children layout'a katılır ama boyanmaz ve hit-test edilmez.

### Video

| path | class | type | default | options | notes |
|---|---|---|---|---|---|
| `content.video` | group | — | — | text | shorthand `(file \| text)?` → `source`. activators: `source`. Video decoded and played by the shell (ME1). |
| `content.video.source` | leaf | `(file \| text)?` | `none` | text | An `https` URL, or a picked or dropped `file` (ME2). Packages have no video assets. |
| `content.video.playing` | leaf | `boolean` | `false` | bool | `no-anim`. Playback runs while true and the status is not `ended` (ME3). |
| `content.video.time` | leaf | `duration` | `0ms` | token duration; lvalue duration | `bind edge`, `range ≥ 0ms`, clamped to `0ms..duration` once the duration is known. `no-anim`. The playback position (ME5). |
| `content.video.loop` | leaf | `boolean` | `false` | bool | `no-anim`. Restart at `0ms` instead of ending. |
| `content.video.muted` | leaf | `boolean` | `false` | bool | `no-anim`. |
| `content.video.volume` | leaf | `number` | `1` | steps 0, 0.25, 0.5, 0.75, 1; token number | `range 0..1`. |
| `content.video.rate` | leaf | `number` | `1` | steps 0.25, 0.5, 0.75, 1, 1.25, 1.5, 2, 4; token number | `no-anim`, `range 0.25..4`. |
| `content.video.fit` | leaf | `cover \| contain \| stretch \| natural` | `contain` | enum cover, contain, stretch, natural | As `content.image.fit` (ME6). |
| `content.video.alignment` | leaf | `Align` | `center` | enum of Align | As `content.image.alignment`. No effect with a literal `stretch` (D2105). |
| `content.video.status` | readout | `MediaStatus` | `empty` | read | ME3. |
| `content.video.duration` | readout | `duration?` | `none` | read | The length once known, otherwise `none`. |
| `content.video.natural-size` | readout | `Size?` | `none` | read | The frame size in px once known, otherwise `none`. It is also the natural size for fitting. |

### Audio

| path | class | type | default | options | notes |
|---|---|---|---|---|---|
| `content.audio` | group | — | — | text | shorthand `(file \| text)?` → `source`. activators: `source`. Sound decoded and played by the shell. It draws nothing and has a fit size of 0 (ME1). |
| `content.audio.source` | leaf | `(file \| text)?` | `none` | text | As `content.video.source`. |
| `content.audio.playing` | leaf | `boolean` | `false` | bool | `no-anim`. As `content.video.playing`. |
| `content.audio.time` | leaf | `duration` | `0ms` | token duration; lvalue duration | `bind edge`, `range ≥ 0ms`, clamped to `0ms..duration` once the duration is known. `no-anim`. As `content.video.time`. |
| `content.audio.loop` | leaf | `boolean` | `false` | bool | `no-anim`. As `content.video.loop`. |
| `content.audio.muted` | leaf | `boolean` | `false` | bool | `no-anim`. |
| `content.audio.volume` | leaf | `number` | `1` | steps 0, 0.25, 0.5, 0.75, 1; token number | `range 0..1`. |
| `content.audio.rate` | leaf | `number` | `1` | steps 0.25, 0.5, 0.75, 1, 1.25, 1.5, 2, 4; token number | `no-anim`, `range 0.25..4`. |
| `content.audio.status` | readout | `MediaStatus` | `empty` | read | ME3. |
| `content.audio.duration` | readout | `duration?` | `none` | read | As `content.video.duration`. |

### Media kuralları

**ME1. Çözme ve input'lar.** Video ve audio'yu shell platform decoder'ıyla çözer ve çalar. Video kareleri core'dan hiç geçmez: core, shell'in `media` kaynağını gösteren bir `image` part üretir ([09-engine-publish-security](../09-engine-publish-security.md)). Status, konum, süre ve natural size shell'den gelen kayıtlı input'lardır ([07-runtime](../07-runtime.md)). `structure.package` içinde medya host'un kurallarıyla yüklenir ([08-document-editor](../08-document-editor.md) §10). Oynatmanın yerleşik kontrolü ve tuşu yoktur; kontrolleri tasarım bu leaf'lerle kurar.

**ME2. Kaynaklar.** Bir `https` URL'i, credential, cookie ve `Referer` olmadan, sadece `bindings.json` `media` origin'lerinden getirilir ([09-engine-publish-security](../09-engine-publish-security.md)); ya da bir `file`. Başka bir scheme ya da origin `error`'dır; literal olarak yazılmış `https` olmayan bir URL D2108'dir.

**ME3. Status ve oynatma.**
- Status şunlardan biridir:

  | Status | Anlamı |
  |---|---|
  | `empty` | Kaynak yok. |
  | `loading` | Kaynak getiriliyor ya da açılıyor. |
  | `ready` | Yüklendi, duraklatılmış. |
  | `playing` | Oynatılıyor. |
  | `ended` | `loop` olmadan sona ulaştı. |
  | `blocked` | Sesli oynatma bir gesture chain dışında reddedildi (ME4). |
  | `error` | Başarısız bir getirme ya da çözme, veya izin verilmeyen bir scheme ya da origin. |

- Oynatma `playing` true ve status `ended` değilken sürer. `loop` true ise sonda `0ms`'den yeniden başlar ve `ended` olmaz.
- Status `ended` iken `playing`'in false'tan true'ya dönmesi ya da bir seek (ME5) oynatmayı o konumdan, seek yoksa `0ms`'den yeniden başlatır.
- Kaynak değişince status ve konum baştan başlar.
- Thing effectively görünmezken medya çalmaya devam eder; unmount olunca kapanır.

**ME4. Ses ve gesture chain.** Sesli oynatma (`muted` false ve `volume` 0'ın üstünde) sadece bir gesture chain içinde başlayabilir ([09-engine-publish-security](../09-engine-publish-security.md)); dışında status `blocked` olur. `blocked` iken `playing` true kaldıkça core, bir sonraki activation task'ının commit'inde oynatmayı yeniden başlatmayı dener. Sessiz oynatma hiçbir zaman engellenmez.

**ME5. `time`.** Bind leaf'in üç yazımı [00-model](00-model.md) §9'dadır; burada:
- Set değilse konumu oynatma yönetir.
- Bir lvalue verilirse shell'in bildirdiği konum sync step'te lvalue'ya yazılır ([07-runtime](../07-runtime.md)); tasarımın lvalue'ya yazdığı her değer bir seek'tir.
- Başka bir ifade verilirse mount'ta ve değeri her değiştiğinde seek yapılır; arada oynatma konumu serbestçe ilerletir.

**ME6. Video boyası.** Kare, `fit` ve `alignment` ile image gibi yerleşir (IM3) ve content box'a kırpılır. İlk kare hazır olana kadar hiçbir şey boyanmaz. Kareler her zaman `smooth` örneklenir.

### Canvas

| path | class | type | default | options | notes |
|---|---|---|---|---|---|
| `content.canvas` | leaf | `list<Shape>` | `[]` | list of record | Custom drawing as data, such as charts and sparklines (CA1). |

**CA1. Canvas shape'leri.**
- Shape'ler liste sırasıyla, content box'ın sol üst köşesinden px olarak, thing'in içerik katmanında çizilir; her shape bir draw part olur.
- `rect`: `x`, `y`, `width`, `height`, `radius`. `ellipse`: aynı kutudaki elips. `line`: (`x`, `y`)'den (`x2`, `y2`)'ye, sadece stroke. `curve`: SVG path `data`'sı (VE2). `label`: sol üst köşesi (`x`, `y`)'de tek satırlık `label` text'i, `font`, `size` ve `weight` ile; kırılmaz, TX1–TX4'e uyar ve bidi base direction'ı thing'in effective direction'ıdır. `picture`: kutusuna gerilmiş `picture` image'ı (IM2).
- Shape'ler thing değildir: event, focus ve semantics almazlar; hit-test thing'in kutusunu kullanır.
- Canvas'ın fit boyutu shape'lerin sınırlarının ve (0, 0)'ın birleşimidir.

### Embedded content

| path | class | type | default | options | notes |
|---|---|---|---|---|---|
| `content.embedded` | group | — | — | text | shorthand `text?` → `source`. activators: `source`. External web content in a platform web view (EM1). |
| `content.embedded.source` | leaf | `text?` | `none` | text | `no-anim`. An `https` URL. A literal with another scheme is D2108; at runtime another scheme gives `error`. |
| `content.embedded.status` | readout | `LoadStatus` | `empty` | read | Reported by the shell. `empty` inside `structure.package`. |

**EM1. Embedded content.**
- Shell, thing'in boyanmış border box'ının viewport'taki sınır kutusunda, ancestor'ların clip'leriyle kesilmiş bir platform web view gösterir. View her core katmanının üstünde birleştirilir. Translate ve scale view'i taşır ve boyutlandırır; rotate, skew, perspective, opacity, blur, filter, blend ve mask ona uygulanmaz.
- Kutunun içindeki pointer input'u view'e gider; core orayı hit-test etmez ([06-behavior](../06-behavior.md)). Kutunun içindeki davranışlar engine'in convention'ları değil, platform web view'inindir.
- View içine bir press ya da Tab ile focus alır; Tab'da view, thing'in Tab sırasındaki yerinde tek bir duraktır. View focus'tayken thing'in `interaction.focus.focused`'u true'dur ve key event'leri tasarımda dispatch edilmez. View kendi durakları bitince Tab'ı sıradaki tasarım durağına bırakır ([06-behavior](../06-behavior.md)).
- Tasarım view'in içini okuyamaz ve script edemez; view'in kendi tarayıcı deposu vardır ([09-engine-publish-security](../09-engine-publish-security.md)).
- Thing effectively görünmezken view gizlenir; unmount olunca kapanır. `structure.package` içinde thing boş bir kutudur.

### Content alanları

Type'lar yukarıdadır (Type'lar); alanların aralıkları [00-model](00-model.md) §13'tedir. `TextRange`'in indeksleri grapheme indeksidir ve `end` dahil değildir. `TextMetrics`'in `width`, `height` ve `baseline`'ı px'tir.

**Run.** `RunStyle`'ın alanları `Run`'ın stil alanlarıdır (`font`'tan `decoration`'a), aynı seçenek ve anlamlarla.

| Alan | Yazılmazsa | Options | Anlamı |
|---|---|---|---|
| `start` | required | steps 0 to the grapheme count of the displayed text | İlk grapheme indeksi. |
| `end` | required | as `start` | Bitiş indeksi, dahil değil. |
| `kind` | `none` | enum bold, italic, code, link, strikethrough; the kinds `highlight` produces; the keys of `run-styles` | `run-styles[kind]`'i ve yerleşik stili seçer (TX6). |
| `link` | `none` | text | Bir hedef; run'ı bir link run yapar (TX12). |
| `font` | `none` | token font; assets font | |
| `weight` | `none` | token number | |
| `italic` | `none` | bool | |
| `size` | `none` | token length | |
| `tracking` | `none` | steps -2%, -1%, 0, 1%, 2%, 5%, 10%; token length | |
| `fill` | `none` | token Paint; record | Gradient text kutusuna yayılır (PA2). |
| `background` | `none` | token color | Her satırda run'ın glyph'lerinin arkasına boyanır. |
| `decoration` | `none` | enum underline, strikethrough, overline | Thing'in decoration rengi, stili ve kalınlığıyla çizilir (TX6). |

`none` olan bir stil alanı TX6'daki bir sonraki kaynağa düşer.

**Shape** (CA1)

| Alan | Yazılmazsa | Options | Anlamı |
|---|---|---|---|
| `kind` | required | enum rect, ellipse, line, curve, label, picture | |
| `x`, `y` | `0` | steps -8, 0, 4, 8, 16, 24, 32, 48, 64, 96, 128; token ±length | Sol üst köşe ya da bir `line`'ın başlangıcı; content box'ın sol üst köşesinden px. |
| `width`, `height` | `0` | steps 0, 4, 8, 16, 24, 32, 48, 64, 96, 128; token length | `rect`, `ellipse` ve `picture`'ın kutusu. |
| `x2`, `y2` | `0` | as `x`, `y` | Bir `line`'ın sonu. |
| `radius` | `0` | token length | Bir `rect`'in köşe yarıçapı. |
| `data` | `none` | text | Bir `curve`'ün SVG path data'sı (VE2). |
| `label` | `none` | text | Bir `label`'ın text'i. |
| `font` | `sans` | token font; assets font | |
| `size` | `14` | token length | |
| `weight` | `400` | token number | |
| `picture` | `none` | assets image | Bir `picture`'ın image'ı. |
| `fill` | fill yok; `label` için `#000000` | token Paint; record | |
| `stroke` | stroke yok | token Paint; record | |
| `stroke-width` | `1` | steps 0.5, 1, 1.5, 2, 3, 4; token length | |
| `opacity` | `1` | token number | |

---

## Evrensel davranışlar

Bu iki alanın getirdiği tek convention C18'dir: seçilebilir text ve link'ler ([03-interaction-input](03-interaction-input.md) kataloğu). `content.text.selection.enabled` ve `content.text.runs` satırları onu `conventions C18` ile taşır; davranışlarının kuralları TX12 ve TX13'te, dispatch'teki yerleri [06-behavior](../06-behavior.md)'dadır. Tasarımcı bu davranışları tasarlamaz, açmaz ve ayarlamaz; uygulama onlara handler satırlarıyla tepki verebilir ya da tetikleyen event'te `prevent` ile iptal edebilir.

- Appearance capability'leri, canvas ve vector convention getirmez.
- Video ve audio'nun yerleşik kontrolü ya da tuşu yoktur (ME1).
- `content.embedded`'in kutusundaki davranışlar platform web view'inindir (EM1).
- Bir text input'un text'indeki davranışlar C17'dir (TX14).

---

## Kontroller

Kodların tanımı [10-diagnostics](../10-diagnostics.md)'tedir. Bu alanlarda şu durumlarda raporlanırlar:

| Kod | 05–06 alanlarında |
|---|---|
| D1004 | Birden çok adayı olan çıplak bir ad: hem image hem vector kabul edilen bir yerde `arrow` gibi (`appearance.effect.mask`). |
| D1107 | Sadece asset kabul edilen bir yerde bilinmeyen bir asset (`content.vector.source`). |
| D2101 | Shorthand'i ve composite'i olmayan bir group'a herhangi bir değer (`appearance`, `appearance.fill`, `appearance.effect`, `content`, `content.text.stroke`, `content.vector.stroke`); bir group'a, alias'a ya da composite group'a record literal, örneğin `appearance.border: { width: 1, color: #D9D9D9 }` ya da `content.text: { value: "Hi", size: 14 }`; fix-it onu leaf satırlarına böler. |
| D2102 | Bilinmeyen bir path: `<leaf>.<field>` biçimi (`appearance.fill.gradient.offset`, `content.text.fill.color`), fiziksel bir kenar ya da köşe (`appearance.border.width.left`, `appearance.border.radius.top-left`; fix-it mantıksal olana). |
| D2104 | Bir readout'a satır (`content.text.metrics`, `appearance.overflow`); `content.text.link`'in ya da bir group'un `self.` ile okunması. |
| D2105 | Kanıtlanabilir biçimde etkisiz bir satır: kanıtlanabilir biçimde aktif olmayan `appearance.fill.image`, `content.text.stroke`, `content.text.decoration`, `content.image`, `content.vector`, `content.video`, `content.audio` ya da `content.embedded`'in configuration'ı; `appearance.fill.material` set iken `appearance.effect.backdrop-blur`; `source` set iken `content.vector.path`; literal `stretch` fit ile `appearance.fill.image`, `content.image` ya da `content.video`'nun `alignment`'ı; `input.type`'ı literal olan bir thing'de `content.text.value`, `max-lines`, `overflow`, `selection.enabled` ya da `selection.scope`, ve literal bir `line` input'ta `wrapping` (TX14). Değeri default'una eşit bir sabit olan satır hiçbir zaman D2105 değildir ([00-model](00-model.md) §6.2 madde 6). |
| D2106 | Path map key'i ya da `motion.transition.properties` girdisi olarak bir `no-anim` leaf, bir bind leaf ya da bir composite group. |
| D2108 | Bir satırın ya da alanın aralığı dışında bir sabit (negatif bir genişlik, radius, blur ya da size, 1..1000 dışında `weight`, 1'in altında `max-lines`, 0..1 dışında bir volume, 0.25..4 dışında bir rate, 0..1 dışında bir `Stop.at` ya da crop alanı, kind'ının aralığı dışında bir `Filter.amount`); `px only` bir satırda ya da `px` aralıklı bir engine record alanında (`Shadow`, `Run`, `RunStyle`, `Shape` mesafeleri) `%` kısmı; bir image, media ya da embedded kaynağında `https` olmayan literal bir URL; parse edilemeyen literal path data (`content.vector.path`, `Shape.data`). |
| D2406 | Satırın type'ına atanamayan bir değer: `appearance.effect.shadow`'a tek bir `Shadow` (fix-it `[ … ]`), bir composite group'a yanlış type'ta bir değer, ya da bilinmeyen bir üye (`content.text.wrapping: none`). |
| D2407 | Required bir alanı eksik bir `Gradient`, `Stop`, `Shadow`, `Filter`, `Run` ya da `Shape` record literal'i. |
| D6003 | `sans`, `mono` ya da `emoji` adlı bir package font klasörü (TX1). |
| R7004 | `px only` bir satırda `%` kısmı olan bir runtime değeri; satır başarısız olur. |

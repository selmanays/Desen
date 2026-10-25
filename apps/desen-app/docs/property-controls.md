---
type: generated
status: current
scope: desen-app
---

# Property giriş biçimleri

Bu katalog şemadaki değerleri giriş türlerine ayırır; hiçbir property kaldırılmaz. Dilde tanımlı bir girişin bugün App arayüzünde tamamlandığı anlamına gelmez. Uygulanan kontroller [UI kapsamında](version-1.md), runtime sınırı [engine kapsamında](../.desen/sdk/docs/engine-scope.md) anlatılır. Giriş kontrolü de sıradan Thing ve template tasarımıdır.

<!-- tools/gen-property-controls.py tarafından şemadan üretilir. Elle düzenlemeyin. -->

## Kullanım kuralları

- **Boolean:** `true` / `false` seçilir. Açık/kapalı etiketi kullanılabilir; yazılan değer değişmez.
- **Sonlu seçenek:** type’ın üyeleri dropdown’dan seçilir; örneğin `horizontal` / `vertical`.
- **Sayı/birim:** değer ve gerekiyorsa birim yazılır (`24`, `24px`, `50%`, `200ms`, `45deg`). Şemadaki geçici `steps` listeleri normatif default veya bugün sunulan bir ölçek değildir. Token uygunluğu dilin type kuralıdır; bugünkü token desteği engine kapsamına tabidir.
- **Renk:** renk kodu veya uygun token girilir. `Paint` ayrıca gradient kabul ettiği için karma alandır.
- **Metin:** mevcut metin girişi korunur; dropdown serbest metnin yerini almaz.
- **Karma:** sabit üyeler seçilebilir, literal kısmı uygun girişte yazılır. Örneğin genişlik `fill` / `fit` veya bir length; `focusable` `true` / `false` / `auto` olabilir.
- **Ham input:** list, map, record, referans ve ifade gibi bu turda tek kontrolle tamamlanamayan biçimler mevcut input’ta kalır. Karma alanların bileşik dalları da korunur.
- **Temizle:** property satırını kaldırır; tasarıma `none` yazmaz. Seçim açılması tasarıma bir değer atamaz.
- Seçenekler Thing bağlamında checker'dan gelir. Screen root'unda `geometry.size`, `.width` ve `.height` için `fill` sunulmaz ve elle yazılırsa reddedilir; child ve template kullanımında korunur.
- Bütün alanlarda mevcut ifade yazımı korunur. Bu belge ilişkili property’leri otomatik doldurmaz; geçerliliği gerçek checker belirler. Sınıflandırma, her alanın bugünkü engine’de uygulanmış olduğunu söylemez ([engine kapsamı](../.desen/sdk/docs/engine-scope.md)).

Kaynak: [şema modeli](../.desen/sdk/docs/language/schema/00-model.md) §3.1, §15.2–§15.3 ve [engine type’ları](../.desen/sdk/docs/language/05-expressions-types-functions.md) §4. Üretici `gen_schema.py` ile aynı satırları ve etiketleri okur. Group kısaltmaları ve composite satırlar da ayrı property olarak sayılır; alternatif başlıklar sayılmaz.

Template instance’larının parameter alanları tasarımın kendi tanımından gelir; sabit ontology path’i değildir. Aynı giriş ayrımı, her parameter’ın bildirilen type’ına göre uygulanır.

## Özet

| Biçim | Satır sayısı |
|---|---:|
| Boolean | 55 |
| Sonlu seçenek | 66 |
| Sayı/birim | 108 |
| Renk | 5 |
| Metin | 18 |
| Karma | 33 |
| Ham input | 53 |
| **Toplam değer property’si** | **338** |

## Parent ve child sırasıyla bütün değer property’leri

### `identity`

| Property | Type / kısa yazım | Biçim | Seçim veya literal giriş | Ham input’ta kalan dal |
|---|---|---|---|---|
| `identity.id` | `text?` | Metin | giriş: `text` | — |
| `identity.role` | `symbol?` | Ham input | bağlama bağlı: `symbols` | `symbol` |
| `identity.tags` | `list<symbol>` | Ham input | bağlama bağlı: `symbols` | `list<symbol>` |
| `identity.metadata` | `map<any>` | Ham input | — | `map<any>` |

### `existence`

| Property | Type / kısa yazım | Biçim | Seçim veya literal giriş | Ham input’ta kalan dal |
|---|---|---|---|---|
| `existence.visible` | `boolean` | Boolean | `true`, `false` | — |
| `existence.enabled` | `boolean` | Boolean | `true`, `false` | — |
| `existence.mounted` | `boolean` | Boolean | `true`, `false` | — |
| `existence.opacity` | `number` | Sayı/birim | giriş: `number`; uygun token | — |

### `geometry`

| Property | Type / kısa yazım | Biçim | Seçim veya literal giriş | Ham input’ta kalan dal |
|---|---|---|---|---|
| `geometry.position` | `relative \| absolute \| fixed \| sticky` | Sonlu seçenek | `relative`, `absolute`, `fixed`, `sticky` | — |
| `geometry.position.x` | `length` | Sayı/birim | giriş: `length`; uygun token | — |
| `geometry.position.y` | `length` | Sayı/birim | giriş: `length`; uygun token | — |
| `geometry.position.z` | `number` | Sayı/birim | giriş: `number`; uygun token; şemadaki adımlar | — |
| `geometry.position.sticky.edges` | `list<Edge>` | Ham input | — | `list<Edge>` |
| `geometry.position.sticky.offset` | `length` | Sayı/birim | giriş: `length`; uygun token | — |
| `geometry.position.anchor.to` | `(thing \| Point)?` | Ham input | bağlama bağlı: `things` | `thing`; `{ x: number, y: number }` |
| `geometry.position.anchor.placement` | `Placement` | Sonlu seçenek | `top`, `top-start`, `top-end`, `top-left`, `top-right`, `bottom`, `bottom-start`, `bottom-end`, `bottom-left`, `bottom-right`, `left`, `left-top`, `left-bottom`, `right`, `right-top`, `right-bottom`, `start`, `start-top`, `start-bottom`, `end`, `end-top`, `end-bottom`, `center` | — |
| `geometry.position.anchor.offset` | `length` | Sayı/birim | giriş: `length`; uygun token | — |
| `geometry.position.anchor.cross-offset` | `length` | Sayı/birim | giriş: `length`; uygun token | — |
| `geometry.position.anchor.flip` | `boolean` | Boolean | `true`, `false` | — |
| `geometry.position.anchor.shift` | `boolean` | Boolean | `true`, `false` | — |
| `geometry.position.anchor.match-width` | `boolean` | Boolean | `true`, `false` | — |
| `geometry.position.anchor.match-height` | `boolean` | Boolean | `true`, `false` | — |
| `geometry.position.alignment` | `Align?` | Sonlu seçenek | `top-start`, `top`, `top-end`, `top-left`, `top-right`, `start`, `center`, `end`, `left`, `right`, `bottom-start`, `bottom`, `bottom-end`, `bottom-left`, `bottom-right` | — |
| `geometry.size` | `length \| fill \| fit` | Karma | `fill`, `fit`; giriş: `length`; uygun token | — |
| `geometry.size.width` | `length \| fill \| fit` | Karma | `fill`, `fit`; giriş: `length`; uygun token | — |
| `geometry.size.height` | `length \| fill \| fit` | Karma | `fill`, `fit`; giriş: `length`; uygun token | — |
| `geometry.size.min` | `length?` | Sayı/birim | giriş: `length`; uygun token | — |
| `geometry.size.min.width` | `length?` | Sayı/birim | giriş: `length`; uygun token | — |
| `geometry.size.min.height` | `length?` | Sayı/birim | giriş: `length`; uygun token | — |
| `geometry.size.max` | `length?` | Sayı/birim | giriş: `length`; uygun token | — |
| `geometry.size.max.width` | `length?` | Sayı/birim | giriş: `length`; uygun token | — |
| `geometry.size.max.height` | `length?` | Sayı/birim | giriş: `length`; uygun token | — |
| `geometry.size.aspect-ratio` | `number?` | Sayı/birim | giriş: `number`; uygun token; şemadaki adımlar | — |
| `geometry.transform.translate.x` | `length` | Sayı/birim | giriş: `length`; uygun token; şemadaki adımlar | — |
| `geometry.transform.translate.y` | `length` | Sayı/birim | giriş: `length`; uygun token; şemadaki adımlar | — |
| `geometry.transform.rotate` | `angle` | Sayı/birim | giriş: `angle`; uygun token; şemadaki adımlar | — |
| `geometry.transform.rotate.x` | `angle` | Sayı/birim | giriş: `angle`; uygun token; şemadaki adımlar | — |
| `geometry.transform.rotate.y` | `angle` | Sayı/birim | giriş: `angle`; uygun token; şemadaki adımlar | — |
| `geometry.transform.rotate.z` | `angle` | Sayı/birim | giriş: `angle`; uygun token; şemadaki adımlar | — |
| `geometry.transform.scale` | `number` | Sayı/birim | giriş: `number`; uygun token; şemadaki adımlar | — |
| `geometry.transform.scale.x` | `number` | Sayı/birim | giriş: `number`; uygun token; şemadaki adımlar | — |
| `geometry.transform.scale.y` | `number` | Sayı/birim | giriş: `number`; uygun token; şemadaki adımlar | — |
| `geometry.transform.skew.x` | `angle` | Sayı/birim | giriş: `angle`; uygun token; şemadaki adımlar | — |
| `geometry.transform.skew.y` | `angle` | Sayı/birim | giriş: `angle`; uygun token; şemadaki adımlar | — |
| `geometry.transform.origin` | `length` | Sayı/birim | giriş: `length`; uygun token; şemadaki adımlar | — |
| `geometry.transform.origin.x` | `length` | Sayı/birim | giriş: `length`; uygun token; şemadaki adımlar | — |
| `geometry.transform.origin.y` | `length` | Sayı/birim | giriş: `length`; uygun token; şemadaki adımlar | — |
| `geometry.transform.perspective` | `length?` | Sayı/birim | giriş: `length`; uygun token; şemadaki adımlar | — |

### `layout`

| Property | Type / kısa yazım | Biçim | Seçim veya literal giriş | Ham input’ta kalan dal |
|---|---|---|---|---|
| `layout.flow` | `horizontal \| vertical \| wrap \| grid \| overlay \| free` | Sonlu seçenek | `horizontal`, `vertical`, `wrap`, `grid`, `overlay`, `free` | — |
| `layout.flow.wrap.line-gap` | `length?` | Sayı/birim | giriş: `length`; uygun token | — |
| `layout.flow.wrap.line-alignment` | `start \| center \| end` | Sonlu seçenek | `start`, `center`, `end` | — |
| `layout.flow.grid.columns` | `number \| list<Track>` | Karma | giriş: `number`; uygun token; şemadaki adımlar | `list<Track>` |
| `layout.flow.grid.rows` | `number \| list<Track>` | Karma | giriş: `number`; uygun token; şemadaki adımlar | `list<Track>` |
| `layout.flow.grid.row-gap` | `length?` | Sayı/birim | giriş: `length`; uygun token | — |
| `layout.direction` | `(ltr \| rtl)?` | Sonlu seçenek | `ltr`, `rtl` | — |
| `layout.distribution.gap` | `length` | Sayı/birim | giriş: `length`; uygun token | — |
| `layout.distribution.padding` | `length` | Sayı/birim | giriş: `length`; uygun token | — |
| `layout.distribution.padding.horizontal` | `length` | Sayı/birim | giriş: `length`; uygun token | — |
| `layout.distribution.padding.vertical` | `length` | Sayı/birim | giriş: `length`; uygun token | — |
| `layout.distribution.padding.top` | `length` | Sayı/birim | giriş: `length`; uygun token | — |
| `layout.distribution.padding.end` | `length` | Sayı/birim | giriş: `length`; uygun token | — |
| `layout.distribution.padding.bottom` | `length` | Sayı/birim | giriş: `length`; uygun token | — |
| `layout.distribution.padding.start` | `length` | Sayı/birim | giriş: `length`; uygun token | — |
| `layout.distribution.alignment` | `start \| center \| end \| stretch \| baseline` | Sonlu seçenek | `start`, `center`, `end`, `stretch`, `baseline` | — |
| `layout.distribution.justification` | `start \| center \| end` | Sonlu seçenek | `start`, `center`, `end` | — |
| `layout.distribution.distribution` | `packed \| space-between \| space-around \| space-evenly` | Sonlu seçenek | `packed`, `space-between`, `space-around`, `space-evenly` | — |
| `layout.child.grow` | `number` | Sayı/birim | giriş: `number`; uygun token; şemadaki adımlar | — |
| `layout.child.shrink` | `number` | Sayı/birim | giriş: `number`; uygun token; şemadaki adımlar | — |
| `layout.child.basis` | `length?` | Sayı/birim | giriş: `length`; uygun token | — |
| `layout.child.span.columns` | `number` | Sayı/birim | giriş: `number`; uygun token; şemadaki adımlar | — |
| `layout.child.span.rows` | `number` | Sayı/birim | giriş: `number`; uygun token; şemadaki adımlar | — |
| `layout.child.order` | `number` | Sayı/birim | giriş: `number`; uygun token; şemadaki adımlar | — |

### `appearance`

| Property | Type / kısa yazım | Biçim | Seçim veya literal giriş | Ham input’ta kalan dal |
|---|---|---|---|---|
| `appearance.fill.color` | `color?` | Renk | giriş: `color`; uygun token | — |
| `appearance.fill.gradient` | `Gradient?` | Ham input | uygun token | `{ kind: linear \| radial \| angular, stops: list<Stop>, angle: angle?, center: { x: length, y: length }?, radius: length?, offset: number? }` |
| `appearance.fill.image` | `(image \| file \| text)?` | Karma | giriş: `text`; bağlama bağlı: `assets` | `image`; `file` |
| `appearance.fill.image.source` | `(image \| file \| text)?` | Karma | giriş: `text`; bağlama bağlı: `assets` | `image`; `file` |
| `appearance.fill.image.fit` | `cover \| contain \| stretch \| tile` | Sonlu seçenek | `cover`, `contain`, `stretch`, `tile` | — |
| `appearance.fill.image.alignment` | `Align` | Sonlu seçenek | `top-start`, `top`, `top-end`, `top-left`, `top-right`, `start`, `center`, `end`, `left`, `right`, `bottom-start`, `bottom`, `bottom-end`, `bottom-left`, `bottom-right` | — |
| `appearance.fill.material` | `(thin \| regular \| thick)?` | Sonlu seçenek | `thin`, `regular`, `thick` | — |
| `appearance.border` | `record (width, color, style)` | Ham input | — | `record (width, color, style)` |
| `appearance.border.width` | `length` | Sayı/birim | giriş: `length`; uygun token | — |
| `appearance.border.width.horizontal` | `length` | Sayı/birim | giriş: `length`; uygun token | — |
| `appearance.border.width.vertical` | `length` | Sayı/birim | giriş: `length`; uygun token | — |
| `appearance.border.width.top` | `length` | Sayı/birim | giriş: `length`; uygun token | — |
| `appearance.border.width.end` | `length` | Sayı/birim | giriş: `length`; uygun token | — |
| `appearance.border.width.bottom` | `length` | Sayı/birim | giriş: `length`; uygun token | — |
| `appearance.border.width.start` | `length` | Sayı/birim | giriş: `length`; uygun token | — |
| `appearance.border.color` | `Paint` | Karma | giriş: `color`; uygun token | `{ kind: linear \| radial \| angular, stops: list<Stop>, angle: angle?, center: { x: length, y: length }?, radius: length?, offset: number? }` |
| `appearance.border.style` | `solid \| dashed \| dotted` | Sonlu seçenek | `solid`, `dashed`, `dotted` | — |
| `appearance.border.alignment` | `inside \| center \| outside` | Sonlu seçenek | `inside`, `center`, `outside` | — |
| `appearance.border.radius` | `length` | Sayı/birim | giriş: `length`; uygun token | — |
| `appearance.border.radius.top` | `length` | Sayı/birim | giriş: `length`; uygun token | — |
| `appearance.border.radius.end` | `length` | Sayı/birim | giriş: `length`; uygun token | — |
| `appearance.border.radius.bottom` | `length` | Sayı/birim | giriş: `length`; uygun token | — |
| `appearance.border.radius.start` | `length` | Sayı/birim | giriş: `length`; uygun token | — |
| `appearance.border.radius.top-start` | `length` | Sayı/birim | giriş: `length`; uygun token | — |
| `appearance.border.radius.top-end` | `length` | Sayı/birim | giriş: `length`; uygun token | — |
| `appearance.border.radius.bottom-end` | `length` | Sayı/birim | giriş: `length`; uygun token | — |
| `appearance.border.radius.bottom-start` | `length` | Sayı/birim | giriş: `length`; uygun token | — |
| `appearance.effect.shadow` | `list<Shadow>` | Ham input | uygun token | `list<Shadow>` |
| `appearance.effect.blur` | `length` | Sayı/birim | giriş: `length`; uygun token | — |
| `appearance.effect.backdrop-blur` | `length` | Sayı/birim | giriş: `length`; uygun token | — |
| `appearance.effect.blend` | `Blend` | Sonlu seçenek | `normal`, `multiply`, `screen`, `overlay`, `darken`, `lighten`, `color-dodge`, `color-burn`, `hard-light`, `soft-light`, `difference`, `exclusion`, `hue`, `saturation`, `hue-saturation`, `luminosity` | — |
| `appearance.effect.filter` | `list<Filter>` | Ham input | — | `list<Filter>` |
| `appearance.effect.mask` | `(vector \| image \| Gradient)?` | Ham input | uygun token; bağlama bağlı: `assets` | `vector`; `image`; `{ kind: linear \| radial \| angular, stops: list<Stop>, angle: angle?, center: { x: length, y: length }?, radius: length?, offset: number? }` |
| `appearance.clipping` | `boolean` | Boolean | `true`, `false` | — |

### `content`

| Property | Type / kısa yazım | Biçim | Seçim veya literal giriş | Ham input’ta kalan dal |
|---|---|---|---|---|
| `content.text` | `record (font, weight, size, line-height, tracking)` | Ham input | — | `record (font, weight, size, line-height, tracking)` |
| `content.text.value` | `text` | Metin | giriş: `text` | — |
| `content.text.runs` | `list<Run>` | Ham input | — | `list<Run>` |
| `content.text.run-styles` | `map<RunStyle>` | Ham input | — | `map<RunStyle>` |
| `content.text.font` | `font` | Ham input | uygun token; bağlama bağlı: `assets` | `font` |
| `content.text.weight` | `number` | Sayı/birim | giriş: `number`; uygun token | — |
| `content.text.italic` | `boolean` | Boolean | `true`, `false` | — |
| `content.text.size` | `length` | Sayı/birim | giriş: `length`; uygun token | — |
| `content.text.line-height` | `number?` | Sayı/birim | giriş: `number`; uygun token | — |
| `content.text.tracking` | `length` | Sayı/birim | giriş: `length`; uygun token; şemadaki adımlar | — |
| `content.text.alignment` | `start \| center \| end \| left \| right \| justify` | Sonlu seçenek | `start`, `center`, `end`, `left`, `right`, `justify` | — |
| `content.text.vertical-alignment` | `top \| center \| bottom` | Sonlu seçenek | `top`, `center`, `bottom` | — |
| `content.text.fill` | `Paint` | Karma | giriş: `color`; uygun token | `{ kind: linear \| radial \| angular, stops: list<Stop>, angle: angle?, center: { x: length, y: length }?, radius: length?, offset: number? }` |
| `content.text.stroke.width` | `length` | Sayı/birim | giriş: `length`; uygun token | — |
| `content.text.stroke.color` | `Paint` | Karma | giriş: `color`; uygun token | `{ kind: linear \| radial \| angular, stops: list<Stop>, angle: angle?, center: { x: length, y: length }?, radius: length?, offset: number? }` |
| `content.text.decoration` | `(underline \| strikethrough \| overline)?` | Sonlu seçenek | `underline`, `strikethrough`, `overline` | — |
| `content.text.decoration.line` | `(underline \| strikethrough \| overline)?` | Sonlu seçenek | `underline`, `strikethrough`, `overline` | — |
| `content.text.decoration.color` | `color?` | Renk | giriş: `color`; uygun token | — |
| `content.text.decoration.style` | `solid \| dashed \| dotted \| wavy` | Sonlu seçenek | `solid`, `dashed`, `dotted`, `wavy` | — |
| `content.text.decoration.thickness` | `length?` | Sayı/birim | giriş: `length`; uygun token | — |
| `content.text.wrapping` | `words \| characters \| off` | Sonlu seçenek | `words`, `characters`, `off` | — |
| `content.text.max-lines` | `number?` | Sayı/birim | giriş: `number`; uygun token; şemadaki adımlar | — |
| `content.text.overflow` | `visible \| clip \| ellipsis \| middle-ellipsis` | Sonlu seçenek | `visible`, `clip`, `ellipsis`, `middle-ellipsis` | — |
| `content.text.selection` | `boolean` | Boolean | `true`, `false` | — |
| `content.text.selection.enabled` | `boolean` | Boolean | `true`, `false` | — |
| `content.text.selection.color` | `color` | Renk | giriş: `color`; uygun token | — |
| `content.text.selection.scope` | `boolean` | Boolean | `true`, `false` | — |
| `content.image` | `(image \| file \| text)?` | Karma | giriş: `text`; bağlama bağlı: `assets` | `image`; `file` |
| `content.image.source` | `(image \| file \| text)?` | Karma | giriş: `text`; bağlama bağlı: `assets` | `image`; `file` |
| `content.image.fit` | `cover \| contain \| stretch \| natural` | Sonlu seçenek | `cover`, `contain`, `stretch`, `natural` | — |
| `content.image.alignment` | `Align` | Sonlu seçenek | `top-start`, `top`, `top-end`, `top-left`, `top-right`, `start`, `center`, `end`, `left`, `right`, `bottom-start`, `bottom`, `bottom-end`, `bottom-left`, `bottom-right` | — |
| `content.image.crop` | `Rect?` | Ham input | — | `{ x: number, y: number, width: number, height: number }` |
| `content.image.sampling` | `smooth \| pixelated` | Sonlu seçenek | `smooth`, `pixelated` | — |
| `content.vector` | `vector?` | Ham input | bağlama bağlı: `assets` | `vector` |
| `content.vector.source` | `vector?` | Ham input | bağlama bağlı: `assets` | `vector` |
| `content.vector.path` | `text?` | Metin | giriş: `text` | — |
| `content.vector.fill` | `Paint?` | Karma | giriş: `color`; uygun token | `{ kind: linear \| radial \| angular, stops: list<Stop>, angle: angle?, center: { x: length, y: length }?, radius: length?, offset: number? }` |
| `content.vector.stroke.color` | `Paint?` | Karma | giriş: `color`; uygun token | `{ kind: linear \| radial \| angular, stops: list<Stop>, angle: angle?, center: { x: length, y: length }?, radius: length?, offset: number? }` |
| `content.vector.stroke.width` | `length?` | Sayı/birim | giriş: `length`; uygun token | — |
| `content.vector.stroke.cap` | `butt \| round \| square` | Sonlu seçenek | `butt`, `round`, `square` | — |
| `content.vector.stroke.join` | `miter \| round \| bevel` | Sonlu seçenek | `miter`, `round`, `bevel` | — |
| `content.vector.stroke.dash` | `list<length>` | Ham input | — | `list<length>` |
| `content.vector.boolean` | `(union \| subtract \| intersect \| exclude)?` | Sonlu seçenek | `union`, `subtract`, `intersect`, `exclude` | — |
| `content.vector.winding` | `nonzero \| evenodd` | Sonlu seçenek | `nonzero`, `evenodd` | — |
| `content.video` | `(file \| text)?` | Karma | giriş: `text` | `file` |
| `content.video.source` | `(file \| text)?` | Karma | giriş: `text` | `file` |
| `content.video.playing` | `boolean` | Boolean | `true`, `false` | — |
| `content.video.time` | `duration` | Sayı/birim | giriş: `duration`; uygun token | — |
| `content.video.loop` | `boolean` | Boolean | `true`, `false` | — |
| `content.video.muted` | `boolean` | Boolean | `true`, `false` | — |
| `content.video.volume` | `number` | Sayı/birim | giriş: `number`; uygun token; şemadaki adımlar | — |
| `content.video.rate` | `number` | Sayı/birim | giriş: `number`; uygun token; şemadaki adımlar | — |
| `content.video.fit` | `cover \| contain \| stretch \| natural` | Sonlu seçenek | `cover`, `contain`, `stretch`, `natural` | — |
| `content.video.alignment` | `Align` | Sonlu seçenek | `top-start`, `top`, `top-end`, `top-left`, `top-right`, `start`, `center`, `end`, `left`, `right`, `bottom-start`, `bottom`, `bottom-end`, `bottom-left`, `bottom-right` | — |
| `content.audio` | `(file \| text)?` | Karma | giriş: `text` | `file` |
| `content.audio.source` | `(file \| text)?` | Karma | giriş: `text` | `file` |
| `content.audio.playing` | `boolean` | Boolean | `true`, `false` | — |
| `content.audio.time` | `duration` | Sayı/birim | giriş: `duration`; uygun token | — |
| `content.audio.loop` | `boolean` | Boolean | `true`, `false` | — |
| `content.audio.muted` | `boolean` | Boolean | `true`, `false` | — |
| `content.audio.volume` | `number` | Sayı/birim | giriş: `number`; uygun token; şemadaki adımlar | — |
| `content.audio.rate` | `number` | Sayı/birim | giriş: `number`; uygun token; şemadaki adımlar | — |
| `content.canvas` | `list<Shape>` | Ham input | — | `list<Shape>` |
| `content.embedded` | `text?` | Metin | giriş: `text` | — |
| `content.embedded.source` | `text?` | Metin | giriş: `text` | — |

### `interaction`

| Property | Type / kısa yazım | Biçim | Seçim veya literal giriş | Ham input’ta kalan dal |
|---|---|---|---|---|
| `interaction.pointer.passthrough` | `boolean` | Boolean | `true`, `false` | — |
| `interaction.focus.focusable` | `boolean \| auto` | Karma | `true`, `false`, `auto` | — |
| `interaction.focus.autofocus` | `boolean` | Boolean | `true`, `false` | — |
| `interaction.focus.focus-order` | `number` | Sayı/birim | giriş: `number`; uygun token; şemadaki adımlar | — |
| `interaction.focus.focus-scope.trap` | `boolean` | Boolean | `true`, `false` | — |
| `interaction.focus.focus-scope.navigation` | `(horizontal-arrows \| vertical-arrows \| arrows \| grid)?` | Sonlu seçenek | `horizontal-arrows`, `vertical-arrows`, `arrows`, `grid` | — |
| `interaction.focus.focus-scope.wrap` | `boolean` | Boolean | `true`, `false` | — |
| `interaction.focus.focus-scope.typeahead` | `boolean` | Boolean | `true`, `false` | — |
| `interaction.focus.focus-scope.entry` | `first \| last \| selected \| last-focused` | Sonlu seçenek | `first`, `last`, `selected`, `last-focused` | — |
| `interaction.focus.focus-scope.restore` | `thing \| previous \| skip` | Karma | `previous`, `skip`; bağlama bağlı: `things` | `thing` |
| `interaction.focus.focused` | `boolean` | Boolean | `true`, `false` | — |
| `interaction.cursor` | `Cursor` | Sonlu seçenek | `auto`, `default`, `pointer`, `i-beam`, `vertical-i-beam`, `crosshair`, `move`, `grab`, `grabbing`, `not-allowed`, `wait`, `progress`, `help`, `context-menu`, `copy`, `alias`, `zoom-in`, `zoom-out`, `resize-horizontal`, `resize-vertical`, `resize-diagonal-down`, `resize-diagonal-up`, `resize-column`, `resize-row`, `rotate`, `hidden`, `custom` | — |
| `interaction.cursor.custom.image` | `vector?` | Ham input | — | `vector` |
| `interaction.cursor.custom.hotspot` | `Point` | Ham input | — | `{ x: number, y: number }` |

### `manipulation`

| Property | Type / kısa yazım | Biçim | Seçim veya literal giriş | Ham input’ta kalan dal |
|---|---|---|---|---|
| `manipulation.draggable` | `(move \| copy \| link)?` | Sonlu seçenek | `move`, `copy`, `link` | — |
| `manipulation.draggable.effect` | `(move \| copy \| link)?` | Sonlu seçenek | `move`, `copy`, `link` | — |
| `manipulation.draggable.preview` | `snapshot \| hidden` | Sonlu seçenek | `snapshot`, `hidden` | — |
| `manipulation.droppable` | `list<DropKind>` | Ham input | — | `list<DropKind>` |
| `manipulation.droppable.accepts` | `list<DropKind>` | Ham input | — | `list<DropKind>` |
| `manipulation.movable` | `(horizontal \| vertical \| both)?` | Sonlu seçenek | `horizontal`, `vertical`, `both` | — |
| `manipulation.movable.axis` | `(horizontal \| vertical \| both)?` | Sonlu seçenek | `horizontal`, `vertical`, `both` | — |
| `manipulation.movable.bounds` | `thing?` | Ham input | bağlama bağlı: `things` | `thing` |
| `manipulation.resizable` | `(horizontal \| vertical \| both)?` | Sonlu seçenek | `horizontal`, `vertical`, `both` | — |
| `manipulation.resizable.axis` | `(horizontal \| vertical \| both)?` | Sonlu seçenek | `horizontal`, `vertical`, `both` | — |
| `manipulation.resizable.hit-size` | `number?` | Sayı/birim | giriş: `number`; uygun token; şemadaki adımlar | — |
| `manipulation.resizable.lock-aspect-ratio` | `boolean` | Boolean | `true`, `false` | — |
| `manipulation.rotatable` | `boolean` | Boolean | `true`, `false` | — |
| `manipulation.rotatable.enabled` | `boolean` | Boolean | `true`, `false` | — |
| `manipulation.rotatable.hit-size` | `number?` | Sayı/birim | giriş: `number`; uygun token; şemadaki adımlar | — |
| `manipulation.rotatable.hit-offset` | `number` | Sayı/birim | giriş: `number`; uygun token; şemadaki adımlar | — |
| `manipulation.rotatable.step` | `angle?` | Sayı/birim | giriş: `angle`; uygun token; şemadaki adımlar | — |
| `manipulation.selectable` | `boolean` | Boolean | `true`, `false` | — |
| `manipulation.selection.mode` | `(single \| multiple)?` | Sonlu seçenek | `single`, `multiple` | — |
| `manipulation.selection.value` | `text?` | Metin | giriş: `text`; bağlama bağlı: `ids` | — |
| `manipulation.selection.values` | `list<text>` | Ham input | bağlama bağlı: `ids` | `list<text>` |
| `manipulation.selection.required` | `boolean` | Boolean | `true`, `false` | — |
| `manipulation.selection.follows-focus` | `boolean` | Boolean | `true`, `false` | — |
| `manipulation.payload` | `any` | Ham input | — | `any` |
| `manipulation.editable` | `boolean` | Boolean | `true`, `false` | — |
| `manipulation.reorderable` | `(within \| across)?` | Sonlu seçenek | `within`, `across` | — |
| `manipulation.reorderable.scope` | `(within \| across)?` | Sonlu seçenek | `within`, `across` | — |
| `manipulation.reorderable.group` | `text?` | Metin | giriş: `text` | — |

### `scroll`

| Property | Type / kısa yazım | Biçim | Seçim veya literal giriş | Ham input’ta kalan dal |
|---|---|---|---|---|
| `scroll.scrollable` | `boolean` | Boolean | `true`, `false` | — |
| `scroll.axis` | `horizontal \| vertical \| both` | Sonlu seçenek | `horizontal`, `vertical`, `both` | — |
| `scroll.offset` | `Point` | Ham input | — | `{ x: number, y: number }` |
| `scroll.overscroll.chain` | `boolean` | Boolean | `true`, `false` | — |
| `scroll.snap` | `(proximity \| mandatory)?` | Sonlu seçenek | `proximity`, `mandatory` | — |
| `scroll.snap.mode` | `(proximity \| mandatory)?` | Sonlu seçenek | `proximity`, `mandatory` | — |
| `scroll.snap.align` | `(start \| center \| end)?` | Sonlu seçenek | `start`, `center`, `end` | — |
| `scroll.snap.stop` | `boolean` | Boolean | `true`, `false` | — |
| `scroll.scrollbar` | `auto \| visible \| hidden` | Sonlu seçenek | `auto`, `visible`, `hidden` | — |
| `scroll.scrollbar.visibility` | `auto \| visible \| hidden` | Sonlu seçenek | `auto`, `visible`, `hidden` | — |
| `scroll.scrollbar.color` | `color` | Renk | giriş: `color`; uygun token | — |
| `scroll.scrollbar.thickness` | `length` | Sayı/birim | giriş: `length`; uygun token | — |
| `scroll.zoom.value` | `number` | Sayı/birim | giriş: `number`; uygun token; şemadaki adımlar | — |
| `scroll.zoom.min` | `number` | Sayı/birim | giriş: `number`; uygun token; şemadaki adımlar | — |
| `scroll.zoom.max` | `number` | Sayı/birim | giriş: `number`; uygun token; şemadaki adımlar | — |
| `scroll.zoom.origin` | `pointer \| center` | Sonlu seçenek | `pointer`, `center` | — |
| `scroll.pan.bounds` | `content \| unbounded` | Sonlu seçenek | `content`, `unbounded` | — |
| `scroll.pan.drag` | `list<primary \| middle \| space>` | Ham input | — | `list<primary \| middle \| space>` |
| `scroll.virtualization` | `boolean` | Boolean | `true`, `false` | — |

### `input`

| Property | Type / kısa yazım | Biçim | Seçim veya literal giriş | Ham input’ta kalan dal |
|---|---|---|---|---|
| `input.value` | `text` | Metin | giriş: `text` | — |
| `input.type` | `(line \| multiline)?` | Sonlu seçenek | `line`, `multiline` | — |
| `input.placeholder` | `text` | Metin | giriş: `text` | — |
| `input.placeholder-fill` | `Paint?` | Karma | giriş: `color`; uygun token | `{ kind: linear \| radial \| angular, stops: list<Stop>, angle: angle?, center: { x: length, y: length }?, radius: length?, offset: number? }` |
| `input.editable` | `boolean` | Boolean | `true`, `false` | — |
| `input.readonly` | `boolean` | Boolean | `true`, `false` | — |
| `input.required` | `boolean` | Boolean | `true`, `false` | — |
| `input.validation.error` | `text?` | Metin | giriş: `text` | — |
| `input.formatting.mask` | `text?` | Metin | giriş: `text` | — |
| `input.formatting.case` | `(upper \| lower)?` | Sonlu seçenek | `upper`, `lower` | — |
| `input.formatting.max-length` | `number?` | Sayı/birim | giriş: `number`; uygun token; şemadaki adımlar | — |
| `input.selection` | `TextRange` | Ham input | — | `{ start: number, end: number }` |
| `input.caret.color` | `color?` | Renk | giriş: `color`; uygun token | — |
| `input.caret.width` | `length` | Sayı/birim | giriş: `length`; uygun token | — |
| `input.keyboard-type` | `default \| numeric \| decimal \| phone \| email \| url \| search` | Sonlu seçenek | `default`, `numeric`, `decimal`, `phone`, `email`, `url`, `search` | — |
| `input.autocomplete` | `(name \| given-name \| family-name \| email \| username \| current-password \| new-password \| one-time-code \| tel \| organization \| street-address \| postal-code \| city \| country \| url \| birthday)?` | Sonlu seçenek | `name`, `given-name`, `family-name`, `email`, `username`, `current-password`, `new-password`, `one-time-code`, `tel`, `organization`, `street-address`, `postal-code`, `city`, `country`, `url`, `birthday` | — |
| `input.secure-entry` | `boolean` | Boolean | `true`, `false` | — |

### `state`

| Property | Type / kısa yazım | Biçim | Seçim veya literal giriş | Ham input’ta kalan dal |
|---|---|---|---|---|
| `state.mode` | `map<symbol>` | Ham input | bağlama bağlı: `modes` | `map<symbol>` |

### `data`

| Property | Type / kısa yazım | Biçim | Seçim veya literal giriş | Ham input’ta kalan dal |
|---|---|---|---|---|
| `data.pagination.source` | `source<list<any>>?` | Ham input | bağlama bağlı: `refs` | `source<list<any>>` |
| `data.pagination.threshold` | `length` | Sayı/birim | giriş: `length`; uygun token | — |
| `data.pagination.edge` | `start \| end` | Sonlu seçenek | `start`, `end` | — |

### `navigation`

| Property | Type / kısa yazım | Biçim | Seçim veya literal giriş | Ham input’ta kalan dal |
|---|---|---|---|---|
| `navigation.route` | `text?` | Metin | giriş: `text` | — |
| `navigation.transition` | `push \| fade \| instant` | Sonlu seçenek | `push`, `fade`, `instant` | — |
| `navigation.transition.push.from` | `end \| bottom` | Sonlu seçenek | `end`, `bottom` | — |
| `navigation.transition.duration` | `duration` | Sayı/birim | giriş: `duration`; uygun token; şemadaki adımlar | — |
| `navigation.transition.easing` | `Easing` | Karma | `linear`, `ease`, `ease-in`, `ease-out`, `ease-in-out`, `step-start`, `step-end`, `spring`; uygun token | `{ x1: number, y1: number, x2: number, y2: number }` |

### `motion`

| Property | Type / kısa yazım | Biçim | Seçim veya literal giriş | Ham input’ta kalan dal |
|---|---|---|---|---|
| `motion.transition` | `record (duration, delay, easing)` | Ham input | — | `record (duration, delay, easing)` |
| `motion.transition.properties` | `list<path> \| all` | Karma | `all` | `list<path>` |
| `motion.transition.duration` | `duration` | Sayı/birim | giriş: `duration`; uygun token | — |
| `motion.transition.delay` | `duration` | Sayı/birim | giriş: `duration`; uygun token | — |
| `motion.transition.easing` | `Easing` | Karma | `linear`, `ease`, `ease-in`, `ease-out`, `ease-in-out`, `step-start`, `step-end`, `spring`; uygun token | `{ x1: number, y1: number, x2: number, y2: number }` |
| `motion.transition.enter.from` | `PathMap` | Ham input | — | `PathMap` |
| `motion.transition.enter.duration` | `duration?` | Sayı/birim | giriş: `duration`; uygun token | — |
| `motion.transition.enter.delay` | `duration?` | Sayı/birim | giriş: `duration`; uygun token | — |
| `motion.transition.enter.easing` | `Easing?` | Karma | `linear`, `ease`, `ease-in`, `ease-out`, `ease-in-out`, `step-start`, `step-end`, `spring`; uygun token | `{ x1: number, y1: number, x2: number, y2: number }` |
| `motion.transition.exit.to` | `PathMap \| reverse` | Karma | `reverse` | `PathMap` |
| `motion.transition.exit.duration` | `duration?` | Sayı/birim | giriş: `duration`; uygun token | — |
| `motion.transition.exit.delay` | `duration?` | Sayı/birim | giriş: `duration`; uygun token | — |
| `motion.transition.exit.easing` | `Easing?` | Karma | `linear`, `ease`, `ease-in`, `ease-out`, `ease-in-out`, `step-start`, `step-end`, `spring`; uygun token | `{ x1: number, y1: number, x2: number, y2: number }` |
| `motion.animation.from` | `PathMap` | Ham input | — | `PathMap` |
| `motion.animation.to` | `PathMap` | Ham input | — | `PathMap` |
| `motion.animation.duration` | `duration` | Sayı/birim | giriş: `duration`; uygun token | — |
| `motion.animation.delay` | `duration` | Sayı/birim | giriş: `duration`; uygun token | — |
| `motion.animation.easing` | `Easing` | Karma | `linear`, `ease`, `ease-in`, `ease-out`, `ease-in-out`, `step-start`, `step-end`, `spring`; uygun token | `{ x1: number, y1: number, x2: number, y2: number }` |
| `motion.animation.repeat` | `number \| infinite` | Karma | `infinite`; giriş: `number`; uygun token; şemadaki adımlar | — |
| `motion.animation.alternate` | `boolean` | Boolean | `true`, `false` | — |
| `motion.animation.play` | `boolean` | Boolean | `true`, `false` | — |
| `motion.keyframes` | `list<Keyframe>` | Ham input | — | `list<Keyframe>` |
| `motion.spring` | `number` | Sayı/birim | giriş: `number`; uygun token; şemadaki adımlar | — |
| `motion.spring.bounce` | `number` | Sayı/birim | giriş: `number`; uygun token; şemadaki adımlar | — |
| `motion.timeline` | `clock \| progress` | Sonlu seçenek | `clock`, `progress` | — |
| `motion.timeline.progress.value` | `number` | Sayı/birim | giriş: `number`; uygun token; şemadaki adımlar | — |

### `accessibility`

| Property | Type / kısa yazım | Biçim | Seçim veya literal giriş | Ham input’ta kalan dal |
|---|---|---|---|---|
| `accessibility.role` | `Role?` | Sonlu seçenek | `button`, `link`, `checkbox`, `radio`, `switch`, `slider`, `spinbutton`, `textbox`, `searchbox`, `combobox`, `listbox`, `option`, `item-list`, `listitem`, `menu`, `menubar`, `menuitem`, `menuitemcheckbox`, `menuitemradio`, `tablist`, `tab`, `tabpanel`, `toolbar`, `tooltip`, `dialog`, `alertdialog`, `alert`, `status`, `log`, `timer`, `marquee`, `progressbar`, `meter`, `separator`, `heading`, `paragraph`, `img`, `figure`, `table`, `row`, `rowgroup`, `cell`, `columnheader`, `rowheader`, `grid`, `gridcell`, `tree`, `treeitem`, `treegrid`, `group`, `radiogroup`, `region`, `navigation`, `main`, `banner`, `contentinfo`, `complementary`, `form`, `search`, `article`, `document`, `feed`, `note`, `math`, `code`, `application`, `scrollbar` | — |
| `accessibility.label` | `text?` | Metin | giriş: `text` | — |
| `accessibility.description` | `text?` | Metin | giriş: `text` | — |
| `accessibility.value.now` | `number?` | Sayı/birim | giriş: `number`; uygun token; şemadaki adımlar | — |
| `accessibility.value.min` | `number?` | Sayı/birim | giriş: `number`; uygun token; şemadaki adımlar | — |
| `accessibility.value.max` | `number?` | Sayı/birim | giriş: `number`; uygun token; şemadaki adımlar | — |
| `accessibility.value.text` | `text?` | Metin | giriş: `text` | — |
| `accessibility.state.selected` | `boolean?` | Boolean | `true`, `false` | — |
| `accessibility.state.checked` | `(boolean \| mixed)?` | Karma | `true`, `false`, `mixed` | — |
| `accessibility.state.pressed` | `(boolean \| mixed)?` | Karma | `true`, `false`, `mixed` | — |
| `accessibility.state.expanded` | `boolean?` | Boolean | `true`, `false` | — |
| `accessibility.state.disabled` | `boolean?` | Boolean | `true`, `false` | — |
| `accessibility.state.busy` | `boolean` | Boolean | `true`, `false` | — |
| `accessibility.state.readonly` | `boolean?` | Boolean | `true`, `false` | — |
| `accessibility.state.required` | `boolean?` | Boolean | `true`, `false` | — |
| `accessibility.state.invalid` | `boolean?` | Boolean | `true`, `false` | — |
| `accessibility.state.current` | `boolean` | Boolean | `true`, `false` | — |
| `accessibility.state.has-popup` | `HasPopup?` | Sonlu seçenek | `menu`, `listbox`, `tree`, `grid`, `dialog` | — |
| `accessibility.live-region` | `off \| polite \| assertive` | Sonlu seçenek | `off`, `polite`, `assertive` | — |
| `accessibility.live-region.politeness` | `(off \| polite \| assertive)?` | Sonlu seçenek | `off`, `polite`, `assertive` | — |
| `accessibility.live-region.atomic` | `boolean` | Boolean | `true`, `false` | — |
| `accessibility.actions.custom` | `list<{ name: text, label: text }>` | Ham input | — | `list<{ name: text, label: text }>` |
| `accessibility.reading-order` | `number` | Sayı/birim | giriş: `number`; uygun token; şemadaki adımlar | — |
| `accessibility.semantics.hidden` | `boolean` | Boolean | `true`, `false` | — |
| `accessibility.semantics.merge` | `boolean` | Boolean | `true`, `false` | — |
| `accessibility.semantics.modal` | `boolean` | Boolean | `true`, `false` | — |
| `accessibility.semantics.level` | `number?` | Sayı/birim | giriş: `number`; uygun token; şemadaki adımlar | — |
| `accessibility.semantics.position` | `number?` | Sayı/birim | giriş: `number`; uygun token; şemadaki adımlar | — |
| `accessibility.semantics.set-size` | `number?` | Sayı/birim | giriş: `number`; uygun token; şemadaki adımlar | — |
| `accessibility.semantics.orientation` | `(horizontal \| vertical)?` | Sonlu seçenek | `horizontal`, `vertical` | — |
| `accessibility.semantics.shortcut` | `text?` | Metin | giriş: `text` | — |
| `accessibility.semantics.language` | `symbol?` | Ham input | bağlama bağlı: `locales` | `symbol` |
| `accessibility.relations.controls` | `thing?` | Ham input | bağlama bağlı: `things` | `thing` |
| `accessibility.relations.labelled-by` | `thing?` | Ham input | bağlama bağlı: `things` | `thing` |
| `accessibility.relations.described-by` | `thing?` | Ham input | bağlama bağlı: `things` | `thing` |
| `accessibility.relations.owns` | `list<thing>` | Ham input | bağlama bağlı: `things` | `list<thing>` |

### `system`

| Property | Type / kısa yazım | Biçim | Seçim veya literal giriş | Ham input’ta kalan dal |
|---|---|---|---|---|
| `system.window.title` | `text?` | Metin | giriş: `text` | — |

### `structure`

| Property | Type / kısa yazım | Biçim | Seçim veya literal giriş | Ham input’ta kalan dal |
|---|---|---|---|---|
| `structure.slot` | `symbol?` | Ham input | bağlama bağlı: `symbols` | `symbol` |
| `structure.slot.placeholder` | `symbol?` | Ham input | bağlama bağlı: `symbols` | `symbol` |
| `structure.slot.fill` | `symbol?` | Ham input | bağlama bağlı: `slots` | `symbol` |
| `structure.screen` | `boolean` | Boolean | `true`, `false` | — |
| `structure.template` | `boolean` | Boolean | `true`, `false`; bağlama bağlı: `templates` | — |
| `structure.example` | `map<any> \| list<desen::Example>` | Ham input | bağlama bağlı: `things` | `map<any>`; `list<desen::Example>` |
| `structure.instance` | `symbol?` | Ham input | bağlama bağlı: `templates` | `symbol` |
| `structure.spread` | `map<any>` | Ham input | — | `map<any>` |
| `structure.package` | `(Package \| text)?` | Karma | giriş: `text` | `Package` |
| `structure.package.source` | `(Package \| text)?` | Karma | giriş: `text` | `Package` |
| `structure.package.entry` | `text?` | Metin | giriş: `text` | — |
| `structure.package.parameters` | `map<any>` | Ham input | — | `map<any>` |
| `structure.package.environment` | `Environment` | Ham input | — | `Environment` |
| `structure.package.modes` | `map<symbol>` | Ham input | bağlama bağlı: `modes` | `map<symbol>` |
| `structure.package.data` | `map<any>` | Ham input | bağlama bağlı: `refs` | `map<any>` |
| `structure.package.statuses` | `map<symbol>` | Ham input | bağlama bağlı: `refs` | `map<symbol>` |
| `structure.package.system` | `allow \| deny` | Sonlu seçenek | `allow`, `deny` | — |

## Bu turda ham input gerektiren alanların ayrı listesi

Aşağıdaki alanlar tamamen veya bir dalıyla list/record/map, referans ya da bileşik yapı ister. Seçilebilir veya literal dalları yukarıdaki tabloda ayrıca gösterilir; hiçbir dal kaldırılmaz.

### `identity`

- `identity.role`: `symbol`.
- `identity.tags`: `list<symbol>`.
- `identity.metadata`: `map<any>`.

### `geometry`

- `geometry.position.sticky.edges`: `list<Edge>`.
- `geometry.position.anchor.to`: `thing`; `{ x: number, y: number }`.

### `layout`

- `layout.flow.grid.columns`: `list<Track>`.
- `layout.flow.grid.rows`: `list<Track>`.

### `appearance`

- `appearance.fill.gradient`: `{ kind: linear | radial | angular, stops: list<Stop>, angle: angle?, center: { x: length, y: length }?, radius: length?, offset: number? }`.
- `appearance.fill.image`: `image`; `file`.
- `appearance.fill.image.source`: `image`; `file`.
- `appearance.border`: `record (width, color, style)`.
- `appearance.border.color`: `{ kind: linear | radial | angular, stops: list<Stop>, angle: angle?, center: { x: length, y: length }?, radius: length?, offset: number? }`.
- `appearance.effect.shadow`: `list<Shadow>`.
- `appearance.effect.filter`: `list<Filter>`.
- `appearance.effect.mask`: `vector`; `image`; `{ kind: linear | radial | angular, stops: list<Stop>, angle: angle?, center: { x: length, y: length }?, radius: length?, offset: number? }`.

### `content`

- `content.text`: `record (font, weight, size, line-height, tracking)`.
- `content.text.runs`: `list<Run>`.
- `content.text.run-styles`: `map<RunStyle>`.
- `content.text.font`: `font`.
- `content.text.fill`: `{ kind: linear | radial | angular, stops: list<Stop>, angle: angle?, center: { x: length, y: length }?, radius: length?, offset: number? }`.
- `content.text.stroke.color`: `{ kind: linear | radial | angular, stops: list<Stop>, angle: angle?, center: { x: length, y: length }?, radius: length?, offset: number? }`.
- `content.image`: `image`; `file`.
- `content.image.source`: `image`; `file`.
- `content.image.crop`: `{ x: number, y: number, width: number, height: number }`.
- `content.vector`: `vector`.
- `content.vector.source`: `vector`.
- `content.vector.fill`: `{ kind: linear | radial | angular, stops: list<Stop>, angle: angle?, center: { x: length, y: length }?, radius: length?, offset: number? }`.
- `content.vector.stroke.color`: `{ kind: linear | radial | angular, stops: list<Stop>, angle: angle?, center: { x: length, y: length }?, radius: length?, offset: number? }`.
- `content.vector.stroke.dash`: `list<length>`.
- `content.video`: `file`.
- `content.video.source`: `file`.
- `content.audio`: `file`.
- `content.audio.source`: `file`.
- `content.canvas`: `list<Shape>`.

### `interaction`

- `interaction.focus.focus-scope.restore`: `thing`.
- `interaction.cursor.custom.image`: `vector`.
- `interaction.cursor.custom.hotspot`: `{ x: number, y: number }`.

### `manipulation`

- `manipulation.droppable`: `list<DropKind>`.
- `manipulation.droppable.accepts`: `list<DropKind>`.
- `manipulation.movable.bounds`: `thing`.
- `manipulation.selection.values`: `list<text>`.
- `manipulation.payload`: `any`.

### `scroll`

- `scroll.offset`: `{ x: number, y: number }`.
- `scroll.pan.drag`: `list<primary | middle | space>`.

### `input`

- `input.placeholder-fill`: `{ kind: linear | radial | angular, stops: list<Stop>, angle: angle?, center: { x: length, y: length }?, radius: length?, offset: number? }`.
- `input.selection`: `{ start: number, end: number }`.

### `state`

- `state.mode`: `map<symbol>`.

### `data`

- `data.pagination.source`: `source<list<any>>`.

### `navigation`

- `navigation.transition.easing`: `{ x1: number, y1: number, x2: number, y2: number }`.

### `motion`

- `motion.transition`: `record (duration, delay, easing)`.
- `motion.transition.properties`: `list<path>`.
- `motion.transition.easing`: `{ x1: number, y1: number, x2: number, y2: number }`.
- `motion.transition.enter.from`: `PathMap`.
- `motion.transition.enter.easing`: `{ x1: number, y1: number, x2: number, y2: number }`.
- `motion.transition.exit.to`: `PathMap`.
- `motion.transition.exit.easing`: `{ x1: number, y1: number, x2: number, y2: number }`.
- `motion.animation.from`: `PathMap`.
- `motion.animation.to`: `PathMap`.
- `motion.animation.easing`: `{ x1: number, y1: number, x2: number, y2: number }`.
- `motion.keyframes`: `list<Keyframe>`.

### `accessibility`

- `accessibility.actions.custom`: `list<{ name: text, label: text }>`.
- `accessibility.semantics.language`: `symbol`.
- `accessibility.relations.controls`: `thing`.
- `accessibility.relations.labelled-by`: `thing`.
- `accessibility.relations.described-by`: `thing`.
- `accessibility.relations.owns`: `list<thing>`.

### `structure`

- `structure.slot`: `symbol`.
- `structure.slot.placeholder`: `symbol`.
- `structure.slot.fill`: `symbol`.
- `structure.example`: `map<any>`; `list<desen::Example>`.
- `structure.instance`: `symbol`.
- `structure.spread`: `map<any>`.
- `structure.package`: `Package`.
- `structure.package.source`: `Package`.
- `structure.package.parameters`: `map<any>`.
- `structure.package.environment`: `Environment`.
- `structure.package.modes`: `map<symbol>`.
- `structure.package.data`: `map<any>`.
- `structure.package.statuses`: `map<symbol>`.

## Davranış ve bildirim satırları

Bunlar basit değer property’lerinden ayrıdır. Olaylar action veya action listesi, bildirimler ad/type/değer satırları, `structure.each` ise repeat yapısı kurar. Bu turda mevcut girişleri korunur; boolean/enum diye sınıflandırılmaz.

### Olay/handler (60)

- `content.text.link`.
- `interaction.pointer.click`.
- `interaction.pointer.double-click`.
- `interaction.pointer.hover`.
- `interaction.pointer.press`.
- `interaction.pointer.release`.
- `interaction.pointer.move`.
- `interaction.pointer.wheel`.
- `interaction.pointer.context`.
- `interaction.gesture.tap`.
- `interaction.gesture.long-press`.
- `interaction.gesture.swipe`.
- `interaction.gesture.pinch`.
- `interaction.gesture.rotate`.
- `interaction.keyboard.key`.
- `interaction.keyboard.shortcut`.
- `interaction.keyboard.composition`.
- `manipulation.draggable.start`.
- `manipulation.draggable.end`.
- `manipulation.droppable.drop`.
- `manipulation.movable.start`.
- `manipulation.movable.move`.
- `manipulation.movable.end`.
- `manipulation.resizable.start`.
- `manipulation.resizable.resize`.
- `manipulation.resizable.end`.
- `manipulation.rotatable.start`.
- `manipulation.rotatable.rotate`.
- `manipulation.rotatable.end`.
- `manipulation.reorderable.reorder`.
- `manipulation.clipboard.copy`.
- `manipulation.clipboard.cut`.
- `manipulation.clipboard.paste`.
- `input.commit`.
- `logic.when`.
- `events.on`.
- `events.listen`.
- `events.capture`.
- `network.response`.
- `network.stream`.
- `navigation.back`.
- `accessibility.actions.activate`.
- `accessibility.actions.focus`.
- `accessibility.actions.increment`.
- `accessibility.actions.decrement`.
- `accessibility.actions.dismiss`.
- `accessibility.actions.scroll-forward`.
- `accessibility.actions.scroll-backward`.
- `accessibility.actions.scroll-into-view`.
- `accessibility.actions.invoke`.
- `lifecycle.create`.
- `lifecycle.mount`.
- `lifecycle.appear`.
- `lifecycle.disappear`.
- `lifecycle.update`.
- `lifecycle.layout`.
- `lifecycle.suspend`.
- `lifecycle.destroy`.
- `structure.package.invoked`.
- `structure.package.requested`.

### Bildirim (7)

- `state.local`.
- `state.derived`.
- `state.persistence`.
- `state.history`.
- `events.custom`.
- `data.binding`.
- `structure.parameters`.

### Repeat (1)

- `structure.each`.

## Property olmayan ontology satırları

Bu satırlar kaldırılmadı; yukarıdaki değer girişlerine dahil değiller. Readout’lar ölçülen değerlerdir, function/request satırları çağrı hedefleridir; değer tutmayan group ve alternative satırları hiyerarşiyi gösterir. Bütün satırlar [şemanın domain dosyalarında](../.desen/sdk/docs/language/schema/00-model.md#1-dosyalar-ve-satır-biçimi) kalır.

| Şema class’ı | Satır sayısı |
|---|---:|
| `alternative` | 42 |
| `construct` | 72 |
| `function` | 103 |
| `group` | 85 |
| `readout` | 80 |
| `request` | 18 |
| `value` | 6 |

Kapsam hesabı: **338** değer property’si + **68** davranış/bildirim satırı + **406** diğer satır = **812** ontology satırı.

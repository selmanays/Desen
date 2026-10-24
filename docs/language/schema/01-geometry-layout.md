---
type: specification
status: current
scope: core
---

# data.schema: identity, existence, geometry, layout

Bu belge property’lerin yetkili dil tanımıdır; arayüz kontrolü ve engine şeması buradan beslenir. Tablodaki bir yeteneğin tanımlı olması, bugünkü runtime’da tamamlandığını göstermez.

Bu dosya ontology'nin 01 IDENTITY, 02 EXISTENCE, 03 GEOMETRY ve 04 LAYOUT alanlarının bütün `data.schema` satırlarını ve bu satırlara ait kuralları verir: kimlik, var olma ve görünürlük, konum ve anchor, boyut, transform, coordinate space'ler, flow'lar ve box model. Entry kaydı, class'lar, `none` kuralı, default'lar, shorthand ve coverage, activation, bind leaf'ler, readout'lar, path map'ler ve value range'ler [00-model](00-model.md)'dedir; burada tekrarlanmaz, sadece bu alanlardaki sonuçlar yazılır.

## Okuma

- Her ontology kategorisi bir tablodur. Satırlar ontology sırasıyla yazılır; bu sıra satırların `order`'ı ve dolayısıyla canonical property sırasıdır ([00-model](00-model.md)). Bütün satırların `since` değeri `"1.0"`'dır.
- Bu alanlarda bind leaf, static leaf, handler ve declaration yoktur: her satırın `bind`'ı `no`, `static`'i `false`'tur.
- Tablolardaki büyük harfli type adları `desen::` namespace'indedir; kaynakta `desen::Align` diye yazılır. `Point`, `Size`, `Rect`, `Space`, `SpaceRef`, `Track` ve `desen::Flex` [05-expressions-types-functions](../05-expressions-types-functions.md)'da tanımlıdır. `Edge`, `Align` ve `Placement` bu dosyada tanımlıdır (Position type'ları).
- Bu alanların hiçbir capability'si evrensel bir etkileşim convention'ı getirmez ([06-behavior](../06-behavior.md) §9). Effectively disabled ya da effectively görünmez bir thing'de diğer capability'lerin convention'ları çalışmaz (Kural E1, E2); convention listeleri [03-interaction-input](03-interaction-input.md)'tadır.
- Notes etiketleri [00-model](00-model.md) §1'de, options biçimleri [00-model](00-model.md) §15'tedir. Satırlar adlandırılmış bir ölçeğe bağlı değildir: `token length` ve `token ±length` type'ı uyan her token'ı sunar ([00-model](00-model.md) §15.4). Token'ı olmayan bir package'a sunulacak default değerler açık bir sorudur ([00-model](00-model.md) §15.4); satırlardaki literal `steps …` listeleri (`geometry.position.z`, `layout.child.order` gibi) bu yüzden geçici yer tutuculardır, normatif değer değildir.
- Bu alanlarda composite group yoktur: bir group'a ya da alias'a verilen record literal D2101'dir.

---

## 01 IDENTITY

| path | class | type | default | options | notes |
|---|---|---|---|---|---|
| `identity` | group | — | — | — | Domain: what the thing is called and how it is found. No shorthand. |
| `identity.id` | leaf | `text?` | `none` | text | `no-anim`. The runtime identity: the key of `@{…}`, of selection items and of relation targets. Rule I1. |
| `identity.name` | construct | — | — | name | syntax: `thing <name>`; read: `text`. The static name. Rule I2. |
| `identity.role` | leaf | `symbol?` | `none` | symbols `identity.role` | `no-anim`. A free design role such as `toolbar` or `card`. No runtime effect. Rule I3. |
| `identity.tags` | leaf | `list<symbol>` | `[]` | list of symbols `identity.tags` | `no-anim`. Free labels for the editor's filters. No runtime effect. Rule I3. |
| `identity.metadata` | leaf | `map<any>` | `{}` | map; known key `label` (text) | `no-anim`. Free data for tools. No runtime effect. Rule I3. |

### Kurallar

**I1. `identity.id`.**
- `@{e}` bu değere göre bulur. Değer tekil olmak zorunda değildir; aday sırası ve eşitlikteki R7001 [05-expressions-types-functions](../05-expressions-types-functions.md)'dadır. Görünmez thing'ler adaydır; unmount olmuş ve exit oynayan thing'ler aday değildir.
- Bir selection scope'un item'ının değeri item'ın `identity.id`'sidir; id'si `none` olan item seçilemez ([03-interaction-input](03-interaction-input.md)).
- `accessibility.relations` hedefleri, relation'ı yazan thing'den `@{}` gibi çözülür ([05-motion-responsive-system-structure](05-motion-responsive-system-structure.md)).
- `none`: `@{}` thing'i bulamaz.

**I2. `identity.name`.**
- Construct'tır: `thing <name>` satırının adıdır ve bir property satırı yoktur (bir satır D2104). `self.identity.name` bu adı `text` olarak okur.
- Sibling'ler arasında tekildir; aynı ada sahip iki sibling D1008'dir. Adın `@name` çözümü [05-expressions-types-functions](../05-expressions-types-functions.md)'da, node identity'deki yeri [08-document-editor](../08-document-editor.md)'dadır.
- Görünen katman etiketi ad değil, `identity.metadata`'nın `label` anahtarıdır.

**I3. `role`, `tags`, `metadata`.**
- `identity.role` serbest bir tasarım rolüdür. Editor onu layer ikonları ve gruplama için kullanır. Semantics tree, focus, cursor, hiçbir built-in davranış ve hiçbir kontrol onu okumaz; assistive technology'nin gördüğü sadece `accessibility.role`'dür.
- `identity.tags` editor filtreleri içindir ve `hero in self.identity.tags` ile okunabilir. Başka etkisi yoktur.
- `identity.metadata` araçlar için serbest data'dır. `label` anahtarı, değeri `text` olan editor katman etiketidir.
- Editor'ün bu alanları nasıl gösterdiği (layer ikonları, gruplama, filtreler, katman etiketi) Desen App arayüzü olgunlaşana kadar geçici UX'tir ([08-document-editor](../08-document-editor.md)); runtime anlamları bu kurallardaki gibidir.

---

## 02 EXISTENCE

| path | class | type | default | options | notes |
|---|---|---|---|---|---|
| `existence` | group | — | — | — | Domain: whether the thing exists, shows and takes part. No shorthand. |
| `existence.visible` | leaf | `boolean` | `true` | bool | `eff`, `no-anim`. Effective value: false when this thing or any ancestor resolves to false. Rule E1. |
| `existence.enabled` | leaf | `boolean` | `true` | bool | `eff`, `no-anim`. Effective value: the AND over this thing and all its ancestors. Rule E2. |
| `existence.mounted` | leaf | `boolean` | `true` | bool | `no-anim`. Evaluated before the thing exists, in a restricted scope. Rule E3. |
| `existence.opacity` | leaf | `number` | `1` | token number | `range 0..1`, clamped. Rule E4. |
| `existence.conditional` | construct | — | — | — | syntax: an expression-valued `existence.mounted` or `existence.visible`. Rule E5. |

### Kurallar

**E1. `existence.visible`.** Effectively görünmez bir thing:
- boyanmaz, hit-test edilmez ve layout'ta yer kaplamaz: parent'ının flow'unda değildir, yanına gap konmaz, hiçbir `fit` boyutuna katılmaz. Layout görmediği için layout readout'ları son değerlerini bildirir ([00-model](00-model.md));
- focus alamaz; focus'taysa focus ondan ayrılır ([06-behavior](../06-behavior.md));
- semantics tree'de yoktur; `hovered` ve `pressed` false okunur;
- animasyonları çalışmaz ([05-motion-responsive-system-structure](05-motion-responsive-system-structure.md));
- mounted kalır: state'leri, data source'ları, timer'ları, subscription'ları ve `logic.when` trigger'ları sürer; input'tan gelmeyen event'lerin (custom, lifecycle ve handle event'leri) handler'ları çalışır; `@name` ve `@{}` onu bulur.

Görünmez olurken aktif bir exit motion'ı varsa hemen inert olur ama layout yerini korur ve exit bitene kadar boyanır; görünür olunca enter motion'ı oynar ([05-motion-responsive-system-structure](05-motion-responsive-system-structure.md)). `show` ve `hide` bu leaf'in visibility override'ını yazar; değeri bir ifade olan hedefte D3201'dir ([06-behavior](../06-behavior.md)).

**E2. `existence.enabled`.** Effectively disabled bir thing:
- hit-test edilir ve arkasındakini kapatır; hit target olduğunda kendi `interaction.cursor`'u gösterilir;
- activation event'lerini almaz; passive input event'leri en yakın enabled ancestor'ına yönlenir; input ve custom event handler'ları çalışmaz, lifecycle, handle ve `logic.when` handler'ları çalışır. Tek istisna: disabled olduğu için oturumu biten bir input kendi `input.commit` key'lerini yine çalıştırır ([06-behavior](../06-behavior.md) §4.11 madde 7). Kurallar [06-behavior](../06-behavior.md)'dadır;
- focus alamaz, seçilemez, sürüklenemez, taşınamaz, boyutlanamaz, döndürülemez, sıralanamaz, düzenlenemez ve drop hedefi olamaz; focus'taysa focus ondan ayrılır. `hovered`, `pressed`, `focused`, `focus-within`, `dragging` ve `drag-over` false okunur; `manipulation.selected` seçimi yansıtmaya devam eder;
- `accessibility.state.disabled` açıkça yazılmadıkça semantics tree'ye disabled olarak gider.

**E3. `existence.mounted`.**
- `false` iken thing instantiate edilmez: state'i, data source'u, timer'ı ve subscription'ı yoktur. `false`'a dönmesi thing'i unmount eder ve state'ini atar; yeniden `true` olması yeni bir thing yaratır. Exit motion donmuş bir ghost üzerinde oynar ([05-motion-responsive-system-structure](05-motion-responsive-system-structure.md)). Mount ve unmount sırası [07-runtime](../07-runtime.md)'dadır.
- **Scope.** Scope'u her property değerininki gibidir ([05-expressions-types-functions](../05-expressions-types-functions.md) §6.1): thing'in kendi ve ancestor'larının `structure.each` alias'ları (`$item`, `$index` ya da `as` ile verilen adlar), ancestor'larının declaration'ları (satırın ait olduğu template'in parameter'ları dahil; template root'ta kendi parameter'ları, argument'lar bağlandıktan sonra), `var()`, ve `@name`, `@{…}` ya da `parent` üzerinden readout'lar. Değer thing var olmadan değerlendirildiği için sadece kendi declaration'larını, `self`'i ya da kendisine veya bir descendant'ına çözülen bir `@name`'i okumak D3004'tür.
- Bir screen root'ta yazılması D3012'dir; screen root, destination stack'te olduğu sürece mounted'dır. Template root'ta yazılabilir ve instance sitesinde değerlendirilir.
- Değerlendirme başarısız olursa yapı olduğu gibi kalır: mounted thing mounted, unmounted thing unmounted kalır ([07-runtime](../07-runtime.md)).
- Bir `@name` referansının `thing` mi `thing?` mi olduğu bu satırlara bağlıdır ([05-expressions-types-functions](../05-expressions-types-functions.md)).

**E4. `existence.opacity`.** 0..1'e clamp edilir ve thing'e subtree'siyle birlikte tek bir layer olarak uygulanır. 0'da thing boyanmaz; ama layout yerini korur, hit-test edilir, event alır, focus alabilir ve semantics tree'de kalır. Fixed descendant'lar ona tabi değildir (Kural G2).

**E5. `existence.conditional`.** Kendi sözdizimi yoktur: yapısal koşul expression değerli bir `existence.mounted`, görsel koşul expression değerli bir `existence.visible` satırıdır. `structure.recursion` bunlardan ilkini kullanır ([05-motion-responsive-system-structure](05-motion-responsive-system-structure.md)).

---

## 03 GEOMETRY

### Position

| path | class | type | default | options | notes |
|---|---|---|---|---|---|
| `geometry` | group | — | — | — | Domain: where the thing is, how big, how transformed. No shorthand. |
| `geometry.position` | mode-group | `relative \| absolute \| fixed \| sticky` | `relative` | enum relative, absolute, fixed, sticky | `no-anim`. alternatives: `relative`, `absolute`, `fixed`, `sticky`; ordinary children: `x`, `y`, `z`, `anchor`, `alignment`. Reads the chosen symbol. Rule G1. |
| `geometry.position.x` | leaf | `length` | `0` | token ±length | `frame`. Physical, from the left; never mirrors. `%` of the containing box width. Reads the resolved value; the laid-out position is `geometry.space.bounds`. Rule G3. |
| `geometry.position.y` | leaf | `length` | `0` | token ±length | `frame`. Measured downward from the top. `%` of the containing box height. Rule G3. |
| `geometry.position.z` | leaf | `number` | `0` | steps -1, 0, 1, 2, 10, 100; token number | Stacking among siblings. Rule G4. |
| `geometry.position.relative` | alternative | — | — | — | In the parent's flow. No configuration. |
| `geometry.position.absolute` | alternative | — | — | — | Out of flow, in the parent's bounds. No configuration. |
| `geometry.position.fixed` | alternative | — | — | — | Out of flow, in the viewport, in the overlay stack. No configuration. Rule G2. |
| `geometry.position.sticky` | alternative | — | — | — | In flow, held inside the nearest scroller. Rule G9. |
| `geometry.position.sticky.edges` | leaf | `list<Edge>` | `[top]` | list of enum of Edge | The edges of the scroller's visible area it sticks to. |
| `geometry.position.sticky.offset` | leaf | `length` | `0` | token length | `px only`. The distance from those edges. |
| `geometry.position.sticky.stuck` | readout | `boolean` | `false` | read | `layout`. True while sticking displaces the thing from its flow position. |
| `geometry.position.anchor` | group | — | — | — | activators: `to`. No shorthand. Rule G6. |
| `geometry.position.anchor.to` | leaf | `(thing \| Point)?` | `none` | things; record (a `Point`) | `no-anim`. A thing (its settled border box), or a `Point` in the containing box's space for `absolute` and in viewport space for `fixed`. |
| `geometry.position.anchor.placement` | leaf | `Placement` | `bottom-start` | enum of Placement | Side of the anchor and aligned edge. Rule G7. |
| `geometry.position.anchor.offset` | leaf | `length` | `0` | token ±length | `px only`. Main-axis gap away from the anchor; a negative value overlaps. |
| `geometry.position.anchor.cross-offset` | leaf | `length` | `0` | token ±length | `px only`. Cross-axis shift after alignment. Rule G7. |
| `geometry.position.anchor.flip` | leaf | `boolean` | `false` | bool | Rule G8. |
| `geometry.position.anchor.shift` | leaf | `boolean` | `false` | bool | Rule G8. |
| `geometry.position.anchor.match-width` | leaf | `boolean` | `false` | bool | The width becomes the anchor's width, overriding `geometry.size.width`; min and max then apply. No effect with a `Point` anchor. |
| `geometry.position.anchor.match-height` | leaf | `boolean` | `false` | bool | As `match-width`, for the height. |
| `geometry.position.alignment` | leaf | `Align?` | `none` | enum of Align | Self-alignment. Rule G5. |

### Position type'ları

```
Edge      = top | bottom | start | end | left | right
Align     = top-start | top | top-end | top-left | top-right
          | start | center | end | left | right
          | bottom-start | bottom | bottom-end | bottom-left | bottom-right
Placement = top | top-start | top-end | top-left | top-right
          | bottom | bottom-start | bottom-end | bottom-left | bottom-right
          | left | left-top | left-bottom | right | right-top | right-bottom
          | start | start-top | start-bottom | end | end-top | end-bottom
          | center
```

- Üye sırası, options sırasıdır. `start` ve `end` thing'in effective direction'ına göre aynalanır (Kural L2); `left` ve `right` hiçbir zaman aynalanmaz.
- Her `Align` değeri bir çifttir: dikey parça ve yatay parça. Dikey parça, değerde `top` ya da `bottom` kelimesi varsa odur, yoksa `center`'dır. Yatay parça diğer kelimedir (`start`, `end`, `left`, `right`), yoksa `center`'dır. Örnekler: `top-start` = (top, start), `end` = (center, end), `bottom` = (bottom, center).

### Position kuralları

**G1. Dört mode.**

| Mode | Parent'ın flow'unda | Containing box (`%`, `fill`, alignment, `x`/`y`) | Scroll eden parent'la kayar | Clip eden ancestor'lar kırpar | Boyanır |
|---|---|---|---|---|---|
| `relative` | evet | parent'ın content box'ı | evet | evet | sibling'leri arasında, `z`'ye göre |
| `sticky` | evet | parent'ın content box'ı | evet, sonra tutulur (G9) | evet | sibling'leri arasında, `z`'ye göre |
| `absolute` | hayır | parent'ın bounds'u (padding yok sayılır) | hayır | evet | sibling'leri arasında, `z`'ye göre |
| `fixed` | hayır | viewport | hayır | hayır | overlay stack'te (G2) |

- Viewport, pencerenin mantıksal alanıdır. `structure.package` ile çalışan bir package'ın içinde viewport, onu gömen thing'in content box'ıdır.
- Bir scroller'ın `absolute` child'ları scroller'ın kutusuna göre yerleşir, scroll edilmez ve zoom'lanmaz; scroller onları her zaman clip eder ([03-interaction-input](03-interaction-input.md)).
- Mode bir ifade olabilir: `geometry.position: $mobile ? fixed : relative`. Bir alternative'in konfigürasyonu, o alternative resolved seçim olduğu sürece etkilidir.

**G2. Fixed thing'ler.** Fixed bir thing, bulunduğu layer'ın (screen'in ya da `open` ile açılan layer'ın) overlay stack'ine taşınır; overlay stack o layer'ın ana tree'sinin üstünde boyanır.
- Ancestor'ların clipping'i, transform'u, opacity'si ve `appearance.effect.blur`, `.filter`, `.mask`, `.blend` değerleri ona uygulanmaz.
- Effective görünürlük, effective enabled ve mount durumu yine ancestor'lardan gelir; event'ler tree ancestor'ları boyunca bubble eder.
- Overlay stack önce `z`'ye, sonra mount sırasına göre dizilir (aynı task'ta mount olanlar tree pre-order'ıyla). Hit-testing ana tree'den önce overlay stack'i üstten başlayarak dener ([06-behavior](../06-behavior.md)).

**G3. `x` ve `y`.**
- `relative` ve `sticky`: `free` bir flow'da yerleşimin kendisidir ve parent'ın `fit` boyutuna katılır (L10). Diğer flow'larda flow pozisyonundan görsel bir offset'tir: thing'in ve subtree'sinin boyanan ve settled frame'ini kaydırır; sibling'leri hiçbir zaman kaydırmaz ve parent'ın boyutunu değiştirmez.
- `absolute` ve `fixed`: containing box'ın sol üstünden itibaren pozisyondur; `alignment` yazılıysa hizalanmış pozisyona eklenen offset'tir (G5). Anchor aktifken yok sayılır.
- `%`, containing box'ın genişliğine (`x`) ya da yüksekliğine (`y`) göredir.

**G4. `z` ve stacking.**
- `z`, thing'i sibling'leri arasında sıralar: yüksek `z` üstte boyanır ve önce hit-test edilir; eşitlikte child sırası korunur. `layout.child.order` boyama sırasını hiçbir zaman değiştirmez.
- Her thing bir stacking context'tir: bir child, `z`'si ne olursa olsun parent'ının kendi boyamasının (fill'ler, content) altına inmez ve parent'ının sibling'leriyle araya girmez. Tek bir thing'in boyama sırası [02-appearance-content](02-appearance-content.md)'tadır.
- Hit-testing thing'leri boyama sırasının tersiyle ziyaret eder.

**G5. Self-alignment (`geometry.position.alignment`).**
- `horizontal` bir flow'da ya da bir `wrap` satırında `relative`/`sticky`: sadece dikey parça uygulanır ve bu child için parent'ın `layout.distribution.alignment`'ını geçersiz kılar. Self-alignment'ı olan child hiçbir zaman stretch edilmez.
- `vertical` bir flow'da `relative`/`sticky`: sadece yatay parça, aynı geçersiz kılmayla uygulanır.
- `overlay` bir flow'da, bir `grid` hücresinde ya da `free` bir flow'da `relative`/`sticky`: iki parça da content box'ın içinde (grid'de hücrenin içinde) uygulanır; `free`'de ardından `x` ve `y` eklenir.
- `absolute` ve `fixed`: iki parça da containing box'ın içinde uygulanır, ardından `x` ve `y` eklenir.
- `none`: flow'larda parent'ın alignment ve justification'ı geçerlidir; `free`, `absolute` ve `fixed`'te thing sol üstten `x` ve `y` ile yerleşir.
- Anchor aktifken yok sayılır.

**G6. Anchor.** Anchor group'u, `to` bir `Point`'e ya da mounted olan ve exit oynamayan bir thing'e çözüldüğü sürece aktiftir. Aksi halde thing anchor'ı yokmuş gibi yerleşir (`alignment`, `x`, `y` ile). `relative` ya da `sticky` bir thing'de anchor'ın etkisi yoktur.
- Anchor dikdörtgeni A, anchor thing'in settled border box'ıdır, anchor'lanan thing'in containing box space'ine çevrilmiş olarak; ya da `Point`'te sıfır boyutlu bir dikdörtgendir. Effectively görünmez bir anchor thing son settled bounds'unu verir ([00-model](00-model.md)).
- Anchor'lanan thing'ler bütün tree'nin in-flow layout'undan sonra, bağımlılık sırasıyla yerleşir. Anchor'ın thing'in kendisi ya da bir descendant'ı olması, statik olarak bilindiğinde D2109'dur; runtime'da bulunan bir anchor döngüsü R7017'dir ve döngüdeki her thing anchor'sız yerleşir.
- Yerleşim her layout'ta yeniden hesaplanır: anchor ya da thing hareket edince veya boyut değiştirince, viewport değişince ve herhangi bir scroll offset değişince onu izler. Anchor hiçbir zaman layout feedback pass'i kullanmaz.

**G7. Placement.** İlk kelime, thing'in A'nın hangi **yanında** durduğudur; ikinci kelime (varsa) **hizalanan kenardır**.
- Yan `top`: thing'in alt kenarı `A.top − offset`'tedir. `bottom`: üst kenarı `A.bottom + offset`'te. `left`: sağ kenarı `A.left − offset`'te. `right`: sol kenarı `A.right + offset`'te. `start` ve `end`, `rtl`'de aynalanan `left` ve `right`'tır.
- `top` ve `bottom` yanları için ikinci kelime `start`, `end`, `left` ya da `right`'tır: thing'in o kenarı A'nın aynı kenarıyla hizalanır. İkinci kelime yoksa yatay merkezler hizalanır.
- `left`, `right`, `start` ve `end` yanları için ikinci kelime `top` ya da `bottom`'dur: o kenar A'nınkiyle hizalanır. İkinci kelime yoksa dikey merkezler hizalanır.
- `center`: thing'in merkezi A'nın merkezindedir; `offset` yok sayılır.
- `cross-offset`, hizalamadan sonra thing'i cross axis boyunca kaydırır: `top` ve `bottom` yanlarında inline end'e doğru (aynalanır), diğer yanlarda aşağı doğru.
- Bir noktada açılan ve aşağıya, inline end'e doğru açılan context menu `end-top`'tır; bir submenu, menünün üst padding'i kadar negatif `cross-offset` ile `end-top`'tır.

**G8. Flip ve shift.** Sınır, fixed bir thing için viewport'tur. Absolute bir thing için clip eden ya da scroll eden en yakın ancestor'ın viewport'la kesişen bounds'udur; yoksa viewport'tur.
- `flip`: seçilen yana yerleşen thing main axis boyunca sınıra sığmıyorsa ve main boyutunun daha fazlası karşı yana sığıyorsa, karşı yana yerleşir. Hizalanan kenar korunur.
- `shift`: flip'ten sonra thing, sınırın içinde kalması için cross axis boyunca en kısa mesafe kadar kayar. Sınırdan büyükse start kenarı (dikey cross axis'te üst kenarı) sınırınkiyle hizalanır.
- Boyut yerleşimden önce belirlenir: `match-width`, `match-height`, sonra min ve max.

**G9. Sticky.** Sticky bir thing `relative` gibi yerleşir. En yakın ancestor scroller'ı görünür alanı tanımlar. O scroller scroll ettikçe thing, `edges`'teki her kenarın `offset` px içinde kalacak şekilde kaydırılır, ama parent'ının content box'ından hiçbir zaman çıkmaz. Ancestor scroller yoksa `relative` gibi davranır.

### Size

| path | class | type | default | options | notes |
|---|---|---|---|---|---|
| `geometry.size` | group | — | — | enum fill, fit; token length | shorthand `length \| fill \| fit` → `width`, `height`. The size of the border box. |
| `geometry.size.width` | leaf | `length \| fill \| fit` | `fit` | enum fill, fit; token length | `frame`. px, `%` of the containing box width (L15), `fill` (L3) or `fit` (L4). Screen root: `length \| fit`; `fill` is D2406. Reads the resolved value; the laid-out width is `bounds(local).width`. |
| `geometry.size.height` | leaf | `length \| fill \| fit` | `fit` | enum fill, fit; token length | `frame`. As `width`, vertically. |
| `geometry.size.min` | group | — | — | token length | shorthand `length?` → `min.width`, `min.height`. Lower bounds. |
| `geometry.size.min.width` | leaf | `length?` | `none` | token length | `none`: no lower bound; the automatic minimum applies while shrinking (L6). Rule G10. |
| `geometry.size.min.height` | leaf | `length?` | `none` | token length | Rule G10. |
| `geometry.size.max` | group | — | — | token length | shorthand `length?` → `max.width`, `max.height`. Upper bounds. |
| `geometry.size.max.width` | leaf | `length?` | `none` | token length | `none`: no limit. Rule G10. |
| `geometry.size.max.height` | leaf | `length?` | `none` | token length | `none`: no limit. Rule G10. |
| `geometry.size.intrinsic` | readout | `Size` | `{ width: 0, height: 0 }` | read | `layout`. The natural size with no constraint: single-line text, an image's natural size, a vector's viewBox, the children's unconstrained flow, plus padding. |
| `geometry.size.fill` | value | `length \| fill \| fit` | — | — | A value, never a path (D2102). Take the available space (L3). |
| `geometry.size.fit` | value | `length \| fill \| fit` | — | — | A value, never a path (D2102). Hug the content and children (L4). |
| `geometry.size.aspect-ratio` | leaf | `number?` | `none` | steps 0.5625, 0.75, 1, 1.3333, 1.5, 1.7778, 2; token number | Width ÷ height. `range > 0`; otherwise treated as `none`. Rule G11. |

### Size kuralları

**G10. Min ve max.** Bir boyut herhangi bir yolla hesaplandıktan sonra (px, `%`, `fill`, `fit`, grow, shrink, stretch, anchor eşleme, aspect ratio) önce `max`'a, sonra `min`'e clamp edilir. Bu yüzden `min`, `max`'a ve diğer her boyuta üstün gelir: `height: 28` ile `min.height: 44` 44 verir. Bir `%`, boyutla aynı referansa göredir (L15). Hesaplanan her boyut en az 0'dır.

**G11. Aspect ratio.**
- `width` ve `height`'tan tam biri `fit`'e çözülürse o, diğerinden türetilir.
- İkisi de `fit` ise önce width çözülür, height türetilir.
- Hiçbiri `fit` değilse ratio yok sayılır.
- Min ve max türetmeden sonra uygulanır.

### Transform

| path | class | type | default | options | notes |
|---|---|---|---|---|---|
| `geometry.transform` | group | — | — | — | No shorthand. A visual transform of the thing and its subtree. Rule G12. |
| `geometry.transform.translate` | group | — | — | — | No shorthand. A visual offset. |
| `geometry.transform.translate.x` | leaf | `length` | `0` | steps -100%, -50%, 50%, 100%; token ±length | px, or `%` of the thing's own laid-out width. |
| `geometry.transform.translate.y` | leaf | `length` | `0` | steps -100%, -50%, 50%, 100%; token ±length | px, or `%` of its own laid-out height. |
| `geometry.transform.rotate` | group | — | — | steps -180deg, -90deg, -45deg, 0deg, 45deg, 90deg, 180deg; token angle | shorthand `angle` → `rotate.z` (primary value). |
| `geometry.transform.rotate.x` | leaf | `angle` | `0deg` | steps -90deg, -45deg, 0deg, 45deg, 90deg; token angle | Tilt around the horizontal axis. |
| `geometry.transform.rotate.y` | leaf | `angle` | `0deg` | steps -90deg, -45deg, 0deg, 45deg, 90deg; token angle | Tilt around the vertical axis. |
| `geometry.transform.rotate.z` | leaf | `angle` | `0deg` | steps -180deg, -90deg, -45deg, 0deg, 45deg, 90deg, 180deg; token angle | In-plane rotation, clockwise. |
| `geometry.transform.scale` | group | — | — | steps 0, 0.5, 0.9, 0.95, 1, 1.05, 1.1, 1.5, 2; token number | shorthand `number` → `scale.x`, `scale.y`. |
| `geometry.transform.scale.x` | leaf | `number` | `1` | steps -1, 0, 0.5, 0.9, 0.95, 1, 1.05, 1.1, 1.5, 2; token number | Horizontal factor; a negative factor mirrors. |
| `geometry.transform.scale.y` | leaf | `number` | `1` | steps -1, 0, 0.5, 0.9, 0.95, 1, 1.05, 1.1, 1.5, 2; token number | Vertical factor. |
| `geometry.transform.skew` | group | — | — | — | No shorthand. |
| `geometry.transform.skew.x` | leaf | `angle` | `0deg` | steps -15deg, -10deg, -5deg, 0deg, 5deg, 10deg, 15deg; token angle | Horizontal skew. |
| `geometry.transform.skew.y` | leaf | `angle` | `0deg` | steps -15deg, -10deg, -5deg, 0deg, 5deg, 10deg, 15deg; token angle | Vertical skew. |
| `geometry.transform.origin` | group | — | — | steps 0%, 50%, 100%; token length | shorthand `length` → `origin.x`, `origin.y`. The pivot. |
| `geometry.transform.origin.x` | leaf | `length` | `50%` | steps 0%, 50%, 100%; token length | From the left edge; `%` of the own width. |
| `geometry.transform.origin.y` | leaf | `length` | `50%` | steps 0%, 50%, 100%; token length | From the top edge; `%` of the own height. |
| `geometry.transform.perspective` | leaf | `length?` | `none` | steps 400, 800, 1200, 2000; token length | `px only`. Viewer distance in px for this thing's own 3D rotations; `none` is orthographic. |

**G12. Transform'lar.** Transform görseldir: layout'u hiçbir zaman değiştirmez ve sibling'leri kaydırmaz. Thing'e ve subtree'sine `origin` etrafında şu sırayla uygulanır: translate, perspective, rotate x, rotate y, rotate z, skew, scale.
- Hit-testing ve event pozisyonları boyanan transform'u izler ([06-behavior](../06-behavior.md)); geometry readout'ları resolved transform'u izler ([00-model](00-model.md)).
- `perspective` ile renderer projective 3×3 bir layer transform'u alır ([09-engine-publish-security](../09-engine-publish-security.md)).

### Space

| path | class | type | default | options | notes |
|---|---|---|---|---|---|
| `geometry.space` | group | — | — | — | No shorthand. Coordinate spaces relative to this thing. Rule G13. |
| `geometry.space.screen` | value | `Space` | — | — | Device pixels of the window: viewport coordinates × density, origin top-left. |
| `geometry.space.viewport` | value | `Space` | — | — | Logical px of the window (G1), origin top-left. |
| `geometry.space.world` | value | `Space` | — | — | The content space of the nearest ancestor-or-self scroller; the viewport when there is none. |
| `geometry.space.local` | value | `Space` | — | — | The thing's own border box, inside its own transform, origin top-left. |
| `geometry.space.convert` | readout | `(value: Point, from: SpaceRef, to: SpaceRef) → Point`; `(value: Rect, from: SpaceRef, to: SpaceRef) → Rect` | `none` | read; from, to: enum screen, viewport, world, local or things | `layout`. Converts through the settled transform chain. The overload is chosen by the static type of `value`; a `Rect` becomes the bounding box of its converted corners. With nothing to report, it returns `value` unchanged ([00-model](00-model.md) §10 item 5). |
| `geometry.space.bounds` | readout | `(space: SpaceRef) → Rect` | `{ x: 0, y: 0, width: 0, height: 0 }` | read; space: enum screen, viewport, world, local or things | `layout`. The settled border box in that space, or its bounding box when transformed. It excludes shadows, outside borders and overflowing children. |
| `geometry.space.content` | readout | `(space: SpaceRef) → Rect` | `{ x: 0, y: 0, width: 0, height: 0 }` | read; space: enum screen, viewport, world, local or things | `layout`. The settled content box (L1) in that space, or its bounding box when transformed: the border box inset by the four paddings; borders never change it. For a scroller it is the content box of its own box, which does not scroll (S2). |

**G13. Space'ler.**
- Bir `SpaceRef` parametresi bir `Space` üyesini ya da bir thing'i kabul eder; thing, o thing'in `local` space'i demektir. Bir readout'ta `local` ve `world` readout'un okunduğu thing'e göredir: `local` onun local space'i, `world` onun ancestor-or-self'i olan en yakın scroller'ın content space'idir (event payload'larında handler'ı çalışan thing'e göredir, [06-behavior](../06-behavior.md) §4.2). Örnek: `@{$nodeId}.geometry.space.bounds(@overlay)`.
- `world` ve scroller'ın content space'i [03-interaction-input](03-interaction-input.md)'tadır. Input event payload'larındaki `position(space)` ve `delta(space)` da `SpaceRef` alır ve boyanan geometry'yi kullanır ([03-interaction-input](03-interaction-input.md)).
- Geometry readout'ları settled geometry'yi bildirir; layout görmemiş thing'lerde ne bildirdikleri [00-model](00-model.md)'dedir.
- Bir space parametresi `@{id}` gibi `thing?` bir değeri doğrudan kabul eder ([05-expressions-types-functions](../05-expressions-types-functions.md) §8.3 madde 5). `SpaceRef` olarak verilen thing `none`, detached ya da hiç layout görmemişse ifade başarısız olur (R7011).

---

## 04 LAYOUT

Main axis `horizontal`, `wrap` ve `grid` için yatay, `vertical` ve `overlay` için dikeydir; diğer eksen cross axis'tir.

### Flow

| path | class | type | default | options | notes |
|---|---|---|---|---|---|
| `layout` | group | — | — | — | Domain: how a thing arranges its children, and how it behaves as a child. No shorthand. |
| `layout.flow` | mode-group | `horizontal \| vertical \| wrap \| grid \| overlay \| free` | `vertical` | enum horizontal, vertical, wrap, grid, overlay, free | `no-anim`. alternatives: `horizontal`, `vertical`, `wrap`, `grid`, `overlay`, `free`; no ordinary children. How the in-flow children are arranged in the content box. |
| `layout.flow.horizontal` | alternative | — | — | — | One row, from the start edge to the end edge (L5). |
| `layout.flow.vertical` | alternative | — | — | — | One column, top to bottom (L5). |
| `layout.flow.wrap` | alternative | — | — | — | Rows that break into lines (L7). |
| `layout.flow.wrap.line-gap` | leaf | `length?` | `none` | token length | `px only`. The gap between lines; `none` uses `layout.distribution.gap`. |
| `layout.flow.wrap.line-alignment` | leaf | `start \| center \| end` | `start` | enum start, center, end | Where the block of lines sits on the cross axis when there is spare space. |
| `layout.flow.grid` | alternative | — | — | — | Cells in columns and rows (L8). |
| `layout.flow.grid.columns` | leaf | `number \| list<Track>` | `1` | steps 1, 2, 3, 4, 6, 12; token number; list of Track: token length, `fit`, steps `1fr`, `2fr`, `3fr` | A number n means n tracks of `1fr`. `range` as a number: integer ≥ 1, floored, then at least 1. |
| `layout.flow.grid.rows` | leaf | `number \| list<Track>` | `[]` | steps 1, 2, 3, 4; token number; list of Track: token length, `fit`, steps `1fr`, `2fr`, `3fr` | The declared rows; a number n means n tracks of `1fr`. Rows beyond them are added as `fit` tracks. `range` as for `columns`. |
| `layout.flow.grid.row-gap` | leaf | `length?` | `none` | token length | `px only`. The gap between rows; `none` uses `layout.distribution.gap`. |
| `layout.flow.overlay` | alternative | — | — | — | Every child at the same place (L9). |
| `layout.flow.free` | alternative | — | — | — | No arrangement; each child is placed by its own `x`, `y` (L10). |

### Direction

| path | class | type | default | options | notes |
|---|---|---|---|---|---|
| `layout.direction` | leaf | `(ltr \| rtl)?` | `none` | enum ltr, rtl | `eff`, `no-anim`. The writing direction of the subtree. Effective value: the nearest ancestor-or-self value that is not `none`; at a screen or layer root, `responsive.preference.direction`. Rule L2. |

### Distribution

| path | class | type | default | options | notes |
|---|---|---|---|---|---|
| `layout.distribution` | group | — | — | — | No shorthand. Spacing and alignment of the in-flow children. |
| `layout.distribution.gap` | leaf | `length` | `0` | token ±length | `px only`. Space between adjacent in-flow children on the main axis; the column gap in a grid. A negative gap overlaps. |
| `layout.distribution.padding` | group | — | — | token length | shorthand `length` → `top`, `end`, `bottom`, `start`. The inset of the content box from the bounds. Borders never add to it. |
| `layout.distribution.padding.horizontal` | alias | — | — | token length | shorthand `length` → `start`, `end`. |
| `layout.distribution.padding.vertical` | alias | — | — | token length | shorthand `length` → `top`, `bottom`. |
| `layout.distribution.padding.top` | leaf | `length` | `0` | token length | `px only`, `range ≥ 0`. |
| `layout.distribution.padding.end` | leaf | `length` | `0` | token length | `px only`, `range ≥ 0`. The right side in `ltr`. |
| `layout.distribution.padding.bottom` | leaf | `length` | `0` | token length | `px only`, `range ≥ 0`. |
| `layout.distribution.padding.start` | leaf | `length` | `0` | token length | `px only`, `range ≥ 0`. The left side in `ltr`. |
| `layout.distribution.alignment` | leaf | `start \| center \| end \| stretch \| baseline` | `stretch` | enum start, center, end, stretch, baseline | Cross-axis placement of the in-flow children (L5 step 6). |
| `layout.distribution.justification` | leaf | `start \| center \| end` | `start` | enum start, center, end | Main-axis placement of the packed children (L5 step 5). |
| `layout.distribution.distribution` | leaf | `packed \| space-between \| space-around \| space-evenly` | `packed` | enum packed, space-between, space-around, space-evenly | How free main-axis space is shared (L5 step 5). |

Kenarlar mantıksaldır: `top`, `end`, `bottom`, `start`, bu saat yönü sırasıyla. Fiziksel kenar path'leri (`padding.left`) yoktur (D2102, fix-it mantıksal kenara). Bir padding değişikliğinde editor'ün yazdığı minimal cover [08-document-editor](../08-document-editor.md)'dadır.

### Child constraints

| path | class | type | default | options | notes |
|---|---|---|---|---|---|
| `layout.child` | group | — | — | — | No shorthand. How this thing behaves in its parent's flow; set on the child. |
| `layout.child.grow` | leaf | `number` | `0` | steps 0, 1, 2, 3; token number | `range ≥ 0`. Share of positive free space (L5 step 3). |
| `layout.child.shrink` | leaf | `number` | `1` | steps 0, 1, 2; token number | `range ≥ 0`. Share of negative free space (L5 step 3). |
| `layout.child.basis` | leaf | `length?` | `none` | token length | Main-axis size before growing and shrinking; `%` of the parent's content box main size. `none` uses the main size. |
| `layout.child.span` | group | — | — | — | No shorthand. Grid cells taken; an effect only in a grid. |
| `layout.child.span.columns` | leaf | `number` | `1` | steps 1, 2, 3, 4, 6, 12; token number | `range` integer ≥ 1, floored, then at least 1; clamped to the column count. |
| `layout.child.span.rows` | leaf | `number` | `1` | steps 1, 2, 3, 4; token number | `range` integer ≥ 1, floored, then at least 1. |
| `layout.child.order` | leaf | `number` | `0` | steps -1, 0, 1; token number | Layout order among siblings, stable. Never changes paint, focus or reading order. |

### Layout kuralları

**L1. Box model.**
- **Bounds** border box'tır: `geometry.size`'ın boyutladığı, `geometry.position`'ın yerleştirdiği çerçeve.
- **Content box**, bounds'un dört padding ile içeri çekilmiş halidir. Boyutu sıfırın altına inmez: padding'ler bir boyutu aşarsa o eksende boyutu 0'dır ve start padding'in kenarında durur.
- Border'lar bounds'un stroke'larıdır ([02-appearance-content](02-appearance-content.md)); `appearance.border.alignment` ne olursa olsun content box'ı, boyutları ve pozisyonları değiştirmez.
- Bir thing'in **in-flow children**'ı, `relative` ya da `sticky` olan ve effectively görünür olan ya da exit oynayan (bir ghost, ya da görünmez olduktan sonra exit oynayan bir thing) child'larıdır; `layout.child.order`'a, sonra child sırasına göre.
- Thing'in kendi content'i (text, image, video, vector, canvas) content box'ına, child'larının altına yerleşir.

**L2. Direction.** Her thing'in bir effective direction'ı vardır (`layout.direction`). Effective direction şunları belirler:
- `rtl`'de `horizontal` ve `wrap` flow'ların main axis'i ve grid kolonları sağdan sola akar;
- kenarlarda, köşelerde, `Align`'da, `Placement`'ta, anchor `cross-offset`'inde ve text alignment'ta `start` ve `end` aynalanır;
- `content.text`'in ve input'ların bidi base paragraph direction'ı odur ([02-appearance-content](02-appearance-content.md), [03-interaction-input](03-interaction-input.md));
- focus scope ok tuşlarının aynalanması ve `ArrowStart`/`ArrowEnd` tuş adları, handler thing'in effective direction'ıyla çözülür ([06-behavior](../06-behavior.md));
- `rtl` yatay bir scroller'ın başlangıç offset'i ve dikey scrollbar'ın tarafı ([03-interaction-input](03-interaction-input.md));
- `navigation.transition` push'unun yönü ([04-state-logic-data](04-state-logic-data.md)).

Koordinatlar hiçbir zaman aynalanmaz: `x`, translate, origin, `Point` ve `Rect` değerleri fizikseldir; `left` ve `right` symbol'leri aynalanmaz.

**L3. Tek eksende boyut.** Bir child'ın bir eksendeki boyutu şunlardan biridir:
- **px length:** o boyut;
- **`%` length:** L15'teki referansın o oranı;
- **`fill`:** `horizontal`, `vertical` ya da `wrap` bir flow'da parent'ın main axis'i boyunca child basis 0'dan boyutlanır ve `layout.child.grow` 0'dan büyükse o ağırlıkla, değilse 1 ağırlıkla büyür. Cross axis'te, ve `overlay`'de, grid hücrelerinde, `free` flow'larda ve flow dışı pozisyonlarda bütün referans kutusunu alır: `wrap`'te satırın cross boyutunu, grid'de hücreyi, `overlay` ve `free`'de content box'ı, `absolute` ve `fixed`'te containing box'ı;
- **`fit`:** içeriğin fit boyutu ile child'ların flow extent'inin büyüğü, artı padding (L4).

Ardından min ve max clamp eder (G10) ve aspect ratio uygulanır (G11). Negatif sonuçlar 0 olur.

**L4. `fit` ölçümü.**
- **Available size.** Her child, parent'ının her eksende sunduğu available size'a karşı ölçülür: parent'ın content box boyutu biliniyorsa o; parent'ın o eksendeki boyutu da `fit` ve henüz bilinmiyorsa unbounded.
- **Belirsiz referanslar.** Bir parent'ın bir eksendeki boyutu child'larından ölçülürken, child'ların o eksendeki `%` ve `fill` boyutları `fit` olarak ölçülür. Parent'ın boyutu belli olunca ona göre çözülürler.
- **Sonsuz alan.** `scroll.pan.bounds: unbounded` olan bir scroller'ın kaydırılan ekseni sonlu boyut referansı sunmaz. Görünür kutu kameranın alanıdır; içerik Thing'lerini boyutlandırmaz. O eksendeki `%` ve `fill` içerikten ölçülür; Thing'in kendi boyutu çözüldükten sonra children'ı kendi parent kutusunu kullanır ([03](03-interaction-input.md) S3).
- **İçerik fit boyutu.** Text: width = min(max-content width, available width), height = o genişlikte kırılmış text'in yüksekliği ([02-appearance-content](02-appearance-content.md)). Image ve video: natural size, available width'e orantılı küçültülmüş. Vector: viewBox boyutu ya da `path`'in bounds'u. Canvas: şekillerinin bounds'larının (0, 0)'dan birleşimi. Embedded ve audio: 0.
- **Child'ların flow extent'i.** Flow algoritmasının (L5–L10) in-flow child'lara verdiği boyut. Flow dışı child'lar hiçbir zaman sayılmaz.
- **Sonuç.** Her eksende `fit` = max(içerik fit boyutu, child'ların flow extent'i) + padding.
- Bir scroller'ın kaydırılan eksendeki content space'i [03-interaction-input](03-interaction-input.md)'teki kurallarla ölçülür.

**L5. `horizontal` ve `vertical` flow'lar.** C content box, Cm ve Cc onun main ve cross boyutları, child'lar in-flow child'lar, n onların sayısıdır.
1. **Ölçüm için cross boyutlar.** Her child'ın cross boyutu önce Cc'ye göre çözülür: px, `%`, `fill` → Cc, `fit` → Cc ile sınırlanmış fit cross boyutu; parent'ın alignment'ı `stretch` ise ve child'ın self-alignment'ı yoksa Cc. Sonra child'ın min ve max'ıyla clamp edilir. Main-axis fit boyutu bu cross boyutta ölçülür.
2. **Basis.** Her child'ın basis'i B, yazılıysa `layout.child.basis`'tir; değilse main boyutu: px, Cm'nin `%`'si, `fit` için fit main boyutu, `fill` için 0. Cm unbounded iken `%` ve `fill` child'lar `fit` olarak ölçülür (L4).
3. **Free space.** F = Cm − ΣB − gap × (n − 1).
   - Cm unbounded ise (parent'ın main boyutu `fit`) hiçbir child büyümez ya da küçülmez; parent'ın main boyutu ΣB + gap'ler + padding olur ve kendi min ve max'ıyla clamp edilir. 2–7. adımlar sonra, çıkan content box main boyutu Cm olarak yeniden çalışır; böylece `%` ve `fill` child'lar ona göre çözülür.
   - **Grow** (F > 0). Grower'lar `grow`'u 0'dan büyük olan child'lar ve `fill` child'lardır. F, ağırlıklarıyla (L3) orantılı paylaştırılır. Max'ını aşacak bir grower max'ında dondurulur ve F'nin kalanı diğerleri arasında yeniden paylaştırılır; bu, hiçbir grower dondurulmayana kadar sürer.
   - **Shrink** (F < 0). Shrinker'lar `shrink`'i 0'dan büyük olan ve main boyutu `fit` ya da `fill` olan veya `basis`'i yazılı olan child'lardır. −F onlardan `shrink × B` ile orantılı alınır. Minimum'unun (o eksendeki `min`'i, yoksa automatic minimum'u, L6) altına inecek bir shrinker orada dondurulur ve kalan diğerlerinden yeniden alınır; bu, hiçbiri dondurulmayana kadar sürer. Küçülemeyen child'lar boyutlarını korur ve içerik main-axis sonuna doğru taşar.
4. **Cross boyutlar.** Her child'ın final cross boyutu, final main boyutunda 1. adımdaki gibi hesaplanır. Cc unbounded ise Cc, `fit` olarak ölçülen child'ların en büyük cross boyutu olur; `fill` ve stretch edilen child'lar sonra onu alır.
5. **Main pozisyonlar.** R = Cm − Σ(final main boyutlar) − gap'ler.
   - R ≤ 0 ise ya da herhangi bir grower yer aldıysa child'lar main start'tan paketlenir.
   - Aksi halde `distribution` karar verir: `packed` paketli grubu `justification`'a göre kaydırır (0, R ÷ 2 ya da R); `space-between` komşular arasına R ÷ (n − 1) ekler (tek child'da `packed` gibi davranır); `space-around` her child'ın çevresine, her yana yarısı olmak üzere R ÷ n ekler; `space-evenly` child'lardan önce, aralarına ve sonra R ÷ (n + 1) ekler. Eklenen boşluk `gap`'e ektir.
   - Main start `vertical` için üst kenar, `horizontal` için start kenarıdır (L2).
6. **Cross pozisyonlar.** Self-alignment'ı olan bir child onun cross parçasını kullanır (G5). Diğerleri parent'ın `alignment`'ını kullanır: `start`, `center`, `end`; `stretch` start'a yerleştirir (stretch edilen child'lar zaten Cc'yi doldurur); `baseline` horizontal bir flow'da ilk baseline'ları hizalar (L12), vertical bir flow'da `start` gibi davranır.
7. **Offset'ler.** Her child'ın `x` ve `y`'si görsel offset olarak eklenir (G3).
8. **Parent fit boyutu.** Main: Σ final main boyutlar + gap'ler; cross: en büyük final cross boyut; her biri artı padding, sonra içerikle L4'e göre birleşir.

**L6. Automatic minimum.** Sadece küçülürken kullanılır (L5 adım 3, L7). Bir eksende, o eksendeki `min`'i `none` olan bir child için:
- child clip ediyorsa (`appearance.clipping` true) ya da o eksende scroll ediyorsa 0'dır;
- aksi halde içerik minimum'u ile child minimum'unun büyüğü, artı padding'dir:
  - **içerik minimum'u:** text için inline eksende `wrapping: words` ile en geniş kırılmaz parça, `characters` ile en geniş grapheme, `off` ile tam satır genişliği, `overflow` `visible` değilse 0; blok eksende L5 madde 1'in ölçüm için çözdüğü genişlikteki yüksekliği (`overflow` `visible` değilse 0); image, video, vector, canvas ve embedded content için 0 ([02-appearance-content](02-appearance-content.md));
  - **child minimum'u:** her in-flow child o eksende kendi minimum'unu (automatic minimum'unu, `min`'ini, ya da küçülemiyorsa px veya `%` boyutunu) alsaydı thing'in sahip olacağı flow extent'i.

**L7. `wrap` flow'lar.** Main axis yataydır ve flow satırlara kırılır.
- Bir child'ın varsayımsal main boyutu, basis'inin (L5 adım 2) min ve max ile clamp edilmiş halidir.
- Satırı boş değilse ve satırın varsayımsal boyutları artı gap'ler artı child'ın boyutu Cm'yi aşacaksa, child'dan önce yeni bir satır başlar. Cm unbounded ise her şey tek satırdadır.
- Her satır, L5'in 3–7. adımlarını kendi başına çalıştırır; Cc yerine satırın cross boyutu (`fit` ölçülen child'larının en büyük cross boyutu) kullanılır. `fill` ve stretch edilen child'lar satırın cross boyutunu alır.
- Satırlar cross axis'te `line-gap` (ya da `gap`) ile ayrılarak üst üste konur. Content box'ın cross boyutu satırların toplamından büyükse satır bloğunu `line-alignment` yerleştirir.
- Fit main boyutu min(available main size, tek satır toplamı); fit cross boyutu satırların toplamıdır.

**L8. `grid` flow'lar.** Kolonlar start'tan end'e, satırlar yukarıdan aşağı akar. Bir `Track` bir `length`, `fit` ya da `desen::Flex`'tir (`1fr`); bir `fr` değerinin `Track` dışında kullanılması D2406'dır.
- **Kolon genişlikleri.** px track'ler sabittir. `%` track'ler content box genişliğine göredir. Bir `fit` track, sadece o kolona yerleşen child'ların en büyük fit genişliğini alır; birden fazla kolona yayılan child'lar `fit` track'leri boyutlandırmaz. `fr` track'ler, content box genişliğinden diğer track'ler ve kolon gap'leri (`layout.distribution.gap`) çıktıktan sonra kalanı `fr` değerleriyle orantılı paylaşır; kalan yoksa 0'dırlar. Grid'in genişliği `fit` ise `fr` track'ler `fit` track gibi davranır.
- **Satır yükseklikleri.** Aynı kurallar dikey olarak, content box yüksekliğine göre ve `grid.row-gap` (ya da `gap`) ile uygulanır. Bildirilenlerin ötesine eklenen satırlar `fit` track'tir.
- **Yerleştirme.** Child'lar layout sırasıyla, satır satır yerleşir. Bir imleç ilk hücrede başlar. Her child, imleçte ya da sonrasında, `span.columns × span.rows` hücrenin hepsinin boş ve kolonların içinde olduğu ilk pozisyonu alır. İmleç sonra child'ın ilk satırındaki son kolonundan sonraki hücreye geçer. Pozisyonlara geri dönülmez.
- **Hücre içi.** Hücre kutusu child'ın track'lerini ve aralarındaki gap'leri kapsar. Child hücre kutusunda boyutlanır (`fill` hücredir). Yatayda `justification`'a (ya da self-alignment'ının yatay parçasına), dikeyde `alignment`'a (ya da dikey parçasına) göre yerleşir; burada `stretch`, `fit` bir yüksekliğe hücrenin yüksekliğini verir ve `baseline` `start` gibi davranır.
- **`distribution`** boş genişlik varsa ve hiç `fr` kolon yoksa kolonlara uygulanır.
- **Fit boyutu.** Track'lerin ve gap'lerin toplamı, artı padding.

**L9. `overlay` flow'lar.** Her in-flow child bütün content box'ta, onun başlangıcından itibaren yerleşir. Dikey eksende `justification`'a, yatay eksende `alignment`'a göre yerleşir (`stretch`, `fit` bir genişliğe content box genişliğini verir). Self-alignment ikisini de geçersiz kılar. Fit boyutu her eksende en büyük child boyutu artı padding'dir. Child'lar boyama sırasıyla üst üste biner (G4).

**L10. `free` flow'lar.** Her in-flow child kendi başına boyutlanır (L3, `fill` = content box) ve content box'ın sol üstünden `x`, `y`'sine, self-alignment'ı yazılıysa content box içindeki hizalamasından sonra yerleşir. `gap`, `alignment`, `justification`, `distribution`, `grow`, `shrink` ve `basis`'in etkisi yoktur. Her eksendeki fit boyutu, child'lar arasındaki en büyük `x + width` (ya da `y + height`), en az 0, artı padding'dir.

**L11. Layout sırası.** Her frame'in layout'u şu sırayla çalışır:
1. In-flow tree: aşağıdan yukarı ölçülür, yukarıdan aşağı yerleşir.
2. Absolute child'lar, parent'larının çerçevesi kesinleşince.
3. Anchor'lanan ve fixed thing'ler, bağımlılık sırasıyla (G6).
4. Sticky kaydırması (G9) ve scroll offset'leri ([03-interaction-input](03-interaction-input.md)).

Layout dört frame leaf'in resolved değerlerini, diğer her leaf'in animated değerini kullanır ([05-motion-responsive-system-structure](05-motion-responsive-system-structure.md)). Layout'un task ve frame içindeki yeri [07-runtime](../07-runtime.md)'dadır.

**L12. Baseline'lar.** Bir thing'in ilk baseline'ı, varsa kendi text content'inin ilk baseline'ıdır. Yoksa, derinlik öncelikli aranarak baseline'ı olan ilk in-flow child'ının ilk baseline'ıdır. O da yoksa thing'in alt kenarıdır.

**L13. Root'lar.** Bir screen root'u ve `open` ile açılan bir layer'ın root'u çalışan uygulamada viewport'ta yerleşir: available size viewport'tur, `%` viewport'a göredir ve viewport'un başlangıcına yerleşir. Screen root'un parent'ı yoktur; `geometry.size`, `.width` ve `.height` için `fill` geçersizdir (D2406). Bu sınır checker'da ve runtime değer denetiminde uygulanır; seçenek metadata'sı da aynı bağlam türünü kullanır. Child ve template kullanımında `fill` korunur. Root stretch edilmez: default `fit` ile fit boyutunu alır. Sonsuz çalışma alanında ise viewport kameradır; çizimin boyutu kendi Thing satırlarından ölçülür ([08](../08-document-editor.md) §9.3).

**L14. Sayılar.** Layout f64 mantıksal px ile hesaplar ve hiç yuvarlamaz. Device pixel'e snapping sadece draw part'lar üretilirken yapılır ([09-engine-publish-security](../09-engine-publish-security.md)).

**L15. `%` neye göredir.**

| Değer | `%`'nin referansı |
|---|---|
| `geometry.size.*`, `geometry.size.min.*`, `geometry.size.max.*`, `geometry.position.x` ve `.y` | thing'in position mode'unun containing box'ı (G1): parent'ın content box'ı, `absolute` için parent'ın bounds'u, `fixed` ve root'lar için viewport |
| `layout.child.basis` | parent'ın content box'ının main boyutu |
| grid track'leri | grid'in content box genişliği (kolonlar) ya da yüksekliği (satırlar) |
| `geometry.transform.translate.*`, `geometry.transform.origin.*` | thing'in kendi yerleşmiş genişliği ya da yüksekliği |
| `appearance.border.radius.*` | thing'in bounds'unun kısa kenarı |
| `content.text.tracking` | `content.text.size` |
| `Gradient.center` | boya kutusu ([02-appearance-content](02-appearance-content.md)) |
| `Gradient.radius` | gradient merkezinden boya kutusunun en uzak köşesine olan mesafe |
| `px only` satırlar | izin verilmez |

Ölçülürken referansı belirsiz olan bir `%`, o ölçüm için `fit` gibi davranır (L4).

---

## Kontroller

Kodların tanımı [10-diagnostics](../10-diagnostics.md)'tadır. Bu alanlarda şu durumlarda raporlanırlar:

| Kod | 01–04 alanlarında |
|---|---|
| D1008 | Aynı adlı iki sibling thing (I2). |
| D2101 | Shorthand'i olmayan bir group'a herhangi bir değer (`identity`, `existence`, `geometry`, `geometry.position.anchor`, `geometry.transform`, `.translate`, `.skew`, `geometry.space`, `layout`, `layout.distribution`, `layout.child`, `layout.child.span`); bir group'a ya da alias'a record literal, örneğin `layout.distribution.padding: { horizontal: 10, vertical: 8 }`; fix-it literal'i satırlara böler. |
| D2102 | Bilinmeyen bir path: `<leaf>.<field>` biçimi (`geometry.position.anchor.to.x`), fiziksel bir kenar (`layout.distribution.padding.left`, fix-it `.start`) ya da path olarak kullanılan bir `value` entry'si (`geometry.size.fill`, `geometry.space.world`). |
| D2104 | Bir readout'a (`geometry.space.bounds`), bir alternative'e (`geometry.position.sticky`) ya da bir construct'a (`identity.name`) satır; bir group'un `self.` ile okunması. |
| D2105 | Kanıtlanabilir biçimde etkisiz bir satır: kanıtlanabilir biçimde aktif olmayan `geometry.position.anchor`'ın configuration'ı; `sticky` dışında literal bir mode altında `geometry.position.sticky.*`; o alternative dışında literal bir flow altında `layout.flow.wrap.*` ya da `layout.flow.grid.*`; mode'u literal `relative` ya da `sticky` olan bir thing'de anchor; anchor statik olarak aktifken `x`, `y` ya da `alignment`; literal bir `Point` anchor ile `match-width` ya da `match-height`; parent'ının flow'u literal `overlay`, `grid` ya da `free` olan, ya da mode'u literal `absolute` veya `fixed` olan bir child'da `layout.child.grow`, `shrink` ya da `basis`; parent'ının flow'u `grid` dışında bir literal iken `layout.child.span.*`; literal bir `free` flow'da `gap`, `alignment`, `justification` ya da `distribution`; `width` ve `height` ikisi de `fit` dışında literal iken `aspect-ratio`. Değeri default'una eşit bir sabit olan satır hiçbir zaman D2105 değildir ([00-model](00-model.md) §6.2 madde 6). |
| D2106 | Path map key'i ya da `motion.transition.properties` girdisi olarak bir `no-anim` leaf. |
| D2108 | Bir satırın aralığı dışında bir literal (negatif bir boyut ya da padding, 0..1 dışında `existence.opacity`, 0'dan büyük olmayan `aspect-ratio`, `span.*` için ya da sayı olarak verilen grid `columns` ve `rows` için tam sayı olmayan ya da 1'in altındaki bir değer), ya da `px only` bir satırda `%` kısmı. |
| D2109 | `geometry.position.anchor.to` thing'in kendisini ya da bir descendant'ını adlandırır. |
| D2406 | Bir `Track` konumu dışında bir `fr` değeri; shorthand'i olan bir group'a ya da alias'a literal olmayan record type'lı bir değer. |
| D3004 | `existence.mounted` thing'in kendi declaration'larını, `self`'i ya da thing'e veya bir descendant'ına çözülen bir `@name`'i okur (E3). |
| D3012 | Bir screen root'ta `existence.mounted`. |
| D3201 | `existence.visible`'ı bir ifade olduğu statik olarak bilinen bir thing'e `show` ya da `hide`. |
| R7001 | `@{}` aynı mesafede iki aday buldu (I1). |
| R7004 | `px only` bir satırda `%` kısmı olan bir runtime değeri; satır başarısız olur. |
| R7011 | Kopmuş, eksik ya da hiç layout görmemiş bir thing olan `SpaceRef` argument'ı (G13). |
| R7017 | Layout'ta bir anchor döngüsü; döngüdeki thing'ler anchor'sız yerleşti (G6). |

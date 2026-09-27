# data.schema: interaction, manipulation, scroll and input

Bu dosya ontology'nin 07 INTERACTION, 08 MANIPULATION, 09 SCROLL & VIEWPORT ve 10 INPUT alanlarının bütün `data.schema` satırlarını, evrensel convention'ların kataloğunu ([00-model](00-model.md) §16) ve bu dört alana ait kuralları verir: pointer, jest, klavye, focus ve cursor satırları ile payload'ları; selection scope'ları, doğrudan manipülasyon, sürükle-bırak ve clipboard; scroller'lar, zoom, pan, virtualization ve snapping; text input'lar, düzenleme ve commit. Entry kaydı, class'lar, `none` kuralı, default'lar, shorthand'ler, activation, bind leaf'ler, readout'lar ve options facet'i [00-model](00-model.md)'dedir. Pointer dizileri, key zinciri, focus istekleri ve dispatch gibi alanlar arası davranışlar [06-behavior](../06-behavior.md)'dadır; burada tekrarlanmaz, bağlantı verilir.

## Okuma

- Her ontology kategorisi bir tablodur. Satırlar ontology sırasıyla yazılır; bu sıra satırların `order`'ı ve canonical property sırasıdır ([00-model](00-model.md) §5). Bütün satırların `since` değeri `"1.0"`'dır. Tabloda olmayan bir path bilinmeyen path'tir (D2102).
- Kolonlar ve notes etiketleri [00-model](00-model.md) §1'de, options notasyonu §15.2'de tanımlıdır. `—` default'u entry'nin değer tutmadığını söyler; default'u `none`'dır (group, alternative, handler).
- Bu alanlarda static leaf ve declaration yoktur. Bind leaf'ler `bind held` ya da `bind edge` etiketini taşır; `self.<path>` effective değerlerini okur.
- `payload` etiketi `event`'in record type'ıdır ([00-model](00-model.md) §2). `position`, `delta` ve `offset` alanları parametreli bir readout gibi imzalarıyla yazılır, bir `SpaceRef` ile çağrılarak okunur (`event.position(local)`) ve boyanmış geometry'yi kullanır ([06-behavior](../06-behavior.md) §4.2). Type'ları `(space: SpaceRef) → Point`'tir: optional değildir, çünkü bu alanları taşıyan her event'in bir konumu vardır, sentezlenen event'ler dahil (P1, M4). Aynı adlı readout'lar değişmez: `interaction.pointer.position` `Point?` kalır ve pointer yokken `none` okur. Filter argument'larının eşleşmesi ve default'ları [06-behavior](../06-behavior.md) §3.2'dedir.
- Tablolardaki büyük harfli type adları `desen::` namespace'indedir: `Point`, `Rect`, `TextRange`, `SpaceRef`, `Modifiers`, `PointerButton`, `PointerType`, `ResizeZone`, `SwipeDirection`, `DropKind`, `Cursor` ve `Paint`. Tanımları [05-expressions-types-functions](../05-expressions-types-functions.md) §4'tedir; `TextRange` ve `Paint`'in alanlarının anlamı [02-appearance-content](02-appearance-content.md)'tedir. `Cursor`'ın üyeleri aşağıdaki alternative'lerdir.
- Büyük harfli sabit adları (SLOP, LONG_PRESS …) [07-runtime](../07-runtime.md) §17'nin engine sabitleridir. İşletim sisteminin bir kullanıcı ayarına karşılık gelenler (MULTI_CLICK, CARET_BLINK, WHEEL_LINE gibi) sadece fallback'tir (Platform hissi). Kodlar [10-diagnostics](../10-diagnostics.md)'te tanımlıdır.
- `mod`, `responsive.platform.os` `macos` ya da `ios` iken `cmd`, diğer platformlarda `ctrl`'dir.
- Satırlar ölçek adı yazmaz; sayı, uzunluk, açı ve renk seçenekleri `token T` ile package'ın type'ı uyan token'larıdır ([00-model](00-model.md) §15.2, §15.4). Options'taki `steps …` literal'leri geçici yer tutuculardır, normatif default değildir; notes'ta "`steps` geçicidir" diye ayrıca işaretlenen satırlar zoom, rotasyon adımı ve `max-length`'tir. Token'sız bir package'a sunulacak default değerler tek açık sorudur ve [00-model](00-model.md) §15.4'tedir.

---

## Evrensel davranışlar

Bilgisayar kullanmanın evrensel yolları capability'lerin yerleşik davranışıdır ([decisions.md](../../decisions.md) #15, [06-behavior](../06-behavior.md) §9). Bir thing aşağıdaki satırı aldığında davranış kendiliğinden gelir; tasarımcı onu tasarlamaz, açmaz ve ayarlamaz. Uygulama ona sıradan handler satırlarıyla tepki verebilir, ya da tetikleyen event'in handler değerinde `prevent` ile o event için iptal edebilir. Varsayılan her zaman platformun evrensel davranışıdır. Effectively disabled ya da effectively görünmez bir thing'de bu davranışlar çalışmaz ([01-geometry-layout](01-geometry-layout.md) Kural E1, E2). Satırlardaki `conventions` etiketi bu kimliklere bağlanır; son kolon davranışın kuralının yeridir. C19–C22'nin kuralları [04-state-logic-data](04-state-logic-data.md)'dadır.

| # | Capability: onu getiren satır | Built-in davranışlar | Kurallar |
|---|---|---|---|
| C1 | Focus: effective `interaction.focus.focusable` true | Tab ve shift+Tab onu Tab sırasında bulur. Onun ya da focusable olmayan bir descendant'ının üstünde primary bir mouse ya da pen press'i veya bir touch tap'i onu odaklar. Odaktayken ve bir text input ya da scroller değilken activation tuşları (Enter ve Space; platform başına liste ve zamanlama [06-behavior](../06-behavior.md) §6.7'de) ona `type: keyboard` ile bir `interaction.pointer.click` dispatch eder. Menu ve shift+F10 ona `interaction.pointer.context` dispatch eder. Pointer press'inin yaptığı dışındaki her focus hareketi onu scroll eden ancestor'larında gösterir. `interaction.focus.focus-visible` klavye hareketlerinde true olur; ring'i tasarım çizer. | [06-behavior](../06-behavior.md) §6.7, §7; P1 |
| C2 | Roving focus: `interaction.focus.focus-scope.navigation` set | Ok tuşları focus'u üyeler arasında Tab sırasıyla taşır (yatay oklar `rtl`'de aynalanır, `grid` geometriye göre taşır); Home ve End ilk ve son üyeye gider; `wrap` döngü yapar; disabled üyeler atlanır; bütün scope, `entry` üyesinden girilen tek bir Tab durağıdır. | [06-behavior](../06-behavior.md) §7.10 |
| C3 | Typeahead: `interaction.focus.focus-scope.typeahead: true` | Yazdırılabilir tuşlar TYPEAHEAD_RESET'ten sonra boşalan bir arama tamponunda toplanır ve focus, accessible name'i onunla başlayan üyeye gider. | [06-behavior](../06-behavior.md) §7.11 |
| C4 | Focus trap: `interaction.focus.focus-scope.trap: true`; `open` ile açılan her layer root'u | Tab ve shift+Tab subtree içinde döner. `open` ile açılan bir layer root'u ayrıca açılışta autofocus alır ve kapanınca focus'u geri getirir. | [06-behavior](../06-behavior.md) §7.6, §7.10 |
| C5 | Focus scope: aktif bir `interaction.focus.focus-scope` | Scope'a bir bütün olarak giren focus `entry`'ye gider. Scope, focus içindeyken kapanınca focus `restore`'a, yoksa en yakın focusable ancestor'a gider. | [06-behavior](../06-behavior.md) §7.5, §7.10 |
| C6 | Seçim: scope'ta `manipulation.selection.mode`; her item'da `manipulation.selectable: true` ve bir `identity.id` | Bir item'daki press (mouse, pen) ya da tap (touch) onu seçer; mod toggle eder; shift anchor'dan aralığı seçer; mod+shift aralığı ekler; `multiple` modda seçili bir item'daki düz press sadece click'inde yeniden seçer, böylece bir grup sürüklenebilir. Space ve Enter odaktaki item'ı seçer ya da toggle eder; mod+a `multiple` modda her enabled item'ı seçer. Roving focus ile shift+oklar aralığı uzatır ve `follows-focus` yeni odaklanan item'ı seçer. | M3 |
| C7 | Taşıma: `manipulation.movable.axis` set | Primary bir sürükleme `start`, `move` ve `end` bildirir. Odaktaki thing'de ok tuşları onu MOVE_KEY_STEP, shift ile MOVE_KEY_STEP_SHIFT kadar taşır. Escape iptal eder. Autoscroll çalışır. Bir jest ya da bir tuşun repeat dizisi tek history adımıdır. | M1 |
| C8 | Resize: `manipulation.resizable.axis` set | Resize cursor'lı kenar ve köşe zone'ları (RESIZE_ZONE); bir zone'daki sürükleme bildirir; Escape iptal eder; autoscroll çalışır. | M1, P3 |
| C9 | Döndürme: `manipulation.rotatable.enabled: true` | `rotate` cursor'lı köşe zone'ları (ROTATE_ZONE); iki temaslı touch ve trackpad rotasyonu; shift snapping'i tersine çevirir; Escape iptal eder. | M1, P3 |
| C10 | Drag source: `manipulation.draggable.effect` set | SLOP'u geçen primary bir sürükleme ya da LONG_PRESS ile kaldırılan bir touch teması, preview'u ve effect cursor'ıyla bir sürükleme başlatır; Escape iptal eder; autoscroll çalışır; pencereden çıkınca metin ya da dosya taşıyan bir platform drag'i olarak sürer. | M2, P3 |
| C11 | Drop target: `manipulation.droppable.accepts` boş değil | In-app sürüklemeleri, diğer app'lerden dosyaları ve düz metni alır; target iken `drag-over` okur. | M2 |
| C12 | Yeniden sıralama: `manipulation.reorderable.scope` set | Children canlı bir boşlukla yeni konumlara sürüklenir (touch'ta bir lift'ten sonra); alt+ok tuşları odaktaki bir child'ı taşır; Escape iptal eder; autoscroll çalışır. | [06-behavior](../06-behavior.md) §5.6 |
| C13 | Clipboard: her package, satırsız | mod+c, mod+x, mod+v, platformun Edit menüsü ve text'in edit menüsü (P7) clipboard event'lerini dispatch eder. Default'ları odaktaki input'un seçimini ya da pencerenin text seçimini kopyalar, düzenlenmekte olan bir input'ta keser ve yapıştırır. | M4, P7 |
| C14 | Scroller: `scroll.scrollable: true` | Wheel ve trackpad scroll'u (shift dikey wheel'i yatay yapar); momentum fling'li touch pan'ı; `macos` ve `ios`'ta overscroll bounce'u; dıştaki scroller'lara zincirleme; sürüklenebilir thumb'lı ve track sayfalamalı bir scrollbar; ok, PageUp, PageDown, Space, shift+Space, Home ve End tuşları; snapping; scroll anchoring; odaktaki descendant'ı gösterme; jestler sırasında autoscroll; assistive scroll action'ları. | S1–S13; [06-behavior](../06-behavior.md) |
| C15 | Zoom: bir scroller'da `scroll.zoom.max` `scroll.zoom.min`'in üstünde | Pinch ve ctrl ya da cmd basılıyken wheel, `scroll.zoom.origin` etrafında zoom yapar. | S6, S8 |
| C16 | Sürükleyerek pan: bir scroller'da `scroll.pan.drag` boş değil | Primary ya da middle bir sürükleme, listelendiği gibi pan eder; `space` ile Space'i basılı tutmak pan'ı kurar ve cursor önce `grab`, sonra `grabbing` gösterir. | S8, P3; [06-behavior](../06-behavior.md) §6.6 |
| C17 | Text input: `input.type` `line` ya da `multiline` | Yazma ve IME; platformun caret hareketi, seçim ve silme tuşları; pointer ile caret yerleştirme, kelime ve paragraf seçimi, sürükleyerek seçim ve touch seçim tutamaçları; tümünü seç; kopyala, kes ve yapıştır; `interaction.pointer.context`'te ve touch long-press'te platformun edit menüsü (P7); kendi undo ve redo'su; Enter bir `line` input'u commit eder ve bir `multiline` input'ta satır kırar; input'tan ayrılmak commit eder; Tab focus'u taşır ve hiç eklemez; kendi metin kaydırması ve caret'i gösterme; `keyboard-type`, `autocomplete` ve `secure-entry` ile ekran klavyesi oturumu; platformun ayarıyla yanıp sönen bir caret (Platform hissi). `focusable: auto` true'ya çözülür, `auto` cursor `i-beam`'dir ve odaktayken `focus-visible` true'dur. | I1–I10, P7 |
| C18 | Seçilebilir text ve link'ler: `content.text.selection.enabled: true`; `content.text.runs`'taki link run'ları | Pointer ile text seçimi, tümünü seç ve kopyala; `interaction.pointer.context`'te ve touch long-press'te platformun edit menüsü (P7); link run'ları Enter ya da click ile aktive olan Tab duraklarıdır. | [02-appearance-content](02-appearance-content.md) TX12, TX13; P7 |
| C19 | History tuşları: bir `state.history` declaration'ı | mod+z `undo`'yu, mod+shift+z (`windows`'ta ctrl+y de) `redo`'yu, tuşun gittiği thing'in adımı olan en yakın `state.history`'sinde çalıştırır. | [04-state-logic-data](04-state-logic-data.md) B1 |
| C20 | Overlay Escape'i: `open` ile açılan her layer root'u | Top layer bir overlay iken zincirde tüketilmemiş bir Escape `navigation.back` dispatch eder; onun default'u overlay'i kapatır. | [04-state-logic-data](04-state-logic-data.md) B2; [06-behavior](../06-behavior.md) §9.4 |
| C21 | Geri istekleri: destination stack'i (`navigation.back` satırı) | Platformun geri input'u (Android geri tuşu ve hareketi, native iOS'ta kenardan kaydırma, tarayıcı geri tuşu, mouse back button'ı) `navigation.back` dispatch eder; default'u top overlay'i kapatır, yoksa top destination'ı pop eder, yoksa isteği platforma bırakır. | [04-state-logic-data](04-state-logic-data.md) B3 |
| C22 | Route adresleri: `navigation.route` | Web shell'in adres çubuğu en üstteki destination'ın route'unu gösterir; gelen link'ler ve tarayıcının ileri tuşu eşleşen screen'i açar. İptal edilmez. | [04-state-logic-data](04-state-logic-data.md) B4, N1–N3 |

**Platform hissi.** Convention'lar platformu izler ([decisions.md](../../decisions.md) #15):
- **Tuşlar.** Convention tuşları platformun ve shell'in tuşlarıdır: web shell tarayıcıyı, native shell'ler işletim sistemini izler. C1'in activation tuşları [06-behavior](../06-behavior.md) §6.7'de, metin düzenleme tuşları I3'tedir.
- **Kullanıcı ayarları.** İşletim sisteminin kullanıcı ayarları (çift tıklama aralığı, tuş tekrarı, caret yanıp sönmesi, scroll satır boyu gibi) ortam mesajıyla gelir. Değerler message akışında taşındığı için replay'ler deterministik kalır. Engine sabitleri sadece fallback'tir ([09-engine-publish-security](../09-engine-publish-security.md) §4.5, [07-runtime](../07-runtime.md) §17).
- **Ayarlanamayan his.** Platform hissini değiştiren davranışlar satır değildir, engine davranışıdır:
  - **Caret.** Odaktaki bir text input'un caret'i platformun ayarına göre yanıp söner (fallback CARET_BLINK); ayar yanıp sönmeyi kapatıyorsa caret sürekli yanar (C17).
  - **Momentum.** Bırakılan bir touch fling'i MOMENTUM'a göre kaymaya devam eder; trackpad momentum'u shell'in bildirdiği momentum input'larıyla gelir (S8). `scroll.momentum` bu kaymayı okuyan bir readout'tur (C14).
  - **Overscroll.** `responsive.platform.os` `macos` ya da `ios` iken touch, trackpad ve momentum scroll'u bir kenarı OVERSCROLL_BOUNCE'a göre geçer, sonra yaylanarak geri döner; diğer platformlarda scroll kenarda durur (C14). Web shell her wheel input'unu `source: mouse` olarak gönderdiği için web'de wheel scroll'u kenarda durur ([09-engine-publish-security](../09-engine-publish-security.md) §4.4 madde 3).
- **Tasarım seçimleri.** Tasarım düzeyindeki seçimler satır olarak kalır: `scroll.overscroll.chain` ve `scroll.scrollbar.visibility`.

---

## 07 · INTERACTION

### Pointer

| path | class | type | default | options | notes |
|---|---|---|---|---|---|
| `interaction` | group | — | — | — | Domain: pointer, jest ve klavye input'u, focus ve cursor. Shorthand'i yok. |
| `interaction.pointer` | group | — | — | — | Shorthand'i yok. Mouse, pen, touch ya da assistive teknolojiden gelen input. Event'ler ve readout'lar primary pointer'ı izler: mouse, pen ya da ilk touch teması; diğer temaslar sadece `interaction.gesture`'ı besler. Hit-testing, dispatch target'ları, capture, iptal ve gesture claim'leri [06-behavior](../06-behavior.md) §4.12, §5'tedir. |
| `interaction.pointer.click` | handler | `action \| list<action>` | — | actions | payload `{ position: (space: SpaceRef) → Point, delta: (space: SpaceRef) → Point, button: PointerButton, type: PointerType, pressure: number, modifiers: Modifiers, target: thing, over: thing?, count: number }`. bubbles yes; builtins: click'in altındaki bir link run için `content.text.link` dispatch etmek ([02-appearance-content](02-appearance-content.md)), M3'ün click anındaki yeniden seçimi; activation yes. Claim ve iptal olmadan biten bir primary press ve release ([06-behavior](../06-behavior.md) §5.7). Sadece primary button. `count` 1'den başlar ve MULTI_CLICK içinde artar; `delta` press'ten beri hareket. Activation tuşları (C1) ve assistive `activate` da onu dispatch eder (P1). |
| `interaction.pointer.double-click` | handler | `action \| list<action>` | — | actions | payload `{ position: (space: SpaceRef) → Point, delta: (space: SpaceRef) → Point, button: PointerButton, type: PointerType, pressure: number, modifiers: Modifiers, target: thing, over: thing?, count: number }`, `click`'teki gibi. bubbles yes; builtins —; activation yes. `count`'u 2 olan bir `click`'ten hemen sonra dispatch edilir; iki click de ayrıca dispatch edilir. Kelime seçimi `count`'u 2 olan press'e aittir (I3). |
| `interaction.pointer.hover` | handler | `action \| list<action>` | — | key `enter`, `leave`; actions | arguments `(phase: enter \| leave = enter)`. payload `{ position: (space: SpaceRef) → Point, type: PointerType, pressure: number, modifiers: Modifiers, target: thing }`. bubbles no; builtins —; activation no. Bu thing'in `hovered`'ı değişti: true olunca `enter`, false olunca `leave`. `hovered`'ı değişen her thing kendi event'ini alır; önce leave'ler en derinden, sonra enter'lar en dıştan ([06-behavior](../06-behavior.md) §4.13). |
| `interaction.pointer.press` | handler | `action \| list<action>` | — | key enum primary, secondary, middle, back, forward ve `none`; actions | arguments `(button: PointerButton? = primary)`. payload `{ position: (space: SpaceRef) → Point, button: PointerButton, type: PointerType, pressure: number, modifiers: Modifiers, target: thing, over: thing?, count: number }`. bubbles yes; builtins, primary bir mouse ya da pen press'inde: focus (C1), pointer seçimi (M3), caret yerleştirme ve text seçiminin başlangıcı (I3, [02-appearance-content](02-appearance-content.md)), gesture claim'lerinin kurulması; bir touch press'inde: sadece gesture claim'lerinin kurulması; bir `back` press'inde: `navigation.back` follow-up'ı (C21); activation yes. Bir button indi ya da bir touch veya pen teması başladı. Press pointer'ı capture eder ([06-behavior](../06-behavior.md) §5.3). `count` bu press'in başlattığı click sayısıdır. `prevent` press dizisinin bütün built-in'lerini, release ve click anındakiler dahil, iptal eder. |
| `interaction.pointer.release` | handler | `action \| list<action>` | — | key enum primary, secondary, middle, back, forward ve `none`; actions | arguments `(button: PointerButton? = primary)`. payload `{ position: (space: SpaceRef) → Point, delta: (space: SpaceRef) → Point, button: PointerButton, type: PointerType, pressure: number, modifiers: Modifiers, target: thing, over: thing?, cancelled: boolean, moved: boolean }`. bubbles yes; builtins —; activation matching-press. Basılan button ya da temas kalktı, ya da press iptal edildi (`cancelled: true`). Pointer nerede olursa olsun capture target'ına gider. `delta` press'ten beri hareket; `moved`, dizi SLOP'u geçtiyse true'dur. |
| `interaction.pointer.move` | handler | `action \| list<action>` | — | actions | payload `{ position: (space: SpaceRef) → Point, delta: (space: SpaceRef) → Point, type: PointerType, pressure: number, modifiers: Modifiers, target: thing, over: thing? }`. bubbles yes; builtins —; activation no. Pointer thing'in üstünde hareket etti, ya da bu thing veya bir descendant'ı capture'ı tutarken herhangi bir yerde. Move'lar pointer başına frame'de bire birleşir ve `delta` onların toplamıdır. |
| `interaction.pointer.wheel` | handler | `action \| list<action>` | — | actions | payload `{ position: (space: SpaceRef) → Point, wheel: Point, modifiers: Modifiers, type: PointerType, target: thing, over: thing? }`. bubbles yes; builtins: scroll, ve ctrl ya da cmd basılıyken zoom (S8); activation no. Bir mouse wheel'i ya da iki parmaklı bir trackpad scroll'u. `wheel` px cinsinden bir `Point`'tir ve içeriğin sonuna doğru pozitiftir; bir satır WHEEL_LINE, bir sayfa WHEEL_PAGE'dir. |
| `interaction.pointer.context` | handler | `action \| list<action>` | — | actions | payload `{ position: (space: SpaceRef) → Point, button: PointerButton, type: PointerType, modifiers: Modifiers, target: thing, over: thing? }`. bubbles yes; builtins: text input'ta ve seçilebilir text'te platformun edit menüsü (P7); activation yes. Bir context menü isteği: bir secondary press (follow-up task olarak, yeniden hit-test edilir), `prevent` edilmemiş bir touch ya da pen `long-press`'i, ya da context tuşu, Menu veya shift+F10; context tuşu `type: keyboard` ile odaktaki thing'i alt-başlangıç köşesinde hedefler ([06-behavior](../06-behavior.md) §5.9). |
| `interaction.pointer.position` | readout | `(space: SpaceRef) → Point?` | `none` | read; `space`: enum screen, viewport, world, local ve things | Primary pointer'ın o space'teki şu anki yeri. Pointer yokken `none`: hover eden mouse ya da pen yok, temas yok, ya da pointer capture olmadan pencerenin dışında. Capture sürerken pencere dışındaki konumları da bildirir. Aynı adlı payload alanı `event.position(space)` ise optional olmayan bir `Point`'tir (Okuma). |
| `interaction.pointer.delta` | readout | `(space: SpaceRef) → Point` | `{ x: 0, y: 0 }` | read; `space`: `position`'daki gibi | Son dispatch edilen move'un hareketi, vektör olarak çevrilmiş. Aynı adlı payload alanı `event.delta(space)` de optional olmayan bir `Point`'tir; anlamı her event'in satırındadır (Okuma). |
| `interaction.pointer.button` | readout | `PointerButton?` | `none` | read | Şu an basılı button: birden çoğu basılıysa `PointerButton` sırasındaki ilki; hiçbiri basılı değilse `none`. Bir payload'da inen ya da kalkan button'dır. |
| `interaction.pointer.type` | readout | `PointerType` | `mouse` | read | Son pointer input'unun türü. `keyboard` tuşlarla, `assistive` assistive teknolojiyle yapılan click'leri ve context'leri işaretler (P1). |
| `interaction.pointer.pressure` | readout | `number` | `0` | read | `range 0..1`. Pen ya da touch donanım basıncını bildirir; mouse bir button basılıyken 0.5, değilken 0 bildirir; sentezlenmiş event'ler 0 bildirir. |
| `interaction.pointer.hovered` | readout | `boolean` | `false` | read | Bir mouse ya da hover eden bir pen bu thing'i ya da bir descendant'ını hit-test ettiği sürece true: passthrough, clipping ve `z` sayılır ([06-behavior](../06-behavior.md) §4.12). Touch hiç hover etmez. Disabled bir thing false okur. |
| `interaction.pointer.pressed` | readout | `boolean` | `false` | read | `captured` true iken ve pointer'ın şu anki konumunda hit-test edilen en derin thing bu thing ya da bir descendant'ı iken true: ayrılınca false, geri gelince yine true. Disabled bir thing'de ve bir iptalden sonra false. Tuşlar onu hiç set etmez. |
| `interaction.pointer.captured` | readout | `boolean` | `false` | read | Capture target'ı bu thing ya da bir descendant'ı olan primary bir press'ten o capture bitene kadar, pointer nerede olursa olsun true. Klavye ve assistive aktivasyon onu hiç set etmez. Disabled bir thing false okur. |
| `interaction.pointer.approaching` | readout | `boolean` | `false` | read | Primary pointer thing'in dışındayken ve ona doğru hareket ederken true (P6). Layout görmemiş, culled ya da effectively görünmez bir thing false okur. |
| `interaction.pointer.passthrough` | leaf | `boolean` | `false` | bool | `no-anim`. Hit-testing thing'in kendisini atlar; event'ler, hover ve cursor altındakine gider; children'ı yine hit-test edilir. Miras alınmaz. |

### Gesture

| path | class | type | default | options | notes |
|---|---|---|---|---|---|
| `interaction.gesture` | group | — | — | — | Shorthand'i yok. Touchscreen ve trackpad jestleri. Bir jestin target'ı, jest başladığında temasının ya da iki temasın merkezinin altında vurulan en derin thing'dir. İki temasın tanınması [06-behavior](../06-behavior.md) §5.8'dedir. |
| `interaction.gesture.tap` | handler | `action \| list<action>` | — | actions | payload `{ position: (space: SpaceRef) → Point, type: PointerType, count: number, modifiers: Modifiers, target: thing }`. bubbles yes; builtins, sadece touch'ta: focus (C1), pointer seçimi (M3), caret yerleştirme (I3); activation yes. Claim ve long-press olmadan biten bir touch ya da pen teması. Aynı temasın `click`'inden hemen önce dispatch edilir. `count` MULTI_CLICK içinde artar. |
| `interaction.gesture.long-press` | handler | `action \| list<action>` | — | actions | payload `{ position: (space: SpaceRef) → Point, type: PointerType, target: thing }`. bubbles yes; builtins: `context` follow-up'ı, text input'ta ve seçilebilir text'te edit menüsüyle (P7); activation yes. SLOP içinde LONG_PRESS kadar tutulan bir touch ya da pen teması. Seçilebilir text'te önce kelime seçilir. Bir drag source'ta ya da bir reorderable'ın child'ında temas bunun yerine sürüklemeyi kaldırır ve `long-press` dispatch edilmez ([06-behavior](../06-behavior.md) §5.8). Temas sonra tap ya da click üretmez. |
| `interaction.gesture.swipe` | handler | `action \| list<action>` | — | actions | payload `{ position: (space: SpaceRef) → Point, direction: SwipeDirection }`. bubbles yes; builtins —; activation no. SWIPE eşiklerini geçerek biten tek temaslı bir touch sürüklemesi, ya da shell'in bildirdiği bir trackpad swipe'ı. `direction` fiziksel bir `SwipeDirection`'dır; `position` swipe'ın başladığı yerdir. Sürüklemenin yaptığı scroll kalır. |
| `interaction.gesture.pinch` | handler | `action \| list<action>` | — | key enum change, start, end; actions | arguments `(phase: change \| start \| end = change)`. payload `{ position: (space: SpaceRef) → Point, scale: number }`. bubbles yes; builtins: zoom (C15, S6); activation no. İki temaslı bir touch pinch'i ya da bir trackpad pinch'i. `scale` `start`'tan beri birikir, `start`'ta 1'dir; `position` merkezdir. |
| `interaction.gesture.rotate` | handler | `action \| list<action>` | — | key enum change, start, end; actions | arguments `(phase: change \| start \| end = change)`. payload `{ position: (space: SpaceRef) → Point, angle: angle }`. bubbles yes; builtins: en yakın `manipulation.rotatable` ancestor-or-self'i sürmek (M1); activation no. İki temaslı bir touch rotasyonu ya da bir trackpad rotasyonu. `angle` `start`'tan beri birikir ve saat yönünde pozitiftir. |

### Keyboard

| path | class | type | default | options | notes |
|---|---|---|---|---|---|
| `interaction.keyboard` | group | — | — | — | Shorthand'i yok. Donanım ya da ekran klavyesinden input. Yönlendirme, key adları, chord'lar, eşleşme ve built-in key zinciri [06-behavior](../06-behavior.md) §6'dadır. IME composition'ının tükettiği tuşlar hiç dispatch edilmez. |
| `interaction.keyboard.key` | handler | `action \| list<action>` | — | key `none`, [06-behavior](../06-behavior.md) §6.2'nin adlandırılmış tuşları, `ArrowStart`, `ArrowEnd`, karakter tuşları (boşluk, `+` ve `A`–`Z` dışındaki yazdırılabilir ASCII), `plus`; sonra enum press, release; actions | arguments `(name: text? = none, phase: press \| release = press)`. [06-behavior](../06-behavior.md) §6.2'nin key adları dışındaki bir ad D2108'dir; `ArrowStart` ve `ArrowEnd` işleyen thing'in effective `layout.direction`'ına göre çözülür. payload `{ key: text, physical: text, text: text?, modifiers: Modifiers, repeat: boolean }`. bubbles yes; builtins, press için [06-behavior](../06-behavior.md) §6.6'nın bütün built-in zinciri, sırasıyla: text düzenleme ve line commit (I3, I4), history tuşları (C19), link aktivasyonu (C18), Tab dolaşımı (C1, C4), manipulation tuşları (M1, C12), Space pan kurulumu (C16), focus-scope tuşları (C2, C3), activation ve seçim tuşları (C1, M3), pencere text seçiminde mod+a (C18), clipboard chord'ları (M4), context tuşu (C1), scroll tuşları (S9) ve overlay Escape'i (C20); release için Space aktivasyonu (C1); activation: press için yes, Escape ve modifier tuşları hariç; release için matching-press. Bir tuş indi (auto-repeat'ler dahil, `repeat: true`) ya da kalktı. |
| `interaction.keyboard.shortcut` | handler | `action \| list<action>` | — | key bir chord: `mod`, `cmd`, `ctrl`, `alt`, `shift`'ten, `mod`'u hiç `cmd` ya da `ctrl` ile eşlemeyen ve bu sırayla yazılan bir modifier kümesi, sonra `none` ve modifier tuşları dışında `key`'deki gibi bir key adı; actions | arguments `(chord: text)`. Chord zorunludur: path tek başına D2701'dir; bozuk bir chord D2108'dir. payload `{ key: text, physical: text, text: text?, modifiers: Modifiers, repeat: boolean }`. bubbles yes; builtins: aynı press'in key zinciri; activation: bir `key` press'i gibi. Basılı modifier kümesi chord'unkine eşit olan bir press ya da auto-repeat; `key` ile aynı dispatch'te eşleşir ([06-behavior](../06-behavior.md) §6.3). |
| `interaction.keyboard.composition` | handler | `action \| list<action>` | — | key enum start, update, end; actions | arguments `(phase: start \| update \| end = start)`. payload `{ text: text }`. bubbles yes; builtins — (composition iptal edilemez); activation inherit (`compose-end`'den gelen `end` bir activation task'ındadır, `compose` ve `compose-cancel`'dan gelenler değildir; [06-behavior](../06-behavior.md) §4.9). Odaktaki text input'ta IME composition'ı: `text`, `start` ve `update`'te preedit'tir, `end`'de commit edilen metindir; composition iptal edildiyse `""`. |
| `interaction.keyboard.modifiers` | readout | `Modifiers` | `{ shift: false, alt: false, ctrl: false, cmd: false, mod: false }` | read | Şu an basılı modifier tuşları. Global: her thing aynı değeri okur. Aynı zamanda bir payload alanıdır. |
| `interaction.keyboard.held` | readout | `list<text>` | `[]` | read | Şu an basılı tuşların adları, basılma sırasıyla. Global. |

### Focus

| path | class | type | default | options | notes |
|---|---|---|---|---|---|
| `interaction.focus` | group | — | — | — | Shorthand'i yok. Klavye focus'u. Pencerede, gömülü package'lar dahil, en çok bir thing odaktadır. Focus ve seçim ayrıdır. Focus istekleri ve sıraları, Tab sırası, gösterme, modality ve layer focus'u [06-behavior](../06-behavior.md) §7'dedir. |
| `interaction.focus.focusable` | leaf | `boolean \| auto` | `auto` | enum auto; bool | `eff`, `no-anim`. Effective değer: thing'in şu an focus alıp alamayacağı. `auto`, `input.editable`'ı true olan bir text input için true, diğerleri için false'tur. Hiçbir zaman focusable olmayanlar: disabled, görünmez, unmount olmuş ya da exit oynayan bir thing, ve top layer'ın altındaki bir layer'daki thing. conventions C1. |
| `interaction.focus.autofocus` | leaf | `boolean` | `false` | bool | `no-anim`. Thing mount olduğunda ya da görünür olduğunda focus ister; bu isteklerin sırası [06-behavior](../06-behavior.md) §7.2'dedir. |
| `interaction.focus.focus-order` | leaf | `number` | `0` | steps 0'dan kardeş sayısı − 1'e; token number | `no-anim`. Kardeşler arasında Tab sırası: artan, eşitlikte child sırası; her child'ın subtree'si bir sonraki child'dan önce bütün olarak. Hiçbir zaman global değildir; `layout.child.order`, `z` ve transform'lar onu hiç değiştirmez. |
| `interaction.focus.focus-scope` | group | — | — | — | Shorthand'i yok. `activators: trap, navigation, typeahead, entry, restore`. Group aktifken thing bir focus scope'tur. Üyeleri, kendileri sayılmadan en yakın focus-scope ancestor'ı bu thing olan focusable thing'lerdir; üyelik template ve slot sınırlarından geçen mounted tree'yi izler. conventions C5. |
| `interaction.focus.focus-scope.trap` | leaf | `boolean` | `false` | bool | `no-anim`. Focus scope'un içindeyken Tab ve shift+Tab subtree'sinin Tab duraklarında döner. Trap kendiliğinden focus almaz ve diğer her focus isteği onu geçer. conventions C4. |
| `interaction.focus.focus-scope.navigation` | leaf | `(horizontal-arrows \| vertical-arrows \| arrows \| grid)?` | `none` | enum horizontal-arrows, vertical-arrows, arrows, grid | `no-anim`. Ok tuşları, Home ve End focus'u üyeler arasında taşır ve scope tek bir Tab durağı olur. Her değerin hareketi [06-behavior](../06-behavior.md) §7.10'dadır. conventions C2. |
| `interaction.focus.focus-scope.wrap` | leaf | `boolean` | `false` | bool | `no-anim`. Ok navigasyonu son üyeden ilkine ve geri devam eder; Home, End ya da `grid` için hiç. `navigation` olmadan etkisizdir (D2105). |
| `interaction.focus.focus-scope.typeahead` | leaf | `boolean` | `false` | bool | `no-anim`. Yazmak focus'u accessible name'ine göre bir üyeye taşır. conventions C3. |
| `interaction.focus.focus-scope.entry` | leaf | `first \| last \| selected \| last-focused` | `first` | enum first, last, selected, last-focused | `no-anim`. Focus scope'a bir bütün olarak girdiğinde focus'u alan üye. `first` ve `last` Tab sırasındadır; `selected`, `manipulation.selected`'ı true olan, Tab sırasındaki ilk üyedir; `last-focused`, bu scope instance'ında en son focus'u alan üyedir. Seçilen üye yoksa ya da focusable değilse ilk üye. |
| `interaction.focus.focus-scope.restore` | leaf | `thing \| previous \| skip` | `previous` | enum previous, skip; things | `no-anim`. Scope, focus içindeyken kapandığında focus'un gittiği yer: `previous`, focus scope'a en son girmeden hemen önce odakta olan thing'dir; bir thing o thing'dir; `skip` [06-behavior](../06-behavior.md) §7.5'in bir sonraki fallback'ine geçer. Gitmiş ya da focusable olmayan bir hedef atlanır. `none` veren bir ifade leaf'i atanmamış bırakır; leaf bir sonraki kaynağına, o da yoksa `previous`'a düşer ([00-model](00-model.md) §6.1). |
| `interaction.focus.focused` | leaf | `boolean` | `false` | bool; lvalue boolean | `no-anim`. `bind edge`: focus alamayan bir thing'de `true`, `false` olur. Effective değer: thing'in şu an odakta olup olmadığı; disabled bir thing false okur. Bir lvalue ile: true'ya değişim thing'i odaklar, thing odaktayken false'a değişim focus'u temizler ve her focus değişimi sync step ile geri yazılır ([07-runtime](../07-runtime.md) §7.4). Başka bir ifadeyle: değerinin her değişimi focus'u aynı biçimde taşır ve hiçbir şey yazılmaz. |
| `interaction.focus.focus-visible` | readout | `boolean` | `false` | read | Thing odaktayken ve şunlardan biri tutarken true: focus hareketi keyboard modality'sindeki bir task'ta yapıldı; modality o zamandan beri keyboard oldu; thing `input.editable`'ı true olan bir text input'tur; ya da odaktaki link run'ı uygundur ([06-behavior](../06-behavior.md) §7.7). Engine ring çizmez; tasarım bunu okur. |
| `interaction.focus.focus-within` | readout | `boolean` | `false` | read | Thing ya da bir descendant'ı odaktayken true; template içleri, slot fill'leri, fixed thing'ler ve içinde host edilen gömülü bir package sayılır. Disabled bir thing false okur. |

### Cursor

| path | class | type | default | options | notes |
|---|---|---|---|---|---|
| `interaction.cursor` | mode-group | `Cursor` | `auto` | enum of `Cursor` | `eff`, `no-anim`. `alternatives: auto, default, pointer, i-beam, vertical-i-beam, crosshair, move, grab, grabbing, not-allowed, wait, progress, help, context-menu, copy, alias, zoom-in, zoom-out, resize-horizontal, resize-vertical, resize-diagonal-down, resize-diagonal-up, resize-column, resize-row, rotate, hidden, custom`. Effective değer: çözülmüş cursor (P4), hiçbir zaman `auto` değildir. Sadece `custom`'ın configuration'ı vardır. Bir CSS cursor adı P2'nin fix-it'iyle D2406'dır. |
| `interaction.cursor.auto` | alternative | — | — | — | Logical parent'ın çözülmüş cursor'ı (P4). |
| `interaction.cursor.default` | alternative | — | — | — | Platformun oku. |
| `interaction.cursor.pointer` | alternative | — | — | — | İşaret eden el; link'ler ve kontroller için. |
| `interaction.cursor.i-beam` | alternative | — | — | — | Yatay metin ekleme. |
| `interaction.cursor.vertical-i-beam` | alternative | — | — | — | Dikey metin ekleme. |
| `interaction.cursor.crosshair` | alternative | — | — | — | Hassas seçim. |
| `interaction.cursor.move` | alternative | — | — | — | Bir şey taşınacak. |
| `interaction.cursor.grab` | alternative | — | — | — | Bir şey tutulabilir. |
| `interaction.cursor.grabbing` | alternative | — | — | — | Bir şey sürükleniyor. |
| `interaction.cursor.not-allowed` | alternative | — | — | — | Eylem burada izinli değil. |
| `interaction.cursor.wait` | alternative | — | — | — | Meşgul; input kabul edilmiyor. |
| `interaction.cursor.progress` | alternative | — | — | — | Meşgul; input yine kabul ediliyor. |
| `interaction.cursor.help` | alternative | — | — | — | Yardım var. |
| `interaction.cursor.context-menu` | alternative | — | — | — | Bir context menü var. |
| `interaction.cursor.copy` | alternative | — | — | — | Bırakma kopyalar. |
| `interaction.cursor.alias` | alternative | — | — | — | Bırakma link verir. |
| `interaction.cursor.zoom-in` | alternative | — | — | — | Yakınlaştırma. |
| `interaction.cursor.zoom-out` | alternative | — | — | — | Uzaklaştırma. |
| `interaction.cursor.resize-horizontal` | alternative | — | — | — | Sola ve sağa boyutlandırma. |
| `interaction.cursor.resize-vertical` | alternative | — | — | — | Yukarı ve aşağı boyutlandırma. |
| `interaction.cursor.resize-diagonal-down` | alternative | — | — | — | Sol üstten sağ alta boyutlandırma. |
| `interaction.cursor.resize-diagonal-up` | alternative | — | — | — | Sol alttan sağ üste boyutlandırma. |
| `interaction.cursor.resize-column` | alternative | — | — | — | Bir sütun ayırıcısını taşıma. |
| `interaction.cursor.resize-row` | alternative | — | — | — | Bir satır ayırıcısını taşıma. |
| `interaction.cursor.rotate` | alternative | — | — | — | Döndürme. |
| `interaction.cursor.hidden` | alternative | — | — | — | Cursor gösterilmez. |
| `interaction.cursor.custom` | alternative | — | — | — | Bir vector'den çizilen cursor. |
| `interaction.cursor.custom.image` | leaf | `vector?` | `none` | vectors | `no-anim`. Cursor görüntüsü, intrinsic boyutunda; aspect ratio'su korunarak 64 × 64 px'e sığacak kadar küçültülür. `none` ile shell `default` gösterir. |
| `interaction.cursor.custom.hotspot` | leaf | `Point` | `{ x: 0, y: 0 }` | record x: steps 0, 4, 8, 12, 16, 24, 32; y: aynı | `no-anim`. Görüntünün, sol üstünden px cinsinden, pointer konumunun karşılık geldiği noktası. |

### Interaction kuralları

**P1. Sentezlenmiş pointer event'leri.** Aktivasyon tuşlarının ürettiği `interaction.pointer.click` (C1) ile assistive teknolojinin `activate` action'ının ürettiği `press`, `release` ve `click` hit-test yapılmadan doğrudan thing'e gönderilir ve bubble eder. Payload'ları:
- `position`: thing'in settled `bounds(viewport)` dikdörtgeninin merkezi, istenen space'e çevrilmiş;
- `delta`: `{ x: 0, y: 0 }`; `button`: `primary`; `pressure`: 0; `count`: 1;
- `type`: tuşlardan geliyorsa `keyboard`, assistive teknolojiden geliyorsa `assistive`;
- `modifiers`: o anki modifier'lar; `target` ve `over`: thing'in kendisi;
- `release`'te `cancelled` ve `moved`: false.

Bu event'ler `pressed`'i ve `captured`'ı değiştirmez ve gesture claim başlatmaz. Assistive `press`'in built-in'lerinden sadece pointer selection çalışır; focus'u assistive istek zaten taşımıştır. Hangi tuşların click ürettiği, zamanlamaları ve assistive action'ların sırası [06-behavior](../06-behavior.md) §6.7, §8'dedir.

**P2. Cursor adları.** `Cursor`'ın üyeleri yukarıdaki alternative'lerin adlarıdır. CSS adları üye değildir; yazılmaları D2406'dır ve checker şu fix-it'i önerir:

| Yazılan | Fix-it |
|---|---|
| `ns-resize` | `resize-vertical` |
| `ew-resize` | `resize-horizontal` |
| `nwse-resize` | `resize-diagonal-down` |
| `nesw-resize` | `resize-diagonal-up` |
| `col-resize` | `resize-column` |
| `row-resize` | `resize-row` |
| `text` | `i-beam` |
| `vertical-text` | `vertical-i-beam` |
| `none` | `hidden` |

**P3. Etkin cursor.** Shell'in gösterdiği cursor'dır. Uygulanan ilk kural kazanır:
1. Süren bir jest kendi cursor'ını gösterir:

   | Jest | Cursor |
   |---|---|
   | resize | zone'un cursor'ı |
   | rotate | `rotate` |
   | scroll pan | `grabbing` |
   | reorder | `grabbing` |
   | text sürükleme-seçimi | `i-beam` |
   | sürükle-bırak, kabul eden bir target'ın üstünde ya da pencere dışında | effect `move` için `grabbing`, `copy` için `copy`, `link` için `alias` |
   | sürükle-bırak, başka her yerde | `not-allowed` |
   | move (`manipulation.movable`) | capture target'ının çözülmüş cursor'ı |

2. Jest olmadan süren bir capture, capture target'ın çözülmüş cursor'ını gösterir.
3. Pointer'ın altındaki bir resize ya da rotate zone'u kendi cursor'ını gösterir (M1): kenarlarda `resize-horizontal` ya da `resize-vertical`, sol üst ve sağ alt köşelerde `resize-diagonal-down`, sağ üst ve sol alt köşelerde `resize-diagonal-up`, rotate zone'larında `rotate`.
4. Pointer, `scroll.pan.drag`'ı `space` içeren bir scroller'ın üstündeyken ve Space-pan armed iken ([06-behavior](../06-behavior.md) §6.6) cursor `grab`'dir.
5. Pointer'ın altındaki bir link run `pointer` gösterir.
6. Aksi halde hit-test'teki en derin thing'in çözülmüş `interaction.cursor`'ı gösterilir; hiçbir şey vurulmuyorsa `default`.

Touch pointer'ı cursor göstermez.

**P4. `auto`'nun çözümü.**
- `auto`, logical parent'ın çözülmüş cursor'ını alır. Template root'ları, slot fill'leri ve `fixed` thing'ler logical parent'ları üzerinden çözülür.
- `auto` iki durumda `i-beam` olur: text'i boş olmayan ve `content.text.selection.enabled` true olan bir thing'de, ve `input.editable`'ı true olan bir text input'ta.
- `auto`, bir screen root'unda ve `open` ile açılan bir layer root'unda `default` olur.
- Disabled bir thing'in cursor'ı yine uygulanır. Passthrough ve exit oynayan thing'ler hiç vurulmaz, dolayısıyla cursor belirlemez.

**P5. Shell'e giden cursor.**
- Core, etkin cursor değiştiğinde ve frame başına en çok bir kez shell'e cursor isteği gönderir. İstek symbol'ü taşır.
- `custom` için ve shell'in açılışta doğal olarak gösteremediğini bildirdiği her symbol için istek ayrıca küçük bir Frame ve screen px cinsinden bir hotspot taşır. Frame cursor'u o anki density'de, `custom.image`'dan ya da o symbol için engine'le gelen vector'den çizer; shell onu renderer'a rasterize ettirir. Engine sürümü her `Cursor` symbol'ü için tek bir vector sabitler.
- Mesajın biçimi [09-engine-publish-security](../09-engine-publish-security.md)'dedir.

**P6. `approaching`.** Konumlar viewport space'indedir; `now` task'ın zamanıdır. Q pointer'ın şimdiki konumu, t son pointer move input'unun zamanı, R thing'in `bounds(viewport)`'udur. Readout şunların hepsi tutarsa true'dur:
- bir pointer vardır ve Q, R'nin içinde değildir;
- `now − t < APPROACH_REST`;
- A ≠ Q. A, zamanı en çok `t − APPROACH_WINDOW` olan en son kayıtlı pointer konumudur; o kadar eski bir konum yoksa en eski kayıtlı konumdur. Engine son bir saniyenin pointer konumlarını tutar;
- A, R'nin içinde değildir;
- Q, köşeleri A, C1 ve C2 olan üçgenin içinde ya da üzerindedir.

C1 ve C2, R'nin A'ya bakan kenarının iki ucudur: A, R'nin solunda ya da sağındaysa ve R'ye yatay uzaklığı dikey uzaklığından küçük değilse sol ya da sağ kenar; aksi halde A R'nin üstündeyse üst kenar, altındaysa alt kenar.

Readout reaktif bir kaynaktır: her pointer move'da ve `t + APPROACH_REST` anında güncellenir. Engine bu son anı, readout'u mounted bir ifade okuduğu sürece bir clock task'ı olarak zamanlar. Pointer açık bir alt menüye doğru giderken bir menü satırı hover'la kendi alt menüsünü açmayı bu readout'la erteler.

**P7. Edit menüsü.** Text input'lar (C17) ve seçilebilir text (C18) platformun native edit menüsünü built-in olarak getirir ([decisions.md](../../decisions.md) #15); tasarımcı onu tasarlamaz.
- **Menü.** Shell platformun kendi edit menüsünü gösterir: secondary press'te ve context tuşunda bir context menüsü, touch long-press'te bir selection callout. Engine menü çizmez; shell sadece platform API'lerini kullanır. Request'ler ve shell tarafı [09-engine-publish-security](../09-engine-publish-security.md) §5.10'dadır.
- **Açılış.** Menü `interaction.pointer.context`'in ve touch `interaction.gesture.long-press`'in built-in'idir: text input'ta ve seçilebilir text'te bir context isteği ya da bir touch long-press onu açar ([06-behavior](../06-behavior.md) §4.1, §5.9). `context`'in tek built-in'i budur.
- **Komutlar.** Menüden seçilen kes, kopyala ve yapıştır M4'ün clipboard komutları olarak dispatch edilir; tümünü seç I3'teki gibi çalışır ([02-appearance-content](02-appearance-content.md) TX13).
- **İptal.** `interaction.pointer.context` ya da touch `long-press` değerindeki `prevent` menüyü o event için iptal eder.
- Başka her menü tasarlanır: örneğin bir paste button'ı metni `manipulation.clipboard.paste`'in `event.text`'inden okur ya da `system.clipboard.read`'i çağırır ([05-motion-responsive-system-structure](05-motion-responsive-system-structure.md)).

---

## 08 · MANIPULATION

| path | class | type | default | options | notes |
|---|---|---|---|---|---|
| `manipulation` | group | — | — | — | Shorthand'i yok. Domain: doğrudan manipülasyon. Built-in jestler thing'i hiç değiştirmez: event'ler ve readout'larla bildirir, sonucu tasarım yazar (M1). |
| `manipulation.draggable` | group | — | — | enum move, copy, link | `shorthand (move \| copy \| link)? → effect`. `activators: effect`. Bu thing'den, `manipulation.payload`'ı taşıyan sürükle-bırak (M2). Thing'i hiç taşımaz. `manipulation.draggable.axis` ve `.bounds` D2102'dir; fix-it `manipulation.movable.axis` ve `.bounds`'a gider. conventions C10. |
| `manipulation.draggable.effect` | leaf | `(move \| copy \| link)?` | `none` | enum move, copy, link | `no-anim`. Set edildiğinde thing bir drag source'tur. Effect, drop target'a ve diğer app'lere sürüklemenin ne demek olduğunu söyler; cursor onu gösterir (P3). Modifier tuşları onu hiç değiştirmez. |
| `manipulation.draggable.preview` | leaf | `snapshot \| hidden` | `snapshot` | enum snapshot, hidden | `no-anim`. `snapshot`: thing'in subtree'si DRAG_PREVIEW_OPACITY ile bir top overlay layer olarak yeniden boyanır, sürükleme başladığından beri pointer'la hareket eder ve hiç hit-test edilmez; thing yerinde kalır. `hidden`: pointer'ı hiçbir şey izlemez. |
| `manipulation.draggable.start` | handler | `action \| list<action>` | — | actions | payload `{ payload: any, position: (space: SpaceRef) → Point, modifiers: Modifiers }`. bubbles no; builtins —; activation no. Bu thing'den bir sürükleme başladı: bu thing'in claim ettiği, SLOP'u geçen primary bir sürükleme, ya da kaldırılıp hareket eden bir touch teması ([06-behavior](../06-behavior.md) §5.6, §5.8). |
| `manipulation.draggable.end` | handler | `action \| list<action>` | — | actions | payload `{ payload: any, position: (space: SpaceRef) → Point, dropped: boolean, target: thing? }`. bubbles no; builtins —; activation no. Sürükleme bitti. `dropped`, kabul eden bir drop target onu aldığında (`target` o thing'dir) ya da başka bir app onu platform drag'i olarak kabul ettiğinde (`target: none`) true'dur. Escape, bir iptal ya da başka her yerde bırakma `dropped: false` ve `target: none` verir. |
| `manipulation.droppable` | group | — | — | list of enum files, plain-text, payload | `shorthand list<DropKind> → accepts`. `activators: accepts`. Bu package'tan ve diğer app'lerden gelen sürüklemeler için bir drop target (M2). conventions C11. |
| `manipulation.droppable.accepts` | leaf | `list<DropKind>` | `[]` | list of enum files, plain-text, payload | `no-anim`. `files`: OS'tan dosyalar. `plain-text`: OS'tan, bir text seçiminden ya da bir text payload'ından metin. `payload`: bir in-app drag source'unun payload'ı. |
| `manipulation.droppable.drop` | handler | `action \| list<action>` | — | actions | payload `{ payload: any, files: list<file>, text: text?, position: (space: SpaceRef) → Point, source: thing?, modifiers: Modifiers }`. bubbles yes; builtins —; activation yes. Kabul edilen bir sürükleme bu drop target'ın üstünde bırakıldı. `payload` ve `source` in-app sürüklemelerde set edilir; `files` bırakılan dosyaları, `text` düz metni tutar. Dosyalar sadece bu task'ın gesture chain'inde okunabilir ([09-engine-publish-security](../09-engine-publish-security.md)). |
| `manipulation.movable` | group | — | — | enum horizontal, vertical, both | `shorthand (horizontal \| vertical \| both)? → axis`. `activators: axis`. Thing'i sürükleyerek ya da ok tuşlarıyla taşımak: bildirir, tasarım yazar (M1). conventions C7. |
| `manipulation.movable.axis` | leaf | `(horizontal \| vertical \| both)?` | `none` | enum horizontal, vertical, both | `no-anim`. Offset'lerin bildirildiği eksenler. |
| `manipulation.movable.bounds` | leaf | `thing?` | `none` | things | `no-anim`. Bildirilen offset'leri, thing'in başlangıçtaki kutusu `offset` kadar kaydırıldığında bu thing'in kutusunun içinde kalacak şekilde sınırlar (M1). |
| `manipulation.movable.start` | handler | `action \| list<action>` | — | actions | payload `{ position: (space: SpaceRef) → Point, modifiers: Modifiers }`. bubbles no; builtins —; activation no. Bir taşıma başladı. |
| `manipulation.movable.move` | handler | `action \| list<action>` | — | actions | payload `{ delta: (space: SpaceRef) → Point, offset: (space: SpaceRef) → Point, position: (space: SpaceRef) → Point, modifiers: Modifiers }`. bubbles no; builtins —; activation no. Thing taşındı: `delta` önceki event'ten, `offset` başlangıçtan beri; ikisi de `axis` ve `bounds` ile clamp edilir; `position` hiç clamp edilmez. |
| `manipulation.movable.end` | handler | `action \| list<action>` | — | actions | payload `{ offset: (space: SpaceRef) → Point, position: (space: SpaceRef) → Point, cancelled: boolean }`. bubbles no; builtins —; activation no. Taşıma bitti. Escape'ten ya da iptal edilen bir press'ten sonra `cancelled` true'dur; tasarım o zaman başlangıç değerlerini geri koyar. |
| `manipulation.resizable` | group | — | — | enum horizontal, vertical, both | `shorthand (horizontal \| vertical \| both)? → axis`. `activators: axis`. Thing'i kenarlarını ve köşelerini sürükleyerek boyutlandırmak (M1). conventions C8. |
| `manipulation.resizable.axis` | leaf | `(horizontal \| vertical \| both)?` | `none` | enum horizontal, vertical, both | `no-anim`. Resize zone'ları ekler (RESIZE_ZONE): `horizontal` sol ve sağ kenar bantlarını, `vertical` üst ve alt bantları, `both` dört bandı ve dört köşe karesini. |
| `manipulation.resizable.start` | handler | `action \| list<action>` | — | actions | payload `{ zone: ResizeZone, position: (space: SpaceRef) → Point, modifiers: Modifiers }`. bubbles no; builtins —; activation no. `zone`'dan (bir `ResizeZone`) bir resize başladı. |
| `manipulation.resizable.resize` | handler | `action \| list<action>` | — | actions | payload `{ zone: ResizeZone, delta: (space: SpaceRef) → Point, offset: (space: SpaceRef) → Point, position: (space: SpaceRef) → Point, modifiers: Modifiers }`. bubbles no; builtins —; activation no. Bir zone sürüklendi; tasarım zone'un kenarlarını offset kadar taşır, örneğin shift basılıyken aspect ratio'yu koruyarak. |
| `manipulation.resizable.end` | handler | `action \| list<action>` | — | actions | payload `{ zone: ResizeZone, offset: (space: SpaceRef) → Point, cancelled: boolean }`. bubbles no; builtins —; activation no. Resize bitti ya da iptal edildi. |
| `manipulation.rotatable` | group | — | — | bool | `shorthand boolean → enabled`. `activators: enabled`. Thing'i döndürmek (M1). conventions C9. |
| `manipulation.rotatable.enabled` | leaf | `boolean` | `false` | bool | `no-anim`. Rotate zone'ları ekler (ROTATE_ZONE). Bir zone'daki sürükleme, ya da thing'in veya bir descendant'ının üstündeki iki temaslı touch ya da trackpad rotasyonu, `geometry.transform.origin` etrafında bir açı bildirir. |
| `manipulation.rotatable.step` | leaf | `angle?` | `none` | steps 1deg, 5deg, 15deg, 45deg, 90deg; token angle | `no-anim`, `range > 0deg`: dışındaki bir runtime değeri `none` sayılır. Bildirilen açıyı step'in katlarına snap eder; shift snapping'i tersine çevirir (M1). `steps` geçicidir. |
| `manipulation.rotatable.start` | handler | `action \| list<action>` | — | actions | payload `{ position: (space: SpaceRef) → Point, modifiers: Modifiers }`. bubbles no; builtins —; activation no. Bir rotasyon başladı. |
| `manipulation.rotatable.rotate` | handler | `action \| list<action>` | — | actions | payload `{ angle: angle, change: angle, modifiers: Modifiers }`. bubbles no; builtins —; activation no. `angle` başlangıçtan beri rotasyondur, saat yönünde pozitif ve snap edilmiş; `change` önceki event'ten beri rotasyondur. |
| `manipulation.rotatable.end` | handler | `action \| list<action>` | — | actions | payload `{ angle: angle, cancelled: boolean }`. bubbles no; builtins —; activation no. Rotasyon bitti ya da iptal edildi. |
| `manipulation.selectable` | leaf | `boolean` | `false` | bool | `no-anim`. Thing en yakın selection scope'unun bir item'ıdır; seçimdeki değeri `identity.id`'sidir (M3). conventions C6. |
| `manipulation.selection` | group | — | — | — | Shorthand'i yok. `activators: mode`. En yakın scope'u bu thing olan item'lar üzerinde bir selection scope (M3). conventions C6. |
| `manipulation.selection.mode` | leaf | `(single \| multiple)?` | `none` | enum single, multiple | `no-anim`. Thing'i bir selection scope yapar. `single` `value`'yu, `multiple` `values`'u kullanır; diğer modun leaf'i etkisizdir (mode literal ise D2105). |
| `manipulation.selection.value` | leaf | `text?` | `none` | ids; lvalue `text?` | `no-anim`. `bind held`: normalizasyon yok. Single modda seçili item'ın id'si. Bir lvalue ile: iki yönlü; lvalue'nun type'ı tam olarak `text?` olmalıdır (D2107). Başka bir ifadeyle: tek yönlü; built-in seçim değişiklikleri atılır. |
| `manipulation.selection.values` | leaf | `list<text>` | `[]` | list of ids; lvalue `list<text>` | `no-anim`. `bind held`: tekrarlar kaldırılır, ilki kalır. Multiple modda seçili id'ler, seçim sırasıyla. Bağlama `value`'daki gibidir, tam type `list<text>` ile (D2107). |
| `manipulation.selection.required` | leaf | `boolean` | `false` | bool | `no-anim`. Kullanıcı seçimi hiç boşaltamaz. Kendiliğinden hiçbir şey seçmez. |
| `manipulation.selection.follows-focus` | leaf | `boolean` | `false` | bool | `no-anim`. Scope içindeki ok ve typeahead focus hareketleri yeni odaklanan item'ı da seçer (M3). Ne `interaction.focus.focus-scope.navigation` ne `.typeahead` olan bir scope'ta etkisizdir (D2105). |
| `manipulation.selected` | readout | `boolean` | `false` | read | Thing bir item iken ve id'si scope'unun değerindeyken true, disabled olsa bile. |
| `manipulation.dragging` | readout | `boolean` | `false` | read | Bu thing'in sahip olduğu bir jest sürerken true: onun bir taşıması, resize'ı ya da rotasyonu, ondan bir sürükleme, ya da kendi reorder sürüklemesi. Disabled bir thing false okur. |
| `manipulation.drag-over` | readout | `boolean` | `false` | read | Thing kabul edilen bir sürüklemenin drop target'ı iken ya da bir reorder sürüklemesinin üstünde olduğu container iken true. Disabled bir thing false okur. |
| `manipulation.payload` | leaf | `any` | `none` | record; text | `no-anim`. Kapsamdaki değerler ve list'ler ifade türleri olarak sunulur ([00-model](00-model.md) §15.5). Thing sürüklendiğinde ya da yeniden sıralandığında taşıdığı data. Bir `text` payload'ı diğer app'lere düz metin olarak da sunulur. JSON'a eşlenebilir olmalıdır: static type'ı eşlenebilir olmayan bir değer D2406'dır. |
| `manipulation.editable` | leaf | `boolean` | `true` | bool | `eff`, `no-anim`. Effective değer: bu thing ve ancestor'ları üzerinden AND. Bir kilit: false iken thing ve subtree'si move, resize, rotate ya da reorder jestlerini claim etmez ve tuşlarını yok sayar, drop kabul etmez, `cut` ya da `paste` dispatch etmez ve text input'larını `input.readonly` sayar. Seçim, focus, scroll, kopyalama ve dışarı sürükleme yine çalışır. Metni hiçbir zaman düzenlenebilir yapmaz. |
| `manipulation.reorderable` | group | — | — | enum within, across | `shorthand (within \| across)? → scope`. `activators: scope`. Thing'in children'ını sürükleyerek ya da alt+ok tuşlarıyla yeniden sıralamak; kurallar [06-behavior](../06-behavior.md) §5.6'dadır. conventions C12. |
| `manipulation.reorderable.scope` | leaf | `(within \| across)?` | `none` | enum within, across | `no-anim`. `within`: children bu thing'in içinde kalır. `across`: children, `group`'u aynı olan diğer reorderable'lara ve onlardan da taşınır. Sadece `horizontal`, `vertical`, `wrap` ve `grid` flow'ları yeniden sıralar; `overlay` ya da `free` bir flow'da etkisizdir (D2105). |
| `manipulation.reorderable.group` | leaf | `text?` | `none` | text | `no-anim`. Group text'i aynı olan reorderable'lar `across` modunda children değiş tokuş eder. |
| `manipulation.reorderable.reorder` | handler | `action \| list<action>` | — | actions | payload `{ item: thing, from: number, to: number, source: thing, payload: any }`. bubbles yes; builtins —; activation yes. Bir child yeni bir konuma bırakıldı; alan container'a dispatch edilir. `from` kaynağın katılan children'ı arasındaki indeksi, `to` son indeksi, `item` child, `source` kaynak container ve `payload` child'ın `manipulation.payload`'ıdır. Geçici sıra task'ın commit'inde biter; yeni sırayı sadece tasarımın bir data değişikliği korur. |
| `manipulation.clipboard` | group | — | — | — | Shorthand'i yok. Odaktaki thing'e ya da top layer'ın root'una dispatch edilen clipboard komutları (M4): her package'ın satırsız sahip olduğu C13'ün event'leri ([00-model](00-model.md) §16 madde 3). |
| `manipulation.clipboard.copy` | handler | `action \| list<action>` | — | actions | payload none. bubbles yes; builtins: copy default'u (M4); activation yes. Bir copy komutu. Bir handler kendi data'sını `copy` action'ıyla clipboard'a koyar ([06-behavior](../06-behavior.md)). |
| `manipulation.clipboard.cut` | handler | `action \| list<action>` | — | actions | payload none. bubbles yes; builtins: cut default'u (M4); activation yes. Bir cut komutu. |
| `manipulation.clipboard.paste` | handler | `action \| list<action>` | — | actions | payload `{ payload: any, files: list<file>, text: text?, position: (space: SpaceRef) → Point }`. bubbles yes; builtins: paste default'u (M4); activation yes. Bir paste komutu; alanlar M4'tedir. |

### Manipulation kuralları

**M1. Jestler rapor eder, tasarım yazar.**
- `manipulation.movable`, `.resizable`, `.rotatable`, `.draggable` ve `.reorderable`'ın jestleri thing'i hiç değiştirmez. Event'ler ve readout'larla rapor ederler; sonucu tasarım yazar. Geometry leaf'leri bind leaf değildir. Tek yönlü `structure.spread` ve kapalı template'lerle çalışan model budur.
- **Movable payload'ı.** `position(space)` pointer'ın konumudur ve clamp edilmez. `delta(space)` ve `offset(space)` `axis`'e ve `bounds`'a göre clamp edilir. `bounds` her eksende offset'i, thing'in başlangıçtaki kutusu `offset` kadar kaydırıldığında `bounds` thing'inin kutusunun içinde kalacak şekilde sınırlar; thing o eksende `bounds`'tan büyükse o eksendeki offset 0'dır.
- **Movable ve klavye.** Focus'taki movable bir thing'de bir ok tuşu thing'i MOVE_KEY_STEP, shift ile MOVE_KEY_STEP_SHIFT kadar taşır; sadece `axis`'in eksenleri etkilenir. İlk basış `start` ve `move`, her auto-repeat `move`, tuşun bırakılması `end` dispatch eder. Yatay oklar aynalanmaz, çünkü offset'ler fizikseldir. Klavyeyle taşımada `position`, thing'in başlangıçtaki kutusunun merkezi artı `offset`'tir.
- **Resizable.** Zone'lar screen px ile ölçülür ve thing'in transform'unu izler. Zone'lar thing'in hit alanına aittir: kutudan taşan kısımları dahil, thing'in adımında children'dan önce hit-test edilir; ancestor'ların clipping'i onları yine keser ([06-behavior](../06-behavior.md) §4.12). 1.0'da klavyeyle resize yoktur.
- **Rotatable.** Zone'lar her köşenin çapraz dışındaki karelerdir ve transform'u izler. Thing'in ya da bir descendant'ının üstündeki iki temaslı touch rotasyonu ya da trackpad rotasyonu en yakın rotatable ancestor-or-self'i sürer; `angle` jestin birikmiş açısıdır ve snap edilir. Shift snapping'i tersine çevirir: `step` yoksa açı ROTATE_SHIFT_SNAP'e snap eder, `step` varsa snapping kapanır. 1.0'da klavyeyle rotasyon yoktur.
- **İptal.** Jest sürerken Escape ya da press'in iptali ([06-behavior](../06-behavior.md) §5.5) jesti `cancelled: true` ile bitirir; tasarım başlangıç değerlerini geri koyar. Escape bu sırada handler'lara dispatch edilmez.
- **History.** Press'ten release'e bir jest, bütün task'larıyla birlikte tek bir `state.history` adımıdır; bir ok tuşunun auto-repeat dizisi de tek adımdır ([04-state-data-contract](../04-state-data-contract.md)).
- **Autoscroll.** Move, resize, drag and drop ve reorder sürerken autoscroll [06-behavior](../06-behavior.md)'daki kurala uyar.
- `manipulation.editable` etkin değeri false olan bir thing bu jestleri claim etmez ve tuşlarını yok sayar.

**M2. Sürükle-bırak taşımak değildir.**
- `manipulation.draggable` sadece sürükle-bırak'tır: effect, preview ve payload. Thing'i taşımaz; taşımak `manipulation.movable`'ın işidir.
- **Sürüklemenin kind'ları.**

  | Sürükleme | Kind'lar |
  |---|---|
  | in-app bir sürükleme | `payload`; payload bir `text` ise ayrıca `plain-text` |
  | OS'tan dosyalar | `files` |
  | OS'tan ya da bir text seçiminden metin | `plain-text` |

- **Drop target.** Pointer'ın altındaki, `accepts`'i sürüklemenin kind'larından en az birini içeren ve etkin `manipulation.editable`'ı true olan en derin thing'dir. Sadece o `drag-over: true` okur. Effect'i kaynak belirler; modifier tuşları değiştirmez.
- **Bitiş.** Kabul eden bir target'ın üstünde bırakılan sürükleme önce target'a `drop`, sonra kaynağa `dropped: true` ile `end` dispatch eder. Diğer her bitiş sadece `end`'i `dropped: false` ile dispatch eder.
- **Pencereden çıkış.** Payload'ı `text`, `file` ya da `list<file>` olan bir in-app sürükleme pencereden çıkınca shell onu platform drag'i olarak sürdürür; sürüklenen görüntü preview layer'ıdır. Başka bir app düz metni ya da dosyaları alır. Platform kabul ettiğini bildirirse `end` `dropped: true` ve `target: none` bildirir.
- **Touch.** Touch'ta sürükleme sadece bir lift'ten sonra başlar ([06-behavior](../06-behavior.md) §5.8); hareket etmeden bırakılan bir lift hiçbir şey üretmez.
- `system.drag-and-drop` construct'ı bu alanın `draggable`, `droppable` ve `payload` entry'lerini adlandırır ve kendi event'i yoktur ([05-motion-responsive-system-structure](05-motion-responsive-system-structure.md)).

**M3. Selection scope'ları.**
1. **Scope ve item.** Selectable bir thing'in scope'u, `manipulation.selection.mode`'u set olan en yakın ancestor'ıdır; üyelik template ve slot sınırlarından geçen mounted tree'yi izler. `manipulation.selectable: true` olan ve bir scope'u bulunan thing bir item'dır; değeri `identity.id`'sidir. Id'si `none` olan item seçilemez.
2. **Değer leaf'leri.** Single mode'da seçim `value`'dadır (`text?`), multiple mode'da `values`'tadır (`list<text>`).
   - Set edilmemişse scope kendi seçimini tutar; `none` ya da `[]` ile başlar.
   - Bir lvalue verilirse iki yönlüdür ve lvalue'nun type'ı leaf'inkiyle tam olarak aynı olmalıdır; aksi halde, symbol union'lı bir state dahil, D2107'dir. Bu yüzden bir selection'a bağlanan state `text?`'tir: `state.local: { $active: text? = "general" }`.
   - Başka bir ifade verilirse tek yönlüdür ve built-in seçim değişiklikleri atılır.
3. **Zamanlama.** Built-in bir seçim değişikliği, onu doğuran dispatch'in bütün handler'larından sonra, aynı task'ta yazılır; `manipulation.selected` aynı anda değişir.
4. **Pointer seçimi.** Enabled bir item'a uygulanır, tetikleyen event'in bir handler'ı `prevent` etmedikçe. Mouse, pen ve assistive pointer'lar press'te, touch tap'te seçer; böylece scroll hiçbir zaman seçmez. Press'teki `prevent` click anındaki kısmı da iptal eder.
   - **Single mode:** düz bir press item'ı seçer; seçili item'da mod+press, `required` true değilse seçimi boşaltır.
   - **Multiple mode:**

     | Press | Etki |
     |---|---|
     | düz, seçili olmayan bir item'da | değer `[id]` olur |
     | düz, seçili bir item'da | press'te hiçbir şey; press claim edilmiş bir jest olmadan click olarak biterse değer `[id]` olur, böylece bir grup sürüklenebilir |
     | mod | `id`'yi toggle eder: sona eklenir ya da çıkarılır |
     | shift | değer, anchor'dan bu item'a kadar, ikisi dahil, enabled item'ların id'leri olur, tree pre-order'ıyla |
     | mod+shift | o aralığın eksik id'leri tree pre-order'ıyla sona eklenir |

   - **Anchor**, her scope için engine state'idir: düz bir press'in, mod+press'in ya da shift'siz bir tuşun son seçtiği item. Anchor yoksa shift düz bir press gibi davranır.
5. **Focus'taki item'da tuşlar.** Space ya da Enter single mode'da item'ı seçer, multiple mode'da toggle eder. mod+a, multiple mode'da ve hiçbir text input'un `content.text.editing`'i true değilken, bütün enabled item'ları tree pre-order'ıyla seçer. Seçim tuşları auto-repeat'leri yok sayar. Zincirdeki yerleri [06-behavior](../06-behavior.md) §6.6'dadır.
6. **Navigasyonla birlikte.** Bir focus scope oku, Home ya da End focus'u bir item'a taşıdığında:

   | Tuşlar ve ayarlar | Etki |
   |---|---|
   | shift basılı, multiple mode | anchor'dan yeni item'a kadar aralık seçilir; anchor korunur |
   | `follows-focus: true`, mod olmadan | yeni item seçim olur: single modda `id`, multiple modda `[id]` |
   | mod basılı | focus taşınır ve seçim değişmez |

   Typeahead ile yapılan focus hareketleri tablonun `follows-focus` satırına uyar.
7. **`required`.** Kullanıcı seçimi hiçbir zaman boşaltamaz. `required` kendiliğinden hiçbir şey seçmez: değer hiçbir item'ı adlandırmıyorsa olduğu gibi kalır.
8. **Item adlandırmayan değerler** korunur; unmount olmuş thing'lerin id'leri ve tekrarlanan id'ler dahil. `manipulation.selected`, id'si değerde olan her item'da true'dur; item disabled olsa bile.

**M4. Clipboard.**
1. **Komutlar.** Bir clipboard komutu mod+c, mod+x ya da mod+v'den (key zincirinin clipboard adımı, [06-behavior](../06-behavior.md) §6.6), platformun Edit menüsünden, text'in edit menüsünden (P7) ya da bir shell komutundan gelir. `manipulation.clipboard.copy`, `.cut` ya da `.paste` olarak focus'taki thing'e, hiçbir şey focus'ta değilse top layer'ın root'una dispatch edilir ve bubble eder. Her clipboard komutu bir gesture chain'dir.
2. **`copy` default'u.** `prevent` edilmedikçe uygulanan ilk durum çalışır:
   1. selection'ı boş olmayan ve `input.secure-entry`'si false olan focus'taki bir text input seçili metnini kopyalar;
   2. aksi halde pencerenin text selection'ı ([02-appearance-content](02-appearance-content.md)) metnini kopyalar;
   3. aksi halde hiçbir şey kopyalanmaz.
3. **`cut` default'u.** `content.text.editing`'i true olan, selection'ı boş olmayan ve `secure-entry`'si false olan focus'taki input selection'ı kopyalar ve siler.
4. **`paste` default'u.** `content.text.editing`'i true olan focus'taki input `event.text`'i input pipeline'ından geçirerek ekler (I5). Dosyalar sadece rapor edilir, hiçbir zaman eklenmez.
5. **`paste` payload'ı.**
   - `event.payload`: `copy` action'ının tuttuğu özel clipboard girdisi ([06-behavior](../06-behavior.md)) varsa, aynı package adına aitse ve metni sistem clipboard'unun şu anki düz metnine eşitse o girdinin değeri; aksi halde `none`.
   - `event.text`: clipboard'un düz metni ya da `none`.
   - `event.files`: `list<file>`, boş olabilir.
   - Metni ve dosyaları paste'i başlatan input taşır: bir `clipboard` input'u ya da mod+v'nin `key` input'u; core clipboard'u kendisi okumaz ([09-engine-publish-security](../09-engine-publish-security.md) §4.4 madde 6).
   - `event.position(space)`: pointer'ın son bilinen konumu; hiç pointer konumu yoksa event'in dispatch edildiği thing'in settled `bounds(viewport)` dikdörtgeninin merkezi, istenen space'e çevrilmiş (P1'deki gibi). Optional değildir (Okuma).
6. `system.clipboard.read` ham istek olarak kalır: gesture'a bağlıdır, `{ text, files }` okur ve özel girdiyi hiçbir zaman döndürmez ([05-motion-responsive-system-structure](05-motion-responsive-system-structure.md)).

---

## 09 · SCROLL & VIEWPORT

| path | class | type | default | options | notes |
|---|---|---|---|---|---|
| `scroll` | group | — | — | — | Shorthand'i yok. `activators: scrollable`. Domain: bir scroller'ın içeriğini kaydırmak, pan etmek ve zoom'lamak (S1). `scroll.zoom`, `scroll.pan` ve `scroll.snap` kendi activator'larını bildirir. |
| `scroll.scrollable` | leaf | `boolean` | `false` | bool | `no-anim`. Thing'i bir scroller yapar (S1). `{ axis: vertical }` gibi bir record literal'i D2111'dir; fix-it `scroll.scrollable: true` artı bir `scroll.axis` satırıdır. Bir text input'ta etkisizdir (D2105, I9). conventions C14. |
| `scroll.axis` | leaf | `horizontal \| vertical \| both` | `vertical` | enum horizontal, vertical, both | `no-anim`. Kaydırılan eksenler. Zoom, bu ne derse desin iki ekseni birden ölçekler (S6). |
| `scroll.offset` | leaf | `Point` | `{ x: 0, y: 0 }` | lvalue `Point`; record | `no-anim`. `bind held`: kaydırılan her eksende, `scroll.pan.bounds` `unbounded` değilse `0..scroll.extent`'e clamp edilir; kaydırılmayan eksende 0. Effective değer: clamp'ten, zoom'un bağlı düzeltmesinden ve anchoring'den sonra (S4, S6, S13). Viewport'un sol üstünde gösterilen world noktası, zoom'dan önceki içerik px'i cinsinden. |
| `scroll.extent` | readout | `Point` | `{ x: 0, y: 0 }` | read | `layout`. Her eksendeki en büyük offset: max(0, içerik boyutu − viewport boyutu ÷ zoom); kaydırılmayan eksende ve scroller olmayan bir thing'de 0 (S3). `self.scroll.offset.y >= self.scroll.extent.y - 24` "sona yakın" demektir. |
| `scroll.overscroll` | group | — | — | — | Shorthand'i yok. Kenarlarda olan. Kenardaki bounce ya da durma engine davranışıdır ve platformu izler (Platform hissi); tasarımın seçimi sadece zincirlemedir. |
| `scroll.overscroll.chain` | leaf | `boolean` | `true` | bool | `no-anim`. Bu scroller hareket edemediğinde scroll dışarıdaki bir sonraki scroller'a geçer (S8, S9). `false` onu tutar; bir menü ya da bir dialog böyle yapmalıdır. |
| `scroll.momentum` | readout | `boolean` | `false` | read | Scroller bırakılmış bir touch fling'inin ya da trackpad momentum input'larının kaymasıyla hareket ederken true; scroller olmayan bir thing false okur. Momentum engine davranışıdır ve ayarlanamaz (Platform hissi). |
| `scroll.snap` | group | — | — | enum proximity, mandatory | `shorthand (proximity \| mandatory)? → mode`. `activators: mode, align, stop`. Scroll'un dinlenme konumları (S11). `mode` bir scroller'da set edilir (başka yerde D2105); `align` ve `stop` onun descendant'larında. |
| `scroll.snap.mode` | leaf | `(proximity \| mandatory)?` | `none` | enum proximity, mandatory | `no-anim`. `mandatory`: scroll en yakın snap konumunda durur. `proximity`: sadece SNAP_PROXIMITY içindeki birinde. |
| `scroll.snap.align` | leaf | `(start \| center \| end)?` | `none` | enum start, center, end | `no-anim`. Thing'i, `snap.mode`'u set olan en yakın ancestor scroller'ının bir snap konumu yapar; başlangıcını, merkezini ya da sonunu viewport'unkiyle hizalar. `start` ve `end` yatay eksende mantıksaldır. |
| `scroll.snap.stop` | leaf | `boolean` | `false` | bool | `no-anim`. Bir fling bu snap konumunu geçemez; böylece bir pager her swipe'ta bir sayfa ilerler. Aynı thing'de `snap.align` olmadan etkisizdir (D2105). |
| `scroll.scrollbar` | group | — | — | enum auto, visible, hidden | `shorthand auto \| visible \| hidden → visibility`. Core scrollbar'ları scroller'ın children'ının üstünde çizer; hiç layout yeri kaplamazlar (S12). |
| `scroll.scrollbar.visibility` | leaf | `auto \| visible \| hidden` | `auto` | enum auto, visible, hidden | `no-anim`. `auto`: scroll sırasında ve pointer hit şeridinin üstündeyken gösterilir, sonra SCROLLBAR'a göre solar. `visible`: ekseni kaydırabildiği sürece hep gösterilir. `hidden`: hiç gösterilmez. |
| `scroll.scrollbar.color` | leaf | `color` | `#80808099` | token color | Thumb'ın rengi. Görünür bir track yoktur. |
| `scroll.scrollbar.thickness` | leaf | `length` | `6` | token length | `px only`, `range ≥ 0`. Thumb'ın kalınlığı. |
| `scroll.zoom` | group | — | — | — | Shorthand'i yok. `activators: min, max`. Bir scroller'ın içeriğini ölçeklemek (S6); scroller olmayan bir thing'de etkisizdir (D2105). conventions C15. |
| `scroll.zoom.value` | leaf | `number` | `1` | steps 0.25, 0.5, 1, 2, 4; lvalue `number`; token number | `no-anim`. `bind held`: `min..max`'a clamp edilir. İçerik ölçeği. Pinch ve ctrl ya da cmd ile wheel `origin`'i sabit tutar; diğer her değişiklik viewport merkezini sabit tutar. Offset iki durumda da düzeltilir (S6). `steps` geçicidir. |
| `scroll.zoom.min` | leaf | `number` | `1` | steps 0.1, 0.25, 0.5, 1; token number | `no-anim`, `range > 0`: dışındaki bir runtime değeri 1 sayılır. En küçük ölçek. `steps` geçicidir. |
| `scroll.zoom.max` | leaf | `number` | `1` | steps 1, 2, 4, 8, 16, 32, 64; token number | `no-anim`, `range > 0`: dışındaki bir runtime değeri 1 sayılır; `min`'in altındaki bir runtime değeri `min` sayılır. En büyük ölçek. Kullanıcı sadece bu `min`'in üstündeyken zoom yapar. `steps` geçicidir. |
| `scroll.zoom.origin` | leaf | `pointer \| center` | `pointer` | enum pointer, center | `no-anim`. Bir jest zoom yaparken sabit kalan nokta: pointer ya da pinch merkezi, ya da viewport merkezi. |
| `scroll.pan` | group | — | — | — | Shorthand'i yok. `activators: drag, bounds`. Bir scroller'ın içeriğini sürükleyerek taşımak ve bunun sınırları; scroller olmayan bir thing'de etkisizdir (D2105). |
| `scroll.pan.bounds` | leaf | `content \| unbounded` | `content` | enum content, unbounded | `no-anim`. `content` offset'i `0..extent` içinde tutar. `unbounded` onu kaydırılan eksenlerde serbest bırakır, sonsuz bir canvas'taki gibi. |
| `scroll.pan.drag` | leaf | `list<primary \| middle \| space>` | `[]` | list of enum primary, middle, space | `no-anim`. Pan eden mouse ve pen sürüklemeleri: primary bir sürükleme, middle bir sürükleme, ya da Space kuruluyken primary bir sürükleme. Touch sürüklemeleri her zaman pan eder ve girdi gerektirmez. Claim'ler [06-behavior](../06-behavior.md) §5.6'dadır. conventions C16. |
| `scroll.virtualization` | leaf | `boolean` | `false` | bool | `no-anim`. Pencerenin dışındaki virtual item'lar dizilmez, boyanmaz ve hit-test edilmez; mounted kalırlar (S7). |

### Scroll kuralları

**S1. Scroller'lar.** `scroll.scrollable` true olan bir thing scroller'dır.
- Scroll offset'i, content space'i (`world`), zoom'u, pan'ı, snapping'i, overscroll'u, momentum'u, scrollbar'ları ve virtualization'ı sadece scroller'ın vardır.
- Scroller olmayan bir thing'deki `scroll.*` satırları, `scroll.snap.align` ve `scroll.snap.stop` dışında, etkisizdir (D2105).
- Text input kendi metnini kendisi kaydırır; üzerindeki `scroll.*` satırları etkisizdir (D2105) ve fix-it onları siler (I9).

**S2. Viewport ve içerik.**
- **Viewport** scroller'ın kutusudur; border yer kaplamaz.
- **İçerik**, position'ı `relative` ya da `sticky` olan children'dır ve scroller'ın content box'ında `layout.flow`'una göre dizilir. Scroller'ın kendi içeriği (text, image, vector, canvas) de içeriğe dahildir. İçerik scroller'ın world space'inde yaşar: offset'le kayar, zoom'la ölçeklenir. Scroller'ın fill'leri, border'ı ve shadow'ları kendi space'inde boyanır ve kaymaz.
- **`absolute` children** viewport'a göre, scroller'ın kutusunda ve padding yok sayılarak yerleşir ([01-geometry-layout](01-geometry-layout.md)). Kaymaz, zoom'lanmaz ve bütün children arasında `z`'ye ve child sırasına göre boyanır. `fixed` descendant'lar overlay stack'e gider.
- **World koordinatları.** World origin, offset 0 ve zoom 1'deyken scroller kutusunun sol üst köşesidir. Kutunun sol üstünden px ile verilen bir viewport noktası `p`, `offset + p ÷ zoom` world noktasını gösterir.

**S3. İçerik boyutu ve extent.**
- Kaydırılan bir eksende flow o eksende sınırsız alanla dizilir. İçerik children'ının o eksendeki `%` ve `fill` boyutları scroller'ın content box'ına göre çözülür. İçerik boyutu flow'un fit boyutu artı iki yandaki padding'dir ve scroller'ın kendi kutu boyutundan hiçbir zaman küçük değildir; böylece zoom'lanmış bir görünüm bütün kutu boyunca pan edilebilir.
- Kaydırılmayan eksende içerik content box'ta her zamanki gibi dizilir.
- İçerik görünen alandan küçükken `justification`, `alignment` ve `distribution` onu kaydırma yokmuş gibi yerleştirir.
- Kaydırılan bir eksende boyutu `fit` olan scroller o eksende içerik boyutunu alır, sonra kendi min ve max'ı uygulanır. Böylece `max`'ı olan bir `fit` scroller max'a kadar büyür, ötesinde kaydırır.
- `scroll.extent` her eksende max(0, içerik boyutu − viewport boyutu ÷ zoom)'dur ve her layout'ta yeniden hesaplanır.

**S4. Offset.**
- **Aralık.** Kaydırılan bir eksende offset 0..`extent` aralığındadır. `scroll.pan.bounds: unbounded` ile kaydırılan eksenlerde her gerçek sayı olabilir. Kaydırılmayan eksende her zaman 0'dır.
- **Başlangıç.** Etkin `layout.direction`'ı `rtl` olan, kontrol edilmeyen yatay bir scroller `offset.x = extent.x`'ten başlar; yatay eksende başlangıç ve son mantıksaldır.
- **Kontrol.** Bir lvalue verilirse `scroll.offset` ve `scroll.zoom.value` iki yönlüdür: engine'in uyguladığı değer lvalue'nunkinden farklı olduğunda (clamp'ten, extent değişiminden ya da anchoring'den sonra) sync step onu geri yazar ([07-runtime](../07-runtime.md) §7.4). Başka bir ifade verilirse değer tek yönlüdür: kullanıcının o scroller'daki scroll'u ve zoom'u atılır ve routing'de scroller hareket edemez sayılır (S8, S9).

**S5. Clipping.** Bir scroller içerik ve `absolute` bütün children'ını şekline, radius'ları dahil, göre clip eder; hit-test de aynı biçimde clip edilir. `self.appearance.clipping` her scroller'da true okur. `appearance.overflow` bir readout olarak kalır ([02-appearance-content](02-appearance-content.md)).

**S6. Zoom ve pan.**
- `scroll.zoom.*` ve `scroll.pan.*` bir scroller ister. Zoom, `scroll.axis` ne derse desin iki ekseni birden ölçekler; kaydırılmayan eksende viewport'u aşan zoom'lanmış içerik clip edilir ve ona ulaşılamaz.
- Kullanıcı sadece `max > min` iken zoom yapar (C15). Zoom `min..max`'a clamp edilir.
- **Bir nokta etrafında zoom.** Viewport noktası p'nin altındaki world noktası w yerinde kalır, yani yeni offset `w − p ÷ newZoom`'dur. Pinch'te ve ctrl ya da cmd ile wheel'de p, `origin`'in seçtiği noktadır. Diğer her değişiklikte, tasarımın yazdığı bir `scroll.zoom.value` dahil, p viewport'un merkezidir. Bu offset düzeltmesi zoom'a bağlı bir düzeltmedir ve iki yönlü bir offset'e zoom'la birlikte geri yazılır.

**S7. Virtualization.**
1. **Virtual item'lar.** `scroll.virtualization: true` olan bir scroller S'nin virtual item'ı, `structure.each`'in ürettiği ve şu iki koşulu sağlayan her kopyadır: S'den ona sadece position'ı `relative` ya da `sticky` olan thing'ler üzerinden ulaşılır; yolda `absolute` ya da `fixed` bir thing, başka bir scroller ya da bir text input yoktur. Torunlar da sayılır.
2. **Boyutlar.** Layout görmüş bir item'ın ölçülmüş boyutu tutulur ve her layout'unda güncellenir. Ölçülmemiş bir item, aynı parent altındaki aynı `each`'in diğer kopyalarının ölçülmüş boyutlarının ortalamasını tahmini boyut olarak alır. Hiçbir kopya ölçülmemişse item dizilir; ilk kopya bu yüzden hep ölçülür.
3. **Pencere.** S'nin world space'teki viewport'u, kaydırılan her eksende iki yana VIRTUALIZATION_MARGIN kadar genişletilmiş hâlidir.
4. **Culling.** S'nin içeriğinin her layout'unda virtual item'lar ölçülmüş ya da tahmini boyutlarıyla yerleştirilir. Kutusu pencereyle kesişmeyen item culled olur: kendisi ve subtree'si dizilmez, boyanmaz ve hit-test edilmez. Diğer item'lar dizilir ve ölçülür. Ölçüm item'ları pencereye sokar ya da çıkarırsa layout, frame başına pass sınırı içinde tekrarlanır ([07-runtime](../07-runtime.md) §7).
5. **Culled item mounted kalır.** State'leri, data source'ları, timer'ları, handler'ları, `logic.when` trigger'ları ve property değerlendirmesi sürer. `@{}` aramaları, focus alabilirlik, Tab sırası, focus scope ve selection scope üyeliği ve typeahead çalışır. Tahmini bounds ile semantics tree'de kalır. `lifecycle.appear` almaz; görünmüş bir thing'in culled olması `lifecycle.disappear` dispatch eder.
6. **Culling altında layout readout'ları.** Culled item'ın `geometry.space.bounds`'u ve `convert`'i yerleştirildiği kutuyu kullanır. Descendant'ları item'a göre son dizildikleri kutuyu, hiç dizilmemişlerse item'ın origin'inde sıfır boyutlu bir kutuyu kullanır. Hiç dizilmemiş thing'lerde `content.text.metrics` ve `geometry.size.intrinsic` sıfır, `appearance.overflow` `{ x: false, y: false }`, `content.text.truncated` ve `geometry.position.sticky.stuck` false okur.
7. **Focus ve scroll hedefleri.** Focus culled bir item'a geçtiğinde ya da `scroll S to @culled` çalıştığında, hedef reveal ya da scroll hesaplanmadan önce dizilir. Ölçümün tahmini düzeltmesi anchoring (S13) ve kalan layout pass'leri tarafından emilir.

**S8. Wheel yönlendirme.**
1. **Wheel dizisi**, aralarında WHEEL_SEQUENCE_GAP'ten uzun boşluk olmayan wheel input'larıdır; trackpad'de shell'in bildirdiği bitiş fazına kadar sürer. Trackpad momentum input'ları onları başlatan diziye aittir.
2. **Önce handler'lar.** Her wheel input'u hedefine dispatch edilir ve bubble eder. `prevent` o input'un built-in davranışını iptal eder.
3. **Scroller seçimi.** Dizinin ilk input'unda engine vurulan thing'den yukarı doğru scroller'ları dolaşır ve input'un yönünde eksenlerinden birinde hareket edebilen ilkini alır.
   - O yönde kenarında olan ya da offset'i tek yönlü olan bir scroller sadece `overscroll.chain`'i true ise atlanır. `chain: false` olan bir scroller hareket edemese bile alınır ve diziyi yutar.
   - Shift basılıyken ve `wheel.x` 0 iken dikey miktar yatay kaydırır.
   - Hiçbir scroller alınmazsa input tüketilmemiş sayılır.
4. **Kilitlenme.** Dizi seçilen scroller'da kalır; kullanamadığı delta'lar atılır. Trackpad ve momentum input'larında bu delta'lar, platform kenarda bounce yapıyorsa (Platform hissi) bounce olur. Touch pan'leri de claim'den fling'in sonuna kadar aynı biçimde kilitlenir.
5. **Zoom.** Dizinin ilk input'unda ctrl ya da cmd basılıysa hedef, vurulan thing'in ancestor-or-self'i olan, `zoom.max > zoom.min` olan ve zoom'u tek yönlü olmayan en içteki scroller'dır. Her input zoom'u WHEEL_ZOOM ile çarpar, clamp eder ve `scroll.zoom.origin` etrafında uygular. Böyle bir scroller yoksa input tüketilmez.

Tüketilmemiş input'ların shell'e bildirilmesi [09-engine-publish-security](../09-engine-publish-security.md)'dedir.

**S9. Scroll tuşları.** Key zincirinin scroll adımıdır ([06-behavior](../06-behavior.md) §6.6).
- **Scroller**, focus'taki thing'i saran en içteki scroller'dır; hiçbir şey focus'ta değilse pointer'ın son konumunun altındaki scroller'dır. O scroller tuşun yönünde hareket edemiyorsa ve `chain`'i true ise dışarıdaki bir sonraki scroller kullanılır.
- **Miktarlar:** oklar SCROLL_KEY_STEP; PageUp ve PageDown birincil eksende SCROLL_PAGE (scroller dikey kaydırıyorsa dikey, değilse yatay eksen); Space ve shift+Space PageDown ve PageUp gibi; Home ve End birincil eksenin başına ve sonuna.
- Yatay eksende başlangıç ve son mantıksaldır: `rtl`'de başlangıç `offset.x = extent.x`'tir.
- Tuşla kaydırma animasyonsuz atlar; snapping'i S11 belirler.

**S10. `scroll` action'ı.** Action'ın biçimi [06-behavior](../06-behavior.md) §2.5'tedir; scroller'daki etkisi şudur:
- `start` ve `end` yatay eksende mantıksal, dikey eksende fizikseldir.
- `animated` bir scroll şu anki offset'ten SCROLL_ANIMATION boyunca sürer ve hedefini her frame yeniden clamp eder. Kullanıcı o scroller'ı kaydırınca (wheel, touch, pan sürükleme, scrollbar ya da scroll tuşu) olduğu yerde durur. Yeni bir `scroll` action'ı şu anki offset'ten tam bir SCROLL_ANIMATION ile yeniden başlar.
- İki yönlü bir offset her frame'in değerini alır.

**S11. Snapping.**
- Snapping bir kullanıcı scroll'u bittikten sonra olur: momentum'u dahil bir wheel dizisinin sonu, bir touch pan'inin bırakılması, bir scrollbar sürüklemesinin sonu ya da bir tuşla kaydırma.
- Scroller sonra SCROLL_ANIMATION boyunca, mode'unun seçtiği snap pozisyonuna animasyonla gider: `mandatory` en yakınına; `proximity` en yakınına sadece SNAP_PROXIMITY içindeyse, değilse olduğu yerde kalır. Uzaklık eksen boyunca hizalanan noktalar arasında ölçülür.
- **Fling'ler** tahmini durma noktalarına en yakın snap pozisyonunda durur ve kendi yönlerindeki ilk `snap.stop` pozisyonunu geçmez.
- **Tuşlar.** Snapping yapan bir scroller'da bir ok ya da sayfa tuşu kendi yönündeki bir sonraki snap pozisyonuna, Home ve End ilk ve son pozisyona gider. O yönde snap pozisyonu yoksa tuş normal miktarını kaydırır, sonra snap eder.
- `scroll` action'ları, focus reveal'ları ve anchoring hiçbir zaman snap etmez.

**S12. Scrollbar'lar.**
- **Görünme.** Extent'i 0'dan büyük olan her kaydırılan eksende, `pan.bounds` `content` iken bir scrollbar vardır; ne zaman gösterildiğini `visibility` belirler.
- **Geometri.** Thumb uzunluğu viewport ÷ içerik × track'tir ve en az SCROLLBAR minimumudur. Dikey bar son taraftadır, yani etkin `layout.direction` `rtl` iken soldadır; yatay bar alttadır. İkisi de SCROLLBAR'daki kadar içeridedir.
- **Hit-test.** Scrollbar'lar hit şeritleri içinde scroller'ın bütün children'ının üstünde hit-test edilir. Scrollbar'daki bir press focus'u değiştirmez.
- **Mouse ve pen.** Thumb'ı sürüklemek orantılı kaydırır; bu, focus değiştirmeyen bir capture'dır. Track'teki bir press, press başına bir kez, pointer'a doğru bir sayfa kaydırır.
- **Touch.** Touch scrollbar'larla etkileşmez; onlar sadece göstergedir.

**S13. Anchoring.**
1. **Anchor'ın kaydı.** Bir scroller'ın içeriğinin her layout'undan sonra engine bir anchor kaydeder: tree pre-order'ında, dizilmiş olan, kutusu viewport'la kesişen ve dizilmiş içerik children'ından hiçbiri viewport'la kesişmeyen ilk thing. Engine onun world konumunu kaydeder.
2. **Düzeltme.** Bir sonraki layout'ta anchor hâlâ o scroller'ın dizilmiş bir içerik thing'iyse, offset kaydırılan her eksende, clamp'ten önce, anchor'ın yer değiştirmesi kadar kayar.
3. **Atlandığı durumlar:** offset tek yönlüdür; o layout bu scroller'a bir `scroll` action'ı ya da bir reveal uygular; anchor kaldırılmıştır.
4. **Niteliği.** Düzeltme bir kullanıcı scroll'u değildir: hiçbir animasyonu kesmez ve iki yönlü bir offset'e geri yazılır (S4).
5. Tahminler ölçüme dönüştüğünde (S7) ve `data.pagination`'ın `start` kenarına eski item'lar eklendiğinde içerik böylece yerinde kalır ([04-state-logic-data](04-state-logic-data.md)).

---

## 10 · INPUT

| path | class | type | default | options | notes |
|---|---|---|---|---|---|
| `input` | group | — | — | — | Shorthand'i yok. `activators: type`. Domain: metin girişi. Bir thing tam olarak `input.type` `line` ya da `multiline` iken text input'tur (I1). Değerini ya da placeholder'ını, `content.text.*` ile biçimlendirilmiş olarak gösterir. conventions C17. |
| `input.value` | leaf | `text` | `""` | text; lvalue `text` | `no-anim`. `bind held`: normalizasyon yok. Metin. Set edilmemişse input kendi metnini tutar ve boş başlar. Bir lvalue ile: iki yönlü; kabul edilen her düzenleme onu kendi task'ında yazar, IME composition'ı sadece bittiğinde yazar. Başka bir ifadeyle: metin onu izler ve kullanıcı düzenlemeleri atılır. |
| `input.type` | leaf | `(line \| multiline)?` | `none` | enum line, multiline | `no-anim`. `line`: yatay kayan tek satır; Enter commit eder (I4). `multiline`: `content.text.wrapping`'e göre sarılır, dikey kayar ve Enter satır kırar. Tab hiç eklemez; focus'u taşır. |
| `input.placeholder` | leaf | `text` | `""` | text | `no-anim`. Değer boşken, thing'in text stiliyle gösterilir. Başka hiçbir şey adlandırmıyorsa input'u adlandırır ([05-motion-responsive-system-structure](05-motion-responsive-system-structure.md) A4). |
| `input.placeholder-fill` | leaf | `Paint?` | `none` | token color | Placeholder'ın paint'i. `none` ile `content.text.fill` %50 alpha'yla. |
| `input.editable` | leaf | `boolean` | `true` | bool | `no-anim`. False iken input sadece gösterir: değerini ya da placeholder'ını gösterir; caret'i, text seçimi, yazması, IME'si ve clipboard default'ları yoktur; `focusable: auto` false'a çözülür; semantics tree'de değeriyle adlandırılan static text'tir. Yeniden açılması değeri ve her state'i korur, remount olmaz. |
| `input.readonly` | leaf | `boolean` | `false` | bool | `no-anim`. Kullanıcı değeri değiştiremez. Hâlâ izinli: focus, caret hareketleri, seçme ve kopyalama. Kapalı: yazma, silme, cut, paste, drop, IME ve input'un kendi undo'su. Tasarımın yazmaları yine uygulanır. Semantics tree `readonly` alır. |
| `input.required` | leaf | `boolean` | `false` | bool | `no-anim`. Boşlukları kırpıldıktan sonra boş olan bir değer geçersizdir. Semantics tree `required` alır. |
| `input.validation` | group | — | — | — | Shorthand'i yok. Değerin kabul edilebilir olup olmadığı. Yazmayı hiç engellemez. |
| `input.validation.error` | leaf | `text?` | `none` | text | `no-anim`. Tasarımın hesapladığı bir hata mesajı, örneğin `logic.validate` ile ([04-state-logic-data](04-state-logic-data.md)). Herhangi bir text input'u geçersiz yapar ve accessible description'ı olur. |
| `input.validation.valid` | readout | `boolean` | `true` | read | Değer hem required hem boş değilken, `error` `none` iken ve varsa `formatting.mask` tamamken true. |
| `input.validation.touched` | readout | `boolean` | `false` | read | Kullanıcı değeri değiştirdiğinde ya da bir düzenleme oturumu bittiğinde (I4) true olur, thing remount olana kadar. Tasarımın hataları sadece etkileşimden sonra göstermesini sağlar. |
| `input.formatting` | group | — | — | — | Shorthand'i yok. Kullanıcının yazdığı, yapıştırdığı ya da bıraktığı şeyin kuralları (I5). Tasarımın yazmaları hiç biçimlenmez. |
| `input.formatting.mask` | leaf | `text?` | `none` | text | `no-anim`. `"(###) ###-####"` gibi bir desen: `#` bir ondalık rakam (Unicode Nd), `A` bir harf (Unicode L), `*` herhangi bir grapheme'dir ve `\` sonraki karakteri kaçırır; diğer her karakter otomatik eklenen bir literal'dir. Desenin ötesindeki input atılır; değer literal'leri tutar. Bozuk bir literal mask D2108'dir. `multiline` bir input'ta etkisizdir (D2105). |
| `input.formatting.case` | leaf | `(upper \| lower)?` | `none` | enum upper, lower | `no-anim`. Girilen metni, locale'den bağımsız Unicode basit büyük/küçük harf eşlemesiyle çevirir. |
| `input.formatting.max-length` | leaf | `number?` | `none` | steps 8, 16, 32, 64, 128, 256, 512; token number | `no-anim`, `range integer ≥ 0`: bir runtime değeri aşağı yuvarlanır, sonra en az 0'dır. Değerin tutabileceği en çok grapheme; daha uzun girişler kesilir. `steps` geçicidir. |
| `input.selection` | leaf | `TextRange` | `{ start: 0, end: 0 }` | lvalue `TextRange`; record start: steps 0 ve değerin grapheme sayısı; end: aynı | `no-anim`. `bind edge`: değerin grapheme sayısına clamp edilir, `start <= end` ile. Grapheme indeksleriyle seçili aralık; `start == end` caret'tir. Set edilmemişse: ilk focus caret'i sona koyar, bir pointer press'i pointer'a koyar ve sonraki focus'lar son seçimi geri getirir. Bir lvalue ile: iki yönlü. Başka bir ifadeyle: mount'ta ve değerinin her değişiminde uygulanır ve kullanıcı yine taşıyabilir. |
| `input.caret` | group | — | — | — | Shorthand'i yok. Caret'in görünüşü ve konumu. Yanıp sönmesi engine davranışıdır ve platformun ayarını izler (Platform hissi). |
| `input.caret.color` | leaf | `color?` | `none` | token color | `none` ile: text fill'i, ya da bir gradient fill'in ilk stop'u. |
| `input.caret.width` | leaf | `length` | `2` | token length | `px only`, `range ≥ 0`. Caret'in genişliği. |
| `input.caret.position` | readout | `number` | `0` | read | Caret'in grapheme indeksi: seçimin hareket eden ucu. |
| `input.caret.bounds` | readout | `(space: SpaceRef) → Rect?` | `none` | read; `space`: enum screen, viewport, world, local ve things | `layout`. Caret'in dikdörtgeni; input odakta değilken `none`. Bir öneri popup'ını anchor'layabilir. |
| `input.keyboard-type` | leaf | `default \| numeric \| decimal \| phone \| email \| url \| search` | `default` | enum default, numeric, decimal, phone, email, url, search | `no-anim`. Shell'in istediği ekran klavyesi. `numeric`, `decimal`, `phone`, `email` ve `url` autocorrect'i ve otomatik büyük harfi de kapatır; `default` ve `search` platformun ayarlarını korur. |
| `input.autocomplete` | leaf | `(name \| given-name \| family-name \| email \| username \| current-password \| new-password \| one-time-code \| tel \| organization \| street-address \| postal-code \| city \| country \| url \| birthday)?` | `none` | enum: type'ın üyeleri, type sırasıyla | `no-anim`. Shell'in platforma geçtiği autofill ipucu. `none` autofill'i kapatır. |
| `input.secure-entry` | leaf | `boolean` | `false` | bool | `no-anim`. Değeri maskeler; kopyalamayı, kesmeyi, dışarı sürüklemeyi, IME'yi ve input'un kendi undo'sunu kapatır (I8). |
| `input.commit` | handler | `action \| list<action>` | — | actions | payload `{ value: text, cause: enter \| leave, changed: boolean }`. bubbles yes; builtins —; activation inherit. Bu input'un bir düzenleme oturumu bitti (I4). `value` commit edilen metindir; `cause` `enter` ya da `leave`'dir; `changed`, değer oturumun başındaki değerinden farklıysa true'dur. |

### Input kuralları

**I1. Etkinleşme.** Bir thing tam olarak `input.type` `line` ya da `multiline` iken text input'tur. Kural sadece bu satıra bakar, diğer `input.*` satırlarının varlığına hiç bakmaz. `input.type` yokken diğer `input.*` satırları ve `input.commit` etkisizdir (D2105). Bir text input'ta `content.text.value` etkisizdir (D2105); görünen metin `input.value` ya da placeholder'dır, `content.text.*` onu biçimlendirir ([02-appearance-content](02-appearance-content.md)).

**I2. Üç düzenleme capability'si.** `input.editable` bir input'un görüntüleme mi düzenleme mi olduğunu, `input.readonly` kullanıcının değeri değiştirip değiştiremeyeceğini, `manipulation.editable` bir subtree kilidini söyler. Bir input ancak `content.text.editing` true iken, yani focus'tayken, `input.editable` true, `input.readonly` false ve etkin `manipulation.editable` true iken değeri değiştiren düzenlemeyi kabul eder ([02-appearance-content](02-appearance-content.md)). Caret hareketleri, seçim ve kopyalama `input.editable` true olan focus'taki her input'ta, readonly olsa da çalışır.

**I3. Yerleşik düzenleme.** Focus'taki bir text input'ta handler'lardan sonra, key zincirinin ilk adımı olarak şunlar çalışır ([06-behavior](../06-behavior.md) §6.6). Bir davranış bir tuşu sadece onun üzerinde işlem yaptığında tüketir; readonly bir input caret tuşlarını ve select-all'ı tüketir ama karakterleri tüketmez. Metin düzenleme tuşları her auto-repeat'te çalışır.
- **Tuşlar**, platform ailesine göre:

  | Eylem | `macos`, `ios` | Diğer platformlar |
  |---|---|---|
  | önceki, sonraki grapheme | ArrowLeft, ArrowRight | ArrowLeft, ArrowRight |
  | önceki kelime başı; sonraki kelime sonu ya da başı | alt+ArrowLeft, alt+ArrowRight (sonraki kelime sonuna) | ctrl+ArrowLeft, ctrl+ArrowRight (sonraki kelime başına) |
  | görsel satır başı, sonu | cmd+ArrowLeft, cmd+ArrowRight; Home, End | Home, End |
  | önceki, sonraki görsel satır (`multiline`) | ArrowUp, ArrowDown | ArrowUp, ArrowDown |
  | metin başı, sonu | cmd+ArrowUp, cmd+ArrowDown; cmd+Home, cmd+End | ctrl+Home, ctrl+End |
  | bir viewport yukarı, aşağı (`multiline`) | PageUp, PageDown | PageUp, PageDown |
  | seçimi uzatmak | yukarıdaki her satırla shift | yukarıdaki her satırla shift |
  | geri, ileri silme | Backspace, Delete | Backspace, Delete |
  | bir kelime geri, ileri silme | alt+Backspace, alt+Delete | ctrl+Backspace, ctrl+Delete |
  | görsel satır başına kadar silme | cmd+Backspace | — |
  | tümünü seç | cmd+a | ctrl+a |
  | undo, redo | cmd+z, cmd+shift+z | ctrl+z, ctrl+shift+z, ctrl+y |
  | satır kırma (`multiline`) | Enter, shift+Enter | Enter, shift+Enter |
  | commit (`line`, I4) | Enter, shift+Enter | Enter, shift+Enter |

  - Grapheme'ler extended grapheme cluster'lardır, kelime sınırları UAX #29'dur. ArrowLeft ve ArrowRight görsel olarak hareket eder: `rtl` bir paragrafta ArrowLeft bir sonraki grapheme'e gider. Paragrafın yönü etkin `layout.direction`'dır ([01-geometry-layout](01-geometry-layout.md)).
  - Satır, sarılmış görsel satırdır. Art arda dikey hareketler ilk hareketteki caret x'ini korur. İlk satırda ArrowUp metnin başına, son satırda ArrowDown metnin sonuna gider. PageUp ve PageDown caret'i bir viewport yüksekliği kadar taşır.
  - Seçim varken silme tuşları seçimi siler; seçim varken shift'siz bir yatay ok caret'i seçimin o taraftaki ucuna koyar.
  - Enter ile birlikte mod, cmd, ctrl ya da alt basılıysa Enter bir metin düzenleme tuşu değildir. Tab, Escape ve F tuşları hiçbir zaman metin düzenleme tuşu değildir.
  - Clipboard chord'ları metin düzenleme tuşu değildir; M4'e göre clipboard komutlarıdır.
- **Pointer.** Mouse ya da pen press'i caret'i pointer'a koyar; shift ile mevcut seçimi uzatır; `count` 2 bir kelimeyi, `count` 3 bir paragrafı (iki `\n` arasındaki metni, `line` input'ta bütün değeri) seçer. SLOP'u geçen bir sürükleme metin sürükleme-seçimi jestidir ve autoscroll yapar ([06-behavior](../06-behavior.md)). Touch'ta tap caret'i koyar; long-press kelimeyi seçer ve TOUCH_SELECTION_HANDLE tutamaçlarını gösterir; tutamaçlar sürüklenerek uçlar ayarlanır.
- **IME.** Oluşturulan metin caret'te altı çizili gösterilir ve `input.value`'ya sadece composition bitince girer. Composition sürerken Enter sadece composition'ı onaylar; commit etmez ve satır kırmaz.

**I4. Commit.** Bir input'un **düzenleme oturumu**, `content.text.editing`'i true olduğu sürece sürer.
- **Enter.** `line` bir input'ta, composition dışında, Enter ya da shift+Enter değeri commit eder: `input.commit` `cause: enter` ile dispatch edilir, Enter tüketilir, focus input'ta kalır ve o anki değerle yeni bir oturum başlar. Uygulama bunu `interaction.keyboard.key("Enter")` değerindeki `prevent` ile iptal eder. `multiline` bir input'ta Enter satır kırar ve commit etmez.
- **Ayrılma.** Bir oturum, thing mounted kalırken `content.text.editing` false'a döndüğü için bittiğinde (focus ayrıldı, input readonly, düzenlenemez ya da disabled oldu, görünmez oldu), her iki type'ta `input.commit` `cause: leave` ile dispatch edilir. Bu commit iptal edilemez. Unmount olan bir input hiçbir şey dispatch etmez.
- **Sıra.** Bir pointer press'i focus'u bir input'tan ayırdığında commit, o press'in her etkisinden önce teslim edilir: seçim değişiklikleri ve press handler'ları dahil ([06-behavior](../06-behavior.md) §9.3). Commit bu yüzden her zaman düzenlenmekte olan thing'e ulaşır.
- `value` commit anındaki değerdir; `changed` bunun oturumun başındaki değerden farklı olup olmadığıdır. Commit her oturum sonunda dispatch edilir, değer değişmemiş olsa da. İlk commit `input.validation.touched`'ı true yapar.

**I5. Input pipeline'ı.** Her kullanıcı düzenlemesi, yani yazma, paste, drop, composition'ın bitişi ve shell'in `insert` ve `replace` düzenlemeleri ([09-engine-publish-security](../09-engine-publish-security.md)), şu adımlardan sırayla geçer:
1. CRLF ve CR, LF olur; `line` bir input'ta her LF bir boşluk olur.
2. `formatting.case` uygulanır.
3. `formatting.mask` uygulanır.
4. `formatting.max-length` uygulanır: eklenen metin, değer en çok o kadar grapheme tutacak şekilde kesilir.

Oluşturulan metin biçimlenmeden gösterilir ve sadece composition bitince biçimlenir. Kabul edilen her düzenleme `input.value`'yu kendi task'ında yazar.

**I6. Dış yazmalar.** Değer input'un kendi düzenlemesi dışında bir şeyle değiştiğinde:
- biçimlenmez;
- süren bir composition atılır ve shell'e IME'sini sıfırlaması söylenir;
- input'un kendi undo ve redo yığınları temizlenir;
- `input.selection`'a bir ifade verilmemişse seçim yeni değerin sonuna gider; verilmişse ifade belirler.

**I7. Input'un kendi undo'su.** Input, yazmayı `state.history`'nin birleştirdiği gibi birleştiren kendi undo yığınını tutar ([04-state-data-contract](../04-state-data-contract.md)); I3'teki undo ve redo tuşları onu kullanır. `input.value`'ya verilen lvalue runtime'da, `bind` parameter'ları son hücreye kadar izlenerek, `state.history`'de listelenen bir state hücresine çözülüyorsa kendi undo'su kapalıdır. O zaman undo ve redo tuşları metin düzenlemesince tüketilmez; tasarımın handler'larına ve sonraki built-in'lere (C19) ulaşır.

**I8. `secure-entry`.**
- Her grapheme "•" olarak gösterilir; hiçbir şey kısa süreliğine açığa çıkmaz.
- Kopyalama, kesme, dışarı sürükleme, IME ve input'un kendi undo'su kapalıdır.
- Shell ile açılan text-input oturumu güvenli olarak işaretlenir ([09-engine-publish-security](../09-engine-publish-security.md)).
- Semantics tree değeri olmayan korumalı bir text alanı gösterir ([05-motion-responsive-system-structure](05-motion-responsive-system-structure.md)).

**I9. Input'un kendi kaydırması.**
- Bir text input düzenlenen metnini content box'ı içinde kendisi kaydırır: `line` yatay, `multiline` dikey. `fit` yükseklikli bir `multiline` input max'ına kadar büyür, sonra kaydırır. Input'un children'ı her zamanki gibi dizilir ve metinle kaymaz.
- Wheel, touch pan, PageUp ve PageDown metni kaydırır. Her düzenlemeden, caret hareketinden ve input'un her reveal'ından sonra input caret'i gösteren en küçük miktarda kaydırır. Metin kenarındayken wheel dışarıya zincirlenir (S8).
- Input varsayılan scrollbar'ı gösterir; 1.0'da ayarlanamaz. Input'taki `scroll.*` satırları etkisizdir (D2105) ve fix-it onları siler.
- `content.text.editing`'i true olan bir input focus'tayken `responsive.viewport` değişirse, örneğin ekran klavyesi açılınca, input ve caret'i yeniden reveal edilir ([06-behavior](../06-behavior.md) §7.8).

**I10. Paste, drop ve stil.** Paste ve drop sadece düz metin ekler; dosyalar sadece `manipulation.clipboard.paste` ve `manipulation.droppable.drop` ile rapor edilir. `content.text.*` değeri biçimlendirir; `content.text.runs` değerin aralıklarını biçimlendirir, örneğin syntax highlighting için, ve run'lar hiçbir zaman düzenlenmez. Shell'le text-input oturumu protokolü [09-engine-publish-security](../09-engine-publish-security.md)'dedir.

---

## Kontroller

Kodların tanımı [10-diagnostics](../10-diagnostics.md)'tedir. Bu alanlarda şu durumlarda raporlanırlar:

| Kod | 07–10 alanlarında |
|---|---|
| D2101 | Shorthand'i olmayan bir group'a herhangi bir değer (`interaction`, `interaction.pointer`, `.gesture`, `.keyboard`, `.focus`, `interaction.focus.focus-scope`, `manipulation`, `manipulation.selection`, `.clipboard`, `scroll`, `scroll.overscroll`, `scroll.zoom`, `scroll.pan`, `input`, `input.validation`, `.formatting`, `.caret`); shorthand'i olan bir group'a bir record literal'i ya da record type'lı bir değer. |
| D2102 | Bilinmeyen bir path, örneğin `manipulation.draggable.axis` ya da `.bounds` (fix-it `manipulation.movable.axis` ya da `.bounds`'a; `x` `horizontal`, `y` `vertical` olur), `input.caret.blink` ya da `scroll.overscroll.effect` gibi bir platform hissi path'i (Platform hissi), ya da bir property satırında `scroll.offset.y` gibi bir `<leaf>.<field>` biçimi. |
| D2104 | Bir readout'a (`interaction.pointer.hovered`, `scroll.momentum`) ya da bir alternative'e (`interaction.cursor.pointer`) satır; bir group'un ya da handler'ın `self.` ile okunması (`self.interaction.pointer.click`). |
| D2105 | Kanıtlanabilir biçimde etkisiz bir satır: aktif olmayan bir behavior group'un configuration'ı (`interaction.focus.focus-scope`, `manipulation.draggable`, `.droppable`, `.movable`, `.resizable`, `.rotatable`, `.selection`, `.reorderable`, `scroll`, `input`); `navigation` olmadan `focus-scope.wrap`; literal bir `mode` altında diğer modun selection leaf'i; ne `navigation` ne `typeahead` olan bir scope'ta `follows-focus`; flow'u literal `overlay` ya da `free` olan bir thing'de `reorderable.*`; `snap.align` ve `snap.stop` dışında, scroller olmayan bir thing'de ya da bir text input'ta `scroll.*`; `snap.align` olmadan `snap.stop`; literal `multiline` bir input'ta `formatting.mask`; `input.type` olmadan `input.*` satırları ve `input.commit`. Değeri default'una eşit bir sabit olan satır hiçbir zaman D2105 değildir ([00-model](00-model.md) §6.2 madde 6). |
| D2106 | Bir path-map key'i ya da `motion.transition.properties` girdisi olarak bir `no-anim` leaf ya da bir bind leaf. |
| D2107 | Type'ı leaf'inkiyle tam olarak aynı olmayan bir lvalue verilen bir bind leaf: `interaction.focus.focused` (`boolean`), `manipulation.selection.value` (`text?`), `.values` (`list<text>`), `scroll.offset` (`Point`), `scroll.zoom.value` (`number`), `input.value` (`text`), `input.selection` (`TextRange`); bir selection leaf'inde symbol union'lı bir lvalue. |
| D2108 | Key adları dışında bir key adı, bozuk bir chord, bozuk bir mask, ya da bir satırın aralığı dışında bir literal (0'dan büyük olmayan bir `zoom.min` ya da `zoom.max`, 0deg'den büyük olmayan bir `rotatable.step`, negatif bir `scrollbar.thickness` ya da `caret.width`, negatif ya da tam sayı olmayan bir `max-length`), ya da `px only` bir satırda bir `%` kısmı. |
| D2111 | Key'leri kardeş leaf'leri adlandıran, record olmayan bir leaf'te record literal'i: `scroll.scrollable: { axis: vertical }` (fix-it: her key için bir satır, leaf için `true`). |
| D2406 | Bir CSS cursor adı (P2'nin fix-it'i); static type'ı JSON'a eşlenebilir olmayan bir `manipulation.payload` değeri. |
| D2701 | Yanlış biçimde bir handler key argument'ı: bildirilen type'ının literal'i olmayan bir filter, key'in aldığından fazla argument, ya da eksik bir zorunlu argument (chord'suz `interaction.keyboard.shortcut`). |
| D3701, D3702, D3703 | Bubble etmeyen bir event'in handler'ında `stop`; `builtins`'i `—` olan bir handler'da `prevent` (`interaction.pointer.double-click`, `interaction.keyboard.composition`, `input.commit` gibi); bubble etmeyen bir event için `events.capture.<path>`. |
| D3706 | Default'una eşit sondaki bir key argument'ı: `interaction.pointer.press(primary)`, `interaction.keyboard.key(none)`, `interaction.gesture.pinch(change)`. |
| D3707 | Bir layer'ın, default'lar doldurulunca aynı event'i seçen iki handler key'i: `interaction.keyboard.key("Enter", press)` ile `interaction.keyboard.key("Enter")`. |
| R7011 | Bir payload alanında ya da readout'ta, culled bir item dışında, kopmuş, olmayan ya da hiç layout görmemiş bir thing olan bir `SpaceRef` argument'ı. |
| R7103 | Target'ı scroller olmayan bir `scroll` action'ı. |
| R7104 | Target'ı focusable hiçbir şeye çözülmeyen bir `focus` action'ı. |
| R7107 | Scroller'ın descendant'ı olmayan bir `scroll … to` hedefi. |

---
type: specification
status: current
scope: core
---

# data.schema: interaction, manipulation, scroll and input

Bu belge property’lerin yetkili dil tanımıdır; arayüz kontrolü ve engine şeması buradan beslenir. Tablodaki bir yeteneğin tanımlı olması, bugünkü runtime’da tamamlandığını göstermez.

Bu dosya ontology'nin 07 INTERACTION, 08 MANIPULATION, 09 SCROLL & VIEWPORT ve 10 INPUT alanlarının bütün `data.schema` satırlarını, evrensel convention'ların kataloğunu ([00-model](00-model.md) §16) ve bu dört alana ait kuralları verir: pointer, jest, klavye, focus ve cursor satırları ile payload'ları; selection scope'ları, doğrudan manipülasyon, sürükle-bırak ve clipboard; scroller'lar, zoom, pan, virtualization ve snapping; text input'lar, düzenleme ve commit. Entry kaydı, class'lar, `none` kuralı, default'lar, shorthand'ler, activation, bind leaf'ler, readout'lar ve options facet'i [00-model](00-model.md)'dedir. Pointer dizileri, key zinciri, focus istekleri ve dispatch gibi alanlar arası davranışlar [06-behavior](../06-behavior.md)'dadır; burada tekrarlanmaz, bağlantı verilir.

## Okuma

- Her ontology kategorisi bir tablodur. Satırlar ontology sırasıyla yazılır; bu sıra satırların `order`'ı ve canonical property sırasıdır ([00-model](00-model.md) §5). Bütün satırların `since` değeri `"1.0"`'dır. Tabloda olmayan bir path bilinmeyen path'tir (D2102).
- Kolonlar ve notes etiketleri [00-model](00-model.md) §1'de, options notasyonu §15.2'de tanımlıdır. `—` default'u entry'nin değer tutmadığını söyler; default'u `none`'dır (group, alternative, handler).
- Bu alanlarda static leaf ve declaration yoktur. Bind leaf'ler `bind held` ya da `bind edge` etiketini taşır; `self.<path>` effective değerlerini okur.
- `payload` etiketi `event`'in record type'ıdır ([00-model](00-model.md) §2). `position`, `delta` ve `offset` alanları parametreli bir readout gibi imzalarıyla yazılır, bir `SpaceRef` ile çağrılarak okunur (`event.position(local)`) ve boyanmış geometry'yi kullanır ([06-behavior](../06-behavior.md) §4.2). Type'ları `(space: SpaceRef) → Point`'tir: optional değildir, çünkü bu alanları taşıyan her event'in bir konumu vardır, sentezlenen event'ler dahil (P1, M4). Aynı adlı readout'lar değişmez: `interaction.pointer.position` `Point?` kalır ve pointer yokken `none` okur. Filter argument'larının eşleşmesi ve default'ları [06-behavior](../06-behavior.md) §3.2'dedir.
- Tablolardaki büyük harfli type adları `desen::` namespace'indedir: `Point`, `Rect`, `TextRange`, `SpaceRef`, `Modifiers`, `PointerButton`, `PointerType`, `ResizeZone`, `SwipeDirection`, `DropKind`, `Cursor` ve `Paint`. Tanımları [05-expressions-types-functions](../05-expressions-types-functions.md) §4'tedir; `TextRange` ve `Paint`'in alanlarının anlamı [02-appearance-content](02-appearance-content.md)'tedir. `Cursor`'ın üyeleri aşağıdaki alternative'lerdir.
- Büyük harfli sabit adları (SLOP, LONG_PRESS …) [07-runtime](../07-runtime.md) §17'nin engine sabitleridir. İşletim sisteminin bir kullanıcı ayarına karşılık gelenler (MULTI_CLICK, CARET_BLINK, WHEEL_LINE gibi) sadece fallback'tir (Platform hissi). Kodlar [10-diagnostics](../10-diagnostics.md)'te tanımlıdır.
- `mod`, `responsive.platform.os` `macos` ya da `ios` iken `cmd`, diğer platformlarda `ctrl`'dir.
- Satırlar ölçek adı yazmaz; sayı, uzunluk, açı ve renk seçenekleri `token T` ile package'ın type'ı uyan token'larıdır ([00-model](00-model.md) §15.2, §15.4). Options'taki `steps …` literal'leri geçici yer tutuculardır, normatif default değildir; notes'ta "`steps` are provisional" diye ayrıca işaretlenen satırlar zoom, rotasyon adımı ve `max-length`'tir. Token'sız bir package'a sunulacak default değerler tek açık sorudur ve [00-model](00-model.md) §15.4'tedir.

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
| C8 | Resize: `manipulation.resizable.axis` set | `hit-size` ile tanımlanan resize cursor'lı kenar ve köşe zone'ları; bir zone'daki sürükleme bildirir; Escape iptal eder; autoscroll çalışır. | M1, P3 |
| C9 | Döndürme: `manipulation.rotatable.enabled: true` | `hit-size` ve `hit-offset` ile tanımlanan `rotate` cursor'lı köşe zone'ları; iki temaslı touch ve trackpad rotasyonu; shift snapping'i tersine çevirir; Escape iptal eder. | M1, P3 |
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
| C21 | Geri istekleri: destination stack'i (`navigation.back` satırı) | Platformun geri input'u (Android geri tuşu ve hareketi, native iOS'ta kenardan kaydırma, tarayıcı geri tuşu, mouse back button'ı) `navigation.back` dispatch eder. Adres taşımayan isteğin default'u top overlay'i kapatır, yoksa top destination'ı pop eder, yoksa isteği platforma bırakır. Tarayıcı Back'i hedef adresi taşır; B3'teki önceki mount'a dönüş veya adresten yeniden kurma uygulanır. | [04-state-logic-data](04-state-logic-data.md) B3 |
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
| `interaction` | group | — | — | — | Domain: pointer, gesture and keyboard input, focus and cursor. No shorthand. |
| `interaction.pointer` | group | — | — | — | No shorthand. Input from a mouse, pen, touch or assistive technology. Events and readouts follow the primary pointer: the mouse, the pen or the first touch contact; other contacts only feed `interaction.gesture`. Hit-testing, dispatch targets, capture, cancellation and gesture claims are in [06-behavior](../06-behavior.md) §4.12, §5. |
| `interaction.pointer.click` | handler | `action \| list<action>` | — | actions | payload `{ position: (space: SpaceRef) → Point, delta: (space: SpaceRef) → Point, button: PointerButton, type: PointerType, pressure: number, modifiers: Modifiers, target: thing, over: thing?, count: number }`. bubbles yes; builtins: dispatching `content.text.link` for a link run under the click ([02-appearance-content](02-appearance-content.md)), M3's reselection at click time; activation yes. A primary press and release that ends without a claim or cancellation ([06-behavior](../06-behavior.md) §5.7). Primary button only. `count` starts at 1 and increases within MULTI_CLICK; `delta` is the movement since the press. Activation keys (C1) and assistive `activate` also dispatch it (P1). |
| `interaction.pointer.double-click` | handler | `action \| list<action>` | — | actions | payload `{ position: (space: SpaceRef) → Point, delta: (space: SpaceRef) → Point, button: PointerButton, type: PointerType, pressure: number, modifiers: Modifiers, target: thing, over: thing?, count: number }`, as in `click`. bubbles yes; builtins —; activation yes. Dispatched right after a `click` whose `count` is 2; both clicks are also dispatched. Word selection belongs to the press whose `count` is 2 (I3). |
| `interaction.pointer.hover` | handler | `action \| list<action>` | — | key `enter`, `leave`; actions | arguments `(phase: enter \| leave = enter)`. payload `{ position: (space: SpaceRef) → Point, type: PointerType, pressure: number, modifiers: Modifiers, target: thing }`. bubbles no; builtins —; activation no. This thing's `hovered` changed: `enter` when it becomes true, `leave` when it becomes false. Every thing whose `hovered` changes gets its own event; first the leaves from the deepest, then the enters from the outermost ([06-behavior](../06-behavior.md) §4.13). |
| `interaction.pointer.press` | handler | `action \| list<action>` | — | key enum primary, secondary, middle, back, forward or none; actions | arguments `(button: PointerButton? = primary)`. payload `{ position: (space: SpaceRef) → Point, button: PointerButton, type: PointerType, pressure: number, modifiers: Modifiers, target: thing, over: thing?, count: number }`. bubbles yes; builtins, on a primary mouse or pen press: focus (C1), pointer selection (M3), caret placement and the start of text selection (I3, [02-appearance-content](02-appearance-content.md)), setting up gesture claims; on a touch press: only setting up gesture claims; on a `back` press: the `navigation.back` follow-up (C21); activation yes. A button went down, or a touch or pen contact began. The press captures the pointer ([06-behavior](../06-behavior.md) §5.3). `count` is the count of the click this press starts. `prevent` cancels all built-ins of the press sequence, including those at release and click. |
| `interaction.pointer.release` | handler | `action \| list<action>` | — | key enum primary, secondary, middle, back, forward or none; actions | arguments `(button: PointerButton? = primary)`. payload `{ position: (space: SpaceRef) → Point, delta: (space: SpaceRef) → Point, button: PointerButton, type: PointerType, pressure: number, modifiers: Modifiers, target: thing, over: thing?, cancelled: boolean, moved: boolean }`. bubbles yes; builtins —; activation matching-press. The pressed button or contact lifted, or the press was cancelled (`cancelled: true`). Goes to the capture target wherever the pointer is. `delta` is the movement since the press; `moved` is true if the sequence passed SLOP. |
| `interaction.pointer.move` | handler | `action \| list<action>` | — | actions | payload `{ position: (space: SpaceRef) → Point, delta: (space: SpaceRef) → Point, type: PointerType, pressure: number, modifiers: Modifiers, target: thing, over: thing? }`. bubbles yes; builtins —; activation no. The pointer moved over the thing, or anywhere while this thing or a descendant holds the capture. Moves coalesce to one per pointer per frame and `delta` is their sum. |
| `interaction.pointer.wheel` | handler | `action \| list<action>` | — | actions | payload `{ position: (space: SpaceRef) → Point, wheel: Point, modifiers: Modifiers, type: PointerType, target: thing, over: thing? }`. bubbles yes; builtins: scroll, and zoom while ctrl or cmd is held (S8); activation no. A mouse wheel or a two-finger trackpad scroll. `wheel` is a `Point` in px and is positive toward the end of the content; a line is WHEEL_LINE, a page WHEEL_PAGE. |
| `interaction.pointer.context` | handler | `action \| list<action>` | — | actions | payload `{ position: (space: SpaceRef) → Point, button: PointerButton, type: PointerType, modifiers: Modifiers, target: thing, over: thing? }`. bubbles yes; builtins: the platform's edit menu on a text input and on selectable text (P7); activation yes. A context menu request: a secondary press (as a follow-up task, hit-tested again), a touch or pen `long-press` that is not `prevent`ed, a touch `tap` on the focused text input's selected range that is not `prevent`ed (I3), or the context key, Menu or shift+F10; the context of such a `long-press` or `tap` goes to that event's own target, not hit-tested again, with `over` the thing under the position now, and drops when that target no longer receives events; the context key targets the focused thing at its bottom-start corner with `type: keyboard` ([06-behavior](../06-behavior.md) §5.9). |
| `interaction.pointer.position` | readout | `(space: SpaceRef) → Point?` | `none` | read; space: enum screen, viewport, world, local or things | `layout`. The primary pointer's current location in that space. `none` when there is no pointer: no hovering mouse or pen, no contact, or outside the window without pointer capture. While capture lasts it also reports positions outside the window. The payload field of the same name, `event.position(space)`, is a non-optional `Point` (Okuma). |
| `interaction.pointer.delta` | readout | `(space: SpaceRef) → Point` | `{ x: 0, y: 0 }` | read; space: enum screen, viewport, world, local or things | `layout`. The movement of the last dispatched move, converted as a vector. The payload field of the same name, `event.delta(space)`, is also a non-optional `Point`; its meaning is on each event's row (Okuma). |
| `interaction.pointer.button` | readout | `PointerButton?` | `none` | read | The button pressed now: if more than one is pressed, the first in `PointerButton` order; `none` if none is pressed. In a payload, the button that went down or up. |
| `interaction.pointer.type` | readout | `PointerType` | `mouse` | read | The kind of the last pointer input. `keyboard` marks clicks and contexts made with keys, `assistive` those made with assistive technology (P1). |
| `interaction.pointer.pressure` | readout | `number` | `0` | read | `range 0..1`. A pen or touch reports hardware pressure; a mouse reports 0.5 while a button is pressed and 0 otherwise; synthesized events report 0. |
| `interaction.pointer.hovered` | readout | `boolean` | `false` | read | True while a mouse or a hovering pen hit-tests this thing or a descendant: passthrough, clipping and `z` count ([06-behavior](../06-behavior.md) §4.12). Touch never hovers. A disabled thing reads false. |
| `interaction.pointer.pressed` | readout | `boolean` | `false` | read | True while `captured` is true and the deepest thing hit-tested at the pointer's current position is this thing or a descendant: false on leaving, true again on returning. False on a disabled thing and after a cancellation. Keys never set it. |
| `interaction.pointer.captured` | readout | `boolean` | `false` | read | True from a primary press whose capture target is this thing or a descendant until that capture ends, wherever the pointer is. Keyboard and assistive activation never set it. A disabled thing reads false. |
| `interaction.pointer.approaching` | readout | `boolean` | `false` | read | True while the primary pointer is outside the thing and moving toward it (P6). A thing that has not seen layout, is culled or is effectively invisible reads false. |
| `interaction.pointer.passthrough` | leaf | `boolean` | `false` | bool | `no-anim`. Hit-testing skips the ordinary border box; events, hover and the cursor go to what is below it. Children and explicitly enabled resize/rotate zones are still hit-tested (M1). Not inherited. |

### Gesture

| path | class | type | default | options | notes |
|---|---|---|---|---|---|
| `interaction.gesture` | group | — | — | — | No shorthand. Touchscreen and trackpad gestures. A gesture's target is the deepest thing hit under its contact, or under the center of the two contacts, when the gesture begins. Recognition of two contacts is in [06-behavior](../06-behavior.md) §5.8. |
| `interaction.gesture.tap` | handler | `action \| list<action>` | — | actions | payload `{ position: (space: SpaceRef) → Point, type: PointerType, count: number, modifiers: Modifiers, target: thing }`. bubbles yes; builtins, only on touch: focus (C1), pointer selection (M3), caret placement (I3); on the focused text input's selected range the range stays and a `context` follow-up comes instead of the caret placement (I3, P7); activation yes. A touch or pen contact that ends without a claim or a long-press. Dispatched right before the same contact's `click`. `count` increases within MULTI_CLICK. |
| `interaction.gesture.long-press` | handler | `action \| list<action>` | — | actions | payload `{ position: (space: SpaceRef) → Point, type: PointerType, target: thing }`. bubbles yes; builtins: the `context` follow-up, with the edit menu on a text input and on selectable text (P7); activation yes. A touch or pen contact held for LONG_PRESS within its movement threshold (SLOP_TEXT_CARET for a pending touch caret drag, otherwise SLOP). On selectable text the word is selected first; on the focused text input's selected range the range stays (I3). On a drag source or a child of a reorderable the contact lifts the drag instead and `long-press` is not dispatched ([06-behavior](../06-behavior.md) §5.8). The contact then produces no tap or click. |
| `interaction.gesture.swipe` | handler | `action \| list<action>` | — | actions | payload `{ position: (space: SpaceRef) → Point, direction: SwipeDirection }`. bubbles yes; builtins —; activation no. A single-contact touch drag that ends past the unchanged SWIPE thresholds, or a discrete native swipe already recognized by macOS. The native callback reports direction without inventing touch distance or speed. `direction` is a physical `SwipeDirection`; `position` is the raw touch press origin or the actual native callback position. The scroll the raw drag made stays. |
| `interaction.gesture.pinch` | handler | `action \| list<action>` | — | key enum change, start, end; actions | arguments `(phase: change \| start \| end = change)`. payload `{ position: (space: SpaceRef) → Point, scale: number }`. bubbles yes; builtins: zoom (C15, S6); activation no. A two-contact touch pinch or a trackpad pinch. `scale` accumulates since `start` and is 1 at `start`; `position` is the center. |
| `interaction.gesture.rotate` | handler | `action \| list<action>` | — | key enum change, start, end; actions | arguments `(phase: change \| start \| end = change)`. payload `{ position: (space: SpaceRef) → Point, angle: angle }`. bubbles yes; builtins: driving the nearest `manipulation.rotatable` ancestor-or-self (M1); activation no. A two-contact touch rotation or a trackpad rotation. `angle` accumulates since `start` and is positive clockwise. |

### Keyboard

| path | class | type | default | options | notes |
|---|---|---|---|---|---|
| `interaction.keyboard` | group | — | — | — | No shorthand. Input from a hardware or on-screen keyboard. Routing, key names, chords, matching and the built-in key chain are in [06-behavior](../06-behavior.md) §6. Keys consumed by IME composition are never dispatched. |
| `interaction.keyboard.key` | handler | `action \| list<action>` | — | key name: none or keyname; phase: enum press, release; actions | arguments `(name: text? = none, phase: press \| release = press)`. A name outside the key names of [06-behavior](../06-behavior.md) §6.2 is D2108; `ArrowStart` and `ArrowEnd` resolve by the effective `layout.direction` of the handling thing. payload `{ target: thing, key: text, physical: text, text: text?, modifiers: Modifiers, repeat: boolean }`. bubbles yes; builtins, for press, the whole built-in chain of [06-behavior](../06-behavior.md) §6.6, in order: text editing and line commit (I3, I4), history keys (C19), link activation (C18), Tab traversal (C1, C4), manipulation keys (M1, C12), Space pan setup (C16), focus-scope keys (C2, C3), activation and selection keys (C1, M3), mod+a in window text selection (C18), clipboard chords (M4), the context key (C1), scroll keys (S9) and the overlay Escape (C20); for release, Space activation (C1); activation: yes for press, except for Escape and modifier keys; matching-press for release. A key went down (auto-repeats included, `repeat: true`) or up. |
| `interaction.keyboard.shortcut` | handler | `action \| list<action>` | — | key chord; actions | arguments `(chord: text)`. The chord is required: the path alone is D2701; a malformed chord is D2108. payload `{ target: thing, key: text, physical: text, text: text?, modifiers: Modifiers, repeat: boolean }`. bubbles yes; builtins: the key chain of the same press; activation: like a `key` press. A press or auto-repeat whose set of held modifiers equals the chord's; it matches in the same dispatch as `key` ([06-behavior](../06-behavior.md) §6.3). |
| `interaction.keyboard.composition` | handler | `action \| list<action>` | — | key enum start, update, end; actions | arguments `(phase: start \| update \| end = start)`. payload `{ text: text }`. bubbles yes; builtins — (composition cannot be cancelled); activation inherit (an `end` from `compose-end` is in an activation task, those from `compose` and `compose-cancel` are not; [06-behavior](../06-behavior.md) §4.9). IME composition in the focused text input: `text` is the preedit at `start` and `update` and the committed text at `end`; `""` if the composition was cancelled. |
| `interaction.keyboard.modifiers` | readout | `Modifiers` | `{ shift: false, alt: false, ctrl: false, cmd: false, mod: false }` | read | The modifier keys held now. Global: every thing reads the same value. It is also a payload field. |
| `interaction.keyboard.held` | readout | `list<text>` | `[]` | read | The names of the keys held now, in the order they were pressed. Global. |

### Focus

| path | class | type | default | options | notes |
|---|---|---|---|---|---|
| `interaction.focus` | group | — | — | — | No shorthand. Keyboard focus. At most one thing in the window is focused, embedded packages included. Focus and selection are separate. Focus requests and their order, Tab order, reveal, modality and layer focus are in [06-behavior](../06-behavior.md) §7. |
| `interaction.focus.focusable` | leaf | `boolean \| auto` | `auto` | enum auto; bool | `eff`, `no-anim`. Effective value: whether the thing can take focus now. `auto` is true for a text input whose `input.editable` is true, false for others. Never focusable: a thing that is disabled, invisible, unmounted or playing its exit, and a thing in a layer below the top layer. conventions C1. |
| `interaction.focus.autofocus` | leaf | `boolean` | `false` | bool | `no-anim`. The thing requests focus when it mounts or becomes visible; the order of these requests is in [06-behavior](../06-behavior.md) §7.2. |
| `interaction.focus.focus-order` | leaf | `number` | `0` | steps 0 to the sibling count − 1; token number | `no-anim`. Tab order among siblings: ascending, ties in child order; each child's subtree as a whole before the next child. Never global; `layout.child.order`, `z` and transforms never change it. |
| `interaction.focus.focus-scope` | group | — | — | — | No shorthand. `activators: trap, navigation, typeahead, entry, restore`. While the group is active the thing is a focus scope. Its members are the focusable things whose nearest focus-scope ancestor, not counting themselves, is this thing; membership follows the mounted tree across template and slot boundaries. conventions C5. |
| `interaction.focus.focus-scope.trap` | leaf | `boolean` | `false` | bool | `no-anim`. While focus is inside the scope, Tab and shift+Tab cycle through the Tab stops of its subtree. The trap does not take focus by itself, and every other focus request passes through it. conventions C4. |
| `interaction.focus.focus-scope.navigation` | leaf | `(horizontal-arrows \| vertical-arrows \| arrows \| grid)?` | `none` | enum horizontal-arrows, vertical-arrows, arrows, grid | `no-anim`. Arrow keys, Home and End move focus among the members and the scope becomes a single Tab stop. The movement for each value is in [06-behavior](../06-behavior.md) §7.10. conventions C2. |
| `interaction.focus.focus-scope.wrap` | leaf | `boolean` | `false` | bool | `no-anim`. Arrow navigation continues from the last member to the first and back; never for Home, End or `grid`. No effect without `navigation` (D2105). |
| `interaction.focus.focus-scope.typeahead` | leaf | `boolean` | `false` | bool | `no-anim`. Typing moves focus to a member by its accessible name. conventions C3. |
| `interaction.focus.focus-scope.entry` | leaf | `first \| last \| selected \| last-focused` | `first` | enum first, last, selected, last-focused | `no-anim`. The member that takes focus when focus enters the scope as a whole. `first` and `last` are in Tab order; `selected` is the first member in Tab order whose `manipulation.selected` is true; `last-focused` is the member that last took focus in this scope instance. The first member if the chosen member does not exist or is not focusable. |
| `interaction.focus.focus-scope.restore` | leaf | `thing \| previous \| skip` | `previous` | enum previous, skip; things | `no-anim`. Where focus goes when the scope closes with focus inside: `previous` is the thing that was focused right before focus last entered the scope; a thing is that thing; `skip` moves on to the next fallback of [06-behavior](../06-behavior.md) §7.5. A target that is gone or not focusable is skipped. An expression that yields `none` leaves the leaf unassigned; the leaf falls to its next source, or to `previous` if there is none ([00-model](00-model.md) §6.1). |
| `interaction.focus.focused` | leaf | `boolean` | `false` | bool; lvalue boolean | `no-anim`. `bind edge`: on a thing that cannot take focus, `true` becomes `false`. Effective value: whether the thing is focused now; a disabled thing reads false. With an lvalue: a change to true focuses the thing, a change to false while the thing is focused clears focus, and every focus change is written back by the sync step ([07-runtime](../07-runtime.md) §7.4). With any other expression: every change of its value moves focus the same way and nothing is written. |
| `interaction.focus.focus-visible` | readout | `boolean` | `false` | read | True while the thing is focused and one of these holds: the focus move was made in a task in keyboard modality; the modality has been keyboard since then; the thing is a text input whose `input.editable` is true; or the focused link run qualifies ([06-behavior](../06-behavior.md) §7.7). The engine draws no ring; the design reads this. |
| `interaction.focus.focus-within` | readout | `boolean` | `false` | read | True while the thing or a descendant is focused; template interiors, slot fills, fixed things and an embedded package hosted inside count. A disabled thing reads false. |

### Cursor

| path | class | type | default | options | notes |
|---|---|---|---|---|---|
| `interaction.cursor` | mode-group | `Cursor` | `auto` | enum of `Cursor` | `eff`, `no-anim`. `alternatives: auto, default, pointer, i-beam, vertical-i-beam, crosshair, move, grab, grabbing, not-allowed, wait, progress, help, context-menu, copy, alias, zoom-in, zoom-out, resize-horizontal, resize-vertical, resize-diagonal-down, resize-diagonal-up, resize-column, resize-row, rotate, hidden, custom`. Effective value: the resolved cursor (P4), never `auto`. Only `custom` has a configuration. A CSS cursor name is D2406, with the fix-it of P2. |
| `interaction.cursor.auto` | alternative | — | — | — | The resolved cursor of the logical parent (P4). |
| `interaction.cursor.default` | alternative | — | — | — | The platform's arrow. |
| `interaction.cursor.pointer` | alternative | — | — | — | A pointing hand; for links and controls. |
| `interaction.cursor.i-beam` | alternative | — | — | — | Horizontal text insertion. |
| `interaction.cursor.vertical-i-beam` | alternative | — | — | — | Vertical text insertion. |
| `interaction.cursor.crosshair` | alternative | — | — | — | Precise selection. |
| `interaction.cursor.move` | alternative | — | — | — | Something will be moved. |
| `interaction.cursor.grab` | alternative | — | — | — | Something can be grabbed. |
| `interaction.cursor.grabbing` | alternative | — | — | — | Something is being dragged. |
| `interaction.cursor.not-allowed` | alternative | — | — | — | The action is not allowed here. |
| `interaction.cursor.wait` | alternative | — | — | — | Busy; input is not accepted. |
| `interaction.cursor.progress` | alternative | — | — | — | Busy; input is still accepted. |
| `interaction.cursor.help` | alternative | — | — | — | Help is available. |
| `interaction.cursor.context-menu` | alternative | — | — | — | A context menu is available. |
| `interaction.cursor.copy` | alternative | — | — | — | Dropping copies. |
| `interaction.cursor.alias` | alternative | — | — | — | Dropping makes a link. |
| `interaction.cursor.zoom-in` | alternative | — | — | — | Zooming in. |
| `interaction.cursor.zoom-out` | alternative | — | — | — | Zooming out. |
| `interaction.cursor.resize-horizontal` | alternative | — | — | — | Resizing left and right. |
| `interaction.cursor.resize-vertical` | alternative | — | — | — | Resizing up and down. |
| `interaction.cursor.resize-diagonal-down` | alternative | — | — | — | Resizing from top left to bottom right. |
| `interaction.cursor.resize-diagonal-up` | alternative | — | — | — | Resizing from bottom left to top right. |
| `interaction.cursor.resize-column` | alternative | — | — | — | Moving a column divider. |
| `interaction.cursor.resize-row` | alternative | — | — | — | Moving a row divider. |
| `interaction.cursor.rotate` | alternative | — | — | — | Rotating. |
| `interaction.cursor.hidden` | alternative | — | — | — | No cursor is shown. |
| `interaction.cursor.custom` | alternative | — | — | — | A cursor drawn from a vector. |
| `interaction.cursor.custom.image` | leaf | `vector?` | `none` | vectors | `no-anim`. The cursor image, at its intrinsic size; scaled down, keeping its aspect ratio, to fit 64 × 64 px. With `none` the shell shows `default`. |
| `interaction.cursor.custom.hotspot` | leaf | `Point` | `{ x: 0, y: 0 }` | record x: steps 0, 4, 8, 12, 16, 24, 32; y: the same | `no-anim`. The point of the image, in px from its top-left, that corresponds to the pointer position. |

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
3. Pointer'ın altındaki bir resize ya da rotate zone'u kendi cursor'ını gösterir (M1): dönüşümsüz kenarlarda `resize-horizontal` ya da `resize-vertical`, sol üst ve sağ alt köşelerde `resize-diagonal-down`, sağ üst ve sol alt köşelerde `resize-diagonal-up`. Transform varsa sürülen yönün viewport'taki doğrultusuna en yakın yatay/dikey/çapraz cursor seçilir. Rotate zone'larında `rotate` gösterilir.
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
- Core, etkin cursor ya da cursor image'ının density'si değiştiğinde ve frame başına en çok bir kez shell'e cursor isteği gönderir. İstek symbol'ü taşır.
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
- **Menü.** Shell platformun kendi edit menüsünü gösterir: secondary press'te ve context tuşunda bir context menüsü, touch long-press'te ve I3'teki odaktaki text input'un seçili aralığına düşen tek touch tap'te bir selection callout. Engine menü çizmez; shell sadece platform API'lerini kullanır. Request'ler ve shell tarafı [09-engine-publish-security](../09-engine-publish-security.md) §5.10'dadır.
- **Açılış.** Menü `interaction.pointer.context`'in ve touch `interaction.gesture.long-press`'in built-in'idir: text input'ta ve seçilebilir text'te bir context isteği ya da bir touch long-press onu açar; odaktaki text input'un seçili aralığına düşen tek touch tap'i de bir `context` follow-up'ı üretir ([06-behavior](../06-behavior.md) §4.1, §5.8, §5.9). `context`'in tek built-in'i budur.
- **Komutlar.** Menüden seçilen kes, kopyala ve yapıştır M4'ün clipboard komutları olarak dispatch edilir; tümünü seç I3'teki gibi çalışır ([02-appearance-content](02-appearance-content.md) TX13). Callout'tan seçilen tümünü seç, callout'u yeni seçim için yeniden açar ([09-engine-publish-security](../09-engine-publish-security.md) §5.10).
- **İptal.** `interaction.pointer.context`, touch `long-press` ya da seçili aralığa düşen touch `tap` değerindeki `prevent` menüyü o event için iptal eder.
- Başka her menü tasarlanır: örneğin bir paste button'ı metni `manipulation.clipboard.paste`'in `event.text`'inden okur ya da `system.clipboard.read`'i çağırır ([05-motion-responsive-system-structure](05-motion-responsive-system-structure.md)).

---

## 08 · MANIPULATION

| path | class | type | default | options | notes |
|---|---|---|---|---|---|
| `manipulation` | group | — | — | — | No shorthand. Domain: direct manipulation. Built-in gestures never change the thing: they report through events and readouts, and the design writes the result (M1). |
| `manipulation.draggable` | group | — | — | enum move, copy, link | `shorthand (move \| copy \| link)? → effect`. `activators: effect`. Drag and drop from this thing, carrying `manipulation.payload` (M2). Never moves the thing. `manipulation.draggable.axis` and `.bounds` are D2102; the fix-it goes to `manipulation.movable.axis` and `.bounds`. conventions C10. |
| `manipulation.draggable.effect` | leaf | `(move \| copy \| link)?` | `none` | enum move, copy, link | `no-anim`. When set, the thing is a drag source. The effect tells the drop target and other apps what the drag means; the cursor shows it (P3). Modifier keys never change it. |
| `manipulation.draggable.preview` | leaf | `snapshot \| hidden` | `snapshot` | enum snapshot, hidden | `no-anim`. `snapshot`: the thing's subtree is repainted with DRAG_PREVIEW_OPACITY as a top overlay layer, moves with the pointer since the drag began and is never hit-tested; the thing stays in place. `hidden`: nothing follows the pointer. |
| `manipulation.draggable.start` | handler | `action \| list<action>` | — | actions | payload `{ payload: any, position: (space: SpaceRef) → Point, modifiers: Modifiers }`. bubbles no; builtins —; activation no. A drag began from this thing: a primary drag past SLOP that this thing claimed, or a touch contact that was lifted and moves ([06-behavior](../06-behavior.md) §5.6, §5.8). |
| `manipulation.draggable.end` | handler | `action \| list<action>` | — | actions | payload `{ payload: any, position: (space: SpaceRef) → Point, dropped: boolean, target: thing? }`. bubbles no; builtins —; activation no. The drag ended. `dropped` is true when an accepting drop target took it (`target` is that thing) or another app accepted it as a platform drag (`target: none`). Escape, a cancellation or a drop anywhere else gives `dropped: false` and `target: none`. |
| `manipulation.droppable` | group | — | — | list of enum files, plain-text, payload | `shorthand list<DropKind> → accepts`. `activators: accepts`. A drop target for drags from this package and from other apps (M2). conventions C11. |
| `manipulation.droppable.accepts` | leaf | `list<DropKind>` | `[]` | list of enum files, plain-text, payload | `no-anim`. `files`: files from the OS. `plain-text`: text from the OS, from a text selection or from a text payload. `payload`: the payload of an in-app drag source. |
| `manipulation.droppable.drop` | handler | `action \| list<action>` | — | actions | payload `{ payload: any, files: list<file>, text: text?, position: (space: SpaceRef) → Point, source: thing?, modifiers: Modifiers }`. bubbles yes; builtins —; activation yes. An accepted drag was dropped on this drop target. `payload` and `source` are set for in-app drags; `files` holds the dropped files, `text` the plain text. The files can only be read in this task's gesture chain ([09-engine-publish-security](../09-engine-publish-security.md)). |
| `manipulation.movable` | group | — | — | enum horizontal, vertical, both | `shorthand (horizontal \| vertical \| both)? → axis`. `activators: axis`. Moving the thing by dragging or with the arrow keys: it reports, the design writes (M1). conventions C7. |
| `manipulation.movable.axis` | leaf | `(horizontal \| vertical \| both)?` | `none` | enum horizontal, vertical, both | `no-anim`. The axes on which offsets are reported. |
| `manipulation.movable.bounds` | leaf | `thing?` | `none` | things | `no-anim`. Limits the reported offsets so that the thing's starting box, shifted by `offset`, stays inside this thing's box (M1). |
| `manipulation.movable.start` | handler | `action \| list<action>` | — | actions | payload `{ position: (space: SpaceRef) → Point, modifiers: Modifiers }`. bubbles no; builtins —; activation no. A move began. |
| `manipulation.movable.move` | handler | `action \| list<action>` | — | actions | payload `{ delta: (space: SpaceRef) → Point, offset: (space: SpaceRef) → Point, position: (space: SpaceRef) → Point, modifiers: Modifiers }`. bubbles no; builtins —; activation no. The thing moved: `delta` since the previous event, `offset` since the start; both are clamped by `axis` and `bounds`; `position` is never clamped. |
| `manipulation.movable.end` | handler | `action \| list<action>` | — | actions | payload `{ offset: (space: SpaceRef) → Point, position: (space: SpaceRef) → Point, cancelled: boolean }`. bubbles no; builtins —; activation no. The move ended. `cancelled` is true after Escape or a cancelled press; the design then restores the starting values. |
| `manipulation.resizable` | group | — | — | enum horizontal, vertical, both | `shorthand (horizontal \| vertical \| both)? → axis`. `activators: axis`. Resizing the thing by dragging its edges and corners (M1). conventions C8. |
| `manipulation.resizable.axis` | leaf | `(horizontal \| vertical \| both)?` | `none` | enum horizontal, vertical, both | `no-anim`. Selects resize zones when `hit-size` is positive: `horizontal` the left and right edge bands, `vertical` the top and bottom bands, `both` the four bands and the four corner squares. |
| `manipulation.resizable.hit-size` | leaf | `number?` | `none` | steps 8, 12, 16, 24, 32; token number | `no-anim`, `range ≥ 0`. Kenar bandının tam genişliği ve köşe karesinin kenarı, fiziksel ekran px cinsindendir; kamera ve Thing ölçeğinden bağımsızdır. `none` veya sıfır pointer resize alanı üretmez. `axis` yapılandırmasıdır (M1). |
| `manipulation.resizable.lock-aspect-ratio` | leaf | `boolean` | `false` | bool | `no-anim`. Preserves the actual laid-out width/height ratio measured at the start of the resize; false reports free resizing. Configuration of `axis` (M1). |
| `manipulation.resizable.start` | handler | `action \| list<action>` | — | actions | payload `{ zone: ResizeZone, position: (space: SpaceRef) → Point, modifiers: Modifiers }`. bubbles no; builtins —; activation no. A resize began from `zone` (a `ResizeZone`). |
| `manipulation.resizable.resize` | handler | `action \| list<action>` | — | actions | payload `{ zone: ResizeZone, delta: (space: SpaceRef) → Point, offset: (space: SpaceRef) → Point, position: (space: SpaceRef) → Point, modifiers: Modifiers }`. bubbles no; builtins —; activation no. A zone was dragged; offsets follow the zone, non-negative dimensions and `lock-aspect-ratio` (M1). The design writes the resulting dimensions and position. |
| `manipulation.resizable.end` | handler | `action \| list<action>` | — | actions | payload `{ zone: ResizeZone, offset: (space: SpaceRef) → Point, cancelled: boolean }`. bubbles no; builtins —; activation no. The resize ended or was cancelled. |
| `manipulation.rotatable` | group | — | — | bool | `shorthand boolean → enabled`. `activators: enabled`. Rotating the thing (M1). conventions C9. |
| `manipulation.rotatable.enabled` | leaf | `boolean` | `false` | bool | `no-anim`. Enables rotation; pointer zones require a positive `hit-size`. A drag in a zone, or a two-contact touch or trackpad rotation over the thing or a descendant, reports an angle around `geometry.transform.origin`. |
| `manipulation.rotatable.hit-size` | leaf | `number?` | `none` | steps 8, 12, 16, 24, 32; token number | `no-anim`, `range ≥ 0`. Köşenin dış çevresindeki kare halkanın kalınlığı, fiziksel ekran px cinsindendir. `none` veya sıfır pointer rotate alanı üretmez. `enabled` yapılandırmasıdır (M1). |
| `manipulation.rotatable.hit-offset` | leaf | `number` | `0` | steps 0, 4, 6, 8, 12; token number | `no-anim`, `range ≥ 0`. Köşe merkezi ile kare halkanın iç sınırı arasındaki uzaklık, fiziksel ekran px cinsindendir. Resize ölçüsünden bağımsızdır. `enabled` yapılandırmasıdır (M1). |
| `manipulation.rotatable.step` | leaf | `angle?` | `none` | steps 1deg, 5deg, 15deg, 45deg, 90deg; token angle | `no-anim`, `range > 0deg`: a runtime value outside it is treated as `none`. Snaps the reported angle to multiples of the step; shift inverts snapping (M1). `steps` are provisional. |
| `manipulation.rotatable.start` | handler | `action \| list<action>` | — | actions | payload `{ position: (space: SpaceRef) → Point, modifiers: Modifiers }`. bubbles no; builtins —; activation no. A rotation began. |
| `manipulation.rotatable.rotate` | handler | `action \| list<action>` | — | actions | payload `{ angle: angle, change: angle, modifiers: Modifiers }`. bubbles no; builtins —; activation no. `angle` is the rotation since the start, positive clockwise and snapped; `change` is the rotation since the previous event. |
| `manipulation.rotatable.end` | handler | `action \| list<action>` | — | actions | payload `{ angle: angle, cancelled: boolean }`. bubbles no; builtins —; activation no. The rotation ended or was cancelled. |
| `manipulation.selectable` | leaf | `boolean` | `false` | bool | `no-anim`. The thing is an item of its nearest selection scope; its value in the selection is its `identity.id` (M3). conventions C6. |
| `manipulation.selection` | group | — | — | — | No shorthand. `activators: mode`. A selection scope over the items whose nearest scope is this thing (M3). conventions C6. |
| `manipulation.selection.mode` | leaf | `(single \| multiple)?` | `none` | enum single, multiple | `no-anim`. Makes the thing a selection scope. `single` uses `value`, `multiple` uses `values`; the other mode's leaf has no effect (D2105 if the mode is a literal). |
| `manipulation.selection.value` | leaf | `text?` | `none` | ids; lvalue `text?` | `no-anim`. `bind held`: no normalization. The id of the selected item in single mode. With an lvalue: two-way; the lvalue's type must be exactly `text?` (D2107). With any other expression: one-way; built-in selection changes are discarded. |
| `manipulation.selection.values` | leaf | `list<text>` | `[]` | list of ids; lvalue `list<text>` | `no-anim`. `bind held`: no normalization; authored unknown, unmounted and duplicate ids remain (M3 §8). The selected ids in multiple mode, in selection order. Binding is as for `value`, with the exact type `list<text>` (D2107). |
| `manipulation.selection.required` | leaf | `boolean` | `false` | bool | `no-anim`. The user can never empty the selection. Selects nothing by itself. |
| `manipulation.selection.follows-focus` | leaf | `boolean` | `false` | bool | `no-anim`. Arrow and typeahead focus moves within the scope also select the newly focused item (M3). No effect in a scope that is neither `interaction.focus.focus-scope.navigation` nor `.typeahead` (D2105). |
| `manipulation.selected` | readout | `boolean` | `false` | read | True while the thing is an item and its id is in its scope's value, even when it is disabled. |
| `manipulation.dragging` | readout | `boolean` | `false` | read | True while a gesture this thing owns lasts: a move, resize or rotation of it, a drag from it, or its own reorder drag. A disabled thing reads false. |
| `manipulation.drag-over` | readout | `boolean` | `false` | read | True while the thing is the drop target of an accepted drag, or the container a reorder drag is over. A disabled thing reads false. |
| `manipulation.payload` | leaf | `any` | `none` | record; text | `no-anim`. Values and lists in scope are offered as expression kinds ([00-model](00-model.md) §15.5). The data the thing carries when it is dragged or reordered. A `text` payload is also offered to other apps as plain text. It must map to JSON: a value whose static type does not map is D2406. |
| `manipulation.editable` | leaf | `boolean` | `true` | bool | `eff`, `no-anim`. Effective value: the AND over this thing and its ancestors. A lock: while false, the thing and its subtree claim no move, resize, rotate or reorder gestures and ignore their keys, accept no drops, dispatch no `cut` or `paste`, and treat their text inputs as `input.readonly`. Selection, focus, scroll, copying and dragging out still work. Never makes text editable. |
| `manipulation.reorderable` | group | — | — | enum within, across | `shorthand (within \| across)? → scope`. `activators: scope`. Reordering the thing's children by dragging or with alt+arrow keys; the rules are in [06-behavior](../06-behavior.md) §5.6. conventions C12. |
| `manipulation.reorderable.scope` | leaf | `(within \| across)?` | `none` | enum within, across | `no-anim`. `within`: children stay inside this thing. `across`: children also move to and from other reorderables with the same `group`. Only `horizontal`, `vertical`, `wrap` and `grid` flows reorder; no effect in an `overlay` or `free` flow (D2105). |
| `manipulation.reorderable.group` | leaf | `text?` | `none` | text | `no-anim`. Reorderables with the same group text exchange children in `across` mode. |
| `manipulation.reorderable.reorder` | handler | `action \| list<action>` | — | actions | payload `{ item: thing, from: number, to: number, source: thing, payload: any }`. bubbles yes; builtins —; activation yes. A child was dropped at a new position; dispatched to the receiving container. `from` is the child's index among the source's participating children, `to` the final index, `item` the child, `source` the source container and `payload` the child's `manipulation.payload`. The temporary order ends at the task's commit; only a data change by the design keeps the new order. |
| `manipulation.clipboard` | group | — | — | — | No shorthand. Clipboard commands dispatched to the focused thing or to the top layer's root (M4): the events of C13, which every package has without a row ([00-model](00-model.md) §16 item 3). |
| `manipulation.clipboard.copy` | handler | `action \| list<action>` | — | actions | payload none. bubbles yes; builtins: the copy default (M4); activation yes. A copy command. A handler puts its own data on the clipboard with the `copy` action ([06-behavior](../06-behavior.md)). |
| `manipulation.clipboard.cut` | handler | `action \| list<action>` | — | actions | payload none. bubbles yes; builtins: the cut default (M4); activation yes. A cut command. |
| `manipulation.clipboard.paste` | handler | `action \| list<action>` | — | actions | payload `{ payload: any, files: list<file>, text: text?, position: (space: SpaceRef) → Point }`. bubbles yes; builtins: the paste default (M4); activation yes. A paste command; the fields are in M4. |

### Manipulation kuralları

**M1. Jestler rapor eder, tasarım yazar.**
- `manipulation.movable`, `.resizable`, `.rotatable`, `.draggable` ve `.reorderable`'ın jestleri thing'i hiç değiştirmez. Event'ler ve readout'larla rapor ederler; sonucu tasarım yazar. Geometry leaf'leri bind leaf değildir. Tek yönlü `structure.spread` ve kapalı template'lerle çalışan model budur.
- **Movable payload'ı.** `position(space)` pointer'ın konumudur ve clamp edilmez. `delta(space)` ve `offset(space)` `axis`'e ve `bounds`'a göre clamp edilir. `bounds` her eksende offset'i, thing'in başlangıçtaki kutusu `offset` kadar kaydırıldığında `bounds` thing'inin kutusunun içinde kalacak şekilde sınırlar; thing o eksende `bounds`'tan büyükse o eksendeki offset 0'dır.
- **Movable ve klavye.** Focus'taki movable bir thing'de bir ok tuşu thing'i MOVE_KEY_STEP, shift ile MOVE_KEY_STEP_SHIFT kadar taşır; sadece `axis`'in eksenleri etkilenir. İlk basış `start` ve `move`, her auto-repeat `move`, tuşun bırakılması `end` dispatch eder. Yatay oklar aynalanmaz, çünkü offset'ler fizikseldir. Klavyeyle taşımada `position`, thing'in başlangıçtaki kutusunun merkezi artı `offset`'tir.
- **Resizable.** Zone'ların tam genişliği `manipulation.resizable.hit-size` ile screen px olarak yazılır ve zone'lar thing'in transform'unu izler. Engine bir genişlik seçmez; none/0 pointer zone'u üretmez. Zone'lar thing'in hit alanına aittir: kutudan taşan kısımları dahil, thing'in adımında children'dan önce hit-test edilir; ancestor'ların clipping'i onları yine keser ([06-behavior](../06-behavior.md) §4.12). `passthrough` gövdeyi geçirir; açık resize/rotate zone'larını kapatmaz. Zone'lar görünür kutu veya tutamaç çizmez; bunlar tasarımın kendi Thing'leridir. 1.0'da klavyeyle resize yoktur.
- **Resizable payload'ı ve oran kilidi.** Başlangıçtaki yerel boyut ve koordinat eksenleri jest boyunca sabittir. `position(space)` clamp edilmez. `offset(local)` köşede sürülen iki kenarın, tek kenarda o kenarın yer değiştirmesidir; `delta` önceki offset'ten farktır. Boyutlar sıfırın altına düşmez. `lock-aspect-ratio: true`, başlangıçtaki gerçek width/height oranını korur; width veya height sıfırsa oran üretmez, R7005 bildirir ve jest başlamaz. Köşede önerilen boyut çifti başlangıç boyut vektörü üzerine izdüşürülür ve ölçek en az sıfırdır. Yatay tek kenarda height değişimi `offset.y`'ye, dikey tek kenarda width değişimi `offset.x`'e pozitif boyut değişimi olarak konur; bu eksen merkez çevresinde büyür. Önerilen kutuda köşede karşı köşe, tek kenarda karşı kenar sabit kalır; son yerleşimi olağan geometry/layout kuralları belirler. Başka space'lerde offset/delta aynı yerel vektörün dönüşümüdür. Kilit yoksa tek kenarın diğer ekseni sıfırdır. Shift kilidi örtük değiştirmez; tasarım isterse leaf'i bir ifadeyle kurar. `geometry.size.aspect-ratio`'nun fit türetmesi ve G10 min/max önceliği değişmez; boyutları yazan tasarım bu yerleşim kurallarına tabidir.
- **Rotatable.** Zone'lar köşe merkezli kare halkaların Thing gövdesi dışında kalan bölümleridir ve transform'u izler. İç yarı genişlik `hit-offset`, dış yarı genişlik `hit-offset + hit-size` olarak yazılır; iç kare çıkarılır. Böylece yatay, dikey ve çapraz yaklaşım aynı çevreye ulaşır. Ölçü ve uzaklığı tasarım yazar; engine resize boyutundan örtük bir uzaklık türetmez. None/0 genişlik pointer zone'u üretmez. İki davranışın alanları örtüşebilir: ortak noktada resize önceliklidir. Köşelerde kesintisiz geçiş için `resizable.axis: both` ile rotate iç sınırı resize yarı genişliğine eşit ya da küçük, dış sınırı ise daha büyük yazılır. Thing'in ya da bir descendant'ının üstündeki iki temaslı touch rotasyonu ya da trackpad rotasyonu en yakın rotatable ancestor-or-self'i sürer; `angle` jestin birikmiş açısıdır ve snap edilir. Shift snapping'i tersine çevirir: `step` yoksa açı ROTATE_SHIFT_SNAP'e snap eder, `step` varsa snapping kapanır. 1.0'da klavyeyle rotasyon yoktur.
- **İptal.** Jest sürerken Escape ya da press'in iptali ([06-behavior](../06-behavior.md) §5.5) jesti `cancelled: true` ile bitirir; tasarım başlangıç değerlerini geri koyar. Escape bu sırada handler'lara dispatch edilmez.
- **History.** Press'ten release'e bir jest, bütün task'larıyla birlikte tek bir `state.history` adımıdır; bir ok tuşunun auto-repeat dizisi de tek adımdır ([04-state-data-contract](../04-state-data-contract.md)).
- **Autoscroll.** Move, resize, drag and drop ve reorder sürerken autoscroll [06-behavior](../06-behavior.md)'daki kurala uyar.
- `manipulation.editable` etkin değeri false olan bir thing bu jestleri claim etmez ve tuşlarını yok sayar.

**M2. Sürükle-bırak taşımak değildir.**
- `manipulation.draggable` sadece sürükle-bırak'tır: effect, preview ve payload. Thing'i taşımaz; taşımak `manipulation.movable`'ın işidir.
- **Basış snapshot’ı.** Kaynağın payload ve effect’i gerçek primary basışın handler/emit/follow-up işlemleri tamamlandığında, aynı normal değerlendirme ve savepoint bütçesi altında bir kez sabitlenir. Yerel drop ve native taşıma bu aynı değeri kullanır; SLOP/lift anındaki sonraki state yeniden okunmaz. Başarısız snapshot task’ı uygunluk vermez. Snapshot start event’i veya platform offer’ı değildir; gerçek SLOP/lift ve claim sırası değişmez. İptal, canlı source/sequence kaybı ve uygunluk kaybı snapshot’ı bırakır.
- **Web dış aktarım rezervasyonu.** Aynı gerçek basıştaki kaynak ve renderer’ın ürettiği gerçek preview pikselleri, basış snapshot’ıyla birlikte o sequence için sabittir. Sonraki hareketin görünüş/draggable ayarı kaynak veya görüntüyü yeniden seçmez. Hazırlık start/claim/lift değildir; gerçek native başlangıç aynı canlı rezervasyonu bir kez tüketir. İşlenmiş iptal/kapanış ve owner/sequence/file yetkisi kaybı onu bırakır; geç Worker cevabı geçmiş callback’i veya yeni basışı yetkilendiremez ([09](../09-engine-publish-security.md) §5.10).
  Gerçek `dragstart` rezervasyonu tüketmeden önce host’un işlediği iptal/kapanış veya owner/sequence/file yetkisi kaybı başlangıcı engeller. DataTransfer’a teslimden sonra Core kendi oturumunu ve adapter kaydını emekli edebilir; dış alıcıya verilmiş veriyi geri alma ya da OS aktarımını zorla durdurma garantisi yoktur. Henüz host’a ulaşmamış bir Worker değişikliği senkron callback tarafından bilinmiş sayılmaz. Normal tamamlanma ve kullanıcının platform iptali gerçek native terminalle izlenir ([HTML aktarım modeli](https://html.spec.whatwg.org/multipage/dnd.html#drag-and-drop-processing-model), [tarayıcı iptal sınırı](https://developer.mozilla.org/en-US/docs/Web/API/HTML_Drag_and_Drop_API/Drag_operations#dragging_over_elements_and_specifying_drop_targets)).
- **Native provider hazırlığı.** Tamamlanmış basış veriyi/effect’i sabitler; gerçek platform item sorgusu o anki Frame’in preview’unu ister. Sorgu ve session custody’si sürükleme başlatmaz. Gerçek hareketin lift/SLOP/claim kabulünü Core bildirir; bu kabulden önce provider içerik vermez. Hareketsiz kaldırıp bırakma yine hiçbir start/end üretmez ([09](../09-engine-publish-security.md) §5.3).
- **Seçili metin.** Açık authored draggable effect/payload yokken uygun metin seçimi intrinsic Copy ve yalnız `plain-text` taşır; kaynak değerden otomatik kesmez. Açık authored kaynak kendi effect/payload sahibini kullanır.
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
   - `event.position(space)`: pointer'ın son bilinen konumu, yani pointer pencere içindeyken gelen son pointer ya da wheel input'unun konumu (bir `leave` onu ne değiştirir ne siler); hiç pointer konumu yoksa event'in dispatch edildiği thing'in settled `bounds(viewport)` dikdörtgeninin merkezi, istenen space'e çevrilmiş (P1'deki gibi). Optional değildir (Okuma).
6. `system.clipboard.read` ham istek olarak kalır: gesture'a bağlıdır, `{ text, files }` okur ve özel girdiyi hiçbir zaman döndürmez ([05-motion-responsive-system-structure](05-motion-responsive-system-structure.md)).

---

## 09 · SCROLL & VIEWPORT

| path | class | type | default | options | notes |
|---|---|---|---|---|---|
| `scroll` | group | — | — | — | No shorthand. `activators: scrollable`. Domain: scrolling, panning and zooming the content of a scroller (S1). `scroll.zoom`, `scroll.pan` and `scroll.snap` declare their own activators. |
| `scroll.scrollable` | leaf | `boolean` | `false` | bool | `no-anim`. Makes the thing a scroller (S1). A record literal like `{ axis: vertical }` is D2111; the fix-it is `scroll.scrollable: true` plus a `scroll.axis` line. No effect on a text input (D2105, I9). conventions C14. |
| `scroll.axis` | leaf | `horizontal \| vertical \| both` | `vertical` | enum horizontal, vertical, both | `no-anim`. The scrolled axes. Zoom scales both axes whatever this says (S6). |
| `scroll.offset` | leaf | `Point` | `{ x: 0, y: 0 }` | lvalue `Point`; record | `no-anim`. `bind held`: on each scrolled axis, clamped to `0..scroll.extent` unless `scroll.pan.bounds` is `unbounded`; 0 on an axis that is not scrolled. Effective value: after the clamp, the correction tied to zoom, and anchoring (S4, S6, S13). The world point shown at the viewport's top-left, in content px before zoom. |
| `scroll.extent` | readout | `Point` | `{ x: 0, y: 0 }` | read | `layout`. The largest offset on each axis: max(0, content size − viewport size ÷ zoom); 0 on an axis that is not scrolled and on a thing that is not a scroller (S3). `self.scroll.offset.y >= self.scroll.extent.y - 24` means "near the end". |
| `scroll.overscroll` | group | — | — | — | No shorthand. What happens at the edges. Bouncing or stopping at the edge is engine behavior and follows the platform (Platform hissi); the design's only choice is chaining. |
| `scroll.overscroll.chain` | leaf | `boolean` | `true` | bool | `no-anim`. When this scroller cannot move, the scroll passes to the next scroller outside (S8, S9). `false` keeps it; a menu or a dialog should do so. |
| `scroll.active` | readout | `boolean` | `false` | read | True while this scroller owns an ongoing user wheel/zoom sequence, pinch, pan or scrollbar thumb drag (S8). Includes momentum packets. False on a thing that is not a scroller. Authored offset/zoom changes, anchoring and focus reveal do not activate it. |
| `scroll.momentum` | readout | `boolean` | `false` | read | True while the scroller moves by the glide of a released touch fling or of trackpad momentum input; a thing that is not a scroller reads false. Momentum is engine behavior and cannot be set (Platform hissi). |
| `scroll.snap` | group | — | — | enum proximity, mandatory | `shorthand (proximity \| mandatory)? → mode`. `activators: mode, align, stop`. The resting positions of scroll (S11). `mode` is set on a scroller (D2105 elsewhere); `align` and `stop` on its descendants. |
| `scroll.snap.mode` | leaf | `(proximity \| mandatory)?` | `none` | enum proximity, mandatory | `no-anim`. `mandatory`: scroll stops at the nearest snap position. `proximity`: only at one within SNAP_PROXIMITY. |
| `scroll.snap.align` | leaf | `(start \| center \| end)?` | `none` | enum start, center, end | `no-anim`. Makes the thing a snap position of its nearest ancestor scroller whose `snap.mode` is set; aligns its start, center or end with the viewport's. `start` and `end` are logical on the horizontal axis. |
| `scroll.snap.stop` | leaf | `boolean` | `false` | bool | `no-anim`. A fling cannot pass this snap position; so a pager advances one page per swipe. No effect without `snap.align` on the same thing (D2105). |
| `scroll.scrollbar` | group | — | — | enum auto, visible, hidden | `shorthand auto \| visible \| hidden → visibility`. The core draws scrollbars above the scroller's children; they take no layout space (S12). |
| `scroll.scrollbar.visibility` | leaf | `auto \| visible \| hidden` | `auto` | enum auto, visible, hidden | `no-anim`. `auto`: shown while scrolling and while the pointer is over the hit strip, then fades per SCROLLBAR. `visible`: always shown while the axis can scroll. `hidden`: never shown. |
| `scroll.scrollbar.color` | leaf | `color` | `#80808099` | token color | The thumb's color. There is no visible track. |
| `scroll.scrollbar.thickness` | leaf | `length` | `6` | token length | `px only`, `range ≥ 0`. The thumb's thickness. |
| `scroll.zoom` | group | — | — | — | No shorthand. `activators: min, max`. Scaling a scroller's content (S6); no effect on a thing that is not a scroller (D2105). conventions C15. |
| `scroll.zoom.value` | leaf | `number` | `1` | steps 0.25, 0.5, 1, 2, 4; lvalue `number`; token number | `no-anim`. `bind held`: clamped to `min..max`. The content scale. Pinch, and wheel with ctrl or cmd, keep `origin` fixed; every other change keeps the viewport center fixed. The offset is corrected in both cases (S6). `steps` are provisional. |
| `scroll.zoom.min` | leaf | `number` | `1` | steps 0.1, 0.25, 0.5, 1; token number | `no-anim`, `range > 0`: a runtime value outside it is treated as 1. The smallest scale. `steps` are provisional. |
| `scroll.zoom.max` | leaf | `number` | `1` | steps 1, 2, 4, 8, 16, 32, 64; token number | `no-anim`, `range > 0`: a runtime value outside it is treated as 1; a runtime value below `min` is treated as `min`. The largest scale. The user zooms only while this is above `min`. `steps` are provisional. |
| `scroll.zoom.origin` | leaf | `pointer \| center` | `pointer` | enum pointer, center | `no-anim`. The point that stays fixed while a gesture zooms: the pointer or pinch center, or the viewport center. |
| `scroll.pan` | group | — | — | — | No shorthand. `activators: drag, bounds`. Moving a scroller's content by dragging, and its limits; no effect on a thing that is not a scroller (D2105). |
| `scroll.pan.bounds` | leaf | `content \| unbounded` | `content` | enum content, unbounded | `no-anim`. `content` keeps the offset within `0..extent`. `unbounded` frees it on the scrolled axes, as on an infinite canvas. |
| `scroll.pan.drag` | leaf | `list<primary \| middle \| space>` | `[]` | list of enum primary, middle, space | `no-anim`. The mouse and pen drags that pan: a primary drag, a middle drag, or a primary drag while Space is armed. Touch drags always pan and need no entry. Claims are in [06-behavior](../06-behavior.md) §5.6. conventions C16. |
| `scroll.virtualization` | leaf | `boolean` | `false` | bool | `no-anim`. Legacy compatibility property; it does not enable or disable automatic scroller culling (S7). |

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
- Kaydırılan bir eksende flow o eksende sınırsız alanla dizilir. Sınırları sonlu bir scroller'da içerik children'ının o eksendeki `%` ve `fill` boyutları scroller'ın content box'ına göre çözülür. `scroll.pan.bounds: unbounded` ise o eksende available size ve boyut referansı belirsizdir; `%` ve `fill` içerikten ölçülür. Görünür kutu içerik Thing'lerine boyut, grow/stretch ya da dağıtım alanı vermez. İçerik boyutu flow'un fit boyutu artı iki yandaki padding'dir ve extent hesabında scroller'ın kendi kutu boyutundan küçük tutulmaz; böylece zoom'lanmış bir görünüm bütün kutu boyunca pan edilebilir.
- Kaydırılmayan eksende içerik content box'ta her zamanki gibi dizilir.
- İçerik görünen alandan küçükken `justification`, `alignment` ve `distribution` onu kaydırma yokmuş gibi yerleştirir; `unbounded` pan'in kaydırılan eksenleri görünür alana göre hizalanmaz.
- Kaydırılan bir eksende boyutu `fit` olan scroller o eksende içerik boyutunu alır, sonra kendi min ve max'ı uygulanır. Böylece `max`'ı olan bir `fit` scroller max'a kadar büyür, ötesinde kaydırır. Eksen kullanılabilir alan, `max` veya aspect ratio ile sınırlanmıyorsa viewport boyutunu bulmak için içerik, iç içe virtual item'lar dahil, gerçek ölçülür; bu ölçümde S7'nin tahmini boyutları kullanılmaz.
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
  - w, değişiklikten önce gösterilen görünümden, yani effective (clamp edilmiş) offset'ten ve eski effective zoom'dan hesaplanır; offset tek yönlüyse de böyledir.
  - Düzeltme zoom'un her değişikliğinde yapılır: tasarımın ya da tek yönlü ifadenin verdiği yeni bir değerde ve `min` ya da `max` değişip zoom'u yeniden clamp ettiğinde.
  - **İstisna:** tasarım aynı task'ta offset'i de yazarsa ya da tek yönlü offset ifadesi yeni bir değer verirse, offset olduğu gibi uygulanır ve düzeltilmez. Böylece bir handler kesin bir görünümü tek seferde kurar.

**S7. Virtualization.**
1. **Virtual item'lar.** Her scroller otomatik ayıklar; tasarımcının performans ayarı yapması gerekmez. Eski `scroll.virtualization` satırı kaynak uyumluluğu için kabul edilir, ayıklamayı açıp kapatmaz. Bir scroller S'nin virtual item'ı, `structure.each`'in ürettiği ve şu iki koşulu sağlayan her kopyadır: S'den ona sadece position'ı `relative` ya da `sticky` olan thing'ler üzerinden ulaşılır; yolda `absolute` ya da `fixed` bir thing, başka bir scroller ya da bir text input yoktur. Torunlar da sayılır.
2. **Boyutlar.** Layout görmüş bir item'ın ölçülmüş boyutu tutulur ve her layout'unda güncellenir. Item'ın veya alt ağacının yerleşim girdisi, içeriği ya da çocuk sırası değiştiğinde eski ölçüm geçersizdir; değişen item gerçek ölçülür. Geçersiz ölçüm grup ortalamasına katılmaz. Ölçülmemiş bir item, aynı parent altındaki aynı `each`'in diğer kopyalarının ölçülmüş boyutlarının ortalamasını tahmini boyut olarak alır. Hiçbir kopya ölçülmemişse item dizilir; ilk kopya bu yüzden hep ölçülür. Gerçek ölçüm, aynı sanallaştırma alanındaki torunların `fit` boyutunu tahminlerden değil içerikten hesaplar; pencere dışındaki torunlar bunun için dizilmez veya boyanmaz. İç içe scroller'lar bağımsız alanlardır. S3'teki sınırsız `fit` viewport ölçümü gerçek içerik boyutunu ister; viewport belirlendikten sonra S7'nin pencere ve culling kuralları uygulanır.
3. **Pencere.** S'nin world space'teki viewport'u, kaydırılan her eksende iki yana VIRTUALIZATION_MARGIN kadar genişletilmiş hâlidir.
4. **Culling.** S'nin içeriğinin her layout'unda virtual item'lar ölçülmüş ya da tahmini boyutlarıyla yerleştirilir. Kutusu pencereyle kesişmeyen item culled olur: kendisi ve subtree'si dizilmez, boyanmaz ve hit-test edilmez. Diğer item'lar dizilir ve ölçülür. Ölçüm item'ları pencereye sokar ya da çıkarırsa layout, frame başına pass sınırı içinde tekrarlanır ([07-runtime](../07-runtime.md) §7).
5. **Culled item mounted kalır.** State'leri, data source'ları, timer'ları, handler'ları, `logic.when` trigger'ları ve property değerlendirmesi sürer. `@{}` aramaları, focus alabilirlik, Tab sırası, focus scope ve selection scope üyeliği ve typeahead çalışır. Tahmini bounds ile semantics tree'de kalır. `lifecycle.appear` almaz; görünmüş bir thing'in culled olması `lifecycle.disappear` dispatch eder.
6. **Culling altında layout readout'ları.** Culled item'ın `geometry.space.bounds`'u, `content`'i ve `convert`'i yerleştirildiği kutuyu kullanır; `content` bu kutunun content box'ıdır. Descendant'ları item'a göre son dizildikleri kutuyu, hiç dizilmemişlerse item'ın origin'inde sıfır boyutlu bir kutuyu kullanır. Hiç dizilmemiş thing'lerde `content.text.metrics` ve `geometry.size.intrinsic` sıfır, `appearance.overflow` `{ x: false, y: false }`, `content.text.truncated` ve `geometry.position.sticky.stuck` false okur.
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
6. **Etkin jest.** `scroll.active`, wheel dizisinin yönlendirildiği scroller'da, pinch'in zoom scroller'ında ve pan veya scrollbar thumb sürüklemesinin sahibinde true'dur. Faz taşıyan wheel/pinch kendi bitişine kadar sürer; fazsız wheel ve momentum paketleri son paketten WHEEL_SEQUENCE_GAP geçince biter. Pointer yerinde kalsa da zamanın ilerlemesi readout'u günceller. Pencere odağı kaybolunca veya sahip scroller kaldırılınca false olur. Sadece bir offset/zoom ataması, anchoring ya da focus reveal bu kullanıcı jesti değildir. Readout gösterimi seçmez: tasarım, örneğin kaydırma sırasında hover işaretini gizlemeyi bununla kurabilir; genel `hovered` kuralı değişmez ([06](../06-behavior.md) §4.13).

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
3. **Atlandığı durumlar:** offset tek yönlüdür; o layout bu scroller'a bir `scroll` action'ı uygular; anchor kaldırılmıştır; doğrudan manipulation jesti scroller'ı kapsar ve sürmektedir ya da bu layout jestin son hareketini/iptalini uygular. Jest sahibinin kendisi ve alt ağacındaki scroller'lar, en yakın ancestor scroller'ın tüm alt ağacı ve ancestor scroller'lar kapsanır. Dıştan çizilmiş bir tutamaç da aynı scroll yüzeyinin içeriğini düzenleyebilir; anchoring bu hareketi camera offset'iyle geri almamalıdır. Yalnız otomatik anchoring telafisi durur; açık scroll/zoom, autoscroll, clamp ve normal layout devam eder. Bu yüzey dışındaki scroller'lar etkilenmez. Jest bittikten sonraki olağan içerik değişimleri yine anchoring kullanır.
   - Yukarıdaki istisnalar yoksa bir reveal'ı uygulayan layout anchoring'i atlamaz: önce anchoring'i uygular, sonra reveal'ı kendi konumlarından hesaplar ([06-behavior](../06-behavior.md) §7.8). Reveal'ın verdiği offset o layout'ta bir daha düzeltilmez.
   - Böylece reveal ile aynı task'ta üste içerik eklenirse görünüm yerinde kalır; odaklanan thing görünür kaldıysa reveal kaydırmaz.
4. **Niteliği.** Düzeltme bir kullanıcı scroll'u değildir: hiçbir animasyonu kesmez ve iki yönlü bir offset'e geri yazılır (S4).
5. Tahminler ölçüme dönüştüğünde (S7) ve `data.pagination`'ın `start` kenarına eski item'lar eklendiğinde içerik böylece yerinde kalır ([04-state-logic-data](04-state-logic-data.md)).

---

## 10 · INPUT

| path | class | type | default | options | notes |
|---|---|---|---|---|---|
| `input` | group | — | — | — | No shorthand. `activators: type`. Domain: text entry. A thing is a text input exactly when `input.type` is `line` or `multiline` (I1). It shows its value or its placeholder, styled with `content.text.*`. conventions C17. |
| `input.value` | leaf | `text` | `""` | text; lvalue `text` | `no-anim`. `bind held`: no normalization. The text. When not set, the input holds its own text and starts empty. With an lvalue: two-way; every accepted edit writes it in its own task, and IME composition writes only when it ends. With any other expression: the text follows it and user edits are discarded. |
| `input.type` | leaf | `(line \| multiline)?` | `none` | enum line, multiline | `no-anim`. `line`: a single line that scrolls horizontally; Enter commits (I4). `multiline`: wraps per `content.text.wrapping`, scrolls vertically, and Enter breaks the line. Tab never inserts; it moves focus. |
| `input.placeholder` | leaf | `text` | `""` | text | `no-anim`. Shown with the thing's text style while the value is empty. Names the input if nothing else names it ([05-motion-responsive-system-structure](05-motion-responsive-system-structure.md) A4). |
| `input.placeholder-fill` | leaf | `Paint?` | `none` | token color | The placeholder's paint. With `none`, `content.text.fill` at 50% alpha. |
| `input.editable` | leaf | `boolean` | `true` | bool | `no-anim`. While false the input only displays: it shows its value or placeholder; it has no caret, text selection, typing, IME or clipboard defaults; `focusable: auto` resolves to false; in the semantics tree it is static text named by its value. Turning it back on keeps the value and all state; there is no remount. |
| `input.readonly` | leaf | `boolean` | `false` | bool | `no-anim`. The user cannot change the value. Still allowed: focus, caret movement, selecting and copying. Off: typing, deleting, cut, paste, drop, IME and the input's own undo. The design's writes still apply. The semantics tree gets `readonly`. |
| `input.required` | leaf | `boolean` | `false` | bool | `no-anim`. A value that is empty after trimming whitespace is invalid. The semantics tree gets `required`. |
| `input.validation` | group | — | — | — | No shorthand. Whether the value is acceptable. Never blocks typing. |
| `input.validation.error` | leaf | `text?` | `none` | text | `no-anim`. An error message the design computes, for example with `logic.validate` ([04-state-logic-data](04-state-logic-data.md)). Makes any text input invalid and becomes its accessible description. |
| `input.validation.valid` | readout | `boolean` | `true` | read | True while the value is not both required and empty, `error` is `none`, and `formatting.mask`, if any, is complete. |
| `input.validation.touched` | readout | `boolean` | `false` | read | Becomes true when the user changes the value or an editing session ends (I4), until the thing remounts. Lets the design show errors only after interaction. |
| `input.formatting` | group | — | — | — | No shorthand. Rules for what the user types, pastes or drops (I5). The design's writes are never formatted. |
| `input.formatting.mask` | leaf | `text?` | `none` | text | `no-anim`. A pattern like `"(###) ###-####"`: `#` is a decimal digit (Unicode Nd), `A` a letter (Unicode L), `*` any grapheme, and `\` escapes the next character; every other character is a literal inserted automatically. Input beyond the pattern is discarded; the value keeps the literals. A malformed literal mask is D2108. No effect on a `multiline` input (D2105). |
| `input.formatting.case` | leaf | `(upper \| lower)?` | `none` | enum upper, lower | `no-anim`. Converts the entered text with Unicode simple case mapping, independent of locale. |
| `input.formatting.max-length` | leaf | `number?` | `none` | steps 8, 16, 32, 64, 128, 256, 512; token number | `no-anim`, `range integer ≥ 0`: a runtime value is floored, then at least 0. The most graphemes the value can hold; longer entries are truncated. `steps` are provisional. |
| `input.selection` | leaf | `TextRange` | `{ start: 0, end: 0 }` | lvalue `TextRange`; record start: steps 0 and the value's grapheme count; end: the same | `no-anim`. `bind edge`: clamped to the value's grapheme count, with `start <= end`. The selected range in grapheme indices; `start == end` is the caret. When not set: the first focus puts the caret at the end, an ordinary pointer press puts it at the pointer (the single selected-range press defers this to click; I3), and later focuses restore the last selection. With an lvalue: two-way. With any other expression: applied at mount and at every change of its value, and the user can still move it. |
| `input.caret` | group | — | — | — | No shorthand. The caret's look and position. Its blinking is engine behavior and follows the platform's setting (Platform hissi). |
| `input.caret.color` | leaf | `color?` | `none` | token color | With `none`: the text fill, or the first stop of a gradient fill. |
| `input.caret.width` | leaf | `length` | `2` | token length | `px only`, `range ≥ 0`. The caret's width. |
| `input.caret.position` | readout | `number` | `0` | read | The caret's grapheme index: the moving end of the selection. |
| `input.caret.bounds` | readout | `(space: SpaceRef) → Rect?` | `none` | read; space: enum screen, viewport, world, local or things | `layout`. The caret's rectangle; `none` while the input is not focused. It can anchor a suggestion popup. |
| `input.keyboard-type` | leaf | `default \| numeric \| decimal \| phone \| email \| url \| search` | `default` | enum default, numeric, decimal, phone, email, url, search | `no-anim`. The on-screen keyboard the shell requests. `numeric`, `decimal`, `phone`, `email` and `url` also turn off autocorrect and automatic capitalization; `default` and `search` keep the platform's settings. |
| `input.autocomplete` | leaf | `(name \| given-name \| family-name \| email \| username \| current-password \| new-password \| one-time-code \| tel \| organization \| street-address \| postal-code \| city \| country \| url \| birthday)?` | `none` | enum: the type's members, in type order | `no-anim`. The autofill hint the shell passes to the platform. `none` turns autofill off. |
| `input.secure-entry` | leaf | `boolean` | `false` | bool | `no-anim`. Masks the value; turns off copying, cutting, dragging out, IME and the input's own undo (I8). |
| `input.commit` | handler | `action \| list<action>` | — | actions | payload `{ value: text, cause: enter \| leave, changed: boolean }`. bubbles yes; builtins —; activation inherit. An editing session of this input ended (I4). `value` is the committed text; `cause` is `enter` or `leave`; `changed` is true if the value differs from its value at the start of the session. |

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
- **Mouse ve pen.** Seçili boyanmış aralığın içindeki tek, shift’siz primary press seçimi korur. Gerçek sürüklemede M2 aynı seçilmiş metni taşır; sürüklenmemiş, prevent edilmemiş kısa click normal caret’i basış konumuna bir kez yerleştirir. İptal bu ertelenmiş caret’i uygulamaz. Diğer press caret’i pointer’a koyar; shift mevcut seçimi uzatır; `count` 2 bir kelimeyi, `count` 3 bir paragrafı (iki `\n` arasındaki metni, `line` input'ta bütün değeri) seçer. Bu olağan seçme sürüklemesi SLOP sonrasında text-selection claim’iyle autoscroll yapar ([06-behavior](../06-behavior.md)); seçili metni taşıma aynı claim değildir. Secure-entry ve composition metni dışa aktarılmaz.
- **Touch seçimi.** Tek tap caret'i koyar; ardışık dokunuşların `count`'u MULTI_CLICK'e göre 2 ise kelimeyi, 3 ve üzeriyse input'un bütün değerini seçer. Long-press kelimeyi seçer. Odaktaki input'ta seçili bir aralığın boyanmış alanına düşen tek tap ya da long-press aralığı korur ve selection callout'u ister ([06-behavior](../06-behavior.md) §5.8); alanın dışında bu kurallar değişmez. Seçim bir aralıksa sıralı başlangıç ucunun üstünde, bitiş ucunun altında TOUCH_SELECTION_HANDLE daireleri ve aynı opak seçim renginde çubukları görünür. Çubuklar normal caret'in gerçek genişlik ve yüksekliğini, transform'unu ve metin viewport'u kırpmasını kullanır; daireler dönüştürülmüş çubuk ekseninin dış uçlarına bağlanır. Seçim aralıksa normal yanıp sönen caret boyanmaz; bu kural tutamaç sürüklemesi boyunca ve bütün pointer türlerinde de geçerlidir. Gerçek bir seçim tutamacı claim'i sürerken uçlar birleşirse daireler ve normal caret yerine tek, yanıp sönmeyen seçim rengi caret'i görünür. Bırakma veya iptalden sonra tek konumlu seçimin normal caret'i geri gelir; altında daire yoktur. Caret'in geometrisi, seçim uçları ve metin oturumu için hesaplanmaya devam eder.
- **Dikey caret'i sürükleme.** Normal sahne isabeti odaktaki input'u veriyorsa, gerçek caret dikdörtgenine TOUCH_SELECTION_TARGET'ın yarısı kadar uzaklıktaki bir touch press bir sürükleme adayı kurar. Press anında claim edilmez; SLOP_TEXT_CARET aşılınca metin seçimi claim'i olur ve caret taşınır. Bu sınır aşılmadan bırakma olağan tap, focus ve klavye etkinleştirmesini korur; uzun basma da aynı hareket sınırını izler. Alan başka bir kontrolün normal isabetini çalmaz.
- **İki seçim tutamacı.** Dairelerin tutma alanı TOUCH_SELECTION_TARGET'tır ([07](../07-runtime.md) §17); piksel yoğunluğu veya içerik zoom'u bu mantıksal boyutları küçültmez. Tutamaçlar aynı sahne layer'ındaki normal tasarımın üstünde ortak bir etkileşim katmanında boyanır ve test edilir; owner ve ancestor'ların gerçek clip'leri ile üst sahne layer'larının input önceliği korunur. Otomatik metin viewport'u yalnız daireyi kesmez; çubuklar ve geçici seçim caret'i normal caret gibi kırpılır. Görünür daire tutuşu önceliklidir. Yalnız genişletilmiş alan metnin görünür satırına denk gelirse normal caret yerleştirme önceliklidir; boş satır ve son harften sonraki satır alanı da buna dahildir. Kalan kesişmelerde parmağa en yakın uygun uç seçilir; eşit uzaklıkta karar sabittir. Boya ve efekt kuralları [schema/02](02-appearance-content.md) PA9–PA10'dadır.
- **Sürüklemenin ömrü.** İlk tutuş caret'i sıçratmaz; parmağın caret'e uzaklığı jest boyunca korunur. Bir uç diğerini geçebilir; sabit uç yerinde kalır. Claim edilmiş sürükleme tap veya kaydırma değildir; kenarda metne autoscroll uygular. Focus ya da `input.editable` kaybı, ikinci temas ve pointer iptali sürüklemeyi bitirir; oluşmuş seçim kalır. Readonly metinde seçim taşınabilir, değer değiştirilemez. Çizim, hedef seçimi ve sürükleme bütün shell'lerde aynı core davranışıdır; shell yalnız pointer akışını iletir.
- **IME.** Oluşturulan metin caret'te altı çizili gösterilir ve `input.value`'ya sadece composition bitince girer. Composition sürerken Enter sadece composition'ı onaylar; commit etmez ve satır kırmaz.

**I4. Commit.** Bir input'un **düzenleme oturumu**, `content.text.editing`'i true olduğu sürece sürer.
- **Enter.** `line` bir input'ta, composition dışında, Enter ya da shift+Enter değeri commit eder: `input.commit` `cause: enter` ile dispatch edilir, Enter tüketilir, focus input'ta kalır ve o anki değerle yeni bir oturum başlar. Uygulama bunu `interaction.keyboard.key("Enter")` değerindeki `prevent` ile iptal eder. `multiline` bir input'ta Enter satır kırar ve commit etmez.
- **Ayrılma.** Bir oturum, thing mounted kalırken `content.text.editing` false'a döndüğü için bittiğinde (focus ayrıldı, input readonly, düzenlenemez ya da disabled oldu, görünmez oldu), her iki type'ta `input.commit` `cause: leave` ile dispatch edilir. Bu commit iptal edilemez. Unmount olan bir input hiçbir şey dispatch etmez.
- **Sıra.** Bir pointer press'i focus'u bir input'tan ayırdığında commit, o press'in her etkisinden önce teslim edilir: seçim değişiklikleri ve press handler'ları dahil ([06-behavior](../06-behavior.md) §9.3). Commit bu yüzden her zaman düzenlenmekte olan thing'e ulaşır.
- `value` commit anındaki değerdir; `changed` bunun oturumun başındaki değerden farklı olup olmadığıdır. Commit her oturum sonunda dispatch edilir, değer değişmemiş olsa da. İlk commit `input.validation.touched`'ı true yapar.
- Oturum sürerken `input.type` kalkarsa oturum commit'siz biter; `input.commit` etkisizdir (I1).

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
- Kendi kaydırması içerik sınırlarına clamp edilir; isabet, caret ve çizim aynı sınırlandırılmış offset'i kullanır. Autoscroll'un sınırı aşan bir adımı, seçimi geçici olarak kaydırılmamış başka bir karaktere taşıyamaz.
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

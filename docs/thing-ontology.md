# Thing Capability Ontology

Desen'de her şey bir **thing** ile başlar. Thing, Desen'in en küçük ve tek yapı taşıdır; aldığı property'lerle her şeye dönüşebilir. Görünümü, davranışı ve state'i tamamen property'leriyle belirlenir.

Children'ı olan bir thing'e **things** denir. Bu ayrı bir tür değil, sadece bir addır; Desen'in bildiği tek tür thing'dir.

Aşağıdaki tree, bir thing'in sahip olabileceği capability'leri listeler. Bazı kelimeler (`transition`, `focus`, `role` gibi) birden fazla alanda geçer. Bu tekrar değildir; her birinin niyeti bulunduğu alana göre farklıdır. Bu yüzden bir kavramın gerçek adı tree'deki tam path'idir: `navigation.transition` ile `motion.transition` ayrı kavramlardır.

Her capability'nin runtime değeri okunabilir: `self.interaction.pointer.hovered`, `@list.scroll.offset`.

Ontology evrenseldir. Bir senaryo mevcut capability'lerle kurulamıyorsa yeni bir tür ya da bir component'e özel capability eklenmez; ontology evrensel bir capability ile genişletilir. Ölçüt: bu ontology ile yapılan Desen Editor, tasarımcının yaratıcılığıyla kendisinden daha gelişmiş bir editor üretebilmeli. Senaryolar: [samples](samples/README.md).

Tasarımcı kontrolleri için [property giriş sınıflandırması](property-controls.md), [tam parent–child kataloğu](property-catalog.md) ve [property ilişkileri incelemesi](property-relationships.md) bulunur. Bunlar mevcut şemayı ve önerilen arayüzü ayırır; aşağıdaki kavramsal ağaçtaki her başlık atanabilir bir property değildir.

```
THING
│
├── 01 · IDENTITY
│   ├── id
│   ├── name
│   ├── role
│   ├── tags
│   └── metadata
│
├── 02 · EXISTENCE
│   ├── visible
│   ├── enabled
│   ├── mounted
│   ├── opacity
│   └── conditional
│
├── 03 · GEOMETRY
│   │
│   ├── Position
│   │   ├── x / y / z
│   │   ├── relative
│   │   ├── absolute
│   │   ├── fixed
│   │   ├── sticky
│   │   ├── anchor
│   │   └── alignment
│   │
│   ├── Size
│   │   ├── width / height
│   │   ├── min
│   │   ├── max
│   │   ├── intrinsic
│   │   ├── fill
│   │   ├── fit
│   │   └── aspect-ratio
│   │
│   ├── Transform
│   │   ├── translate
│   │   ├── rotate
│   │   ├── scale
│   │   ├── skew
│   │   ├── origin
│   │   └── perspective
│   │
│   └── Space
│       ├── screen
│       ├── viewport
│       ├── world
│       ├── local
│       ├── convert (from → to)
│       └── bounds
│
├── 04 · LAYOUT
│   │
│   ├── Flow
│   │   ├── horizontal
│   │   ├── vertical
│   │   ├── wrap
│   │   ├── grid
│   │   ├── overlay
│   │   └── free
│   │
│   ├── Distribution
│   │   ├── gap
│   │   ├── padding
│   │   ├── alignment
│   │   ├── justification
│   │   └── distribution
│   │
│   └── Child constraints
│       ├── grow
│       ├── shrink
│       ├── basis
│       ├── span
│       └── order
│
├── 05 · APPEARANCE
│   │
│   ├── Fill
│   │   ├── color
│   │   ├── gradient
│   │   ├── image
│   │   └── material
│   │
│   ├── Border
│   │   ├── width
│   │   ├── color
│   │   ├── style
│   │   └── radius
│   │
│   ├── Effect
│   │   ├── shadow
│   │   ├── blur
│   │   ├── backdrop-blur
│   │   ├── blend
│   │   ├── filter
│   │   └── mask
│   │
│   ├── Clipping
│   └── Overflow
│
├── 06 · CONTENT
│   │
│   ├── Text
│   │   ├── value
│   │   ├── runs
│   │   ├── font
│   │   ├── weight
│   │   ├── size
│   │   ├── line-height
│   │   ├── tracking
│   │   ├── alignment
│   │   ├── fill
│   │   ├── stroke
│   │   ├── decoration
│   │   ├── wrapping
│   │   ├── overflow
│   │   ├── selection
│   │   └── editing
│   │
│   ├── Image
│   │   ├── source
│   │   ├── fit
│   │   ├── crop
│   │   └── sampling
│   │
│   ├── Vector
│   │   ├── path
│   │   ├── fill
│   │   ├── stroke
│   │   ├── boolean
│   │   └── winding
│   │
│   ├── Video
│   ├── Audio
│   ├── Canvas / custom drawing
│   └── Embedded content
│
├── 07 · INTERACTION
│   │
│   ├── Pointer
│   │   ├── click
│   │   ├── double-click
│   │   ├── hover
│   │   ├── press
│   │   ├── release
│   │   ├── move
│   │   ├── wheel
│   │   ├── context
│   │   ├── position
│   │   ├── delta
│   │   ├── button
│   │   ├── type
│   │   ├── pressure
│   │   ├── hovered
│   │   ├── pressed
│   │   └── passthrough
│   │
│   ├── Gesture
│   │   ├── tap
│   │   ├── long-press
│   │   ├── swipe
│   │   ├── pinch
│   │   └── rotate
│   │
│   ├── Keyboard
│   │   ├── key
│   │   ├── shortcut
│   │   ├── composition / IME
│   │   ├── modifiers
│   │   └── held
│   │
│   ├── Focus
│   │   ├── focusable
│   │   ├── autofocus
│   │   ├── focus-order
│   │   ├── focus-scope
│   │   ├── focused
│   │   ├── focus-visible
│   │   └── focus-within
│   │
│   └── Cursor
│
├── 08 · MANIPULATION
│   ├── draggable
│   ├── droppable
│   ├── movable
│   ├── resizable
│   ├── rotatable
│   ├── selectable
│   ├── selection
│   ├── selected
│   ├── dragging
│   ├── drag-over
│   ├── payload
│   ├── editable
│   ├── reorderable
│   └── clipboard
│
├── 09 · SCROLL & VIEWPORT
│   ├── scrollable
│   ├── axis
│   ├── offset
│   ├── overscroll
│   ├── momentum
│   ├── snap
│   ├── scrollbar
│   ├── zoom
│   ├── pan
│   └── virtualization
│
├── 10 · INPUT
│   ├── value
│   ├── type
│   ├── placeholder
│   ├── editable
│   ├── readonly
│   ├── required
│   ├── validation
│   ├── formatting
│   ├── selection
│   ├── caret
│   ├── keyboard-type
│   ├── autocomplete
│   └── secure-entry
│
├── 11 · STATE
│   ├── local state
│   ├── derived state
│   ├── external state
│   ├── binding
│   ├── default
│   ├── persistence
│   ├── synchronization
│   ├── history
│   ├── variables
│   └── mode
│
├── 12 · LOGIC
│   ├── when
│   ├── if
│   ├── else
│   ├── match
│   ├── compare
│   ├── and / or / not
│   ├── calculate
│   ├── derive
│   ├── validate
│   ├── after
│   ├── every
│   ├── debounce
│   ├── throttle
│   │
│   └── Functions
│       ├── math
│       ├── geometry
│       ├── text
│       ├── collection
│       ├── color
│       ├── time
│       └── identity
│
├── 13 · EVENTS
│   ├── on
│   ├── emit
│   ├── listen
│   ├── propagate
│   ├── capture
│   ├── prevent
│   └── custom events
│
├── 14 · ACTIONS
│   ├── set
│   ├── toggle
│   ├── increment
│   ├── add / remove
│   ├── show / hide
│   ├── focus
│   ├── scroll
│   ├── navigate
│   ├── open / close
│   ├── copy
│   ├── invoke
│   └── cancel
│
├── 15 · DATA
│   ├── value
│   ├── object
│   ├── collection
│   ├── binding
│   ├── query
│   ├── filter
│   ├── sort
│   ├── map
│   ├── aggregate
│   ├── pagination
│   ├── async source
│   ├── path
│   ├── tree
│   ├── schema
│   └── package
│
├── 16 · NETWORK / EXTERNAL
│   ├── request
│   ├── response
│   ├── stream
│   ├── websocket
│   ├── upload
│   ├── download
│   └── external action
│
├── 17 · NAVIGATION
│   ├── route
│   ├── destination
│   ├── history
│   ├── back
│   ├── deep-link
│   └── transition
│
├── 18 · TIME & MOTION
│   ├── duration
│   ├── delay
│   ├── easing
│   ├── transition
│   ├── animation
│   ├── keyframes
│   ├── spring
│   ├── timeline
│   └── repeat
│
├── 19 · RESPONSIVENESS
│   ├── viewport
│   ├── container
│   ├── orientation
│   ├── density
│   ├── pointer capability
│   ├── input capability
│   ├── platform
│   ├── preference
│   └── conditional properties
│
├── 20 · ACCESSIBILITY
│   ├── role
│   ├── label
│   ├── description
│   ├── value
│   ├── state
│   ├── live-region
│   ├── focus
│   ├── actions
│   ├── reading-order
│   ├── semantics
│   │
│   └── Relations
│       ├── controls
│       ├── labelled-by
│       ├── described-by
│       ├── owns
│       └── popup
│
├── 21 · SYSTEM
│   ├── clipboard
│   ├── file
│   ├── camera
│   ├── microphone
│   ├── notifications
│   ├── haptics
│   ├── share
│   ├── drag-and-drop
│   ├── window
│   └── permissions
│
├── 22 · LIFECYCLE
│   ├── create
│   ├── mount
│   ├── appear
│   ├── disappear
│   ├── update
│   ├── suspend
│   └── destroy
│
└── 23 · STRUCTURE
    ├── children
    ├── slot
    ├── template
    ├── parameters
    ├── instance
    ├── each
    ├── spread
    ├── recursion
    └── package
```

## Evrensel genişletmeler

Sample senaryolarından çıkan eksikler için 2026-09-26'da eklendi. Hiçbiri tek bir component'e özel değildir.

| Capability | Ne sağlar |
|---|---|
| `structure` | Yeni alan. `children`, `slot`, `template`, `parameters` ve `instance` yeniden kullanımı sağlar. `each` bir collection'ın her item'ı için bir thing üretir. `spread` property'leri data'dan alır. `recursion` bir template'in kendini kullanmasıdır. `package` başka bir Desen package'ını çalıştırır. Bunlarla bir tasarım belgesi data'dan çizilebilir; editor'ün canvas'ı buna dayanır. |
| `interaction.pointer.hovered`, `pressed`; `interaction.focus.focused`, `focus-visible`, `focus-within`; `manipulation.selected`, `dragging`, `drag-over` | Etkileşim state'leri okunabilir. `focus-within`, thing'in kendisi ya da subtree'sindeki bir thing focus'tayken true'dur. |
| `interaction.pointer.button`, `type`, `pressure` | Hangi tuşa basıldığı; mouse, pen ya da touch olduğu; pen basıncı. |
| `interaction.pointer.passthrough` | Thing event almaz, altındakine bırakır; children'ı event alabilir. |
| `interaction.gesture` | Eski adı Touch. Pinch, rotate ve swipe hem touchscreen'den hem trackpad'den gelir. |
| `interaction.keyboard.modifiers`, `held` | Shift, alt, ctrl ve cmd durumu; basılı tutulan tuşlar. |
| `manipulation.selection` | Selection scope: tek ya da çoklu, seçili değer, boş kalıp kalamayacağı. |
| `manipulation.payload` | Sürüklenen şeyin taşıdığı data. |
| `geometry.space.bounds` | Bir thing'in hesaplanmış çerçevesi, istenen space'te. |
| `content.text.runs` | Tek bir text içinde farklı stildeki aralıklar: bold, italic, code, link. Seçim ve satır kırma runs boyunca kesintisiz çalışır. |
| `content.text.fill`, `stroke` | Text'in rengi ya da gradient'i ve dış çizgisi. |
| `actions.cancel` | Süren bir action'ı durdurur: stream, upload ya da request. |
| `state.history` | Undo ve redo. |
| `state.variables`, `mode` | Adlandırılmış design variable'lar (token) ve bir subtree'ye uygulanan mode: light, dark ya da brand. |
| `logic.after`, `every`, `debounce`, `throttle` | Zamanlı logic. |
| `logic.functions` | Standart function'lar: math, geometry, text, collection, color, time, identity. |
| `data.path`, `tree` | İç içe data'da bir path'i okuma ve yazma; tree'de bulma, gezme ve düzleştirme. |
| `data.schema` | Ontology'nin kendisini data olarak okuma. Property panelleri kendini ontology'den kurar; ontology'ye eklenen her capability editor'de kendiliğinden düzenlenebilir olur. |
| `data.package` | Çalışan package'ın kendi dosyalarını data olarak okuma. `parse-package(self.data.package.files)` package'ın kendi belgesini verir; Desen'le yazılmış editor kendi package'ını böyle açar. 2026-09-28'de eklendi. |
| `accessibility.relations` | Thing'ler arası ilişkiler: `controls`, `labelled-by`, `described-by`, `owns`, `popup`. |

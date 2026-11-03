---
type: specification
status: current
scope: core
---

# Engine boundary, publishing and security

Desen’in platform, yayın ve güvenlik sınırlarını belirler. Core dili bilir; renderer çizim verisini, shell platform işlemlerini taşır. Bu bölüm normatiftir.

Bu bölüm engine'in dış dünyayla sınırını ve bir package'ın yayından cihaza yolunu tanımlar: pipeline ve sınır kuralı, renderer'a giden Frame ve draw part'lar, shell ile core arasındaki mesajlar ve request'ler, text-input protokolü, package archive'ı, hash ve yükleme, language major'leri ve required engine, package semver, publish kontrolleri ve adımları, release, CLI ve package'ın sandbox'ı. Mesajların core içinde nasıl işlendiği (frame, task, transaction) [07](07-runtime.md)'de, `bindings.json` ve binding adapter [04](04-state-data-contract.md)'te, `data.schema` satırları [schema/](schema/00-model.md) altındadır. Kodların metni [10](10-diagnostics.md)'dadır.

## 1. Pipeline

### 1.1 Aşamalar

```text
package archive ─verify hash→ files ─parse→ desen::Package ◀── the editor edits this data
  ─check(data.schema, contract, bindings.json?)→ typed document + diagnostics + required engine
  ─compile→ program: template tables, instantiation plans, bytecode, static @ paths
  ─instantiate→ thing tree + reactive graph ─tasks→ transactions ─recompute→ properties
  ─layout (text shaped in core)→ geometry ─paint→ Frame + semantics diff + requests
```

1. Bütün aşamalar `desen-core`'dadır. Core lexer, parser, formatter, checker, `data.schema`, compiler, runtime, layout ve text'i içerir.
2. **Source olarak dağıtım.** Package'lar source olarak, yani `.dsn` dosyaları ve asset'leriyle dağıtılır. Sınırdan hiçbir binary program biçimi geçmez. Engine package'ı yüklerken derler ve sonucu **compile cache**'te tutar. Cache key'i package hash'i (§7.2) ile engine'in tam version'ıdır (§8.3).
3. **Error-tolerant compile** sadece editor belgeleri içindir: canvas ve preview ([08](08-document-editor.md)). Yüklenen bir package'ın check error'ı varsa yükleme reddedilir (§7.3).
4. **Engine örneği.** Core headless ve tek thread'lidir, global state tutmaz. Her engine örneği ayrı bir değerdir. Bir engine örneği tek bir pencerede tek bir package çalıştırır. Embedded bir package, host'unun içinde çalışan bir sub-engine'dir ([08](08-document-editor.md)).
5. Core gelen hiçbir girdi yüzünden panic olmaz. Hatalar diagnostic, designed status ya da `load-result` olarak döner.

### 1.2 Crate'ler

| Crate | İçerik | Bağımlılığı |
|---|---|---|
| `desen-frame` | sınır type'ları: Frame, draw part'lar, mesajlar, request'ler | yok |
| `desen-core` | dilin tamamı ve runtime | `desen-frame` |
| `desen-render-geometry` | ortak saf Frame geometri/boya hazırlığı; piksel veya platform sahibi değildir | `desen-frame` |
| `desen-render-cpu` | bir Frame'i CPU piksellerine çevirir | `desen-frame`, `desen-render-geometry` |
| `desen-render-gpu` | Frame komut/geometri/efekt planı; native GPU yürütmesi platform köprüsündedir | `desen-frame`, `desen-render-geometry` |
| `desen-shell` | shell'lerin ortak parçası: core'u mesaj akışıyla sürer, Frame'leri piksel buffer'ına çizer, damage'ı piksel dikdörtgenlerine çevirir | `desen-core`, `desen-render-cpu` |
| `desen-shell-web` | web shell: WebAssembly ve küçük bir JavaScript katmanı | `desen-shell` |
| `desen-shell-native` | native shell'lerin platformdan bağımsız ortak parçası: yükleme politikası, oturum, environment okumaları, saklanan değerler, tick planı, dosya deposu | `desen-shell`, `desen-store` |
| `desen-shell-apple` | Apple shell'lerinin ortak çerçeve köprüleri: Objective-C çalışma zamanı, IOSurface/Quartz sunumu, `NSURLSession` HTTP, text input istemcisi, sürüm denetiminin bundle ayarı | `desen-shell-native` |
| `desen-shell-macos` | macOS shell: AppKit köprüsü | `desen-shell-apple` |
| `desen-shell-ios` | iOS shell: UIKit köprüsü | `desen-shell-apple` |
| `desen-agent` | ortak agent hattı: rehber, `desen_authoring` aracı, MCP yaşam döngüsü ve işin bağlam mesajı | `desen-core` |
| `desen-cli` | `desen` komutları (§11) | `desen-agent`, `desen-core` |
| `desen-store` | Genel sürümlü dosya deposu ve güvenli native dosya erişimi | `desen-core` |

1. Renderer crate'leri yalnız `desen-frame` ile ona bağlı saf `desen-render-geometry` matematiğini kullanır. Ortak geometri ne dili/core'u ne de platform/App'i görür; CPU piksel yürütmesi GPU için bir fallback değildir. Renderer'ın dili görmediğini derleyici garanti eder.
2. `desen-frame`, `desen-core`, `desen-render-geometry`, `desen-render-cpu`, `desen-render-gpu` ve `desen-shell` `#![forbid(unsafe_code)]` taşır. `desen-shell-native`'de `unsafe` yalnız `platform` modülündeki C kütüphanesi çağrılarındadır. CLI dosya işlemleri ve kayıt modeli güvenli Rust'tır. `unsafe` yalnız platform köprülerinde bulunur: shell işletim sistemi/bellek sınırı, CLI WebAssembly byte aktarımı, CLI işletim sistemi ağ/atomik klasör erişimi ve `desen-store` dosya descriptor erişimi. Ürün derlemelerine girmeyen geliştirme crate'i `desen-counting-allocator` da testlerde sistem ayırıcısını sarar. Her blok güvenlik gerekçesini taşır ([mühendislik kuralları](../engineering.md)).
3. Bu bölümdeki Frame, mesaj ve request type'ları `desen-frame`'in Rust type'larıdır. Dilde görünmezler ve `desen::` namespace'inde değildirler. Aşağıdaki type gösterimleri Desen kodu değil, bu verinin şemasıdır. Alanlarda geçen `Blend`, `Filter`, `Cursor`, `Environment`, `PointerButton` ve `Permission` dilin `desen::` type'larıdır ve aynı üyeleri taşır ([05](05-expressions-types-functions.md)).

## 2. Sınır kuralı

1. **Dili sadece core okur.** Desen metni, belgeler, adlar, path'ler, ifadeler ve ontology sadece `desen-core`'un içindedir.
2. **Renderer** sadece Frame alır (§3). Başka hiçbir şey almaz ve core'a hiçbir şey göndermez.
3. **Shell** çalışan engine örneğini sadece §4'teki mesajlarla sürer ve ondan sadece §5'teki çıktıları alır. Yükleme/güncelleme öncesinde arşiv ve bindings incelemesi Core'un saf byte API'sidir (`engine::package`): byte'ları ve beklenen yayın kimliği/version/engine/hash verisini alır; yalnız opak paket kimliği veya doğrulama sonucu verir. Syntax, belge ve binding modeli Core'da kalır; bu inceleme I/O yapmaz, bir engine örneği açmaz ve çalışma state'ini değiştirmez.
4. **Opak veri.** Bazı veriler sınırdan sadece opak byte'lar ya da type'lı request alanları olarak geçer. Shell bunları yorumlamaz:
   - package archive'ları ve `bindings.json`'ın byte'ları: shell saklar ve yükler;
   - saklanan değerler: hash'lenmiş adresler altındaki blob'lar (§5.5);
   - kullanıcıya görünen metin: semantics node'larında, text-input session'ında ve clipboard, share, notification ve window başlığı request'lerinde;
   - URL'ler: HTTP, image, media, embedded content ve `open-url` request'lerinde;
   - file referansları (§5.6).
5. Hiçbir shell ya da renderer arayüzü parsing, belge, syntax ağacı, ad, path ya da ifade açmaz. Hiçbir request bir Desen adı, path'i ya da ifadesi taşımaz.
6. **Çözülmüş değerler.** Token referansları (`var(…)`) ve mode'lar ([04](04-state-data-contract.md)), ifadeler, `%` uzunlukları ve `start`/`end` yönleri core'da çözülür. Renderer ve shell sadece çözülmüş değer görür.
7. **Tek giriş yolu.** Core hiçbir saati, rastgelelik kaynağını, locale'i, platform ayarını, font'u, dosyayı ya da ağı §4'teki mesaj stream'i dışından okumaz. Platform font'ları hiçbir zaman kullanılmaz ([02](02-package.md)). Bu kural determinizmin temelidir ([07](07-runtime.md)).

## 3. Frame: core → renderer

### 3.1 Yapı

```text
Frame    = { size: { width: u32, height: u32 },                   // device px
             root: Layer,
             resources: { add: list<Resource>, remove: list<u64> },
             damage: list<Rect> }
Layer    = { id: u64, transform: [f32; 9], opacity: f32, blend: Blend,
             blur: f32, filters: list<Filter>,
             backdrop: { rect: Rect, radii: Radii, blur: f32, saturation: f32 }?,
             clip: { rect: Rect, radii: Radii }?, mask: Layer?,
             parts: list<Part> }
Part     = { id: u64 } and one of:
             rect  { bounds: Rect, radii: Radii, fill: Paint?,
                     borders: { top: Border, right: Border, bottom: Border, left: Border },
                     shadows: list<Shadow> }
             text  { glyphs: list<{ glyph: u64, x: f32, y: f32 }>, size: f32, paint: Paint,
                     stroke: { paint: Paint, width: f32 }? }
             image { image: u64, source: Rect, dest: Rect, sampling: smooth | pixelated,
                     addressing: clamp | repeat }
             path  { commands: list<Command>, fill-rule: nonzero | evenodd, fill: Paint?,
                     stroke: Stroke? }
             layer { layer: Layer }
Resource = glyph { id: u64, commands: list<Command>,
                   color-layers: list<{ commands: list<Command>, color: RGBA8 | foreground }>? }
         | image { id: u64, width: u32, height: u32, pixels: bytes }  // RGBA8, premultiplied
         | media { id: u64, width: u32, height: u32 }                  // pixels from the shell
Point    = { x: f32, y: f32 }
Rect     = { x: f32, y: f32, width: f32, height: f32 }
Radii    = [{ x: f32, y: f32 }; 4]         // top-left, top-right, bottom-right, bottom-left
Border   = { width: f32, paint: Paint, style: solid | dashed | dotted }
Shadow   = { x: f32, y: f32, blur: f32, spread: f32, color: RGBA8, inset: boolean }
Stroke   = { paint: Paint, width: f32, cap: butt | round | square,
             join: miter | round | bevel, miter: f32, dash: list<f32>, offset: f32 }
Command  = move(p) | line(p) | quad(c, p) | conic(c, p, weight) | cubic(c1, c2, p) | close
Paint    = RGBA8 | Gradient
Gradient = { stops: list<{ at: f32, color: RGBA8 }> } and one of:
             linear  { from: Point, to: Point }
             radial  { center: Point, radius: f32 }
             angular { center: Point, start: f32 }  // start in degrees, clockwise from the top
```

`conic` pozitif sonlu ağırlıklı rational quadratic eğridir; `weight = 1` aynı quadratic eğriyi verir. SVG elliptical arc gerçek endpoint/radius/rotation/sweep verisinden en fazla dört exact conic üretir; kaba line veya cubic yaklaşımı verilmez. Native CPU/GPU aynı transformed adaptive geometri sahibini, mevcut 0.05 device-px toleransını ve 1024 eğri iş sınırını kullanır. Bu sınırda geometri güvenle çözülemiyorsa coarse chord yerine açık curve refusal döner; koşulmuş test kabulü ayrı makbuzdadır.


### 3.2 Kurallar

1. **Sayılar.** Frame'deki bütün koordinatlar ve ölçüler IEEE 754 `f32`'dir. Core kendi `f64` değerlerini Frame'i üretirken round-to-nearest-even ile `f32`'ye çevirir. Renkler non-premultiplied sRGB `RGBA8`'dir.
2. **Space'ler.** Bir layer'ın part'ları o layer'ın space'indedir. Root layer'ın parent space'i pencerenin device pixel'leridir, origin sol üsttür.
3. **Transform.** `transform` satır öncelikli (row-major) 3×3 bir matristir ve layer space'ini parent layer'ın space'ine eşler. `g` ya da `h` sıfırdan farklıyken projective'dir. `geometry.transform.perspective` ile yapılan 3D dönüşler böyle çizilir ([schema/01](schema/01-geometry-layout.md)). Her renderer projective layer transform'u destekler.
4. **Hit-testing renderer'da değildir.** Core matrisleri kendisi ters çevirir ve son üretilen Frame'in boyanmış geometrisiyle hit-test yapar ([06](06-behavior.md)).
5. **Id'ler.** Layer, part ve resource id'leri bir engine örneğinin ömrü boyunca hiçbir zaman yeniden kullanılmaz. Bir layer'ın ya da part'ın id'si, onu üreten thing mount'lu kaldıkça sabittir.
6. **Tam Frame.** Her Frame layer ağacının tamamını taşır. `damage`, önceki Frame'e göre değişebilecek her pikseli örten device px dikdörtgenleridir. İlk Frame ve `size`'ı değişen bir Frame bütün pencereyi damage eder. Renderer sadece damage'ı yeniden boyayabilir.
7. **Resource'lar.** `resources.add`, bu Frame'de ilk kez kullanılan resource'ları taşır. `resources.remove`, bu Frame'den sonra hiçbir part'ın kullanmadığı id'lerdir; renderer onları bırakır.
8. **Glyph'ler.** Glyph outline'ları core'dan gelir, em birimindedir ve renderer hiçbir zaman font parse etmez. Sentetik bold ve oblique glyph resource'una işlenmiştir. `color-layers`, COLR version 0 renkli glyph'lerin katmanlarıdır; `foreground` part'ın paint'ini kullanır. Text part'ının `glyphs` konumları layer space'indedir ve `size` em başına pikseldir.
9. **Image'lar.** Image resource'ları core'un çözdüğü piksellerdir: package asset'leri, kullanıcı dosyaları, fetch edilen image'lar ve contract'tan gelen `file` değerleri. Density variant'ının seçimi paint'tedir ([schema/02](schema/02-appearance-content.md)).
10. **Boya sırası.** Bir layer'ın part'ları listedeki sırayla, alttan üste boyanır. Bir `layer` part'ı, kendi layer'ını efektleriyle birlikte o konumda boyar. Bir `rect` part'ı alttan üste şöyle boyanır: dış gölgeler (`shadows`'un son elemanından ilkine), `fill`, inset gölgeler (son elemandan ilkine), `borders`. Gölgelerin şekli [schema/02](schema/02-appearance-content.md) PA5'tedir. PA9 bu adımların arasına başka bir boya koyduğunda (bir image fill, içerik, children) core thing'i birden fazla part'a böler.
11. **Layer efektleri.** Bir layer şu sırayla birleştirilir:
    1. `backdrop`: `rect` ve `radii` şeklinin içinde, arkada zaten boyanmış olan σ = `blur` ÷ 2 ile bulanıklaştırılır ve saturation'ı `saturation` çarpanıyla artırılır;
    2. part'lar ve child layer'lar boyanır; `clip` onları kırpar;
    3. `filters` listedeki sırayla uygulanır;
    4. `blur`, σ = blur ÷ 2 olan bir Gaussian'dır;
    5. `mask` layer'ın space'inde boyanır ve alpha'sı layer'ın alpha'sıyla çarpılır;
    6. `opacity` layer'a bütün olarak uygulanır;
    7. `blend` layer'ı arkasındakine birleştirir.
12. **Compositing** premultiplied sRGB'de yapılır; lineerleştirme yoktur. Gradient stop'ları arasındaki renkler premultiplied sRGB'de lineer interpolate edilir.
13. **Gradient'ler.** Geometrisi layer px'indedir. Core `offset`'i stop'lara işler. `linear` ve `radial`'de `at` 0..1 dışında olabilir; ilk stop'tan önce ilk rengin, son stop'tan sonra son rengin kullanılır. `angular`'da core stop'ları [0, 1) aralığına sarar.
14. **Ne zaman.** Bir frame'de bir layer ya da part değiştiyse core tam olarak bir Frame, bir semantics node ya da focus'taki node değiştiyse tam olarak bir semantics diff üretir. Değişmeyen için hiçbir şey üretmez ([07](07-runtime.md)).
15. Bir thing'in hangi durumda kendi layer'ı olduğu ve bir thing'in kendi içindeki boya sırası [schema/02](schema/02-appearance-content.md)'dedir.
16. **Metin etkileşim katmanı.** I3'ün iki touch seçim tutamacı mevcut `layer` ve yuvarlak `rect` part'larıyla, kendi sahne layer'ının normal içeriğinden sonra boyanır. Core owner/ancestor transform ve gerçek clip zincirini, opacity, blur, filter ve blend'i bu ayrı katmana taşır; backdrop'u tekrar üretmez. Normal metin, seçim vurgusu ve dikey caret yerinde kalır. Renderer yardımcı türü, hit alanı veya yeni input kuralı bilmez. Yardımcı katman da sabit id, gerçek damage ve üst sahne layer önceliğine uyar; normal içerikle aynı isolated group'taymış gibi birleştirilmez ([schema/02](schema/02-appearance-content.md) PA9–PA10).

### 3.3 Core'un part'lara indirdikleri

Renderer sadece beş part türü bilir. Görünen her şeyi core bunlara indirir:
1. **Rect part'ları:** fill'ler, border'lar, shadow'lar, run arka planları, selection vurguları, caret'ler, scrollbar'lar ve touch aralık seçiminin iki yuvarlak tutamacı. Tek caret için ek daire part'ı yoktur.
2. **`center` ve `outside` border'lar** ayrı bir rect part'ıdır. Bounds'u border bandının dış konturudur.
3. **Path part'ları:** vector'ler (SVG altkümesi core'da parse edilir), canvas shape'leri ve text dekorasyonları (underline, strikethrough).
4. **Text part'ları:** core'da shape edilmiş glyph run'ları. Text stroke part'ın `stroke`'udur.
5. **Image part'ları:** image içerikleri, `appearance.fill.image` katmanları ve video'lar. Bir video, `media` resource'una başvuran bir `image` part'ıdır (§5.7).
6. **Material'ler ve backdrop blur** layer'ın `backdrop`'udur. Focus ring'ler shadow'dur.

### 3.4 Pixel snapping

Snapping'i core, draw part'ları üretirken yapar. Renderer hiçbir zaman snap etmez.
1. Snapping sadece şu koşulda yapılır: part'ın pencereye kadar biriken transform'u bir öteleme ile pozitif, düzgün (uniform) bir ölçeklemeden ibarettir ve zincirindeki hiçbir transform'da motion çalışmamaktadır. Aksi halde hiçbir şey snap edilmez.
2. Bu koşulda:
   - rect part'larının kenarları pencerenin device pixel'lerinde tam sayılara yuvarlanır; yarımlar +∞ yönüne yuvarlanır;
   - sıfırdan büyük border genişlikleri tam device pixel'e yuvarlanır ve en az 1 device pixel olur;
   - text baseline'ları dikeyde device pixel'e snap edilir. Glyph'lerin x konumları snap edilmez.
3. Snapping layout değerlerini ve readout'ları hiçbir zaman değiştirmez. Layout f64 mantıksal px ile yuvarlamadan hesaplar ([schema/01](schema/01-geometry-layout.md)).

### 3.5 Frame'in dışında kalanlar

1. **Embedded web content** part değildir. Shell onu bir platform web view'ında gösterir ve her core layer'ının üstünde birleştirir (§5.7).
2. **Media pikselleri** core'dan geçmez. Shell'in media decoder'ı karelerini doğrudan renderer'a, aynı id'li `media` resource'u için verir. Renderer yeni bir kare geldiğinde o resource'a başvuran image part'larını yeni bir Frame beklemeden yeniden boyar.
3. **Cursor image'ı** kendi küçük Frame'iyle gider (§5.8).

### 3.6 Determinizm

1. Aynı engine version'ı ve aynı mesaj stream'iyle Frame'ler her platformda bit bit aynıdır ([07](07-runtime.md)).
2. Aynı renderer aynı Frame'den her platformda aynı pikselleri üretir. Farklı renderer'ların (bir GPU renderer gibi) pikselleri farklı olabilir; Frame'leri aynıdır.

## 4. Shell → core mesajları

### 4.1 Stream

1. Shell'in core'a verdiği her şey sıralı tek bir mesaj stream'idir.
2. Her mesaj `t` taşır: epoch milisaniye cinsinden bir zaman. Shell hiçbir zaman önceki mesajın `t`'sinden küçük bir `t` göndermez; gerekirse kırpar (clamp).
3. Her input mesajı shell'in verdiği, stream içinde tekil bir `id: u64` taşır (§5.10).
4. Stream kaydedilip aynen yeniden oynatılabilir. Engine'in Rust test suite'i headless senaryoları böyle çalıştırır.
5. Mesajların frame'lere, task'lara ve transaction'lara dönüşmesi [07](07-runtime.md)'dedir.

| Mesaj | İçerik | Bölüm |
|---|---|---|
| `load` | package archive'ı, hash'i ve `bindings.json` | §4.2 |
| `launch` | seed, environment, saklanan değerler, deep link, shell'in cursor'ları | §4.3 |
| `input` | bir kullanıcı ya da platform input'u | §4.4 |
| `environment` | değişen environment değerleri | §4.5 |
| `response` | bir HTTP ya da image request'inin cevabının bir parçası | §4.6 |
| `data` | HTTP dışı bir request'in cevabı ya da durum güncellemesi | §4.7 |
| `tick` | bir frame sınırı | §4.8 |

### 4.2 `load`

```text
load = { archive: bytes, hash: bytes32?, bindings: bytes? }
```

1. `load`, bir engine örneğinin ilk mesajıdır ve `launch`'tan önce gelir. Başarısız bir `load`'dan sonra core yeni bir `load` kabul eder; başarılı bir `load`'dan sonra kabul etmez. Yeni bir version bir sonraki açılışta, yeni bir engine örneğinde çalışır (§7.4).
2. `hash`, registry'nin verdiği hash'tir; registry'den indirilen her archive onunla yüklenir (§12.8).
3. `bindings`, app'in `bindings.json`'ının byte'larıdır. Onu sadece binding adapter okur ([04](04-state-data-contract.md)). Editor preview'ı ve embedded package'lar bindings almaz.
4. Yükleme adımları ve başarısızlık §7.3'tedir. Core'un cevabı bir `load-result` çıktısıdır (§5.1).

### 4.3 `launch`

```text
launch = { seed: u64, environment: EnvironmentValues, storage: map<bytes32, bytes>,
           deep-link: text?, cursors: list<Cursor> }
```

1. `seed`, `uid()` stream'inin başlangıç değeridir. Shell her açılışta platformun rastgelelik kaynağından yeni bir seed üretir.
2. `environment` tamdır: her alan dolu (§4.5).
3. `storage`, package'ın saklanan değerlerinin tamamıdır: 32 byte'lık adresten blob'a bir map. Mount core'un persistence store'unu okur; store bu snapshot'la başlar ve core'un yazımlarıyla güncellenir ([04](04-state-data-contract.md) §3.3). Yazmalar `storage-write` request'i olarak çıkar (§5.5). Embedded package'lar shell storage'ına hiç dokunmaz.
4. `deep-link`, app bir URL ile açıldıysa o URL'dir. Launch stack'i [03](03-things.md) ve [schema/04](schema/04-state-logic-data.md)'teki route kurallarıyla kurulur.
5. `cursors`, shell'in platformda doğrudan gösterebildiği `Cursor` symbol'leridir (§5.8).
6. Launch task'ının anlamı [07](07-runtime.md)'dedir.

### 4.4 Input'lar

Her input bir task'tır. Hangi input'ların gesture chain başlattığı ve dispatch [06](06-behavior.md)'dadır.

| Input | Alanlar |
|---|---|
| `pointer` | `kind: down \| move \| up \| cancel \| leave`, `pointer: u64` (platform pointer id'si), `type: mouse \| pen \| touch`, `button: PointerButton?`, `buttons: list<PointerButton>`, `position` (mantıksal pencere px), `pressure` (platformun bildirdiği 0..1), `modifiers` |
| `wheel` | `position`, `delta: { x, y }`, `unit: px \| line \| page`, `modifiers`, `source: mouse \| trackpad`, `phase: (begin \| change \| end)?`, `momentum: boolean` |
| `gesture` | `kind: pinch \| rotate`, `phase: begin \| change \| end`, `scale`, `angle`, `position` |
| `swipe` | `position`, `direction: up \| down \| left \| right`; gerçek native sistemin zaten tanıdığı swipe |
| `key` | `kind: down \| up`, `key` (key adı), `physical` (US-QWERTY adı), `text: text?`, `repeat: boolean`, `modifiers`, `clipboard: { text: text?, files: list<File> }?` |
| text olayları | `insert`, `delete`, `compose`, `compose-end`, `compose-cancel`, `replace`, `select` (§6.2) |
| `clipboard` | `command: copy \| cut \| paste`; paste için `text: text?` ve `files: list<File>` |
| `select-all` | `token: u64?` (§5.10) |
| `drop` | `phase: enter \| over \| leave \| drop`, `position`, `offered: list<files \| plain-text>`, `modifiers`, `files: list<File>`, `text: text?` |
| `assist` | `node` (semantics node id'si), `action: activate \| focus \| increment \| decrement \| dismiss \| scroll-forward \| scroll-backward \| scroll-into-view \| invoke(name)` |
| `assist-cursor` | `node: text?`; shell’in gerçekten gözlediği erişilebilirlik hedefi veya ayrılma |
| `back` | alan yok |
| `deep-link` | `url: text` |
| `history-back` | `url: text` (tarayıcının gittiği girişin package'a göre adresi) |

1. **Konumlar** mantıksal pencere px'idir: device px ÷ `density`, origin sol üst.
2. **`modifiers`** `{ shift, alt, ctrl, cmd: boolean }`'dur. AltGr ne `ctrl` ne `alt` olarak bildirilir. `mod`'u core platforma göre hesaplar ([06](06-behavior.md)).
3. **`wheel`.** Shell delta'yı platformun verdiği birimde gönderir; core onu environment'taki scroll satır boyuyla (§4.5; yoksa WHEEL_LINE) ve WHEEL_PAGE ile px'e çevirir ([07](07-runtime.md)). `phase` trackpad jest'inin evresidir ve mouse wheel'inde `none`'dır. `momentum` trackpad'in atalet input'larını işaretler. Tarayıcı cihazı ve ataleti açmadığı için web shell her wheel input'unu `source: mouse`, `phase: none`, `momentum: false` olarak gönderir; tarayıcının atalet olayları sıradan wheel input'larıdır. Wheel sequence'ı ve scroller seçimi [schema/03](schema/03-interaction-input.md)'tedir.
4. **`gesture`** native shell'lerin trackpad jest'leridir. Web shell pinch'i tarayıcının bildirdiği gibi ctrl basılı bir `wheel` input'u olarak gönderir. Ayrı `swipe` girdisi, macOS'un gerçek `swipeWithEvent:` tanımasını yön ve callback konumuyla taşır; ham touch mesafesi/hızı yerine değer üretmez. Web wire bu genel kaydı/replay'i taşıyabilir; tarayıcıda fiziksel native swipe üretimi kanıtı sayılmaz.
5. **`key`.** Key adları ve chord'lar [06](06-behavior.md)'dadır. İşletim sisteminin ayırdığı tuşlar (uygulama değiştirme, çıkış, pencere kapatma, ekran görüntüsü) core'a hiç ulaşmaz. Key adı listesinde olmayan tuşları (CapsLock, NumLock, medya tuşları gibi) shell göndermez. `physical` her key input'unda bulunur. `text`, basışın ekleyeceği metindir ya da `none`'dır (§6.3).
   - **macOS.** Menülerin ve sistemin tuşları core'a ulaşmaz: ⌘Q, ⌘W, ⌘H, ⌥⌘H, ⌘M, ⌃⌘F, ⌘\` ve ⇧⌘\`. ⌘Tab, Spotlight ve ekran görüntüsü tuşları uygulamaya hiç gelmez. Diğer her ⌘ chord'u menülerden önce `key` input'u olarak gider; Edit menüsünün ⌘X, ⌘C, ⌘V ve ⌘A'sı dahil.
6. **`clipboard`**, platformun Edit menüsünden, text'in edit menüsünden (§5.10) ya da bir shell komutundan gelen clipboard komutudur. mod+c, mod+x ve mod+v `key` input'u olarak gelir; onları core'un yerleşik tuş zinciri clipboard komutuna çevirir ([06](06-behavior.md)).
   - **Yapıştırılan içerik.** Core clipboard'u hiçbir zaman kendisi okumaz; yapıştırılacak içerik paste'i başlatan input'la gelir: bir `clipboard` paste input'unda `text` ve `files` alanlarıyla, mod+v'nin her `down` input'unda `clipboard` alanıyla. `clipboard` alanı shell'in o basış için okuduğu düz metin ve dosyalardır; başka her `key` input'unda `none`'dır. `manipulation.clipboard.paste`'in `text` ve `files` alanları buradan gelir ([schema/03](schema/03-interaction-input.md) M4).
   - **Web.** Web shell mod+v'nin keydown'ında input göndermez ve varsayılanını engellemez. Tarayıcının hemen ardından verdiği `paste` olayında `key` input'unu olayın taşıdığı metin ve dosyalarla gönderir ve `paste` olayının varsayılanını engeller. Native shell'ler clipboard'u basış anında platform API'siyle okur.
   - **macOS.** Shell ⌘V'nin her `down` input'unda düz metni ve dosyaları `NSPasteboard`'dan o an okur; dosyalar §5.6'ya göre `File` olur.
   - Shell yapıştırılan metni hiçbir zaman text olayı (`insert`, `replace`) olarak göndermez (§6.2).
7. **`select-all`**, platformun Edit menüsünden ya da text'in edit menüsünden (§5.10) gelen tümünü seç komutudur. `token` taşımayan bir `select-all` (platformun Edit menüsü ya da bir shell komutu) mod+a gibi odaktaki text input'ta, yoksa pencerenin text seçiminde çalışır ([schema/03](schema/03-interaction-input.md) I3, [schema/02](schema/02-appearance-content.md) TX13). Bir edit menüsünün öğesinden gelen `select-all` o menünün `edit-menu` request'indeki `token`'ı taşır ve yalnız o menünün hedefinde çalışır: bir text input'un bütün değerini, seçilebilir metinde thing'in selection scope'unu, scope yoksa thing'in metnini seçer. mod+a `key` input'u olarak gelir.
   - Bir text input'un menüsünden gelen token'lı `select-all` yalnız core'un en son gönderdiği menünün token'ıyla ve o menüden beri focus ile düzenleme oturumu değişmediyse bir kez çalışır: geri dönen bir focus, pencere blur'u ve bir commit'le biten oturum (örneğin input'un readonly'ye geçmesi) değişikliktir. Hedef güncel satırlarıyla hâlâ mount edilmiş, focusable ve editable bir text input olmalıdır; baştan readonly ya da secure-entry bir input da seçer. Hedef olağan focus yoluyla focus alır ve bütün değeri seçilir. Başka her token hiçbir şey seçmez.
8. **`drop`**, başka bir uygulamadan sürükleme ve bırakmadır. `position`, `modifiers` ve `offered`, gerçek platform callback’inin değişmez snapshot’ıdır; eski keyboard durumundan türetilmez. Platform önizlemede payload’ı koruyorsa yalnız bildirdiği türler taşınır, dosya reference’ı veya baytı uydurulmaz. `files` ve `text` gerçek bırakmada açılır; dosyalar mevcut grant ledger’ına bir kez girer. Tam snapshot kullanan wire tag 13, eksik eski tag 7’yi reddeder; yeni SDK tesliminde minor uyumluluk değişikliğidir.
9. **`assist`**, assistive technology'nin bir semantics node'u üzerindeki action'ıdır. Önce eşleşen `accessibility.actions.*` event'i dispatch edilir, `prevent` edilmezse varsayılanı çalışır ([06](06-behavior.md)).
10. **`back`**, adres taşımayan platform geri isteğidir: Android'in geri tuşu ve geri hareketi, native iOS shell'inde leading kenardan kaydırma ([schema/04](schema/04-state-logic-data.md)). Tarayıcı geri işlemi `history-back` taşır; aynı iptal edilebilir `navigation.back` olayını üretir. Varsayılanı URL'nin eşleşen screen ve argument'larına stack'te geri döner; bu mount yoksa URL'nin hedefini en üst destination'ın yerine kurar. Böylece yenilemeden sonra da gerçek tarayıcı adresi uygulanır. Eşleşmeyen URL R7101 verir ve input tüketilmez.
11. **`deep-link`**, app çalışırken gelen bir link'tir, tarayıcının ileri tuşu dahil.
12. **`File`** §5.6'dadır.

### 4.5 `environment`

```text
EnvironmentValues = the fields of desen::Environment
                    + the platform settings of 07 §17 (item 4)
                    + { suspended: boolean,
                        clipboard-formats: list<plain-text | files | payload>?,
                        permissions: { camera: Permission, microphone: Permission,
                                       notifications: Permission } }
```

1. `launch` bu değerlerin tamamını taşır. Sonraki `environment` mesajları sadece değişen alanları taşır.
2. `desen::Environment`'ın alanları [05](05-expressions-types-functions.md)'te, onları okuyan readout'lar [schema/05](schema/05-motion-responsive-system-structure.md)'te, varsayılan değerleri DEFAULT_ENVIRONMENT olarak [07](07-runtime.md)'dedir.
3. `preference.locale`'i shell bir BCP 47 metni olarak gönderir. Core onu canonical bir tag'e çevirir; parse edilemeyen bir değer `en` olur. Formatlama locale'i her zaman bu değerdir; ayrılmış bir `locale` mode axis'i yoktur ve mode'lar onu değiştirmez ([04](04-state-data-contract.md) §7).
4. **Platform ayarları.** Environment işletim sisteminin kullanıcı ayarlarını da taşır: double-click aralığı, key repeat, caret blink ve scroll satır boyu gibi. Web shell tarayıcının, native shell'ler işletim sisteminin açtığı değerleri gönderir. Shell'in okuyamadığı bir ayarın değeri yoktur; core onun yerine engine sabitini kullanır. Alanlar ve fallback sabitleri [07](07-runtime.md) §17'dedir. Ayarlar mesaj akışında taşındığı için replay'ler deterministik kalır ([07](07-runtime.md) §14).
   - **macOS.** `multi-click` `NSEvent.doubleClickInterval`'dan, `key-repeat` `keyRepeatDelay` ve `keyRepeatInterval`'dan gelir (ms). `caret-blink` kullanıcının ayarladığı `NSTextInsertionPointBlinkPeriodOn` ve `…Off`'tan gelir: biri varsa o, ikisi varsa ortalamaları; `Off` 0 ise 0'dır, hiçbiri yoksa `none`. `scroll-line` `none`'dır.
   - macOS bu ayarların değiştiğini bildirmediği için shell onları uygulama her aktif olduğunda yeniden okur. Locale, saat dilimi, erişilebilirlik ve görünüm değişikliklerini bildirimlerle izler.
5. `suspended` app'in arka plana alınmasıdır. `clipboard-formats` clipboard'daki içeriğin türlerini, içeriğini açmadan bildirir; platform izin sormadan söyleyemiyorsa `none`'dır. `permissions` her iznin durumudur.
6. Her `environment` mesajı bir task'tır ve gesture chain değildir ([07](07-runtime.md)).

### 4.6 `response`

```text
response = { request: u64, part: head { status: u16, headers: list<{ name: text, value: text }> }
                               | chunk { bytes: bytes }
                               | progress { value: f64 }
                               | end
                               | error { reason: network | timeout } }
```

1. `response`, `http` ve `image-fetch` request'lerini cevaplar (§5.3).
2. **Sıra.** Bir request için `head` en çok bir kez ve ilk gelir. `chunk`'lar `head`'den sonra gelir. `progress` bir upload'ın gönderilen byte oranıdır ve her zaman gelebilir. Tam olarak bir `end` ya da `error` en son gelir. Bir `http-cancel`'dan sonra shell o id için başka bir şey göndermez; gelirse core atar.
3. **Stream'ler.** SSE ve NDJSON byte'ları `chunk` olarak ham gelir; onları binding adapter ayrıştırır ([04](04-state-data-contract.md)). WebSocket'te `head` handshake'in tamamlanmasıdır; tarayıcı handshake'i açmadığı için web shell'de `status` 101'dir ve header yoktur. Alınan her mesaj, binary olanlar dahil, bir `chunk`'tır; 1000 kodlu temiz kapanış `end`'dir, diğer her kapanış `error`'dur.
4. `timeout`, request'in `timeout`'u içinde `head` gelmediğinde shell'in bildirdiği sonuçtur.

### 4.7 `data`

```text
data = { request: u64, part: update { value: any }
                           | end { value: any }
                           | error { kind: denied | unsupported | network | conflict, message: text }
                           | cancelled }
```

1. `data`, HTTP dışı request'leri cevaplar ve onların durumunu günceller.
2. Bir request için sıfır ya da daha çok `update`, ardından tam olarak bir `end`, `error` ya da `cancelled` gelir. Media ve embed request'leri `update` alır ve bitiş almaz; onları `media-close` ve `embed-hide` bitirir.
3. **Hata türleri.** Kullanıcının reddettiği bir izin `denied`'dır. Platformun sağlamadığı bir request `unsupported`'tır; shell onu bu hatayla cevaplar. Bir indirme hatası `network`'tür. Sürümlü depoda beklenen son revision değişmişse `conflict`'tir. Kullanıcının kapattığı bir dialog `cancelled`'dır.
4. Değerlerin biçimi request tablosundadır (§5.3). Handle'ların bu cevaplardan status alması [06](06-behavior.md)'dadır.

### 4.8 `tick`

1. `tick { t }` bir frame sınırıdır. Her tick bir frame'dir; core'un frame'de yaptıkları [07](07-runtime.md)'dedir.
2. Shell tick'i şu anlarda gönderir:
   - başka herhangi bir mesajdan sonraki ilk vsync'te;
   - core'un bildirdiği her due time'da ya da ondan sonraki ilk vsync'te (§5.11);
   - core istediği sürece her vsync'te.

   Asenkron host’ta önceki tick bitmeden ikinci tick gönderilmez. Bu sırada gözlenen uygun vsync veya due time için tek bir talep tutulur; önceki çıktı uygulandığında talep hâlâ geçerliyse yeni tick hemen gönderilir. Sonradan gelen bir mesaj tek başına eski gözlemi kendi ilk vsync’i sayamaz; daha eski geçerli talebin başlattığı frame ise kuyruktaki mesajları [07](07-runtime.md) §2.2 sırasıyla içerir. Tick’in `t`’si gönderildiği andaki monoton shell zamanıdır. Ara tick’ler birikmez.

3. App suspended iken shell tick göndermeyebilir. Devam edince ilk tick'te gecikmiş timer'lar [07](07-runtime.md)'deki gibi çalışır.

## 5. Core → shell çıktıları

### 5.1 Çıktılar

Core her tick'ten sonra şunları üretir:

| Çıktı | Alıcı | İçerik |
|---|---|---|
| `frame` | renderer | bir Frame ya da hiçbir şey (§3) |
| `semantics` | shell | bir semantics diff ya da hiçbir şey (§5.9) |
| `requests` | shell | bu frame'in request'leri, sırasıyla (§5.3) |
| `inputs` | shell | bu frame'deki her input için `{ id, consumed: boolean, text-input: boolean }` (§5.10) |
| `schedule` | shell | `{ due: time?, vsync: boolean }` (§5.11) |
| `diagnostics` | shell | runtime diagnostic'leri ([10](10-diagnostics.md)) |

`load`'dan sonra core tek bir `load-result { hash: bytes32, ok: boolean, reason: (hash | archive | header | engine | check)? }` üretir (§7.3).

### 5.2 Request sırası

1. Request'ler shell'e task sırasıyla, bir task içinde commit sırasıyla gider ([07](07-runtime.md)).
2. Geri alınan (rollback edilen) bir savepoint'in request'i hiçbir zaman çıkmaz.
3. Bir frame içinde aynı adrese giden `storage-write`'lar sonuncusuna indirgenir.

### 5.3 Request'ler

Her request type'lı veridir. `id` taşıyan request'lerin cevabı o id ile gelir.

| Request | Alanlar | Cevap |
|---|---|---|
| `http` | §5.4 | `response` |
| `http-cancel` | bir `http` ya da `image-fetch` request'inin `id`'si | — |
| `image-fetch` | `id`, `url` | `response` |
| `storage-write` | `key: bytes32`, `value: bytes` | — |
| `storage-delete` | `key: bytes32` | — (language 1'de core bunu hiç göndermez; §5.5) |
| `credential-store` | `slot: text`, `value: text`, `persist: boolean` | — |
| `credential-clear` | `slots: list<text>` | — |
| `clipboard-write` | `text` | — |
| `clipboard-read` | `id` | `end { text: text?, files: list<File> }` |
| `drag-prepare` | aynı ledger id’si, `mode: press \| data \| query`, basışın input/pointer/source-epoch kimliği, donmuş payload/effect, gerçek Frame’in `to-local` dönüşümü; press/query için varsa gerçek preview | aynı kimlikleri ve gerçek native konumu taşıyan `update { kind: native-drag-query \| native-drag-custody \| native-drag-begin, input, pointer, source-epoch, position }`; terminal `end`, `error` veya `cancelled` |
| `drag-admission` | aynı id ve `started: boolean`; Core’un gerçek SLOP/lift/claim sonucudur | — |
| `drag-offer` | `id`, gerçek basışın `input`/`pointer` kimliği, `effect: move \| copy \| link`, `text: text?`, dosya adı/türü/boyutu ve gerçek `bytes \| File` kaynakları, `image: { layer, bounds, position }?` (device px) | başlangıç öncesi aynı görüntüyü yenilemek için `update false`; native başlangıçta `update true`; bitişte `end boolean`, hata ya da `cancelled` |
| `file-open` | `id`, `multiple`, `accept: list<text>` | `end list<File>`, ya da `cancelled` |
| `directory-open` | `id` | seçilen klasöre göre `/` ayrımlı dosya yolundan `File`'a map: `end map<File>`, `error` ya da `cancelled` ([schema/05](schema/05-motion-responsive-system-structure.md)) |
| `store` | `id`, `operation: create \| open \| read \| write \| history \| export`, `store: text?`, `prefix: text?`, `revision: text?`, `label: text?`, `files: list<{ path: text, bytes: bytes }>` | S7'deki makbuz, dosya map'i veya revision listesiyle `end`; hata veya `cancelled` ([schema/05](schema/05-motion-responsive-system-structure.md)) |
| `file-save` | `id`, `name`, `content: bytes?`, `url: text?` | `update { progress }`, sonra `end none`, `error` ya da `cancelled` |
| `open-url` | `url` | — |
| `navigation` | `operation: push \| replace \| back`, `url: text?` (package'a göre canonical adres), `input: u64?` (işlemi başlatan input) | — |
| `media-open`, `media-update`, `media-close` | `id`, `kind: video \| audio`, `source: text \| File`, `playing`, `time: f64?`, `loop`, `muted`, `volume`, `rate` | `update { status, time, duration, natural-size }` |
| `embed-show`, `embed-hide` | `id`, `url`, `rect` (device px), `radii` | `update { status }` |
| `cursor` | §5.8 | — |
| `edit-menu` | `kind: menu \| callout`, `position`, `anchor: Rect`, `commands: list<cut \| copy \| paste \| select-all>`, `token: u64` (§5.10) | — |
| `edit-menu-close` | alan yok | — |
| `text-input` | §6.1 | — |
| `window` | `id`, `title: text?`, `fullscreen: boolean?` | `end none` |
| `haptics`, `share`, `notification-show`, `permission`, `camera`, `microphone-start`, `microphone-stop` | eşleşen `system.*` request satırının parametreleri ve `id` ([schema/05](schema/05-motion-responsive-system-structure.md)); `microphone-stop`'ta kaydın `id`'si | satırın sonuç type'ı: `end`, `update` ya da hata |
| `request-cancel` | `data` ile cevaplanan bir request'in `id`'si | — |

1. Bir `invoke system.<group>.<request>(…)` tam olarak bir shell request'i üretir. Handle'ı `cancel` edilen bir request için core `request-cancel` gönderir ve o id'nin sonraki cevaplarını atar:

| System request | Shell request | `request-cancel`'ın shell'deki etkisi |
|---|---|---|
| `system.clipboard.read` | `clipboard-read` | yok |
| `system.file.open` | `file-open` | yok |
| `system.directory.open` | `directory-open` | yok |
| `system.store.create`, `system.store.open`, `system.store.read`, `system.store.write`, `system.store.history`, `system.store.export` | `store` | tamamlanmış dayanıklı yazma geri alınmaz; core sonraki cevapları atar |
| `system.file.save` | `file-save` | indirme durur |
| `system.camera.capture` | `camera` | yok |
| `system.microphone.record` | `microphone-start` | kayıt durur ve atılır |
| `system.microphone.stop` | `microphone-stop` | yok |
| `system.notifications.show` | `notification-show` | notification kaldırılır |
| `system.haptics.play` | `haptics` | yok |
| `system.share.open` | `share` | yok |
| `system.window.set-fullscreen` | `window { fullscreen }` | yok |
| `system.permissions.request` | `permission` | yok |

2. `navigation`, destination değiştiğinde çıkar. Web shell işlemi kendi geçmişine sırayla yansıtır; `input` mevcut bir tarayıcı geçişinin makbuzunu ayırır, aynı geçiş ikinci kez uygulanmaz. Route yoksa `url: none` adresi korur. Native shell adres isteğini etkisiz bırakır; destination stack core'da değişmiştir. `window { title }`, top destination'ın `system.window.title`'ı değiştiğinde çıkar. Başlık değiştiğinde `fullscreen`, fullscreen istendiğinde `title` `none`'dır.
3. Bir request'in hangi platform API'siyle yapıldığı shell'in işidir. Platformda karşılığı olmayan bir request'i shell `unsupported` hatasıyla cevaplar. `haptics` ve `window { fullscreen }` için karşılığı olmayan platform etkisiz bir `end` verir ([schema/05](schema/05-motion-responsive-system-structure.md)).

4. `drag-offer`, M2’nin aynı çalışan sürüklemesinin platform teklifidir; yeni bir tasarım action’ı veya document değildir. Kaynak gerçek request/file ledger’ında kalır. Preview istenmişse shell aynı pencerenin mevcut renderer/resource sahibinden gerçek katmanı yakalar; bulunamayan gerekli görüntü `unsupported` verir. Native `update true` aynı jestin capture’ını shell’e geçirir; başarılı terminal kaynağa `dropped: true, target: none` verir. Başlamadan reddedilen teklif yerel sürüklemeyi bitirmez. **Web platform sınırı (3 Kasım kurucu onayı):** Dosya içeren dışa sürükleme teklifi, gerçek native dosya aktarım yeteneği olmadığı için hazırlıkta `unsupported` ile bütünüyle reddedilir; aynı teklifin metni de dışa yayımlanmaz. Geçici dosya kopyası, URL veya sahte File ile başarı üretilmez. Metin dışa aktarımı, gelen dosyalar ve Engine içi dosya sürükleme korunur. Gerçek çoklu dosya dışa aktarımını native shell sağlar. Yerel bitiş kullanılmayan teklifi kapatır; kapanmış id’nin geç cevabı yeni jesti değiştirmez.

Başlangıç öncesi `update false`, aynı yakalanmış payload/effect ve request id için yalnız güncel preview’ı ister; yeni gesture, handler, izin veya handle üretmez. Shell tek gerçek son Frame sahibini pending preview/media ihtiyacı kadar korur; tüketilmiş resource yüklerini yeniden oynatmaz. Aynı callback’e yetişmeyen gerekli görüntü eski bitmap ile başarı sayılmaz. Source parametre/data/status alanlarındaki gerçek değişmez `File` değerleri aynı zayıf kimlik ledger’ına katılır; dosya biçimli record yetki üretmez, son gerçek File sahibi normal serbest bırakmadan sorumludur.

Native shell’de `data` yalnız tamamlanmış basışın veri/effect snapshot’ıdır; preview dondurmaz. Native query/custody/begin `position`’ı gerçek pencerenin device px konumudur; shell eski Data/Query inverse’ini yeniden kullanmaz. Core hem gerçek ilk basışı hem callback noktasını aynı güncel owner Frame’ine çözer; Source’un taşınması, ölçek veya density değişimi parmağın hareketi ya da SLOP kabulü sayılmaz. Gerçek platform item sorgusu aynı id/owner/sequence üzerinden `query` ister; Core o sorgunun güncel Frame görüntüsünü ve gerçek koordinat dönüşümünü verir. Sorgu veya UIKit’in session custody’si claim/start/lift üretmez. Custody aynı gerçek session’ın temas iptalini taşır; keyfî Cancel’a izin değildir. `native-drag-begin` gerçek native callback konumuyla Core’un mevcut lift/SLOP seçicisini çalıştırır. `drag-admission.started: false` veri erişimini kapalı tutar; yalnız gerçek sonraki session hareketi yeniden deneyebilir. Core’un aynı id için true kabulü gelmeden platform provider’ı text veya File içeriğini açmaz. Hareketsiz lift’in bırakılması start/end/history üretmez. Web’in basışta kaynak ve raster dondurma kuralı Native query’ye uygulanmaz.

### 5.4 HTTP

```text
http = { id: u64, method: get | post | put | patch | delete, url: text,
         headers: list<{ name: text, value: text }>,
         body: (bytes | list<Part>)?, credentials: list<{ slot: text, header: text, format: text }>,
         cookies: boolean, stream: none | sse | ndjson | websocket, timeout: u32 }
Part = { name: text, filename: text?, type: text, content: bytes | File }
```

1. **Sadece binding adapter** `http` request'i kurar. URL'ler, header'lar ve gövde `bindings.json`'dan ve contract argument'larından gelir ([04](04-state-data-contract.md)). Bir tasarım bir URL kuramaz ve bir endpoint seçemez.
2. `body` bir `list<Part>` olduğunda istek multipart'tır. Bir `File` part'ını shell dosyanın byte'larından stream ederek gönderir. Multipart gövdenin sınırını shell seçer ve `Content-Type`'ı `multipart/form-data; boundary=…` olarak kendisi koyar; `headers`'taki bir `Content-Type` yok sayılır. Part adları ve dosya adları HTML form verisi gibi kaçırılır (CR, LF ve `"` → `%0D`, `%0A`, `%22`).
3. **Credential'lar.** `credentials`, shell'in kendi deposundan doldurduğu slot'lardır: değeri olan her slot için shell `format`'taki `{value}` yerine değeri koyar ve `header` adıyla ekler. Credential header'ları `headers` listesinden sonra, `credentials` sırasıyla eklenir. Core credential değerlerini tutmaz.
4. Bir `store` entry'si bir 2xx cevaptan bir değer okuduğunda core onu hemen `credential-store` ile shell'e verir ve saklamaz. `clear` entry'si `credential-clear` üretir. Entry'lerin kuralları [04](04-state-data-contract.md)'tedir.
5. `cookies: true` web'de isteği credential'larla gönderir. Native shell'ler API origin'leri için app başına bir cookie jar tutar. Web'de WebSocket handshake'i tarayıcının cookie kurallarıyla gider; `cookies: false` bunu değiştiremez. Native jar aynı gerçek uygulama sahibinin son HTTP client’ı kapandıktan sonra da process oturumunda yaşar. Yalnız kalıcı ve süresi dolmamış cookie’ler sahibin platform güvenli deposuna yazılır; session-only cookie process dışına taşınmaz. `Set-Cookie` ve `Set-Cookie2` başlıkları native host’ta kalır, core/tasarım yanıtına girmez. Cookie değişikliği taşıyan head veya redirect, gerçek kalıcı yazma onayından önce kabul edilmez; depolama hatası yanıtı reddeder. İptal, mutlak head timeout’u ve task generation koruması bu bekleme sırasında da geçerlidir.
6. `timeout`, `head` gelene kadar milisaniyedir. Stream'lerin toplam timeout'u yoktur.
7. `url`'nin scheme'i `https`'tir; `http` sadece `localhost`, `127.0.0.1` ve `[::1]` için olur (D4512). WebSocket'te shell `https`'i `wss`, `http`'yi `ws` olarak açar. Shell bu kurala uymayan bir request'i göndermez ve `network` hatasıyla cevaplar.
8. Shell retry yapmaz ve cache kullanmaz. Redirect'leri platform izler.
9. **CORS.** Web'de request'ler tarayıcının CORS kurallarına tabidir. API app'in origin'ine `Access-Control-Allow-Origin` ile izin verir; `cookies: true` iken ayrıca `Access-Control-Allow-Credentials: true` gerekir ve origin `*` olamaz. JSON gövdeli ya da özel header'lı request'lerden önce tarayıcı bir `OPTIONS` preflight'ı gönderir. Tarayıcı cevabın header'larından sadece CORS'un güvenli saydıklarını ve `Access-Control-Expose-Headers`'ta adı geçenleri açar; diğerleri `head`'de yoktur. CORS'un reddettiği bir request `network` hatasıdır.

### 5.5 Storage

1. Bir saklanan değerin adresi, package kimliğinden, persistence key'inden ve `each` key zincirinden hesaplanan 32 byte'lık SHA-256'dır. Değer versioned, tag'li bir JSON blob'dur. Adresleme, encoding ve quota [04](04-state-data-contract.md)'tedir.
2. Shell sadece adresleri ve blob'ları görür. Package adını, key'i ve değerin anlamını göremez.
3. Shell'in storage'ı app başınadır; bir app tek bir package çalıştırır ve package'ın version'ları aynı adresleri kullanır. Native shell'ler uygulamanın veri klasöründe, web shell origin storage'ında saklar.
4. `storage-write`, bir değerin değiştiği her task'ın commit'inde çıkar.
5. Launch snapshot'ında decode edilemeyen ya da artık type'ına uymayan bir blob için core varsayılanı kullanır (R7009); blob silinmez ([04](04-state-data-contract.md) §3.4 madde 4), çünkü aynı adresi kullanan başka bir version, örneğin bir rollback'ten sonra yenisi, onu hâlâ çözebilir.

### 5.6 File'lar

```text
File = { ref: u64, name: text, type: text, size: u64, bytes: bytes? }
```

1. Kullanıcının seçtiği, bıraktığı, yapıştırdığı, çektiği ya da kaydettiği her dosya sınırdan bir `File` olarak geçer. Seçtiği klasör için platformun verdiği, o klasöre göreli dosyalar da seçilmiştir: native shell sembolik bağ izlemez, web shell tarayıcının izin verdiği dosya listesini okur. `ref` dosyayı shell'de tutan opak bir referanstır; `type` MIME type'ıdır.
2. Boyutu RESPONSE_SIZE'ı ([07](07-runtime.md) §16) aşmayan dosyalarda shell `bytes`'ı da gönderir. Daha büyük dosyalarda `bytes` `none`'dır.
3. Core `bytes`'ı PNG ya da JPEG imzası taşıyan dosyalarda çözer ve `file` değerinin `image` alanını doldurur ([05](05-expressions-types-functions.md)).
4. **Kullanım.**
   - Multipart bir part, bir media kaynağı ve bir share request'i `File`'ı `ref` ile taşır; byte'ları shell okur.
   - JSON gövdesine base64 olarak yazılacak bir `file`'ın byte'ları core'da olmalıdır. `bytes`'ı `none` olan bir dosya için `invoke`'un handle'ı `network` türünde hatayla biter (R7303).
   - Contract cevaplarından gelen `file` değerlerinin byte'ları core'dadır; `ref`'leri yoktur.
5. Bir `ref` package çalıştığı sürece geçerlidir. Package, kullanıcının vermediği hiçbir dosyayı okuyamaz (§12).

### 5.7 Media ve embedded content

1. **Media.** `media-open` bir video ya da audio açar. Kaynak bir `https` URL'si ya da bir `File`'dır. Shell platform API'leriyle decode eder; video karelerini aynı id'li `media` resource'u için renderer'a verir (§3.5).
2. Media'nın status, time, duration ve natural size değerleri `data update` ile gelir ve kaydedilen input'lardır. Kare pikselleri hiçbir zaman core input'u değildir.
3. **Ses.** Sesli oynatmayı (`playing` true, `muted` false) gesture chain dışında core başlatmaz ve status'ü `blocked` yapar. Platform sesli oynatmayı reddederse shell `blocked` bildirir ([schema/02](schema/02-appearance-content.md)).
4. **Embedded content.** `embed-show`, `content.embedded` için bir platform web view'ını `rect`'te gösterir. `rect`, thing'in görünen kutusuna kırpılmış device px'tir; `radii` köşelerdir.
   - Shell view'ı her core layer'ının üstünde birleştirir ve `rect` içindeki input'u view'a verir.
   - Core view'ın içeriğini okuyamaz ve script edemez. View kendi tarayıcı storage'ını tutar.
   - `embed-hide` view'ı kaldırır. Thing unmount olduğunda ya da görünen kutusu boşaldığında core `embed-hide` gönderir.

### 5.8 Cursor

```text
cursor = { kind: Cursor, image: { frame: Frame, hotspot: { x: f32, y: f32 } }? }
```

1. Core bir `cursor` request'ini etkin cursor ya da cursor image'ının density'si değiştiğinde ve frame başına en çok bir kez gönderir. Etkin cursor'un kuralları [schema/03](schema/03-interaction-input.md)'tedir.
2. `kind` `custom` olduğunda, ya da shell'in `launch.cursors`'ta listelemediği bir symbol olduğunda, `image` bulunur. `frame`, cursor'u mevcut density'de çizen küçük bir Frame'dir: `custom.image` vector'ünden ya da engine'in o symbol için taşıdığı vector'den. Shell onu renderer'a rasterize ettirir ve `hotspot`'u screen px olarak kullanır. Listede olmayan bir symbol image'sız gelirse shell `default`'u gösterir. macOS shell'i AppKit'in karşılığı olan her symbol'ü ve `hidden`'ı listeler; `move`, `wait`, `progress`, `help` ve `rotate`'in karşılığı yoktur.
3. Bir `custom` image önce kendi doğal boyutuna, sonra oranı korunarak 64 × 64 px'e sığacak şekilde küçültülür.
4. Touch pointer'da shell cursor göstermez.

### 5.9 Semantics diff

```text
SemanticsDiff = { add: list<SemanticsNode>, update: list<SemanticsNode>, remove: list<text>,
                  focus: text?, announcements: list<{ text: text, politeness: polite | assertive }> }
SemanticsNode = { id: text, parent: text?, index: u32, role: symbol, name: text,
                  description: text, value: text?, states: map<any>,
                  relations: map<list<text>>, actions: list<symbol>,
                  custom-actions: list<{ name: text, label: text }>,
                  name-from-relation: boolean, description-from-relation: boolean, bounds: Rect,
                  live: { politeness: off | polite | assertive, atomic: boolean, busy: boolean }?,
                  protected: boolean }
```

1. Diff frame başına en çok bir kez gider. Node id'leri runtime identity'leridir ([08](08-document-editor.md) §6.2); embedded package node'ları `/+` önekini taşır. `index`, node'un parent'ının child'ları arasındaki sırasıdır; `bounds` pencerenin device px'indedir. `role` bir `desen::Role` member'ıdır; static-text node'larında `static-text`'tir ([schema/05](schema/05-motion-responsive-system-structure.md) A1, A2).
2. `update` bir node'un bütün alanlarını taşır. `remove` edilen bir node'un altındaki node'lar da kaldırılmış sayılır.
   - Shell bir diff'i şu sırayla uygular: `add`, parent'lar child'larından önce; sonra `update`; sonra `remove`.
   - `remove` sadece kaldırılan en üst node'ları adlandırır. Kaldırılan bir node'un altından başka bir parent'a geçen node, yeni parent'ıyla bir `update` olarak gelir.
3. `focus`, focus'taki node'un id'sidir. Her diff o anki focus'u taşır; focus'taki thing bir node değilse ya da focus'ta thing yoksa `none`'dır. `announcements`, bu frame'in task'larındaki live region duyurularıdır, sırasıyla.
4. `protected` bir `secure-entry` input'udur: node değer taşımaz.
5. Hangi thing'in node olduğu, rolü, adı ve duyuruların kuralları [schema/05](schema/05-motion-responsive-system-structure.md)'tedir. Shell diff'i platformun accessibility API'sine çevirir.

`custom-actions` gerçek `invoke(name)` anahtarı ve tasarımın label’ını ayrı taşır; yalnız sunulmuş güncel eylem çağrılabilir. İki `*-from-relation` alanı A4 önceliğiyle seçilmiş ad/açıklamanın ilişkiden gelip gelmediğini taşır; shell daha öncelikli açık label’ı ilişki özniteliğiyle değiştirmez.

`assist-cursor` klavye focus’unu değiştirmeyen gerçek platform gözlemidir; `assist focus` eyleminden türetilmez. `node` güncel runtime identity’sidir; `none` önceki hedefi temizler. Core bunu retention/reveal için kullanır. Platformun gözleyemediği sanal imleç hareketi klavye focus’u veya arama sonucundan uydurulmaz.

### 5.10 Input sonuçları

1. Core her input için `consumed` bildirir. Bir input'un ne zaman tüketildiği [06](06-behavior.md) §9.5'tedir. Birleştirilmiş (coalesced) move'larda sonuç gruptaki her id için geçerlidir.
   `text-input`, bu input'un gerçekten çalışmış metin etkinleştirmesini bildirir; `consumed`'dan çıkarılmaz. İzin verilmiş yerleşik primary press/tap ya da o pointer dizisinin başarıyla çözülmüş açık `focus` eylemi, frame sonunda aynı canlı, düzenlenebilir ve readonly olmayan text input'u focus'ta tutuyorsa true'dur. Arada başka bir yere gidip geri gelen focus ya da bitip yeniden başlayan düzenleme oturumu eski sonucu canlandırmaz. Aynı oturuma yeniden tap true olabilir; yeni bir `text-input` request'i gerektirmez.
   - Touch press'indeki açık focus eylemi ancak aynı temasın claim edilmemiş gerçek tap'inde, release input'unun sonucu olur. İptal, claim, ikinci temas ve pencerenin focus kaybı bu bağı keser. Önlenen yerleşik davranış kendi başına true üretmez; tasarımın gerçekten çalışmış açık focus eylemi ayrıca değerlendirilir.
   - Bu sonuç gelecekteki hedef tahmini değildir. Shell önce frame'in `requests`'lerini, sonra input sonuçlarını uygular. Web shell, aynı tamamlanmış touch release'inin platform mouse olayında yalnız doğrulanan mevcut metin oturumunu yeniden odaklayarak yazılım klavyesini isteyebilir; yeni pointer olayı, oturum değişikliği veya kapanması bu izni iptal eder. Shell hedef seçmez ve core'un focus kararını değiştirmez. Bu platform olayı, sonuç henüz ulaşmamış olsa da release iznini tek kez tüketir; geç gelen sonuç sonraki bir olayı yetkilendiremez.
   `native-drag-ready`, aynı gerçek primary Down’ın normal handler/emit işlemleri tamamlandıktan sonra canlı pointer sequence’i ve ortak claim seçicisiyle bulunan sürükleme uygunluğudur. `consumed`’dan çıkarılmaz; payload taşımaz, start event’i üretmez ve touch lift’i başlatmaz. Prevent, başka bir claim’in önceliği veya owner/sequence kaybı bu uygunluğu kapatır. Hazır bir platform aktarımı veya başarılı drop makbuzu değildir.
2. Tüketilmeyen bir input için shell sadece şu platform varsayılanlarını uygulayabilir:
   - **web shell'de page zoom:** ctrl ya da cmd ile wheel, ve ctrl ya da cmd ile `=`, `-`, `plus` ya da `0`. Web shell zoom'u kendisi uygular: zoom çarpanını bildirdiği `density`'ye katar ve `viewport`'u buna göre değiştirir;
   - **her shell'de geri isteğinin platform karşılığı:** tüketilmeyen bir `back`, sayfadan ya da uygulamadan çıkar ([schema/04](schema/04-state-logic-data.md)).
3. Web shell ilettiği input’ların diğer tarayıcı varsayılanlarını engeller. mod+v keydown’ının varsayılanı paste içeriğini getiren gerçek `paste` olayıdır (§4.4 madde 6). Native sürüklemede DOM’un draggable taşıyıcısı tek başına semantik izin değildir. Gerçek `dragstart`, aynı trusted primary Down’a bağlı, önceden tamamlanmış canlı kaynak/veri/gerçek raster preview rezervasyonunu aynı callback’te tek kez tüketir. Worker hazırlığı asenkron olabilir; geç cevap bitmiş `dragstart` callback’ini veya sonraki basışı yetkilendiremez. Rezervasyon hazır değilse o başlangıç reddedilir. Basıştaki kaynak ve görüntü o sequence boyunca sabittir; sonradan gelen hareket görünüş/draggable ayarıyla başka bir kaynağı seçmez. İşlenmiş iptal/kapanış, owner/sequence ya da gerçek dosya yetkisi kaybı rezervasyonu emekliye ayırır; işlenmemiş bir değişiklik senkron host tarafından bilinmiş sayılmaz. Hazırlık tek başına claim/start/lift üretmez. `native-drag-ready` aynı gerçek Down’daki uygunluk bilgisidir; veri veya taşıma izninin yerine geçmez.
4. **Edit menüsü.** Text input'larda ve seçilebilir metinde `interaction.pointer.context`'in yerleşik davranışı platformun native edit menüsüdür: secondary press'te ve context tuşunda bir context menüsü, touch long-press'te ve [schema/03](schema/03-interaction-input.md) I3'teki odaktaki text input'un seçili aralığına düşen tek touch tap'te bir selection callout. Tasarımın `prevent`'i onu o event için iptal eder ([schema/03](schema/03-interaction-input.md) P7, [06](06-behavior.md)).
   - Built-in çalışınca core bir `edit-menu` request'i gönderir. `kind` event bir long-press'ten ya da I3'teki odaktaki text input'un seçili aralığına düşen tek touch tap'inden geldiyse `callout`, aksi halde `menu`'dür. `position` event'in konumu, `anchor` hedefin seçiminin ya da caret'inin kutusudur; ikisi de mantıksal pencere px'idir.
   - `commands` hedefin o anda çalıştırabildiği komutlardır: seçim boşken `cut` ve `copy`, readonly bir input'ta ve seçilebilir metinde `cut` ve `paste`, `secure-entry`'de `copy` ve `cut` yoktur (§12.6).
   - Shell menüyü sadece platform API'leriyle gösterir; zero-dependency kuralı buna izin verir ([decisions.md](../decisions.md) #6). Engine menü çizmez. Menü `commands`'ı gösterir; platformun menüye kendiliğinden eklediği öğeler shell'in işidir ve core'a input göndermez.
   - Seçilen komut bir input olarak gelir: `cut`, `copy` ve `paste` bir `clipboard` input'u, `select-all` bir `select-all` input'u (§4.4).
   - Her `edit-menu` core'un verdiği yeni bir `token` taşır. Menünün tümünü seç öğesi onu `select-all` ile geri gönderir (§4.4 madde 7). Bir text input'un `callout`'unun tümünü seç'i çalışınca core, seçim zaten bütün değer olsa da, aynı `position`'da güncel satırlardan `commands` ve `anchor`'la ve yeni bir `token`'la yeni bir `callout` gönderir. Bir `menu` yeniden açılmaz.
   - Hedef unmount olduğunda, hedef bir text input iken focus'u kaybettiğinde ya da input'un kendi düzenlemesiyle gerçek değeri değiştiğinde core `edit-menu-close` gönderir; kapanan menünün `token`'ı geçersizdir. Yalnız seçimin değişmesi menüyü kapatmaz. Menü açıkken gelen yeni bir `edit-menu` öncekinin yerini alır ve onun `token`'ını geçersiz kılar.
   - Platform menüyü istek üzerine açamıyorsa shell request'i yok sayar; komutlar tuş chord'larıyla ve platformun Edit menüsüyle çalışmaya devam eder.
   - **macOS.** Shell menüyü `NSMenu` ile `position`'da, run loop'un bir sonraki turunda açar. Öğeler `commands` sırasıyladır ve her zaman açıktır. Platformun Edit menüsünde Undo ve Redo yoktur, çünkü onlar için bir input tanımlı değildir. Menünün tümünü seç öğesi yalnız gösterilen menünün kendisinden geldiğinde o menünün `token`'ını taşır; platformun Edit menüsü ve ⌘A taşımaz.
   - **iOS.** Shell menüyü görünümün `UIEditMenuInteraction`'ıyla, tick'in diğer request'leri uygulandıktan sonra açar; aynı tick'te sonra gelen `edit-menu-close` onu iptal eder. `callout` `anchor`'u, `menu` `position`'ı gösterir. Shell, UIKit'in önerdiği öğeleri kullanmadan `commands` sırasıyla kendi öğelerini verir; platformun eklediği öğeler için yukarıdaki genel kural geçerlidir. Kapanmış ya da yerini yenisine bırakmış bir menünün öğesi input göndermez. Tümünü seç öğesi canlı menünün `token`'ıyla `select-all` gönderir; kapanışı tamamlanmış bir menü eski `commands` ve `anchor`'la yeniden gösterilmez.

   Bunun dışında hiçbir shell platformun context menüsünü göstermez; diğer menüler tasarlanır ([06](06-behavior.md)).

### 5.11 Schedule

1. `schedule.due`, bekleyen en erken timer'ın zamanıdır ya da yoksa `none`'dır.
2. `schedule.vsync`, core'un bir sonraki vsync'te tick istemesidir: çalışan motion, sonraki frame'e kalan layout işi ya da oynayan bir geçiş ([07](07-runtime.md)).
3. Shell tick'leri buna göre gönderir (§4.8).

## 6. Text-input protokolü

### 6.1 Session: core → shell

```text
text-input = { phase: open | update | close, target: text?, caret: Rect, value: text,
               selection: { start: u32, end: u32 }, preedit: { start: u32, end: u32 }?,
               type: line | multiline, keyboard-type: symbol, autocomplete: symbol?,
               secure: boolean, readonly: boolean, editable: boolean, reset: boolean }
```

1. Bir text input focus aldığında core bir session açar (`open`). Alanlardan biri değiştiğinde `update`, focus input'tan çıktığında `close` gönderir.
2. `caret` mantıksal pencere px'indedir. Shell onu IME penceresinin ve yazılım klavyesinin konumu için kullanır.
   Dikey caret, seçim vurgusu ve touch seçim tutamaçlarını core boyar; shell bunların yerine ikinci bir caret veya native seçim yüzeyi çizmez. Caret'i sürükleme adayını, SLOP claim'ini ve iki tutamacın isabetini de core yönetir (I3). Bu, OS klavyesini, IME'yi ve mevcut platform edit menüsü/pano köprüsünü kaldırmaz.
3. **Aralıklar.** `selection`, `preedit`, `replace` ve `select` offset'leri `value` içindeki Unicode scalar value (code point) offset'leridir. Shell onları platformun birimine çevirir.
4. `keyboard-type` ve `autocomplete` input'un satırlarından gelir ([schema/03](schema/03-interaction-input.md)).
5. `reset: true`, değerin input'un kendi edit'i dışında değiştiğini ya da core'un sürmekte olan composition'ı kendisinin bitirdiğini söyler (örneğin input readonly ya da düzenlenemez olunca). Shell sürmekte olan composition'ı ve kendi IME durumunu atar; IME'nin bu sırada yaptığı eklemeleri ve komutları core'a göndermez. Shell'in `compose-end` ya da `compose-cancel` ile bitirdiği composition reset istemez.
6. `secure: true` olan bir session'da shell platformun güvenli metin girişini kullanır: autocorrect, öneriler ve dikte kapalıdır, metin hiçbir yere kaydedilmez.

`target`, gerçek metin oturumunun runtime identity’sidir; embedded kaynakta host namespace’iyle taşınır. Var olan native text/IME oturumu ve Core focus owner’ı düzenlemeyi yönlendirir; bu metadata ikinci bir input hedef seçicisi değildir.

### 6.2 Text olayları: shell → core

| Olay | Anlamı |
|---|---|
| `insert { text }` | selection'ın yerine metin ekler |
| `delete { direction: backward \| forward, unit: grapheme \| word \| line }` | selection'dan siler |
| `compose { text, cursor }` | IME preedit'ini ayarlar |
| `compose-end { text }` | composition'ı bu metinle bitirir |
| `compose-cancel` | composition'ı metinsiz bitirir |
| `replace { range, text }` | bir aralığı değiştirir: autocorrect, dikte, autofill |
| `select { range }` | platformun selection jest'leri |

1. Her olay bir task'tır ve task modality'si `keyboard`'dur.
2. `insert`, `delete`, `compose-end`, `replace` ve `select` activation input'udur ve gesture chain başlatır. `compose` ve `compose-cancel` başlatmaz ([06](06-behavior.md) §4.9).
3. Her edit input pipeline'ından geçer; pipeline, formatlama ve dış yazmalar [schema/03](schema/03-interaction-input.md)'tedir.
4. `compose` bir aralık taşımaz. Input method başka bir aralığın üstünde composition başlatırsa (yeniden dönüştürme), shell önce o aralık için `select`, sonra `compose` gönderir.

### 6.3 Tuş basışları ve olaylar

1. Fiziksel bir tuş basışı `text`'i dolu bir `key` input'u olarak gelir; metni text editing yerleşik davranışı ekler ([06](06-behavior.md)). Shell bir tuş basışı için hem `text`'li bir `key` hem bir `insert` göndermez. Input method bir basışta birden çok kez metin eklerse shell bu metinleri basışın `key` input'unun `text`'inde birleştirir.
2. Composition'ın tükettiği tuş basışları hiç gönderilmez. Dead key'ler composition'dır. Input method bir basışla composition'ı bitirip basışı iletirse (Korece IME'lerde ok tuşları, Tab ve Space), shell `compose-end`'den sonra basışı bir `key` input'u olarak gönderir: komut olarak iletildiyse `text`'siz, metin eklediyse o metinle. Enter madde 3'e göre composition'a aittir; shell onun için sadece `compose-end` gönderir.
3. **Enter.** Enter her zaman bir `key` input'udur; yazılım klavyesinin Return ve Done tuşları da. Line input'ta Enter'ın ve focus kaybının değeri commit etmesi, multiline input'ta Enter'ın satır sonu eklemesi [06](06-behavior.md)'dadır. Composition sırasındaki Enter composition'a aittir: shell sadece `compose-end` gönderir, commit olmaz.

## 7. Archive, hash ve yükleme

### 7.1 Archive

1. Bir package archive'ı `DSNPKG1` byte'ları ve bir LF ile başlar. Ardından package klasöründeki her dosya için bir entry gelir.
2. Entry'ler gizli olmayan her normal dosyayı kapsar, `packages/` ve `embedded/` dahil ([02](02-package.md)). Path'ler klasöre göredir, `/` ile ayrılır ve code point sırasıyla sıralanır.
3. Bir entry: path'in UTF-8 byte'ları, bir 0x00 byte, 8 byte big-endian uzunluk ve dosyanın byte'ları.
4. Klasörler entry değildir; boş bir klasör archive'da yoktur. Normal dosya olmayan bir giriş (symbolic link, device) D6001'dir ([02](02-package.md)).

### 7.2 Hash

1. Package hash'i archive'ın SHA-256'sıdır. Yayınlanmış bir version'ı tanımlar.
2. Compile cache key'i hash ile engine'in tam version'ıdır. Aynı hash'li kopyalar bir kez derlenir ([02](02-package.md)).

### 7.3 Yükleme

Core bir `load` mesajını şu sırayla işler:
1. `hash` verilmişse archive'ın SHA-256'sıyla karşılaştırır.
2. Archive'ı okur.
3. Mini-reader `package.dsn`'in header'ını okur ([01](01-syntax.md)). Major'ü engine çalıştırmıyorsa yükleme başarısızdır (D6009).
4. Manifest'i okur. Engine manifest'in `engine` değerini karşılamıyorsa (§8.3) yükleme başarısızdır.
5. Compile cache'te hash ve engine version'ı için bir sonuç varsa onu kullanır. Yoksa package'ı parse eder ve kontrol eder; check error'ı olan bir package reddedilir. Sonra derler. Language 1'in bir kısmını gerçekleyen bir engine build'i (ilk engine gibi, [engine-scope.md](../engine-scope.md)) derlerken package'ın kendi kodunda gerçeklemediği her yapıyı konumuyla bildirir (R7403) ve package'ı `engine` sebebiyle reddeder.
6. `bindings`'i binding adapter'a verir. Geçersiz bir `bindings.json` yüklemeyi durdurmaz; her contract üyesi runtime'da `unbound` ile başarısız olur (R7302).
7. `load-result { ok: true }` üretir ve `launch`'ı bekler.

Bir adım başarısız olursa core `load-result { ok: false, reason }` üretir ve R7401'i bildirir. Shell sırasıyla şunları dener:
1. bu cihazda en son başarıyla yüklenmiş archive;
2. app'e gömülü, repodaki kopya.

Shell bu denemelerde de aynı `bindings`'i verir. Hiçbiri yüklenemezse shell boş bir pencere gösterir. App build'indeki `desen check` (§11) repodaki kopyanın yüklenebilir olmasını sağlar.

### 7.4 App açılışı

1. App açılışta Desen servisine dört şey gönderir: `owner/name`, engine version'ı, `bindings.json`'ının SHA-256'sı ve çalıştığı platform (`web`, `macos`, `ios`).
2. Desen, deploy check'i o `bindings.json`'a karşı geçmiş (§10.3), required engine'ini app'in engine'i karşılayan ve o platforma ulaşan (§10.3 madde 6) en yeni released version'ı döner. Platform belirtmeyen sorgu (`desen pull`) her yayını değerlendirir.
3. Shell bir **güncel archive** tutar ve açılışta cevabı beklemeden onu yükler (§7.3). Desen'in döndürdüğü version güncel archive'dan farklıysa shell onu indirir, hash'ini doğrular ve güncel archive yapar; o version bir sonraki açılışta çalışır. İlk açılışta ve hiç cevap alınamadığında güncel archive repodaki kopyadır.
4. Rollback ayrı bir yol değildir: yeniden yayınlanan eski içerik yeni bir version'dır (§10.4).
5. Shell, indirdiği archive'ı registry'nin hash'i, package kimliği, version'ı, engine'i ve build'in bindings'ine karşı deploy check ile denetler; arşivleri hash'leriyle, kayıtlarını (`current`, `last-good`) arşivden sonra tek değiştirmeyle tutar. Kayıtlı bir arşiv yalnız kendi manifest'i app'in bilinen package kimliğini taşıyorsa çalışır. Kimliği, sırayla, app paketinin dağıtım verisi, bindings'in geçerli `package`'ı ya da verilen veya gömülü archive söyler; bunların hiçbiri söylemiyorsa o adresin ya da klasörün kendi son-iyisi çalışır. Web shell her app için ayrı önbellek ve kilit kullanır.
6. **App paketi.** Kurulu bir Desen çalıştırıcısının açtığı paket bir klasördür: `app.dsnpkg`, `desen.json` (`{"desen": 1, "package": "owner/name", "registry"?}`) ve isteğe bağlı olarak geliştiricinin `bindings.json`'ı; `registry` verildiyse `bindings.json` gerekir. Çalıştırıcı onu kendi bundle'ının değil paketin arşivi, bindings'i, registry'si ve paketin kimliğine bağlı veri klasörüyle çalıştırır; paketin bildirdiği kimlikte olmayan bir arşivi çalıştırmaz.

## 8. Version'lar

### 8.1 Language major'leri

1. Language version'ı `desen N`'dir ve sadece `package.dsn`'in header'ında yazılır ([02](02-package.md)).
2. Bir major içinde dil sadece büyür. Bir minor mevcut hiçbir geçerli metnin anlamını değiştirmez; büyüme kuralları [01](01-syntax.md)'dedir.
3. Kırıcı bir değişiklik yeni bir major'dür. `desen migrate` belgeyi yeni major'e yazar (§11).
4. N major'ündeki bir engine N ve N−1 package'larını çalıştırır. İkisi de aynı program biçimine derlenir; bu yüzden vendor edilmiş ve embedded package'lar bir major geride kalabilir. N−1'den eski bir major D6009'dur.
5. **Dondurma.** Engine N+1.0 yayınlandıktan sonra language N yeni minor almaz. Her N+1.x engine'i language N'nin tamamını uygular.

### 8.2 `since`

1. Her `data.schema` entry'si, function, event, action biçimi, type ve sözdizimi özelliği bir `since: "MAJOR.MINOR"` taşır. Language 1'in her şeyi `"1.0"`'dır.
2. Engine'in sürüme bağlı verileri ([07](07-runtime.md) §14 madde 10) ve BUNDLED_FONTS engine version'ının parçasıdır. Bir engine minor'ü onları `since` ile günceller. Bu güncellemeler bir package'ın required engine'ini yükseltmez.
3. Engine sabitleri bir major içinde hiç değişmez ([07](07-runtime.md)). Yeni davranış her zaman yeni bir path, function ya da biçimle gelir.

### 8.3 Engine version'ı

1. Engine version'ı `MAJOR.MINOR.PATCH`'tir. MAJOR language major'üdür. MINOR `since` taşıyan yüzeyi büyütür. PATCH hata düzeltir ve `since` taşıyan hiçbir şeyi eklemez ya da kaldırmaz.
2. Bu engine version'ı **dil uyumluluk kimliğidir**; ürünün dağıtım sürümü değildir. `desen 1`, manifest'teki `engine: "1.0"` ve runtime'ın `1.0.0` uyumluluk değeri language 1'i anlatır; ürünün resmî `1.0.0` çıkışını söylemez. CLI, kaynak SDK, npm adapter ve servislerin dağıtım sürümleri bundan bağımsızdır. Desen'e ait etkin ürün kimlikleri kurucu ilgili ürün için açıkça istemedikçe `0.` ile başlar ([sürümleme standardı](../versioning.md)); örneğin CLI ürünü `0.1.0`, npm geliştirme teslimi `0.1.0-dev.17` olabilir. Bir app'in engine uyumluluğu, kullandığı runtime'ın taşıdığı engine version'ıdır; kayıt, karşılama ve compile cache ürün dağıtım numarasını değil bunu kullanır.
3. **Karşılama.** E engine'i R requirement'ını (`"MAJOR.MINOR"`) şu durumlardan birinde karşılar:
   - `E.major == R.major` ve `E.minor ≥ R.minor`;
   - `E.major == R.major + 1`.

### 8.4 Required engine

1. Bir package'ın required engine'i `"N.m"`'dir: N `desen N`'dir, m package'ın kullandığı en yüksek `since` minor'üdür.
2. Hesap, aynı major'deki bütün vendor edilmiş ve embedded package'ları kapsar. N−1 major'ündeki vendor edilmiş package'lar hiçbir şey katmaz, çünkü her N.x engine'i N−1'in tamamını çalıştırır.
3. Değer manifest'in `engine` item'ıdır. Editor onu her kayıtta, publish de check'ten önce yeniden yazar. Eskimiş bir değer D6101, `desen N`'den farklı bir major D6105'tir ([02](02-package.md)).

### 8.5 Deprecation

1. Deprecated bir construct yerine geçeni adlandırır ve bir major boyunca uyarı verir. Uyarının kodu, construct'ı deprecate eden minor'de ayrılır ([10](10-diagnostics.md)).
2. Language 1.0'da deprecated construct yoktur.
3. Sonraki major construct'ı kaldırır; `desen migrate` onu yerine geçenle yazar.

## 9. Package semver

### 9.1 Temel

1. Version'ı publish hesaplar: aynı `owner/name`'in etkin yayın hattındaki en yüksek yayınlanmış version'ına karşı, interface farkından.
2. Registry'nin varsayılan `Development` yayın aşamasında yeni package'ın ilk publish'i `0.1.0`'dır. Major `0` hattında yeni yetenek ve aşağıdaki tablolarda `major` sayılan uyumsuz değişiklik minor artırır; interface'e dokunmayan değişiklik patch artırır. Otomatik hesap `0.x` hattını `1.0.0` yapmaz. Uyumsuzluk package'ın değişiklik kaydında açıklanır. Eski değişmez `1.x` yayınlar development aşamasında ilk `0.1.0` hattını engellemez; geçmişleri yeniden yazılmaz. Genel registry API'sinde açık `Stable` aşaması bağımsız sahiplerin kararlı semver yayınlarını desteklemeyi sürdürür; varsayılan App/CLI akışı bu aşamayı açmaz.
3. Tasarımcı hesaplanandan büyük bir artış isteyebilir, küçüğünü isteyemez. Desen'e ait geliştirme ürününü major `0` hattından çıkarmak, kurucunun o ürün için açık isteğini gerektirir; bu ürün yönetişim kuralıdır, genel dilin başka sahiplerin sürümlerini yasaklaması değildir.
4. Bir rollback eski içeriği yeni bir version olarak yayınlar; version etkin yayın hattının en son version'ına karşı hesaplanır.
5. Interface'e dokunmayan her değişiklik patch'tir.

### 9.2 App package'ları

Bir app'in interface'i contract'ı, screen'leri ve route'larıdır. Contract type'ları için yön kuralı:
- **Request tarafı** (argument'lar, tasarımdan backend'e): yeni type'ın üretebildiği her JSON değerini eski type da üretebiliyorsa değişiklik uyumludur. Daralma minor, genişleme major'dür.
- **Response tarafı** (sonuçlar ve chunk'lar, backend'den tasarıma): eski type'ın kabul ettiği her JSON değerini yeni type da kabul ediyorsa değişiklik uyumludur. Genişleme minor, daralma major'dür. Decode'da fazla alanlar yok sayılır ([04](04-state-data-contract.md)).

| Değişiklik | Artış |
|---|---|
| bir parameter kaldırıldı ya da yeniden adlandırıldı, required bir parameter eklendi, bir parameter type'ı genişledi (yeni bir union üyesi, `T`'nin `T?` olması, type değişmesi) | major |
| bir sonuç alanı required eklendi, optional bir alan required oldu, bir sonuç type'ı daraldı (bir union üyesi kaldırıldı, type değişti) | major |
| bir üye yeniden adlandırıldı; `paginated`, stream olup olmama ya da üyenin türü (`data`, `action`) değişti | major |
| bir screen ya da screen parameter'ı kaldırıldı ya da yeniden adlandırıldı, bir screen parameter'ı required oldu, bir route kaldırıldı ya da pattern'i değişti | major |
| optional bir parameter eklendi, bir parameter union'ı daraldı, bir sonuç alanı optional eklendi ya da kaldırıldı, bir sonuç union'ı genişledi; bir üye, screen, optional screen parameter'ı, route ya da error kind eklendi; required engine yükseldi | minor |
| bir üye ya da error kind kaldırıldı, `progress` değişti | patch |

### 9.3 Library package'ları

Bir library'nin interface'i host'un adlandırabildiği her şeydir: template'ler, parameter'ları, custom event'leri ve payload type'ları, slot placeholder adları, `types.dsn` type'ları ve alanları, asset'ler, mode axis adları ve mode'ları. Variable collection'ları ve variable'lar language 1'de bir host'tan okunamaz ([02](02-package.md)), bu yüzden interface'e girmez.

| Değişiklik | Artış |
|---|---|
| bir template, parameter, custom event, slot placeholder'ı, type, type alanı, asset, axis ya da mode kaldırıldı veya yeniden adlandırıldı | major |
| bir parameter required oldu, `bind` kazandı ya da kaybetti, ya da type'ı daraldı; bir event payload alanının type'ı ya da optional'lığı değişti; mevcut bir type alanının type'ı ya da optional'lığı değişti; required bir type alanı eklendi | major |
| bir template, optional parameter, event, slot placeholder'ı, type, optional type alanı, asset, axis ya da mode eklendi; bir parameter type'ı genişledi ya da default kazandı; required engine yükseldi | minor |
| template içindeki her şey dahil diğer her şey | patch |

Yeniden adlandırmalar manifest'in `renames` item'ına yazılır ve host'larda `desen upgrade` onları uygular ([02](02-package.md)).

## 10. Publish

Publish'i tasarımcı editor'den başlatır; adımları Desen servisi çalıştırır. **Registry**, servisin yayınlanmış version'ları `owner/name@version` olarak, archive'ları ve hash'leriyle sakladığı yerdir. Vendoring, `desen upgrade`, `desen pull` ve app açılışı version'ları registry'den alır.

### 10.1 Publish kontrolleri

1. Publish bütün package üzerinde `check`'i çalıştırır. Her D error'ı publish'i engeller. Warning'ler hiçbir zaman engellemez. R kodları runtime'dır ve hiçbir şeyi engellemez.
2. Kontroller ve sahipleri:

| Alan | Kodlar | Kuralın yeri |
|---|---|---|
| kaynak metin, sözdizimi | D00xx, D01xx | [01](01-syntax.md) |
| dosyalar, manifest, dependency'ler, asset'ler | D60xx, D61xx, D63xx | [02](02-package.md) |
| adlar ve referanslar | D1xxx | [05](05-expressions-types-functions.md), [06](06-behavior.md) |
| path'ler ve schema class'ları | D21xx | [schema/00](schema/00-model.md) |
| variables ve mode'lar | D22xx | [02](02-package.md), [04](04-state-data-contract.md) |
| type'lar, ifadeler, function'lar, action'lar | D23xx–D27xx | [05](05-expressions-types-functions.md), [06](06-behavior.md) |
| yapı, state, event'ler | D30xx–D38xx | [03](03-things.md), [04](04-state-data-contract.md), [06](06-behavior.md) |
| contract ve sample'lar | D40xx, D41xx | [04](04-state-data-contract.md) |
| accessibility | D50xx | [schema/05](schema/05-motion-responsive-system-structure.md) |
| canonical metin ve normal form | D6201–D6204 | [08](08-document-editor.md) |
| required engine | D6101, D6105 | §8.4 |

3. **Publish kontrolü olmayanlar.**
   - `bindings.json` kapsamı (D45xx) publish'i hiçbir zaman engellemez. O, release'teki deploy check'tir (§10.3).
4. Vendor edilmiş ve embedded package'lar kendi major'leriyle parse edilip kontrol edilir. Onların error'ları da publish'i engeller.

### 10.2 Adımlar

Publish şu sırayla çalışır. Bir adım başarısız olursa publish durur ve hiçbir şey yayınlanmaz.
1. Henüz vendor edilmemiş her `uses` pin'ini ve her literal `structure.package.source`'u vendor eder. Vendor edilmiş her klasörü registry'ye karşı doğrular (D6111, D6108; [02](02-package.md)).
2. `engine`'i yeniden hesaplar ve yazar (§8.4).
3. `check`'i çalıştırır (§10.1).
4. Canonical metin ister: vendor edilmemiş her `.dsn` dosyasının byte'ları `format-package`'ın çıktısına eşittir (D6201).
5. Version'ı hesaplar (§9) ve `version`'ı yazar. Manifest'in `renames` satırları yayınlanan version'da kalır.
6. Archive'ı kurar, hash'i hesaplar ve ikisini registry'de `owner/name@version` olarak saklar.
7. Çalışma kopyasına yayınlanan `version`'ı yazar ve `renames`'i siler.
8. Package bir app ise release'i başlatır (§10.3). Library'lerin release'i yoktur; host'lar `desen upgrade` ile alır.

### 10.3 Release

Release, [decisions.md](../decisions.md)'deki temel kuralın app başına uygulanmasıdır.
1. Desen, bağlı her repository için ve bir app build'inin kaydettiği her `bindings.json` için (§11) deploy check'i çalıştırır. Check ve PR iskeletinin satırları [04](04-state-data-contract.md)'tedir. Aynı repoda birden çok app, örneğin web ve iOS, kendi dosyalarıyla ayrı değerlendirilir.
2. Check geçer ve app'in engine'i required engine'i karşılarsa version o app'e release edilir. App onu bir sonraki açılışta alır (§7.4).
3. Aksi halde Desen o repository'de bir PR açar. PR şunları içerir:
   - package'ın yeni kopyası (geliştiricinin seçtiği kaynak klasörü; varsayılan `desen.package/`);
   - `bindings.json`'da eksik satırların iskeleti: sol tarafları dolu, sağ tarafları boş;
   - `data` ve `action` rename'leri için anahtar taşımaları;
   - engine karşılanmıyorsa kullanılan Desen runtime'ının version artışı; dağıtım kanalı npm olmak zorunda değildir.
4. Tasarımcı editor'de o app için "geliştirici bekleniyor" durumunu görür. PR merge edilip yeni `bindings.json` kaydedilince version o app'e release edilir.
5. **Native dağıtım.** Release, kurulu build'in kaydettiği binding ve engine içindir; repodaki dosyanın değişmesi eski kurulumun yeteneklerini değiştirmez. Yeni binding yapılandırması veya engine gerektiren native build, geliştirici tarafından hazırlanıp platformun dağıtım kanalından verilir; iOS App Store dağıtımında yeni uygulama sürümü gerekir. Kullanıcı bu build'i kurana kadar kendi binding ve engine'iyle uyumlu en yeni tasarımda kalır; başka build'e yapılan release ona verilmez. Eski build'le uyumlu sonraki tasarım yayınlarını almaya devam edebilir. Binding ve engine uyumluluğu platformun yayın kurallarına uygunluğun tek başına kanıtı değildir.
6. **Yayın hedefleri.** Yayın, ulaştığı platformları (`targets`: `web`, `macos`, `ios`) yayınlandığında taşır; Desen bir app build'ine yalnız onun platformuna ulaşan yayını verir ve hedef dışı platformda eski uyumlu yayın kalır. Hedef taşımayan yayın (hedeflerden önceki ya da operatör yayını) her platforma ulaşır. Tasarımcı hedefleri projenin dağıtım verisi olarak seçer; seçim sonraki yayına uygulanır.

### 10.4 Rollback

1. Tasarımcı önceki bir version'ı seçip yeniden yayınlar. İçerik o version'ınkidir; version §9.1'e göre yenidir.
2. Release §10.3 gibi çalışır: temel kural sağlanıyorsa doğrudan release edilir.

## 11. CLI

1. `check`, `fmt`, `pull`, `register`, `run`, `tokens` ve yerel yazarlık bağlantıları `api`/`mcp` genel Rust `desen-cli` komutlarıdır. Bağımsız kurulum Node veya npm gerektirmez. İsteğe bağlı npm `desen` package'ı komutları aynı native binary'ye yönlendirir; web SDK'sını ayrıca taşır. Mevcut platform desteği [engine-scope](../engine-scope.md)'ta belirtilir.
2. **Package klasörü.** Mevcut kaynağı okuyan komutlarda klasörü `--package <path>` verir. `pull`, ilk çekişte yeni kaynak klasörünü oluşturabilir; hedef kuralı aşağıdaki komut tablosundadır. `merge` kendi kaynak yollarını; `serve`, `api` ve `mcp` ise yalnız açık `--package` seçimini kullanır. Verilmezse: bulunulan dizin `package.dsn` içeriyorsa odur; yoksa `desen.package/` altındaki kaynaktır; o da yoksa önceki çekiş düzenlerinden `desen/<owner>/<name>/desen.package/` ve `desen/*.desen` altındaki tek pakettir. Bu eski konumlar yalnız mevcut kaynakları keşfetmek içindir; yeni çekişler bunları üretmez. Hiç aday yoksa veya birden çok aday varsa kullanım hatasıdır.

| Komut | Yaptığı |
|---|---|
| `desen api [--package <path> --mode new\|existing\|selection [--root <identity>]...]` | stdin/stdout üzerinde satır başına bir JSON isteği/cevabıyla genel belge/editor işlemlerini sunar. Tek süreç bir bellek oturumu tutar; hesap, ağ ve kalıcı history işlemi yapmaz. `--package` yoksa dosya okumaz ve yazmaz. `--package` ile ilk istekten önce yalnız o klasörü okur, oturumu `--mode`/`--root` kapsamıyla açar ve `open` sunmaz; klasöre yalnız açık bir host isteğiyle (`{"host":1,"method":"save",…}`) disk korumalı kayıt yazar. Ayrı sürümlenen protokol, seçeneklerin kapsamı, revision/öneri ve kayıt kuralları [yazarlık API sözleşmesindedir](../authoring-api.md). |
| `desen mcp [--package <path> --mode new\|existing\|selection [--root <identity>]...]` | Aynı yazarlık oturumunu MCP 2025-11-25 ve 2025-06-18 stdin/stdout bağlantısıyla sunar: `desen_authoring` aracı ve `desen-work` prompt'u. Yaşam döngüsü ve kurallar [MCP kapsamındadır](../authoring-api.md#mcp-istemcisine-bağlanma). `--package` yoksa host dosyaları açıkça verir; süreç diske veya hesaba erişmez. `--package` ile klasörü `desen api` gibi açar; prompt yalnız isteği alır, kayıt `desen_save` aracıdır. |
| `desen check [--bindings <file>] [--format text \| json]` | Package'ı kontrol eder ve diagnostic'leri yazar. CLI'ın engine build'inin gerçeklemediği yapıları, check error'ları olsa bile, bildirir (R7403, §7.3). `--bindings` verilirse o dosyaya karşı deploy check'i de çalıştırır. |
| `desen fmt` | Vendor edilmemiş her `.dsn` dosyasını canonical metne yazar. Parser diagnostic'i olan dosyalara ([01](01-syntax.md)) ve D6204 veren belgeye dokunmaz. `engine`'i değiştirmez. |
| `desen merge <base> <ours> <theirs> <path>` | Git merge driver'ı. Sonucu `<ours>`'a yazar. Node düzeyindeki algoritma ve conflict biçimi [08](08-document-editor.md)'dedir. |
| `desen migrate` | N−1 major'ündeki package'ı CLI'ın engine major'ü N'ye yazar. Vendor edilmiş package'ları değiştirmez; N−1'den eski olanlar D6108'dir. |
| `desen upgrade <alias> [x.y.z]` | Bir `uses` pin'ini taşır: version verilmezse aynı major'ün en yeni version'ına. Aradaki yayınlanmış version'ların `renames`'ini package'a uygular ve yeni version'ı vendor eder. Major değiştiren bir taşıma açık bir version ister. |
| `desen pull [owner/name] [--package <path>] [--registry <url>] [--bindings <file>]` | Yeni package'ı varsayılan olarak repo kökündeki `desen.package/`'e, açık `--package` varsa o kaynak klasörüne çeker ve `bindings.json`'ı kaydeder. İlk çekişte `owner/name` gerekir; en yeni yayınlanmış version'ı çeker ve sol tarafları dolu, sağ tarafları boş bir `bindings.json` yazar. İlk çekiş binding kurulumunu veya build kaydını beklemez. Sonraki çekişler, o `bindings.json` ve CLI'ın engine'i için release edilmiş en yeni version'ı çeker (§10.3). Aynı kimliğin eski kaynak konumu varsa yerinde güncellenir; kendiliğinden taşınmaz. Başka kimliğe ait hedef dosyaları değiştirmeden hata verir. Açık hedef seçilmeden aynı kimlikte birden fazla kaynak varsa `--package` ile seçim ister. |
| `desen register [--package <path>] [--registry <url>] [--bindings <file>]` | `bindings.json`'ın içeriğini bir app build'i için Desen'e kaydeder. App build'leri bunu build sırasında çalıştırır. |
| `desen run [--package <path>] [--bindings <file>] [--port N] [--origin <url>]` | Package klasörü kuralıyla seçilen tasarımı, CLI'ın kendi kurulumunda taşınan web engine ile tarayıcı uygulaması olarak çalıştırır. Sunucu yalnız loopback adresinde dinler; varsayılan port 8000'dir. HTTPS ters proxy arkasında `--origin` genel adresi seçer; yoksa yerel HTTP adresidir. Birden çok package varsa `--package` gerekir. Registry sunucusu başlatmaz; tasarım kaynağını veya geliştiricinin binding dosyasını değiştirmez. |
| `desen serve [--port N] [--package <path>] [dir]` | Geliştirme için `dir`'i yerel bir HTTP sunucusuyla sunar: sadece loopback adresinde, dizin listelemeden ve `dir`'in dışına çıkmadan. `--package` verilirse `/app.dsnpkg`, o package klasörünün her istekte yeniden kurulan archive'ıdır (§7.1); web shell package'ı oradan yükler. Bu komut §2'deki package klasörü kuralına uymaz: package'ı sadece `--package` verir. |
| `desen tokens import <file> [--package <path>]` | Bir DTCG dosyasını (`*.tokens`, `*.tokens.json` ya da `*.resolver.json`; resolver'ın göreli kaynak dosyaları yanındadır) package'a içe aktarır: `desen api --mode existing` oturumunun `tokens-import` ve `apply` işlemleri, ardından disk korumalı kayıt. Eşleme [02](02-package.md) §8.12'dedir. Reddedilen dosya D46xx tanılarıyla exit 1'dir ve package değişmez. |
| `desen tokens export [--package <path>] [--collection <name>]... --out <file> [--resolver <file>]` | Collection'ları DTCG 2025.10 dosyası olarak yazar; mode axis'i olan collection'lar için `--resolver` dosyası gerekir. Çıktı package klasörünün içinde olamaz (exit 2). Dosyalar atomik yazılır. |

3. `pull`, `register` ve `run` için `--bindings` verilmezse dosya seçilen kaynak klasörünün kardeşi `bindings.json`'dır: varsayılan yeni çekişte repo kökündeki `bindings.json`. Eski `desen/<name>.desen` çekişleri kardeş `desen/bindings.json` kullanmaya devam eder. `check` deploy check'i sadece `--bindings` verildiğinde çalıştırır.
   Yayın servisi adresini `--registry` verir; yoksa `DESEN_REGISTRY`, o da yoksa `https://desen.run/` kullanılır. Bu adres yayın servisidir; editörün barındırıldığı adres değildir. Seçenekler herhangi bir sırada yazılabilir. Adres HTTPS olmalıdır; yerel geliştirmede loopback HTTP kullanılabilir. Adres tasarım kaynağına veya geliştiricinin binding endpoint'lerine yazılmaz.
   `run`, seçilen veya varsayılan binding dosyasını varsa kullanır; yoksa tasarım bindings verilmeden açılır. Açıkça seçilmiş binding dosyası yoksa kullanım hatasıdır. Komut seçilen adresi yazar; tarayıcıyı kullanıcı açar. Başka uygulamanın önbelleğindeki package'a düşmez. `--origin`, kullanıcı bilgisi, yol, query veya fragment içermeyen bir HTTPS origin'i ya da `localhost`, `127.0.0.1`, `[::1]` için HTTP origin'idir. Şema ve alan adı küçük harfe, port ve IPv6 adresi canonical biçime çevrilir; varsayılan 80/443 portu yazılmaz. İstek `Host` ve varsa `Origin` bu adrese uymalıdır; forwarding header'ları adres seçmez. Ters proxy genel `Host` değerini korur. Sunulan bindings tarayıcıya açıktır; işletmeci sırlarını içermez.
   Açık `--origin` ile, beklenen `Host` üzerinde `Origin` olmadan gelen `GET`, `Sec-Fetch-Mode: navigate` ve `Sec-Fetch-Dest: document` ise başka siteden normal üst belge gezinmesine izin verilir. Çapraz siteden iframe ve alt kaynak istekleri reddedilir; varsayılan yerel sunucunun çapraz site denetimi korunur.
   Web runtime'ı `/_desen/runtime/<içerik-hash'i>/` altında sunulur; varsa `--base-path` öneki bu adresin önüne gelir. Bu alan ve `/_desen/runtime` kök adresi barındırıcıya ayrılmıştır. Onunla örtüşebilen açık veya parametreli `navigation.route` varsa `run` başlamadan hata verir; parametrelerin type'ı dikkate alınır (N1). Örneğin `/:id/runtime` rotasında `$id: number` çakışmaz. `*` rotası korunur; ayrılmış adreslerin bu rotaya düşmeyeceğini açılışta bir warning bildirir. Eski runtime hash'i yeni dosyaları sunmaz; bulunamayan runtime adresi 404'tür.
   Kaynak güncellemesi klasörü atomik olarak değiştirir; terminalin çalışma dizini kaynak klasörünün kendisi veya altındaysa güncelleme dosyalara dokunmadan reddedilir. Repo kökünden `--package <path>` ile çalıştırılır; değişiklik gerektirmeyen çekiş ve kaynak okuma komutları bu sınıra tabi değildir. `api`/`mcp --package` kaydı klasörü bütün olarak değiştirmez, yalnız değişen dosyaları tek tek yazar (madde 9); bu sınıra tabi değildir, paket çalışma dizini olabilir veya onu içerebilir.
4. **Çıktı.** `text` biçiminde her diagnostic bir satırdır: `<path>:<line>:<col>: <E|W> <code> <message>`. Path'ler bulunulan dizine görelidir. `json` biçimi `list<desen::Diagnostic>`'in JSON'udur ([10](10-diagnostics.md)).
5. **Exit kodları.** `0` başarı, warning'ler olsa da. `1` bir error diagnostic'i, `fmt`'nin yazamadığı bir dosya, bir merge conflict'i ya da başarısız bir registry işlemi. `2` kullanım hatası.
6. `desen --version` CLI ürününün dağıtım sürümünü, `desen --engine-version` dil uyumluluğu ve kayıt için kullanılan ayrı engine version'ını (§8.3) yazar.
7. Package test dosyaları language 1'in dışındadır, bu yüzden test komutu yoktur. Engine testleri Rust test suite'indedir ve `cargo test` ile çalışır.
8. Bağımsız kurulum Desen sunucusundan açıkça seçilmiş sürümün hedef arşivini indirir; hash, engine ve platform bilgilerini doğrular. `desen` binary'si ve kendi web runtime'ı birlikte kurulur. npm bu kurulumun koşulu değildir. Dağıtım ayrıntıları [bağımsız CLI kararında](../decisions/native-cli-distribution.md) yer alır.

9. `api`/`mcp` bir sunucu başlatmaz ve package klasörü aramaz; `--package` yoksa kaynaklar istekle verilir; varsa yalnız o klasör, her okuyucu gibi gizli girişleri yok sayarak ([02](02-package.md) §2.1) okunur. Kayıt yalnız değişiklik kümesinin değiştirdiği dosyaları yazar ve başka hiçbir şeye dokunmaz ([08](08-document-editor.md) §8.10 madde 8-9): yeni byte'lar paketin dışında, yanındaki yalnız sahibine açık gizli bir geçici klasörde hazırlanır. Her dosya yoluna tek adımda ve bütün olarak gelir; yarım dosya görülmez. Değiştirme dosya başına atomiktir: hazırlanan dosya ile hedef, platformun ad değiş tokuşuyla tek adımda yer değiştirir ve yol hiçbir an boş kalmaz; geçici klasöre düşen dosya az önce okunan değilse adlar hemen geri değiş tokuş edilir ve kayıt bayat disk olarak reddedilir. Yeni dosya yalnız yolu boşsa bağlanır; silinen dosya doğrulanarak geçici klasöre taşınır. Son adımdan sonra, onaydan önce, kaydın girdilerini değiştirdiği her klasör, paket içinde açtığı klasörlerin üst klasörleri dahil, sync edilir; sync hatası yazma hatasıdır. Durdurulan kayıt (bayat disk, yeniden açılmayan klasör, I/O veya sync hatası) tamamlanan adımlarından yalnız hedefi hâlâ kendi koyduğu dosya olanları geri alır, değiştirmeyi yine ad değiş tokuşuyla; o arada değişen hedefe dokunmaz, geri konamayan özgün dosyayı ya da geri değiş tokuş edilemeyen dosyayı geçici klasörde bırakıp kurtarma makbuzu olarak adlar ve onaylamaz. İki adı değiş tokuş edemeyen sistemde kayıt hiçbir şeyi değiştirmeden reddeder ([yazarlık API](../authoring-api.md#paket-klasörü-ve-disk-korumalı-kayıt)). İstek ve kayıt hataları ilgili JSON protokolünde cevaplanır; sonraki satır işlenmeye devam eder. stdin sonu normal çıkıştır (`0`) ve kayıt yapmaz, taşıma I/O hatası `1`, beklenmeyen argüman `2`'dir. `--package` açılışı stdout'a yazmadan reddedilir: bayrak veya kapsam hatası, belgede olmayan root, bulunamayan, kendisi okunamayan ya da sıradan dizin olmayan klasör ve kaydedilmiş tasarımcı projesinin kaynağı `2`; paketin yanında durdurulmuş bir kaydın bıraktığı geçici klasör (her biri adlanır, hiçbiri silinmez), içindeki link veya cihaz girişi ya da okunamayan dosya, açılamayan package ve `.dsn` dosyalarını açılan belgenin yazdırdığından başka yollarda tutan package (ör. eski `screens/` düzeni, [02](02-package.md) §3.1) `1`'dir. stdout yalnız protokol cevapları taşır; taşıma hataları stderr'e gider. İnsan ve ajan aynı açık belgeyi değiştiriyorsa host ikisini aynı belge sahibine yönlendirir; ayrı CLI oturumu başka bir editor'ün kaydedilmemiş state'ini koruduğunu iddia edemez.

## 12. Güvenlik ve sandbox

### 12.1 Bir package'ın yapabildikleri

1. Saf ve sonlanan ifadeleri hesaplamak.
2. Kendi state'ini yazmak ve cihaz başına quota'sı içinde, package'a ait adreslerde saklamak ([04](04-state-data-contract.md), [07](07-runtime.md)).
3. Contract üyelerini statik adla yüklemek ve çağırmak. Bunlar sadece app'in `bindings.json`'ında yazan endpoint'lere ulaşır.
4. Type'lı system request'leri yapmak: platformun izin sorularının ve gesture kuralının (§12.3) arkasında.
5. Bir gesture chain içinde `https`, `mailto` ve `tel` URL'lerini açmak.
6. Remote media'yı çekmek (§12.4).
7. Okuyamadığı ve script edemediği embedded web content göstermek (§5.7).
8. İzole package'lar embed etmek (§12.5).

### 12.2 Bir package'ın yapamadıkları

1. Socket açmak ya da endpoint kurmak. Base URL'ler ve path'ler sadece `bindings.json`'dan gelir.
2. Metni çalıştırmak. Metin `expr` verisine parse edilebilir. `expand` belge ifadelerini sadece kendisine verilen scope'a karşı değerlendirir ve hiçbir action çalıştırmaz ([08](08-document-editor.md)).
3. Function tanımlamak ya da sınırsız döngü kurmak ([05](05-expressions-types-functions.md), [07](07-runtime.md)).
4. Başka bir package'ın state'ini, host'unun state'ini, credential'ları ya da başka package'ların saklanan değerlerini okumak.
5. Kullanıcının seçmediği, bırakmadığı ya da yapıştırmadığı ve `system.store` ile erişim izni vermediği bir dosyayı okumak.
6. Gesture chain dışında bir gesture-gated effect çalıştırmak (§12.3).
7. Clipboard'u gesture chain dışında okumak. Private clipboard payload'unu başka bir package'tan okumak ([schema/03](schema/03-interaction-input.md)).
8. Bir platform menüsü açmak. Platformun edit menüsünü sadece engine, text input'ların ve seçilebilir metnin yerleşik davranışı olarak ister; package onu sadece `prevent` ile iptal edebilir (§5.10 madde 4).

### 12.3 Gesture-gated effect'ler

Gesture chain'in tanımı ve activation input'ları [06](06-behavior.md)'dadır.

| Effect | Gesture chain dışında |
|---|---|
| `copy` | hiçbir şey yazılmaz (R7102) |
| `open url` | açılmaz (R7102) |
| `system.clipboard.read`, `system.file.open`, `system.file.save`, `system.directory.open`, `system.store.create`, `system.store.open`, `system.store.export`, `system.share.open`, `system.camera.capture`, `system.microphone.record`, `system.window.set-fullscreen`, `system.permissions.request` | handle takip eden bir task'ta `denied` hatasıyla biter (R7102) |
| izni `prompt` iken `system.notifications.show` | handle `denied` ile biter (R7102) |
| sesli media oynatma | status `blocked` olur (§5.7) |

1. `open url`'nin scheme'i `https`, `mailto` ya da `tel`'dir. Başka bir scheme açılmaz (R7102).
2. `system.file.save(url: …)` public URL için `https` indirir; yerel geliştirmede yalnız `localhost`, `127.0.0.1` veya `[::1]` host'lu `http` de kabul edilir. URL kullanıcı bilgisi taşımaz; scheme, host ve port'u dahil origin'i `media` izin listesine uyar (§12.4). `media` anahtarı yoksa bu kurala uyan URL'lere, `[]` ise hiçbirine izin verilir. Cookie, kimlik bilgisi ve referrer gönderilmez; redirect izlenmez. Uymayan bir URL `denied` ile biter (R7102). Bu yerel istisna sıradan remote media GET'inin HTTPS kuralını değiştirmez.
3. Bir text run'daki link sadece bir tıklamayla, `content.text.link`'in yerleşik davranışıyla açılır. Tasarım onu `prevent` ile iptal edebilir ([schema/02](schema/02-appearance-content.md)).
4. Hiçbir zaman gesture chain'de çalışmayan bir handler'daki gated effect D3603 uyarısıdır.

```
thing share-link
  content.text.value: "Share"
  interaction.pointer.click: invoke system.share.open(url: $link)
  state.local: { $link: text = "https://acme.com/p/1" }
  accessibility.role: button
```

Tıklama bir activation input'udur, bu yüzden share sheet açılır. Aşağıdaki `copy` ise bir timer task'ında çalışır; check D3603 uyarır ve runtime'da hiçbir şey kopyalanmaz (R7102):

```
thing autosave
  state.local: { $draft: text = "" }
  logic.when($draft, changes): after 2s do copy $draft
```

### 12.4 Ağ ve remote media

1. Contract trafiği sadece binding adapter'ın kurduğu `http` request'leridir (§5.4).
2. **Remote media.** Image'lar, video ve audio credential'sız, cookie'siz ve `Referer`'sız bir `https` GET ile çekilir. Image'ları sadece core çözer ve sadece PNG ile JPEG'i çözer.
3. İzin verilen origin'ler `bindings.json`'ın `media` listesidir ([04](04-state-data-contract.md)). Anahtar yoksa her `https` origin'i, `[]` ise hiçbiri izinlidir. `bindings.json`'ı olmayan bir çalışma, örneğin editor, her `https` origin'ine izin verir. Core izinli olmayan bir origin için request göndermez; media'nın status'ü `error` olur ([schema/02](schema/02-appearance-content.md)).
4. Remote media o origin'e kullanıcının IP adresini ve zamanlamayı açabilir. Bunu geliştirici `media` ile kontrol eder.
5. Bir library'nin ve embedded bir package'ın media'sı host app'in `media` listesine uyar.

### 12.5 İzolasyon

1. **Persistence** package kimliğinin hash'iyle adreslenir. Shell sadece hash'lenmiş adresleri ve opak blob'ları görür (§5.5).
2. **Library'ler** contract'sızdır. Tek dış erişimleri remote media'dır.
3. **Embedded package'lar** ([08](08-document-editor.md), [schema/05](schema/05-motion-responsive-system-structure.md)):
   - contract ağı yoktur: üyelerini sample'lar, `structure.package.data` ve `structure.package.statuses` cevaplar;
   - store'u host thing'e ait ve bellekte geçicidir; shell storage'ına hiç ulaşmaz;
   - system request'leri ve `copy`, `open url` ve clipboard okumaları sadece host thing'in `structure.package.system: allow`'u altında, host'un gesture chain'i içinde host'un shell'ine gider. `deny`'da (varsayılan) `denied` ile biter ya da hiçbir şey yapmaz (R7102);
   - host'un state'ini okuyamaz; host onu sadece diagnostic'leri ve event'leri üzerinden okur;
   - embedding derinliği sınırlıdır (R7213, [07](07-runtime.md)).
4. **Embedded web content** ayrı bir tarayıcı bağlamıdır. Package ona erişemez; o da package'a erişemez.

### 12.6 Sırlar ve hassas metin

1. **Credential'lar** shell'dedir. Native shell'ler platformun keychain'ini ya da keystore'unu kullanır. Web shell onları bellekte tutar; `persist` true ise origin storage'ına da yazar.
2. Hiçbir tasarım bir credential'ı okuyamaz. Core bir credential değerini tutmaz (§5.4).
3. **`secure-entry` input'ları** her grapheme'i "•" olarak gösterir. Copy, cut, dışarı sürükleme, IME ve input'un kendi undo'su kapalıdır. Session güvenlidir (§6.1) ve semantics node'u değersizdir (§5.9). Kurallar [schema/03](schema/03-interaction-input.md)'tedir.
4. **Clipboard.** `copy` sadece yazar. İçerik sadece bir clipboard komutunun `paste`'i ya da gesture-gated `system.clipboard.read` ile okunur. `clipboard-formats` içerik açmaz (§4.5).

### 12.7 Kaynak güvenliği

1. Dosya ve decoder sınırları [02](02-package.md)'de, runtime sınırları [07](07-runtime.md)'dedir. Aynı image sınırları kullanıcı dosyalarına ve indirilen image'lara da uygulanır.
2. SVG'de DOCTYPE, entity'ler ve dış referanslar yasaktır ([02](02-package.md)).
3. Core hiçbir girdi yüzünden panic olmaz. Dil, renderer ve CLI dosya işlemlerinin platformdan bağımsız katmanında `unsafe` yoktur; platform köprüleri §1.2'de sınırlandırılır.
4. Tek bir cevap ya da chunk'ın boyutu sınırlıdır; aşan cevap `network` hatasıdır (R7303).

### 12.8 Bütünlük

1. Core `hash`'i verilen her archive'ı doğrular (§7.3). Shell registry'den indirdiği her archive'ı registry'nin verdiği hash'le yükler. Hash'siz yükleme sadece app'e gömülü kopya içindir; onun bütünlüğünü app'in kendi dağıtımı sağlar.
2. Vendor edilmiş byte'lar registry'deki yayınlanmış version'a eşittir (D6111). Araçlar vendor edilmiş klasörleri hiçbir zaman değiştirmez ([02](02-package.md)).
3. Publish sadece check error'ı olmayan, canonical metinli package'ları yayınlar (§10).

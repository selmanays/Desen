---
type: specification
status: current
scope: core
---

# Expressions, types and functions

Değerlerin, hesapların ve tiplerin hangi kurallarla anlam kazandığını tanımlar. Teknik tablolar dilin sözleşmesidir; bugünkü runtime’ın bütün fonksiyonları uyguladığı anlamına gelmez.

Bu bölüm Desen ifadelerinin anlamını tanımlar: değerler, tip sistemi ve atanabilirlik, token'ların tipleri, `desen::` engine tipleri, bir ifadenin nasıl tiplendiği ve hangi adları gördüğü, operatörler, optional'lar ve narrowing, indeksleme, `match`, text interpolation, `any`, değerlendirme sırası ve `logic.functions` kütüphanesinin tamamı. Üretimler ve operatör önceliği [01-syntax](01-syntax.md)'tedir. Action'lar [06-behavior](06-behavior.md)'da; reaktivite, bir hatanın etkisi ve limitler [07-runtime](07-runtime.md)'da; değerlerin belgede saklanışı [08-document-editor](08-document-editor.md)'dadır. Kodlar numarayla anılır, metinleri [10-diagnostics](10-diagnostics.md)'tedir.

## 1. İfadeler

1. **Bir satırın değeri.** Bir property ya da argument satırının değeri bir ifade, bir action değeri, bir declaration değeri ya da `structure.each`'in repeat clause'udur. Hangisinin geçerli olduğunu key belirler ([01-syntax](01-syntax.md) §6.8, [06-behavior](06-behavior.md), [04-state-data-contract](04-state-data-contract.md), [03-things](03-things.md)). Bu bölüm ifadeleri anlatır.
2. **İfadeler saftır.** Bir ifade bir değer hesaplar. State yazmaz, effect kuyruğa koymaz, event göndermez. Değer beklenen bir yerdeki action D2707'dir ([06-behavior](06-behavior.md)).
3. **İfadelerin geçtiği yerler:**
   - handler key'leri dışındaki her property satırının ve her argument satırının değeri;
   - key argument'ları: `logic.when` koşulu, event filter'ları, handle key'lerinin VAR'ı ([06-behavior](06-behavior.md));
   - declaration entry'lerinin default'ları, `state.derived` ifadeleri ve `data.binding` argument'ları ([04-state-data-contract](04-state-data-contract.md));
   - `structure.each`'in source'u ve `key` ifadesi, `structure.example` değerleri ([03-things](03-things.md));
   - action operand'ları: `if` testi, `set` ve `let` sağ tarafı, `add` değeri, `emit` payload'ı, `invoke` argument'ları ve diğerleri ([06-behavior](06-behavior.md));
   - variables, sample ve manifest değerleri ([02-package](02-package.md), [04-state-data-contract](04-state-data-contract.md)).
4. **Owner.** Her ifadenin bir owner thing'i (sahibi) vardır: ifadenin yazıldığı satırın ait olduğu runtime thing ([04-state-data-contract](04-state-data-contract.md) §7.2). `var()`, formatlama locale'i, time zone ve yazı yönü owner'da çözülür.
   - Bir property satırında ve key argument'ında: satırın runtime thing'i. Instance'ın satırları ve template root'un satırları için bu instance root'tur.
   - Bir argument satırında: instance root.
   - Bir declaration entry'sinde: declaration'ı taşıyan thing.
   - Bir action operand'ında: action'ı çalıştıran key'in thing'i.
5. **Site.** Her satırın bir site'ı vardır: yazıldığı dosya ve o dosyada satırı taşıyan thing ([03-things](03-things.md) §1.4). Adlar site'tan çözülür (§6).

## 2. Değerler

### 2.1 Değer türleri

| Tür | Temsil |
|---|---|
| `number` | IEEE 754 binary64, her zaman sonlu. −0 yoktur: −0 üretecek her işlem 0 üretir. Sonlu olmayan bir sonuç R7004'tür. |
| `length` | (px, pct) sayı çifti (§2.2). |
| `duration` | Milisaniye sayısı. Kesirli ya da negatif olabilir. |
| `angle` | Derece sayısı. Hiçbir zaman 360'a göre sarılmaz. |
| `desen::Flex` | `fr` sayısı: `1fr`. |
| `time` | 1970-01-01T00:00:00Z'den beri geçen tamsayı milisaniye, artık saniye olmadan, ±8.64e15 aralığında. `time` üreten her işlem sonucu tam milisaniyeye aşağı yuvarlar. Aralık dışı sonuç R7004'tür. |
| `color` | sRGB, dört 8-bit kanal, premultiplied değil. Her renk işlemi her kanalı sıfırdan uzağa yarım yuvarlayarak 0..255'e indirir. |
| `text` | NFC'de Unicode scalar değerlerinden oluşan dizi. Tasarımın oluşturduğu ya da aldığı her text NFC'ye normalize edilir. Grapheme bir extended grapheme cluster'dır (UAX #29). |
| `boolean` | `true` ya da `false`. |
| `symbol` | Symbol member kuralına uyan bir NAME: küçük harfle başlar; ayrılmış bir kelime, built-in bir tip adı, `bind` ya da `_` değildir ([01-syntax](01-syntax.md) §4.3). |
| `path` | Bir ya da daha fazla NAME'den oluşan bir ontology path'i. Tek segmentli bir path belgede bare bir NAME olarak yazılır (§5.4). |
| `list<T>` | Sıralı elemanlar. |
| `map<T>` | Text key'ler ve değerler, ekleme sırasıyla. |
| record | Sabit bir alan kümesi. |
| `thing`, `handle<T>`, `source<T>`, `file` | Referanslar (§3.5, §3.6). |
| `image`, `vector`, `font` | Asset referansları: bir package ve bir stem. |
| `expr` | Değişmez bir belge node'u (§3.6). |
| `none` | Değer yokluğu. Sadece kendisine eşittir. |

- Literal'lerin yazımı [01-syntax](01-syntax.md) §5'te, canonical yazımları [08-document-editor](08-document-editor.md)'dedir.
- Normalizasyon, segmentasyon, büyük-küçük harf dönüşümü ve karakter özellikleri engine sürümünün sabitlediği Unicode sürümünü kullanır ([07-runtime](07-runtime.md)).

### 2.2 Length

1. Length bir (px, pct) çiftidir. Length beklenen bir yerde `12` (12, 0), `50%` (0, 50) ve `100% - 16` (−16, 100) değeridir.
2. pct = 0 olan length **saf px**, px = 0 olan length **saf %**'dir. (0, 0) ikisidir de.
3. `%`'nin neye göre çözüldüğü ve `px only` leaf'ler satırlarındadır ([schema/00-model](schema/00-model.md), [schema/01-geometry-layout](schema/01-geometry-layout.md)).

### 2.3 Zero value'lar

Bir tipin zero value'su, başka değer bulunamadığında kullanılan değerdir:
- başarısız olan bir `state.local` default'unun yerine ([07-runtime](07-runtime.md));
- bir parameter'a başka değer bulunamadığında: page'in canvas'ındaki örnekler ([03-things](03-things.md) §6, [08-document-editor](08-document-editor.md) §9.1), argument'ı eksik bir instance ([08-document-editor](08-document-editor.md) §11.1);
- editor'ün kendi yazdığı değerlerde: `set(structure.instance, T)` required her argument'ı T'nin ana örneğinde değer yoksa ya da instance recursive'se zero value'yla yazar; yeni bir collection'ın ilk entry'si de zero value alır ([08-document-editor](08-document-editor.md) §8.3).

| Tip | Zero value |
|---|---|
| `boolean` | `false` |
| `number`, `length` | `0` |
| `duration` | `0ms` |
| `angle` | `0deg` |
| `desen::Flex` | `0fr` |
| `color` | `#00000000` |
| `time` | 0, yani 1970-01-01T00:00:00Z |
| `text` | `""` |
| symbol union | bildirildiği sıradaki ilk member'ı |
| `list<T>`, `datapath` | `[]` |
| `map<T>` | `{}` |
| record | her required alanın zero value'su; optional alanlar `none` |
| `T?`, `any` | `none` |

Şu tiplerin zero value'su yoktur: `symbol`, `path`, `thing`, `handle<…>`, `source<…>`, `file`, `image`, `vector`, `font`, `expr`, symbol union olmayan bir union, ve required alanlarından birinin tipi bunlardan biri olan bir record. Bunların optional'ının zero value'su `none`'dır.

## 3. Tipler

Tip üretimleri [01-syntax](01-syntax.md) §6.11'dedir. Bu bölüm tiplerin anlamını verir.

### 3.1 Built-in tipler

| Tip | Değerler |
|---|---|
| `boolean`, `number`, `text`, `length`, `duration`, `angle`, `color`, `time`, `symbol`, `path` | §2.1 |
| `datapath` | `list<text \| number>` ile aynı tip |
| `none` | sadece `none`. İçte `never?`'dir (§3.2). |
| `any` | `none` dahil her değer (§12) |
| `thing`, `file` | referanslar (§3.6) |
| `image`, `vector`, `font` | asset referansları |
| `expr` | belge node'ları (§3.6) |
| `list<T>`, `map<T>` | koleksiyonlar |
| `source<T>`, `handle<T>`, `stream<T>` | §3.5 |
| `action` | §3.6 |

1. **Donmuş küme.** Built-in tip adları major 1 boyunca donmuştur ([01-syntax](01-syntax.md) §4.3). Bir minor küçük harfli yeni bir tip adı eklemez. Yeni engine tipleri sadece `desen::Name` olarak gelir (§4).
2. **Adlar.** Bir tip konumunda listedeki küçük harfli bir ad built-in'dir. Listede olmayan küçük harfli bir ad bir symbol member'dır. Büyük harfle başlayan bir ad bir TYPENAME'dir (§3.3). Bare büyük harfli bir ad hiçbir zaman bir engine tipini göstermez.
3. **Type argument'ları.** Tip bildirimlerinde `list`, `map`, `source`, `handle` ve `stream` tam olarak bir type argument'ı alır; diğer built-in'ler hiç almaz (D2402). `match` içindeki yalın `list`, `map`, `source` ve `handle` testleri her eleman tipine uyar (§10).
4. **`stream<T>`** sadece bir contract action'ının sonucu olarak ya da `handle<stream<T>>` içinde yazılır. **Tek başına `none`** sadece bir contract action'ının sonucu olarak ya da `handle<none>` içinde yazılır. Başka yerde ikisi de D2402'dir; `contract.dsn`'de ise D4004'tür ([04-state-data-contract](04-state-data-contract.md) §8.2 madde 4). `none` bir union'da `?`'ye katlanır (§3.2).
5. **`var(c)`.** Bir tip konumunda `var(c)`, bu package'ın c collection'ının token'larının tipidir: c'nin T'si gibi okunur; bir parametrede ayrıca değerin c'nin token'larından gelmesini ister (§3.9 madde 8). Built-in bir tip adı değil, ayrılmış `var` kelimesinden kurulan bir tip biçimidir ([01-syntax](01-syntax.md) §6.11); madde 1'in donmuş kümesi değişmez. Bilinmeyen bir c D1104'tür.

### 3.2 Union'lar ve optional'lar

1. **Union.** `A | B | …` üyelerinden birinin değerlerini alır. Normalize edildikten sonra en az iki üyesi vardır.
2. **Kind-disjoint union'lar.** `none` katlandıktan sonra bir union her kind class'ından en çok bir üye ve istenen sayıda symbol member taşır:

   | Kind class | Tipler |
   |---|---|
   | numeric | `number`, `length`, `angle` |
   | object | `map<…>`, record'lar, adlandırılmış record tipleri, `desen::` record tipleri |
   | list | `list<…>`, `datapath` |
   | tek başına bir class | `duration`, `time`, `color`, `text`, `boolean`, `path`, `thing`, `handle<…>`, `source<…>`, `file`, `image`, `vector`, `font`, `expr`, `desen::Flex` |

   - Adlandırılmış bir tip adlandırdığı tip sayılır (§3.3 madde 4). Bir union'ı, optional'ı, symbol union'ı ya da `symbol`'ü adlandıran tip iç içe bir union gibi açılır; diğer adlandırılmış tipler tanımlarının class'ını alır.
   - Açık `symbol` tipi symbol member'larla birlikte bulunamaz.
   - `any` hiçbir zaman bir union üyesi değildir.
   - Tekrarlanan üyeler ve bu kuralların başka her ihlali D2404'tür.
   - Farklı class'lardaki değerler runtime'da her zaman ayırt edilir. Bu yüzden her union'ın tanımlı bir eşitliği, cast'i, JSON biçimi ve type-test narrowing'i vardır (§10).
3. **Optional.** `T?`, T'nin değerleri ile `none`'dır. Şu yazımlar aynı tiptir ve belge normal biçimi saklar ([08-document-editor](08-document-editor.md)):
   - `T | none`, `none | T` ve `T?`;
   - `A? | B` ve `(A | B)?`;
   - `(T?)?` ve `T?`;
   - iç içe union'lar ve düzleştirilmiş hali.

   Normal biçimde bir optional bir optional'ı ya da `none`'ı sarmaz, bir union üyesi optional ya da union değildir. `fmt` `vector | none`'ı `vector?` olarak yazar.
4. **`none` ve `never`.** `none` literal'inin tipi `none`'dır. İçte `none`, `never?`'dir; `never` boş tiptir ve `[]`'in eleman tipidir. `never` her tipe atanabilir ve kaynakta yazılmaz.

### 3.3 Record'lar, symbol member'ları ve adlandırılmış tipler

1. **Record tipi.** `{ f: T, … }` alan adları NAME'dir. Tipi optional olmayan bir alan **required**, tipi `T?` ya da `any` olan bir alan **optional**'dır (§12). Tipi optional bir tipi adlandıran bir alan da optional'dır (madde 4). Aynı alan iki kez D0106'dır.
2. **Symbol member.** Bir tipteki küçük harfli ad bir symbol member'dır ve [01-syntax](01-syntax.md) §4.3'teki member kuralına uyar (D1005). Bir union'ın member'ları ilk göründükleri sırayı korur.
3. **TYPENAME'ler:**
   - `Name`: bu package'ın `types.dsn` ya da `contract.dsn` tipi;
   - `alias::Name`: doğrudan bir dependency'nin tipi ([02-package](02-package.md) §6.3; bilinmeyen alias D1106);
   - `desen::Name`: bir engine tipi (§4).

   Bilinmeyen bir tip adı ve tip dışında yazılmış bir `desen::` adı D2405'tir. Contract tipleri ile `types.dsn` tiplerinin birbirine başvurma kuralları [04-state-data-contract](04-state-data-contract.md)'tedir.
4. **Adlandırılmış tipler.** `type X key f` ve alanları bir record tipi, `type X = T` herhangi bir tipi adlandırır ([01-syntax](01-syntax.md) §6.4).
   - **Yapısaldır.** İki tip, adları açıldıktan sonra tanımları eşdeğer olduğunda eşdeğerdir. Özyinelemeli tipler coinductive karşılaştırılır.
   - Ad ve `key` metadata'dır. `key f`, statik eleman tipi o adlandırılmış tip olan her yerde varsayılan `each` key'ini ve reconciliation key'ini verir ([03-things](03-things.md) §8.3).
   - `key f`'nin alanı vardır, optional değildir ve tipi `text`, `number` ya da bir symbol union'dır (D2409).
5. **Özyineleme.** Adlandırılmış bir tip doğrudan ya da başka adlandırılmış tipler üzerinden kendine başvurabilir. Her böyle döngü `list<…>`, `map<…>` ya da `?`'den geçer, böylece her değer sonlu bir ağaçtır (D2408). `type A = B` ile `type B = A` gibi bir alias döngüsü de D2408'dir.
6. **`bind T`** sadece bir parameter tipinin başında yazılır (D0118). Neleri sarabildiği ve argument kuralları [03-things](03-things.md) §4.3'tedir.

### 3.4 Tiplerin yazılabildiği yerler

**Data tipleri** şunlardır: `boolean number text length duration angle color time symbol path datapath any`, symbol union'lar, ve sadece data tiplerinden kurulmuş list'ler, map'ler, record'lar, adlandırılmış tipler ve union'lar. Tanımı sadece data tiplerinden oluşan bir `desen::` tipi de data tipidir.

**Storable tipler** şunlardır: data tipleri, `image`, `vector`, `font`, `expr`, `desen::Flex`, ve bunlardan kurulmuş list'ler, map'ler, record'lar ve union'lar. `var(c)` (§3.1 madde 5) atanabilirlikte c'nin T'si gibi okunur ama storable değildir; içinde herhangi bir yerde `var(c)` bulunan tip de storable değildir. Token bağı saklanan çözülmüş değerle sonraki açılışta korunamaz.

**History snapshot tipleri** storable tipler, `file`, `var(c)` ve bunlardan kurulmuş list, map, record, optional ve union'lardır; adlandırılmış tipler tanımlarına göre değerlendirilir. History bellekte aynı değişmez dosya referansını tutar; persistence kodlaması gerektirmez. `thing`, `source`, `handle`, `stream` ve `action` bu kapsama girmez.

| Yer | İzin verilen tipler | Aksi |
|---|---|---|
| contract tipleri, `data` sonuçları, `action` parametreleri ve sonuçları | data tipleri ve `file`. Bir `action` sonucu ayrıca `stream<T>` ya da `none` olabilir. Contract union kuralı ve `file`'ın yeri [04-state-data-contract](04-state-data-contract.md)'tedir. | D4004 |
| `state.persistence` hedefleri | storable tipler | D2410 |
| `state.history` hedefleri | history snapshot tipleri | D2410 |
| `state.local` | her tip; ama içinde hiçbir yerde `source<…>` ya da optional olmayan `thing` bulunamaz | D2410 |
| `structure.parameters` | her tip; `bind` kuralları [03-things](03-things.md) §4.3 | D2410 |
| `state.derived`, `let`, lambda parametreleri | her tip | |
| custom event payload'ları | bir record tipi | D3601 |
| variables collection'ları | [02-package](02-package.md) §8.2; `var(c)` değil | D2203 |
| `var(c)` (§3.1 madde 5) | parameter, state ve `let` tipleri; contract tipleri, `types.dsn` ve custom event payload'ları değil. Storable değildir: tipinin herhangi bir yerinde `var(c)` olan `state.persistence` hedefi D2410’dur. | D4004 |
| herhangi bir kaynak tip | `action` hiçbir yerde | D2410 |

`expr` değişmez bir data ağacıdır. Storable'dır, derin karşılaştırılır, history'de ve persistence'ta durabilir; böylece Desen'le yazılmış bir editor ifade içeren belgeleri geri alabilir ve saklayabilir.

### 3.5 `source`, `handle`, `stream`, `desen::Error`

**`source<R>`** bir `data.binding` entry'sinin tipidir. R, contract data üyesinin sonuç tipidir.

| Alan | Tip | Anlamı |
|---|---|---|
| `value` | R bir `list<…>` ya da `map<…>` ise R; R zaten optional ise R; değilse `R?` | görünen değer, optimistic overlay dahil |
| `status` | `desen::LoadStatus` | |
| `error` | `desen::Error?` | |
| `more` | `boolean` | paginated bir source'un başka sayfası var |
| `reloading` | `boolean` | bir değer gösterilirken reload sürüyor |
| `paging` | `boolean` | sonraki sayfa isteği sürüyor |

Alanların durum tablosu, gated argument'lar ve optimistic yazımlar [04-state-data-contract](04-state-data-contract.md)'tedir. `value` dışındaki alanlar yazılamaz (D2706).

**`handle<T>`** bir contract action'ının, bir system request'in ya da bir timer'ın canlı durumuna referanstır ([06-behavior](06-behavior.md)).

| Alan | `handle<T>` | `handle<stream<S>>` |
|---|---|---|
| `id` | `text` | `text` |
| `status` | `desen::HandleStatus` | `desen::HandleStatus` |
| `progress` | `number?`: 0..1, ya da ilerleme bildirilmiyorsa `none` | aynı |
| `result` | `T?`: `success`'te değer, diğer durumlarda `none` | tipi `none`, her zaman `none` |
| `last` | tipi `none`, her zaman `none` | `S?`: son chunk |
| `error` | `desen::Error?` | `desen::Error?` |

- Handle alanları salt okunurdur (D2706); canlı referansın içi state action'larıyla değiştirilmez. Handle tutan yazılabilir state cell'i bütünüyle yeni bir referansla ya da `none` ile değiştirilebilir.
- `after` ve `every` `handle<none>` döndürür. Handle id'leri ve durum geçişleri [06-behavior](06-behavior.md)'dadır.
- `handle<S> ≤ handle<T>` sadece S ≡ T olduğunda geçerlidir. Aynısı `source` için de geçerlidir; `source<list<any>>` istisnası §3.7 madde 9'dadır.

**`stream<T>`** bir contract action'ının chunk chunk gelen sonucudur. T bir data tipidir.

**`desen::Error`** = `{ kind: symbol, message: text, code: number? }`.
1. `kind` üyenin bildirdiği error kind'larından biri ya da built-in bir kind'dır:

   | Kind | Anlamı |
   |---|---|
   | `network` | bir transport hatası ya da timeout |
   | `shape` | bir değer tipine her iki yönde de uymadı |
   | `unbound` | app'in üye için binding'i yok |
   | `unknown` | `errors` map'inin adlandırmadığı bir hata cevabı |
   | `denied` | bir izin reddedildi, ya da gesture'a bağlı bir request gesture chain dışında çalıştı |
   | `unsupported` | platformda bu capability yok |

   `cancelled` da ayrılmış bir kind adıdır (D4005, [04-state-data-contract](04-state-data-contract.md)); language 1'de hiçbir `desen::Error` onu taşımaz, iptal `desen::HandleStatus` ile görünür.
2. `kind` statik olarak `symbol`'dür, bu yüzden onun üzerindeki bir `match` `_` ister.
3. `code` HTTP hatalarında HTTP status'udur, diğerlerinde `none`'dır. `message`, binding bir mesaj eşliyorsa sunucunun mesajıdır, değilse engine'in sabit İngilizce mesajıdır.

### 3.6 `file`, `thing`, `expr`, `any`, `action`

1. **`file`.** Salt okunur dört alanı vardır: `name: text`, `type: text` (MIME type; bilinmiyorsa `""`), `size: number` (byte), `image: image?` (gerçek baytları ortak decoder’da geçerli PNG ya da JPEG ise özgün encoded içeriği taşıyan değişmez image, değilse veya baytlar yoksa `none`). Bir `file` bir referanstır; iki file sadece aynı dosya olduklarında eşittir. Storable değildir; bellekteki history snapshot'ı aynı referansı tutabilir (§3.4). Contract'taki yeri [04-state-data-contract](04-state-data-contract.md)'tedir. `file.image` dosya referansından bağımsızdır; dosya state’i temizlense de kendi özgün baytlarını korur. Bu genel image storable’dır ve gerçek içerikle karşılaştırılır; paket asset referanslarının kimliği değişmez ([kodlama](04-state-data-contract.md#35-kodlama)).
2. **`thing`.** Runtime'daki bir thing'e referanstır. Kimlikle karşılaştırılır. Mount'tan çıkmış thing'lere referanslar §6.10'dadır.
3. **`expr`.** Değerleri belge op tablosunun node'larıdır ([08-document-editor](08-document-editor.md)): ifade op'ları, action op'ları, declaration op'ları, `repeat`, tip op'ları ve `hole`. Plain değerler kendi tiplerinde durur. Bir `expr` veridir: hiçbir zaman çalışmaz; onu sadece document function'ları yorumlar (§15.9).
4. **`any`.** §12.
5. **`action`.** Tek kullanımı `data.schema`'daki handler, trigger ve handle key'lerinin değer tipidir: `action | list<action>` ([06-behavior](06-behavior.md), [schema/00-model](schema/00-model.md)).
   - Bir kaynak tipte, yani bir declaration entry'sinde, bir parameter'da, bir contract üyesinde ya da `types.dsn`'de yazılan `action` D2410'dur.
   - Bu yüzden bir action değeri hiçbir zaman saklanmaz, geçirilmez, karşılaştırılmaz ya da döndürülmez. Bir template callback parameter'ı almaz; host'una bir custom event ile bildirir ([03-things](03-things.md) §4.4).
   - `action` bir built-in tip adı olduğu için symbol member olamaz (D1005).

### 3.7 Atanabilirlik

`S ≤ T`, S tipinin T'ye atanabildiği anlamına gelir. Tam olarak şu durumlarda geçerlidir:

1. S ≤ S, ve `never` ≤ T.
2. **Optional'lar.** S ≤ T ise S ≤ `T?` ve `S?` ≤ `T?`. `none` ≤ `T?`.
3. **Sayılar.** `number` ≤ `length` (px olarak) ve `number` ≤ `angle` (derece olarak). Bunun dışında örtük birim dönüşümü yoktur. Tek istisna §5.2'deki literal `0`'dır.
4. **Symbol'ler.** A'nın member'ları B'ninkilerin alt kümesi olduğunda symbol union A ≤ symbol union B. Her symbol union ≤ `symbol`.
5. **Union'lar.**
   - Her Si ≤ T ise S1 | … | Sn ≤ T.
   - Union olmayan bir S, bir Tj için S ≤ Tj ise S ≤ T1 | … | Tm.
   - Bir symbol union, bir union'ın symbol kısmına member member dağıtılır.
6. **Koleksiyonlar.** S ≤ T ise `list<S>` ≤ `list<T>` ve `map<S>` ≤ `map<T>`. Değerler değişmez olduğu için bu covariance güvenlidir.
7. **Record'lar.** T'nin her f alanı ya S'de S.f ≤ T.f ile bulunuyorsa ya da T'de optional ise record S ≤ record T.
   - S'nin T'de olmayan alanlarına izin verilir (width subtyping).
   - İstisna, T'ye karşı kontrol edilen bir record *literal*'idir: fazla bir alan D2401'dir (§5.5).
   - Adlandırılmış tipler tanımları üzerinden karşılaştırılır.
8. **`any`.** Her S için S ≤ `any`. Her T için `any` ≤ T, runtime cast'iyle (§12).
9. **Referanslar.** `handle<S>` ≤ `handle<T>` ve `source<S>` ≤ `source<T>` sadece S ≡ T olduğunda. Tek istisna: her S için `source<list<S>>` ≤ `source<list<any>>`. Böyle bir source'un `value`'su `list<any>` okunur; `source` tipli bir parameter ya da derived state üzerinden yazılamadığı için ([06-behavior](06-behavior.md) §2.4) bu güvenlidir. `data.pagination.source` her sayfalı source'u böyle alır ([schema/04-state-logic-data](schema/04-state-logic-data.md)).
10. **Skalerler.** `thing`, `file`, `image`, `vector`, `font`, `expr`, `path`, `time`, `color`, `text`, `boolean`, `duration` ve `desen::Flex` sadece kendilerine, optional'larına, onları içeren union'lara ve `any`'ye atanabilir.
11. **`var(c)`.** Atanabilirlikte, eşdeğerlikte ve join'de `var(c)` c'nin T'sidir. Bir `var(c)` parametresine verilen değerin c'nin token'larından gelmesi ayrı bir kuraldır (§3.9 madde 8).

Değer beklenen tipe atanabilir değilse D2406'dır. Optional bir değer optional olmayan bir yere geldiğinde D2301 verilir (§8.2).

### 3.8 Eşdeğerlik ve dönüşüm

1. **Eşdeğerlik.** S ≡ T, §3.7'nin 1, 2, 4, 5, 6 ve 7. kurallarıyla S ≤ T ve T ≤ S olduğunda geçerlidir; record'larda alan kümeleri eşit olmalıdır (width subtyping yok) ve 3. kural kullanılmaz. `bind T` argument'ı declared tipi T'ye eşdeğer bir lvalue'dur ([03-things](03-things.md) §4.3).
2. **Dönüşüm.** Statik tipi S olan bir değer S ≠ T olan T tipli bir konuma geldiğinde, derleyici onu o sınırda bir kez dönüştürür:
   - bir number px length'e ya da dereceye dönüşür;
   - bir record T'nin alanlarına izdüşürülür: fazla alanlar düşer, eksik optional alanlar `none` olur. İzdüşüm list'ler, map'ler, optional'lar ve union'lar üzerinden özyinelemelidir;
   - bir `any` cast edilir (§12);
   - `range "R"` taşıyan bir parametrenin argument'ı ve default'u dönüştürüldükten sonra aralığa clamp edilir ([04-state-data-contract](04-state-data-contract.md) §1.2).
3. **Sınırlar:**
   - property leaf'leri ve instance argument'ları;
   - state default'ları;
   - `set`, `add` ve `toggle … in` değerleri;
   - tipli literal'lerin record alanları ve list item'ları;
   - function argument'ları ve sonuçları;
   - `emit` payload'ları;
   - `invoke` ve contract çağrısı argument'ları;
   - sample değerleri, `structure.example` değerleri.
4. Bu yüzden bir runtime değeri her zaman onu tutan cell'in ya da konumun tipinin tam biçimindedir. Derin eşitlik, persistence, history ve JSON sadece bildirilmiş alanları görür.

### 3.9 Token'lar

1. **Tip.** `var(c.e)`'nin tipi, c collection'ının bildirdiği T tipidir; `var(c.e, path)`'in tipi T üzerinde path'in seçtiği alt tiptir (§6.8) ([02-package](02-package.md) §8.2). Bir token'ın tipi budur. Referansın belgede saklanması, çözümü ve mode seçimi [04-state-data-contract](04-state-data-contract.md)'tedir.
2. **Literal ya da token.** Bir konum `var(c.e)`'yi T o konumun beklenen tipine atanabildiğinde (§3.7) kabul eder. Ayrı bir kural yoktur: color, length, number, duration, angle, font ve composite tipli her property hem literal'i hem token'ı alır ([../tokens.md](../tokens.md)). Tek istisna strict bir collection'ın kapsadığı satırdır: orada değer o collection'ların token'larından gelir (D2210, [02-package](02-package.md) §8.10).
3. **Tip güvenliği.** Color bekleyen bir property'ye length token'ı vermek D2406'dır. `number` bir `length`'e atanabilir, tersi atanamaz.
4. **Composite token'lar.** Composite token record tipli bir token'dır ([02-package](02-package.md) §8.6). Bir composite group'a verilir ve group'un composite type'ına sıradan record kurallarıyla (§3.7 madde 7) atanabilir olmalıdır (D2406). Hangi group'ların composite olduğu, composite type'ları ve değerin çocuklara nasıl dağıldığı [schema/00-model](schema/00-model.md) §7.3'tedir.
5. **Sabit.** `var()` bir sabittir (§5.9).
6. **Seçenekler.** T bir property'nin tipine atanabildiğinde token o property'nin options facet'inde görünür ([schema/00-model](schema/00-model.md) §15, [../agent.md](../agent.md)); `scope`'u olan bir collection'ınki yalnız kapsadığı satırlarda ([02-package](02-package.md) §8.10). Bir `number` ya da `length` collection'ının entry'leri onun adımlarıdır; engine'in ayrılmış scale adları yoktur ([02-package](02-package.md) §8.7). Package'ta tipi uyan token yokken sunulacak değerler açık sorudur ([schema/00-model](schema/00-model.md) §15.4).
7. **Language 1'in kapsamı.** Language 1'de bir package sadece kendi collection'larını okur; `var()` package öneki almaz (D0102, [01-syntax](01-syntax.md) §6.10).
8. **`var(c)` parametreleri.** Tipi `var(c)` olan bir parametrenin default'u ve her argument'ı c'nin token'larından gelir: c'nin bir `var(c.e)`'si, negatifi, `none`, yalnız bunlardan kurulmuş `? :` dalları ve `match` kolları ya da yine `var(c)` tipli bir `$x` okuması. Başka her değer D2406'dır ([04-state-data-contract](04-state-data-contract.md) §1.2). Seçenekler o argument'ta yalnız c'nin token'larını sunar; serbest literal girişi yoktur.

## 4. Engine tipleri

1. **Yazım.** Bir engine tipi kaynakta `desen::Name` diye yazılır. `data.schema` satırları onu bare yazar (`Point`). `desen` bir `uses` alias'ı olamaz (D6107). Bu yüzden package tipleri (`Size`, `Error`, `Point`) engine tipleriyle hiç çakışmaz.
2. **Yapısaldır.** Engine record tipleri sıradan yapısal record'lardır: `{ x: 1, y: 2 }` literal'i bir `desen::Point` beklenen her yerde bir `desen::Point`'tir.
3. **Kayıt.** Aşağıdaki tablolar ve bağlantı verilen tipler language 1'in bütün `desen::` adlarıdır. Başka bir `desen::` adı D2405'tir. Bir minor yeni bir engine tipini sadece `desen::Name` olarak ve `since` ile ekler; mevcut metnin anlamı değişmez.
4. **Anlam.** Alanların anlamı ve atlanan optional alanların değerleri tipi kullanan satırlarda ya da bölümdedir.
5. `data.schema.language` her engine tipini alanlarıyla ve `since`'iyle yayımlar ([schema/00-model](schema/00-model.md)).

**Geometri** (anlamları [schema/01-geometry-layout](schema/01-geometry-layout.md)'de)

| Tip | Tanım | Not |
|---|---|---|
| `desen::Point` | `{ x: number, y: number }` | px |
| `desen::Size` | `{ width: number, height: number }` | px |
| `desen::Rect` | `{ x: number, y: number, width: number, height: number }` | px. Engine'in ve `rect()`'in ürettiği bir Rect'in genişliği ve yüksekliği negatif değildir; bir literal negatif olabilir. |
| `desen::Space` | `screen \| viewport \| world \| local` | |
| `desen::SpaceRef` | `desen::Space \| thing` | Bir thing o thing'in local space'idir. Her space parametresinin tipidir: `bounds(space)`, `content(space)`, `convert(…)`, `position(space)`, `delta(space)`. `thing?` bir argument da kabul edilir (§8.3). `local` ve `world`'ün hangi thing'e göre olduğu [schema/01-geometry-layout](schema/01-geometry-layout.md) G13'tedir. |
| `desen::Flex` | — | `fr` literal'lerinin skaler tipi. Kendi kind class'ıdır; record değildir. |
| `desen::Track` | `length \| fit \| desen::Flex` | Bir grid track'i. |

**Etkileşim** (anlamları [schema/03-interaction-input](schema/03-interaction-input.md)'te)

| Tip | Tanım |
|---|---|
| `desen::Modifiers` | `{ shift: boolean, alt: boolean, ctrl: boolean, cmd: boolean, mod: boolean }` |
| `desen::PointerButton` | `primary \| secondary \| middle \| back \| forward` |
| `desen::PointerType` | `mouse \| pen \| touch \| keyboard \| assistive` |
| `desen::Modality` | `pointer \| touch \| keyboard` |
| `desen::ResizeZone` | `top \| bottom \| left \| right \| top-left \| top-right \| bottom-left \| bottom-right` |
| `desen::SwipeDirection` | `up \| down \| left \| right` |
| `desen::DropKind` | `files \| plain-text \| payload` |
| `desen::Cursor` | `auto \| default \| pointer \| i-beam \| vertical-i-beam \| crosshair \| move \| grab \| grabbing \| not-allowed \| wait \| progress \| help \| context-menu \| copy \| alias \| zoom-in \| zoom-out \| resize-horizontal \| resize-vertical \| resize-diagonal-down \| resize-diagonal-up \| resize-column \| resize-row \| rotate \| hidden \| custom` |
| `desen::Role` | `button \| link \| checkbox \| radio \| switch \| slider \| spinbutton \| textbox \| searchbox \| combobox \| listbox \| option \| item-list \| listitem \| menu \| menubar \| menuitem \| menuitemcheckbox \| menuitemradio \| tablist \| tab \| tabpanel \| toolbar \| tooltip \| dialog \| alertdialog \| alert \| status \| log \| timer \| marquee \| progressbar \| meter \| separator \| heading \| paragraph \| img \| figure \| table \| row \| rowgroup \| cell \| columnheader \| rowheader \| grid \| gridcell \| tree \| treeitem \| treegrid \| group \| radiogroup \| region \| navigation \| main \| banner \| contentinfo \| complementary \| form \| search \| article \| document \| feed \| note \| math \| code \| application \| scrollbar` |
| `desen::HasPopup` | `menu \| listbox \| tree \| grid \| dialog` |

**Motion** (anlamları [schema/05-motion-responsive-system-structure](schema/05-motion-responsive-system-structure.md)'te)

| Tip | Tanım |
|---|---|
| `desen::Easing` | `linear \| ease \| ease-in \| ease-out \| ease-in-out \| step-start \| step-end \| spring \| { x1: number, y1: number, x2: number, y2: number }` |
| `desen::PathMap` | `map<any>`; literal key'leri §5.8'e göre kontrol edilir |
| `desen::Keyframe` | `{ at: number, values: desen::PathMap, easing: desen::Easing? }` |
| `desen::Transition` | `{ duration: duration?, delay: duration?, easing: desen::Easing? }`; `motion.transition`'ın composite type'ı |

**Durum, zaman ve ortam**

| Tip | Tanım | Not |
|---|---|---|
| `desen::LoadStatus` | `empty \| loading \| ready \| error` | §3.5 |
| `desen::HandleStatus` | `pending \| streaming \| success \| error \| cancelled` | §3.5 |
| `desen::Error` | `{ kind: symbol, message: text, code: number? }` | §3.5 |
| `desen::Permission` | `granted \| denied \| prompt \| unsupported` | [schema/05-motion-responsive-system-structure](schema/05-motion-responsive-system-structure.md) |
| `desen::TimeParts` | `{ year: number, month: number, day: number, hour: number, minute: number, second: number, millisecond: number, weekday: number }` | §15.6 |
| `desen::Block` | §16.1 | `parse(t, markdown)`'ın sonucu |
| `desen::Environment` | aşağıda | |

`desen::Environment` şu record'dur:

```
{ viewport: { width: number, height: number, safe-area: { top: number, right: number, bottom: number, left: number }? }?, density: number?, pointer: (coarse | fine | no-pointer)?, input: { touch: boolean?, hover: boolean?, keyboard: boolean?, modality: desen::Modality? }?, platform: { os: (macos | windows | linux | ios | android | other)?, shell: (web | native)? }?, preference: { color-scheme: (light | dark)?, locale: symbol?, direction: (ltr | rtl)?, time-zone: text?, reduced-motion: boolean?, reduced-transparency: boolean?, contrast: (standard | more)?, text-scale: number? }?, window: { focused: boolean?, fullscreen: boolean? }? }
```

- Her alan optional'dır. `none` ya da yazılmamış bir alan, onu taşıyan yerde "üsttekini ya da varsayılanı izle" anlamına gelir. Bu yüzden işaret aygıtı olmaması `pointer: no-pointer` diye yazılır; o zaman `responsive.pointer` readout'u `no-pointer` okur.
- `locale`, canonical BCP 47 etiketini tutan bir symbol'dür.
- Shell'in environment mesajları her alanı taşır ([09-engine-publish-security](09-engine-publish-security.md)). `structure.package.environment` ve `desen::Scope.environment` kısmi record taşır: ilkinin eksik alanları host thing'inkidir (viewport'u onun content box'ı), ikincininki `expand`'i çağıran engine'inki ([08-document-editor](08-document-editor.md) §10 madde 8, §9.1 madde 3). İkisinde de `viewport` bir kutu içindir: `safe-area`'sı verilmezse inset'leri sıfırdır. Engine yoksa eksik alanlar `DEFAULT_ENVIRONMENT` sabitidir ([07-runtime](07-runtime.md)). Yukarıdaki record'un her alanı `responsive.*` ya da `system.window.*` altındaki aynı adlı readout'un kaynağıdır ([schema/05-motion-responsive-system-structure](schema/05-motion-responsive-system-structure.md)).
- Environment mesajı `desen::Environment`'ın dışında işletim sisteminin kullanıcı ayarlarını da taşır: double-click aralığı, key repeat, caret blink, scroll satır boyu gibi ([09-engine-publish-security](09-engine-publish-security.md) §4.5). Bu ayarlar ve eksik olduklarında kullanılan fallback sabitleri [07-runtime](07-runtime.md) §17'dedir.

**Başka bölümlerde tanımlanan engine tipleri**

| Tipler | Tanım yeri |
|---|---|
| `desen::Edge`, `desen::Align`, `desen::Placement` | [schema/01-geometry-layout](schema/01-geometry-layout.md) |
| `desen::Paint`, `desen::Gradient`, `desen::Stop`, `desen::Shadow`, `desen::Filter`, `desen::Blend`, `desen::Border`, `desen::Typography`, `desen::Run`, `desen::RunStyle`, `desen::TextRange`, `desen::TextMetrics`, `desen::Shape`, `desen::MediaStatus` | [schema/02-appearance-content](schema/02-appearance-content.md) |
| `desen::Package` ve alanlarında geçen bütün belge node tipleri | [08-document-editor](08-document-editor.md) |
| `desen::Scope`, `desen::Example`, `desen::CanvasNode`, `desen::Command` | [08-document-editor](08-document-editor.md) |
| `desen::Diagnostic`, `desen::Edit` | [10-diagnostics](10-diagnostics.md) |
| `desen::SchemaEntry`, `desen::SchemaArgument`, `desen::LanguageNode` | [schema/00-model](schema/00-model.md) |

## 5. İfadelerin tiplenmesi

### 5.1 Beklenen tip

Bir ifade, konumu bir **beklenen tip** verdiğinde ona karşı kontrol edilir; vermediğinde tipi sentezlenir. Beklenen tip veren konumlar:

- bir property satırı: leaf'in tipi, group'un shorthand tipi ya da mode group'un union'ı ([schema/00-model](schema/00-model.md));
- bir argument satırı: parameter'ın tipi ([03-things](03-things.md) §4.2);
- tipli bir state ya da parameter default'u, tipli bir `state.derived` entry'si;
- `structure.each`'in `key`'i ([03-things](03-things.md) §8.3);
- key argument'ları: event filter'ı için bildirilmiş filter tipi, `logic.when` koşulu için test konumu (§8.4), handle key'i için handle tipi ([06-behavior](06-behavior.md));
- `set`, `add` ve `toggle … in` değeri: hedefin tipi; `emit` payload'ı: bildirilmiş payload; `invoke` ve contract çağrısı argument'ları: contract parameter tipleri ([06-behavior](06-behavior.md));
- tipli bir literal'in içi: record alanı için alanın tipi, list item'ı için eleman tipi, map değeri için değer tipi;
- function argument'ı: type variable'lar bağlandıktan sonra parameter'ın tipi (§14.3);
- sonuç tipi bilinen bir lambda gövdesi;
- ifadenin tamamının beklenen tipi varken `? :`'nin her dalı ve `match`'in her kolu;
- `==`, `!=` ve `in`'in diğer tarafı (§7.2, §7.4);
- `??`'nin sağ tarafı: sol tarafın `?`'siz tipi;
- sample alanları, variables değerleri ve `structure.example` değerleri ([04-state-data-contract](04-state-data-contract.md), [02-package](02-package.md), [03-things](03-things.md)).

**`each` source'u.** `structure.each`'in ve action `each`'in source'u bir beklenen tip almaz: tipi sentezlenir, sonra `list<…>` ya da `map<…>` ya da bunların optional'ı olduğu kontrol edilir (D2406, [03-things](03-things.md) §8.2). Bu yüzden symbol'lerden oluşan bir list literal'i source'un tipi, member'larının union'ının list'idir (§5.5): `structure.each: [sm, md, lg]`'de `$item` `sm | md | lg` tiplidir ve onun üzerindeki üç kollu bir `match` kapsayıcıdır; `_` gerekmez (§10).

### 5.2 Literal'lerin tipi

| Literal | Sentezlenen tip |
|---|---|
| sayı | `number` |
| `%` | `length` |
| `ms`, `s`, `min`, `h` | `duration` |
| `deg` | `angle` |
| `fr` | `desen::Flex` |
| renk | `color` |
| text | `text` |
| `true`, `false` | `boolean` |
| `none` | `none` |

- Literal `0`, sadece bu literal, `duration` beklenen bir yerde `0ms` olarak da kabul edilir.
- Bir `fr` değeri tipi `desen::Flex` içermeyen bir yerde D2406'dır.

### 5.3 Bare adlar ve qualified adlar

Değer konumundaki bare bir ad `w`'yi checker beklenen tip E'ye göre çözer. K(E), E'nin içerdiği asset türleridir (`image`, `vector`, `font`).

1. **Adaylar:**
   - E'nin `w` adlı symbol member'ı, ya da E açık `symbol` tipini içeriyorsa `w` symbol'ü;
   - bu package'ta stem'i `w` olan ve türü K(E)'de bulunan her asset; türü `font` ise engine'in `sans`, `mono` ve `emoji` family'leri de ([02-package](02-package.md) §7.6);
   - konum `structure.instance` ise `w` adlı template ([03-things](03-things.md));
   - konum manifest `entry`'si ise `w` adlı screen ([02-package](02-package.md)).

   `structure.instance`'ta tek aday `w` adlı template'tir, manifest `entry`'sinde `w` adlı screen'dir; E'nin açık `symbol`'ü ve asset'ler orada aday değildir. Aday yoksa `structure.instance`'ta D3014, `entry`'de D6106'dır.
2. **Sonuç.** Tek aday o adaydır. Birden fazla aday D1004'tür. Aday yoksa: K(E) boş değilse ve E symbol içermiyorsa D1107, değilse D2406 (E'nin member'larını listeler).
3. **Beklenen tip yoksa** ya da E `any` ise bare ad bir symbol'dür; tipi tek elemanlı symbol union'ıdır.
4. **Qualified ad.** `a::w` aynı adaylarla ama sadece doğrudan dependency `a`'da çözülür: bir asset ya da `structure.instance` için bir template. Qualified bir ad hiçbir zaman symbol değildir, çünkü runtime symbol'leri package taşımaz. `structure.instance`'ın satırı `symbol?` type'lı olsa da `qualified` olarak saklanan `alias::NAME`'i kabul eder ([01-syntax](01-syntax.md) §8). Bilinmeyen alias D1106, `ui::x.y` D0107'dir ([01-syntax](01-syntax.md) §7.10).
5. **Runtime.** Bir `any` cast'i ya da `structure.spread` ile asset tipli bir konuma gelen bir symbol, çalışan package'ın o stem'li asset'idir. Yoksa R7006'dır.
6. Değer konumunda büyük harfle başlayan bare bir kelime D2509'dur: tipler değer değildir.

### 5.4 Path değerleri

1. Bir path değeri bir ontology path'i adlandırır (D2102). Tipi `path`'tir.
2. `path` beklenen bir yerdeki bare bir NAME tek segmentli bir path olarak okunur ve o da bir ontology path'i adlandırır (D2102).
3. Receiver'sız bir path (`geometry.size.width`) her zaman bir path değeridir, hiçbir zaman capability okuması değildir (§6.9). Hangi class'ların path değeri olarak nerede yazılabildiği o konumun satırındadır ([schema/00-model](schema/00-model.md)).

### 5.5 Symbol'ler, list'ler, record'lar ve map'ler

1. **Symbol.** Bir symbol literal'inin sentezlenen tipi tek elemanlı symbol union'ıdır.
2. **List literal'i.**
   - Beklenen tip `list<E>` ise her item E'ye karşı kontrol edilir.
   - Beklenen tip yoksa tip `list<J>`'dir; J item tiplerinin join'idir (§5.6). Symbol item'larının join'i member'larının union'ıdır: `[sm, md, lg]` `list<sm | md | lg>`'dir.
   - `[]`'in tipi `list<never>`'dır.
3. **Record ve map literal'i.**
   - **Beklenen tip `map<E>` ise** (`desen::PathMap` dahil) literal bir map'tir. NAME, PATH ve text key'leri text key olur; değerler E'ye karşı kontrol edilir.
   - **Beklenen tip bir record tipi R ise** literal bir record'dur.
     - Key'ler NAME'dir. PATH ya da text key D2412'dir.
     - Her key R'nin bir alanıdır; bilinmeyen alan D2401'dir.
     - R'nin her required alanı yazılır (D2407).
     - Değerler alan tiplerine karşı kontrol edilir.
   - **Beklenen tip yoksa** key'lerinin hepsi NAME olan literal bir record'dur ve alanları o key'lerdir; `none` değerli bir alanın tipi `none`'dır. Başka her literal bir map'tir ve tipi değerlerinin join'idir.
   - Aynı key iki kez D0106'dır ([01-syntax](01-syntax.md) §7.13).

### 5.6 Join

J(A, B), beklenen tip olmadan `? :`'nin dallarını, `match`'in kollarını, list item'larını ve `??`'yi tipler. Uyan ilk kural kazanır.

1. J(A, A) = A ve J(never, A) = A.
2. J(A?, B) = J(A, B)?. `none` = `never?` olduğundan J(none, B) = B?.
3. İki symbol union'ın join'i member'larının union'ıdır, ilk görünme sırasıyla. Bir symbol union ile `symbol`'ün join'i `symbol`'dür.
4. J(number, length) = length ve J(number, angle) = angle.
5. J(list<A>, list<B>) = list<J(A, B)>. Aynısı `map` için geçerlidir.
6. **Record'lar.** İkisinde de bulunan bir alan iki tipinin join'ini alır; sadece birinde bulunan alan optional olur. Adlandırılmış tipler önce açılır; A ≡ B değilse sonuç adsızdır.
7. A ≤ B ise join B'dir; B ≤ A ise A'dır.
8. A ve B kind-disjoint ise (§3.2) join A | B union'ıdır.
9. Aksi halde join yoktur: D2403, fix-it "tipi yaz".

### 5.7 Declaration'ların ve alias'ların tipi

| Ad | Tipi |
|---|---|
| `structure.parameters` entry'si | yazılan tip (her zaman yazılır) |
| `state.local` entry'si | yazılan tip; yazılmamışsa default'un skaler literal türü: number, length (bir `%` literal'i), duration, angle, color, text ya da boolean. `12` `number` verir, hiçbir zaman `length` değil. Tipin ne zaman yazılmayabileceği [04-state-data-contract](04-state-data-contract.md)'tedir (D2411). |
| `state.derived` entry'si | yazılan tip (ifade ona karşı kontrol edilir); yazılmamışsa sentezlenen tip |
| `data.binding` entry'si `$s = m(…)` | `source<R>`, R üye `m`'nin sonuç tipi |
| `let $x = e` | e'nin sentezlenen tipi; `let $h = invoke m(…)` için `handle<R>`, `after` ve `every` için `handle<none>` |
| `structure.each` ve action `each` item alias'ı | list'te eleman tipi, map'te değer tipi. Source `list<T>?` ise T. |
| `structure.each` ve action `each` index alias'ı | list'te `number`, map'te `text` |
| lambda parametresi | function'ın imzasından bağlanan tip (§14.4) |
| `var(c.e)` | c'nin bildirdiği tip (§3.9) |

### 5.8 Path map'ler

`desen::PathMap` literal key'leri, bir path map beklenen yerde kontrol edilen bir `map<any>`'dir.
1. Her key bir leaf path'i ya da shorthand'i olan bir group path'idir. Hangi path'lerin key olamayacağı [schema/00-model](schema/00-model.md)'dedir (D2106).
2. Her değer o path'in tipine, bir group için shorthand tipine karşı kontrol edilir (D2106).
3. Runtime'da kurulan bir map'in izin verilmeyen ya da uymayan girişleri atlanır (R7015).

### 5.9 Sabitler

1. Bir **sabit** şunlardan biridir:
   - bir literal: number, length (katlanmış karışık length dahil), `fr`, duration, angle, color, interpolation içermeyen text, `true`, `false`, `none`, ve negatif literal'ler;
   - bare ya da noktalı bir ad (§5.3'e göre bir symbol, asset, template ya da screen; §5.4'e göre bir path) ya da qualified bir ad `alias::name`;
   - bir `var()` referansı;
   - item'ları ve alanları sabit olan bir list ya da record literal'i;
   - bir **sabit çağrı**: argument'larının hepsi `var()` içermeyen sabitler olan ve *env* olarak değerlendirilmeyen (§14.5) bir function çağrısı. `now` ve `uid` hiçbir zaman sabit çağrı değildir; bir lambda sabit değildir. Örnekler: `time("2026-01-01T00:00:00Z")`, `rgb(13, 153, 255)`, `alpha(#0D99FF, 0.5)`.
2. **Sabit çağrının değeri.** Checker sabit bir çağrıyı check sırasında bir kez değerlendirir; belge çağrıyı yazıldığı gibi saklar. Başarısız olan bir sabit çağrı D2605'tir (§14.8). Sonuç tipi `T?` olan bir sabit çağrının tipi, değeri `none` değilse T, `none` ise `none`'dır. Bu yüzden `time("2026-01-01T00:00:00Z")` `time` tiplidir ve `time` bekleyen bir `structure.example` alanına yazılabilir; `none` veren `time("yarın")` orada D2301'dir.
3. Bir **literal sabit**, `var()` ve çağrı içermeyen, list ya da record olmayan bir sabittir: [01-syntax](01-syntax.md) §6.10'daki `constant` production'ı.
4. Hangi konumun sabit ya da literal sabit istediği o konumun kuralıdır: parameter default'ları ve `structure.example` ([03-things](03-things.md)), static leaf'ler ([schema/00-model](schema/00-model.md)), event filter'ları ([06-behavior](06-behavior.md)), variables değerleri ([02-package](02-package.md) §8.5). Sabit isteyen her konum sabit bir çağrıyı da kabul eder: parameter default'u, `structure.example` alanı, variables değeri. Literal sabit isteyen bir konum, örneğin bir event filter'ı, kabul etmez. Static leaf'lerin kabul ettiği biçimler [schema/00-model](schema/00-model.md) §12'dedir.

### 5.10 Hole'lar

Bir hole (`?`) bulunduğu konumun beklenen tipini alır; beklenen tip yoksa tipi `any`'dir. Her hole D6203'tür ([01-syntax](01-syntax.md) §7.15). Hole'lu ifadelerin editor'deki ve preview'daki davranışı [08-document-editor](08-document-editor.md)'dedir.

## 6. Adlar ve kapsam

### 6.1 `$x`

1. **Arama sırası.** Bir `$x` satırın site'ından şu sırayla aranır; ilk bulunan kazanır:
   1. içinde bulunulan lambda'ların parametreleri, içten dışa;
   2. içinde bulunulan action listelerinin `let`'leri ve action `each` alias'ları, içten dışa. Bir `let`'in nerede göründüğü [06-behavior](06-behavior.md)'dadır;
   3. site thing'in ve lexical ancestor'larının `structure.each` alias'ları, içten dışa;
   4. site thing'in declaration'ları, sonra bağımsız üst düzey thing'in köküne kadar her lexical ancestor'ın declaration'ları. Declaration'lar `structure.parameters`, `state.local`, `state.derived` ve `data.binding` entry'leridir. `state.persistence` ve `state.history` entry'leri ad tanımlamaz; var olan bir `state.local`'i adlandırır.
2. **Kapsam sınırı.** Bir üst düzey thing'in satırları aynı page'deki diğer üst düzey thing'lerin lexical adlarını görmez. Page kapsam kurmaz. Bir template tanımının satırları o tanımın dışındaki hiçbir lexical adı görmez. Bir template'in declaration'ları bir instance'ın site'ında görünmez. Bir instance'ın host tarafındaki declaration'ları template'in içinde görünmez ([03-things](03-things.md) §2.3, §3.4).
3. **Bulunamayan ad.** Hiçbir yere çözülmeyen bir `$x` D1006'dır.
4. **Gölgeleme yok.** Yazıldığı yerde görünen bir adı yeniden kullanan bir declaration, `let`, action `each` alias'ı, `structure.each` alias'ı ya da lambda parametresi D1001'dir. Kardeş listeler ve kardeş lambda'lar aynı adı kullanabilir.
5. **`$item` ve `$index`**, `as` yazılmamış bir `structure.each`'in örtük alias'larıdır; thing'de ve descendant'larında görünürler. `as $item` ve `as $item, $index` geçerlidir ve `as`'sız yazıma eşdeğerdir. Başka her `as` sadece yazdığı adları tanımlar: `as $x` index'e ad vermez, `as $x, $i` ikisini de adlandırır; o zaman `$item` ve `$index` yoktur. Onları başka bir rolde ya da başka bir yerde (declaration, `let`, action `each`, lambda parametresi) declare etmek D1005'tir ([01-syntax](01-syntax.md) §4.3, [03-things](03-things.md) §8.2).
6. **Key argument'ları.** `logic.when` koşulundaki ve bir handle key'indeki adlar key'in satırının site'ından çözülür. Orada `let`'ler, action `each` alias'ları ve `event` görünmez.
7. **Runtime.** `$x` statik olarak tek bir declaration'a çözülür. Runtime'da, geçerli copy yolunda declare eden thing'e karşılık gelen runtime thing'in cell'ini okur. Bir `bind` parameter'ı host lvalue'sunu okur ([03-things](03-things.md) §4.3).
8. **Her property değeri aynı kapsamı görür.** 1. maddedeki arama her property değeri için aynıdır, `existence.mounted` dahil: site thing'in ve ancestor'larının `structure.each` alias'ları ile ancestor'ların declaration'ları her zaman görünür. Üç sınır vardır:
   - Bir `structure.each` satırının source'u o satırın kendi alias'larını görmez.
   - `existence.mounted` thing var olmadan değerlendirilir. Bu yüzden thing'in kendi `state.local`, `state.derived` ve `data.binding` declaration'larını, `self`'i ve thing'e ya da bir descendant'ına çözülen bir `@name`'i okuyamaz (D3004). Bir template root'ta kendi parameter'larını okur ([schema/01-geometry-layout](schema/01-geometry-layout.md) E3).
   - Bir instance'ın argument'ları da instance var olmadan değerlendirilir ([07-runtime](07-runtime.md) §8.2). Bu yüzden instance'ın kendi `state.local`, `state.derived` ve `data.binding` declaration'larını okuyamaz (D3004).

### 6.2 `self`, `parent` ve `.parent`

1. **`self`** tipi `thing`'dir: satırın runtime thing'i ([03-things](03-things.md) §1.4).
2. **`parent`** tipi `thing`'dir; bağımsız bir root’ta `thing?`’dir ve orada `none`’dır. Mantıksal parent'tır: bir fill thing için placeholder, fixed bir thing için ağaçtaki parent'ı. Bir template root'unda `parent`, instance'ın parent'ıdır: capability'leri okunur ve bir thingref olarak kullanılır.
3. **`.parent`** herhangi bir thing değerinde `thing?`'dir: parent ilişkisi. Hiçbir zaman bir schema path'i değildir.

### 6.3 `@name`

1. **Statik çözüm.** `@name` satırın site'ından bir thing declaration'ına çözülür. Arama site thing'den bağımsız üst düzey thing'in köküne doğru yürür. Her ancestor A'da önce A'nın kendisi, sonra A'nın subtree'si breadth-first denenir. En yakın eşleşme kazanır: önce ancestor uzaklığı, sonra derinlik.
2. **Sonuçlar:**
   - aynı uzaklıkta iki eşleşme D1002'dir; fix-it `@{id}`'dir;
   - eşleşme yoksa D1007'dir; bir `accessibility.relations.*` değerinde de.
3. **Sınırlar.** Arama bağımsız üst düzey thing’in dışına ya da başka bir template’in içine hiçbir zaman girmez; aynı tanım alt ağacında yazılmış fill thing’lere girer. Bir template'in içinde template'in kendi adı root'unu gösterir: `button` template'inde `@button`.
4. **Copy'ler.** Bir `each` copy'sinin içinden, aynı tekrarlanan subtree'deki bir thing'e yapılan `@name` aynı copy'yi bulur. Tekrarlanan bir thing'e onun dışından yapılan referans copy key'leri ister (§6.4); key'siz D1003'tür. Bir `events.listen` key'i için de aynısı geçerlidir.
5. **Tip.** Checker, referans veren thing mount'luyken hedefin de her zaman mount'lu olduğunu ispatlayabildiğinde `@name`'in tipi `thing`'dir, aksi halde `thing?`'dir. İspat şudur: referans veren ile hedefin en alçak ortak ancestor'ının kesin olarak altında, hedef dahil ona kadar hiçbir thing'in `existence.mounted`'i, template katmanı dahil hiçbir kaynakta, literal `true` dışında bir değerle yazılmamıştır.
6. **Runtime.** `thing?` bir referans, hedef mount'lu değilken, exit transition'ı oynarken de, `none`'dır. Hedef, `existence.mounted`'i false olduğu anda ad çözümünden çıkar ([07-runtime](07-runtime.md)).

### 6.4 Copy key'leri

`@name[k1]…[kn]` tekrarlanan bir thing'in içindeki bir thing'e dışarıdan ulaşır.
1. `@name` statik olarak bir thing declaration'ı N'ye çözülür (§6.3).
2. **Geçilen tekrarlanan thing'ler**, N ve N'nin lexical ancestor'ları arasında `structure.each` taşıyan ve satırın site'ının ancestor-or-self'i olmayan thing'lerdir, dıştan içe sırayla.
3. Referans, geçilen her tekrarlanan thing için tam olarak bir key taşır. Sayı uymazsa D1605'tir. Geçilen thing varken hiç key yoksa D1003'tür.
4. **Değerlendirme.** Geçerli copy bağlamından, `each` key'i `k1`'e derin eşit olan ilk geçilen thing'in copy'si, sonra onun içinde `k2`'ninki seçilir, ve böyle devam eder. Sonuç son seçilen copy'nin içindeki N'dir.
5. Tipi `thing?`'dir: bulunmayan bir key ya da mount'lu olmayan N `none` verir.

### 6.5 `@{e}`

1. `e` `text` ya da `text?`'tir (D2406). Tipi `thing?`'dir.
2. `e` `none` ise sonuç `none`'dır. Değilse adaylar, çalışan package'ın `identity.id`'si `e`'ye eşit olan mount'lu thing'leridir. Görünmez thing'ler adaydır; mount'tan çıkmış ve exit oynayan thing'ler aday değildir. Embedded package'lar hiçbir zaman aranmaz. Bir library template'inin içindeki `@{}` çalışan package'ın id index'ini arar.
3. **Sıra.** R, satırın `self`'i olsun. Her aday C için `up`, R'den R ile C'nin en alçak ortak ancestor'ına çıkan adım sayısı, `down` o ancestor'dan C'ye inen adım sayısıdır.
   - R'nin layer'ındaki adaylar `up`'a, sonra `down`'a, sonra tree pre-order'a göre sıralanır.
   - Başka layer'lardaki adaylar R'nin layer'ındaki bütün adaylardan sonra gelir: layer'a göre (en üstteki önce), sonra derinliğe, sonra pre-order'a göre.
4. İlk aday kazanır. R'nin layer'ındaki ilk iki aday aynı `up` ve `down`'u taşıyorsa R7001 (uyarı) bildirilir.
5. Bulunamayan bir id `none` verir ve hiçbir şey bildirmez. Lookup reaktiftir ([07-runtime](07-runtime.md)). Tree pre-order'ın tanımı [07-runtime](07-runtime.md)'dadır.

### 6.6 `.$x` okumaları

1. **Receiver.** Receiver, aynı bağımsız thing alt ağacında statik olarak çözülen bir `@name` ya da `@name[k…]`'dir. Başka her receiver D1101'dir: `self`, `parent`, `@{…}`, `event.target`, bir thing değeri ve `.parent` zincirleri dahil.
2. **Ad.** `$x`, o thing'e o dosyada yazılmış bir declaration'dır. Yerleştirilmiş bir template'in içindeki bir declaration hiçbir zaman okunamaz. Aksi D1102'dir.
3. **Erişim.** Okuma salt okunurdur ve reaktiftir. `.$x` hiçbir zaman lvalue değildir: lvalue bir `$x` ile başlar, bu yüzden onu hedef almak bir parse hatasıdır ([01-syntax](01-syntax.md) §6.9).
4. **Tip.** Declaration'ın tipidir; receiver `thing?` ise optional olur.
5. `any` üzerinde `.$x` D2505'tir.

Örnek, bir `logic.when` değerinde: `if @thread.$atBottom then scroll @thread to end`.

### 6.7 `event`

`event`, çalışan key'in event'inin payload'ıdır. Tipi key'e göre belirlenir:

| Key | `event`'in tipi |
|---|---|
| bir ontology event key'i; `events.capture.E` ya da `events.listen.T.E`, E bir ontology event'i | E'nin payload'ı ([schema/03-interaction-input](schema/03-interaction-input.md), [schema/05-motion-responsive-system-structure](schema/05-motion-responsive-system-structure.md)) |
| `events.on.N`, `events.capture.N`, `events.listen.T.N` | N'nin bildirilmiş payload record'u |
| `network.stream($h)`, `$h: handle<stream<S>>?` | S |
| `network.response($h)` | `{ status: success \| error \| cancelled, result: R?, error: desen::Error? }`; `handle<T>` için R = T, stream ve timer handle'ları için R = `none` |
| `logic.when(e, changes)` | `{ value: T, previous: T }`, T e'nin tipi |

1. Payload'u olmayan bir yerde `event` okumak D2309'dur: payload'suz event'ler ve custom event'ler, `logic.when(c)`'nin değeri, key argument'ları, property değerleri ve declaration'lar.
2. Parametre alan bir payload alanı çağrılarak okunur: `event.position(local)`. Çağrısız okuma D2505'tir.
3. `event` bir handler çalışırken hiç değişmez. Ertelenmiş bir gövde onu değer olarak yakalar ([06-behavior](06-behavior.md)).

### 6.8 `var()`

1. `var(c.p)` c collection'ının path'i p olan entry'sini okur ([02-package](02-package.md) §8.4). Bilinmeyen bir collection ya da entry path D1104'tür. Language 1'de bir package sadece kendi collection'larını okur; `var()` package öneki almaz (D0102, [01-syntax](01-syntax.md) §6.10).
2. Tipi c'nin bildirdiği tiptir (§3.9).
3. Değer ifadenin owner'ının (§1) etkin mode'unda çözülür. Çözüm ve belgede saklanma [04-state-data-contract](04-state-data-contract.md)'tedir. Okuma reaktiftir.
4. **Alt değer.** `var(c.e, path)` aynı token çözümünden sonra literal datapath'i yürür: list'te sayısal indeks, record'da bildirilmiş text alanı, map'te text key. Boş path bütün değerdir. Her adım bildirilen tipte bulunmalı ve hedef erişilebilir her mode'da gerçekten var olmalıdır (D2506); gerçek bir `none` leaf, olmayan hedef değildir ve yalnız kendi optional tipiyle taşınır. Bir variables mode satırında aynı axis'in seçimi korunur, farklı axis'lerin erişilebilir seçimleri denetlenir. Named tipler açılır; raw record'un bildirilmeyen ekstra alanı okunamaz.
5. Alt değer de `var()` içeren bir sabittir (§5.9); `get(var(c.e, path), ...)` sabit çağrı yasağını aşamaz. Statik çözüm, bütün mode dalları ve iç alias değerlendirmeleri için mevcut sabit değerlendirme iş bütçesini paylaşır. Bütçe içinde hedefin varlığı doğrulanamıyorsa D2506 verilir; boş başarılı değer kümesi varsayılmaz. Collection provenance'ı korunur, `var(c)` tipinin bütün T anlamı değişmez.

### 6.9 Capability okumaları

`t.p1.p2…`, `t` bir thing değeri (`self`, `parent`, `@name`, `@{…}`, `.parent`, thing tipli bir değer) olduğunda bir capability okumasıdır.

1. **Path.** Capability path'i, bir schema entry'sini adlandıran en uzun segment dizisidir. Kalan segment'ler o değer üzerinde member erişimidir (§9). `.parent` ve `.$x` capability path'i değildir. Bir schema entry'sini adlandırmayan bir ilk segment D2102'dir.
2. **Değer.** Okuma *etkin değeri* döndürür: engine'in o thing için şu an kullandığı değer.
   - **Bir leaf için:** property önceliği ([03-things](03-things.md) §11), `structure.spread`, bind leaf state'i ve clamp'ten sonra çözülmüş değer. Satırı `runtime: effective` olan leaf'lerde (`existence.enabled`, `existence.visible`, `state.mode` gibi) ancestor'lardan miras alındıktan sonraki değer.
   - **Bir readout için:** güncel değeri.
   - **Bir mode group için:** seçilmiş symbol.
   - **Okuma tipi olan bir construct için:** o tip (`identity.name` `text`, `structure.children` `list<thing>`).
3. **Class hataları.** Group, alias, alternative, handler, declaration, function, request ve okuma tipi olmayan construct path'leri D2104'tür. Bir symbol entry'sini path olarak yazmak D2102'dir. Class'lar [schema/00-model](schema/00-model.md)'dedir.
4. **Parametreli readout'lar.** Parametre alan bir readout çağrılır: `self.geometry.space.bounds(viewport)`. Çağrısız okuma ve çağrılamayan bir şeyi çağırmak D2505'tir.
5. **Optional receiver.** `thing?` üzerinden okunan değer optional'dır.
6. **Global readout'lar** (`system.window.*`, `data.schema.*` gibi) herhangi bir thing üzerinden okunur ve her thing'de aynıdır.
7. Yazılmış (authored) değerler sadece belgeler üzerinden görünür (§15.9). Okumalar reaktiftir ([07-runtime](07-runtime.md)).

### 6.10 Detached thing'ler

1. Mount'tan çıkmış bir thing'e referans veren bir thing değeri **detached**'tir. Detached bir değer sadece kendine eşittir.
2. `@name`, `@name[k…]` ve `@{}` hiçbir zaman detached bir thing vermez; `none` verir.
3. `thing?` tipli bir cell'den (state, parameter, derived state) okunan detached bir thing `none` okunur. Sadece `state.local` optional olmayan `thing` taşıyamaz (§3.4). Optional olmayan `thing` tipli bir parameter ya da derived state detached değeri tutar; onun üzerinden okumalar madde 4'teki gibi R7011 ile başarısız olur.
4. Detached bir thing üzerinden bir capability okuması, bir `.parent` ya da bir space argument'ı R7011 ile başarısız olur. Hiç layout görmemiş bir thing'i space argument'ı olarak kullanmak da R7011'dir; sanallaştırmada cull edilmiş bir item bunun dışındadır ([schema/03-interaction-input](schema/03-interaction-input.md)). Layout readout'ları ise ilk layout'a kadar sıfır değerlerini verir ([07-runtime](07-runtime.md)).
5. Detached bir action hedefinin davranışı [06-behavior](06-behavior.md)'dadır.

### 6.11 Döngüler

1. Değeri kendisine bağlı olan bir property D2503'tür. Buna bir property'nin kendi leaf'ini `self` üzerinden okuması ve derived state'ler ile statik `@name` capability okumaları üzerinden kurulan döngüler dahildir.
2. Sadece runtime'da, `@{}` ya da `.parent` üzerinden oluşan bir döngü R7010'dur. Döngüdeki her property o yeniden hesaplama için schema default'unu alır.

## 7. Operatörler

Öncelik ve birleşme [01-syntax](01-syntax.md) §6.10'dadır. Bu bölümde N bir numeric türdür: `number`, `length`, `duration` ya da `angle`. Number genişlemesinden sonra (öbür operand bir length ya da angle ise number o türe dönüşür) `+ - < <= > >=`'nin iki operand'ı aynı türdedir. `/`'da sağdaki bir `number` genişlemez (N / `number`); soldaki bir `number`, sağ operand bir length ya da angle ise genişler ve bölüm aynı türün bölümüdür: `24 / self.content.text.size` bir `number`'dır.

### 7.1 Aritmetik

| İfade | Operand tipleri | Sonuç |
|---|---|---|
| `a + b`, `a - b` | N, N | N; length'ler bileşen bileşen |
| `a + b` | `time` + `duration`, `duration` + `time` | `time` |
| `a - b` | `time` − `duration` | `time` |
| `a - b` | `time` − `time` | `duration` |
| `a + b`, `a - b` | `desen::Flex`, `desen::Flex` | `desen::Flex` |
| `a + b` | `list<A>` + `list<B>` | `list<J(A, B)>` |
| `a * b` | `number`, `number` | `number` |
| `a * b` | `number` ile N (N ≠ number) ya da `number` ile `desen::Flex`, her iki sırada | N ya da `desen::Flex`; bir length'in iki bileşeni de ölçeklenir |
| `a / b` | N / `number` | N |
| `a / b` | N / N, aynı tür | `number` |
| `a / b` | `number` / `length` ya da `number` / `angle` | `number`; sol operand genişler |
| `-a` | N ya da `desen::Flex` | aynısı; bir length'in iki bileşeni de işaret değiştirir |

1. Başka her birleşim D2501'dir. Text'e `+` için fix-it interpolation'dır: text sadece `"…{$x}…"` ile birleşir.
2. Sıfıra bölme, sonlu olmayan bir sonuç ve aralık dışı bir `time` R7004'tür.
3. `length / length` runtime'da iki operand'ın da saf px ya da ikisinin de saf % olmasını ister; (0, 0) ikisi sayılır. Aksi R7004'tür.

### 7.2 Eşitlik: `==`, `!=`

1. **Örtüşme.** İki tip, birinin bir üyesi diğerinin bir üyesine atanabildiğinde örtüşür. Union'lar ve optional'lar üyelerine ayrılır; `none` bir üye sayılır; symbol union'lar member member ayrılır. `any` her tiple örtüşür.
2. **Kontroller:**
   - operand tipleri örtüşür. Örtüşmeyen tipler D2502'dir ("her zaman false"). Text ile symbol karşılaştırması D2502'dir ve fix-it'i vardır;
   - bir literal ya da symbol operand öbür tarafın olası bir değeridir; member olmayan bir symbol D2502'dir;
   - optional operand'lara izin verilir;
   - optional olmayan bir `x` üzerinde `x == none` ya da `x != none` D2308 uyarısıdır.
3. **Anlam:**
   - `none` sadece `none`'a eşittir;
   - number'lar IEEE eşitliğiyle karşılaştırılır; ne −0 ne NaN vardır;
   - length'ler bileşen bileşen karşılaştırılır. Checker number'ları zaten genişletmiştir, bu yüzden `1 == 1%` (1, 0) ile (0, 1)'i karşılaştırır ve false'tur;
   - duration, angle, `desen::Flex`, time, color (dört kanal) ve boolean değerle karşılaştırılır;
   - text NFC'de code point'lerle karşılaştırılır;
   - symbol'ler ve path'ler adlarıyla karşılaştırılır;
   - list'ler eleman eleman, sırayla;
   - map'ler aynı key'lere eşit değerlerle sahipse eşittir, sıradan bağımsız;
   - record'lar aynı alanlara eşit değerlerle sahipse eşittir. Bir record aynı key'lere ve değerlere sahip bir map'e eşittir;
   - `expr` değerleri yapısal karşılaştırılır;
   - asset'ler package ve stem ile karşılaştırılır;
   - `thing`, `handle`, `source` ve `file` kimlikle karşılaştırılır.

### 7.3 Sıralama: `<`, `<=`, `>`, `>=`

1. İki operand aynı türdedir: `number`, `length`, `duration`, `angle`, `time` ya da `text`. Aksi D2501'dir.
2. Operand'lar optional olamaz (D2301).
3. Text code point dizisiyle karşılaştırılır. Locale collation yoktur.
4. Length'ler runtime'da ikisi de saf px ya da ikisi de saf %'dir. Aksi R7004'tür.
5. Zincirleme D0101'dir.

### 7.4 Üyelik: `in`, `not in`

1. **`xs: list<T>`.** Bir eleman `a`'ya derin eşitse true'dur.
   - `a`'nın tipi T ile örtüşür (D2502).
   - `a` optional olabilir; `none`, `xs` `none` içeriyorsa `xs`'tedir.
   - `xs` bir list literal'i ise item'ları `a`'nın tipine karşı kontrol edilir: `$edge in [nw, nq]` `nq`'yu bildirir.
2. **`xs: map<T>`.** `a` `text` ya da `text?`'tir ve test key varlığıdır.
3. **Diğer sağ operand'lar.** Text bir `xs` D2501'dir, fix-it `contains(…)`'tır. Optional bir `xs` D2301'dir.
4. Karşılaştırmalar ve üyelik `boolean` verir.

### 7.5 `and`, `or`, `not`

1. Operand'lar `boolean`'dır, ya da boolean'a cast edilen `any` (§12).
2. Bir presence test (§8.4) `and`, `or` ya da `not`'un operand'ı olamaz (D2304); fix-it `!= none`'dır. `boolean?` ve başka her tip D2303'tür.
3. `and` ve `or` kısa devre yapar. Sonuç `boolean`'dır.

### 7.6 `??`

1. `a ?? b`'de `a` `T?` ya da `any`'dir.
2. `a` varsa sonuç `a`'dır, yoksa `b`'dir. Tipi J(T, b'nin tipi)'dir ve sadece `b` optional ise optional'dır.
3. `b`, T'ye karşı kontrol edilir.
4. Optional olmayan bir `a` D2308 uyarısıdır ve `b` hiç değerlendirilmez.
5. `a: any` için §12'ye bakılır.

### 7.7 `? :`

1. `c ? x : y`'de `c` bir test konumudur (§8.4).
2. Beklenen tip varken iki dal da ona karşı kontrol edilir; yokken tip dalların join'idir (§5.6).
3. Sadece seçilen dal değerlendirilir.

## 8. Optional'lar, testler ve narrowing

### 8.1 Optional erişim

`R?` tipli bir receiver üzerinde `.f`, `.$x`, bir readout çağrısı `(…)`, `[i]`, `[f: v]` ve `[tree f: v]`, receiver `none` ise `none` verir. Tipleri `U?`'dir, hiçbir zaman `U??` değil.

### 8.2 Optional olmayan değer isteyen yerler

T `any` değilken `T?` tipli bir ifade optional olmayan bir tip gereken yerde D2301'dir. Fix-it'leri "`??` ile varsayılan ver" ve "presence test ekle"dir. Bu yerler:
- aritmetiğin, sıralamanın ve unary `-`'in operand'ları;
- `in`'in sağ operand'ı;
- tipi optional olmayan bir function parametresi;
- required bir parameter'ın argument'ı ([03-things](03-things.md) §4.2);
- optional olmayan bir contract parametresi için `invoke` argument'ı;
- `emit` payload alanları;
- optional olmayan tipli record alanları ve list item'ları;
- tipi optional olmayan `set`, `add`, `toggle` ve `increment` hedefleri ve değerleri;
- index ifadeleri; `[f: v]` ve `[tree f: v]`'nin v'si değil (§9).

### 8.3 Esneklik

Sadece şu konumlar T tipinde bir yere `T?` kabul eder:
1. **Tipi optional olmayan bir property satırı:** leaf, shorthand ya da mode group. `none` değeri, satırın kapsadığı leaf'leri o değerlendirme için atanmamış bırakır ve her leaf bir sonraki kaynağına düşer ([03-things](03-things.md) §11.2).
2. **Default'u olan ya da optional bir parameter'ın argument'ı:** `none` parameter'ı atanmamış bırakır ([03-things](03-things.md) §4.2).
3. **Optional olmayan bir contract parametresi için bir `data.binding` argument'ı:** argument `none` iken source `empty` kalır ve istek göndermez ([04-state-data-contract](04-state-data-contract.md)).
4. **`list<T>?` ya da `map<T>?` tipli bir `structure.each` ya da action `each` source'u:** `none` hiçbir şey döndürmez.
5. **Bir space parametresine (`desen::SpaceRef`) verilen `thing?`:** `@{id}` gibi optional bir thing doğrudan verilebilir, örneğin `event.position(@{$id})`. `none` hiçbir space'i adlandırmaz; detached ya da hiç layout görmemiş bir thing gibi R7011'dir ([06-behavior](06-behavior.md) §4.2 madde 3).

### 8.4 Test konumları

1. **Test konumları:** bir `if` action'ının testi, `? :`'nin testi, guard match kollarının testleri ve `changes` almayan `logic.when(c)`'nin koşulu.
2. Bir test konumu şunları kabul eder:
   - bir `boolean`;
   - boolean'a cast edilen bir `any` (§12);
   - bir **presence test**: T `boolean` ve `any` olmayan `T?` tipli bir değer. Değer varsa true'dur.
3. `boolean?` ve başka her tip D2303'tür; fix-it'ler `?? false` ve `== true`'dur.
4. Bir presence test testin tamamıdır: `and`, `or` ya da `not`'un operand'ı olarak D2304'tür.
5. `logic.when(c, changes)`'in ilk argument'ı test değildir; her tipte olabilir. Watcher'ların ne zaman ateşlendiği [07-runtime](07-runtime.md)'dadır.

### 8.5 Narrowing

1. **Narrow edilebilen path.** `$name` ya da `event`, ve ardından record'lar, handle'lar ve source'lar üzerinden sıfır ya da daha fazla `.NAME` adımı. `$name` herhangi bir declaration, `let`, alias ya da data source olabilir.
2. **Olgular.** Her `c` koşulu için checker var olduğu bilinen iki path kümesi çıkarır: c true iken geçerli olan pos(c) ve c false iken geçerli olan neg(c).

   | Koşul | pos | neg |
   |---|---|---|
   | presence test `P`, `P != none`, `none != P` | {P} | {} |
   | `P == none`, `none == P` | {} | {P} |
   | `P == e` ya da `e == P`, e optional ve `any` değil | {P} | {} |
   | `P != e`, e optional değil | {} | {P} |
   | `P in e`, e'nin eleman tipi optional değil | {P} | {} |
   | `not a` | neg(a) | pos(a) |
   | `a and b`, b pos(a) altında kontrol edilir | pos(a) ∪ pos(b) | neg(a) ∩ neg(b) |
   | `a or b`, b neg(a) altında kontrol edilir | pos(a) ∩ pos(b) | neg(a) ∪ neg(b) |
   | başka her koşul | {} | {} |

   Var olan bir path'in her prefix'i de vardır. Olgu kümesindeki bir path'in optional tipi optional olmayan tipiyle değişir.
3. **Olguların geçerli olduğu yerler:**
   - **`c ? x : y`:** x'te pos(c), y'de neg(c).
   - **Guard match:** i. kol kendi testinin pos'unu ve önceki her testin neg'ini görür. `_` kolu hepsinin neg'ini görür.
   - **`if c then a else b` action'ı:** a'da pos(c), b'de neg(c). Bir handler değerinin başındaki guard `if`'i olgusunu bu yolla `then` item'ına verir.
   - **Narrow edilebilen P üzerinde `T?` tipli subject match'i:** `none`'a uyamayan bir pattern'in kolu P'yi var görür. Pattern'inin tamamı `none` olan bir koldan sonraki kollar P'yi var görür. Bir type-test kolu P'yi test edilen tipe daraltır (§10).
   - **Lambda'lar:** olgular kendi kapsamlarındaki lambda gövdelerine ulaşır.
4. **Action listelerinde geçersizleşme.**
   - Bir L lvalue'suna yazan bir item, sonraki item'lar için L hakkındaki ve L'yi uzatan her path hakkındaki olguları siler. L'nin kesin prefix'leri hakkındaki olgular kalır. Yazan action'lar `set`, `add`, `remove`, `toggle` ve `increment`'tır. `undo` ve `redo` history'lerindeki her state'e yazmış sayılır.
   - Bir action `each` gövdesi bir path'e herhangi bir yerde yazıyorsa o path'in olgusu bütün gövde için silinir.
   - `after`, `every`, `debounce` ve `throttle`'ın `do` item'ı olgusuz başlar.
   - `logic.when(c)` key'inin koşulu değerine olgu vermez; sadece değerin başındaki bir `if` verir.
5. **Hiç narrow edilmeyenler.** Capability okumaları (`self.x`, `@x.path`) ve thing üzerinden state okumaları (`@x.$s`). Fix-it `let $v = …` ile değeri almak ve `$v`'yi test etmektir.
6. **Aliasing.** Bir instance'ın iki `bind` argument'ı aynı lvalue ya da biri diğerinin prefix'i olamaz (D1103, [03-things](03-things.md) §4.3). Bu yüzden bir template içinde bir `bind` parameter'ına yazmak başkasının olgusunu bozmaz.

`User`, `types.dsn`'de `{ name: text, city: text? }` alanlı bir record olsun. `pages/profile.dsn`:

```
page profile

thing profile
  state.local: { $user: User? }
  structure.screen: true

  thing name
    content.text.value: $user != none ? "Hello {$user.name}" : "Hello"

  thing city
    content.text.value: $user.city ?? "Unknown"
```

- `name`'de `$user != none` then dalında `$user`'ı `User`'a daraltır, bu yüzden `$user.name` `text`'tir.
- `city`'de `$user.city` `text?`'tir (§8.1) ve `??` onu `text` yapar.

## 9. İndeksleme ve seçiciler

1. **Okumalar hiç başarısız olmaz.**

   | İfade | Operand'lar | Sonuç |
   |---|---|---|
   | `xs[i]` | `xs: list<T>`, `i: number` | `T?`: i negatifse, tamsayı değilse ya da count'a eşit veya büyükse `none` |
   | `m[k]` | `m: map<T>`, `k: text` | `T?`: key yoksa `none` |
   | `m.k` | `m: map<T>` | `m["k"]` ile aynı |
   | `xs[f: v]` | `xs: list<T>`, T f alanı olan bir record; v alanla karşılaştırılabilir, optional olabilir | `T?`: f'si v'ye derin eşit ilk eleman |
   | `x[tree f: v]` | `x` bir tree tipi: `children: list<N>` ya da `list<N>?` alanlı, N'si de aynı biçimde olan bir record; f, N'nin bir alanıdır (D2506); v alanla karşılaştırılabilir, optional olabilir | `N?`: x'in descendant'ları arasında, x hariç, pre-order'da f'si v'ye derin eşit ilk node |
   | `r.f` | bir record | alanın tipi |

2. **Hatalar:**
   - bir record'da bilinmeyen alan D2505'tir;
   - `.f` sadece record'larda, map'lerde, `source`, `handle` ve `file` değerlerinde, bunların optional'larında (§8.1) ve `any`'de geçerlidir; thing'lerde §6.9 geçerlidir. Başka her tipte ve bir union'da D2505'tir: bir union önce bir type-test `match`'iyle daraltılır (§10). Bir `expr`'nin alanları `get` ile okunur (§15.8);
   - bir record index'lenemez; alanı `.f` ile okunur (D2506);
   - text index'lenemez (D2506, fix-it `slice`);
   - yanlış index tipi, list'te text ya da map'te number gibi, D2506'dır;
   - element tipinde olmayan bir select alanı ve map üzerinde select D2506'dır;
   - tree olmayan bir değerde `[tree f: v]` D2704'tür;
   - `number?` ya da `text?` bir index D2301'dir.
3. **`any` üzerinde** `.f`, `[i]` ve `[k]` dinamiktir (§12).
4. **Lvalue'lar.** Bir lvalue `$x` ile başlar ve `.f`, `[i]`, `[f: v]`, `[tree f: v]` adımlarıyla ilerler ([01-syntax](01-syntax.md) §6.9). Optional bağlantılardan geçen bir lvalue statik olarak geçerlidir; yazılan değer son adımın bildirilmiş tipine uyar. Yazmanın runtime kuralları ve yazılabilirlik (D2706, R7002) [06-behavior](06-behavior.md)'dadır.

## 10. `match`

1. **Biçimler.**
   - subject: `match $size { sm: 28, md: 36, lg: 44 }`;
   - tuple: `match ($variant, $busy) { (primary, true): 0.5, _: 1 }`;
   - guard: `match { $count > 99: "99+", _: "{$count}" }`.
2. **Pattern'ler** ([01-syntax](01-syntax.md) §6.10):
   - literal'ler: number, length, duration, angle, color, text (`plain-text`), boolean ve `none`;
   - bir symbol ya da path;
   - bir dependency asset'i `a::w`;
   - bir type test: built-in bir tip adı, `desen::Name` ya da bir TYPENAME. Değer o tipe `any` cast'iyle (§12) hatasız dönüşebiliyorsa eşleşir. Generic built-in'ler (`list`, `map`, `handle`, `source`) her eleman tipine uyar;
   - `_`;
   - alternatifler `a | b`;
   - tuple'lar.
3. **Uyum.** Her pattern subject'in tipine uyar (D2307):
   - bir symbol subject'in union'ının member'ıdır; subject `symbol` ya da `any` ise her symbol uyar;
   - bir literal olası bir değerdir;
   - bir type test subject'in tipiyle örtüşür (§7.2);
   - bir tuple subject'in eleman sayısındadır.
4. **Karşılaştırma.** Literal pattern'ler `==` anlamıyla karşılaştırılır. Kollar yukarıdan aşağıya denenir; subject bir kez değerlendirilir.
5. **Kapsayıcılık** pattern-matrix (usefulness) algoritmasıyla kontrol edilir.
   - Her bileşeni şunlardan biri olan subject **sonludur**: bir symbol union ya da boolean veya bunların optional'ı; type test'lerin kapsayabildiği kind-disjoint bir union; bunların tuple'ı.
   - `symbol`, text, sayılar, list'ler, record'lar ve `any` **sonsuzdur**. Onları sadece `_` ya da bütün tipi kapsayan bir type test kapsar.
   - Bir **ifade `match`'i** kapsayıcıdır ya da son kolu `_`'dır (D2302). Bir **guard match'in** son kolu her zaman `_`'dır (D2302).
   - Hiçbir değerin ulaşamadığı bir kol D2306 uyarısıdır.
   - Action slot'undaki bir `match`'in kuralları (kolları action slot'udur; sonlu bir subject üzerinde `_`'sız ve kapsayıcı olmaması D2305 uyarısıdır) [06-behavior](06-behavior.md)'dadır.
6. **Tipleme.**
   - Kol değerleri §7.7'deki gibi beklenen tipe karşı kontrol edilir ya da join'lenir.
   - Bir kolda narrow edilebilen bir subject daraltılır: bir type test onu test edilen tipe daraltır ve bir `any` subject'i ona cast eder; `none`'ı dışlayan bir pattern onu optional olmayan tipe daraltır (§8.5).

`templates/pill.dsn`:

```
thing pill
  geometry.size.height: match $size { sm: 24, md: 32, lg: 40 }
  appearance.fill.color: match { not self.existence.enabled: #F5F5F5, $selected: #0D99FF, _: #FFFFFF }
  content.text.value: $label
  structure.template: true
  structure.parameters: { $label: text, $selected: boolean = false, $size: sm | md | lg = md }
```

İlk satır sonlu bir subject üzerinde kapsayıcıdır, bu yüzden `_` gerekmez. İkinci satır bir guard match'tir ve `_` ile biter.

## 11. Text interpolation

1. **İzin verilen tipler.** Bir text literal'inin içindeki `{e}`'de `e` şu tiplerden biri ya da optional'ıdır:
   - `text`, `number`, `path`, `color`;
   - `symbol`, her symbol union dahil;
   - runtime'da kontrol edilen `any` (R7006).

   Başka her tip D2504'tür. Fix-it'ler `format-number`, `format-time` ve boolean için `? :`'dir.
2. **Yazım.**

   | Değer | Yazılışı |
   |---|---|
   | text | olduğu gibi |
   | `none` | `""` |
   | number | Aynı binary64'e geri okunan en kısa ondalık. Konumsal yazılır, hiçbir zaman üslü değil; negatifler için `-`, ondalık ayırıcı olarak `.`. Hiçbir zaman yerelleştirilmez; bunun için `format-number` kullanılır. |
   | symbol | adı |
   | path | noktalı biçimi |
   | color | büyük harfle `#RRGGBB`, alpha 255'in altındaysa `#RRGGBBAA` |

3. **Sonuç** NFC'ye normalize edilir. Bir parça başarısız olursa text'in tamamı başarısız olur.
4. Interpolation içinde text literal'i yazılamaz ([01-syntax](01-syntax.md) §5.3); `none` zaten `""` yazılır.

## 12. `any`

1. **Değerler.** `any` `none` dahil her değeri tutar. `any?` `any`'dir. Bu yüzden `any` optional bir tiptir; optional'lığa bakan her kural onu `T?` gibi sayar:
   - default'u olmayan bir `$v: any` parameter'ı optional'dır: argument'sız ya da `none` argument'la `none` alır ve default alamaz (D3010, [03-things](03-things.md) §4.1);
   - default'u olmayan bir `any` `state.local` entry'si geçerlidir ve `none` ile başlar (D3104 değildir);
   - `any` tipli bir record alanı optional'dır (§3.3).
2. **Cast'ler.** Statik tipi `any` olan bir değer, beklenen bir T tipiyle karşılaştığı her yerde runtime'da cast edilir: atama sınırlarında (§3.8), function parametrelerinde, tipi öbür operand'ın belirlediği operatör operand'larında, koşullarda (boolean olarak) ve interpolation'da (§11).

   | Değer | Hedef | Sonuç |
   |---|---|---|
   | `none` | optional bir T ya da `any` | geçer |
   | bir number | `length` ya da `angle` | px length ya da derece |
   | T'nin required alanlarını taşıyan bir map ya da record | bir record tipi T | T'nin bir record'u, izdüşürülmüş (§3.8) |
   | bir symbol | bir symbol union | sadece member ise geçer |
   | bir text | bir symbol, color ya da time | hiç dönüştürülmez: başarısız olur |
   | bir list ya da map | `list<T>` ya da `map<T>` | elemanları özyinelemeli cast edilir |
   | bir symbol | bir asset tipi | çalışan package'ın o stem'li asset'i (§5.3) |
   | başka her değer | değerin kendi türünü içeren bir T | geçer |

   Başarısız bir cast R7006'dır.
3. **`a ?? b`, `a: any`.** `b` `any` değilse sonuç `b`'nin tipindedir ve `a`'nın var olan değeri ona cast edilir. Bu yüzden `$props["x"] ?? 0` bir number'dır. Hedef, checker'ın `b` için bulduğu tiptir; beklenen tip yoksa bu literal'in kendi tipidir. Örneğin beklenen tipi olmayan `$x ?? []`'in hedefi `list<never>`'dır ve dolu bir list R7006 verir.
4. **Dinamik erişim.** `any` üzerinde member erişimi ve index'leme dinamiktir. `.f`, `[i]` ve `[k]` `any` verir; member yoksa ya da adım uygulanamıyorsa değer `none`'dır.
5. **İki `any` operand.** İki operand'ı da `any` olan ve beklenen tipi olmayan bir operatör D2507'dir; fix-it bir tarafa `?? default` eklemektir.
6. **Eşitlik** ve `in` iki tarafta da `any` kabul eder. `in`'in `any` bir sağ operand'ı runtime'da list ya da map değilse R7006'dır. Type-test pattern'leri bir `any` subject'ini daraltır (§10).

## 13. Değerlendirme

### 13.1 Sıra

1. Operand'lar soldan sağa değerlendirilir.
2. `and`, `or`, `??`, `? :` ve `match` kısa devre yapar: sadece seçilen dal ya da kol değerlendirilir. Guard kolları yukarıdan aşağı denenir. Subject bir kez değerlendirilir.
3. Çağrı argument'ları çağrıdan önce soldan sağa değerlendirilir. Lambda'lar istisnadır: onları function çağırır (§14.4).
4. Sıra, determinizm, hangi hatanın bildirileceği ve step sayımı için bağlayıcıdır.
5. Tasarımlar function tanımlayamaz ve lambda'lar saklanamaz; kütüphanenin her function'ı sonlanır. Bu yüzden her ifade sonlanır.

### 13.2 Reaktif konumlar

1. **Reaktif konumlar:**
   - handler ve declaration key'leri dışındaki property değerleri, ve argument değerleri;
   - `logic.when` koşulu;
   - `state.derived` ifadeleri;
   - `structure.each` source'u ve `key`'i;
   - `data.binding` argument'ları.

   Reaktif bir konumdaki ifade, okuduğu değerler değişince yeniden değerlendirilir ([07-runtime](07-runtime.md)).
2. **Reaktif olmayan konumlar:** action slot'larındaki her şey (ertelenmiş gövdeler dahil), `state.local` default'ları (mount'ta bir kez), sample değerleri (her istek için, [04-state-data-contract](04-state-data-contract.md)).
3. `uid()` ve adımsız `now()` reaktif bir konumda D2508'dir (§14.5).

### 13.3 Başarısızlık

1. Bir işlem runtime'da başarısız olabilir: aritmetik (R7004), function domain'i (R7005), cast (R7006), boyut ve derinlik limitleri (R7007, R7008), kendi değerine bağlı değerlendirme (R7010), detached thing (R7011), bulunamayan bir `bind` lvalue'su (R7012).
2. Başarısız bir alt ifade, onu içeren ifadenin tamamını başarısız yapar. Kısa devre yüzünden değerlendirilmeyen bir kısım hiçbir şeyi başarısız yapmaz. Okumalar hiç başarısız olmaz (§9).
3. Bir hatanın her konumdaki etkisi (property'nin default'u, handler'ın geri alınması, watcher'ın ateşlenmemesi …) ve bildirilmesi [07-runtime](07-runtime.md)'dadır.

### 13.4 Step maliyeti

VM step'leri tam ve deterministik sayılır. Görev başına bütçe [07-runtime](07-runtime.md)'dadır.
1. Değerlendirilen her ifade node'u 1 step'tir.
2. `==`, `!=` ve `in` 1 step artı karşılaştırılan değer node'larının sayısı kadardır.
3. Bir function çağrısı 1 step artı boyut maliyeti artı lambda'larının step'leridir (§14.8).
4. Action'ların maliyeti [06-behavior](06-behavior.md)'dadır.

## 14. Function'lar

### 14.1 Adlar

1. Her function `logic.functions.<group>.<name>`'de `function` class'ından bir schema entry'sidir ve `since: "1.0"` taşır. Satırlar [schema/04-state-logic-data](schema/04-state-logic-data.md)'dadır; imzalar ve anlamlar bu bölümdedir.
2. Grup'lar tam olarak şunlardır: `math`, `geometry`, `text`, `collection`, `color`, `time`, `identity`, `data`, `document`.
3. Kısa adlar bütün gruplarda tektir. Bir çağrı kısa adı kullanır ve belge onu yazıldığı gibi saklar; checker onu tam path'e eşler. Bilinmeyen bir ad D2602'dir.
4. Action kelimeleri ve function adları major 1'de tek bir namespace'tir: hiçbir function bir action kelimesinin adını taşımaz ([01-syntax](01-syntax.md) §9).
5. Tasarımlar function tanımlayamaz.
6. `NAME (` sadece bir `data.binding` entry'sinin sağ tarafında ve `invoke`'tan sonra bir contract çağrısıdır; başka her yerde bir function çağrısıdır ([01-syntax](01-syntax.md) §6.9). Bu yüzden bir contract üyesi bir function ile aynı adı taşıyabilir.

### 14.2 Argument'lar ve overload'lar

1. Argument'lar konumsaldır. Adlı bir argument D0108'dir.
2. `p: T = v` biçimindeki optional parametreler sondadır ve yazılmayabilir. `…` variadic bir kuyruktur; listelenen parametreler en az sayıdır.
3. **Overload'lar** tablodaki sırayla denenir. Arity'si uyan ve argument'ları kontrolden geçen ilk overload seçilir. Her overload argument'larını kendi çağrısıymış gibi kontrol eder: parametresinde olmayan bir alan taşıyan record literal'i o overload'dan geçmez, `map<E>` parametresine verilen record literal'i ise bir map literal'idir (§5.5 madde 3). Seçim statiktir; runtime checker'ın seçtiği overload'u çalıştırır. Hiçbiri uymazsa D2601'dir ve imzaları listeler.
4. `lit` işaretli bir parametre literal bir symbol ister (D2603); o symbol overload'u seçer.
5. `T?` tipli bir parametre `none` kabul eder. `T` parametresine `T?` vermek D2301'dir. `any` argument'lar cast edilir (§12).

### 14.3 Tip değişkenleri

1. `T`, `U` ve `K`, lambda olmayan konumlardaki argument tiplerinin soldan sağa join'ine bağlanır. Lambda'lar sonra, parametreleri bağlı değişkenlerden tiplenerek kontrol edilir. Sadece bir lambda sonucunda geçen bir değişken o sonucun tipine bağlanır.
2. `N` bir numeric türdür (§7): bütün `N` argument'lar number genişlemesinden sonra aynı türdedir; hepsi number ise N `number`'dır.
3. `M` `number`, `duration` ya da `angle`'dır ve bütün `M` argument'lar aynı türdedir.
4. `Ord` `number`, `length`, `duration`, `angle`, `time` ya da `text`'tir.
5. `Key` bir `Ord`, `boolean` (önce false) ya da bir symbol tipidir (adla, code point sırasıyla). `Key?` da kabul edilir; `none` sona gelir.

### 14.4 Lambda'lar

1. Bir lambda `$x -> e` ya da `($x, $i) -> e` yazılır ve sadece `T -> U` tipli bir parametreye verilir.
   - İkinci parametre list function'larında elemanın 0'dan başlayan index'i, tree function'larında derinliktir (kökün çocukları 1).
   - Başka bir arity ya da function olmayan bir parametre için lambda D2604'tür.
   - Yerleşimi ve biçimi [01-syntax](01-syntax.md) §7.9'dadır (D0109).
2. Lambda parametreleri D1001'e uyar; `$item` ve `$index` olamaz (D1005). Editor'ün lambda parametrelerine verdiği adlar [08-document-editor](08-document-editor.md) §8.6'dadır. Gövde, yazıldığı yerde görünen her adı okur: `let`'ler, alias'lar, state'ler, parameter'lar, `event`, `self` ve `parent`. Kapsamındaki narrowing olgularını görür (§8.5).
3. Bir lambda saftır ve hiçbir şey yazamaz; gövdesi bir `expr`'dir.
4. Bir lambda her eleman için tam olarak bir kez, list sırasıyla, tree function'larında pre-order'la değerlendirilir. `sort`, `unique`, `group-by` ve `to-map` key'leri karşılaştırmadan önce her eleman için key'i bir kez hesaplar.

`pages/cart.dsn`, `Item` `price: number` alanlı bir record iken:

```
page cart

thing cart
  content.text.value: "{count($items)} items, {format-number(sum($items, $i -> $i.price), 2)}"
  state.local: { $items: list<Item> = [] }
  structure.screen: true
```

### 14.5 Saflık, `env` ve reaktif konumlar

1. Sonuçlar sadece argument'lara bağlıdır. İki istisna vardır:
   - *env* işaretli function'lar ayrıca formatlama locale'ini, time zone'u, platformu, owner'ın yazı yönünü ya da (`expand`) engine'in environment'ını ve iç içe canvas derinliğini ([08](08-document-editor.md) §9.1 madde 7) okur. Bunlar sürümlü ortam kaynaklarıdır; reaktif okuyucular okudukları alanlar değişince yeniden hesaplanır; `expand` çiziminin okuduğu alanlara bağlıdır ([08-document-editor](08-document-editor.md) §9.1 madde 3) ([07-runtime](07-runtime.md)). Satırlarda `env: true`'dur.
   - `now` ve `uid` enjekte edilen saati ve seed'i okur.
2. `uid()` ve adımsız `now()` reaktif bir konumda (§13.2) D2508'dir. Action slot'larında, `state.local` default'larında ve sample'larda kullanılabilirler. `now(step)` her yerde kullanılabilir.

### 14.6 Formatlama locale'i ve time zone

1. **Locale.** Formatlama locale'i her zaman ortamın locale'idir: owner'ın okuduğu `responsive.preference.locale` ([07-runtime](07-runtime.md) §14 madde 11). Mode'lar generic'tir: ayrılmış bir `locale` axis'i yoktur ve hiçbir mode formatlamayı etkilemez. Çeviri metinleri yine bir `text` collection'ının mode'larında tutulabilir ([02-package](02-package.md) §8.7). Yerelleştirme stratejisi sonra kararlaştırılır.
2. **Okuma.** Locale symbol'ü bir BCP 47 etiketi olarak okunur: `en-GB`.
3. **Veri fallback'i.** Engine'in locale verisi olmayan bir etiket, veri bulunana kadar son alt etiketini düşürür; en sonda `en`'e düşer. Bu sadece engine'in CLDR verisini arar; mode seçiminde BCP 47 prefix geri düşüşü yoktur ([04-state-data-contract](04-state-data-contract.md) §7.2).
4. **Veri.** Engine "modern" kapsamda CLDR verisi taşır: sayı sembolleri, gruplama, compact kalıpları, tarih ve saat kalıpları, gün ve ay adları, göreli zaman kalıpları. Engine 1.0'ın CLDR, tzdb, CommonMark ve GFM sürümleri [07-runtime](07-runtime.md) §14 madde 10'dadır.
5. **Time zone** ortamın IANA zone'udur (`responsive.preference.time-zone`). Engine tzdb taşır; bilinmeyen bir zone UTC sayılır.
6. Bu veri sürümleri engine sürümüne aittir; bir engine minor'ı onları `since` ile günceller ([07-runtime](07-runtime.md) §14 madde 10).

### 14.7 Text

Text function'ları NFC code point dizileri üzerinde çalışır. Index'ler grapheme sayar. Bir alt text eşleşmesi grapheme sınırlarında başlar ve biter.

### 14.8 Boyut maliyeti ve hatalar

1. **Boyut maliyeti** şunların toplamıdır:
   - her list argument'ının ve bir list sonucunun eleman sayısı;
   - tree function'larında her tree argument'ının node sayısı;
   - her text argument'ı ve bir text sonucu için ⌈code point ÷ 64⌉. `parse`, `highlight`, `format-json`, `parse-expr`, `format-expr`, `parse-value`, `parse-type`, `format-value`, `parse-key` ve `check-value` bunun yerine ⌈code point ÷ 16⌉ kullanır;
   - `sort` için ayrıca n·⌈log2(n + 1)⌉;
   - `parse-package`, `format-package`, `check`, `expand`, `examples`, `run-command` ve `run-commands` için ayrıca okunan ya da üretilen dosyaların toplam byte'ı ÷ 16'nın tavanı. Engine'in dosya başına içerik hash'iyle tuttuğu cache'ten gelen dosyalar sayılmaz; `run-command` bunun dışındadır (§15.9). `check`, `expand`, `examples`, `run-command` ve `run-commands` için byte'lar incelenen dosyaların canonical metnidir: `run-command`'da verilen belgeninki, belgeye dokunan kabul edilmiş bir komutta sonuç belgeninki de.
   - `merge-package` üç girdi, resolutions ve sonuç için aynı native `ValueWork` alan/koleksiyon/text sınırlarını kullanır. Native belge yazıcısı ve sonuç preflight'ı aynı borrowed alan projeksiyonunu okur; key/text doğrulaması geçici Rc kopyası kurmaz. Tek `ByteWork`, üç canonical kaynak geçişini, gerçek asset/vendor byte'larını, engine metadata karşılaştırması ve gerekiyorsa yeniden yazımını, native identity taramalarını ve üretilen adayın gerçek byte'larını kümülatif ⌈byte ÷ 16⌉ ile ücretler. Callback, UTF-8/binary parça hedefe kopyalanmadan ve bir sonraki gerçek koleksiyon eklenmeden önce denetlenir. Cache sıcaklığı mantıksal ücreti azaltmaz; genel list/text ücreti tekrar eklenmez. Mevcut text/list/map/nesting/VM sınırları yükselmez.
   - `value-builder` için mantıksal başlangıç/cevap günlüğünün native adım maliyeti ve her güncel native okuma/Finish öncesinde incelenen belgenin canonical byte'ı ÷ 16'nın tavanı; gerçek main/operand kaynak metninin byte'ı ÷ 16'nın tavanı. `document`, `state`, `request`, taslak ve sonuç doğrulamasında her text/symbol/path ve record key'inin code point'i ÷ 16'nın tavanı ile her gerçek list/map giriş sayısı eklenir. Bir expr için aynı native `node_fields` alan düzeni okunur: adlar, record key'leri, lambda parametreleri, declaration name/range/key ve değersiz entry'ler de dahildir; match kollarının alanları tek list'e düzleştirilmez. Nesting, gerçek native Value'nun mevcut nesting'idir; alan görünümü ek seviye sayılmaz. Mevcut VM `step` callback'i text/koleksiyon yürüyüşü sırasında ve native hazırlama/format/check/gezinme aşamalarından önce denetlenir; maliyet bütün iş bittikten sonra topluca kesilmez. Canonical printer gerçek UTF-8 parçalarını hedefe eklemeden denetler; cold belge hazırlığı checker'dan önce, yeni main/operand adayları kendi native hazırlamasından önce aynı producer ile ücretlenir. Escape, mode ve scope listeleri tam ara metin kurmadan akar. Native soru fingerprint'i aynı üretilmiş kaynakla artımlı hash alır. Paylaşılan immutable DAG dalı native kimliğiyle özetlenebilir, fakat her mantıksal kullanımın tam maliyeti yine kesilir; cache sınır veya bütçeyi gevşetmez. Doğrulanmış günlük maliyeti native cache'te tutulur ve kullanılmadan önce kesilir; miss'te aynı adımlar sırasında yeniden hesaplanır. Başarılı hit/miss/clear/eviction toplamları aynıdır; istemciden toplam maliyet alınmaz, taşma R7201'dir. Üretilen source/etiketler ve bütün gerçek native alan koleksiyonları mevcut text/list/map sınırlarını korur.
   - `token-import`, `token-export` ve `value-builder`'ın `capabilities` operasyonu aynı genel native `ValueWork` sahibini ve canlı VM `step` callback'ini kullanır. İkinci recursive değer walker'ı yoktur. Canonical native `node_fields` alanları, gerçek list/map girişleri, declaration metadata'sı ve metin sınırları aynı ziyaretçiden gelir. Strong-owner DAG özeti fiziksel yürüyüşü kısaltır; her mantıksal occurrence'ın tam ücreti yine kesilir. Codec'te bütün argument'lar projection ve native codec/format hazırlığı öncesinde doğrulanır; sonuç üretilince aynı ziyaretçiden geçer. Ayrıca belge canonical kaynak byte'ları ve import'ta gerçekten okunan bütün JSON/file byte'ları ÷ 16'nın tavanı sayılır; malformed UTF-8 de okunmuş byte'tır. Native projection/format/codec aşamalarından önce mevcut callback denetlenir. Metadata keşfi cursor'un cevap günlüğünü yürütmez. Generic list/text ücreti codec'te ikinci kez eklenmez; VM/text/koleksiyon/nesting bütçeleri değişmez. Gecikmiş toplu transport ücreti, paylaşılan dalı ücretsiz saymak veya istemciden maliyet almak yoktur.
   - `token-export` native eşleme adımlarını collection/entry/mode/group okuması sırasında denetler; gerçek borrowed Value/text işi normalize/Json tahsisinden önce aynı ValueWork'ten kesilir. Resolver'ın tam Format/context clone'u gerçek borrowed Json node, member ve text borcu ödenmeden yapılmaz. Shadow'un mevcut ConstantBudget denetimi korunur; aynı gerçek adımlar canlı callback'e de gider. Dotted path segmentleri, gerçek sibling taramaları ve key/node ekleme ya da metadata kaydırma işi işlemden önce ücretlenir. Üretilen Format/Resolver ağacı mevcut ortak JSON nesting sınırına ([07](07-runtime.md) §16) uyar; ek context container’ları da sayılır. Temsil edilemeyen derinlik D4612’dir; yeni limit veya bütçe yükseltmesi yoktur. Son Format/Resolver metni mevcut tek Json producer ve SourceWork üzerinden append öncesi denetlenir. Bunlar girdi/sonuç taşıma ücretlerine ek gerçek eşleme/kopya/kaynak işidir; bütçe yükselmez.
   - `token-import` File byte payload'ını iç kaynak dosyası olarak işler: gerçek byte'lar decode öncesi ücretlenir ve mevcut 16 MiB native dosya sınırı D6008 ile korunur ([02](02-package.md) §8.12). Decode edilen dosya sırf iç metin olduğu için runtime text sınırı almaz; verilen Value::Text ve codec'in ürettiği her runtime Value mevcut text/list/map sınırlarını korur. Capability yanıtındaki state aynı immutable journal sahibidir ve normal sonuç doğrulamasından geçer; discovery cache/cursor hazırlamaz veya değiştirmez.
2. **Hatalar.** Başarısız olan bir function aşağıda verilen R kodunu bildirir ve onu içeren ifade başarısız olur (§13.3).
3. Argument'larının hepsi sabit olan ve bu yüzden her çalışmada başarısız olacağı derleme anında bilinen bir çağrı D2605'tir: kötü bir kısayol metni, aralık dışı `decimals`, 16ms'nin altında bir `now` adımı gibi.

## 15. Kütüphane

Bu liste 1.0'ın kütüphanesinin tamamıdır. İmzalar §14'ün notasyonunu kullanır. *env* işaretli function'lar §14.5'e göre ortamı okur.

### 15.1 math

- `abs(x: N) → N`: mutlak değer. Bir length'te her bileşene uygulanır.
- `floor(x: N, step: N? = none) → N`: `step`'in x'e eşit ya da küçük en büyük katı.
  - Varsayılan adım number için 1, duration için 1ms, angle için 1deg'dir. Bir length'te her bileşen tam px'e ve tam %'ye yuvarlanır.
  - Bir length için verilen adım saf px ya da saf %'dir ve sadece o bileşeni yuvarlar.
  - 0'a eşit ya da küçük bir adım, ya da karışık bir length adımı R7005'tir.
- `ceil(x: N, step: N? = none) → N`: x'e eşit ya da büyük en küçük kat; `floor`'un kurallarıyla.
- `round(x: N, step: N? = none) → N`: en yakın kat, yarımlar sıfırdan uzağa; `floor`'un kurallarıyla.
- `min(a: N, b: N, …) → N` ve `min(xs: list<N>) → N?`: en küçük değer. Eşitlikte ilki kazanır. Boş list `none` verir. Karşılaştırılamayan length'ler R7004'tür.
- `max(a: N, b: N, …) → N` ve `max(xs: list<N>) → N?`: en büyük değer; `min`'in kurallarıyla.
- `clamp(x: N, low: N, high: N) → N`: `max(low, min(x, high))`. `low > high` ise sonuç `low`'dur.
- `mod(x: M, y: M) → M`: floored kalan `x − y·floor(x ÷ y)`, y'nin işaretini alır. `y = 0` R7004'tür.
- `sqrt(x: number) → number`: negatif x R7005'tir.
- `pow(x: number, y: number) → number`: `pow(0, 0)` 1'dir. Tamsayı olmayan y ile negatif x, ya da sonlu olmayan sonuç R7004'tür.
- `sin(a: angle) → number` ve `cos(a: angle) → number`: number argument derecedir. 90deg'in katlarında sonuçlar tamdır (0, 1 ya da −1).
- `atan2(y: number, x: number) → angle`: sonuç (−180deg, 180deg] aralığındadır. `atan2(0, 0)` 0deg'dir.

### 15.2 geometry

Bütün değerler px'tir. `inside`, `intersects`, `intersection` ve `union` girdi Rect'lerini önce normalize eder: negatif genişlik ya da yükseklik `x`'i ya da `y`'yi kaydırır ve işaret değiştirir.

- `point(x: number, y: number) → desen::Point`.
- `rect(x: number, y: number, width: number, height: number) → desen::Rect`: negatif bir genişlik `x`'i genişlik kadar kaydırır ve genişliğin işaretini değiştirir; yükseklik için de aynısı.
- `rect(a: desen::Point, b: desen::Point) → desen::Rect`: iki köşeyi kapsayan dikdörtgen.
- `intersects(a: desen::Rect?, b: desen::Rect?) → boolean`: kapalı dikdörtgenler bir noktayı paylaşıyorsa true; değen kenarlar sayılır. Biri `none` ise false.
- `inside(p: desen::Rect?, r: desen::Rect?) → boolean`: p kenarlar dahil tamamen r'nin içindedir. `none` için false.
- `inside(p: desen::Point?, r: desen::Rect?) → boolean`: p kenarlar dahil r'nin içindedir. `none` için false.
- `intersection(a: desen::Rect?, b: desen::Rect?) → desen::Rect?`: ortak dikdörtgen; sadece değiyorlarsa boyutu sıfırdır. Ayrıklarsa ya da biri `none` ise `none`.
- `union(a: desen::Rect, b: desen::Rect) → desen::Rect` ve `union(rs: list<desen::Rect>) → desen::Rect?`: hepsini içeren en küçük dikdörtgen. Boş list `none` verir.

Space dönüşümü bir function değil, `geometry.space.convert` readout'udur ([schema/01-geometry-layout](schema/01-geometry-layout.md)).

### 15.3 text

- `trim(t: text) → text`: baştaki ve sondaki Unicode White_Space code point'lerini siler.
- `lower(t: text) → text` ve `upper(t: text) → text`: locale'den bağımsız Unicode varsayılan tam case mapping.
- `starts-with(t: text, part: text) → boolean`, `ends-with(t: text, part: text) → boolean` ve `contains(t: text, part: text) → boolean`: eşleşmeler grapheme hizalıdır. Boş `part` true verir. List'ler için `in` kullanılır.
- `split(t: text, separator: text) → list<text>`:
  - boş ayırıcı text'i grapheme'lere böler ve `""` için `[]` verir;
  - değilse soldan, çakışmayan, grapheme hizalı her geçişte böler;
  - `split("", ",")` `[""]`'dir.
- `join(parts: list<text>, separator: text = "") → text`.
- `replace(t: text, part: text, with: text) → text`: soldan, çakışmayan, grapheme hizalı her geçişi değiştirir. Boş `part` `t`'yi değiştirmeden döndürür.
- `fill(t: text, values: map<any>) → text`: `name` bir NAME iken her `[name]`'i §11 madde 2'deki yazımla `values[name]` ile değiştirir.
  - §11'in yazamadığı türde bir değer R7006'dır.
  - `values`'ta olmayan bir ad yazıldığı gibi kalır.
  - `[[` bir `[` yazar.
- `format-number(x: number, decimals: number? = none, style: decimal | percent | compact = decimal) → text`, *env*:
  - `decimals` 0 ile 20 arasında bir tamsayıdır; değilse R7005. Verilirse tam o kadar kesir basamağı gösterilir. Verilmezse en çok 3 basamak, sondaki sıfırlar atılarak; `compact`'te en çok 1.
  - Yarımlar tam binary64 değerine göre sıfırdan uzağa yuvarlanır.
  - `decimal` locale'in rakamlarını, gruplama kalıbını, ondalık ayırıcısını ve eksi işaretini kullanır.
  - `percent` `x·100`'ü locale'in yüzde kalıbıyla yazar.
  - `compact` CLDR kısa ondalık biçimini kullanır: "1.2K". 1000'in altındaki değerler `decimal` yazılır.
  - −0 hiç olmadığı için sıfır her zaman "0" yazılır.
- `format-shortcut(shortcut: text) → text`, *env* (platform ve owner'ın yazı yönü):
  - **Girdi** `interaction.keyboard.shortcut`'ın chord biçimidir: `mod cmd ctrl alt shift` modifier'ları ve bir key adı, `+` ile birleşmiş. Key adları ve chord kuralları, `ArrowStart` ve `ArrowEnd` dahil, [06-behavior](06-behavior.md) §6.2'dedir. Geçersiz girdi R7005'tir.
  - **Apple platformları** (`responsive.platform.os` `macos` ya da `ios`): önce modifier'lar ⌃ ⌥ ⇧ ⌘ sırasıyla (`mod` ve `cmd` ikisi de ⌘), sonra key, ayırıcısız. Key'ler: Enter ↩, Escape ⎋, Tab ⇥, Space "Space", Backspace ⌫, Delete ⌦, ArrowLeft ←, ArrowUp ↑, ArrowRight →, ArrowDown ↓, Home ↖, End ↘, PageUp ⇞, PageDown ⇟.
  - **Diğer platformlar:** `Ctrl`, `Alt`, `Shift`, sonra `cmd` için Windows'ta `Win`, diğerlerinde `Super`; `+` ile birleşir. `mod` `Ctrl`'dür. Key'ler: `Enter Esc Tab Space Backspace Del Left Up Right Down Home End PgUp PgDn`.
  - **Her platformda:** F1–F12 yazıldığı gibi; `Insert` "Ins"; `Menu` "Menu"; `plus` "+"; tek bir karakter key'i Unicode simple uppercase mapping'iyle; `ArrowStart` ve `ArrowEnd` owner'ın etkin yönündeki ok olarak (`ltr`'de `ArrowStart` sol ok).
  - Tekrarlanan bir modifier bir kez yazılır.
- `format-json(v: any) → text`:
  - değerin runtime türü için contract JSON kodlamasını kullanır ([04-state-data-contract](04-state-data-contract.md));
  - çıktı kompakttır, boşluk içermez, key'ler ekleme sırasını korur;
  - text'te sadece `"`, `\` ve U+0000–U+001F escape edilir. Varsa `\n \r \t \b \f` kısa biçimleri, yoksa `\u00xx` kullanılır;
  - kodlanamayan bir değer R7006'dır.
- `parse(t: text, format: lit markdown) → list<desen::Block>`: §16.2.
- `parse(t: text, format: lit numeric) → number?`, *env*: trim'den sonra isteğe bağlı `+` ya da `-`, sonra ASCII rakamlar ya da locale'in varsayılan rakamları, en çok bir ondalık ayırıcı (`.` ya da locale'inki) ve en az bir rakam. Gruplama ve üs yoktur. Değer en yakın binary64'e, eşitlikte çifte yuvarlanır. Başka her şey `none` verir.
- `parse(t: text, format: lit email) → text?`: trim'lenmiş text WHATWG HTML "valid e-mail address" production'ına uyuyorsa onu, değilse `none` verir.
- `parse(t: text, format: lit url) → text?`: trim'lenmiş text base'siz bir WHATWG URL olarak parse edilir. Scheme `https`, `http`, `mailto` ya da `tel`'dir. Sonuç URL'nin serialization'ı ya da `none`'dır.
- `parse(t: text, format: lit hex-color) → color?`: trim'den sonra isteğe bağlı `#` ve herhangi bir harf büyüklüğünde 3, 4, 6 ya da 8 hex rakam. Başka her şey `none`.
- `parse(t: text, format: lit symbol-name) → symbol?`: trim'lenmiş text geçerli bir symbol ise (§2.1) onu, değilse `none`.
- `parse(t: text, format: lit json) → any`: RFC 8259 text'i, contract JSON eşlemesinin `any` satırıyla çözülür ([04-state-data-contract](04-state-data-contract.md)): `null` `none`, boolean, number, string `text`, array `list<any>`, object `map<any>`. Tekrarlanan key'ler, ±2^53'ün ötesinde bir tamsayı token'ı ve 256'dan derin iç içelik `none` verir.
- `highlight(t: text, language: text) → list<desen::Run>`: §16.3.

`parse`'ın format adları, `format-time`'ın style'ları ve kütüphanenin ürettiği her symbol, symbol member kuralına uyar ([01-syntax](01-syntax.md) §4.3): hiçbiri bir built-in tip adı ya da ayrılmış kelime değildir.

### 15.4 collection

- `count(xs: list<T>) → number`, `count(m: map<T>) → number`, `count(t: text) → number` (grapheme sayar) ve `count(xs: list<T>, f: T -> boolean) → number`.
- `first(xs: list<T>) → T?` ve `last(xs: list<T>) → T?`.
- `find(xs: list<T>, f: T -> boolean) → T?` ve `find-index(xs: list<T>, f: T -> boolean) → number?`: `f`'in tuttuğu ilk eleman ve index'i.
- `index-of(xs: list<T>, v: T) → number?`: derin eşitlikle; `index-of(t: text, part: text) → number?`: ilk grapheme hizalı geçişin grapheme index'i, boş `part` için 0.
- `filter(xs: list<T>, f: T -> boolean) → list<T>` ve `map(xs: list<T>, f: T -> U) → list<U>`.
- `all(xs: list<T>, f: T -> boolean) → boolean`: `[]` için true. `some(xs: list<T>, f: T -> boolean) → boolean`: `[]` için false.
- `sort(xs: list<T>, order: ascending | descending = ascending) → list<T> where T: Key` ve `sort(xs: list<T>, key: T -> K, order: ascending | descending = ascending) → list<T> where K: Key`.
  - Overload ikinci argument'ın lambda olup olmamasıyla seçilir.
  - Sıralama stabildir; `none` key'ler iki sırada da sona gider.
  - Karşılaştırılamayan length'ler R7004'tür.
- `reverse(xs: list<T>) → list<T>`.
- `slice(xs: list<T>, start: number, end: number? = none) → list<T>` ve `slice(t: text, start: number, end: number? = none) → text`:
  - negatif index'ler sondan sayar;
  - tamsayı olmayanlar sıfıra doğru kesilir, aralık dışındakiler sınırlanır;
  - `end ≤ start` boş sonuç verir.
- `concat(a: list<T>, b: list<T>, …) → list<T>` ve `flatten(xs: list<list<T>>) → list<T>` (bir seviye düzleştirir).
- `compact(xs: list<T?>) → list<T>`.
- `unique(xs: list<T>) → list<T>` ve `unique(xs: list<T>, key: T -> K) → list<T>`: her farklı değer ya da key için, derin eşitlikle, ilk elemanı tutar.
- `group-by(xs: list<T>, key: T -> K) → list<{ key: K, items: list<T> }>`: gruplar ilk elemanlarının sırasıyla gelir; item'lar sıralarını korur. K herhangi bir data tipidir ve derin eşitlikle karşılaştırılır.
- `sum(xs: list<N>) → N` ve `sum(xs: list<T>, f: T -> N) → N`: boş list N'nin zero value'sunu verir. `list<never>` ve N'yi hiçbir argument'ın bağlamadığı çağrı (örneğin `any` elemanlar) 0 verir.
- `keys(m: map<T>) → list<text>`, `values(m: map<T>) → list<T>` ve `entries(m: map<T>) → list<{ key: text, value: T }>`: hepsi ekleme sırasıyla.
- `to-map(xs: list<T>, key: T -> text) → map<T>` ve `to-map(xs: list<T>, key: T -> text, value: T -> U) → map<U>`: tekrarlanan bir key ilk konumunu korur ve son değeri alır.
- `range(end: number) → list<number>` ve `range(start: number, end: number, step: number = 1) → list<number>`:
  - elemanlar k = 0, 1, … için `start + k·step`'tir; step > 0 iken `end`'in altında, step < 0 iken `end`'in üstünde kaldıkça;
  - `start` yazılmazsa 0'dır;
  - `step = 0` R7005'tir.

### 15.5 color

- `mix(a: color, b: color, t: number) → color`:
  - `t` 0..1'e sınırlanır;
  - premultiplied sRGB kanalları doğrusal enterpole edilir, sonra un-premultiply edilir ve her kanal yuvarlanır (§2.1);
  - alpha'sı 0 olan sonuç `#00000000`'dır;
  - gradient'lerin ve transition'ların kullandığı enterpolasyon budur.
- `alpha(c: color, a: number) → color`: alpha `round(clamp(a, 0, 1)·255)` olur.
- `rgb(r: number, g: number, b: number, a: number = 1) → color`: kanallar yuvarlanır ve 0..255'e sınırlanır; `a` 0..1'e sınırlanır.
- `hsl(h: angle, s: number, l: number, a: number = 1) → color`: CSS Color 4 HSL'den sRGB'ye. `h` [0, 360)'a sarılır; `s`, `l` ve `a` 0..1'e sınırlanır.
- `rgb-parts(c: color) → { r: number, g: number, b: number, a: number }`: `r`, `g` ve `b` 0 ile 255 arasında tamsayılardır, `a` alpha ÷ 255'tir.
- `hsl-parts(c: color) → { h: angle, s: number, l: number, a: number }`: CSS Color 4 sRGB'den HSL'ye, `h` [0deg, 360deg) aralığında. Akromatik bir renk `h = 0deg` ve `s = 0` verir.
- `contrast(a: color, b: color) → number`: iki rengin RGB değerlerinin WCAG 2.2 kontrast oranı, 1 ile 21 arası. Alpha yok sayılır.

### 15.6 time

- `now() → time`: görevin enjekte edilen saati; bir görev içinde sabittir. Sadece reaktif olmayan konumlarda (D2508).
- `now(step: duration) → time`: `floor(saat ÷ step)·step`, Unix epoch'a hizalı. 16ms'nin altında bir adım R7005'tir.
  - Reaktif olmayan bir konumda saat görevin saatidir.
  - Reaktif bir konumda saat son saat tick'idir. Değer sadece aşağı yuvarlanmış değer değişince değişir; okuyucuların zamanlaması [07-runtime](07-runtime.md)'dadır.
- `time(iso: text) → time?`: RFC 3339 `date-time` (`Z` ya da bir offset; kesirler milisaniyeye kesilir) ya da UTC gece yarısı sayılan bir `full-date`. Geçersiz text `none` verir.
- `add-time(t: time, d: duration) → time`: `t + d` ile aynı. `diff(a: time, b: time) → duration`: `a - b` ile aynı.
- `time-parts(t: time, zone: local | utc = local) → desen::TimeParts`, zone `local` iken *env*:
  - takvim proleptic Gregorian'dır;
  - `month` 1–12, `day` 1–31, `hour` 0–23'tür;
  - `weekday` Pazartesi için 1, Pazar için 7'dir.
- `make-time(parts: { year: number, month: number, day: number, hour: number?, minute: number?, second: number?, millisecond: number? }, zone: local | utc = local) → time`, zone `local` iken *env*:
  - yazılmayan alanlar 0'dır;
  - aralık dışı alanlar taşar: 13. ay sonraki yılın Ocak'ı, 0. gün önceki ayın son günüdür, negatif değerler ödünç alır;
  - tamsayı olmayan bir alan R7005'tir;
  - DST boşluğundaki yerel bir zaman boşluktan önceki offset'i kullanır; belirsiz yerel zaman erken anı alır;
  - aralık dışı bir zaman R7004'tür.
- `relative-day(t: time, now: time) → text`, *env*: d, ortamın zone'unda `t` ile `now` arasındaki takvim günü farkıdır.

  | d | Sonuç |
  |---|---|
  | 0 | CLDR "today" |
  | −1 | CLDR "yesterday" |
  | 1 | CLDR "tomorrow" |
  | −6 ile −2 arası | bağımsız uzun gün adı |
  | başka her değer | `format-time(t, date)` |

- `format-time(t: time, style: date | short-date | time-of-day | date-time | weekday | weekday-short | month-year) → text`, *env*, ortamın zone'unda:

  | Style | CLDR biçimi |
  |---|---|
  | `date` | medium date |
  | `short-date` | short date |
  | `time-of-day` | short time |
  | `date-time` | medium date ve short time, CLDR kalıbıyla birleşmiş |
  | `weekday` | bağımsız uzun gün adı |
  | `weekday-short` | bağımsız kısaltılmış gün adı |
  | `month-year` | `yMMMM` skeleton'ı |

- `format-relative(t: time, now: time) → text`, *env*. Δ = t − now iken:

  | Δ'nın büyüklüğü | Birim |
  |---|---|
  | 45s'nin altı | CLDR "now" |
  | 45 dakikanın altı | dakika |
  | 22 saatin altı | saat |
  | 26 günün altı | gün |
  | 320 günün altı | ay, Δ ÷ 30.436875 gün olarak |
  | diğerleri | yıl, Δ ÷ 365.2425 gün olarak |

  Her sayı yarımları sıfırdan uzağa yuvarlar. Metni CLDR uzun göreli zaman kalıpları verir; geçmiş ya da gelecek Δ'nın işaretine göredir.

### 15.7 identity

- `uid() → text`: 16 küçük harfli hex rakam.
  - Değerler enjekte edilen 64-bit seed'in ardışık SplitMix64 çıktılarıdır, çekildikleri sırayla. Algoritma ve seed [07-runtime](07-runtime.md)'dadır.
  - Handle id'leri bu akıştan hiç çekmez ([06-behavior](06-behavior.md)).
  - Embedded bir package'ın kendi akışı vardır ([07-runtime](07-runtime.md)).
  - Sadece reaktif olmayan konumlarda (D2508).

### 15.8 data

- `get(v: any, p: datapath) → any`: `p`'deki değer; bir adım yoksa ya da uygulanamıyorsa `none`.
- `put(v: T, p: datapath, x: any) → T`: `p`'deki değeri değiştirilmiş `v`. `p = []` `v`'nin kendisini değiştirir.
  - **Adımlar.** `p`'nin her adımı şunu adlandırır: bir map'te bir key (text olarak; son adım yoksa onu oluşturur); bir record'da bir alan; bir list'te 0 ≤ i < count olan tamsayı bir index (son adımda i = count ekler); bir `expr`'de bir alan. Bir konumun record mu map mi olduğunu T'deki statik tipi söyler; runtime değeri ikisini ayırmaz. `merge` ve `delete-at` da böyledir.
  - **Hatalar.** Eksik bir ara adım ya da uygulanamayan bir adım R7002'dir. Sonuç T'ye geri cast edilir (§12); artık uymayan bir sonuç R7006'dır.
- `merge(v: T, p: datapath, fields: map<any>) → T`: `fields`'ı `p`'deki record'a ya da map'e sığ biçimde birleştirir. Her key, noktalı olsun olmasın, tek bir key'dir. Bilinmeyen bir record alanı ya da T'ye uymayan sonuç R7006, eksik bir `p` R7002'dir.
- `delete-at(v: T, p: datapath) → T`: `p`'deki list elemanını siler (sonrakiler kayar) ya da map key'ini siler. Optional bir record alanı `none` olur; required bir alan R7006'dır. Eksik hedef `v`'yi değiştirmez.
- **Tree function'ları.** Aşağıda R, `children: list<N>` ya da `list<N>?` alanı olan bir record tipidir; N'nin `children` alanı da `list<N>` ya da `list<N>?`'dir ve N R olabilir. `none` children boş sayılır. "Descendant" hiçbir zaman kökü kapsamaz. Uymayan tipler D2601'dir.
- `tree-find(root: R, f: N -> boolean) → N?`: pre-order'da `f`'in tuttuğu ilk descendant.
- `tree-path(root: R, f: N -> boolean) → datapath?`: kökten o descendant'a path, örneğin `["children", 2, "children", 0]`.
- `tree-flatten(root: R) → list<N>`: her descendant, pre-order'da.
- `tree-entries(root: R) → list<{ node: N, depth: number, path: datapath }>`: her descendant pre-order'da; kökün çocuklarında `depth` 1'dir.
- `tree-map(root: R, f: N -> N) → R`: pre-order'da her çocuk `c` `f(c)` ile değişir ve yürüyüş `f(c)`'nin çocuklarına devam eder. Kök korunur; sadece çocukları değişir.
- `tree-filter(root: R, f: N -> boolean) → R`: `f`'in false olduğu her descendant'ı subtree'siyle siler. Silinen bir subtree'nin içinde `f` hiç çağrılmaz.
- `tree-insert(root: R, node: N, parent: (N -> boolean)? = none, at: number? = none) → R`: `node`'u, pre-order'da `parent`'ın eşleştiği ilk descendant'ın, `parent` `none` ise kökün çocuklarına ekler. `at` verilirse 0 ≤ at ≤ count olan o index'e, verilmezse sona. Hiçbir şeyle eşleşmeyen `parent` ya da geçersiz `at` R7002'dir.

### 15.9 document

Bu function'lar package belgelerini ve tek değerleri işler. Editor, app ve agent onları kullanır ([08-document-editor](08-document-editor.md), [sürüm 1](../../apps/desen-app/docs/version-1.md)). Hiçbiri text'i kod olarak çalıştırmaz. Belge tipleri [08-document-editor](08-document-editor.md)'de, `desen::Diagnostic` [10-diagnostics](10-diagnostics.md)'tedir.

- `parse-package(files: map<text | file>) → { document: desen::Package, unparsed: list<text>, diagnostics: list<desen::Diagnostic> }`:
  - key'ler package'a göreli, `/` ayırıcılı path'lerdir; `packages/…` ve `embedded/…` dahil;
  - bir `.dsn` path'i için verilen bir `file` değeri UTF-8 olarak çözülür; asset'ler `file` değerleridir;
  - parse edilemeyen bir dosya hiç declaration katmaz, `unparsed`'ta listelenir ve D0 hataları bildirilir;
  - `package.dsn` yoksa ya da parse edilmezse `document`'ın `language` ve `manifest` alanları zero value'larını alır (§2.3); diğer dosyalar declaration'larını yine katar. `unparsed`, bir parse diagnostic'inin belgeye almadığı her dosyadır;
  - çalışan package kendi dosyalarını bu biçimde `self.data.package.files`'tan okur ([schema/04-state-logic-data](schema/04-state-logic-data.md)).
- `format-package(document: desen::Package) → { files: map<text | file>, lines: map<text> }`: belgenin normal biçimini yazar ([08-document-editor](08-document-editor.md)). `.dsn` dosyaları text, asset'ler `file` verisi olarak çıkar; vendor edilmiş klasörler byte byte yazılır. `lines` node identity'sinden `file:line`'a eşlemedir. Normal biçimi olmayan bir node taşıyan belge için boş `files` ve `lines` döndürür; o node'u `check` D6204 olarak bildirir ([08-document-editor](08-document-editor.md) §5.2).
- `check(document: desen::Package, bindings: text? = none) → { diagnostics: list<desen::Diagnostic>, engine: text }`: publish'in bütün kontrolleri ve hesaplanan required engine ([09-engine-publish-security](09-engine-publish-security.md)). `bindings` bir `bindings.json`'ın metnidir; verilirse deploy check'in diagnostic'leri de eklenir ([04-state-data-contract](04-state-data-contract.md)), `none` ise D45 kontrolleri atlanır.
- `expand(document: desen::Package, root: text, scope: desen::Scope) → list<desen::CanvasNode>`, *env* (çağıran engine'in environment'ı): canonical `pages/<page>.dsn#<thing>` veya `templates/<name>.dsn#<name>` identity'siyle bir bağımsız thing'i hiç handler çalıştırmadan açar. Sıradan thing, screen ve template kabul edilir; page bir thing değildir. Sonuç o üst düzey thing'in açılan root'larının listesidir: sıradan bir `structure.each` sıfır ya da daha çok root verebilir; screen/template genellikle tek root verir. Anlamı [08-document-editor](08-document-editor.md)'dedir. `scope.example` root'un hangi örneğini açtığını seçer ([08-document-editor](08-document-editor.md) §9.1 madde 1).
- `examples(document: desen::Package, root: text) → list<symbol?>`: root'un örneklerinin adları, yazıldığı sırayla ([03-things](03-things.md) §6). Record biçimindeki, örneği olmayan, boş list'li ya da satırı check hatası taşıyan ([08-document-editor](08-document-editor.md) §11.1) bir root için `[none]`'dır: tek, adsız örneği. Var olmayan ya da üst düzey thing olmayan bir root R7005'tir. Canvas her elemanı `scope.example` olarak `expand`'e verir ([08-document-editor](08-document-editor.md) §9.5).
- `run-command(document: desen::Package, command: desen::Command, selection: text? = none, page: text? = none) → { document: desen::Package, page: text?, selection: text?, refusal: text?, diagnostics: list<desen::Diagnostic> }`: bir editor komutunu belgeye uygular ([08-document-editor](08-document-editor.md) §8.3–§8.4). Desen'le yazılmış bir editor, bir projeyi açmak ve yeni proje başlatmak dışında belgeyi sadece `run-command` veya atomik `run-commands` ile değiştirir ([08-document-editor](08-document-editor.md) §8.1 madde 1, §8.11). Saftır.
  - `selection` seçili belge thing'inin identity'sidir; seçim bir canvas node'uysa onun `source`'udur. `page` açık çalışma alanının dosyasıdır: `pages/home.dsn` veya `templates/button.dsn`. Template çalışma alanı bir Page belgesi değildir. Belgede olmayan bir thing'i adlandıran `selection` `none` sayılır; `none` olan ya da belgede olmayan bir page'i adlandıran `page` açılış page'idir ([08-document-editor](08-document-editor.md) §8.2 madde 2).
  - **Kabul edilen komut.** `document` komuttan sonraki belgedir ve normal formdadır ([08-document-editor](08-document-editor.md) §5.4 madde 2); belgeye dokunmayan `open` ve `select` verilen belgeyi döndürür. `page` komuttan sonra açık olan page'dir: `open` hedefini, `create` yeni page'i açar; açık page'i yeniden adlandıran bir `rename` yeni dosyasını verir; açık page silindiyse açılış page’inin gerçek dosya yoludur; yalnız hiç page veya template yoksa `none` olur ([08-document-editor](08-document-editor.md) §8.2 madde 2). `selection` komutun bıraktığı seçimdir: `add` yeni thing'i, `select` hedefini seçer, `open`, `create` ve açık page'i silen bir `delete` seçimi kaldırır, diğerleri seçimi [08-document-editor](08-document-editor.md) §8.2 madde 5'teki gibi izler. `refusal` `none`'dır, `diagnostics` boştur.
  - `create`'te ve `rename`'de `name` `none` ise ad engine'in adıdır ([08-document-editor](08-document-editor.md) §8.7 madde 2).
  - **Reddedilen komut** hiçbir şeyi değiştirmez: `document`, `page` ve `selection` verilenlerdir. `refusal` nedenini söyler, `diagnostics` komutun yazdığı node'lardaki yeni hatalardır ([08-document-editor](08-document-editor.md) §8.4 madde 1).
  - Engine'in gerçeklemediği bir komut ya da hedef türü de reddedilir; `refusal` bunu söyler.
  - Belgeye uymayan bir `document` ya da `desen::Command`'a uymayan bir `command` R7006, normal biçimi olmayan bir node taşıyan belge R7005'tir.
  - `run-command`'ın maliyetindeki byte'lar kontrol ettiği canonical metnindir (§14.8); engine'in önbellekleri bunu değiştirmez.
- `run-commands(document: desen::Package, commands: list<desen::Command>, selection: text? = none, page: text? = none) → { document: desen::Package, draft: desen::Package?, page: text?, selection: text?, refusal: text?, diagnostics: list<desen::Diagnostic> }`: ordinary editor komutlarını sırayla tek atomik transaction olarak uygular. Ara adaylar için checker çalışmaz; son aday §8.4'teki aynı yerel geçerlilik kuralıyla bir kez kontrol edilir. Birbirine başvuran declaration'lar böyle birlikte kurulabilir. Kabul edilirse `document` son adaydır, `draft` ve `refusal` `none`'dır. Checker reddederse `document`, `page` ve `selection` değişmez; `draft` reddedilen son aday, `diagnostics` yeni yerel hatalardır. Yapısal komut reddinde `draft` `none` kalır. Taslak yalnız arayüzde düzenleme içindir; kabul edilen belge yerine geçirilmez. Boş liste belgeyi değiştirmez. Maliyet verilen belge ve kontrol edilen son adayın canonical byte toplamıdır (§14.8); hiçbir devam araması yapmaz.
- `escape-identity(part: text) → text`: bir identity parçasını, yani bir key metnini, bir entry adını ya da bir copy key'inin metnini, [08-document-editor](08-document-editor.md) §6.1 madde 3'ün kaçışıyla yazar. Bir satırın identity'si `"{thing}@{escape-identity(key)}"`'dir; `run-command` hedefleri böyle okur.
- `merge-package(base: desen::Package, ours: desen::Package, theirs: desen::Package, resolutions: map<ours | theirs>) → { document: desen::Package?, conflicts: list<{ identity: text, reason: content | delete-modify | add-add | order | unparsed | whole-file }>, diagnostics: list<desen::Diagnostic> }`: [08 §7](08-document-editor.md#7-merge) kurallarıyla üç yönlü identity birleştirmesidir. `resolutions` bu üç belgenin gerçek çakışma identity'lerini `ours` veya `theirs` symbol'üne eşler; bilinmeyen identity veya seçim R7006'dır. Çözülmemiş çakışma ya da parse edilmeyen seçili kaynakta `document` `none` kalır; geçici taraf kabul edilmiş belge gibi dönmez. Parse edilen taslak ordinary checker tanıları taşıyabilir; doğrulanmış Save ayrıca çalışabilir son belge ister. Fonksiyon saftır: disk, hesap veya history yazmaz. Canlı editor revision'ı koruyup çözülen belgeyi ordinary state'ine bir kez atar; [11.3](08-document-editor.md#113-diskte-değişen-dosyalar) tek Undo adımını mevcut document history verir. Maliyet §14.8'dedir.
- `token-import(document: desen::Package, files: map<text | file>, tokens: text? = none, resolver: text? = none) → { commands: list<desen::Command>, collections: list<{ name: text, created: boolean, added: number, changed: number }>, diagnostics: list<desen::Diagnostic> }`: verilen UTF-8 Format veya Resolver dosyalarını genel native DTCG codec'iyle sıradan atomik komut taslağına çevirir; belgeyi değiştirmez. `tokens` ve `resolver`'dan tam biri verilmelidir (R7005). Dosya yolları relative'dir; boş adım, `.`/`..`, NUL veya ters bölü içermez. Resolver yalnız bu map'teki dosyaları okur; dosya/ağ I/O'su yapmaz. Eksik/bozuk dosya ve temsil edilemeyen DTCG yapısı codec'in konumlu D460x tanılarını ve boş `commands`'ı verir; kabul edilen taslakta uyarılar korunur. Uygulama aynı belgeye `run-commands` ile yapılır. Yanlış runtime türü R7006, normal biçimi olmayan belge R7005'tir.
- `token-export(document: desen::Package, collections: list<text>? = none) → { tokens: text?, resolver: text?, collections: list<text>, diagnostics: list<desen::Diagnostic> }`: genel native codec ile deterministik Format metni ve gerekiyorsa kendi token ağaçlarını içeren Resolver metni verir. `none` bütün desteklenen collection'ları seçer; açık boş liste hiçbirini seçmez. Bilinmeyen veya açıkça seçilip temsil edilemeyen collection D4612'dir; tümünü dışa aktarırken codec'in D4613 uyarıları korunur. Tanı nedeniyle başarısızlıkta iki metin `none` ve collection listesi boştur. Dosya kaydetmek çağıran tasarımın genel `file.save` eylemidir.
- `value-builder(document: desen::Package, state: any, request: any) → { state: any, target: text?, type: boolean?, draft: any, source: text?, question: any, navigation: any, question-id: text?, command: any, refusal: text?, capabilities: any }`: ortak native değer kurucusunu saf bir adım yürütür. `{ op: capabilities }` gerçek native operation kataloğunu `capabilities: { function, state_owner, finish, operations }` alanında verir; cursor hazırlamaz, kapatmaz veya değiştirmez ve verilen state’i aynen döndürür. Diğer sonuçlarda `capabilities` `none`’dır. İlk request `{ op: start, target: "…", part: none }`, state `none`'dır. Sonraki request aynı `state` ve gerçek `document` ile gönderilir; adım öncesindeki `question-id` zorunludur. `answer` offered `choice` ve literal girişte `text`; `references` salt okumadır; `use-reference`, `reference-operation`, `reference-back` ve `reference-cancel` genel referans gezginini kullanır. `finish`, yalnız bütün parçalar doldurulunca ordinary `command` verir; belgeyi değiştiren yine `run-command`/`run-commands`'tır. `close` geçici kurucuyu bırakır. State ikinci bir AST değil, gerçek immutable belge sahibiyle bağlı cevap günlüğüdür. Değişen belge veya soru reddedilir; ret eski state'i korur. Native önbellek aynı Editor/ValueBuilder/reference frame'lerini tutar; önbellek kaçırılırsa yalnız bu günlük native seçimlerle tekrar yürütülür. Maliyet §14.8'deki doğrulanmış native günlük ve değer geçişlerinden gelir. Mevcut VM bütçesi yürüyüş sırasında ve native aşamalardan önce denetlenir; caller dönen bilgi toplamını yeniden kesmez. Cache aynı mantıksal ücreti korur. Canlı istek ve yeniden yürütülen adım aynı alan doğrulamasını ve genel native deep-value denetimini kullanır; bütün text/list/map/nesting sabitleri değişmez.
- `value-controls(document: desen::Package, target: text) → { choices: list<text>, inputs: list<text> }`: bir Thing'in property veya instance argument satırının giriş bilgisini verir. `target`, [08-document-editor](08-document-editor.md) §6.1'deki satır identity'sidir; satır henüz yazılmamış olabilir, Thing belgede olmalıdır. `choices`, schema `options` alanındaki tek seçimle yazılabilen sabit, boolean, symbol ve türü uyan token adaylarının `format-value(key, value, true)` ile yazılmış metinleridir; instance argument'ları kendi parameter türünden gelir. `inputs`, kabul edilen serbest literal türleridir (`text`, `number`, `length`, `duration`, `angle`, `color`, `fraction`, `symbol`, `path`). Property satırının serbest girişleri kendi schema facet’ine ve [08](08-document-editor.md) §8.6’nın geçici scalar kuralına uyar; genel symbol/path girişleri instance argument’ının formal type’ından gelir, `symbols p`/`slots` kataloglarını genişletmez. Strict bir collection'ın kapsadığı satırda ve `var(c)` bir parametrenin argument'ında `inputs` boştur ve `choices`'ın token'ları yalnız izinli collection'lardandır (§3.9). Tek seçimle kurulamayan action, declaration ve bileşik değerler seçenek üretmez; mevcut metin girdisi kullanılabilir. Bu salt bir tür/aday okumasıdır: belgeyi değiştirmez, eksik değer yazmaz ve seçeneklerin bütün belgeye karşı geçerliliğini aramaz. Asıl yazma ve yerindeki kontrol `run-command` ile yapılır. Biçimsiz identity veya belgede olmayan Thing R7005; `desen::Package`'a uymayan belge R7006, normal biçimi olmayan belge R7005'tir.
- `parse-expr(source: text) → { value: any, diagnostics: list<desen::Diagnostic> }`: tek bir `expr`'yi ([01-syntax](01-syntax.md) §6.10) belge biçimine çevirir. Parse edilemeyen text'te `value` `none`'dır.
- `format-expr(value: any) → text`: bir plain değeri ya da bir ifade node'unu canonical tek satırlık metne çevirir; satır kırma uygulanmaz ([08-document-editor](08-document-editor.md) §4.5). Text biçimi olmayan bir değer (thing, handle, source, file, time, image verisi) ya da ifade dışı bir node R7005'tir.
- `expr(op: text, fields: map<any>) → expr`: tek bir node kurar. Bilinmeyen bir `op` ya da op'un satırına uymayan alanlar R7005'tir. Op tablosu [08-document-editor](08-document-editor.md)'dedir.
- `parse-type(source: text) → { value: any, diagnostics: list<desen::Diagnostic> }`: tek bir declaration type ifadesini okur; contract alanı, parametresi ve result ile aynı grammar kullanılır ([01-syntax](01-syntax.md) §6.11). Değer bir type node'udur; bilinmeyen type adının belge içinde çözülmesi `run-command`/`check` sırasında denetlenir. Parse hatasında `value` `none` olur.
- `parse-value(key: text, source: text) → { value: any, diagnostics: list<desen::Diagnostic> }`: bir üye değerini o key'li bir satırın değeri gibi okur ([01-syntax](01-syntax.md) §7.4, §7.5, §7.17). Tek segmentli bir key bir argument değeri okur.
- `format-value(key: text, value: any, inline: boolean) → text`: bir üye değerini o key'in değeri olarak canonical biçimde yazar. `inline: false` iken değer, satır genişliğine bakılmadan yapısına göre kırılır ([08-document-editor](08-document-editor.md) §4.5). `inline: true` satır kırmayı kapatır ve tek satırlık metni verir: panel input'ları bunu gösterir ve kabul eder ([08-document-editor](08-document-editor.md)).
- `parse-key(source: text) → { key: text, diagnostics: list<desen::Diagnostic> }`: bir key'i okur ve canonical key metnini döndürür ([01-syntax](01-syntax.md) §7.13). Key'i `data.schema`'ya karşı kontrol etmez.
- `check-value(key: text, source: text) → { value: any, diagnostics: list<desen::Diagnostic> }`: `parse-value` gibi okur, sonra değeri tek başına, bir package olmadan kontrol eder. Desen App'in paneli bir değeri bununla property'nin ya da argument'ın tipine göre kontrol eder ([sürüm 1](../../apps/desen-app/docs/version-1.md)).
  - Key'in biçimini ve class'ını `check` gibi kontrol eder: D2102, D2104, D2101, D2701.
  - Tek segmentli bir key bir argument'tır: değer bir argument değeri olarak okunur ve türü kontrol edilir; argument'ın type'ı bir package olmadan bilinmediği için type'ı `any` sayılır ve key için D2102 verilmez. Type'ı `check`, editor'de `run-command` kontrol eder.
  - Değerin türünü (ifade, action değeri, declaration değeri) ve tipini key'in tipine karşı `check` gibi kontrol eder: literal'ler, symbol member'ları, operatörler, function çağrıları, `self` üzerinden capability okumaları ve atanabilirlik.
  - Adları ve package'tan gelen adayları çözmez:
    - değerin kendisinin bağlamadığı her `$x`, `@name`, `@{…}`, `.$x`, `event` ve `var()` okumasının tipi bilinmez;
    - `emit`'teki ve `events.on`, `events.capture`, `events.listen` key'lerindeki custom event adları çözülmez; `emit N r`'nin payload'ı bir declaration'a karşı kontrol edilmez;
    - adayı package'tan gelen bare bir ad (K(E) boş değilken bir asset, `navigate` ve `open`'ın hedefinde bir screen, `structure.instance`'ta bir template; §5.3) E'nin bir symbol member'ı değilse o türden bir aday sayılır; `alias::` adları çözülmez; `navigate` ve `open`'ın record'u screen'in parameter'larına karşı kontrol edilmez;
    - `desen::` dışındaki TYPENAME'lerin tipi bilinmez;
    - `invoke`'taki ve `data.binding`'deki contract üyesi çağrılarının sonucunun tipi bilinmez ve argument'ları üyeye karşı kontrol edilmez.

    Adları çözmediği için D10xx, D11xx, D16xx ve D40xx kodlarını ve bilinmeyen type adı için D2405'i bildirmez. D10xx'ler tek değerde görülebilen ad kuralları için de (D1001, D1005) bildirilmez.

    Bilinmeyen bir tip, [10](10-diagnostics.md) §2.5 madde 4'teki çözülemeyen bir node'unki gibidir: her tipe uyar. Ona bağlı bir sonucun tipi de bilinmez: bir member'ı ya da index'i, onu içeren bir dal, sol tarafı bilinmeyen bir `??`, bir operand'ı bilinmeyen bir aritmetik operatör (`+`, `-`, `*`, `/`, tek operand'lı `-`), formunu ya da tip değişkenini bilinmeyen bir argument'ın belirlediği bir function çağrısı. §12 ve §14.3'ün `any`'den sonuç tipi çıkaran kuralları (§12 madde 2'de tipi öbür operand'ın belirlemesi, madde 3, tip değişkenlerinin bağlanması) ona uygulanmaz. `check-value` bilinmeyen bir tipten doğan hiçbir diagnostic'i, D2507 dahil, bildirmez. Adların tipi ne olursa olsun geçerli olan hataları bildirir: örneğin parse hataları, key'in biçimi ve class'ı, key'in tipine uymayan bir literal ya da sabit, bilinmeyen bir symbol member'ı ve bir adın yanında ondan bağımsız bir tip hatası (`trim($a) + 1`, `$a + true`). Ad ve kapsam kontrolleri ve adlara bağlı tip kontrolleri `check`'in işidir; editor'de satırı yerinde `run-command` kontrol eder ([08-document-editor](08-document-editor.md) §8.4 madde 1).
  - Parse hatası varsa `value` `none`'dır; sadece check hataları varsa `value` okunan değerdir.

`parse-expr`, `parse-value`, `parse-type`, `parse-key` ve `check-value`'nun diagnostic'lerinde konum `source` içindedir ve `file` alanı `""`'dir. `check-value`'da key'le ilgili bir diagnostic'in (D2101, D2102, D2104, D2701) konumu yoktur, çünkü key `source`'un parçası değildir.

## 16. Yapılandırılmış text

### 16.1 `desen::Block`

```
{ type: paragraph | heading | item-list | code | quote | rule | table, text: text, runs: list<desen::Run>, level: number?, ordered: boolean?, start: number?, items: list<{ blocks: list<desen::Block> }>?, blocks: list<desen::Block>?, language: text?, rows: list<list<{ text: text, runs: list<desen::Run> }>>?, alignments: list<(start | center | end)?>? }
```

| `type` | Dolu alanlar (diğer optional alanlar `none`; listelenmedikçe `text` `""`, `runs` `[]`) |
|---|---|
| `paragraph` | `text`, `runs` |
| `heading` | `text`, `runs`, `level` (1–6) |
| `item-list` | `ordered`, `start` (sadece sıralı list'lerde), `items` |
| `code` | `text` (son satır sonu olmadan içerik), `language` (info string'in ilk kelimesi ya da `none`) |
| `quote` | `blocks` |
| `rule` | hiçbiri |
| `table` | `rows` (`rows[0]` başlıktır; her satır başlığın hücre sayısına doldurulur ya da kesilir), `alignments` (delimiter satırından: `:--` start, `:-:` center, `--:` end, diğerleri `none`) |

### 16.2 `parse(t, markdown)`

1. **Lehçe.** CommonMark ile GFM'in üç uzantısı: tablolar, strikethrough (`~` ya da `~~`) ve genişletilmiş autolink'ler. Engine 1.0'ın CLDR, tzdb, CommonMark ve GFM sürümleri [07-runtime](07-runtime.md) §14 madde 10'dadır.
   - Task list item'ları desteklenmez; `[ ]` text olarak kalır.
   - Dipnotlar desteklenmez.
   - Blok ham HTML, son satır sonu olmadan literal bir `paragraph` olur; iç satır sonları `"\n"`, `runs` `[]`'dır. Satır içi ham HTML literal text olarak kalır.
   - Link reference tanımları uygulanır ve entity'ler çözülür.
   - Bir image `![alt](url)`, `url`'e bir `link` run'ı taşıyan alt text'i olur. Alt text'in kendi satır içi run'ları korunur.
2. **Text.** Satır içi içeriği ayrıştırılan paragrafın, başlığın ya da hücrenin `text`'i işaretlemesi silinmiş içeriktir. Yumuşak satır sonu `" "`, sert satır sonu `"\n"` olur.
3. **Run'lar.**
   - Türler `bold` (strong), `italic` (emphasis), `code` (code span), `strikethrough` ve `link`'tir.
   - Bir link run'ının `link` alanı hedefi tutar. Scheme'i `https`, `http`, `mailto` ya da `tel` olmayan bir hedef link run'ı üretmez.
   - `start` ve `end` `text`'in grapheme'lerini sayar; `end` hariçtir.
   - İşaretleme sınırı grapheme'nin içine düşerse grapheme bölünmez: ilk code point'ini kapsayan run bütün grapheme'yi kapsar; yalnız sonraki code point'leri kapsayan parça run üretmez.
   - Run'lar `start`'a göre artan, eşit `start`'ta `end`'e göre azalan sırayla dizilir; dıştaki run içtekinden önce gelir.
   - Sadece `start`, `end`, `kind` ve `link` doldurulur.
4. Run'ların stilleri ve link aktivasyonu [schema/02-appearance-content](schema/02-appearance-content.md)'tedir.

### 16.3 `highlight(t, language)`

1. **Diller.** `css desen html javascript json markdown python rust shell sql typescript`, harf büyüklüğüne bakılmadan. Takma adlar: javascript için `js`, typescript için `ts`, python için `py`, shell için `sh`, `bash` ve `zsh`, markdown için `md`. Başka her dil `[]` verir.
2. **Çıktı.** Run'lar çakışmaz ve `start`'a göre dizilir. Her run `kind`'ı şunlardan birine ayarlar: `keyword string numeric comment type function operator punctuation variable constant tag attribute`. Run'lar arasındaki text'in run'ı yoktur.
3. **Kurallar.** Her dilin token kuralları engine sürümüne aittir; aynı engine sürümü her zaman aynı çıktıyı verir. `desen` vurgulaması [01-syntax](01-syntax.md)'teki lexer'ı izler.

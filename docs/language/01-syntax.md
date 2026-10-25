---
type: specification
status: current
scope: core
---

# Syntax

Desen metninin nasıl yazılıp okunduğunu belirler. Bu normatif bölümdür; bir sözdiziminin bugünkü engine desteği ayrıca kapsam belgesinde gösterilir.

Bu chapter bir `.dsn` dosyasının nasıl okunduğunu tanımlar: kaynak metnin karakterleri, satırlar ve girinti, yorumlar ve note'lara bağlanmaları, adlar ve contextual keyword'ler, literal'ler, her dosya türünün tam EBNF grameri, parser kuralları ve her construct'ın ontology path'i. Bir metnin parse edilip edilmediğine ve hangi belgeye dönüştüğüne bu chapter karar verir. Formatter'ın ne yazdığı [08-document-editor.md](08-document-editor.md)'de, checker'ın anlam kontrolleri ilgili chapter'lardadır. Diagnostic metinleri [10-diagnostics.md](10-diagnostics.md)'dedir; burada sadece numaralarıyla anılır.

---

## 1. Kaynak metin

1. Dosya UTF-8'dir. Geçersiz UTF-8, ya da bir text literal'in dışında herhangi bir yerde U+FEFF (byte-order mark) D0010'dur; fix-it onu siler.
2. Satır sonu LF ya da CRLF'dir. Arkasından LF gelmeyen bir CR D0011'dir. Formatter sadece LF yazar.
3. Tab (U+0009) her yerde D0001'dir, text ve yorum içi dahil. Fix-it: girintide tab başına iki boşluk, text içinde `\t`, yorumda bir boşluk.
4. Text literal ve yorum dışında dosyada sadece boşluk, satır sonu ve §4–§5'teki token'ları oluşturan ASCII karakterler bulunur:
   - ASCII olmayan bir karakter ya da bir ASCII control karakteri D0011'dir;
   - `` ; \ ` ~ ^ & ' `` karakterlerinden biri, ya da bir token başlatmayan `!`, `%`, `@` veya `$` D0012'dir. Token başlatan biçimler `!=`, bir birim soneki, `@name`, `@{` ve bir VAR'dır.
5. Yorum içinde tab (D0001) ve escape kümesi E'nin karakterleri (§5.4, D0011) dışında her Unicode scalar değeri serbesttir. Yorum escape yazamaz, bu yüzden görünmez ya da yazı yönünü değiştiren karakter taşıyamaz.
6. Text literal içinde tab (D0001) ve satır sonu (D0014) dışında her Unicode scalar değeri serbesttir. E'nin karakterleri kabul edilir; formatter onları escape olarak yazar.
7. Bir fiziksel satırın sonundaki boşluklar anlamsızdır ve parser onları atar.
8. Son satırın satır sonu olmayabilir. Formatter her dosyayı tek bir LF ile bitirir ve hiçbir dosyayı boş satırla başlatmaz.

---

## 2. Satırlar, girinti ve parantezler

1. **Logical satır.** Bracket derinliği 0'da bir fiziksel satırın ilk token'ından başlar ve yine derinlik 0'da ulaşılan ilk satır sonunda biter. `(`, `[`, `{` ve `@{` içinde satır sonları ve girinti yok sayılır. Başka devam yolu yoktur. Bir text literal ve interpolation'ları hiçbir zaman satır aşmaz. Bu yüzden bir değerin tek satırda ya da her elemanı ayrı satırda yazılması parser için aynıdır; canonical satır kırma şekle göredir ve [08-document-editor.md](08-document-editor.md) §4.5'tedir.
2. **Yok sayılan satırlar.** Boş bir satır (sadece boşluk) ve sadece yorum taşıyan bir satır NL, INDENT ya da DEDENT üretmez. Yorum satırları note olarak bağlanır (§3.2). Boş satırlar parser için anlamsızdır; canonical boş satırlar [08-document-editor.md](08-document-editor.md)'dedir.
3. **Girinti stack'i.** Lexer bir sütun stack'i tutar ve `[0]` ile başlar. Her logical satırın ilk token'ının sütunu c için:
   - c stack'in tepesine eşitse token üretilmez;
   - c tepeden büyükse tepe + 2'ye eşit olmalıdır, yoksa D0005. c push edilir ve INDENT üretilir;
   - c tepeden küçükse, tepe c'den büyük olduğu sürece pop edilir ve her pop için DEDENT üretilir. Tepe sonunda c'ye eşit olmalıdır, yoksa D0006.
4. Dosyanın ilk logical satırı sütun 0'dadır (D0005).
5. INDENT sadece gövde sahibi olabilen bir satırın arkasından gelir (§7.2). Başka her INDENT D0119'dur.
6. **Parantezler.** Lexer açık parantezlerin bir stack'ini tutar. Tepeyle eşleşmeyen bir kapanış, ya da dosya sonunda açık kalan bir parantez D0007'dir.
7. **Dosya sonu.** Açık bir logical satır varsa NL, sonra stack'te 0'ın üstündeki her sütun için bir DEDENT üretilir.
8. **İç içelik.** Girinti, parantez ve ifade iç içeliğinin toplamı 128'i aşarsa D0009 verilir. Parser elle yazılmış recursive bir parser'dır ve stack'i bu sınırla sabittir. Action'ların iç içeliği ifade iç içeliği sayılır.
9. Her parantez listesi sonda bir virgül kabul eder: `[a, b,]`, `{ $a = 1, }`, `f(x,)`.

---

## 3. Yorumlar

### 3.1 Biçim ve yer

1. Bir text literal'in dışında `//` bir yorum başlatır. Yorum fiziksel satırın sonuna kadar sürer. `#` sadece renk başlatır.
2. Saklanan metin `//`'dan sonraki her şeydir: varsa baştaki tek boşluk ve sondaki boşluklar atılır, sonra metin NFC'ye normalize edilir. `//x` ve `// x` `x` saklar, `//  x` ` x` saklar, `//` boş text saklar.
3. Bir yorum ya **tek başınadır** (`//`'dan önce sadece boşluk vardır) ya da **satır sonudur** (derinlik 0'da koddan sonra gelir).
4. Parantez içindeki her yorum D0002'dir; interpolation içi de buna dahildir. Fix-it yorumu logical satırın node'unun `before` note'una taşır. Bu yüzden list item'ları, record alanları, declaration entry'leri, match kolları, çağrı argument'ları ve action'lar note taşımaz. Kırılmış bir değerin (list, record, declaration record ya da `match`) satırları arasına yorum yazılamaz; yorum property satırının üstüne yazılır.
5. `desen N` header'ının üstünde ya da üzerindeki yorum D0114'tür (§7.14).

### 3.2 Note'lara bağlanma

Parser her yorumu tam olarak bir node'a bağlar. Note türleri (`LineNote`, `Note`, `FileNote`) ve yazdırılmaları [08-document-editor.md](08-document-editor.md)'dedir.

1. **Satır düzeyindeki construct'lar.** Şunların her biri bir note sahibidir: manifest'in `package` satırı; her manifest item'ı ve bölüm başlığı (`uses`, `renames`); her `use` ve `rename` satırı; her `type`, `data` ve `action` declaration'ı; her type alanı; her option; `variables` başlığı, `mode` satırı, `scope` satırı, her `group` satırı, her metadata satırı (`description`, `deprecated`, `extension`), her variable entry'si ve her per-mode satırı; `sample` başlığı; her `thing` satırı; her argument satırı ve her property satırı.
   - Argument ve property satırının note'u `before` ve `after`'dır.
   - Gövde sahibi olabilen bir construct'ın (§7.2) note'unda ayrıca `end` vardır.
   - Her dosyanın bir file note'u vardır: `head` ve `tail`.
2. **Satır sonu yorumu**, bir construct'ın *baş satırını* bitirir ve o construct'ın `after`'ıdır. Gövde sahibi olabilen bir construct'ın baş satırı gövdeyi açan satırdır. Diğer her construct'ın baş satırı, logical satırının son fiziksel satırıdır; kırılmış bir değerin satır sonu yorumu bu yüzden kapanan `]` ya da `}`'nin arkasında durur.
3. **Tek başına yorum satırları.** L, sütunu C olan tek başına bir yorum satırı olsun.
   - Şu üçü birlikte doğruysa bir construct L'de *açıktır*: baş satırı L'nin üstündedir, gövde sahibi olabilir, ve baş satırıyla L arasında sütunu kendi sütununa eşit ya da ondan küçük bir kod satırı yoktur.
   - Açık bir construct'ın *gövde sütunu* kendi sütunu + 2'dir. Dosyanın kendisi her zaman açıktır ve gövde sütunu 0'dır.

   L şu sırayla bağlanır:
   1. **File head.** Dosyanın ilk kod satırından önceki son boş satırdan önce gelen tek başına yorum satırları file note'un `head`'idir. O boş satırdan sonraki yorum satırları sıradaki maddelere uyar. `package.dsn`'in head'i yoktur: `desen N` ile `package` arasındaki yorumlar manifest'in `before`'udur.
   2. O, gövde sütunu C'ye eşit ya da C'den küçük olan en içteki açık construct'tır. N, L'den sonraki ilk kod satırıdır.
   3. N varsa ve sütunu O'nun gövde sütununa eşit ya da ondan büyükse, L N'de başlayan construct'ın `before`'una gider.
   4. Aksi halde, yani N yoksa ya da N O'yu kapatıyorsa, L O'nun `end`'ine gider. O dosyanın kendisiyse L file note'un `tail`'ine gider.
4. Aynı yere giden ardışık yorum satırları sıralarını korur. Yorum satırları arasındaki boş satırlar saklanmaz.

---

## 4. Adlar ve keyword'ler

### 4.1 Ad token'ları

| Token | Biçim |
|---|---|
| NAME | `[A-Za-z_][A-Za-z0-9_]*(-[A-Za-z0-9_]+)*`, sadece ASCII. İki ad karakteri arasındaki tire adın parçasıdır: `focus-visible`, `line-height`, `x-1`. |
| TYPENAME | ilk karakteri `A`–`Z` olan bir NAME |
| VAR | `$` ve hemen ardından `[A-Za-z_][A-Za-z0-9_]*`. VAR tire içermez. |
| path | aralarında boşluk olmadan `.` ile birleşmiş iki ya da daha fazla NAME. Lexer NAME ve `.` üretir; path'leri ve member zincirlerini parser kurar. `.`'nın yanında boşluk D0102'dir. |

1. VAR tire içermez, çünkü `$a-1` belirsiz olurdu (§4.4). Record alanları, type alanları ve contract alanları NAME'dir ve tire içerebilir.
2. `_` tek başına pattern'lerin ve guard match'lerin wildcard'ıdır. Hiçbir şeyin adı olamaz (D1005).
3. `.`'dan sonra gelen kelime her zaman bir NAME'dir, bir keyword ya da connector olsa bile: `$row.key`, `event.value`, `motion.transition.exit.to`.
4. Belgede saklanan adlar `$` içermez: `$count` `count` olarak saklanır ([08-document-editor.md](08-document-editor.md)).

### 4.2 Contextual keyword'ler

Bir kelime sadece kendi konumunda keyword'dür. Thing adları, argument adları, record key'leri ve alan adları kısıtlanmaz; konum anlamı belirler.

| Konum | Keyword'ler |
|---|---|
| dosya başları | `desen package type data action variables sample thing` |
| manifest | item'lar: `version engine entry uses renames`. Bir rename satırının başındaki NAME kind'dır ([02-package.md](02-package.md) §5.5). |
| type declaration | `key` (`type X key f`) |
| variables gövdesi | `mode`, `scope` (ardından `strict`), `group`; collection, group ve entry gövdelerinde metadata: `description deprecated extension` (§6.5) |
| declaration entry'si | `range`, `key` (§6.8) |
| thing gövdesinin satır başı | `thing` |
| action kelimeleri, bir item'ın başında | `set let toggle increment add remove show hide focus scroll navigate open copy invoke cancel reload emit undo redo clear-history group-history if each after every debounce throttle` (27 kelime) |
| action operand'ları | `back` (`navigate`'ten sonra), `url` (`open`'dan sonra), `none` (`focus`'tan sonra) |
| connector'lar | `as key to from at by then else do animated back replace url tree` |
| type konumları | `bind`, `var(NAME)` (§6.11) ve §4.3'teki built-in type adları |
| ifadede ayrılmış kelimeler | `true false none self parent event and or not in match var` |

1. **Key satırları.** Bir gövdede, satır başındaki keyword'ün arkasından `:` gelirse satır bir key satırıdır: argument, option, alan ya da entry. Örnekler: thing gövdesinde `thing: 1` bir argument'tır, variables gövdesinde `mode: #FFFFFF` ve `scope: 4` birer entry'dir.
2. **Connector'lar** bir ifadeyi sadece devam konumunda bitirir (§7.6). Zorunlu bir ifadenin başındaki connector kelimesi bir symbol'dür.
3. `tree` sadece bir selector'ın `[`'inden sonra, arkasından bir NAME geldiğinde connector'dür (§7.11).
4. `prevent`, `stop` ve `close` keyword değildir. Bunlar bir action slot'unda action olarak çalışan symbol'lerdir ([06-behavior.md](06-behavior.md)).
5. `changes` keyword değildir. `logic.when(c, changes)` içinde bir symbol argument'tır ([06-behavior.md](06-behavior.md)).
6. Ayrılmış kelimeler bir ifadede ad ya da symbol olamaz. `var` sadece `var(` biçiminde geçer.
7. Eski satır başları `if`, `else`, `when`, `on`, `slot` ve dosya başı `template` dilde yoktur; aldıkları diagnostic §7.3'tedir.

### 4.3 Ayrılmış adlar ve donmuş listeler

1. **Built-in type adları.** Major 1 boyunca donmuştur:
   - generic: `list map source handle stream`;
   - simple: `action any angle boolean color datapath duration expr file font image length none number path symbol text thing time vector`.

   Başka küçük harfli type adı yoktur. Engine'in tanımladığı her başka type, `desen::` namespace'inde büyük harfle başlayan bir addır: `desen::Point`, `desen::Error` ([05-expressions-types-functions.md](05-expressions-types-functions.md)).
2. **Symbol member'ları.** Bir type'ta ya da symbol değer olarak yazılan bir member küçük bir ASCII harfle başlar. İfadede ayrılmış bir kelime, bir built-in type adı, `bind` ya da `_` olamaz (D1005). Kural kullanıcı type'larına ve `data.schema` enumeration'larına aynı biçimde uygulanır, bu yüzden her schema değeri bir kullanıcı type'ında yazılabilir. "Değer yok" isteyen bir union `T?` yazılır ve `none` kullanır.
3. `$item` ve `$index` declare edilemez (D1005). Tek istisna bir `structure.each`'in `as`'ıdır: `$item` eleman alias'ı, `$index` index alias'ı olarak yazılabilir ve implicit alias'ın aynısıdır (§6.8). Başka rolde yazılmaları (`as $index`, `as $x, $item`) D1005'tir.
4. **Çakışan adlar** (D1005):
   - `back`, `url` ya da `else` adlı bir screen veya template;
   - `else` adlı bir custom event.
5. `desen` bir `uses` alias'ı olamaz (D6107).
6. Bunların dışında hiçbir ad kısıtlı değildir. Bir thing `if`, bir argument `on`, bir custom event `then` adını alabilir.

### 4.4 Eksi işareti ve operatör aralıkları

1. İki ad karakteri arasındaki `-` NAME'in parçasıdır: `focus-visible`, `x-1`.
2. Diğer her `-` eksi token'ıdır.
   - Operatör beklenen yerde binary'dir ve iki yanında boşluk olmalıdır: `$a - 1`.
   - Operand beklenen yerde unary'dir ve operand'ına bitişik olmalıdır: `-$a`, `-1`.
   - Diğer her aralık D0003'tür; fix-it `a - b` ya da `-a`. D0003 örnekleri: `$a-1`, `3-1`, `a -b`, `a- b`, `- x`.
3. Değer konumundaki `x-1` bir symbol'dür. Uyan bir symbol yoksa checker'ın bilinmeyen-symbol diagnostic'i `x - 1` fix-it'ini önerir.
4. Diğer operatörler girdide her aralığı kabul eder. Aralıkları formatter yazar ([08-document-editor.md](08-document-editor.md)).

### 4.5 Punctuator'lar

```
( ) [ ] { } @{ , : :: . ? ?? -> | = == != < <= > >= + - * / @
```

1. `->`, `::`, `??`, `==`, `!=`, `<=`, `>=` ve `@{` tek token'dır.
2. `@`'in hemen ardından bir NAME ya da `{` gelir; aksi D0012'dir.
3. Bir type argument listesi `=`'dan hemen önce kapanırsa lexer `>=` üretir. Type konumunda bu D0110'dur; fix-it `> =`.
4. `/` bölme operatörüdür. `package owner/name` satırı kendi token'ıyla okunur (§6.3).

---

## 5. Literal'ler

### 5.1 Sayılar ve birimler

1. `INT = 0 | [1-9][0-9]*`, `NUMBER = INT [ "." [0-9]+ ]`.
   - Baştaki `.`, sondaki `.`, başka rakamlardan önce gelen sıfır, üs ve rakam ayırıcı D0008'dir. Fix-it'ler: `.5` → `0.5`, `5.` → `5`, `007` → `7`.
   - Bir NAME'in hemen arkasındaki `.` ve rakamlar bir `.` ve bir INT olarak okunur (`space.4`); bu D0008 değildir.
   - Değer, ondalık yazımın doğru yuvarlanmış binary64 karşılığıdır. Büyüklük sınırı yoktur.
2. **Birimler.** Hemen ardından bir harf ya da `%` gelen bir NUMBER, tam olarak aşağıdaki soneklerden birini oluşturmalıdır. Sonekten sonra bir ad karakteri gelemez.

   | Sonek | Token | Tür |
   |---|---|---|
   | `%` | PERCENT | length (yüzde) |
   | `fr` | FRACTION | `desen::Flex` (grid track'leri) |
   | `ms` `s` `min` `h` | DURATION | duration |
   | `deg` | ANGLE | angle |

   Diğer her sonek D0004'tür, varsa bir fix-it ile: `12px` → `12`, `2sec` → `2s`, `1turn` → `360deg`.
3. `min` 60 000 ms, `h` 3 600 000 ms'dir. İkisi de sabit uzunluktadır ve takvime bağlı değildir. Gün birimi yoktur; `24h` yazılır.
4. Birimsiz bir sayı number'dır. Length'e (px) ve angle'a (derece) atanabilir ([05-expressions-types-functions.md](05-expressions-types-functions.md)).
5. Cihaz pikseli birimi yoktur. 1 cihaz piksellik bir çizgi `1 / self.responsive.density` yazılır.

### 5.2 Renkler

`#` ve ardından tam 3, 4, 6 ya da 8 hex rakam gelir; rakamlar büyük ya da küçük harf olabilir. Sonrasında bir ad karakteri gelemez: `#FFF`, `#0D99FF`, `#0000001A`. Diğer her biçim D0013'tür. Renk keyword'ü yoktur: `transparent` sıradan bir symbol'dür.

### 5.3 Text'ler

1. **Lexer durumları.** Lexer'ın üç durumu vardır: *code*, *text* ve *interpolation*. Bir interpolation içinde `"` yazılamaz, bu yüzden text'ler iç içe geçmez ve bir durum stack'i gerekmez.
2. Code durumunda `"` bir text başlatır. Art arda üç tırnak (`"""`) D0018'dir: text block'lar language 1'de yoktur. Fix-it satır sonlarını `\n` ile yazan tek bir text'tir.
3. Text durumunda:
   - `"` text'i bitirir;
   - `\` bir escape başlatır. Geçerli escape'ler `\"`, `\\`, `\{`, `\}`, `\n`, `\t` ve 1–6 hex rakamlı `\u{H…}`'dir. `\u{…}`'nun değeri surrogate olmayan ve en çok 10FFFF olan bir scalar değerdir. Diğer her escape D0015'tir;
   - `{` bir interpolation başlatır;
   - tek başına `}` D0016'dır; fix-it `\}`;
   - satır sonu ya da dosya sonu D0014'tür.
4. **Token'lar.** Interpolation içermeyen bir text tek bir TEXT token'ıdır. Interpolation içeren bir text `TEXT-HEAD expr { TEXT-MID expr } TEXT-TAIL` biçimindedir. Her parça token'ı, sıradaki `{`'dan ya da kapanan `"`'dan önceki literal karakterleri taşır.
5. **Interpolation durumu.**
   - Token'lar code durumundaki gibi okunur.
   - `{` ve `@{` bir derinlik sayacını artırır, `}` azaltır. Derinlik 0'daki `}` interpolation'ı bitirir ve text durumuna döner.
   - İçeride bir `"`, bir `//` ya da boş bir `{}` D0017'dir. Satır sonu D0014'tür.
   - Interpolation içinde açılan her parantez içeride kapanır (D0007).
   - Bir interpolation bir `expr`'dir; action olamaz.
6. Hangi type'ların interpolate edilebildiği ve nasıl yazıldığı [05-expressions-types-functions.md](05-expressions-types-functions.md)'dedir.
7. **NFC.** Parser escape'leri işledikten sonra bir text'in her literal parçasını NFC'ye normalize eder. Normalizasyon, engine sürümünün sabitlediği Unicode sürümünü kullanır ([07-runtime.md](07-runtime.md)). Belge bu yüzden sadece NFC text tutar; sadece normalizasyonla ayrılan iki text tek bir belgedir.
8. **Plain text konumları.** Aşağıdaki konumlar interpolation içermeyen bir TEXT ister ve gramer onları `plain-text` ile gösterir. Oraya yazılan interpolation'lı bir text D0111'dir:
   - text olarak yazılmış bir record key'i;
   - bir match pattern'i;
   - bir declaration entry'sinin `key "…"`'ı;
   - manifest'in `version`, `engine` ve `use` değerleri.

### 5.4 Escape kümesi E

E major 1 boyunca donmuştur. Formatter E'nin karakterlerini her zaman `\u{…}` olarak yazar. Bir yorumda E'nin bir karakteri D0011'dir.

```
U+0000–U+0008  U+000B–U+001F  U+007F–U+009F  U+00AD  U+034F  U+061C
U+115F  U+1160  U+17B4  U+17B5  U+180E  U+200B  U+200E  U+200F
U+2028–U+202E  U+2060–U+206F  U+3164  U+FEFF  U+FFA0  U+FFF9–U+FFFB
U+1BCA0–U+1BCA3  U+1D173–U+1D17A  U+E0000–U+E007F
```

U+200C ve U+200D E'de değildir, çünkü yazı sistemleri ve emoji onlara ihtiyaç duyar.

### 5.5 Literal'ler ve belgedeki değerleri

| Tür | Yazım | Örnek |
|---|---|---|
| number | NUMBER; bitişik `-` ile negatif | `12`, `0.5`, `-4` |
| length | PERCENT; bir yüzdeyle bir sayının toplamı ya da farkı | `50%`, `100% - 16`, `-50% + 8` |
| fraction | FRACTION | `1fr` |
| duration | DURATION | `200ms`, `1.5s`, `3min`, `1h` |
| angle | ANGLE | `180deg` |
| color | COLOR | `#0D99FF`, `#0000001A` |
| text | TEXT, ya da interpolation içeren bir text | `"Hello {$name}"` |
| boolean, none | `true`, `false`, `none` | |
| symbol | bare NAME | `vertical`, `primary` |
| path | noktalı bare ad | `geometry.size.width` |
| list, record | `[…]`, `{…}` | `[a, b, c]`, `{ x: 1, y: 2 }` |

1. **Katlama.** Parser iki ifadeyi plain değer olarak saklar:
   - bir numeric literal'e bitişik unary `-`: negatif bir literal;
   - sol operand'ı (negatif olabilen) bir yüzde literal'i, sağ operand'ı işaretsiz bir sayı literal'i olan `+` ya da `-`: karışık bir length (`100% - 16`).

   Sıfır bir yüzde de katlanır: `0% + 5`, `pct`'si 0 olan bir length'tir, yani 5 sayısıdır ([08](08-document-editor.md) §2.2). Literal'lerin etrafındaki parantezler katlamayı değiştirmez, çünkü saklanmazlar ([08](08-document-editor.md) §2.1 madde 4).

   Başka hiçbir şey katlanmaz; `1 + 1` bir ifade olarak kalır.
2. **Bare adlar.** Değer konumunda bir bare NAME symbol, noktalı bir bare ad path olarak saklanır. `alias::name` bir `qualified` node'udur. Belgede tek segmentli path yoktur: path bekleyen bir yere yazılan bare NAME symbol olarak saklanır ve checker onu orada tek segmentli bir path'e çevirir ([05-expressions-types-functions.md](05-expressions-types-functions.md) §5.4).
3. Parser bir bare adın neyi gösterdiğine hiç karar vermez. Checker onu beklenen type'a göre bir symbol member'ı, bir asset, bir template ya da bir screen olarak çözer ([05-expressions-types-functions.md](05-expressions-types-functions.md)).
4. Plain değer ile `expr` node'u arasındaki sınır, op tablosu ve normal form [08-document-editor.md](08-document-editor.md)'dedir.

---

## 6. Gramer

### 6.1 Notasyon

- `=` bir kuralı tanımlar, `|` seçenekleri ayırır, `[ … ]` isteğe bağlıdır, `{ … }` sıfır ya da daha fazla tekrardır, `( … )` gruplar, `(* … *)` açıklamadır.
- Tırnak içindeki bir kelime, o konumda keyword olarak kullanılan bir NAME'dir. Tırnak içindeki noktalı bir kelime (`"data.binding"`) tam olarak o path'tir.
- Terminal'ler büyük harfle yazılır: `NL INDENT DEDENT NAME TYPENAME VAR INT NUMBER PERCENT FRACTION DURATION ANGLE COLOR TEXT TEXT-HEAD TEXT-MID TEXT-TAIL PKGREF`, ve §4.5'in punctuator'ları.
- `plain-text`, interpolation içermeyen bir text ister. Interpolation içeren bir text bir `plain-text` konumunda D0111'dir (§5.3).
- Gramer, checker'ın reddettiği bazı metinleri kabul eder; o kodlar ilgili chapter'dadır. Gramerin reddettiği her metin bir parse hatasıdır (§7.16).

### 6.2 Dosyalar

Parser bir dosyanın gramerini, dosyanın package içindeki yerine göre seçer. Başka `.dsn` yolları D6001'dir ([02-package.md](02-package.md)).

| Dosya | Gramer | Declaration başı |
|---|---|---|
| `package.dsn` | `package-file` | `desen`, sonra `package` |
| `contract.dsn` | `contract-file` | `type`, `data`, `action` |
| `types.dsn` | `types-file` | `type` |
| `variables/<collection>.dsn` | `variables-file` | `variables` |
| `pages/<page>.dsn` | `page-file` | `page` |
| `samples/<member>.dsn` | `sample-file` | `sample` |

```ebnf
package-file   = header manifest ;
contract-file  = { typedecl | datadecl | actiondecl } ;
types-file     = { typedecl } ;
variables-file = "variables" NAME ":" type NL [ INDENT [ axis ] { meta | scope | group } { ventry } DEDENT ] ;
sample-file    = "sample" NAME NL [ INDENT { option } DEDENT ] ;
page-file      = "page" NAME NL [ INDENT "placements" ":" item NL DEDENT ] { thing } ;
option         = NAME ":" item NL ;                       (* contract üyesi ve sample option'ları *)
plain-text     = TEXT ;                                   (* interpolation'lı text: D0111 *)
```

1. Declaration içermeyen bir dosya (boş, ya da sadece yorum) D6006'dır. `page NAME` tek başına geçerli, boş bir page dosyasıdır. `placements` sabit bir `{ thing-adı: { x: number, y: number } }` map'idir; sayılar sonludur ve key'ler page'in üst düzey thing'lerini adlandırır.
2. Başka bir dosya türünün declaration başıyla başlayan bir declaration, ya da tek declaration'lı bir dosyada ikinci bir declaration D6002'dir.
3. Declaration'ın adının dosya adıyla eşleşmesi ve package düzeninin diğer kuralları [02-package.md](02-package.md)'dedir.

### 6.3 Manifest

```ebnf
header        = "desen" INT NL ;                          (* dosyanın ilk satırı, §7.14 *)
manifest      = "package" PKGREF NL [ INDENT { manifest-item } DEDENT ] ;
manifest-item = "version" ":" plain-text NL
              | "engine" ":" plain-text NL
              | "entry" ":" NAME NL
              | "uses" NL [ INDENT { use } DEDENT ]
              | "renames" NL [ INDENT { rename } DEDENT ] ;
use           = NAME ":" plain-text NL ;                  (* alias: "owner/name@x.y.z" *)
rename        = rkind rref "->" rref NL ;
rkind         = NAME ;                                    (* kind'lar ve kullanan package türleri 02-package.md §5.5'tedir; başka bir kind D6110 *)
rref          = NAME [ "." ( VAR | NAME ) ] ;
```

1. **PKGREF.** Lexer bu token'ı sadece `package.dsn`'de, `package` kelimesinden ve ardından gelen boşluklardan sonra okur. Token sıradaki boşluğa, yoruma ya da satır sonuna kadar sürer. Biçimi `P "/" P`'dir; burada `P = [a-z0-9]+ ( "-" [a-z0-9]+ )*` ve her P en çok 64 karakterdir. Bu yüzden rakamla başlayan bir ad (`3d-tools`) sayı olarak okunmaz. Başka her biçim D6103'tür.
2. Item'lar gramerde herhangi bir sırayla okunur. Bilinmeyen bir item ya da ikinci kez yazılan bir item D6102'dir ve parser tarafından verilir (§7.16). Eksik (`version`, `engine`) ya da sırası yanlış item'ları checker D6102 olarak bildirir. `overrides` language 1'de bilinmeyen bir item'dır (D6102, parser; [02-package.md](02-package.md) §8.9).
3. Satırı olmayan bir `uses` ya da `renames` bölümü belgede boş bölüm olarak kalmaz, hiç yoktur; formatter onu yazmaz.
4. Item'ların anlamı, `uses` ve `renames` [02-package.md](02-package.md)'dedir.

```
desen 1

package acme/drafts
  version: "1.2.0"
  engine: "1.0"
  entry: drafts
  uses
    ui: "acme/ui@2.1.0"
```

### 6.4 Contract ve types

```ebnf
typedecl   = "type" TYPENAME ( [ "key" NAME ] NL [ INDENT { tfield } DEDENT ]
                             | "=" type NL ) ;
tfield     = NAME ":" type NL ;
datadecl   = "data" NAME params ":" type NL [ INDENT { option } DEDENT ] ;
actiondecl = "action" NAME params ":" type NL [ INDENT { option } DEDENT ] ;
params     = "(" [ param { "," param } [ "," ] ] ")" ;
param      = NAME ":" type ;
```

Contract üyeleri ve option'ları [04-state-data-contract.md](04-state-data-contract.md)'de, type'ların anlamı [05-expressions-types-functions.md](05-expressions-types-functions.md)'dedir.

`contract.dsn`:

```
type Draft key id
  id: text
  title: text

data drafts(): list<Draft>

action saveDraft(id: text, title: text): Draft
  errors: [conflict]
```

`types.dsn`:

```
type Size = sm | md | lg
```

### 6.5 Variables

```ebnf
axis   = "mode" NAME ":" NAME { "|" NAME } NL ;           (* sadece gövdenin ilk satırı *)
meta   = "description" plain-text NL
       | "deprecated" ( "true" | "false" | plain-text ) NL
       | "extension" plain-text ":" item NL ;             (* item düz bir sabittir *)
scope  = "scope" [ "strict" ] spath { "," spath } NL ;
spath  = NAME "." NAME { "." NAME } ;                     (* bir schema path'i *)
group  = "group" gpath NL [ INDENT { meta } DEDENT ] ;
gpath  = NAME { "." NAME } ;
ventry = epath ":" item NL [ INDENT { meta } DEDENT ]     (* bütün mode'lar için tek değer *)
       | epath NL [ INDENT { meta } { mline } DEDENT ] ;  (* mode başına değer *)
epath  = INT | NAME { "." NAME } [ "." INT ] ;            (* entry path *)
mline  = NAME ":" item NL ;
```

1. **Satır başları.** Gövdede `mode NAME ":"` axis satırı; `description TEXT`, `deprecated true|false|TEXT` ve `extension TEXT` metadata satırı; `scope NAME` scope satırı; `group NAME` group satırıdır. Aynı kelimenin arkasından `:` ya da `.` gelirse satır bir entry'dir: `mode: …`, `scope: 4`, `group.a: 1`, `description: "…"`. `mode` NL `mode` adlı per-mode bir entry'dir. `INT ":"` ve `INT` NL de bir entry'dir; entry'nin adı o INT'tir.
2. **Sıra.** Axis satırı gövdenin ilk satırıdır. Metadata, `scope` ve `group` satırları entry'lerden önce, aralarında serbest sırayla gelir; formatter onları canonical sıraya dizer ([08-document-editor.md](08-document-editor.md) §3.3). Bir entry'nin metadata'sı mode satırlarından önce gelir. Bunların dışındaki yer, ikinci bir axis ya da `scope` satırı, metadata dışında satır taşıyan bir group gövdesi ve düz sabit olmayan bir extension değeri D0105'tir.
3. **`strict`.** `scope`'tan hemen sonra gelen `strict`, arkasından `.` gelmiyorsa keyword'dür. Bir scope path'i en az iki NAME'dir; tek NAME D0102'dir.
4. Aynı türden iki metadata satırı, aynı extension key'i, aynı group path'i ya da aynı scope path'i iki kez D0106'dır (§7.13).
5. Anlamları (collection type'ı, entry path'leri ve değerleri, metadata ve group'lar, kapsam ve strict, mode satırlarının tamlığı) [02-package.md](02-package.md) §8'de, referansın saklanması, çözümlenmesi ve mode'lar [04-state-data-contract.md](04-state-data-contract.md) §7'dedir.

```
variables color: color
  mode scheme: light | dark
  background
    light: #FFFFFF
    dark: #1E1E1E
  primary: #0D99FF
  surface: var(color.background)
```

```
variables space: length
  description "Boşluk ölçeği"
  scope strict layout.distribution.gap, layout.distribution.padding
  group inset
    description "İç boşluklar"
  inset.sm: 4
  inset.md: 8
    deprecated "inset.sm kullan"
  4: 16
```

### 6.6 Samples

`sample-file` §6.2'dedir. Option'lar ve anlamları [04-state-data-contract.md](04-state-data-contract.md)'dedir.

```
sample drafts
  value: [{ id: "d1", title: "Welcome" }, { id: "d2", title: "Notes" }]
  delay: 300ms
```

### 6.7 Thing'ler, satırlar ve key'ler

```ebnf
thing    = "thing" NAME NL [ INDENT { line } DEDENT ] ;
line     = argument | property | thing ;
argument = NAME ":" item NL ;                             (* tek segment *)
property = key ":" value NL ;                             (* iki ya da daha fazla segment *)
key      = path [ "(" expr { "," expr } [ "," ] ")" ] ;   (* boş "()" yok; içinde "?" yok *)
path     = NAME "." NAME { "." NAME } ;
```

1. Bir thing gövdesinde sadece üç tür satır vardır: argument satırları, property satırları ve child `thing` satırları. Blok, `if`, `else`, `when`, `on` ya da `slot` yoktur (§7.3).
2. Argument satırı sadece `structure.instance` taşıyan bir thing'de geçerlidir. Bu bir checker kuralıdır (D3009); argument'ların anlamı [03-things.md](03-things.md)'dedir.
3. Appearance, davranış, trigger, state, data ve structure'ın hepsi property satırıdır. Bir key argument listesiyle bitebilir: `interaction.keyboard.key("Enter")`, `logic.when($count > 9)`.
4. Parser satırları her sırada kabul eder. Argument'lar, property'ler ve child'lar belgede ayrı yerlerde tutulur; canonical sıra [08-document-editor.md](08-document-editor.md)'dedir.

`pages/drafts.dsn`:

```
page drafts

thing drafts
  layout.flow: vertical
  layout.distribution.gap: 8
  interaction.keyboard.shortcut("mod+s"): invoke saveDraft(id: $id, title: $title)
  state.local: { $id: text = "d1", $title: text = "" }
  // autosave half a second after the last keystroke
  logic.when($title, changes): debounce 500ms do invoke saveDraft(id: $id, title: $title)
  structure.screen: true

  thing title
    input.value: $title
    input.type: line
    input.placeholder: "Title"
    accessibility.label: "Title"

  thing save
    label: "Save"
    events.on.press: [
      invoke saveDraft(id: $id, title: $title),
      focus @title,
    ]
    structure.instance: button
```

`templates/button.dsn`:

```
thing button
  appearance.fill.color: $variant == primary ? var(color.primary) : var(color.surface)
  interaction.pointer.click: emit press
  interaction.focus.focusable: true
  events.custom: [press]
  accessibility.role: button
  structure.template: true
  structure.parameters: { $label: text, $variant: primary | secondary = primary }

  thing label
    content.text.value: $label
```

### 6.8 Property değerleri

```ebnf
value       = bindings            (* key "data.binding" ise *)
            | event-decls         (* key "events.custom" ise *)
            | repeat              (* key "structure.each" ise *)
            | decl-value          (* diğer key'lerde, "{" ve ardından bir VAR *)
            | item ;              (* diğer her şey *)

decl-value  = "{" entry { "," entry } [ "," ] "}" ;
entry       = VAR [ ":" param-type ] [ "range" plain-text ] [ "=" expr ] [ "key" plain-text ] ;
bindings    = "{" [ binding { "," binding } [ "," ] ] "}" ;
binding     = VAR "=" ( member-call | "?" ) ;
event-decls = "[" [ event-decl { "," event-decl } [ "," ] ] "]" ;
event-decl  = NAME [ ":" type ] ;
repeat      = expr [ "as" VAR [ "," VAR ] ] [ "key" expr ] ;
```

1. `value` alternatifini §7.4 seçer.
2. Parser her declaration entry'sini tek `entry` production'ıyla okur; `data.binding` ve `events.custom` kendi production'larını kullanır. Her declaration key'inin kendi entry biçimini checker uygular ([04-state-data-contract.md](04-state-data-contract.md)).
3. Bir entry'nin type'ı `range`, `=`, `key`, `,` ya da `}`'de biter. Bir type bir `tatom`'dan sonra sadece `|` ile devam eder; bu yüzden `key` ve `range` bir union'ın içinde member olarak yazılabilir. `range` sadece arkasından bir TEXT geldiğinde keyword'dür; hangi key'de yazılabildiği ve anlamı [04-state-data-contract.md](04-state-data-contract.md) §1.2'dedir.
4. Entry sırası, event listesi sırası ve binding sırası yazıldığı gibi saklanır.
5. `repeat`'te `as` alias'ları adlandırır. `as $item` implicit eleman alias'ının, index konumundaki `$index` implicit index alias'ının aynısıdır; `as`'tan sonra başka bir VAR farklı bir alias adlandırır. Alias'ların anlamı ve görünürlüğü [03-things.md](03-things.md) §8.2'dedir.

```
state.local: { $zoom = 1, $tool: select | add = select }
state.derived: { $empty = count($items) == 0 }
state.persistence: { $model key "model", $effort key "effort" }
state.history: { $document }
events.custom: [submit, add-file: { file: file }]
data.binding: { $messages = messages(sessionId: $sessionId) }
structure.parameters: { $label: text, $size: sm | md | lg = md }
structure.parameters: { $gap: var(space) = var(space.2), $columns: number range "1..12" = 2 }
structure.each: $items as $item, $i key $item.id
```

### 6.9 Item'lar ve action'lar

```ebnf
item        = action | expr ;                             (* §7.5 seçer *)
action      = "set" lvalue "=" item
            | "let" VAR "=" item
            | "toggle" sum [ "in" lvalue ]                (* cover grammar, §7.8 *)
            | "increment" lvalue [ "by" expr ]
            | "add" expr "to" lvalue [ "at" expr ]
            | "remove" expr "from" lvalue
            | ( "show" | "hide" ) thingref
            | "focus" ( thingref | "none" )
            | "scroll" thingref "to" expr [ "animated" ]
            | "navigate" ( "back" | NAME [ record ] [ "replace" ] | "?" )
            | "open" ( NAME [ record ] | "url" expr | "?" )
            | "copy" expr
            | "invoke" ( member-call | path named-args | "?" )
            | "cancel" expr
            | "reload" ( VAR | "?" )
            | "emit" ( NAME | "?" ) [ record ]
            | ( "undo" | "redo" | "clear-history" ) ( VAR | "?" )
            | "group-history" ( VAR | "?" ) "by" expr
            | "if" expr "then" item [ "else" item ]
            | "each" expr "as" VAR [ "," VAR ] "do" item
            | ( "after" | "every" | "debounce" | "throttle" ) expr "do" item ;
member-call = NAME named-args ;
named-args  = "(" [ NAME ":" expr { "," NAME ":" expr } [ "," ] ] ")" ;
lvalue      = VAR { "." NAME | "[" expr "]" | "[" NAME ":" expr "]"
                  | "[" "tree" NAME ":" expr "]" }
            | "?" ;
thingref    = "@" NAME { "[" expr "]" } | "@{" expr "}" | "self" | "parent" | "?" ;
```

1. **Operand'sız action'lar.** `prevent`, `stop` ve `close` için production yoktur. Bunlar symbol olarak parse edilir ve bir action slot'unda action'dır.
2. **Action listeleri ve action match'leri** ayrı production almaz: bir action listesi, item'ları action olan bir `list`'tir (§6.10); bir action `match`'i, kol değerleri action olan bir `match`'tir.
3. **Item konumları** şunlardır:
   - bir argument satırının bütün değeri; değeri `bindings`, `event-decls`, `repeat` ya da `decl-value` olmayan bir property satırının bütün değeri; bir option, variable entry'si ya da per-mode satırının değeri;
   - her list item'ı;
   - her match kolunun değeri;
   - `then` ve `else` operand'ları;
   - `do` operand'ı;
   - `set` ve `let`'in sağ tarafı.

   Key argument'ları, record alan değerleri, call argument'ları, `? :` operand'ları, interpolation'lar ve diğer her operand sadece `expr`'dir.
4. **Contract çağrıları** sadece iki yerde yazılır: bir `data.binding` entry'sinin sağ tarafında ve `invoke`'tan sonra. Argument'ları her zaman adlıdır (`sessionId: $id`). Başka her yerde `NAME (` bir function çağrısıdır (§6.10). Bu yüzden sonraki bir minor'da eklenen bir function bir contract çağrısının anlamını değiştiremez ve bir contract üyesi bir function ile aynı adı taşıyabilir.
5. Action'ların nerede durabildiği (action slot'ları), çalışma anlamları ve kısıtları [06-behavior.md](06-behavior.md)'dedir.

```
interaction.pointer.click: toggle $open
interaction.pointer.double-click: if $editable then set $renaming = true
events.on.choose: match event.id { "new": emit create, _: navigate item { id: event.id } }
events.on.pick: each event.files as $file do emit add-file { file: $file }
lifecycle.mount: [
  set $count = 0,
  invoke loadProfile(),
]
```

### 6.10 İfadeler

```ebnf
expr       = or [ "?" expr ":" expr ] ;
or         = and { "or" and } ;
and        = not { "and" not } ;
not        = "not" not | cmp ;
cmp        = coal [ cmpop coal ] ;                        (* ikinci bir cmpop: D0101 *)
cmpop      = "==" | "!=" | "<" | "<=" | ">" | ">=" | "in" | "not" "in" ;
coal       = sum [ "??" coal ] ;
sum        = prod { ( "+" | "-" ) prod } ;
prod       = unary { ( "*" | "/" ) unary } ;
unary      = "-" unary | postfix ;
postfix    = head { "." NAME | "." VAR | args | "[" expr "]" | "[" NAME ":" expr "]"
                  | "[" "tree" NAME ":" expr "]" }
           | name-value ;                                 (* bare addan sonra postfix yok, §7.10 *)
head       = literal | text | VAR | "self" | "parent" | "event"
           | "@" NAME { "[" expr "]" }                    (* copy key'leri, §7.11 *)
           | "@{" expr "}"
           | NAME args                                    (* function çağrısı *)
           | "var" "(" NAME "." epath ")"                 (* design variable: collection.entry-path, §6.5 *)
           | "(" expr ")" | list | record | match | "?" ;
name-value = NAME "::" NAME | NAME { "." NAME } ;         (* qualified ad, symbol ya da path *)
args       = "(" [ arg { "," arg } [ "," ] ] ")" ;
arg        = lambda | expr ;
lambda     = VAR "->" expr | "(" VAR "," VAR [ "," ] ")" "->" expr ;
list       = "[" [ item { "," item } [ "," ] ] "]" ;
record     = "{" [ field { "," field } [ "," ] ] "}" ;
field      = ( NAME { "." NAME } | plain-text ) ":" expr ;   (* noktalı key tek bir text key'dir *)
match      = "match" ( subject "{" [ parm { "," parm } [ "," ] ] "}"
                     | "{" [ garm { "," garm } [ "," ] ] "}" ) ;
subject    = coal | "(" expr "," expr { "," expr } [ "," ] ")" ;
parm       = pattern ":" item ;
garm       = ( or | "_" ) ":" item ;
pattern    = pat { "|" pat } ;
pat        = constant | typetest | "_" | "?"
           | "(" pattern "," pattern { "," pattern } [ "," ] ")" ;
typetest   = builtin | [ NAME "::" ] TYPENAME ;          (* "none" hariç: none literal'dir *)
constant   = [ "-" ] numeric | COLOR | plain-text | "true" | "false" | "none" | name-value ;
literal    = numeric | COLOR | "true" | "false" | "none" ;
numeric    = NUMBER | PERCENT | FRACTION | DURATION | ANGLE ;
text       = TEXT | TEXT-HEAD expr { TEXT-MID expr } TEXT-TAIL ;
```

1. **Öncelik**, en düşükten en yükseğe: `? :` (sağa bağlı), `or`, `and`, `not`, karşılaştırma ve `in`/`not in` (zincirlenmez, D0101), `??` (sağa bağlı), `+ -`, `* /`, unary `-`, postfix. İfadelerin anlamı ve type'ları [05-expressions-types-functions.md](05-expressions-types-functions.md)'dedir.
2. **Guard kolları** `or` seviyesinde okunur, bu yüzden bir `? :` bir kolun `:`'ını alamaz.
3. **Pattern'lerde** built-in type adı olan küçük harfli bir kelime bir type testidir; diğer küçük harfli kelimeler symbol'dür. `none` literal'dir. Generic bir ad (`list`, `map`, `source`, `handle`, `stream`) pattern'de type argument'ı almaz ve her element type'ına uyar.
4. **Function çağrıları** sadece konumsal argument alır. Bir function çağrısında `NAME ":"` D0108'dir.
5. **Lambda'lar** sadece bir function çağrısının doğrudan argument'ı olarak yazılır (§7.9).
6. **`var(…)`** bir collection adı, `.` ve bir entry path'i alır (§6.5); isteğe bağlı ikinci argument literal datapath list'idir: `var(shadows.stack, [0])`, `var(type.body, ["size"])`. Datapath yalnız text ve sonlu, negatif olmayan tam sayılardan oluşur; expression alamaz. Tek argument örnekleri: `var(space.4)`, `var(color.brand.primary)`, `var(space.inset.2)`. Başka her biçim, bir `alias::` öneki dahil, D0102'dir. Type'ı ve atanabilirliği [05-expressions-types-functions.md](05-expressions-types-functions.md) §3.9'da, saklanması ve çözümlenmesi [04-state-data-contract.md](04-state-data-contract.md) §7'dedir.

```
geometry.size.height: match $size { sm: 28, md: 36, lg: 44 }
geometry.size.min.height: self.responsive.pointer == coarse ? 44 : none
appearance.fill.color: self.interaction.pointer.hovered ? #F5F5F5 : #FFFFFF
content.text.value: "{count($items)} items"
content.text.fill: match { not self.existence.enabled: #B3B3B3, self.manipulation.selected: #111111, _: #666666 }
```

### 6.11 Type'lar

```ebnf
type       = tatom { "|" tatom } ;
tatom      = tbase [ "?" ] ;
tbase      = builtin [ "<" type { "," type } ">" ]
           | [ NAME "::" ] TYPENAME                       (* package, dependency ya da desen:: type'ı *)
           | "var" "(" NAME ")"                          (* bir collection'ın token'ları *)
           | member
           | "{" [ NAME ":" type { "," NAME ":" type } [ "," ] ] "}"
           | "(" type ")"
           | "?" ;
param-type = [ "bind" ] type ;                            (* bind sadece burada *)
builtin    = generic | simple ;
generic    = "list" | "map" | "source" | "handle" | "stream" ;
simple     = "action" | "any" | "angle" | "boolean" | "color" | "datapath" | "duration"
           | "expr" | "file" | "font" | "image" | "length" | "none" | "number" | "path"
           | "symbol" | "text" | "thing" | "time" | "vector" ;
member     = NAME ;                                       (* built-in olmayan küçük harfli bir ad *)
```

1. Type argument'ı olmayan bir generic ad D0116'dır. Generic bir adın tam olarak bir type argument'ı vardır; farklı sayıda argument, ya da bir simple adın argument alması D2402'dir.
2. `bind` bir `param-type`'ın başı dışında her yerde D0118'dir.
3. Bir type'tan sonra `??` token'ı D0102'dir. `(T?)?` gibi iç içe optional'ların ve `T | none`'ın saklanan biçimi [05-expressions-types-functions.md](05-expressions-types-functions.md)'dedir.
4. `action` bir built-in type adıdır, ama kaynakta hiçbir yerde yazılamaz (D2410). Tek kullanımı `data.schema`'daki handler değer type'ıdır ([06-behavior.md](06-behavior.md)).
5. Type'ların anlamı, assignability ve `desen::` type'ları [05-expressions-types-functions.md](05-expressions-types-functions.md)'dedir.
6. **`var(c)`** c collection'ının token'larının type'ıdır. Built-in bir type adı değil, ayrılmış `var` kelimesinden kurulan bir biçimdir; §4.3'ün donmuş listesi değişmez. Nerede yazılabildiği ve anlamı [05-expressions-types-functions.md](05-expressions-types-functions.md) §3.1, §3.4 ve §3.9'dadır.

### 6.12 Key biçimleri

Parser her key'i §6.7'deki `key` production'ıyla okur ve `data.schema`'ya bakmaz. Checker key'i segmentleri üzerinden aşağıdaki biçimlerden birine uydurur. Büyük harfli adlar `data.schema` class'larıdır.

```ebnf
key-form    = plain-key | event-key | prefix-key | trigger-key | handle-key ;
plain-key   = LEAF-OR-GROUP-PATH | DECLARATION-PATH | "structure.each" ;
event-key   = EVENT-PATH [ "(" constant { "," constant } ")" ] ;
prefix-key  = "events.on." NAME
            | "events.capture." ( NAME | event-key )
            | "events.listen." NAME "." ( NAME | event-key ) ;
trigger-key = "logic.when" "(" expr [ "," "changes" ] ")" ;
handle-key  = ( "network.stream" | "network.response" ) "(" VAR ")" ;
```

1. `EVENT-PATH`, `key` sütunu boş olan `handler` class'ından bir path'tir. `LEAF-OR-GROUP-PATH` bir leaf, mode group ya da alias path'i, veya shorthand'i ya da composite type'ı olan bir group path'idir ([schema/00-model.md](schema/00-model.md) §3.1, §7.3). `DECLARATION-PATH` yedi declaration key'inden biridir: `structure.parameters`, `state.local`, `state.derived`, `state.persistence`, `state.history`, `data.binding`, `events.custom`.
2. Hiçbir biçime uymayan bir key D2102'dir. Class'ı key olarak kullanılamayan bir path D2104'tür; shorthand'i ve composite'i olmayan bir group D2101'dir.
3. Bir prefix'ten sonra tek bir NAME bir custom event'tir; bir path bir ontology event'idir. İkisi hiçbir zaman çakışmaz.
4. `events.listen.`'den sonraki ilk segment her zaman dinlenen thing'in adıdır.
5. Her biçimin neyi seçtiği, filtre argument'larının kuralları ve anlamsal tekrarlar [06-behavior.md](06-behavior.md)'dedir; class'lar ve `key` sütunu [schema/00-model.md](schema/00-model.md)'dedir.

```
interaction.keyboard.key("Space", release): set $held = false
logic.when($count > 9): set $count = 0
events.listen.list.interaction.pointer.press: set $moving = true
events.capture.interaction.pointer.press: if $locked then stop
network.response($generation): set $generation = none
```

---

## 7. Parser kuralları

### 7.1 Tek geçiş

1. Parser dosyayı tek geçişte, yeniden yorumlama yapmadan okur. Tek cover grammar `toggle`'dır (§7.8).
2. **Lookahead.** Her karar, okunmuş bir satır başının ya da bir operand başının ötesinde en çok 2 birime bakar. Noktalı bir path ve iki kelimelik `not in` operatörü birer birim sayılır.
3. Parser `data.schema`'ya, function tablosuna, contract'a, template'lere ve başka dosyalara bakmaz. Parse sonucu sadece dosyanın metnine ve türüne bağlıdır.

### 7.2 Gövde türleri

Bir gövdenin türünü onu açan satır belirler. Sadece aşağıdaki satırlar gövde sahibi olabilir, ve gövdelerinde sadece tablodaki satırlar bulunur. Gövdesi olmayan bir sahip satır geçerlidir.

| Gövdeyi açan satır | Gövdedeki satırlar |
|---|---|
| `package PKGREF` | `manifest-item` |
| `uses` | `use` |
| `renames` | `rename` |
| `type X` ve `type X key f` | `tfield` |
| `data …`, `action …` | `option` |
| `variables …` | `axis` (sadece ilk satır), `meta`, `scope`, `group`, `ventry` |
| `group …` | `meta` |
| tek değerli bir `ventry` (`epath: item`) | `meta` |
| per-mode bir `ventry` (`epath`, NL) | `meta`, `mline` |
| `sample …` | `option` |
| `thing …` | `argument`, `property`, `thing` |

1. Tabloda olmayan bir satırın altındaki girintili satır D0119'dur. Bir property satırı, bir argument satırı ve `type X = T` gövde açamaz.
2. Bir gövdede kendi türüne ait olmayan bir satır D0105'tir. İstisnalar: manifest'te bilinmeyen bir item D6102'dir (§6.3), dosya seviyesinde başka türden bir declaration D6002'dir (§6.2).

### 7.3 Thing gövdesinde satır başları

Parser satır başını okur (bir kelime, bir NAME ya da tek birim olarak okunan noktalı bir path) ve sıradaki token'a göre karar verir:

1. **R1. Argument ya da key.** Arkasından `:` gelen tek segmentli bir satır başı bir argument'tır. İki ya da daha fazla segmentli bir satır başı bir key'dir; key'in arkasından `(` gelirse key argument'ları okunur, sonra `:` gelir.
2. `thing` ve arkasından bir NAME bir child thing başlatır. `thing` ve arkasından `:` bir argument'tır.
3. `thing NAME`'den sonra NL (ya da satır sonu yorumu) dışında bir şey D0102'dir. `thing a: [alias::]t` için fix-it satırı `thing a` yapar ve `structure.instance: [alias::]t` property'sini ekler.
4. Satır başındaki `if`, `else`, `when`, `on` ya da `slot`, arkasından `:` dışında bir şey gelirse D0105'tir. Fix-it satırı property biçimine çevirir: koşullu değerler, handler key'leri, `logic.when` key'leri ve `structure.slot.fill`.
5. `thing-file`'ın başında `template NAME` D0105'tir. Fix-it `thing NAME` yazar ve `structure.template: true` ekler.
6. Arkasından NL gelen bir path D0103'tür. Bir declaration key'i için fix-it altındaki eski blok satırlarını tek bir declaration değerine çevirir; `structure.each` için fix-it property biçimini yazar. Arkasından `:` ya da `(` dışında bir şey gelen bir path, ya da arkasından `:` dışında bir şey gelen tek segmentli bir satır başı da D0103'tür.
7. Bu kelimeler ad olarak kullanılabilir kalır: `on: 1` bir argument'tır, `thing if` `if` adlı bir child thing'dir.

### 7.4 Property değeri (R2)

Parser key'in sadece üç yazımını tanır:

1. `data.binding` `bindings`, `events.custom` `event-decls`, `structure.each` `repeat` alır, çünkü bu biçimler ifade değildir. Bu üç key'de key argument'ları ya da production'ın izin vermediği bir parça D0102'dir. `data.binding` entry'si `$n = member(args)` ya da `$n = ?` değilse D0102'dir.
2. Diğer her key'de, `{` ve hemen ardından bir VAR ile başlayan değer bir `decl-value`'dur. Declaration record'u ile değer record'unu ilk token ayırır: declaration entry'leri VAR ile, record alanları NAME ya da text ile başlar.
3. Diğer her değer bir `item`'dır. Bir item içinde, ilk token'ı VAR olan bir record literal (`{` bir primary konumunda) D0102'dir. Bir declaration record'u sadece bir declaration key'inin bütün değeri olabilir.
4. Boş bir declaration değeri plain `{}` olarak saklanır; `events.custom` için plain `[]`. Checker onu entry'siz bir declaration değeri olarak okur ([04-state-data-contract.md](04-state-data-contract.md)).
5. Bir declaration değerinin declaration olmayan bir key'de ya da başka bir değerin declaration key'inde olması checker hatasıdır (D2406).

### 7.5 Action mı ifade mi (R3)

Bir item konumunda parser iki koşul birlikte doğruysa bir `action` okur:

1. ilk token 27 action kelimesinden biridir (§4.2);
2. ikinci birim bir operand başlatabilir. Operand başlatan birimler:
   - bir VAR;
   - `else`, `and`, `or` ve `in` dışında bir NAME. Diğer keyword'ler dahildir, bu yüzden `navigate back`, `open url …` ve `focus none` action'dır. `not` ile başlayan iki kelimelik `not in` operatörü hariçtir;
   - bir numeric ya da color literal, bir text token'ı;
   - `@`, `@{`, `(`, `[`, `{`, `?`;
   - operand'ına bitişik bir unary `-`.

Aksi halde item bir `expr`'dir. Karar iki birimle verilir ve sonra yeniden yorumlanmaz.

- `icon: copy`, `copy in $modes` ve `if c then set $x = copy else …` içindeki `copy` bir symbol'dür.
- `[add, remove]`'daki iki kelime de symbol'dür.
- `copy $message.text` bir action'dır.

### 7.6 Connector'lar ve ifadenin sonu (R4)

1. Bir ifade, onu devam ettiremeyen ilk token'da biter. Connector kelimeleri (§4.2) ve keyword'ler bir ifadeyi devam ettirmez.
2. `in` ve `not in` bir ifadeyi karşılaştırma seviyesinde devam ettirir; connector değildir. `toggle` bir `sum` okur ve `sum` onlardan önce biter, bu yüzden `toggle v in lv` connector gerektirmez.
3. Zorunlu bir ifadenin başındaki connector kelimesi bir symbol'dür. `scroll @x to animated` `animated` symbol'üne kaydırır; checker bunu reddeder.

### 7.7 `else` (R5)

1. `else`, izlediği `then` item'ına ait en yakın `if … then`'e bağlanır. `if p then if q then a else b` içinde `else` içteki `if`'e aittir.
2. Hiçbir `then` item'ını izlemeyen bir `else` D0104'tür: örneğin `emit a else emit b`.
3. `else`'in dış `if`'e bağlanması isteniyorsa `then` item'ı tek elemanlı bir listeye sarılır: `if p then [if q then a] else b`. Formatter'ın bu sarmayı ne zaman yazdığı [08-document-editor.md](08-document-editor.md)'dedir.

### 7.8 Cover grammar: `toggle`

Parser `toggle`'dan sonra bir `sum` okur. Arkasından `in` gelirse bir lvalue okur. Gelmezse `sum` lvalue biçiminde olmalıdır: bir VAR ve ardından sadece `.NAME`, `[expr]`, `[NAME: expr]` ve `[tree NAME: expr]` adımları, ya da tek başına `?`. Başka her biçim D0112'dir.

### 7.9 Lambda'lar

1. Bir argument konumunda, `VAR` ve ardından `->` tek parametreli bir lambda başlatır.
2. Bir argument konumunda, `(` VAR `,` her zaman iki parametreli bir lambda başlatır; parantezli bir ifade hiçbir zaman üst seviyede virgül içermez.
3. Lambda sadece bir function çağrısının (`NAME args`) doğrudan argument'ıdır. Başka her yerdeki lambda, bir postfix çağrının (`x.bounds(…)`) argument'ı dahil, D0109'dur. `($x) -> e`, üç ya da daha fazla parametre ve VAR olmayan bir parametre de D0109'dur.

### 7.10 Path'ler ve member zincirleri

1. Başı `self`, `parent`, `event`, `@name`, `@{…}`, bir VAR, bir çağrı, parantezli bir ifade, bir list ya da record literal veya `var(…)` olan bir zincir bir postfix zinciridir.
2. Bare bir NAME ile başlayan zincir bir `name-value`'dur: bir symbol, bir path ya da `alias::name`. Arkasından bir operatör ya da ifadenin sonu dışında hiçbir şey gelemez. `a.b(x)`, `ui::x.y` ve `sym[0]` D0107'dir.
3. Bir değer konumunda büyük harfle başlayan bare bir kelime checker hatasıdır (D2509).
4. `NAME` ve ardından `(` bir function çağrısıdır. `var` ve ardından `(` bir design variable'dır.

### 7.11 Selector'lar ve copy key'leri

1. Bir postfix `[`'inden sonra, sıradaki iki token `NAME ":"` ise bir alan selector'ı, `tree NAME` ise bir tree selector'ı başlar. Başka her şey bir index'tir.
2. `@NAME`'in hemen arkasındaki köşeli parantezler copy key'leridir, hiçbir zaman index değildir, çünkü thing'ler index'lenemez.

### 7.12 `match` biçimleri

1. `match` ve ardından `{` bir guard match'tir. Aksi halde bir subject gelir, sonra `{`.
2. Bir record literal subject parantez içinde yazılır: `match ({ a: 1 }.a) { … }`.
3. Subject'te `(` expr `,` bir tuple subject başlatır; `(` expr `)` parantezli bir ifadedir.
4. Bir guard kolunda `_` ve ardından `:` varsayılan koldur.

### 7.13 Key metni ve tekrar eden key'ler

1. **Canonical key metni.** Parser her property key'ini canonical key metni olarak saklar: path; key'in argument'ları varsa `(`, her argument'ın, şekli ne olursa olsun tek satırlık canonical metni `, ` ile birleşmiş olarak, ve `)`. `logic.when($x>5)` `logic.when($x > 5)` olarak saklanır ve yazılır. Bir ifadenin canonical metni [08-document-editor.md](08-document-editor.md)'dedir.
2. **Kimlik.** Bir thing içinde bir key canonical metnidir. Farklı argument'lar farklı key'ler yapar: `interaction.keyboard.key("Enter")` ve `interaction.keyboard.key("Space", release)` iki key'dir.
3. **Key'de hole yok.** Bir key argument'ında herhangi bir yerde `?` D0102'dir. Boş bir argument listesi `()` de D0102'dir.
4. **Tekrar eden key'ler.** Belge bir map'te aynı key'i iki kez tutamaz, bu yüzden şunlar D0106'dır:
   - bir thing'de aynı argument adı ya da aynı canonical property key'i iki kez;
   - bir declaration değerinde aynı entry adı iki kez;
   - bir üyede ya da sample'da aynı option iki kez;
   - bir type'ta aynı alan iki kez;
   - bir collection'da aynı entry, aynı per-mode satırı, aynı group ya da aynı scope path'i iki kez; bir gövdede aynı türden iki metadata satırı ya da aynı extension key'i;
   - aynı `uses` alias'ı iki kez;
   - bir record literal'de aynı key iki kez; noktalı ve text yazımı aynı key sayılır;
   - bir contract çağrısında ya da `invoke`'ta aynı adlı argument iki kez.

   Fix-it sonrakini siler. Action değerli iki property satırı için fix-it onları kaynak sırasıyla tek bir listede birleştirir: liste değeri item'larını, diğer değer kendisini katar. Sonraki satırdaki bir `let`, adı zaten görünür ise en küçük boş sayı 2'den başlayarak eklenerek yeniden adlandırılır (`$x2`), sonraki item'lardaki okumalarıyla birlikte.
5. Bir template kökü ile onun instance'ı aynı key'i taşıyabilir; her yazılmış gövde ayrı bir katmandır ([03-things.md](03-things.md)).

### 7.14 Header

1. `package.dsn`'in ilk satırı byte olarak tam şudur: `desen`, bir boşluk, başında sıfır olmayan onluk major numarası ve bir satır sonu. Grameri seçmeden önce sabit bir mini-reader bu satırı okur.
2. Eksik, bozuk ya da yanlış yerdeki header, ve header'ın üstünde ya da üzerindeki bir yorum D0114'tür.
3. Başka herhangi bir dosyanın ilk kod satırı olarak `desen` D0114'tür.
4. Engine'in çalıştırmadığı bir major D6009'dur ([09-engine-publish-security.md](09-engine-publish-security.md)).

### 7.15 Hole'lar ve boş gövdeler

1. **Hole.** Operand beklenen bir yerdeki `?` bir hole'dur: editor'ün oluşturduğu ama henüz doldurmadığı bir değer. Bir hole şuralarda durabilir:
   - her item konumu ve her ifade başı;
   - bir lvalue, bir thingref;
   - `invoke`, `emit`, `open` ve `navigate`'in hedefi; `reload`, `undo`, `redo`, `clear-history` ve `group-history`'nin operand'ı;
   - bir `data.binding` entry'sinin sağ tarafı;
   - bir type, bir pattern.
2. `?` sadece operand beklenen yerde hole'dur. Tam bir operand'dan sonra koşul operatörüdür: `c ? ? : ?` iki hole'lu bir koşuldur.
3. Belge hole'u o konumda `{ op: hole }` olarak saklar. Hole'lu bir belge normal parse edilir ve yazılır. Checker her hole'u D6203 olarak bildirir; bu publish'i engeller. Hole'ların editor ve preview'daki davranışı [08-document-editor.md](08-document-editor.md)'dedir.
4. **Boş gövdeler.** Gramerdeki her girintili gövde isteğe bağlıdır. Gövdesiz bir thing, type, üye, collection, group, entry ya da sample geçerlidir ve bozulmadan geri yazılır.
5. Yer tutucu bir action (`pass` gibi) yoktur.

### 7.16 Parse hataları

1. Parser şu diagnostic'leri verir:
   - D0 aralığının kodları, bir `structure.parameters` dışı declaration entry'sindeki `bind` hariç; o durumu checker D0118 olarak bildirir;
   - D6002, D6006 ve D6103;
   - D6102'nin bilinmeyen ve tekrar eden manifest item'ları.
2. Parser'ın verdiği her diagnostic dosyası için fatal'dır: dosya belge üretmez ve `desen fmt` onu değiştirmez. Editor'ün böyle bir dosyadaki davranışı [08-document-editor.md](08-document-editor.md)'dedir.
3. **Yazılmış `none` operand'ları.** Belgede isteğe bağlı olan bir alana, parse edilmiş değeri plain `none` olan bir operand yazılırsa D0120 verilir: `else none`, `by none`, `at none`, `key none`, `toggle none in …` ve bir declaration entry'sinde `= none`, parantezli biçimleri dahil. Fix-it operand'ı connector'ıyla birlikte siler; `toggle`'da silmek action'ı değiştireceği için fix-it yoktur.

### 7.17 Tek değer ayrıştırma

Editor ve agent tek bir değeri ya da key'i dosya olmadan ayrıştırır. Bu function'lar bu chapter'daki production'ları kullanır; imzaları [05-expressions-types-functions.md](05-expressions-types-functions.md)'de, editor'deki kullanımları [08-document-editor.md](08-document-editor.md)'dedir.

1. `parse-value(key, source)` bir üye değerini o key'li bir satırın değeri gibi okur (§7.4, §7.5). Tek segmentli bir key bir argument değeri okur.
2. `parse-key(source)` bir `key` okur ve canonical key metnini döndürür (§7.13). Key'i `data.schema`'ya karşı kontrol etmek checker'ın işidir.
3. `parse-expr(source)` tek bir `expr` okur.

---

## 8. Construct → path tablosu

Her construct'ın ve her belge node türünün bir ontology path'i vardır. Bir thing capability'si karşılamayan dil node'ları `data.schema.language.*` altında yayınlanır. Bu tablo, action kelimeleri, action symbol'leri, key'e göre okunan üç key ve keyword kümeleri `data.schema.language` ile yayınlanır ([schema/00-model.md](schema/00-model.md)).

| Yazım | Belgedeki yeri | Path |
|---|---|---|
| `package owner/name` | manifest | `data.schema.language.package` |
| `uses` ve `renames` satırları | manifest bölümleri | `data.schema.language.uses`, `.rename` |
| `type X …`, `type X = T` | type declaration'ı | `data.schema.language.type` |
| contract'ta `data x(…): T` | contract üyesi | `data.async` |
| contract'ta `action x(…): T` | contract üyesi | `network.external` |
| `variables c: T` | collection | `state.variables` |
| `mode a: x \| y` | collection axis'i | `state.mode` |
| `scope`, `group` ve metadata satırları | collection, group ve entry parçaları | `state.variables` |
| `sample m` | sample | `data.schema.language.sample` |
| yorum | note | `data.schema.language.note` |
| `thing n` | Thing | `identity.name` (adı); `structure.children` (child olarak) |
| `structure.screen: true` taşıyan thing | screen tanımının kökü | `navigation.destination` |
| argument satırı `n: v` | `Thing.arguments` | `structure.parameters` |
| `structure.template: true` | property | `structure.template` |
| `structure.instance: t` | property; `t` bir symbol ya da `qualified` | `structure.instance` |
| `structure.parameters: {…}`, `state.local: {…}`, `state.derived: {…}`, `state.persistence: {…}`, `state.history: {…}` | property; `declarations` node'u | aynı path |
| `data.binding: {…}` | property; `declarations` node'u, entry değerleri `member-call` | `data.binding`; değeri `state.external` |
| `events.custom: […]` | property; `event-declarations` node'u | `events.custom` |
| `structure.each: …` | property; `repeat` node'u | `structure.each` |
| `structure.slot: n`, `structure.slot.fill: n` | property | `structure.slot` (group), `structure.slot.placeholder`, `structure.slot.fill` |
| kendini instance eden bir template | — | `structure.recursion` |
| ifade değerli `existence.mounted` ve `existence.visible` | property | `existence.conditional` |
| sonucu `none` olabilen koşullu değer (`? :`, `match`) | property | `responsive.conditional` |
| state entry'sinde `= e` | entry alanı | `state.default` |
| `bind T`; lvalue verilmiş bir bind leaf | entry type'ı; property | `state.binding` |
| bağlı bir source'un `.value`'suna yazma | action | `state.synchronization` |
| `var(c.e)` | `variable` ifadesi | `state.variables` |
| type konumunda `var(c)` | `t-token` type node'u | `state.variables` |
| `state.mode: {…}` | property | `state.mode` |
| bir event key'i | property | event'in path'i |
| `events.on.N`, `events.capture.E`, `events.listen.T.E` | property | `events.on`, `events.capture`, `events.listen` |
| `logic.when(c)`, `logic.when(c, changes)` | property | `logic.when` |
| `network.stream($h)`, `network.response($h)` | property | `network.stream`, `network.response` |
| diğer her property satırı `p: v` | property | `p` |
| action `if … then … else …`; `a ? b : c` | `if` node'u; `cond` ifadesi | `logic.if`, `logic.else` |
| `a ?? b` | `binary` ifadesi | `logic.else` |
| `match`, değerde ya da action slot'unda | `match` ifadesi | `logic.match` |
| `== != < <= > >= in not in` | `binary` | `logic.compare` |
| `and`, `or`, `not` | `binary`, `unary` | `logic.and`, `logic.or`, `logic.not` |
| `+ - * /`, unary `-` | `binary`, `unary` | `logic.calculate` |
| action `let`; `state.derived` entry'leri | `let` node'u; entry | `logic.derive` |
| action `each … do …` | `each` node'u | `logic.each` |
| `after`, `every`, `debounce`, `throttle` | aynı adlı node'lar | `logic.after`, `logic.every`, `logic.debounce`, `logic.throttle` |
| `f(…)`; lambda argument'ı | `call`; `lambda` | `logic.functions.<group>.<name>`; `logic.functions` |
| `emit` | `emit` node'u | `events.emit` |
| `stop`, `prevent` | symbol | `events.propagate`, `events.prevent` |
| `close` | symbol | `actions.close` |
| `set toggle increment add remove show hide focus scroll navigate open copy invoke cancel` | fiilin adını taşıyan node | `actions.<verb>`; `add` ve `remove` ayrı node'lardır |
| `navigate back`; `navigate` ve `open`'ın hedefi | node alanı | `navigation.back`; `navigation.destination` |
| `reload $x` | `reload` node'u | `data.async.reload` |
| `undo $x`, `redo $x` | `undo`, `redo` node'ları | `state.history.undo`, `state.history.redo` |
| `clear-history $x` | `clear-history` node'u | `state.history.clear` |
| `group-history $x by k` | `group-history` node'u | `state.history.group` |
| `invoke system.p(…)` | `invoke` node'u | `actions.invoke`, hedefi `system.p` |
| `$x` okuma | `var` | `data.value` |
| `@name`, `@name[k]`; `@{e}` | `thing`; `thing-id` | `identity.name`; `identity.id` |
| `self`, `parent` | ifade | `structure.children` |
| `event` | ifade | `events.on` (handler'ın payload'u) |
| `r.<path>` | `member` | o capability path'i (runtime okuması) |
| `r.$x` | `state-of` | `state.local` (salt okunur) |
| `r[i]`, `r[f: v]` | `index`, `select` | `data.path` |
| `r[tree f: v]` | `select`, `tree: true` | `data.tree` |
| list literal; record literal | plain değer ya da `list`/`record` | `data.collection`; `data.object` |
| literal, symbol, text | plain değer ya da `text` | `data.value` |
| `alias::name` | `qualified` | bare hâlinin path'i: `data.value`, `structure.instance`'ta `structure.instance` |
| path değeri | plain değer | `data.schema` |
| `?` | `hole` | `data.schema.language.hole` |

---

## 9. Major içinde büyüme

1. **Major 1 boyunca donmuş olanlar:** ifadede ayrılmış kelimeler, built-in type adları (§4.3), symbol member kuralları, escape kümesi E (§5.4), çakışan adlar (`back`, `url`, `else`) ve key'e göre okunan üç key (`data.binding`, `events.custom`, `structure.each`).
2. Bir minor satır başı keyword'ü, connector, birim, escape ve punctuation'ı sadece yeni biçimin önceden parse hatası olduğu yerde ekler. Yeni engine type'ları sadece `desen::Name` olarak eklenir; ayrılmış bir kelimeden kurulan bir type biçimi (`var(c)`) built-in type adlarının listesini değiştirmez.
3. **Action kelimeleri ve function adları** major 1'de tek bir namespace'tir. Hiçbir function bir action kelimesiyle aynı adı taşımaz; bir minor bir action kelimesini sadece o adda bir function yokken ekler.
4. Yeni bir action kelimesi W önceden parse edilen tam iki metnin okunuşunu değiştirir: `W(…)` (bilinmeyen bir function, D2602) ve `W ? a : b` (test olarak bir symbol, D2303). İkisi de her zaman hataydı, bu yüzden geçerli hiçbir belge değişmez. Bu, 2. maddenin tek istisnasıdır.
5. Operand'sız yeni bir action, önceden bir action slot'unda D2707 olan bir symbol olarak eklenir.
6. Bir minor declaration key'lerini diğer ontology entry'leri gibi ekler; parser değişmez (§7.4).
7. Engine kurulurken çalışan `data.schema` lint'i §4.3'ü bozan her enumeration değerini, node adını ve engine type'ını reddeder ([schema/00-model.md](schema/00-model.md)).

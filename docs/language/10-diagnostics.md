---
type: specification
status: current
scope: core
---

# Diagnostics

Hataların ortak kimliğini ve nasıl bildirileceğini tanımlar. Bir kodun anlamı bu tek kaynaktan gelir; engine hangi kodu uyguluyorsa kapsam ve testleri ayrıca doğrular.

Bu bölüm engine'in bir package, tek bir değer ya da çalışan bir tasarım hakkında bildirdiği her şeyin biçimini tanımlar: diagnostic kaydı (`desen::Diagnostic`), fix-it'ler ve düzenlemeleri (`desen::Edit`), hangi aşamanın hangi kodu ürettiği, runtime diagnostic'lerinin teslimi ve language 1'in bütün kodlarının tek registry'si. Bir kodun hangi durumda verildiğini kuralın sahibi olan bölüm söyler; kodun anlamı, seviyesi ve aşaması sadece buradadır.

---

## 1. Genel kurallar

1. **Diagnostic.** Engine'in bir kural ihlalini ya da bir runtime olayını bildirdiği kayıttır: bir kod, bir seviye, bir cümle, bir yer ve fix-it'ler (§2, §3).
2. **Kodlar.**
   - `D` ve dört rakam (`D2406`) derleme zamanı kodudur. Onu parser, checker, deploy check, publish ve DTCG token aktarımı verir (§4).
   - `R` ve dört rakam (`R7004`) runtime kodudur. Onu çalışan engine ve `expand` verir (§5).
3. **Seviyeler.** İki seviye vardır: `error` ve `warning`. Registry'de E ve W diye yazılır.

   | Kodlar | error | warning |
   |---|---|---|
   | D, D45xx hariç | Package geçersizdir ve publish edilemez. Editor düzenlemeye ve preview'a devam eder ([08](08-document-editor.md)). | Package geçerlidir. Hiçbir şeyi engellemez. |
   | D45xx | Deploy check'i başarısız kılar: package o `bindings.json`'ı kullanan app'e release edilmez ([04](04-state-data-contract.md), [09](09-engine-publish-security.md)). Publish'i engellemez. | — |
   | D46xx | Yalnız o `tokens-import` ya da `tokens-export` isteğini reddeder; package değişmez ([02](02-package.md) §8.12). | İstek sürer; uyarı yanıtta bildirilir. |
   | R | Tipik anlamı: bir işlem başarısız oldu ve [07](07-runtime.md)'deki başarısızlık kuralı uygulandı: rollback, schema default'u, mount edilmeme ya da `error` status'ü. Hiçbir şeyi engellemez. | Tipik anlamı: engine bir şeyi yok saydı, atladı ya da ayarladı ve devam etti. Hiçbir şeyi engellemez. |

   R satırı tanım değildir: bir R kodunun etkisi, seviyesinden bağımsız olarak kuralın sahibi olan bölümdedir (§5.4 madde 2). Örneğin R7203 (E) event'i düşürür ve değer sürer; R7208 (W) handle'ı başarısız kılar.

4. **Sabit seviye.** Bir kodun seviyesi registry'dedir. Hiçbir package, manifest, editor, CLI ya da shell ayarı bir kodun seviyesini değiştirmez, onu susturmaz ya da yeni bir kod tanımlamaz.
5. **Tek registry.** §6 language 1'in kodlarının tek listesidir. Diğer bölümler bir kodu sadece numarasıyla anar ve hangi durumda verildiğini söyler.
6. **Yayın.** `data.schema.diagnostics` readout'u ([schema/04](schema/04-state-logic-data.md)) registry'yi yayımlar:
   - her kod için bir kayıt `{ code, severity, message, since }`;
   - sıra: önce D, sonra R kodları, numara sırasıyla;
   - `message` §6'daki anlam metnidir, `since` `"1.0"`'dır;
   - §6.4'teki numaralar yayımlanmaz.
7. **Kararlılık.**
   - Bir kodun numarası, seviyesi ve anlamı bir major içinde değişmez. Bir numara iki anlam taşımaz.
   - Bir minor yeni kod ekleyebilir. Yeni kodun `since`'i o minor'dür ve numarası kendi aralığındaki (§6.1) ilk boş numaradır (§6.4).
   - §6.4'teki numaralar major 1'de hiçbir zaman atanmaz.
   - Yeni bir capability'nin satırları var olan kodları kendi durumları için kullanır. Örneğin yeni bir satırın aralığı dışındaki bir literal D2108'dir.
8. **Dil.** Mesajlar, fix etiketleri ve registry'nin anlam metinleri İngilizcedir. Language 1'de çevrilmiş mesaj yoktur.

---

## 2. Diagnostic kaydı

### 2.1 `desen::Diagnostic`

```
{ code: text, severity: error | warning, message: text, file: text, line: number?, column: number?, end-line: number?, end-column: number?, identity: text?, related: list<{ message: text, file: text, line: number?, column: number?, end-line: number?, end-column: number?, identity: text? }>, fixes: list<{ label: text, edits: list<desen::Edit> }>, task: number?, time: time? }
```

| Alan | Anlamı |
|---|---|
| `code` | registry kodu: `"D2406"`, `"R7004"` |
| `severity` | kodun registry'deki seviyesi |
| `message` | bu olayı anlatan tek cümle (§2.3) |
| `file` | yerin dosyası; dosya yoksa `""` (§2.2) |
| `line`, `column` | yerin başlangıcı (§2.2) |
| `end-line`, `end-column` | yerin bitişi, hariç (§2.2) |
| `identity` | olayın ilgili olduğu node'un identity'si (§2.2) |
| `related` | ilgili diğer yerler ve ipuçları (§2.4) |
| `fixes` | fix-it'ler, tercih sırasıyla; yoksa `[]` (§3) |
| `task`, `time` | runtime diagnostic'lerinde task'ın sıra numarası ve saati (§5.1); diğerlerinde `none` |

**Örnek.** `pages/profile.dsn`'in 4. satırı `  geometry.size.width: $w-1` ise parser şu diagnostic'i verir:

| Alan | Değer |
|---|---|
| `code` | `"D0003"` |
| `severity` | `error` |
| `message` | ``"Write the minus sign with a space on both sides: `$w - 1`."`` |
| `file` | `"pages/profile.dsn"` |
| `line`, `column`, `end-line`, `end-column` | `4`, `26`, `4`, `27` |
| `identity` | `none` |
| `related` | `[]` |
| `fixes` | ``[{ label: "Write `$w - 1`", edits: [{ op: replace-text, target: "pages/profile.dsn", value: " - ", line: 4, column: 26, end-line: 4, end-column: 27 }] }]`` |
| `task`, `time` | `none`, `none` |

### 2.2 Yer

1. **`file`.**
   - Package köküne göre, `/` ayraçlı bir yoldur: `pages/chat-app.dsn`, `assets/images/logo@2x.png`, `package.dsn`.
   - Deploy check kodlarında (D45xx) `"bindings.json"`'dır. Yer, `check`'e verilen `bindings` metnindedir.
   - `parse-expr`, `parse-value`, `parse-key` ve `check-value`'da `""`'dir. Yer, function'a verilen `source` metnindedir ([05](05-expressions-types-functions.md)).
   - Eksik bir dosyayı bildiren diagnostic o dosyanın yolunu taşır ve yer alanları `none`'dır: D6007'de `"package.dsn"`.
   - Hiçbir dosyaya bağlı olmayan bir diagnostic'te `""`'dir ve yer alanları `none`'dır: örneğin R7211 ve R7401.
2. **Satır ve sütun.**
   - `line` ve `column` 1'den başlar.
   - Satırlar LF ile ayrılır. LF'den önceki CR satıra sayılmaz.
   - `column` satır başından Unicode scalar değeri sayar. Tab dahil her karakter 1 sütundur.
   - `end-line` ve `end-column` yerden sonraki ilk karakteri gösterir. Genişliği olmayan bir yerde, eksik bir token ya da dosya sonu gibi, bitiş başlangıca eşittir.
   - Bir diagnostic dört yer alanının ya hepsini ya hiçbirini taşır.
3. **Hangi metin.**
   - Bir parse diagnostic'inin yeri okunan metindedir ve hatalı token'ı gösterir.
   - Bir check diagnostic'inin yeri belgenin canonical metnindedir ([08](08-document-editor.md)) ve kuralın adlandırdığı en küçük node'u gösterir: bir ifade, bir key, bir entry, bir satır ya da bir `thing NAME` satırı. Editor'ün yazdığı ve publish edilmiş her dosya canonical'dır, bu yüzden bu yer diskteki metindir. Canonical olmayan bir dosyada yer onun canonical biçimindedir; node'u `identity` kesin olarak gösterir.
4. **`identity`.**
   - Check diagnostic'lerinde kuralın adlandırdığı node'un belge identity'sidir ([08](08-document-editor.md)): `pages/chat-app.dsn#chat-app/composer/send@label`.
   - Parse diagnostic'lerinde `none`'dır, çünkü parse edilemeyen dosya belge üretmez.
   - Runtime diagnostic'lerinde runtime identity'sidir (§5.1).
   - Deploy check diagnostic'lerinde `none`'dır. Eksik bir entry'de (D4503) contract üyesinin identity'sidir.

### 2.3 Mesaj

1. Tek bir İngilizce cümledir. Büyük harfle başlar, noktayla biter ve satır sonu içermez.
2. Olayın kendi adlarını verir: path'ler, adlar, beklenen ve bulunan type'lar. Kaynak parçaları backtick içinde yazılır.
3. Kodu ve yeri tekrar etmez.
4. Mesajın tam metni kararlı bir arayüz değildir ve bir minor onu yeniden yazabilir. Araçlar `code`'a bakar.

### 2.4 `related`

1. **İkinci yerler.** Anlamı birden fazla yeri adlandıran bir kod diğer yerleri `related`'da, kaynak sırasıyla verir. Her birinin `message`'ı o yerin rolünü söyler.
   - Bir tekrarda ilk yazım: D0106, D1008, D1105, D3403, D3707.
   - Bir eşitlikte iki aday ya da iki kaynak: D1002, D1004, D1602, D2103.
   - Bir döngüde diğer üyeler: D2201, D2408, D2503, D3303.
2. **İpuçları.** Yeri olmayan bir `related` bir ipucudur: `file` `""`'dir, yer alanları ve `identity` `none`'dır. Örnek: D0102'nin bir item içindeki declaration record'u için verdiği "A declaration record is only ever the whole value of a declaration key." ipucu.

### 2.5 Sıra, tekrar ve sonuç diagnostic'leri

1. **Sıra.** `parse-package` ve `check` diagnostic'lerini şu anahtarlarla sıralanmış döndürür: `file` (byte sırası, `""` önce), `line` (`none` önce), `column`, `code`, `identity`, `message`. Aynı girdi her zaman aynı listeyi verir.
2. **Tekrar.** Bütün alanları eşit iki diagnostic bir kez bildirilir.
3. **Parse hataları.**
   - Bir dosyanın parse'ı ilk hatasında durur. Her dosya için en çok bir parse diagnostic'i vardır.
   - Parse edilemeyen dosya belge üretmez ([01](01-syntax.md)). Bu yüzden bir metin hem bir parse kuralını hem bir check kuralını bozuyorsa sadece parse diagnostic'i verilir.
4. **Sonuç diagnostic'leri.** Tek nedeni başka bir error olan bir diagnostic bildirilmez:
   - Çözülemeyen ya da type'lanamayan bir node, onu içeren kontroller için `any` type'ındadır. Bu node'lar şunlardır: bilinmeyen bir ad, path, type, function ya da asset; bir hole; class'ı orada izin verilmeyen bir path. Böyle bir node'a bağlı bir sonucun type'ı da böyledir: bir member'ı ya da index'i, onu içeren bir dal, sol tarafı böyle olan bir `??`, bir operand'ı böyle olan bir aritmetik operatör, formunu ya da type variable'ını böyle bir argument'ın belirlediği bir function çağrısı. [05](05-expressions-types-functions.md) §12 ve §14.3'ün `any`'den sonuç type'ı çıkaran kuralları ona uygulanmaz. Tek nedeni böyle bir node olan diagnostic, D2507 dahil, verilmez.
   - Key'i bilinmeyen (D2102) ya da key olarak izin verilmeyen (D2101, D2104) bir satırın değeri kontrol edilmez.
   - Parse edilemeyen bir dosyanın bildireceği adlar var sayılır. Tek declaration'lı bir dosyada bu ad dosyanın stem'idir. `contract.dsn` ya da `types.dsn` parse edilemediyse o dosyanın namespace grubundaki ([02](02-package.md)) her ad var sayılır. Bu adlara yapılan referanslar diagnostic üretmez ve `any` type'ındadır.
5. **Bağımlılıklar.**
   - Vendor edilmiş ve embedded package'lar kendi major'leriyle parse edilir ve kontrol edilir ([09](09-engine-publish-security.md)). Diagnostic'lerinin `file` alanı host package'ın köküne göredir: `packages/ui/templates/button.dsn`.
   - Bir dependency'nin kullanımıyla ilgili kodlar (D3405, D6107, D6108 gibi) host'un satırında verilir.
   - Çalışan embedded bir package'ın diagnostic'leri host thing'in `structure.package.diagnostics` readout'una gider (§5.2).

### 2.6 Metin ve JSON

CLI'ın `text` ve `json` çıktı biçimleri [09](09-engine-publish-security.md)'dadır. `json` biçimi `list<desen::Diagnostic>`'in JSON'udur.

---

## 3. Fix-it'ler

### 3.1 Fix

Bir fix `{ label: text, edits: list<desen::Edit> }` kaydıdır.

1. `label` İngilizce kısa bir emir cümlesidir: ``Write `$w - 1` ``, ``Rename the file to `home.dsn` ``.
2. `edits` birlikte uygulanan düzenlemelerdir (§3.4).
3. Bir diagnostic'in `fixes` listesi alternatiflerdir, tercih sırasıyla. İlki varsayılan fix'tir.
4. Bir kodun fix'inin ne yaptığını o kuralın sahibi olan bölüm söyler. Fix'i olmayan bir diagnostic'in `fixes`'i `[]`'dir.

### 3.2 `desen::Edit`

```
{ op: replace | remove | insert | rename | replace-text | rename-file | remove-file, target: text, value: any?, field: text?, index: number?, name: text?, line: number?, column: number?, end-line: number?, end-column: number? }
```

| `op` | `target` | Kullanılan alanlar | Etkisi |
|---|---|---|---|
| `replace` | bir node identity'si | `value` | node'u `value` ile değiştirir. `value` node'un belgedeki biçimidir ([08](08-document-editor.md)). |
| `remove` | bir node identity'si | — | node'u siler: bir argument, bir üye, bir entry, bir child thing ya da bir list elemanı. |
| `insert` | bir node identity'si | `field`, `value`; list alanında `index`, map alanında `name` | `value`'yu target'ın `field` alanına ekler. List alanında `index`'e, `index` `none` ise sona ekler. Map alanında `name` key'iyle, canonical sıradaki yerine ekler. |
| `rename` | adlandırılmış bir node'un identity'si | `name` | node'u `name` olarak yeniden adlandırır ve ona yapılan her referansı editor'ün rename'i gibi yeniden yazar ([08](08-document-editor.md)). |
| `replace-text` | bir dosya yolu, ya da tek değer kaynağı için `""` | `line`, `column`, `end-line`, `end-column`, `value` | metnin bu aralığını `value` text'iyle değiştirir. Yer §2.2'deki gibidir. |
| `rename-file` | bir dosya yolu | `name` | dosyanın yolunu `name` yapar. |
| `remove-file` | bir dosya yolu | — | dosyayı siler. |

Bir düzenlemenin kullanmadığı alanlar `none`'dır.

### 3.3 Aşamaya göre düzenlemeler

1. Parse aşamasının fix'leri (§4) sadece `replace-text`, `rename-file` ve `remove-file` kullanır, çünkü parse edilemeyen dosyanın belgesi yoktur.
2. Check aşamasının fix'leri sadece belge düzenlemelerini kullanır: `replace`, `remove`, `insert` ve `rename`.
3. D6201'in fix'i dosyanın bütün metnini canonical metniyle değiştiren tek bir `replace-text`'tir.
4. Deploy check diagnostic'lerinin, D6111'in ve runtime diagnostic'lerinin fix'i yoktur.

### 3.4 Uygulama

1. Bir fix'in düzenlemeleri tek bir değişiklik olarak birlikte uygulanır. Editor bir fix'i tek bir komut ve tek bir undo adımı olarak uygular ([08](08-document-editor.md)).
2. Bir fix'in `replace-text` düzenlemeleri birbiriyle çakışmaz. Yerleri fix'ten önceki metne göredir.
3. Belge düzenlemeleri liste sırasıyla uygulanır. Her biri bir öncekinin sonucuna uygulanır.
4. Uygulanan bir fix kendi diagnostic'ini giderir ve yeni bir parse diagnostic'i üretmez.
5. **Kendiliğinden uygulananlar.** Editor D6101 ve D6202'nin ilk fix'ini her kayıtta kendiliğinden uygular; tasarımcı bu kodları görmez. Başka hiçbir fix kendiliğinden uygulanmaz. `format-package` ve `desen fmt` fix uygulamaz; N(d)'yi yazdıkları için yazdıkları metinde D6202 oluşmaz ([08](08-document-editor.md)).

---

## 4. Aşamalar

Registry'nin "Aşama" sütunu her D kodunu hangi aşamanın verdiğini gösterir.

| Aşama | Üreten | Kodlar |
|---|---|---|
| `parse` | `parse-package`; tek değer için `parse-expr`, `parse-value` ve `parse-key` ([05](05-expressions-types-functions.md)) | D0 aralığı; page placement biçimi için D2406; D6001–D6009; D6102'nin bilinmeyen ve tekrar eden item'ları; D6103; D6301–D6306 |
| `check` | `check`; tek değer için `check-value` ([05](05-expressions-types-functions.md)) | `parse`, `deploy` ve `publish` satırlarında olmayan bütün D kodları, D6204 dahil; D0118, D2406, D6102 ve D6108’in madde 1’deki durumları |
| `deploy` | `bindings` verilmiş `check` ([04](04-state-data-contract.md)) | D4501–D4513 |
| `publish` | publish ([09](09-engine-publish-security.md)) | D6111, D6201; vendor ederken D6108 |
| `tokens` | `tokens-import` ve `tokens-export` ([02](02-package.md) §8.12) | D4601–D4613 |
| `runtime` | çalışan engine; `expand` | R kodları |

1. **İki aşamalı kodlar.**
   - D0118'i parser bir `structure.parameters` entry'si dışındaki type'larda verir. Bir `structure.parameters` dışı declaration entry'sindeki `bind`'ı checker verir ([01](01-syntax.md)).
   - D2406’yı parser page placement noktalarının biçimi ve sonlu sayısal koordinatları için; checker diğer type uyumsuzlukları için verir ([02](02-package.md) §3.1).
   - D6102'yi parser bilinmeyen ve tekrar eden item'lar için, checker eksik ve sırası bozuk item'lar için verir.
   - D6108'i checker vendor edilmiş package'lar için, publish yeni vendor ettiği package'lar için verir ([09](09-engine-publish-security.md)).
2. **`parse-package`** bir dosyanın yolundan ve byte'larından bilinebilen her şeyi bildirir: dosya düzeni, adlar, boyutlar, header ve asset'lerin çözülmesi. Asset'ler okunurken doğrulanır. Parse diagnostic'lerinin hepsi error'dur ve her biri dosyası için fatal'dır ([01](01-syntax.md)).
3. **`check`** belgeden bilinebilen her şeyi bildirir. `check-value` bir değeri package'sız kontrol eder ve ad çözmez ([05](05-expressions-types-functions.md)).
4. **`format-package`** diagnostic döndürmez. Normal biçimi olmayan bir node taşıyan belge için boş `files` ve `lines` döndürür; o node'u `check` D6204 olarak bildirir.
5. **Publish** önce `parse-package` ve `check`'i çalıştırır, sonra kendi kodlarını verir ([09](09-engine-publish-security.md)).
6. **`expand`** her `desen::CanvasNode`'un `diagnostics` listesine kaynak node'unun check diagnostic'lerini ve o node değerlendirilirken oluşan runtime diagnostic'lerini koyar ([08](08-document-editor.md)).
7. **Editor** her komuttan sonra checker'ı çalıştırır ve diagnostic'leri ilgili satırlarda gösterir. Check error'u taşıyan bir satırın preview'daki durumu [08](08-document-editor.md)'dedir.

---

## 5. Runtime diagnostic'leri

### 5.1 Alanlar

1. `code` bir R kodudur. `fixes` her zaman `[]`'dir.
2. `task` diagnostic'in oluştuğu task'ın sıra numarasıdır: running package'ın `launch` task'ı 1'dir ve sonraki her task bir öncekinden bir fazladır ([07](07-runtime.md)). `time` o task'ın enjekte edilen saatidir. Bir task dışında oluşan bir diagnostic'te, örneğin yüklemede ya da `expand`'da, ikisi de `none`'dır.
3. `identity` runtime identity'sidir: belge identity'si, her `each` copy'si için `[key]` ve template içleri için instance'ın identity'sinin devamı ([08](08-document-editor.md)). Bir thing'e bağlı olmayan bir olayda `none`'dır.
4. `file` ve yer, runtime identity'nin kaynağı olan belge node'unun canonical metindeki yeridir. Bir template'in içindeki satır için bu yer template dosyasındadır. Kaynağı olmayan bir olayda §2.2'deki gibi `""` ve `none`'dır.
5. `message` olayın değerlerini adlandırır: başarısız olan satırın key'i, bulunan değer, aşılan limit.

### 5.2 Teslim

1. **Shell.** Core, bir tick'te oluşan runtime diagnostic'lerini o tick'in `diagnostics` çıktısıyla shell'e verir ([09](09-engine-publish-security.md)).
   - Development shell'leri ve editor'ün preview'ı onları gösterir ([08](08-document-editor.md)).
   - Production shell'leri onları atabilir.
   - Hiçbir shell onları son kullanıcıya göstermez. Son kullanıcı sadece tasarlanmış status'leri ve default'ları görür ([07](07-runtime.md)).
2. **Embedded package'lar.** Embedded bir package'ın check ve runtime diagnostic'leri host thing'in `structure.package.diagnostics` readout'una gider ([schema/05](schema/05-motion-responsive-system-structure.md)). `file` alanları embedded package'ın köküne göredir. Host'un diagnostic kanalına gitmezler.
3. **Headless çalıştırmalar** aynı kayıtları aynı sırayla alır.

### 5.3 Sıra, tekrar ve limit

1. Runtime diagnostic'leri oluştukları sırayla teslim edilir.
2. Aynı `code` ve aynı `identity`'li bir runtime diagnostic'i bir task içinde en çok bir kez bildirilir.
3. Bir frame'de bildirilen runtime diagnostic'lerinin sayısı DIAGNOSTICS_PER_FRAME'i ([07](07-runtime.md)) aşmaz. Limite ulaşıldığında R7211 bir kez bildirilir ve o frame'in geri kalan runtime diagnostic'leri atılır.
4. Bu limit `expand`'ın `diagnostics` listelerine uygulanmaz.

### 5.4 Davranış

1. Bir diagnostic'i bildirmek davranışı değiştirmez: state yazmaz, task başlatmaz ve bir savepoint'in parçası değildir. Geri alınan bir savepoint'in nedeni yine bildirilir.
2. Bir R kodunun seviyesi olayın [07](07-runtime.md)'deki etkisini belirlemez; etkiyi kuralın sahibi olan bölüm tanımlar.

---

## 6. Registry

### 6.1 Aralıklar

| Aralık | Konu |
|---|---|
| D00xx | karakterler ve token'lar |
| D01xx | gramer |
| D10xx | adlar ve referanslar |
| D11xx | `.$` okumaları, `bind` aliasing'i, variable referansları, namespace'ler, dependency adları, asset'ler |
| D16xx | custom event adları ve copy key'leri |
| D21xx | path'ler ve `data.schema` |
| D22xx | variable'lar ve mode'lar |
| D23xx | optional'lar, koşul testleri, `match`, `event` |
| D24xx | type'lar |
| D25xx | operatörler ve ifadeler |
| D26xx | function'lar |
| D27xx | key argument'ları, action'lar ve yazma hedefleri |
| D30xx | thing'ler, template'ler, instance'lar, parameter'lar |
| D31xx | state declaration'ları |
| D32xx | görünürlük action'ları |
| D33xx | slot'lar, tekrar, recursion, boş değerler |
| D34xx | screen'ler, route'lar, embedded package'lar |
| D35xx | pagination |
| D36xx | custom event payload'ları, handle key'leri, gesture |
| D37xx | handler key'leri ve propagation |
| D38xx | `structure.example` |
| D40xx | contract |
| D41xx | sample'lar |
| D45xx | `bindings.json` (deploy check) |
| D46xx | DTCG token dosyaları (`tokens-import`, `tokens-export`) |
| D50xx | accessibility |
| D60xx | package dosyaları |
| D61xx | manifest ve dependency'ler |
| D62xx | canonical biçim ve hole'lar |
| D63xx | asset'ler |
| R70xx | değerlendirme |
| R71xx | effect'ler |
| R72xx | limitler |
| R73xx | contract I/O |
| R74xx | package yükleme |

### 6.2 Derleme zamanı kodları

"Anlam" sütunu `data.schema.diagnostics`'in `message` metnidir. Anlam metinlerindeki "constant" [05](05-expressions-types-functions.md) §5.9'daki sabittir; sabit argument'lı saf bir function çağrısı, örneğin `time("2026-01-01T00:00:00Z")`, de sabittir. Checker sabitleri değerlendirir: her çalışmada başarısız olan bir sabit çağrı D2605'tir.

| Kod | Seviye | Aşama | Anlam |
|---|---|---|---|
| D0001 | E | parse | A tab character. |
| D0002 | E | parse | A comment inside brackets or inside an interpolation. |
| D0003 | E | parse | Wrong spacing around `-`. |
| D0004 | E | parse | An unknown unit suffix, including `turn`. |
| D0005 | E | parse | Indentation that is not the enclosing level + 2, or an indented first line. |
| D0006 | E | parse | A dedent to a column that matches no open level. |
| D0007 | E | parse | An unclosed or mismatched bracket. |
| D0008 | E | parse | A malformed number. |
| D0009 | E | parse | Nesting of indentation, brackets and expressions deeper than 128. |
| D0010 | E | parse | Invalid UTF-8, or a byte-order mark outside a text literal. |
| D0011 | E | parse | A forbidden character: a lone CR, a non-ASCII or control character outside texts and comments, or a character of the escaped set in a comment. |
| D0012 | E | parse | An unexpected ASCII character, or `@` or `$` not followed by its token. |
| D0013 | E | parse | A malformed color literal. |
| D0014 | E | parse | An unterminated text or interpolation. |
| D0015 | E | parse | An unknown or invalid escape. |
| D0016 | E | parse | An unescaped `}` in a text. |
| D0017 | E | parse | `"`, `//` or an empty `{}` inside an interpolation. |
| D0018 | E | parse | `"""`: text blocks are not part of language 1. |
| D0101 | E | parse | A chained comparison. |
| D0102 | E | parse | An unexpected token, including a space next to `.` in a path, a `var()` argument other than `collection.` and an entry path (02 §8.4), including an `alias::` prefix, a scope path of a single NAME (02 §8.10), `??` after a type, anything but a line end after `thing NAME`, arguments on `data.binding`, `events.custom` or `structure.each`, a `data.binding` entry that is not `$n = member(args)` or `$n = ?`, a record literal inside an item whose first token is a VAR, an empty key argument list `()`, and a `?` in a key argument. |
| D0103 | E | parse | A line head that needs `:`: a path followed by a line end or by anything but `:` or `(`, or a one-segment line head followed by anything but `:`. |
| D0104 | E | parse | An `else` that follows no `if … then` item. |
| D0105 | E | parse | A line that is not allowed in this body, including the heads `if`, `else`, `when`, `on` and `slot` followed by anything but `:`, and `template NAME` at the head of a thing file. |
| D0106 | E | parse | A name or key written twice where the document keeps one: an argument or canonical property key of a thing, an entry of a declaration value, an option of a member or sample, a field of a type, an entry or per-mode line of a collection, a metadata line of a collection, group or entry or one extension key among them (02 §8.11), a group or a scope path of a collection (02 §8.10), a `uses` alias, a key of a record literal, or a named argument of a contract call or `invoke`. |
| D0107 | E | parse | A postfix after a bare name, or a qualified path used as a value. |
| D0108 | E | parse | A named argument in a function call. |
| D0109 | E | parse | A misplaced or malformed lambda. |
| D0110 | E | parse | `>=` closing a type argument list. |
| D0111 | E | parse | An interpolated text where a plain text is required. |
| D0112 | E | parse | A `toggle` operand that is not an lvalue. |
| D0114 | E | parse | A missing, malformed or misplaced `desen N` header, a comment on or before it, or a header in a file other than `package.dsn`. |
| D0116 | E | parse | A generic type without its type argument. |
| D0118 | E | parse, check | `bind` anywhere but the top of a `structure.parameters` entry type. |
| D0119 | E | parse | An indented line under a line that cannot own a body. |
| D0120 | E | parse | A written operand whose value is `none` in a field the document keeps optional: `else none`, `by none`, `at none`, `key none`, `toggle none in …`, or `= none` in a declaration entry. |
| D1001 | E | check | A declaration, `let`, action `each` alias, `structure.each` alias or lambda parameter that reuses a visible name. |
| D1002 | E | check | An `@name` that resolves to two things at the same distance. |
| D1003 | E | check | A reference into a repeated thing from outside it without copy keys, including an `events.listen` key. |
| D1004 | E | check | A bare name with more than one candidate: a symbol member and an asset, or assets of different kinds. `structure.instance` and a manifest `entry` have one candidate kind only, a template or a screen. |
| D1005 | E | check | A reserved or conflicting name: `_` as a name, symbol member, record field or value outside patterns and the last guard arm; a reserved word, a built-in type name, `bind` or an uppercase-initial word as a symbol member, mode name, screen, template, asset or font family name; a declared `$item` or `$index`, except `$item` as the element alias and `$index` as the index alias in the `as` of a `structure.each`; a screen or template named `back`, `url` or `else`; a custom event named `else`. |
| D1006 | E | check | A `$x` that resolves to no declaration. |
| D1007 | E | check | An `@name` that resolves to no thing, or a page placement key that names no top-level thing of that page. |
| D1008 | E | check | Two sibling things with the same name. |
| D1101 | E | check | A `.$name` read whose receiver is not an `@name` or `@name[k…]` resolved statically in the same file. |
| D1102 | E | check | A `.$name` read of a declaration not written on that thing in that file. |
| D1103 | E | check | Two `bind` arguments of one instance that are the same lvalue, or one a prefix of the other. |
| D1104 | E | check | A `var()` that names an unknown collection or entry. |
| D1105 | E | check | A duplicate name within a namespace group. |
| D1106 | E | check | An `alias::` that names no direct dependency. |
| D1107 | E | check | An unknown asset. |
| D1601 | E | check | `events.on.N`, `events.capture.N` or `events.listen.T.N`: no custom event N resolves. |
| D1602 | E | check | `events.on.N`, `events.capture.N` or `events.listen.T.N`: N resolves to more than one declaration among the descendants. |
| D1603 | E | check | `emit N`: N resolves neither on the thing (on an instance, including its template's interface) nor on a lexical ancestor in its file. |
| D1605 | E | check | The number of copy keys in `@name[k…]` does not match the repeated things crossed. |
| D2101 | E | check | A record literal on a group or alias, or any value on a group that has neither a shorthand nor a composite type. |
| D2102 | E | check | An unknown path, including `<leaf>.<field>` forms, removed paths, physical sides, symbol entries used as paths and unknown request paths. |
| D2103 | E | check | Two lines of one layer, or two keys of one literal map, with equal coverage that set the same leaf. |
| D2104 | E | check | A path used where its class does not allow it. |
| D2105 | W | check | A line or action that provably has no effect, including a `let` whose name is never read; a line or argument whose value is a constant equal to the default it replaces (the schema default, a lower layer's value or the parameter's default) is never one, because explicit pinning is intentional. |
| D2106 | E | check | A key of a literal path map or `structure.spread` map, a keyframe key or a `motion.transition.properties` entry that is not allowed, or a literal value in such a map that does not fit its key. |
| D2107 | E | check | A bind leaf given an lvalue whose type is not exactly the leaf's type. |
| D2108 | E | check | A constant that breaks a schema format or range: a key name, chord, input mask, SVG path data or non-`https` URL; a stop or keyframe `at`; unsorted literal keyframes; an easing `x1` or `x2`; a `%` part on a `px only` row; any literal, or `var()` in some mode, outside a row's range. |
| D2109 | E | check | `geometry.position.anchor.to` naming the thing itself or one of its descendants. |
| D2110 | E | check | A static leaf set through `structure.spread` or by a value that is not a constant. |
| D2111 | E | check | A record literal on a non-record leaf whose keys name sibling leaves. |
| D2112 | E | check | `none` as the whole value of a property or argument line. |
| D2113 | W | check | A literal `structure.spread` map that has entries and whose values are all constants: property lines written as data, which belong on the thing as its own lines. |
| D2114 | W | check | A key of a literal `structure.spread` map that never applies, because lines of the same layer whose value is never `none` set every leaf it covers. |
| D2201 | E | check | A variable cycle. |
| D2202 | E | check | One axis declared with different modes within one package. |
| D2203 | E | check | A collection type that is not allowed. |
| D2204 | E | check | A mode name written twice in an axis. |
| D2205 | E | check | Mode lines missing, extra or out of order, or a per-mode entry in a collection without an axis. |
| D2207 | W | check | A `state.mode` key that names no declared axis. |
| D2208 | W | check | A literal mode value that is not declared for its axis. |
| D2209 | E | check | A variable entry value that is not a constant. |
| D2210 | E | check | A value on a line a strict collection's scope covers that is not one of the strict collections' tokens: a literal, another collection's token, a computed value or a read of a parameter or state not typed `var(c)` with a strict `c`. |
| D2301 | E | check | An optional value where a non-optional one is required. |
| D2302 | E | check | An expression `match` that is not exhaustive and has no `_`, or a guard match whose last arm is not `_`. |
| D2303 | E | check | An invalid test type: `boolean?`, or a type that is neither boolean, optional nor `any`. |
| D2304 | E | check | A presence test used as an operand of `and`, `or` or `not`. |
| D2305 | W | check | An action `match` on a finite subject that is not exhaustive and has no `_`. |
| D2306 | W | check | An unreachable `match` arm. |
| D2307 | E | check | A pattern that does not fit the subject. |
| D2308 | W | check | `??` on a non-optional left side, or `== none` or `!= none` on a non-optional value. |
| D2309 | E | check | `event` read where there is no payload. |
| D2401 | E | check | An extra field in a record literal checked against a record type. |
| D2402 | E | check | A wrong number of type arguments, or `stream`, `none` or `desen::Flex` in a position that does not allow it. |
| D2403 | E | check | No common type for branches, arms or list items. |
| D2404 | E | check | Union members that are not kind-disjoint, are duplicated, or include `any`. |
| D2405 | E | check | An unknown type name, or a `desen::` name outside a type. |
| D2406 | E | parse, check | A value not assignable to the expected type, including an unknown symbol member, a token of the wrong type, a declaration value on a key that is not a declaration key, any other value on a declaration key, and an `fr` value outside a Track; a page placement point with missing, non-number or non-finite coordinates. |
| D2407 | E | check | A record literal without a required field. |
| D2408 | E | check | A recursive type cycle that does not pass through `list`, `map` or `?`, or a type alias cycle. |
| D2409 | E | check | A `key` that names a missing, optional or non-scalar field. |
| D2410 | E | check | A type in a place that does not allow it, including non-storable persisted types, unsupported history snapshot types, forbidden `bind` types and the type `action` anywhere in source. |
| D2411 | E | check | A `state.local` entry without a type whose default is not a scalar literal. |
| D2412 | E | check | A PATH or TEXT key in a record-typed literal. |
| D2501 | E | check | An operator or `increment` applied to operand types it does not accept, or an `increment` of a time or duration without `by`. |
| D2502 | E | check | A comparison or membership test between types that cannot overlap. |
| D2503 | E | check | A static dependency cycle between properties or derived states. |
| D2504 | E | check | An interpolated value whose type cannot be interpolated. |
| D2505 | E | check | An invalid member access: an unknown field, `.$` on a non-thing or `any`, an uncalled parameterized readout or payload field, or a call on something that cannot be called. |
| D2506 | E | check | An invalid index or select: the wrong index type, an index on text, a select field the element type lacks, a select on a map, or a native token path that is invalid or cannot be proven present in every reachable mode. |
| D2507 | E | check | An operator with two `any` operands and no expected type. |
| D2508 | E | check | `uid()`, or `now()` without a step, in a reactive position. |
| D2509 | E | check | An uppercase-initial bare word used as a value. |
| D2601 | E | check | No overload accepts these arguments. |
| D2602 | E | check | An unknown function. |
| D2603 | E | check | A `lit` argument that is not a literal symbol. |
| D2604 | E | check | A lambda for a parameter that is not a function, or a lambda of the wrong arity. |
| D2605 | E | check | A call whose constant arguments make it fail at every run. |
| D2701 | E | check | A key argument of the wrong form: an event filter that is not a literal of the declared type, a missing required key argument, more arguments than the key takes, arguments on a key that takes none, or a second `logic.when` argument other than `changes`. |
| D2704 | E | check | `[tree f: v]` applied to a value that is not a tree type. |
| D2705 | E | check | A `copy` operand of a type that cannot be copied. |
| D2706 | E | check | A write to a target that cannot be written: a derived state, a parameter without `bind`, a `let` local, a source itself or its `status`, `error`, `more`, `reloading` or `paging`, or a `source` or `handle` parameter. |
| D2707 | E | check | An action where a value is required; in an action slot, an item that is not an action, `prevent`, `stop`, `close`, a `match`, a list or a hole; a list directly inside an action list; or a right side of `set` or `let` that is an action other than `invoke`, `after` or `every`. |
| D3001 | E | check | A required parameter without a value: an instance argument, a field of a `navigate` or `open` record, or an argument of a system request. |
| D3002 | E | check | A `bind` argument that is not an lvalue of the exact type, covariant `bind symbol` and `bind any` excepted. |
| D3003 | E | check | `structure.slot.fill` on a thing not written directly in an instance body, a fill that names no placeholder of the template, or an unmarked fill when the template has no `default` placeholder. |
| D3004 | E | check | `existence.mounted` reads a declaration of the thing itself other than its `structure.each` aliases, `self`, or an `@name` that resolves to the thing or a descendant; or an instance argument reads the instance's own `state.local`, `state.derived` or `data.binding` declaration. |
| D3006 | E | check | A screen or contract member referenced outside a screen file. |
| D3007 | E | check | `state.persistence` outside a screen file. |
| D3008 | E | check | `structure.parameters` or `events.custom` on an instance. |
| D3009 | E | check | An argument line on a thing without `structure.instance`, or an argument, `navigate` or `open` record field, or system request argument that names no parameter. |
| D3010 | E | check | A parameter without a type, with a default that is not a constant, or with an optional type and a default. |
| D3011 | E | check | `bind` on a screen parameter. |
| D3012 | E | check | `existence.mounted` on a screen root. |
| D3013 | E | check | `structure.screen: true` outside a page root; `structure.template: true` outside a template file root, a template root without that flag, or both roles on one thing. |
| D3014 | E | check | `structure.instance` that names no template, or that sits on a thing marked as a screen or template. |
| D3015 | E | check | `structure.parameters` on a thing that is neither a marked template or screen nor an instance. |
| D3016 | E | check | A parameter's default or a constant argument outside the parameter's `range`, a `var()` outside it in some mode included. |
| D3017 | E | check | A parameter `range` that is not a clamping range of schema/00 §13.1 (`a..b`, `≥ a`, `≤ b`, `integer`, `px`, joined by commas) or that sits on a type that is not numeric. |
| D3101 | E | check | A `state.history` entry that is not a `state.local` of the same thing. |
| D3102 | E | check | A `state.persistence` entry that is not a `state.local` of the same thing. |
| D3103 | E | check | A persistence key that is missing, malformed or used twice in the package. |
| D3104 | E | check | A `state.local` entry with no default and a non-optional type. |
| D3105 | E | check | A `state.derived` entry without `=`. |
| D3110 | E | check | A declaration entry that does not fit its key's entry form: a part the key does not allow, or a missing required part that has no code of its own. |
| D3112 | E | check | An `undo`, `redo`, `clear-history` or `group-history` target that is in no `state.history` value. |
| D3113 | E | check | A `state.local` default that reads a later entry of the same value, directly or through a derived state. |
| D3201 | E | check | `show` or `hide` of a thing whose visibility is computed, known statically. |
| D3301 | E | check | A slot placeholder outside a template subtree, or a placeholder name used twice in one template. |
| D3302 | E | check | `structure.each` without a `key` while its elements have no default key, or `structure.each` on a thing marked as a screen or template. |
| D3303 | E | check | A cycle of templates placing each other that passes through no guarded instance. |
| D3304 | W | check | An explicit `structure.each` key equal to the default key. |
| D3306 | W | check | An empty declaration value, event list or action list that has no effect; an empty list as a match arm value is allowed. |
| D3307 | E | check | A slot placeholder on an instance root. |
| D3308 | E | check | A slot placeholder on or under a `structure.each` inside its template. |
| D3309 | E | check | `structure.slot.fill: default` written explicitly. |
| D3401 | E | check | `navigation.route`, `navigation.transition` or `system.window.title` on a thing that is not a screen root. |
| D3402 | E | check | A route that names an undeclared parameter, or one whose type cannot come from a URL. |
| D3403 | E | check | Two identical route patterns, or more than one `"*"`. |
| D3404 | E | check | A `navigation.route` or text `structure.package.source` that is not a literal. |
| D3405 | E | check | A `structure.package.entry` that is not valid for its source. |
| D3406 | E | check | `structure.package` on a thing with children, `content.*`, `structure.instance` or a slot placeholder. |
| D3501 | E | check | A `data.pagination.source` that is not a paginated `data.binding` entry or a `source<list<T>>` parameter. |
| D3601 | E | check | A custom event payload type that is not a record. |
| D3602 | E | check | A `network.stream` or `network.response` key whose argument is not a VAR naming a visible value of a handle type. |
| D3603 | W | check | A gesture-gated action or request in a value that never runs in a gesture chain. |
| D3701 | E | check | `stop` outside the value of a handler key for a bubbling event, or inside a deferred body. |
| D3702 | E | check | `prevent` outside the value of a handler key for an event with built-in behaviors, or inside a deferred body. |
| D3703 | E | check | `events.capture.E` for an event E that does not bubble. |
| D3704 | E | check | `network.stream($h)` where `$h` is not a stream handle. |
| D3705 | E | check | `scroll X to T` where T is statically not a descendant of X. |
| D3706 | W | check | A trailing key argument equal to its declared default. |
| D3707 | E | check | Two handler keys of one layer of a thing that select the same event with the same filters once defaults are filled in. |
| D3801 | E | check | `structure.example` on a thing that is not the root of a template or screen file. |
| D3804 | W | check | A template or screen root with a required parameter that one of its examples, or the single drawing of a root without examples, gives no value and whose type has no zero value; that drawing shows the root without children. |
| D3805 | E | check | Two examples of one root with the same name. |
| D3806 | W | check | An example key the page cannot apply: a path that names no thing written in the page file (a step with a copy key on a thing without `structure.each`, or without one on a thing with it, included), or a state that is not a `state.local` entry written on that thing; the canvas ignores it. |
| D4001 | E | check | An unreachable type in `contract.dsn`. |
| D4002 | E | check | A contract member that uses a type from `types.dsn`. |
| D4003 | E | check | A duplicate contract parameter. |
| D4004 | E | check | A contract type that is not allowed: not JSON-mappable, containing `bind`, `thing`, handles, sources, `expr` or assets, a misplaced `stream` or `none`, or a forbidden contract union; and a `var(c)` type in a contract, in `types.dsn` or in a custom event payload (05 §3.4). |
| D4005 | E | check | An invalid member option: `false`, an unknown option, or an option on a member that does not take it, including a declared error kind that is a built-in kind. |
| D4006 | E | check | A contract type that references a dependency type. |
| D4008 | W | check | A contract member whose whole result type is `any`; the design reads its fields dynamically. |
| D4009 | E | check | A `data.binding` entry that names no `data` member, or an `invoke` that names no `action` member. |
| D4010 | E | check | Named arguments of a contract call that do not match the member: an unknown name, or a missing parameter whose type is not optional. |
| D4101 | E | check | An invalid sample option: an unknown option, one that does not fit the member, `value` together with `pages`, or an `error.kind` that is neither declared nor built-in. |
| D4102 | E | check | A sample expression that reads a `$` name other than `$arguments`, or reads `@`, `self`, `parent`, `event` or `var()`. |
| D4103 | W | check | A used member has no sample. |
| D4104 | E | check | A sample that names no contract member. |
| D4501 | E | deploy | `bindings.json`: invalid JSON, an unknown key, a wrong value type, or a relative path without `api`. |
| D4502 | E | deploy | `bindings.json`: `package` differs from the manifest. |
| D4503 | E | deploy | `bindings.json`: a used member has no entry, or an entry has a gap. |
| D4504 | E | deploy | `bindings.json`: an entry in the wrong section for its member kind. |
| D4505 | E | deploy | `bindings.json`: invalid `params` or placement, such as a record in the query or a non-scalar path parameter. |
| D4506 | E | deploy | `bindings.json`: `stream` missing for a stream result, present for another, or a `websocket` entry whose method is not `get`. |
| D4507 | E | deploy | `bindings.json`: `page` missing for a paginated member, present for another, or incomplete. |
| D4508 | E | deploy | `bindings.json`: `multipart` with a method or parameters that do not allow it. |
| D4509 | E | deploy | `bindings.json`: an `errors` map that misses a declared kind or repeats a status. |
| D4510 | E | deploy | `bindings.json`: `refreshes` names something that is not a data member. |
| D4511 | E | deploy | `bindings.json`: invalid `credentials`, `store` or `clear`. |
| D4512 | E | deploy | `bindings.json`: a URL that is not `https`, where `http` is allowed only for localhost. |
| D4513 | E | deploy | `bindings.json`: an invalid JSON Pointer. |
| D4601 | E | tokens | DTCG file: not UTF-8, invalid JSON, or a member name repeated in one object. |
| D4602 | E | tokens | DTCG structure: an invalid name, a token with children, an unknown `$` property or `$type`, a type that cannot be determined, or metadata of the wrong kind. |
| D4603 | E | tokens | DTCG value that does not match its type: shape, unit, range, a missing or extra composite field, or a `run.desen` source that does not equal its `$value`. |
| D4604 | E | tokens | DTCG reference that is malformed, names nothing or a group, has the wrong type, is in a cycle, or a bad `$extends`, including a group that contains itself through its base. |
| D4605 | E | tokens | DTCG resolver document or resolution input that is invalid. |
| D4606 | E | tokens | DTCG name that is not a Desen collection, group, entry, axis or mode name. |
| D4607 | E | tokens | DTCG value Desen does not represent: `rem`, a colour space other than sRGB, a `none` component, or a reference to a part of a value. |
| D4608 | E | tokens | DTCG structure Desen does not represent, such as `$root` or a root `$extends`. |
| D4609 | E | tokens | DTCG import that conflicts with the destination package. |
| D4610 | W | tokens | DTCG colour rounded to 8 bits per channel, or a `hex` that differs from its components. |
| D4611 | W | tokens | DTCG information an import drops, such as a resolver modifier with one context. |
| D4612 | E | tokens | Collection or entry with no DTCG form (export). |
| D4613 | W | tokens | Collection skipped by an export of all collections. |
| D5001 | W | check | An `@{e}` in an `accessibility.relations` value whose `e` folds to a constant text for the checked screen thing, instance or standalone template names an `identity.id` that no thing of the package can have. |
| D5002 | W | check | A focusable or interactive thing without an accessible name. |
| D5003 | W | check | A thing with the role `tab` without `accessibility.relations.controls`. |
| D5004 | W | check | A focusable thing inside `accessibility.semantics.hidden`. |
| D5005 | W | check | A motion that moves, while no expression of the package reads `reduced-motion`. |
| D5006 | W | check | A thing with a `click`, `press` or `double-click` handler that no keyboard can reach. |
| D6001 | E | parse | An unknown file or folder. |
| D6002 | E | parse | A misplaced declaration, or a second declaration in a one-declaration file. |
| D6003 | E | parse | A package font folder named `sans`, `mono` or `emoji`. |
| D6004 | E | parse | A declared name that differs from its file stem. |
| D6005 | E | parse | A name that collides under case folding, is a reserved device name, or is longer than 64 characters. |
| D6006 | E | parse | An empty or comment-only `.dsn` file; `page NAME` with no things is not empty. |
| D6007 | E | parse | `package.dsn` is missing. |
| D6008 | E | parse | A file or package size limit is exceeded. |
| D6009 | E | parse | A language major that this engine does not run. |
| D6101 | E | check | A stale `engine` value. |
| D6102 | E | parse, check | A manifest item that is unknown, repeated, out of order or missing. |
| D6103 | E | parse | A malformed owner or name. |
| D6104 | E | check | A malformed `version`. |
| D6105 | E | check | An `engine` major that differs from `desen N`. |
| D6106 | E | check | An `entry` that is not a screen, or whose screen has required parameters. |
| D6107 | E | check | An invalid `uses` alias or pin: a malformed pin, the alias `desen`, or one `owner/name` pinned twice. |
| D6108 | E | check, publish | A dependency that is not a library, is more than one major old, or nests deeper than 8. |
| D6110 | E | check | An invalid rename. |
| D6111 | E | publish | Vendored content that differs from the registry, or a pin without its folder. |
| D6112 | E | check | A published or imported library with screens, contract members, `contract.dsn` or samples. An entry-less editable draft is allowed. |
| D6201 | E | publish | Text that is not canonical. |
| D6202 | W | check | A document node that is not in normal form. |
| D6203 | E | check | An unfilled hole `?`. |
| D6204 | E | check | A document node that has no normal form. |
| D6301 | E | parse | An SVG outside the subset. |
| D6302 | E | parse | An unsupported or corrupt PNG or JPEG. |
| D6303 | E | parse | Image dimensions over the limit. |
| D6304 | E | parse | Inconsistent density variants. |
| D6305 | E | parse | An unsupported font format. |
| D6306 | E | parse | An invalid font file name or family. |
| D6307 | W | check | An unused asset. |

### 6.3 Runtime kodları

Bütün R kodlarının aşaması `runtime`'dır.

| Kod | Seviye | Anlam |
|---|---|---|
| R7001 | W | An `@{}` or relation lookup found two candidates at the same distance; the first in pre-order was used. |
| R7002 | E | A write target is missing: an index out of range or not an integer, a selector with no match, a missing intermediate value, `add … at` out of range, a key rename to an existing key, a missing path in `put`, `merge` or `tree-insert`, or a runtime bind target that overlaps or cannot be disambiguated from another argument in the same host cell; the savepoint rolls back. |
| R7003 | W | A duplicate `each` key; later items are not mounted. |
| R7004 | E | An arithmetic failure: division by zero, a non-finite result, a time out of range, lengths that cannot be compared, or a `%` part where only px is allowed. |
| R7005 | E | A function, action or request argument outside its domain. |
| R7006 | E | A value does not fit its type at runtime: a failed `any` or asset cast, a `put` or `merge` result, a `fill` value, `format-json`, a covariant `bind` write, or a bind-parameter value. |
| R7007 | E | A value size limit was exceeded: the entries of a list or map, or the code points of a text. |
| R7008 | E | A runtime value or JSON nests deeper than the nesting limit. |
| R7009 | W | A stored value did not decode, references a missing asset, or no longer fits its type; the default was used. |
| R7010 | E | An evaluation depends on its own value. |
| R7011 | E | A capability read, `.parent` or space argument went through a detached, missing or never laid out thing. |
| R7012 | E | A `bind` parameter's lvalue does not resolve on read and the type is not optional. |
| R7013 | E | A local default failed and its type has no zero value; the thing was not mounted. |
| R7014 | W | A persistence write held a value that cannot be stored; it was not written. |
| R7015 | W | A runtime path-map, spread or `expand` entry was skipped: an unknown or disallowed key, a value that does not fit, or an `expr` or function value. |
| R7016 | W | Two runtime map keys of equal coverage set the same leaf; the later key won. |
| R7017 | W | An anchor cycle; the things in it were placed unanchored. |
| R7101 | W | A deep link matched no route. |
| R7102 | W | A gesture-gated effect ran outside a gesture chain, an `open url` scheme is not allowed, an embedded package's system request was denied, or `system.file.save` was given a URL outside the `media` origins. |
| R7103 | W | A `scroll` target does not scroll. |
| R7104 | W | A `focus`, `scroll`, `show` or `hide` target was `none` or unmounted, or had nothing focusable. |
| R7105 | W | `close` ran outside an overlay layer. |
| R7106 | W | `show` or `hide` targeted a thing whose visibility is computed. |
| R7107 | W | `scroll … to` named a thing that is not a descendant of the scroller. |
| R7108 | W | A deferred `copy` of a handle wrote nothing. |
| R7201 | E | The VM step budget was exceeded. |
| R7202 | E | The follow-up transaction budget of a task was exceeded. |
| R7203 | E | The emit depth was exceeded; the event was dropped. |
| R7204 | E | The template recursion depth was exceeded; the instance was not mounted. |
| R7205 | W | Layout feedback, layout passes or sync steps, carried over to the next frame. |
| R7206 | E | The live state size limit was exceeded; the transaction rolled back. |
| R7207 | W | The persistence quota was exceeded; the stored value was kept. |
| R7208 | W | Too many requests were in flight; the handle failed. |
| R7209 | E | Too many active timers; the action failed and its savepoint rolled back. |
| R7210 | W | The navigation stack limit was reached; the bottom destination was removed. |
| R7211 | W | Further runtime diagnostics in this frame were suppressed. |
| R7212 | W | The overlay layer limit was reached; `open` was ignored. |
| R7213 | E | The embedding depth limit was exceeded; the embedded package shows nothing. |
| R7214 | E | A thing would be deeper than THING_DEPTH in its thing tree; it was not mounted. |
| R7215 | E | Text shaping failed or exceeded its bounded font-processing limits; the source text is preserved and the failed text output is not published. |
| R7301 | E | A contract value did not match its type in either direction (kind `shape`). |
| R7302 | E | A contract member has no binding at runtime (kind `unbound`). |
| R7303 | E | A response or chunk exceeded the size limit, or a JSON body needs the bytes of a `file` the core does not hold (kind `network`). |
| R7401 | E | The package failed to load; the previous version runs. |
| R7402 | E | An embedded package failed to load. |
| R7403 | E | The package uses a construct this engine build does not implement; it was not loaded. |

### 6.4 Atanmayan numaralar

1. Şu numaralar language 1'de hiçbir anlam taşımaz ve major 1'de hiçbir zaman atanmaz: D0113, D0115, D0117, D0201, D0202, D0203, D1604, D1606, D2150, D2151, D2152, D2206, D2413, D2414, D2702, D2703, D3005, D3106, D3107, D3108, D3109, D3111, D3305, D3802, D3803, D3901, D3902, D3903, D4007, D6401, R7018.
2. D6109 manifest'in `overrides` item'ına ayrılmıştır. Language 1'de `overrides` yoktur ([02](02-package.md)); language 1.0 D6109'u hiçbir zaman bildirmez.
3. §6.2 ve §6.3'te olmayan başka her numara boştur. Bir minor onu §1 madde 7'ye göre atayabilir.

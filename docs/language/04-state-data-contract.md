---
type: specification
status: current
scope: core
---

# State, data and contract

Tasarımın tuttuğu veriyi ve backend’den istediği veri/işlemleri tanımlar. Contract ihtiyacı, geliştirici binding’i gerçek bağlantıyı söyler. Bu bölüm hedef dil kuralıdır; çalışan desteğin sınırı ayrıca kapsamdadır.

Bu bölüm bir thing'in bildirdiği değerleri ve package'ın backend ile sözleşmesini tanımlar: declaration property'lerinin entry biçimleri, local ve derived state, persistence, history, data source'lar ve optimistic synchronization, token referanslarının çözümlenmesi ve mode'lar, contract, sample'lar, contract JSON eşlemesi, `bindings.json`, binding adapter ve deploy check. Satırların grameri [01](01-syntax.md)'de, dosya yerleşimi ve variables dosyalarının biçimi [02](02-package.md)'de, parameter'ların ve `bind`'ın anlamı [03](03-things.md)'te, type'lar ve ifadeler [05](05-expressions-types-functions.md)'te, action'lar [06](06-behavior.md)'da, mount sırası, reactivity ve limitler [07](07-runtime.md)'de, `data.schema` satırları [schema/04](schema/04-state-logic-data.md)'tedir. Kodların metni [10](10-diagnostics.md)'dadır.

## 1. Declaration property'leri

### 1.1 Genel kurallar

1. Yedi declaration key'i vardır: `structure.parameters`, `events.custom`, `state.local`, `state.derived`, `state.persistence`, `state.history` ve `data.binding`. Her biri sıradan bir property satırıdır ve değeri tek bir declaration değeridir: `{ $… }`, ya da `events.custom` için `[ … ]`.
2. Declaration değeri bir ifade değildir.
   - Koşullu yazılamaz, `none` olamaz ve `structure.spread`'den gelemez.
   - Property önceliğine girmez: bir declaration key'i hiçbir şeyi override etmez ([03](03-things.md)).
   - Bir declaration key'inde başka bir değer, ya da başka bir key'de bir declaration değeri D2406'dır.
3. Entry'ler yazıldıkları sırada kalır ve bu sıra anlamlıdır: `state.local` default'ları önceki entry'leri okuyabilir (§2.1), source'lar entry sırasıyla yüklenmeye başlar ([07](07-runtime.md)).
4. Bir değerde aynı ad iki kez D0106'dır.
5. Boş bir değer (`{}`, `[]`) uyarı D3306'dır.
6. Bir entry'de `= none` D0120'dir. Default'u olmayan bir entry'nin anlamı key'ine göredir (§1.2).
7. Bir key'in izin vermediği bir parçayı yazmak, ya da gerekli bir parçayı yazmamak D3110'dur; §1.2'deki tablo başka bir kod vermiyorsa.
8. `bind` sadece bir `structure.parameters` entry'sinin type'ının başında yazılır; başka her yerde D0118'dir.
9. **Yazım.** Değerin satır kırması şekline göredir, satır genişliğine hiç bakılmaz: küçük bir değer tek satırdır; büyük bir değerin her entry'si kendi satırında, arkasından `,` ile yazılır. Kural ve eşikler [08](08-document-editor.md) §4.5'tedir. Değer belgede bir `declarations` node'u (`events.custom` için `event-declarations`) olarak durur; adlar `$` olmadan saklanır ([08](08-document-editor.md)).
10. **Katmanlar.** Bir template root'u ile onun bir instance'ı bir runtime thing'inin iki katmanıdır. Her katmanın declaration key'leri kendine aittir. Bir instance'taki declaration'lar host tarafında ad tanımlar; template'in declaration'larıyla birleşmez, onları override etmez ve gölgelemez ([03](03-things.md)). Bu bölümde "aynı thing" her zaman aynı katmandır.

### 1.2 Entry biçimleri

| Key | Entry | `: T` | `= e` | `key "…"` | Diğer kurallar |
|---|---|---|---|---|---|
| `structure.parameters` | `$n: T [range "R"] [= c]` | gerekli (D3010); `bind` sadece burada; `var(c)` c'nin token'larıyla sınırlar (madde 1) | isteğe bağlı; bir sabit ([05](05-expressions-types-functions.md) §5.9); optional bir type ile yazılmaz (D3010) | yok | `range` sadece burada (madde 2); instance'ta yok (D3008); anlamı [03](03-things.md) |
| `state.local` | `$n [: T] [= e]` | default skaler bir literal değilse gerekli (D2411) | isteğe bağlı; yoksa type optional'dır (D3104) | yok | §2.1 |
| `state.derived` | `$n [: T] = e` | isteğe bağlı | gerekli (D3105) | yok | §2.2 |
| `state.persistence` | `$n key "k"` | yok | yok | gerekli (D3103) | aynı thing'in bir `state.local` entry'sini adlandırır (D3102); sadece screen tanımının alt ağacında (D3007); §3 |
| `state.history` | `$n` | yok | yok | yok | aynı thing'in bir `state.local` entry'sini adlandırır (D3101); §4 |
| `data.binding` | `$n = member(args)` | yok (D0102) | gerekli: bir contract `data` üyesinin named argument'lı çağrısı (D0102, D4009, D4010) | yok (D0102) | sadece screen tanımının alt ağacında (D3006); §5 |
| `events.custom` | `n` ya da `n: R`, `[ … ]` içinde | isteğe bağlı payload type'ı; bir record type (D3601) | yok | yok | instance'ta yok (D3008); anlamı [06](06-behavior.md) |

1. **`var(c)` parametresi.** Type'ı `var(c)` olan bir parametrenin default'u ve her argument'ı c'nin token'larından gelir ([05](05-expressions-types-functions.md) §3.9 madde 8); literal ya da başka bir collection'ın token'ı D2406'dır. Bilinmeyen c D1104'tür.
2. **Aralık.** `range "R"` [schema/00](schema/00-model.md) §13.1'in yalnız clamp eden biçimlerini alır ve sayısal bir T ister (D3017, [schema/00](schema/00-model.md) §13.3). Default ve sabit argument'lar aralıktadır; bir `var()` argument'ı her mode'daki değeriyle (D3016). Başka bir declaration key'inde `range` D3110'dur. Hesaplanan bir argument ve default, argument sınırında ([05](05-expressions-types-functions.md) §3.8 madde 3) parametrenin type'ına dönüştürüldükten sonra aralığa clamp edilir; aralık yalnız clamp eden biçimlerden oluştuğu için hiçbir değer fallback almaz.

```
structure.parameters: { $gap: var(space) = var(space.2), $columns: number range "1..12" = 2 }
```

`pages/inbox.dsn`:

```
page inbox

thing inbox
  layout.flow: vertical
  state.local: { $folder: text? = "inbox", $filter: all | unread = all, $selection: list<text> = [] }
  state.derived: { $visible = filter($threads.value, $t -> $filter == all or $t.unread) }
  state.persistence: { $filter key "inbox.filter" }
  state.history: { $selection }
  data.binding: { $threads = threads(folder: $folder) }
  structure.screen: true
```

- `$folder` optional bir type'la bir default taşır. `threads`'in `folder` parameter'ı `text` olduğu için bu argument kapılıdır (§5.1): `$folder` `none` iken source `empty` kalır ve request gönderilmez.
- `$filter` cihazda saklanır, `$selection` undo ve redo edilebilir.
- Contract §8.1'dedir.

## 2. Local ve derived state

### 2.1 `state.local`

1. **Cell'ler.** Her entry thing'in kendi state cell'idir. Her mount yeni cell'ler kurar. `structure.each` ile çoğalan bir thing'in her copy'sinin kendi cell'leri vardır; keyed reconciliation copy'lerin state'ini korur ([07](07-runtime.md)).
2. **Type.**
   - Default skaler bir literal olduğunda type yazılmayabilir. Skaler literal, number, length, duration, angle, color, text ya da boolean türünde bir plain değerdir. Parser'ın katladığı negatif sayılar ve `100% - 16` gibi karışık length'ler dahildir; interpolation içeren text dahil değildir. Type o literal'in type'ıdır: `$query = ""` bir `text`'tir.
   - Başka her default'ta type gereklidir (D2411): symbol, list, record, `var()` ve literal olmayan her ifade.
   - Type her zaman yazılabilir: `$open: boolean = false` geçerlidir.
   - Bir `state.local` entry'sinde hangi type'ların yazılabileceği [05](05-expressions-types-functions.md)'teki type yerleşim tablosundadır (D2410).
3. **Default'suz entry.** Type optional olmalıdır (D3104). Cell `none` ile başlar.
4. **Default'un hesaplanması.**
   - Default mount'ta bir kez, entry sırasıyla hesaplanır ([07](07-runtime.md)).
   - Adreste kayıtlı bir değer kullanıldığında (§3.3) default hiç hesaplanmaz.
   - `uid()` bir default'ta yazılabilir; default reactive bir konum değildir ([05](05-expressions-types-functions.md)).
5. **Default'un okuyabildikleri.**
   - thing'in parameter'ları ve source'ları;
   - thing'in kendi `structure.each` alias'ları ([05](05-expressions-types-functions.md) §6.1);
   - aynı değerde kendisinden önce yazılmış entry'ler;
   - bağımlılıkları sadece bunlar olan derived state'ler;
   - thing'in parent'ından görünen her ad.

   Aynı değerde kendisinden sonra gelen bir entry'yi doğrudan ya da bir derived state üzerinden okumak D3113'tür.
6. **Başarısız default.** Cell type'ının zero value'suyla başlar. Type'ın zero value'su yoksa thing mount edilmez (R7013). Zero value'lar [05](05-expressions-types-functions.md)'te, hata yönetimi [07](07-runtime.md)'dedir.
7. **Yazma.** Cell'e action'lar ([06](06-behavior.md)), iki yönlü bind leaf'leri ve `bind` parameter'ları ([03](03-things.md)) yazar. Satırın thing'indeki ya da lexical bir ancestor'ındaki bir `state.local`'e `$x` ile yazılır ([06](06-behavior.md) §2.4). Başka bir thing'in state'i sadece `@x.$n` ile okunur; `@x.$n` hiçbir zaman lvalue değildir ve onu hedef almak bir parse hatasıdır ([01](01-syntax.md) §6.9, [05](05-expressions-types-functions.md) §6.6).
8. **`var()` okuyan default.** Default mount anındaki çözülmüş değeri verir. Mode sonradan değişse de cell değişmez (§7.2).

### 2.2 `state.derived`

1. `=` gereklidir (D3105).
2. Type yazılırsa çıkarılan type ona atanabilir olmalıdır (D2406) ve değerin type'ı yazılan type olur. Yazılmazsa çıkarılan type geçerlidir.
3. Derived state lazy ve memoized'dir. Okuduğu değerler değişince yeniden hesaplanır ([07](07-runtime.md)).
4. Reactive bir konumdur: `uid()` ve adımsız `now()` D2508'dir ([05](05-expressions-types-functions.md)).
5. Yazılamaz (D2706).
6. Kendine bağımlı bir zincir D2503'tür. Sadece runtime'da oluşan bir döngü R7010'dur ([05](05-expressions-types-functions.md)). Başarısız bir derived state'i okuyan hesap da başarısız olur ([07](07-runtime.md)).

## 3. Persistence

### 3.1 Entry'ler ve yer

1. Entry `$n key "k"`'dir. `$n` aynı thing'in bir `state.local` entry'sidir (D3102).
2. Key zorunludur. `[A-Za-z0-9._-]` karakterlerinden 1–64 tanedir ve package içinde tektir (D3103).
3. `state.persistence` sadece screen tanımının alt ağacında yazılır: screen'in thing'lerinde ve orada yazılmış instance'larda (D3007). Template'ler saklamaz; host değeri kendisi saklar ve template'e `bind` ile geçirir ([03](03-things.md)).
4. Saklanan state'in type'ı storable'dır (D2410, [05](05-expressions-types-functions.md)).

### 3.2 Adres

1. Kayıtlı bir değerin adresi şunlardan oluşur: package kimliği `owner/name` ([02](02-package.md)), key ve `each` key zinciri.
2. Zincir, thing'i kapsayan her `each` copy'sinin key'inin canonical literal metnidir; en dıştakinden içe doğru, thing'in kendi `structure.each`'i dahil.
3. Core shell'e adres olarak sadece şu 32 byte'ı gönderir: `SHA-256(owner "/" name 0x00 key 0x00 chain₁ 0x00 chain₂ …)`.
4. Thing adları ve screen argument'ları adrese girmez. Bir thing'i yeniden adlandırmak kayıtlı veriyi kaybettirmez. Aynı adrese düşen her mount, örneğin navigation stack'te iki kez açılmış bir screen, aynı kayıtlı değeri paylaşır.

### 3.3 Okuma

1. Core package'ın kayıtlı entry'lerini bir store'da tutar: adresten blob'a bir map. Store `launch` ile gelen snapshot'la başlar ([09](09-engine-publish-security.md)) ve core'un her yazmasıyla güncellenir (§3.4). Mount sadece bu store'u okur.
2. Mount'ta ([07](07-runtime.md)) adreste çözülebilen ve declared type'a uyan bir değer varsa default yerine o kullanılır.
3. Blob çözülemezse, referans verdiği bir asset artık yoksa, ya da değer declared type'a uymuyorsa default kullanılır ve R7009 bildirilir.

### 3.4 Yazma

1. Değeri, map/record entry sırası dahil runtime karşılaştırmasıyla ([07](07-runtime.md) §5.3 madde 4) değişmiş her task'ın commit'inde core yeni blob'u store'a yazar ve shell'e bir `storage-write` request'i gönderir ([09](09-engine-publish-security.md)).
2. **Quota.** Her package'ın cihaz başına quota'sı PERSISTENCE_QUOTA'dır ([07](07-runtime.md) §16). Quota'yı aşacak bir yazma yapılmaz: kayıtlı değer eskisi kalır, bellekteki cell yeni değeri tutar ve R7207 bildirilir.
3. Runtime'da saklanamayan bir değer, örneğin bir `any` içindeki bir handle, yazılmaz; R7014 bildirilir.
4. Engine kayıtlı bir entry'yi hiçbir zaman silmez.

### 3.5 Kodlama

Blob boşluksuz UTF-8 JSON'dur: `{"desen":1,"v":E(v)}`. E(v) türe göre şöyledir:

| Tür | E(v) |
|---|---|
| none | `null` |
| boolean | `true`, `false` |
| number | JSON number |
| text | JSON string (NFC) |
| list, `datapath` | E'lerden bir JSON array |
| map, record | `{"m":[[key, E], …]}`, değerin sırasıyla |
| symbol | `{"s":"name"}` |
| path | `{"p":"a.b.c"}` |
| color | `{"c":"#RRGGBBAA"}` |
| percent kısmı 0 olmayan length | `{"l":[px, percent]}` |
| `desen::Flex` | `{"fr":n}` |
| duration | `{"d":milliseconds}` |
| angle | `{"a":degrees}` |
| time | `{"t":"YYYY-MM-DDTHH:MM:SS.sssZ"}` |
| paket image, vector, font | `{"img":ref}`, `{"vec":ref}`, `{"font":ref}`; ref aşağıdaki paket referansıdır |
| özgün PNG/JPEG içeriği taşıyan image | `{"image":"base64"}`; canonical RFC 4648, padding ve sıfır pad bitleriyle özgün dosya baytları |
| `expr` | `{"e":E(m)}`; m node'un map'idir: önce `op`, sonra alanlar op tablosunun sırasıyla ([08](08-document-editor.md)) |

- **Paket asset referansı.** Değerin gerçek sahibi alıcı package’ın kendisi veya direct dependency’siyle adlandırılabiliyorsa ref eski `"stem"` ya da `"alias::stem"` metnidir; bu kodlama byte olarak korunur. Yüklü transitive sahibi bu iki biçimle adlandırılamıyorsa ref `{"package":"owner/name@x.y.z","stem":"name"}` olur; alan sırası `package`, sonra `stem`’dir. Decoder bu metni bağlı bir runtime sahibi saymaz. Alıcı engine’in yüklediği gerçek paket envanteri, exact version ve asset türü/stem’i doğrular; ağdan kaynak getirmez veya alias uydurmaz. Hedef yoksa §3.3’teki R7009/default yolu uygulanır. Asset kimliği gerçek package/version, tür ve stem’i korur; aynı adlı sıradan symbol asset olmaz. Paket referanslarının kimliği ve eski kodlaması değişmez. Dosyadan türeyen genel görüntü özgün PNG/JPEG baytlarını taşır; dosya kimliği veya sahte paket referansı taşımaz. Bu eklemenin izlenen kurucu kararı [kurucu sorularındadır](../founder-questions.md#2026-10-29--dosyadan-görüntünün-kimliği-ve-kalıcılığı).
- **Genel görüntü.** `image` etiketi yalnız özgün encoded dosya baytlarını saklar; decoded pixel, MIME, dosya adı veya uydurulmuş boyut kodlanmaz. Base64 canonical olmalıdır; decode öncesi encoded girdi uzunluğu ortak raster sınırına göre denetlenir. Restore, `file.image` ve paket görüntüsüyle aynı tam PNG/JPEG doğrulamasını, boyut/pixel/encoded-byte sınırlarını kullanır. Geçersiz veri §3.3’ün R7009/default yoluna gider. Genel görüntüler gerçek baytlarıyla eşittir; hash eşitliği tek başına yeterli değildir. Paket asset’leri kendi gerçek paket/tür/stem kimliğini korur.
- Percent kısmı 0 olan bir length bir number'dır ([01](01-syntax.md)).
- Array her zaman bir list'tir, object her zaman etiketlidir. Bu yüzden çözmek type gerektirmez. Çözülen değer sonra declared type'a karşı denetlenir (§3.3).
- Sayılar en kısa round-trip biçiminde, ECMAScript `Number::toString` gibi yazılır. String'ler ECMAScript `JSON.stringify`'ın kaçışlarını kullanır.
- History snapshot'ları kodlanmaz; bellekte kalır (§4).

### 3.6 Embedded package'lar

`structure.package` ile çalışan bir package'ın store'u, host thing'e ait bellekteki bir store'dur ([schema/05](schema/05-motion-responsive-system-structure.md)). Host thing unmount olunca ya da source'un `owner/name`'i değişince atılır. Shell'in storage'ına hiçbir zaman ulaşmaz. Quota kuralı aynıdır.

## 4. History

### 4.1 Stack

1. Her `state.history` değeri bir undo stack'i ve bir redo stack'i kurar. Değerin listelediği bütün state'ler aynı stack'i paylaşır. Ayrı stack'ler ayrı thing'ler gerektirir.
2. Entry'ler aynı thing'in `state.local` entry'leridir (D3101). Type'ları history snapshot'ına uygundur: storable type'lar, `file` ve bunlardan oluşan bileşik type'lar (D2410, [05](05-expressions-types-functions.md) §3.4). `file` snapshot'ı aynı salt okunur dosya referansını tutar; byte'ları yeniden üretmez ve kodlamaz. Bu referanslar yalnız mount'lu history'nin bellekteki ömrü boyunca tutulur.
3. Stack thing mount'lu olduğu sürece yaşar. Unmount'ta kaybolur ve hiçbir zaman saklanmaz. Mount task'ı ve henüz düzenlenmemiş stack'in ilk yerleşimi settle olana kadarki değişiklikler başlangıç değeridir; bu başlangıç undo step'i oluşturmaz ve ilk yerleşim `lifecycle.layout` tesliminden önce tamamlanır.
4. `undo $x`, `redo $x`, `clear-history $x` ve `group-history $x by k` ([06](06-behavior.md)), `$x`'in bildirildiği thing'in `state.history` değerinin stack'inde çalışır. `$x` bir `state.local` entry'si değilse ya da o thing'in history değerinde yoksa D3112'dir.

### 4.2 Step

1. Bir step, bir task'ın follow-up transaction'ları dahil ([07](07-runtime.md)) listelenen state'lere commit ettiği değişikliklerdir. Değişen her state'in öncesi ve sonrası snapshot olarak tutulur.
2. **Kayıt.** Yazmalar açık step'e kaydedilir: bir state'e step içinde ilk yazıldığında onun öncesi alınır. Geri alınan bir savepoint'in yazmaları kaydedilmez.
3. **Kapanış.** Açık step task'ın sonunda kapanır; §4.3'teki birleştirmeler onu açık tutabilir. Kapanan step'te runtime karşılaştırmasıyla ([07](07-runtime.md) §5.3 madde 4) net bir değişiklik yoksa step atılır. Yalnız map/record entry sırası değişen bir yazım da snapshot'ı ve geri alma sırasını korur.
4. Yeni bir step redo stack'ini boşaltır.
5. En çok HISTORY_STEPS kadar step tutulur ([07](07-runtime.md) §16); fazlasında en eski step atılır.
6. Layout'un sync step'inin iki yönlü lvalue'lara yazdıkları, değişikliğe yol açan task'ın step'ine katılır ([07](07-runtime.md)).

### 4.3 Birleştirme

1. **Gesture.** Bir pointer press'inden aynı pointer'ın release'ine ya da cancel'ına kadar, listelenen bir state'i değiştiren her task tek bir step'e katılır.
2. Bir keyboard input task'ı ya da bir `undo` veya `redo` önce açık gesture step'ini kapatır. Release'e kadar sonraki değişiklikler yeni bir birleşik step açar.
3. Movable bir thing'de tek bir arrow key'in auto-repeat'leri tek bir step'tir ([schema/03](schema/03-interaction-input.md)).
4. **Metin yazma.** Art arda gelen text-input task'ları tek bir step'e katılır: iki yönlü bir bind üzerinden listelenen bir state'i değiştiren ekleme, silme ve composition commit'leri. Birleşme şunlardan biriyle biter:
   - inject edilen saatle TYPING_MERGE boyunca böyle bir task gelmemesi ([07](07-runtime.md) §17);
   - edit'in yol açmadığı bir caret hareketi;
   - bir focus değişikliği;
   - listelenen bir state'i değiştiren başka her task.
5. **Grup.** `group-history $x by k` ([06](06-behavior.md) §2.4), çalıştığı task'ın `$x`'i listeleyen stack'teki step'ini k key'li bir history group'una katar. Step kapanırken stack'in son undo step'i k'ye eşit key'li (runtime karşılaştırması, [07](07-runtime.md) §5.3 madde 4) ve hâlâ açık bir group'un step'iyse, step'in değişiklikleri ona katılır: her state'in ilk öncesi ve son sonrası kalır, net değişikliği kalmayan state düşer. Değilse step k key'li yeni bir group açar. Böylece ayrı task'larda uygulanan birimler tek undo ve tek redo adımıdır; her birim yazıldığı task'ta uygulanmış ve commit edilmiştir.
   - Group şunlardan biriyle biter: bu stack'te `group-history`'siz kapanan bir step (örneğin bir kullanıcı düzenlemesi; o step ayrı kalır), başka key'li bir `group-history` step'i, ya da bu stack'te `undo`, `redo` veya `clear-history`.
   - Hiçbir değişiklik kaydetmeyen bir `group-history` task'ı step eklemez ve group'u bitirmez.
   - Gesture ve metin yazma birleştirmeleri (madde 1–4) step'i açık tutar; group'a katılma step kapanırken olur. Task'ın değişiklikleri bir metin yazma birleşmesine katılırsa `group-history` o birleşik step'i adlandırır; task'ta edit'ten önce ya da sonra çalışması fark etmez. Eylem savepoint'e aittir: geri alınan bir savepoint'in `group-history`'si step'i group'a katmaz.

### 4.4 `undo` ve `redo`

1. `undo` önce açık step'i kapatır. Sonra undo stack'inin son step'indeki her state'i öncesi snapshot'ına döndürür ve step'i redo stack'ine taşır. Step yoksa hiçbir şey yapmaz.
2. `redo` önce açık step'i kapatır. Sonra redo stack'inin son step'inin sonrası snapshot'ını uygular ve step'i undo stack'ine taşır. Step yoksa hiçbir şey yapmaz.
3. İkisi de sıradan yazmadır: `logic.when` trigger'larını tetikler, persistence yazar ve bind leaf'lerini günceller.
4. İkisinin yazmaları step olarak kaydedilmez ve redo stack'ini boşaltmaz. Aynı task'ta onlardan sonra listelenen state'lere yapılan yazmalar yeni bir step açar.

### 4.5 Readout'lar

1. `state.history.can-undo` ve `.can-redo` stack'in sahibi thing'de okunur ([schema/04](schema/04-state-logic-data.md)): `@canvas.state.history.can-undo`. History değeri olmayan bir thing'de ikisi de `false`'tur.
2. Bir thing'in iki katmanı da `state.history` taşıyorsa iki ayrı stack vardır. Template'in dosyasındaki bir ifadenin okuması template katmanının stack'ini raporlar. Başka her okuma instance katmanının stack'ini, o yoksa template katmanınınkini raporlar.

### 4.6 `clear-history`

1. `clear-history $x`, `$x`'i listeleyen stack'in undo, redo ve açık step'ini boşaltır; layout sync için tutulan eski step bağlarını kaldırır. Aynı stack'in bütün state'lerinin o anki değerleri yeni başlangıçtır. Değerleri değiştirmez ve kendisi bir step değildir.
2. Etki hemen görünür: `can-undo` ve `can-redo` `false` olur. Aynı task'ta sonraki yazmalar bu başlangıçtan yeni bir step açar. Diğer history stack'lerine dokunmaz.
3. Eylem savepoint'e aittir. Savepoint ya da transaction geri alınırsa önceki stack ve readout'ları geri gelir.

## 5. Data source'lar

### 5.1 `data.binding` entry'leri

1. Entry `$n = member(name: e, …)`'dir. `member` bu package'ın bir contract `data` üyesidir. Bir `action` üyesi ya da bilinmeyen bir ad D4009'dur.
2. **Argument'lar** named'dir ve üyenin parameter'larıyla eşleşir. Bilinmeyen bir ad ya da type'ı optional olmayan eksik bir parameter D4010'dur; aynı adı iki kez yazmak D0106'dır ([01](01-syntax.md) §7.13). Type'ı optional olan eksik bir parameter `none` alır. Optional bir type'ı adlandıran bir type da (`type Maybe = text?`) optional'dır ([05](05-expressions-types-functions.md) §3.3 madde 4).
3. **Kapılı argument'lar.**
   - Sadece bir `data.binding` çağrısında, `T` type'ındaki bir parameter'a `T?` type'ında bir argument verilebilir.
   - Böyle bir argument `none` iken argument tuple'ı **bağlanmamıştır**: source `empty` olur ve request gönderilmez.
   - `T?` diye bildirilmiş bir parameter'a `none` gönderilir; JSON'da yazılmaz (§10).
   - Başka her yerde, `invoke` ve function'lar dahil, `T?` `T`'ye atanamaz ([05](05-expressions-types-functions.md)).
4. Her entry kendi source'udur. Aynı üye ve aynı argument'larla yazılmış iki entry iki source ve iki request'tir. Adapter cevapları paylaşmaz ve cache'lemez.
5. `$n`'in type'ı `source<R>`'dir; R üyenin result type'ıdır. Kaydın alanları [05](05-expressions-types-functions.md)'te, değerleri §5.2'dedir.
6. Bir source `state.local`'de tutulamaz ve `bind` ile geçirilemez. Bir template'e `source<T>` type'lı, salt okunur bir parameter ile geçer ([03](03-things.md)).
7. `data.binding` sadece screen tanımının alt ağacında yazılır (D3006). Hole'lu bir entry'nin runtime'ı [08](08-document-editor.md)'dedir.

### 5.2 Durum tablosu

- R'nin **empty value**'su list için `[]`, map için `{}`, diğerleri için `none`'dır.
- Bir argument tuple'ının **base**'i, o tuple için son başarılı tam yüklemenin değeridir. Base'i olan bir source'ta **değer vardır**.
- `status` data status'üdür: `loading | empty | error | ready` ([05](05-expressions-types-functions.md) `desen::LoadStatus`).

| Durum | `value` | `status` | `error` | `reloading` | `paging` |
|---|---|---|---|---|---|
| mount, ya da tuple derin olarak değişti; uçuştaki request iptal edilir | empty value | `loading` | `none` | `false` | `false` |
| aynısı, ama tuple bağlanmamış; request gönderilmez | empty value | `empty` | `none` | `false` | `false` |
| boş olmayan bir değerle cevap | cevap | `ready` | `none` | `false` | değişmez |
| boş bir değerle cevap (`[]`, `{}`, `none`) | cevap | `empty` | `none` | `false` | değişmez |
| ilk yükleme başarısız | empty value | `error` | yazılır | `false` | değişmez |
| değer varken `reload` ya da `refreshes` | korunur | korunur | korunur | `true` | değişmez |
| reload başarılı | yenisi | `ready` ya da `empty` | `none` | `false` | değişmez |
| reload başarısız | korunur | korunur | yazılır | `false` | değişmez |
| bir sonraki sayfa istendi | korunur | korunur | değişmez | değişmez | `true` |
| sayfa başarılı | eklenir (§5.4) | `ready` | `none` | değişmez | `false` |
| sayfa başarısız | korunur | korunur | yazılır | değişmez | `false` |

- `more`, paginated bir source'ta sonraki bir sayfa varken `true`'dur (§12.4). Paginated olmayan bir source'ta her zaman `false`'tur.
- Optimistic overlay her zaman `value`'nun üstüne uygulanır ve görünen status'ü değiştirebilir (§6).

### 5.3 Yaşam döngüsü

1. **Mount.** Source cell'i mount'ta kurulur. Tuple bağlıysa status `loading`'dir ve ilk yükleme entry sırasıyla kuyruğa girer; değilse `empty`'dir ([07](07-runtime.md)).
2. **Argument değişimi.** Tuple derin karşılaştırmayla değişince, maintenance'ta ([07](07-runtime.md)), uçuştaki yükleme ve sayfa request'i iptal edilir ve yeni tuple §6 madde 8'e göre yüklenir.
3. **Eski cevaplar.** Artık geçerli olmayan bir tuple'ın ya da unmount olmuş bir source'un cevabı atılır.
4. **Unmount.** Uçuştaki yükleme ve sayfa request'i iptal edilir, overlay atılır.
5. **`reload $s`** ([06](06-behavior.md)):
   - Değer varsa `reloading` `true` olur; `value`, `status` ve `error` korunur. Uçuştaki tam yükleme ve sayfa request'i iptal edilir ve ilk sayfadan yeni bir tam yükleme başlar.
   - Değer yoksa tablonun ilk satırı gibi davranır.
   - Tuple bağlanmamışsa hiçbir şey yapmaz.
   - Başarılı bir reload base'i değiştirir. Paginated bir source'ta önceden yüklenmiş sayfalar atılır.
6. **`refreshes`.** Bir contract action handle'ı herhangi bir status'le terminal olduğunda (stream'de sonuna geldiğinde), `bindings.json`'da o action'ın `refreshes` listesindeki her üyeye bağlı, mount'lu her source bir reload yapar (§11.2).
7. Her tam yükleme §6 madde 6'daki ertelemeye uyar. Otomatik yeniden deneme yoktur.

### 5.4 Sayfalama

1. Bir sonraki sayfayı, `data.pagination.source`'u bu source'u gösteren bir thing ister. Tetikleme, `threshold` ve `edge` [schema/04](schema/04-state-logic-data.md)'teki satırlardadır.
2. Bir sayfa request'i sadece şu durumda gönderilir: `more` `true`'dur, uçuşta başka bir sayfa request'i yoktur, ve status `loading` değildir ve `reloading` `false`'tur.
3. Başarılı bir sayfanın item'ları, isteyen thing'in `edge`'ine göre base'in sonuna (`end`) ya da başına (`start`) eklenir. Sayfalar overlay entry'lerini hiç atmaz (§6 madde 7).
4. Başarısız bir sayfa `error`'u yazar. Bir sonraki tetikleme yeniden dener.
5. Sayfa konumu (cursor, offset ya da sayfa numarası, §12.4) source cell'inde tutulur ve her tam yüklemede sıfırlanır.

### 5.5 Yazma

Sadece `$s.value` altındaki lvalue'lar yazılabilir; bu yazmalar optimistic synchronization'dır (§6). `$s`'in kendisine, ya da `status`, `error`, `more`, `reloading` veya `paging` alanına yazmak D2706'dır. `source<T>` type'lı bir parameter üzerinden yazmak da D2706'dır.

## 6. Optimistic synchronization

1. **Terimler.**
   - Bir source'un **argument tuple**'ı, hesaplanmış named argument'larıdır ve derin karşılaştırılır. Kapılı bir argument'ı `none` olan tuple bağlanmamıştır (§5.1).
   - Hiç yüklenmemiş ya da bağlanmamış bir tuple'ın base'i empty value'dur.
   - **Overlay**, source cell'inin her tuple için tuttuğu entry listesidir.
   - **Görünen değer**, geçerli tuple'ın base'ine overlay'inin uygulanmış halidir. `$s.value` her zaman görünen değeri okur.
2. **Hangi yazmalar.** Lvalue'su `$s.value` ile başlayan her yazma; burada `$s` bir `data.binding` source'udur. Bunlar `set`, `add`, `remove`, `toggle`, `increment` ve key yeniden adlandırmalarıdır ([06](06-behavior.md)).
3. **Entry'ler.** Yazma yeni görünen değer V′'yü sıradan yazma kurallarıyla hesaplar ([06](06-behavior.md)). Sonra geçerli tuple için entry kaydeder:
   - **Keyed list**, yani `key` bildiren bir T ile `list<T>` ([05](05-expressions-types-functions.md)). Base'in V′'de kalan item'ları göreli sıralarını koruyorsa key başına entry'ler kaydedilir:
     - base'de olmayan her key için `insert(key, value, after)`; `after`, V′'de önündeki elemanın key'idir, ilk elemanda `none`'dır;
     - V′'de olmayan her base key'i için `remove(key)`;
     - değeri değişen her base key'i için `replace(key, value)`;
     - base değerine eşit hale gelen key'lerin entry'leri atılır.

     Sıra korunmuyorsa tek bir `whole(V′)` entry'si kaydedilir.
   - **Diğer her source.** Tek bir `whole(V′)` entry'si. Elemanlara ya da alanlara yazmak da bu entry'yi üretir.
   - Bir `whole` entry'si tuple'ının diğer bütün entry'lerinin yerine geçer.
4. **Uygulama.** Entry'ler base'e şu sırayla uygulanır:
   1. `remove` edilen key'ler atılır;
   2. `replace` değerleri yerleşir;
   3. `insert`'ler oluşturulma sırasıyla `after` key'inden sonraya, o key yoksa sona eklenir.

   Key'i base'de zaten bulunan bir `insert`, base'deki konumunda bir `replace` gibi davranır. Bir kayıt hiçbir zaman iki kez görünmez.
5. **Bağlama.** Her task'ın sonunda, o task'ta oluşan ya da değişen her entry, o task'ta invoke edilen her contract action handle'ına bağlanır; önceki bağları kalır. Bağlı bütün handle'ları terminal olan bir entry **yerleşmiştir**. Bağı olmayan entry baştan yerleşmiştir.
6. **Ertelenen yüklemeler.** Source S'nin tuple A için bir tam yüklemesi, (S, A)'nın bir entry'si terminal olmayan bir handle'a bağlıyken bekler. Bu, argument değişiminden sonraki yüklemeyi, `reload`'u ve `refreshes`'i kapsar. Beklerken source görünen değerini gösterir. Engel kalkınca tek bir yükleme çalışır; bekleyen bütün istekler onda birleşir.
7. **Atma.** (S, A)'nın bir tam yüklemesi başarıyla bitince, yükleme başladığında yerleşmiş olan (S, A) entry'leri atılır. O anda yerleşmemiş olanlar kalır. Başarısız bir yükleme hiçbir entry atmaz. Sayfa yüklemeleri sadece base'e ekler ve entry atmaz.
8. **Argument değişimi**, tuple A'dan tuple B'ye:
   - A'nın uçuştaki yüklemesi iptal edilir.
   - A bağlanmamışsa A'nın bütün entry'leri B'ye taşınır. İkisinde de bir `whole` entry'si varsa A'nınki kalır. Böylece ilk chunk'ı session'ı yaratan bir sohbetin ilk mesajı kaybolmaz.
   - Değilse A'nın entry'leri A'da kalır. Source B'yi gösterirken gizlidir; argument'lar A'ya dönünce yine görünür.
   - B madde 6'ya göre yüklenir. B bağlanmamışsa source `empty` olur ve request gönderilmez.
9. **Key yeniden adlandırma.** Keyed bir listenin bir elemanının key alanını değiştiren yazma bir yeniden adlandırma kaydeder. Overlay'de bir `insert` yeni key'e taşınır; bir base item'ı aynı konumda `remove(eski)` ve `insert(yeni)` olur. `each` copy'sinin bu durumda state'ini koruması [07](07-runtime.md)'dedir.
10. **Status.** Tuple'ın base status'ü §5.2'ye uyar. Görünen status base status'üdür, iki durum dışında:
    - base status `loading` ya da `empty` iken overlay görünen değeri boş olmayan yaparsa `ready`'dir;
    - base status `ready` iken overlay görünen değeri boş yaparsa `empty`'dir.
11. **Ömür.** Overlay'ler source'ları unmount olunca atılır.

`pages/inbox.dsn`, arşivleme:

```
page inbox

thing inbox
  layout.flow: vertical
  data.binding: { $threads = threads(folder: "inbox") }
  structure.screen: true

  thing row
    layout.flow: horizontal
    structure.each: $threads.value as $thread

    thing subject
      layout.child.grow: 1
      content.text.value: $thread.subject

    thing archive
      content.text.value: "Archive"
      interaction.pointer.click: [
        remove $thread from $threads.value,
        invoke archive(id: $thread.id),
      ]
      interaction.focus.focusable: true
      accessibility.role: button
```

- `remove` bir `remove(key)` entry'si kaydeder ve satır hemen kaybolur. Task sonunda entry `archive` handle'ına bağlanır.
- `bindings.json`'da `archive` `"refreshes": ["threads"]` taşır (§11). Handle terminal olunca `threads` yeniden yüklenir ve entry atılır.
- Arşivleme başarılıysa yeni liste thread'i içermez. Başarısızsa thread listeye geri gelir.

## 7. Token referansları ve mode'lar

Token, Desen'de bir design variable'dır. Collection'lar, entry path'leri, değerleri, composite token'lar, kapsam ve strict setler ([02](02-package.md) §8.10), metadata ve group'lar ([02](02-package.md) §8.11), [token kararıyla](../decisions/design-tokens.md) planlı DTCG içe/dışa aktarımı ve sonraya kalanlar (localization stratejisi, package'lar arası token paylaşımı) [02](02-package.md)'nin variables bölümündedir ([02](02-package.md) §8.9). Template parametresi sınırları §1.2'dedir. Token ve mode yönetim arayüzü dil özelliği değil, sıradan bir tasarımdır. Token seçenekleri ve scale adımları [schema/00](schema/00-model.md) §15'tedir. `var()`'ın grameri [01](01-syntax.md)'de, type'ı ve atanabilirliği [05](05-expressions-types-functions.md)'tedir. Bu bölüm referansın saklanmasını, çözümlenmesini ve mode'ları tanımlar.

### 7.1 Referans

1. `var(c.p)`, bu package'ın `c` collection'ında path'i `p` olan entry'yi gösterir ([02](02-package.md) §8.4). Bilinmeyen bir collection ya da entry path D1104'tür.
2. Language 1'de bir package sadece kendi collection'larını okur; `var()` package öneki almaz (D0102, [01](01-syntax.md) §6.10, [02](02-package.md) §8.9). Bir library'nin template'leri library'nin kendi collection'larını okur ve bu referanslar library'nin vendor edilmiş kopyasında çözülür.
3. `var(c.e)`'nin type'ı collection'ın T'sidir; `var(c.e, path)` aynı çözülmüş değerin [05](05-expressions-types-functions.md) §6.8'e göre seçilen alt tipini taşır. Alt-değer referansı belgede çözülmüş kopyaya çevrilmez. Beklenen type'a atanamayan bir token D2406'dır: color bekleyen bir property'ye bir `length` token'ı verilemez.
4. `var()` bir ifadedir ve type'ının kabul edildiği her ifade konumunda yazılır. Sabit gereken konumlarda (parameter default'u, `structure.example` değeri, variable değeri; [05](05-expressions-types-functions.md) §5.9) sabit sayılır. Static leaf'lerde, `structure.example`'ın değerleri hariç ([03](03-things.md) §6, [schema/00](schema/00-model.md) §12), yazılamaz (D2110); sample'larda da yazılamaz (D4102).
5. **Saklama.** Belge referansı saklar, çözülmüş değeri hiçbir zaman saklamaz ([08](08-document-editor.md) `variable` node'u). Editor bir referansı değeriyle değiştirmez. Token'ın değeri değişince onu kullanan her yer kendiliğinden güncellenir.
6. **Seçenekler.** Bir değer konumunun token seçenekleri, T'si o konumun beklenen type'ına atanabilen entry'lerdir: `scope`'u olan bir collection'ınkiler yalnız kapsadığı satırlarda, strict bir collection'ın kapsadığı satırda yalnız strict token'lar, `var(c)` bir parametrenin argument'ında yalnız c'ninkiler ([02](02-package.md) §8.10, [05](05-expressions-types-functions.md) §3.9). Tasarımcı arayüzü ve agent aynı listeyi görür ([08](08-document-editor.md), [schema/00](schema/00-model.md) §15). Engine'in ayrılmış bir scale adı kataloğu yoktur. Package'ta uygun token yokken sunulan default değerler açık bir sorudur ([schema/00](schema/00-model.md) §15).

### 7.2 Çözümleme

1. Core `var(c.e)`'yi, onu içeren ifadeyi hesaplarken çözer. Renderer ve shell token görmez; sadece çözülmüş değerleri alır ([09](09-engine-publish-security.md)).
2. **Sahip.** Bir ifadenin sahibi, ifadenin yazıldığı satırın (property, argument, handler ya da declaration satırı) ait olduğu thing'dir. `var()` sahibin mode'larında çözülür. Okuyanlar hesaplanmış değeri alır; örneğin bir derived state'i başka bir thing okursa değer bildiren thing'in mode'larında çözülmüş olur.
3. **Mode seçimi.** c'nin axis'i A olsun ve m, sahibin A için etkin mode'u olsun (§7.3).
   - m c'nin mode'larından biriyse o kullanılır. Eşleşme tamdır; önek geri düşüşü yoktur: `en-GB` bir `en` mode'unu seçmez.
   - Değilse c'nin ilk mode'u kullanılır.
   - Axis'i olmayan bir collection'da entry'nin tek değeri kullanılır.
4. Değer, e'nin m satırıdır ya da tek değeridir. Değerin içindeki her `var()` aynı sahipte, kendi collection'ının axis'ine göre çözülür. Böylece mode'lu bir entry'ye alias olan bir entry her mode'da doğru çözülür.
5. **Composite token'lar.** Değeri bir record olan token'ın alanlarındaki `var()`'lar aynı sahipte çözülür. Record'u hangi group'un kabul ettiği ve leaf'lere nasıl dağıtıldığı o group'un `composite` sütunudur ([schema/00](schema/00-model.md) §7.3).
6. **Reactivity.** Variable'lar ve mode'lar versiyonlu source'lardır ([07](07-runtime.md)). Bir mode değişince onu okuyan her değer yeniden hesaplanır. Bir `state.local` default'u ise mount anındaki değeri tutar (§2.1).
7. Bir thing'in kendi `state.mode` değerindeki `var()`'lar thing'in parent'ının mode'larında çözülür.

### 7.3 Mode'lar

1. `state.mode`, `map<symbol>` type'ında bir leaf'tir ([schema/04](schema/04-state-logic-data.md)): `state.mode: { scheme: dark }`. Değeri bir map'tir; ancestor'lardan key key miras alınır (madde 4).
2. **Key'ler.** Bir key, bu package'ın ya da vendor edilmiş bir package'ın bir collection'ının bildirdiği bir axis'tir; değilse uyarı D2207'dir. Axis adları package'lar arasında ortaktır: bir library'nin collection'ları host'un seçtiği mode'ları izler. Mode'lar geneldir: hiçbir axis adı ayrılmış değildir. `locale` adlı bir axis de sıradandır ve formatlamayı etkilemez; formatlama locale'i her zaman ortamdan gelir ([05](05-expressions-types-functions.md) §14.6).
3. **Değerler.** Axis için hiçbir collection'ın bildirmediği literal bir değer uyarı D2208'dir. Runtime'da tanınmayan bir değer §7.2 madde 3'e göre geri düşer.
   - Klasör, tam belge, editor ve canvas denetimleri aynı vendor edilmiş kaynakları kullanır; iç içe dependency ve embedded klasörleri de dahildir. Bir `uses` alias'ının klasörü/manifest'i eksikse veya herhangi bir ilgili variables dosyası parse edilmediyse görülmeyen axis ve mode olabileceğinden D2207/D2208 verilmez ([10](10-diagnostics.md) §2.5 madde 4). Yalnız host `Package` alan bir Rust çağrısına dependency bağlamı verilmemişse de bu bilgi bilinmiyordur.
4. **Etkin mode.** Thing X'te axis A için ilk eşleşen kullanılır:
   1. değerlendirilmiş `state.mode`'u A'yı içeren en yakın ancestor-or-self;
   2. X'in layer'ının miras aldığı mode'lar (madde 5);
   3. embedded bir package'ın root'unda `structure.package.modes` ([schema/05](schema/05-motion-responsive-system-structure.md));
   4. hiçbiri: her collection kendi ilk mode'unu kullanır.
5. **Layer'lar.**
   - `open` ile açılan bir overlay layer, `open`'ı çalıştıran thing'in etkin mode'larını miras alır. Bu mode'lar o thing mount'lu olduğu sürece canlıdır; thing unmount olunca son değerlerini korur.
   - `navigate` ile gelen bir destination mode miras almaz. Mode'ları paylaşan screen'ler onları kendi root'larında ya da bir instance child'da yazar.
6. **Embedded package'lar.** Host'un mode'ları embedded bir package'a geçmez; sadece `structure.package.modes` geçer.
7. `self.state.mode` okuması etkin map'i verir: etkin mode'u olan her axis o mode'la bulunur; etkin mode'u olmayan axis (madde 4.4) map'te yoktur ([schema/04](schema/04-state-logic-data.md)).

### 7.4 Örnek

Collection'lar [02](02-package.md)'nin `color` ve `strings` örnekleridir. `pages/chat.dsn`:

```
page chat

thing chat
  state.local: { $language: en | tr = en }
  state.mode: { locale: $language, scheme: self.responsive.preference.color-scheme }
  structure.screen: true

  thing send
    content.text.value: var(strings.send)
    content.text.fill: var(color.primary)
```

- `$language` `tr` iken `locale` axis'inde `tr` seçilir ve metin "Gönder" olur. Axis'in mode'unu tasarım seçer; ortamın locale'i bir mode seçmez.
- Karanlık şemada `color.primary` `#0C8CE9`'dur. Belge her iki durumda da sadece referansları tutar.
- Sayı ve tarih biçimleri `$language`'e göre değil, ortamın locale'ine göredir ([05](05-expressions-types-functions.md) §14.6). Bir localization stratejisi sonra kararlaştırılır.
- Değişkenli metinler `fill()` ile kurulur ([05](05-expressions-types-functions.md)), çoğul biçimler sayı üzerinde bir `match` ile seçilir.

## 8. Contract

### 8.1 `contract.dsn`

1. `contract.dsn` sadece `type`, `data` ve `action` declaration'ları taşır (D6002). Grameri [01](01-syntax.md)'de, dosya kuralları ve library'lerin contract'sız oluşu [02](02-package.md)'dedir.
2. Bir `data` üyesi tasarımın okuduğu bir değerdir. Bir `action` üyesi tasarımın çağırdığı bir işlemdir. Contract ne gerektiğini söyler; nereden geldiğini `bindings.json` söyler (§11).

`contract.dsn`:

```
type Attachment key id
  id: text
  name: text
  size: number

type Chunk
  text: text

type Thread key id
  id: text
  subject: text
  unread: boolean
  updatedAt: time

type User key id
  id: text
  name: text

data threads(folder: text): list<Thread>
  paginated: true

action archive(id: text): none

action login(email: text, password: text): User
  errors: [invalid-credentials]

action logout(): none

action summarize(threadId: text): stream<Chunk>
  errors: [rate-limited]

action upload(content: file): Attachment
  progress: true
```

### 8.2 Type'lar

1. **Erişilebilirlik.** `contract.dsn` tam olarak üyelerinin ulaşabildiği type'ları taşır.
   - Ulaşılamayan bir type D4001'dir.
   - `types.dsn`'deki bir type'ı kullanan bir üye D4002'dir.
   - Bir dependency type'ına referans veren bir contract type'ı D4006'dır. Contract kendi içinde kapalıdır.
2. Contract type'ları package'ın her yerinde, template'ler dahil, görünür. Type'ların ortak namespace'i [02](02-package.md)'dedir.
3. **İzinli type'lar.** Parameter ve result type'ları JSON'a eşlenebilen data type'larıdır ([05](05-expressions-types-functions.md)), ayrıca `file`. `file` parameter'larda ve result'larda her derinlikte yazılabilir. Şunları içeren bir type D4004'tür: `bind`, `thing`, handle'lar, source'lar, `expr` ve asset türleri (`image`, `vector`, `font`).
4. `stream<T>` sadece bir action'ın bütün result'u olabilir ve T `file` içermeyen bir data type'tır (D4004). `none` sadece bir action'ın result'u olabilir.
5. **Contract union'ları.** Bir union symbol üyelerine ek olarak en çok bir üye taşır. Symbol üyeleri varken bu üye `text`, `time`, `color` ya da `path` olamaz, çünkü bunlar da JSON string'idir (D4004). Açık `symbol` type'ı symbol üyeleriyle sayılır. Kural her union'a ayrı uygulanır; bir union'ın üyesinin içindeki union'a da (`low | list<text | number>`).
6. `any` contract type'larının içinde yazılabilir. Bir üyenin bütün result type'ı `any` ise uyarı D4008'dir. Böyle bir üye yayınlanabilir; tasarım result'un alanlarını dinamik okur ([05](05-expressions-types-functions.md) §12). Geliştiricinin önce başladığı akış §11.4'tedir. Tanımı çözülemeyen bir alias D4008 vermez; D2405 yeterlidir ([10](10-diagnostics.md) §2.5 madde 4).
7. `key` alanı ve type'ların diğer kuralları [05](05-expressions-types-functions.md)'tedir (D2409).

### 8.3 Üyeler ve option'lar

1. Bir üyenin parameter adları üye içinde tektir (D4003). Belge parameter'ları bir list olarak tutar; bu yüzden tekrar D0106 değil, check aşamasında D4003'tür.
2. Option'lar üyenin altındaki girintili satırlardır:

| Option | Nerede | Değer | Anlam |
|---|---|---|---|
| `paginated` | result'u, adlar açıldıktan sonra tam olarak `list<T>` olan (optional olmayan) `data` üyeleri | `true` | sayfa sayfa yüklenir (§5.4, §12.4) |
| `errors` | `data` ve `action` üyeleri | birbirinden farklı symbol'lerden boş olmayan bir list; hiçbiri built-in bir kind değildir | tasarımın ele aldığı error kind'ları |
| `progress` | bir parameter'ında ya da result'unda `file` bulunan action'lar | `true` | handle `progress` bildirir |

3. `false`, bilinmeyen bir option ya da yanlış üyede bir option D4005'tir; aynı option iki kez D0106'dır. Tablodakinden başka her option değeri de D4005'tir.

### 8.4 Status'ler ve error'lar

1. Status'ler sabittir ve bildirilmez. Data için `loading | empty | error | ready`, action için `pending | streaming | success | error | cancelled`'dır ([05](05-expressions-types-functions.md) `desen::LoadStatus`, `desen::HandleStatus`).
2. `desen::Error.kind` üyenin bildirdiği kind'lardan biridir ya da built-in bir kind'dır. Statik type'ı `symbol`'dür; bu yüzden onun üzerindeki bir `match` `_` kolu ister. Kaydın alanları [05](05-expressions-types-functions.md)'tedir.
3. Built-in kind'lar bildirilemez (D4005):

| Kind | Ne zaman |
|---|---|
| `network` | taşıma hatası, timeout, ya da boyut limitini aşan bir cevap veya chunk |
| `shape` | bir contract değeri iki yönden birinde type'ına uymadı (§10) |
| `unbound` | app'in bu üye için binding'i yok (R7302), ya da sample'ı olmayan bir action (§9 madde 8) |
| `unknown` | `errors` map'inin adlandırmadığı bir error cevabı, ya da bir SSE `error` event'i |
| `denied` | bir izin reddedildi, ya da gesture chain dışında gesture gerektiren bir request çalıştı ([06](06-behavior.md)) |
| `unsupported` | platformda bu capability yok ([06](06-behavior.md)) |
| `conflict` | sürümlü dosya deposunda yazmanın dayandığı son revision değişti ([schema/05](schema/05-motion-responsive-system-structure.md) S7) |
| `cancelled` | ayrılmıştır ve hiçbir error'da üretilmez; iptal bir handle status'üdür |

4. `code` bir HTTP error'unda cevabın status kodudur, diğer error'larda `none`'dır.
5. `message` bir HTTP error'unda cevabın JSON `message` ya da `error` string'idir, yoksa `""`'dir. Engine'in ürettiği kind'larda sabit bir İngilizce cümledir. Binding adapter'ın cümleleri şunlardır:
   - `network`: "The request did not reach the server, or its answer did not arrive."
   - `shape`: "The data does not match the contract."
   - `unbound`: "The app has no binding for this member."

### 8.5 Kullanım

1. Contract üyeleri sadece iki yerde çağrılır: bir `data.binding` entry'sinin sağ tarafında `data` üyeleri (§5.1), `invoke`'ta action'lar ([06](06-behavior.md)). Argument'lar her zaman named'dir; başka her yerde `NAME(` bir function'dır ([01](01-syntax.md)).
2. İkisi de sadece screen tanımının alt ağacında yazılır (D3006). Template'ler contract'a dokunmaz; host'a custom event ile bildirir ([03](03-things.md)).
3. `invoke` bir `data` üyesini ya da bilinmeyen bir adı çağıramaz (D4009). Argument'ları §5.1 madde 2'deki gibi eşleşir (D4010). `invoke` kapılı argument kabul etmez.
4. Bir üye, bir screen alt ağacı onu bir `data.binding` entry'sinde ya da bir `invoke`'ta adlandırdığında **kullanılır**.

## 9. Sample'lar

1. `samples/<member>.dsn` dosyası bir contract üyesine örnek içerik verir: `sample NAME`. NAME bir contract üyesidir (D4104). Dosya kuralları [02](02-package.md)'de, grameri [01](01-syntax.md)'dedir.
2. Sample'ları sadece editor'ün canvas'ı ve preview'u ([08](08-document-editor.md)) ile `structure.package` ile çalışan embedded bir package okur. Bir app sample okumaz; network'e hiç çıkmayan bu çalışmalarda sample'lar backend'in yerine geçer.
3. **Option'lar.** Bir data üyesinde V, source'un `value` type'ıdır: üyenin result'u R bir list ya da map ise R, değilse `R?` ([05](05-expressions-types-functions.md)). Bir action'da R result type'ı, T bir stream'in chunk type'ıdır.

| Option | Üye | Type | Default |
|---|---|---|---|
| `value` | data | V | empty value |
| `pages` | paginated data; `value` ile birlikte yazılmaz | `list<V>` | yok |
| `result` | stream olmayan action | R | `none` |
| `chunks` | `stream<T>` action | `list<T>` | `[]` |
| `interval` | stream action | `duration` | `100ms` |
| `delay` | hepsi | `duration` | `0ms` |
| `error` | hepsi | `{ kind: symbol, message: text, code: number? }` | `{ kind: unknown, message: "" }` |

4. **Denetim.**
   - Bilinmeyen bir option, üyeye uymayan bir option, `value` ile `pages`'in birlikte yazılması, ya da `error.kind`'ın ne üyenin bildirdiği ne de built-in bir kind olması D4101'dir.
   - Değerler üyenin type'larına karşı denetlenir (D2406).
   - Paginated bir üyede `value` tek bir sayfadır.
5. **İfadeler.** Bir sample ifadesi `$arguments`'ı okuyabilir: çağrının argument'larından oluşan, üyenin parameter'larıyla type'lanmış bir record. `now()`, `uid()` ve diğer function'ları çağırabilir. Başka bir `$` adı, `@`, `self`, `parent`, `event` ve `var()` D4102'dir.
6. **Hesaplanma.** Option değerleri, sample'ın cevapladığı her request için, o request'in `$arguments`'ı, inject edilen saat ve çalışan engine'in `uid` akışıyla hesaplanır. Yüklemede hiç hesaplanmaz ve request'ler arasında cache'lenmez.
7. **Zaman çizelgesi**, zorlanmış bir status yokken:
   - **Data.** Değer ya da ilk sayfa `delay` sonra gelir. Sonraki her sayfa istendikten `delay` sonra gelir. Son sayfaya kadar `more` `true`'dur.
   - **Stream olmayan action.** `delay` sonra `result` ile başarılı olur. `progress` option'ı varsa `progress` `delay` boyunca 0'dan 1'e doğrusal artar ve her frame güncellenir.
   - **Stream action.** İlk chunk `delay` sonra, sonrakiler her `interval`'de bir gelir. Action son chunk'tan hemen sonra, chunk yoksa `delay` sonra başarılı olur.
8. **Sample yoksa.** Kullanılan (§8.5) bir üyenin sample'ı yoksa uyarı D4103'tür.
   - Bir data üyesi hemen `empty` olur.
   - Result'u `none` olan bir action hemen başarılı olur.
   - Diğer action'lar hemen `{ kind: unbound, message: "No sample" }` ile başarısız olur.
9. **Zorlanmış status'ler** `structure.package.statuses` ile verilir ([schema/05](schema/05-motion-responsive-system-structure.md)):

| Zorlanmış status | Data üyesi | Action |
|---|---|---|
| `loading` / `pending` | hiç cevaplanmaz | `pending` kalır |
| `empty` | `delay` sonra empty value | uygulanmaz |
| `ready` / `success` | normal zaman çizelgesi | normal zaman çizelgesi |
| `streaming` | uygulanmaz | chunk'ları verir, sonra `streaming` kalır |
| `error` | `delay` sonra sample'ın `error`'u | `delay` sonra sample'ın `error`'u |
| `cancelled` | uygulanmaz | `delay` sonra `cancelled` |

   Uygulanmayan bir status yok sayılır ve normal zaman çizelgesi çalışır.
10. **Data override'ları.** `structure.package.data[member]`, `value` ve `pages`'in yerine geçer; `delay` korunur.

`samples/threads.dsn`, `samples/login.dsn`, `samples/summarize.dsn`:

```
sample threads
  value: match $arguments.folder {
    "inbox": [{ id: "t1", subject: "Welcome", unread: true, updatedAt: now() }],
    _: [],
  }
  delay: 300ms
```

```
sample login
  result: { id: "u1", name: "Ada" }
  delay: 800ms
  error: { kind: invalid-credentials, message: "Wrong password" }
```

```
sample summarize
  chunks: [{ text: "Two new " }, { text: "invoices." }]
  interval: 50ms
  delay: 400ms
```

## 10. Contract JSON eşlemesi

1. **Kapsam.** Bu eşlemeyi binding adapter (§12), `format-json` ve `parse(t, json)` ([05](05-expressions-types-functions.md)) kullanır. Sample'lar JSON değildir; Desen ifadeleridir (§9). Persistence kendi kodlamasını kullanır (§3.5).
2. **Tablo.**

| Desen type | Çözme (cevaplar ve chunk'lar) | Kodlama (argument'lar) |
|---|---|---|
| `boolean` | `true`, `false` | aynı |
| `number` | number. ±2^53'ün dışındaki tamsayı bir token `shape`'tir; tamsayı token'ı kesir ve üs kısmı olmayan token'dır. Diğerleri en yakın binary64'e yuvarlanır; −0, 0 olur. | en kısa round-trip rakamları; 1e−6 ≤ \|x\| < 1e21 iken konumsal, değilse üslü; ECMAScript biçimi |
| `text` | string; NFC'ye normalize edilir | string |
| symbol union | üyelerden birini adlandıran bir string; değilse `shape` | string |
| `symbol` | geçerli bir symbol olan bir string ([01](01-syntax.md)); değilse `shape` | string |
| `path` | `.` ile birleşmiş iki ya da daha fazla NAME'den oluşan bir string | string |
| `datapath` | string'ler ve negatif olmayan tamsayılardan bir array | aynı |
| `T?` | `null` ya da alanın yokluğu `none`'dır | bir record alanında yazılmaz; bir list item'ı ya da map değeri olarak `null` |
| `list<T>` | array | array |
| `map<T>` | object; tekrar eden bir key `shape`'tir; key sırası korunur | object, ekleme sırasıyla |
| record | object. Eksik bir zorunlu alan ya da onun için `null` `shape`'tir. Bildirilen bir alanın JSON adı iki kez geçerse `shape`'tir. Fazla alanlar yok sayılır. | bildirilen alanlar bildirim sırasıyla; `none` alanlar yazılmaz |
| `time` | RFC 3339 `date-time`: `Z` ya da bir offset; kesir milisaniyeye kesilir | `YYYY-MM-DDTHH:MM:SS.sssZ`; 0000–9999 dışındaki bir yıl kodlanamaz (`shape`) |
| `duration` | milisaniye | aynı |
| `angle` | derece | aynı |
| `length` | px | px; sıfır olmayan bir `%` kısmı kodlamayı başarısız yapar |
| `color` | `#RGB`, `#RGBA`, `#RRGGBB` ya da `#RRGGBBAA`, büyük ya da küçük harf | alpha 255'ten küçükse `#RRGGBBAA`, değilse `#RRGGBB`; büyük harf |
| `file` | `{ "name": text, "type": text, "data": base64 }` (madde 4) | aynı; multipart body'de bir file part'ı (§12.1) |
| `any` | etiketsiz: `null` `none`, boolean, number, string `text`, array `list<any>`, object `map<any>` olur | runtime türüne göre; symbol ve path string olur. Referanslar, `expr`, asset'ler, `%`'li length'ler ve `desen::Flex` değerleri kodlanamaz. |
| union | Union'da symbol üyeleri varsa bir string bunlardan birini adlandırır, değilse `shape`'tir. Başka her değer, symbol olmayan tek üye olarak çözülür. | runtime türüne göre |
| `stream<T>` | her chunk T olarak çözülür | uygulanmaz |

`list<text | number>` `datapath` ile aynı type'tır ve `datapath` satırıyla eşlenir: negatif ya da tam olmayan bir sayı iki yönde de `shape`'tir. Contract'ta bu type başka yoldan yazılamaz (`text | number` D4004'tür, §8.2 madde 5).

3. **Alan adları.** Bir record alanının JSON adı alanın adıdır. `bindings.json`'daki `fields` yeniden adlandırmaları iki yönde de uygulanır (§11.3).
4. **`file`.** `data` RFC 4648 standart alfabesiyle, padding'li base64'tür. `type` MIME type'tır, bilinmiyorsa `""`'dir. Çözülmüş boyutu 16 MiB'ı aşan bir file `shape`'tir.
5. **Hatalar.**
   - Bir çözme hatası, ya da [07](07-runtime.md)'nin limitinden derin bir iç içelik, `shape` kind'lı bir error'dur (R7301).
   - Kodlanamayan bir argument'la bir `invoke` commit'te başarısız olur: request gönderilmez ve handle `shape` ile `error` olur. Bir data source'ta source `shape` ile `error` olur.
   - Boyut limitini aşan bir cevap ya da chunk `network` kind'lı bir error'dur (R7303, limit [07](07-runtime.md)).
   - COLLECTION_ENTRIES ya da TEXT_CODE_POINTS'i ([07](07-runtime.md) §16) aşan bir cevap değeri `shape`'tir.

## 11. `bindings.json`

1. `bindings.json` package'ın içinde değil, geliştiricinin reposundadır ([02](02-package.md)). Sol tarafını, yani üye adlarını ve gerekli key'leri Desen yazar. Sağ tarafını geliştirici doldurur. Aynı package'ı kullanan her app'in, örneğin web ve iOS'un, kendi dosyası olabilir.
2. Dosya UTF-8, yorumsuz JSON'dur. Geçersiz JSON, bilinmeyen bir key ya da yanlış type'ta bir değer D4501'dir.

§8.1'deki contract için:

```json
{
  "desen": 1,
  "package": "acme/mail",
  "api": "https://api.acme.com/v1",
  "credentials": { "token": { "header": "Authorization", "format": "Bearer {value}", "persist": true } },
  "fields": { "Thread.updatedAt": "updated_at" },
  "data": {
    "threads": {
      "get": "/folders/{folder}/threads",
      "page": { "kind": "cursor", "param": "cursor", "items": "/items", "next": "/next" }
    }
  },
  "actions": {
    "archive": { "post": "/threads/{id}/archive", "refreshes": ["threads"] },
    "login": { "post": "/login", "result": "/user", "store": { "token": "/token" }, "errors": { "invalid-credentials": [401] } },
    "logout": { "post": "/logout", "clear": ["token"] },
    "summarize": { "post": "/threads/{threadId}/summary", "stream": "sse", "errors": { "rate-limited": [429] } },
    "upload": { "post": "/files", "body": "multipart" }
  }
}
```

### 11.1 Üst seviye key'ler

| Key | Kural |
|---|---|
| `desen` | zorunlu; `1` |
| `package` | zorunlu; manifest'in `owner/name`'ine eşittir (D4502) |
| `api` | taban URL: `scheme://host[:port][/path]`; query, kullanıcı bilgisi ve fragment taşımaz. Bir entry göreli bir path taşıyorsa zorunludur. (D4501) |
| `headers` | statik header'lar: adından metin değerine bir object |
| `credentials` | adlandırılmış gizli slot'lar; her biri `{ header, format, persist }`. `format` `{value}` içerir. `persist` default olarak `true`'dur. (D4511) |
| `cookies` | default `false`. `true` iken request'ler cookie gönderir ve saklar: web'de tarayıcının credential modu, native shell'lerde API origin'leri için app başına bir cookie jar. |
| `timeout` | cevap header'ları gelene kadar ms; default `30000`; pozitif bir tamsayıdır (D4501). Stream'lerin toplam timeout'u yoktur. |
| `fields` | genel alan yeniden adlandırmaları (§11.3) |
| `media` | uzak media için izinli origin'ler, `scheme://host[:port]` biçiminde (D4501). Yoksa her `https` origin'i, `[]` ise hiçbiri; `system.file.save(url: …)` için aynı listenin yerel geliştirme istisnası [09](09-engine-publish-security.md) §12.3'tedir. |
| `data`, `actions` | üye adıyla anahtarlanmış entry'ler, üyenin türüne uyan bölümde (D4504) |

### 11.2 Entry key'leri

| Key | Kural |
|---|---|
| `get`, `post`, `put`, `patch`, `delete` | tam olarak biri; `api`'ye göreli bir path ya da mutlak bir URL, `{param}` placeholder'larıyla |
| `params` | `{ param: "path" \| "query" \| "body" \| "root" \| "header:Name" }`. Yazılmayan param'ın yeri §12.1'dedir. |
| `body` | `"json"` (default) ya da `"multipart"`; multipart sadece `post`, `put` ya da `patch` ile (D4508) |
| `fields` | bu entry'nin yeniden adlandırmaları (§11.3); genel `fields`'ı geçersiz kılar |
| `result` | cevap body'sinde result'u gösteren bir JSON Pointer (RFC 6901); default `""`. Paginated bir entry'de yazılmaz (D4507). |
| `stream` | `"sse"`, `"ndjson"` ya da `"websocket"`; tam olarak result `stream<T>` olduğunda zorunludur (D4506) |
| `page` | `{ kind: "cursor" \| "offset" \| "page", param, size?, sizeParam?, items?, next? }`; tam olarak üye `paginated` olduğunda zorunludur. `cursor` `next`, `offset` ve `page` `size` ister. (D4507) |
| `errors` | `{ "<declared kind>": [status, …] }`. Bildirilen her kind'ı boş olmayan bir list ile kapsar; her status (100–599) bir kez görünür (D4509). |
| `refreshes` | sadece action'larda: action'ın handle'ı terminal olunca yeniden yüklenecek data üyeleri (§5.3, D4510) |
| `store` | sadece action'larda: `{ slot: pointer }`. 2xx cevap body'sinde pointer'ın gösterdiği text'i slot'a yazar (D4511). |
| `clear` | sadece action'larda: 2xx cevaptan sonra boşaltılacak slot'ların listesi (D4511) |

- Method key'inin değeri ya `/` ile başlayan bir path'tir ya da mutlak bir URL'dir; aksi D4501'dir. Path, sonundaki `/`'lar atılmış `api`'ye eklenir.
- Bir URL ya da path `#`, boşluk ya da kontrol karakteri taşımaz (D4501).
- Bir `{param}` placeholder'ının adı bir NAME'dir; bir placeholder açmayan süslü parantez D4501'dir. Hiçbir param'ı adlandırmayan ya da URL'nin host kısmında duran bir placeholder D4505'tir.
- Dosyanın herhangi bir object'inde aynı ad iki kez D4501'dir.
- JSON Pointer'lar geçersiz sözdizimindeyse D4513'tür. Object'te iki kez geçen bir adı gösteren adım değer göstermez.
- URL'ler `https`'tir; `http` sadece `localhost`, `127.0.0.1` ve `[::1]` için yazılır (D4512).

### 11.3 `fields`

1. Bir anahtar ya `"Type.field"`'dır, adlandırılmış bir contract type'ının alanı için, ya da bir parameter adından veya `result`'tan başlayan noktalı bir yoldur, satır içi record'ların alanları için: `"result.meta.nextCursor"`. Yol alana giden en yakın adlandırılmış type'tan başlar: `Task`'ın satır içi `meta` record'unun alanı `"Task.meta.nextCursor"`'dır. List'ler, map'ler, optional'lar ve union'lar yolda şeffaftır.
   - Anahtar en az iki NAME'dir; tek segmentli bir anahtar D4501'dir. Bir parameter'ın JSON adını değiştirmek language 1'de yoktur.
2. Değer JSON'daki adıdır. Yeniden adlandırma çözmede ve kodlamada uygulanır.
3. Bir entry'nin `fields`'ı aynı anahtar için genel `fields`'ı geçersiz kılar.

### 11.4 Contract'ta olmayan entry'ler

Geliştirici önce başladığında dosyada contract'ta olmayan bir üye adı bulunabilir. Adapter ve deploy check bu entry'leri yok sayar. Editor onları tasarımcıya hazır binding olarak sunar ve üyeyi result'u `any` olan bir taslak olarak ekler ([08](08-document-editor.md)).

1. Böyle bir üye result'u `any` iken yayınlanabilir: D4008 bir uyarıdır (§8.2 madde 6). Tasarım result'un alanlarını dinamik okur; olmayan bir alan `none`'dır ([05](05-expressions-types-functions.md) §12).
2. Result'u `any` olmayan bir type'la yazılan üye sıradan bir üyedir ve D4008 kalkar.
3. Type'ların geliştiricinin tarafından gelmesi sonraki bir özelliktir; language 1 onu tanımlamaz.

## 12. Binding adapter

Binding adapter core'un bir parçasıdır. `bindings.json`'u okur, dili hiç okumaz. Contract çağrılarından HTTP request'leri kurar ve cevapları çözer. Request'leri shell gönderir ([09](09-engine-publish-security.md)). Tasarım hiçbir URL görmez.

### 12.1 Request

1. **URL.** Method key'inin değeri kullanılır. `{param}` placeholder'ı param'ın percent-encoded metin biçimiyle değişir: text olduğu gibi, number en kısa biçimde, symbol adıyla, boolean `true` ya da `false`, time ISO biçiminde. Path'teki bir param optional olmayan `text`, `number`, `symbol`, symbol union, `boolean` ya da `time`'dır (D4505).
   - Percent-encoding, RFC 3986'nın unreserved kümesi (`A–Z a–z 0–9 - . _ ~`) dışındaki her UTF-8 byte'ını `%XX` yapar.
   - Bir placeholder'ın durduğu path segment'i boş, `.` ya da `..` çıkarsa request gönderilmez; çağrı `shape` ile başarısız olur (R7301).
2. **Param yerleşimi.** `params`'ta yazılmayan bir param, path'te geçiyorsa path'e, değilse `get` ve `delete`'te query'ye, `post`, `put` ve `patch`'te body'ye gider.
3. **Query.** `name=value` çiftleridir. Bir list key'i her eleman için tekrarlar. `none` yazılmaz. Query'de bir record ya da map D4505'tir. Değerler madde 1'deki metin biçimiyle yazılır; diğer skalerler JSON kodlamalarının (§10) metniyle.
4. **JSON body.** Body param'larından bir object'tir; §10'daki eşlemeyle ve `fields` ile kurulur. Body param'ı olmayan bir request body göndermez. Body param'ı olan bir request, bütün body argument'ları `none` olsa da body gönderir (`{}`); `none` bir `root` argument'ı body göndermez.
5. **`root`.** Param'ın JSON'u bütün body olarak gönderilir. En çok bir param `root`'tur ve o zaman başka body param'ı olmaz (D4505). Multipart ile yazılmaz (D4508).
6. **Multipart body.** Her body param'ı bir part'tır. Bir `file` adı ve MIME type'ıyla bir file part'ıdır. Bir `list<file>` her file için aynı adla bir part'tır. Diğer değerler JSON text part'larıdır.
7. **Header'lar.** Sırasıyla: statik `headers`, sonra `header:` param'ları. Adapter bunlardan sonra `Accept: application/json`'u, body varken de `Content-Type: application/json`'u ekler. Değeri olan her credential slot'unun `format`'ıyla kurulan header'ı shell en sona ekler ([09](09-engine-publish-security.md) §5.4 madde 3). Bir `header:` param'ı metin biçimiyle gönderilir, `none` ise yazılmaz; bir list ya da record D4505'tir. CR, LF ya da NUL içeren bir `header:` değeri `shape`'tir. Header adı bir RFC 9110 token'ıdır. `Content-Type` ve `Accept`'i adapter kendisi koyar; bu adlarla bir statik header ya da `header:` param'ı D4505'tir.

### 12.2 Cevap

1. **Önce `errors`.** Cevabın status'ü `errors` map'inde bir kind'ın listesindeyse sonuç o kind'dan bir error'dur.
2. **2xx.** Body JSON olarak çözülür, `result` pointer'ı uygulanır ve değer type'ına eşlenir (§10). Pointer bir değer göstermiyorsa ya da değer uymuyorsa `shape`'tir. Result'u `none` olan bir üyede body çözülmez.
3. **Diğer status'ler** `unknown`'dur ve `code` status'tür.
4. `message` §8.4'e göredir.
5. **Taşıma hatası ya da timeout** `network`'tür. Taşıma hatasının runtime diagnostic'i yoktur.
6. **`store`.** 2xx cevapta pointer bir text gösteriyorsa slot o text'i alır; göstermiyorsa slot değişmez. Action'ın sonucu bundan etkilenmez.
7. **`clear`** listelenen slot'ları 2xx cevaptan sonra boşaltır.
8. Adapter yeniden denemez ve cache'lemez. Runtime'da entry'si olmayan bir üye hemen `unbound` ile başarısız olur (R7302).

### 12.3 Stream'ler

1. **SSE.** Bir event'in `data` satırları LF ile birleşince bir JSON chunk'tır. `event: error` handle'ı `unknown` kind'ı ve data'nın `message`'ıyla bitirir. Yorumlar, `id` ve `retry` yok sayılır. Bağlantının kapanması başarıdır.
2. **NDJSON.** Boş olmayan her satır bir chunk'tır. Body'nin sonu başarıdır.
3. **WebSocket.**
   - Method key'i `get`'tir (D4506). URL'nin `https`'i `wss`, localhost için `http`'si `ws` olur.
   - Path ve `query` param'ları `get`'teki gibi yerleşir. Diğer param'lar ilk mesajı oluşturan tek bir JSON object'tir.
   - Handshake özel header taşımaz: statik header'lar ve credential header'ları uygulanmaz, `header:` param'ı D4505'tir. `cookies` uygulanır.
   - Gelen her JSON mesajı bir chunk'tır. Handle soket açıkken `streaming`, sunucu normal kapatınca `success`, aksi halde `network` kind'lı `error`'dur. `cancel` soketi kapatır. İstemci ilk mesajdan sonra bir şey göndermez.

### 12.4 Sayfalama

1. **`cursor`.** `param` önceki sayfanın `next` değeriyle gönderilir; ilk sayfada gönderilmez. Item'lar `items` pointer'ından, sonraki cursor `next` pointer'ından okunur. `next` var ve `null` değilken `more` `true`'dur.
2. **`offset`.** `param` o ana kadar yüklenen item sayısıyla, `sizeParam` yazılmışsa `size` ile gönderilir.
3. **`page`.** `param` 1'den başlayarak gönderilir; `sizeParam` yazılmışsa `size` ile.
4. `offset` ve `page`'de alınan item sayısı `size`'a eşitken `more` `true`'dur.
5. `items`'ın default'u `""`'dir: bütün body item listesidir.
6. Sayfa param'ları, `params`'ta yazılmamış bir param gibi yerleşir (§12.1).

### 12.5 Credential'lar

1. Credential'ları shell tutar. Native shell'ler platformun keychain'ini ya da keystore'unu kullanır. Web shell onları bellekte, `persist` `true` ise origin storage'da da tutar.
2. Bir tasarım credential'ları hiçbir zaman okuyamaz.

## 13. Deploy check

1. Deploy check, bir package sürümünün belirli bir `bindings.json` ile çalışıp çalışamayacağını söyler. Bu, flows'taki temel kuralın birinci koşuludur. `check(document, bindings)` ([05](05-expressions-types-functions.md)) ve `desen check --bindings <file>` ([09](09-engine-publish-security.md)) onu çalıştırır.
2. Kullanılan (§8.5) her üyenin, doğru bölümde (D4504) ve D4502–D4513'ün hepsini sağlayan bir entry'si vardır. Entry yoksa ya da bir boşluk taşıyorsa D4503'tür.
3. **Boşluklar** şunlardır: boş bir string, boş bir `errors` listesi ve boş bir `page` alanı. Pointer değerleri (`result`, `page.items`, `page.next` ve `store`'un değerleri) boş olabilir; boş pointer bütün body'yi gösterir.
4. Kullanılmayan entry'ler ve contract'ta olmayan adlar denetlenmez. Dosya biçimi (D4501) ve `package` (D4502) her zaman denetlenir; üst seviye `api`, `media`, `headers` ve `credentials` da.
5. Deploy check publish'i hiçbir zaman engellemez. Bir sürümün hangi app'e çıkacağına ve PR açılıp açılmayacağına karar verir ([09](09-engine-publish-security.md)).
6. **İskelet satırları.** Check geçmediğinde açılan PR, `bindings.json`'a sağ tarafları boş satırlar ekler:
   - yeni bir data üyesi için `"name": { "get": "" }`; üye paginated ise ayrıca `"page": { "kind": "", "param": "" }`;
   - yeni bir action için `"name": { "post": "" }`; result bir stream ise ayrıca `"stream": ""`;
   - error kind'ları bildiren her yeni üye için her kind boş bir listeyle `"errors"`;
   - var olan bir entry'de eksik olan her gerekli key ve her `errors` kind'ı, boş sağ tarafıyla. Var olan sağ taraflar hiç değişmez;
   - manifest'in `renames`'indeki `data` ve `action` yeniden adlandırmaları için entry key'leri yeni adlara taşınır ([02](02-package.md)).

Örneğin contract'a `action star(id: text): none` ve `action translate(threadId: text): stream<Chunk>` (`errors: [rate-limited]` ile) eklenirse:

```json
"star": { "post": "" },
"translate": { "post": "", "stream": "", "errors": { "rate-limited": [] } }
```

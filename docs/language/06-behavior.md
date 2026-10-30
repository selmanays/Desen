---
type: specification
status: current
scope: core
---

# Behavior: actions, handlers, events and input

Kullanıcı girdisinin nasıl olaya ve eyleme dönüştüğünü belirler. Ortak bilgisayar etkileşimleri capability’den gelir; her tasarım için yeniden yazılmaz. Bu bölüm normatiftir.

Bu bölüm bir thing'in davranışını tanımlar: action değerlerinin her biçimi, handler, trigger ve handle key'li property satırları, event sınıfları ve dispatch, capture ve bubble, `stop` ve `prevent`, listener'lar, custom event'ler, lifecycle event'leri, pointer, keyboard ve focus input'u, assistive action'lar ve her capability'nin getirdiği evrensel etkileşim kuralları. Satırların ve action'ların sözdizimi [01](01-syntax.md)'de, task, transaction, savepoint, watcher ve mount modeli [07](07-runtime.md)'de, ifadelerin ve type'ların anlamı [05](05-expressions-types-functions.md)'te, template ile instance arasındaki handler birleşimi [03](03-things.md)'te, `data.schema` row'ları [schema/](schema/00-model.md) altındadır. Bu bölüm onları tekrar etmez, onlara bağlanır. Sabitler (SLOP, LONG_PRESS …) [07](07-runtime.md)'nin sabitler tablosundadır; kodların metni [10](10-diagnostics.md)'dadır.

## 1. Terimler

| Terim | Anlamı |
|---|---|
| action | `action` type'ında bir değer. Bir şey yapar; sadece bir action slot'unda durur (§2.1). |
| action slot | Değeri action olması gereken yer (§2.1). |
| handler key | Değeri action olan property key'i: event key, prefix key (`events.on`, `events.capture`, `events.listen`), trigger key (`logic.when`) ya da handle key (`network.stream`, `network.response`) (§3). |
| layer | Bir instance root'unda template root'un satırları ile instance'ın satırları, bir runtime thing'in iki layer'ıdır ([03](03-things.md)). Instance olmayan bir thing'in tek layer'ı vardır. |
| dispatch | Bir event'in event path boyunca eşleşen key'lere ulaştırılması (§4.4). |
| built-in davranış | Engine'in bir event'e verdiği evrensel cevap: focus, seçim, text düzenleme, scroll … `prevent` onu iptal eder (§4.5). |
| activation input | Bir gesture chain başlatan input (§4.9). |
| gesture chain | Bir activation task'ının ve onun follow-up task'larının bütün transaction'ları (§4.9). |
| top layer | En son açılan overlay layer'ı; açık overlay yoksa top destination ([07](07-runtime.md) §10.1). |
| follow-up task, savepoint, transaction, check point, maintenance, layout task | [07](07-runtime.md)'deki anlamlarıyla. |

## 2. Action'lar

### 2.1 Action slot'ları

1. Şunlar birer **action slot**'udur:
   1. bir handler key'inin değeri (§3);
   2. bir `if` action'ının `then` ve `else` item'ları;
   3. `each`, `after`, `every`, `debounce` ve `throttle`'ın `do` item'ı;
   4. bir action slot'undaki list'in her item'ı;
   5. bir action slot'undaki `match`'in her arm değeri.
2. Bir action slot'undaki item şunlardan biridir:
   - bir action (§2.4–§2.8);
   - `prevent`, `stop` ya da `close` symbol'ü;
   - arm değerleri action slot'u olan bir `match`;
   - item'ları action slot'u olan bir list; bu list bir action list'inin item'ı olamaz;
   - bir hole (`?`).
3. Bir action slot'undaki başka her şey D2707'dir: `none`, başka bir symbol, bir action list'inin içindeki list ve action olmayan her ifade. `else none` D0120'dir; `else`'siz yazılır.
4. Action slot'u dışındaki bir action D2707'dir. Tek istisna: `invoke`, `after` ve `every`, `set` ya da `let`'in sağ tarafının tamamı olabilir; orada handle üretirler (§2.6, §2.8). Sağ taraftaki başka bir action D2707'dir.
5. `action` type'ı sadece handler key'lerinin `data.schema` value type'ında geçer: `action | list<action>`. Kaynakta yazılan `action` type'ı (declaration entry, parameter, contract üyesi, `types.dsn`) D2410'dur. Bu yüzden bir action değeri saklanmaz, geçirilmez, karşılaştırılmaz ve döndürülmez. Template callback parameter'ı almaz; host'a custom event ile bildirir (§4.8).
6. Parser bir item konumunda action ile ifadeyi ilk iki birimden ayırır (R3 kuralı ve 27 action kelimesi, [01](01-syntax.md) §7.5).

### 2.2 Bir action değerinin çalışması

1. **Sıra.** Bir list'in item'ları sırayla çalışır. Her write, sonraki item'lara, ifadelere ve pull'lara hemen görünür.
2. **Bir action'ın içindeki değerlendirme sırası:**
   1. lvalue'nun tabanı ile selector ve index ifadeleri, soldan sağa;
   2. diğer operand'lar, soldan sağa;
   3. işlemin kendisi.

   İlk hata bir runtime hatasıdır; değerin savepoint'i geri alınır ([07](07-runtime.md)).
3. **`let`.**
   - List item'ı olan bir `let`, aynı list'in sonraki item'larında ve onların iç slot'larında görünür. Başka hiçbir yerde görünmez.
   - Immutable'dır: ona `set` D2706'dır.
   - Görünen bir adı tekrar kullanamaz (D1001). Kardeş list'ler aynı adı kullanabilir.
   - Adı hiç okunmayan `let`, list item'ı olmayan `let` dahil, D2105'tir.
4. **Boş ve tek item'lı list'ler.** `[]` hiçbir şey yapmaz ve D3306'dır; bir match arm değeri olarak kasıtlı boş arm'ı gösterir ve uyarı almaz. `[a]` ile `a` aynı anlamdadır ve ikisi de canonical'dır; editor `a` yazar.
5. **`event`.** Bir handler değerinde `event`, key'in event'inin payload'ıdır (§4.2). Değer boyunca değişmez.
6. **Dangling `else`.** `else` en yakın `if … then`'e bağlanır; hiçbir `then` item'ını izlemeyen `else` D0104'tür. Bir item şu durumlarda **open-tailed**'dır:
   - `else`'siz bir `if`;
   - `else` item'ı open-tailed olan bir `if`;
   - `do` item'ı open-tailed olan bir `each`, `after`, `every`, `debounce` ya da `throttle`;
   - sağ tarafı open-tailed olan bir `set` ya da `let`.

   `else`'li bir `if`'in `then` item'ı open-tailed ise tek item'lı bir list'e sarılır: `if p then [if q then a] else b`. Sarma normal formun kuralıdır ([08](08-document-editor.md)); sarılmamış hali D6202'dir.

### 2.3 Etkilerin zamanı

| Action | Etki | Ne zaman |
|---|---|---|
| `set`, `let`, `toggle`, `increment`, `add`, `remove`, `undo`, `redo` | write | Hemen; aynı transaction'daki sonraki okumalar görür. |
| `clear-history` | history stack'ini boşaltır | Hemen; savepoint'iyle geri alınır. |
| `group-history` | task'ın history step'ini bir group'a katar | Hemen; savepoint'iyle geri alınır, katılma step kapanırken olur. |
| `show`, `hide` | visibility override write (§2.5) | Hemen. |
| `emit` | event kuyruğu | Transaction'ın event kuyruğuna eklenir; §4.8'deki noktalarda dispatch edilir. |
| `prevent`, `stop` | event flag'i | Hemen, dispatch edilen event'e (§4.6). |
| `focus`, `scroll` | layout effect'i | Kuyruğa alınır; task'ın ilk layout pass'inden sonra layout task'ında uygulanır ([07](07-runtime.md)). |
| `navigate`, `open NAME`, `close` | core effect'i | Commit'te, çalışma sırasıyla; ardından gelen maintenance mount ve unmount eder. |
| `invoke`, `copy`, `open url` | shell effect'i | Commit'te gönderilir. `invoke`'un handle'ı hemen vardır. |
| `cancel` | write ve shell effect'i | Status hemen `cancelled` olur; abort commit'te gider (§2.6). |
| `reload` | source isteği | Commit'ten sonra, [04](04-state-data-contract.md)'ün erteleme kurallarıyla. |
| `after`, `every`, `debounce`, `throttle` | timer | Timer hemen kurulur (§2.8). |

Bir savepoint geri alındığında onun write'ları, visibility override'ları, kuyruğa aldığı effect'ler ve event'ler, kurduğu timer'lar ve koyduğu flag'ler geri alınır. Built-in davranışların write'ları hiçbir savepoint'e ait değildir (§4.5).

### 2.4 State action'ları

**Lvalue ve write kuralları**

1. Lvalue, bir `$x` ile `.field`, `[i]`, `[f: v]` ve `[tree f: v]` adımlarından oluşur ([01](01-syntax.md)). Okuma anlamı [05](05-expressions-types-functions.md)'tedir.
2. **Yazılabilir hedefler:** `$x`'in [05](05-expressions-types-functions.md) §6.1'e göre çözüldüğü bir `state.local` entry'si, satırın thing'inde ya da aynı dosyadaki lexical bir ancestor'ında; bir `bind` parameter'ı, yani host'taki lvalue ([03](03-things.md)); bir `data.binding` source'unun `.value`'su ve altı, yani optimistic overlay ([04](04-state-data-contract.md)).
3. **Yazılamaz hedefler** (D2706): derived state, `bind`'sız parameter, `let` local'i, bir source'un kendisi ya da `status`, `error`, `more`, `reloading` ve `paging` alanları ([04](04-state-data-contract.md) §5.5), `source` ya da `handle` type'lı bir parameter. Başka bir thing'in state'ine sadece `@x.$n` ile ulaşılır; o hiçbir zaman lvalue değildir ve onu hedef almak bir parse hatasıdır ([01](01-syntax.md) §6.9).
4. **Her adım çözülmelidir.** Aralık dışı ya da tamsayı olmayan index, eşleşmeyen selector ve eksik bir ara değer R7002'dir; savepoint geri alınır. Olmayan bir map key'ine yazmak o key'i yaratır.
5. **Key rename.** Keyed bir list elemanının key alanına `[key: v]`, `[tree key: v]` ya da index üzerinden yazmak bir key rename'dir. Var olan bir key'e rename R7002'dir. Rename'in `each` copy'lerine etkisi [07](07-runtime.md)'de, source overlay'ine etkisi [04](04-state-data-contract.md)'tedir.
6. Değerin type'ı hedefin type'ına uymazsa D2406'dır.

| Action | Hedef ve operand | Anlamı |
|---|---|---|
| `set lv = v` | `v`, `lv`'nin type'ına uyar; ya da `invoke`, `after`, `every` | `lv`'ye yazar. |
| `let $x = v` | `v` herhangi bir ifade; ya da `invoke`, `after`, `every` | Bir local tanımlar (§2.2). |
| `toggle lv` | `lv: boolean` | Değeri çevirir. |
| `toggle v in lv` | `lv: list<T>`, `v: T` | `v`'ye derinlemesine eşit her elemanı çıkarır; hiç yoksa `v`'yi sona ekler. |
| `increment lv [by e]` | `lv`: number, length, angle, duration ya da time | `e`'yi ekler; negatif `e` azaltır. `by` yazılmazsa number için `1`, length için `1` (px), angle için `1deg`'dir. Duration ve time için `by` zorunludur ve type'ı `duration`'dır. |
| `add e to lv [at i]` | `lv: list<T>` ve `e: T`; ya da `lv: text` ve `e: text` | Sona ekler. `at i` ile `i` konumuna ekler: list index'i ya da grapheme index'i, `0..count`. |
| `remove e from lv` | `lv: list<T>` ve `e: T`; ya da `lv: map<T>` ve `e: text` (D2406) | List'ten `e`'ye derinlemesine eşit her elemanı, map'ten `e` key'li entry'yi çıkarır. Eşleşen eleman ya da key yoksa hiçbir şey yapmaz. |
| `undo $s`, `redo $s` | `$s`, bir `state.history` entry'si | `$s`'yi listeleyen history stack'inde bir adım geri ya da ileri gider ([04](04-state-data-contract.md)). |
| `clear-history $s` | `$s`, bir `state.history` entry'si | `$s`'yi listeleyen bütün stack'i boşaltır ve o anki değerleri yeni başlangıç yapar ([04](04-state-data-contract.md) §4.6). |
| `group-history $s by k` | `$s`, bir `state.history` entry'si; `k` herhangi bir değer | Task'ın `$s`'yi listeleyen stack'teki step'ini k key'li history group'una katar; aynı key'li art arda step'ler tek undo adımıdır ([04](04-state-data-contract.md) §4.3 madde 5). |

- `toggle`'ın hedefi lvalue değilse D0112'dir; `toggle none in lv` D0120'dir.
- `increment`'in desteklemediği type ve eksik zorunlu `by` D2501'dir. Sonlu olmayan sonuç R7004'tür.
- `add … at i`'de `i` aralık dışındaysa R7002'dir. `remove`'un text hedefi ve `add`'in map hedefi D2406'dır.
- `undo`, `redo`, `clear-history` ya da `group-history`'nin hedefi hiçbir `state.history`'de değilse D3112'dir.

### 2.5 Ekran action'ları

Bir `thingref` şunlardan biridir: `@name`, `@name[k…]`, `@{e}`, `self`, `parent` ya da `?` ([01](01-syntax.md), [05](05-expressions-types-functions.md)).

**`show t`, `hide t`**
1. Hedefin **visibility override** cell'ine yazar: `show` `true`, `hide` `false`.
2. Cell her mount'ta atanmamış başlar; bu yüzden yeniden mount onu sıfırlar. Her `each` copy'sinin kendi cell'i vardır.
3. Cell atanmışken, hedefin etkin `existence.visible` değerinin yerine geçer. Hangi rank'ten gelirse gelsin, instance satırları dahil.
4. Etkin `existence.visible`'ı sabit olmayan bir ifade olan hedef, statik olarak bilindiğinde D3201'dir; runtime'da hiçbir şey yapmaz ve R7106'dır.
5. `none` ya da unmount olmuş hedef hiçbir şey yapmaz (R7104).
6. Override bir write'tır, savepoint'iyle geri alınır. State değildir; persist edilmez ve history'ye girmez.

**`focus t`, `focus none`**
1. Operand, action çalıştığı anda değerlendirilir: `@name` ve `@name[k…]` o anki copy bağlamındaki statik path'e ve key değerlerine, `@{e}` `e`'nin değerine, `self` ve `parent` o thing'e dönüşür. Bu yüzden `focus @{$openPath[$level - 1]}`, arkasından gelen `set $openPath = …`'dan önceki değeri okur.
2. Thing'e çözümleme ve focus'un taşınması isteğin uygulandığı anda olur (§7.2, §7.3). Aynı task'ta mount olan bir thing focus alabilir.
3. Sadece literal `focus none` focus'u temizler. Hiçbir şeye çözülmeyen bir istek focus'u değiştirmez (R7104).

**`scroll X to e [animated]`**
1. Operand'lar action çalıştığı anda değerlendirilir; effect layout task'ında uygulanır.
2. `e` şunlardan biridir:
   - `start` ya da `end`: kaydırılabilen her eksende. Yatay eksende mantıksaldır (RTL'de aynalanır), dikey eksende fizikseldir;
   - `X`'in bir descendant'ı: onu tamamen gösteren en küçük kaydırma. Viewport'tan büyük bir thing'in başlangıç kenarı gösterilir. Aradaki iç scroller'lar da kayar;
   - bir `desen::Point`: content offset'i;
   - bir number: tek kaydırılabilen eksendeki offset. Runtime'da iki eksen de kayıyorsa R7005'tir.

   Başka bir type D2406'dır.
3. Offset'ler `scroll.pan.bounds`'a göre sıkıştırılır.
4. `animated` SCROLL_ANIMATION sürer ve hedefini her frame yeniden sıkıştırır. Kullanıcının o scroller'ı kaydırması onu olduğu yerde durdurur. Aynı scroller'a yeni bir `scroll`, o anki offset'ten yeniden başlar. `animated` olmayan `scroll` atlar. `scroll` hiçbir zaman snap yapmaz.
5. Iskalamalar:
   - `X` bir scroller değil: hiçbir şey yapmaz (R7103);
   - `X` ya da hedef thing `none` ya da unmount olmuş: hiçbir şey yapmaz (R7104);
   - hedef thing `X`'in descendant'ı değil: statik olarak bilindiğinde D3705, runtime'da hiçbir şey yapmaz (R7107).
6. Virtualization'da cull edilmiş hedef önce layout edilir ([schema/03](schema/03-interaction-input.md)).

**`navigate NAME [r] [replace]`, `navigate back`**
1. Destination stack'ini commit'te değiştirir. Her `navigate` önce açık overlay layer'larının hepsini kapatır.
2. `navigate NAME r` bu package'ın bir screen'ini push eder; `replace` ile top destination'ın yerine koyar. `navigate back` top destination'ı pop eder; tek destination kaldıysa hiçbir şey yapmaz.
3. `r` screen'in argument'larıdır ve argument gibi check edilir ([03](03-things.md)).
4. `NAME` bu package'ın bir screen'ini adlandırır (D2406). Screen adlandırmak sadece screen tanımının alt ağacında olur (D3006). `back` ya da `url` adlı screen D1005'tir.
5. Stack'in mount ve unmount sırası, transition ve limit [07](07-runtime.md)'dedir; focus §7.6'dadır.

**`open NAME [r]`, `open url e`**
1. `open NAME r` bu package'ın bir screen'ini commit'te bir overlay layer'ı olarak push eder. `r` ve `NAME` `navigate` gibi check edilir. Layer limiti aşılırsa `open` yok sayılır (R7212). Overlay'in focus davranışı §7.6'dadır.
2. `open url e`: `e` bir `text`'tir. Shell URL'yi app'in dışında açar. Sadece `https`, `mailto` ve `tel` şemaları açılır; başka bir şema hiçbir şey yapmaz (R7102). Gesture-gated'dır (§2.9).

**`close`**
- Commit'te `self`'i içeren overlay layer'ını exit transition'ını oynatarak kapatır. Aynı layer için birden çok `close` onu bir kez kapatır. `self` bir overlay layer'ında değilse hiçbir şey yapmaz (R7105).

**`copy e`**
1. `e` şunlardan biridir: `text`, JSON'a eşlenebilen bir data type'ı ya da bunlardan birinin `handle<T>`'si. Thing'ler, başka handle'lar, source'lar ve `expr` değerleri D2705'tir.
2. Commit'te:
   - `text`, sistem clipboard'ına düz metin olarak yazılır;
   - başka bir `v` değeri için clipboard'a `v`'nin canonical JSON metni yazılır. Engine ayrıca (bu package'ın adı, `v`, o JSON metni) üçlüsünü kendi private clipboard entry'si olarak tutar; her yeni `copy` onu değiştirir. Paste'in bu entry'yi nasıl okuduğu [schema/03](schema/03-interaction-input.md)'tedir;
   - bir handle için shell'den, handle `success` olduğunda onun sonucunu yazması istenir. Handle başka bir status'le biterse, commit'ten sonra COPY_WAIT içinde `success` olmazsa ya da daha sonraki bir `copy` önce commit olursa hiçbir şey yazılmaz (R7108).
3. İki biçim de gesture-gated'dır (§2.9).

### 2.6 Backend action'ları

**`invoke`**
1. İki biçimi vardır:
   - `invoke member(name: e, …)`: bir contract action'ı. Sadece screen alt ağaçlarında yazılır (D3006);
   - `invoke system.<group>.<request>(name: e, …)`: bir system request'i. Her yerde yazılır. Katalog `data.schema`'nın `request` sınıfıdır ([schema/05](schema/05-motion-responsive-system-structure.md)); bilinmeyen path D2102'dir.
2. Argument'lar adlıdır. Bir contract action'ının argument'ları [04](04-state-data-contract.md) §8.5'e göre eşleşir (D4009, D4010; tekrar eden ad D0106). Bir system request'inde eksik required argument D3001, parameter olmayan ad D3009, uymayan değer D2406'dır. Encode edilemeyen bir argument request göndermez; handle `shape` kind'ıyla `error` olur ([04](04-state-data-contract.md)).
3. Handle hemen, `pending` status'üyle vardır. Request commit'te gider. Savepoint geri alınırsa effect düşer ve handle atılır.
4. Tek başına bir action olarak `invoke` handle'ı saklamaz. Handle'ı tutmak için `set $h = invoke …` ya da `let $h = invoke …` yazılır.
5. System request'leri:
   - reddedilen izin `denied`, eksik platform yeteneği `unsupported`, kullanıcının vazgeçmesi `cancelled` verir;
   - gesture chain isteyen request'ler §2.9'a uyar;
   - `file` değerleri salt okunurdur ve package çalıştığı sürece geçerlidir.

**Handle'lar**
1. Handle, bir isteğin durumuna canlı bir referanstır. `==` handle'ları kimlikle karşılaştırır. Alanları ve `handle<T>` type'ı [05](05-expressions-types-functions.md)'tedir.
2. `id`'si `"h"` ile çalışan package'ın bir sayacıdır. Sayaç 1'den başlar ve timer'lar dahil yaratılan her handle'ı sayar.
3. Status'ler: handle `pending` başlar. Bir stream handle'ı ilk chunk'ta `streaming` olur. `success`, `error` ya da `cancelled` ile biter; terminal status bir daha değişmez. `after` timer'ı `pending`'den `success` ya da `cancelled`'a, `every` timer'ı `streaming`'den `cancelled`'a gider.
4. Handle'lar persist edilmez, history'ye ve contract'a girmez.
5. Yaratan thing'in unmount olması contract action ve system request handle'larını iptal etmez. Timer'lar sahiplerine aittir (§2.8).
6. Aynı anda terminal olmayan contract action ve system request handle'larının sayısı sınırlıdır; aşan `invoke`'un handle'ı bir follow-up task'ta `network` kind'ıyla başarısız olur (R7208, limit [07](07-runtime.md)'de). Data yüklemeleri bu limite girmez.

**`cancel e`**
1. `e: handle<…>?`'dir; başka bir type D2406'dır.
2. `none` ya da terminal bir handle için hiçbir şey yapmaz.
3. Aksi halde:
   1. status hemen, bu transaction'ın bir write'ı olarak `cancelled` olur; geri alma onu geri getirir;
   2. abort ya da timer'ın kaldırılması kuyruğa alınır;
   3. sonra gelen chunk'lar ve response'lar düşürülür;
   4. `{ status: cancelled, result: none, error: none }` ile `network.response` bir follow-up task'ta teslim edilir.
4. `invoke`'u ile aynı transaction'daki `cancel` request'in hiç gönderilmemesini sağlar.

**`reload $s`**
- `$s` görünen bir `data.binding` source'udur (D2406). Tam bir yeniden yükleme ister; yükleme [04](04-state-data-contract.md)'ün erteleme kurallarına uyar.

### 2.7 Event action'ları

- `emit N [r]` bir custom event'i kuyruğa ekler (§4.8).
- `prevent` ve `stop`, dispatch edilen event'e flag koyar (§4.6).
- `emit` hiçbir zaman `stop` ya da `prevent` anlamına gelmez.

### 2.8 Kontrol action'ları ve timer'lar

**`if c then a [else b]`**
1. `c` bir test konumudur ([05](05-expressions-types-functions.md) §8.4): `boolean`, boolean'a cast edilen `any` ya da presence test (D2303). `and`, `or` ve `not` içindeki presence test D2304'tür.
2. Narrowing `a`'nın içinde geçerlidir ([05](05-expressions-types-functions.md)).
3. `c` false ve `else` yoksa hiçbir şey olmaz. `c` runtime'da başarısız olursa savepoint geri alınır.

**`match` bir action slot'unda**
1. Arm'lar yukarıdan test edilir; ilk eşleşen arm'ın değeri çalışır. Hiçbiri eşleşmezse hiçbir şey olmaz.
2. Sonlu bir subject üzerinde `_`'sız ve kapsayıcı olmayan bir match D2305'tir (uyarı). Bir guard match yine `_` ile biter (D2302).

**`each s as $x[, $i] do a`**
1. `s` sonlu bir list (item ve number index), map (değer ve text key) ya da bunların optional'ıdır; başka bir type D2406'dır. `none` hiç tur üretmez.
2. Action başladığında alınan bir snapshot üzerinde döner. Her tur yeni bir scope alır. Gövdedeki write'lar sonraki turlara görünür.
3. Alias'lar D1001'e uyar.

**Timer'lar: `after d do a`, `every d do a`, `debounce d do a`, `throttle d do a`**
1. `d` bir `duration`'dır (D2406).
2. **Sahip.** Timer'ın sahibi, action'ı çalıştıran handler, watcher, lifecycle ya da deferred body'nin thing'idir. Bir instance satırı için bu instance root'tur. Her `each` copy'si ayrı bir sahiptir.
3. **Deferred body** `do` item'ıdır.
   - Action çalıştığında **değerle yakalanır**: `let` local'leri, `each` action alias'ları ve `event`.
   - Body çalıştığında **taze okunur**: state'ler, parameter'lar, sahip copy'nin `structure.each` alias'ları ve capability'ler.
   - Body kendi timer task'ı olarak çalışır ([07](07-runtime.md)); gesture chain değildir. İçindeki `stop` ve `prevent` D3701 ve D3702'dir. Body'nin emit'leri body bitince dispatch edilir (§4.8).
4. **`after d`.** Body vadesinde bir kez çalışır; vade ve çalıştığı frame [07](07-runtime.md) §3.5'tedir. Handle'ı `handle<none>`'dır: `pending`, body task'ı başladığında `success`, ya da `cancelled`.
5. **`every d`.** Body her vadede çalışır; aralık en az EVERY_MIN'dir. Vadeler ve bir tick'in geçtiği birden çok vade [07](07-runtime.md) §3.5'tedir. Handle iptal edilene kadar `streaming` kalır.
6. **`debounce d`** action'ın site'ına ve sahibine göre anahtarlanır. Site, member (thing ve key) ile action node'unun değer içindeki konumudur. Her çalışma vadeyi `now() + d` yapar ve yakalananları değiştirir. Body vadede bir kez çalışır.
7. **`throttle d`** aynı biçimde anahtarlanır. Bir penceredeki ilk çalışma body'yi hemen, satır içinde, o anki savepoint'in parçası olarak çalıştırır ve `d` uzunluğunda bir pencere açar. Pencere içindeki sonraki çalışmalar pencerenin sonunda, son yakalananlarla bir trailing çalışma bırakır.
8. **Sahibin unmount'u.** Sahibin timer'ları `cancelled` olur ve subscriber'ları bir follow-up task'ta `cancelled` ile `network.response` alır. Sahibin bekleyen `debounce` ve `throttle` çalışmaları düşer. Bir timer handle'ını başka bir state'e yazmak sahibini değiştirmez.
9. **Hatalar.** Başarısız bir body kendi transaction'ını geri alır. `every` çalışmayı sürdürür.
10. Tek başına yazılan `after` ya da `every` handle'ı saklamaz ama timer çalışır. İptal etmek için handle bir state'e yazılır: `cancel $t` ardından `set $t = after 150ms do …`.
11. Aktif timer limiti ve askıya alınmadan dönüşte kaçırılan tick'ler [07](07-runtime.md)'dedir (R7209).

### 2.9 Gesture-gated effect'ler

1. Gesture-gated effect'ler şunlardır: `copy`, `open url` ve row'unda "gesture chain: yes" yazan request'ler.
2. Bir gesture chain dışında commit edilirlerse:
   - `copy` ve `open url` yapılmaz (R7102);
   - request'in handle'ı bir follow-up task'ta `denied` kind'ıyla başarısız olur (R7102).
3. Gesture-gated bir action, hiçbir zaman gesture chain'de çalışmayan bir değerdeyse D3603'tür (uyarı). Bu değerler şunlardır: `after`, `every` ve `debounce`'un `do` item'ı; `network.stream` ve `network.response` key'lerinin değeri; `lifecycle.suspend`, `lifecycle.update`, `lifecycle.layout` ve `lifecycle.appear` key'lerinin değeri. Layout task'ındaki `lifecycle.disappear` gesture chain değildir; unmount sırasında maintenance task'ının gesture chain'ini izler ([07](07-runtime.md) §3.6, §8.4).

### 2.10 Hole'lar ve maliyet

- Değeri bir hole içeren handler, trigger ya da handle satırı runtime'da bağlanmaz; check onu D6203 olarak raporlar ([08](08-document-editor.md)). Key'ler hole içermez (§3.2).
- Action'ların step maliyeti ve step bütçesi [07](07-runtime.md)'dedir.

## 3. Handler ve trigger satırları

### 3.1 Key biçimleri

Parser bir key'i path ve isteğe bağlı bir argument list'i olarak okur. Checker'ın key'i oturttuğu biçimler (`event-key`, `prefix-key`, `trigger-key`, `handle-key`) ve biçime uymayan key'lerin kodları [01](01-syntax.md) §6.12'dedir. Bu bölüm her biçimin neyi seçtiğini tanımlar.

| Biçim | Ne zaman çalışır | Örnek |
|---|---|---|
| event key | Ontology event'i thing'de ya da bubble ederken (§4.4) | `interaction.pointer.click`, `interaction.keyboard.key("Enter")` |
| `events.on.N` | `N` custom event'i thing'de ya da bubble ederken | `events.on.press` |
| `events.capture.E` | `E` capture phase'inde thing'den geçerken | `events.capture.interaction.pointer.press` |
| `events.listen.T.E` | `E`, `T` adlı thing'de dispatch edilirken (§4.7) | `events.listen.list.interaction.pointer.press` |
| `logic.when(c)`, `logic.when(e, changes)` | Koşul true olduğunda ya da değer değiştiğinde (§3.5) | `logic.when($count > 9)` |
| `network.stream($h)`, `network.response($h)` | `$h`'nin handle'ı chunk ya da son verdiğinde (§3.6) | `network.response($saving)` |

1. **`EVENT-PATH`** `handler` sınıfında ve `key` kolonu boş bir path'tir, yani bir ontology event'idir ([schema/00](schema/00-model.md)). Ontology event'leri: 07 ve 08'in event'leri, `input.commit` (§9.3), `content.text.link`, `navigation.back`, `accessibility.actions.*`, `lifecycle.*`, `structure.package.invoked` ve `structure.package.requested`. `network.stream` ve `network.response` sadece handle key'i olarak yazılır.
2. **Custom mu ontology mi.** Bir prefix'ten sonra tek bir NAME custom event'tir (§4.8); bir path ontology event'idir. Custom event'ler tek addır, ontology event'leri path'tir; ikisi hiç çakışmaz.
3. **`events.listen.T.…`.** Prefix'ten sonraki ilk segment dinlenen thing'in adıdır ve satırın site'ından `@T` gibi çözülür ([05](05-expressions-types-functions.md)). Geri kalanı event'tir.
4. **Handle event'leri** sadece `handle-key` olarak yazılır. `events.listen.x.network.stream(…)` ve `events.capture.network.response(…)` D2104'tür.
5. Bubble etmeyen bir `E` için `events.capture.E` D3703'tür.
6. Capture phase'inde listener yoktur. X'in bir event'ini capture phase'inde yakalamak için, X'in event path'i üzerindeki ve değerin ihtiyaç duyduğu adları gören bir atada `events.capture.E: if event.target == @x then …` yazılır.

### 3.2 Filtre argument'ları

1. Bir event'in filtre imzası row'unun `arguments` kolonundadır ([schema/00](schema/00-model.md)). Örnekler: `interaction.keyboard.key(name: text? = none, phase: press | release = press)`, `interaction.pointer.press(button: desen::PointerButton? = primary)`.
2. Filtre argument'ları bildirilen type'ın literal sabitleridir: text, symbol, number ya da `none`, yani [01](01-syntax.md) §6.10'daki `constant` biçimi. Sabit argument'lı saf bir function çağrısı sabit bir ifade olsa da ([05](05-expressions-types-functions.md) §5.9) filtre argument'ı değildir, çünkü key'in kimliği canonical metnidir (§3.3). Başka bir ifade, bildirilenden fazla argument ve argument almayan bir key'e verilen argument D2701'dir. Biçimi bozuk bir literal (bir key adı, bir chord) D2108'dir.
3. Yazılmayan argument default'unu alır. Bir phase argument'ının default'u listelenen ilk phase'dir.
4. Bir key bir event'le, default'lar doldurulduktan sonra her filtresi event'in karşılık gelen değerine eşitse eşleşir. İsteğe bağlı bir filtrede `none` her değerle eşleşir.
5. `logic.when` herhangi bir koşul ifadesi ve isteğe bağlı olarak ikinci argument olarak çıplak `changes` alır; başka bir ikinci argument D2701'dir. `network.*` tam olarak bir VAR alır (D3602, D3704).
6. Key'ler hole içermez ([01](01-syntax.md) §7.13). Editor'ün `set` komutu satırı key'i argument'larıyla tam seçilmiş olarak yaratır ([08](08-document-editor.md)).
7. Default'una eşit olan sondaki bir argument D3706'dır (uyarı); fix-it onu siler. Sadece sondaki argument'lar silinir: `interaction.keyboard.key(none, release)` olduğu gibi kalır.

### 3.3 Key kimliği ve tekrarlar

1. Bir thing içinde bir key'in kimliği canonical key text'idir ([01](01-syntax.md), [08](08-document-editor.md)). Farklı argument'lar farklı key'lerdir: `interaction.keyboard.key("Enter")` ile `interaction.keyboard.key("Space", release)` iki key'dir.
2. **Sözdizimsel tekrar.** Bir thing gövdesinde aynı canonical key text'i iki kez D0106'dır. Action değerlerini tek bir list'te birleştiren fix-it [01](01-syntax.md) §7.13'tedir. Birleşen değerler tek bir savepoint olarak çalışır.
3. **Anlamsal tekrar.** Bir layer'da, default'lar doldurulduktan sonra aynı event'i aynı filtrelerle seçen iki farklı key D3707'dir. Örnekler: `interaction.keyboard.key("Enter")` ile `interaction.keyboard.key("Enter", press)`; `interaction.keyboard.key` ile `interaction.keyboard.key(none)`.
4. **Tek layer.** Teklik bir layer içindedir. Template root ile bir instance'ı aynı key'i tutabilir; ikisi de çalışır, önce template'inki ([03](03-things.md)).
5. Tek bir input'la birden çok key eşleşebilir. Örneğin `interaction.keyboard.key("Enter")`, `interaction.keyboard.key` ve `interaction.keyboard.shortcut("mod+Enter")` aynı dispatch'te çalışabilir.

### 3.4 Değer ve yer

1. Bir handler key'inin değeri bir action ya da bir action list'idir (§2.1). Action olmayan bir değer D2707'dir.
2. Yapacak işi olmayan bir handler'ın satırı yoktur. `none` bir satırın tüm değeri olarak D2112'dir; bir handler değerinin içinde D2707'dir.
3. Handler key'leri her thing'de yazılabilir: screen root, template root, instance, iç thing'ler. Bir instance satırı adlarını host scope'unda çözer ([03](03-things.md)).
4. Handler key'leri önceliğe girmez; layer'lar birleşir ([03](03-things.md)). Canonical sıraları [08](08-document-editor.md)'dedir.

### 3.5 `logic.when`

1. `logic.when(c): v` koşulun yükselen kenarında çalışır: `c` true olduğunda, mount'ta zaten true ise de. `c` bir test konumudur ([05](05-expressions-types-functions.md) §8.4): `boolean`, boolean'a cast edilen `any` ya da presence test (D2303).
2. `logic.when(e, changes): v`, `e`'nin her commit edilmiş değişikliğinden sonra, map/record entry sırasını da koruyan runtime karşılaştırmasıyla ([07](07-runtime.md) §5.3 madde 4) çalışır. `event`, `{ value: T, previous: T }`'dir. Mount'ta çalışmaz.
3. Key'deki koşul thing'in site'ında değerlendirilir ve reaktif bir konumdur: `uid()` ve adımsız `now()` D2508'dir. Koşul `event` okuyamaz (D2309). `changes`'siz bir key'in değeri de `event` okuyamaz.
4. Değerdeki guard, yani baştaki `if`, watcher'ın kendi transaction'ında çalışır; `changes` için `event` bağlıdır.
5. Değerde `stop` ve `prevent` D3701 ve D3702'dir.
6. Baseline, bekleyen watcher'lar, check point'ler, turlar, sıra ve task başına watcher limiti [07](07-runtime.md)'dedir.

### 3.6 Handle subscription'ları

1. `network.stream($h): v` her chunk için bir kez, `network.response($h): v` handle terminal olduğunda bir kez çalışır.
2. `$h`, handle type'ında (`handle<…>` ya da `handle<…>?`) görünen bir state, derived state, parameter ya da `each` alias'ını adlandıran bir VAR'dır (D3602). `network.stream` bir `handle<stream<T>>` ister (D3704).
3. **Subscription cell'i izler.** H handle'ı için teslimat, `$h`'si o anda kendi scope'unda H'ye değerlendirilen her mount'lu S thing'inde çalışır. `none` olan `$h` hiçbir şeye abone değildir. Cell'in artık tutmadığı bir handle'ın event'leri teslim edilmez.
4. **Teslimat.**
   - Chunk: core önce `.last := chunk` yapar ve status'ü `streaming` yapar, sonra `network.stream`'i chunk ile teslim eder. Chunk'lar hiç birleştirilmez.
   - Son ya da hata: alanlar yazılır, sonra `network.response` `{ status: success | error | cancelled, result: T?, error: desen::Error? }` ile teslim edilir. Stream handle'larında `result` `none`'dır.
   - Terminal bir handle için gelen chunk ya da response düşürülür.
   - Bir task `$h`'yi bir teslimattan önce değiştirdiyse, `$h` handle'ın alanları güncellendikten sonra değerlendirilir.
5. **Sıra.** Bir teslimatın bütün değerleri tek bir transaction'da, S'nin tree pre-order'ında çalışır; bir S'de önce template layer, sonra instance layer, her biri canonical key sırasıyla. Her değer bir savepoint'tir. Emit kuyruğu sonuncudan sonra boşaltılır.
6. Handle event'leri bubble etmez. Değerlerindeki `stop` ve `prevent` D3701 ve D3702'dir.
7. Subscription, S mount'lu olduğu sürece yaşar; unmount onu ayırır.
8. Teslimat task'larının zamanlaması [07](07-runtime.md)'dedir.

## 4. Event'ler ve dispatch

### 4.1 Event sınıfları

Her ontology event'in bubble edip etmediği, `prevent`'in iptal ettiği built-in'ler ve activation sınıfı bu tablodadır. `data.schema` row'larının `bubbles`, `builtins` ve `activation` kolonları bu tabloya uyar ([schema/00](schema/00-model.md)).

| Event | Bubble | `prevent`'in iptal ettiği built-in'ler | Activation |
|---|---|---|---|
| `interaction.pointer.press` | evet | focus, item seçimi, caret yerleştirme ve text seçiminin başlangıcı, gesture claim'lerinin kurulması, back button'ın `navigation.back` follow-up'ı; ayrıca press sequence'inin release ve click zamanındaki built-in'leri (§5.5) | evet |
| `interaction.pointer.release` | evet | — | press'i activation ise evet |
| `interaction.pointer.click` | evet | link aktivasyonu (`content.text.link`), multiple modda ertelenmiş seçim | evet |
| `interaction.pointer.double-click` | evet | — | evet |
| `interaction.pointer.move` | evet | — | hayır |
| `interaction.pointer.wheel` | evet | scroll, zoom | hayır |
| `interaction.pointer.context` | evet | text input'ta ve seçilebilir text'te platformun native edit menüsü ya da selection callout'u (§5.9) | evet |
| `interaction.pointer.hover` | hayır | — | hayır |
| `interaction.gesture.tap` | evet | focus, item seçimi, caret yerleştirme; odaktaki text input'un seçili aralığında aralığı koruyan bir `context` follow-up'ı (§5.8) | evet |
| `interaction.gesture.long-press` | evet | `context` follow-up'ı; text input'ta ve seçilebilir text'te onunla gelen edit menüsü (§5.9) | evet |
| `interaction.gesture.swipe` | evet | — | hayır |
| `interaction.gesture.pinch` | evet | zoom | hayır |
| `interaction.gesture.rotate` | evet | `manipulation.rotatable`'ı sürmek | hayır |
| `interaction.keyboard.key`, press (aynı dispatch'teki `shortcut` key'leriyle) | evet | §6.6'daki built-in zinciri | evet; Escape ve modifier tuşları hariç |
| `interaction.keyboard.key`, release | evet | Space aktivasyonu (§6.7) | press'i activation ise evet |
| `interaction.keyboard.composition` | evet | — (composition iptal edilemez) | task'ınkini devralır: `compose-end`'den gelen `end`'de evet, `compose` ve `compose-cancel`'dan gelenlerde hayır (§4.9) |
| `input.commit` | evet | — | task'ınkini devralır |
| `content.text.link` | evet | URL'yi açmak | evet |
| `manipulation.droppable.drop` | evet | — | evet |
| `manipulation.clipboard.copy`, `.cut`, `.paste` | evet | metni kopyalamak, kesmek, eklemek | evet |
| `manipulation.movable.*`, `.resizable.*`, `.rotatable.*`, `.draggable.start`, `.draggable.end` | hayır; target manipüle edilen thing'dir | — | hayır |
| `manipulation.reorderable.reorder` | evet; target alan container'dır | — | evet |
| `navigation.back` | evet | adres taşımayan istekte top overlay'i kapatmak, yoksa top destination'ı pop etmek, yoksa isteği platforma bırakmak; hedef adres taşıyan tarayıcı Back'inde [schema/04](schema/04-state-logic-data.md) B3 | hayır |
| `accessibility.actions.activate`, `.increment`, `.decrement` | hayır | §8'deki default'lar | evet |
| `accessibility.actions.dismiss` | hayır | Escape sentezi | hayır |
| `accessibility.actions.invoke` | hayır | — | evet |
| `accessibility.actions.focus`, `.scroll-forward`, `.scroll-backward`, `.scroll-into-view` | hayır | §8'deki default'lar | hayır |
| `lifecycle.*` | hayır | — | task'ınkini devralır (§4.9) |
| `network.response`, `network.stream` | hayır; subscription'lara teslim edilir (§3.6) | — | hayır |
| `structure.package.invoked` | evet | — | hayır |
| `structure.package.requested` | evet | — | task'ınkini devralır |
| custom event'ler | evet | — | task'ınkini devralır |

- "Task'ınkini devralır": event, dispatch edildiği task'ın gesture chain'ine aittir.
- Built-in'i olmayan bir event'te `prevent` D3702'dir.

### 4.2 `event` payload'ı ve space'ler

1. Bir handler değerindeki `event`'in type'ı key'in event'inin payload'ıdır; custom event için bildirilen record'dur ([05](05-expressions-types-functions.md)). Payload'ı olmayan bir event için `event` okumak D2309'dur. Payload'ın record type'ı, alanların type'larıyla, row'un `payload` etiketindedir ([schema/00](schema/00-model.md) §2).
2. **Space'ler.** `position(space)`, `delta(space)` ve `offset(space)` gibi payload alanları bir `desen::SpaceRef` ile çağrılır:
   - `local`: handler'ı çalışan thing'in local space'i. Bir listener'da bu, dinleyen thing'dir. Local space, thing'in transform'larından sonraki border box'ıdır; orijini sol üsttür;
   - `world`: handler'ı çalışan thing'in ancestor-or-self'i olan en yakın scroller'ın content space'i; o scroller'ın offset ve zoom'undan bağımsızdır. Zoom yapan bir scroller kendi world'üdür. Scroller yoksa `world` viewport'tur;
   - `viewport`: logical window px;
   - `screen`: device px;
   - bir thing değeri `T`: `T`'nin local space'i, handler thing'iyle ilişkisi ne olursa olsun. `event.position(@track)` ve `event.delta(@{$id}.parent ?? @world)` geçerlidir.
3. Thing argument'ı `thing?` olabilir: `event.position(@{$id})` geçerlidir ([05](05-expressions-types-functions.md) §8.3 madde 5). `none`, unmount olmuş ya da hiç layout edilmemiş (ve cull edilmiş bir virtual item olmayan) bir thing argument'ı runtime hatasıdır (R7011).
4. **Konum her zaman vardır.** Payload alanı olarak okunan `position(space)` ve `delta(space)` `desen::Point` döndürür, optional değildir: bu alanları taşıyan her event'in bir konumu vardır, keyboard'dan ve assistive action'lardan sentezlenenler dahil (§5.9, [schema/03](schema/03-interaction-input.md) P1). Bu yüzden okunmaları `??` ya da presence test istemez; çözülemeyen bir space madde 3'teki gibi runtime hatasıdır. `interaction.pointer.position` readout'u ise `desen::Point?` kalır ve pointer yokken `none` okur (§4.13).
5. `delta(S)`, `convert(p1, viewport, S) − convert(p0, viewport, S)`'dir; iki nokta da dispatch anındaki transform zinciriyle çevrilir. Delta'lar vektör olarak, transform zincirinin sadece doğrusal kısmıyla çevrilir. Böylece gesture sırasında hareket eden bir thing kendi hareketini delta'ya geri beslemez.
6. Hit-testing ve payload konumları son üretilen frame'in boyanmış geometrisini kullanır; motion dahil. Readout'lar oturmuş geometriyi okur ([schema/01](schema/01-geometry-layout.md)).
7. Deferred body'ler `event`'i değerle yakalar (§2.8).

### 4.3 Event path

1. Bir X target'ının event path'i, X ve X'in layer'ının root'una kadar mantıksal atalarıdır.
2. `fixed` thing'ler mantıksal parent'larını korur. Template root'lar, fill thing'ler ve dosya sınırları path üzerinde sıradan thing'lerdir.
3. Path bir `structure.package` sınırını geçmez. Embedded package'lara input iletimi [08](08-document-editor.md)'dedir.

### 4.4 Dispatch sırası

**Bubble eden bir E event'i, X target'ında:**
1. **Capture phase.** Path üzerindeki her thing için, layer root'tan X'e kadar (X dahil): eşleşen `events.capture.*` key'leri.
2. **Bubble phase.** X'ten layer root'a kadar her thing için:
   1. eşleşen event key'leri ve `events.on.N` key'leri;
   2. sonra listener'lar: bu thing'i dinleyen `events.listen.T.E` key'leri (§4.7).
3. **Built-in davranışlar** (§4.5), `prevent` çalışmadıysa.
4. **Emit edilen event'ler** (§4.8).

**Bubble etmeyen bir event** sadece adım 2'yi X'te çalıştırır (key'ler, sonra listener'lar), ardından adım 3 ve 4 gelir.

**Bir thing'deki sıra.** Bir thing'de eşleşen key'ler önce template layer'ında, sonra instance layer'ında çalışır; her layer içinde canonical key sırasıyla ([03](03-things.md), [08](08-document-editor.md)). Listener'lar thing'in kendi key'lerinden sonra, dinleyen thing'lerin tree pre-order'ında çalışır; dinleyen bir thing'de önce template layer, sonra key sırası.

**Eşleşme.**
- Capture phase'inde: E'yi seçen `events.capture.E′` key'leri. `E′` filtreleri eşleşen bir path ya da E'nin declaration'ına çözülen bir custom ad olabilir.
- Bubble phase'inde ve bubble etmeyen bir event'in target adımında: E'yi seçen ontology event key'i, ya da N'si E'nin declaration'ına çözülen `events.on.N` (§4.8).

**Savepoint.** Eşleşen her key'in değeri bir savepoint olarak çalışır ([07](07-runtime.md)). Bir runtime hatası o değerin write'larını, effect'lerini, emit'lerini ve flag'lerini geri alır; neden raporlanır ve dispatch sürer.

**Guard'lar.** Guard, değerin başındaki `if`'tir. Koşulu değer çalıştığında, önce çalışan değerlerin write'larından sonra değerlendirilir. False guard hiçbir şey yapmaz. Başarısız olan guard, hiçbir şey yazmamış savepoint'ini geri alır ve başarısızlık raporlanır.

**Taze değerler.** Değerler her zaman taze değerleri okur ([07](07-runtime.md)).

### 4.5 Built-in davranışlar

1. Built-in'ler, event'in propagation'ından sonra (§4.4, adım 3), aynı transaction'da ve kuyruktaki emit edilmiş event'lerden önce çalışır. Bind leaf'lere ve readout'lara yazdıkları o anda olur.
2. `prevent`, o event'in bütün built-in'lerini iptal eder.
3. **Built-in write'ları kesindir.** Hiçbir savepoint'e ait değildir; bir değerin geri alınması onları geri almaz.
4. **Seçim zamanı.** Unmount sadece commit'ten sonraki maintenance'ta olur. Bu yüzden bir list'i press'te ya da click'te kapatan bir handler, aynı event'in built-in seçimini durduramaz.
5. Her event'in built-in'leri §4.1'dedir; keyboard zinciri §6.6'dadır. Built-in'lerin ayrıntısı ilgili capability'nin row'undadır ([schema/03](schema/03-interaction-input.md), [schema/02](schema/02-appearance-content.md)).

### 4.6 `stop` ve `prevent`

1. **`stop`** (`events.propagate`), o anki thing'in o anki phase'deki bütün eşleşen key'leri ve listener'ları çalıştıktan sonra etkili olur:
   - capture phase'inde: capture'ın geri kalanı, target ve bütün bubble phase'i atlanır;
   - bubble phase'inde: kalan atalar atlanır;
   - built-in'ler `prevent` edilmedikçe yine çalışır.

   Bu yüzden bir layer'daki `stop`, aynı thing'in diğer layer'ındaki key'leri durdurmaz.
2. **`prevent`** (`events.prevent`) o event'in bütün built-in'lerini iptal eder. Propagation sürer.
3. İkisi de dispatch edilen event'in flag'idir. Geri alınan bir savepoint flag'lerini de kaybeder.
4. **Nerede yazılabilirler.**
   - `stop`, bubble eden bir event'in handler key'inin değerinde yazılır: event key'i, `events.on`, `events.capture` ya da `events.listen`. Deferred body'ler hariç her derinlikte olabilir. Aksi halde D3701'dir.
   - `prevent`, built-in'i olan bir event'in handler key'inin değerinde, aynı derinlik kuralıyla yazılır. Aksi halde D3702'dir.
   - İkisi de `logic.when`, `lifecycle.*` ve handle key'lerinin değerlerinde hiç yazılmaz.

### 4.7 Listener'lar

1. L thing'indeki `events.listen.T.E`, E, T'de dispatch edildiğinde çalışır: T target olduğunda ya da E bubble phase'inde T'den geçerken. Bubble etmeyen bir event için T target olduğunda çalışır. T'nin o phase'deki kendi key'lerinden hemen sonra çalışır.
2. T, L'deki satırın site'ından statik olarak çözülür ([05](05-expressions-types-functions.md)). Listener key'leri copy key'i almaz; bu yüzden dışarıdan tekrarlanan bir thing'in içine listener D1003'tür. Tekrarlanan bir thing'in içindeki bir listener, kendi copy bağlamındaki T'yi dinler.
3. Listener'daki `stop`, propagation'ı T'den sonra bitirir.
4. Listener L ve T mount'lu olduğu sürece bağlıdır; L unmount olunca ayrılır.
   - L, kendi mount'u başladığı andan dinler ([07](07-runtime.md) §8.3). Bu yüzden onunla birlikte mount edilen descendant'larının `lifecycle.create` ve `lifecycle.mount`'unu duyar.
   - L'nin listener'ları kendi unmount'unun adım 3'ünde ayrılır ([07](07-runtime.md) §8.4). Bu yüzden T ile birlikte kaldırılan bir ancestor T'nin `lifecycle.destroy`'unu duyar; bir thing kendi `lifecycle.destroy`'unu hiçbir zaman duymaz.
5. Payload'daki `local` space L'dir (§4.2). `events.listen.T.N`'deki custom ad N, T'de çözülür (§4.8).
6. Lifecycle event'leri de dinlenir: `events.listen.T.lifecycle.mount`, T'nin kendi `lifecycle.mount` key'lerinden hemen sonra çalışır.

### 4.8 Custom event'ler

**Declaration**
1. Custom event'ler `events.custom` ile bildirilir; entry biçimi [04](04-state-data-contract.md)'tedir. Payload type'ı bir record'dur (D3601). Instance'ta `events.custom` yazılmaz (D3008).
2. Bir declaration dosyası, thing'inin identity'si ve adıyla tanımlanır. Bir template'in bütün instance'ları o template'in declaration'larını paylaşır. Template root'un `events.custom`'ı template'in interface'idir ([03](03-things.md)).
3. `else` adlı custom event D1005'tir.

**Çözümleme.** Satırın site'ı F dosyasındaki bir thing olsun. `events.on.N`, `events.capture.N` ve `emit N` için T satırın thing'idir; `events.listen.X.N` için T, X'tir. N şöyle çözülür:
1. **T'nin kendisi:** T'nin `events.custom`'ı; T bir instance ise template root'unun `events.custom`'ı.
2. **Atalar:** aksi halde T'nin F'deki N'yi bildiren en yakın lexical atası.
3. **Descendant'lar** (sadece handler key'leri için, `emit` için değil): aksi halde T'nin F'deki lexical descendant'ları arasındaki N declaration'ları: kendi `events.custom`'ları ve descendant instance'ların interface'leri; başka template'lerin içi hiçbir zaman. Tam olarak bir farklı declaration çözülmelidir; birden çoğu D1602'dir.
4. **Çözülmezse:** handler key'i D1601, `emit` D1603'tür.

**Eşleşme.** N için bir key, emit edilen bir event'le sadece N o key'de aynı declaration'a çözülüyorsa eşleşir. Aynı adlı ama farklı declaration'lı event'ler ayrı kalır.

**`emit N [r]`**
1. `r` değerlendirilir ve bildirilen payload record'una tam uymalıdır: fazla alan D2401, eksik required alan D2407'dir. Payload'ı olmayan bir event'e record vermek D2406'dır.
2. (declaration, payload, emitter = satırın `self`'i, derinlik) o anki transaction'ın event kuyruğuna eklenir. Built-in'lerin kuyruğa eklediği ontology event'leri (`input.commit`, §9.3; clipboard komutları, §6.6 adım 10) aynı kuyruğa (event path'i, payload, target, derinlik) olarak girer: target input ya da komutun hedefi olan thing'dir; derinlik onları ekleyen dispatch'in derinliği + 1'dir, bir dispatch dışında eklenenlerde 1'dir. Edit menüsünden gelen bir `clipboard` input'u ise kuyruğa girmez; kendi dispatch'idir ve derinliği 0'dır ([09](09-engine-publish-security.md) §4.4 madde 6). Bunlar §4.4'ün ontology key eşleşmesiyle ve kendi built-in'leriyle dispatch edilir; EMIT_DEPTH onlara da uygulanır.
3. **Kuyruğun boşaltılması**, ilk giren ilk çıkar:
   - bir input dispatch'inde, bütün phase'lerinden ve built-in'lerinden sonra;
   - bir watcher değerinden, bir deferred body'den ve bir handle teslimatının bütün değerlerinden sonra;
   - maintenance'ta, lifecycle key'lerinin çalıştığı geçişin sonunda;
   - layout task'ında, lifecycle dispatch'lerinden sonra.
4. Kuyruktaki her event, target'ı emitter (ontology event'lerinde madde 2'deki target) olan bubble eden bir event olarak dispatch edilir. Bu sırada emit edilen event'ler aynı kuyruğun sonuna eklenir.
5. **Derinlik.** Bir dispatch başlatan event'in derinliği 0'dır; dispatch olmayan bir değerden (watcher, deferred body, handle teslimatı, maintenance'taki lifecycle) yapılan emit 1 derinlik yaratır. d derinliğindeki bir event dispatch edilirken emit edilen event d + 1'dir. EMIT_DEPTH'i aşacak bir `emit` düşürülür, R7203 raporlanır ve değer sürer.
6. **Destroy'dan emit.** Emitter unmount oluyorsa (`lifecycle.destroy`), event path'i mount'lu kalan atalarıdır.
7. Custom event'lerin built-in'i yoktur (`prevent` D3702); bubble ederler, `stop` yazılabilir.

**Gelenek.** Template'ler host'un karar vereceği niyetleri custom event'lerle bildirir; `bind`'ı sadece kendi gösterip düzenlediği state için kullanır ([03](03-things.md)).

### 4.9 Activation ve gesture chain

1. **Activation input'ları:**
   - her mouse ve pen button'ının press'i ve release'i. Touch'ta sadece temasın sonu (release) sayılır, başlangıcı hiçbir zaman; bu yüzden bir scroll activation vermez;
   - `click`, `double-click`, `tap`, `long-press`, `context`;
   - Escape ve modifier tuşları (`Shift`, `Ctrl`, `Alt`, `Cmd`) dışındaki bir key press'i;
   - press'i activation olan bir key'in ya da button'ın release'i;
   - `drop` ve clipboard komutları;
   - shell'in `insert`, `delete`, `compose-end`, `replace` ve `select` text event'leri ([09](09-engine-publish-security.md) §6.2). `compose` ve `compose-cancel` activation input'u değildir;
   - assistive `activate`, `increment`, `decrement` ve `invoke` (§8).
2. **Gesture chain**, bir activation task'ının ve onun follow-up task'larının bütün transaction'larıdır: dispatch, emit edilen event'ler, lifecycle key'leriyle maintenance ve watcher'lar. Zaman penceresi yoktur.
3. **Hiçbir zaman chain değildir:** move, wheel, hover, swipe, pinch, rotate, shell'in `compose` ve `compose-cancel` text event'lerinden gelen composition ve input olmayan her task (response, chunk, timer, data yüklemesi, environment, layout task, frame sync).
4. Lifecycle key'leri çalıştıkları task'ın chain'ine aittir: bir input task'ının tetiklediği mount'lar chain'dedir; layout ve environment task'larının chain'i yoktur.
5. Gesture-gated effect'ler §2.9'dadır.
6. **Follow-up dispatch'ler.** Bir input'un ilk dispatch'inden sonra core şu event'leri, sırasıyla, birer follow-up task olarak dispatch eder ([07](07-runtime.md) §3.3). Her biri, varsa, onu oluşturan task'ın gesture chain'ine aittir.

   | Tetikleyen | Follow-up'lar | Kural |
   |---|---|---|
   | touch'ta claim ve long-press olmadan biten bir temas | `release`, `tap`, `click` | §5.8 |
   | iptal edilmemiş ve claim'siz bir mouse ya da pen primary `release`'i | `click` | §5.7 |
   | `count`'u 2 olan `click` | `double-click` | §5.7 |
   | secondary `press` | `context` | §5.1 |
   | `prevent` edilmemiş `long-press` | `context` | §5.8 |
   | odaktaki text input'un seçili aralığına düşen, `prevent` edilmemiş tek touch `tap`'i | `context` | §5.8 |
   | `prevent` edilmemiş back button `press`'i | `navigation.back` | §5.1 |
   | activation tuşu olarak Enter press'i | `type: keyboard` ile `click` | §6.7 |
   | activation tuşu olarak Space release'i | `type: keyboard` ile `click` | §6.7 |
   | Menu ya da shift+F10 press'i | `context` | §5.9 |
   | top layer bir overlay iken Escape press'i | `navigation.back` | §9.4 |

### 4.10 Lifecycle event'leri

| Event | Ne zaman | Sıra |
|---|---|---|
| `lifecycle.create` | Mount'ta, thing'in parameter'ları, source'ları, state'leri ve property'leri var olduktan sonra, child'larından önce ([07](07-runtime.md)) | parent'lar child'lardan önce |
| `lifecycle.mount` | Mount'ta, bütün subtree yaratıldıktan sonra | child'lar parent'lardan önce |
| `lifecycle.destroy` | Unmount'ta, timer'lar durduktan, source'lar iptal edildikten ve subscription'lar ayrıldıktan sonra ([07](07-runtime.md)) | child'lar parent'lardan önce |
| `lifecycle.update` | Layout task'ında, thing'in border-box boyutunu ya da parent'ının space'indeki konumunu değiştiren bir pass'ten sonra. İlk layout'ta çalışmaz; frame başına en çok bir kez. | tree pre-order |
| `lifecycle.layout` | Layout işi denetlendiğinde bütün pass'ler, sync ve layout feedback yakınsadıktan sonra, layout task'ında. İlk layout dahil; geometri değişmese de çalışır. Frame başına bir kez; taşma yakınsamayı erteler ([07](07-runtime.md) §7.1). | mount'lu ağaçta tree pre-order |
| `lifecycle.disappear`, `lifecycle.appear` | Layout task'ında, ekranda olma durumunu değiştiren bir pass'ten sonra. Ekranda olmak: mount'lu, etkin olarak görünür, örtülmüş bir destination'da değil ve kırpılmış bounds'u pencereyle pozitif alanda kesişiyor. Ekrandayken unmount olan thing `destroy`'dan hemen önce `disappear` alır. Cull edilen bir virtual item `appear` almaz; göründükten sonra cull edilirse `disappear` alır. | önce bütün `disappear`'lar, sonra bütün `appear`'lar, her biri tree pre-order |
| `lifecycle.suspend(phase)` | App arka plana geçtiğinde ya da döndüğünde, environment task'ında. Filtre `start \| end`, default `start`. | tree pre-order'da yayın |

1. Lifecycle event'leri bubble etmez ve capture phase'leri yoktur: `events.capture.lifecycle.…` D3703'tür.
2. Değerlerindeki `stop` ve `prevent` D3701 ve D3702'dir. Payload'ları yoktur (D2309).
3. Listener'lar T'nin lifecycle event'ini T'nin kendi key'lerinden hemen sonra alır (§4.7).
4. `destroy` değerindeki, bu maintenance'ta unmount olan thing'lerin state'lerine write'lar düşer; diğer write'lar ve effect'ler uygulanır ([07](07-runtime.md)).
5. Exit motion'ı olan bir thing, unmount commit'inde `disappear` ve `destroy`'u alır; sonra motion'ı hiçbir şey çalıştırmayan bir kopya olarak oynar ([schema/05](schema/05-motion-responsive-system-structure.md)).

### 4.11 Disabled ve görünmez thing'ler

1. **Tanım.** Etkin `existence.enabled`'ı false olan thing disabled'dır.
2. **Hit-testing.** Disabled thing diğerleri gibi hit-test edilir; arkasındakini örter ve hit target olduğunda kendi çözülmüş cursor'ı gösterilir ([schema/03](schema/03-interaction-input.md)).
3. **Readout'lar.** Disabled bir thing'de `hovered`, `pressed`, `captured`, `focused`, `focus-within`, `dragging` ve `drag-over` false okunur. `manipulation.selected` seçimi yansıtmaya devam eder.
4. **Activation event'leri düşer.** Hit target'ı disabled olan `press`, `release`, `click`, `double-click`, `context`, `tap`, `long-press`, `drop` ve `reorder` düşürülür: hiçbir yerde hiçbir key çalışmaz, hiçbir built-in çalışmaz. Tek istisna: enabled atalar sequence'i bir scroll pan için claim edebilir (touch sürüklemesi ya da `scroll.pan.drag`). Düşürülen bir press düşürülen bir sequence başlatır: move'ları ve release'i de düşer; hover güncellenmeye devam eder.
5. **Pasif event'ler ataya gider.** Hit target'ı disabled olan `move`, `wheel`, `swipe`, `pinch` ve `rotate`, target'ı en yakın enabled ata olarak dispatch edilir; built-in'leri uygulanır. Disabled bir satırın üstündeki wheel list'ini yine kaydırır.
6. **Yapamadıkları.** Disabled thing hiçbir zaman focusable, selectable, draggable, movable, resizable, rotatable, reorderable, editable ya da drop target değildir. Disabled olunca focus'u kaybeder (§7.5).
7. **Hangi key'leri çalışır.** Lifecycle, handle ve `logic.when` key'leri çalışır. Input event'lerinin ve custom event'lerin key'leri hiç çalışmaz; tek istisna, disabled olduğu için oturumu biten input'un `input.commit`'idir (§9.3). Input event'leri, `lifecycle.*`, `network.*`, `structure.package.invoked` ve `structure.package.requested` dışındaki bütün ontology event'leridir. Disabled bir thing'den bubble ederek geçen bir event onun key'lerini atlar ve sürer.
8. Capture target'ın disabled olması press'i iptal eder (§5.5).
9. **Görünmez thing'ler** hit-test edilmez ve focusable değildir. Onlara ulaşan event'lerin key'leri yine çalışır; bunlar sadece emit edilen event'ler, handle event'leri, lifecycle event'leri, watcher'lar ve input görünmez olduğu için biten bir oturumun `input.commit`'idir (§9.3 madde 5).

### 4.12 Layer'lar ve hit-testing

Layer stack, top layer, örtülmüş (covered) destination'lar, layer'ların paint sırası ve sadece top layer'ın input alması [07](07-runtime.md) §10.1–§10.2'dedir. Bir layer içindeki paint sırası ve `fixed` thing'lerin overlay stack'i [schema/01](schema/01-geometry-layout.md) G2 ve G4'tedir.

**Hit-testing**
1. Sadece top layer test edilir; p noktası viewport space'indedir.
2. I3'ün iki touch seçim tutamacı kendi sahne layer'ındaki normal içeriğin üstündeki ortak etkileşim katmanında, gerçek owner/ancestor clip'leri korunarak önce test edilir. Normal adaylar ters paint sırasıyla test edilir: önce overlay stack'in en üst girişinden başlayarak, sonra ana ağaç. Ana ağaçta bir thing'in child'ları, ters paint sırasıyla, thing'in kendisinden önce gelir. Bir thing'in adımında resize ve rotate zone'ları child'larından önce gelir ([schema/03](schema/03-interaction-input.md)). Bir scroller'ın scrollbar'ları child'larının üstünde, hit şeritleri içinde test edilir. Hiçbir yardımcı üst sahne layer'ının input önceliğini aşmaz.
3. T şu durumda hit olur:
   - mount'lu, exit etmiyor, etkin olarak görünür, son üretilen frame'de boyanmış ve cull edilmemiş bir virtual item değil;
   - p, T'nin transform'larından sonraki border box'ının içinde; `appearance.border.radius`'un kestiği köşeler hariç;
   - p, kırpan her atanın (`appearance.clipping` ve scroller'lar) clip'inin içinde. `fixed` bir thing mantıksal atalarının clip'lerini yok sayar;
   - T'nin olağan border box'ı için `interaction.pointer.passthrough` false. Passthrough miras alınmaz; T'nin descendant'ları ve açık resize/rotate zone'ları yine test edilir. Zone hit'i için border box içinde olma şartı yerine zone alanı kullanılır; diğer görünürlük ve clipping şartları korunur ([schema/03](schema/03-interaction-input.md) M1).
4. Normal Thing isabetinde fill, opacity, content, `content.canvas` şekilleri ve vector'ler hiç rol oynamaz; kutu sayılır. `existence.opacity: 0` ve saydam fill'ler hit olur. Normal Thing kutusunun büyütülmüş touch alanı yoktur. I3'ün seçim tutamaçları ve normal isabet aynı input'u verince kurulabilen dikey caret sürükleme adayı kendi açık TOUCH_SELECTION_TARGET kuralını kullanır.
5. İlk hit olan thing **hit target**'tır.
6. **Hiçbir şey hit olmazsa:** bir overlay layer'ında o layer'ın root'u hit olur, alttaki layer'lar hiçbir şey almaz; destination layer'ında pointer input'u düşer ve hiçbir thing hovered olmaz.
7. Hit olan bir `structure.package` kutusu input'u kendi sub-engine'ine iletir ([08](08-document-editor.md)). Bir `content.embedded` alanı shell'e aittir.

### 4.13 Hover

1. `hovered`, hit target'ta ve package içindeki bütün atalarında, sadece mouse ya da havada duran pen için true'dur. Disabled thing'lerde her zaman false'tur. Passthrough bir thing, descendant'larından biri hit olduğunda hovered'dır.
2. Hover her pointer move'unda yeniden hesaplanır. Her layout'tan sonra da, pointer'ın son konumunda, layout task'ında yeniden hesaplanır; çünkü duran bir pointer'ın altında içerik kayabilir ([07](07-runtime.md)).
3. `interaction.pointer.hover` event'leri bubble etmez: `hovered`'ı değişen her thing kendi event'ini alır. Önce `leave`'ler en derinden başlayarak, sonra `enter`'lar en dıştan başlayarak dispatch edilir. Argument'sız `hover`, `enter` demektir.
4. Touch hiçbir zaman hover etmez; havada duran bir pen eder.
5. Pointer pencereden çıkınca her thing'in hover'ı biter ve `interaction.pointer.position` `none` olur. Capture sürerken konumlar gelmeye devam eder (§5.3).

## 5. Pointer input

### 5.1 Primary pointer ve button'lar

1. Primary pointer mouse, pen ya da bir touch sequence'inin ilk temasıdır. Diğer touch temasları sadece `interaction.gesture`'ı besler (§5.8).
2. `interaction.pointer.press` ve `.release` `(button: desen::PointerButton? = primary)` filtresini alır. Argument'sız sadece primary button'la, `none` ile her button'la eşleşir. `click` ve `double-click` sadece primary'dir. `move`, `wheel` ve `hover` button filtresi almaz.
3. Touch temasları ve pen ucu `primary`'dir; pen'in yan button'ı `secondary`'dir.
4. Built-in'ler sadece primary press'lerde çalışır: focus, caret, text seçimi, item seçimi ve gesture claim'leri. Tek istisna: `middle` press bir `middle` scroll pan'ı claim edebilir (§5.6).
5. **Secondary.** Secondary press `press(secondary)` olarak dispatch edilir. Arkasından `interaction.pointer.context` bir follow-up task olarak gelir ve press task'ı oturduktan sonra yeniden hit-test edilir. Böylece bir backdrop'u unmount eden press, `context`'in altındaki thing'e ulaşmasını sağlar. Bu follow-up bir built-in değildir; `prevent` onu durdurmaz. Secondary release `release(secondary)` olarak dispatch edilir ve hiçbir zaman click üretmez.
6. **Back.** `back` press'i, `prevent` edilmedikçe, bir follow-up task olarak `navigation.back` dispatch eder.
7. `middle` ve `forward`'ın built-in'i yoktur.

### 5.2 Dispatch target'ları, `target` ve `over`

| Event | Nereye dispatch edilir |
|---|---|
| `press`, pointer'dan gelen `wheel` ve `context` | event alabilen en derin hit-test edilmiş thing; touch `long-press`'in ve seçili aralığa düşen `tap`'in `context`'i ise o event'in target'ına (§5.9) |
| `move`, `release` | capture sürerken capture target'ı; aksi halde `move` en derin hit thing'e |
| `click`, `double-click` | §5.7 |
| `hover` | `hovered`'ı değişen her thing (§4.13) |
| gesture event'leri | gesture başladığında temasın, iki temasta merkezlerinin altındaki en derin thing |

1. Her pointer payload'ında `target` dispatch'in başladığı thing'dir; `over` event anında pointer'ın altındaki en derin hit-test edilmiş thing ya da `none`'dır.
2. `press`'teki `count`, press'in başlattığı click sayısıdır (§5.7). `release` ve `click`'teki `delta`, press'ten beri olan harekettir. `release`'teki `cancelled` press'in iptal edildiğini (§5.5), `moved` sequence'in SLOP'u geçtiğini söyler.
3. Payload alanlarının tam listesi row'lardadır ([schema/03](schema/03-interaction-input.md)).

### 5.3 Capture

1. Herhangi bir button'ın dispatch edilen press'i ya da başlayan bir touch veya pen teması primary pointer'ı press'in dispatch target'ı C için capture eder.
2. Capture sürerken o pointer'ın her `move`'u, pointer nerede olursa olsun, pencerenin dışında bile, C'ye gider ve C'den bubble eder. Konumlar negatif ya da viewport'tan büyük olabilir.
3. İlki basılıyken basılan ikinci bir button yeni bir capture başlatmaz; onun `press` ve `release`'i de C'ye gider.
4. Capture, onu başlatan button ya da temas bırakıldığında ya da press iptal edildiğinde (§5.5) biter.
5. `interaction.pointer.captured` ve `.pressed` readout'ları capture'ı yansıtır ([schema/03](schema/03-interaction-input.md)). Keyboard ve assistive activation onları hiç set etmez.

### 5.4 Move'lar

1. Birleştirilmiş her move dispatch edilir: havadaki bir move hit target'a, capture edilmiş bir move C'ye. SLOP'tan önce geri tutma yoktur. Move'ların frame başına birleştirilmesi [07](07-runtime.md)'dedir.
2. `delta`, bu pointer'ın dispatch edilen önceki move'undan beri olan harekettir. Bir press'ten sonraki ilk move için press noktasından beri olan harekettir.

### 5.5 Bir press'in iptali

1. **Nedenler.** Capture, fiziksel bir release olmadan şunlarla iptal edilir:
   - shell'in bildirdiği bir pointer-cancel;
   - pencerenin system focus'unu kaybetmesi ya da app'in askıya alınması;
   - bir touch scroll pan claim'i (§5.6);
   - iki temaslı bir gesture başlatan ikinci touch teması (§5.8);
   - capture target'ın unmount olması, gizlenmesi, disabled olması ya da exit'e başlaması.
2. **Sonuç.**
   - `release`, `cancelled: true` ile dispatch edilir. Target capture target'tır; o event alamıyorsa, event alabilen (mount'lu, görünür, enabled ve exit etmeyen) en yakın atasıdır.
   - Arkasından `click` ve `tap` gelmez.
   - Süren gesture'lar `cancelled: true` ile biter. Bir sürükle-bırak `dropped: false` ile biter; bir reorder `reorder` dispatch etmez.
   - `captured` ve `pressed` false olur.
   - Release ve click zamanındaki built-in'ler (ertelenmiş seçim, link aktivasyonu) çalışmaz.
3. **Press'teki `prevent`**, o press sequence'inin release ve click zamanındakiler dahil bütün built-in'lerini iptal eder. Key'ler `release` ve `click`'i yine alır.

### 5.6 SLOP ve claim'ler

1. SLOP, press noktasından olan en büyük uzaklıkla ölçülür. Touch'ta dikey metin caret'i sürükleme adayı olan sequence, yoğunluktan bağımsız SLOP_TEXT_CARET sınırını kullanır; diğer sequence'ler normal SLOP'u kullanır ([07](07-runtime.md) §17).
2. Claim'lere bir kez karar verilir: press ilk kez SLOP'u geçtiğinde. Claim edenler press'in dispatch target'ından yukarı doğru denenir. Disabled thing'ler atlanır; scroll pan'lar hariç. Her thing'de sıra şudur:
   1. o thing'in press anında belirlenmiş resize ya da rotate zone'u; touch'ta I3'e göre kurulmuş dikey caret sürükleme adayı;
   2. `manipulation.movable`. Touch'ta tek eksenli bir movable sadece hareketin baskın ekseni onun eksenine uyuyorsa claim eder; mouse ve pen'de her zaman claim eder;
   3. `manipulation.draggable`. Touch'ta bir kaldırma ister (§5.8);
   4. bir `manipulation.reorderable`'ın child'ı olmak. Touch'ta bir kaldırma ister;
   5. text sürükleyerek seçme: seçilebilir text üzerinde ya da bir text input'ta mouse veya pen press'i ([schema/02](schema/02-appearance-content.md), [schema/03](schema/03-interaction-input.md));
   6. bir scroll pan. Touch'ta bu, hareketin baskın yönü için wheel yönlendirmesiyle seçilen scroller'dır. Mouse ve pen'de `scroll.pan.drag`'i basılan button'ı listeleyen bir scroller'dır: `primary`, `middle`, ya da Space kurulmuşken primary ile `space`.
3. **Anında claim'ler**, SLOP beklemeden, press'in kendisinde olur:
   - innermost `scroll.pan.drag`'i `middle` içeren bir thing üzerinde `middle` press;
   - Space basılıyken, innermost `scroll.pan.drag`'i `space` içeren bir thing üzerinde `primary` press. Space'in basılı olduğu `interaction.keyboard.held`'dan okunur; herhangi bir `prevent` ne yapmış olursa olsun.
   - touch'ta I3'ün iki aralık seçimi tutamacından birini tutan primary press. Tek dikey caret bu kurala girmez; yalnız SLOP_TEXT_CARET aşılınca claim edilir.

   Anında claim edilen bir press dispatch edilmez, built-in çalıştırmaz ve bütün sequence'i için pointer event'i dispatch etmez.
4. **Claim'den sonra** click, tap, long-press ve pointer seçimi gelmez. Capture target `move` ve `release` almaya ve onları bubble etmeye devam eder; touch scroll pan hariç.
5. **Touch scroll pan** press'i iptal eder (§5.5). O temas için başka pointer event'i dispatch edilmez. Fırlatma MOMENTUM'a, snap [schema/03](schema/03-interaction-input.md)'e uyar.
6. **Claim eden yoksa** sonraki hareket hiçbir zaman claim etmez ve click'i hiçbir zaman iptal etmez.
7. **Escape**, bir gesture sürerken key'lere dispatch edilmez; gesture'ı iptal eder:
   - move, resize ve rotate `cancelled: true` ile biter;
   - bir sürükle-bırak `dropped: false` ile biter;
   - bir reorder child'ı geri götürür;
   - bir pan olduğu yerde durur;
   - bir text seçimi olduğu gibi kalır.
8. Gesture'ların kendi event'leri, cursor'ları ve anlamı row'lardadır ([schema/03](schema/03-interaction-input.md)).

**Autoscroll**
1. Bir move, resize, sürükle-bırak, reorder ya da text sürükleyerek seçme sürerken autoscroll yapan scroller, gesture thing'inin atalarından, sürükle-bırakta pointer'ın altındaki drop target'ın atalarından seçilir: AUTOSCROLL bölgesi pointer'ı içeren ve o yönde hareket edebilen en içteki scroller.
2. Frame başına en çok bir scroller autoscroll yapar.
3. Autoscroll'un bir offset'i değiştirdiği her frame'de engine capture target'a sentetik bir `move` dispatch eder. Viewport delta'sı 0'dır; böylece gesture event'leri yeni world konumlarını bildirir.

**Reorder sürüklemesi**
1. **Katılan child'lar:** görünür `relative` ve `sticky` child'lar; cull edilmiş item'lar tahmini kutularıyla.
2. **İzin verilen flow'lar:** `horizontal`, `vertical`, `wrap` ve `grid`. `overlay` ya da `free` flow'da reorderable'ın etkisi yoktur (D2105).
3. **Container.** `within` modunda kaynak container'dır. `across` modunda pointer'ın altındaki aynı `group`'a sahip en derin reorderable'dır.
4. **Aday index**, sürüklenen child hariç, pointer'dan önce gelen katılan child'ların sayısıdır:
   - `horizontal` ve `vertical` flow'larda merkezi ana eksende pointer'dan önce olan child'lar. Yatay eksenler RTL'de aynalanır;
   - `wrap` ve `grid` flow'larda önceki satır ya da sütunlardaki child'lar, ve aynı satırda merkezi pointer'dan önce olanlar.
5. **Sürükleme sırasında:** sürüklenen child kendi boyutunda overlay stack'e kaldırılır ve pointer'ı izler; aday index'te onun boyutunda bir boşluk açılır; `across`'ta kaynaktaki boşluk kapanır; kardeşler hemen yer değiştirir ve sadece kendi transition'larıyla canlanır.
6. **Bırakma.** `manipulation.reorderable.reorder` alan container'a dispatch edilir ve bubble eder. `from`, child'ın kaynağın katılan child'ları arasındaki index'i; `to`, aday index'tir ve son index'idir. `item` child thing, `source` kaynak container, `payload` child'ın `manipulation.payload`'ıdır. Geçici sıra o task'ın commit'inde biter; sadece tasarımın data değişikliği yeni sırayı korur.
7. **Keyboard.** Odaklı bir child'da alt+ArrowUp ya da alt+ArrowLeft onu `from − 1`'e, alt+ArrowDown ya da alt+ArrowRight `from + 1`'e taşır. Yatay tuşlar RTL'de aynalanır. Sadece aynı container içinde çalışır; uçlarda hiçbir şey dispatch edilmez. Her press bir `state.history` adımıdır.
8. **İptal.** Escape, bir iptal ya da geçerli bir container dışında release hiçbir şey dispatch etmez; child geri döner.

### 5.7 Click

1. Bir primary sequence iptal edilmemiş bir release ile ve claim olmadan biterse `click` bir follow-up task olarak dispatch edilir.
2. Target'ı, press'in dispatch target'ının (ya da onun mount'lu en yakın atasının) ve release'te hit olan thing'in en yakın ortak ancestor-or-self'idir.
3. Release'te hiçbir şey hit olmazsa ya da ikisi farklı layer'lardaysa click yoktur. Target'ı disabled olan click düşer (§4.11).
4. **`count`** 1'den başlar ve bir öncekinin MULTI_CLICK sınırları içindeki her press'le 1 artar.
5. `double-click`, `count`'u 2 olan click'ten hemen sonra bir follow-up task olarak dispatch edilir. İki click de dispatch edilir.
6. `delta`, release noktası eksi press noktasıdır.
7. Hareket click'i hiçbir zaman iptal etmez; sadece bir claim ya da iptal eder.

### 5.8 Touch

1. Hiçbir şey hover etmez. Press temas anında dispatch edilir.
2. Claim ve long-press olmadan biten bir temas, follow-up'lar olarak sırasıyla `release`, `tap` ve `click` üretir. Touch'ta olağan focus ve seçim `tap`'te olur (§7.4); text input'ta long-press ile kelime seçme de input'u odaklar (I3).
   Text input'un olağan tap'inde `count` 2 kelimeyi, 3 ve üzeri bütün input değerini seçer (I3); mouse ve pen'in üç tıkla paragraf seçimi değişmez. Tek dikey caret üzerinde kurulmuş sürükleme adayı SLOP_TEXT_CARET'i geçmezse bu olağan tap ve klavye etkinleştirmesi korunur. Ardışık touch press'lerinin konum toleransı, tek temasın hareket eşiğinden ayrıdır (MULTI_CLICK).
   Odaktaki text input'ta seçili bir aralık varken `count`'u 1 olan shift'siz bir tap, input'un içerik kutusunda ve aralığın boyandığı satır dikdörtgenlerinden birindeyse aralığı korur ve caret'i taşımaz. Focus, metin oturumu ve tutamaçlar olağan tap'teki gibidir ve tap tüketilir; ardından bir `context` follow-up'ı gelir (§5.9). Aralığın dışındaki tap ile iki ve üç dokunuş olağandır.
3. **Long-press** bir core gesture timer'ıdır; press'ten LONG_PRESS sonra vadesi gelir. Temas bitmemiş ve kendi hareket eşiğini (dikey caret adayında SLOP_TEXT_CARET, diğerlerinde SLOP) geçmemişse bir input task'ı olarak çalışır. İlk uyan durum uygulanır:
   1. bir `draggable` üzerinde ya da içinde, veya bir `reorderable`'ın child'ında: sürükleme **kaldırılır**, yani kurulur. `long-press` ve `context` dispatch edilmez. Temas SLOP'u geçer geçmez sürükleme claim eder. Hareket etmeden bırakılan temas hiçbir şey üretmez;
   2. seçilebilir text üzerinde: kelime seçilir ([schema/02](schema/02-appearance-content.md)); temas odaktaki text input'un seçili aralığındaysa (madde 2) aralık korunur. Sonra `long-press`, sonra `prevent` edilmediyse `context`;
   3. aksi halde: `long-press`, sonra `prevent` edilmediyse `context`.

   Bundan sonra temas tap ve click üretmez.
4. **İki temas.**
   - İlki basılıyken gelen ikinci touch teması ilk temasın press'ini (§5.5) ve yaptığı claim'i iptal eder.
   - İki temas arasındaki uzaklık touch SLOP'undan fazla değişince `pinch(start)`, açıları ROTATE_START'tan fazla değişince `rotate(start)` dispatch edilir. İkisi birlikte sürebilir.
   - Üçüncü bir temas yok sayılır.
   - Trackpad pinch ve rotate'i shell'in bildirdiği phase'leri kullanır. Web shell'i tarayıcının ctrl+wheel'ini `pinch` olarak değil, ctrl basılı bir `wheel` olarak bildirir.

### 5.9 Context ve edit menüsü

1. `interaction.pointer.context`'in kaynakları: bir secondary press (§5.1); `prevent` edilmemiş bir long-press (§5.8); odaktaki text input'un seçili aralığına düşen, `prevent` edilmemiş tek touch tap'i (§5.8 madde 2); Menu tuşu ya da shift+F10 (§6.6, adım 11).
2. **Keyboard'dan context:** target odaklı thing, yoksa top layer'ın root'udur. Konum, target'ın alt-başlangıç köşesidir ve RTL'de aynalanır; target root ise root'un üst-başlangıç köşesidir. `event.type` `keyboard`'dır.
3. **Edit menüsü.** `context`'in target'ı bir text input (C17) ya da seçilebilir text'i olan bir thing (C18) ise, `context`'in tek built-in'i platformun native edit menüsünü göstermektir ([decisions.md](../decisions.md) #15, [schema/03](schema/03-interaction-input.md) P7):
   - Touch'ta menüyü long-press ve seçili aralığa düşen tap açar: ikisinin built-in'i olan `context` follow-up'ı onu platformun selection callout'u olarak gösterir (§5.8). Bu `context` yeniden hit-test edilmez: arada geometri değişse de long-press'in ya da tap'in target'ına gider ve `over`'ı konumdaki şimdiki thing'dir; o target artık event alamıyorsa `context` düşer. Secondary press ve context tuşu onu bir context menüsü olarak gösterir; secondary press'in `context`'i yeniden hit-test edilir (§5.1 madde 5).
   - `context`'te, touch `long-press`'te ya da seçili aralığa düşen `tap`'te `prevent` menüyü o event için iptal eder.
   - Menüyü shell sadece platform API'leriyle gösterir; engine menü çizmez. Sıfır dependency kuralı buna izin verir ([decisions.md](../decisions.md) #6). Request, komutların listesi ve shell tarafı [09](09-engine-publish-security.md) §5.10'dadır.
   - Menüden seçilen kes, kopyala ve yapıştır birer clipboard komutu olarak gelir ve `manipulation.clipboard.*` event'lerini dispatch eder; tümünü seç text seçimini yapar ([schema/03](schema/03-interaction-input.md) M4, P7).
4. **Başka menü yoktur.** Engine ve shell başka hiçbir context menüsü göstermez. Başka her menü tasarlanır: tasarım onu bir `interaction.pointer.context` satırıyla açar; text'in üstünde kendi menüsünü açan bir tasarım aynı değerde `prevent` de yazar.

### 5.10 Diğer pointer input'u

1. **Wheel.** Her wheel input'u target'ına dispatch edilir ve bubble eder. Built-in'i scroll ya da ctrl veya cmd ile zoom'dur; `prevent` o input için onu iptal eder. Wheel sequence'i, scroller seçimi, latching ve zoom [schema/03](schema/03-interaction-input.md)'tedir.
2. **Pinch, rotate, swipe** gesture başladığında temasın ya da iki temasın merkezinin altındaki en derin thing'i hedefler ve bubble eder. Pasif event'lerdir (§4.11). `pinch`'in built-in'i innermost zoom'u açık ancestor-or-self'i zoom yapmaktır; `rotate`'inki en yakın rotatable ancestor-or-self'i sürmektir. Ham tek temaslı touch swipe'ı SWIPE sabitine uyar. macOS'un zaten tanıdığı `swipeWithEvent:` ayrı, discrete bir native sistem girdisidir; yalnız gerçek yön ve callback konumunu taşır, ölçülmeyen mesafe/hız uydurulmaz. Bu ayrım ham touch eşiğini değiştirmez. Her iki swipe yolunun built-in'i yoktur.

### 5.11 Pencere

1. Pointer pencereden çıkınca her thing'in hover'ı biter ve `position` `none` olur. Capture edilmiş bir sequence platform teslim ettiği sürece sürer.
2. **Pencere system focus'unu kaybedince**, bunu bildiren task'ta:
   - capture iptal edilir (§5.5);
   - `interaction.keyboard.held` `[]` olur ve `interaction.keyboard.modifiers`'ın her alanı false olur. Hiçbir `release` dispatch edilmez; bu yüzden Space'i hâlâ basılı bir button hiçbir zaman aktive olmaz;
   - süren wheel sequence'leri biter ve Space pan'ı çözülür.
3. Keyboard focus korunur: `interaction.focus.focused` değişmez ve `input.commit` olmaz (§9.3).

## 6. Keyboard input

### 6.1 Yönlendirme

| Input | Nereye dispatch edilir |
|---|---|
| bir press ya da auto-repeat | odaklı thing; hiçbir şey odaklı değilse top layer'ın root'u |
| bir release | eşleşen press'i (aynı key adı) alan thing, hâlâ event alabiliyorsa; aksi halde odaklı thing ya da top layer'ın root'u |
| composition event'leri, clipboard komutları | odaklı thing; yoksa top layer'ın root'u |

1. Press'i hiç dispatch edilmemiş bir release de dispatch edilmez. IME'nin tükettiği bir press ve pencere focus aldığında zaten basılı olan bir tuş buna girer.
2. IME composition'ının tükettiği tuş vuruşları hiç dispatch edilmez. Dead key'ler composition'dır.
3. Touch platformlarında shell sadece donanım tuşları ve on-screen keyboard'un bildirdiği tuşlar için key event'i gönderir. Metin text-input protokolüyle gelir ([09](09-engine-publish-security.md)).
4. Modality dispatch'ten önce güncellenir (§7.7).
5. Focus bir `content.embedded` view'indeyken tuşlar view'e gider ve tasarımda hiç dispatch edilmez ([schema/02](schema/02-appearance-content.md) EM1).

### 6.2 Key adları ve chord'lar

Key adları ve chord'lar filtre ve `event.key` metinlerinin biçimidir. Bozuk bir literal D2108'dir.

```ebnf
keyname   = named-key | "plus" | char ;
named-key = "Enter" | "Escape" | "Tab" | "Space" | "Backspace" | "Delete" | "Insert"
          | "ArrowUp" | "ArrowDown" | "ArrowLeft" | "ArrowRight" | "ArrowStart" | "ArrowEnd"
          | "Home" | "End" | "PageUp" | "PageDown"
          | "F1" | "F2" | "F3" | "F4" | "F5" | "F6" | "F7" | "F8" | "F9" | "F10" | "F11" | "F12"
          | "Shift" | "Ctrl" | "Alt" | "Cmd" | "Menu" ;
char      = (* exactly one grapheme: not "+", not whitespace, and equal to its own
               Unicode simple lowercase mapping *) ;
chord     = { modifier "+" } keyname ;
modifier  = "mod" | "cmd" | "ctrl" | "alt" | "shift" ;
```

1. **Karakter tuşları**, aktif layout'ta modifier'sız ürettikleri grapheme ile, küçük harfe çevrilerek adlandırılır. `+` tuşunun adı `key()`'de, chord'larda ve `event.key`'de `plus`'tır.
2. Numpad tuşları ürettikleri karakterle adlandırılır; numpad Enter `Enter`'dır.
3. Backspace ve Delete her platformda ayrıdır. Apple klavyelerinde "delete" yazan tuş `Backspace`'tir.
4. Şu tuşlar hiç dispatch edilmez: CapsLock, NumLock, ScrollLock, PrintScreen, Pause, F13 ve üstü, medya tuşları ve Fn.
5. **`ArrowStart` ve `ArrowEnd`** sadece filtrelerde ve chord'larda yazılır. Handler thing'inin etkin `layout.direction`'ına göre çözülür: `ArrowStart` `ltr`'de `ArrowLeft`, `rtl`'de `ArrowRight`'tır; `ArrowEnd` tersidir. `event.key` her zaman fiziksel adı tutar.
6. **Chord.** Şunlar D2108'dir: bir modifier'ı tekrarlamak, `mod`'u `cmd` ya da `ctrl` ile birleştirmek, bir modifier tuşunu chord'un tuşu yapmak ve bu listenin dışında bir key adı. Modifier'lar herhangi bir sırada yazılabilir; bir chord literal'i hiçbir zaman yeniden biçimlenmez.
7. `mod`, `responsive.platform.os` `macos` ya da `ios` iken `cmd`, aksi halde `ctrl`'dir.

### 6.3 Eşleşme

1. **`interaction.keyboard.key(name, phase)`**
   - `name` `none` ise her tuşla eşleşir. Aksi halde `event.key`'e eşit olmalıdır; `ArrowStart` ve `ArrowEnd` §6.2'ye göre eşlenir.
   - Modifier'lar yok sayılır.
   - `press` phase'i auto-repeat'leri de kapsar; onlarda `event.repeat` true'dur. `release` release'lerle eşleşir.
2. **`interaction.keyboard.shortcut(chord)`** bir press ya da auto-repeat ile şu ikisi birden tutunca eşleşir:
   - basılı modifier kümesi chord'un kümesine tam eşittir. Küme fiziksel `{cmd, ctrl, alt, shift}` olarak karşılaştırılır; `mod` platform tuşuyla değiştirilir. AltGr hiçbir modifier sayılmaz;
   - chord'un tuşu tuşun adına eşittir. Tuşun adı ASCII değilse ve chord'da `mod`, `cmd`, `ctrl` ya da `alt`'tan en az biri varsa, chord'un tuşu shell'in her key input'uyla verdiği fiziksel US-QWERTY adına da eşit olabilir. Böylece `mod+z` Kiril bir layout'ta çalışır ve `mod+shift+z` cmd+shift+Z ile eşleşir.
3. **Yazarken.** Odaklı thing'in `content.text.editing`'i true iken, `mod`, `cmd`, `ctrl` ve `alt`'ın hiçbirini içermeyen bir chord şu tuşlarla hiç eşleşmez: her karakter tuşu, Space, Enter, Backspace, Delete, oklar, Home, End, PageUp ve PageDown. Escape, Tab ve F tuşları yine eşleşir. Bu kural sadece `shortcut`'a uygulanır.
4. **AltGr** ne ctrl ne alt olarak bildirilir. AltGr ile yapılan bir press ürettiği `text`'i ve tuşun modifier'sız adını taşır. `shortcut` ile sadece ctrl ve alt içermeyen bir chord olarak eşleşir.
5. **Tek dispatch.** Bir press, release ya da auto-repeat bir task ve bir dispatch'tir. O input'la eşleşen `key` ve `shortcut` key'leri aynı dispatch'te, §4.4'ün sırasıyla çalışır. `stop` ve `prevent` ikisini de etkiler.

### 6.4 Payload

Key event'lerinin payload'ı `target` (bu native scope içindeki gerçek dispatch target’ı), `key` (key adı), `physical` (US-QWERTY adı), `text` (press'in ekleyeceği metin ya da `none`), `modifiers` (`desen::Modifiers`) ve `repeat`'tir. `key` ve `shortcut` için aynıdır. Embedded sınırından host’a sunulunca `target`, host thing olur ([08](08-document-editor.md) §10.11); diğer key alanları aynı fiziksel girdiyi taşır.

### 6.5 Auto-repeat

1. Text düzenleme, history tuşları, Tab dolaşımı, focus-scope navigation'ı, scroll tuşları ve movable okları her repeat'te çalışır.
2. Activation tuşları, seçim tuşları, item'larda ve pencere text seçiminde `mod+a`, clipboard komutları, context tuşu ve overlay Escape'i repeat'leri yok sayar.
3. Bir press'te bir kez iş yapan tasarım `if not event.repeat` ile guard koyar.
4. Repeat zamanlaması platformdan mesaj akışıyla gelir ve aynen tekrar oynatılır ([07](07-runtime.md)).

### 6.6 Built-in zinciri

Bir key press'inin built-in'leri handler'lardan sonra, hiçbir handler `prevent` çalıştırmadıysa, bu sırayla çalışır. Tuşu tüketen ilk davranış zinciri bitirir. Bir davranış bir tuşu sadece üzerinde iş yaptığında tüketir.

| Adım | Davranış |
|---|---|
| 1 | Odaklı text input'ta text düzenleme ([schema/03](schema/03-interaction-input.md)), `line` input'ta Enter ile commit dahil (§9.3). Readonly bir input caret tuşlarını ve `mod+a`'yı tüketir, karakterleri tüketmez. Clipboard chord'ları ve Tab hiçbir zaman text düzenleme tuşu değildir. |
| 2 | History tuşları: `mod+z`, `mod+shift+z` ve `windows`'ta `ctrl+y`. Hedefleri ve ne zaman tüketildikleri [schema/04](schema/04-state-logic-data.md) B1'dedir. |
| 3 | Link aktivasyonu: odaklı bir link run'ında Enter, `content.text.link` dispatch eder ([schema/02](schema/02-appearance-content.md)). |
| 4 | Tab ve shift+Tab dolaşımı (§7.9). |
| 5 | Odaklı thing'in manipulation tuşları: movable okları ([schema/03](schema/03-interaction-input.md)) ve bir reorderable'ın odaklı child'ında alt+oklar (§5.6). |
| 6 | Space pan'ının kurulması: pointer, `scroll.pan.drag`'i `space` listeleyen bir scroller'ın üzerindeyken Space press'i pan'ı kurar ve tüketilir. Sayfa kaymaz, seçim ve aktivasyon olmaz. Space'in release'i kurulumu çözer. |
| 7 | Focus-scope tuşları: navigation (§7.10) ve typeahead (§7.11), seçim etkileriyle ([schema/03](schema/03-interaction-input.md)). |
| 8 | Activation ve seçim tuşları (§6.7); multiple modlu bir scope'un odaklı item'ında `mod+a` her enabled item'ı tree pre-order'da seçer, hiçbir text input'un `content.text.editing`'i true değilken. |
| 9 | Pencere text seçiminde `mod+a` ([schema/02](schema/02-appearance-content.md)). |
| 10 | Clipboard chord'ları: `mod+c`, `mod+x` ve `mod+v`, odaklı thing'e ya da top layer'ın root'una `manipulation.clipboard.copy`, `.cut` ve `.paste` event'ini aynı transaction'ın event kuyruğuna ekler ([schema/03](schema/03-interaction-input.md)). |
| 11 | Context tuşu: Menu ya da shift+F10, bir follow-up task olarak `interaction.pointer.context` dispatch eder (§5.9). |
| 12 | Scroll tuşları ([schema/03](schema/03-interaction-input.md)). |
| 13 | Overlay Escape'i: top layer bir overlay layer'ı iken Escape, bir follow-up task olarak `navigation.back` dispatch eder; onun built-in'i overlay'i kapatır (§9.4). |

1. Hiçbir adımın tüketmediği tuş tüketilmemiş olarak bildirilir (§9.5).
2. **Release'ler.** Sadece Space release'inin built-in'leri vardır: Space aktivasyonu (§6.7) ve Space pan kurulumunun çözülmesi. Kurulumun çözülmesi `prevent` ile durmaz.
3. Bir gesture sürerken Escape dispatch edilmez (§5.6).
4. `prevent`, `interaction.keyboard.held`'ı ve `modifiers`'ı hiç değiştirmez. Space'i `prevent` eden odaklı bir button, canvas'ın Space ile pan'ını yine kurulu bırakır.

### 6.7 Activation tuşları

1. **Nerede.** Activation tuşları, odaklı F thing'i bir text input değilken (`input.type` atanmamış) ve bir scroller değilken (`scroll.scrollable` false), `mod`, `cmd`, `ctrl` ve `alt`'ın hiçbiri basılı değilken ve press bir auto-repeat değilken uygulanır.
2. **Enter.** Press'te: F seçilebilir bir item ise tuşun seçim etkisi uygulanır ([schema/03](schema/03-interaction-input.md)); sonra press task'ının bir follow-up task'ı olarak F'ye bir `interaction.pointer.click` dispatch edilir. Tuş tüketilir.
3. **Space.** Press'te: F seçilebilir bir item ise tuşun seçim etkisi uygulanır ve F aktivasyon için kurulur. Tuş tüketilir. Release'te, release `prevent` edilmediyse ve F hâlâ odaklı, mount'lu, enabled ve kurulu ise, release task'ının bir follow-up task'ı olarak F'ye bir `interaction.pointer.click` dispatch edilir. Kurulum release'te, focus F'den ayrılınca ve pencere focus kaybedince biter.
4. **Click.** Hit-test edilmez; F'ye gönderilir ve bubble eder. Hiçbir built-in çalıştırmaz; öncesinde ya da arkasında press veya release dispatch edilmez. `type`'ı `keyboard`'dır. Payload'ın geri kalanı ve readout'lara etkisi [schema/03](schema/03-interaction-input.md)'ün P1 kuralındadır.
5. **`prevent`.** Enter press'inde `prevent` seçimi ve click'i, Space press'inde seçimi ve kurulumu, Space release'inde click'i iptal eder.
6. Böylece bir button'ın tek `interaction.pointer.click` satırı pointer'a ve keyboard'a birlikte hizmet eder.

7. **Platforma göre.** Activation tuşları platformu ve shell'i izler: web shell tarayıcıyı, native shell'ler işletim sistemini (§9.1).
   - `responsive.platform.shell` `web` iken madde 2–3 uygulanır. Bu, tarayıcıların kuralıdır ve her `responsive.platform.os` değerinde, donanım klavyeli touch platformları dahil, aynıdır.
   - `native` iken işletim sisteminin kuralı uygulanır. Language 1'in native shell'i macOS shell'idir ([09](09-engine-publish-security.md) §1.2). macOS'ta Space madde 3'teki gibi aktive eder. Enter bir activation tuşu değildir: macOS'ta Return odaklı control'ü değil pencerenin default button'ını aktive eder ve Desen'de default button yoktur. Enter'a tepki veren bir tasarım bunu bir `interaction.keyboard.key("Enter")` satırıyla yazar.

### 6.8 Composition

1. `interaction.keyboard.composition(phase)`, shell'in text-input protokolündeki composition event'lerinden dispatch edilir ([09](09-engine-publish-security.md)): `start`, `update` (preedit) ve `end` (commit edilen ya da iptal edilen metin).
2. Event bir bildirimdir; built-in'i yoktur ve `prevent` D3702'dir. Preedit'in gösterimini ve composition bitince input pipeline'ını text düzenleme yapar ([schema/03](schema/03-interaction-input.md)).
3. Composition sırasında Enter sadece composition'ı onaylar; aktivasyon ya da `input.commit` olmaz (§9.3).

## 7. Focus

### 7.1 Focusable olmak

1. Pencere başına en fazla bir thing odaklıdır. Embedded package'lar [08](08-document-editor.md)'dedir.
2. Bir thing'in focusable olup olmadığı çözülmüş `interaction.focus.focusable`'dır ([schema/03](schema/03-interaction-input.md)).
3. Şu thing'ler hiçbir zaman focusable değildir: disabled; etkin olarak görünmez; unmount olmuş ya da exit eden; top layer'ın altındaki bir layer'da ya da örtülmüş bir destination'da olan.
4. Link run'ları focus durağıdır (§7.9).

### 7.2 Focus istekleri ve zamanları

1. **Dispatch sırasında hemen uygulanan built-in hareketler:** pointer press'in (touch'ta tap'in) focus'u, Tab dolaşımı, focus-scope okları ve typeahead. Assistive focus kendi task'ında hemen uygulanır.
2. **Diğer istekler** task'ın ilk layout pass'inden sonra, layout task'ında, bir kez ve bu sırayla uygulanır; her biri öncekinin sonucunun yerine geçer:
   1. focus kaybı ve restore (§7.5);
   2. task'ta mount olan ya da görünür olan thing'lerin `interaction.focus.autofocus`'u, tree pre-order'da;
   3. `interaction.focus.focused` değerlerinin değişiklikleri, tree pre-order'da;
   4. `focus` action'ları, çalışma sırasıyla.
3. Target'ı hiçbir şeye çözülmeyen istek önceki sonucu bırakır. Geri alınan bir savepoint'in istekleri düşer.
4. Focus trap'leri hiçbir isteği engellemez; sadece Tab'ı ve ok navigation'ını sınırlar.
5. **Son focus'tan sonra:** son odaklanan thing gösterilir (§7.8); `focus-visible` task'ın modality'sine uyar (§7.7); focus okuyucuları frame'in layout pass'leri içinde yeniden hesaplanır.
6. **`interaction.focus.focused` bind leaf'i.** İfadesi true'ya dönünce bir `focus self` isteği, thing odaklıyken false'a dönünce bir `focus none` isteği kuyruğa alınır. Focus hareketleri iki yönlü bir lvalue'ya sadece sync adımında geri yazılır ([07](07-runtime.md)).

### 7.3 İsteğin target'ının çözümü

Autofocus, `focus` action'ları, `focused` değişiklikleri ve assistive focus için T target'ı şöyle çözülür:
1. T focusable ise T;
2. aksi halde T bir focus scope ise onun entry member'ı (§7.10);
3. aksi halde T'nin Tab sırasındaki ilk focusable descendant'ı;
4. aksi halde hiçbir şey: istek düşer, focus değişmez. `focus` action'ı için R7104'tür.

- `@{e}` referansının uzaklıkları action'ı çalıştıran thing'den ölçülür ([05](05-expressions-types-functions.md)); o thing unmount olmuşsa mount'lu en yakın atasından.
- Iskalanan bir arama focus'u hiçbir zaman temizlemez; sadece `focus none` temizler.

### 7.4 Pointer press'in focus'u

1. Primary bir mouse ya da pen press'i, dispatch target'ının innermost focusable ancestor-or-self'ini odaklar; hiçbiri yoksa focus'u temizler. Touch'ta bu `tap`'te olur. Text input'ta kelime seçen ya da odaktaki input'un seçili aralığını koruyan long-press de o input'u odaklar (§5.8.3, I3); diğer long-press'ler focus'u değiştirmez.
2. Press'te ya da tap'te `prevent` bunu durdurur; press'in `prevent` edilmesi long-press'in yerleşik focus ve kelime seçimini de durdurur.
3. Scrollbar press'leri focus'u hiç değiştirmez. Bir press hiçbir zaman bir link run'ını odaklamaz.
4. Odaklı bir text input'tan ayrılan press'lerde commit önce gelir (§9.3).

### 7.5 Focus kaybı ve restore

1. **Bir scope'un kapanması.** Bir focus scope unmount olunca, gizlenince ya da exit'e başlayınca kapanır. O anda şunlardan biri tutuyorsa restore'u uygulanır:
   - focus scope'un içindedir;
   - hiçbir şey odaklı değildir ve focus'u en son alan thing scope'un içindeydi. Bu, liste kapanmadan önce focus'u temizleyen, focusable olmayan bir backdrop'a basmayı kapsar.
2. **`restore` değerleri** (row [schema/03](schema/03-interaction-input.md)):
   - `previous`: focus scope'un dışından içine en son geçmeden hemen önce odaklı olan thing;
   - bir thing değeri: o thing;
   - `skip`: sonraki fallback'e geçer;
   - gitmiş ya da focusable olmayan bir target atlanır. `none` veren bir ifade başarısız bir satırdır; default uygulanır.
3. **Focus kaybı.** Odaklı thing focusable olmayı bıraktığında (unmount, gizlenme, disabled, örtülme, exit ya da `focusable`'ın false olması) ya da bir scope madde 1'deki gibi kapandığında focus kaybolur. İlk uyan kural uygulanır:
   1. focus içindeyken kapanan en dıştaki scope'un restore target'ı;
   2. focus'u kaybeden thing'in en yakın focusable atası;
   3. hiçbir yer. Tuşlar o zaman top layer'ın root'una gider.
4. **Zaman.** Kayıp reconciliation'dan sonra, §7.2'deki ilk istek olarak değerlendirilir. `focus-visible` o anki task'ın modality'sine uyar.

### 7.6 Layer'lar ve screen'ler

1. **`open` ile açılan overlay layer'ı.** Root'u, kendi yazdığı leaf'ler dışında, `trap: true`, `entry: first` ve `restore: previous` olan bir focus scope gibi davranır.
   - Açılınca, içinde `autofocus` olan bir thing yoksa root autofocus alır (§7.3).
   - Root semantics'te `modal`'dır ([schema/05](schema/05-motion-responsive-system-structure.md)).
   - Kapanınca restore'u uygulanır (§7.5).
2. Hiçbir şey odaklı değilken tuşlar top layer'ın root'una gider. Tab top layer'dan hiç çıkmaz.
3. **`navigate` push ya da replace:** focus örtülen destination'dan ayrılır. Yeni screen'in autofocus thing'leri uygulanır; yoksa hiçbir şey odaklı değildir.
4. **`navigate back` ya da pop:** focus, o destination örtüldüğünde odaklı olan thing'e, hâlâ mount'lu ve focusable ise döner; değilse hiçbir şey odaklı değildir.

### 7.7 Modality ve `focus-visible`

**Task modality'si**

| Task | Modality |
|---|---|
| bir key press'i ya da release'i; shell'den bir text-input event'i; bir key chord'undan gelen clipboard komutu | `keyboard` |
| `mouse` ya da `pen` türünde pointer input'u; platform Edit menüsünden gelen clipboard komutu | `pointer` |
| touch input'u | `touch` |
| bir assistive action (§8) | `assistive` |
| başka her task: response, chunk, timer, data yüklemesi, environment, layout task, frame sync | task başladığında `responsive.input.modality`'nin değeri |

Watcher transaction'ları ve kuyruktaki emit'ler task'larının modality'sini devralır.

**`responsive.input.modality`** her input'un dispatch'inden önce set edilir: mouse ya da pen için `pointer`, touch için `touch`, tek başına basılan Shift, Ctrl, Alt ya da Cmd dışındaki bir key press'i ve text-input event'leri için `keyboard`. Assistive action'lar onu değiştirmez. İlk değeri shell'in launch environment'ı verir.

**`interaction.focus.focus-visible`**, thing odaklıyken ve şunlardan biri tutarken true'dur:
1. focus hareketi modality'si `keyboard` olan bir task'ta oldu;
2. thing odaklı kalırken, hareketten beri `responsive.input.modality` `keyboard`'a döndü;
3. thing `input.editable`'ı true olan bir text input'tur;
4. thing'in bir link run'ı odaklıdır ve 1 ya da 2 tutar.

`pointer`, `touch` ve `assistive` task'larındaki hareketler onu false bırakır. Bir hover handler'ındaki `focus self` bu yüzden ring göstermez.

### 7.8 Odaklananı gösterme

1. Her focus hareketi yeni odaklanan thing'i gösterir: keyboard hareketleri, `focus` action'ları, autofocus, `focused` değişiklikleri, entry, restore, kayıp fallback'i ve assistive focus. Tek istisna pointer press'in (tap'in) built-in focus'udur; basılan thing zaten pointer'ın altındadır.
2. Gösterme, focus'u uygulayan layout'ta hesaplanır: o layout içeriği yerleştirip anchoring'i uyguladıktan sonra, en içteki kaydıran atadan dışa doğru her scroller'ın offset'ini aynı layout'un konumlarından hesaplar ([schema/03](schema/03-interaction-input.md) S13). Kaydıran ata, offset'i target'ı hareket ettiren scroller'dır; aradaki bir `fixed` thing ya da scroller'ın `absolute` child'ı onu kaydırmaz. Offset'i tek yönlü bir scroller kaymaz; dışındakiler yine gösterir. Her scroller, target'ın bounds'unu viewport'unda tamamen gösteren en küçük miktarda kayar. Target bir eksende viewport'tan büyükse scroller o eksende target'ın başlangıç kenarını hizalar: üst kenar, ya da RTL'de aynalanan mantıksal başlangıç.
3. Offset'ler sıkıştırılır. Gösterme hiç canlandırılmaz ve hiç snap yapmaz. Viewport'u örten `sticky` ve `absolute` thing'ler yok sayılır.
4. Target odaklı thing'in bounds'udur; odaklı bir link run'ı için run'ın bounds'udur. Bir text input için sonra caret de input'un içinde gösterilir ([schema/03](schema/03-interaction-input.md)). Sticky bir target'ın bounds'u gösterme öncesindeki kaymasıyladır; takılı bir target zaten görünür.

### 7.9 Tab sırası ve duraklar

1. **Dolaşım.** Tab sırası top layer'ın mantıksal ağacının depth-first dolaşımıdır. Her parent child'larını artan `interaction.focus.focus-order` ile, eşitlikte child sırasıyla gezer; her child'ın bütün subtree'si bir sonraki child'dan önce gezilir. `fixed` thing'ler mantıksal konumlarında durur. `layout.child.order`, `z` ve transform'lar sırayı değiştirmez. Global bir sıra yoktur.
2. **Duraklar**, dolaşım sırasıyla:
   - roving bir scope'un içinde olmayan her focusable thing;
   - ardından o thing'in link durakları: görünür bir thing'in gösterilen, input olmayan metnindeki `link`'li her run, metin sırasıyla. `max-lines` ya da overflow'un kestiği run durak değildir;
   - bir `content.embedded` thing'i, kendi yerinde tek bir durak. View focus'tayken tuşlar view'e gider; view kendi durakları bitince Tab'ı sıradaki durağa bırakır ([schema/02](schema/02-appearance-content.md) EM1).
3. **Roving scope.** `navigation`'ı set edilmiş bir scope ve bütün subtree'si, scope'un konumunda tek bir duraktır. Durağa girmek entry member'a gider; içeriden Tab bütün subtree'den çıkar.
4. **Sarma.** Son duraktan Tab ilkine, ilkinden shift+Tab sonuncuya sarar. Bir trap'in içinde döngü trap'in subtree'siyle sınırlıdır. Dolaşım top layer'dan hiç çıkmaz.
5. Cull edilmiş virtual item'lar mount'lu kaldıkları için dolaşıma girer.
6. **Link durağı odaklıyken:** thing'in `interaction.focus.focused`'ı true'dur ve `content.text.focused-run` run'ın index'idir; tuşlar thing'e gider; Enter `content.text.link` dispatch eder (§6.6, adım 3). Link durakları focus-scope member'ı değildir.

### 7.10 Focus scope'lar

1. **Scope olmak.** `interaction.focus.focus-scope`'un `trap`, `navigation`, `typeahead`, `entry` ya da `restore` leaf'lerinden biri default'undan farklı olan thing bir focus scope'tur. `wrap` sadece ayar yapar, tek başına scope yaratmaz.
2. **Member'lar.** Bir scope'un member'ları, kendileri hariç en yakın focus-scope atası o scope olan focusable thing'lerdir. Üyelik template ve slot sınırlarını geçerek mount'lu ağacı izler. İç içe bir scope'un içindekiler o scope'un member'larıdır; iç scope thing'inin kendisi, focusable ise, dış scope'un member'ıdır.
3. **Tuşun sunulması.** Navigation tuşları (oklar, Home, End ve typeahead tuşları) önce odaklı thing'i içeren en içteki scope'a sunulur. Bir scope tuşu şu ikisi tutunca kullanır: `navigation`'ı ya da `typeahead`'i o tuşu kapsar; ve member'larından biri odaklı thing ya da onun atasıdır (scope'un o anki konumu). Kullanmazsa tuş bir dıştaki scope'a gider. Arama `trap`'i true olan bir scope'u hiç geçmez.
4. **Navigation.**

   | Değer | Tuşlar | Hareket |
   |---|---|---|
   | `horizontal-arrows` | Left, Right | önceki, sonraki |
   | `vertical-arrows` | Up, Down | önceki, sonraki |
   | `arrows` | dört ok | Up ve Left önceki, Down ve Right sonraki |
   | `grid` | dört ok | geometrik (aşağıda) |

   - Önceki ve sonraki, member'lar arasında Tab sırasıdır. Focusable olmayan member'lar hiç aday olmaz; disabled item'lar böyle atlanır.
   - Left ve Right, scope'un etkin `layout.direction`'ı `rtl` iken yer değiştirir.
   - Home ve End, herhangi bir `navigation` değeriyle, Tab sırasındaki ilk ve son member'a gider.
   - `wrap: true` sondan başa ve baştan sona devam eder; Home, End ve `grid`'e uygulanmaz.
   - `grid`: adaylar, viewport-bounds merkezi `c` için `(c − c0) · d > 0` olan member'lardır; `c0` o anki member'ın merkezi, `d` okun birim vektörüdür. Hareket `|d boyunca Δ| + 2 × |d'ye dik Δ|`'si en küçük adaya gider; eşitlikte Tab sırasında önceki. Yönler fizikseldir, `grid` hiç aynalanmaz. Aday yoksa focus kıpırdamaz.
   - Scope'un kullandığı tuş, focus kıpırdayamasa da tüketilir.
5. **Trap.** Focus içindeyken Tab ve shift+Tab, scope'un subtree'sindeki Tab durakları arasında döner ve dışarı çıkmaz. Trap focus'u hiç kendiliğinden almaz; focus ona autofocus, `focus` action'ı, pointer press ya da assistive action ile girer.
6. **Entry.** Focus scope'a bir bütün olarak girdiğinde focus alan member'dır: Tab ya da shift+Tab roving bir scope'a girdiğinde, bir istek focusable olmayan bir scope thing'ini hedeflediğinde ve bir trap'in root'u autofocus aldığında.
   - `first` ve `last`: Tab sırasındaki ilk ve son member;
   - `selected`: Tab sırasında `manipulation.selected`'ı true olan ilk member;
   - `last-focused`: bu scope instance'ında focus'u en son alan member;
   - seçilen member yoksa ya da focusable değilse ilk member kullanılır.
7. Restore ve kayıp §7.5'tedir.

### 7.11 Typeahead

1. Odaklı thing scope thing'i ya da member'larından biriyken ve scope'un `typeahead`'i true iken aktiftir.
2. **Toplanan tuşlar.** Bir key press'i şu durumda scope'un arama tamponuna toplanır: daha önceki bir built-in onu tüketmemiş; `text`'i tam olarak bir grapheme; `mod`, `cmd`, `ctrl` ve `alt`'ın hiçbiri basılı değil. Space sadece tampon boş değilken toplanır. Toplanan tuş, eşleşme olsun olmasın tüketilir.
3. **Sıfırlama.** Tampon son toplanan tuştan TYPEAHEAD_RESET sonra ve focus scope'tan çıkınca boşalır. Tasarım `debounce` yazmaz.
4. **Eşleşme metni.** Member'ın accessible name'i ([schema/05](schema/05-motion-responsive-system-structure.md)); yoksa subtree'sinin okuma sırasındaki metni, tek boşluklarla birleştirilmiş. Karşılaştırmadan önce ad ve tampon NFC'ye normalize edilir, simple case fold yapılır ve baştaki boşluklar atılır.
5. **Arama.**
   - Tampon tek bir grapheme'in tekrarıysa (`"a"`, `"aaa"`), o grapheme ile başlayan member'lar, o anki konumdan sonraki member'dan başlayarak ve sararak aranır.
   - Aksi halde bütün tamponla başlayan member'lar, o anki konumun kendisinden başlayarak ve sararak aranır.
   - İlk eşleşme focus alır; `follows-focus` ile seçilir de ([schema/03](schema/03-interaction-input.md)).
   - Eşleşme yoksa focus kıpırdamaz ve tampon kalır.
6. Sadece focusable member'lar katılır.

## 8. Assistive action'lar

1. Shell'in `assist` input'u bir node ve bir action taşır: `activate`, `focus`, `increment`, `decrement`, `dismiss`, `scroll-forward`, `scroll-backward`, `scroll-into-view` ya da `invoke(name)`. Mesaj biçimi [09](09-engine-publish-security.md)'dadır. Her biri bir task'tır; modality'si `assistive`'dir.
2. Dokuz action'ın her biri önce thing'e eşleşen `accessibility.actions.*` event'ini dispatch eder (`focus` için `accessibility.actions.focus`, `invoke(name)` için `accessibility.actions.invoke` …). Bu event'ler bubble etmez. `prevent` edilmedikçe action'ın default'u çalışır; default'lar burada ve madde 3–5'tedir:
   - **Default'lardan önce:** `activate`, `increment` ve `decrement` için, thing focusable ise keyboard focus'u ona geçer. Bu bir `assistive` task'ındadır; ring görünmez.
   - **`activate`:** thing bir text input ise sadece focus hareketi olur ve shell klavyeyi gösterir. Aksi halde `type: assistive` ile, thing'in merkezinde, hit-test edilmeden thing'e hedeflenmiş bir primary `press`, `release` ve `click` sentezlenir. Aynı task'ta bu sırayla, her biri kendi built-in'leriyle dispatch edilir: press'te seçim var, gesture claim'i yok, press yeniden focus vermez.
   - **`increment` ve `decrement`:** `repeat: false` ile bir key press'i ve release'i sentezlenir ve thing'e, bubble ederek dispatch edilir. Etkin orientation yatay iken `ArrowRight` ve `ArrowLeft`, aksi halde `ArrowUp` ve `ArrowDown`. Tuşlar hiç aynalanmaz. Orientation'ın türetilmesi [schema/05](schema/05-motion-responsive-system-structure.md)'tedir.
   - **`dismiss`:** odaklı thing'e ya da top layer'ın root'una bir Escape press'i ve release'i dispatch edilir.
   - **`invoke(name)`:** payload `name`'dir; default'u yoktur.
3. **`focus`'un default'u:** focus'u bir istek olarak taşır (§7.3), `assistive` modality'sinde.
4. **`scroll-forward` ve `scroll-backward`'ın default'u:** bir scroller'ın node'unda, birincil ekseni boyunca SCROLL_PAGE kadar kaydırır. Canlandırılmaz, başka event dispatch etmez.
5. **`scroll-into-view`'un default'u:** assistive imleç viewport'un dışındaki bir node'a, cull edilmiş olanlar dahil, geçtiğinde o thing keyboard focus'u taşınmadan §7.8'deki gibi gösterilir.
6. Disabled bir thing'e gelen assistive action'lar hiçbir şey dispatch etmez ve default çalıştırmaz.
7. `activate`, `increment`, `decrement` ve `invoke` activation input'udur; diğer beşi değildir (§4.9).

## 9. Evrensel etkileşim kuralları

### 9.1 İlke

1. Bilgisayar kullanmanın evrensel yolları capability'lerin built-in davranışıdır. Tasarımcı onları tasarlamaz, ayarlamaz, açmaz. Bir thing ilgili capability'yi aldığında kendiliğinden gelirler.
2. Tasarım onlara sıradan handler satırlarıyla tepki verebilir ve birini `prevent` ile iptal edebilir. Default her zaman platformun evrensel kuralıdır.
3. Language 1'in built-in'leri §9.2'deki katalog ile row'ların `builtins` kolonundakilerdir (§4.1). Bunların dışındaki bir davranış built-in değildir; tasarımın işidir.
4. **Platform.** Kurallar platformu ve shell'i izler: web shell tarayıcıyı, native shell'ler işletim sistemini ([schema/00](schema/00-model.md) §16 madde 4). İşletim sisteminin kullanıcı ayarları (çift tıklama aralığı, tuş tekrarı, caret'in yanıp sönmesi, scroll satır boyu) environment ile gelir; engine sabitleri sadece fallback'tir ([07](07-runtime.md) §17). Platform başına activation tuşları §6.7'de, edit menüsü §5.9'dadır.
5. **Platform hissi ayar değildir.** Caret'in yanıp sönmesi, scroll momentum'u ve kenarda bounce ya da clamp engine davranışıdır; onları açan, kapatan ya da ayarlayan satır yoktur ([schema/03](schema/03-interaction-input.md)).

### 9.2 Capability başına kurallar

Her capability'nin getirdiği kuralların tek listesi [schema/03](schema/03-interaction-input.md)'ün convention kataloğudur (C1–C18); row'lardaki `conventions` işareti ona bağlanır. Bu bölümün §4–§8'i o kuralların dispatch'teki yerini tanımlar.

### 9.3 Text input'ta commit

Düzenleme oturumu, `input.commit`'in row'u ve payload'ı (`value`, `cause`, `changed`), Enter'ın ve ayrılmanın commit kuralları [schema/03](schema/03-interaction-input.md)'ün I4 kuralındadır. Bu bölüm commit'in dispatch'teki yerini tanımlar.

1. **Event sınıfı.** `input.commit` input'a dispatch edilir ve bubble eder. Built-in'i yoktur (`prevent` D3702); `stop` yazılabilir; activation'ı task'ınkini devralır (§4.1).
2. **Enter commit'i** key zincirinin 1. adımıdır (§6.6). `input.commit`, key press'inin transaction'ında, o dispatch'in built-in'lerinden sonra event kuyruğuna eklenir. Enter press'indeki `prevent` onu iptal eder.
3. **Ayrılma commit'i.** Oturum focus input'tan ayrıldığı için ya da `content.text.editing` başka bir nedenle false olduğu için bittiğinde `input.commit`, oturumu bitiren transaction'ın event kuyruğuna eklenir. §7.2'nin layout task'ında uygulanan istekleri için bu, o layout task'ıdır. Madde 4 bunun tek istisnasıdır.
4. **Pointer sırası.** Bir mouse ya da pen primary press'i ya da bir touch tap'i focus'u input'tan alacaksa, yani dispatch target'ının innermost focusable ancestor-or-self'i input değilse ya da hiç yoksa, engine o task'ta önce `input.commit`'i dispatch eder ve onun emit ettiği event'leri boşaltır, sonra press'i ya da tap'i dispatch eder.
   - Böylece commit o press'in bütün etkilerinden önce gelir: key'leri, focus hareketi, seçim değişiklikleri ve watcher'ları. Commit her zaman düzenlenmekte olan thing'e ulaşır.
   - Karar handler'lardan önce verilir. Focus'u input'ta tutan sonraki bir `prevent` commit'i geri almaz; input o anki değerle yeni bir oturum başlatır.
   - Touch'ta commit, temas başındaki `press`'ten sonra, focus'u taşıyan `tap`'ten önce gelir.
   - Focus değiştirmeyen press'ler (secondary, scrollbar, anında claim edilen) commit etmez.
5. **Disabled ya da görünmez input.** Oturumu, input disabled ya da görünmez olduğu için biten bir input'un `input.commit` key'leri çalışır; §4.11'in disabled ve görünmez kurallarının istisnasıdır. Unmount olan ya da exit eden bir input hiçbir şey dispatch etmez.
6. **Pencere.** Pencerenin system focus'unu kaybetmesi thing focus'unu değiştirmez (§5.11); oturum sürer ve commit olmaz.
7. **IME.** Composition sırasında Enter sadece composition'ı onaylar; commit olmaz. Composition sürerken oturum biterse preedit önce input pipeline'ından geçerek değere eklenir, sonra ayrılma commit'i gelir.
8. **`multiline`.** Enter ve shift+Enter yeni satır ekler; ayrılma yine commit eder. Enter ile gönderen bir tasarım `interaction.keyboard.key("Enter")` değerinde `prevent` yazar (§10.3).
9. Commit bir built-in'dir; app ya da bir tasarım kısayol eklemez.

### 9.4 Overlay'de Escape

Top layer bir overlay layer'ı iken, hiçbir önceki adımın tüketmediği bir Escape press'i `navigation.back`'i bir follow-up task olarak dispatch eder (§6.6, adım 13). `navigation.back`'in built-in'i top overlay'i kapatır. Kapanmayı engellemek isteyen tasarım Escape'i ya da `navigation.back`'i `prevent` eder. Top layer bir destination ise Escape'in built-in'i yoktur.

### 9.5 Tüketilmiş input

1. Core her input'u shell'e tüketilmiş ya da tüketilmemiş olarak bildirir; mesaj [09](09-engine-publish-security.md)'dadır.
2. Bir input şu durumda tüketilmiştir:
   - eşleşen bir key'in değeri en az bir action çalıştırdı. `if`, `match`, `each` ve list'lerin kendileri sayılmaz; false bir guard hiçbir action çalıştırmaz;
   - ya da `prevent` çalıştı;
   - ya da bir built-in iş yaptı.
3. Tüketilmemiş input'lar için shell'lerin uygulayabileceği platform default'ları [09](09-engine-publish-security.md)'dadır.

## 10. Örnekler

### 10.1 Button ve kullanımı

`templates/button.dsn`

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

`pages/drafts.dsn`

```
page drafts

thing drafts
  // an app shortcut; activation keys never need a handler
  interaction.keyboard.shortcut("mod+s"): invoke saveDraft()
  structure.screen: true

  thing save
    label: "Save"
    events.on.press: invoke saveDraft()
    structure.instance: button
```

- Button focusable'dır; bu yüzden activation tuşları (web shell'de Enter ve Space, §6.7) onu `type: keyboard` bir `interaction.pointer.click` olarak bulur. Tek click satırı pointer'a ve keyboard'a hizmet eder.
- `emit press`, click'in dispatch'i bitince instance'ın `events.on.press` satırını çalıştırır (§4.8).

### 10.2 Action list'i

```
thing counter
  content.text.value: "Count {$count}"
  interaction.pointer.click: [
    increment $count,
    if $count > 9 then set $count = 0,
  ]
  interaction.focus.focusable: true
  state.local: { $count: number = 0 }
```

İkinci item birincinin write'ını görür (§2.2).

### 10.3 `prevent` ile yeni satırı engellemek

Bir chat composer'ından alıntı; `$draft` ve `submit` bir atada bildirilmiştir.

```
thing message
  interaction.keyboard.key("Enter"): if not event.modifiers.shift then [
    prevent,
    emit submit,
  ]
  input.value: $draft.text
  input.type: multiline
```

`prevent`, text düzenlemenin yeni satır eklemesini iptal eder (§6.6, adım 1). Shift+Enter yeni satır ekler.

### 10.4 Commit ile değer atamak

`templates/property-row.dsn`

```
thing property-row
  layout.flow: horizontal
  layout.distribution.gap: 8
  events.custom: [change: { text: text }]
  structure.template: true
  structure.parameters: { $path: text, $text: bind text }

  thing label
    content.text.value: $path

  thing field
    input.value: $text
    input.type: line
    input.commit: if event.changed then emit change { text: event.value }
```

Enter'da ya da focus ayrılırken değer oturum başındakinden farklıysa `change` emit edilir. Başka bir thing'e basmak önce commit eder, sonra press'i işler (§9.3).

### 10.5 Hover niyeti ve timer

```
thing row
  state.local: { $open: boolean = false, $timer: handle<none>? }
  logic.when(self.interaction.pointer.hovered): [
    cancel $timer,
    set $timer = after 150ms do set $open = true,
  ]
```

Bekleyen timer her yeni hover'da iptal edilir ve yenisi kurulur (§2.8).

### 10.6 Handle subscription'ı

`contract.dsn`

```
action saveDraft(): Draft
```

`pages/editor.dsn`

```
page editor

thing editor
  state.local: { $error: text?, $saving: handle<Draft>? }
  network.response($saving): [
    if event.status == error then set $error = event.error.message,
    set $saving = none,
  ]
  structure.screen: true

  thing save
    content.text.value: "Save"
    interaction.pointer.click: if $saving == none then set $saving = invoke saveDraft()
    interaction.focus.focusable: true
    accessibility.role: button

  thing notice
    existence.visible: $error != none
    content.text.value: $error ?? ""
```

Subscription `$saving` cell'ini izler; `set $saving = none` onu bir sonraki `invoke`'a kadar kapatır (§3.6).

### 10.7 Capture ve listener

```
thing board
  state.local: { $locked: boolean = false, $moving: boolean = false }
  events.listen.toolbar.interaction.pointer.press: set $moving = false
  events.capture.interaction.pointer.press: if $locked then stop

  thing toolbar
    layout.flow: horizontal
```

`$locked` iken capture phase'indeki `stop`, press'in target'a ve bubble phase'ine ulaşmasını engeller; built-in'ler yine çalışır (§4.6). Listener, `toolbar`'ın kendi key'lerinden hemen sonra çalışır (§4.7).

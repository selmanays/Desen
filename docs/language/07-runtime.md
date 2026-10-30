---
type: specification
status: current
scope: core
---

# Runtime

Çalışan tasarımın bir girdiyi hangi sırayla işleyeceğini ve nasıl tutarlı kalacağını belirler. Motorun davranış sözleşmesidir; uygulanan alt küme kapsam belgesindedir.

Bu bölüm çalışan bir package'ın zaman içindeki davranışını anlatır: shell'den gelen message akışı ve frame'ler, task'lar, transaction'lar ve savepoint'ler, effect'lerin ne zaman uygulandığı, reaktivite, `logic.when` watcher'ları, layout phase ve sync step, mount ve unmount, keyed `structure.each` reconciliation, layer stack ve navigation, launch ve environment task'ları, embedded package'ların frame'deki yeri, determinizm, runtime hataları, sınırlar ve engine sabitleri. Action'ların ve event'lerin anlamı [06](06-behavior.md)'da, message ve request'lerin alanları [09](09-engine-publish-security.md)'da, state, data ve contract'ın kendi kuralları [04](04-state-data-contract.md)'te, kodların metni [10](10-diagnostics.md)'dadır.

## 1. Terimler

| Terim | Anlamı |
|---|---|
| running package | Bir package version'ını çalıştıran tek bir engine örneği. Kendi thing ağacı, cell'leri, layer stack'i, timer'ları, handle sayacı ve `uid` üreteci vardır. Global state yoktur; iki running package yan yana çalışır. Embedded bir package kendi running package'ıdır (§13). |
| message | Shell'in core'a verdiği her şey (§2.1). |
| frame | Bir `tick` message'ının başlattığı iş (§2.2). |
| task | Bir frame içinde başka bir task'la karışmadan sonuna kadar çalışan iş birimi (§3). |
| transaction | Bir task içindeki, yazımları birlikte commit edilen adım (§4). |
| savepoint | Bir transaction içindeki, hatada tek başına geri alınan bölüm (§4.1). |
| check point | Her commit'ten sonra maintenance'ın ve watcher'ların denetlendiği an (§3.2). |
| maintenance | Layer stack değişikliklerini, mount'ları, unmount'ları ve `each` reconciliation'ını yapan transaction (§8.1). |
| handler değeri | `data.schema`'da `handler` class'ındaki bir key'in değeri: ontology event key'leri (`lifecycle.*` dahil), `events.on.*`, `events.capture.*`, `events.listen.*`, `logic.when(…)`, `network.stream(…)` ve `network.response(…)` ([01](01-syntax.md), [06](06-behavior.md)). |
| deferred body | `after`, `every`, `debounce` ve `throttle`'ın `do` item'ı ([06](06-behavior.md)). |
| layer | Destination stack'teki bir destination ya da `open` ile açılmış bir overlay layer (§10). |
| tree pre-order | Aşağıdaki sıra. |

**Tree pre-order.** Runtime'daki bütün "tree pre-order" sıraları şudur:
1. Layer stack'te alttan üste: önce destination'lar, covered olanlar dahil, en alttakinden başlayarak; sonra overlay layer'lar açılış sırasıyla.
2. Bir layer içinde thing ağacı child sırasıyla, her parent child'larından önce.
3. Fixed thing'ler mantıksal parent'larının altındaki yerlerindedir. `each` copy'leri source sırasıyla, fill thing'ler placeholder'larının altında yer alır ([03](03-things.md) §7.5).
4. Ghost'lar sıraya girmez ([schema/05](schema/05-motion-responsive-system-structure.md)).

## 2. Message'lar ve frame'ler

### 2.1 Message akışı

1. Shell'in core'a verdiği her şey tek ve sıralı bir message akışıdır. Core saati, rastgelelik kaynağını, locale'i, font'ları, dosyaları ve ağı sadece bu akıştan okur.
2. Message sınıfları `load`, `launch`, `input`, `environment`, `response`, `data` ve `tick`'tir. Alanları [09](09-engine-publish-security.md)'dadır.
3. Her message epoch milisaniyesi cinsinden bir `t` taşır. Shell önceki message'ın `t`'sinden küçük bir `t` göndermez; küçük bir değeri öncekine clamp eder.
4. Akış `load` ile başlar, ardından `launch` gelir (§11). `launch`'tan önce gelen ve `load` olmayan message'lar yok sayılır.
5. Bir running package ömrü boyunca tek bir package version'ı çalıştırır. Yeni bir version bir sonraki launch'ta, yeni bir running package olarak yüklenir ([09](09-engine-publish-security.md)).

### 2.2 Frame

Core sadece bir `tick` geldiğinde iş yapar. T zamanlı bir tick, sırasıyla şu adımlardan oluşan bir frame çalıştırır:

1. **Birleştirme.** Önceki tick'ten beri gelen message'lar akış sırasıyla alınır.
   - Aralarında başka message olmayan, aynı pointer'ın ardışık move input'ları tek bir move olur: son konum, son basınç ve modifier'lar, toplanmış delta ve sonuncunun `t`'si.
   - Aynı request'in ardışık `progress` response'ları sonuncuya iner.
   - Başka hiçbir şey birleştirilmez. Press'ler, release'ler, key'ler, chunk'lar ve response'lar olduğu gibi kalır.
   - k chunk taşıyan tek bir `response`'un byte'ları k chunk task'ı olur ([04](04-state-data-contract.md), binding adapter).
2. **Sıralama.** Frame'in task listesi şudur:
   1. önceki frame'de embedded package'lardan host'a gelen bildirimler (§13);
   2. kalan her message için bir task;
   3. due time'ı ≤ T olan her timer için bir timer task'ı (§3.5). Timer task'ı, `t`'si kendi due time'ından büyük olan ilk message'ın önüne girer. Due time'ları eşit timer'lar oluşturulma sırasıyla çalışır. Aynı zamanlı bir message ile bir timer'dan önce message çalışır.

   Liste bu adımda kurulur. Frame'in task'ları sırasında oluşan bir timer en erken bir sonraki frame'de çalışır.
3. **Task'lar.** Task'lar bu sırayla çalışır (§3). Her task'tan sonra, sıradaki task'tan önce, o task'ın follow-up task'ları çalışır (§3.3).
4. **Motion.** T anındaki animated değerler hesaplanır ve engine animasyonları (animated `scroll`, momentum, overscroll bounce, snapping ve autoscroll) T'ye ilerletilir ([schema/03](schema/03-interaction-input.md), [schema/05](schema/05-motion-responsive-system-structure.md)).
   - Motion task oluşturmaz ve state yazmaz.
   - Engine animasyonları sadece engine'in tuttuğu değerleri değiştirir. Two-way lvalue'lara onları sync step yazar (§7.4).
5. **Layout phase** (§7).
6. **Embedded package'lar.** Her sub-engine kendi frame'ini çalıştırır (§13).
7. **Paint.** Bir layer ya da draw part değiştiyse bir Frame, bir semantics node ya da focus'taki node değiştiyse bir semantics diff üretilir; hiçbiri değişmediyse hiçbir şey üretilmez ([09](09-engine-publish-security.md)).
   - Frame leaf'lerinin painted frame'i burada, laid-out frame'e göre hesaplanır ([schema/05](schema/05-motion-responsive-system-structure.md)).
   - Layout phase'te commit edilen bir değişikliğin motion'ı T'de başlar; bu frame onu başlangıç değeriyle boyar.
8. **Çıktı ve zamanlama.** Frame renderer'a; frame'in shell effect'leri (§4.2), semantics diff'i ve zamanlama shell'e gider ([09](09-engine-publish-security.md) §5.1). Core shell'e en erken bekleyen due time'ı ve bir sonraki vsync'te tick isteyip istemediğini bildirir (§2.3).

### 2.3 Tick'ler

1. Shell bir tick'i şu anlarda gönderir:
   - başka herhangi bir message'tan sonraki ilk vsync'te;
   - core'un bildirdiği her due time'da ya da ondan sonraki ilk vsync'te;
   - core istediği sürece her vsync'te.

   Asenkron host’ta devam eden tick sırasında gözlenen uygun talebin teslimi [09](09-engine-publish-security.md) §4.8’e göre yapılır.

2. Core bir sonraki vsync'i şu durumlarda ister: çalışan bir motion ya da engine animasyonu var, layout işi bir sonraki frame'e taştı (§7.5) ya da yeni mount'un ilk `lifecycle.layout` bildirimi bekliyor (§7.1).
3. Core'un zamanlı görsel değişiklikleri (caret'in yanıp sönmesi, scrollbar'ın solması) birer due time olarak bildirilir; task oluşturmazlar.
4. Vsync'i olmayan bir host, vsync yerine TEST_FRAME aralığını kullanır (§17).
5. Uygulama suspend'deyken shell tick göndermeyebilir (§12).

## 3. Task'lar

### 3.1 Türler

Bir task, başka bir task başlamadan tamamlanır.

| Task | Initial transaction | İçinde `now()` |
|---|---|---|
| launch | entry screen'i ya da deep-link stack'ini mount eden maintenance (§11) | launch'ın `t`'si |
| input | event'i dispatch eder ([06](06-behavior.md)) | message'ın `t`'si |
| response, chunk, progress, data | handle'ı günceller ve handle event'lerini teslim eder ([06](06-behavior.md)), ya da bir yükleme sonucunu source'a uygular ([04](04-state-data-contract.md)) | message'ın `t`'si |
| environment | environment değerlerini yazar (§12) | message'ın `t`'si |
| timer | bir deferred body'yi çalıştırır, clock'u ilerletir ya da bir core gesture event'ini dispatch eder (§3.5) | due time'ı |
| follow-up | §3.3 | onu oluşturan task'ın `now()`'ı |
| layout | §7.3 | tick'in T'si |
| embedded bildirim | host thing'inde `structure.package.invoked`'ı ya da `structure.package.requested`'ı dispatch eder, ya da `.diagnostics`'i günceller (§13) | tick'in T'si |

### 3.2 Adımlar

Her task şu adımlarla çalışır:
1. **Initial transaction** çalışır ve commit edilir.
2. **Settle.** Her commit'i bir check point izler. Check point'te:
   1. bir maintenance girdisi kirliyse (§8.1) bir maintenance transaction'ı çalışır, ardından yeni bir check point gelir;
   2. değilse kirli `logic.when` test'leri değerlendirilir (§6.3); pending bir watcher varsa bir round çalışır (§6.4), ardından yeni bir check point gelir;
   3. değilse task settle olmuştur.
3. **Effect'lerin teslimi.** Task'ın shell effect'leri commit sırasıyla frame çıktısına eklenir. `focus` ve `scroll` effect'leri layout task'ını bekler (§7.3).

### 3.3 Follow-up task'lar

1. Core bazı task'ları kendisi oluşturur:
   - bir `cancel` için `network.response` teslimi; bir sınır ya da eksik gesture chain yüzünden reddedilen bir `invoke`'un teslimi; unmount'ta cancel edilen timer'ların teslimi (§8.4, [06](06-behavior.md));
   - bir input'un ilk dispatch'inden sonra ürettiği dispatch'ler, örneğin bir `release`'ten sonraki `click` ya da ikincil bir press'ten sonraki `context`. Listesi [06](06-behavior.md) §4.9'dadır.
2. Follow-up task'lar, onları oluşturan task'tan hemen sonra ve frame'in sıradaki task'ından önce, first-in first-out çalışır. Bir follow-up task'ın kendi follow-up task'ları da bu kurala uyar.
3. Bir follow-up task, onu oluşturan task'ın gesture chain'ine aittir (§3.6).

### 3.4 Follow-up transaction bütçesi

1. Bir task'ın initial transaction'ından sonraki transaction'ları follow-up transaction'lardır: maintenance transaction'ları ve watcher run'ları (§6.4).
2. Bir task en çok FOLLOW_UP_TRANSACTIONS follow-up transaction çalıştırır (§16). Bütçe her follow-up transaction başlamadan önce denetlenir; başlamış bir transaction tamamlanır.
3. Bütçe bittiğinde:
   - o task'ta başka watcher run'ı ve maintenance transaction'ı başlamaz;
   - pending watcher'lar atılır ve baseline'ları son değerlerini tutar;
   - kirli maintenance girdileri kirli kalır ve sonraki bir task'ın ilk check point'inde işlenir;
   - R7202 bir kez verilir.
4. Launch task'ının initial maintenance transaction'ı bütçeye girmez.

### 3.5 Timer task'ları

| Timer | Due time | Task'ın yaptığı |
|---|---|---|
| `after d` | action'ın çalıştığı task'ın `now()`'ı + max(d, 0ms) | deferred body'yi bir kez çalıştırır |
| `every d` | d′ = max(d, EVERY_MIN) ile `now() + d′`, `now() + 2d′`, … | deferred body'yi çalıştırır |
| `debounce d` | son çalıştırmanın `now()`'ı + d | deferred body'yi son capture'la çalıştırır |
| `throttle d`'nin sondaki run'ı | pencerenin başı + d; pencere, pencere dışındaki ilk çalıştırmayla başlar | deferred body'yi son capture'la çalıştırır |
| clock | mount'lu bir `now(step)` okuyucusu için step'in bir sonraki katı | clock kaynağını ilerletir (§5.6) |
| core gesture timer | engine built-in'inin belirlediği an, örneğin LONG_PRESS ya da autoscroll'un her frame'deki sentetik `move`'u ([06](06-behavior.md)) | bir gesture event'ini bir input task'ı gibi dispatch eder |

1. Bir timer task'ı, due time'ı ≤ T olan ilk frame'de çalışır (§2.2). Frame'in task listesi kurulduktan sonra oluşan bir timer en erken bir sonraki frame'de çalışır; `after 0ms` bu yüzden bir sonraki frame'de çalışır.
2. Bir tick bir `every` timer'ının birden çok due time'ını geçmişse body bir kez çalışır. `now()` geçen son due time'dır. Sonraki due time, T'den sonraki ilk due time'dır.
3. Clock timer'ı sadece bir `now(step)` okuyucusu mount'lu olduğu sürece vardır. Okuyucular sadece floor edilmiş değer değiştiğinde yeniden hesaplanır ([05](05-expressions-types-functions.md)).
   Frame başındaki clock okuyucularının gözlenmeyen ara adımları birleştirilir: clock her message'tan önce onun `t`'sinden küçük son epoch katına, message'lardan sonra T'ye eşit ya da küçük son kata ilerler; bu katların zamanını taşıyan timer task'ları zaman sırasıyla çalışır ve her task'ta zamanı gelen bütün clock kaynakları watcher denetiminden önce o task zamanındaki katlarına atomik ilerler. Frame içinde oluşan yeni clock timer'ı sonraki frame'i bekler.
4. Deferred body ve clock timer task'ları gesture chain değildir. Bir core gesture timer'ının dispatch ettiği event'in activation sınıfı [06](06-behavior.md)'dadır.
5. Timer'ların sahipliği, handle'ları, capture kuralları ve `throttle`'ın satır içi ilk çalışması [06](06-behavior.md)'dadır. Sahibin unmount'u §8.4'te, suspend'den dönüş §12'dedir.

### 3.6 Gesture chain'leri

1. Bir **activation task'ı**, event'i bir activation input olan input task'ıdır. Hangi input'ların activation olduğu event sınıflarıyla birlikte [06](06-behavior.md)'dadır.
2. Bir **gesture chain**, bir activation task'ının ve follow-up task'larının bütün transaction'larıdır: dispatch, emit edilen event'ler, maintenance'lar ve içlerindeki lifecycle değerleri, watcher run'ları.
3. Başka hiçbir task gesture chain değildir: launch, environment, response, chunk, progress, data, deferred body ve clock timer'ı, layout ve embedded bildirim task'ları. Bir core gesture timer'ı bir input task'ı gibi dispatch eder; event'i activation ise task'ı bir activation task'ıdır.
4. Gesture chain dışında çalışan gesture-gated effect'lerin sonucu [09](09-engine-publish-security.md)'dadır (R7102).

## 4. Transaction'lar

### 4.1 Yazımlar ve savepoint'ler

1. Bir yazım, aynı transaction'daki sonraki action'lara ve bütün okumalara hemen görünür.
2. Şunların her biri ayrı bir savepoint olarak çalışır:
   - eşleşen her handler key'inin değeri ([06](06-behavior.md));
   - bir watcher run'ının değeri (§6.4);
   - bir handle teslimindeki her değer ([06](06-behavior.md));
   - bir deferred body.
3. Bir savepoint içinde runtime hatası olursa sadece o savepoint'in yaptıkları geri alınır (§4.3) ve neden bildirilir. Transaction sıradaki değerle devam eder. Aynı transaction'da daha önce tamamlanmış savepoint'ler kalır.
4. Built-in behavior'lar ([06](06-behavior.md)) hiçbir savepoint'e ait değildir. Başarısız olmazlar ve geri alınmazlar; bind leaf'lere yazdıkları kesindir. Tek istisna live state sınırıdır: R7206 transaction'ı built-in yazımlarıyla birlikte geri alır (§4.2 madde 2).
5. Bir task'ın transaction'ları sırayla çalışır. Hiçbir transaction bir başkasının yarım kalmış yazımlarını görmez.

### 4.2 Commit ve effect'ler

1. Commit'te yazımlar kesinleşir; ardından bir check point gelir (§3.2).
2. Live state sınırı her commit'te denetlenir. Aşılırsa commit eden transaction bütünüyle geri alınır (R7206, §16).
   - Geri alma, §4.3'te bir savepoint için sayılan her şeyi, built-in'lerin two-way lvalue'lara yazımlarını ve transaction'ın yapı değişikliklerini (mount'lar, unmount'lar, `each` reconciliation'ı, layer stack) kapsar.
   - Readout'lar, engine'in tuttuğu bind değerleri ve environment değerleri son değerlerini korur.
3. Effect'ler şunlardır:

   | Effect | Tür | Ne zaman uygulanır |
   |---|---|---|
   | contract `invoke`, system request, data yüklemesi, `cancel`'ın abort'u, persistence yazımı | shell | task sonunda, commit sırasıyla (§3.2) |
   | `copy`, `open url` | shell, gesture-gated ([09](09-engine-publish-security.md)) | task sonunda, commit sırasıyla |
   | `navigate`, `open NAME`, `close` | core | commit'te layer stack'i execution sırasıyla değiştirir; sonraki maintenance screen'leri mount ve unmount eder (§10) |
   | `focus`, `scroll` | core | frame'in layout task'ında (§7.3) |
   | timer | core | action çalıştığında oluşur; savepoint geri alınırsa kaldırılır |
   | `emit` | core | transaction'ın event kuyruğuna girer ([06](06-behavior.md)) |

4. `invoke`'un handle'ı action çalıştığında `pending` status'üyle oluşur; request'i commit'te effect listesine girer ([06](06-behavior.md)).
5. Bir frame'in shell effect'leri task sırasıyla, bir task içinde commit sırasıyla gider. Bir frame içinde aynı storage key'ine yapılan yazımlar son değere iner ([04](04-state-data-contract.md)).
6. Aynı frame'de aynı hedefe birden çok effect:
   - `focus` request'lerinin uygulanma sırası [06](06-behavior.md)'dadır;
   - bir scroller'a gelen `scroll` effect'leri sırayla uygulanır ve sonuncunun vardığı offset kazanır;
   - bir transaction'daki `navigate`, `open` ve `close` effect'leri execution sırasıyla uygulanır.

### 4.3 Rollback

Geri alınan bir savepoint şunların hepsini atar:
- state yazımları, overlay entry'leri ([04](04-state-data-contract.md)), bind yazımları ve visibility override'ları ([06](06-behavior.md));
- kuyruğa aldığı shell ve core effect'leri: request'ler, `copy`, `open`, `close`, `navigate`, `focus` ve `scroll`;
- `invoke` ile oluşturduğu handle'lar ve `cancel` ile yaptığı status yazımları;
- `emit` ile kuyruğa aldığı event'ler;
- oluşturduğu timer'lar ve değiştirdiği `debounce` ve `throttle` zamanlamaları;
- `stop` ve `prevent` flag'leri.

### 4.4 Adım maliyetleri

1. VM adımları şöyle sayılır:
   1. çalışan bir action: 1 adım, artı değerlendirdiği ifadelerin adımları;
   2. bir `each` action'ının her iterasyonu: 1 adım daha;
   3. bir handler değerinin, watcher run'ının, handle teslimindeki bir değerin ya da bir deferred body'nin her çalışması: 1 adım;
   4. bir action listesi: 0 adım;
   5. ifade node'ları, karşılaştırmalar ve function çağrıları: [05](05-expressions-types-functions.md);
   6. built-in behavior'lar, maintenance, layout ve paint: 0 adım.
2. İki tür bütçe vardır:
   - **Task bütçesi.** Bir task'ın transaction'larında çalışan değerlerin adımları toplanır. Sınır TASK_STEPS'tir (§16).
   - **Değerlendirme bütçesi.** Diğer her değerlendirme kendi bütçesiyle ölçülür: property'ler, derived state'ler, instance argument'ları, `logic.when` test'leri, `existence.mounted` değerleri, `structure.each` source'ları ve key'leri, `data.binding` argument'ları ve state default'ları. Sınır EVALUATION_STEPS'tir (§16).

## 5. Reaktivite

### 5.1 Kaynaklar

Kaynaklar versiyonlu cell'lerdir:
- state cell'leri; bir `bind` parameter'ı host cell'ini okur ([03](03-things.md) §4.3);
- data source cell'leri: görünen değer, `status`, `error`, `more`, `reloading`, `paging` ([04](04-state-data-contract.md));
- handle cell'leri ([06](06-behavior.md));
- `each` copy'lerinin item ve index cell'leri;
- visibility override cell'leri ([06](06-behavior.md));
- environment değerleri (§12);
- readout'lar (interaction, focus, selection, scroll, layout ve diğerleri) ve engine'in tuttuğu uncontrolled bind leaf değerleri ([schema/00](schema/00-model.md));
- id index'i ve thing ağacının yapısı;
- clock (§5.6).

Parametreli readout çağrısı da okuduğu kaynağa bağlıdır. Örneğin `interaction.pointer.position(local)`, hem pointer konumu hem yerel koordinat dönüşümü değiştiğinde yeniden değerlendirilir. Konum, input task'ının handler ve maintenance adımlarından önce günceldir; hover hedefinin değişmesi gerekmez. Yalnız o kaynağı okuyan değerler kirletilir.

### 5.2 Türetilmiş node'lar

- derived state'ler;
- property değerleri, her thing ve path için bir tane, precedence çözümü dahil ([03](03-things.md) §11);
- instance argument'ları, yani parameter değerleri;
- `@name[k…]` ve `@{…}` aramaları ([05](05-expressions-types-functions.md));
- `structure.each` source'ları ve copy key'leri, `existence.mounted` değerleri;
- `data.binding` argument tuple'ları;
- `logic.when` test'leri.

### 5.3 Kirletme ve çekme

1. Bağımlılıklar dinamiktir: bir node son değerlendirmesinin okuduğu şeylere bağlıdır. `? :` sadece seçtiği dala, `match` sadece test ettiği kollara ve seçtiği kolun değerine bağlıdır.
2. Bir yazım bağımlılarını transitive olarak ve hemen kirletir.
3. Kirli bir node'u okumak onu yeniden değerlendirir. Bir node, girdilerinin her versiyonu için en çok bir kez değerlendirilir.
4. Bir cell yazımı ya da yeniden hesaplanan sonuç, eskisi yerine her okumada tutulabiliyorsa değişiklik sayılmaz. Data derin karşılaştırılır ve iç içe map/record entry sırası korunur; thing'ler ve handle'lar identity ile karşılaştırılır. Bu, dilin `==` karşılaştırması değildir ([05](05-expressions-types-functions.md) §7.2): aynı key ve değerleri farklı sırayla taşıyan map'ler `==` ile eşittir, fakat `keys`, `values` ve `entries` farklı sonucu gözler. Böyle bir yazım cell'i ve bağımlılarını günceller. Aynı kural state, derived node, parameter ve copy item'ları için ortaktır.
5. Bir node onu bir okuyucu çekmedikçe değerlendirilmez. Kendiliğinden değerlendirilenler §5.4'tekilerdir.

### 5.4 Eager tüketiciler

1. Check point'lerde: maintenance girdileri (§8.1) ve `logic.when` test'leri (§6.3).
2. Layout phase'te: mount'lu thing'lerin layout, paint ve semantics'in ihtiyaç duyduğu property'leri.
3. Başka hiçbir şey, okunmadıkça değerlendirilmez.

### 5.5 Sonuçlar

1. Bir transaction içindeki okuma o ana kadarki bütün yazımları görür. Handler değerleri her zaman güncel değerleri okur.
2. Eager tüketiciler sadece check point'lerde çalışır. Hiçbir tüketici yarım uygulanmış bir transaction görmez.
3. Built-in'ler event'lerinin handler'larından sonra çalışır ([06](06-behavior.md)). Handler değerleri bind leaf'leri ve interaction readout'larını event'ten önceki halleriyle görür.
4. Layout readout'ları son layout pass'inin değerlerini tutar (§7.2).

### 5.6 Clock

1. `now()` task'ın zamanıdır (§3.1) ve bir task içinde sabittir.
2. Reaktif bir pozisyonda saat sadece `now(step)` ile okunur (D2508, [05](05-expressions-types-functions.md)). Clock kaynağı clock timer task'larıyla ilerler (§3.5).
3. *env* function'ları formatlama locale'ini, time zone'u ya da platformu okur. Bunlar environment kaynaklarıdır; okuyucuları değiştiklerinde yeniden hesaplanır ([05](05-expressions-types-functions.md)).

### 5.7 Token'lar ve mode'lar

1. Belge `var(…)` referansını saklar. Çözümleme core'da, değerlendirme anında yapılır. Renderer ve shell sadece çözülmüş değeri alır ([04](04-state-data-contract.md)).
2. Bir thing'de okunan bir `var(…)`, o thing'deki effective `state.mode` değerine bağlıdır. Bir mode değişince sadece onu okuyan node'lar yeniden hesaplanır.
3. Variable değerleri bir package version'ı içinde sabittir.

### 5.8 Döngüler

Kendi değerine ihtiyaç duyan bir değerlendirme, doğrudan ya da derived node'lar veya capability okumaları üzerinden, R7010 ile başarısız olur. Statik olarak görülen döngüler D2503'tür ([05](05-expressions-types-functions.md)).

## 6. Watcher'lar (`logic.when`)

### 6.1 Biçimler

1. Mount'lu bir thing'deki her `logic.when` key'i bir **watcher**'dır:
   - `logic.when(c)` bir rising-edge watcher'dır. c bir `boolean`, optional (`T?`) ya da `any` değerdir ([05](05-expressions-types-functions.md) §8.4). c **tutar**: `boolean` ise `true` olduğunda, optional ise bir değer taşıdığında, `any` ise boolean'a cast edilip `true` verdiğinde. Başarısız bir cast (R7006) değerlendirilemeyen bir test'tir (§6.3 madde 3).
   - `logic.when(e, changes)`, e'nin her commit edilmiş değişikliğinde çalışır.
2. Koşul thing'in site'ında değerlendirilir ve `event` okuyamaz (D2309). Key'in sözdizimi [01](01-syntax.md)'de, satırın biçimi [06](06-behavior.md)'dadır.
3. Değer bir action ya da action listesidir. İçinde `stop` D3701, `prevent` D3702'dir.
4. `changes` watcher'ının değerinde `event`, `{ value, previous }` record'udur.

### 6.2 Baseline ve pending

Her watcher W'nin bir baseline'ı b ve bir pending flag'i vardır. W'nin thing'i mount olduğunda:
- rising-edge W'nin b'si "tutmuyor"dur. Mount'ta zaten tutan bir koşul bir sonraki check point'te W'yi pending yapar.
- `changes` W'si b'sini mount'tan sonraki ilk check point'teki değerden alır. Mount'ta hiçbir zaman çalışmaz.

### 6.3 Check

Her check point'te, test'i kirli ya da yeni olan her W değerlendirilir; sonuç v olsun:
1. **Rising edge.** v tutuyorsa ve b tutmuyorsa W pending olur. Sonra b := v.
2. **Changes.** v, b'den §5.3 madde 4'teki karşılaştırmayla farklıysa ve W pending değilse, W `previous := b` ile pending olur. Sonra b := v.
3. **Hata.** Değerlendirilemeyen bir test W'yi değiştirmez; neden bildirilir.

### 6.4 Round

Bir round, check point'te pending olan watcher'ları alır ve şu sırayla dizer:
1. thing'lerinin tree pre-order'ı (§1);
2. bir thing'de önce template layer'ı, sonra instance layer'ı ([03](03-things.md) §5);
3. bir layer içinde canonical key sırası ([08](08-document-editor.md)). Aynı koşulun rising-edge key'i `changes` key'inden önce gelir.

Her W için sırayla:
1. W'nin thing'i unmount olduysa W atılır.
2. Pending flag'i temizlenir.
3. `changes` için c, test'in şimdiki değeridir. c, `previous` yerine §5.3 madde 4'e göre tutulabiliyorsa W atlanır. c değerlendirilemezse W atlanır ve neden bildirilir.
4. Aksi halde W'nin değeri kendi transaction'ında çalışır. `changes` için `event = { value: c, previous }`'dır.

Kurallar:
- Adım 1 ve 3'te atlanan bir W bütçeye girmez. Adım 4'e gelen her W bir follow-up transaction'dır (§3.4), değerinin baştaki `if`'i yanlış çıksa da.
- Değerin başındaki `if` bir guard'dır. Koşulu değer çalışırken, önceki watcher'ların yazımlarından sonra değerlendirilir.
- Değerin emit ettiği event'ler, değerden sonra watcher'ın kendi transaction'ında dispatch edilir ([06](06-behavior.md)).
- Transaction'ı R7206 ile geri alınan bir W yeniden denenmez: pending flag'i adım 2'de temizlenmiştir ve baseline'ı check'te güncellenmiştir (§6.3).
- Her round'dan sonra bir check point gelir.

### 6.5 Diğer kurallar

1. Watcher'lar disabled, effectively görünmez ve covered thing'lerde de çalışır.
2. Layout readout'u okuyan test'ler layout task'larının check point'lerinde de değerlendirilir (§7.3).
3. Bir watcher transaction'ı task'ının gesture chain'ine aittir (§3.6).

### 6.6 Örnek

`pages/counter.dsn`:

```
page counter

thing counter
  content.text.value: "Count {$count}"
  interaction.pointer.click: increment $count
  state.local: { $count = 0, $peak = 0 }
  logic.when($count, changes): if event.value > $peak then set $peak = event.value
  logic.when($count > 9): set $count = 0
  structure.screen: true
```

`$count` 9 iken bir tıklama:
1. Input task'ının initial transaction'ı `$count`'u 10 yapar ve commit eder.
2. Check point: `$count > 9` tutar ve b tutmuyordu; rising-edge watcher pending olur. `changes` watcher'ı `previous = 9` ile pending olur.
3. Round 1, canonical key sırasıyla: önce `logic.when($count, changes)` çalışır ve `$peak`'i 10 yapar; sonra `logic.when($count > 9)` `$count`'u 0 yapar.
4. Check point: rising-edge test'i artık tutmaz ve b'si "tutmuyor" olur. `changes` watcher'ı `previous = 10` ile yeniden pending olur.
5. Round 2: `changes` watcher'ı çalışır; guard'ı yanlıştır.
6. Check point: kirli bir şey kalmaz ve task settle olur. Task üç follow-up transaction kullanmıştır.

## 7. Layout phase

### 7.1 Pass'ler

Bir frame'in layout phase'i en çok LAYOUT_PASSES pass'tir (§17). Her pass sırasıyla:
1. **Layout.** Layout girdisi kirli olan her thing yerleştirilir ([schema/01](schema/01-geometry-layout.md)) ve layout readout'ları güncellenir.
2. **Layout task.** §7.3'teki koşullardan biri tutuyorsa bir layout task'ı çalışır.
3. **Bitiş.** Kirli layout girdisi yoksa ve bekleyen `focus` ya da `scroll` effect'i yoksa phase biter; aksi halde sıradaki pass çalışır.

Layout işi denetlendiğinde, bütün layout task'ları settle olduktan sonra kirli layout girdisi ve bekleyen effect kalmadığı ilk noktada `lifecycle.layout`, mount'lu ağaca tree pre-order'da bir layout task'ında dispatch edilir. İlk layout'ta da çalışır; geometri aynı kaldığında ya da clamp edildiğinde de tamamlanmayı bildirir. Bu frame'de tekrar dispatch edilmez. Handler'ın başlattığı yeni layout işi aynı LAYOUT_PASSES bütçesinin kalan pass'lerini kullanır; sığmayan iş §7.5'e göre devredilir. Bildirimden önce yakınsamadan bütçe biterse bildirim verilmez. Layout işi olmayan boş tick bildirim vermez. Canvas çizimleri lifecycle çalıştırmaz ([08](08-document-editor.md) §9.1).

Bildirim handler'ının mount ettiği yeni thing'ler kendi ilk tamamlanma bildirimlerini, geometri yerleştikten sonra en erken sonraki frame'de alır. Core bunun için tick ister; dış input gerekmez. İlk layout'un history başlangıcı, o geometri yakınsadığında kapanır; bildirimi beklemek bu başlangıcı açık tutmaz.

### 7.2 Layout readout'ları

1. Layout readout'ları (`data.schema`'da layout readout'u olarak işaretli olanlar, [schema/00](schema/00-model.md)) son layout pass'inin değerlerini tutar: bounds, extent'ler, clamp edilmiş scroll offset'leri, text metrikleri ve on-screen durumu.
2. Bir thing şu dördü tuttuğunda **on screen**'dir: mount'ludur; effectively görünürdür; covered bir destination'da değildir; clip edilmiş bounds'u pencereyle pozitif bir alanda kesişir. Opacity önemli değildir.
3. Bir thing'in ilk layout'undan önce readout'ları [schema/00](schema/00-model.md)'daki default'larını verir. Layout edilmeyen bir thing'in geometry readout'ları [schema/01](schema/01-geometry-layout.md)'dedir.
4. Değişen bir layout readout'u, onu okuyan node'ları kirletir. Kirlenen property'ler sıradaki pass'in layout girdisidir.

### 7.3 Layout task

Bir pass'ten sonra şunlardan biri tutuyorsa bir layout task'ı çalışır:
- bekleyen `focus` request'leri ya da `scroll` effect'leri vardır;
- two-way bir bind leaf'in effective değeri lvalue'sunun değerinden farklıdır (§7.4);
- bir `logic.when` test'inin ya da bir maintenance girdisinin okuduğu bir layout readout'u değişmiştir;
- bir pointer vardır ve son konumundaki hit target değişmiştir;
- on-screen durumu, boyutu ya da konumu değişen bir thing'in `lifecycle.update`, `lifecycle.disappear` ya da `lifecycle.appear` key'i vardır;
- bir `data.pagination` ölçümü yeni bir sayfa ister ([schema/04](schema/04-state-logic-data.md) D2).

Initial transaction'ı sırasıyla:
1. sync step'i çalıştırır (§7.4);
2. `focus` request'lerini [06](06-behavior.md)'daki sırayla, sonra `scroll` effect'lerini kuyruk sırasıyla uygular;
3. son pointer konumunu yeniden hit-test eder ve hover ile `pressed` değişikliklerini uygular ([06](06-behavior.md));
4. bu pass için önce `lifecycle.update`, sonra `lifecycle.disappear`, sonra `lifecycle.appear`'ı, her birini tree pre-order'da dispatch eder ([06](06-behavior.md));
5. `data.pagination`'ın istediği sayfaları ister ([schema/04](schema/04-state-logic-data.md) D1–D5).

Sonra her task gibi settle olur (§3.2). Layout task'ı gesture chain değildir.

### 7.4 Sync step

1. Sync step, engine'in uyguladığı ve two-way lvalue'sundan farklı olan her değeri o lvalue'ya yazar: `interaction.focus.focused`, `scroll.offset`, `scroll.zoom.value` ve bind leaf'lerin normalize edilmiş değerleri ([schema/00](schema/00-model.md)).
2. Dispatch sırasında built-in'lerin yaptığı değişiklikler lvalue'lara o dispatch'te, handler değerlerinden sonra yazılır ([06](06-behavior.md)). Bir focus hareketi two-way `focused` lvalue'larını kendi transaction'ında yazar. Sync step geri kalanını yazar: layout'un clamp'larını, engine animasyonlarını ve normalizasyonu.
3. Sync step'in yazımları sıradan yazımlardır: watcher'ları tetikler ve persistence'a yazar. `state.history`'deki birleşmeleri [04](04-state-data-contract.md)'tedir.
4. Sync step'ler de LAYOUT_PASSES sınırına tabidir (§7.5).

### 7.5 Taşma

Son pass'ten sonra kalan kirli layout işi, bekleyen `focus` ve `scroll` effect'leri ve sync farkları bir sonraki frame'in layout phase'ine kalır. Core bir tick ister.

Bildirimden önceki feedback LAYOUT_PASSES içinde yakınsamazsa R7205 verilir. `lifecycle.layout` handler'ının başlattığı yeni iş, bu frame'de tam LAYOUT_PASSES denemesi yapamadan bütçe biterse tanı verilmeden devredilir. Tam LAYOUT_PASSES denemesi yapılmışsa R7205 verilir. Devredilen iş sonraki frame'de kendi LAYOUT_PASSES bütçesinde yakınsamazsa R7205 verilir.

Bu ayrımın nedeni, tamamlanma bildiriminden önceki girdilerin zaten yakınsamış olmasıdır. Handler'ın yeni girdileri frame başından beri denenmiş sayılmaz; frame'in toplam pass bütçesi değişmez.

## 8. Mount ve unmount

### 8.1 Maintenance

1. Bir check point, şu girdilerden biri kirliyse bir maintenance transaction'ı çalıştırır:
   - bir `existence.mounted` değeri;
   - bir `structure.each` source'u ya da bir copy key'i;
   - bir `data.binding` argument tuple'ı;
   - layer stack: `navigate`, `open`, `close` ve deep link'ler (§10).
2. Maintenance transaction'ı sırasıyla:
   1. layer stack değişikliklerini uygular (§10);
   2. kirli yapıyı tree pre-order'da dolaşır. Her P parent'ında önce gitmesi gereken child'ları unmount eder (§8.4), sonra kalan `each` copy'lerini yeniden sıralar ve item'larını günceller (§9), sonra yeni child'ları child sırasıyla mount eder (§8.2, §8.3). Kalan copy'lerin yeni item'ı ve index'i, hangi child'ların gideceğine karar verilmeden önce yazılır; bu yüzden bir copy'nin `existence.mounted`'ı yeni item'ını görür;
   3. argument tuple'ı değişen her mount'lu source'u işler ([04](04-state-data-contract.md));
   4. lifecycle değerlerinin bu transaction'da emit ettiği event'leri first-in first-out dispatch eder ([06](06-behavior.md));
   5. commit eder.
3. İçindeki her lifecycle değeri bir savepoint'tir.
4. Mount ve unmount sadece maintenance'ta olur. Bu yüzden bir handler değeri bir thing'i kaldırsa da o event'in built-in'leri eski ağaç üzerinde çalışır ([06](06-behavior.md)).

### 8.2 Var olma

Bir X thing'i için, maintenance onu mount etmeden önce sırasıyla:
1. X `structure.each` taşıyorsa source'u değerlendirilir ve her item için bir copy düşünülür (§9). Aşağıdaki adımlar her copy için ayrı çalışır.
2. X bir instance ise argument'ları instance'ın site'ında değerlendirilir ve parameter'lara bağlanır ([03](03-things.md) §4.2). X'in kendi declaration'ları henüz yoktur; argument'lar onları okuyamaz (D3004).
3. X'in `existence.mounted` leaf'i precedence ile çözülür ([03](03-things.md) §11). Template root'un satırı template scope'unda, argument'lar bağlandıktan sonra değerlendirilir. Scope'u her property değerininki gibidir ([05](05-expressions-types-functions.md) §6.1): X'in kendi `structure.each` alias'ları, atalarının `structure.each` alias'ları ve declaration'ları, template root'un satırında da template'in parameter'ları görünür. Sadece X'in kendi declaration'ları, `self` ve X'e ya da bir descendant'ına çözülen bir `@name` okunamaz, çünkü değerlendirme sırasında henüz yoktur (D3004, [schema/01](schema/01-geometry-layout.md) E3).
4. X sadece değer `true` ise ve recursion (§8.6) ile derinlik (§8.7) sınırlarını aşmıyorsa mount edilir. İkisini birden aşan thing iki kodu da alır.
5. `existence.mounted` değerlendirilemezse yapı olduğu gibi kalır: mount'lu X mount'lu, mount'suz X mount'suz kalır ve neden bildirilir. Bir `structure.each` source'u değerlendirilemezse mevcut copy'ler kalır; ilk değerlendirmede hiç copy oluşmaz.

Bir screen root'u, destination'ı stack'te ya da overlay layer'ı açık olduğu sürece mount'ludur (D3012, §10).

### 8.3 Mount sırası

X'i mount etmek, running package'ın bir sonraki mount sıra numarasını alır ([schema/01](schema/01-geometry-layout.md), overlay stack). Sonra sırasıyla:
1. **Parameter'lar** bağlanır. Bir screen'in parameter'ları `navigate` ya da `open` record'undan veya route'tan gelir ([03](03-things.md) §12).
2. **Source'lar.** `data.binding` entry'leri entry sırasıyla source cell'i olur. İlk durumları [04](04-state-data-contract.md)'tedir.
3. **State'ler.** `state.local` entry'leri entry sırasıyla başlar:
   1. persistence'ı olan bir state, core'un persistence store'undaki değeri decode olur ve type'ına uyarsa onu alır ([04](04-state-data-contract.md) §3.3; store launch snapshot'ıyla başlar ve core'un yazımlarıyla güncellenir). Uymazsa default kullanılır ve R7009 verilir.
   2. Diğerlerinde default şimdi değerlendirilir. Parameter'ları, source'ları ve önceki state'leri okuyabilir.
   3. Default değerlendirilemezse state type'ının zero value'sunu alır ([05](05-expressions-types-functions.md)). Zero value yoksa X mount edilmez, oluşturduğu cell'ler atılır ve R7013 verilir.

   `state.history` stack'leri boş başlar ([04](04-state-data-contract.md)). Derived state'ler ve property'ler lazy'dir (§5.3).
4. **`lifecycle.create`** değerleri çalışır.
5. **Yüklemeler.** Status'ü `loading` olan her source'un ilk yüklemesi, argument'ları şimdi değerlendirilerek, entry sırasıyla kuyruğa girer ([04](04-state-data-contract.md)).
6. **Child'lar.** Child sırasıyla her child için §8.2, sonra mount edilen her child için bu adımlar. Bir instance'ın child'ları template root'un child'larıdır; fill thing'ler placeholder'larının altında mount edilir ([03](03-things.md) §7).
7. **`lifecycle.mount`** değerleri çalışır.

Sonuçlar:
- `create` parent'ta child'lardan önce, `mount` child'larda parent'tan önce çalışır.
- Bir lifecycle key'i iki layer'da da varsa önce template layer'ınki çalışır ([03](03-things.md) §5).
- X'in zaten tutan rising-edge watcher'ları bir sonraki check point'te pending olur (§6.2).

### 8.4 Unmount sırası

Kaldırılan alt ağaç post-order'da işlenir: child'lar parent'larından önce, kardeşler child sırasıyla. Her X için sırasıyla:
1. **Timer'lar.** X'in sahip olduğu timer'lar `cancelled` olur; subscriber'ları bir follow-up task'ta `network.response` alır (§3.3). X'in bekleyen `debounce` ve `throttle` run'ları atılır ([06](06-behavior.md)).
2. **Source'lar.** X'in source'ları cancel edilir: uçuştaki yüklemeler abort edilir, overlay'ler atılır ([04](04-state-data-contract.md)).
3. **Ayırma.** X'in watcher'ları, handle subscription'ları (`network.stream(…)`, `network.response(…)`) ve `events.listen.*` listener'ları ayrılır.
4. **Lifecycle.** X son layout'ta on screen idiyse `lifecycle.disappear`, sonra `lifecycle.destroy` çalışır:
   - bu maintenance transaction'ında unmount edilen thing'lerin state'lerine yapılan yazımlar atılır;
   - diğer yazımlar ve effect'ler uygulanır;
   - bir `emit`, mount'lu kalan ancestor'lar boyunca dispatch edilir ([06](06-behavior.md)).
5. **Kaldırma.** X ağaçtan ve id index'inden çıkar. State'leri, history stack'i ve visibility override'ı atılır. X'i gösteren thing değerleri detached olur (§8.5).
6. **Ghost.** Alt ağacın kökünün exit'i aktifse yerinde bir ghost kalır ([schema/05](schema/05-motion-responsive-system-structure.md)).

Kurallar:
- Unmount contract action ve system request handle'larını hiçbir zaman cancel etmez. Bunlar tamamlanır; teslimleri o an subscribe olan thing'lere gider ([06](06-behavior.md)).
- Focus'taki thing'in ya da bir pointer capture'ının hedefinin unmount olmasının sonucu [06](06-behavior.md)'dadır.

### 8.5 Detached thing'ler

1. Unmount olmuş bir thing'i gösteren thing değeri **detached**'tır ve sadece kendisine eşittir.
2. `@name`, `@name[k…]` ve `@{…}` hiçbir zaman detached bir thing döndürmez; `none` döndürür ([05](05-expressions-types-functions.md)).
3. Detached bir thing üzerinden bir capability okuması ya da bir space, R7011 ile başarısız olur.
4. `focus`, `scroll`, `show` ya da `hide` hedefi olarak etkisizdir (R7104, [06](06-behavior.md)).

### 8.6 Recursion sınırı

Ancestor zincirinde, kendisi de sayılınca, aynı template'in RECURSION_DEPTH'ten fazla instance'ını oluşturacak bir instance mount edilmez ve R7204 verilir ([03](03-things.md) §10).

### 8.7 Derinlik sınırı

Bir screen ya da layer root'u 0 derinliğindedir, her child parent'ından bir derindir. Derinliği THING_DEPTH'i geçecek bir thing mount edilmez ve R7214 verilir; child'ları da mount edilmez. Böylece layout, boya ve isabet testi her zaman sınırlı bir ağaçta çalışır.

## 9. Keyed `structure.each` reconciliation

1. Source her yeniden değerlendirildiğinde item'ların key'leri hesaplanır ([03](03-things.md) §8.3). Key'ler derin eşitlikle karşılaştırılır.
2. Bir key source'ta daha önce geçtiyse sonraki item mount edilmez ve R7003 verilir.
3. Copy'ler item'lara key ile eşlenir:
   - key'i kalan bir copy state'ini korur; item ve index cell'leri güncellenir;
   - sıranın değişmesi copy'leri taşır, yeniden mount etmez;
   - yeni bir key için bir copy yeni sıradaki yerinde mount edilir (§8.2, §8.3);
   - key'i giden bir copy unmount edilir (§8.4).
4. Sonuçta copy'ler source sırasındadır. Bir map source'unda sıra insertion sırası, key map key'idir.
5. **Key rename.** Şunların ikisi de tutuyorsa bir copy yeni key'iyle ve state'iyle kalır:
   - `each` source ifadesi bir lvalue path'idir: bir state, source ya da parameter path'i (`$messages.value` gibi);
   - o path'in değeri aynı task'ta bir key rename kaydetmiştir ([06](06-behavior.md)).

   Aksi halde değişen bir key, bir kaldırma artı bir eklemedir. Bir rename, aynı task'ta source'tan kaldırılmış bir item'ın key'ine yapılırsa yeniden adlandırılan copy o key'i state'iyle alır; kaldırılan item'ın copy'si unmount edilir.
6. Source değerlendirilemezse copy'ler olduğu gibi kalır (§8.2).
7. Kalan bir copy'nin item'ı değişince onu okuyan node'lar yeniden hesaplanır. Lifecycle event'i oluşmaz.

`pages/todos.dsn`; `Todo`, `types.dsn`'de `key id` ile declare edilmiş ve `id: text`, `title: text` alanları olan bir type'tır:

```
page todos

thing todos
  layout.flow: vertical
  state.local: { $items: list<Todo> = [] }
  structure.screen: true

  thing row
    content.text.value: $todo.title
    interaction.pointer.double-click: set $editing = true
    state.local: { $editing = false }
    structure.each: $items as $todo
```

- `set $items = reverse($items)` row'ları taşır; her row `$editing`'ini korur.
- Bir item'ı `$items`'tan çıkaran bir action sadece o row'u unmount eder.
- `set $items[id: "a"].id = "b"` bir key rename'dir. Source ifadesi `$items` bir lvalue path'i olduğundan row, `"b"` key'iyle ve state'iyle kalır.

## 10. Layer stack ve navigation

### 10.1 Layer stack

1. Her running package'ın bir layer stack'i vardır. En altta **destination stack** durur. Onun üstünde `open` ile açılmış **overlay layer**'lar açılış sırasıyla durur.
2. Bir destination bir screen'dir: mount'lu root'u ve argument'larıyla. Aynı screen stack'te birden çok kez bulunabilir; her biri bağımsız bir mount'tur.
3. En üst destination dışındaki destination'lar **covered**'dır. Mount'lu kalır ve çalışırlar: state'leri, source'ları, timer'ları, watcher'ları ve subscription'ları sürer. Layout, paint, hit-testing, focus ve semantics için görünmez sayılırlar; layout readout'ları son değerlerini tutar ve thing'leri on screen değildir.
4. **En üst layer**, son açılan overlay layer'dır; hiç overlay yoksa en üst destination'dır.
5. `navigation.history` destination stack'idir, alttan üste; overlay layer'lar ona girmez ([schema/04](schema/04-state-logic-data.md)).

### 10.2 Boyama ve input

1. Layer'lar alttan üste şu sırayla boyanır: en üst destination, sonra her overlay layer açılış sırasıyla. Bir layer içindeki normal Thing sırası [schema/01](schema/01-geometry-layout.md)'dedir. I3'ün iki touch seçim tutamacı kendi sahne layer'ının normal içeriğinden sonra ortak etkileşim katmanında boyanır; üst destination/overlay layer'ının önüne geçmez. Bu yardımcı katman yeni bir destination, mount veya tasarlanmış Thing değildir ([schema/02](schema/02-appearance-content.md) PA9–PA10).
2. Bir navigation geçişi süresince iki destination da boyanır. Push ve replace'te gelen, çıkanın üstünde; pop'ta çıkan, gelenin üstünde boyanır. Replace'te ve pop'ta çıkan screen unmount olduğu için bir ghost olarak boyanır. Sadece gelen input alır. Geçişin ne zaman ve nasıl oynadığı [schema/04](schema/04-state-logic-data.md) N4–N6'dadır.
3. Pointer ve keyboard input'u sadece en üst layer'a gider. Hit-testing ve key routing [06](06-behavior.md)'dadır.

### 10.3 `navigate`

`navigate` commit'te bir core effect'tir (§4.2). Uygulanırken önce bütün overlay layer'ları, en üsttekinden başlayarak kapatır (§10.4). Sonra:

| Biçim | Etkisi |
|---|---|
| `navigate S { … }` | S push edilir. S'nin root'u, record'daki argument'larla, sonraki maintenance'ta mount edilir. Önceki en üst destination covered olur. |
| `navigate S { … } replace` | S mount edilir, sonra eski en üst destination unmount edilir. |
| `navigate back` | En üst destination unmount edilir; altındaki uncovered olur. Tek destination kaldıysa stack değişmez. |

1. `navigation.history` aynı maintenance'ta güncellenir.
2. Stack'te DESTINATIONS kadar destination varken bir push, en alttaki destination'ı unmount eder ve stack'ten çıkarır (R7210).
3. Record'un check edilmesi ve argument'ların kuralları [03](03-things.md) §12'dedir.

### 10.4 `open` ve `close`

1. `open S { … }`, commit'te, root'u S olan yeni bir overlay layer'ı açar. Root sonraki maintenance'ta mount edilir.
2. OVERLAY_LAYERS kadar overlay layer açıkken `open` yok sayılır (R7212).
3. `close`, commit'te, `self`'i içeren overlay layer'ı ve onun üstündeki bütün layer'ları, en üsttekinden başlayarak kapatır. Bir layer'ı hedefleyen birden çok `close` onu bir kez kapatır. `self` bir overlay layer'da değilse `close` hiçbir şey yapmaz (R7105).
4. Kapanan bir layer'ın root'u sonraki maintenance'ta unmount edilir; exit'i ghost'ta oynar ([schema/05](schema/05-motion-responsive-system-structure.md)).
5. `open url` bir shell effect'idir ([06](06-behavior.md), [09](09-engine-publish-security.md)).
6. Layer değişikliklerinde focus'un nereye gittiği [06](06-behavior.md)'dadır.

### 10.5 Deep link'ler ve `navigation.back`

1. Çalışırken gelen bir link bir input task'ıdır ve gesture chain değildir.
2. Eşleşen route'un screen'i, route'tan gelen argument'larla, `navigate S { … }` gibi push edilir; açık overlay layer'lar kapanır. Eşleşme kuralları [schema/04](schema/04-state-logic-data.md) N1–N2'dedir.
3. Eşleşme yoksa link yok sayılır (R7101).
4. Launch'taki link §11'dedir.
5. Adres taşımayan `navigation.back` event'inin varsayılanı (en üst overlay layer'ı kapatmak, yoksa en üst destination'ı pop etmek, yoksa isteği platforma bırakmak) [06](06-behavior.md)'dadır. Bu bölümdeki `close` ve `navigate back` etkilerini kullanır. Hedef adres taşıyan tarayıcı Back'i [schema/04](schema/04-state-logic-data.md) B3'e göre önceki mount'a döner veya adresten yeniden kurar.

### 10.6 Örnek

`pages/drafts.dsn`:

```
page drafts

thing drafts
  layout.flow: vertical
  navigation.route: "/drafts"
  structure.screen: true

  thing clear
    label: "Delete all"
    events.on.press: open confirm-clear
    structure.instance: button
```

`pages/confirm-clear.dsn`; `deleteDrafts` contract'ta bir `action` üyesidir:

```
page confirm-clear

thing confirm-clear
  layout.flow: vertical
  layout.distribution.gap: 12
  layout.distribution.padding: 24
  appearance.fill.color: #FFFFFF
  accessibility.role: dialog
  structure.screen: true

  thing message
    content.text.value: "Delete every draft?"

  thing keep
    label: "Keep"
    events.on.press: close
    structure.instance: button

  thing delete
    label: "Delete"
    events.on.press: [
      invoke deleteDrafts(),
      close,
    ]
    structure.instance: button
```

`delete`'e basılınca:
1. Input task'ında `button` template'inin `emit press`'i, sonra instance'ın `events.on.press` değeri çalışır. `invoke` `pending` bir handle oluşturur; `close` effect'i kuyruğa girer. Transaction commit edilir.
2. Check point: layer stack kirlidir. Maintenance `confirm-clear` layer'ını kapatır ve root'unu post-order'da unmount eder.
3. Task sonunda `deleteDrafts` request'i shell'e gider. Focus `drafts`'taki `clear`'a döner ([06](06-behavior.md)).
4. Response daha sonra ayrı bir response task'ı olarak gelir. `confirm-clear`'ın unmount'u handle'ı cancel etmez.

## 11. Launch

1. `load`'dan sonraki ilk message `launch`'tır. Alanları [09](09-engine-publish-security.md) §4.3'tedir.
2. Launch task'ı sırasıyla:
   1. environment readout'larını launch environment'ından başlatır. `responsive.input.modality`'nin ilk değeri oradan gelir. `interaction.pointer.position` `none`'dır ve hiçbir thing focus'ta değildir.
   2. `uid` üretecini seed ile başlatır (§14).
   3. Initial transaction'ı olarak tek bir maintenance'ta destination stack'ini kurar ve mount eder:
      - link yoksa: entry screen, argument'sız ([03](03-things.md) §13);
      - link bir route'la eşleşirse: entry screen ve üstünde eşleşen screen, route'tan gelen argument'larla; eşleşen screen entry'nin kendisiyse sadece o;
      - link eşleşmezse: entry screen, ve R7101.
3. Launch'ta kurulan stack navigation geçişi oynamaz ve root'larının enter'ı oynamaz ([schema/04](schema/04-state-logic-data.md) N5, [schema/05](schema/05-motion-responsive-system-structure.md)).
4. Persistence değerleri sadece core'un store'undan okunur; store launch snapshot'ıyla başlar, bu yüzden mount senkron çalışır. Yazımlar commit'te storage request'leri olarak gider ([04](04-state-data-contract.md)).
5. Launch task'ı gesture chain değildir. Autofocus ilk layout task'ında uygulanır ([06](06-behavior.md)).

## 12. Environment task'ları

1. Her `environment` message'ı bir task'tır ve gesture chain değildir. Message tam bir environment taşır ([09](09-engine-publish-security.md)); task sadece değişen alanları yazar.
2. Initial transaction değerleri hiçbir handler çalıştırmadan yazar. Suspension değiştiyse ardından `lifecycle.suspend` (başlarken `start`, dönerken `end` filtresiyle) bu key'i taşıyan her mount'lu thing'de tree pre-order'da çalışır; bir thing'de önce template layer'ınki ([06](06-behavior.md)). Sonra task settle olur.
3. Pencerenin focus'u kaybetmesinin input'a etkileri (capture'ın iptali, basılı tuşların temizlenmesi) [06](06-behavior.md)'dadır.
4. Uygulama suspend'deyken shell tick göndermeyebilir. Döndükten sonraki ilk tick'te gecikmiş her timer bir kez çalışır; bir `every` timer'ı §3.5'teki gibi tek bir run yapar.
5. Viewport boyutunu, density'yi ya da direction'ı değiştiren bir frame'de frame leaf'lerinin motion'ı oynamaz ([schema/05](schema/05-motion-responsive-system-structure.md)).
6. **Platform ayarları.** Environment message'ı işletim sisteminin kullanıcı ayarlarını da taşır. Task onları diğer değerler gibi, handler çalıştırmadan yazar; değişen bir ayar bir sonraki kullanımında geçerli olur. Alanları ve fallback sabitleri §17'dedir.

## 13. Embedded package'lar

1. `structure.package` taşıyan bir thing, kendi running package'ı olan bir sub-engine çalıştırır. Sub-engine'in kendi thing ağacı, layer stack'i, timer'ları, handle sayacı ve §16'daki sınırları vardır.
2. Sub-engine host'un tick'lerini, clock'unu ve platform ayarlarını (§17) kullanır. `uid` seed'i, sub-engine oluşturulduğu anda host üretecinin bir sonraki çıktısıdır.
3. Sub-engine'in frame'i (timer'ları, response'ları, motion'ı, layout'u ve paint'i) host frame'inde, host'un layout phase'inden sonra ve host'un paint'inden önce çalışır (§2.2). Viewport'u host thing'inin laid-out box'ıdır.
4. Host'un sub-engine'e ilettiği input'lar, host'un input task'ı içinde birer sub-engine task'ı olarak çalışır ([08](08-document-editor.md)).
5. Sub-engine'den host'a giden bildirimler (`structure.package.invoked` ve `structure.package.requested` event'leri ve `.diagnostics` güncellemeleri) host'un bir sonraki frame'inin başında birer task olarak çalışır (§2.2).
6. Gömme derinliği en çok EMBED_DEPTH'tir. Daha derin bir `structure.package` hiçbir şey göstermez (R7213).
7. Input iletimi, focus, izolasyon, persistence ve preview [08](08-document-editor.md)'dedir.

## 14. Determinizm

1. **Girdiler.** Message akışı tek girdidir. Aynı package hash'i, engine version'ı, `bindings.json` ve message akışı için şunlar her platformda bit bit aynıdır: state, Frame'ler, semantics diff'leri, shell request'leri ve diagnostic'ler.
2. **Thread.** Core tek thread'de çalışır. Her running package kendi struct'ıdır ve global state yoktur.
3. **Saat.** `now()` §5.6'daki gibidir. Motion inject edilen saati okur ([schema/05](schema/05-motion-responsive-system-structure.md)). Tuş auto-repeat'leri ve platform ayarları (§17) akıştan gelir ve birebir replay edilir.
4. **Birleştirme** core'da, kayıtlı akışın sabit bir noktasında yapılır (§2.2). Replay'ler bu yüzden birebirdir.
5. **`uid()`.** Algoritma SplitMix64'tür; ilk state launch seed'idir. Her çağrı sonraki çıktıyı 16 küçük harfli, sıfırla doldurulmuş hex rakamı olarak döndürür. Bütün aritmetik mod 2^64'tür:

   ```
   state = state + 0x9E3779B97F4A7C15
   z = state
   z = (z xor (z >> 30)) * 0xBF58476D1CE4E5B9
   z = (z xor (z >> 27)) * 0x94D049BB133111EB
   return z xor (z >> 31)
   ```

   `uid()` sadece reaktif olmayan pozisyonlarda çağrılabilir (D2508, [05](05-expressions-types-functions.md)); çağrılar bu yüzden action ve mount sırasıyla olur.
6. **Handle id'leri.** Bir handle'ın `id`'si `"h"` ile running package'ın handle sayacının birleşimidir. Sayaç 1'den başlar ve timer'lar dahil oluşturulan her handle'ı sayar. Handle'lar `uid` akışından çekmez.
7. **Sayılar.**
   - IEEE-754 binary64 ve round-half-to-even kullanılır; fused multiply-add, flush-to-zero ve extended precision kullanılmaz.
   - Operand'lar yazıldıkları sırayla değerlendirilir ve yeniden gruplanmaz.
   - Her aritmetik işlemden sonra `-0` `+0` olur.
   - Sonlu olmayan bir sonuç R7004'tür; değerler hiçbir zaman NaN ya da sonsuz tutmaz.
   - Engine'in kendi libm'i ve sayı yazdırması engine version'ının parçasıdır. Sayılar en kısa round-trip biçimiyle yazdırılır.
   - Layout ve paint aynı kurallara uyar.
8. **Koleksiyonlar.** Map'ler insertion sırasını korur ve sort'lar stable'dır. Hiçbir şey hash sırasıyla dolaşılmaz.
9. **Text.** Text girdiği her yerde NFC'ye normalize edilir: literal'ler ([01](01-syntax.md)), input, response'lar, clipboard ve dosya adları. Text'ler code point ile karşılaştırılır. Grapheme segmentasyonu, satır kırma ve bidi, engine'in sabitlediği Unicode version'ını kullanır (§14 madde 10).
10. **Engine version verisi.** Bu madde engine version verisinin tek sahibidir. Unicode, CLDR alt kümesi, IANA time-zone veritabanı (tzdb), CommonMark ve GFM version'ları engine version'ına sabittir. **Engine 1.0:** Unicode 16.0.0, CLDR 46 (Unicode 16.0 üzerine kurulu), tzdb 2025b, CommonMark 0.31.2, GFM 0.29. Bir engine minor'ü onları `since` ile günceller; bunlar major'ün sabitleri değildir ([09](09-engine-publish-security.md) §8.2).
11. **Locale ve zone.** Environment bir BCP 47 locale'i ve bir IANA zone adı verir.
    - Formatlama locale'i her zaman environment'ın locale'idir. Mode'lar generic'tir: ayrılmış bir `locale` ekseni yoktur ve hiçbir mode formatlamayı değiştirmez ([04](04-state-data-contract.md) §7.3).
    - Engine'in CLDR verisinde bulunmayan bir locale, veri bulunana kadar sondaki subtag'lerini düşürür ve sonunda `en` olur. Bu sadece formatlama verisinin aranmasıdır; mode eşleşmesinde BCP 47 prefix fallback'i yoktur ([05](05-expressions-types-functions.md) §14.6).
    - Bilinmeyen bir zone UTC'dir ([05](05-expressions-types-functions.md)).
12. **Font'lar.** Core text'i sadece package font'ları, dependency font'ları ve BUNDLED_FONTS ile şekillendirir. Platform font'ları hiç kullanılmaz ([02](02-package.md), [schema/02](schema/02-appearance-content.md)).

## 15. Runtime hataları

1. Bir runtime hatasının etkisi hatanın yerine bağlıdır:

   | Hata nerede | Etki |
   |---|---|
   | bir property değeri | Leaf bu değerlendirme için schema default'unu alır ve daha zayıf bir kaynağa düşmez ([03](03-things.md) §11.2). Girdileri değişince yeniden değerlendirilir. |
   | bir instance argument'ı, bir derived state | Değer başarısızdır: onu okuyan her şey aynı nedenle başarısız olur. Okuyan bir property default'unu alır, okuyan bir savepoint geri alınır. Bir yeniden hesaplama başarılı olana kadar sürer. |
   | bir `state.local` default'u | Zero value; zero value yoksa thing mount edilmez (§8.3, R7013). |
   | `existence.mounted`, bir `structure.each` source'u | Yapı olduğu gibi kalır (§8.2). |
   | bir `logic.when` test'i | Watcher tetiklenmez; baseline değişmez (§6.3). |
   | bir `data.binding` argument'ı | Source mevcut isteğini ve değerini korur. |
   | bir handle key'inin `$h`'si | O teslimde o subscription hiçbir handle'a bağlı değildir. |
   | bir handler değeri, watcher değeri, handle teslimindeki değer ya da deferred body, guard koşulları dahil | Savepoint geri alınır (§4.3). |
   | bir data source yüklemesi | Source'un status'ü `error` olur; error kind'ları [04](04-state-data-contract.md)'tedir. |
   | bir contract action ya da system request | Handle'ın status'ü `error` olur ([06](06-behavior.md)). |
   | bir sınır | §16'daki gibi. |
   | package'ın yüklenmesi | Önceki version çalışır (R7401, [09](09-engine-publish-security.md)). |

2. Mount edilemeyen bir screen root'unun destination'ı stack'te kalır ve boş boyanır.
3. Son kullanıcı sadece tasarlanmış status'leri ve default'ları görür.
4. Her runtime hatası bir R kodu ve neden ile bildirilir. R kodları publish'i ya da başka hiçbir şeyi engellemez. Runtime diagnostic'inin alanları, teslimi ve bastırılması [10](10-diagnostics.md)'dadır.
5. Check hatası olan satırların ve hole'ların editor'deki davranışı [08](08-document-editor.md)'dedir. Yayınlanmış bir package check hatası taşımaz ([09](09-engine-publish-security.md)).

## 16. Sınırlar

Bu sınırlar engine sabitleridir (§17); language major 1 içinde değişmez. Her embedded sub-engine kendi sınırlarını taşır.

| Sınır | Değer | Aşılınca |
|---|---|---|
| RECURSION_DEPTH: bir ancestor zincirinde aynı template'in instance'ları | 64 | instance mount edilmez (R7204) |
| THING_DEPTH: bir thing'in thing ağacındaki derinliği (§8.7) | 256 | thing mount edilmez (R7214) |
| FOLLOW_UP_TRANSACTIONS: bir task'ın follow-up transaction'ları | 100 | §3.4 (R7202) |
| EMIT_DEPTH: emit derinliği | 32 | emit atılır, değer devam eder (R7203, [06](06-behavior.md)) |
| TASK_STEPS: bir task'ın VM adımları | 10,000,000 | çalışan savepoint geri alınır; task'ın kalan handler değerleri, watcher run'ları ve deferred body'leri atlanır; maintenance tamamlanır ama lifecycle değerlerini çalıştırmaz; built-in'ler çalışır (R7201) |
| EVALUATION_STEPS: transaction dışındaki bir değerlendirmenin VM adımları | 10,000,000 | değerlendirme başarısız olur (§15, R7201) |
| EVERY_MIN: `every` aralığı | en az 16 ms | aralık 16 ms'ye yükseltilir |
| ACTIVE_TIMERS: bir running package'ın aktif timer'ları | 4,096 | timer'ı oluşturan action başarısız olur, savepoint'i geri alınır (R7209) |
| OPEN_HANDLES: terminal olmayan contract action ve system request handle'ları | 64 | handle bir follow-up task'ta `network` kind'ıyla başarısız olur (R7208); data yüklemeleri sayılmaz |
| OVERLAY_LAYERS: açık overlay layer'lar | 16 | `open` yok sayılır (R7212) |
| DESTINATIONS: destination stack'i | 64 | en alttaki destination unmount edilir ve çıkarılır (R7210) |
| HISTORY_STEPS: bir history stack'inin step'leri | 100 | en eski step atılır ([04](04-state-data-contract.md)) |
| PERSISTENCE_QUOTA: package başına, cihaz başına persistence | 1,048,576 byte; her saklı entry için 32 byte'lık adres artı blob'un byte uzunluğu sayılır | bellekteki state yeni değeri tutar, saklı değer eski kalır (R7207) |
| COLLECTION_ENTRIES: bir list ya da map'in entry'leri | 1,000,000 | R7007 |
| TEXT_CODE_POINTS: bir text'in code point'leri | 16,000,000 | R7007 |
| LIVE_CELLS: bir running package'ın live state'i | 100,000,000 cell | commit eden transaction geri alınır (R7206) |
| VALUE_NESTING: runtime değerlerinin ve JSON'un iç içeliği | 256 | R7008; bir response için `shape` kind'ıyla `error` |
| SOURCE_NESTING: kaynak metinde iç içelik (ifadeler, thing'ler) | 128 | D0009 |
| RESPONSE_SIZE: tek bir response ya da chunk | 16,777,216 byte | `network` kind'ıyla `error` (R7303) |
| DIAGNOSTICS_PER_FRAME: bir frame'deki runtime diagnostic'leri | 100 | R7211 ([10](10-diagnostics.md)) |
| EMBED_DEPTH: `structure.package` ve iç içe canvas (`expand`) iç içeliği | 4 | daha derin package hiçbir şey göstermez (R7213) |

**Cell sayımı.** Bir scalar 1 cell'dir. Bir text 1 artı code point sayısıdır. Bir list, map ya da record 1 artı elemanlarının cell'leridir; map key'leri text olarak sayılır. `any` içinde tutulan bir record map gibi sayılır. Bir `expr` değeri, [08](08-document-editor.md) §2.3–§2.6'daki alanlarının record'u gibi sayılır. Live state şunların toplamıdır:
- mount'lu her state cell'i; bir `bind` parameter'ının kendi cell'i ([03](03-things.md) §4.3 madde 7) de bir state cell'idir;
- her source'un base'i ve overlay'leri;
- referans verilen her handle'ın `result`'ı ve `last`'ı.

İki cell'de tutulan bir değer iki kez sayılır. Core toplamları artımlı tutar ve her commit'te denetler.

## 17. Engine sabitleri

1. Aşağıdaki `Sabit | Değer` tablosu language major 1'in tek sabit tablosudur; §16'daki sınırlar da ona dahildir. Diğer bölümler sabitleri adıyla anar.
2. Sabitler major içinde değişmez. Tekil düzeltme: [18 Ekim 2026 metin seçimi kararı ve cihaz geri bildirimi](../founder-questions.md) kapsamında `TOUCH_SELECTION_HANDLE` 12, `TOUCH_SELECTION_TARGET` 44 viewport px'tir; MULTI_CLICK'in touch konum toleransı 22 viewport px olarak ayrılmış, `SLOP_TEXT_CARET` 10 viewport px olarak eklenmiştir. Bu kapalı liste diğer sabitler veya sonraki değişiklikler için istisna oluşturmaz. Madde 3'teki fallback'ler dışında hiçbir sabitin yerini bir shell ya da platform ayarı almaz. Kurucunun 30 Ekim onayıyla macOS'un zaten tanıdığı swipe ayrı native sistem girdisidir ([06 §5.10](06-behavior.md#510-diğer-pointer-inputu)); ham touch için SWIPE sabitinin yerine bir platform eşiği geçirilmez.
3. **Fallback'ler.** MULTI_CLICK'in süresi, CARET_BLINK ve WHEEL_LINE, işletim sisteminin kullanıcı ayarlarının sadece fallback'idir. Environment bir ayarı taşıyorsa engine onu, taşımıyorsa sabiti kullanır. Diğer bölümlerde bu sabitlerin adı, ayar geldiyse ayarın değeri demektir.
4. **Platform ayarları.** Environment message'ı `desen::Environment`'ın alanlarına ek olarak şu alanları taşır ([09](09-engine-publish-security.md) §4.5). Web shell tarayıcının, native shell'ler işletim sisteminin açtığı değerleri gönderir; shell'in okuyamadığı bir ayar `none`'dır.

   ```text
   { multi-click: f64?, key-repeat: { delay: f64, interval: f64 }?,
     caret-blink: f64?, scroll-line: f64? }
   ```

   | Alan | Anlamı | Fallback |
   |---|---|---|
   | `multi-click` | çift tıklama aralığı, ms: bir press'in öncekinin click sayımına girebileceği en uzun ara | MULTI_CLICK'in 500 ms'si |
   | `key-repeat` | tuş tekrarının ilk gecikmesi ve aralığı, ms | yok |
   | `caret-blink` | caret'in bir açık ya da bir kapalı evresi, ms | CARET_BLINK |
   | `scroll-line` | bir wheel satırının uzunluğu, mantıksal px | WHEEL_LINE |

   - `caret-blink` d iken caret d açık, d kapalı yanar ve her düzenlemeden ya da caret hareketinden sonra d açık kalır. `0` iken caret yanıp sönmez, sürekli yanar. Platformun açık ve kapalı evreleri ayrıysa shell ikisinin ortalamasını gönderir; yanıp sönmenin periyodu korunur.
   - `key-repeat`'in fallback'i yoktur: auto-repeat'ler platformun ürettiği `key` input'larıdır ve bu ayara zaten uyar ([06](06-behavior.md) §6.5). Language 1'in built-in'leri kendileri tekrar üretmez; alan core'un kendi üreteceği tekrarlar içindir.
   - Ayarlar tasarıma açık değildir: `desen::Environment`'ın parçası değildir ve readout'ları yoktur. Sadece built-in'ler onları kullanır.
   - Ayarlar mesaj akışıyla geldiği için replay'ler birebirdir (§14). Environment task'ı onları yazar (§12).

| Sabit | Değer |
|---|---|
| SLOP | mouse ve pen için 3 screen px; touch için 10 screen px |
| MULTI_CLICK | sonraki press, öncekinden en çok 500 ms sonra gelir; touch'ta önceki konumdan en çok 22 viewport px, mouse ve pen'de SLOP uzaklığındadır. 500 ms `multi-click`'in fallback'idir (madde 4). Ardışık touch temasları aynı pointer kimliğini taşımak zorunda değildir. |
| SLOP_TEXT_CARET | Touch'ta dikey metin caret'i sürükleme adayı için 10 viewport px hareket sınırı. Yoğunluktan bağımsızdır; diğer claim'lerin SLOP'unu değiştirmez. |
| LONG_PRESS | Kendi hareket eşiğini (touch dikey caret adayında SLOP_TEXT_CARET, diğerlerinde SLOP) geçmeden 500 ms |
| ROTATE_START | 5°: iki temaslı bir rotation'ı başlatan açı değişimi |
| SWIPE | ham tek temaslı touch için baskın eksende en az 30 screen px; baskın eksen diğerinin en az 2 katı; release'te en az 300 screen px/s |
| APPROACH_WINDOW | 100 ms |
| APPROACH_REST | 200 ms |
| TYPEAHEAD_RESET | 500 ms |
| CARET_BLINK | 500 ms açık, 500 ms kapalı; caret her düzenlemeden ya da caret hareketinden sonra 500 ms açık kalır; `caret-blink`'in fallback'i (madde 4) |
| WHEEL_LINE | satır başına 40 px; `scroll-line`'ın fallback'i (madde 4) |
| WHEEL_PAGE | seçilen scroller'ın o eksendeki viewport uzunluğu |
| WHEEL_SEQUENCE_GAP | 150 ms |
| WHEEL_ZOOM | her wheel input'unda zoom × 2^(−wheel.y ÷ 100) |
| SCROLL_KEY_STEP | 40 px |
| SCROLL_PAGE | viewport uzunluğunun %90'ı |
| SCROLL_ANIMATION | 300 ms, `ease-in-out` |
| SNAP_PROXIMITY | viewport uzunluğunun %25'i |
| MOMENTUM | hız her ms'de × 0.998; 10 px/s'nin altında durur |
| OVERSCROLL_BOUNCE | kenarın ötesinde hareket %50 uygulanır, viewport uzunluğunun en çok %25'ine kadar; release'ten sonra 300 ms'de `ease-out` ile geri döner |
| AUTOSCROLL | viewport kenarının 32 screen px içinde ya da ötesinde, 1.2 px/ms × (32 − d) ÷ 32; d kenara uzaklıktır, 0..32'ye clamp edilir |
| SCROLLBAR | inset 2 px; hit şeridi kalınlık + 4 px; en küçük thumb 20 px; son etkinlikten sonra 1000 ms görünür, sonra 200 ms'de solar |
| ROTATE_SHIFT_SNAP | 15° |
| MOVE_KEY_STEP | 1 px |
| MOVE_KEY_STEP_SHIFT | 10 px |
| DRAG_PREVIEW_OPACITY | 0.6 |
| TOUCH_SELECTION_HANDLE | Aralık seçiminin başlangıcında üstte, bitişinde altta 12 viewport px çaplı daireler; thing'in selection renginde ve tam alfa ile. Daireler yoğunluk ve içerik zoom'undan bağımsızdır. Aynı renkteki uç çubukları normal caret'in gerçek ölçülerini ve transform'unu izler. Tutamaç sürüklenirken uçlar birleşince yalnız tek sabit seçim caret'i görünür; tek konumlu seçimde daire yoktur (I3). |
| TOUCH_SELECTION_TARGET | Daire merkezinde 44 viewport px çaplı dokunma alanı. Tek dikey caret için gerçek caret dikdörtgenine yarısı kadar erişim payı; yalnız normal isabet aynı input'u verirse, SLOP_TEXT_CARET'ten sonra sürükleme claim'i (I3). Gerçek owner/ancestor clip'leri ve sahne layer önceliği korunur. Daire dışında metin satırının normal tap'i önceliklidir; kalan kesişmelerde merkeze en yakın uygun uç seçilir. |
| VIRTUALIZATION_MARGIN | her scroll ekseninin iki yanında birer viewport uzunluğu |
| COPY_WAIT | 5 s: bir handle `copy`'sinin handle'ın başarısını bekleyebileceği süre ([06](06-behavior.md)) |
| TYPING_MERGE | 1000 ms: history'de ardışık yazmanın tek step'te birleştiği boşluk ([04](04-state-data-contract.md)) |
| MATERIAL_BLUR | `thin` 10, `regular` 20, `thick` 30 px blur yarıçapı; backdrop saturation çarpanı 1.8; tint yoktur ([schema/02](schema/02-appearance-content.md) PA7) |
| BLUR_SIGMA | Gaussian σ = blur yarıçapı ÷ 2 |
| DASH_PATTERN | `dashed`: kenar kalınlığının 3 katı dash'ler, 2 katı boşluklar |
| DOT_PATTERN | `dotted`: kalınlık çapında yuvarlak noktalar, kalınlık kadar boşluklar |
| SYNTHETIC_OBLIQUE | 12° |
| MITER_LIMIT | 4 |
| MEDIA_RATE | 0.25..4 |
| LAYOUT_PASSES | frame başına 3 layout pass'i (§7) |
| TEST_FRAME | 16 ms: vsync'i olmayan bir host'un tick aralığı (§2.3) |
| BUNDLED_FONTS | aşağıda |
| DEFAULT_ENVIRONMENT | aşağıda |

**BUNDLED_FONTS.** Her engine üç family taşır. Byte'ları her engine version'ı için sabittir; değişmeleri bir engine minor'ü gerektirir ([02](02-package.md) §7.6).
- `sans`: 400, 500, 600 ve 700 weight'leri, her biri upright ve italic.
- `mono`: 400 ve 700 weight'leri, upright.
- `emoji`: tek bir `COLR` version 0 face'i.
- `sans` ve `mono` şu blokları kapsar: Basic Latin, Latin-1 Supplement, Latin Extended-A, Latin Extended-B, Latin Extended Additional, Greek and Coptic, Cyrillic, General Punctuation, Currency Symbols, Letterlike Symbols, Number Forms ve Arrows. `mono` ayrıca Box Drawing ve Block Elements'i kapsar.
- `emoji`, engine'in sabitlediği Unicode version'ının (§14 madde 10) her RGI emoji dizisini kapsar.
- Başka hiçbir yazı sistemi bundle edilmez.

**DEFAULT_ENVIRONMENT.** Ekranı olmayan koşular (headless koşular, testler) ve oradaki eksik environment alanları bu değeri kullanır. Canvas onu doğrudan kullanmaz: `expand`'in eksik environment alanları onu çağıran engine'in environment'ını alır ([08](08-document-editor.md) §9.1 madde 3). `responsive.*` readout'larının default'ları da buradan gelir ([schema/05](schema/05-motion-responsive-system-structure.md)). Type'ı `desen::Environment`'tır ([05](05-expressions-types-functions.md)).

```
{
  viewport: { width: 1280, height: 800, safe-area: { top: 0, right: 0, bottom: 0, left: 0 } },
  density: 1,
  pointer: fine,
  input: { touch: false, hover: true, keyboard: true, modality: pointer },
  platform: { os: linux, shell: web },
  preference: {
    color-scheme: light,
    locale: en,
    direction: ltr,
    time-zone: "UTC",
    reduced-motion: false,
    reduced-transparency: false,
    contrast: standard,
    text-scale: 1,
  },
  window: { focused: true, fullscreen: false },
}
```

Değer canonical biçimde, yapıya göre kırılarak yazılmıştır ([08](08-document-editor.md) §4.5).

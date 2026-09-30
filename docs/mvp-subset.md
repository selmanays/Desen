# MVP: Language subset

Son güncelleme: 2026-09-30

İlk engine'in [playground](../playground.desen/)'u çalıştırmak için gerçeklemesi gereken language 1 alt kümesi. Alt küme iki kaynaktan çıkar: package'ın gerçekten kullandıkları ve onların altında engine'in yapması gerekenler. Kurallar spec'tedir; bu doküman sadece hangilerinin ilk engine'e girdiğini söyler ve section'lara bağlanır. Engine 1.0 yine language 1'in tamamını gerçekler; bu alt küme ilk kabul testinin ([mvp.md](mvp.md)) sınırıdır ve [engineering.md](engineering.md)'deki adımların sırasını izler.

## Tam olanlar ve alt küme olanlar

Properties panel `data.schema`'nın atanabilen her entry'sini listeler ve her satır belgenin her değerini gösterebilir ([mvp.md](mvp.md) Properties panel). Bu yüzden değerin okunduğu, yazıldığı ve kontrol edildiği her şey tamdır:

- **Parser.** [01](language/01-syntax.md)'in bütün grameri; `parse-value` her key'in değerini okur (§7.17).
- **Formatter.** Canonical sıra, metin ve satır kırma ([08](language/08-document-editor.md) §3–§5). `format-value` her değeri yazar; round-trip testi playground dosyalarını kapsar.
- **`data.schema`.** Her entry, `SchemaEntry`'nin bütün alanlarıyla ([schema/00](language/schema/00-model.md) §2) ve bütün domain'lerin satırları; engine kurulurken schema lint (§19).
- **Değer düzeyindeki checker.** `check-value` her key'in type'ını, aralığını ve action ya da declaration biçimini kontrol eder; bir argument'ın type'ı package olmadan bilinmediği için `any` sayılır ([05](language/05-expressions-types-functions.md) §15.9). Function imza tablosu (§15) ve `desen::` type'ları (§4) da tamdır, çünkü bir değere her function çağrısı ve her satırın type'ı yazılabilir.
- **Belge değerleri.** Plain değerler ve `expr` node'ları ([08](language/08-document-editor.md) §2) `any` içinde tutulur ve persistence'la kodlanır ([04](language/04-state-data-contract.md) §3.5).
- **Package belgeleri.** `parse-package` ve `format-package` bir package'ın dosyalarını `desen::Package` değerine ve geri çevirir; `format-package` line map'i de verir ([05](language/05-expressions-types-functions.md) §15.9, [08](language/08-document-editor.md) §1–§6). Dosyanın byte’ları core’a verilmemişse `parse-package` R7005 verir; byte yokluğu boş dosya olmaz. Belge içeriği gerçek byte snapshot’ıdır; opak, byte’sız file belgeye taşınmaz. Asset'ler path'lerinden okunur, içerikleri çözülmez; vendor edilmiş klasörler byte byte korunur. Parse edilmiş dosyaların cache'i yoktur, bu yüzden maliyet okunan ya da yazılan bütün byte'lardır. Checker `desen::Package`'ı, belge node type'larını, `desen::Scope`'u, `desen::Example`'ı ve `desen::CanvasNode`'u tanır.
- **Dosya map’i ve archive.** `archive-files(files, name)` ve `unarchive-files(file)`, mevcut `DSNPKG1` codec’i üzerinden package, asset ve vendor byte’larını taşır ([05](language/05-expressions-types-functions.md) §15.9). İsim açık argument’tır; okunamayan içerik uydurulmaz. Disk aç/kaydet ve package çalıştırma ayrı işlemlerdir.
- **`data.package.files`.** Çalışan package'ın yüklendiği archive'ın entry'leri ([schema/04](language/schema/04-state-logic-data.md)); `parse-package(self.data.package.files).document` package'ın kendi belgesidir. Embedded package'lar bu engine'de çalışmaz.
- **Canvas: `expand`.** Canonical `pages/<page>.dsn#<thing>` veya `templates/<name>.dsn#<name>` identity’siyle bir üst düzey thing’i hiç handler çalıştırmadan açar ve bütün root’ları `list<desen::CanvasNode>` olarak döndürür ([08](language/08-document-editor.md) §9.1–§9.2). Runtime'ı canvas kipinde kullanır; node id’leri kaynak page ve thing’den başlar. Hatalı belgeler §11.1'deki gibi derlenir. Canvas'ta data source'lar açık sample/scope değerleriyle, dependency template'leri de kendi tanımlarıyla açılır. Çalışan package'ın source'ları aşağıdaki HTTP yaşam döngüsünü kullanır; dependency çalıştırma hâlâ kapsam dışıdır. Derlenen belgeler canonical dosyalarının içeriğine ve yazıldıkları hale göre önbelleklenir (aşağıda, checker önbelleği). Canvas'ta `data.package.files` forced değilse `{}`'dir; `data.schema.*` bu engine'in schema'sıdır; global readout'lar sadece `"*"` ile zorlanır. Canvas viewport’u yalnız örnek veya açık scope’tan gelir. Diğer eksik ortam alanları `expand`’i çağıran engine’in ortamından alınır; engine yoksa atanmamış kalır ve okunduğunda R7005 verir; `safe-area`'sını vermeyen bir viewport'un inset'leri sıfırdır. `expand` engine'in environment'ından sadece çiziminin okuduğu readout'lara, her birine ayrı ayrı bağlıdır ([08](language/08-document-editor.md) §9.1 madde 3).
- **Örnekler: `examples`.** `structure.example`'ın record ve list biçimleri vardır ([03](language/03-things.md) §6). Checker list biçimini `desen::Example` record'ları olarak kontrol eder: D3805, D3806 ve her örnek için D3804. `examples(document, root)` bir root'un örneklerinin adlarını verir ([05](language/05-expressions-types-functions.md) §15.9). `expand` `scope.example`'ı alır ve örneği [08](language/08-document-editor.md) §9.1 madde 1'deki gibi çizer: adı root'un adımına eklenir (§6.2 madde 2), argument'ları `scope.arguments`'ın, `states` ve `forced`'u scope'unkilerin altına girer. `set(structure.instance, T)` argument değerlerini T'nin ana örneğinden alır. Bir thing’in `rename`’i ve bir thing’in `move`’u örnek yollarını yeniden yazar; page’in adı değiştiğinde thing ve örnek yolları değişmez (§8.10 madde 5). State ve parameter `rename`'i bu engine'de yoktur, bu yüzden `states` key'lerindeki `$x` ve `arguments` alanları hiç yeniden yazılmaz. Playground açık page’in her bağımsız üst düzey thing’ini, her örneği için bir `expand` ile çizer. Page yerleşimi root’un başlangıç noktasıdır; o root’un örnekleri yan yana dizilir ([08](language/08-document-editor.md) §9.5 madde 1–2, 4) ve her root için tıklanarak seçilebilen bir thing/örnek başlığı gösterilir (§9.5 madde 3).
- **Editor komutları: `run-command`.** Bir `desen::Command`'ı core'un editor modeliyle (MVP 2 B1a) uygular ([05](language/05-expressions-types-functions.md) §15.9, [08](language/08-document-editor.md) §8.1 madde 1, §8.3–§8.4): ikinci bir komut gerçeklemesi yoktur. Bu engine şunları taşır:
  - `open` ve `select` (belge thing'leri ve `none`);
  - `add` her placement'la: `area`, `inside`, `before`, `after`;
  - `set` ve `remove`, bir thing'in argument ve property satırlarında;
  - `move` (thing'ler), `delete` ve `rename` (thing'ler ve page'ler), `create` (`page`, `template`), üst düzey thing için `place` ve ayrı `set-entry`. Screen rolü `set(structure.screen, true)` ile verilir; Template bağımsız `templates/` tanımı olarak yaratılır.

  `page` açık page'in dosyasıdır; sonuç komuttan sonra açık olan page'i verir. `create` ve `rename` adsız verilirse engine'in adını alır ([08](language/08-document-editor.md) §8.7 madde 2).

  `duplicate`, `add-asset`, `fix`, `undo` ve `redo`; `create`'in diğer kind'ları; declaration entry'lerinin, type'ların, contract üyelerinin, collection'ların, sample'ların ve manifest option'larının satırları; canvas node'u ve declaration node'u seçmek reddedilir ve `refusal` bunu söyler. Her komut sonuç belgesinin tamamını kontrol eder; komuttan önceki belge önceki komutta kontrol edilmişse önbellekten gelir (aşağıda).
- **Desen seçenek köprüsü.** `editor-options`, `complete-editor-input`, `begin-value`, `value-options`, `choose-value` ve `finish-value` aynı core seçeneklerini ve typed taslaklarını dilde açar ([08](language/08-document-editor.md) §8.6.1). Record, list, koşul, kapsamlı okuma, operatör ve state action taslağı belge dışında aynı adımlarla tutulur; eski baseline, sunulmayan seçim veya değişmiş source reddedilir. Sonuç komutu yine `run-command` uygular. Köprü bütün ifade/action kurucularının veya H0/H1 kontrollerinin tamamlandığı anlamına gelmez.
- **Değer taslağında okumalar.** Görünen lexical değerler, record alanları, thing capability ağacı ve handler event alanları checker'ın gerçek satır kapsamında seçilir. Koşul dallarında narrowing aynıdır; terminal olmayan receiver sadece navigasyondur. Çağrı ve indeks kurucuları aşağıdaki değer taslağı dilimlerinde yer alır.
- **Değer taslağında operatörler.** Unary `-` ve `not`; aritmetik, karşılaştırma, üyelik, `and`, `or` ve `??` aynı hole ağacından kurulur. `and`/`or` sağ operandı soldaki checker olgularını taşır. Operand tipi henüz kısıtlanmadığında `any` konumundaki literal ve okuma adayları bütün ifadenin gerçek checker kontrolüyle süzülür. İç içe operatörler tasarıma ara değer yazmaz. Bu adım function çağrısı, lambda veya declaration kurucusu değildir.
- **Checker önbelleği.** Checker son kontrol ettiği birkaç belgenin sonucunu tutar; bir komutun sonuç belgesi sonraki komutta ve canvas'ta yeniden kontrol edilmez. Bir belge hem canonical metniyle hem yazıldığı haliyle bulunur: checker ikisini de okur (D6202 belgeyi normal formuyla karşılaştırır, konumlar canonical metindendir). Normal formu olmayan bir node taşıyan belgenin canonical metni yoktur ve önbelleğe girmez. Canvas'ın derlenen belgeleri de böyle bulunur. Sabit schema tipleri, engine type tablosu ve fonksiyon imzaları thread başına bir kez hazırlanır; bu sabit önbellek tasarımın kendi tiplerini veya belge sonuçlarını içermez. Typed değer adaylarının kapsam kontrolleri aynı baseline modelini ve package türlerini paylaşır; her kapsamın checker olguları ve local’leri ayrıdır. Dosya başına, interface graph'ının arkasındaki önbellek ([08](language/08-document-editor.md) §8.1 madde 3) sonra gelir. `run-command`'ın maliyeti önbellekten bağımsızdır ([05](language/05-expressions-types-functions.md) §15.9).
- **İç içe canvas'lar.** Canvas'ta değerlendirilen bir `expand` bir canvas daha açar. En çok EMBED_DEPTH (4) canvas iç içe açılır; daha derin bir `expand` R7213 ile başarısız olur ve o canvas hiçbir şey göstermez ([08](language/08-document-editor.md) §9.1 madde 7, [07](language/07-runtime.md) §16). Playground bu sınıra hiç varmaz: canvas'ta çizilen editor proje açmaz; `empty` örneğinde kendi canvas'ı boştur, `in-use` örneği ise state'indeki küçük örnek projenin screen'ini bir iç canvas'ta çizer (derinlik 2).
- **CLI.** `desen check` ve `desen fmt` ([09](language/09-engine-publish-security.md) §11); playground'da `desen check` error vermez.

Runtime, layout, text, renderer ve shell ise alt kümedir: playground'un kendi `.dsn` dosyalarının kullandıklarını ve canvas'ın çizdiklerini gerçekler. Canvas düzenleme modundadır: açık page’in üst düzey thing’lerini `expand` açar; tasarımın ifadeleri değerlendirilir ama handler'ları, trigger'ları ve lifecycle event'leri hiç çalışmaz ([08](language/08-document-editor.md) §9.1, §9.3). Canvas'ta çizilen package da bu alt kümeyle sınırlıdır.

## Dil yapıları

**Dosya türleri** ([02](language/02-package.md) §3, [01](language/01-syntax.md) §6.2–§6.4):

| Dosya | Kullanılan |
|---|---|
| `package.dsn` | `desen 1` header'ı ([01](language/01-syntax.md) §7.14), `package`, `version`, `engine`, `entry` ([02](language/02-package.md) §5). `uses` ve `renames` yok. |
| `pages/*.dsn` | `page-file`: page başlığı, canvas placements ve sıfır ya da daha çok bağımsız thing ([01](language/01-syntax.md) §6.7). |

`contract.dsn`, `variables/`, `samples/`, `assets/`, `packages/` ve `embedded/` yoktur. Playground `types.dsn` de kullanmaz: type'larını kullandığı yerde satır içinde yazar. `.dsn` gramerleri tam parser'dadır; anlamları MVP dışıdır. MVP 2 `contract.dsn`'nin kontrollerini ekledi (Diagnostics).

**Satırlar.** `thing` satırı ve child'lar, property satırları, sadece instance'larda argument satırları (D3009), yorumlar ve note'lara bağlanmaları ([01](language/01-syntax.md) §3, §6.7). Canonical sıra ve boş satırlar [08](language/08-document-editor.md) §3, §4.1'dedir.

**Key biçimleri** ([01](language/01-syntax.md) §6.12, [06](language/06-behavior.md) §3):
- Kullanılanlar: plain key (leaf, shorthand'li group, alias, mode group, declaration, `structure.each`); argümansız event key (`interaction.pointer.click`, `input.commit`, `lifecycle.mount`); `events.on.<name>`; `logic.when(e, changes)`.
- Runtime'a gerekmeyenler: filtreli event key'leri, `events.capture.*`, `events.listen.*`, rising-edge `logic.when(c)`, handle key'leri.

**Değerler ve ifadeler:**
- Literal'ler: number (`-16` dahil), px length olarak number, `#RRGGBB` color, text ve interpolation (text, number, path, symbol; [05](language/05-expressions-types-functions.md) §11), boolean, `none`, symbol, path değeri (`structure.each`), list, record, noktalı key'li record (`structure.example`) ([01](language/01-syntax.md) §5).
- Declaration değerleri: `state.local`, `state.derived`, `state.persistence` (`key "…"`), default'lu `structure.parameters`, payload'lı `events.custom` ([04](language/04-state-data-contract.md) §1.2). `structure.each` repeat'i `as $a, $b` ve `key e` ile ([03](language/03-things.md) §8).
- İfadeler: `$x`, `self`, `event`, `@name`, `@{e}`; member erişimi, capability okuması ve parametreli readout çağrısı ([05](language/05-expressions-types-functions.md) §6); `m[k]`, `xs[i]`, `x[tree f: v]` (§9); bir ve iki parametreli lambda'lar (§14.4); `+ - *`, `== != >`, `in`, `not in`, `and or not`, `??`, `? :` (§7); subject ve guard `match`, pattern olarak symbol, `a | b`, type test (`expr`) ve `_` (§10); narrowing (§8.5); `any` cast'leri (§12).
- Runtime'a gerekmeyenler: `/`, `< <= >=`, tuple `match`, `var()`, `parent`, `.parent`, `.$x`, copy key'leri, `alias::`, hole, duration, angle, `%` length, `fr`.
- `file` değerleri ([05](language/05-expressions-types-functions.md) §3.6): `name`, `type` ve `size` okunur. Bu engine image çözmez; PNG/JPEG imzalı veya byte’ları bulunmayan bir dosyanın `image` alanını okumak runtime'da R7403'tür.

**Dinamik Thing receiver taslağı.** `<thing id>` bir `text` veya `text?` ifadesiyle `@{…}` kurar ([05](language/05-expressions-types-functions.md) §6.5). `thing?` değer konumunda doğrudan, diğer sonuç türlerinde `read` sorusundan açılır; ardından aynı checker ile capability ve callable seçenekleri gelir. Kimlik yoksa runtime sonucu `none` kalır. Taslak yalnız son `set` ile belgeye yazılır; runtime’ın destek dışı capability sınırı değişmez.

**Let ve Emit taslakları.** `let` adı engine’in `$let<n>` seçimiyle veya typed ad girdisiyle kurulur; sağ tarafın type’ını ve sonraki action item’larının immutable local kapsamını checker belirler. `invoke` yalnız bütün Let sağ tarafında kurulabilir. `emit` adları site ve ancestor declaration’larına, payload’ı gerçek custom event type’ına göre seçilir; descendant event’i emit edilemez. Gerekli payload alanları tasarımcı tarafından yazılır. Ara taslak belgeyi değiştirmez; tamamlanan değer tek `set` olur.

**Handler key taslakları.** Filtre argument’ları schema imzasındaki sırayla literal sabitlerden kurulur; required argument seçilmeden satır oluşmaz. Prefix’lerin custom event ve listener adları checker’ın gerçek çözümünden, handle subscription’ları görünür VAR’lardan gelir. `logic.when` reaktif key kapsamında aynı ifade kurucusunu kullanır; `event` yoktur. `begin-key`, `key-options`, `choose-key`, `finish-key` aynı typed seçim köprüsünü kullanır. Tam key’in satır identity’siyle değer kurulur ve yalnız tek son `set` belgeyi yazar. Bu kurucu runtime’ın destek dışı event veya ifadelerini çalıştırma desteği eklemez; R7403 sınırı korunur.

**Type'lar** ([05](language/05-expressions-types-functions.md) §3–§5): `text`, `number`, `boolean`, `length`, `path`, `time`, `any`, `list<T>`, `map<T>`, `T?`, symbol union, inline record type; engine type'ları `desen::Point`, `desen::Rect`, `desen::SchemaEntry`, `desen::SchemaArgument`, `desen::Diagnostic`, `desen::Package`, `desen::Page`, `desen::Thing`, `desen::CanvasNode` (keyed, `key id`), `desen::Scope`, `desen::Example`, `desen::Command` ve seçenek/taslak kayıtları (§4; [08](language/08-document-editor.md) §1, §8.3, §8.6.1, §9.2).

**Action kelimeleri** ([06](language/06-behavior.md) §2):
- Kullanılanlar: `set` (lvalue adımları `.f`, `[k]`, `[tree f: v]`; olmayan map key'ini yaratır), `let`, `add … to` (list), `remove … from` (map key'i), `emit N` ve `emit N { … }`, `if … then … else …`, action slot'unda guard `match`, action listeleri (boş `[]` kol değeri dahil).
- Runtime'a gerekmeyenler: `toggle`, `increment`, `show`, `hide`, `focus`, `scroll`, `navigate`, `open`, `copy`, `invoke`, `cancel`, `reload`, `undo`, `redo`, action `each`, `after`, `every`, `debounce`, `throttle`, `prevent`, `stop`, `close`.

**Yapı** ([03](language/03-things.md)):
- Template ve instance: `structure.template`, `structure.parameters`, argument'lar, `structure.example` (§2–§4, §6).
- Custom event'ler: template root'un `events.custom`'ı interface'tir, instance `events.on.press` ile tepki verir; template layer önce çalışır (§5, [06](language/06-behavior.md) §4.8).
- `structure.each`: list ve symbol list source'ları, instance üzerinde, keyed (§8).
- `structure.spread` ve property önceliği: açık satır spread'i yener, `none` veren satır spread'e düşer (§9, §11).
- Recursion: `node-view` kendini `structure.each` altında instance eder (§10).
- Tek screen, `entry`'dir (§12–§13).
- Kullanılmayanlar: slot'lar, `bind` parameter'ları, route'lar, `structure.package`.

## MVP2 değer kurucu başlangıcı

Genel Rust editor API'si mevcut komut ve seçenek modelini genişletir: `begin_value`, `Query::ValuePart`, `choose_value`, literal giriş için `complete_value_input` ve son `finish_value`. Record, liste ve koşul taslakları tipli parçalarla kurulur; gerekli alanlar açıkça doldurulur ve belge yalnız tamamlanmış `Command::Set` uygulanınca değişir. Seçenekleri tamamlanabilirlik tanıklarıyla kontrol etmek taslağa değer yazmaz. Lexical okumalar mevcut checker kapsamından gelir; static ve `none` kuralları korunur.

Handler değerleri aynı API ile `set`, boolean `toggle`, açık miktarlı `increment` ve action listesi olarak kurulur. Tasarımcı lexical yazma hedefini seçer; operand hedefin tipine göre aynı değer kurucusuyla sorulur. Readonly hedefler ve geçersiz tamamlamalar gerçek checker ile elenir. Tek action bare yazılır; doğrudan iç içe action listesi sunulmaz. Boş `[]`, D3306 uyarısıyla geçerlidir; açık bir Match kolundaki `[]` bu uyarıyı almaz. Uyarılar seçenek geçerliliğini değiştirmez.

Kontrol taslakları action `if`'ini isteğe bağlı `else` ile; ifade/action `match`'ini subject, tuple veya guard biçiminde kurar. Literal, type-test, wildcard, alternatif ve tuple pattern'leri mevcut checker'ın uyum ve kapsayıcılık kurallarından geçer. Sıralı action'ların yazmaları sonraki scope olgularını aynı checker'da değiştirir. Adlı contract `invoke`'unun required/optional parametreleri contract tiplerinden gelir; handle değeri yalnız gerçek `set`/`let` RHS konumunda yasaldır. `reload` gerçek `data.binding` source declaration'larını seçer. Bu biçimler aynı Desen seçim köprüsünde tek `set` komutuna dönüşür; diğer action ve declaration kurma dilimleri ayrıdır.

Altı declaration değeri aynı taslakta kurulur: `state.local`, `state.derived`, `data.binding`, `structure.parameters`, `state.persistence`, `events.custom`. Ad, tür, başlangıç ifadesi ve contract data üyesinin named argument’ları seçilir. Local başlangıç ifadesi önceki entry’leri gerçek checker kapsamında okur; derived ve binding ifadeleri reaktiftir. Mevcut entry’ler korunarak yeni entry eklenebilir veya adı korunarak değeri yeniden kurulabilir. Type kurucusu built-in ve named türleri, optional/list/map/record/symbol biçimlerini ve contract/system result’larından atomik handle/source türlerini kullanır; sadece mevcut ifade biçimleriyle tamamlanabilen seçimler sunulur. Parameter türünün en başındaki `bind`, sabit default veya defaultsuz parameter, record payload’lı ya da payload’sız event ve gerçek local cell için açık persistence key’i de aynı taslakta seçilir; son komut global checker’dan geçer. Ayrıntı ve sınırlar [declaration dilimindedir](mvp2-declaration-values.md).

Açık `symbol`/`any` değerleri ve konuya göre `match` pattern’ları `<symbol>` → engine adı veya `<name>` girişiyle kurulur. Giriş tek bir symbol literal’idir; kapalı enum’a yeni member eklenmez. Optional ve alias türleri aynı checker kuralını kullanır. Tipi yazılmamış local başlangıcı symbol kabul etmez; açık tür gerekir. Engine’in ürettiği ad mevcut satırın ve kurulmuş parçaların symbol literal’leriyle çakışmaz; özel tamamlanabilirlik tanığı source’a yazılmaz.

`structure.each`, source ve alias seçimleri ile gerekirse inline key'den kurulur; ayrı bir `structure.key` property'si yoktur. List/map indeksi koleksiyonun gerçek index türünü sorar ve optional sonuç üretir. Metin şablonu literal parçaları ve interpolation'a uygun ifadeleri sırayla ekler. Aynı core taslak ve Desen köprüsü kullanılır; source/key kapsamı, alias çakışmaları ve bütün komutun geçerliliği checker'ın kurallarıdır.

Bu başlangıç bütün §8.6 ifade/action/declaration türlerini veya insan arayüzü kabulünü tamamlamaz. Mevcut playground ve kendini kurma testleri referans olarak korunur. Aşamaların durumu [MVP2 planındadır](mvp-2.md).

## Property'ler

Playground'un yazdığı ve okuduğu path'ler, domain'e göre:

| Domain | Yazılan satırlar | Okunanlar | Kurallar |
|---|---|---|---|
| IDENTITY | `identity.id` | `@{…}` araması | [schema/01](language/schema/01-geometry-layout.md) I1 |
| EXISTENCE | `existence.mounted` (ifade), `.visible` (ifade), `.enabled` (ifade) | effective `existence.visible`, `.enabled` | E1–E3 |
| GEOMETRY | `geometry.size` (shorthand), `.width`, `.height` (px, `fill`); `geometry.position` (`relative`, `absolute`), `.x`, `.y`, `.alignment` | `geometry.space.bounds(space)`, `geometry.space.content(space)`, `geometry.space.convert(p, from, to)` | G1, G3, G5, G13 |
| LAYOUT | `layout.flow` (`horizontal`, `vertical`, `overlay`, `free`), `layout.distribution.gap`, `.padding` (group, `horizontal` ve `vertical` alias'ları, `start`, `end`) | `layout.flow`, effective `layout.direction`, `layout.distribution.padding.start`, `.end`, `.top` | L1–L6, L9–L11, L13–L15 |
| APPEARANCE | `appearance.fill.color`, `appearance.border.width` (group, `top`, `start`, `end`), `.border.color`, `.border.radius`, `appearance.clipping` | — | [schema/02](language/schema/02-appearance-content.md) PA1, PA3, PA4, PA6, PA9, PA10 |
| CONTENT | `content.text.value`, `.size`, `.weight` (400, 600), `.fill`, `.font` (`mono`), `.vertical-alignment` | — | TX1–TX5, TX8, TX9, TX11, TX14 |
| INTERACTION | `interaction.pointer.click`, `.pointer.passthrough`, `interaction.cursor` (`pointer`, `crosshair`, `default`), `interaction.focus.focusable` | `event.position(space)` | [schema/03](language/schema/03-interaction-input.md) P1, P3–P5, P7 |
| SCROLL | `scroll.scrollable`, `scroll.axis`, `scroll.zoom.min`, `.max`, `scroll.pan.bounds` | — | S1–S9, S12, S13 |
| INPUT | `input.value`, `input.type: line`, `input.readonly`, `input.commit` | `event.value` | I1–I7, I9, I10 |
| STATE | `state.local`, `state.derived` | `$x` | [04](language/04-state-data-contract.md) §1–§2 |
| LOGIC | `logic.when(e, changes)` | `event.value`, `event.previous` | [07](language/07-runtime.md) §6 |
| EVENTS | `events.custom` (payload'lı), `events.on.<name>` | `event.value` | [06](language/06-behavior.md) §4.8 |
| DATA | — | `data.schema.entries`, `data.package.files` (global) | [schema/04](language/schema/04-state-logic-data.md) DATA |
| ACCESSIBILITY | `accessibility.role` (`heading`, `button`, `toolbar`), `.label`, `.state.selected`, `.state.current`, `.state.pressed` | — | [schema/05](language/schema/05-motion-responsive-system-structure.md) A1–A4 |
| LIFECYCLE | `lifecycle.mount` (projeyi açar) | — | [07](language/07-runtime.md) §8.3 |
| STRUCTURE | `structure.screen`, `.template`, `.instance`, `.parameters`, `.example`, `.each`, `.spread` | — | [03](language/03-things.md) |

- **Convention'lar** ([schema/03](language/schema/03-interaction-input.md) Evrensel davranışlar): C1 (butonlar ve satırlar), C13 (clipboard), C14 (üç scroller), C15 (canvas zoom'u), C17 (satır input'u).
- **Bind leaf'ler** ([schema/00](language/schema/00-model.md) §9): `input.value` two-way (`$text`, `$identity`); `input.selection`, `scroll.offset`, `scroll.zoom.value` ve `interaction.focus.focused` uncontrolled.

### `data.schema`'nın tamamı okunabilir olmalı

- `self.data.schema.entries` her entry'yi ontology sırasıyla ve bütün alanlarıyla verir ([schema/00](language/schema/00-model.md) §2, §5, §10 madde 9). Panel satırlarını `class`, `shorthand`, `composite`, `key`, `arguments` (`required`) ve `path`'ten kurar; eksik bir entry panelde satırsız kalır.
- `check-value` ve `format-value` her key'in `type`, `range`, `static` ve `syntax` alanlarını kullanır.
- Canvas her spread edilebilir leaf'i `structure.spread` ile tasarımın thing'ine uygular; runtime cast'i ve coverage satırın type'ına göredir ([03](language/03-things.md) §9, [schema/00](language/schema/00-model.md) §7).

### Canvas'ta çizilen tasarım satırları

- İlk kabul testinde bir tasarım thing'inde görünür etkisi olması gerekenler editor'ün kendi görsel satırlarıdır (yukarıdaki GEOMETRY, LAYOUT, APPEARANCE ve CONTENT satırları ve INPUT'un `input.value`, `input.type: line`, `input.readonly` satırları; böylece [mvp.md](mvp.md)'deki gibi `input.*` verilmiş bir thing input gibi görünür) ile canvas'ın `geometry.position` eşlemesidir (`fixed` → `absolute`, `sticky` → `relative`; [08](language/08-document-editor.md) §9.3 madde 5). Root’un `fill` ve yüzdeli boyutları örneğin açık viewport’unda çözülür; dış canvas boyutu tasarım ortamına aktarılmaz (§9.3 madde 6).
- Diğer her spread edilebilir leaf kabul edilir, kontrol edilir, saklanır ve önceliğe girer; görsel etkisi MVP dışıdır.
- Canvas'ta etkisiz path'leri ([08](language/08-document-editor.md) §9.2 madde 2) `expand` `properties`'e hiç koymaz; `node-view` 08 §9.3'teki gibidir.

## Function'lar

| Grup ([05](language/05-expressions-types-functions.md) §15) | Function'lar | Kullanıldığı yer |
|---|---|---|
| collection (§15.4) | `count`, `filter`, `find`, `first`, `reverse`, `slice`, `some`, `sort`, `concat`, `flatten`, `compact`, `map`, `range`, `entries`, `keys`, `to-map` | panel filtresi, page'ler, belge ve canvas listeleri, seviye ve kapsam, `$texts` |
| text (§15.3) | `starts-with`, `split`, `join`, `trim` | identity'ler, seviye ve kapsam, commit |
| geometry (§15.2) | `inside`, `rect` | canvas isabeti, seçim işareti |
| time (§15.7) | `now` | canvas'ın saati (`state.local` default'u) |
| data (§15.8) | `get`, `tree-path`, `tree-flatten`, `tree-entries` | belge identity'leri, isabet, Layers |
| document (§15.9) | `check-value`, `format-value`, `parse-key`, `parse-package`, `check`, `expand`, `examples`, `run-command`, `escape-identity`; `format-package` | panel satırı ve key satırı; package'ın kendi belgesi, yeni proje ve page'lerinin canvas'ı, her örneği için bir çizim; Add ve Properties'in komutları ve hedefleri; belgeyi dosyalara yazmak |

- Function gibi çağrılan readout ve payload alanları: `geometry.space.bounds`, `geometry.space.content`, `geometry.space.convert` ([schema/01](language/schema/01-geometry-layout.md) G13) ve `event.position` ([06](language/06-behavior.md) §4.2).
- Runtime'ın kütüphanesi bunlardan fazlasını taşır: Launch ve determinizm'deki R7403 listesinde olmayan her function'ı. Checker sabit çağrıları bu kütüphaneyle değerlendirir (Diagnostics › Bilinen sınırlar). Canvas'ta tasarımın ifadeleri de bu kütüphaneyle değerlendirilir.
- `check` bu engine'in checker'ının bildirdiği kodları (Diagnostics) ve required engine'i (`"N.0"`, bu build'in her yapısı minor 0'dadır) verir; `bindings` verilirse deploy check'in D45 kodlarını da ekler.
- `check-value` `parse-value`'yu içerir. `format-value(key, value, true)` tek satırdır; dosya yazdırma aynı printer'ı kırarak kullanır ([08](language/08-document-editor.md) §4.5).
- *env* function'ları ve CLDR ile tzdb verisi gerekmez ([05](language/05-expressions-types-functions.md) §14.6); number interpolation'ı locale'den bağımsızdır (§11).

## Engine davranışları

**Message, frame ve task** ([07](language/07-runtime.md) §2–§4):
- `load`, `launch`, `input`, `environment`, `tick`; frame adımları (§2.2). Motion adımında tasarım motion'ı yoktur, sadece engine animasyonları çalışır.
- Task'lar: launch, input, environment, layout, follow-up (release'ten sonra click) ve core gesture timer task'ı (autoscroll'un sentetik `move`'u; §3.5, §2.2 adım 2.3). Engine'in kendi zamanlamaları: caret'in yanıp sönmesi (§2.3) ve metin sürükleyerek seçmede autoscroll ([06](language/06-behavior.md) §5.6). Tasarımın timer action'ları (`after`, `every`, `debounce`, `throttle`) yoktur.
- Transaction, savepoint, rollback (§4) ve follow-up bütçesi (§3.4).

**Reaktivite** ([07](language/07-runtime.md) §5–§9):
- Versiyonlu cell'ler, dinamik bağımlılık, lazy pull, derin eşitlik (§5).
- `changes` watcher'ları: baseline, pending, round sırası (§6). `property-row`'un `$shown` izleyicisi ve başka bir seçimin hatasını ya da saklanmamış metnini tutan satırı sıfırlayan izleyicisi bunlardır.
- Maintenance: `existence.mounted`, keyed `structure.each` reconciliation, mount ve unmount sırası, `lifecycle.mount`, recursion sınırı (§8–§9).
- Performans: satırlar canonical key metniyle key'lenir ve seçim değişince mount'lu kalır; sadece gösterdikleri değer değişir. Her scroller’ın otomatik ayıklaması sadece layout ve paint’i keser ([schema/03](language/schema/03-interaction-input.md) S7). Ölçüm ve 16 ms hedefi [engineering.md](engineering.md) Performans'tadır.

**Dispatch** ([06](language/06-behavior.md) §4):
- Bubble sırası, built-in'ler, emit kuyruğu (§4.4, §4.5, §4.8); template layer önce ([03](language/03-things.md) §5).
- Activation ve follow-up dispatch'ler (§4.9).
- Disabled ve passthrough thing'ler: canvas'ın çizdiği her thing ikisidir (§4.11, [schema/03](language/schema/03-interaction-input.md) `interaction.pointer.passthrough`).
- Hit-testing: ters paint sırası, clip, border radius köşeleri, passthrough (§4.12); hover ve cursor (§4.13, [schema/03](language/schema/03-interaction-input.md) P3–P5).
- Tüketilen input raporu (§9.5).

**Pointer** ([06](language/06-behavior.md) §5.1–§5.7): primary press, capture, release, click hedefi ve `count`; SLOP ve MULTI_CLICK ([07](language/07-runtime.md) §17). Canvas'ta hiçbir şey sürüklemeyi claim etmez, bu yüzden bir sürükleme de click'le biter ([06](language/06-behavior.md) §5.6 madde 6). Sadece mouse ve trackpad.

**Input commit** ([mvp.md](mvp.md) Properties panel; [06](language/06-behavior.md) §9.3, [schema/03](language/schema/03-interaction-input.md) I4):
- Enter ve ayrılma commit'i, `cause` ve `changed`.
- Focus'u input'tan alan bir press'te engine önce `input.commit`'i dispatch eder ve emit'lerini boşaltır, sonra press'i. Bu yüzden bir satırın komutu, press başka bir thing'i göstermeden önce çalışır.
- Composition sırasında Enter commit etmez ([06](language/06-behavior.md) §6.8).

**Focus ve klavye** ([06](language/06-behavior.md) §6–§7):
- Focusable olmak, pointer press'in focus'u, focus kaybı (§7.1–§7.5); `focus-visible` (§7.7); odaklananı gösterme (§7.8); Tab sırası (§7.9).
- Key yönlendirme, key adları, auto-repeat (§6.1–§6.5). Built-in zincirinin kullanılan adımları (§6.6): 1 text düzenleme, 4 Tab, 8 activation, 10 clipboard, 12 scroll tuşları.
- Activation tuşları web kuralıyla: Enter ve Space (§6.7).

**Text input ve IME:**
- C17, `secure-entry` hariç: yazma, platform ailesine göre caret ve seçim tuşları, pointer ile caret, çift ve üç tık seçimi, metin sürükleyerek seçme, input'un kendi undo'su ve kaydırması, readonly ([schema/03](language/schema/03-interaction-input.md) I1–I7, I9, I10).
- Text-input protokolü: session ve text olayları ([09](language/09-engine-publish-security.md) §6).
- Clipboard ve tümünü seç: mod+c, mod+x, mod+v ve tarayıcının Edit menüsü ([schema/03](language/schema/03-interaction-input.md) M4, C13; [09](language/09-engine-publish-security.md) §4.4). Yapıştırılan metin mod+v'nin `key` input'unun `clipboard` alanıyla gelir; web shell onu tarayıcının `paste` olayından alır ([09](language/09-engine-publish-security.md) §4.4 madde 6).
- Unicode 16.0.0 verisiyle NFC, grapheme ve kelime sınırları, sıfır dependency ([07](language/07-runtime.md) §14 madde 9–10).
- Caret platform ayarıyla, yoksa CARET_BLINK ile yanıp söner ([07](language/07-runtime.md) §17).

**Scroll ve zoom** ([schema/03](language/schema/03-interaction-input.md) S1–S9, S12, S13):
- Scroller, offset, clip, wheel yönlendirme, shift+wheel, scrollbar; `unbounded` pan ve bir nokta etrafında zoom (S6); virtualization (S7); scroll tuşları (S9); anchoring (S13).
- Canvas'ta wheel ve iki parmak pan, ctrl+wheel zoom; web'de pinch ctrl+wheel olarak gelir ([09](language/09-engine-publish-security.md) §4.4). Trackpad momentum'u tarayıcının sıradan wheel input'ları olarak gelir ve wheel scroll'u kenarda durur ([09](language/09-engine-publish-security.md) §4.4 madde 3; C14, Platform hissi).
- Bilinen sınır: virtualization (S7) ekran dışındaki öğelerin yerleşimini ve çizimini atlar ama onları kurmayı atlamaz; mount edilen her thing iş yapar ([performance.md](performance.md) Neden). Bu yüzden playground'un `in-use` örneğinde seçim yoktur: seçimle çizilen Properties paneli yaklaşık 1.230 thing mount ediyor, seçim değişimi ve commit zamanlama kapılarını aşıyordu ([mvp.md](mvp.md), Açılış). Her scroller artık otomatik ayıklar; büyük Properties ağacının mount maliyeti sürer. Seçili hal, [performance.md](performance.md)’deki tembel mount çalışması ve zamanlama kapıları tamamlanınca geri gelir.

**Canvas'ta isabet ve seçim:**
- Playground isabeti kendisi bulur ([08](language/08-document-editor.md) §9.4): canvas node'larının pre-order'ının tersi, `geometry.space.bounds(viewport)` ve effective `existence.visible`; tasarımın kendi `interaction.pointer.passthrough`'u true olan node'lar atlanır, child'ları atlanmaz; sonra seviye ve kapsam (madde 2–3). Engine scroll offset'i ve zoom'dan geçen settled geometry'yi ([schema/00](language/schema/00-model.md) §10 madde 6–7) ve `@{}` id index'ini ([05](language/05-expressions-types-functions.md) §6.5) sağlar.
- Bilinen yaklaşıklık: `geometry.position.z`, clip eden atalar, transform ve yuvarlatılmış köşeler isabete girmez; dilde nokta isabeti readout'u yoktur.

**Layout** ([schema/01](language/schema/01-geometry-layout.md), [07](language/07-runtime.md) §7):
- Box model, direction, boyut (px, `fill`, `fit`), `horizontal`, `vertical`, `overlay` ve `free` flow'lar, self-alignment, `relative` ve `absolute` (L1–L6, L9–L11, L13–L15; G1, G3, G5).
- Layout phase, readout'lar, layout task ve sync step (§7): seçim işareti bounds okuduğu için layout feedback'ine girer; LAYOUT_PASSES ve R7205.

**Text** ([schema/02](language/schema/02-appearance-content.md)):
- Core'da shaping, BUNDLED_FONTS'un `sans` (400, 600) ve `mono` (400) face'leriyle; platform font'u yoktur (TX1–TX5; [07](language/07-runtime.md) §14 madde 12, §17).
- Satır kırma, dikey hizalama ve metrics, input'taki metin (TX8, TX9, TX11, TX14).
- Sayılar en kısa round-trip biçimiyle yazılır ([07](language/07-runtime.md) §14 madde 7).

**Boya ve semantics:**
- Kutu şekli, fill, solid border, clipping, boya sırası, kendi layer'ı olan thing'ler ([schema/02](language/schema/02-appearance-content.md) PA1, PA3, PA4, PA6, PA9, PA10). Caret, seçim vurgusu ve scrollbar'lar core'un rect part'larıdır ([09](language/09-engine-publish-security.md) §3.3).
- Rol, ad ve state'ler semantics tree'ye girer ([schema/05](language/schema/05-motion-responsive-system-structure.md) A1–A4).
- Semantics tree'de olmayanlar: relation'lar ve verdikleri ad ve açıklama (A6); live region'lar ve duyurular (A5); `semantics.merge`; link run'ları; `level`, `position`, `set-size`, `orientation`, `shortcut` ve `language` satırları; `value.now`, `.min` ve `.max`; custom action'lar; `state.selected` ve `state.invalid` türetmeleri, çünkü bu engine selection scope'larını ve validation readout'larını tutmaz.

**Persistence** ([04](language/04-state-data-contract.md) §3):
- Engine `state.persistence`'ı taşır: SHA-256 adres, JSON blob (`expr` node'ları dahil), core'un store'undan okuma (store launch snapshot'ıyla başlar; [04](language/04-state-data-contract.md) §3.3), her commit'te `storage-write` ([09](language/09-engine-publish-security.md) §5.5). SHA-256 ve JSON kodlaması kendimizindir. Editor hiçbir şey saklamaz: belgesi `state.persistence`'ı olmayan bir `state.local`'dır.
- PERSISTENCE_QUOTA 1 MB; R7207, R7014, R7009.
- "Sessizce başarısız olmamalı" ([mvp.md](mvp.md) Engine önkoşulları): tasarımın okuyabildiği bir kayıt hatası yoktur, tek yol runtime diagnostic kanalıdır ([10](language/10-diagnostics.md) §5.2). Web shell bu yüzden development'ta `diagnostics` çıktısını gösterir.

Seçilen font ailesi bu build'in desteklediği `sans` veya `mono` değilse çizim R7403 bildirir; engine yerine başka font seçmez.

**Launch ve determinizm:**
- `load`: archive, header, parse, check ve compile ([09](language/09-engine-publish-security.md) §7.1–§7.3); `bindings`, source ve contract action request'leri için ortak binding adapter'a verilir.
- Bu engine'in gerçeklemediği bir yapıyı kendi kodunda kullanan package load'da reddedilir: her kullanım konumuyla R7403'tür, `load-result`'ın sebebi `engine`'dir ([09](language/09-engine-publish-security.md) §7.3). `desen check` aynı kullanımları bildirir. Bu yapılar:
  - `focus`, `scroll`, `navigate`, `open`, `close`, `copy`, `undo`, `redo`, `after`, `every`, `debounce` ve `throttle` action'ları;
  - `system.file.open` ve `system.file.save` dışındaki system request `invoke` kullanımları, stream sonuçlu contract `invoke` kullanımları ve `network.stream` key'leri;
  - optimistic source yazmaları (`$source.value` altındaki lvalue'lar), `state.history` key'i ve manifest'in `uses` item'ı;
  - `geometry.transform` leaf'leri ve bunları kapsayan shorthand key'leri; açık `none` satırı da bu build'de desteklenmeyen key kullanımıdır. Spread ile runtime'da gelen `none` dışındaki transform değerleri mevcut R7403 diagnostic kanalından bildirilir; thing'in projection'ı üretilmez. Property'ler ve editor belgesindeki değerleri korunur; `for_canvas` derlemesi load kısıtını uygulamaz.
  - `lower`, `upper`, `format-number`, `format-time`, `relative-day`, `format-relative` ve `highlight` function'ları; `markdown`, `numeric` ve `url` biçiminde `parse`; zone'u literal `utc` olmayan `time-parts` ve `make-time`.

  - `structure.package` ve sekiz configuration leaf’i; `.invoked`/`.requested` ve bunların capture/listen handler’ları. Bu build’de sub-engine üreticisi yoktur; statik kullanım R7403 ile reddedilir. `structure.*` girişleri runtime spread’den mevcut R7015 ile dışlanır; özellikler ve düzenlenebilir değerler korunur.

  - Aşağıdaki 25 readout'un henüz üreticisi yoktur. Thing üzerinden okuma, checker'ın çözümlediği capability kimliğiyle reddedilir; aynı adları taşıyan sıradan record alanları etkilenmez. `any` üzerinden ancak runtime'da çözülen okuma da R7403 verir. Property'ler ontology'de ve düzenlenebilir belgede korunur; canvas'ın açık forced örnekleri bu load kısıtından bağımsızdır.

  | Alan | Desteklenmeyen okumalar |
  |---|---|
  | Geometry / text | `geometry.size.intrinsic`, `content.text.selection.range`, `content.text.focused-run` |
  | Media | `content.image.status`, `.natural-size`; `content.video.status`, `.duration`, `.natural-size`; `content.audio.status`, `.duration`; `content.embedded.status` |
  | Pointer / manipulation / scroll | `interaction.pointer.button`, `.approaching`; `manipulation.selected`, `.dragging`, `.drag-over`; `scroll.momentum` |
  | Validation / history | `input.validation.valid`, `.touched`; `state.history.can-undo`, `.can-redo` |
  | Diğer | `data.schema.language`, `navigation.current`, `accessibility.focus`, `structure.package.diagnostics` |

  79 readout'tan 54'ünün bu build'de üreticisi vardır. Layout gözlemleri ilk ölçüme kadar `none` kalır; hover/focus gibi controller durumları gerçek başlangıç durumunu, keyboard readout'ları ortak controller verisini yayımlar. Pointer type/pressure ilk gözleme kadar `none` kalır. Bu destek sayısı touch/pen/gesture davranışlarının tamamlandığı anlamına gelmez.

  [samples](samples/)'taki örnekler yukarıdaki runtime dışı yapıları kullandığı için bu engine'de yüklenmez.
- `launch`: her açılışta yeni seed ([09](language/09-engine-publish-security.md) §4.3), environment, storage snapshot'ı. Entry screen mount olur ([07](language/07-runtime.md) §11).
- Determinizm: sayılar, SplitMix64, sıralı map'ler ([07](language/07-runtime.md) §14). Headless testler kaydedilmiş message akışını yeniden oynatır ([09](language/09-engine-publish-security.md) §4.1).
- Runtime hatalarının konuma göre etkisi ve sınırlar [07](language/07-runtime.md) §15–§16'dadır.

**Binding adapter (MVP 2)** ([04](language/04-state-data-contract.md) §10–§13):
- Adapter `bindings.json`'ı okur, request kurar, parçalı cevabı tipli JSON'la çözer ve hataları eşler. Runtime `data.binding` source'ları ve sıradan HTTP contract action'ları için adapter'ı kullanır.
- Her declaration bağımsız bir source referansıdır. Source'lar local başlangıç değerlerinden önce oluşur; ilk request `lifecycle.create` sonrasında çıkar. Gerekli argument `none` ise request yoktur; optional `none` adapter'ın JSON kuralını izler.
- Argument tuple değişimi, bayat cevapların atılması, gerçek unmount'ta iptal ve `reload` vardır. Başarılı base reload boyunca korunur; hata `error` alanına gelir. Source kimliği mantıksal thing, template/own layer ve declaration'a bağlıdır; layout/culling kimliğine bağlı değildir. Alan okuması parametreden ve derived değerden geçse de canlı kalır. Handler rollback'i request ve cancel etkilerini de geri alır. Source base'i live-state limitinde sayılır.
- `invoke` canlı bir `handle<T>` oluşturur; `set` ve `let` onu tutabilir. Kimlik running package'a aittir; alanları derived veya parameter üzerinden de canlıdır. `pending` hemen görülür, request başarılı commit'te çıkar. Parçalı HTTP cevabı, shape/network/unbound hataları, `cancel` ve `network.response` vardır. Subscription o anki referansı izler; teslim tree pre-order, template katmanı önce olacak şekilde yapılır. Emit'ler teslim sonunda çalışır.
- Yaratan thing'in unmount'u action'ı iptal etmez. Aynı transaction'da invoke ve cancel request göndermez; cancel teslimi follow-up task'tır. Handler/transaction rollback handle'ı, iptali ve effect'leri geri alır. Açık action handle sınırı 64'tür; aşan handle follow-up task'ta R7208 ile error olur. Referans verilen handle'ın result/last değerleri LIVE_CELLS hesabına katılır; son state referansı bırakılınca terminal handle serbest kalır.
- Action success, error veya cancelled olduğunda `refreshes` listesindeki üyelerin bütün mount'lu source'ları genel `reload` yolunu kullanır. Required `none` argument'ı kapalı kalır. Source ve action isteklerinin ortak kimlik alanı vardır; eski veya terminal cevaplar uygulanmaz.
- Canvas source ve handle'ları aynı referans türlerini açık örneklerle besler; ağ isteği çıkarmaz. Handle alan record'u yalnız mevcut örnek/scope sınırında canlı referansa çevrilir. Sıradan record, `source<T>` veya `handle<T>` yerine geçmez.
- `page`, `multipart`, `store`, `clear` ya da `file` kullanan bir üye runtime'da `unbound`'dur (R7302).

## Tasarım değerleri ve eksiklik

- Atanmamış property `none` okunur; engine renk, font, mode veya `fit` seçmez. Padding, gap ve benzeri sayısal etkilerin sıfır katkısı belgeye değer yazmaz.
- `requires` metadata'sı etkin border, text, input, caret/placeholder/selection, layout ve scroll/zoom/scrollbar eşlikçilerini tanımlar. Eksik işlem uygulanmaz; engine R7019 uyarısını mevcut diagnostic akışına verir. Diğer geçerli özellikler korunur.
- Başarısız kazanan ifade alt kaynağa veya hazır değere düşmez. Eksik örnek argümanı engine zero value'suyla doldurulmaz. Headless ortam açıkça sağlanır.
- Web/native ortak etkileşim sabitleri kurucunun kararıyla korunur; gerçek platform ayarı geldiğinde o kullanılır.

## Diagnostics

Kodların anlamı ve seviyesi [10](language/10-diagnostics.md) §6'dadır.

**Parse:** D0 aralığının tamamı; D6001, D6002, D6004–D6009, D6102 (bilinmeyen ve tekrar eden item'lar), D6103. Asset'ler ve vendor edilmiş klasörler path'leriyle okunur: D6001, D6005 ve asset başına 16 MiB'lık D6008 onlara da uygulanır. Asset içerikleri (D6301–D6305), font adları (D6003, D6306) ve package'ın toplam boyutları (D6008) kontrol edilmez.

**Check, package için.** Playground'un yapılarının kodları:

| Konu | Kodlar |
|---|---|
| manifest | D6101, D6102, D6104–D6106 |
| adlar, custom event'ler | D1001–D1008, D1601–D1603 |
| path'ler ve schema | D2101–D2106, D2108, D2110–D2112 |
| optional'lar, `match`, `event` | D2301–D2309 |
| type'lar | D2401–D2412 |
| ifadeler, function'lar | D2501–D2509, D2601–D2605 |
| key argument'ları, action'lar, yazma | D2701, D2704, D2706, D2707 |
| thing, template, instance | D3001, D3004, D3007–D3010, D3012–D3015 |
| state | D3102–D3105, D3110, D3113 |
| tekrar ve recursion | D3302–D3304, D3306 |
| event'ler | D3601, D3701, D3702, D3707 |
| `structure.example` | D3801, D3804, D3805, D3806 |
| accessibility (warning) | D5002, D5006 |
| belge | D6202, D6203 |

**MVP 2.** Checker contract'ın kodlarını da bildirir: D4001–D4006, D4008–D4010. Deploy check D4501–D4513'ü core'da bildirir (`binding::deploy_check`); CLI'da henüz yoktur.

**Bilinen sınır.** `check` function'ı ([05](language/05-expressions-types-functions.md) §15.9), `desen::Package`'a uyan ama dosyalara yazılamayan bir belgede (tam sayı olmayan `language`, klasörüne uymayan bir asset, aynı dosyaya düşen iki node, geçersiz bir vendored yol) D6204 bildirmez; `run-command` ve `expand` gibi R7005 ile başarısız olur.

**Dependency type sınırı.** Package checker yerel ve `desen::` type'ları çözer; `uses` ile gelen dependency type'larını henüz çözmez. Vendor edilmiş `types.dsn` okunmuş olsa da `ui::Alias` bu denetimde bilinmeyen type sayılır. Örneğin dependency'deki `type Alias = any` üzerinden optional parameter varsayılanı denetlenmez; yerel alias denetimi dependency type çözümünü kapsamaz. Canvas'ın dependency template'lerini açması bu check sınırını değiştirmez.

**Check, tek değer için (`check-value`)** ([05](language/05-expressions-types-functions.md) §15.9):
- Panel sadece error'ları gösterir. Adlar ve package'tan gelen adaylar çözülmez ([05](language/05-expressions-types-functions.md) §15.9: okumalar, custom event'ler, asset, screen ve template adları, `alias::`, TYPENAME'ler, contract üyeleri), bu yüzden D10xx, D11xx, D16xx ve D40xx oluşmaz. Adların type'ı bilinmez; ondan doğan bir type hatası da oluşmaz, satırı yerinde `run-command` kontrol eder.
- Oluşabilenler: tek değerdeki D0 kodları; key biçimi ve class'ı (D2101, D2102, D2104, D2701); değerin türü ve type'ı (D2106, D2108, D2110–D2112, D2301–D2308, D24xx, D2503 dışındaki D25xx, D26xx, D2704, D2707); declaration entry'leri (D2411, D3010, D3103 sadece eksik ya da bozuk key için, D3104, D3105, D3110; key'in package'ta iki kez kullanılması `check`'in işidir); D3601, D3701, D3702, D6203.
- Panel atanabilen her entry'yi listelediği için D2108 bütün biçimler için gerekir: chord'lar, input mask'ları, SVG path data, URL'ler, keyframe'ler, aralıklar.
- `env` işaretli sabit çağrı adaylarının sınıflandırması gerçek evaluator ve checker type/imza bilgilerini kullanır. Ortamı olmayan sabit değerlendirme başarılıysa veya ortamdan bağımsız kesin bir hataya ulaşıyorsa, `env` işaretli function da bu çağrıda sabit olabilir. Açık `utc` ile `make-time`/`time-parts` parameter default'larında ve örneklerde kabul edilir; `local`, gerçek ortam okumaları, çözülemeyen değerler ve aşılmış değerlendirme bütçesi bilinmeyen kalır. Desteklenmeyen function/zone kapsamı değişmez.
- Bilinen sınırlar: bu engine'in taşımadığı bir function'ın (Launch ve determinizm'deki R7403 listesi) sabit çağrısı check sırasında değerlendirilmez ([05](language/05-expressions-types-functions.md) §5.9 madde 2); onun için D2605 oluşmaz. Bir bağımlılık adı (`alias::name`) içeren sabit de değerlendirilmez. Yerleşim kuralları package olmadan bilinemez (örneğin `navigation.route` ve `system.window.title` için D3401); bu değerler saklanır ve etkisiz kalır. Keyed path'ler ve filter argument'ı olan event'ler key satırlarıyla yazılır ([schema/00](language/schema/00-model.md) §17 madde 3).

**Runtime ve load:** R7001–R7011, R7013–R7016, R7019, R7201–R7207, R7211, R7214, R7401, R7403. Teslimi tick'in `diagnostics` çıktısıyladır ([10](language/10-diagnostics.md) §5).

## Renderer ve shell

**Draw part'lar** ([09](language/09-engine-publish-security.md) §3):

| | Gereken | MVP dışı |
|---|---|---|
| `layer` | affine `transform` (scroll ve zoom için öteleme ve uniform scale), `clip` (rect ve radii) | projective transform, `opacity` < 1, `blend`, `filters`, `blur`, `backdrop`, `mask` |
| `rect` | bounds, radii, RGBA8 fill, dört kenar `solid` border | `dashed`, `dotted`, shadow'lar, gradient |
| `text` | glyph run'ları, RGBA8 paint | `stroke` |
| `path` | IME preedit'inin alt çizgisi (§3.3); glyph outline'larıyla aynı rasterizer | stroke'lu ve dash'li path'ler |
| `image` | — | hepsi |

- Resource'lar: `glyph` (outline command'ları). `color-layers` (emoji), `image` ve `media` MVP dışıdır.
- Kurallar: f32 çevirimi, row-major matris, premultiplied sRGB compositing, boya sırası, damage, resource yaşam döngüsü (§3.2), pixel snapping (§3.4). Hit-testing renderer'da değildir.

**Shell → core** ([09](language/09-engine-publish-security.md) §4):
- `load`: `DSNPKG1` archive'ı (§7.1); `hash` yok. `bindings` web sayfasının `?bindings=` parametresinden veya macOS shell'in `--bindings <file>` parametresinden gelir; core onu ortak binding adapter'a verir. Native parametre yoksa bundle'daki `app.bindings.json` opsiyoneldir. Seçilen dosya okunamazsa pencere açılmadan başlangıç durur. Bütün fallback arşivleri aynı açılışın mevcut app bindings'ini alır ([09](language/09-engine-publish-security.md) §7.3); hiçbir arşiv ayrı eski bir backend bağlantısı seçmez.
- `launch`: tarayıcının kriptografik rastgelelik kaynağından `seed`, tam environment, storage snapshot'ı, `deep-link: none`, `cursors`.
- `input`: mouse `pointer`'ı (`down`, `move`, `up`, `cancel`, `leave`), `wheel` (`phase` `none`), `key` (mod+v'de `clipboard` alanıyla), text olayları (§6.2), `clipboard`, `select-all`.
- `environment`: `desen::Environment` alanları (`platform.shell: web`), platform ayarları (tarayıcının açmadıkları `none`'dır ve fallback sabitleri kullanılır; [07](language/07-runtime.md) §17), `suspended`.
- `tick`: vsync'te ([07](language/07-runtime.md) §2.3).
- Gerekmeyenler: `drop`, `assist`, `back`, `deep-link`, `data`. Web ve macOS shell `response`'u gönderir; core onu ilgili source'a teslim eder, bayat ve tanınmayan request kimliklerini atar. macOS shell trackpad pinch'ini `gesture` olarak gönderir.

**Core → shell** ([09](language/09-engine-publish-security.md) §5):
- `frame`, `inputs` (consumed), `schedule`, `diagnostics`, `load-result`.
- Request'ler: `storage-write`, `clipboard-write`, `cursor`, `text-input`, `edit-menu` ve `edit-menu-close`. Tarayıcı native edit menüsünü istek üzerine açamaz; web shell `edit-menu`'yü yok sayar (§5.10).
- Web shell ilettiği input'ların tarayıcı default'larını engeller; mod+v'nin keydown'ı hariç, çünkü paste içeriğini tarayıcının `paste` olayı getirir. Canvas ctrl+wheel'i tükettiği için sayfa zoom'u olmaz (§5.10).
- `semantics`: core üretir; web shell'in onu tarayıcının accessibility ağacına bağlaması MVP dışıdır.
- `http` ve `http-cancel`: core data source'ları ve sıradan contract action'ları için üretir; web ve macOS shell gönderir.
- Gerekmeyen request'ler: `image-fetch`, `credential-*`, `clipboard-read`, `open-url`, `media-*`, `embed-*`, `window`, dosya dışındaki system request'leri, `storage-delete` (core language 1'de göndermez).

**macOS shell:**
- HTTP byte gövdesi `NSURLSession` ile taşınır; SSE/NDJSON cevabı ham chunk olarak gelir. `head/chunk/end/error` mevcut Session mesaj kuyruğundan core'a ulaşır. Timeout yalnız head gelene kadardır; iptal ve pencere kapanması geç callback'leri keser. URL kuralı 09 §5.4.7'dir; cache, retry ve işletim sisteminin credential deposu kullanılmaz. Cookie jar çalışma oturumuna aittir.
- **Genel dosya request’leri.** `system.file.open/save`, `file-open/save`, `data` ve `request-cancel` uygulanır. Web save gerçek `showSaveFilePicker` olan tarayıcılarda çalışır; API yoksa terminal `unsupported` gelir. macOS gerçek file panel ve atomik yazma kullanır; URL indirmesinde iptal ve pencere kapanması kısmi dosyayı siler. Handle sonucu, progress ve File bilgileri gerçek platform verisidir. [Kapsam ve kanıt](mvp2-system-files.md), [tarayıcı sınırı kararı](decisions/file-save-observation.md).
- Native WebSocket, multipart/file upload ve credential deposu sonraki taşıma aşamalarındadır. Mevcut core bu binding türlerini R7302 ile reddetmeye devam eder (yukarıdaki Binding adapter bölümü). Native transport'a doğrudan gelen WebSocket/multipart isteği `network` hatasıyla sonuçlanır; eksik credential slot'u header eklemez.
- Tuşlar ve IME `NSTextInputClient` ile gelir; pano `NSPasteboard`, cursor `NSCursor`, edit menüsü `NSMenu`'dür ([09](language/09-engine-publish-security.md) §4.4, §5.8, §5.10, §6).
- Kareler yeniden kullanılan IOSurface'lere sadece damage'ları kopyalanarak gösterilir.
- Saklanan değerler ayrı bir thread'de, senkronize yazılır. Aynı adrese sonradan gelen bir değişiklik kuyruktaki eskisinin yerini alır; bu yüzden bir çökme farklı adreslerin değişikliklerini gönderildikleri sırayla bırakmayabilir. Çıkışta hepsi diske yazılmış olur.

## MVP dışı

- Contract'ın sonraki runtime aşamaları: stream action'ları, çalışan package'ta sample seçimi, optimistic sync ve pagination ([04](language/04-state-data-contract.md) §5–§13). Source yükleme yaşam döngüsü, binding adapter ve contract kontrolleri vardır (Engine davranışları, Diagnostics).
- Variables, token'lar ve mode'lar ([02](language/02-package.md) §8, [04](language/04-state-data-contract.md) §7).
- Dependency'ler, vendoring, library'ler, renames ([02](language/02-package.md) §5.4–§6); embedded package'lar ([07](language/07-runtime.md) §13).
- Asset'ler ve çözülmeleri ([02](language/02-package.md) §7); image, vector, video, audio, canvas shape'leri, embedded content ([schema/02](language/schema/02-appearance-content.md)).
- Navigation: route'lar, deep link'ler, birden çok destination, overlay layer'lar ([03](language/03-things.md) §12–§14, [07](language/07-runtime.md) §10).
- Motion ([schema/05](language/schema/05-motion-responsive-system-structure.md) 18) ve manipulation: move, resize, rotate, drag and drop, reorder, selection scope'ları ([schema/03](language/schema/03-interaction-input.md) 08).
- History, `undo` ve `redo` ([04](language/04-state-data-contract.md) §4); timer'lar, dosya dışındaki system request'leri ve stream handle'ları ([06](language/06-behavior.md) §2.6, §2.8, §3.6).
- Dosya dışındaki system request'leri, izinler ve henüz uygulanmayan gesture-gated effect'ler ([schema/05](language/schema/05-motion-responsive-system-structure.md) 21, [09](language/09-engine-publish-security.md) §12).
- Runtime'da: focus scope'ları, typeahead, `events.capture`, `events.listen`, slot'lar, `bind` parameter'ları, `.$x` ve copy key'leri.
- Touch, pen, gesture input'u ve assistive action'lar ([06](language/06-behavior.md) §5.8, §8); semantics diff'in platforma bağlanması.
- Locale'e bağlı formatlama, markdown ve `highlight` ([05](language/05-expressions-types-functions.md) §14.6, §15.3, §15.6, §16).
- Editor altyapısının kalan option set'leri, history, merge ve preview ([08](language/08-document-editor.md) §7–§10). Playground kendi belgesini `parse-package` ile okur ve `run-command` ile düzenler; option set'lerini henüz kullanmaz ([mvp-2.md](mvp-2.md)). Kaydetme ve publish yoktur.
- Publish, semver, release, app açılışı ve CLI'ın `check` ve `fmt` dışındaki komutları ([09](language/09-engine-publish-security.md) §7.4, §8–§11).
- GPU renderer ([decisions.md](decisions.md) #13).
- Canvas'ta editor'ün kullanmadığı görsel satırların çizimi: gradient, gölge, effect, material, blur, blend, mask, opacity, transform, `wrap` ve `grid` flow'ları, `sticky`, anchor, min ve max, aspect ratio, text run'ları ve dekorasyonları, renkli glyph'ler.

**MVP2 açık container değerleri:** `map<T>` literal’leri text key ve `T` alan değeriyle, type’ı henüz çıkarılan record/list değerleri aynı `record`/`list` seçenekleriyle kurulur. Önceki join edilecek record’ların adları sunulur; değerleri devralınmaz. Desen tüketicisi aynı köprüyle taslağı tamamlar.

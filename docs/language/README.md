# Desen Language 1

Son güncelleme: 2026-09-30 · Durum: detaylı spec

Bu klasör Desen dilinin ilk major'ünü, yani language 1'i (`desen 1`) ayrıntılı olarak tanımlar: bir `.dsn` metninin nasıl okunduğunu, bir package'ın nasıl kontrol edildiğini, bir tasarımın engine'de nasıl çalıştığını, editor'ün belgeyi nasıl değiştirdiğini ve engine'in dış dünyayla sınırını. Dilin onaylanmış çekirdeği [language.md](../language.md)'dir ve temel kuralları özetler. Bu spec o çekirdeği ayrıntılandırır ve onunla çelişemez; bir çelişki bu spec'in hatasıdır ve çekirdeğe göre düzeltilir. Ürün kararları [decisions.md](../decisions.md)'de, capability'ler [thing-ontology.md](../thing-ontology.md)'de, agent modeli [agent.md](../agent.md)'de, token mimarisi [tokens.md](../tokens.md)'de, ilk MVP [mvp.md](../mvp.md)'dedir; spec bunlara da uyar. Tasarımcı bu dili görmez; dili core okur, editor yazar.

## Chapter'lar

| Chapter | Konu |
|---|---|
| [01 Syntax](01-syntax.md) | Kaynak metin, satırlar ve girinti, yorumlar ve note'lar, adlar, literal'ler, her dosya türünün EBNF grameri, parser kuralları, construct → path tablosu, major içinde büyüme. |
| [02 Packages](02-package.md) | Package klasörü ve dosya kuralları, dosya türleri ve language header, namespace'ler, manifest, dependency'ler ve vendoring, asset'ler ve font'lar, variables (token) dosyaları. |
| [03 Things](03-things.md) | Thing ve rolleri, template ve instance, parameter, argument ve `bind`, handler birleşimi, `structure.example`, slot'lar, `structure.each`, `structure.spread`, recursion, property önceliği, screen, entry ve route'lar. |
| [04 State, data, contract](04-state-data-contract.md) | Declaration property'leri, local ve derived state, persistence, history, data source'lar, optimistic sync, token çözümleme ve mode'lar, contract, sample'lar, `bindings.json`, binding adapter, deploy check. |
| [05 Expressions, types, functions](05-expressions-types-functions.md) | Değerler, tip sistemi ve atanabilirlik, `desen::` engine tipleri, tipleme ve kapsam, operatörler, optional'lar ve narrowing, `match`, text interpolation, `any`, değerlendirme, `logic.functions` kütüphanesi. |
| [06 Behavior](06-behavior.md) | Action değerleri, handler ve trigger satırları, event'ler ve dispatch, `stop` ve `prevent`, custom event'ler, pointer, keyboard ve focus input'u, assistive action'lar, evrensel etkileşim kuralları. |
| [07 Runtime](07-runtime.md) | Message'lar ve frame'ler, task, transaction ve savepoint, reaktivite, `logic.when` watcher'ları, layout phase, mount ve unmount, `each` reconciliation, layer stack ve navigation, determinizm, runtime hataları, limitler, engine sabitleri. |
| [08 Document, editor](08-document-editor.md) | `desen::Package` belge modeli, canonical sıra ve metin, normal form, identity ve merge; editor komutları, option set'leri, history, properties panel, canvas (`expand`), preview, hatalı belgelerle çalışma. |
| [09 Engine, publish, security](09-engine-publish-security.md) | Pipeline ve crate'ler, sınır kuralı, Frame ve draw part'lar, shell ile core arasındaki mesajlar ve request'ler, text-input protokolü, archive ve hash, version'lar, semver, publish, CLI, sandbox. |
| [10 Diagnostics](10-diagnostics.md) | `desen::Diagnostic` kaydı, fix-it'ler (`desen::Edit`), aşamalar, runtime diagnostic'lerinin teslimi, bütün D ve R kodlarının tek registry'si. |
| [schema/00 Model](schema/00-model.md) | `data.schema` entry kaydı, class'lar, path ağacı ve ontology sırası, `none` ve default'lar, shorthand ve composite'ler, bind leaf'ler, readout'lar, token uygunluğu, options facet, evrensel convention'lar, schema lint. |
| [schema/01](schema/01-geometry-layout.md) | 01 IDENTITY, 02 EXISTENCE, 03 GEOMETRY, 04 LAYOUT satırları. |
| [schema/02](schema/02-appearance-content.md) | 05 APPEARANCE, 06 CONTENT satırları. |
| [schema/03](schema/03-interaction-input.md) | 07 INTERACTION, 08 MANIPULATION, 09 SCROLL & VIEWPORT, 10 INPUT satırları ve evrensel convention kataloğu. |
| [schema/04](schema/04-state-logic-data.md) | 11 STATE, 12 LOGIC, 13 EVENTS, 14 ACTIONS, 15 DATA, 16 NETWORK / EXTERNAL, 17 NAVIGATION satırları. |
| [schema/05](schema/05-motion-responsive-system-structure.md) | 18 TIME & MOTION, 19 RESPONSIVENESS, 20 ACCESSIBILITY, 21 SYSTEM, 22 LIFECYCLE, 23 STRUCTURE satırları. |

`data.schema`, ontology'nin engine'deki karşılığıdır: her path için tek bir entry. Checker, properties panel ve agent'ın option set'leri ondan üretilir.

## Konvansiyonlar

1. **Dil.** Prose Türkçedir, teknik terimler İngilizcedir. Kod, path'ler, diagnostic mesajları ve fix etiketleri İngilizcedir.
2. **Referans.** Başka bir chapter numarası ve section'ıyla anılır: `[04](04-state-data-contract.md) §11.4`. Schema dosyaları `schema/00` … `schema/05` diye anılır. `§` sadece başlık numarasıdır; bir section'ın numaralı maddesi `§8.7 madde 3`, İngilizce metinde (`data.schema` satırları, diagnostic mesajları) `§8.7 item 3` diye anılır.
3. **Diagnostic kodları.** Bir kod sadece numarasıyla anılır: `D2406`, `R7004`.
   - `D` ve dört rakam derleme zamanı kodudur (parse, check, deploy, publish); `R` ve dört rakam runtime kodudur.
   - Kuralın sahibi olan chapter kodun hangi durumda verildiğini söyler. Kodun anlamı, seviyesi (`error`, `warning`) ve aşaması sadece [10](10-diagnostics.md) §6'daki registry'dedir. Numara aralıkları §6.1'dedir.
4. **`desen::` engine tipleri.** Engine'in tanımladığı tipler kaynakta `desen::Name` diye yazılır (`desen::Point`, `desen::Error`); `data.schema` satırları onları bare yazar (`Point`). Yapısaldırlar. Tam liste [05](05-expressions-types-functions.md) §4'tedir. `desen` bir `uses` alias'ı olamaz (D6107), bu yüzden package tipleriyle çakışmazlar. `desen-frame`'in Frame, mesaj ve request tipleri Rust tipleridir ve `desen::` namespace'inde değildir ([09](09-engine-publish-security.md) §1.2).
5. **Notlar.**
   - `> Açık soru:` kullanıcının bilerek açık bıraktığı bir soruyu işaretler. Spec onu karara bağlamaz; yanındaki değerler, örneğin options'taki `steps …` listeleri, geçici yer tutuculardır ve normatif değildir.
   - `> Geçici:` Desen Editor tasarlanana kadar geçici olan bir editor UX kuralını işaretler ([08](08-document-editor.md) §8.1 madde 6).
6. **Version.** Language 1'in her şeyi `since: "1.0"`'dır. Bir major içinde dil sadece büyür ([01](01-syntax.md) §9, [09](09-engine-publish-security.md) §8).
7. **Playground.** MVP playground'a ait kurallar (açılış, komutlar, Properties satırları) dil kuralı değildir; [mvp.md](../mvp.md)'dedir.

## Örneklerin kontrolü

Normatif `.dsn` blokları ve [dil özeti](../language.md), `cargo test -p desen-core --test spec_examples` ile gerçek package checker'ından geçer. Tam dosyalar ve alıntılar aynı kontroldedir; örnek boyutu bir istisna değildir. Bu bir dil kontrolüdür; MVP runtime kapsamını veya R7403'ü sınamaz.

Fence başlığındaki `dsn` etiketinden sonra `id` benzersiz örneği, `file` package içindeki dosyayı belirtir. `include` başka örneklerin ID'lerini, `fixture` ise `crates/desen-core/tests/fixtures/spec/` altındaki açık bağlam dosyalarını ekler. Virgülle ayrılan adlar birlikte yüklenir; aynı örnek veya fixture bir kez eklenir.

- Girintili Markdown listeleri içindeki fence’ler de kontrol edilir; yalnız fence’in Markdown girintisi çıkarılır, DSL girintisi korunur. Tam dosyada `wrap` yoktur. `wrap=child`, alıntı thing'i geçici bir screen'in child'ı yapar; `wrap=properties` satırları aynı screen'e ekler; `wrap=template-properties` satırları dosya adındaki bağımsız template root’una ekler; `wrap=type` bir record type ifadesinin başına `type Example =` koyar.
- `scope`, `crates/desen-core/tests/fixtures/spec-scopes/` içinden alıntının atladığı bildirimleri wrapper thing’e ekler. Kaynak blokları yeniden yazılmaz. Manifest verilmeyen bağlama `spec/example`, version `1.0.0`, engine `1.0` manifest'i eklenir.
- Bilerek hatalı örnek yanında beklenen tanı açıklanır ve `expect=D…` yazılır. Checker'ın hata kodları tam olarak bu küme olmalıdır. Eski veya bağlamı eksik bir örneği geçirmek için `expect` eklenmez. Uyarılar geçerli dil örneğini reddetmez.
- Desen olmayan protokol gösterimleri ve şemalar `text`, gramer `ebnf`, JSON `json` ile etiketlenir. Etiketsiz veya bilinmeyen fence testi düşürür.

## Sözlük

| Terim | Anlamı |
|---|---|
| thing | Desen'in tek node'u. Adı, argument'ları, property'leri, child'ları ve note'u vardır. Rolü property'lerinden ve dosyasının yerinden çıkar ([03](03-things.md) §1). |
| things | Child'ı olan bir thing'e verilen ad; ayrı bir tür değildir ([thing-ontology.md](../thing-ontology.md)). schema/00'ın options notasyonunda satırın adlandırabildiği thing'lerin kümesidir (§15.2). |
| template | `templates/<name>.dsn` dosyasının `structure.template: true` taşıyan bağımsız root thing’i. Page’e ait değildir. Tanımlandığı yerde çizilmez, sadece instance'larıyla var olur ([03](03-things.md) §2). |
| instance | `structure.instance: button` ya da `ui::button` taşıyan thing. Argument satırları sadece instance'ta yazılır. Template'in davranışına ekler, onu değiştiremez ([03](03-things.md) §3, §5). |
| screen | Bir page’in `structure.screen: true` taşıyan üst düzey thing’i. Instance edilemez; `navigate` ve `open` ile mount edilir. Bir app'in `entry`'si bir screen'dir ([03](03-things.md) §12–§14). |
| package | Tasarımcının yayınladığı birim: `.dsn` dosyaları ve asset'lerden oluşan bir klasör. Manifest'teki `owner/name` ile tanımlanır. `entry`'si varsa app'tir ([02](02-package.md)). |
| library | Dependency olarak kullanılan, `entry`'si olmayan yayınlanmış package. Screen, contract ve sample taşımaz; template, type, variable ve asset sunar. Başka package'lara `uses` dependency'si olarak girer ([02](02-package.md) §5.4). |
| handler | Key'i bir event olan, değeri bir action ya da action listesi olan property satırı: `interaction.pointer.click: toggle $open`. Prefix key'leri `events.on.*`, `events.capture.*` ve `events.listen.*`'dır ([06](06-behavior.md) §3). |
| trigger | Reaktif handler: `logic.when(c)` koşul true olduğu anda, `logic.when(e, changes)` her değişimde çalışır ([06](06-behavior.md) §3.5, [07](07-runtime.md) §6). |
| declaration | Değeri bir declaration record olan property. Yedi key'i vardır: `structure.parameters`, `events.custom`, `state.local`, `state.derived`, `state.persistence`, `state.history`, `data.binding`. Entry'leri `$` ile başlar; `events.custom` bir ad listesi alır ([04](04-state-data-contract.md) §1). |
| token | Adı ve type'ı olan değer; dildeki adı design variable'dır. `variables/*.dsn`'de tanımlanır, `var(color.primary)` ile referans verilir. Belge referansı saklar, core aktif mode'a göre çözer ([02](02-package.md) §8, [04](04-state-data-contract.md) §7). |
| capability | Ontology'deki bir path'in adlandırdığı evrensel yetenek. Bir thing onu property satırıyla kazanır, runtime değeri okunabilir: `self.interaction.pointer.hovered`. Evrensel etkileşimler capability'lerin built-in davranışıdır ([06](06-behavior.md) §9). |
| core | `desen-core`: dili okuyan tek parça. Parser, formatter, checker, `data.schema`, compiler, runtime, layout ve text'i içerir. Rust'la sıfır dependency yazılır; headless ve tek thread'lidir ([09](09-engine-publish-security.md) §1). |
| renderer | Core'un ürettiği Frame'i, yani draw part'ları (rect, text, image, path, layer) piksele çeviren parça. Dili ve token'ları görmez ([09](09-engine-publish-security.md) §3). |
| shell | Engine'i bir platforma bağlayan ince katman (web, macOS). Core'a message'lar (input, environment, `tick` …) gönderir; semantics diff ve request'ler (HTTP, clipboard, cursor …) alır. Platform convention'larını izler ([09](09-engine-publish-security.md) §4–§5). |
| task | Bir frame içinde başka bir task'la karışmadan sonuna kadar çalışan iş birimi; örneğin bir input event'inin dispatch'i ([07](07-runtime.md) §3). |
| transaction | Bir task içindeki, yazımları birlikte commit edilen adım. Her handler değeri içinde bir savepoint'tir; runtime hatasında sadece o savepoint geri alınır ([07](07-runtime.md) §4). |

## Bilerek açık bırakılanlar

Kullanıcı şu soruları bilerek açık bıraktı. Language 1 onları karara bağlamaz; spec sadece mimarinin onlara hazır olduğu kadarını tanımlar.

1. **Token'ı olmayan package'ta sunulan default değerler.** Engine'in ölçek kataloğu yoktur; type'ı uyan token'lar seçenek olarak sunulur. Options'taki `steps …` listeleri geçici yer tutuculardır ([schema/00](schema/00-model.md) §15.4, [agent.md](../agent.md) Açık noktalar).
2. **Token sisteminin kendisi.** Language 1 referans sözdizimini, typing'i, composite token'ları, saklamayı, çözümlemeyi ve mode hazırlığını tanımlar. Tanımlama ve yönetim arayüzü, mode yönetimi ve temalar, satırların adlandırılmış ölçeklere bağlanması ve library'ler arası token paylaşımı sonra gelir ([02](02-package.md) §8.9, [tokens.md](../tokens.md)).
3. **Localization stratejisi.** Mode'lar generic'tir: ayrılmış bir `locale` axis'i ve BCP 47 prefix fallback'i yoktur. Formatlama locale'i her zaman environment'tan gelir; çeviri metinleri bir `text` collection'ının mode'larında tutulabilir ([02](02-package.md) §8.7, [05](05-expressions-types-functions.md) §14.6).
4. **Geliştirici tarafından gelen contract type'ları.** Geliştiricinin önce eklediği bir üye, result'u `any` olan bir taslak olarak girer ve yayınlanabilir: D4008 bir uyarıdır, tasarım alanları dinamik okur. Type'ların geliştirici tarafından gelmesi sonraki bir özelliktir ([04](04-state-data-contract.md) §11.4).
5. **Package test dosyaları.** Language 1'de `tests/` ve `examples/` klasörleri yoktur (D6001) ve CLI'ın test komutu yoktur. Bir root'un editor'deki örnekleri `structure.example`'dan gelir; engine testleri Rust test suite'indedir ([02](02-package.md) §1, [09](09-engine-publish-security.md) §11).
6. **Editor UX (geçici).** Komut seti, option set'leri, geçerlilik, history ve canvas yalıtımı normatiftir. Page ve bağımsız template çalışma alanlarının sunumu, etiket slug'ları, ikinci tıklamayla instance'ın içine girme gibi UX davranışları Desen Editor tasarlanana kadar geçicidir. Editor tasarımcının açıkça yazdığı bir satırı, özellikle bir instance override'ını, hiçbir zaman kendiliğinden silmez ([08](08-document-editor.md) §8.1).

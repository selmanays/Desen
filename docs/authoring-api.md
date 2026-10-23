---
type: implementation
status: current
scope: core
---

# Desen yazarlık API sözleşmesi

Protokol sürümü: `1`. Bu sınır mevcut core belge/editor işlemlerini dış araçlara açar. Provider hesabı veya çalışan Desen App oturumuyla bağlantı bu protokolün kendisi değildir.

Bu yetenek SDK/CLI ürün teslimi `0.2.0` ile eklenir; önceki `0.1.0` SDK'da authoring API bulunmaz. Ürün sürümü, API protokolünden ve dil/engine uyumluluk sayılarından ayrıdır. Teslimin doğrulaması [test durumunda](authoring-api-tests.md) izlenir.

Rust kullanımı `desen_core::authoring::Session` üzerinden, yerel süreç bağlantısı `desen api` ile yapılır. Node gerekmez. CLI her stdin satırına tek stdout JSON satırı verir; sonraki istek aynı oturumu kullanır. EOF öncesindeki son satır newline olmadan da işlenir. `--help` dışında argüman alınmaz; klasör, sunucu ve ağ erişimi yoktur.

Metin taşımasını Rust `Json` değerine dönüştüren adapter, `authoring::parse_request(bytes)` ile ortak byte ve sayısal kimlik yazımı denetimini kullanır; sonra aynı oturumun `Session::handle` metoduna geçer. Böylece örneğin `1.0000000000000001` kimliği `f64` dönüşümünde `1` gibi kabul edilmez. `handle_bytes` aynı okuyucuyu kullanır; adapter kendi düzenleme oturumunu veya ikinci kimlik kuralını kurmaz.

## MCP istemcisine bağlanma

Cursor benzeri bir MCP istemcisi `desen mcp` sürecini başlatabilir. Yaşam döngüsü, araç, rehber ve iş prompt'u framework'ün `desen-agent` crate'indedir ([ortak agent hattı](decisions/shared-agent-pipeline.md) madde 1); `desen mcp` yalnız stdio satırlarını çerçeveler ve araç çağrısını kendi oturumunda çalıştırır. `initialize`, `notifications/initialized`, `ping`, `tools/list`, `tools/call`, `prompts/list` ve `prompts/get` kullanılır; yetenekler `tools` ve `prompts`'tur. Desteklenen sürümler `2025-11-25` ve `2025-06-18`'dir: istenen sürüm destekleniyorsa o, değilse `2025-11-25` cevaplanır. Daha eski sürümler JSON-RPC batch ister ve `structuredContent` taşımaz, bu yüzden ilan edilmez; yeni `2026-07-28` stateless/discovery sürümü de destekleniyor diye ilan edilmez. [Resmî lifecycle](https://modelcontextprotocol.io/specification/2025-11-25/basic/lifecycle), [stdio taşıması](https://modelcontextprotocol.io/specification/2025-11-25/basic/transports), [sürüm geçişi](https://ts.sdk.modelcontextprotocol.io/v2/protocol-versions).

İstemcinin MCP yapılandırmasında derlediği veya kurduğu gerçek `desen` binary'sinin tam yolu kullanılır:

```json
{"mcpServers":{"desen":{"command":"/ABSOLUTE/PATH/TO/desen","args":["mcp"]}}}
```

`initialize` talimatı ontoloji öncelikli rehberi, üç çalışma modunu (her biri `open` eklenecek tür vermezse core'un varsayılan `additions`'ıyla), aracın kullanımını ve host notunu verir ([agent.md](agent.md#önce-ontoloji)). Talimatı iletmeyen istemci için araç açıklaması aynı metinlerden politika, kullanım ve host notunu taşır; politika önce gelir. Docs'tan kesilen yayımlanmış referans bir host'un sistem istemi içindir; `desen mcp` onu sunmaz. İlk araç girdisi `{"request":{"api":1,"method":"capabilities"}}` olur. `desen_authoring` aracı aşağıdaki ortak API isteğini alır; method listesi core'un gerçek method'larından, komut `op` listesi editor'ün komut türlerinden gelir. Host bir method'u araçtan çıkarabilir; çıkarılan method listede yer almaz ve çağrısı reddedilir. Agent kuralı: adı verilmezse engine'in adını alan her komut türü, yani `add`, `create` ve `rename` ([08](language/08-document-editor.md) §8.3, `name` alanı; core'da `authoring::NAMED_KINDS`), boş olmayan metin `name` taşır. Araç şeması bunu `allOf`/`if`/`then` ile söyler; doğrulama adsız isteği oturuma ulaşmadan `invalid-tool-input` ile reddeder, belge ve revision değişmez. Bilinmeyen method veya `op` oturuma geçer ve core'un kendi hatasıyla döner. Genel editor'de ad insan için isteğe bağlı kalır; `review`'ın `unnamed-add` bulgusu kabul güvencesidir. Core retleri `isError` ve `structuredContent` ile, JSON-RPC zarf hataları RPC error olarak döner. Notification mutasyon isteği sayılmaz ve belgeyi değiştirmez. Aynı anda tek araç çağrısı bekler; o sırada gelen `tools/call` `-32000` ile reddedilir. [Resmî araç sözleşmesi](https://modelcontextprotocol.io/specification/2025-11-25/server/tools).

`prompts/list` tek prompt `desen-work`'ü listeler. Argümanları zorunlu `mode` (`new`, `existing` veya `selection`), zorunlu `request` (tasarımcının isteği) ve isteğe bağlı `roots`'tur: satır başına bir identity veya page dosyası; `selection`'da en az bir root gerekir, `existing` root almaz, root yinelenemez. `prompts/get` tek `user` mesajı verir: modun rehberi, `open`'ın alacağı tam `scope` JSON'u, page ve seçim (prompt'ta `null`) ve tasarımcının sözleri olarak işaretlenip JSON string'i olarak alıntılanan istek. Geçersiz veya eksik argüman ve bilinmeyen prompt `-32602` verir. Mesaj yalnız gösterir; kapsamı metin değil oturum uygular: agent `open`'a bu kapsamı verince [çalışma kapsamı](#çalışma-kapsamı) geçerli olur. Mod metni kapsamın gerçek `additions`'ını adlar. İşin `WorkScope`'unu host'un model çağrısından önce oturuma bağlaması (modelin `open`'ı araçtan çıkarılmış ya da reddedilmiş olarak) planlıdır: IDE'de `desen mcp` ve `desen api --package` host işinde, App'te App backend'inin ortak hatta bağlanmasında ([agent.md](agent.md#bugün-ve-plan)). [Resmî prompt sözleşmesi](https://modelcontextprotocol.io/specification/2025-11-25/server/prompts).

MCP zarfının sayısal `id`'si de aşağıdaki güvenli ondalık tamsayı kuralını kullanır; zarf ayrıca string kimlik kabul eder. İç `request` özgün JSON byte'larıyla core'a geçer; kimliği yeniden serileştirme sırasında yuvarlanmaz.

MCP istek kimliği metin veya `-9007199254740991` ile `9007199254740991` arasında ondalık tamsayıdır. Kesir, exponent veya bu aralığın dışındaki numeric kimlik, yuvarlanmış bir kimlikle cevaplanmadan `-32600` ve `id: null` ile reddedilir. Metin kimlikleri Unicode normalizasyonu yapılmadan korunur.

İstemci dosyaları verir ve sonucu kendi yetkili kaydetme yoluyla kullanır; bu bağlantı ayrı çalışan App'in açık editor'üne veya ChatGPT/Claude hesap kotasına erişim sağlamaz. Gerçek Cursor istemcisinde kabul, stdio protokol testinden ayrı kaydedilir.

## İstek ve cevap

```json
{"api":1,"id":"request-1","method":"capabilities"}
```

`api` zorunlu protokol sürümüdür; dil major'ü, engine sürümü ve shell wire sürümünden ayrıdır. `id` isteğe bağlı string, null, boolean veya güvenli tamsayıdır; yoksa cevapta `null` olur. Sayısal kimlik ondalık tamsayı yazımıyla ve ±9007199254740991 aralığında olmalıdır; kesir, üs ve `-0` kabul edilmez. Böylece kimlik yuvarlanarak geri dönmez; desteklenmeyen kimlik `invalid-request` ve `id: null` verir. Bu protokol sınırı JSON motorunun ordinary sayı değerlerini değiştirmez. Bilinmeyen veya yinelenen alanlar reddedilir. Her cevap `api`, `id`, `revision`, `ok` taşır. Başarıda `result`; rette `error: {code,message,diagnostics}` bulunur. Varsa ayrı `error.draft` reddedilen adayı gösterir; kabul edilmiş belge değildir.

Bir isteğin byte bütçesi `capabilities.max_request_bytes` ile bildirilir; mevcut engine'in tek text değerinin en büyük UTF-8 byte boyutundan türetilir. Package, değer derinliği ve koleksiyon sınırları ayrıca geçerlidir. Aşırı uzun satırın kalanı tüketilir; sonraki istek ayrı işlenir. Geçersiz UTF-8 veya JSON oturumu değiştirmez.

## İşlemler

| Method | Girdi ve anlamı |
|---|---|
| `capabilities` | API/dil/engine sürümleri, uygulanan method'lar ve komut kind'ları, byte sınırı, mevcut seçenek kapsamı ve `work_scope` modları/türleri |
| `open` | `files` ile package açar; mevcut belgenin yerine geçiyorsa `expected_revision` gerekir; isteğe bağlı `scope` [çalışma kapsamını](#çalışma-kapsamı) verir |
| `inspect` | Kabul edilmiş belgenin canonical dosyaları, node→satır eşlemesi, page, seçim ve çalışma kapsamı |
| `format` | Aynı snapshot; oturumu veya diski değiştirmez |
| `check` | Dil tanıları ile gerçek compiler'ın desteklemediği kullanımları ayrı verir; `valid` ile `runnable` ayrıdır |
| `outline` | Authored satırlardan sınırlı [yapısal özet](#sınırlı-okumalar); salt okumadır |
| `subtree` | `target` node'unun veya `.dsn` dosyasının canonical satırları ve içindeki identity'ler; salt okumadır |
| `options` | `query` için mevcut `Editor::options` seçenekleri; yalnız uygulanan yapısal kapsam. Kapsamlı oturumda yalnız [kapsamın kabul ettiği](#yapısal-seçenek-sorguları) seçenekler |
| `complete` | `expected_revision`, aynı `query`, seçilmiş `input` label'ı ve literal `text`; `Editor::complete` ile global doğrulanmış önizleme önerisi |
| `value-controls` | `target` satırının tür/aday bilgisi; global geçerlilik garantisi vermez |
| `builder-start` | `expected_revision` ve satır identity'si `target`; ortak kısmi tipli değer kurucusunu başlatır |
| `builder-answer` | `expected_revision`, `builder` token'ı ve `choice` kimliği; literal seçenek için ayrıca `text` |
| `builder-finish` | `expected_revision` ve `builder`; tamamlanmış değeri aynı önizleme/Apply akışına verir |
| `preview` | Sürüm korumalı komutların aday snapshot'ını ve tek kullanımlık son öneri token'ını üretir |
| `apply` | Sürüm korumalı komutları veya önizlenen önerinin tam adayını kabul eder |
| `review` | Açılıştaki belgeden kabul edilmiş belgeye olan değişikliğin [yapısal incelemesi](#yapısal-inceleme); salt okumadır |
| `changes` | İsteğe bağlı `after`; doğrulanmış [checkpoint'ler](#değişiklik-günlüğü-ve-checkpoint) ve bekleyen işlemlerin durumu; salt okumadır |
| `change-set` | Bütün checkpoint'lerin açılan belgeden tek atomik kaydı, aynı replay ile doğrulanmış; salt okumadır |

İşlemler yalnız `capabilities.methods` içinde ilan edildiklerinde kullanılabilir. `value_builder: "typed-partial"`, tam §8.6 desteği değildir. Dilde veya schema'da bir yapının bulunması, bu engine'de çalıştığını ya da API'da oluşturulabildiğini göstermez.

`builder-start` ve `builder-answer` cevabı `builder`, `target`, `draft` ve `question` taşır. Soru beklenen type ve `id`, `label`, `input` alanları olan seçenekleri verir; literal olmayan seçenekte `input` null'dır. Tamamlandığında soru null olur. Her başarılı `builder-answer` yeni kurucu token'ı verir; eski soruya verilen cevap reddedilir. Başarılı belge veya bağlam değişikliği kurucuyu geçersizleştirir; bellekte yalnız son kurucu tutulur. `builder-finish` bir öneri token'ı üretir; kabul için ayrıca `apply` gerekir.

İlk kurucu dilimi şunları taşır:

- Skaler literal'ler; checker'ın hedef konumda çözdüğü uygun scope, token ve thing referansları; doğrudan ontology handler'larının `event` alanları.
- Boolean koşullar; `not`, eksi işareti, `and`, `or`, `==`, `!=`, toplama ve çıkarma; desteklenen türlerde list ve action listesi.
- Mevcut kayıtları koruyarak `state.local`'e boolean, number, text, length, duration, angle veya color entry'si ekleme; yazılabilir `$…` hedeflerine `set`, boolean için `toggle`, number için `increment`; checker'ın izin verdiği yerde unary contract action çağrısı ve tipli argument'ları.

Record, match, lambda, genel function kurma, bind argument'ları ve diğer declaration biçimleri yoktur. Optional değerle test, dala özgü type daraltması, runtime readout keşfi, custom/capture/listen handler scope'ları ve `logic.when(..., changes)` payload'ı tamamlanmadı. Bu dilim bütün tamamlanabilir seçenekleri listelediğini iddia etmez; sunduğu her adımın gerçek tamamlama adayı aynı global checker ile doğrulanır. Literal dışındaki cevaplara Desen kaynak metni verilmez; istemci bilinmeyen bir choice uyduramaz. Değer veya action hedefinin adı hole ise sonuç uygulanamaz; taslak kabul edilmiş belgeden ayrıdır.

## Kaynak ve değerler

`files`, package'a göreli path→içerik nesnesidir. Metin dosyası JSON string; binary dosya `{ "base64": "...", "mime": "..." }` biçimindedir. Path'ler göreli, benzersiz ve traversal içermeyen yollardır; base64 canonical ve padded olmalıdır. Kaynak açma parse edilmemiş dosya kaybına yol açacaksa bütünüyle reddedilir; checker hatalı belgeler mevcut editor sözleşmesiyle açılabilir. Asset ve vendor içerikleri bu engine onları çalıştırmasa da snapshot'ta korunur.

Komutlar [editor komut record'larıdır](language/08-document-editor.md). JSON primitive/list/record değerleri tipli komut sınırına çevrilir; `op`, `kind`, placement ve benzeri symbol alanları JSON string ile taşınır. Düşük seviyeli kaynak girdisi `{"$desen":"..."}` mevcut value parser'ını kullanır. `{"$type":"..."}` type parser'ını seçer; declaration alanına type yazarken de kullanılır. Komutun gerçek `type` alanında `$desen` girdisi de type parser'ına gider; ordinary veri record'unda `type` adlı alan bu anlamı kazanmaz. Bu kaynak girdileri tam tipli ajan kurucusu değildir.

```json
{"api":1,"method":"open","files":{"package.dsn":"desen 1\n\npackage acme/example\n  version: \"0.0.0\"\n  engine: \"1.0\"\n","pages/work.dsn":"page work\n\nthing card\n"}}
```

## Sürüm ve atomik uygulama

`revision`, yalnız bu oturumda anlamlı opak metindir. İstemci okuduğu değeri kopyalar; kendisi üretmez. Kabul edilmiş belge, authored map sırası, page veya seçim değişirse yeni revision gelir. Başarılı yeniden açma da yeni revision üretir. `preview` ve salt okumalar revision'ı değiştirmez.

`preview`/`apply`, `expected_revision` ve `commands` listesi alır. `atomic` varsayılan `true`'dur ve mevcut `run-commands` kullanılır. `false` tam bir komut ister ve `run-command` kullanır. İsteğe bağlı `page`/`selection` komut bağlamını adayda değiştirir; ret durumunda kabul edilmiş bağlam korunur. Yerel komut geçerliliği ile global seçenek geçerliliği [§8.4](language/08-document-editor.md)'teki ayrımı korur.

`preview` cevabındaki `proposal` token'ı aynı revision ile `apply`'a verilebilir. Bu istekte commands/bağlam alanları tekrar gönderilmez; gösterilen tam aday kabul edilir. Bellekte yalnız son öneri tutulur; yeni preview öncekinin yerini alır, başarılı `apply` öneriyi tüketir. Eski revision hiçbir şeyi yazmaz. Ret, bozuk istek veya başarısız yeniden açma mevcut belgeyi ve geçerli öneriyi korur.

Oturum diske Save veya kalıcı history yazmaz. Aktif editor'e bağlayan host, insan ve AI yazımlarını aynı belge sahibinde karşılaştırmalıdır. Ayrı CLI oturumunu güncel olmayan kaydedilmiş dosyalardan açmak, canlı tasarımcı düzenlemelerini koruma kanıtı değildir. Tasarımın kalıcı kaydı, sahibinin gerçek store/Save akışıdır.

Rust host, son kabul edilmiş komut işlemini `Session::take_applied_transaction()` ile bir kez alabilir. `CommandTransaction`, tam `commands` listesi, komuta verilen `page`/`selection` bağlamı ve `atomic` değerini taşır; bu bir JSON method'u veya kalıcı history değildir. `complete` ve `builder-finish` önerilerinin kaydı yalnız gerçek `apply` sonrasında alınır. Başarılı no-op veya yalnız bağlam işlemi de kaydedilir; preview ve retler son kaydı değiştirmez, başarılı `open` temizler. Bellekte yalnız son kayıt tutulur.

`editor::command_value` Rust komutunu ortak komut record'una çevirir. `CommandTransaction::to_json()` değer kaynaklarını `$desen`, gerçek type node'larını `$type` etiketiyle taşır; böylece symbol/text ve type ayrımı tekrar girişte korunur. Runner'ın kullanmadığı düz `type` verisi JSON verisi olarak kalır ve tekrar type olarak parse edilmez. Bu kayıt, revision kontrolünün veya açık belge sahibinin yerine geçmez.

## Yapısal inceleme

`review` alan almaz ve belgeyi değiştirmez. Taban, oturumun başarılı `open` ile açtığı belgedir. İnceleme tabandan kabul edilmiş belgeye olan değişikliği ve o zamandan beri kabul edilmiş komut kayıtlarını okur. Cevap `{findings:[{code,identity,related,message,blocking}],blocking}` biçimindedir; bulgu bir node göstermiyorsa `identity` null'dır. Rust host aynı işlevi `authoring::review(provenance, after, commands)` ile çağırır.

Oturum tabanı bir `Provenance` olarak tutar: taban belge ve sonraki her kabul edilmiş işlemin identity taşımaları ([08](language/08-document-editor.md) §6.1). Doğrudan `apply`, preview token'ı, `complete` ve `builder-finish` aynı birleştirmeyi kullanır; önerinin taşıması token'ıyla saklanır, ret ve preview tabanı değiştirmez. Kendisi, bir atası veya page'i yeniden adlandırılan ya da taşınan taban node'u yeni değildir. Adını dosyasından alan node (page, template root'u, collection, sample) dosyası yeniden adlandırılınca yeni dosyanın adını alır. Taşınan veya silinen bir node'un adını sonradan alan node ise yenidir. Rust host bu değeri `Session::provenance()` ile okur; `mapped_things()` taban thing'lerinin bugünkü identity'leridir.

Bulgular yalnız yapısaldır; thing adı, rolü, page adı veya örnek içerik test edilmez:

- `unnamed-add`: `name` alanı olmayan bir `add`, `create` veya `rename` kaydı; [08](language/08-document-editor.md) §8.3'e göre adı verilmeyen bu üç tür engine'in adını alır (`NAMED_KINDS`). Identity `rename`'in hedefi, `add`'in placement hedefidir; `create`'te yoktur. Kural ve engelleyici sınıf aynı olduğu için `rename` ayrı kod almaz.
- `literal-spread`: tabanda olmayan bir D2113 veya D2114 uyarısı ([03](language/03-things.md) §9). Taban uyarısı yalnız aynı kod ve mesajla, node'unun `Provenance` ile eşlenen identity'sinde ve uyarının satırının değeri değişmeden durduğunda eski sayılır. Değer canonical biçimiyle karşılaştırılır: uyarı veren map'te bir değeri değiştirmek, key eklemek veya çıkarmak yeni bulgudur.
- `template-match`: yeni bir alt ağaç, bir template root'unun yapısını instance olmadan yazar. Template'in tanım satırları (`structure.template`, `structure.parameters`, `structure.example`) karşılaştırmaya girmez; `related` template'tir.
- `repeated-structure`: aynı yapıdaki iki veya daha fazla yeni alt ağaç. `related` grubun diğer üyeleridir; mesaj, farklı yaprakları parameter olarak taşıyan bir template önerir.

İki yapı, satır key'leri, metin olmayan değerleri ve çocuklarının yapıları sırayla eşitse eşittir. Metin değerleri parameter olabileceği için farklı olabilir; adlar yapıya girmez. Aday alt ağaç yenidir (hiçbir taban thing'inin görüntüsü değildir), instance veya template root değildir ve instance olmayan en az bir çocuğu vardır: çocuklarının hepsi instance olan alt ağaç parçalarını zaten yeniden kullanır. Bulgu verilen alt ağacın içindekiler ayrıca bildirilmez. Yapılar her thing için bir kez, aşağıdan yukarı hesaplanır.

Bugün bütün bulgular `blocking`'dir. `review`, agent değişiklik kümelerinin kabul temelidir: [checkpoint kabulü](#değişiklik-günlüğü-ve-checkpoint) aynı işlevi kullanır; App Apply bağlantısı planlıdır ([ortak agent hattı](decisions/shared-agent-pipeline.md)). Kabul edilmiş komut kayıtları bir isteğin byte bütçesi ve koleksiyon sınırı içinde tutulur. Sınır aşılırsa değişiklik bir kısmıyla incelenmez; `review` `journal-overflow` hatası verir ve yeniden `open` gerekir. Başarılı `open` tabanı, taşımaları ve kayıtları sıfırlar.

## Çalışma kapsamı

Host `open` isteğine isteğe bağlı `scope: {mode, roots?, additions?}` verir ([ortak agent hattı](decisions/shared-agent-pipeline.md) madde 5). Rust host aynı değeri `WorkScope` olarak `Session::scope()` ile okur; `WorkScope::read` `open`'ın okuyucusudur (aynı varsayılan ve retler, `invalid-scope` mesajı), `ScopeMode::default_additions` tablodaki varsayılanlardır. Yargı crate içindeki `scope_allows` işlevidir; adayı yapan işlemin identity taşımalarını da okur. Bu taşımalar oturumun komut yolundan geldiği için Rust host kapsamı `Session` üzerinden uygular. Kapsamsız oturum eskisi gibi çalışır.

| Mod | `roots` | `additions` |
|---|---|---|
| `existing` | Bütün package; alan verilmez | Gerekmez; alan verilmez |
| `new` | Verilen identity'ler, yoksa `[]`. Boş projede açılış iskeleti, ör. `package.dsn#manifest` ve `pages/page-1.dsn` ([08](language/08-document-editor.md) §8.11) | Varsayılan `page`, `template`, `type`, `collection`, `token` |
| `selection` | Boş olmayan seçili identity listesi | Varsayılan `template`, `type`, `collection`, `token`; `page` verilemez |

Root, açılan belgenin line map identity'si ([08](language/08-document-editor.md) §6.1, §6.3) ya da dosya path'idir; page komutlardaki gibi dosyasıyla adlanır. Bilinmeyen veya yinelenen alan, bilinmeyen mod ya da tür, yinelenen liste girdisi ve moda aykırı liste `invalid-scope`; belgede olmayan root `unknown-scope-target` verir, kapsam sessizce genişlemez. Kapsamla açılan oturumda sonraki her `open` `scope-locked` ile reddedilir; model daha geniş kapsamla yeniden açamaz. Her snapshot `scope` alanını taşır: kapsamsız oturumda `null`, `existing`'de liste alanları `null`.

Yargı, kabul edilmiş belge ile aday arasındaki yapısal identity farkını okur; komut kaydını değil. Fark adayın identity uzayında alınır: kabul edilmiş her node, adayı yapan işlemin taşımalarıyla ([08](language/08-document-editor.md) §6.1) adaydaki yerine eşlenir. İşlemin sildiği veya taşıdığı node eski identity'sinde `removed`, yeni yerinde `added` olur; hiçbir kabul edilmiş node'un görüntüsü olmayan node da `added`'dır. Bu yüzden aynı batch'te silinip aynı ad, satır ve yerle yeniden eklenen alt ağaç, kaynak aynı okunsa da silme ve eklemedir. Node içeriği, kendi identity'si olan alt node'lar dışındaki alanlarıdır, notlar dahil (§7 madde 2). Sırası yazılan child'ların göreli sırası da eşlemeden sonra içeriğe girer: rename edilen child parent'ını değiştirmez; başka parent'tan gelen veya oraya giden child iki parent'ın da değişikliğidir. Yalnız yeni child kazanan veya silinen child kaybeden node değişmiş sayılmaz; o child kendi başına yargılanır. Böylece rename'in yeniden yazdığı referanslar, move hedefi, delete, batch, declaration entry'leri, placement'lar ve child sırası farka girer. Yalnız aynı olduğu ucuz testle kanıtlanamayan veya işlemin node taşıdığı dosyalar karşılaştırılır. Farktaki identity yalnız şu durumlarda izinlidir:

1. Bir root'un içindedir; read-only ile aynı önek testi. Root'lar tabandan kabul edilmiş belgedeki yerlerine `Provenance` ile, oradan adaydaki yerlerine adayın taşımalarıyla izlenir. `removed` ve `changed` kabul edilmiş belgedeki, `added` adaydaki root'a göre yargılanır. Seçili root'un rename'i veya taşınması alt ağacını kapsamda tutar; taşınan root'un eski ve yeni parent'ı ise ayrıca yargılanır.
2. Kendisi ya da bir atası oturumun sahip olduğu node'dur; eklenen node için adaydaki kendisi ve atalarının kabul edilmiş belgedeki karşılıkları alınır. Sahiplik türetilir: kabul edilmiş belgede olup bir taban node'unun bugünkü yeri olmayan identity'ler. Model bildiremez; reddedilen aday kabul edilmiş belgeyi ve `Provenance`'ı değiştirmediği için kapsamı genişletmez.
3. Tabanda olmayan ve hiçbir kabul edilmiş node'un görüntüsü olmayan, türü `additions` içinde yepyeni bir tanıma aittir: `page` yeni `pages/*.dsn`, `template` yeni `templates/*.dsn`, `collection` yeni `variables/*.dsn`, `type` `types.dsn` veya contract'ta yeni type, `token` var olan bir collection'a yeni entry; collection'ın diğer satırları değişmez.

Diğer her fark bulgudur. Ret `out-of-scope` kodu ve `error.diagnostics` içinde `{code,identity,change,reason}` bulgularıyla döner (`change`: `added`, `removed`, `changed`); kabul edilmiş belge, revision ve son öneri değişmez. Denetim oturumun iki tek noktasındadır: aday kabulü (`apply`, öneri token'ının `apply`'ı) ve öneri üretimi (`preview`, `complete`, `builder-finish`); kapsam dışı değişiklik token taşıyamaz. `options` aynı işlevle [süzülür](#yapısal-seçenek-sorguları). Thing adı, rolü veya page adı test edilmez. Aynı işlev ikinci bulgu sınıfı `policy-weakened`'ı ayırır; bu dil sürümünde token politikası olmadığı için henüz üretilmez. Collection oluşturan veya token entry'si ekleyen komut henüz yoktur; o komutlar aynı farkı kullanacak. Kapsamın App/IDE bağlantısı planlıdır ([agent.md](agent.md#bugün-ve-plan)).

## Değişiklik günlüğü ve checkpoint

Oturum `open`'dan beri kabul edilmiş işlemleri doğrulanmış checkpoint'lere kapatır ([ortak agent hattı](decisions/shared-agent-pipeline.md) madde 7). Kabul edilen her işlem önce bekler. Her kabulden sonra, kabul edilmiş belgenin dosyaları son checkpoint'inkinden (ilkinden önce açılan belgeden) farklıysa ve bu belge için üç koşul birlikte tutuyorsa bekleyen bütün işlemler tek yeni checkpoint olur:

1. **Çalıştırılabilir.** `check` bütün package için `runnable:true` verir: hata ve desteklenmeyen kullanım yoktur. Koşul mutlaktır, son checkpoint'e göre fark değildir: açılan belgede zaten olan bir hata (ör. D1007) veya desteklenmeyen kullanım, bir işlem onu giderene kadar her checkpoint'i engeller.
2. **İnceleme.** `review`'ın cevabı (açılan belgeden kabul edilmiş belgeye, o zamandan beri kabul edilmiş komutlarla) engelleyici bulgu içermez.
3. **Bağımsız replay.** Checkpoint'in tek atomik komut listesi API komutu olarak kodlanıp geri okunur ve genel `run-commands` ile son checkpoint belgesinden, onun page ve seçimiyle çalıştırılır. Dosyalar SHA-256 ve uzunlukça, page ve seçim kabul edilmiş belgeyle aynı olmalıdır. Liste, bekleyen her işlemin komutlarını, işlemin başladığı page'i açan `open` ve seçimini kuran `select` ardından sırayla taşır.

Bir koşul tutmazsa işlemler bekler; sonraki bir işlem onları tamamlayabilir. Yarım işlem veya çalıştırılamayan belge checkpoint olmaz. Bu kurallar yalnız günlüğe aittir: `apply`, `preview` ve taslaklar değişmez ([08](language/08-document-editor.md) §8.4, §11); düşük seviyeli `apply` yalnız yazdığı node'larda yeni hatayı reddeder. Kapsam ikinci kez denetlenmez: günlüğe yalnız `scope_allows`'un kabul ettiği işlemler girer. Dosyaları son checkpoint'teki gibi bırakan bekleyen işlemler (ör. yalnız seçim) bir şey kapatmaz, sonraki checkpoint'e katılır. İnceleme açılıştan beri birikimlidir: adsız bir `add`, `create` veya `rename` kaydı sonraki her checkpoint'i engeller.

`changes {after?}` `{sequence,checkpoints,pending}` döner. `sequence` son checkpoint'in sırasıdır, yoksa 0. `checkpoints`, sırası `after`'dan (varsayılan 0) büyük olanlardır; son sıradan büyük `after` `unknown-checkpoint` hatasıdır. Her checkpoint:

```text
{"sequence","transactions","commands","page","selection",
 "files":[{"path","before":{"sha256","bytes"}|null,"after":{"sha256","bytes"}|null}],
 "added","removed","changed","review":{"findings","blocking":false}}
```

`sequence` 1'den başlar ve değişmez; `transactions` kapsadığı kabul edilmiş işlem sayısıdır. `commands` `apply`'ın aldığı biçimdedir; `page` ve `selection` komutların başladığı bağlamdır, yani önceki checkpoint'in sonu. `files` değişen dosyaları içerikleri yerine SHA-256 ve byte uzunluğuyla verir: metin dosyasının UTF-8 byte'ları, diğer dosyanın kendi byte'ları; yeni dosyada `before`, silinen dosyada `after` null'dır. Yeni içerik `inspect`'ten okunur; planlanan disk korumalı kayıt `before`'u diskteki dosyayla karşılaştıracak. `added`, `removed` ve `changed`, [çalışma kapsamının](#çalışma-kapsamı) yapısal farkıyla son checkpoint'ten bu checkpoint'e değişen identity'lerdir. `pending` `{transactions,blocking,errors,unsupported,refusal}`'dır: bekleyen işlem sayısı, engelleyici inceleme bulguları, açıklama olarak yeni hatalar ve yeni desteklenmeyen kullanımlar, ve tutmayan kural `refusal` `{code,message,diagnostics}` (yoksa null). Yeni tanı son checkpoint belgesinde olmayandır; eski tanıların yerleri bekleyen işlemlerin identity taşımalarıyla izlenir ([08](language/08-document-editor.md) §8.4 madde 4). Başka yerde doğan hata (ör. silinen thing'e kalan `@field` referansı) ve bırakılan hole (`?`) yenidir. `refusal` kodu `journal-overflow`; `not-runnable`, `diagnostics` içinde bütün package'ın hataları ve desteklenmeyen kullanımlarıyla; `replay-differs` veya replay'in komut reddi, kendi tanılarıyla olur. Dolu inceleme günlüğü yeniden `open` gerektirdiği için önce gelir.

`change-set` alan almaz; bütün checkpoint'leri açılan belgeden tek atomik kayda birleştirir. Alanlar aynıdır: `sequence` son checkpoint, `page` ve `selection` açılış bağlamı, `review` son checkpoint'inki. Aynı replay kuralıyla son checkpoint belgesine ulaştığı doğrulanır; bekleyen işlemler girmez. Sonu, yani son checkpoint belgesi (yoksa açılan belge) çalıştırılabilir değilse aynı tanılarla `not-runnable` hatası verir. IDE kaydı ve App Apply bunu kullanacak (planlı, [agent.md](agent.md#bugün-ve-plan)).

Günlük, checkpoint'lerin kodlanmış byte'larını ve bekleyen komutların byte'larını birlikte bir isteğin byte bütçesinde, komut, dosya ve identity girdilerini engine koleksiyon sınırında tutar. Sınır aşılırsa sessizce kesmez: hiçbir şey tutmaz, `changes` ve `change-set` `changes-overflow` verir ve yeniden `open` gerekir. Başarılı `open` günlüğü sıfırlar; sıra yeniden 1'den başlar.

## Yapısal seçenek sorguları

`query.name`, `command`, `open-page`, `select-target`, `add-placement`, `set-target`, `set-value`, `remove-target`, `move-target`, `move-placement`, `delete-target`, `rename-target`, `rename-name`, `create-kind`, `create-name`, `place-target`, `place-x`, `place-y` veya `set-entry-target` olur. Gereken `target`, `kind` ve `level` alanları core'un ilgili `Query` türüyle aynı anlamdadır. Seçenekler kabul edilmiş oturumun page/seçim bağlamını okur.

Cevap her choice'un label, kind ve değerini verir. Sonlu tam seçenekler mevcut editor'ün global geçerlilik kontrolünden gelir; serbest input etiketi henüz yazılacak bir değer değildir. Global tamamlanabilirlik, `Editor::complete` yoluyla tamamlandığında korunur; düşük seviyeli `apply`'ın yerel komut kontrolü bunun yerine geçmez. İstemci eksik kapsamı yetenek olarak uydurmaz.

Kapsamla açılan oturumda editor her seçeneği yargılarken zaten kurduğu adayı, komutun identity taşımalarıyla birlikte `apply`/`preview`'ın kullandığı `scope_allows`'a da verir; kapsamın reddettiği aday seçenek olmaz. Bu ikinci bir izin yolu değil, editor'ün crate içi kabul kancasıdır. Kademeli sorular da aynı yargıyla daralır: `command` yalnız kapsam içinde tamamlanabilen komutları, `set-target` ve `set-value` yalnız kapsam içi satır ve değerleri, `delete-target`, `rename-target`, `move-target`, `place-target`, `set-entry-target` yalnız kapsamın izin verdiği hedefleri, `add-placement` ve `move-placement` yalnız izinli yerleşimleri, `create-kind`/`create-name` yalnız `additions` türlerini sunar. `new` modunda yeni page, template, type ve oturumun yarattığı node'lara eklemeler sunulmaya devam eder; tabandaki kapsam dışı satır sunulmaz. `open` ve `select` belgeyi değiştirmediği için süzülmez. Değişmediği ucuz testle kanıtlanan dosyalar karşılaştırılmaz; tabanın identity'leri bir sorguda bir kez okunur. Kapsamsız oturumda seçenekler değişmez. `complete` ve `builder-finish` sonucu yine öneri anında aynı işlevle denetlenir.

## Sınırlı okumalar

İki salt okuma agent'ın projeyi tanımasını sağlar ([ortak agent hattı](decisions/shared-agent-pipeline.md) madde 5). İkisi de yalnız kabul edilmiş belgenin authored satırlarını okur; revision'ı değiştirmez, çizim, ölçüm veya varsayılan değer üretmez. Değerler canonical tek satır kaynak metniyle, yalnız bir satır onları taşıyorsa verilir; yoksa `null`dır.

`outline` alan almaz ve şu biçimi döner (değerler gösterilmeden):

```text
{"manifest":{"identity","package","entry"},"pages":[{"identity","roots":[{"identity","screen","size","placement"}]}],
 "templates":[{"identity","parameters":[{"identity","name","type","default"}],"examples"}],
 "collections":[{"identity","type","axis":{"name","modes"},"entries"}],"types":[{"identity","fields","alias"}],
 "members":[{"identity","parameters","result"}],"assets":[],"diagnostics":{"errors","warnings","unsupported"},"truncated":false}
```

Root'un `screen` alanı `structure.screen` satırının değeri, `size` `geometry.size` altındaki authored satırları, `placement` page'deki authored konumudur. Template örnek adları compiler'ın okuduğu gibidir: list biçiminde kayıt başına bir ad (adsızsa `null`), record biçiminde tek adsız örnek. `types` önce `contract.dsn`, sonra `types.dsn` type'larıdır; `members` contract'ın `data` ve `action` üyeleridir. `assets` package'ın `assets/` dosya yollarıdır. Tanı sayıları `check` ile aynı checker'dan ve desteklenmeyen kullanımlardan gelir. Liste öğeleri sabit sırayla bir isteğin byte bütçesi ve engine koleksiyon sınırı içinde verilir; sığmayan ilk öğe ve sonrası bırakılır, `truncated: true` olur. Sessiz kesme yoktur.

`subtree` `target` alır: line map identity'si ([08](language/08-document-editor.md) §6.3) ya da yazdırılan bir `.dsn` dosya yolu. Cevap `{identity,text,lines,truncated}`'dır. `text` hedefin canonical satırlarıdır. Line map yalnız başlangıç satırını verir; bitişi printer'ın node için işaretlediği tam metinden gelir: node'un kendi `before` yorumlarından son satırına kadar, değeri, alt node'ları ve `end` yorumları dahil. Üst node'un kapanış satırı ve sonraki node alınmaz. Satırını başka node'larla paylaşan node yalnız o satırı alır; kendi metni olmayan type key'i ve `#file` line map'teki satırını alır. Dosya yolu bütün dosyayı verir. `lines` read-only önek testiyle hedefin içindeki identity'leri `path:line` ile verir. Page'in root'ları `page:` node'unun içinde değil dosyasındadır; bütün page için dosya yolu kullanılır. Bilinmeyen hedef, asset veya yazdırılmayan dosya `unknown-identity` hatasıdır. Satırlar ve identity'ler aynı bütçeyle sınırlıdır; aşılırsa `truncated: true` olur.

Kaynak testleri ve yeni mimari doğrulamasının durumu: [yazarlık API testleri](authoring-api-tests.md).

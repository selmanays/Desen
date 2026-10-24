---
type: plan
status: planned
scope: core
---

# AI Agent

Son güncelleme: 2026-10-24

Agent Desen kaynağını genel yazarlık oturumuyla değiştirir: inspect, options, check, preview, apply, atomik `run-commands` ve revision. IDE'deki agent ile Desen App'teki AI aynı hattı kullanacak; agent App arayüzünü sürmez ([ortak agent hattı kararı](decisions/shared-agent-pipeline.md)). App bu hattın görüntüleme, insan düzenleme, Save/history ve Publish istemcisi olacak. Bu belge plandır; çalışan kısım [kapsamda](engine-scope.md), [yazarlık API'sinde](authoring-api.md) ve App'in [AI notunda](../apps/desen-app/docs/ai-design.md) izlenir.

## Bugün ve plan

| Parça | Bugün çalışan | Plan |
|---|---|---|
| Oturum | `authoring::Session`: inspect, check, options, value-controls, typed-partial builder, preview, apply, atomik `run-commands`; `open`'da typed `WorkScope` (mod, roots, additions), kapsam dışı aday preview ve apply'da yapısal farkla reddedilir ([sözleşme](authoring-api.md#çalışma-kapsamı)); tabandaki token politikasını zayıflatan aday her modda `policy-weakened` ile reddedilir; kapsamlı oturumun review'u literal tasarım değerini engelleyici `token-literal` ile bildirir; `options` aynı yargıyla kapsama süzülür; sınırlı `outline` ve `subtree` okumaları ([sözleşme](authoring-api.md#sınırlı-okumalar)); her kabulden sonra review, bütün package tanıları ve bağımsız replay ile doğrulanan checkpoint günlüğü `changes` ve değişiklik kümesi `change-set` ([sözleşme](authoring-api.md#değişiklik-günlüğü-ve-checkpoint)); host'un sunduğu method'lar tek `Methods` değeridir (`Session::offer`; sunulmayan method `method-not-offered`); `Session::change_set_files()` değişiklik kümesini son belgenin dosyalarıyla verir; `desen mcp` `options`, `outline`, `subtree`, `changes` ve `change-set`'i tek `desen_authoring` aracıyla sunar | App'in kapsamı model çağrısından önce bağlaması (madde 8) ve süzgeçli seçenekleri, okumaları, checkpoint'leri ve değişiklik kümesini kullanması |
| IDE | `desen api`, `desen mcp`: `--package` olmadan bellekte, dosyaları istemci verir; `--package` ile host klasörü işin kapsamıyla model çağrısından önce açar, `open` sunmaz ve değişiklik kümesini `desen_save` (satır API'sinde host `save`) ile disk korumalı kaydeder ([sözleşme](authoring-api.md#paket-klasörü-ve-disk-korumalı-kayıt)) | Yeni paket iskeleti ve diskteki değişikliği birleştirme ([kurucu soruları](founder-questions.md)) |
| App | AI işi kendi rehberiyle private Session'da; bitince tek öneri, App Apply | App backend ortak hattın istemcisi olur |
| Rehber, araç, MCP | Framework'ün `desen-agent` crate'i: ontoloji öncelikli, moda göre rehber; tek `desen_authoring` araç tanımı, açıklaması politika, kullanım ve host notudur (`add`/`create`/`rename` boş olmayan ad ister, yoksa `invalid-tool-input`); taşımadan bağımsız MCP yaşam döngüsü (2025-11-25 ve 2025-06-18; araç ve `desen-work` prompt'u; host'un kendi araçları ve açtığı kapsama bağlı prompt); araç enum'u oturumun sunduğu `Methods`'tur; bağlam mesajı ([sözleşme](authoring-api.md#mcp-istemcisine-bağlanma)). `desen mcp` bunları kullanır. Docs'tan kesilen yayımlanmış referans (`guidance::reference`) bir host'un sistem istemi içindir; bugün hiçbir yol onu sunmaz. App kendi eski kopyalarıyla çalışır; eski App rehberi literal'leri hâlâ `structure.spread`'e toplatır | App backend aynı parçalara bağlanır, referansı sistem isteminde kullanır ve eski kopyalarını bırakır |

## Hat

- **İki host.** Rehber, araç tanımı, MCP yaşam döngüsü ve bağlam mesajı framework'ün `desen-agent` crate'indedir; değişiklik kümesi core oturumundadır. IDE'de `desen mcp` bugün bunları kullanır. App backend'in aynı parçalara bağlanması planlıdır; o zamana kadar App kendi eski kopyalarıyla çalışır. Geliştirici App olmadan başlayabilir: `desen mcp`/`desen api --package` klasörü açar ve disk korumalı kaydeder. Proje sonradan Open project ile App'e alınabilir ([kaynak düzeni](decisions/source-and-knowledge-architecture.md)).
- **Sağlayıcı sınırı.** Hesap, sağlayıcı taşıması, lease, kota ve HTTP App backend'inde ya da geliştiricinin host'unda kalır; tasarım yalnız contract ve binding ile bağlanır.
- **Bitiş.** İş son doğrulanmış değişiklik kümesiyle biter: IDE'de `desen_save` onu klasöre yazar; App'te Apply bağlantısı planlıdır. `done` editor komutu değildir; agent protokolüne aittir ([08](language/08-document-editor.md) §8.3 madde 9).

## Mimari

1. **Editor işlemleri typed komutlardır.** Normatif liste [08](language/08-document-editor.md) §8.3'tedir: `open`, `select`, `add`, `set`, `remove`, `duplicate`, `move`, `delete`, `create`, `place`, `set-entry`, `add-asset`, `rename`, `fix`, `undo`, `redo`; uygulanan alt küme [kapsamdadır](engine-scope.md). İnsan ve agent aynı komutları kullanır; history bu komutlarla çalışır. Proje açmak ve yeni proje komut değildir (§8.11); agent için host'un verdiği çalışma bağlamıdır (madde 8).
2. **Her parametre sonlu bir seçenek kümesinden gelir.** Engine kümeyi o anki belgeden ve `data.schema`'dan üretir:
   - **Yerleştirme:** mevcut thing'ler ve page'in boş alanı.
   - **Property:** thing'in var olan satırları ya da ontology ağacı, kademe kademe ([schema/00](language/schema/00-model.md) §15.7).
   - **Değer:** symbol union üyeleri ve boolean'lar; type'ı uyan token'lar; number ve length için collection entry'leri; action'lar için state'ler ve thing'ler; text için mevcut metinler ya da üretilen metin.
3. **İfadeler de seçimle kurulur.** Önce tür (sabit, token, state, runtime değeri, thing referansı, operatör, function, koşul, `match`, şablon, list, record, action), sonra parçaları seçilir ([08](language/08-document-editor.md) §8.6). Bugün API'nin typed-partial kurucusu bunun bir dilimidir.
4. **Uzunluğu değişken şeyler döngüyle kurulur.** List elemanı, record alanı, state tanımı ya da `match` kolu her adımda "bir tane daha" ya da "bitir" seçimidir.
5. **Adlar anlamlıdır.** Engine'in adı (`thing-3`; [08](language/08-document-editor.md) §8.7) insanın `add`'i için varsayılan seçenek olarak kalır. Agent çıktısında bu adlar kalmaz: thing'ler anlamlı İngilizce kebab-case ad alır (`login-form`); diğer tanımlar da anlamlı İngilizce ad alır ve kendi ad kurallarına uyar (type'lar büyük harfle başlar, VAR'lar tire içermez; [01](language/01-syntax.md) §4.1). Ad `add`'in ad alanıyla, `rename` ile ve adlı `create` ile verilir ([08](language/08-document-editor.md) §8.3). Ad verilmezse engine'in adını alan her komut türü (`add`, `create`, `rename`; §8.3'teki `name` alanı) agent'ta ad ister: araç şeması ve doğrulaması boş olmayan ad ister; adsız istek oturuma ulaşmadan `invalid-tool-input` ile döner. Genel editor'de ad insan için isteğe bağlı kalır; `review`'ın engelleyici `unnamed-add` bulgusu aynı üç türün adsız kaydı için kabul güvencesidir; kural ve engelleyici sınıf aynı olduğu için kod adı korunur ([sözleşme](authoring-api.md#yapısal-inceleme)). Görünen metinleri, örneğin bir button'ın label'ını, text model üretir; metin istemin dilindedir.
6. **`data.schema` seçenekleri de tanımlar.** Her property kaydı değerlerinin nasıl listeleneceğini söyler; ontology'ye eklenen her capability agent'a da kendiliğinden seçenek olur.
7. **Geçerlilik kurgu gereğidir.** Her komutun ya da atomik transaction'ın son adayında checker çalışır. Seçenekler global geçerlidir; düşük seviyeli `apply` yalnız yerel geçerliliği denetler ([08](language/08-document-editor.md) §8.4). Agent olmayan bir property uyduramaz.
8. **Bağlam bir mekanizmadır.** Agent kullanıcının isteğini, o anki belgeyi ve adımın bağlamını alır; belge `data.schema` ile birlikte agent'ın anlayacağı yapıda verilir. Yazma kapsamı istemdeki bir söz değil, host'un oturuma verdiği tek typed `WorkScope` değeridir: mod (`new` yeni proje, `existing` mevcut proje, `selection` seçili alan), `roots` identity kümesi ve `additions`, yani kapsam dışında eklenebilecek yeni tanım türleri; tek tür listesi template, type, variables collection ve mevcut bir collection'a tabanda olmayan yeni token entry'sidir (collection'ın mevcut satırları değişmez), Page yalnız `new` modunda; `new` modunda roots, boş bir proje açıldıysa açılış iskeletidir (manifest ve ilk page; [08](language/08-document-editor.md) §8.11), mevcut bir projede yeni çalışma için boştur. Taban oturum açılışındaki canonical belgedir; oturumun sahip olduğu küme türetilir (son kabul edilmiş durumda olup tabanda olmayan identity'ler), model onu bildiremez ve reddedilen deneme kapsamı genişletmez. Bir değişiklik yalnız identity bir `roots` önekinin içindeyse (read_only ile aynı yapısal test), identity ya da bir atası oturuma aitse ya da tabanda olmayan ve türü izinli yepyeni bir tanımsa kabul edilir. Fark, adayın identity taşımalarıyla eşlenmiş olarak okunur: silinip aynısı yeniden eklenen node yeni node'dur, seçili root'un rename'i kapsamı onunla taşır. Bu yargı core `authoring::Session`'da uygulanmıştır; kapsam dışı aday preview ve apply'da reddedilir ([sözleşme](authoring-api.md#çalışma-kapsamı)). Agent oturumu tabandaki token politikasını zayıflatamaz (`policy-weakened`): strict'i ya da scope'u kaldırmak veya daraltmak, tabandaki bir collection'ı silmek ya da type'ını değiştirmek, tabanın `var()` ile okuduğu entry'yi silmek, bir parametrenin `range`'ini ya da `var(c)` sınırını gevşetmek veya kaldırmak, template'i kalan sınırlı bir parametreyi silmek. Taban politikası açılışta bir kez okunur ve kapsamlı oturumda her modda, `existing` dahil, yargılanır; oturumun kendi kurduğu collection ve parametreler serbesttir. İnsan politikayı oturum dışında sıradan editor komutlarıyla değiştirir ve ikinci izin yolu yoktur. IDE'de `desen mcp`'nin `desen-work` prompt'u yalnız modu, `open`'a verilecek tam kapsamı ve isteği tek bağlam mesajında gösterir; bu host yaptırımı değildir. Oturum bir kapsamı yalnız `open` onu aldığında uygular. `--package` ile host işin `WorkScope`'unu model çağrısından önce oturuma bağlar: klasörü kapsamla açar, oturum `open` sunmaz (`method-not-offered`) ve prompt yalnız isteği alır. App'te aynısı App backend'inin ortak hatta bağlanmasıyla gelecek (planlı). Agent projeyi sınırlı okumalarla tanır: page'ler, template'ler, token collection'ları, type'lar ve contract. Core `Session`'da `inspect` canonical dosyaları, page'i ve seçimi; `outline` bunların authored satırlardan sınırlı özetini; `subtree` bir node'un canonical satırlarını verir; kapsamlı oturumda `options` yalnız kapsamın kabul ettiği seçenekleri sunar. Seçim tek başına yazma sınırı değildir; sınırı `WorkScope` koyar. `desen mcp` bunları, `changes` ve `change-set` ile birlikte, aynı araçla sunar; IDE değişiklik kümesini disk korumalı kaydeder; App'in bu seçenekleri, okumaları, checkpoint'leri ve değişiklik kümesini kullanması planlıdır ([bugün ve plan](#bugün-ve-plan)).
9. **Sağlayıcı bağımsızlığı.** Arayüz "typed soru, typed cevap"tır; sağlayıcı değişse de editor, engine ve hat değişmez. Typed choice sağlayıcısının ilk hedefi TypeSafe'in [Jev](https://docs.typesafe.ai/introduction) modelidir; text model ayrı bir sağlayıcıdır. Genel hat bugün yazarlık API'si üzerinden LLM agent'larıyla da çalışır. [Sample'lardaki](samples/README.md) Choice/Noul/Score döngüsü typed choice sağlayıcısını anlatır.
10. **Aynı seçenek modeli tasarımcı arayüzünü de besler.** Desen App'in text input'larının yerini zamanla bu seçenekleri gösteren seçiciler alır; insan ve agent aynı modeli kullanır.

## Önce ontoloji

Bu kuralları framework rehberi (`desen-agent`) söyler; `desen mcp` onu `initialize` talimatında ve araç açıklamasında verir. App bağlanana kadar eski App rehberi literal'leri hâlâ `structure.spread`'e toplatır.

- Her property açık bir ontology satırıdır. `structure.spread` genel dil davranışıdır ve veri kaynaklı map'ler içindir; literal property'leri toplamanın kısa yolu değildir. Checker bunu her yazar için uyarıyla bildirir: sabitlerden oluşan literal map D2113, açık satırların hep yendiği key D2114'tür ([03](language/03-things.md) §9).
- Identity'ler kararlıdır; var olan thing silinip yeniden yaratılmaz.
- Tekrar eden parça bağımsız template ve instance'larıdır; farkları parameter ve slot taşır.
- Etkileşimli thing gerçek `interaction` handler'larını ve `accessibility` satırlarını taşır.
- Ekran, page'de Screen rolü taşıyan root'tur; authored boyutu ve layout'u vardır, boyutu `fill` olamaz.
- Engine'de thing adına veya örnek sayfaya göre özel durum yoktur.

## Token'lar

Kural [token kararındadır](decisions/design-tokens.md); model [tokens.md](tokens.md)'dedir. Agent çıktısının kuralları:

- Agent rastgele literal üretmez; property ve parametrelerde tanımlı setlerin token'larını `var(c.e)` ile kullanır.
- Mevcut projede var olan collection'ları kullanır; eksik bir değer için mevcut collection'a yeni token entry'si ya da yeni bir collection ekleyebilir (izinli `additions` türleri).
- Boş projede önce renk, boşluk, radius ve tipografi collection'larını authored değer olarak kurar; engine katalog veya varsayılan uydurmaz.
- Framework rehberi yeni işte önce renk, boşluk, radius ve tipografi collection'larını strict scope ile kurmayı (`create` kind `collection`, `#<c>/scope`, `#<c>/entry:<path>`), template parametrelerini `var(c)` ile tiplemeyi ve bir scope'un kapsadığı satıra literal yazmamayı söyler. Seçenekler scope, strict ve `var(c)`'ye göre süzülür; strict satır literal almaz (D2210).
- Kapsamlı oturumun review'u literal tasarım değerini engelleyici `token-literal` ile bildirir: bir scope'un kapsadığı satırda her modda, `new` modunda ayrıca `data.schema` sütunlarından türeyen tasarım değeri sınıfında ([sözleşme](authoring-api.md#yapısal-inceleme)). Mode seçenekleri ve DTCG içe/dışa aktarımı planlıdır.

## Canlı ve doğrulanmış

- Hedefte uzun üretimde tamamlanan token, template, sayfa ve sayfa parçaları ayrı doğrulanmış checkpoint olarak görünecek; geçersiz yarım kaynak canlı belgeye uygulanmaz. Revision çakışması, Durdur, kurtarma ve kayıtlı/kaydedilmemiş sınırı genel kurallardır; sabit gecikme veya örnek görüntü yoktur.
- Bugün App işi yalnız bitince tek öneri verir. Core oturumu doğrulanmış checkpoint günlüğünü ve değişiklik kümesini tutar ([sözleşme](authoring-api.md#değişiklik-günlüğü-ve-checkpoint)); IDE onu `--package` ile kaydeder. App bağlantısı ve bütün üretimi tek Undo adımı yapan genel mekanizma planlıdır.

## Açık noktalar

- **Büyük isteklerin planlanması.** LLM agent'ında planı model kendisi kurar. Typed choice sağlayıcısında planın Jev'in ardışık seçimleriyle mi, önce bir text model planıyla mı kurulacağı açıktır; sample'lar şimdilik ilkini varsayar.
- **Token'ı olmayan değerler.** Agent boş projede başlangıç collection'larını kurar. Editor'ün token'sız package'ta insana sunacağı default değerler açık sorudur ([schema/00](language/schema/00-model.md) §15.4).
- **Seçenek sayısı.** Jev'in bir soruda kaç seçeneği iyi değerlendirdiği ölçülmeli; ontology ağacı bu yüzden kademe kademe sunulur.
- **App kabulü.** App [sürüm 1](../apps/desen-app/docs/version-1.md) ölçütünde agent'ın App'i yalnız arayüzüyle kurduğu anlatım App kasasında bu karara göre güncellenecek.

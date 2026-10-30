---
type: plan
status: planned
scope: core
---

# Design Tokens

Son güncelleme: 2026-10-26 · Durum: dil, denetim, çözümleme, seçenekler, collection komutları, scope/strict, `var(c)`, parametre aralıkları ve DTCG aktarımı uygulandı. App modalının yayın ve kabul durumu kendi [AI tasarım notundadır](../apps/desen-app/docs/ai-design.md).

Bir tasarım değeri adı olan bir değişkene bağlanabilir: renk, boyut, kenarlık veya font gibi. Bu belge token modelini ve onaylı planı anlatır; tamamlanma kanıtı değildir. Yön [token kararındadır](decisions/design-tokens.md), bugünkü destek [kapsamdadır](engine-scope.md).

## Token nedir

Adı ve type'ı olan bir değerdir. Desen dilindeki adı design variable'dır ve `var(...)` ile referans verilir.

| Token | Type |
|---|---|
| `color.primary` | color |
| `space.4` | length |
| `radius.md` | length |
| `border-width.thin` | length |
| `font.body` | font |
| `border.default` | record: width, color, style |
| `type.body` | record: font, size, weight, line-height, tracking |
| `motion.quick` | record: duration, delay, easing (`desen::Transition`) |
| `easing.standard` | `desen::Easing` |

## Kullanım

```
appearance.fill.color: #0D99FF
appearance.fill.color: var(color.primary)
layout.distribution.padding: var(space.4)
appearance.border.width: var(border-width.thin)
content.text.font: var(font.body)
```

Aynı property literal bir değeri de bir token'ı da kabul eder; hangisinin kullanılacağına tasarımcı karar verir. Strict bir collection'ın kapsadığı satırda yalnız onun token'ları geçerlidir ([02](language/02-package.md) §8.10):

```
variables radius: length
  scope strict appearance.border.radius
  sm: 4
  md: 8
```

## Model

1. **Type güvenliği.** Token'ın type'ı property'nin type'ına uymalıdır. Color bekleyen bir property'ye length token'ı verilemez; bunu checker yakalar.
2. **Bileşik token'lar.** Border, typography ve transition gibi birden fazla parçası olan token'lar bir record'dur. İlgili grup property'sine verilince parçalarını birlikte atar. Shadow da bileşiktir ama bir gruba değil bir leaf'e gider: token'ı `list<Shadow>` type'ındadır ve doğrudan `appearance.effect.shadow`'a verilir; tek bir `Shadow` token'ı o listenin elemanı olur ([language/schema/00](language/schema/00-model.md) §7.3, §14).
3. **Referans saklanır.** Belge çözülmüş değeri değil `var(...)` referansını tutar. Token'ın değeri değişince onu kullanan her yer kendiliğinden güncellenir.
4. **Çözümleme core'dadır.** Renderer ve shell token görmez; sadece çözülmüş değeri alır.
5. **Mode'lar.** Bir token'ın değeri mode'a göre değişebilir: light, dark, brand. Referans değişmez; mode `state.mode` ile seçilir ([04](language/04-state-data-contract.md) §7).
6. **Seçenek modeli.** Engine bir property için seçenek üretirken type'ı uyan token'ları da sunar; `scope`'u olan collection'ınkileri yalnız kapsadığı satırlarda, strict satırda yalnız strict token'ları, `var(c)` parametrede yalnız c'ninkileri. Tasarımcı arayüzü ve AI agent aynı listeyi görür ([agent.md](agent.md)).
7. **Kanonik kaynak `.dsn`.** Token'lar package'ın `variables/*.dsn` dosyalarında Desen diliyle tanımlanır ([02](language/02-package.md) §8). DTCG yalnız içe ve dışa aktarım biçimidir.

## DTCG uyumu

Değişim biçimi DTCG'nin 2025.10 Format, Color ve Resolver raporlarıdır: 28 Ekim 2025 tarihli Final Community Group Report, W3C standardı değil. Okuma ve yazma core'un bağımlılıksız JSON okuyucusuyla yapılır. Türler, alias (`{c.e}` ile `var(c.e)`), composite'ler ve Resolver modifier/context ile mode axis eşlemesi [02](language/02-package.md) §8.12'deki tablodadır. Temsil edilemeyen değer (rem, sRGB dışı renk, Desen adına uymayan ad, desteklenen native parçalardan olmayan alt-değer `$ref`) D46xx tanısıyla reddedilir ya da uyarıyla bildirilir; değer, palet veya font uydurulmaz.

## Bugün uygulanan

- `variables/*.dsn` collection'larının parse, yazım ve normal formu.
- Variables dosyası denetimleri: D2201 (döngünün her entry'si), D2202–D2205, D2209; entry değerinde D2406 ve D1104. D2203 yazılmış tür parçalarını ve yerel adlandırılmış tanımları izler: bilinmeyen type/hole ek D2203 üretmez, yanındaki bağımsız yasak türü de gizlemez.
- `state.mode` uyarıları D2207 ve D2208; klasör, tam belge, authoring/editor ve canvas aynı vendor edilmiş axis/mode bağlamını taşır. İç içe dependency ve embedded klasörleri de sayılır. Eksik vendor/manifest veya parse edilemeyen variables dosyası varsa bilinmeyen bildirimler için uyarı üretilmez ([04](language/04-state-data-contract.md) §7.3). Aynı host ve değişen dependency eski tanıyı kullanmaz; değişmeyen host'un hazırlanmış kaynakları korunur. Editor mode seçenekleri de bu axis'leri sunar.
- `var(c.e)` type kontrolü ve D1104; bir mode'daki değeri satırın aralığı dışında kalan `var()` D2108'dir ve seçeneklerde sunulmaz.
- Runtime'da mode'a göre çözümleme; canvas `scope.modes` dahil. Bir thing'in kendi `state.mode`'undaki `var()` parent'ın mode'larında çözülür. `var()` döngüsü sonsuz özyinelemeye girmez: okuyan satır başarısız bir ifade gibi D2201 ile başarısız olur ([08](language/08-document-editor.md) §9.1).
- Border, typography (`tracking` dahil) ve transition (`desen::Transition`: duration, delay, easing) composite record satırları; easing satırları `desen::Easing` token'ı alır; `list<Shadow>` shadow token'ları. Transition token'ı leaf'lerine dağılır; motion runtime'ı ayrıdır ([kapsam](engine-scope.md)).
- px mesafeleri `length` type'ındadır: `content.text.size`, blur, backdrop-blur, perspective, stroke dash ve Shadow, Run ve Shape alanları; bir `%` parçası D2108'dir ([schema/00](language/schema/00-model.md) §14).
- Collection scope node’unun `set.value` seçenekleri normal editor yargısıyla type’a uyan ontology path’lerini, strict ve yazılmış path’leri koruyarak sunar. `outline`, collection metadata/scope/group’larını authored kaynak olarak verir ([API](authoring-api.md#sınırlı-okumalar)).
- `options` ve `value-controls` içinde type'ı uyan token adayları; belge sürümü başına tek token dizininden type, scope, strict ve `var(c)`'ye göre süzülür. Strict satır ve `var(c)` argument'ı serbest literal girişi almaz.
- Entry path'leri (`var(color.brand.primary)`), collection, group ve entry metadata'sı (`description`, `deprecated`, `extension`), `group` satırları; canonical sıra, satır identity'leri ve `desen::` belge type'ları ([02](language/02-package.md) §8.4, §8.11).
- `scope [strict]` satırı: kapsam `data.schema` sütunlarından türer (D2102, D2105); strict satırda token olmayan değer D2210'dur ([02](language/02-package.md) §8.10).
- `var(c)` parametre type'ı (literal argument D2406; bilinmeyen collection D1104; contract, type dosyası ve custom event payload'unda D4004; `state.persistence` hedefinde D2410) ve `range "R"` parametre aralığı (D3016, D3017, D3110); hesaplanan argument runtime'da argument sınırında aralığa clamp edilir ([04](language/04-state-data-contract.md) §1.2).
- Genel collection komutları: `create` kind `collection`; type, axis (yeni mode ilk mode'un değerini kopyalar), scope, metadata, group, entry ve mode değeri için `set`/`remove`; `delete`; collection ve entry `rename`'i her `var()`'ı yeniden yazar; ortak axis/mode rename'i checker bağlarını ve authored sıra/değerleri korur, kapalı üretici/tüketicileri birlikte taşır; dinamik/kalıcı/vendor veya eksik bağımlılıkta atomik reddeder; entry'yi aynı collection'da `before`/`after` ile taşıyan `move`; `state.mode` için bildirilmiş axis'lerin mode'larını sunan `modes` seçenekleri ([08](language/08-document-editor.md) §8.3, §8.6).
- DTCG içe/dışa aktarımı: authoring API'de `tokens-import` (sıradan komutlara çevrilen, kapsamla yargılanan bir öneri) ve `tokens-export` (deterministik metin, mode axis'i için resolver dosyası); CLI'da `desen tokens import|export` ([09](language/09-engine-publish-security.md) §11). Kodlar D4601–D4613 ([10](language/10-diagnostics.md) §6.2). Bir package'ın kendi dışa aktarımı boş bir package'a aynı collection'lar olarak içe aktarılır ve aynı baytlarla yeniden dışa aktarılır.
- Genel dilde `token-import` ve `token-export` aynı native codec'i saf değer çağrısı olarak sunar: yalnız verilmiş UTF-8 text/File map'i okunur, dosya/ağ I/O'su yapılmaz; import ordinary komut taslağı verir. `value-builder` capabilities sorgusu gerçek native kataloğu ve verilen değişmez state sahibini aynen döndürür. Kaynak, JSON eşleme/kopyalama/path ve sonuç işi mevcut ortak bütçeden tahsis öncesi kesilir ([05](language/05-expressions-types-functions.md) §14.8, §15.9). Bunlar güncel core kaynağıdır; aşağıdaki kurulu App SDK teslimine otomatik eklenmiş sayılmaz.
- Agent politikası: kapsamlı oturum tabanın token politikasını açılışta bir kez okur ve onu zayıflatan adayı her modda `policy-weakened` ile reddeder; oturumun kurduğu collection ve parametreler serbesttir; collection type'ı adlandırılmış type'lar açılarak karşılaştırıldığı için tanımı değişen bir adlandırılmış type da yakalanır. Kapsamlı oturumun review'u literal tasarım değerini engelleyici `token-literal` ile bildirir ([yazarlık API'si](authoring-api.md#çalışma-kapsamı)).

## Aktarım ve App teslim durumu

Temel `$extends`/group `$ref` derin birleştirmesi, hedef package alias'ı ve shadow tek/liste şekli, supplied file pointer'ı/`Local` sığ override, bütün context'lerde `run.desen` eşitliği, doğrudan `alias::name` font ve dışa aktarım entry identity'si uygulanmıştır. Miras alınan sanal/parçalı alt gruplar çözülmüş görünüm ve modifier origin'leriyle genişletilir; resolver kaynak birleştirmesi sanal group `$ref`'ini token sayıp düşürmez. Değişmez ham kaynak üzerinden sınırlı yeniden genişletme, sonlu descendant hedefi ve döngü reddi korunur. Son iki regresyon aynı test baytlarıyla tabanda assertion RED, toplam 13 dar kontrol ve aynı son derlemenin 1.607 çekirdek testi GREEN'dir; tam framework kapısı değildir. Listeye yükseltilen collection'daki tek Shadow alias'ı ve array elemanı pointer'ı native alt-değer referansıyla taşınır; ifade list/record'ları değerlendirilmeden dışa aktarılır. Sabit entry bütün erişilebilir mode'larda kontrol edilir; değişen raw array path'i ya da eksik indeks D4612'dir. Eşdeğer alias source'u kabul edilir, stale source bütün çözülmüş context'lerde reddedilir. Son dört test aynı ham byte'larla tabanda RED, son core koşusu 1614 pass / 0 fail / 4 ignored'dır. Bu dar karşıkanıtların sınırı korunur. Son framework 0.4 kaynağının ayrı tam kapısı `check: ok` verdi ([makbuz](../artifacts/claude-agent-token-handoff/codex-takeover/final-framework-04-3/receipt.json)); App kabulü ayrıdır.

App insan onaylı SDK 0.4.0 ile aynı rehber, araç, MCP ve Work hattını kullanır. Token modalı genel collection/entry/scope/mode komutlarıyla sıradan Desen tasarımı olarak yazıldı; canlı Save/ACK ve iki parçanın tek Undo’su adayda doğrulandı. API/auth/backend ayrıntısı tasarıma sızmaz. Yerel Save/Publish/pull makbuzları ve son App kapısının güncel durumu App kasasında tutulur. Güncel uygulama davranışı ve güvenli mode-rename sınırı yalnız [App AI notunda](../apps/desen-app/docs/ai-design.md) ve [test rehberindedir](../apps/desen-app/docs/tests.md).

Agent yeni projede renk, boşluk, radius ve tipografi collection’larını authored değerlerle kurar; mevcut projede token’ları kullanır. İzinli `additions` kapsamında yeni collection veya tabanda olmayan entry ekleyebilir; kapsam dışındaki mevcut entry’yi değiştirmez ve token politikasını hiçbir modda zayıflatmaz. Rehber ve review yaptırımı uygulanmıştır ([ortak hat](decisions/shared-agent-pipeline.md)).

## Sonraya kalanlar

- Library'ler arası token paylaşımı ve override'lar ([02](language/02-package.md) §8.9).
- Localization stratejisi.


### İncelemede collection türü

Scope kapsamı ile değerin token türüne uygunluğu birlikte değerlendirilir. Length collection kapsamındaki geometry union alternatifleri (`fill`, `fit`) length tokenı değildir; gerçek sayısal veya yüzde length literalleri incelemede engelleyici kalır. Açık sembol collection kendi değerlerini kapsar. Denetim genel yerel tür dönüşümünü kullanır; App veya property adına özel istisna yoktur.

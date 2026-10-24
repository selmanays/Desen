---
type: plan
status: planned
scope: core
---

# Design Tokens

Son güncelleme: 2026-10-24 · Durum: dil, denetim, çözümleme ve seçenekler uygulandı; düzenleme, setler, DTCG aktarımı ve App arayüzü planlı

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
| `type.body` | record: font, size, weight, line-height |

## Kullanım

```
appearance.fill.color: #0D99FF
appearance.fill.color: var(color.primary)
layout.distribution.padding: var(space.4)
appearance.border.width: var(border-width.thin)
content.text.font: var(font.body)
```

Aynı property literal bir değeri de bir token'ı da kabul eder; strict set yoksa hangisinin kullanılacağına tasarımcı karar verir. Strict set literal'i sınırlar (planlı; "Eksik ve planlı" madde 4).

## Model

1. **Type güvenliği.** Token'ın type'ı property'nin type'ına uymalıdır. Color bekleyen bir property'ye length token'ı verilemez; bunu checker yakalar.
2. **Bileşik token'lar.** Border ve typography gibi birden fazla parçası olan token'lar bir record'dur. İlgili grup property'sine verilince parçalarını birlikte atar. Shadow da bileşiktir ama bir gruba değil bir leaf'e gider: token'ı `list<Shadow>` type'ındadır ve doğrudan `appearance.effect.shadow`'a verilir; tek bir `Shadow` token'ı o listenin elemanı olur ([language/schema/00](language/schema/00-model.md) §7.3, §14).
3. **Referans saklanır.** Belge çözülmüş değeri değil `var(...)` referansını tutar. Token'ın değeri değişince onu kullanan her yer kendiliğinden güncellenir.
4. **Çözümleme core'dadır.** Renderer ve shell token görmez; sadece çözülmüş değeri alır.
5. **Mode'lar.** Bir token'ın değeri mode'a göre değişebilir: light, dark, brand. Referans değişmez; mode `state.mode` ile seçilir ([04](language/04-state-data-contract.md) §7).
6. **Seçenek modeli.** Engine bir property için seçenek üretirken type'ı uyan token'ları da sunar. Tasarımcı arayüzü ve AI agent aynı listeyi görür ([agent.md](agent.md)).
7. **Kanonik kaynak `.dsn`.** Token'lar package'ın `variables/*.dsn` dosyalarında Desen diliyle tanımlanır ([02](language/02-package.md) §8). DTCG yalnız içe ve dışa aktarım biçimidir.

## DTCG uyumu (planlı)

Bu bölüm yapılacak işi anlatır; bugün DTCG içe/dışa aktarımı yoktur. Planlı değişim biçimi DTCG'nin 2025.10 Format, Color ve Resolver raporlarıdır: 28 Ekim 2025 tarihli Final Community Group Report, W3C standardı değil. Okuma ve yazma core'un bağımlılıksız JSON okuyucusuyla yapılır. Türler, alias (`{group.token}` ile `var()`), composite'ler ve Resolver modifier/context ile mode axis eşlemesi uygulamayla birlikte spec'e tablo olarak yazılır. Temsil edilemeyen değer (rem, sRGB dışı renk, Desen adına uymayan ad, alt değere işaret eden `$ref`) açık tanıyla reddedilir ya da uyarıyla bildirilir; değer, palet veya font uydurulmaz.

## Bugün uygulanan

- `variables/*.dsn` collection'larının parse, yazım ve normal formu.
- Variables dosyası denetimleri: D2201 (döngünün her entry'si), D2202–D2205, D2209; entry değerinde D2406 ve D1104.
- `state.mode` uyarıları D2207 ve D2208; dependency'si olan package'ta üretilmez, çünkü vendor edilmiş axis'ler checker'da görünmez.
- `var(c.e)` type kontrolü ve D1104; bir mode'daki değeri satırın aralığı dışında kalan `var()` D2108'dir ve seçeneklerde sunulmaz.
- Runtime'da mode'a göre çözümleme; canvas `scope.modes` dahil. Bir thing'in kendi `state.mode`'undaki `var()` parent'ın mode'larında çözülür. `var()` döngüsü sonsuz özyinelemeye girmez: okuyan satır başarısız bir ifade gibi D2201 ile başarısız olur ([08](language/08-document-editor.md) §9.1).
- Border ve typography composite record satırları; `list<Shadow>` shadow token'ları.
- `options` ve `value-controls` içinde type'ı uyan token adayları.

## Eksik ve planlı

1. **Dependency axis'leri.** Checker vendor edilmiş collection'ları görmez; dependency'si olan package'ta D2207/D2208 bu yüzden üretilmez.
2. **Düzenleme komutları.** Collection, entry ve mode yaratma, düzenleme ve yeniden adlandırma genel editor komutlarıyla gelir ([08](language/08-document-editor.md) §8).
3. **Metadata ve gruplar.** Token açıklaması ve grupları.
4. **Setler ve aralıklar.** Bir collection hangi ontology path'lerine hizmet ettiğini ve strict olup olmadığını kendi authored satırlarıyla söyler. Strict set bir property'yi kapsıyorsa seçenekler yalnız o token'ları sunar; literal değer tanı üretir. Template parametreleri bir collection'la veya aralıkla sınırlanabilir. Engine collection adına anlam vermez ve varsayılan katalog uydurmaz.
5. **DTCG içe/dışa aktarım.** Yukarıdaki eşlemeyle authoring API ve CLI üzerinden.
6. **App token modalı.** Figma Variables paneline benzeyen sıradan bir Desen tasarımıdır; collection, entry ve mode'ları genel editor komutlarıyla düzenler. API, kalıcılık veya binding ayrıntısı tasarıma sızmaz.
7. **Agent.** Boş projede (`new` modu) agent önce renk, boşluk, radius ve tipografi başlangıç collection'larını authored değer olarak kurar. Mevcut projede var olan collection'ları kullanır; eksik bir değer için mevcut bir collection'a yeni token entry'si ya da yeni bir collection ekleyebilir (tek `WorkScope` politikasının izinli `additions` türleri). Kapsam dışındaki mevcut entry'leri değiştirmez; tabandaki politikayı hiçbir modda zayıflatmaz (`policy-weakened`). Rastgele literal üretmez, parametrelerde token referansı kullanır ([ortak agent hattı](decisions/shared-agent-pipeline.md)).

## Sonraya kalanlar

- Library'ler arası token paylaşımı ve override'lar ([02](language/02-package.md) §8.9).
- Localization stratejisi.

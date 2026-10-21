---
type: plan
status: planned
scope: core
---

# Design Tokens

Son güncelleme: 2026-10-04 · Durum: mimari hazır, token sistemi henüz geliştirilmiyor

Bir tasarım değeri adı olan bir değişkene bağlanabilir: renk, boyut, kenarlık veya font gibi. Bu belge dilin token'a hazır modelini anlatır; çalışan runtime'da token/mode desteğinin tamamlandığını söylemez ([kapsam](engine-scope.md)). Tanımlama/yönetme arayüzü ve library'ler arası paylaşım sonraki iştir. DTCG yerine Desen'in kendi formatı kullanılır.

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

Aynı property literal bir değeri de bir token'ı da kabul eder; hangisinin kullanılacağına tasarımcı karar verir.

## Mimarinin hazır olduğu noktalar

1. **Type güvenliği.** Token'ın type'ı property'nin type'ına uymalıdır. Color bekleyen bir property'ye length token'ı verilemez; bunu checker yakalar.
2. **Bileşik token'lar.** Border ve typography gibi birden fazla parçası olan token'lar bir record'dur. İlgili grup property'sine verilince parçalarını birlikte atar. Shadow da bileşiktir ama bir gruba değil bir leaf'e gider: token'ı `list<Shadow>` type'ındadır ve doğrudan `appearance.effect.shadow`'a verilir; tek bir `Shadow` token'ı o listenin elemanı olur ([language/schema/00](language/schema/00-model.md) §7.3, §14).
3. **Referans saklanır.** Belge çözülmüş değeri değil `var(...)` referansını tutar. Token'ın değeri değişince onu kullanan her yer kendiliğinden güncellenir.
4. **Çözümleme core'dadır.** Renderer ve shell token görmez; sadece çözülmüş değeri alır.
5. **Mode'lara hazır.** Bir token'ın değeri mode'a göre değişebilir: light, dark, brand. Referans değişmez; mode `state.mode` ile seçilir.
6. **Seçenek modeli.** Engine bir property için seçenek üretirken type'ı uyan token'ları da sunar. Tasarımcı arayüzü ve AI agent aynı listeyi görür ([agent.md](agent.md)).
7. **Kendi formatımız.** Token'lar package'ın `variables/*.dsn` dosyalarında Desen diliyle tanımlanır ([language.md](language.md)).

## Şimdi yapılmayanlar

- Token tanımlama ve yönetme arayüzü.
- Mode'ların yönetimi ve temalar.
- Library'ler arası token paylaşımı ve override'lar.
- Desen App'in ilk sürümünde token yoktur; değerler literal olarak girilir ([sürüm 1](../apps/desen-app/docs/version-1.md)).

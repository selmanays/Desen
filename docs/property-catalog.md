# Property kataloğu: parent–child ağacı

> 29 Eylül uygulama notu: aşağıdaki 792 kayıt inceleme anının envanteridir. `scroll.virtualization` kurucunun onayıyla kaldırıldı; güncel şema 791 kayıt içerir. Bu satır tarihsel karşılaştırma için korunur, tasarımcıya sunulan bir property değildir.
Tarih: 2026-09-29 · Şema anlık görüntüsü: `e4c9c80` · [Karar rehberi](property-controls.md)

Bu katalog, beş normatif schema tablosundaki **792 kaydın tamamını** kendi domain ve parent–child sırasıyla sınıflandırır. Kontroller tasarım önerisidir; şema sınıfı, tip, aralık ve seçenekler mevcut dilin bilgisidir. MVP desteği veya tamamlanmış arayüz anlamına gelmez.

**Okuma:** Tam path’in son noktadan önceki kısmı parent’ıdır; girinti derinliği child seviyesini gösterir. Grup satırı da kayıt sayılır. `?` optional tipi, `|` alternatif tipleri belirtir. Kökteki domain’in parent’ı yoktur. `group`, `alternative`, `value`, `construct`, `readout` ve fonksiyonları sırf ağaçta yer alıyor diye ayarlanabilir alan saymayın.

**Ortak kurallar:** Değeri temizlemek satırı kaldırır; `false`, sıfır ve boş listeyi silmez. `static` sabitlik kuralını taşır; örnek içindeki sabit çağrı/token istisnası rehberdedir. `bind` yalnız işaretli leaf’te yazılabilir hedefle iki yönlü bağ kurar. Aralık, options ve bağlam her zaman kontrolün önündedir. `steps` kesin seçenek kümesi değildir; geçici önerilerdir. Varsayılanlar ve kapsamlı davranış açıklamaları her bölümün kaynak bağlantısındadır.

**Mimari uyarı:** Engine eksik tasarım değerini hiçbir default ile tamamlamayacak. Tablodaki mevcut default bilgileri onaylanmış öneri değildir; 197 leaf/mode ve 68 readout için none dışı değerler [MVP2 öncesi varsayılanlar raporunda](engine-default-audit.md) incelenir. Nötr değerler otomatik istisna sayılmaz.

## Dizin

| Domain | Toplam kayıt | Satırla atanabilen | Salt okunur |
|---|---:|---:|---:|
| [01 · identity](#domain-identity) — Kimlik | 6 | 4 | 0 |
| [02 · existence](#domain-existence) — Varlık ve görünürlük | 6 | 4 | 0 |
| [03 · geometry](#domain-geometry) — Geometri | 61 | 40 | 5 |
| [04 · layout](#domain-layout) — Yerleşim | 34 | 24 | 0 |
| [05 · appearance](#domain-appearance) — Görünüm | 38 | 34 | 1 |
| [06 · content](#domain-content) — İçerik | 82 | 66 | 13 |
| [07 · interaction](#domain-interaction) — Etkileşim | 76 | 30 | 13 |
| [08 · manipulation](#domain-manipulation) — Doğrudan düzenleme ve seçim | 46 | 40 | 3 |
| [09 · scroll](#domain-scroll) — Kaydırma ve görünüm alanı | 25 | 19 | 2 |
| [10 · input](#domain-input) — Metin girişi | 26 | 18 | 4 |
| [11 · state](#domain-state) — Durum | 15 | 5 | 2 |
| [12 · logic](#domain-logic) — Mantık ve fonksiyonlar | 127 | 1 | 0 |
| [13 · events](#domain-events) — Olaylar | 8 | 4 | 0 |
| [14 · actions](#domain-actions) — Eylemler | 16 | 0 | 0 |
| [15 · data](#domain-data) — Veri | 24 | 4 | 4 |
| [16 · network](#domain-network) — Ağ | 8 | 2 | 0 |
| [17 · navigation](#domain-navigation) — Gezinme | 14 | 6 | 2 |
| [18 · motion](#domain-motion) — Hareket | 36 | 25 | 0 |
| [19 · responsive](#domain-responsive) — Ekrana ve ortama uyum | 29 | 0 | 22 |
| [20 · accessibility](#domain-accessibility) — Erişilebilirlik | 53 | 45 | 1 |
| [21 · system](#domain-system) — Sistem | 29 | 1 | 6 |
| [22 · lifecycle](#domain-lifecycle) — Yaşam döngüsü | 8 | 7 | 0 |
| [23 · structure](#domain-structure) — Yapı | 25 | 21 | 1 |

**Toplam:** 792 kayıt; 400 tanesi şemada satırla atanabilir. Bu sayı kısayolları, handler ve declaration satırlarını içerir; benzersiz scalar property sayısı değildir. Seçili Thing bağlamı uygun seçenekleri daha da daraltır.

<a id="domain-identity"></a>

## 01 · identity — Kimlik

Kaynak: [Şema 01](language/schema/01-geometry-layout.md). Bu dalın bütün kayıtları için [ilişki incelemesi](property-relationships.md#rel-identity).

| Path · parent → child | Şema sınıfı · tip | Giriş kategorisi ve önerilen kontrol | Seçenek / kısıt |
|---|---|---|---|
| `identity` | `group` | Grup — Alt alanları grupla | — |
| &emsp;`identity.id` | `leaf`<br>`text?` | Metin — Metin girişi | Mevcut schema default’u: `none` |
| &emsp;`identity.name` | `construct`<br>`text` | Dil/yapı — Thing adını yeniden adlandır; property ataması değildir | Seçenek: `name` |
| &emsp;`identity.role` | `leaf`<br>`symbol?` | Ad/etiket — Mevcut symbol seçimi veya yeni ad | Mevcut schema default’u: `none`<br>Seçenek: `symbols identity.role`<br>Serbest araç etiketi; accessibility.role semantik rolünden farklı. |
| &emsp;`identity.tags` | `leaf`<br>`list<symbol>` | Liste — Etiket listesi; mevcut etiketi seç veya ad gir | Mevcut schema default’u: `[]`<br>Seçenek: `list of symbols identity.tags` |
| &emsp;`identity.metadata` | `leaf`<br>`map<any>` | Form — Anahtar/değer alanları; label alanı metin | Mevcut schema default’u: `{}`<br>Seçenek: `map; known key label (text)` |

<a id="domain-existence"></a>

## 02 · existence — Varlık ve görünürlük

Kaynak: [Şema 01](language/schema/01-geometry-layout.md). Bu dalın bütün kayıtları için [ilişki incelemesi](property-relationships.md#rel-existence).

| Path · parent → child | Şema sınıfı · tip | Giriş kategorisi ve önerilen kontrol | Seçenek / kısıt |
|---|---|---|---|
| `existence` | `group` | Grup — Alt alanları grupla | — |
| &emsp;`existence.visible` | `leaf`<br>`boolean` | Boolean — Aç/kapat | Mevcut schema default’u: `true` |
| &emsp;`existence.enabled` | `leaf`<br>`boolean` | Boolean — Aç/kapat | Mevcut schema default’u: `true` |
| &emsp;`existence.mounted` | `leaf`<br>`boolean` | Boolean — Aç/kapat | Mevcut schema default’u: `true`<br>Screen kökünde yazılamaz; kendi declaration/self okumaları kısıtlıdır. |
| &emsp;`existence.opacity` | `leaf`<br>`number` | Sayı — Sayısal giriş | Mevcut schema default’u: `1`<br>Aralık `0..1`<br>Seçenek: `token number` |
| &emsp;`existence.conditional` | `construct` | Dil/yapı — visible veya mounted değerinde koşul kur | — |

<a id="domain-geometry"></a>

## 03 · geometry — Geometri

Kaynak: [Şema 01](language/schema/01-geometry-layout.md). Bu dalın bütün kayıtları için [ilişki incelemesi](property-relationships.md#rel-geometry).

| Path · parent → child | Şema sınıfı · tip | Giriş kategorisi ve önerilen kontrol | Seçenek / kısıt |
|---|---|---|---|
| `geometry` | `group` | Grup — Alt alanları grupla | — |
| &emsp;`geometry.position` | `mode-group`<br>`relative \| absolute \| fixed \| sticky` | Tek seçim — Bir seçenek seç | Mevcut schema default’u: `relative`<br>Seçenek: `enum relative, absolute, fixed, sticky` |
| &emsp;&emsp;`geometry.position.x` | `leaf`<br>`length` | Birimli ölçü — Ölçü + birim (px / %) | Mevcut schema default’u: `0`<br>Seçenek: `token ±length` |
| &emsp;&emsp;`geometry.position.y` | `leaf`<br>`length` | Birimli ölçü — Ölçü + birim (px / %) | Mevcut schema default’u: `0`<br>Seçenek: `token ±length` |
| &emsp;&emsp;`geometry.position.z` | `leaf`<br>`number` | Sayı — Sayısal giriş | Mevcut schema default’u: `0`<br>Seçenek: `steps -1, 0, 1, 2, 10, 100; token number`<br>Katman sırası; length değildir. |
| &emsp;&emsp;`geometry.position.relative` | `alternative` | Mod seçeneği — Parent modunun seçeneği; bağımsız toggle yok | — |
| &emsp;&emsp;`geometry.position.absolute` | `alternative` | Mod seçeneği — Parent modunun seçeneği; bağımsız toggle yok | — |
| &emsp;&emsp;`geometry.position.fixed` | `alternative` | Mod seçeneği — Parent modunun seçeneği; bağımsız toggle yok | — |
| &emsp;&emsp;`geometry.position.sticky` | `alternative` | Mod seçeneği — Parent modunun seçeneği; bağımsız toggle yok | — |
| &emsp;&emsp;&emsp;`geometry.position.sticky.edges` | `leaf`<br>`list<Edge>` | Çoklu seçim — Kenarları işaretle; değer list< Edge > | Mevcut schema default’u: `[top]`<br>Seçenek: `list of enum of Edge` |
| &emsp;&emsp;&emsp;`geometry.position.sticky.offset` | `leaf`<br>`length` | Birimli ölçü — px ölçüsü | Mevcut schema default’u: `0`<br>Aralık `px`<br>Seçenek: `token length` |
| &emsp;&emsp;&emsp;`geometry.position.sticky.stuck` | `readout`<br>`boolean` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `false` |
| &emsp;&emsp;`geometry.position.anchor` | `group` | Grup — Alt alanları grupla; activator alanlarıyla etkinleşir | Etkinleştiren: `geometry.position.anchor.to` |
| &emsp;&emsp;&emsp;`geometry.position.anchor.to` | `leaf`<br>`(thing \| Point)?` | Birleşik — Hedef türü: Thing seçici veya x/y formu | Mevcut schema default’u: `none`<br>Seçenek: `things; record (a Point)` |
| &emsp;&emsp;&emsp;`geometry.position.anchor.placement` | `leaf`<br>`Placement` | Tek seçim — Bir seçenek seç | Mevcut schema default’u: `bottom-start`<br>Seçenek: `enum of Placement` |
| &emsp;&emsp;&emsp;`geometry.position.anchor.offset` | `leaf`<br>`length` | Birimli ölçü — px ölçüsü | Mevcut schema default’u: `0`<br>Aralık `px`<br>Seçenek: `token ±length` |
| &emsp;&emsp;&emsp;`geometry.position.anchor.cross-offset` | `leaf`<br>`length` | Birimli ölçü — px ölçüsü | Mevcut schema default’u: `0`<br>Aralık `px`<br>Seçenek: `token ±length` |
| &emsp;&emsp;&emsp;`geometry.position.anchor.flip` | `leaf`<br>`boolean` | Boolean — Aç/kapat | Mevcut schema default’u: `false` |
| &emsp;&emsp;&emsp;`geometry.position.anchor.shift` | `leaf`<br>`boolean` | Boolean — Aç/kapat | Mevcut schema default’u: `false` |
| &emsp;&emsp;&emsp;`geometry.position.anchor.match-width` | `leaf`<br>`boolean` | Boolean — Aç/kapat | Mevcut schema default’u: `false` |
| &emsp;&emsp;&emsp;`geometry.position.anchor.match-height` | `leaf`<br>`boolean` | Boolean — Aç/kapat | Mevcut schema default’u: `false` |
| &emsp;&emsp;`geometry.position.alignment` | `leaf`<br>`Align?` | Tek seçim — Bir seçenek seç | Mevcut schema default’u: `none`<br>Seçenek: `enum of Align` |
| &emsp;`geometry.size` | `group`<br>`length \| fill \| fit` | Grup kısayolu — Ölçü (px/%) veya fill / fit | Kapsar: `geometry.size.width`, `geometry.size.height`<br>Seçenek: `enum fill, fit; token length` |
| &emsp;&emsp;`geometry.size.width` | `leaf`<br>`length \| fill \| fit` | Birleşik — Ölçü (px/%) veya fill / fit | Mevcut schema default’u: `fit`<br>Seçenek: `enum fill, fit; token length` |
| &emsp;&emsp;`geometry.size.height` | `leaf`<br>`length \| fill \| fit` | Birleşik — Ölçü (px/%) veya fill / fit | Mevcut schema default’u: `fit`<br>Seçenek: `enum fill, fit; token length` |
| &emsp;&emsp;`geometry.size.min` | `group`<br>`length?` | Grup kısayolu — Ölçü + birim (px / %) | Kapsar: `geometry.size.min.width`, `geometry.size.min.height`<br>Seçenek: `token length` |
| &emsp;&emsp;&emsp;`geometry.size.min.width` | `leaf`<br>`length?` | Birimli ölçü — Ölçü + birim (px / %) | Mevcut schema default’u: `none`<br>Seçenek: `token length` |
| &emsp;&emsp;&emsp;`geometry.size.min.height` | `leaf`<br>`length?` | Birimli ölçü — Ölçü + birim (px / %) | Mevcut schema default’u: `none`<br>Seçenek: `token length` |
| &emsp;&emsp;`geometry.size.max` | `group`<br>`length?` | Grup kısayolu — Ölçü + birim (px / %) | Kapsar: `geometry.size.max.width`, `geometry.size.max.height`<br>Seçenek: `token length` |
| &emsp;&emsp;&emsp;`geometry.size.max.width` | `leaf`<br>`length?` | Birimli ölçü — Ölçü + birim (px / %) | Mevcut schema default’u: `none`<br>Seçenek: `token length` |
| &emsp;&emsp;&emsp;`geometry.size.max.height` | `leaf`<br>`length?` | Birimli ölçü — Ölçü + birim (px / %) | Mevcut schema default’u: `none`<br>Seçenek: `token length` |
| &emsp;&emsp;`geometry.size.intrinsic` | `readout`<br>`Size` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `{ width: 0, height: 0 }` |
| &emsp;&emsp;`geometry.size.fill` | `value`<br>`length \| fill \| fit` | Değer — Uygun değer alanında seçenek; bağımsız property yok | — |
| &emsp;&emsp;`geometry.size.fit` | `value`<br>`length \| fill \| fit` | Değer — Uygun değer alanında seçenek; bağımsız property yok | — |
| &emsp;&emsp;`geometry.size.aspect-ratio` | `leaf`<br>`number?` | Sayı — Sayısal giriş | Mevcut schema default’u: `none`<br>Aralık `> 0`<br>Seçenek: `steps 0.5625, 0.75, 1, 1.3333, 1.5, 1.7778, 2; token number` |
| &emsp;`geometry.transform` | `group` | Grup — Alt alanları grupla | — |
| &emsp;&emsp;`geometry.transform.translate` | `group` | Grup — Alt alanları grupla | — |
| &emsp;&emsp;&emsp;`geometry.transform.translate.x` | `leaf`<br>`length` | Birimli ölçü — Ölçü + birim (px / %) | Mevcut schema default’u: `0`<br>Seçenek: `steps -100%, -50%, 50%, 100%; token ±length` |
| &emsp;&emsp;&emsp;`geometry.transform.translate.y` | `leaf`<br>`length` | Birimli ölçü — Ölçü + birim (px / %) | Mevcut schema default’u: `0`<br>Seçenek: `steps -100%, -50%, 50%, 100%; token ±length` |
| &emsp;&emsp;`geometry.transform.rotate` | `group`<br>`angle` | Grup kısayolu — Açı girişi (deg) | Kapsar: `geometry.transform.rotate.z`<br>Seçenek: `steps -180deg, -90deg, -45deg, 0deg, 45deg, 90deg, 180deg; token angle` |
| &emsp;&emsp;&emsp;`geometry.transform.rotate.x` | `leaf`<br>`angle` | Açı — Açı girişi (deg) | Mevcut schema default’u: `0deg`<br>Seçenek: `steps -90deg, -45deg, 0deg, 45deg, 90deg; token angle` |
| &emsp;&emsp;&emsp;`geometry.transform.rotate.y` | `leaf`<br>`angle` | Açı — Açı girişi (deg) | Mevcut schema default’u: `0deg`<br>Seçenek: `steps -90deg, -45deg, 0deg, 45deg, 90deg; token angle` |
| &emsp;&emsp;&emsp;`geometry.transform.rotate.z` | `leaf`<br>`angle` | Açı — Açı girişi (deg) | Mevcut schema default’u: `0deg`<br>Seçenek: `steps -180deg, -90deg, -45deg, 0deg, 45deg, 90deg, 180deg; token angle` |
| &emsp;&emsp;`geometry.transform.scale` | `group`<br>`number` | Grup kısayolu — Sayısal giriş | Kapsar: `geometry.transform.scale.x`, `geometry.transform.scale.y`<br>Seçenek: `steps 0, 0.5, 0.9, 0.95, 1, 1.05, 1.1, 1.5, 2; token number` |
| &emsp;&emsp;&emsp;`geometry.transform.scale.x` | `leaf`<br>`number` | Sayı — Sayısal giriş | Mevcut schema default’u: `1`<br>Seçenek: `steps -1, 0, 0.5, 0.9, 0.95, 1, 1.05, 1.1, 1.5, 2; token number` |
| &emsp;&emsp;&emsp;`geometry.transform.scale.y` | `leaf`<br>`number` | Sayı — Sayısal giriş | Mevcut schema default’u: `1`<br>Seçenek: `steps -1, 0, 0.5, 0.9, 0.95, 1, 1.05, 1.1, 1.5, 2; token number` |
| &emsp;&emsp;`geometry.transform.skew` | `group` | Grup — Alt alanları grupla | — |
| &emsp;&emsp;&emsp;`geometry.transform.skew.x` | `leaf`<br>`angle` | Açı — Açı girişi (deg) | Mevcut schema default’u: `0deg`<br>Seçenek: `steps -15deg, -10deg, -5deg, 0deg, 5deg, 10deg, 15deg; token angle` |
| &emsp;&emsp;&emsp;`geometry.transform.skew.y` | `leaf`<br>`angle` | Açı — Açı girişi (deg) | Mevcut schema default’u: `0deg`<br>Seçenek: `steps -15deg, -10deg, -5deg, 0deg, 5deg, 10deg, 15deg; token angle` |
| &emsp;&emsp;`geometry.transform.origin` | `group`<br>`length` | Grup kısayolu — Ölçü + birim (px / %) | Kapsar: `geometry.transform.origin.x`, `geometry.transform.origin.y`<br>Seçenek: `steps 0%, 50%, 100%; token length` |
| &emsp;&emsp;&emsp;`geometry.transform.origin.x` | `leaf`<br>`length` | Birimli ölçü — Ölçü + birim (px / %) | Mevcut schema default’u: `50%`<br>Seçenek: `steps 0%, 50%, 100%; token length` |
| &emsp;&emsp;&emsp;`geometry.transform.origin.y` | `leaf`<br>`length` | Birimli ölçü — Ölçü + birim (px / %) | Mevcut schema default’u: `50%`<br>Seçenek: `steps 0%, 50%, 100%; token length` |
| &emsp;&emsp;`geometry.transform.perspective` | `leaf`<br>`number?` | Sayı — Sayısal giriş | Mevcut schema default’u: `none`<br>Seçenek: `steps 400, 800, 1200, 2000; token number` |
| &emsp;`geometry.space` | `group` | Grup — Alt alanları grupla | — |
| &emsp;&emsp;`geometry.space.screen` | `value`<br>`Space` | Değer — Uygun değer alanında seçenek; bağımsız property yok | — |
| &emsp;&emsp;`geometry.space.viewport` | `value`<br>`Space` | Değer — Uygun değer alanında seçenek; bağımsız property yok | — |
| &emsp;&emsp;`geometry.space.world` | `value`<br>`Space` | Değer — Uygun değer alanında seçenek; bağımsız property yok | — |
| &emsp;&emsp;`geometry.space.local` | `value`<br>`Space` | Değer — Uygun değer alanında seçenek; bağımsız property yok | — |
| &emsp;&emsp;`geometry.space.convert` | `readout`<br>`(value: Point, from: SpaceRef, to: SpaceRef) → Point; (value: Rect, from: SpaceRef, to: SpaceRef) → Rect` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `none`<br>Seçenek: `read; from, to: enum screen, viewport, world, local or things` |
| &emsp;&emsp;`geometry.space.bounds` | `readout`<br>`(space: SpaceRef) → Rect` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `{ x: 0, y: 0, width: 0, height: 0 }`<br>Seçenek: `read; space: enum screen, viewport, world, local or things` |
| &emsp;&emsp;`geometry.space.content` | `readout`<br>`(space: SpaceRef) → Rect` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `{ x: 0, y: 0, width: 0, height: 0 }`<br>Seçenek: `read; space: enum screen, viewport, world, local or things` |

<a id="domain-layout"></a>

## 04 · layout — Yerleşim

Kaynak: [Şema 01](language/schema/01-geometry-layout.md). Bu dalın bütün kayıtları için [ilişki incelemesi](property-relationships.md#rel-layout).

| Path · parent → child | Şema sınıfı · tip | Giriş kategorisi ve önerilen kontrol | Seçenek / kısıt |
|---|---|---|---|
| `layout` | `group` | Grup — Alt alanları grupla | — |
| &emsp;`layout.flow` | `mode-group`<br>`horizontal \| vertical \| wrap \| grid \| overlay \| free` | Tek seçim — Bir seçenek seç | Mevcut schema default’u: `vertical`<br>Seçenek: `enum horizontal, vertical, wrap, grid, overlay, free` |
| &emsp;&emsp;`layout.flow.horizontal` | `alternative` | Mod seçeneği — Parent modunun seçeneği; bağımsız toggle yok | — |
| &emsp;&emsp;`layout.flow.vertical` | `alternative` | Mod seçeneği — Parent modunun seçeneği; bağımsız toggle yok | — |
| &emsp;&emsp;`layout.flow.wrap` | `alternative` | Mod seçeneği — Parent modunun seçeneği; bağımsız toggle yok | — |
| &emsp;&emsp;&emsp;`layout.flow.wrap.line-gap` | `leaf`<br>`length?` | Birimli ölçü — px ölçüsü | Mevcut schema default’u: `none`<br>Aralık `px`<br>Seçenek: `token length` |
| &emsp;&emsp;&emsp;`layout.flow.wrap.line-alignment` | `leaf`<br>`start \| center \| end` | Tek seçim — Bir seçenek seç | Mevcut schema default’u: `start`<br>Seçenek: `enum start, center, end` |
| &emsp;&emsp;`layout.flow.grid` | `alternative` | Mod seçeneği — Parent modunun seçeneği; bağımsız toggle yok | — |
| &emsp;&emsp;&emsp;`layout.flow.grid.columns` | `leaf`<br>`number \| list<Track>` | Birleşik — Sütun sayısı veya sıralı Track listesi (ölçü / fit / fr) | Mevcut schema default’u: `1`<br>Aralık `integer ≥ 1`<br>Seçenek: `steps 1, 2, 3, 4, 6, 12; token number; list of Track: token length, fit, steps 1fr, 2fr, 3fr` |
| &emsp;&emsp;&emsp;`layout.flow.grid.rows` | `leaf`<br>`number \| list<Track>` | Birleşik — Satır sayısı veya sıralı Track listesi (ölçü / fit / fr) | Mevcut schema default’u: `[]`<br>Aralık `integer ≥ 1`<br>Seçenek: `steps 1, 2, 3, 4; token number; list of Track: token length, fit, steps 1fr, 2fr, 3fr` |
| &emsp;&emsp;&emsp;`layout.flow.grid.row-gap` | `leaf`<br>`length?` | Birimli ölçü — px ölçüsü | Mevcut schema default’u: `none`<br>Aralık `px`<br>Seçenek: `token length` |
| &emsp;&emsp;`layout.flow.overlay` | `alternative` | Mod seçeneği — Parent modunun seçeneği; bağımsız toggle yok | — |
| &emsp;&emsp;`layout.flow.free` | `alternative` | Mod seçeneği — Parent modunun seçeneği; bağımsız toggle yok | — |
| &emsp;`layout.direction` | `leaf`<br>`(ltr \| rtl)?` | Tek seçim — Bir seçenek seç | Mevcut schema default’u: `none`<br>Seçenek: `enum ltr, rtl` |
| &emsp;`layout.distribution` | `group` | Grup — Alt alanları grupla | — |
| &emsp;&emsp;`layout.distribution.gap` | `leaf`<br>`length` | Birimli ölçü — px ölçüsü | Mevcut schema default’u: `0`<br>Aralık `px`<br>Seçenek: `token ±length` |
| &emsp;&emsp;`layout.distribution.padding` | `group`<br>`length` | Grup kısayolu — px ölçüsü | Kapsar: `layout.distribution.padding.top`, `layout.distribution.padding.end`, `layout.distribution.padding.bottom`, `layout.distribution.padding.start`<br>Seçenek: `token length` |
| &emsp;&emsp;&emsp;`layout.distribution.padding.horizontal` | `alias`<br>`length` | Kısayol — Ölçü + birim (px / %); kapsadığı child’lara yazar | Kapsar: `layout.distribution.padding.end`, `layout.distribution.padding.start`<br>Seçenek: `token length` |
| &emsp;&emsp;&emsp;`layout.distribution.padding.vertical` | `alias`<br>`length` | Kısayol — Ölçü + birim (px / %); kapsadığı child’lara yazar | Kapsar: `layout.distribution.padding.top`, `layout.distribution.padding.bottom`<br>Seçenek: `token length` |
| &emsp;&emsp;&emsp;`layout.distribution.padding.top` | `leaf`<br>`length` | Birimli ölçü — px ölçüsü | Mevcut schema default’u: `0`<br>Aralık `px, ≥ 0`<br>Seçenek: `token length` |
| &emsp;&emsp;&emsp;`layout.distribution.padding.end` | `leaf`<br>`length` | Birimli ölçü — px ölçüsü | Mevcut schema default’u: `0`<br>Aralık `px, ≥ 0`<br>Seçenek: `token length` |
| &emsp;&emsp;&emsp;`layout.distribution.padding.bottom` | `leaf`<br>`length` | Birimli ölçü — px ölçüsü | Mevcut schema default’u: `0`<br>Aralık `px, ≥ 0`<br>Seçenek: `token length` |
| &emsp;&emsp;&emsp;`layout.distribution.padding.start` | `leaf`<br>`length` | Birimli ölçü — px ölçüsü | Mevcut schema default’u: `0`<br>Aralık `px, ≥ 0`<br>Seçenek: `token length` |
| &emsp;&emsp;`layout.distribution.alignment` | `leaf`<br>`start \| center \| end \| stretch \| baseline` | Tek seçim — Bir seçenek seç | Mevcut schema default’u: `stretch`<br>Seçenek: `enum start, center, end, stretch, baseline` |
| &emsp;&emsp;`layout.distribution.justification` | `leaf`<br>`start \| center \| end` | Tek seçim — Bir seçenek seç | Mevcut schema default’u: `start`<br>Seçenek: `enum start, center, end` |
| &emsp;&emsp;`layout.distribution.distribution` | `leaf`<br>`packed \| space-between \| space-around \| space-evenly` | Tek seçim — Bir seçenek seç | Mevcut schema default’u: `packed`<br>Seçenek: `enum packed, space-between, space-around, space-evenly` |
| &emsp;`layout.child` | `group` | Grup — Alt alanları grupla | — |
| &emsp;&emsp;`layout.child.grow` | `leaf`<br>`number` | Sayı — Sayısal giriş | Mevcut schema default’u: `0`<br>Aralık `≥ 0`<br>Seçenek: `steps 0, 1, 2, 3; token number` |
| &emsp;&emsp;`layout.child.shrink` | `leaf`<br>`number` | Sayı — Sayısal giriş | Mevcut schema default’u: `1`<br>Aralık `≥ 0`<br>Seçenek: `steps 0, 1, 2; token number` |
| &emsp;&emsp;`layout.child.basis` | `leaf`<br>`length?` | Birimli ölçü — Ölçü + birim (px / %) | Mevcut schema default’u: `none`<br>Seçenek: `token length` |
| &emsp;&emsp;`layout.child.span` | `group` | Grup — Alt alanları grupla | — |
| &emsp;&emsp;&emsp;`layout.child.span.columns` | `leaf`<br>`number` | Sayı — Sayısal giriş; yalnız tam sayı | Mevcut schema default’u: `1`<br>Aralık `integer ≥ 1`<br>Seçenek: `steps 1, 2, 3, 4, 6, 12; token number` |
| &emsp;&emsp;&emsp;`layout.child.span.rows` | `leaf`<br>`number` | Sayı — Sayısal giriş; yalnız tam sayı | Mevcut schema default’u: `1`<br>Aralık `integer ≥ 1`<br>Seçenek: `steps 1, 2, 3, 4; token number` |
| &emsp;&emsp;`layout.child.order` | `leaf`<br>`number` | Sayı — Sayısal giriş | Mevcut schema default’u: `0`<br>Seçenek: `steps -1, 0, 1; token number` |

<a id="domain-appearance"></a>

## 05 · appearance — Görünüm

Kaynak: [Şema 02](language/schema/02-appearance-content.md). Bu dalın bütün kayıtları için [ilişki incelemesi](property-relationships.md#rel-appearance).

| Path · parent → child | Şema sınıfı · tip | Giriş kategorisi ve önerilen kontrol | Seçenek / kısıt |
|---|---|---|---|
| `appearance` | `group` | Grup — Alt alanları grupla | — |
| &emsp;`appearance.fill` | `group` | Grup — Alt alanları grupla | — |
| &emsp;&emsp;`appearance.fill.color` | `leaf`<br>`color?` | Renk — Renk seçici + hex + alfa | Mevcut schema default’u: `none`<br>Seçenek: `token color` |
| &emsp;&emsp;`appearance.fill.gradient` | `leaf`<br>`Gradient?` | Form — Gradient: tür, renk durakları, geometri | Mevcut schema default’u: `none`<br>Seçenek: `token Gradient; record` |
| &emsp;&emsp;`appearance.fill.image` | `group`<br>`(image \| file \| text)?` | Grup kısayolu — Görsel asset / file değeri / metin kaynağı | Kapsar: `appearance.fill.image.source`<br>Etkinleştiren: `appearance.fill.image.source`<br>Seçenek: `assets image; text` |
| &emsp;&emsp;&emsp;`appearance.fill.image.source` | `leaf`<br>`(image \| file \| text)?` | Birleşik — Görsel asset / file değeri / metin kaynağı | Mevcut schema default’u: `none`<br>Seçenek: `assets image; text` |
| &emsp;&emsp;&emsp;`appearance.fill.image.fit` | `leaf`<br>`cover \| contain \| stretch \| tile` | Tek seçim — Bir seçenek seç | Mevcut schema default’u: `cover`<br>Seçenek: `enum cover, contain, stretch, tile` |
| &emsp;&emsp;&emsp;`appearance.fill.image.alignment` | `leaf`<br>`Align` | Tek seçim — Bir seçenek seç | Mevcut schema default’u: `center`<br>Seçenek: `enum of Align` |
| &emsp;&emsp;`appearance.fill.material` | `leaf`<br>`(thin \| regular \| thick)?` | Tek seçim — Bir seçenek seç | Mevcut schema default’u: `none`<br>Seçenek: `enum thin, regular, thick` |
| &emsp;`appearance.border` | `group` | Bileşik grup — Uyumlu composite token/ifade veya child satırlarını düzenleyen form; group’a record literal yazılmaz | Kapsar: `appearance.border.width.top`, `appearance.border.width.end`, `appearance.border.width.bottom`, `appearance.border.width.start`, `appearance.border.color`, `appearance.border.style`<br>Composite: `width`, `color`, `style`<br>Seçenek: `token` |
| &emsp;&emsp;`appearance.border.width` | `group`<br>`length` | Grup kısayolu — px ölçüsü | Kapsar: `appearance.border.width.top`, `appearance.border.width.end`, `appearance.border.width.bottom`, `appearance.border.width.start`<br>Seçenek: `token length` |
| &emsp;&emsp;&emsp;`appearance.border.width.horizontal` | `alias`<br>`length` | Kısayol — Ölçü + birim (px / %); kapsadığı child’lara yazar | Kapsar: `appearance.border.width.end`, `appearance.border.width.start`<br>Seçenek: `token length` |
| &emsp;&emsp;&emsp;`appearance.border.width.vertical` | `alias`<br>`length` | Kısayol — Ölçü + birim (px / %); kapsadığı child’lara yazar | Kapsar: `appearance.border.width.top`, `appearance.border.width.bottom`<br>Seçenek: `token length` |
| &emsp;&emsp;&emsp;`appearance.border.width.top` | `leaf`<br>`length` | Birimli ölçü — px ölçüsü | Mevcut schema default’u: `0`<br>Aralık `px, ≥ 0`<br>Seçenek: `token length` |
| &emsp;&emsp;&emsp;`appearance.border.width.end` | `leaf`<br>`length` | Birimli ölçü — px ölçüsü | Mevcut schema default’u: `0`<br>Aralık `px, ≥ 0`<br>Seçenek: `token length` |
| &emsp;&emsp;&emsp;`appearance.border.width.bottom` | `leaf`<br>`length` | Birimli ölçü — px ölçüsü | Mevcut schema default’u: `0`<br>Aralık `px, ≥ 0`<br>Seçenek: `token length` |
| &emsp;&emsp;&emsp;`appearance.border.width.start` | `leaf`<br>`length` | Birimli ölçü — px ölçüsü | Mevcut schema default’u: `0`<br>Aralık `px, ≥ 0`<br>Seçenek: `token length` |
| &emsp;&emsp;`appearance.border.color` | `leaf`<br>`Paint` | Boya — Renk veya Gradient formu | Mevcut schema default’u: `#000000`<br>Seçenek: `token Paint; record`<br>MİMARİ UYUMSUZLUK: tasarım kaynağı yokken aşağıdaki siyah default kullanılıyor; ilişki incelemesine bak. |
| &emsp;&emsp;`appearance.border.style` | `leaf`<br>`solid \| dashed \| dotted` | Tek seçim — Bir seçenek seç | Mevcut schema default’u: `solid`<br>Seçenek: `enum solid, dashed, dotted` |
| &emsp;&emsp;`appearance.border.alignment` | `leaf`<br>`inside \| center \| outside` | Tek seçim — Bir seçenek seç | Mevcut schema default’u: `inside`<br>Seçenek: `enum inside, center, outside` |
| &emsp;&emsp;`appearance.border.radius` | `group`<br>`length` | Grup kısayolu — Ölçü + birim (px / %) | Kapsar: `appearance.border.radius.top-start`, `appearance.border.radius.top-end`, `appearance.border.radius.bottom-end`, `appearance.border.radius.bottom-start`<br>Seçenek: `token length` |
| &emsp;&emsp;&emsp;`appearance.border.radius.top` | `alias`<br>`length` | Kısayol — Ölçü + birim (px / %); kapsadığı child’lara yazar | Kapsar: `appearance.border.radius.top-start`, `appearance.border.radius.top-end`<br>Seçenek: `token length` |
| &emsp;&emsp;&emsp;`appearance.border.radius.end` | `alias`<br>`length` | Kısayol — Ölçü + birim (px / %); kapsadığı child’lara yazar | Kapsar: `appearance.border.radius.top-end`, `appearance.border.radius.bottom-end`<br>Seçenek: `token length` |
| &emsp;&emsp;&emsp;`appearance.border.radius.bottom` | `alias`<br>`length` | Kısayol — Ölçü + birim (px / %); kapsadığı child’lara yazar | Kapsar: `appearance.border.radius.bottom-end`, `appearance.border.radius.bottom-start`<br>Seçenek: `token length` |
| &emsp;&emsp;&emsp;`appearance.border.radius.start` | `alias`<br>`length` | Kısayol — Ölçü + birim (px / %); kapsadığı child’lara yazar | Kapsar: `appearance.border.radius.top-start`, `appearance.border.radius.bottom-start`<br>Seçenek: `token length` |
| &emsp;&emsp;&emsp;`appearance.border.radius.top-start` | `leaf`<br>`length` | Birimli ölçü — Ölçü + birim (px / %) | Mevcut schema default’u: `0`<br>Aralık `≥ 0`<br>Seçenek: `token length` |
| &emsp;&emsp;&emsp;`appearance.border.radius.top-end` | `leaf`<br>`length` | Birimli ölçü — Ölçü + birim (px / %) | Mevcut schema default’u: `0`<br>Aralık `≥ 0`<br>Seçenek: `token length` |
| &emsp;&emsp;&emsp;`appearance.border.radius.bottom-end` | `leaf`<br>`length` | Birimli ölçü — Ölçü + birim (px / %) | Mevcut schema default’u: `0`<br>Aralık `≥ 0`<br>Seçenek: `token length` |
| &emsp;&emsp;&emsp;`appearance.border.radius.bottom-start` | `leaf`<br>`length` | Birimli ölçü — Ölçü + birim (px / %) | Mevcut schema default’u: `0`<br>Aralık `≥ 0`<br>Seçenek: `token length` |
| &emsp;`appearance.effect` | `group` | Grup — Alt alanları grupla | — |
| &emsp;&emsp;`appearance.effect.shadow` | `leaf`<br>`list<Shadow>` | Liste — Sıralı Shadow kartları; her kartta renk, ölçüler, inset | Mevcut schema default’u: `[]`<br>Seçenek: `token; list of (token Shadow; record)` |
| &emsp;&emsp;`appearance.effect.blur` | `leaf`<br>`number` | Sayı — Sayısal giriş | Mevcut schema default’u: `0`<br>Aralık `≥ 0`<br>Seçenek: `token number` |
| &emsp;&emsp;`appearance.effect.backdrop-blur` | `leaf`<br>`number` | Sayı — Sayısal giriş | Mevcut schema default’u: `0`<br>Aralık `≥ 0`<br>Seçenek: `token number` |
| &emsp;&emsp;`appearance.effect.blend` | `leaf`<br>`Blend` | Tek seçim — Bir seçenek seç | Mevcut schema default’u: `normal`<br>Seçenek: `enum of Blend` |
| &emsp;&emsp;`appearance.effect.filter` | `leaf`<br>`list<Filter>` | Liste — Sıralı Filter kartları; tür ve miktar | Mevcut schema default’u: `[]`<br>Seçenek: `list of record` |
| &emsp;&emsp;`appearance.effect.mask` | `leaf`<br>`(vector \| image \| Gradient)?` | Birleşik — Vektör / görsel asset veya Gradient formu | Mevcut schema default’u: `none`<br>Seçenek: `assets vector; assets image; token Gradient; record` |
| &emsp;`appearance.clipping` | `leaf`<br>`boolean` | Boolean — Aç/kapat | Mevcut schema default’u: `false` |
| &emsp;`appearance.overflow` | `readout`<br>`{ x: boolean, y: boolean }` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `{ x: false, y: false }` |

<a id="domain-content"></a>

## 06 · content — İçerik

Kaynak: [Şema 02](language/schema/02-appearance-content.md). Bu dalın bütün kayıtları için [ilişki incelemesi](property-relationships.md#rel-content).

| Path · parent → child | Şema sınıfı · tip | Giriş kategorisi ve önerilen kontrol | Seçenek / kısıt |
|---|---|---|---|
| `content` | `group` | Grup — Alt alanları grupla | — |
| &emsp;`content.text` | `group` | Bileşik grup — Uyumlu composite token/ifade veya child satırlarını düzenleyen form; group’a record literal yazılmaz | Kapsar: `content.text.font`, `content.text.weight`, `content.text.size`, `content.text.line-height`<br>Composite: `font`, `weight`, `size`, `line-height`<br>Seçenek: `token` |
| &emsp;&emsp;`content.text.value` | `leaf`<br>`text` | Metin — Metin girişi | Mevcut schema default’u: `""` |
| &emsp;&emsp;`content.text.runs` | `leaf`<br>`list<Run>` | Liste — Sıralı Run kartları; metin aralığı ve stil | Mevcut schema default’u: `[]`<br>Seçenek: `list of record` |
| &emsp;&emsp;`content.text.run-styles` | `leaf`<br>`map<RunStyle>` | Form — Run türü → RunStyle formu | Mevcut schema default’u: `{}`<br>Seçenek: `map; known keys bold, italic, code, link, strikethrough, the kinds highlight produces and the kinds used in runs (record)` |
| &emsp;&emsp;`content.text.font` | `leaf`<br>`font` | Referans — Font ve uyumlu token seçici | Mevcut schema default’u: `sans`<br>Seçenek: `token font; assets font` |
| &emsp;&emsp;`content.text.weight` | `leaf`<br>`number` | Sayı — Sayısal giriş | Mevcut schema default’u: `400`<br>Aralık `1..1000`<br>Seçenek: `token number` |
| &emsp;&emsp;`content.text.italic` | `leaf`<br>`boolean` | Boolean — Aç/kapat | Mevcut schema default’u: `false` |
| &emsp;&emsp;`content.text.size` | `leaf`<br>`number` | Sayı — Sayısal giriş | Mevcut schema default’u: `14`<br>Aralık `≥ 0`<br>Seçenek: `token number`<br>Sayı px anlamında; length veya yüzde değildir. |
| &emsp;&emsp;`content.text.line-height` | `leaf`<br>`number?` | Sayı — Sayısal giriş | Mevcut schema default’u: `none`<br>Aralık `≥ 0`<br>Seçenek: `token number`<br>Boyutun çarpanı; px değildir. Atanmazsa font metriği. |
| &emsp;&emsp;`content.text.tracking` | `leaf`<br>`length` | Birimli ölçü — Ölçü + birim (px / %) | Mevcut schema default’u: `0`<br>Seçenek: `steps -2%, -1%, 0, 1%, 2%, 5%, 10%; token length` |
| &emsp;&emsp;`content.text.alignment` | `leaf`<br>`start \| center \| end \| left \| right \| justify` | Tek seçim — Bir seçenek seç | Mevcut schema default’u: `start`<br>Seçenek: `enum start, center, end, left, right, justify` |
| &emsp;&emsp;`content.text.vertical-alignment` | `leaf`<br>`top \| center \| bottom` | Tek seçim — Bir seçenek seç | Mevcut schema default’u: `top`<br>Seçenek: `enum top, center, bottom` |
| &emsp;&emsp;`content.text.fill` | `leaf`<br>`Paint` | Boya — Renk veya Gradient formu | Mevcut schema default’u: `#000000`<br>Seçenek: `token Paint; record`<br>MİMARİ UYUMSUZLUK: tasarım kaynağı olmadan siyah default. |
| &emsp;&emsp;`content.text.stroke` | `group` | Grup — Alt alanları grupla; activator alanlarıyla etkinleşir | Etkinleştiren: `content.text.stroke.width` |
| &emsp;&emsp;&emsp;`content.text.stroke.width` | `leaf`<br>`length` | Birimli ölçü — px ölçüsü | Mevcut schema default’u: `0`<br>Aralık `px, ≥ 0`<br>Seçenek: `token length` |
| &emsp;&emsp;&emsp;`content.text.stroke.color` | `leaf`<br>`Paint` | Boya — Renk veya Gradient formu | Mevcut schema default’u: `#000000`<br>Seçenek: `token Paint; record`<br>MİMARİ UYUMSUZLUK: tasarım kaynağı olmadan siyah default. |
| &emsp;&emsp;`content.text.decoration` | `group`<br>`(underline \| strikethrough \| overline)?` | Grup kısayolu — Bir seçenek seç | Kapsar: `content.text.decoration.line`<br>Etkinleştiren: `content.text.decoration.line`<br>Seçenek: `enum underline, strikethrough, overline` |
| &emsp;&emsp;&emsp;`content.text.decoration.line` | `leaf`<br>`(underline \| strikethrough \| overline)?` | Tek seçim — Bir seçenek seç | Mevcut schema default’u: `none`<br>Seçenek: `enum underline, strikethrough, overline` |
| &emsp;&emsp;&emsp;`content.text.decoration.color` | `leaf`<br>`color?` | Renk — Renk seçici + hex + alfa | Mevcut schema default’u: `none`<br>Seçenek: `token color` |
| &emsp;&emsp;&emsp;`content.text.decoration.style` | `leaf`<br>`solid \| dashed \| dotted \| wavy` | Tek seçim — Bir seçenek seç | Mevcut schema default’u: `solid`<br>Seçenek: `enum solid, dashed, dotted, wavy` |
| &emsp;&emsp;&emsp;`content.text.decoration.thickness` | `leaf`<br>`length?` | Birimli ölçü — px ölçüsü | Mevcut schema default’u: `none`<br>Aralık `px, ≥ 0`<br>Seçenek: `token length` |
| &emsp;&emsp;`content.text.wrapping` | `leaf`<br>`words \| characters \| off` | Tek seçim — Bir seçenek seç | Mevcut schema default’u: `words`<br>Seçenek: `enum words, characters, off` |
| &emsp;&emsp;`content.text.max-lines` | `leaf`<br>`number?` | Sayı — Sayısal giriş; yalnız tam sayı | Mevcut schema default’u: `none`<br>Aralık `integer ≥ 1`<br>Seçenek: `steps 1, 2, 3, 4, 5, 6, 8, 10; token number` |
| &emsp;&emsp;`content.text.overflow` | `leaf`<br>`visible \| clip \| ellipsis \| middle-ellipsis` | Tek seçim — Bir seçenek seç | Mevcut schema default’u: `visible`<br>Seçenek: `enum visible, clip, ellipsis, middle-ellipsis` |
| &emsp;&emsp;`content.text.truncated` | `readout`<br>`boolean` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `false` |
| &emsp;&emsp;`content.text.metrics` | `readout`<br>`TextMetrics` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `{ lines: 0, width: 0, height: 0, baseline: 0 }` |
| &emsp;&emsp;`content.text.selection` | `group`<br>`boolean` | Grup kısayolu — Aç/kapat | Kapsar: `content.text.selection.enabled` |
| &emsp;&emsp;&emsp;`content.text.selection.enabled` | `leaf`<br>`boolean` | Boolean — Aç/kapat | Mevcut schema default’u: `false` |
| &emsp;&emsp;&emsp;`content.text.selection.color` | `leaf`<br>`color` | Renk — Renk seçici + hex + alfa | Mevcut schema default’u: `#0D99FF40`<br>Seçenek: `token color`<br>MİMARİ UYUMSUZLUK: tasarım kaynağı olmadan sabit seçim rengi. |
| &emsp;&emsp;&emsp;`content.text.selection.scope` | `leaf`<br>`boolean` | Boolean — Aç/kapat | Mevcut schema default’u: `false` |
| &emsp;&emsp;&emsp;`content.text.selection.range` | `readout`<br>`TextRange?` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `none` |
| &emsp;&emsp;`content.text.editing` | `readout`<br>`boolean` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `false` |
| &emsp;&emsp;`content.text.link` | `handler`<br>`action \| list<action>` | Olay/eylem — Olay → sıralı eylemler | — |
| &emsp;&emsp;`content.text.focused-run` | `readout`<br>`number?` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `none` |
| &emsp;`content.image` | `group`<br>`(image \| file \| text)?` | Grup kısayolu — Görsel asset / file değeri / metin kaynağı | Kapsar: `content.image.source`<br>Etkinleştiren: `content.image.source`<br>Seçenek: `assets image; text` |
| &emsp;&emsp;`content.image.source` | `leaf`<br>`(image \| file \| text)?` | Birleşik — Görsel asset / file değeri / metin kaynağı | Mevcut schema default’u: `none`<br>Seçenek: `assets image; text` |
| &emsp;&emsp;`content.image.fit` | `leaf`<br>`cover \| contain \| stretch \| natural` | Tek seçim — Bir seçenek seç | Mevcut schema default’u: `cover`<br>Seçenek: `enum cover, contain, stretch, natural` |
| &emsp;&emsp;`content.image.alignment` | `leaf`<br>`Align` | Tek seçim — Bir seçenek seç | Mevcut schema default’u: `center`<br>Seçenek: `enum of Align` |
| &emsp;&emsp;`content.image.crop` | `leaf`<br>`Rect?` | Form — x / y / width / height alanları | Mevcut schema default’u: `none`<br>Aralık `every field 0..1`<br>Seçenek: `record x, y, width, height: steps 0, 0.25, 0.5, 0.75, 1`<br>Normalize görsel koordinatları; genel Rect px kullanımından farklı. |
| &emsp;&emsp;`content.image.sampling` | `leaf`<br>`smooth \| pixelated` | Tek seçim — Bir seçenek seç | Mevcut schema default’u: `smooth`<br>Seçenek: `enum smooth, pixelated` |
| &emsp;&emsp;`content.image.status` | `readout`<br>`LoadStatus` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `empty` |
| &emsp;&emsp;`content.image.natural-size` | `readout`<br>`Size?` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `none` |
| &emsp;`content.vector` | `group`<br>`vector?` | Grup kısayolu — Asset seçici (vector) | Kapsar: `content.vector.source`<br>Etkinleştiren: `content.vector.source`, `content.vector.path`<br>Seçenek: `assets vector` |
| &emsp;&emsp;`content.vector.source` | `leaf`<br>`vector?` | Referans — Asset seçici (vector) | Mevcut schema default’u: `none`<br>Seçenek: `assets vector` |
| &emsp;&emsp;`content.vector.path` | `leaf`<br>`text?` | Metin — Metin girişi | Mevcut schema default’u: `none` |
| &emsp;&emsp;`content.vector.fill` | `leaf`<br>`Paint?` | Boya — Renk veya Gradient formu | Mevcut schema default’u: `none`<br>Seçenek: `token Paint; record` |
| &emsp;&emsp;`content.vector.stroke` | `group` | Grup — Alt alanları grupla | — |
| &emsp;&emsp;&emsp;`content.vector.stroke.color` | `leaf`<br>`Paint?` | Boya — Renk veya Gradient formu | Mevcut schema default’u: `none`<br>Seçenek: `token Paint; record` |
| &emsp;&emsp;&emsp;`content.vector.stroke.width` | `leaf`<br>`length?` | Birimli ölçü — px ölçüsü | Mevcut schema default’u: `none`<br>Aralık `px, ≥ 0`<br>Seçenek: `token length` |
| &emsp;&emsp;&emsp;`content.vector.stroke.cap` | `leaf`<br>`butt \| round \| square` | Tek seçim — Bir seçenek seç | Mevcut schema default’u: `butt`<br>Seçenek: `enum butt, round, square` |
| &emsp;&emsp;&emsp;`content.vector.stroke.join` | `leaf`<br>`miter \| round \| bevel` | Tek seçim — Bir seçenek seç | Mevcut schema default’u: `miter`<br>Seçenek: `enum miter, round, bevel` |
| &emsp;&emsp;&emsp;`content.vector.stroke.dash` | `leaf`<br>`list<number>` | Liste — Sıralı sayı listesi; çizgi ve boşluk uzunlukları | Mevcut schema default’u: `[]`<br>Aralık `every item ≥ 0`<br>Seçenek: `list of steps 1, 2, 3, 4, 6, 8` |
| &emsp;&emsp;`content.vector.boolean` | `leaf`<br>`(union \| subtract \| intersect \| exclude)?` | Tek seçim — Bir seçenek seç | Mevcut schema default’u: `none`<br>Seçenek: `enum union, subtract, intersect, exclude` |
| &emsp;&emsp;`content.vector.winding` | `leaf`<br>`nonzero \| evenodd` | Tek seçim — Bir seçenek seç | Mevcut schema default’u: `nonzero`<br>Seçenek: `enum nonzero, evenodd` |
| &emsp;`content.video` | `group`<br>`(file \| text)?` | Grup kısayolu — Metin kaynağı veya file değerine referans | Kapsar: `content.video.source`<br>Etkinleştiren: `content.video.source` |
| &emsp;&emsp;`content.video.source` | `leaf`<br>`(file \| text)?` | Birleşik — Metin kaynağı veya file değerine referans | Mevcut schema default’u: `none` |
| &emsp;&emsp;`content.video.playing` | `leaf`<br>`boolean` | Boolean — Aç/kapat | Mevcut schema default’u: `false` |
| &emsp;&emsp;`content.video.time` | `leaf`<br>`duration` | Süre — Süre + birim (ms / s) | Mevcut schema default’u: `0ms`<br>Aralık `≥ 0ms`<br>İki yönlü hedef: `bind edge`<br>Seçenek: `token duration; lvalue duration` |
| &emsp;&emsp;`content.video.loop` | `leaf`<br>`boolean` | Boolean — Aç/kapat | Mevcut schema default’u: `false` |
| &emsp;&emsp;`content.video.muted` | `leaf`<br>`boolean` | Boolean — Aç/kapat | Mevcut schema default’u: `false` |
| &emsp;&emsp;`content.video.volume` | `leaf`<br>`number` | Sayı — Sayısal giriş | Mevcut schema default’u: `1`<br>Aralık `0..1`<br>Seçenek: `steps 0, 0.25, 0.5, 0.75, 1; token number` |
| &emsp;&emsp;`content.video.rate` | `leaf`<br>`number` | Sayı — Sayısal giriş | Mevcut schema default’u: `1`<br>Aralık `0.25..4`<br>Seçenek: `steps 0.25, 0.5, 0.75, 1, 1.25, 1.5, 2, 4; token number` |
| &emsp;&emsp;`content.video.fit` | `leaf`<br>`cover \| contain \| stretch \| natural` | Tek seçim — Bir seçenek seç | Mevcut schema default’u: `contain`<br>Seçenek: `enum cover, contain, stretch, natural` |
| &emsp;&emsp;`content.video.alignment` | `leaf`<br>`Align` | Tek seçim — Bir seçenek seç | Mevcut schema default’u: `center`<br>Seçenek: `enum of Align` |
| &emsp;&emsp;`content.video.status` | `readout`<br>`MediaStatus` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `empty` |
| &emsp;&emsp;`content.video.duration` | `readout`<br>`duration?` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `none` |
| &emsp;&emsp;`content.video.natural-size` | `readout`<br>`Size?` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `none` |
| &emsp;`content.audio` | `group`<br>`(file \| text)?` | Grup kısayolu — Metin kaynağı veya file değerine referans | Kapsar: `content.audio.source`<br>Etkinleştiren: `content.audio.source` |
| &emsp;&emsp;`content.audio.source` | `leaf`<br>`(file \| text)?` | Birleşik — Metin kaynağı veya file değerine referans | Mevcut schema default’u: `none` |
| &emsp;&emsp;`content.audio.playing` | `leaf`<br>`boolean` | Boolean — Aç/kapat | Mevcut schema default’u: `false` |
| &emsp;&emsp;`content.audio.time` | `leaf`<br>`duration` | Süre — Süre + birim (ms / s) | Mevcut schema default’u: `0ms`<br>Aralık `≥ 0ms`<br>İki yönlü hedef: `bind edge`<br>Seçenek: `token duration; lvalue duration` |
| &emsp;&emsp;`content.audio.loop` | `leaf`<br>`boolean` | Boolean — Aç/kapat | Mevcut schema default’u: `false` |
| &emsp;&emsp;`content.audio.muted` | `leaf`<br>`boolean` | Boolean — Aç/kapat | Mevcut schema default’u: `false` |
| &emsp;&emsp;`content.audio.volume` | `leaf`<br>`number` | Sayı — Sayısal giriş | Mevcut schema default’u: `1`<br>Aralık `0..1`<br>Seçenek: `steps 0, 0.25, 0.5, 0.75, 1; token number` |
| &emsp;&emsp;`content.audio.rate` | `leaf`<br>`number` | Sayı — Sayısal giriş | Mevcut schema default’u: `1`<br>Aralık `0.25..4`<br>Seçenek: `steps 0.25, 0.5, 0.75, 1, 1.25, 1.5, 2, 4; token number` |
| &emsp;&emsp;`content.audio.status` | `readout`<br>`MediaStatus` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `empty` |
| &emsp;&emsp;`content.audio.duration` | `readout`<br>`duration?` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `none` |
| &emsp;`content.canvas` | `leaf`<br>`list<Shape>` | Liste — Sıralı Shape kartları; şekil türüne göre alanlar | Mevcut schema default’u: `[]`<br>Seçenek: `list of record` |
| &emsp;`content.embedded` | `group`<br>`text?` | Grup kısayolu — Metin girişi | Kapsar: `content.embedded.source`<br>Etkinleştiren: `content.embedded.source` |
| &emsp;&emsp;`content.embedded.source` | `leaf`<br>`text?` | Metin — Metin girişi | Mevcut schema default’u: `none` |
| &emsp;&emsp;`content.embedded.status` | `readout`<br>`LoadStatus` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `empty` |

<a id="domain-interaction"></a>

## 07 · interaction — Etkileşim

Kaynak: [Şema 03](language/schema/03-interaction-input.md). Bu dalın bütün kayıtları için [ilişki incelemesi](property-relationships.md#rel-interaction).

| Path · parent → child | Şema sınıfı · tip | Giriş kategorisi ve önerilen kontrol | Seçenek / kısıt |
|---|---|---|---|
| `interaction` | `group` | Grup — Alt alanları grupla | — |
| &emsp;`interaction.pointer` | `group` | Grup — Alt alanları grupla | — |
| &emsp;&emsp;`interaction.pointer.click` | `handler`<br>`action \| list<action>` | Olay/eylem — Olay → sıralı eylemler | — |
| &emsp;&emsp;`interaction.pointer.double-click` | `handler`<br>`action \| list<action>` | Olay/eylem — Olay → sıralı eylemler | — |
| &emsp;&emsp;`interaction.pointer.hover` | `handler`<br>`action \| list<action>` | Olay/eylem — Olay anahtarı/filtreleri + sıralı eylemler | Seçenek: `key enter, leave; actions` |
| &emsp;&emsp;`interaction.pointer.press` | `handler`<br>`action \| list<action>` | Olay/eylem — Olay anahtarı/filtreleri + sıralı eylemler | Seçenek: `key enum primary, secondary, middle, back, forward or none; actions` |
| &emsp;&emsp;`interaction.pointer.release` | `handler`<br>`action \| list<action>` | Olay/eylem — Olay anahtarı/filtreleri + sıralı eylemler | Seçenek: `key enum primary, secondary, middle, back, forward or none; actions` |
| &emsp;&emsp;`interaction.pointer.move` | `handler`<br>`action \| list<action>` | Olay/eylem — Olay → sıralı eylemler | — |
| &emsp;&emsp;`interaction.pointer.wheel` | `handler`<br>`action \| list<action>` | Olay/eylem — Olay → sıralı eylemler | — |
| &emsp;&emsp;`interaction.pointer.context` | `handler`<br>`action \| list<action>` | Olay/eylem — Olay → sıralı eylemler | — |
| &emsp;&emsp;`interaction.pointer.position` | `readout`<br>`(space: SpaceRef) → Point?` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `none`<br>Seçenek: `read; space: enum screen, viewport, world, local or things` |
| &emsp;&emsp;`interaction.pointer.delta` | `readout`<br>`(space: SpaceRef) → Point` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `{ x: 0, y: 0 }`<br>Seçenek: `read; space: enum screen, viewport, world, local or things` |
| &emsp;&emsp;`interaction.pointer.button` | `readout`<br>`PointerButton?` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `none` |
| &emsp;&emsp;`interaction.pointer.type` | `readout`<br>`PointerType` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `mouse` |
| &emsp;&emsp;`interaction.pointer.pressure` | `readout`<br>`number` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `0`<br>Aralık `0..1` |
| &emsp;&emsp;`interaction.pointer.hovered` | `readout`<br>`boolean` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `false` |
| &emsp;&emsp;`interaction.pointer.pressed` | `readout`<br>`boolean` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `false` |
| &emsp;&emsp;`interaction.pointer.captured` | `readout`<br>`boolean` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `false` |
| &emsp;&emsp;`interaction.pointer.approaching` | `readout`<br>`boolean` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `false` |
| &emsp;&emsp;`interaction.pointer.passthrough` | `leaf`<br>`boolean` | Boolean — Aç/kapat | Mevcut schema default’u: `false` |
| &emsp;`interaction.gesture` | `group` | Grup — Alt alanları grupla | — |
| &emsp;&emsp;`interaction.gesture.tap` | `handler`<br>`action \| list<action>` | Olay/eylem — Olay → sıralı eylemler | — |
| &emsp;&emsp;`interaction.gesture.long-press` | `handler`<br>`action \| list<action>` | Olay/eylem — Olay → sıralı eylemler | — |
| &emsp;&emsp;`interaction.gesture.swipe` | `handler`<br>`action \| list<action>` | Olay/eylem — Olay → sıralı eylemler | — |
| &emsp;&emsp;`interaction.gesture.pinch` | `handler`<br>`action \| list<action>` | Olay/eylem — Olay anahtarı/filtreleri + sıralı eylemler | Seçenek: `key enum change, start, end; actions` |
| &emsp;&emsp;`interaction.gesture.rotate` | `handler`<br>`action \| list<action>` | Olay/eylem — Olay anahtarı/filtreleri + sıralı eylemler | Seçenek: `key enum change, start, end; actions` |
| &emsp;`interaction.keyboard` | `group` | Grup — Alt alanları grupla | — |
| &emsp;&emsp;`interaction.keyboard.key` | `handler`<br>`action \| list<action>` | Olay/eylem — Olay anahtarı/filtreleri + sıralı eylemler | Seçenek: `key name: none or keyname; phase: enum press, release; actions` |
| &emsp;&emsp;`interaction.keyboard.shortcut` | `handler`<br>`action \| list<action>` | Olay/eylem — Olay anahtarı/filtreleri + sıralı eylemler | Seçenek: `key chord; actions` |
| &emsp;&emsp;`interaction.keyboard.composition` | `handler`<br>`action \| list<action>` | Olay/eylem — Olay anahtarı/filtreleri + sıralı eylemler | Seçenek: `key enum start, update, end; actions` |
| &emsp;&emsp;`interaction.keyboard.modifiers` | `readout`<br>`Modifiers` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `{ shift: false, alt: false, ctrl: false, cmd: false, mod: false }` |
| &emsp;&emsp;`interaction.keyboard.held` | `readout`<br>`list<text>` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `[]` |
| &emsp;`interaction.focus` | `group` | Grup — Alt alanları grupla | — |
| &emsp;&emsp;`interaction.focus.focusable` | `leaf`<br>`boolean \| auto` | Birleşik — Üç durum: auto / true / false | Mevcut schema default’u: `auto`<br>Seçenek: `enum auto; bool` |
| &emsp;&emsp;`interaction.focus.autofocus` | `leaf`<br>`boolean` | Boolean — Aç/kapat | Mevcut schema default’u: `false` |
| &emsp;&emsp;`interaction.focus.focus-order` | `leaf`<br>`number` | Sayı — Sayısal giriş | Mevcut schema default’u: `0`<br>Seçenek: `steps 0 to the sibling count − 1; token number` |
| &emsp;&emsp;`interaction.focus.focus-scope` | `group` | Grup — Alt alanları grupla; activator alanlarıyla etkinleşir | Etkinleştiren: `interaction.focus.focus-scope.trap`, `interaction.focus.focus-scope.navigation`, `interaction.focus.focus-scope.typeahead`, `interaction.focus.focus-scope.entry`, `interaction.focus.focus-scope.restore` |
| &emsp;&emsp;&emsp;`interaction.focus.focus-scope.trap` | `leaf`<br>`boolean` | Boolean — Aç/kapat | Mevcut schema default’u: `false` |
| &emsp;&emsp;&emsp;`interaction.focus.focus-scope.navigation` | `leaf`<br>`(horizontal-arrows \| vertical-arrows \| arrows \| grid)?` | Tek seçim — Bir seçenek seç | Mevcut schema default’u: `none`<br>Seçenek: `enum horizontal-arrows, vertical-arrows, arrows, grid` |
| &emsp;&emsp;&emsp;`interaction.focus.focus-scope.wrap` | `leaf`<br>`boolean` | Boolean — Aç/kapat | Mevcut schema default’u: `false` |
| &emsp;&emsp;&emsp;`interaction.focus.focus-scope.typeahead` | `leaf`<br>`boolean` | Boolean — Aç/kapat | Mevcut schema default’u: `false` |
| &emsp;&emsp;&emsp;`interaction.focus.focus-scope.entry` | `leaf`<br>`first \| last \| selected \| last-focused` | Tek seçim — Bir seçenek seç | Mevcut schema default’u: `first`<br>Seçenek: `enum first, last, selected, last-focused` |
| &emsp;&emsp;&emsp;`interaction.focus.focus-scope.restore` | `leaf`<br>`thing \| previous \| skip` | Birleşik — previous / skip veya Thing seçici | Mevcut schema default’u: `previous`<br>Seçenek: `enum previous, skip; things` |
| &emsp;&emsp;`interaction.focus.focused` | `leaf`<br>`boolean` | Boolean — Aç/kapat | Mevcut schema default’u: `false`<br>İki yönlü hedef: `bind edge`<br>Seçenek: `bool; lvalue boolean` |
| &emsp;&emsp;`interaction.focus.focus-visible` | `readout`<br>`boolean` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `false` |
| &emsp;&emsp;`interaction.focus.focus-within` | `readout`<br>`boolean` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `false` |
| &emsp;`interaction.cursor` | `mode-group`<br>`Cursor` | Tek seçim — Bir seçenek seç | Mevcut schema default’u: `auto`<br>Seçenek: `enum of Cursor` |
| &emsp;&emsp;`interaction.cursor.auto` | `alternative` | Mod seçeneği — Parent modunun seçeneği; bağımsız toggle yok | — |
| &emsp;&emsp;`interaction.cursor.default` | `alternative` | Mod seçeneği — Parent modunun seçeneği; bağımsız toggle yok | — |
| &emsp;&emsp;`interaction.cursor.pointer` | `alternative` | Mod seçeneği — Parent modunun seçeneği; bağımsız toggle yok | — |
| &emsp;&emsp;`interaction.cursor.i-beam` | `alternative` | Mod seçeneği — Parent modunun seçeneği; bağımsız toggle yok | — |
| &emsp;&emsp;`interaction.cursor.vertical-i-beam` | `alternative` | Mod seçeneği — Parent modunun seçeneği; bağımsız toggle yok | — |
| &emsp;&emsp;`interaction.cursor.crosshair` | `alternative` | Mod seçeneği — Parent modunun seçeneği; bağımsız toggle yok | — |
| &emsp;&emsp;`interaction.cursor.move` | `alternative` | Mod seçeneği — Parent modunun seçeneği; bağımsız toggle yok | — |
| &emsp;&emsp;`interaction.cursor.grab` | `alternative` | Mod seçeneği — Parent modunun seçeneği; bağımsız toggle yok | — |
| &emsp;&emsp;`interaction.cursor.grabbing` | `alternative` | Mod seçeneği — Parent modunun seçeneği; bağımsız toggle yok | — |
| &emsp;&emsp;`interaction.cursor.not-allowed` | `alternative` | Mod seçeneği — Parent modunun seçeneği; bağımsız toggle yok | — |
| &emsp;&emsp;`interaction.cursor.wait` | `alternative` | Mod seçeneği — Parent modunun seçeneği; bağımsız toggle yok | — |
| &emsp;&emsp;`interaction.cursor.progress` | `alternative` | Mod seçeneği — Parent modunun seçeneği; bağımsız toggle yok | — |
| &emsp;&emsp;`interaction.cursor.help` | `alternative` | Mod seçeneği — Parent modunun seçeneği; bağımsız toggle yok | — |
| &emsp;&emsp;`interaction.cursor.context-menu` | `alternative` | Mod seçeneği — Parent modunun seçeneği; bağımsız toggle yok | — |
| &emsp;&emsp;`interaction.cursor.copy` | `alternative` | Mod seçeneği — Parent modunun seçeneği; bağımsız toggle yok | — |
| &emsp;&emsp;`interaction.cursor.alias` | `alternative` | Mod seçeneği — Parent modunun seçeneği; bağımsız toggle yok | — |
| &emsp;&emsp;`interaction.cursor.zoom-in` | `alternative` | Mod seçeneği — Parent modunun seçeneği; bağımsız toggle yok | — |
| &emsp;&emsp;`interaction.cursor.zoom-out` | `alternative` | Mod seçeneği — Parent modunun seçeneği; bağımsız toggle yok | — |
| &emsp;&emsp;`interaction.cursor.resize-horizontal` | `alternative` | Mod seçeneği — Parent modunun seçeneği; bağımsız toggle yok | — |
| &emsp;&emsp;`interaction.cursor.resize-vertical` | `alternative` | Mod seçeneği — Parent modunun seçeneği; bağımsız toggle yok | — |
| &emsp;&emsp;`interaction.cursor.resize-diagonal-down` | `alternative` | Mod seçeneği — Parent modunun seçeneği; bağımsız toggle yok | — |
| &emsp;&emsp;`interaction.cursor.resize-diagonal-up` | `alternative` | Mod seçeneği — Parent modunun seçeneği; bağımsız toggle yok | — |
| &emsp;&emsp;`interaction.cursor.resize-column` | `alternative` | Mod seçeneği — Parent modunun seçeneği; bağımsız toggle yok | — |
| &emsp;&emsp;`interaction.cursor.resize-row` | `alternative` | Mod seçeneği — Parent modunun seçeneği; bağımsız toggle yok | — |
| &emsp;&emsp;`interaction.cursor.rotate` | `alternative` | Mod seçeneği — Parent modunun seçeneği; bağımsız toggle yok | — |
| &emsp;&emsp;`interaction.cursor.hidden` | `alternative` | Mod seçeneği — Parent modunun seçeneği; bağımsız toggle yok | — |
| &emsp;&emsp;`interaction.cursor.custom` | `alternative` | Mod seçeneği — Parent modunun seçeneği; bağımsız toggle yok | — |
| &emsp;&emsp;&emsp;`interaction.cursor.custom.image` | `leaf`<br>`vector?` | Referans — Asset seçici (vector) | Mevcut schema default’u: `none`<br>Seçenek: `vectors` |
| &emsp;&emsp;&emsp;`interaction.cursor.custom.hotspot` | `leaf`<br>`Point` | Form — x / y alanları | Mevcut schema default’u: `{ x: 0, y: 0 }`<br>Seçenek: `record x: steps 0, 4, 8, 12, 16, 24, 32; y: the same` |

<a id="domain-manipulation"></a>

## 08 · manipulation — Doğrudan düzenleme ve seçim

Kaynak: [Şema 03](language/schema/03-interaction-input.md). Bu dalın bütün kayıtları için [ilişki incelemesi](property-relationships.md#rel-manipulation).

| Path · parent → child | Şema sınıfı · tip | Giriş kategorisi ve önerilen kontrol | Seçenek / kısıt |
|---|---|---|---|
| `manipulation` | `group` | Grup — Alt alanları grupla | — |
| &emsp;`manipulation.draggable` | `group`<br>`(move \| copy \| link)?` | Grup kısayolu — Bir seçenek seç | Kapsar: `manipulation.draggable.effect`<br>Etkinleştiren: `manipulation.draggable.effect`<br>Seçenek: `enum move, copy, link` |
| &emsp;&emsp;`manipulation.draggable.effect` | `leaf`<br>`(move \| copy \| link)?` | Tek seçim — Bir seçenek seç | Mevcut schema default’u: `none`<br>Seçenek: `enum move, copy, link` |
| &emsp;&emsp;`manipulation.draggable.preview` | `leaf`<br>`snapshot \| hidden` | Tek seçim — Bir seçenek seç | Mevcut schema default’u: `snapshot`<br>Seçenek: `enum snapshot, hidden` |
| &emsp;&emsp;`manipulation.draggable.start` | `handler`<br>`action \| list<action>` | Olay/eylem — Olay → sıralı eylemler | — |
| &emsp;&emsp;`manipulation.draggable.end` | `handler`<br>`action \| list<action>` | Olay/eylem — Olay → sıralı eylemler | — |
| &emsp;`manipulation.droppable` | `group`<br>`list<DropKind>` | Grup kısayolu — files / plain-text / payload işaretleri | Kapsar: `manipulation.droppable.accepts`<br>Etkinleştiren: `manipulation.droppable.accepts`<br>Seçenek: `list of enum files, plain-text, payload` |
| &emsp;&emsp;`manipulation.droppable.accepts` | `leaf`<br>`list<DropKind>` | Çoklu seçim — files / plain-text / payload işaretleri | Mevcut schema default’u: `[]`<br>Seçenek: `list of enum files, plain-text, payload` |
| &emsp;&emsp;`manipulation.droppable.drop` | `handler`<br>`action \| list<action>` | Olay/eylem — Olay → sıralı eylemler | — |
| &emsp;`manipulation.movable` | `group`<br>`(horizontal \| vertical \| both)?` | Grup kısayolu — Bir seçenek seç | Kapsar: `manipulation.movable.axis`<br>Etkinleştiren: `manipulation.movable.axis`<br>Seçenek: `enum horizontal, vertical, both` |
| &emsp;&emsp;`manipulation.movable.axis` | `leaf`<br>`(horizontal \| vertical \| both)?` | Tek seçim — Bir seçenek seç | Mevcut schema default’u: `none`<br>Seçenek: `enum horizontal, vertical, both` |
| &emsp;&emsp;`manipulation.movable.bounds` | `leaf`<br>`thing?` | Referans — Kapsamdaki Thing seçici | Mevcut schema default’u: `none`<br>Seçenek: `things` |
| &emsp;&emsp;`manipulation.movable.start` | `handler`<br>`action \| list<action>` | Olay/eylem — Olay → sıralı eylemler | — |
| &emsp;&emsp;`manipulation.movable.move` | `handler`<br>`action \| list<action>` | Olay/eylem — Olay → sıralı eylemler | — |
| &emsp;&emsp;`manipulation.movable.end` | `handler`<br>`action \| list<action>` | Olay/eylem — Olay → sıralı eylemler | — |
| &emsp;`manipulation.resizable` | `group`<br>`(horizontal \| vertical \| both)?` | Grup kısayolu — Bir seçenek seç | Kapsar: `manipulation.resizable.axis`<br>Etkinleştiren: `manipulation.resizable.axis`<br>Seçenek: `enum horizontal, vertical, both` |
| &emsp;&emsp;`manipulation.resizable.axis` | `leaf`<br>`(horizontal \| vertical \| both)?` | Tek seçim — Bir seçenek seç | Mevcut schema default’u: `none`<br>Seçenek: `enum horizontal, vertical, both` |
| &emsp;&emsp;`manipulation.resizable.start` | `handler`<br>`action \| list<action>` | Olay/eylem — Olay → sıralı eylemler | — |
| &emsp;&emsp;`manipulation.resizable.resize` | `handler`<br>`action \| list<action>` | Olay/eylem — Olay → sıralı eylemler | — |
| &emsp;&emsp;`manipulation.resizable.end` | `handler`<br>`action \| list<action>` | Olay/eylem — Olay → sıralı eylemler | — |
| &emsp;`manipulation.rotatable` | `group`<br>`boolean` | Grup kısayolu — Aç/kapat | Kapsar: `manipulation.rotatable.enabled`<br>Etkinleştiren: `manipulation.rotatable.enabled` |
| &emsp;&emsp;`manipulation.rotatable.enabled` | `leaf`<br>`boolean` | Boolean — Aç/kapat | Mevcut schema default’u: `false` |
| &emsp;&emsp;`manipulation.rotatable.step` | `leaf`<br>`angle?` | Açı — Açı girişi (deg) | Mevcut schema default’u: `none`<br>Aralık `> 0deg`<br>Seçenek: `steps 1deg, 5deg, 15deg, 45deg, 90deg; token angle` |
| &emsp;&emsp;`manipulation.rotatable.start` | `handler`<br>`action \| list<action>` | Olay/eylem — Olay → sıralı eylemler | — |
| &emsp;&emsp;`manipulation.rotatable.rotate` | `handler`<br>`action \| list<action>` | Olay/eylem — Olay → sıralı eylemler | — |
| &emsp;&emsp;`manipulation.rotatable.end` | `handler`<br>`action \| list<action>` | Olay/eylem — Olay → sıralı eylemler | — |
| &emsp;`manipulation.selectable` | `leaf`<br>`boolean` | Boolean — Aç/kapat | Mevcut schema default’u: `false` |
| &emsp;`manipulation.selection` | `group` | Grup — Alt alanları grupla; activator alanlarıyla etkinleşir | Etkinleştiren: `manipulation.selection.mode` |
| &emsp;&emsp;`manipulation.selection.mode` | `leaf`<br>`(single \| multiple)?` | Tek seçim — Bir seçenek seç | Mevcut schema default’u: `none`<br>Seçenek: `enum single, multiple` |
| &emsp;&emsp;`manipulation.selection.value` | `leaf`<br>`text?` | Referans — Selection scope içindeki öğe kimliği | Mevcut schema default’u: `none`<br>İki yönlü hedef: `bind held`<br>Seçenek: `ids; lvalue text?` |
| &emsp;&emsp;`manipulation.selection.values` | `leaf`<br>`list<text>` | Liste — Seçim sırasını koruyan öğe kimliği listesi | Mevcut schema default’u: `[]`<br>İki yönlü hedef: `bind held`<br>Seçenek: `list of ids; lvalue list<text>` |
| &emsp;&emsp;`manipulation.selection.required` | `leaf`<br>`boolean` | Boolean — Aç/kapat | Mevcut schema default’u: `false` |
| &emsp;&emsp;`manipulation.selection.follows-focus` | `leaf`<br>`boolean` | Boolean — Aç/kapat | Mevcut schema default’u: `false` |
| &emsp;`manipulation.selected` | `readout`<br>`boolean` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `false` |
| &emsp;`manipulation.dragging` | `readout`<br>`boolean` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `false` |
| &emsp;`manipulation.drag-over` | `readout`<br>`boolean` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `false` |
| &emsp;`manipulation.payload` | `leaf`<br>`any` | Serbest veri — Veri türü seçimi; record/metin ve uygun değer kaynağı | Mevcut schema default’u: `none`<br>Seçenek: `record; text` |
| &emsp;`manipulation.editable` | `leaf`<br>`boolean` | Boolean — Aç/kapat | Mevcut schema default’u: `true` |
| &emsp;`manipulation.reorderable` | `group`<br>`(within \| across)?` | Grup kısayolu — Bir seçenek seç | Kapsar: `manipulation.reorderable.scope`<br>Etkinleştiren: `manipulation.reorderable.scope`<br>Seçenek: `enum within, across` |
| &emsp;&emsp;`manipulation.reorderable.scope` | `leaf`<br>`(within \| across)?` | Tek seçim — Bir seçenek seç | Mevcut schema default’u: `none`<br>Seçenek: `enum within, across` |
| &emsp;&emsp;`manipulation.reorderable.group` | `leaf`<br>`text?` | Metin — Metin girişi | Mevcut schema default’u: `none` |
| &emsp;&emsp;`manipulation.reorderable.reorder` | `handler`<br>`action \| list<action>` | Olay/eylem — Olay → sıralı eylemler | — |
| &emsp;`manipulation.clipboard` | `group` | Grup — Alt alanları grupla | — |
| &emsp;&emsp;`manipulation.clipboard.copy` | `handler`<br>`action \| list<action>` | Olay/eylem — Olay → sıralı eylemler | — |
| &emsp;&emsp;`manipulation.clipboard.cut` | `handler`<br>`action \| list<action>` | Olay/eylem — Olay → sıralı eylemler | — |
| &emsp;&emsp;`manipulation.clipboard.paste` | `handler`<br>`action \| list<action>` | Olay/eylem — Olay → sıralı eylemler | — |

<a id="domain-scroll"></a>

## 09 · scroll — Kaydırma ve görünüm alanı

Kaynak: [Şema 03](language/schema/03-interaction-input.md). Bu dalın bütün kayıtları için [ilişki incelemesi](property-relationships.md#rel-scroll).

| Path · parent → child | Şema sınıfı · tip | Giriş kategorisi ve önerilen kontrol | Seçenek / kısıt |
|---|---|---|---|
| `scroll` | `group` | Grup — Alt alanları grupla; activator alanlarıyla etkinleşir | Etkinleştiren: `scroll.scrollable` |
| &emsp;`scroll.scrollable` | `leaf`<br>`boolean` | Boolean — Aç/kapat | Mevcut schema default’u: `false` |
| &emsp;`scroll.axis` | `leaf`<br>`horizontal \| vertical \| both` | Tek seçim — Bir seçenek seç | Mevcut schema default’u: `vertical`<br>Seçenek: `enum horizontal, vertical, both` |
| &emsp;`scroll.offset` | `leaf`<br>`Point` | Form — x / y alanları | Mevcut schema default’u: `{ x: 0, y: 0 }`<br>İki yönlü hedef: `bind held`<br>Seçenek: `lvalue Point; record` |
| &emsp;`scroll.extent` | `readout`<br>`Point` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `{ x: 0, y: 0 }` |
| &emsp;`scroll.overscroll` | `group` | Grup — Alt alanları grupla | — |
| &emsp;&emsp;`scroll.overscroll.chain` | `leaf`<br>`boolean` | Boolean — Aç/kapat | Mevcut schema default’u: `true` |
| &emsp;`scroll.momentum` | `readout`<br>`boolean` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `false` |
| &emsp;`scroll.snap` | `group`<br>`(proximity \| mandatory)?` | Grup kısayolu — Bir seçenek seç | Kapsar: `scroll.snap.mode`<br>Etkinleştiren: `scroll.snap.mode`, `scroll.snap.align`, `scroll.snap.stop`<br>Seçenek: `enum proximity, mandatory` |
| &emsp;&emsp;`scroll.snap.mode` | `leaf`<br>`(proximity \| mandatory)?` | Tek seçim — Bir seçenek seç | Mevcut schema default’u: `none`<br>Seçenek: `enum proximity, mandatory` |
| &emsp;&emsp;`scroll.snap.align` | `leaf`<br>`(start \| center \| end)?` | Tek seçim — Bir seçenek seç | Mevcut schema default’u: `none`<br>Seçenek: `enum start, center, end` |
| &emsp;&emsp;`scroll.snap.stop` | `leaf`<br>`boolean` | Boolean — Aç/kapat | Mevcut schema default’u: `false` |
| &emsp;`scroll.scrollbar` | `group`<br>`auto \| visible \| hidden` | Grup kısayolu — Bir seçenek seç | Kapsar: `scroll.scrollbar.visibility`<br>Seçenek: `enum auto, visible, hidden` |
| &emsp;&emsp;`scroll.scrollbar.visibility` | `leaf`<br>`auto \| visible \| hidden` | Tek seçim — Bir seçenek seç | Mevcut schema default’u: `auto`<br>Seçenek: `enum auto, visible, hidden` |
| &emsp;&emsp;`scroll.scrollbar.color` | `leaf`<br>`color` | Renk — Renk seçici + hex + alfa | Mevcut schema default’u: `#80808099`<br>Seçenek: `token color`<br>MİMARİ UYUMSUZLUK: tasarım kaynağı olmadan sabit scrollbar rengi. |
| &emsp;&emsp;`scroll.scrollbar.thickness` | `leaf`<br>`length` | Birimli ölçü — px ölçüsü | Mevcut schema default’u: `6`<br>Aralık `px, ≥ 0`<br>Seçenek: `token length` |
| &emsp;`scroll.zoom` | `group` | Grup — Alt alanları grupla; activator alanlarıyla etkinleşir | Etkinleştiren: `scroll.zoom.min`, `scroll.zoom.max` |
| &emsp;&emsp;`scroll.zoom.value` | `leaf`<br>`number` | Sayı — Sayısal giriş | Mevcut schema default’u: `1`<br>İki yönlü hedef: `bind held`<br>Seçenek: `steps 0.25, 0.5, 1, 2, 4; lvalue number; token number` |
| &emsp;&emsp;`scroll.zoom.min` | `leaf`<br>`number` | Sayı — Sayısal giriş | Mevcut schema default’u: `1`<br>Aralık `> 0`<br>Seçenek: `steps 0.1, 0.25, 0.5, 1; token number` |
| &emsp;&emsp;`scroll.zoom.max` | `leaf`<br>`number` | Sayı — Sayısal giriş | Mevcut schema default’u: `1`<br>Aralık `> 0`<br>Seçenek: `steps 1, 2, 4, 8, 16, 32, 64; token number` |
| &emsp;&emsp;`scroll.zoom.origin` | `leaf`<br>`pointer \| center` | Tek seçim — Bir seçenek seç | Mevcut schema default’u: `pointer`<br>Seçenek: `enum pointer, center` |
| &emsp;`scroll.pan` | `group` | Grup — Alt alanları grupla; activator alanlarıyla etkinleşir | Etkinleştiren: `scroll.pan.drag`, `scroll.pan.bounds` |
| &emsp;&emsp;`scroll.pan.bounds` | `leaf`<br>`content \| unbounded` | Tek seçim — Bir seçenek seç | Mevcut schema default’u: `content`<br>Seçenek: `enum content, unbounded` |
| &emsp;&emsp;`scroll.pan.drag` | `leaf`<br>`list<primary \| middle \| space>` | Çoklu seçim — primary / middle / space işaretleri | Mevcut schema default’u: `[]`<br>Seçenek: `list of enum primary, middle, space` |
| &emsp;`scroll.virtualization` | `leaf`<br>`boolean` | Boolean — Aç/kapat | Mevcut schema default’u: `false`<br>UYUMSUZLUK: mevcut bool; mimari kaldırılmasını istiyor. Kontrol tasarımına alınmamalı (rehber §6). |

<a id="domain-input"></a>

## 10 · input — Metin girişi

Kaynak: [Şema 03](language/schema/03-interaction-input.md). Bu dalın bütün kayıtları için [ilişki incelemesi](property-relationships.md#rel-input).

| Path · parent → child | Şema sınıfı · tip | Giriş kategorisi ve önerilen kontrol | Seçenek / kısıt |
|---|---|---|---|
| `input` | `group` | Grup — Alt alanları grupla; activator alanlarıyla etkinleşir | Etkinleştiren: `input.type` |
| &emsp;`input.value` | `leaf`<br>`text` | Metin — Metin girişi | Mevcut schema default’u: `""`<br>İki yönlü hedef: `bind held`<br>Seçenek: `text; lvalue text` |
| &emsp;`input.type` | `leaf`<br>`(line \| multiline)?` | Tek seçim — Bir seçenek seç | Mevcut schema default’u: `none`<br>Seçenek: `enum line, multiline` |
| &emsp;`input.placeholder` | `leaf`<br>`text` | Metin — Metin girişi | Mevcut schema default’u: `""` |
| &emsp;`input.placeholder-fill` | `leaf`<br>`Paint?` | Boya — Renk seçici; şema sabit seçenekleri color ile sınırlı | Mevcut schema default’u: `none`<br>Seçenek: `token color`<br>Tip Paint? olsa da mevcut options yalnız color sunar; kendiliğinden genişletilmez. |
| &emsp;`input.editable` | `leaf`<br>`boolean` | Boolean — Aç/kapat | Mevcut schema default’u: `true` |
| &emsp;`input.readonly` | `leaf`<br>`boolean` | Boolean — Aç/kapat | Mevcut schema default’u: `false` |
| &emsp;`input.required` | `leaf`<br>`boolean` | Boolean — Aç/kapat | Mevcut schema default’u: `false` |
| &emsp;`input.validation` | `group` | Grup — Alt alanları grupla | — |
| &emsp;&emsp;`input.validation.error` | `leaf`<br>`text?` | Metin — Metin girişi | Mevcut schema default’u: `none` |
| &emsp;&emsp;`input.validation.valid` | `readout`<br>`boolean` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `true` |
| &emsp;&emsp;`input.validation.touched` | `readout`<br>`boolean` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `false` |
| &emsp;`input.formatting` | `group` | Grup — Alt alanları grupla | — |
| &emsp;&emsp;`input.formatting.mask` | `leaf`<br>`text?` | Metin — Metin girişi | Mevcut schema default’u: `none` |
| &emsp;&emsp;`input.formatting.case` | `leaf`<br>`(upper \| lower)?` | Tek seçim — Bir seçenek seç | Mevcut schema default’u: `none`<br>Seçenek: `enum upper, lower` |
| &emsp;&emsp;`input.formatting.max-length` | `leaf`<br>`number?` | Sayı — Sayısal giriş; yalnız tam sayı | Mevcut schema default’u: `none`<br>Aralık `integer ≥ 0`<br>Seçenek: `steps 8, 16, 32, 64, 128, 256, 512; token number` |
| &emsp;`input.selection` | `leaf`<br>`TextRange` | Form — Başlangıç / bitiş metin indeksleri | Mevcut schema default’u: `{ start: 0, end: 0 }`<br>İki yönlü hedef: `bind edge`<br>Seçenek: `lvalue TextRange; record start: steps 0 and the value's grapheme count; end: the same` |
| &emsp;`input.caret` | `group` | Grup — Alt alanları grupla | — |
| &emsp;&emsp;`input.caret.color` | `leaf`<br>`color?` | Renk — Renk seçici + hex + alfa | Mevcut schema default’u: `none`<br>Seçenek: `token color` |
| &emsp;&emsp;`input.caret.width` | `leaf`<br>`length` | Birimli ölçü — px ölçüsü | Mevcut schema default’u: `2`<br>Aralık `px, ≥ 0`<br>Seçenek: `token length` |
| &emsp;&emsp;`input.caret.position` | `readout`<br>`number` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `0` |
| &emsp;&emsp;`input.caret.bounds` | `readout`<br>`(space: SpaceRef) → Rect?` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `none`<br>Seçenek: `read; space: enum screen, viewport, world, local or things` |
| &emsp;`input.keyboard-type` | `leaf`<br>`default \| numeric \| decimal \| phone \| email \| url \| search` | Tek seçim — Bir seçenek seç | Mevcut schema default’u: `default`<br>Seçenek: `enum default, numeric, decimal, phone, email, url, search` |
| &emsp;`input.autocomplete` | `leaf`<br>`(name \| given-name \| family-name \| email \| username \| current-password \| new-password \| one-time-code \| tel \| organization \| street-address \| postal-code \| city \| country \| url \| birthday)?` | Tek seçim — Bir seçenek seç | Mevcut schema default’u: `none`<br>Seçenek: `enum: the type's members, in type order` |
| &emsp;`input.secure-entry` | `leaf`<br>`boolean` | Boolean — Aç/kapat | Mevcut schema default’u: `false` |
| &emsp;`input.commit` | `handler`<br>`action \| list<action>` | Olay/eylem — Olay → sıralı eylemler | — |

<a id="domain-state"></a>

## 11 · state — Durum

Kaynak: [Şema 04](language/schema/04-state-logic-data.md). Bu dalın bütün kayıtları için [ilişki incelemesi](property-relationships.md#rel-state).

| Path · parent → child | Şema sınıfı · tip | Giriş kategorisi ve önerilen kontrol | Seçenek / kısıt |
|---|---|---|---|
| `state` | `group` | Grup — Alt alanları grupla | — |
| &emsp;`state.local` | `declaration`<br>`declarations` | Bildirim — Ad / tip / değer formu; bildirim türüne göre alanlar | Seçenek: `entries` |
| &emsp;`state.derived` | `declaration`<br>`declarations` | Bildirim — Ad / tip / değer formu; bildirim türüne göre alanlar | Seçenek: `entries`<br>İfade ile hesaplanır; sonuç state’e yazılamaz. |
| &emsp;`state.external` | `construct` | Dil/yapı — data.binding kaynağını kur; source değerini oku | — |
| &emsp;`state.binding` | `construct` | Dil/yapı — bind parametresi veya bind leaf üzerinde yazılabilir hedef seç | — |
| &emsp;`state.default` | `construct` | Dil/yapı — State/parametre bildiriminin başlangıç değeri | — |
| &emsp;`state.persistence` | `declaration`<br>`declarations` | Bildirim — Ad / tip / değer formu; bildirim türüne göre alanlar | Seçenek: `entries name: refs states; key: name`<br>Aynı Thing’in local state’leri; yalnız Screen alt ağacı. |
| &emsp;`state.synchronization` | `construct` | Dil/yapı — Veri kaynağının .value alanına yazan eylemler | — |
| &emsp;`state.history` | `declaration`<br>`declarations` | Bildirim — Ad / tip / değer formu; bildirim türüne göre alanlar | Seçenek: `entries name: refs states` |
| &emsp;&emsp;`state.history.undo` | `construct` | Dil/yapı — Eylem/ifade kurucusu; hedef ve tipli operand alanları | Seçenek: `operands state: refs states` |
| &emsp;&emsp;`state.history.redo` | `construct` | Dil/yapı — Eylem/ifade kurucusu; hedef ve tipli operand alanları | Seçenek: `operands state: refs states` |
| &emsp;&emsp;`state.history.can-undo` | `readout`<br>`boolean` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `false` |
| &emsp;&emsp;`state.history.can-redo` | `readout`<br>`boolean` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `false` |
| &emsp;`state.variables` | `construct` | Dil/yapı — Token koleksiyonları ve var() referansları | — |
| &emsp;`state.mode` | `leaf`<br>`map<symbol>` | Form — Bildirilmiş eksen → o eksenin mode seçimi | Mevcut schema default’u: `{}`<br>Seçenek: `modes` |

<a id="domain-logic"></a>

## 12 · logic — Mantık ve fonksiyonlar

Kaynak: [Şema 04](language/schema/04-state-logic-data.md). Bu dalın bütün kayıtları için [ilişki incelemesi](property-relationships.md#rel-logic).

| Path · parent → child | Şema sınıfı · tip | Giriş kategorisi ve önerilen kontrol | Seçenek / kısıt |
|---|---|---|---|
| `logic` | `group` | Grup — Alt alanları grupla | — |
| &emsp;`logic.when` | `handler`<br>`action \| list<action>` | Olay/eylem — Olay anahtarı/filtreleri + sıralı eylemler | Seçenek: `key condition: test or values; changes: enum changes; actions` |
| &emsp;`logic.if` | `construct` | Dil/yapı — Eylem/ifade kurucusu; hedef ve tipli operand alanları | Seçenek: `operands test: test; then, else: actions or typed` |
| &emsp;`logic.else` | `construct` | Dil/yapı — Eylem/ifade kurucusu; hedef ve tipli operand alanları | Seçenek: `operands` |
| &emsp;`logic.match` | `construct` | Dil/yapı — Eylem/ifade kurucusu; hedef ve tipli operand alanları | Seçenek: `operands subject: typed or none; pattern: patterns; value: actions or typed` |
| &emsp;`logic.compare` | `construct` | Dil/yapı — Eylem/ifade kurucusu; hedef ve tipli operand alanları | Seçenek: `operands operator: enum ==, !=, <, <=, >, >=, in, not in` |
| &emsp;`logic.and` | `construct` | Dil/yapı — Eylem/ifade kurucusu; hedef ve tipli operand alanları | Seçenek: `operands left, right: test` |
| &emsp;`logic.or` | `construct` | Dil/yapı — Eylem/ifade kurucusu; hedef ve tipli operand alanları | Seçenek: `operands left, right: test` |
| &emsp;`logic.not` | `construct` | Dil/yapı — Eylem/ifade kurucusu; hedef ve tipli operand alanları | Seçenek: `operands operand: bool` |
| &emsp;`logic.calculate` | `construct` | Dil/yapı — Eylem/ifade kurucusu; hedef ve tipli operand alanları | Seçenek: `operands operator: enum +, -, *, / or enum -` |
| &emsp;`logic.derive` | `construct` | Dil/yapı — Eylem/ifade kurucusu; hedef ve tipli operand alanları | Seçenek: `operands name: name; value: typed or actions` |
| &emsp;`logic.validate` | `construct` | Dil/yapı — input.validation.error değerinde koşul kur | — |
| &emsp;`logic.after` | `construct` | Dil/yapı — Eylem/ifade kurucusu; hedef ve tipli operand alanları | Seçenek: `operands delay: steps 0ms, 100ms, 150ms, 200ms, 300ms, 500ms, 1s, 2s, 5s or token duration; body: actions` |
| &emsp;`logic.every` | `construct` | Dil/yapı — Eylem/ifade kurucusu; hedef ve tipli operand alanları | Seçenek: `operands delay: steps 0ms, 100ms, 150ms, 200ms, 300ms, 500ms, 1s, 2s, 5s or token duration; body: actions` |
| &emsp;`logic.debounce` | `construct` | Dil/yapı — Eylem/ifade kurucusu; hedef ve tipli operand alanları | Seçenek: `operands delay: steps 0ms, 100ms, 150ms, 200ms, 300ms, 500ms, 1s, 2s, 5s or token duration; body: actions` |
| &emsp;`logic.throttle` | `construct` | Dil/yapı — Eylem/ifade kurucusu; hedef ve tipli operand alanları | Seçenek: `operands delay: steps 0ms, 100ms, 150ms, 200ms, 300ms, 500ms, 1s, 2s, 5s or token duration; body: actions` |
| &emsp;`logic.each` | `construct` | Dil/yapı — Eylem/ifade kurucusu; hedef ve tipli operand alanları | Seçenek: `operands source: values list<any> or values map<any>; item, index: name; body: actions` |
| &emsp;`logic.functions` | `group` | Grup — Alt alanları grupla | — |
| &emsp;&emsp;`logic.functions.math` | `group` | Grup — Alt alanları grupla | — |
| &emsp;&emsp;&emsp;`logic.functions.math.abs` | `function`<br>`(x: N) → N` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.math.floor` | `function`<br>`(x: N, step: N? = none) → N` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.math.ceil` | `function`<br>`(x: N, step: N? = none) → N` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.math.round` | `function`<br>`(x: N, step: N? = none) → N` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.math.min` | `function`<br>`(a: N, b: N, …) → N; (xs: list<N>) → N?` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.math.max` | `function`<br>`(a: N, b: N, …) → N; (xs: list<N>) → N?` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.math.clamp` | `function`<br>`(x: N, low: N, high: N) → N` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.math.mod` | `function`<br>`(x: M, y: M) → M` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.math.sqrt` | `function`<br>`(x: number) → number` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.math.pow` | `function`<br>`(x: number, y: number) → number` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.math.sin` | `function`<br>`(a: angle) → number` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.math.cos` | `function`<br>`(a: angle) → number` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.math.atan2` | `function`<br>`(y: number, x: number) → angle` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;`logic.functions.geometry` | `group` | Grup — Alt alanları grupla | — |
| &emsp;&emsp;&emsp;`logic.functions.geometry.point` | `function`<br>`(x: number, y: number) → desen::Point` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.geometry.rect` | `function`<br>`(x: number, y: number, width: number, height: number) → desen::Rect; (a: desen::Point, b: desen::Point) → desen::Rect` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.geometry.intersects` | `function`<br>`(a: desen::Rect?, b: desen::Rect?) → boolean` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.geometry.inside` | `function`<br>`(p: desen::Rect?, r: desen::Rect?) → boolean; (p: desen::Point?, r: desen::Rect?) → boolean` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.geometry.intersection` | `function`<br>`(a: desen::Rect?, b: desen::Rect?) → desen::Rect?` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.geometry.union` | `function`<br>`(a: desen::Rect, b: desen::Rect) → desen::Rect; (rs: list<desen::Rect>) → desen::Rect?` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;`logic.functions.text` | `group` | Grup — Alt alanları grupla | — |
| &emsp;&emsp;&emsp;`logic.functions.text.trim` | `function`<br>`(t: text) → text` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.text.lower` | `function`<br>`(t: text) → text` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.text.upper` | `function`<br>`(t: text) → text` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.text.starts-with` | `function`<br>`(t: text, part: text) → boolean` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.text.ends-with` | `function`<br>`(t: text, part: text) → boolean` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.text.contains` | `function`<br>`(t: text, part: text) → boolean` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.text.split` | `function`<br>`(t: text, separator: text) → list<text>` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.text.join` | `function`<br>`(parts: list<text>, separator: text = "") → text` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.text.replace` | `function`<br>`(t: text, part: text, with: text) → text` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.text.fill` | `function`<br>`(t: text, values: map<any>) → text` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.text.format-number` | `function`<br>`(x: number, decimals: number? = none, style: decimal \| percent \| compact = decimal) → text` | Fonksiyon — İfade kurucusu; tipli argüman alanları | Seçenek: `call; style: enum decimal, percent, compact` |
| &emsp;&emsp;&emsp;`logic.functions.text.format-shortcut` | `function`<br>`(shortcut: text) → text` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.text.format-json` | `function`<br>`(v: any) → text` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.text.parse` | `function`<br>`(t: text, format: lit markdown) → list<desen::Block>; (t: text, format: lit numeric) → number?; (t: text, format: lit email) → text?; (t: text, format: lit url) → text?; (t: text, format: lit hex-color) → color?; (t: text, format: lit symbol-name) → symbol?; (t: text, format: lit json) → any` | Fonksiyon — İfade kurucusu; tipli argüman alanları | Seçenek: `call; format (lit): enum markdown, numeric, email, url, hex-color, symbol-name, json` |
| &emsp;&emsp;&emsp;`logic.functions.text.highlight` | `function`<br>`(t: text, language: text) → list<desen::Run>` | Fonksiyon — İfade kurucusu; tipli argüman alanları | Seçenek: `call; language: languages` |
| &emsp;&emsp;`logic.functions.collection` | `group` | Grup — Alt alanları grupla | — |
| &emsp;&emsp;&emsp;`logic.functions.collection.count` | `function`<br>`(xs: list<T>) → number; (m: map<T>) → number; (t: text) → number; (xs: list<T>, f: T -> boolean) → number` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.collection.first` | `function`<br>`(xs: list<T>) → T?` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.collection.last` | `function`<br>`(xs: list<T>) → T?` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.collection.find` | `function`<br>`(xs: list<T>, f: T -> boolean) → T?` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.collection.find-index` | `function`<br>`(xs: list<T>, f: T -> boolean) → number?` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.collection.index-of` | `function`<br>`(xs: list<T>, v: T) → number?; (t: text, part: text) → number?` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.collection.filter` | `function`<br>`(xs: list<T>, f: T -> boolean) → list<T>` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.collection.map` | `function`<br>`(xs: list<T>, f: T -> U) → list<U>` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.collection.all` | `function`<br>`(xs: list<T>, f: T -> boolean) → boolean` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.collection.some` | `function`<br>`(xs: list<T>, f: T -> boolean) → boolean` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.collection.sort` | `function`<br>`(xs: list<T>, order: ascending \| descending = ascending) → list<T>; (xs: list<T>, key: T -> K, order: ascending \| descending = ascending) → list<T>` | Fonksiyon — İfade kurucusu; tipli argüman alanları | Seçenek: `call; order: enum ascending, descending` |
| &emsp;&emsp;&emsp;`logic.functions.collection.reverse` | `function`<br>`(xs: list<T>) → list<T>` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.collection.slice` | `function`<br>`(xs: list<T>, start: number, end: number? = none) → list<T>; (t: text, start: number, end: number? = none) → text` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.collection.concat` | `function`<br>`(a: list<T>, b: list<T>, …) → list<T>` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.collection.flatten` | `function`<br>`(xs: list<list<T>>) → list<T>` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.collection.compact` | `function`<br>`(xs: list<T?>) → list<T>` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.collection.unique` | `function`<br>`(xs: list<T>) → list<T>; (xs: list<T>, key: T -> K) → list<T>` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.collection.group-by` | `function`<br>`(xs: list<T>, key: T -> K) → list<{ key: K, items: list<T> }>` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.collection.sum` | `function`<br>`(xs: list<N>) → N; (xs: list<T>, f: T -> N) → N` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.collection.keys` | `function`<br>`(m: map<T>) → list<text>` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.collection.values` | `function`<br>`(m: map<T>) → list<T>` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.collection.entries` | `function`<br>`(m: map<T>) → list<{ key: text, value: T }>` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.collection.to-map` | `function`<br>`(xs: list<T>, key: T -> text) → map<T>; (xs: list<T>, key: T -> text, value: T -> U) → map<U>` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.collection.range` | `function`<br>`(end: number) → list<number>; (start: number, end: number, step: number = 1) → list<number>` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;`logic.functions.color` | `group` | Grup — Alt alanları grupla | — |
| &emsp;&emsp;&emsp;`logic.functions.color.mix` | `function`<br>`(a: color, b: color, t: number) → color` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.color.alpha` | `function`<br>`(c: color, a: number) → color` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.color.rgb` | `function`<br>`(r: number, g: number, b: number, a: number = 1) → color` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.color.hsl` | `function`<br>`(h: angle, s: number, l: number, a: number = 1) → color` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.color.rgb-parts` | `function`<br>`(c: color) → { r: number, g: number, b: number, a: number }` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.color.hsl-parts` | `function`<br>`(c: color) → { h: angle, s: number, l: number, a: number }` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.color.contrast` | `function`<br>`(a: color, b: color) → number` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;`logic.functions.time` | `group` | Grup — Alt alanları grupla | — |
| &emsp;&emsp;&emsp;`logic.functions.time.now` | `function`<br>`() → time; (step: duration) → time` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.time.time` | `function`<br>`(iso: text) → time?` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.time.add-time` | `function`<br>`(t: time, d: duration) → time` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.time.diff` | `function`<br>`(a: time, b: time) → duration` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.time.time-parts` | `function`<br>`(t: time, zone: local \| utc = local) → desen::TimeParts` | Fonksiyon — İfade kurucusu; tipli argüman alanları | Seçenek: `call; zone: enum local, utc` |
| &emsp;&emsp;&emsp;`logic.functions.time.make-time` | `function`<br>`(parts: { year: number, month: number, day: number, hour: number?, minute: number?, second: number?, millisecond: number? }, zone: local \| utc = local) → time` | Fonksiyon — İfade kurucusu; tipli argüman alanları | Seçenek: `call; zone: enum local, utc` |
| &emsp;&emsp;&emsp;`logic.functions.time.relative-day` | `function`<br>`(t: time, now: time) → text` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.time.format-time` | `function`<br>`(t: time, style: date \| short-date \| time-of-day \| date-time \| weekday \| weekday-short \| month-year) → text` | Fonksiyon — İfade kurucusu; tipli argüman alanları | Seçenek: `call; style: enum date, short-date, time-of-day, date-time, weekday, weekday-short, month-year` |
| &emsp;&emsp;&emsp;`logic.functions.time.format-relative` | `function`<br>`(t: time, now: time) → text` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;`logic.functions.identity` | `group` | Grup — Alt alanları grupla | — |
| &emsp;&emsp;&emsp;`logic.functions.identity.uid` | `function`<br>`() → text` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;`logic.functions.data` | `group` | Grup — Alt alanları grupla | — |
| &emsp;&emsp;&emsp;`logic.functions.data.get` | `function`<br>`(v: any, p: datapath) → any` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.data.put` | `function`<br>`(v: T, p: datapath, x: any) → T` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.data.merge` | `function`<br>`(v: T, p: datapath, fields: map<any>) → T` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.data.delete-at` | `function`<br>`(v: T, p: datapath) → T` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.data.tree-find` | `function`<br>`(root: R, f: N -> boolean) → N?` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.data.tree-path` | `function`<br>`(root: R, f: N -> boolean) → datapath?` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.data.tree-flatten` | `function`<br>`(root: R) → list<N>` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.data.tree-entries` | `function`<br>`(root: R) → list<{ node: N, depth: number, path: datapath }>` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.data.tree-map` | `function`<br>`(root: R, f: N -> N) → R` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.data.tree-filter` | `function`<br>`(root: R, f: N -> boolean) → R` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.data.tree-insert` | `function`<br>`(root: R, node: N, parent: (N -> boolean)? = none, at: number? = none) → R` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;`logic.functions.document` | `group` | Grup — Alt alanları grupla | — |
| &emsp;&emsp;&emsp;`logic.functions.document.parse-package` | `function`<br>`(files: map<text \| file>) → { document: desen::Package, unparsed: list<text>, diagnostics: list<desen::Diagnostic> }` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.document.format-package` | `function`<br>`(document: desen::Package) → { files: map<text \| file>, lines: map<text> }` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.document.check` | `function`<br>`(document: desen::Package, bindings: text? = none) → { diagnostics: list<desen::Diagnostic>, engine: text }` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.document.expand` | `function`<br>`(document: desen::Package, root: text, scope: desen::Scope) → list<desen::CanvasNode>` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.document.examples` | `function`<br>`(document: desen::Package, root: text) → list<symbol?>` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.document.run-command` | `function`<br>`(document: desen::Package, command: desen::Command, selection: text? = none, page: text? = none) → { document: desen::Package, page: text?, selection: text?, refusal: text?, diagnostics: list<desen::Diagnostic> }` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.document.escape-identity` | `function`<br>`(part: text) → text` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.document.parse-expr` | `function`<br>`(source: text) → { value: any, diagnostics: list<desen::Diagnostic> }` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.document.format-expr` | `function`<br>`(value: any) → text` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.document.expr` | `function`<br>`(op: text, fields: map<any>) → expr` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.document.parse-value` | `function`<br>`(key: text, source: text) → { value: any, diagnostics: list<desen::Diagnostic> }` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.document.format-value` | `function`<br>`(key: text, value: any, inline: boolean) → text` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.document.parse-key` | `function`<br>`(source: text) → { key: text, diagnostics: list<desen::Diagnostic> }` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |
| &emsp;&emsp;&emsp;`logic.functions.document.check-value` | `function`<br>`(key: text, source: text) → { value: any, diagnostics: list<desen::Diagnostic> }` | Fonksiyon — İfade kurucusu; tipli argüman alanları | — |

<a id="domain-events"></a>

## 13 · events — Olaylar

Kaynak: [Şema 04](language/schema/04-state-logic-data.md). Bu dalın bütün kayıtları için [ilişki incelemesi](property-relationships.md#rel-events).

| Path · parent → child | Şema sınıfı · tip | Giriş kategorisi ve önerilen kontrol | Seçenek / kısıt |
|---|---|---|---|
| `events` | `group` | Grup — Alt alanları grupla | — |
| &emsp;`events.on` | `handler`<br>`action \| list<action>` | Olay/eylem — Olay anahtarı/filtreleri + sıralı eylemler | Seçenek: `key refs custom-events; actions` |
| &emsp;`events.emit` | `construct` | Dil/yapı — Eylem/ifade kurucusu; hedef ve tipli operand alanları | Seçenek: `operands event: refs custom-events; payload: record` |
| &emsp;`events.listen` | `handler`<br>`action \| list<action>` | Olay/eylem — Olay anahtarı/filtreleri + sıralı eylemler | Seçenek: `key thing: things; event: refs custom-events or events; actions` |
| &emsp;`events.propagate` | `construct` | Dil/yapı — Eylem zincirinde stop | — |
| &emsp;`events.capture` | `handler`<br>`action \| list<action>` | Olay/eylem — Olay anahtarı/filtreleri + sıralı eylemler | Seçenek: `key refs custom-events or events bubbling; actions` |
| &emsp;`events.prevent` | `construct` | Dil/yapı — Eylem zincirinde prevent | — |
| &emsp;`events.custom` | `declaration`<br>`event-declarations` | Bildirim — Ad / tip / değer formu; bildirim türüne göre alanlar | Seçenek: `entries`<br>Event/payload bildirimi; instance üzerinde tanım yapılamaz. |

<a id="domain-actions"></a>

## 14 · actions — Eylemler

Kaynak: [Şema 04](language/schema/04-state-logic-data.md). Bu dalın bütün kayıtları için [ilişki incelemesi](property-relationships.md#rel-actions).

| Path · parent → child | Şema sınıfı · tip | Giriş kategorisi ve önerilen kontrol | Seçenek / kısıt |
|---|---|---|---|
| `actions` | `group` | Grup — Alt alanları grupla | — |
| &emsp;`actions.set` | `construct` | Dil/yapı — Eylem/ifade kurucusu; hedef ve tipli operand alanları | Seçenek: `operands target: lvalue; value: typed or actions` |
| &emsp;`actions.toggle` | `construct` | Dil/yapı — Eylem/ifade kurucusu; hedef ve tipli operand alanları | Seçenek: `operands target: lvalue` |
| &emsp;`actions.increment` | `construct` | Dil/yapı — Eylem/ifade kurucusu; hedef ve tipli operand alanları | Seçenek: `operands target: lvalue` |
| &emsp;`actions.add` | `construct` | Dil/yapı — Eylem/ifade kurucusu; hedef ve tipli operand alanları | Seçenek: `operands target: lvalue` |
| &emsp;`actions.remove` | `construct` | Dil/yapı — Eylem/ifade kurucusu; hedef ve tipli operand alanları | Seçenek: `operands target: lvalue` |
| &emsp;`actions.show` | `construct` | Dil/yapı — Eylem/ifade kurucusu; hedef ve tipli operand alanları | Seçenek: `operands thing: things` |
| &emsp;`actions.hide` | `construct` | Dil/yapı — Eylem/ifade kurucusu; hedef ve tipli operand alanları | Seçenek: `operands thing: things` |
| &emsp;`actions.focus` | `construct` | Dil/yapı — Eylem/ifade kurucusu; hedef ve tipli operand alanları | Seçenek: `operands thing: things focusable` |
| &emsp;`actions.scroll` | `construct` | Dil/yapı — Eylem/ifade kurucusu; hedef ve tipli operand alanları | Seçenek: `operands thing: things scrollable; to: enum start, end or things or record or token number; animated: bool` |
| &emsp;`actions.navigate` | `construct` | Dil/yapı — Eylem/ifade kurucusu; hedef ve tipli operand alanları | Seçenek: `operands screen: refs screens; arguments: record; replace, back: bool` |
| &emsp;`actions.open` | `construct` | Dil/yapı — Eylem/ifade kurucusu; hedef ve tipli operand alanları | Seçenek: `operands url: bool; target: refs screens or text; arguments: record` |
| &emsp;`actions.close` | `construct` | Dil/yapı — Eylem zincirinde close | — |
| &emsp;`actions.copy` | `construct` | Dil/yapı — Eylem/ifade kurucusu; hedef ve tipli operand alanları | Seçenek: `operands value: values` |
| &emsp;`actions.invoke` | `construct` | Dil/yapı — Eylem/ifade kurucusu; hedef ve tipli operand alanları | Seçenek: `operands target: refs contract-actions or refs requests` |
| &emsp;`actions.cancel` | `construct` | Dil/yapı — Eylem/ifade kurucusu; hedef ve tipli operand alanları | Seçenek: `operands handle: refs handles` |

<a id="domain-data"></a>

## 15 · data — Veri

Kaynak: [Şema 04](language/schema/04-state-logic-data.md). Bu dalın bütün kayıtları için [ilişki incelemesi](property-relationships.md#rel-data).

| Path · parent → child | Şema sınıfı · tip | Giriş kategorisi ve önerilen kontrol | Seçenek / kısıt |
|---|---|---|---|
| `data` | `group` | Grup — Alt alanları grupla | — |
| &emsp;`data.value` | `construct` | Dil/yapı — Sabit değer veya veri okuması | — |
| &emsp;`data.object` | `construct` | Dil/yapı — Record/tip kurucu | — |
| &emsp;`data.collection` | `construct` | Dil/yapı — Liste/map kurucu; indeks/öğe seçimi | — |
| &emsp;`data.binding` | `declaration`<br>`declarations` | Bildirim — Ad / tip / değer formu; bildirim türüne göre alanlar | Seçenek: `entries value: refs contract-data`<br>Yalnız Screen alt ağacı; contract data hedefi ve tipli argümanlar. |
| &emsp;`data.query` | `construct` | Dil/yapı — data.binding çağrısının adlandırılmış argümanları | — |
| &emsp;`data.filter` | `construct` | Dil/yapı — İfade kurucusunda filtreleme fonksiyonları | — |
| &emsp;`data.sort` | `construct` | Dil/yapı — İfade kurucusunda sıralama fonksiyonları | — |
| &emsp;`data.map` | `construct` | Dil/yapı — İfade kurucusunda dönüştürme fonksiyonları | — |
| &emsp;`data.aggregate` | `construct` | Dil/yapı — İfade kurucusunda toplama/özetleme fonksiyonları | — |
| &emsp;`data.pagination` | `group` | Grup — Alt alanları grupla; activator alanlarıyla etkinleşir | Etkinleştiren: `data.pagination.source` |
| &emsp;&emsp;`data.pagination.source` | `leaf`<br>`source<list<any>>?` | Referans — Kapsamdaki uyumlu kaynak seçici | Mevcut schema default’u: `none`<br>Seçenek: `refs sources` |
| &emsp;&emsp;`data.pagination.threshold` | `leaf`<br>`length` | Birimli ölçü — Ölçü + birim (px / %) | Mevcut schema default’u: `400`<br>Aralık `≥ 0`<br>Seçenek: `token length` |
| &emsp;&emsp;`data.pagination.edge` | `leaf`<br>`start \| end` | Tek seçim — Bir seçenek seç | Mevcut schema default’u: `end`<br>Seçenek: `enum end, start` |
| &emsp;`data.async` | `construct` | Dil/yapı — Source durum ve değer okumaları | — |
| &emsp;&emsp;`data.async.reload` | `construct` | Dil/yapı — Eylem/ifade kurucusu; hedef ve tipli operand alanları | Seçenek: `operands source: refs sources` |
| &emsp;`data.path` | `construct` | Dil/yapı — Veri yolu, alan ve indeks seçici | — |
| &emsp;`data.tree` | `construct` | Dil/yapı — İfade kurucusunda ağaç seçimi/fonksiyonları | — |
| &emsp;`data.schema` | `group` | Grup — Alt alanları grupla | — |
| &emsp;&emsp;`data.schema.entries` | `readout`<br>`list<SchemaEntry>` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `[]` |
| &emsp;&emsp;`data.schema.language` | `readout`<br>`list<LanguageNode>` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `[]` |
| &emsp;&emsp;`data.schema.diagnostics` | `readout`<br>`list<{ code: text, severity: error \| warning, message: text, since: text }>` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `[]` |
| &emsp;`data.package` | `group` | Grup — Alt alanları grupla | — |
| &emsp;&emsp;`data.package.files` | `readout`<br>`map<text \| file>` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `{}` |

<a id="domain-network"></a>

## 16 · network — Ağ

Kaynak: [Şema 04](language/schema/04-state-logic-data.md). Bu dalın bütün kayıtları için [ilişki incelemesi](property-relationships.md#rel-network).

| Path · parent → child | Şema sınıfı · tip | Giriş kategorisi ve önerilen kontrol | Seçenek / kısıt |
|---|---|---|---|
| `network` | `group` | Grup — Alt alanları grupla | — |
| &emsp;`network.request` | `construct` | Dil/yapı — Binding adapter kavramı; tasarım property’si yok | — |
| &emsp;`network.response` | `handler`<br>`action \| list<action>` | Olay/eylem — Olay anahtarı/filtreleri + sıralı eylemler | Seçenek: `key refs handles; actions` |
| &emsp;`network.stream` | `handler`<br>`action \| list<action>` | Olay/eylem — Olay anahtarı/filtreleri + sıralı eylemler | Seçenek: `key refs handles; actions` |
| &emsp;`network.websocket` | `construct` | Dil/yapı — Contract stream ve bindings.json eşlemesi | — |
| &emsp;`network.upload` | `construct` | Dil/yapı — Contract file parametresi ve ilerleme takibi | — |
| &emsp;`network.download` | `construct` | Dil/yapı — system.file.save çağrısı kur | — |
| &emsp;`network.external` | `construct` | Dil/yapı — Contract action hedefiyle invoke kur | — |

<a id="domain-navigation"></a>

## 17 · navigation — Gezinme

Kaynak: [Şema 04](language/schema/04-state-logic-data.md). Bu dalın bütün kayıtları için [ilişki incelemesi](property-relationships.md#rel-navigation).

| Path · parent → child | Şema sınıfı · tip | Giriş kategorisi ve önerilen kontrol | Seçenek / kısıt |
|---|---|---|---|
| `navigation` | `group` | Grup — Alt alanları grupla | — |
| &emsp;`navigation.route` | `leaf`<br>`text?` | Metin — Metin girişi | Mevcut schema default’u: `none`<br>`static`<br>Yalnız Screen kökü; sabit route metni. |
| &emsp;`navigation.destination` | `construct` | Dil/yapı — navigate / open için Screen seçici | — |
| &emsp;`navigation.current` | `readout`<br>`{ screen: text, arguments: map<any>, overlay: boolean }` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `{ screen: "", arguments: {}, overlay: false }` |
| &emsp;`navigation.history` | `readout`<br>`list<{ screen: text, arguments: map<any> }>` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `[]` |
| &emsp;`navigation.back` | `handler`<br>`action \| list<action>` | Olay/eylem — Olay → sıralı eylemler | — |
| &emsp;`navigation.deep-link` | `construct` | Dil/yapı — Screen route eşlemesi; ayrı property yok | — |
| &emsp;`navigation.transition` | `mode-group`<br>`push \| fade \| instant` | Tek seçim — Bir seçenek seç | Mevcut schema default’u: `push`<br>Seçenek: `enum push, fade, instant` |
| &emsp;&emsp;`navigation.transition.push` | `alternative` | Mod seçeneği — Parent modunun seçeneği; bağımsız toggle yok | — |
| &emsp;&emsp;&emsp;`navigation.transition.push.from` | `leaf`<br>`end \| bottom` | Tek seçim — Bir seçenek seç | Mevcut schema default’u: `end`<br>Seçenek: `enum end, bottom` |
| &emsp;&emsp;`navigation.transition.fade` | `alternative` | Mod seçeneği — Parent modunun seçeneği; bağımsız toggle yok | — |
| &emsp;&emsp;`navigation.transition.instant` | `alternative` | Mod seçeneği — Parent modunun seçeneği; bağımsız toggle yok | — |
| &emsp;&emsp;`navigation.transition.duration` | `leaf`<br>`duration` | Süre — Süre + birim (ms / s) | Mevcut schema default’u: `300ms`<br>Aralık `≥ 0ms`<br>Seçenek: `steps 150ms, 200ms, 250ms, 300ms, 400ms, 500ms; token duration` |
| &emsp;&emsp;`navigation.transition.easing` | `leaf`<br>`Easing` | Birleşik — Hazır eğri veya dört kontrol noktası (bezier) | Mevcut schema default’u: `ease-in-out`<br>Seçenek: `enum of Easing; record` |

<a id="domain-motion"></a>

## 18 · motion — Hareket

Kaynak: [Şema 05](language/schema/05-motion-responsive-system-structure.md). Bu dalın bütün kayıtları için [ilişki incelemesi](property-relationships.md#rel-motion).

| Path · parent → child | Şema sınıfı · tip | Giriş kategorisi ve önerilen kontrol | Seçenek / kısıt |
|---|---|---|---|
| `motion` | `group` | Grup — Alt alanları grupla | — |
| &emsp;`motion.duration` | `construct` | Dil/yapı — İlgili transition/animation duration alanlarını düzenle | — |
| &emsp;`motion.delay` | `construct` | Dil/yapı — İlgili transition/animation delay alanlarını düzenle | — |
| &emsp;`motion.easing` | `construct` | Dil/yapı — İlgili transition/animation veya keyframe eğrisini düzenle | — |
| &emsp;`motion.transition` | `group` | Grup — Alt alanları grupla | — |
| &emsp;&emsp;`motion.transition.properties` | `leaf`<br>`list<path> \| all` | Birleşik — all veya animasyon uygulanabilen path listesi | Mevcut schema default’u: `all`<br>Seçenek: `enum all; list of paths animatable` |
| &emsp;&emsp;`motion.transition.duration` | `leaf`<br>`duration` | Süre — Süre + birim (ms / s) | Mevcut schema default’u: `0ms`<br>Aralık `≥ 0ms`<br>Seçenek: `token duration` |
| &emsp;&emsp;`motion.transition.delay` | `leaf`<br>`duration` | Süre — Süre + birim (ms / s) | Mevcut schema default’u: `0ms`<br>Aralık `≥ 0ms`<br>Seçenek: `token duration` |
| &emsp;&emsp;`motion.transition.easing` | `leaf`<br>`Easing` | Birleşik — Hazır eğri veya dört kontrol noktası (bezier) | Mevcut schema default’u: `ease`<br>Seçenek: `enum linear, ease, ease-in, ease-out, ease-in-out, step-start, step-end, spring; record x1: steps 0, 0.25, 0.5, 0.75, 1; y1, x2, y2: the same` |
| &emsp;&emsp;`motion.transition.enter` | `group` | Grup — Alt alanları grupla; activator alanlarıyla etkinleşir | Etkinleştiren: `motion.transition.enter.from` |
| &emsp;&emsp;&emsp;`motion.transition.enter.from` | `leaf`<br>`PathMap` | Form — Animasyon path’i → o tipe uygun değer | Mevcut schema default’u: `{}`<br>Seçenek: `path map` |
| &emsp;&emsp;&emsp;`motion.transition.enter.duration` | `leaf`<br>`duration?` | Süre — Süre + birim (ms / s) | Mevcut schema default’u: `none`<br>Aralık `≥ 0ms`<br>Seçenek: `token duration` |
| &emsp;&emsp;&emsp;`motion.transition.enter.delay` | `leaf`<br>`duration?` | Süre — Süre + birim (ms / s) | Mevcut schema default’u: `none`<br>Aralık `≥ 0ms`<br>Seçenek: `token duration` |
| &emsp;&emsp;&emsp;`motion.transition.enter.easing` | `leaf`<br>`Easing?` | Birleşik — Hazır eğri veya dört kontrol noktası (bezier) | Mevcut schema default’u: `none`<br>Seçenek: `enum linear, ease, ease-in, ease-out, ease-in-out, step-start, step-end, spring; record x1: steps 0, 0.25, 0.5, 0.75, 1; y1, x2, y2: the same` |
| &emsp;&emsp;`motion.transition.exit` | `group` | Grup — Alt alanları grupla; activator alanlarıyla etkinleşir | Etkinleştiren: `motion.transition.exit.to` |
| &emsp;&emsp;&emsp;`motion.transition.exit.to` | `leaf`<br>`PathMap \| reverse` | Birleşik — reverse veya path → tipli değer formu | Mevcut schema default’u: `{}`<br>Seçenek: `enum reverse; path map` |
| &emsp;&emsp;&emsp;`motion.transition.exit.duration` | `leaf`<br>`duration?` | Süre — Süre + birim (ms / s) | Mevcut schema default’u: `none`<br>Aralık `≥ 0ms`<br>Seçenek: `token duration` |
| &emsp;&emsp;&emsp;`motion.transition.exit.delay` | `leaf`<br>`duration?` | Süre — Süre + birim (ms / s) | Mevcut schema default’u: `none`<br>Aralık `≥ 0ms`<br>Seçenek: `token duration` |
| &emsp;&emsp;&emsp;`motion.transition.exit.easing` | `leaf`<br>`Easing?` | Birleşik — Hazır eğri veya dört kontrol noktası (bezier) | Mevcut schema default’u: `none`<br>Seçenek: `enum linear, ease, ease-in, ease-out, ease-in-out, step-start, step-end, spring; record x1: steps 0, 0.25, 0.5, 0.75, 1; y1, x2, y2: the same` |
| &emsp;`motion.animation` | `group` | Grup — Alt alanları grupla; activator alanlarıyla etkinleşir | Etkinleştiren: `motion.animation.from`, `motion.animation.to`, `motion.keyframes` |
| &emsp;&emsp;`motion.animation.from` | `leaf`<br>`PathMap` | Form — Animasyon path’i → o tipe uygun değer | Mevcut schema default’u: `{}`<br>Seçenek: `path map` |
| &emsp;&emsp;`motion.animation.to` | `leaf`<br>`PathMap` | Form — Animasyon path’i → o tipe uygun değer | Mevcut schema default’u: `{}`<br>Seçenek: `path map` |
| &emsp;&emsp;`motion.animation.duration` | `leaf`<br>`duration` | Süre — Süre + birim (ms / s) | Mevcut schema default’u: `0ms`<br>Aralık `≥ 0ms`<br>Seçenek: `token duration` |
| &emsp;&emsp;`motion.animation.delay` | `leaf`<br>`duration` | Süre — Süre + birim (ms / s) | Mevcut schema default’u: `0ms`<br>Aralık `≥ 0ms`<br>Seçenek: `token duration` |
| &emsp;&emsp;`motion.animation.easing` | `leaf`<br>`Easing` | Birleşik — Hazır eğri veya dört kontrol noktası (bezier) | Mevcut schema default’u: `ease`<br>Seçenek: `enum linear, ease, ease-in, ease-out, ease-in-out, step-start, step-end, spring; record x1: steps 0, 0.25, 0.5, 0.75, 1; y1, x2, y2: the same` |
| &emsp;&emsp;`motion.animation.repeat` | `leaf`<br>`number \| infinite` | Birleşik — Tekrar sayısı veya infinite | Mevcut schema default’u: `1`<br>Aralık `≥ 0`<br>Seçenek: `enum infinite; steps 1, 2, 3, 5, 10; token number` |
| &emsp;&emsp;`motion.animation.alternate` | `leaf`<br>`boolean` | Boolean — Aç/kapat | Mevcut schema default’u: `false` |
| &emsp;&emsp;`motion.animation.play` | `leaf`<br>`boolean` | Boolean — Aç/kapat | Mevcut schema default’u: `true` |
| &emsp;`motion.keyframes` | `leaf`<br>`list<Keyframe>` | Liste — Sıralı Keyframe kartları; konum, değerler, eğri | Mevcut schema default’u: `[]`<br>Seçenek: `list of record at: steps 0, 0.25, 0.5, 0.75, 1; values: path map; easing: as in motion.transition.easing` |
| &emsp;`motion.spring` | `group`<br>`number` | Grup kısayolu — Sayısal giriş | Kapsar: `motion.spring.bounce`<br>Seçenek: `steps 0, 0.1, 0.2, 0.3, 0.5; token number` |
| &emsp;&emsp;`motion.spring.bounce` | `leaf`<br>`number` | Sayı — Sayısal giriş | Mevcut schema default’u: `0`<br>Aralık `0..0.95`<br>Seçenek: `steps 0, 0.1, 0.2, 0.3, 0.5; token number` |
| &emsp;`motion.timeline` | `mode-group`<br>`clock \| progress` | Tek seçim — Bir seçenek seç | Mevcut schema default’u: `clock`<br>Seçenek: `enum clock, progress` |
| &emsp;&emsp;`motion.timeline.clock` | `alternative` | Mod seçeneği — Parent modunun seçeneği; bağımsız toggle yok | — |
| &emsp;&emsp;`motion.timeline.progress` | `alternative` | Mod seçeneği — Parent modunun seçeneği; bağımsız toggle yok | — |
| &emsp;&emsp;&emsp;`motion.timeline.progress.value` | `leaf`<br>`number` | Sayı — Sayısal giriş | Mevcut schema default’u: `0`<br>Aralık `0..1`<br>Seçenek: `steps 0, 0.25, 0.5, 0.75, 1; token number` |
| &emsp;`motion.repeat` | `construct` | Dil/yapı — motion.animation.repeat alanını düzenle | — |

<a id="domain-responsive"></a>

## 19 · responsive — Ekrana ve ortama uyum

Kaynak: [Şema 05](language/schema/05-motion-responsive-system-structure.md). Bu dalın bütün kayıtları için [ilişki incelemesi](property-relationships.md#rel-responsive).

| Path · parent → child | Şema sınıfı · tip | Giriş kategorisi ve önerilen kontrol | Seçenek / kısıt |
|---|---|---|---|
| `responsive` | `group` | Grup — Alt alanları grupla | — |
| &emsp;`responsive.viewport` | `group` | Grup — Alt alanları grupla | — |
| &emsp;&emsp;`responsive.viewport.width` | `readout`<br>`number` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `1280` |
| &emsp;&emsp;`responsive.viewport.height` | `readout`<br>`number` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `800` |
| &emsp;&emsp;`responsive.viewport.safe-area` | `readout`<br>`{ top: number, right: number, bottom: number, left: number }` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `{ top: 0, right: 0, bottom: 0, left: 0 }` |
| &emsp;`responsive.container` | `group` | Grup — Alt alanları grupla | — |
| &emsp;&emsp;`responsive.container.width` | `readout`<br>`number` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `0` |
| &emsp;&emsp;`responsive.container.height` | `readout`<br>`number` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `0` |
| &emsp;`responsive.orientation` | `readout`<br>`portrait \| landscape` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `landscape` |
| &emsp;`responsive.density` | `readout`<br>`number` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `1` |
| &emsp;`responsive.pointer` | `readout`<br>`coarse \| fine \| no-pointer` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `fine` |
| &emsp;`responsive.input` | `group` | Grup — Alt alanları grupla | — |
| &emsp;&emsp;`responsive.input.touch` | `readout`<br>`boolean` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `false` |
| &emsp;&emsp;`responsive.input.hover` | `readout`<br>`boolean` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `true` |
| &emsp;&emsp;`responsive.input.keyboard` | `readout`<br>`boolean` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `true` |
| &emsp;&emsp;`responsive.input.modality` | `readout`<br>`pointer \| touch \| keyboard` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `pointer` |
| &emsp;`responsive.platform` | `group` | Grup — Alt alanları grupla | — |
| &emsp;&emsp;`responsive.platform.os` | `readout`<br>`macos \| windows \| linux \| ios \| android \| other` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `linux` |
| &emsp;&emsp;`responsive.platform.shell` | `readout`<br>`web \| native` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `web` |
| &emsp;`responsive.preference` | `group` | Grup — Alt alanları grupla | — |
| &emsp;&emsp;`responsive.preference.color-scheme` | `readout`<br>`light \| dark` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `light` |
| &emsp;&emsp;`responsive.preference.locale` | `readout`<br>`symbol` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `en` |
| &emsp;&emsp;`responsive.preference.direction` | `readout`<br>`ltr \| rtl` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `ltr` |
| &emsp;&emsp;`responsive.preference.time-zone` | `readout`<br>`text` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `"UTC"` |
| &emsp;&emsp;`responsive.preference.reduced-motion` | `readout`<br>`boolean` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `false` |
| &emsp;&emsp;`responsive.preference.reduced-transparency` | `readout`<br>`boolean` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `false` |
| &emsp;&emsp;`responsive.preference.contrast` | `readout`<br>`standard \| more` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `standard` |
| &emsp;&emsp;`responsive.preference.text-scale` | `readout`<br>`number` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `1` |
| &emsp;`responsive.conditional` | `construct` | Dil/yapı — Değer içinde koşul; sonuç atanmayabilir | — |

<a id="domain-accessibility"></a>

## 20 · accessibility — Erişilebilirlik

Kaynak: [Şema 05](language/schema/05-motion-responsive-system-structure.md). Bu dalın bütün kayıtları için [ilişki incelemesi](property-relationships.md#rel-accessibility).

| Path · parent → child | Şema sınıfı · tip | Giriş kategorisi ve önerilen kontrol | Seçenek / kısıt |
|---|---|---|---|
| `accessibility` | `group` | Grup — Alt alanları grupla | — |
| &emsp;`accessibility.role` | `leaf`<br>`Role?` | Tek seçim — Bir seçenek seç | Mevcut schema default’u: `none`<br>Seçenek: `enum of Role` |
| &emsp;`accessibility.label` | `leaf`<br>`text?` | Metin — Metin girişi | Mevcut schema default’u: `none` |
| &emsp;`accessibility.description` | `leaf`<br>`text?` | Metin — Metin girişi | Mevcut schema default’u: `none` |
| &emsp;`accessibility.value` | `group` | Grup — Alt alanları grupla | — |
| &emsp;&emsp;`accessibility.value.now` | `leaf`<br>`number?` | Sayı — Sayısal giriş | Mevcut schema default’u: `none`<br>Seçenek: `steps 0, 1, 10, 100; token number` |
| &emsp;&emsp;`accessibility.value.min` | `leaf`<br>`number?` | Sayı — Sayısal giriş | Mevcut schema default’u: `none`<br>Seçenek: `steps 0, 1, 10, 100; token number` |
| &emsp;&emsp;`accessibility.value.max` | `leaf`<br>`number?` | Sayı — Sayısal giriş | Mevcut schema default’u: `none`<br>Seçenek: `steps 0, 1, 10, 100; token number` |
| &emsp;&emsp;`accessibility.value.text` | `leaf`<br>`text?` | Metin — Metin girişi | Mevcut schema default’u: `none` |
| &emsp;`accessibility.state` | `group` | Grup — Alt alanları grupla | — |
| &emsp;&emsp;`accessibility.state.selected` | `leaf`<br>`boolean?` | Boolean — Aç/kapat; ayrıca atamayı kaldır | Mevcut schema default’u: `none` |
| &emsp;&emsp;`accessibility.state.checked` | `leaf`<br>`(boolean \| mixed)?` | Birleşik — true / false / mixed; ayrıca atamayı kaldır | Mevcut schema default’u: `none`<br>Seçenek: `bool; enum mixed` |
| &emsp;&emsp;`accessibility.state.pressed` | `leaf`<br>`(boolean \| mixed)?` | Birleşik — true / false / mixed; ayrıca atamayı kaldır | Mevcut schema default’u: `none`<br>Seçenek: `bool; enum mixed` |
| &emsp;&emsp;`accessibility.state.expanded` | `leaf`<br>`boolean?` | Boolean — Aç/kapat; ayrıca atamayı kaldır | Mevcut schema default’u: `none` |
| &emsp;&emsp;`accessibility.state.disabled` | `leaf`<br>`boolean?` | Boolean — Aç/kapat; ayrıca atamayı kaldır | Mevcut schema default’u: `none` |
| &emsp;&emsp;`accessibility.state.busy` | `leaf`<br>`boolean` | Boolean — Aç/kapat | Mevcut schema default’u: `false` |
| &emsp;&emsp;`accessibility.state.readonly` | `leaf`<br>`boolean?` | Boolean — Aç/kapat; ayrıca atamayı kaldır | Mevcut schema default’u: `none` |
| &emsp;&emsp;`accessibility.state.required` | `leaf`<br>`boolean?` | Boolean — Aç/kapat; ayrıca atamayı kaldır | Mevcut schema default’u: `none` |
| &emsp;&emsp;`accessibility.state.invalid` | `leaf`<br>`boolean?` | Boolean — Aç/kapat; ayrıca atamayı kaldır | Mevcut schema default’u: `none` |
| &emsp;&emsp;`accessibility.state.current` | `leaf`<br>`boolean` | Boolean — Aç/kapat | Mevcut schema default’u: `false` |
| &emsp;&emsp;`accessibility.state.has-popup` | `leaf`<br>`HasPopup?` | Tek seçim — Bir seçenek seç | Mevcut schema default’u: `none`<br>Seçenek: `enum menu, listbox, tree, grid, dialog` |
| &emsp;`accessibility.live-region` | `group`<br>`off \| polite \| assertive` | Grup kısayolu — Bir seçenek seç | Kapsar: `accessibility.live-region.politeness`<br>Seçenek: `enum off, polite, assertive` |
| &emsp;&emsp;`accessibility.live-region.politeness` | `leaf`<br>`(off \| polite \| assertive)?` | Tek seçim — Bir seçenek seç | Mevcut schema default’u: `none`<br>Seçenek: `enum off, polite, assertive` |
| &emsp;&emsp;`accessibility.live-region.atomic` | `leaf`<br>`boolean` | Boolean — Aç/kapat | Mevcut schema default’u: `false` |
| &emsp;`accessibility.focus` | `readout`<br>`boolean` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `false` |
| &emsp;`accessibility.actions` | `group` | Grup — Alt alanları grupla | — |
| &emsp;&emsp;`accessibility.actions.custom` | `leaf`<br>`list<{ name: text, label: text }>` | Liste — Ad ve etiket içeren eylem kartları | Mevcut schema default’u: `[]`<br>Seçenek: `list of record name: text; label: text` |
| &emsp;&emsp;`accessibility.actions.activate` | `handler`<br>`action \| list<action>` | Olay/eylem — Olay → sıralı eylemler | — |
| &emsp;&emsp;`accessibility.actions.focus` | `handler`<br>`action \| list<action>` | Olay/eylem — Olay → sıralı eylemler | — |
| &emsp;&emsp;`accessibility.actions.increment` | `handler`<br>`action \| list<action>` | Olay/eylem — Olay → sıralı eylemler | — |
| &emsp;&emsp;`accessibility.actions.decrement` | `handler`<br>`action \| list<action>` | Olay/eylem — Olay → sıralı eylemler | — |
| &emsp;&emsp;`accessibility.actions.dismiss` | `handler`<br>`action \| list<action>` | Olay/eylem — Olay → sıralı eylemler | — |
| &emsp;&emsp;`accessibility.actions.scroll-forward` | `handler`<br>`action \| list<action>` | Olay/eylem — Olay → sıralı eylemler | — |
| &emsp;&emsp;`accessibility.actions.scroll-backward` | `handler`<br>`action \| list<action>` | Olay/eylem — Olay → sıralı eylemler | — |
| &emsp;&emsp;`accessibility.actions.scroll-into-view` | `handler`<br>`action \| list<action>` | Olay/eylem — Olay → sıralı eylemler | — |
| &emsp;&emsp;`accessibility.actions.invoke` | `handler`<br>`action \| list<action>` | Olay/eylem — Olay → sıralı eylemler | — |
| &emsp;`accessibility.reading-order` | `leaf`<br>`number` | Sayı — Sayısal giriş | Mevcut schema default’u: `0`<br>Seçenek: `steps -1, 0, 1, 2, 3; token number` |
| &emsp;`accessibility.semantics` | `group` | Grup — Alt alanları grupla | — |
| &emsp;&emsp;`accessibility.semantics.hidden` | `leaf`<br>`boolean` | Boolean — Aç/kapat | Mevcut schema default’u: `false` |
| &emsp;&emsp;`accessibility.semantics.merge` | `leaf`<br>`boolean` | Boolean — Aç/kapat | Mevcut schema default’u: `false` |
| &emsp;&emsp;`accessibility.semantics.modal` | `leaf`<br>`boolean` | Boolean — Aç/kapat | Mevcut schema default’u: `false` |
| &emsp;&emsp;`accessibility.semantics.level` | `leaf`<br>`number?` | Sayı — Sayısal giriş; yalnız tam sayı | Mevcut schema default’u: `none`<br>Aralık `integer ≥ 1`<br>Seçenek: `steps 1, 2, 3, 4, 5, 6; token number` |
| &emsp;&emsp;`accessibility.semantics.position` | `leaf`<br>`number?` | Sayı — Sayısal giriş; yalnız tam sayı | Mevcut schema default’u: `none`<br>Aralık `integer ≥ 1`<br>Seçenek: `steps 1, 2, 3, 5, 10; token number` |
| &emsp;&emsp;`accessibility.semantics.set-size` | `leaf`<br>`number?` | Sayı — Sayısal giriş; yalnız tam sayı | Mevcut schema default’u: `none`<br>Aralık `integer ≥ 0`<br>Seçenek: `steps 1, 2, 3, 5, 10; token number` |
| &emsp;&emsp;`accessibility.semantics.orientation` | `leaf`<br>`(horizontal \| vertical)?` | Tek seçim — Bir seçenek seç | Mevcut schema default’u: `none`<br>Seçenek: `enum horizontal, vertical` |
| &emsp;&emsp;`accessibility.semantics.shortcut` | `leaf`<br>`text?` | Klavye kısayolu — Modifier seçimi + tuş | Mevcut schema default’u: `none`<br>Seçenek: `chord` |
| &emsp;&emsp;`accessibility.semantics.language` | `leaf`<br>`symbol?` | Referans — Dil/locale seçici | Mevcut schema default’u: `none`<br>Seçenek: `locales` |
| &emsp;`accessibility.relations` | `group` | Grup — Alt alanları grupla | — |
| &emsp;&emsp;`accessibility.relations.controls` | `leaf`<br>`thing?` | Referans — Kapsamdaki Thing seçici | Mevcut schema default’u: `none`<br>Seçenek: `things` |
| &emsp;&emsp;`accessibility.relations.labelled-by` | `leaf`<br>`thing?` | Referans — Kapsamdaki Thing seçici | Mevcut schema default’u: `none`<br>Seçenek: `things` |
| &emsp;&emsp;`accessibility.relations.described-by` | `leaf`<br>`thing?` | Referans — Kapsamdaki Thing seçici | Mevcut schema default’u: `none`<br>Seçenek: `things` |
| &emsp;&emsp;`accessibility.relations.owns` | `leaf`<br>`list<thing>` | Liste — Sıralı Thing referansları | Mevcut schema default’u: `[]`<br>Seçenek: `list of things` |
| &emsp;&emsp;`accessibility.relations.popup` | `construct` | Dil/yapı — has-popup türü + controls hedefi | — |

<a id="domain-system"></a>

## 21 · system — Sistem

Kaynak: [Şema 05](language/schema/05-motion-responsive-system-structure.md). Bu dalın bütün kayıtları için [ilişki incelemesi](property-relationships.md#rel-system).

| Path · parent → child | Şema sınıfı · tip | Giriş kategorisi ve önerilen kontrol | Seçenek / kısıt |
|---|---|---|---|
| `system` | `group` | Grup — Alt alanları grupla | — |
| &emsp;`system.clipboard` | `group` | Grup — Alt alanları grupla | — |
| &emsp;&emsp;`system.clipboard.formats` | `readout`<br>`list<plain-text \| files \| payload>?` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `none` |
| &emsp;&emsp;`system.clipboard.read` | `request`<br>`() → { text: text?, files: list<file> }` | Sistem isteği — invoke hedefi; tipli parametreler | Seçenek: `params —`<br>Kullanıcı gesture zinciri gerekir |
| &emsp;`system.file` | `group` | Grup — Alt alanları grupla | — |
| &emsp;&emsp;`system.file.open` | `request`<br>`(multiple: boolean = false, accept: list<text> = []) → list<file>` | Sistem isteği — invoke hedefi; tipli parametreler | Seçenek: `params multiple: bool; accept: list of text`<br>Kullanıcı gesture zinciri gerekir |
| &emsp;&emsp;`system.file.save` | `request`<br>`(name: text, content: text?, url: text?) → none` | Sistem isteği — invoke hedefi; tipli parametreler | Seçenek: `params name: text; content: text; url: text`<br>Kullanıcı gesture zinciri gerekir |
| &emsp;`system.camera` | `group` | Grup — Alt alanları grupla | — |
| &emsp;&emsp;`system.camera.capture` | `request`<br>`(kind: photo \| video = photo) → file` | Sistem isteği — invoke hedefi; tipli parametreler | Seçenek: `params kind: enum photo, video`<br>Kullanıcı gesture zinciri gerekir<br>İzin: `camera` |
| &emsp;`system.microphone` | `group` | Grup — Alt alanları grupla | — |
| &emsp;&emsp;`system.microphone.record` | `request`<br>`(max: duration = 300s) → file` | Sistem isteği — invoke hedefi; tipli parametreler | Seçenek: `params max: token duration`<br>Kullanıcı gesture zinciri gerekir<br>İzin: `microphone` |
| &emsp;&emsp;`system.microphone.stop` | `request`<br>`(recording: handle<file>) → none` | Sistem isteği — invoke hedefi; tipli parametreler | Seçenek: `params recording: the handle<file> values in scope` |
| &emsp;`system.notifications` | `group` | Grup — Alt alanları grupla | — |
| &emsp;&emsp;`system.notifications.show` | `request`<br>`(title: text, body: text?, at: time?) → none` | Sistem isteği — invoke hedefi; tipli parametreler | Seçenek: `params title: text; body: text`<br>İzin: `notifications` |
| &emsp;`system.haptics` | `group` | Grup — Alt alanları grupla | — |
| &emsp;&emsp;`system.haptics.play` | `request`<br>`(pattern: selection \| light \| medium \| heavy \| success \| warning \| error = light) → none` | Sistem isteği — invoke hedefi; tipli parametreler | Seçenek: `params pattern: enum selection, light, medium, heavy, success, warning, error` |
| &emsp;`system.share` | `group` | Grup — Alt alanları grupla | — |
| &emsp;&emsp;`system.share.open` | `request`<br>`(text: text?, url: text?, files: list<file> = [], title: text?) → none` | Sistem isteği — invoke hedefi; tipli parametreler | Seçenek: `params text: text; url: text; title: text`<br>Kullanıcı gesture zinciri gerekir |
| &emsp;`system.drag-and-drop` | `construct` | Dil/yapı — draggable / droppable / payload alanları | — |
| &emsp;`system.window` | `group` | Grup — Alt alanları grupla | — |
| &emsp;&emsp;`system.window.title` | `leaf`<br>`text?` | Metin — Metin girişi | Mevcut schema default’u: `none`<br>Yalnız Screen kökü. |
| &emsp;&emsp;`system.window.focused` | `readout`<br>`boolean` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `true` |
| &emsp;&emsp;`system.window.fullscreen` | `readout`<br>`boolean` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `false` |
| &emsp;&emsp;`system.window.set-fullscreen` | `request`<br>`(value: boolean) → none` | Sistem isteği — invoke hedefi; tipli parametreler | Seçenek: `params value: bool`<br>Kullanıcı gesture zinciri gerekir |
| &emsp;`system.permissions` | `group` | Grup — Alt alanları grupla | — |
| &emsp;&emsp;`system.permissions.camera` | `readout`<br>`Permission` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `prompt` |
| &emsp;&emsp;`system.permissions.microphone` | `readout`<br>`Permission` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `prompt` |
| &emsp;&emsp;`system.permissions.notifications` | `readout`<br>`Permission` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `prompt` |
| &emsp;&emsp;`system.permissions.request` | `request`<br>`(kind: camera \| microphone \| notifications) → Permission` | Sistem isteği — invoke hedefi; tipli parametreler | Seçenek: `params kind: enum camera, microphone, notifications`<br>Kullanıcı gesture zinciri gerekir |

<a id="domain-lifecycle"></a>

## 22 · lifecycle — Yaşam döngüsü

Kaynak: [Şema 05](language/schema/05-motion-responsive-system-structure.md). Bu dalın bütün kayıtları için [ilişki incelemesi](property-relationships.md#rel-lifecycle).

| Path · parent → child | Şema sınıfı · tip | Giriş kategorisi ve önerilen kontrol | Seçenek / kısıt |
|---|---|---|---|
| `lifecycle` | `group` | Grup — Alt alanları grupla | — |
| &emsp;`lifecycle.create` | `handler`<br>`action \| list<action>` | Olay/eylem — Olay → sıralı eylemler | — |
| &emsp;`lifecycle.mount` | `handler`<br>`action \| list<action>` | Olay/eylem — Olay → sıralı eylemler | — |
| &emsp;`lifecycle.appear` | `handler`<br>`action \| list<action>` | Olay/eylem — Olay → sıralı eylemler | — |
| &emsp;`lifecycle.disappear` | `handler`<br>`action \| list<action>` | Olay/eylem — Olay → sıralı eylemler | — |
| &emsp;`lifecycle.update` | `handler`<br>`action \| list<action>` | Olay/eylem — Olay → sıralı eylemler | — |
| &emsp;`lifecycle.suspend` | `handler`<br>`action \| list<action>` | Olay/eylem — Olay anahtarı/filtreleri + sıralı eylemler | Seçenek: `key end; actions` |
| &emsp;`lifecycle.destroy` | `handler`<br>`action \| list<action>` | Olay/eylem — Olay → sıralı eylemler | — |

<a id="domain-structure"></a>

## 23 · structure — Yapı

Kaynak: [Şema 05](language/schema/05-motion-responsive-system-structure.md). Bu dalın bütün kayıtları için [ilişki incelemesi](property-relationships.md#rel-structure).

| Path · parent → child | Şema sınıfı · tip | Giriş kategorisi ve önerilen kontrol | Seçenek / kısıt |
|---|---|---|---|
| `structure` | `group` | Grup — Alt alanları grupla | — |
| &emsp;`structure.children` | `construct`<br>`list<thing>` | Dil/yapı — Layers ağacı: çocuk ekle / taşı / sil; liste ataması değildir | — |
| &emsp;`structure.slot` | `group`<br>`symbol?` | Grup kısayolu — Placeholder adı; default veya yeni/geçerli ad | `static`<br>Kapsar: `structure.slot.placeholder`<br>Seçenek: `enum default; symbols structure.slot.placeholder` |
| &emsp;&emsp;`structure.slot.placeholder` | `leaf`<br>`symbol?` | Ad/etiket — Placeholder adı; default veya yeni/geçerli ad | Mevcut schema default’u: `none`<br>`static`<br>Seçenek: `enum default; symbols structure.slot.placeholder`<br>Yalnız template alt ağacı; slot adı tekil; diğer yapısal kısıtlar şemada. |
| &emsp;&emsp;`structure.slot.fill` | `leaf`<br>`symbol?` | Referans — Instance’ın slot seçicisi | Mevcut schema default’u: `none`<br>`static`<br>Seçenek: `slots`<br>Instance’ın doğrudan çocuğunda; default slot işaretsiz doldurulur. |
| &emsp;`structure.screen` | `leaf`<br>`boolean` | Boolean — Aç/kapat | Mevcut schema default’u: `false`<br>`static`<br>Yalnız page kökü. Screen rolü; entry/ölçü oluşturmaz. |
| &emsp;`structure.template` | `leaf`<br>`boolean` | Boolean — Aç/kapat | Mevcut schema default’u: `false`<br>`static`<br>Template kökünde true zorunlu; page/child üzerinde kullanılamaz. Serbest aç/kapat değil. |
| &emsp;`structure.parameters` | `declaration`<br>`declarations` | Bildirim — Ad / tip / değer formu; bildirim türüne göre alanlar | Seçenek: `entries`<br>Yalnız Screen/Template kökü; instance üzerinde argüman düzenlenir. |
| &emsp;`structure.example` | `leaf`<br>`map<any> \| list<desen::Example>` | Örnek formu — Örnekler: ad, ortam, argüman, state, readout önizlemesi | Mevcut schema default’u: `{}`<br>`static`<br>Yalnız Screen/Template kökü; sabit değerler/token/sabit saf çağrılar. Viewport örneğe aittir. |
| &emsp;`structure.instance` | `leaf`<br>`symbol?` | Referans — Template seçici | Mevcut schema default’u: `none`<br>`static`<br>Seçenek: `templates`<br>Template referansı; gerekli argümanlar seçilen tanımın tiplerinden gelir. |
| &emsp;`structure.each` | `construct`<br>`repeat` | Tekrar — Kaynak + öğe/indeks adları + key kurucu | Seçenek: `repeat` |
| &emsp;`structure.spread` | `leaf`<br>`map<any>` | Form — İzin verilen property path’i → tipli değer | Mevcut schema default’u: `{}`<br>Seçenek: `map key: paths spread` |
| &emsp;`structure.recursion` | `construct` | Dil/yapı — Koşullu veya tekrarlı template instance yapısı | — |
| &emsp;`structure.package` | `group`<br>`(Package \| text)?` | Grup kısayolu — Package değeri veya metin kaynağı | Kapsar: `structure.package.source`<br>Etkinleştiren: `structure.package.source` |
| &emsp;&emsp;`structure.package.source` | `leaf`<br>`(Package \| text)?` | Birleşik — Package değeri veya metin kaynağı | Mevcut schema default’u: `none`<br>Metin kaynağı literal olmalı; gömülü package başka içerik/children ile çakışır. |
| &emsp;&emsp;`structure.package.entry` | `leaf`<br>`text?` | Metin — Metin girişi | Mevcut schema default’u: `none` |
| &emsp;&emsp;`structure.package.parameters` | `leaf`<br>`map<any>` | Form — Entry parametreleri; her değer kendi tipinde | Mevcut schema default’u: `{}`<br>Seçenek: `record: the entry's parameters, each from its type's options` |
| &emsp;&emsp;`structure.package.environment` | `leaf`<br>`Environment` | Form — Environment alanları; her alan kendi tipinde | Mevcut schema default’u: `{}`<br>Seçenek: `record: the Environment fields, each from its type's options` |
| &emsp;&emsp;`structure.package.modes` | `leaf`<br>`map<symbol>` | Form — Gömülü kaynağın ekseni → mode seçimi | Mevcut schema default’u: `{}`<br>Seçenek: `modes (the source's axes)` |
| &emsp;&emsp;`structure.package.data` | `leaf`<br>`map<any>` | Form — Contract data üyesi → tipli örnek değer | Mevcut schema default’u: `{}`<br>Seçenek: `map key: refs contract-data` |
| &emsp;&emsp;`structure.package.statuses` | `leaf`<br>`map<symbol>` | Form — Contract üyesi → o üyeye uygun durum seçimi | Mevcut schema default’u: `{}`<br>Seçenek: `map key: refs contract-data (LoadStatus) or refs contract-actions (HandleStatus)` |
| &emsp;&emsp;`structure.package.system` | `leaf`<br>`allow \| deny` | Tek seçim — Bir seçenek seç | Mevcut schema default’u: `deny`<br>Seçenek: `enum allow, deny` |
| &emsp;&emsp;`structure.package.diagnostics` | `readout`<br>`list<Diagnostic>` | Salt okunur — Gösterge ve ifade kaynağı; atama yok | Mevcut schema default’u: `[]` |
| &emsp;&emsp;`structure.package.invoked` | `handler`<br>`action \| list<action>` | Olay/eylem — Olay → sıralı eylemler | — |
| &emsp;&emsp;`structure.package.requested` | `handler`<br>`action \| list<action>` | Olay/eylem — Olay → sıralı eylemler | — |

## Kapsam ve bakım

Envanter mevcut `tools/gen_schema.py` okuyucusuyla normatif tablolardan çıkarıldı; generator’ın ürün kodu yazan adımı çalıştırılmadı. Her canonical path tabloda bir kez bulunur. Named record alanları, template parametreleri, handler key parçaları ve fonksiyon operand’ları ayrı ontology path’leri değildir; [rehber](property-controls.md) bunların alt formlarını açıklar.

Schema değiştiğinde path, sınıf, type, options, range, static/bind, covers/composite ve activator bilgileriyle birlikte bu katalog da gözden geçirilir. İnsan arayüzünün seçenek modeli bu Markdown’dan kopyalanmaz; engine’in aynı typed seçenek sorgusundan gelir.

# MVP 1: insan koşusu ve görsel kontrol

> Kurucu, 29 Eylül’deki ilk koşunun ardından 30 Eylül’de eklenen 16 açık tasarım adımını da onayladı. Kısa koşunun 74 adımı ve 18 görsel kontrol kabul edildi.

Son güncelleme: 2026-09-30

Kurucunun MVP 1'i elle denemesi için iki liste: kısa koşu ve görsel kontrol ([mvp.md](mvp.md), Başarı ölçütü).

## Başlarken

1. `sh scripts/playground.sh` çalıştır ve http://127.0.0.1:8000/ adresini aç.
2. Kayıt yoktur: sayfayı yenilemek editor'ün kendi package'ını yeniden açar. Koşunun sonuna kadar yenileme.

## Kısa koşu

Yeni bir projeden `tool-button` template'ini örnekleriyle ve `playground` screen'inin toolbar'ını düğmeleriyle kurar. Her adım bir tıklama ya da bir satıra yazıp Enter'dır. "Yaz" kutudaki metni tümüyle değiştirmek demektir; değerleri olduğu gibi yapıştır. Bir satır bir hata ya da ret gösterirse orada dur.

Sonunda:
- `templates/tool-button.dsn` tanımı editor'ün kendi `tool-button` template'iyle aynı görünür: `inactive`, mavi ve beyaz yazılı `active` ve soluk `disabled`.
- `pages/playground.dsn`'in canvas'ında toolbar Add, Select ve Delete düğmeleriyle görünür. Select mavi değildir ve Delete soluk değildir, çünkü bunları söyleyen satırlar editor'ün kendi state'ini okur (listenin sonunda). Toolbar'ın yeri de farklı olabilir: kısa koşu `stage`'in satırlarını yazmaz.

<!-- short-run: generated, do not edit -->

1. [X] Project: `Package` kutusuna `desen/playground` yaz, New project'e bas.
2. [X] Pages, Page name: `playground` yaz, Enter.
3. [X] Layers: + Thing'e bas.
4. [X] Properties, Name: `playground` yaz, Enter.
5. [X] Toolbar: Add'e bas. Layers: `playground` satırına bas.
6. [X] Properties, Name: `stage` yaz, Enter.
7. [X] Toolbar: Add'e bas. Layers: `playground/stage` satırına bas.
8. [X] Properties, Name: `toolbar` yaz, Enter.
9. [X] Toolbar: Add'e bas. Layers: `playground/stage/toolbar` satırına bas.
10. [X] Properties, Name: `add` yaz, Enter.
11. [X] Toolbar: Add'e bas. Layers: `playground/stage/toolbar` satırına bas.
12. [X] Properties, Name: `select` yaz, Enter.
13. [X] Toolbar: Add'e bas. Layers: `playground/stage/toolbar` satırına bas.
14. [X] Properties, Name: `delete` yaz, Enter.
15. [X] Layers: `playground` satırına bas.
16. [X] Properties, `structure.screen`: `true` yaz, Enter.
17. [X] Layers: `playground/stage/toolbar` satırına bas.
18. [X] Properties, `geometry.position`: `relative` yaz, Enter.
19. [X] Properties, `geometry.position.y`: `-16` yaz, Enter.
20. [X] Properties, `geometry.position.alignment`: `bottom` yaz, Enter.
21. [X] Properties, `geometry.size`: `fit` yaz, Enter.
22. [X] Properties, `layout.flow`: `horizontal` yaz, Enter.
23. [X] Properties, `layout.distribution.gap`: `4` yaz, Enter.
24. [X] Properties, `layout.distribution.padding`: `4` yaz, Enter.
25. [X] Properties, `layout.distribution.alignment`: `stretch` yaz, Enter.
26. [X] Properties, `layout.distribution.justification`: `start` yaz, Enter.
27. [X] Properties, `layout.distribution.distribution`: `packed` yaz, Enter.
28. [X] Properties, `layout.child.shrink`: `1` yaz, Enter.
29. [X] Properties, `appearance.fill.color`: `#FFFFFF` yaz, Enter.
30. [X] Properties, `appearance.border.width`: `1` yaz, Enter.
31. [X] Properties, `appearance.border.color`: `#D9D9D9` yaz, Enter.
32. [X] Properties, `appearance.border.style`: `solid` yaz, Enter.
33. [X] Properties, `appearance.border.alignment`: `inside` yaz, Enter.
34. [X] Properties, `appearance.border.radius`: `8` yaz, Enter.
35. [X] Properties, `accessibility.role`: `toolbar` yaz, Enter.
36. [X] Templates: + Template'e bas.
37. [X] Layers: `template-1` satırına bas.
38. [X] Properties, Name: `tool-button` yaz, Enter.
39. [X] Properties, `events.custom`: `[press]` yaz, Enter.
40. [X] Properties, `structure.parameters`: `{ $active: boolean = false, $enabled: boolean = true, $label: text }` yaz, Enter.
41. [X] Properties, `existence.enabled`: `$enabled` yaz, Enter.
42. [X] Properties, `appearance.fill.color`: `$active ? #0D99FF : none` yaz, Enter.
43. [X] Properties, `content.text.value`: `$label` yaz, Enter.
44. [X] Properties, `content.text.fill`: `match { $active: #FFFFFF, $enabled: #1E1E1E, _: #B3B3B3 }` yaz, Enter.
45. [X] Properties, `interaction.pointer.click`: `emit press` yaz, Enter.
46. [X] Properties, `accessibility.state.pressed`: `$active` yaz, Enter.
47. [X] Properties, `geometry.position`: `relative` yaz, Enter.
48. [X] Properties, `geometry.size.width`: `fit` yaz, Enter.
49. [X] Properties, `geometry.size.height`: `32` yaz, Enter.
50. [X] Properties, `layout.distribution.padding.horizontal`: `12` yaz, Enter.
51. [X] Properties, `layout.child.shrink`: `1` yaz, Enter.
52. [X] Properties, `appearance.border.radius`: `6` yaz, Enter.
53. [X] Properties, `content.text.font`: `sans` yaz, Enter.
54. [X] Properties, `content.text.weight`: `400` yaz, Enter.
55. [X] Properties, `content.text.size`: `13` yaz, Enter.
56. [X] Properties, `content.text.alignment`: `start` yaz, Enter.
57. [X] Properties, `content.text.vertical-alignment`: `center` yaz, Enter.
58. [X] Properties, `content.text.wrapping`: `words` yaz, Enter.
59. [X] Properties, `content.text.overflow`: `visible` yaz, Enter.
60. [X] Properties, `interaction.focus.focusable`: `true` yaz, Enter.
61. [X] Properties, `interaction.cursor`: `pointer` yaz, Enter.
62. [X] Properties, `accessibility.role`: `button` yaz, Enter.
63. [X] Properties, `structure.example`: `[{ name: inactive, arguments: { label: "Add" } }, { name: active, arguments: { active: true, label: "Select" } }, { name: disabled, arguments: { enabled: false, label: "Delete" } }]` yaz, Enter.
64. [X] Pages: `pages/playground.dsn` satırına bas.
65. [X] Layers: `playground/stage/toolbar/add` satırına bas.
66. [X] Properties, `structure.instance`: `tool-button` yaz, Enter.
67. [X] Layers: `playground/stage/toolbar/select` satırına bas.
68. [X] Properties, `structure.instance`: `tool-button` yaz, Enter.
69. [X] Properties, `label`: `"Select"` yaz, Enter.
70. [X] Layers: `playground/stage/toolbar/delete` satırına bas.
71. [X] Properties, `structure.instance`: `tool-button` yaz, Enter.
72. [X] Properties, `label`: `"Delete"` yaz, Enter.
73. [X] Pages: `pages/playground.dsn` satırına bas.
74. [X] Project, Entry: `playground` yaz, Enter.

Kısa koşunun yazmadığı satırlar (editor'ün kendi state'ini okurlar; tam kurulumda vardır):
- `playground/stage/toolbar/add@active: $tool == add`
- `playground/stage/toolbar/add@events.on.press: set $tool = add`
- `playground/stage/toolbar/select@active: $tool == select`
- `playground/stage/toolbar/select@events.on.press: set $tool = select`
- `playground/stage/toolbar/delete@enabled: $picked != none`
- `playground/stage/toolbar/delete@events.on.press: [let $deleted = run-command($document, { op: delete, target: $source }, $source, $open.file), if $deleted.refusal == none then [set $document = $deleted.document, set $page = $deleted.page, set $selection = none]]`

<!-- /short-run -->

## Görsel kontrol

Açılışta, page’i ve bağımsız template’leri açarak bak. Aynı kareler kendini kuran editörden `target/engine-tests/rebuild-*.png` olarak yazılır: açılış, page ve her template, bir seçim çerçevesi ve içine girilmiş bir instance.

- [X] `playground` açıkken tarayıcıyı küçültüp büyüt ve bir Thing seçerek Properties panelini aç. Çalışan editör yerleşsin; canvas’taki `empty` ve `in-use` örneklerinin ekran ölçüsü değişmesin. Ölçü her örneğin `structure.example.environment.viewport` değeridir (bu tasarımda 1200×800).
- [X] Açılışta canvas `playground`'un iki örneğini soldan sağa çizer: `empty` ve `in-use`. Her root’un üstünde thing’in adı ve örnek adı görünür. İkincisini görmek için canvas'ı sağa kaydır.
- [X] `empty`'de çizilen editor'ün Pages, Templates ve Layers listeleri ile canvas'ı boştur. `in-use` küçük bir örnek projeyi gösterir: Pages'te `home`, Templates'te `card`, Layers ve canvas'ta `home`. Hiçbir şey seçili değildir ve Properties çizilmez.
- [X] Pages yalnızca `pages/playground.dsn`’i listeler. Templates sekiz bağımsız tanımı `templates/` dosyalarıyla listeler; `selection-mark` ve `example-name` dahil.
- [X] `tool-button`: `inactive`, `active` ve `disabled`; `active` mavi, yazısı beyaz; `disabled`'ın "Delete"i soluk.
- [X] Toolbar'daki Delete hiçbir şey seçili değilken soluktur ve basılmaz; bir thing seçilince koyulaşır.
- [X] `properties-panel`: tek örnek, `selected`: başlık, `featured` adıyla Name satırı, `title` argument satırı, birkaç satır, bir key satırı ve kırmızı kenarlı `structure.template` satırının altında reddin nedeni.
- [X] `property-row`: `written`, `empty`, `read-only`, `invalid` (kırmızı kenar ve `check-value`'nun mesajı), `refused` (kırmızı kenar ve reddin nedeni), `name` ve `key`; sonuncuları görmek için sağa kaydır.
- [X] `selection-mark`: `frame` (160×96 mavi çerçeve) ve `point` (8×8 kare).
- [X] `layer-row`: `thing`, vurgulu `selected`, içeride `nested`, template adı soluk `instance`, soluk `undrawn`. Satırlar template'in bağımsız çalışma alanında içerikleri kadar geniştir.
- [X] `page-item`: `page`, vurgulu ve kalın `current`, kırmızı "Delete" soran `deleting`.
- [X] Çizilen toolbar'daki Select'e tıklamak instance'ın root'unu seçer: Layers'ta `select tool-button` vurgulanır; Properties'te Name, `active`, `enabled` ve `label` argument satırları ve `structure.instance: tool-button` görünür.
- [X] `in-use`'da çizilen Pages'in `pages/home.dsn` satırına iki kez tıkla: ilki instance'ın root'unu, ikincisi içindeki `name`'i seçer. Çerçeve önce satırı, sonra adı sarar; Properties `templates/page-item.dsn`'in satırlarını gösterir.
- [X] Layers hiçbir örneğin çizmediğini soluk gösterir: `error`, overlay'deki `selection`, `properties-panel`. `page`, `template`, `layer`, `board` ve overlay'deki `name` soluk değildir, çünkü `in-use` onları çizer.
- [X] Layers'ta `overlay/selection`'ı seçmek yanında `selection-mark`'ı gösterir; Properties'te `box` bir argument satırıdır.
- [X] Hiçbir root’un etrafında editor’e ait bir kutu veya çerçeve yoktur. Tek işaretler seçim çerçevesi ve root’un thing/örnek başlıklarıdır. Başlığa tıklamak root’u seçer; 0×0 root’un başlığı başlangıç noktasının altında görünür.
- [X] Pan ve zoom çalışır; zoom-out'la iki örnek birlikte görünür.
- [X] Canvas'ta çizilen hiçbir şey çalışmaz: çizilen düğmelere basmak sadece seçer.

## Deneme sonuçları — 29 Eylül 2026

- Kurucu 58 kısa kurulum adımının ve 18 görsel kontrolün tamamını işaretledi; sırayla uyguladığını ve hata görmediğini bildirdi. İşaretler bu kaydın parçasıdır.
- Canlı ajan, 8000 portundaki web editöründe yeni projeden `playground → stage → toolbar → add/select/delete` ağacını, Screen rolünü ve Entry'yi kurdu. Bağımsız `tool-button` template'ini parametreleri, `press` olayı, görünümü ve üç örneğiyle tanımladı; toolbar'daki üç Thing'i ona bağladı. Kurulum ekran görüntülerine bakarak tıklama, kaydırma, yazma ve yapıştırma ile yapıldı; proje dosyalarına veya uygulamanın iç durumuna doğrudan yazılmadı.
- Template'in `inactive`, `active` ve `disabled` örnekleri beklendiği gibi çizildi. Canvas'ta Select'e tıklamak instance'ı seçti; `active: true` yalnız o instance'ı mavi yaptı. Değer kaldırılınca kısa koşunun görünümüne döndü. Sonuç tarayıcıda açık bırakıldı; yenilemek bu bellekteki çalışmayı siler.
- İlk tarayıcı sekmesinde görüntü ile tıklama koordinatları uyuşmadı. Aynı sunucuda yeni sekme açılıp eskisi kapatıldı; canlı kurulum yeni sekmede baştan yapıldı. Kurulum sırasında ürünün bir hata veya ret mesajıyla karşılaşılmadı. Tam editörün byte byte yeniden kurulması ayrı otomatik testlerin kanıtıdır.

## Ek adımların kabulü — 30 Eylül 2026

Kurucu, eklenen 16 manuel adım için “manuel adım ok” onayını verdi. Bu adımlar önceki kabulden ayrı kaydedildi ve işaretlendi. Güncel kısa koşudaki 74 adımın tamamı kabul edildi.

## Nasıl üretilir

Tamamlanan kutuların `[x]` veya `[X]` olarak işaretlenmesi testi bozmaz; adımların metni ve numaraları yine üretilen listeyle karşılaştırılır.

Kısa koşu elle yazılmaz: testlerin oynattığı tam kurulum betiğinden kesilir (`crates/desen-shell-web/tests/playground_rebuild/short_run.rs`). Kesilen adımlar ekransız editörde ve çalışan playground'un arayüzünde oynatılır; `tool-button.dsn` editor'ünkiyle, yorumlar hariç, byte byte aynı çıkar. Betik değişince test bu listeyi eskimiş bulur ve kırılır; `DESEN_WRITE_HUMAN_RUN=1 cargo test -p desen-shell-web --test playground_rebuild the_human_short_run` listeyi yeniden yazar. Tam kurulumun adımlarını `DESEN_REBUILD_SCRIPT=<dosya>` İngilizce yazar. Kareleri `cargo test --release -p desen-shell-web --test playground_rebuild -- --ignored` yazar.

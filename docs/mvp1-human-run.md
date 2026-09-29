# MVP 1: insan koşusu ve görsel kontrol

Son güncelleme: 2026-09-29

Kurucunun MVP 1'i elle denemesi için iki liste: kısa koşu ve görsel kontrol ([mvp.md](mvp.md), Başarı ölçütü).

## Başlarken

1. `sh scripts/playground.sh` çalıştır ve http://127.0.0.1:8000/ adresini aç.
2. Kayıt yoktur: sayfayı yenilemek editor'ün kendi package'ını yeniden açar. Koşunun sonuna kadar yenileme.

## Kısa koşu

Yeni bir projeden `tool-button` template'ini örnekleriyle ve `playground` screen'inin toolbar'ını düğmeleriyle kurar. Her adım bir tıklama ya da bir satıra yazıp Enter'dır. "Yaz" kutudaki metni tümüyle değiştirmek demektir; değerleri olduğu gibi yapıştır. Bir satır bir hata ya da ret gösterirse orada dur.

Sonunda:
- `pages/tool-button.dsn` page'i editor'ün kendi `tool-button` page'iyle aynı görünür: `inactive`, mavi ve beyaz yazılı `active` ve soluk `disabled`.
- `pages/playground.dsn`'in canvas'ında toolbar Add, Select ve Delete düğmeleriyle görünür. Select mavi değildir ve Delete soluk değildir, çünkü bunları söyleyen satırlar editor'ün kendi state'ini okur (listenin sonunda). Toolbar'ın yeri de farklı olabilir: kısa koşu `stage`'in satırlarını yazmaz.

<!-- short-run: generated, do not edit -->

1. [ ] Project: `Package` kutusuna `desen/playground` yaz, New project'e bas.
2. [ ] Pages: + Page'e bas.
3. [ ] Pages, Page name: `playground` yaz, Enter.
4. [ ] Layers: + Thing'e bas.
5. [ ] Properties, Name: `playground` yaz, Enter.
6. [ ] Toolbar: Add'e bas. Layers: `playground` satırına bas.
7. [ ] Properties, Name: `stage` yaz, Enter.
8. [ ] Toolbar: Add'e bas. Layers: `playground/stage` satırına bas.
9. [ ] Properties, Name: `toolbar` yaz, Enter.
10. [ ] Toolbar: Add'e bas. Layers: `playground/stage/toolbar` satırına bas.
11. [ ] Properties, Name: `add` yaz, Enter.
12. [ ] Toolbar: Add'e bas. Layers: `playground/stage/toolbar` satırına bas.
13. [ ] Properties, Name: `select` yaz, Enter.
14. [ ] Toolbar: Add'e bas. Layers: `playground/stage/toolbar` satırına bas.
15. [ ] Properties, Name: `delete` yaz, Enter.
16. [ ] Layers: `playground` satırına bas.
17. [ ] Properties, `structure.screen`: `true` yaz, Enter.
18. [ ] Layers: `playground/stage/toolbar` satırına bas.
19. [ ] Properties, `geometry.position.y`: `-16` yaz, Enter.
20. [ ] Properties, `geometry.position.alignment`: `bottom` yaz, Enter.
21. [ ] Properties, `layout.flow`: `horizontal` yaz, Enter.
22. [ ] Properties, `layout.distribution.gap`: `4` yaz, Enter.
23. [ ] Properties, `layout.distribution.padding`: `4` yaz, Enter.
24. [ ] Properties, `appearance.fill.color`: `#FFFFFF` yaz, Enter.
25. [ ] Properties, `appearance.border.width`: `1` yaz, Enter.
26. [ ] Properties, `appearance.border.color`: `#D9D9D9` yaz, Enter.
27. [ ] Properties, `appearance.border.radius`: `8` yaz, Enter.
28. [ ] Properties, `accessibility.role`: `toolbar` yaz, Enter.
29. [ ] Pages: + Page'e bas.
30. [ ] Pages, Page name: `tool-button` yaz, Enter.
31. [ ] Layers: + Thing'e bas.
32. [ ] Properties, Name: `tool-button` yaz, Enter.
33. [ ] Properties, `events.custom`: `[press]` yaz, Enter.
34. [ ] Properties, `interaction.pointer.click`: `emit press` yaz, Enter.
35. [ ] Properties, `geometry.size.height`: `32` yaz, Enter.
36. [ ] Properties, `layout.distribution.padding.horizontal`: `12` yaz, Enter.
37. [ ] Properties, `appearance.border.radius`: `6` yaz, Enter.
38. [ ] Properties, `content.text.size`: `13` yaz, Enter.
39. [ ] Properties, `content.text.vertical-alignment`: `center` yaz, Enter.
40. [ ] Properties, `interaction.focus.focusable`: `true` yaz, Enter.
41. [ ] Properties, `interaction.cursor`: `pointer` yaz, Enter.
42. [ ] Properties, `accessibility.role`: `button` yaz, Enter.
43. [ ] Properties, `structure.template`: `true` yaz, Enter.
44. [ ] Properties, `structure.parameters`: `{ $active: boolean = false, $enabled: boolean = true, $label: text }` yaz, Enter.
45. [ ] Properties, `existence.enabled`: `$enabled` yaz, Enter.
46. [ ] Properties, `appearance.fill.color`: `$active ? #0D99FF : none` yaz, Enter.
47. [ ] Properties, `content.text.value`: `$label` yaz, Enter.
48. [ ] Properties, `content.text.fill`: `match { $active: #FFFFFF, $enabled: #1E1E1E, _: #B3B3B3 }` yaz, Enter.
49. [ ] Properties, `accessibility.state.pressed`: `$active` yaz, Enter.
50. [ ] Properties, `structure.example`: `[{ name: inactive, arguments: { label: "Add" } }, { name: active, arguments: { active: true, label: "Select" } }, { name: disabled, arguments: { enabled: false, label: "Delete" } }]` yaz, Enter.
51. [ ] Pages: `pages/playground.dsn` satırına bas.
52. [ ] Layers: `playground/stage/toolbar/add` satırına bas.
53. [ ] Properties, `structure.instance`: `tool-button` yaz, Enter.
54. [ ] Layers: `playground/stage/toolbar/select` satırına bas.
55. [ ] Properties, `structure.instance`: `tool-button` yaz, Enter.
56. [ ] Properties, `label`: `"Select"` yaz, Enter.
57. [ ] Layers: `playground/stage/toolbar/delete` satırına bas.
58. [ ] Properties, `structure.instance`: `tool-button` yaz, Enter.
59. [ ] Properties, `label`: `"Delete"` yaz, Enter.
60. [ ] Pages: `pages/tool-button.dsn` satırına bas.
61. [ ] Layers: `tool-button` satırına bas.
62. [ ] Canvas X'e `40`, Canvas Y'ye `40` yaz; her birinde Enter.
63. [ ] Project, Entry: `playground` yaz, Enter.

Kısa koşunun yazmadığı satırlar (editor'ün kendi state'ini okurlar; tam kurulumda vardır):
- `playground/stage/toolbar/add@active: $tool == add`
- `playground/stage/toolbar/add@events.on.press: set $tool = add`
- `playground/stage/toolbar/select@active: $tool == select`
- `playground/stage/toolbar/select@events.on.press: set $tool = select`
- `playground/stage/toolbar/delete@enabled: $picked != none`
- `playground/stage/toolbar/delete@events.on.press: [let $deleted = run-command($document, { op: delete, target: $source }, $source, $open.file), if $deleted.refusal == none then [set $document = $deleted.document, set $page = $deleted.page, set $selection = none]]`

<!-- /short-run -->

## Görsel kontrol

Açılışta ve page'leri açarak bak. Aynı kareler kendini kuran editörden `target/engine-tests/rebuild-*.png` olarak yazılır: açılış, her page, bir seçim çerçevesi ve içine girilmiş bir instance.

- [ ] Açılışta canvas `playground`'un iki örneğini soldan sağa çizer: `empty` ve `in-use`. Her root’un üstünde thing’in adı ve örnek adı görünür. İkincisini görmek için canvas'ı sağa kaydır.
- [ ] `empty`'de çizilen editor'ün Pages'i, Layers'ı ve canvas'ı boştur. `in-use` küçük bir örnek projeyi gösterir: Pages'te ve Layers'ta onu, canvas'ında `home`'u. Hiçbir şey seçili değildir ve Properties çizilmez.
- [ ] Pages dokuz page'i dosyasıyla listeler; `pages/selection-mark.dsn` ve `pages/example-name.dsn` dahil.
- [ ] `tool-button`: `inactive`, `active` ve `disabled`; `active` mavi, yazısı beyaz; `disabled`'ın "Delete"i soluk.
- [ ] Toolbar'daki Delete hiçbir şey seçili değilken soluktur ve basılmaz; bir thing seçilince koyulaşır.
- [ ] `properties-panel`: tek örnek, `selected`: başlık, `featured` adıyla Name satırı, `title` argument satırı, birkaç satır, bir key satırı ve kırmızı kenarlı `structure.template` satırının altında reddin nedeni.
- [ ] `property-row`: `written`, `empty`, `read-only`, `invalid` (kırmızı kenar ve `check-value`'nun mesajı), `refused` (kırmızı kenar ve reddin nedeni), `name` ve `key`; sonuncuları görmek için sağa kaydır.
- [ ] `selection-mark`: `frame` (160×96 mavi çerçeve) ve `point` (8×8 kare).
- [ ] `layer-row`: `thing`, vurgulu `selected`, içeride `nested`, template adı soluk `instance`, soluk `undrawn`. Satırlar kendi page'lerinde içerikleri kadar geniştir.
- [ ] `page-item`: `page`, vurgulu ve kalın `current`, kırmızı "Delete" soran `deleting`.
- [ ] Çizilen toolbar'daki Select'e tıklamak instance'ın root'unu seçer: Layers'ta `select tool-button` vurgulanır; Properties'te Name, `active`, `enabled` ve `label` argument satırları ve `structure.instance: tool-button` görünür.
- [ ] `in-use`'da çizilen Pages'in `pages/home.dsn` satırına iki kez tıkla: ilki instance'ın root'unu, ikincisi içindeki `name`'i seçer. Çerçeve önce satırı, sonra adı sarar; Properties `pages/page-item.dsn`'in satırlarını gösterir.
- [ ] Layers hiçbir örneğin çizmediğini soluk gösterir: `error`, overlay'deki `selection` ve `name`, `properties-panel`. `page`, `layer` ve `board` soluk değildir, çünkü `in-use` onları çizer.
- [ ] Layers'ta `overlay/selection`'ı seçmek yanında `selection-mark`'ı gösterir; Properties'te `box` bir argument satırıdır.
- [ ] Hiçbir root’un etrafında editor’e ait bir kutu veya çerçeve yoktur. Tek işaretler seçim çerçevesi ve root’un üstündeki thing/örnek adlarıdır.
- [ ] Pan ve zoom çalışır; zoom-out'la iki örnek birlikte görünür.
- [ ] Canvas'ta çizilen hiçbir şey çalışmaz: çizilen düğmelere basmak sadece seçer.

## Nasıl üretilir

Kısa koşu elle yazılmaz: testlerin oynattığı tam kurulum betiğinden kesilir (`crates/desen-shell-web/tests/playground_rebuild/short_run.rs`). Kesilen adımlar ekransız editörde ve çalışan playground'un arayüzünde oynatılır; `tool-button.dsn` editor'ünkiyle, yorumlar hariç, byte byte aynı çıkar. Betik değişince test bu listeyi eskimiş bulur ve kırılır; `DESEN_WRITE_HUMAN_RUN=1 cargo test -p desen-shell-web --test playground_rebuild the_human_short_run` listeyi yeniden yazar. Tam kurulumun adımlarını `DESEN_REBUILD_SCRIPT=<dosya>` İngilizce yazar. Kareleri `cargo test --release -p desen-shell-web --test playground_rebuild -- --ignored` yazar.

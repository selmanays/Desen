# MVP 1: insan koşusu ve görsel kontrol

Son güncelleme: 2026-09-29

Kurucunun MVP 1'i elle denemesi için iki liste: kısa koşu ve görsel kontrol ([mvp.md](mvp.md), Başarı ölçütü).

## Başlarken

1. `sh scripts/playground.sh` çalıştır ve http://127.0.0.1:8000/ adresini aç.
2. Kayıt yoktur: sayfayı yenilemek editor'ün kendi package'ını yeniden açar. Koşunun sonuna kadar yenileme.

## Kısa koşu

Yeni bir projeden `tool-button` template'ini örnekleriyle ve `playground` screen'inin toolbar'ını düğmeleriyle kurar. Her adım bir tıklama ya da bir satıra yazıp Enter'dır. "Yaz" kutudaki metni tümüyle değiştirmek demektir; değerleri olduğu gibi yapıştır. Bir satır bir hata ya da ret gösterirse orada dur.

Sonunda:
- `templates/tool-button.dsn` page'i editor'ün kendi `tool-button` page'iyle aynı görünür: `inactive` ve mavi, beyaz yazılı `active`.
- `screens/playground.dsn`'in canvas'ında toolbar Add, Select ve Delete düğmeleriyle görünür. Select mavi değildir ve Delete soluk değildir, çünkü bunları söyleyen satırlar editor'ün kendi state'ini okur (listenin sonunda). Toolbar'ın yeri de farklı olabilir: kısa koşu `stage`'in satırlarını yazmaz.

<!-- short-run: generated, do not edit -->

1. [ ] Project: `Package` kutusuna `desen/playground` yaz, New project'e bas.
2. [ ] Pages: + Template'e bas.
3. [ ] Layers: ilk satıra, page'in root'una bas.
4. [ ] Properties, Name: `tool-button` yaz, Enter.
5. [ ] Pages: `screens/screen-1.dsn` satırına bas.
6. [ ] Layers: ilk satıra, page'in root'una bas.
7. [ ] Properties, Name: `playground` yaz, Enter.
8. [ ] Pages: `templates/tool-button.dsn` satırına bas.
9. [ ] Layers: `tool-button` satırına bas.
10. [ ] Properties, `events.custom`: `[press]` yaz, Enter.
11. [ ] Properties, `structure.parameters`: `{ $active: boolean = false, $label: text }` yaz, Enter.
12. [ ] Properties, `appearance.fill.color`: `$active ? #0D99FF : none` yaz, Enter.
13. [ ] Properties, `content.text.value`: `$label` yaz, Enter.
14. [ ] Properties, `content.text.fill`: `match { $active: #FFFFFF, self.existence.enabled: #1E1E1E, _: #B3B3B3 }` yaz, Enter.
15. [ ] Properties, `interaction.pointer.click`: `emit press` yaz, Enter.
16. [ ] Properties, `accessibility.state.pressed`: `$active` yaz, Enter.
17. [ ] Properties, `geometry.size.height`: `32` yaz, Enter.
18. [ ] Properties, `layout.distribution.padding.horizontal`: `12` yaz, Enter.
19. [ ] Properties, `appearance.border.radius`: `6` yaz, Enter.
20. [ ] Properties, `content.text.size`: `13` yaz, Enter.
21. [ ] Properties, `content.text.vertical-alignment`: `center` yaz, Enter.
22. [ ] Properties, `interaction.focus.focusable`: `true` yaz, Enter.
23. [ ] Properties, `interaction.cursor`: `pointer` yaz, Enter.
24. [ ] Properties, `accessibility.role`: `button` yaz, Enter.
25. [ ] Properties, `structure.example`: `[{ name: inactive, arguments: { label: "Add" } }, { name: active, arguments: { active: true, label: "Select" } }]` yaz, Enter.
26. [ ] Pages: `screens/playground.dsn` satırına bas.
27. [ ] Toolbar: Add'e bas. Layers: `playground` satırına bas.
28. [ ] Properties, Name: `stage` yaz, Enter.
29. [ ] Toolbar: Add'e bas. Layers: `playground/stage` satırına bas.
30. [ ] Properties, Name: `toolbar` yaz, Enter.
31. [ ] Toolbar: Add'e bas. Layers: `playground/stage/toolbar` satırına bas.
32. [ ] Properties, Name: `add` yaz, Enter.
33. [ ] Toolbar: Add'e bas. Layers: `playground/stage/toolbar` satırına bas.
34. [ ] Properties, Name: `select` yaz, Enter.
35. [ ] Toolbar: Add'e bas. Layers: `playground/stage/toolbar` satırına bas.
36. [ ] Properties, Name: `delete` yaz, Enter.
37. [ ] Layers: `playground/stage/toolbar` satırına bas.
38. [ ] Properties, `geometry.position.y`: `-16` yaz, Enter.
39. [ ] Properties, `geometry.position.alignment`: `bottom` yaz, Enter.
40. [ ] Properties, `layout.flow`: `horizontal` yaz, Enter.
41. [ ] Properties, `layout.distribution.gap`: `4` yaz, Enter.
42. [ ] Properties, `layout.distribution.padding`: `4` yaz, Enter.
43. [ ] Properties, `appearance.fill.color`: `#FFFFFF` yaz, Enter.
44. [ ] Properties, `appearance.border.width`: `1` yaz, Enter.
45. [ ] Properties, `appearance.border.color`: `#D9D9D9` yaz, Enter.
46. [ ] Properties, `appearance.border.radius`: `8` yaz, Enter.
47. [ ] Properties, `accessibility.role`: `toolbar` yaz, Enter.
48. [ ] Layers: `playground/stage/toolbar/add` satırına bas.
49. [ ] Properties, `structure.instance`: `tool-button` yaz, Enter.
50. [ ] Layers: `playground/stage/toolbar/select` satırına bas.
51. [ ] Properties, `structure.instance`: `tool-button` yaz, Enter.
52. [ ] Properties, `label`: `"Select"` yaz, Enter.
53. [ ] Layers: `playground/stage/toolbar/delete` satırına bas.
54. [ ] Properties, `structure.instance`: `tool-button` yaz, Enter.
55. [ ] Properties, `label`: `"Delete"` yaz, Enter.

Kısa koşunun yazmadığı satırlar (editor'ün kendi state'ini okurlar; tam kurulumda vardır):
- `playground/stage/toolbar/add@active: $tool == add`
- `playground/stage/toolbar/add@events.on.press: set $tool = add`
- `playground/stage/toolbar/select@active: $tool == select`
- `playground/stage/toolbar/select@events.on.press: set $tool = select`
- `playground/stage/toolbar/delete@existence.enabled: $picked != none and $picked.depth > 0`
- `playground/stage/toolbar/delete@events.on.press: [let $deleted = run-command($document, { op: delete, target: $source }, $source, $open.file), if $deleted.refusal == none then [set $document = $deleted.document, set $page = $deleted.page, set $selection = none]]`

<!-- /short-run -->

## Görsel kontrol

Açılışta ve page'leri açarak bak. Aynı kareler kendini kuran editörden `target/engine-tests/rebuild-*.png` olarak yazılır: açılış, her page, bir seçim çerçevesi ve içine girilmiş bir instance.

- [ ] Açılışta canvas `playground`'un iki örneğini soldan sağa çizer: `empty` ve `in-use`. Her örneğin adı root'unun hemen üstündedir. İkincisini görmek için canvas'ı sağa kaydır.
- [ ] `empty`'de çizilen editor'ün Pages'i, Layers'ı ve canvas'ı boştur. `in-use` küçük bir örnek projeyi gösterir: Pages'te ve Layers'ta onu, canvas'ında `home`'u. Hiçbir şey seçili değildir ve Properties çizilmez.
- [ ] Pages sekiz page'i dosyasıyla listeler; `templates/selection-mark.dsn` ve `templates/example-name.dsn` dahil.
- [ ] `tool-button`: `inactive` ve `active`; `active` mavi, yazısı beyaz.
- [ ] `property-row`: `written`, `empty`, `read-only`, `invalid` (kırmızı kenar ve `check-value`'nun mesajı), `refused` (kırmızı kenar ve reddin nedeni), `name` ve `key`; sonuncuları görmek için sağa kaydır.
- [ ] `selection-mark`: `frame` (160×96 mavi çerçeve) ve `point` (8×8 kare).
- [ ] `layer-row`: `thing`, vurgulu `selected`, içeride `nested`, template adı soluk `instance`, soluk `undrawn`. Satırlar kendi page'lerinde içerikleri kadar geniştir.
- [ ] `page-item`: `page`, vurgulu ve kalın `current`, kırmızı "Delete" soran `deleting`.
- [ ] Çizilen toolbar'daki Select'e tıklamak instance'ın root'unu seçer: Layers'ta `select tool-button` vurgulanır; Properties'te Name, `active` ve `label` argument satırları ve `structure.instance: tool-button` görünür.
- [ ] `in-use`'da çizilen Pages'in `screens/home.dsn` satırına iki kez tıkla: ilki instance'ın root'unu, ikincisi içindeki `name`'i seçer. Çerçeve önce satırı, sonra adı sarar; Properties `templates/page-item.dsn`'in satırlarını gösterir.
- [ ] Layers hiçbir örneğin çizmediğini soluk gösterir: `error`, overlay'deki `selection` ve `name`, `properties-panel` ve içindekiler. `page`, `layer` ve `board` soluk değildir, çünkü `in-use` onları çizer.
- [ ] Layers'ta `overlay/selection`'ı seçmek yanında `selection-mark`'ı gösterir; Properties'te `box` bir argument satırıdır.
- [ ] Hiçbir root'un etrafında editor'e ait bir kutu, çerçeve ya da etiket yoktur. Tek işaretler seçim çerçevesi ve örnek adlarıdır.
- [ ] Pan ve zoom çalışır; zoom-out'la iki örnek birlikte görünür.
- [ ] Canvas'ta çizilen hiçbir şey çalışmaz: çizilen düğmelere basmak sadece seçer.

## Nasıl üretilir

Kısa koşu elle yazılmaz: testlerin oynattığı tam kurulum betiğinden kesilir (`crates/desen-shell-web/tests/playground_rebuild/short_run.rs`). Kesilen adımlar ekransız editörde ve çalışan playground'un arayüzünde oynatılır; `tool-button.dsn` editor'ünkiyle, yorumlar hariç, byte byte aynı çıkar. Betik değişince test bu listeyi eskimiş bulur ve kırılır; `DESEN_WRITE_HUMAN_RUN=1 cargo test -p desen-shell-web --test playground_rebuild the_human_short_run` listeyi yeniden yazar. Tam kurulumun adımlarını `DESEN_REBUILD_SCRIPT=<dosya>` İngilizce yazar. Kareleri `cargo test --release -p desen-shell-web --test playground_rebuild -- --ignored` yazar.

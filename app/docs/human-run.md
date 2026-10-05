# Desen App sürüm 1: insan koşusu ve görsel kontrol

Son güncelleme: 2026-10-05

Kurucunun Desen App sürüm 1'i elle denemesi için iki liste: kısa koşu ve görsel kontrol ([sürüm 1](version-1.md), Başarı ölçütü).

## Şablon çeşitleri — 5 Ekim 2026

- [ ] `tool-button` altında `inactive`, `active`, `disabled` dalları görünür. İç katmanı olmayan bu dallarda açma/kapama oku görünmez.
- [ ] `active` seçilince `Variant values` içinde `active: true`, `label: "Select"` görünür. Label’i değiştirince yalnız bu çizim değişir; toolbar değişmez.
- [ ] Boş parametre template’in yazılmış default’una bırakır. Yanlış tür ve yinelenen çeşit adı reddedilir.
- [ ] `+ Variant` seçili çeşidin değerlerini kopyalar; adını ve değerlerini düzenlemek mümkündür. Yeni bir kaynak Thing oluşmaz.
- [ ] Canvas’tan başka bir çeşidin çocuğunu seçince sağ panel o çeşidin bağlamını korur. Ortak property değişikliği bütün çeşitlere yansır.
- [ ] `property-row` içindeki state ve hover örnekleri ile `selection-handle` çeşitleri de aynı düzenleme yolunu kullanır.

## Katman ağacı ve macOS imleci — 5 Ekim 2026

- [ ] Page veya template içindeki çocuklu katmanı kapat/aç: yalnız alt satırları kapanır; tuvaldeki Thing görünmeye devam eder. Çocuğu olmayan katmanda ok yoktur.
- [ ] Kapalı katmanın içindeki Thing’i tuvalden seç: Layers’ta üst dallar açılır ve seçili Thing görünür.
- [ ] macOS App’te dört köşede resize ve dış çevrede rotate imlecini dene; pointer durunca da doğru imleç kalsın. Hover rengi ve sürükleme çalışsın.

## Thing boyutlandırma — ayrı kabul

- [ ] Seçili Thing'in dört köşesindeki kutucukları ve kenarları sürükle: boyut değişsin, bırakınca seçim kalsın.
- [ ] Sağ panelde `manipulation.resizable.axis: both`, sonra `manipulation.resizable.lock-aspect-ratio: true` ata: yeniden boyutlandırırken başlangıç oranı korunsun. Kilidi false yap: serbest boyutlandırma dönsün.
- [ ] Sol/üst kenardan boyutlandır: karşı kenar yerinde kalsın; sağ panel boyut ve ilgili konum değerini göstersin.
- [ ] Pan ve zoom sonrası dene: ölçü cihaz/kamera boyutuna dönüşmesin.
- [ ] İç Thing'leri olan bir parent'ı boyutlandır: fill, yüzde, akış ve hizalama kuralları izlensin; child satırları değişmesin.
- [ ] Hareket sırasında Escape'e bas: başlangıç boyutu, konumu ve property ifadeleri korunsun.
- [ ] `selection-mark` template'ini aç: köşe kutucukları ve resize davranışının gerçek property satırları görülsün.

## Thing taşıma — ayrı kabul

- [ ] Page'de bir Thing'e basılı tut: hemen seçilsin. Önceden seçmeden sürükle, bırak; yeni konumda seçili kalsın.
- [ ] Zoom ve pan yaptıktan sonra sürükle: Thing pointer hareketini doğru mesafeyle izlesin.
- [ ] İç Thing'i taşı: parent veya page kökü taşınmasın. Seçili instance'ı sürüklemek onun içine girmesin.
- [ ] Sürüklerken Escape'e bas: başlangıç konumu ve property ifadeleri korunsun.
- [ ] Template kökünü sürükle: örnekleri birlikte yer değiştirsin, template'e konum satırı yazılmasın.
- [ ] Boş tuvali sürükle ve Add aracını dene: Thing taşınmasın; Add önceki ekleme davranışını sürdürsün.

## Başlarken

1. `sh app/scripts/web.sh` çalıştır ve http://127.0.0.1:8000/ adresini aç.
2. Kayıt yoktur: sayfayı yenilemek editor'ün kendi package'ını yeniden açar. Koşunun sonuna kadar yenileme.

## Kısa koşu

Yeni bir projeden `tool-button` template'ini örnekleriyle ve `playground` screen'inin toolbar'ını düğmeleriyle kurar. Her adım bir tıklama ya da bir satıra yazıp Enter'dır. "Yaz" kutudaki metni tümüyle değiştirmek demektir; değerleri olduğu gibi yapıştır. Bir satır bir hata ya da ret gösterirse orada dur.

Sonunda:
- `templates/tool-button.dsn` page'i editor'ün kendi `tool-button` çalışma alanıyle aynı görünür: `inactive`, mavi ve beyaz yazılı `active` ve soluk `disabled`.
- `pages/playground.dsn`'in canvas'ında toolbar Add, Select ve Delete düğmeleriyle görünür. Select mavi değildir ve Delete soluk değildir, çünkü bunları söyleyen satırlar editor'ün kendi state'ini okur (listenin sonunda). Toolbar'ın yeri de farklı olabilir: kısa koşu `stage`'in satırlarını yazmaz.

<!-- short-run: generated, do not edit -->

1. [ ] Project: `Package` kutusuna `desen/playground` yaz, New project'e bas.
2. [ ] Pages, Page name: `playground` yaz, Enter.
3. [ ] Layers: + Thing'e bas.
4. [ ] Properties, Name: `playground` yaz, Enter.
5. [ ] Toolbar: Add'e bas. Layers: `playground` satırına bas.
6. [ ] Properties, Name: `stage` yaz, Enter.
7. [ ] Toolbar: Add'e bas. Layers: `playground/stage` satırına bas.
8. [ ] Properties, Name: `toolbar` yaz, Enter.
9. [ ] Toolbar: Add'e bas. Layers: `playground/stage/toolbar` satırına bas.
10. [ ] Properties, Name: `add` yaz, Enter.
11. [ ] Toolbar: Add'e bas. Layers: `playground/stage/toolbar` satırına bas.
12. [ ] Properties, Name: `select` yaz, Enter.
13. [ ] Toolbar: Add'e bas. Layers: `playground/stage/toolbar` satırına bas.
14. [ ] Properties, Name: `delete` yaz, Enter.
15. [ ] Layers: `playground` satırına bas.
16. [ ] Properties, `structure.screen`: `true` yaz, Enter.
17. [ ] Layers: `playground/stage/toolbar` satırına bas.
18. [ ] Properties, `geometry.position.y`: `-16` yaz, Enter.
19. [ ] Properties, `geometry.position.alignment`: `bottom` yaz, Enter.
20. [ ] Properties, `layout.flow`: `horizontal` yaz, Enter.
21. [ ] Properties, `layout.distribution.gap`: `4` yaz, Enter.
22. [ ] Properties, `layout.distribution.padding`: `4` yaz, Enter.
23. [ ] Properties, `appearance.fill.color`: `#FFFFFF` yaz, Enter.
24. [ ] Properties, `appearance.border.width`: `1` yaz, Enter.
25. [ ] Properties, `appearance.border.color`: `#D9D9D9` yaz, Enter.
26. [ ] Properties, `appearance.border.radius`: `8` yaz, Enter.
27. [ ] Properties, `accessibility.role`: `toolbar` yaz, Enter.
28. [ ] Templates: + Template'e bas.
29. [ ] Layers: `template-1` satırına bas.
30. [ ] Properties, Name: `tool-button` yaz, Enter.
31. [ ] Properties, `events.custom`: `[press]` yaz, Enter.
32. [ ] Properties, `structure.parameters`: `{ $active: boolean = false, $enabled: boolean = true, $label: text }` yaz, Enter.
33. [ ] Properties, `existence.enabled`: `$enabled` yaz, Enter.
34. [ ] Properties, `appearance.fill.color`: `$active ? #0D99FF : none` yaz, Enter.
35. [ ] Properties, `content.text.value`: `$label` yaz, Enter.
36. [ ] Properties, `content.text.fill`: `match { $active: #FFFFFF, $enabled: #1E1E1E, _: #B3B3B3 }` yaz, Enter.
37. [ ] Properties, `interaction.pointer.click`: `emit press` yaz, Enter.
38. [ ] Properties, `accessibility.state.pressed`: `$active` yaz, Enter.
39. [ ] Properties, `geometry.size.height`: `32` yaz, Enter.
40. [ ] Properties, `layout.distribution.padding.horizontal`: `12` yaz, Enter.
41. [ ] Properties, `appearance.border.radius`: `6` yaz, Enter.
42. [ ] Properties, `content.text.size`: `13` yaz, Enter.
43. [ ] Properties, `content.text.vertical-alignment`: `center` yaz, Enter.
44. [ ] Properties, `interaction.focus.focusable`: `true` yaz, Enter.
45. [ ] Properties, `interaction.cursor`: `pointer` yaz, Enter.
46. [ ] Properties, `accessibility.role`: `button` yaz, Enter.
47. [ ] Properties, `structure.example`: `[{ name: inactive, arguments: { label: "Add" } }, { name: active, arguments: { active: true, label: "Select" } }, { name: disabled, arguments: { enabled: false, label: "Delete" } }]` yaz, Enter.
48. [ ] Pages: `pages/playground.dsn` satırına bas.
49. [ ] Layers: `playground/stage/toolbar/add` satırına bas.
50. [ ] Properties, `structure.instance`: `tool-button` yaz, Enter.
51. [ ] Layers: `playground/stage/toolbar/select` satırına bas.
52. [ ] Properties, `structure.instance`: `tool-button` yaz, Enter.
53. [ ] Properties, `label`: `"Select"` yaz, Enter.
54. [ ] Layers: `playground/stage/toolbar/delete` satırına bas.
55. [ ] Properties, `structure.instance`: `tool-button` yaz, Enter.
56. [ ] Properties, `label`: `"Delete"` yaz, Enter.
57. [ ] Pages: `pages/playground.dsn` satırına bas.
58. [ ] Project, Entry: `playground` yaz, Enter.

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

- [ ] Açılışta canvas `playground`'un iki örneğini soldan sağa çizer: `empty` ve `in-use`. Her örneğin adı root'unun hemen üstündedir. İkincisini görmek için canvas'ı sağa kaydır.
- [ ] `empty`'de çizilen editor'ün Pages'i, Layers'ı ve canvas'ı boştur. `in-use` küçük bir örnek projeyi gösterir: Pages'te ve Layers'ta onu, canvas'ında `home`'u. Hiçbir şey seçili değildir ve Properties çizilmez.
- [ ] Pages çalışma alanlarını, Templates bağımsız tanımları listeler; `templates/selection-mark.dsn` ve `templates/example-name.dsn` dahil.
- [ ] `tool-button`: `inactive`, `active` ve `disabled`; `active` mavi, yazısı beyaz; `disabled`'ın "Delete"i soluk.
- [ ] Toolbar'daki Delete hiçbir şey seçili değilken soluktur ve basılmaz; silinmesine izin verilen bir thing seçilince koyulaşır.
- [ ] `properties-panel`: tek örnek, `selected`: başlık, `featured` adıyla Name satırı, `title` argument satırı, birkaç satır, bir key satırı ve kırmızı kenarlı `structure.template` satırının altında reddin nedeni.
- [ ] `property-row`: `written`, `empty`, `read-only`, `invalid` (kırmızı kenar ve `check-value`'nun mesajı), `refused` (kırmızı kenar ve reddin nedeni), `name` ve `key`; sonuncuları görmek için sağa kaydır.
- [ ] `selection-mark`: `frame` (160×96 mavi çerçeve) ve `point` (8×8 kare).
- [ ] `layer-row`: `thing`, vurgulu `selected`, içeride `nested`, template adı soluk `instance`, soluk `undrawn`. Satırlar kendi page'lerinde içerikleri kadar geniştir.
- [ ] `page-item`: `page`, vurgulu ve kalın `current`, kırmızı "Delete" soran `deleting`.
- [ ] Çizilen toolbar'daki Select'e tıklamak instance'ın root'unu seçer: Layers'ta `select tool-button` vurgulanır; Properties'te Name, `active`, `enabled` ve `label` argument satırları ve `structure.instance: tool-button` görünür.
- [ ] `in-use`'da çizilen Pages'in `pages/home.dsn` satırına iki kez tıkla: ilki instance'ın root'unu, ikincisi içindeki `name`'i seçer. Çerçeve önce satırı, sonra adı sarar; Properties `templates/page-item.dsn`'in satırlarını gösterir.
- [ ] Layers hiçbir örneğin çizmediğini soluk gösterir: `error`, overlay'deki `selection` ve `name`, `properties-panel`. `page`, `layer` ve `board` soluk değildir, çünkü `in-use` onları çizer.
- [ ] Layers'ta `overlay/selection`'ı seçmek yanında `selection-mark`'ı gösterir; Properties'te `box` bir argument satırıdır.
- [ ] Hiçbir root'un etrafında editor'e ait bir kutu, çerçeve ya da etiket yoktur. Tek işaretler seçim çerçevesi ve örnek adlarıdır.
- [ ] Pan ve zoom çalışır; zoom-out'la iki örnek birlikte görünür.
- [ ] Bir örneğin üstündeki gri ada tıkla: yalnız o örneğin kökü seçilir; ikinci tıklama da kökte kalır. Yalnız seçili kökün adı seçim kenarlığıyla aynı mavi olur; önceki ad griye döner. Ad dışında boş tuval seçimi temizler ve bütün adlar gri olur.
- [ ] Canvas'ta çizilen hiçbir şey çalışmaz: çizilen düğmelere basmak sadece seçer.

## Nasıl üretilir

Kısa koşu elle yazılmaz: testlerin oynattığı tam kurulum betiğinden kesilir (`app/tests/tests/playground_rebuild/short_run.rs`). Kesilen adımlar ekransız editörde ve çalışan app'in arayüzünde oynatılır; `tool-button.dsn` editor'ünkiyle, yorumlar hariç, byte byte aynı çıkar. Betik değişince test bu listeyi eskimiş bulur ve kırılır; `DESEN_WRITE_HUMAN_RUN=1 cargo test -p desen-app-tests --test app_rebuild the_human_short_run` listeyi yeniden yazar. Tam kurulumun adımlarını `DESEN_REBUILD_SCRIPT=<dosya>` İngilizce yazar. Kareleri `cargo test --release -p desen-app-tests --test app_rebuild -- --ignored` yazar.

## Boş çalışma alanı düzeltmesi — ayrı kabul

Bu adımlar önceki kabulün devamı sayılmaz; tasarımcı yeniden deneyerek işaretler.

- [ ] + Page’e basınca Pages’te yeni çalışma alanı açılır; Layers ve canvas boştur.
- [ ] Add ile boş canvas’a Thing ekle; yalnız eklediğin Thing Layers’ta görünür.
- [ ] Boş bir yere ikinci Thing ekle; ikisi bağımsız köklerdir.
- [ ] Thing’lerin tümünü sil; Page kalır, Layers ve canvas yeniden boş olur.
- [ ] + Template ile bağımsız yeniden kullanılabilir tanım oluştur; Pages’e dönüşmez.
- [ ] Aynı adımları macOS shell’de dene.

## Property girişleri — ayrı kabul

- [ ] Boş Thing seç; `existence.visible` menüsünü aç. Değer alanı boş kalır; `true` / `false` seçenekleri görünür.
- [ ] `true`, ardından `false` seç; yalnız seçtiğin property yazılır. `Clear value` ile temizle; alan yeniden boş olur.
- [ ] `layout.flow` menüsünden bir yön seç; child Thing'in `geometry.size.width` alanında `fill` / `fit` seçebilir veya ölçü yazabilirsin. Screen root'ta `fill` seçeneği bulunmaz ve elle yazılırsa reddedilir.
- [ ] Sayı/birim ipucunu ve renk kodu örneğini gör; geçersiz değer mevcut checker mesajıyla reddedilir.
- [ ] İfade, list/record ve davranış satırlarını mevcut input’ta düzenleyebilirsin; hiçbir property kaybolmaz.
- [ ] `property-row` template çalışma alanını aç; `boolean` ve açık `options` örneklerinde seçicinin tasarımını gör.
- [ ] Aynı seçimleri macOS shell’de dene.

## Property geri bildirimi — ayrı kabul

- [ ] Dropdown’dan değer seç; input’a yeniden tıklamadan seçilen metin hemen görünür. Temizleyince metin kaybolur.
- [ ] Menüde seçili olmayan bir öğenin ve `Clear value` satırının üzerine gel; açık gri hover arka planını gör.
- [ ] Templates → `property-row` çalışma alanında `options-hover`, `color` ve `color-empty` örneklerini gör; Layers’taki `field/swatch` Thing’inin özelliklerini incele. Boş renk alanında boya yoktur.
- [ ] Aynı geri bildirimi macOS shell’de dene.

## Property accordion’ları — ayrı kabul

- [ ] Boş Thing seç: ana property parentlerinin tümü kapalıdır. Bir başlığı açıp kapat; atama oluşmaz.
- [ ] Bir property’ye değer yaz; başka Thing seçip geri dön. Yalnız atama içeren parentler açık başlar; `false` ve `0` da atama sayılır.
- [ ] Bir grubu elle kapatıp aç; yazılmış değer, geçersiz taslak ve hata metni korunur.
- [ ] Grup içindeki dropdown, serbest input ve keyed satırları düzenle; mevcut komutlar çalışır.
- [ ] Templates → `property-group` içinde `closed` ve `open` örneklerini, Layers’taki başlık ve satır Thing’lerini gör.
- [ ] Aynı adımları macOS shell’de dene.


## Tasarım ekranı ölçüsü — ayrı kabul

- [ ] Desen App tasarımını kendisinde aç: `empty` ve `in-use` örnekleri 1440×900 px'dir.
- [ ] Pencereyi küçültüp büyüt; örnek ölçüleri değişmez. Pan ve zoom da tasarım ölçüsünü değiştirmez.
- [ ] Sabit ölçülü bir Screen'in width/height değerlerini değiştir; children'ın responsive viewport okumaları yeni kök ölçüsünü kullanır.
- [ ] Screen root'ta `fill` seçeneği yoktur; elle yazılırsa checker reddeder. Child'da `fill` parent'ını doldurmaya devam eder.
- [ ] Aynı ölçü ve seçim kontrollerini macOS shell'de dene.

## Köşeden döndürme

- [ ] Seçili Thing’in köşesinin biraz dışına gel; döndürme imleci görünür. Sürükleyince Thing ve seçim çizgisi birlikte döner; bırakınca seçili kalır ve açı sağ panelde görünür.
- [ ] İkinci dönüşü Escape ile iptal et; önceki açı korunur. Köşe merkezinde sürükleme hâlâ boyutlandırır.

- [ ] `selection-mark` template’inde resize/rotate `hit-size` ve rotate `hit-offset` satırlarını bul; ölçüler tasarımın içinde görünür ve Properties’ten değiştirilebilir. Köşe algılaması çizilen kareden geniştir; resize’den rotate’e yatay, dikey ve çapraz geçişte imleç normal oka dönmez.

- [ ] `selection-handle` template’ini aç: normal örneği beyaz, hover örneği mavi. `selection-mark/corner` bir `selection-handle` instance’ıdır. Tuvalde seçili Thing’in yalnız üstüne gelinen tutamacı mavi olur; boyutlandırma ve döndürme çalışır.

- [ ] `selection-mark` çalışma alanında frame’in gövdesine ve çizgisine tıkla: çizilen Thing seçilir; tasarımın `passthrough` değeri seçimi engellemez. Seçili kenarlığın dört tutamacında merkezden kenarlara dolaş: hover dolgusu mavi kalır. İsim yazısı eski 4 px aralığındadır ve kökü seçer; etiketin altındaki boşluk tutamaç hover’ını örtmez; tutamaçtan çıkınca dolgu beyaza döner.

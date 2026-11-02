---
type: guide
status: current
scope: desen-app
---

# Desen App sürüm 1

Desen App sıradan Desen tasarımı olan editördür. Bu belge mevcut düzenleme arayüzünün davranışını anlatır; ilk sürüm tabanı ile sonradan eklenen yetenekleri aynı üründe birleştirir. Güncel hesap/kayıt akışının tek kaynağı [hesaplar](accounts.md), yayın ayrıntısı [yayınlama](publishing.md), açık insan kabulü [insan koşusudur](human-run.md).

Başlıktaki “sürüm 1” arayüzün tasarım aşamasıdır; ürünün `1.0.0` çıkışı değildir. App'in etkin ürün sürümü kurucu açıkça istemedikçe `0.` ile başlar; çalışma kuralı [AGENTS.md](../AGENTS.md) içindedir.

Düzenlenebilir App projesi backend storage'ındaki hesap projesidir. Uygulama reposundaki [desen.package/](../desen.package/) onun normal Publish → pull ile alınmış tüketici sürümüdür; geçmiş içermez. Genel dil ve motor uygulamadan ayrı kalır ([kaynak sınırı](../.desen/sdk/docs/decisions/app-source-boundary.md)). `desen/playground` kimliği ve `playground` screen adı uyumluluk kimliğidir; ikinci ürün yoktur.

Editör ancak proje oluşturulunca/açılınca görünür. Pages, Layers, canvas, toolbar ve Properties sıradan Thing'lerdir; düzenleme genel `run-command` veya atomik `run-commands` ile, oturum undo'su genel state history ile yapılır. Tasarımcı aynı araçlarla bu editörü veya daha gelişmişini kurabilmelidir. [Sürüm 2](version-2.md) kalan kodsuz davranış hedefini tanımlar.

## 2 Kasım — A2 otomatik kabulü

Ortak typed kurucu ve capability keşfi, DTCG dosyaları, token metadata/sırası ve axis/mode rename, katman işlemleri, RGBA renk seçici ve çalışan preview mevcut yayımlanmış tasarımda [34 güncel kontrolle](tests.md#2-kasım--a2-app-kurucu-ve-token-kapanışı) doğrulandı. Özgün A2 App entegrasyonu kapalıdır; A1'in kurulu SDK'ya girmemiş yeni genel dil desteği, diğer işler ve insan kabulü ayrı kalır. Bu kapanışta ürün tasarımı/SDK/binding değiştirilmedi.

## Ekran

```
┌──────────────────────┬──────────────────────────────────┬────────────────┐
│ Pages  +Page         │                                  │ Properties     │
│ pages/layer-row… │                                  │ Name   [name]  │
│ pages/playground… ×│   canvas: açık page'in çizimi    │ path   [value] │
│ …                    │                                  │ …              │
├──────────────────────┤                                  │                │
│ Layers               │                                  │                │
│ playground           │    ┌─────────────────────┐       │                │
│   sidebar            │    │ Add  Select  Delete │       │                │
│   …                  │    └─────────────────────┘       │                │
└──────────────────────┴──────────────────────────────────┴────────────────┘
```

## Kurallar

**Genel**
- Her şey Desen diliyle yazılır. Toolbar, paneller ve input'lar dahil tüm arayüz thing'lerden oluşur.
- Çalışma alanı focus alır ve `Design workspace` etiketi taşır. `mod+z` geri alır, `mod+shift+z` ileri alır; Delete ve Backspace seçili thing'i siler. Bunlar App'in sıradan handler satırlarıdır. Metin input'u düzenlenirken Delete/Backspace metni düzenler; input'un kendi undo'su ve platformun caret, seçim, clipboard ve Tab davranışları sürer.
- Boolean ve sabit seçenekler `property-row`'un açılır seçicisinden yazılır. Alanın altındaki ipucu sayı/birim veya renk biçimini gösterir; izin verilen sabit üyeler menüden gelir. Yeni proje, kayıt geçmişi ve yayınlama pencereleri App'in kendi template'leridir.
- Tasarımcının Desen dilini görmemesi ilkesi korunur. Properties genel typed değer kurucusunu ve RGBA kanallı renk seçiciyi sunar. Kurucu native tür sorularını, referansları ve işlem adımlarını kullanır; Apply öncesindeki taslak belgeyi değiştirmez. Her olası gramer birleşiminin kodsuz kurulabildiği veya insan kabulünün tamamlandığı iddia edilmez.
- Sürüm 1 tabanında backend ve contract üyesi yoktu. Güncel App'in contract/binding bağlantısı hesap backend'ine gider; backend kayıt, geçmiş ve yayın yetkisini doğrular. Genel dosya deposu backend'in kalıcı kayıt modelidir.
- Düzenlenen belge (`$document`) sıradan bir `state.local`'dır ve `state.persistence`'ı yoktur; çalışma belgesi bellekte düzenlenir. Güncel Save project akışı hesaptaki projeye yazar. Yeniden açılışta giriş veya projeler sayfası gösterilir; kayıtlı proje ayrıca seçilir. Shell'in son başarılı arşiv önbelleği çalışan programın yükleme yedeğidir, tasarımcının kayıt geçmişi değildir.
- Çalışan editor yüklediği programı çalıştırır. Açık projeyi düzenlemek onun verisini değiştirir, kendisini değiştirmez ([decisions.md](../.desen/sdk/docs/decisions.md) #9); kendi package'ı açıkken de böyledir.

**Açılış**
- App kendi tasarımını otomatik açmaz. Girişten sonra projeler sayfası açılır; editör ancak proje oluşturulunca veya açılınca görünür.
- **New project**, paket kimliğini soran bir pencere açar. **Create project** veya kimlik alanında Enter, `package.dsn` ve yalnızca `page page-1` taşıyan `pages/page-1.dsn` ile boş bir taslak başlatır. Screen, entry ve otomatik root yoktur.
- Projeler listesindeki seçim hesap projesini ve sunucudaki geçmişini açar. **Open project** bir klasörün kaynaklarını hesaba içe aktarır; klasör geçmişi hesabın mevcut geçmişi yerine geçirilmez. Yayımlanmış App tüketici paketini içe almak da yeni bir proje oluşturur; storage’daki asıl App projesini taşımaz. Engine uygulama adını veya özel kaynak yolunu tanımaz.
- Başarılı açma/yeni proje belgeyi değiştirir, seçimi ve önceki oturumun history'sini temizler. İptal veya hata mevcut belgeyi korur; hata panelde gösterilir. Açılan manifest'in entry screen'inin page'i, entry yoksa ada göre ilk page açılır ([language/08](../.desen/sdk/docs/language/08-document-editor.md) §8.2 ve §8.11).
- Canvas'ta tasarımın olayları çalışmaz ([language/08](../.desen/sdk/docs/language/08-document-editor.md) §9.1). Hesaplı editör ve demo aynı `editor-workspace` template'ini kullanır. Template'in `empty` örneği boş belgeyi, `in-use` örneği küçük bir `home` ekranı ve `card` template'ini, seçili `home` Thing’ini ve Properties panelini gösterir. Örnekler kendi 1440×900 tasarım ölçülerini kullanır. Hesaplı Page'in örnek hesabı ve belge state'i de sıradan `structure.example` değerleridir. Bunlar gösterimdir; proje açma veya backend çağrısı yapmaz. Örnek belge App'in kendi kaynak paketi olmadığı için çizim kendini tekrar etmez. Run selected root, seçilen çizimin gerçek settled ölçüleriyle ayrı çalışan preview açar. Preview etkileşimleri kabul edilmiş belgeyi değiştirmez; kaynak değişince preview kapanır.

**Düzenleme** ([language/08](../.desen/sdk/docs/language/08-document-editor.md) §8.1 madde 1, §8.3–§8.4)
- Editor belgeyi, proje açmak ve yeni proje başlatmak dışında ([language/08](../.desen/sdk/docs/language/08-document-editor.md) §8.11), sadece komutlarla değiştirir: `run-command(document, command, selection, page)` tek komutu, `run-commands(document, commands, selection, page)` atomik komut grubunu uygular ve sonraki belgeyi, açık page'i, komutun bıraktığı seçimi ya da reddin nedenini döndürür ([language/05](../.desen/sdk/docs/language/05-expressions-types-functions.md) §15.9). Belgeyi elle yazmak yoktur; geçerlilik, yer, canonical sıra ve normal form komutlarındır.
- Reddedilen bir komut hiçbir şeyi değiştirmez.
- Her komuttan sonra canvas, Layers ve Properties yeni belgeyi gösterir. Seçili canvas node'u hâlâ düzenlenen thing'den çiziliyorsa seçili kalır; yoksa o thing'in ilk canvas node'u, o da yoksa thing'in kendisi seçilir (§8.2 madde 5).
- Arayüz genel `run-command` komutlarını kullanır: `add`, `set`, `remove`, `create`, `rename`, `delete`, `place` ve `set-entry`. Belge ve template sunum konumları genel `state.history` ile geri ve ileri alınır. İlk yükleme oturumun başlangıcıdır; geri alınmaz. Boyutlandırmanın son ölçüsü ve konumu genel `lifecycle.layout` olayında birlikte yazılır ve tek geri alma adımı olur. `run-command`'ın ayrı `undo`/`redo` komutları desteklenmez.

**Project panel (sol üst)**
- Başlığın yanında **New project**, altında **Open project** ve kayıt kontrolleri vardır. Ana panelde paket kimliği input'u bulunmaz; Entry alanı yerinde kalır.
- New project, `project-new` template'inin penceresini açar. İçindeki **Package (owner/name)** alanı yeni projenin taslağıdır; açık projeyi yeniden adlandırmaz. Başlangıçta `desen/project-1`, proje açıldıktan sonra onun kimliğiyle başlar. **Cancel** veya Escape taslağı atar; mevcut belge ve geri alma geçmişi korunur.
- Pencere açıkken arkadaki kontroller `existence.enabled` ile etkileşime kapanır. Pencerenin kendi `$draft` geçmişi geri/ileri alınabilir; arkadaki belgenin geçmişi değişmez. Bunlar App'in sıradan state ve klavye handler satırlarıdır.
- Create project alanın kimliğiyle ([language/02](../.desen/sdk/docs/language/02-package.md) §5.2) `package.dsn` (`version: "0.0.0"`, `engine: "1.0"`) ve boş `pages/page-1.dsn` kurar. Dosyalar `parse-package` ve `check` ile kontrol edilir. Entry yoktur; bu geçerli bir düzenleme taslağıdır.
- Hata yoksa `$document` yeni belge olur; boş `page-1` açılır, seçim kalkar ve önceki oturumun history’si temizlenir. Açık projenin değişiklikleri kaybolur. Bu bir komut değil, çalışan editor'ün bir eylemidir ([language/08](../.desen/sdk/docs/language/08-document-editor.md) §8.11).
- Parse ya da check hatası varsa hiçbir şey değişmez ve ilk hata input'un altında görünür; örneğin büyük harfli bir kimlikte D6103. Başka bir kimlik olarak okunan metin de, örneğin arkasında bir yorum olan, reddedilir.

- Project panelindeki Entry alanı `set-entry` ile mevcut bir screen'i başlangıç seçer; boşaltmak entry'yi kaldırır. `structure.screen: true` yazmak bunu kendiliğinden yapmaz.

**Pages panel**
- Package'ın `pages` map'i listelenir; arayüz yalnız kısa adı gösterir, dosya yolu `pages/<ad>.dsn` olarak kalır. Page'ler ada göre sıralanır. Page'in kaç screen veya sıradan thing taşıdığı onun kimliğini değiştirmez.
- Açık page'in satırı vurgulanır.
- Bir satıra tıklamak o page'i açar ve seçimi kaldırır (`open`, §8.3).
- Page projenin bir birimidir, bir thing değildir: seçilmez ve canvas'ta bir thing olarak görünmez.
- **+ Page** boş bir page doğurur ve açar (`create`, `kind: page`); seçim kalkar. Listede adına çift tıklamak yerinde düzenler; Enter veya başka yere tıklama onaylar, Escape vazgeçirir. Ayrı Page name alanı yoktur. Ret nedeni satırın altında gösterilir. Page adını değiştirmek içindeki Thing ve Entry screen adlarını değiştirmez.
- Açık page'in satırında bir "×" vardır. İlk tıklama onu kırmızı bir "Delete"e çevirir ve bir kez daha sorar; ikinci tıklama page'i siler (`delete`, page'in dosyasıyla). Sonra `run-command`'ın bıraktığı page açılır: açık page silindiği için açılış page'i ([language/08](../.desen/sdk/docs/language/08-document-editor.md) §8.2 madde 2). Seçim kalkar. Başka bir page açmak soruyu düşürür. Son page silinemez. Entry screen de silinebilir; o zaman `entry` hiçbir screen'i adlandırmaz, bu bir belge hatasıdır ve açılış page'i ada göre ilk page olur.

**Templates panel**
- Package'ın `templates` map'i ayrı listelenir; yalnız kısa ad görünür, dosya yolu `templates/<ad>.dsn` olarak kalır. Bir satır bağımsız template çalışma alanını açar ve seçimi kaldırır. Adına çift tıklamak aynı `page-item` tasarımıyla düzenlemeyi açar; genel `rename` komutu tanımı, dosyasını ve instance referanslarını birlikte günceller.
- **+ Template** tek root'lu tekrar kullanılabilir tanım yaratır. Root yalnız `structure.template: true` taşır; geometry veya page placement yazılmaz. Name tanımı, dosyasını ve instance referanslarını birlikte yeniden adlandırır.
- Template çalışma alanı bir page değildir. + Thing ve boş canvas'ta Add, tanımın root'una child ekler; ikinci root yaratmaz. Canvas X/Y alanları burada gösterilmez.

**Canvas**
- Sonsuzdur ve açık page'in bağımsız üst düzey thing'lerini çizer. Her thing için canonical `pages/<page>.dsn#<thing>` identity'si `examples` ve `expand`'e verilir; `expand`'in döndürdüğü bütün root'ları `node-view` çizer. Boş page'de canvas ve Layers boştur. Template açıkken `templates/<name>.dsn#<name>` tanımı aynı yolla çizilir; ilk örnek başlangıçta editörün (40, 40) sunum konumunda, diğerleri yanındadır. Kökü sürüklemek bu sunumu App state'inde taşır; template dosyasını değiştirmez.
- Her üst düzey thing page'in `placements` map'indeki canvas konumunda görünür. Konumu ayrı `place` komutu yazar; `geometry.position` değişmez. Aynı thing'in örnekleri adlarıyla yan yana çizilir. Etraflarında editor'e ait kutu veya gizli taşıyıcı thing yoktur. Örneği olmayan thing bir kez, `structure.each` taşıyan sıradan thing ise kaynağı kadar çizilir.
- Sonsuz canvas'ın kaydırılan eksenlerinde görünen content box boyut, `fill` veya `%` referansı oluşturmaz. Root kendi `px` veya `fit` boyutuyla, min/max ve aspect kurallarıyla çizilir; child'lar kendi parent'larının boyutunu kullanır. Screen root'unda `fill` checker tarafından reddedilir ve editörün seçeneklerinde sunulmaz ([language/08](../.desen/sdk/docs/language/08-document-editor.md) §9.3 madde 6). Örnekler kendi genişlikleriyle yan yana dizilir.
- Editor workspace'in `structure.children` listesindeki her çizilen root'un `geometry.space.bounds(local)` ölçüsünü okur ve `Scope.environments[rootId].viewport` ile o bağımsız alt ağaca verir. Tekrarlanan kökler de kendi ölçülerini taşır. Bu ölçü pencereye, görünen canvas alanına, pan veya zoom'a bağlı değildir; tasarımın boyutu değişince çizim genel layout döngüsünde yeni ölçüye yerleşir. Bu viewport bir kutu içindir, cihazın safe-area inset'lerini taşımaz.
- Desen App'in `width` ve `height` parametreleri canvas'taki `empty` ve `in-use` örneklerinde kurucunun seçtiği 1440×900 ölçüsünü taşır. Çalışan editörde parametre verilmediğinde aynı boyut ifadeleri gerçek uygulama viewport'unu kullanır.
- Canvas sadece çizimin okuduğu environment alanlarına bağlıdır: Properties'te yazmaya başlamak (klavyeye geçiş) canvas'ı yeniden açmaz.
- Canvas düzenleme modunda çizer: thing'ler property'lerine göre görünür, ifadeleri değerlendirilir ama hiçbir davranışları çalışmaz. Tasarımın property'leri editor'ün kendi arayüzünü etkilemez.
- **Taşıma.** Select aracında iç Thing'e basınca seçilir; önceden seçmek gerekmez. Bağımsız kök önce adından veya Layers'tan seçilir; ardından gövdesinden sürüklenebilir. App'in tuval yüzeyindeki genel `manipulation.movable` property'leri hareketi bildirir. App page kökünü `place`, instance altında olmayan iç Thing'i konum satırlarıyla taşır. Instance içindeki Thing'ler, slot fill'ler dahil, sürüklenmez; bağımsız template tanımındaki çocuklar taşınabilir. Sürükleme geçici belgeyi gösterir; bırakınca sonuç belge olur, seçim kalır. İptalde başlangıç belgesi korunur. Sürükleme seçili instance'ın içine girmez; hareket olmadan çift tıklama seçili parent’ın ilk runtime child’ına girer.
- **Boyutlandırma.** Seçim kenarlığının dört köşesinde App'in `selection-handle` template’inin dört instance’ı olarak çizilmiş, normal/hover örnekleri kendi template çalışma alanında görünen, merkezleri tam köşelerde olan ekranda ölçekten bağımsız 8 viewport px tutamaçlar vardır; normal dolguları tam beyazdır ve seçim çizgisinin üstünde kalır. Üstüne gelinen tutamacın içi kenarlığıyla aynı renge döner. Instance ancestor'ı bulunmayan instance kökünde tutamaçlar ve kenar boyutlandırması çalışır; boyutlar instance'ın kendi override satırlarına yazılır. Instance içindeki Thing seçiminde App `axis: none` kullanır: köşe kutuları, resize/rotate bölgeleri, imleçleri ve jestleri yoktur. Genel `manipulation.resizable` olayları boyutları raporlar, App belge komutlarına bağlar. `manipulation.resizable.lock-aspect-ratio: true` gerçek başlangıç oranını korur; yok/false serbesttir. Bu configuration için `resizable.axis` önce atanır. Children olağan layout kurallarını izler; satırları topluca ölçeklenmez. Bırakınca seçim kalır, Escape başlangıç belgesini korur.
- **Döndürme.** Köşe tutamacının dış çevresindeki bölgede sürükleme genel `manipulation.rotatable` olaylarını kullanır. App açıyı `geometry.transform.rotate.z` satırına yazar; instance kökünde bu onun kendi override satırıdır. Bırakınca seçim kalır, Escape geçici değişikliği iptal eder. Seçim çizgisi ve tutamaçlar gerçek iki boyutlu dönüşü izler. Engine belgeyi değiştirmez; tasarımın yazdığı transform'u yerleşim ve hit-test zincirine aktarır. Algılama bölgeleri sabit engine ölçüleri değildir: `manipulation.resizable.hit-size`, `manipulation.rotatable.hit-size` ve `manipulation.rotatable.hit-offset` sağ panelden düzenlenebilir. App seçim template’i genişlikleri 16, rotate uzaklığını 6 viewport px olacak şekilde fiziksel px’e çevirerek yazar; örtüşen bölgede resize önceliklidir.

- **Add.** Canvas'ta veya Layers'ta açık page'in bir thing'ine eklemek onun içine (`inside`), page alanına eklemek üst düzeye (`area`) satırsız bir thing doğurur. Yeni thing seçilir ve tool Select'e döner. Layers’tan ekleme, tıklanan örneğin bağlamını korur; yeni Thing’in çizimi varsa o örnekteki fiziksel kopyası, yoksa kaynak Thing’i seçilir. Başka örneğin ilk kopyasına atlanmaz. `add` screen, boyut, geometry veya entry yazmaz. Canvas konumu, genel `add` komutunun `x/y` alanlarıyla aynı düzenlemede verilir; ayrı taşıma için `place` korunur.
- Scope çizilen bağımsız thing'in kendi değerleridir: state'lerin default'ları, sample'lar, kendi çizilen ölçüsü viewport olarak, environment'ın geri kalanı için editor'ün çalıştığı cihazınki ([language/08](../.desen/sdk/docs/language/08-document-editor.md) §9.1 madde 3), editor'ün açıldığı an ve seed 0. Başka bir değer uydurulmaz.
- Her örnek için bir `expand` çağrılır: `examples(document, root)`'in her elemanı `scope.example` olur; viewport o örneğin kendi ölçüsüdür, scope'un diğer alanları aynıdır ([language/08](../.desen/sdk/docs/language/08-document-editor.md) §9.5 madde 1). Adı olan bir örneğin root'unun identity'sine örneğin adı eklenir, örneğin `templates/selection-mark.dsn#selection-mark[frame]` ([language/08](../.desen/sdk/docs/language/08-document-editor.md) §6.2 madde 2).
- Trackpad'de pan iki parmakla, zoom pinch ile yapılır. Mouse'ta wheel dikey, shift+wheel yatay pan yapar; ctrl+wheel zoom yapar.
- Canvas editor'ün kendi yüzeyidir, tasarımın bir parçası değildir. Ama açılan package editor'ün kendisi olduğunda, tasarımdaki canvas (`stage`, `workspace`, `board`) sıradan thing'lerdir: Layers'ta listelenir, seçilir ve Properties'te gerçek satırlarını gösterir.

**Seçim** ([language/08](../.desen/sdk/docs/language/08-document-editor.md) §8.2 madde 3–5, §9.4)
- En çok bir şey seçilir: açık page'in bir canvas node'u ya da canvas node'u olmayan bir belge thing'i.
- Canvas'ta basılan nokta, üstten başlayarak kutusu noktayı içeren ilk görünür node'u bulur. Tasarımın `interaction.pointer.passthrough` değeri seçimi etkilemez; çalışma davranışları düzenleme çiziminde etkisizdir. Kutu yaklaşıktır: z sırası, kırpma ve dönüş hesaba girmez.
- İçteki instance'a basmak dış instance kökünü seçer; bağımsız kök adından veya Layers'tan seçilir. Parent seçiliyken child'a çift tıklama bir runtime kenarı içeri girer. Tek tıklama ve sürükleme parent seçimini korur. Slot fill'ler ve iç içe instance'lar aynı runtime hiyerarşisini izler; kaynak dosyada yazılmış olmak doğrudan seçim sağlamaz.
- Seçili bir canvas node'unun düzenlenen node'u onu tanımlayan belge thing'idir (`source`). Template içindeki bir node'un satırları template dosyasınındır.
- Page'in root thing'i adından veya Layers'tan seçilir; gövdesi yeni kök seçimi veya kök hover'ı üretmez. Seçili köke tekrar basmak seçimi korur; çift tıklamayla child’a girme kuralı saklıdır. Hiçbir node'a denk gelmeyen bir basış seçimi kaldırır; canvas'ın kendisi hiçbir zaman seçilmez.
- Bir örneğin node'una tıklamak onu o örnekte seçer; çerçeve sadece o node'un etrafındadır. Bütün örnekler aynı belge thing'lerinden çizildiği için düzenlenen node hangi örnekte seçilirse seçilsin aynıdır ([language/08](../.desen/sdk/docs/language/08-document-editor.md) §8.2 madde 4, §9.5 madde 4).

**Seçim işareti**
- Seçim `selection-mark` instance'ıdır: sıradan Thing mavi (`#0D99FF`), template tanımı ve instance içleri mor (`#9747FF`), çizgi düz ve 1 ekran pikselidir. Olağan hover 2 pikseldir; ikisi `outside` kullanır. Instance içinin hover'ı tutamaçsız 1 px kesikli mordur (3 px çizgi, 2 px boşluk, 1 px radius). Seçili iç Thing'in üzerine kesikli hover çizilmez. Seçili olmayan instance hover'ında doğrudan çocukların tamamı pasif kesikli çizilir; yalnız seçim bu çocuk çizgilerini açmaz. Boyutsuz node'un küçük karesi korunur. `instance-child` düz seçim, `instance-child-hover` kesikli hover örneğidir.
- Belge thing'inin çizimi olmadığı için çerçevesi yoktur.

**Thing ve örnek adları**
- Layers’taki Thing adına veya tuvaldeki kök adına çift tıklamak yerinde düzenlemeyi açar; adın tamamı seçilir. Enter veya başka yere tıklamak onaylar, Escape vazgeçirir. Boş ad değişiklik yapmaz; reddedilen ad Properties’teki ilgili Name veya Variant name satırında açıklanır. Ad düzenleme Add aracında Thing eklemez.
- Ortak Thing adı genel `rename` komutuyla değişir; referanslar ve seçilen instance kopyası korunur. Görünen ad bir çeşit adıysa yalnız o `structure.example` entry’si değiştirilir; diğer ifadeler korunur.
- Her bağımsız root’un sol üst köşesinin hemen üstünde bir ad vardır: adlandırılmış örnekte örnek adı, diğerlerinde kaynak Thing’in adı. Kök seçiliyken veya yalnız kendi adı hover olduğunda seçim kenarlığıyla aynı mavi veya mor; diğer durumlarda gri (`#6B6B6B`) ve 11 px görünür ([language/08](../.desen/sdk/docs/language/08-document-editor.md) §9.5 madde 3). Gövde veya child hover'ı kök adını renklendirmez. `example-name` template’i tıklanınca `press` olayı üretir; App’in instance’ı o çizimin kökünü seçer. Etiket katmanı scroller’ın `absolute` child’ıdır: yazı zoom’dan etkilenmez, üstündeki kaydırma ve zoom girdisi scroller’a ulaşır. Etiket açık belgenin Layers’ına eklenmez. Altındaki 4 px boşluk ve konumu geometry property’leriyle tanımlıdır; pan ve zoom sırasında kökü izler, yazı boyutu değişmez.

**Layers panel (sol, Pages'in altında)**
- Açık page'in üst düzey thing'lerini yazıldıkları sırada, her birinin child'larını girintili gösterir. Instance dalları bütün örnek ve kopyalarındaki runtime içlerini gösterir. Slot fill'ler her runtime kopyasında kendi yuvalarında bir kez görünür; kopyalar runtime sırasını izler. Page satırı ya da otomatik root satırı yoktur. Hiç thing yoksa Layers boştur.
- Bir instance'ın satırı template'inin adını adın yanında soluk gösterir, örneğin `select tool-button`. 31 Ekim kurucu kararıyla bu ikincil şablon adı tek satırda kalır; sığmazsa üç nokta gösterir. Katmanın kendi adı korunur. Onaylı değişiklik [0.5.4 yerel yayınıyla](publishing.md#31-ekim--72-dosyalı-yerel-teslim) normal pull üzerinden teslim edildi. Kaynak satırı hiçbir örnekte mount edilmiş node'u yoksa, runtime satırı kendi node'u mount edilmemişse soluktur.
- Page'deki her üst düzey thing tasarlanmış gerçek bir thing'dir: kendi layout'u, state'i ve mantığı vardır. Eski app'teki gibi canvas'ın kendisi değildir ([lessons.md](../.desen/sdk/docs/lessons.md)).
- Page'in kaynak ağacı, kaç örneği olursa olsun bir kez gösterilir. Kaynak satırı örnek ve ağaç sırasındaki ilk canvas node'unu mount edilmemiş olsa da seçer; node yoksa belge Thing'ini seçer (§8.2 madde 5). Instance içindeki runtime satırı, mount edilmemiş olsa da kendi node'unu seçer; aynı template'in başka instance'ındaki satır vurgulanmaz. Canvas node'u olmayan kaynak çocuklar soluk satır olarak kalır ve belge Thing'i olarak seçilebilir.
- Çocuğu olan bütün katman satırları açılıp kapanır; yapraklarda ok görünmez. Kapatma yalnız Layers görünümünü değiştirir. Canvas’tan bir iç Thing seçmek kapalı üst dallarını açar.
- Template çalışma alanında ortak tanımın altında her çeşit (`structure.example`) ayrı bir daldır. Çocuklu ilk dal açık başlar; diğer çocuklu dallar kapalıdır. Dalın içindeki satırlar ortak kaynak ağacını ve instance içlerini o örneğin runtime kimlikleriyle gösterir; yeni Thing yaratılmaz. Canvas’tan seçim ilgili dalı açar, o çizimin seçimini ve parametre bağlamını korur.
- `+ Variant`, seçili örneğin argument, state ve zorlanmış okumalarını kopyalar; `example-<n>` adı tek olacak şekilde seçilir. Ad ve değerler sağ panelden değiştirilir. Template’te örnek yoksa ilk düzenlenebilir örnek oluşturulur.
- Kaynak seçiminde kaynak satırı, runtime seçiminde tam o node'un satırı vurgulanır.
- Add seçiliyken satırın ad dışındaki gövdesine basmak o satırın thing'inin içine bir thing doğurur (`add`, `inside`). Canvas'ta çizilmeyen thing'lere, örneğin kapalı bir panelin içine, böyle eklenir. Yeni thing seçilir ve tool Select'e döner.

**Properties panel (sağ)**
- Bir template çeşidi seçilince `Variant values` bölümü onun adını, root parametrelerinin atamalarını, yazılmış state ve zorlanmış okuma değerlerini gösterir. Çocuk seçimi aynı çeşit bağlamını korur. Bir değeri düzenlemek yalnız o örneğin `structure.example` girişini değiştirir; yanlış tür ve çakışan ad genel checker ile reddedilir. Boş argument, atamayı kaldırır; template’in açıkça yazdığı default varsa ipucunda görünür.
- `Shared template properties` altındaki satırlar ortak Thing tanımını düzenler ve bütün örneklere/instance’lara yansır. Çeşit adı çalışma anında bir davranış tetiklemez: canlı davranış, mevcut parametre/state/readout ifadeleriyle kurulur. Hover örneğinin zorlanmış okuması yalnız canvas gösterimidir ([03 §6](../.desen/sdk/docs/language/03-things.md)).

- Ana property parentleri `property-group` accordion template’leriyle gruplanır. Thing seçilince grubun satırlarından en az biri yazılmışsa açık, hiçbirisi yazılmamışsa kapalı başlar. Kontrol değerin doğruluğuna değil atamanın varlığına bakar: `false`, `0` veya sonucu `none` olan yazılmış bir ifade de atamadır. Başlığa tıklamak açıklığı değiştirir ve belgeye hiçbir şey yazmaz. Aynı Thing’te elle seçilen açıklık korunur; başka Thing seçilince başlangıç açıklığı yeniden hesaplanır.
- Kapalı satırlar `existence.visible: false` ile yer kaplamaz ve girdi almaz; state’leri korunduğu için geçersiz taslak ve hata metni yeniden açıldığında kalır. Name ve kökün Canvas X/Y metadata alanları grupların önündedir. Template çalışma alanında accordion’un `closed` ve `open` örnekleri vardır.
- Giriş biçimleri [property-controls.md](property-controls.md)'de şemadan listelenir. Boolean ve sabit seçenekler satırdaki açılır seçiciden yazılır; sayı/birim ve renk alanları tür ipucu taşır, renk kodunun örneği gösterilir. Metin, ifade ve bileşik değer girişi korunur. Seçiciyi açmak hiçbir değer yazmaz; `Clear value` satırı kaldırır.
- Seçici ve renk örneği input’un kendi çocuklarıdır; alanın kenarlığı içinde hizalanır. Okun ayrı boyalı kutusu yoktur. Açılan listenin yazısı input’la aynı font ve boyuttadır; boolean ve sonlu seçenek örneklerinde tekrar alt etiketi yoktur.
- Seçim input’ta aynı karede görünür. Menü öğelerinin hover rengi sıradan `interaction.pointer.hovered` okumasından gelir. Renk önizlemesi `property-row/field/swatch` Thing’idir: boyası `appearance.fill.color` ile verilir; boş renk alanı boya üretmez. Tasarımcı mevcut input’larla bu Thing’i ve ifadelerini kurabilir. Template çalışma alanındaki `options-hover`, `color` ve `color-empty` örnekleri bu durumları gösterir.
- Sadece bir şey seçiliyken görünür.
- Panel `properties-panel` template'inin bir instance'ıdır. Başlık, Name satırı ve satırlar template'tedir. Satırları ve değerlerini app hesaplar ve instance'a argument olarak verir. Bir satırın istediği komutu ya da bekleyen key'i template kendi event'iyle yukarı iletir (`rename`, `edit`, `pending`); app'in instance'ı onları eskisi gibi işler ve komutları `run-command` ile çalıştırır.
- İlk satır Name'dir. Commit edilen ad thing'e `rename` uygular; seçim onu izler. Üst düzey thing adı page adından bağımsızdır. Screen rename manifest entry ve screen başvurularını, template rename instance başvurularını günceller. Boş metin hiçbir şey çalıştırmaz; ret nedeni satırın altında görünür.
- Düzenlenen thing bir instance'sa template'inin her parameter'ı için, parameter sırasıyla bir argument satırı `arguments` grubunda gelir. Etiketi parameter'ın adıdır ve yazılmış argument'ı gösterir; yazılmamış bir argument'ın kutusu boştur. Parameter'ı olmayan yazılmış bir argument'ın (D3009) da, silinebilsin diye, parameter'lardan sonra bir satırı vardır.
- Sonra `data.schema`'da değer atanabilen her property ana parent grubunda, ontology sırasıyla listelenir. Açık gruptaki her satır property'nin canonical key metnini ve düzenlenen node'da yazılmış satırın değerini canonical Desen metni olarak gösterir (`format-value`); ifadeler de metinleriyle görünür, örneğin `$pages as $item key $item.name`. Yazılmamış bir property'nin kutusu boştur. Hiçbir satır kaldırılmaz; kapalı grubun başlığıyla erişilir.
- Satırlar yazılabilir ([language/08](../.desen/sdk/docs/language/08-document-editor.md) §8.9 madde 3). Enter ya da input'tan çıkmak değeri commit eder: metin `check-value` ile kontrol edilir ve düzenlenen node'un satırına `set` edilir; boş metin ya da `none` satırı `remove` eder. `check-value` bir adın type'ının belirlediğini bilemez ve onu `run-command`'a bırakır ([language/05](../.desen/sdk/docs/language/05-expressions-types-functions.md) §15.9). Satırın hedefi düzenlenen thing'in identity'si, `@` ve `escape-identity` ile yazılmış key metnidir ([language/08](../.desen/sdk/docs/language/08-document-editor.md) §6.1). `check-value`'nun hatası ya da reddedilen komutun nedeni satırın altında görünür ve hiçbir şey yazılmaz; metin, başka bir thing gösterilene kadar input'ta kalır.
- Bir instance'ın içindeki thing'in satırları template dosyasınındır; onu düzenlemek template'in bütün instance'larını değiştirir (§8.2 madde 4).
- Keyed her path'in (`events.on`, `logic.when`, filter argument'ı olan event'ler) bir key satırı vardır: etiketi path ve key biçimidir, örneğin `events.on.<custom-event>`, ve input'u sadece key kısmını alır, örneğin `.press` ya da `($open, changes)` ([language/schema/00](../.desen/sdk/docs/language/schema/00-model.md) §17 madde 3). Key satırının commit'i `parse-key` ile okunur. Parse hatası, key biçimi gibi başlamayan bir metin ya da thing'de zaten bulunan bir key (D0106) key satırının altında görünür; aksi halde key satırının input'u temizlenir ve canonical key'le etiketli, boş bir bekleyen satır açılır. Key'in geri kalan biçimi (örneğin `events.on`'un tek bir event adı alması) bekleyen satırın değeri commit edilince `check-value` ile kontrol edilir. Bekleyen satır belgeye yazılmaz; bir değer commit ettiğinde üyeyi `set` eder ve sıradan bir satır olur. Seçim thing'den ayrılınca bekleyen satırlar düşer; thing'in identity'si değişince, örneğin yeniden adlandırılınca da düşerler.
- Bir keyed path'in yazılmış üyeleri canonical key'leriyle etiketli sıradan satırlardır (`events.on.press`, `logic.when($source, changes)`); path'in bekleyen satırlarından ve key satırından önce gelirler. Bir üyenin key'i düzenlenmez: onu temizleyip yeni key'i key satırından eklemek gerekir.
- Bütün satırlar key metinleriyle eşlenir; seçim değişince aynı key'in satırı yerinde kalır.
- Bu aşamada salt okunur satır yoktur; `property-row`'un `read-only` örneği o hali gösterir.

**Kontrol yapısı**

App tasarımında kontrolün gövdesi ile metni ayrı Thing’lerdir. Gövde dolgu, kenarlık ve etkileşimi; child metin ise yazı özelliklerini taşır. Metin girişinde çerçeve parent’tır; `input.value`, metin biçimi ve commit davranışı child `text` Thing’indedir. Salt metin başlıkları ve açıklamalar metin Thing’i olarak kalır. Bu bir App tasarım pratiğidir; dil başka geçerli Thing kompozisyonlarını yasaklamaz.

**Toolbar**
- Canvas’ın orta altında `toolbar` instance’ı durur. İçindeki Add/Select seçimi template’te kurulur; `$tool` hücresi `bind` ile Screen’e bağlanır. Açılışta Select seçilidir. Delete, host’a silme isteği gönderir; belge komutunu çalışan editör yürütür. Üç düğme de `tool-button` instance’ıdır.
- Add, tıklanan thing'in içine veya page'in üst düzey listesine satırsız bir thing ekler. Select tıklananı seçer.
- Delete seçili thing'i siler; üst düzey thing de silinebilir. Son thing'i silmek page'i silmez. Seçim yokken düğme kapalıdır. Page silmek Pages panelinin ayrı eylemidir.
- Delete butonu Desen App sürüm 1'de kalır. Çalışma alanındaki Delete/Backspace ile aynı `delete-selection` event'ini gönderir.

## Ürün ölçütü ve kanıt durumu

Ürün ilkesi iki beklentiyi korur; aşağıdaki açıklama testlerin bugün neyi kanıtladığından ayrı okunur:
1. **Aynı genel altyapıyla kurulabilir.** Tasarımcı App kontrollerini, agent genel authoring API/CLI hattını kullanarak App'i veya daha gelişmiş bir ürünü kurabilmelidir. İkisi aynı native tür, seçenek, checker ve atomik komut modelini kullanır. Agent App arayüzünü sürmez; kayıtlı tasarım revision korumalı Save → Publish → pull ile teslim edilir.
2. **Okunur.** Editor'ün arayüzü editor'de açıldığında Figma canvas'ında çizilmiş bir tasarım kadar kolay okunur: durumları olan her template çalışma alanı onları adlarıyla yan yana gösterir, seçim çerçevesi dahil tekrar eden her parça bir template'tir ve Layers her instance'ın template'ini gösterir, hiçbir örneğin çizmediğini soluk gösterir.

Durum:
- App’in kendi arayüzüyle tam kendini baştan kurduğu test hattı 16 Ekim’de kurucu kararıyla kaldırıldı. (1) ürün hedefidir; mevcut kapı artık bunun tam otomatik kanıtını üretmez. Genel authoring ve küçük paket kurma testleri ayrı işlev kapsamıdır; kaldırılan hat geri getirilmez.
- App'in hız ölçümleri 16 Ekim'den beri takip edilmez: App, Desen ile yapılmış bir uygulamadır, Desen mimarisinin ölçüsü değildir. Mimari ölçümler [testler rehberinde](../.desen/sdk/docs/tests.md) anlatılır.
- Ortak `editor-workspace` template'inin `in-use` örneği seçim çerçevesini ve seçili Thing'in Properties panelini de gösterir.
- (2) kurucunun gözden geçirmesini bekler.

## Neyi kanıtlar

- Dil, checker, headless runtime, layout, text input, CPU renderer ve bir shell'in birlikte çalıştığını.
- Bir thing'in sadece property'lerle her şeye dönüşebildiğini.
- Editor'ün Desen'le yazılabileceğini: tasarımcı hesabındaki App projesini açar, App tasarımın gerçek kaynağını çizer ve onu genel editor komutlarıyla düzenler. Bu ilk sürüm, tasarımcılara verilecek aynı ürünün başlangıcıdır.
- Panelin `data.schema`'dan kendini kurduğunu, yani ontology büyüdükçe editor'ün kendiliğinden büyüdüğünü.
- Kendi içinde yapılabilirlik hedefi korunur; tam self-rebuild testinin eski başarıları bugünkü kaynak için yeniden çalıştırılmış kanıt değildir.

## İlk taban ve bugünkü kalanlar

İlk sürümün başlangıcında kayıt ve backend yoktu. Bunlar aynı ürüne eklendi ve artık [hesaplar](accounts.md) kapsamındadır. Aşağıdakiler halen ayrı hedeflerdir:
- `run-command`'ın `undo` ve `redo` komutları; App'in geri alma işlemi genel state history kullanır.
- Marquee, çoklu seçim.
- Bütün gramer birleşimleri için kodsuz tamamlama ve kalan uygulama kısayolları. Genel typed kurucu, Boolean/sonlu değer menüleri ve RGBA renk seçici mevcut tabandadır; sınırsız gramer kabulü değildir.
- Canvas'ta açılışta sığdırma.
- Canvas'ta editor'ün kullanmadığı görsel satırların çizimi: bu satırlar okunur ama görsel etkisi yoktur ([engine-scope.md](../.desen/sdk/docs/engine-scope.md)).
- Fiziksel platform ve yardımsız insan kabulü. Mevcut Run selected root preview yolu yukarıda tanımlıdır; canvas düzenleme çizimi davranış çalıştırmaz.

## Ortam

Web, macOS ve iOS shell’leri aynı genel motoru kullanır. Geliştirme, gerçek platform ve fiziksel insan kabulünün sınırları [platform kararındadır](../.desen/sdk/docs/decisions/native-shell-publication.md); birinin geçmesi diğerinin tam kabulü değildir.

## Engine önkoşulları

- `data.schema` eksiksiz olmalı; panel ondan üretiliyor.
- Desen'in function library'si şunları içermeli: bir değerin metnini parse etmek, bir değeri canonical metne çevirmek ve bir değeri bir property'nin type'ına göre kontrol etmek.
- `uid()` her açılışta farklı bir başlangıç değeri almalı; yeni thing'ler açılan package'ın mevcut thing'leriyle aynı kimliği almamalıdır.
- Sağ panelde yüzlerce satır var. Seçim değişince satırlar mount'lu kalır.
- Tasarımın kendi belgesini okuması (`data.package.files`, `parse-package`), bir page'i hiç davranış çalıştırmadan açması (`expand`, `examples`), belgeyi editor komutlarıyla düzenlemesi (`run-command`, `escape-identity`) ve yeni bir projeyi kontrol etmesi (`check`).
- Sıfır dependency ile text input (caret, selection, IME) yazmak Desen App’in en büyük mühendislik parçası.

## Desen diliyle yazılmış hali

Desen App, [apps/desen-app/desen.package/](../desen.package) klasöründe language 1 ile yazılmış gerçek bir package'tır ve engine'in ilk kabul testidir. Sürüm 1 tabanında contract üyesi ve `bindings.json` yoktu; güncel App bunları kayıt/yayın akışında kullanır. İlk engine alt kümesi [engine-scope.md](../.desen/sdk/docs/engine-scope.md)'dedir.

- [package.dsn](../desen.package/package.dsn): manifest; güncel App’in giriş Page’i `login`’dir. `projects`, hesaplı `playground` ve oturumsuz `demo` ayrı Page’lerdir.
- [pages/playground.dsn](../desen.package/pages/playground.dsn): hesaplı projenin açılması, kaydı, geçmişi ve yayını; ortak editörü instance eder ve proje kontrollerini slot’una verir.
- [templates/editor-workspace.dsn](../desen.package/templates/editor-workspace.dsn): belge, oturum geri alma, Pages, Templates, Layers, canvas, toolbar ve Properties. Hesaplı editör ve demo aynı template’i kullanır; `empty` ve `in-use` örnekleri vardır.
- [templates/node-view.dsn](../desen.package/templates/node-view.dsn): bir canvas node'unu 08 §9.3'teki gibi düzenleme modunda çizer (`structure.spread` ve recursion); kendi çalışma alanı için bir example'ı vardır.
- [templates/tool-button.dsn](../desen.package/templates/tool-button.dsn): gövde ve child `label` Thing’inden oluşan buton. `inactive`, `active`, `disabled` örneklerinde metin `Button`’dır; instance `label` argument’ıyla kendi metnini verir. `enabled` kapalılığı, `active` seçimi belirler.
- [templates/toolbar.dsn](../desen.package/templates/toolbar.dsn): Add/Select seçimi ve Delete isteği; `select`, `add`, `deletable` örnekleri. Screen bu template’i instance eder.
- [templates/project-new.dsn](../desen.package/templates/project-new.dsn): yeni proje kimliği, Create project ve Cancel; `ready` ve `invalid` örnekleri. Yerel taslağı tutar, oluşturma veya kapatma isteğini host'a iletir.
- [templates/page-item.dsn](../desen.package/templates/page-item.dsn): Pages veya Templates listesinin kısa adı, çift tıklamayla ad input’u, ret açıklaması ve açık çalışma alanını silen "×". `page`, `current` ve silmeyi bir kez daha soran `deleting` örnekleri vardır.
- [templates/example-editor.dsn](../desen.package/templates/example-editor.dsn): seçilen çeşidin değerleri için `property-row` instance’ları; mevcut `expr`, `get`, `set` komutu ile kaynak ifadeleri koruyarak bir örneği düzenler. Parametre ve hover örnekleri kendi çalışma alanında görünür.
- [templates/layer-row.dsn](../desen.package/templates/layer-row.dsn): Layers ağacının bir satırı: thing'in adı, instance'sa template'inin soluk adı. `thing`, `selected`, `nested`, `instance`, soluk `undrawn` ve çeşit dalı için `collapsed`/`expanded` örnekleri vardır.
- [templates/selection-mark.dsn](../desen.package/templates/selection-mark.dsn): seçim ve tutamaçsız hover kenarlığı; `frame`, `hover`, `point`, `template`, `instance`, `instance-child`, `instance-child-hover` çeşitleri. Renk `color`, çizgi türü `strokeStyle`, köşe radius'u `strokeRadius`, tutamaç görünümü `handles`, kalınlık `strokeWidth`, kamera ölçeği `pixelScale` argument’ıdır. `target`, çizilen Thing’in dönüşümünü takip ettirir; ayrıca açık `box` ve `pose` kullanılabilir.
- [templates/example-name.dsn](../desen.package/templates/example-name.dsn): canvas'ta adı olan bir örneğin root'unun üstündeki adı.
- [templates/property-row.dsn](../desen.package/templates/property-row.dsn): Properties panel'inin bir satırı: key metni, tek satırlık input ve hata metni. Commit edilen değeri kontrol eder ve yazacak `set` ya da `remove` komutunu ister. Name satırı da bu template'tir ve `rename` ister; key satırı da bu template'tir ve bir bekleyen satır ister. Mount olurken bir ret alan satır o reddi tutar; çizilen bir panel reddedilen satırını böyle gösterir. `written`, `empty`, `read-only`, `invalid` (`check-value`'nun mesajıyla), `refused` (`run-command`'ın nedeniyle), `name`, `key`, `boolean`, `options`, `options-hover`, `color` ve `color-empty` örnekleri vardır.
- [templates/properties-panel.dsn](../desen.package/templates/properties-panel.dsn): Properties panel'i: başlık, Name ve kanvas konumu satırları, ana parentlerin `property-group` instance’ları. Grupların içindeki satırlar `property-row` instance’larıdır. İstenen komutları `rename`, `edit` ve `pending` event'leriyle host'a iletir. Tek örneği `selected`'dır: örnek projenin `featured` kartı seçiliyken editor'ün başlangıçta gösterdiği açık ve kapalı gruplar, reddedilen bir satır dahil.
- [templates/property-group.dsn](../desen.package/templates/property-group.dsn): Ana parent başlığı, açık/kapalı state’i ve grubun `property-row` instance’ları. Satırların komutlarını panelin mevcut event’lerine iletir. `closed` ve `open` örnekleri aynı tasarımda görünür.

## Nasıl çalıştırılır

Önce uygulamanın kendi köküne geç ve [README](../README.md)'deki kilitli SDK kurulumunu tamamla. Aşağıdaki komutlar `apps/desen-app/` workspace'inden çalıştırılır; üst checkout gerekmez:

```sh
sh scripts/web.sh
```

Başlatıcı genel web shell/runtime'ı derler ve yayımlanmış tüketici paketini, hesap API'sini ve registry'yi [http://127.0.0.1:8000/](http://127.0.0.1:8000/) adresinde sunar. Düzenlenebilir storage projesi doğrudan çalışan programın kaynak klasörü değildir. Tasarım değişikliği gerçek Save → Publish → normal pull zincirinden gelir.

Kendi tasarımını düzenlemek için girişten sonra hesaptaki App projesini seç. Open project dışarıdan kaynak içe almak içindir; tüketici paketini bu yolla açmak asıl projenin geçmişini taşımaz ve yeni hesap projesi oluşturur.

```sh
desen check desen.package --bindings bindings.json
cargo test -p desen-app-tests --test app_web
sh scripts/macos.sh
```

`desen` kurulmuş bağımsız CLI'dır; ürün geliştirme kapısı gerekirse kilitli CLI'ı kendi `target/` alanında derler. Uygulamanın kapısı yine bu dizinde `sh scripts/check.sh`, test ayrımları [App test rehberi](tests.md)'dir. Rust/toolchain ve Python hazırlık araçları geliştirme gereksinimidir; yayımlanmış bağımsız CLI kullanıcısının bunları kurması gerekmez.

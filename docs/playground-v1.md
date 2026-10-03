# Playground sürüm 1: Playground

Son güncelleme: 2026-09-29

İlk Playground sürümü, tamamen Desen diliyle yazılmış bir playground'dur: bir infinite canvas, bir toolbar, Project, Pages ve Layers panelleri ve bir Properties paneli. Amaç gerçek bir ürün tasarlamak değil, mimarinin uçtan uca çalıştığını görmek:
- thing'lerin sadece property'lerle her şeye dönüşebildiğini,
- engine'in bunu çalıştırdığını,
- editor'ün kendisinin de Desen'le yazıldığını.

Bu aşamada playground kendi package'ını açan ve onu düzenleyen bir editördür: açılışta kendi tasarımını gösterir; Pages page ekler ve siler, Add tool'u thing ekler, Delete thing siler, Name satırı yeniden adlandırır, Properties satırları argument'ları ve satırları, key'li olanlar dahil, yazar ve siler. Gösterilen her şey gerçektir: engine onu package'ın kendi dosyalarından çizer; elle yapılmış bir kopya, ekran görüntüsü ya da özel durum yoktur. Project paneli yeni bir proje başlatır. Bunun dışında her değişiklik bir editor komutudur ([language/08](language/08-document-editor.md) §8.3) ve dilin `run-command` function'ıyla çalışır. Kaydetme ve publish henüz yoktur: değişiklikler sadece çalışan editörün belleğindedir ve sayfa yenilenince kaybolur. Başka projeleri açmak sonra gelir.

UX'e odaklanılmaz; önce çalıştığı görülür, UX sonra iyileştirilir.

## Ekran

```
┌──────────────────────┬──────────────────────────────────┬────────────────┐
│ Pages  +Screen +Tem… │                                  │ Properties     │
│ templates/layer-row… │                                  │ Name   [name]  │
│ screens/playground… ×│   canvas: açık page'in çizimi    │ path   [value] │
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
- Uygulamanın tanımladığı hiçbir keyboard shortcut yoktur; her işlem pointer ile yapılır. Engine'in evrensel davranışları shortcut sayılmaz: metin seçmek, Tab ile focus değiştirmek, input içinde kopyalamak ve tümünü seçmek, platformun scroll ve zoom gesture'ları ([decisions.md](decisions.md) #15).
- Modal, dialog, ayrı pencere, toggle ve dropdown yoktur.
- Tasarımcının Desen dilini görmemesi ilkesi geçerlidir. Playground’da değerlerin Desen yazımıyla gösterilmesi geçicidir; tasarımcı dostu arayüz sonra gelecek.
- Backend yoktur, contract boştur.
- Editor hiçbir şey saklamaz. Belge (`$document`) sıradan bir `state.local`'dır ve `state.persistence`'ı yoktur; yeniden açılış package'ı dosyalarından yeniden açar. Bunun için ayrı bir kod yoktur. Kaydetme ve publish sonraki aşamalardır.
- Çalışan editor yüklediği programı çalıştırır. Açık projeyi düzenlemek onun verisini değiştirir, kendisini değiştirmez ([decisions.md](decisions.md) #9); kendi package'ı açıkken de böyledir.

**Açılış**
- Proje açmak çalışan editor'ün yaptığı bir iştir, tasarımın bir özelliği değildir. Bugün çalışan playground açılışta kendi package'ını açar: `lifecycle.mount`'ta `$document`'a `parse-package(self.data.package.files).document`'ı yazar ([language/05](language/05-expressions-types-functions.md) §15.9). O ana kadar `$document` boş bir package'tır. Başka projeler ileride bir Open Project özelliğiyle açılacak.
- New project, kutudaki kimlikle boş bir app başlatır: `package.dsn` ve boş `screens/screen-1.dsn` ([language/08](language/08-document-editor.md) §8.11). Kayıt yoktur; sayfayı yenilemek editor'ün kendi package'ını yeniden açar.
- Kurucu açılışta şunu görür: solda Project paneli, package'ın dokuz page'i ve açık page'in katmanları; ortada canvas'ta editor'ün kendi tasarımı, yani aynı sidebar, aynı paneller ve aynı toolbar, iki örneğiyle: `empty` ve yanında `in-use`; sağda henüz hiçbir şey, çünkü seçim yoktur.
- Açılışta manifest'in `entry` screen'i açıktır; entry yoksa ada göre ilk page, page yoksa hiçbiri ([language/08](language/08-document-editor.md) §8.2 madde 2).
- Canvas'ta hiçbir şey çalışmaz ([language/08](language/08-document-editor.md) §9.1 madde 3), bu yüzden canvas'ta çizilen editor proje açmaz: `empty` örneğinde Pages ve Layers panelleri de canvas'ı da boştur. `in-use` örneğinin state'i küçük bir örnek proje (bir `home` screen'i ve bir `card` template'i) tutar; çizilen editor Pages'te ve Layers'ta onu, canvas'ında `home`'u gösterir. Şimdilik hiçbir şey seçili değildir ve Properties paneli çizilmez, çünkü seçimle çizilen panel editörü zamanlama kapılarının ötesine yavaşlatıyordu; seçili hal, her scroller ekran dışını ayıklayınca ([performance.md](performance.md) yol haritası, adım 4) geri gelir. Panelin tasarımı kendi page'inde, `properties-panel`'in `selected` örneğinde görünür. Bu bir sunumdur, bir eylem değildir: hiçbir şey çalışmaz ve hiçbir şey açılmaz ([language/03](language/03-things.md) §6 madde 8). Örnek proje editor'ün kendi package'ı değildir, bu yüzden çizim kendini tekrar etmez. Çizilen tasarım hiçbir package dosyası okumadığı için proje açan statik bir değer de canvas'ta proje açmaz. İçinde proje açabilecek tek şey canlı çalışan bir önizlemedir ([language/08](language/08-document-editor.md) §10); o bu aşamada yoktur.

**Düzenleme** ([language/08](language/08-document-editor.md) §8.1 madde 1, §8.3–§8.4)
- Editor belgeyi, proje açmak ve yeni proje başlatmak dışında ([language/08](language/08-document-editor.md) §8.11), sadece komutlarla değiştirir: `run-command(document, command, selection, page)` komutu uygular ve sonraki belgeyi, açık page'i, komutun bıraktığı seçimi ya da reddin nedenini döndürür ([language/05](language/05-expressions-types-functions.md) §15.9). Belgeyi elle yazmak yoktur; geçerlilik, yer, canonical sıra ve normal form komutlarındır.
- Reddedilen bir komut hiçbir şeyi değiştirmez.
- Her komuttan sonra canvas, Layers ve Properties yeni belgeyi gösterir. Seçili canvas node'u hâlâ düzenlenen thing'den çiziliyorsa seçili kalır; yoksa o thing'in ilk canvas node'u, o da yoksa thing'in kendisi seçilir (§8.2 madde 5).
- Bu aşamada kullanılan komutlar `add`, `set`, `remove`, `create`, `rename` ve `delete`'tir. Taşımak, undo ve redo yoktur.

**Project panel (sol üst)**
- Başlığın yanında **New project** butonu, altında `Package` adlı tek satırlık bir input vardır. Input'un başlangıç değeri `desen/project-1`'dir.
- New project input'taki kimlikle ([language/02](language/02-package.md) §5.2) en küçük app'i kurar: `package.dsn` (`version: "0.0.0"`, `engine: "1.0"`, `entry: screen-1`) ve `thing screen-1` yazan `screens/screen-1.dsn`. Dosyalar `parse-package` ile okunur ve `check` ile kontrol edilir ([language/05](language/05-expressions-types-functions.md) §15.9).
- Hata yoksa `$document` yeni belge olur; açılış page'i, yani `screen-1` açılır ve seçim kalkar. Açık projenin değişiklikleri kaybolur. Bu bir komut değil, çalışan editor'ün bir eylemidir ([language/08](language/08-document-editor.md) §8.11).
- Parse ya da check hatası varsa hiçbir şey değişmez ve ilk hata input'un altında görünür; örneğin büyük harfli bir kimlikte D6103. Başka bir kimlik olarak okunan metin de, örneğin arkasında bir yorum olan, reddedilir.

**Pages panel**
- Package'ın her screen'i ve her template'i bir page'dir ve dosyasıyla adlandırılır: `screens/playground.dsn`, `templates/node-view.dsn`. Page'ler ada göre sıralanır ([language/08](language/08-document-editor.md) §8.2 madde 1, §8.5 `open.page`).
- Açık page'in satırı vurgulanır.
- Bir satıra tıklamak o page'i açar ve seçimi kaldırır (`open`, §8.3).
- Page projenin bir birimidir, bir thing değildir: seçilmez ve canvas'ta bir thing olarak görünmez.
- Başlık satırındaki + Screen ve + Template yeni bir page'i engine'in adıyla doğurur ve açar (`create`); seçim kalkar. Page'i yeniden adlandırmak root'unu Name satırından yeniden adlandırmaktır.
- Açık page'in satırında bir "×" vardır. Geri alma olmadığı için ilk tıklama onu kırmızı bir "Delete"e çevirir ve bir kez daha sorar; ikinci tıklama page'i siler (`delete`, page'in dosyasıyla). Sonra `run-command`'ın bıraktığı page açılır: açık page silindiği için açılış page'i ([language/08](language/08-document-editor.md) §8.2 madde 2). Seçim kalkar. Başka bir page açmak soruyu düşürür. Son page silinemez. Entry screen de silinebilir; o zaman `entry` hiçbir screen'i adlandırmaz, bu bir belge hatasıdır ve açılış page'i ada göre ilk page olur.

**Canvas**
- Sonsuzdur ve açık page'i çizer: `expand(document, page, scope)` sayfanın ağacını hesaplar, 08 §9.3'teki `node-view` template'i onu çizer ([language/08](language/08-document-editor.md) §9).
- Page'in her örneği ayrı çizilir: root'lar örnek sırasıyla soldan sağa, üstleri hizalı, aralarında 80 px boşlukla, canvas'ın başından 40 px içeride dizilir; aralarında ve çevrelerinde editöre ait kutu yoktur ([language/08](language/08-document-editor.md) §9.5). Yerleşim geçicidir. `absolute` ya da `fixed` bir root sıradan dizilişin dışında kalır, bu yüzden örnekleri üst üste çizilir; `geometry.position.x`/`.y`'si olan bir root yerinden kayar ama komşularını itmez. Playground'da böyle bir root yoktur. Örneği olmayan ya da record biçiminde örneği olan bir root bir kez çizilir. Root da bir thing'dir: tıklanarak ya da Layers'tan seçilir ve Properties'te satırlarını gösterir. Kendi `interaction.pointer.passthrough`'u true olan bir root, `selection-mark` gibi, sadece Layers'tan seçilir.
- Uydurma bir ekran boyutu yoktur. Root'un kendi boyut satırları uygulanır: `fill` bir root canvas'ın content box'ını sıradan scroller kuralıyla doldurur; kendi boyutu `fill` değilse olduğu gibi kalır; bir template'in root'u kendi boyutundadır ([language/08](language/08-document-editor.md) §9.3 madde 6). Board'un boyut satırı yoktur. Canvas iki eksende de kaydırıldığı için `fill` bir root her örnekte content box'ın hem genişliğini hem yüksekliğini alır; örnekleri yan yana dizildiğinden ikincisi pencerenin sağ kenarının ötesinde başlar ve canvas kaydırılınca görünür.
- Editor canvas'ın content box'ını `@workspace.geometry.space.content(local)` ile okur ve boyutunu `expand`'e viewport olarak verir; böylece çizilen screen çizildiği boyutu okur. Pencere değişince kutu, root ve çizim aynı karede izler. Bu viewport bir kutu içindir, cihazın safe-area inset'lerini taşımaz.
- Canvas sadece çizimin okuduğu environment alanlarına bağlıdır: Properties'te yazmaya başlamak (klavyeye geçiş) canvas'ı yeniden açmaz.
- Canvas düzenleme modunda çizer: thing'ler property'lerine göre görünür, ifadeleri değerlendirilir ama hiçbir davranışları çalışmaz. Tasarımın property'leri editor'ün kendi arayüzünü etkilemez.
- **Add.** Add seçiliyken canvas'a tıklamak bir thing doğurur (`add`): tıklanan node'un thing'i açık page'in dosyasında yazılmışsa onun içine (`inside`), değilse page'in root'una (`area`). `add` tek komuttur ve satır yazmaz: yeni thing'in konumu, boyutu ya da başka bir satırı yoktur ([language/08](language/08-document-editor.md) §8.3 `add`). Yeni thing Layers'taki gibi seçilir ve tool Select'e döner. Reddedilen bir `add` hiçbir şey yapmaz.
- Scope açık page'in kendi değerleridir: state'lerin default'ları, sample'lar, canvas'ın content box'ı viewport olarak, environment'ın geri kalanı için editor'ün çalıştığı cihazınki ([language/08](language/08-document-editor.md) §9.1 madde 3), editor'ün açıldığı an ve seed 0. Başka bir değer uydurulmaz.
- Her örnek için bir `expand` çağrılır: `examples(document, page)`'in her elemanı `scope.example` olur, scope'un geri kalanı bütün örneklerde aynıdır ([language/08](language/08-document-editor.md) §9.5 madde 1). Adı olan bir örneğin root'unun identity'sine örneğin adı eklenir, örneğin `templates/selection-mark.dsn#selection-mark[frame]` ([language/08](language/08-document-editor.md) §6.2 madde 2).
- Trackpad'de pan iki parmakla, zoom pinch ile yapılır. Mouse'ta wheel dikey, shift+wheel yatay pan yapar; ctrl+wheel zoom yapar.
- Canvas editor'ün kendi yüzeyidir, tasarımın bir parçası değildir. Ama açılan package editor'ün kendisi olduğunda, tasarımdaki canvas (`stage`, `workspace`, `board`) sıradan thing'lerdir: Layers'ta listelenir, seçilir ve Properties'te gerçek satırlarını gösterir.

**Seçim** ([language/08](language/08-document-editor.md) §8.2 madde 3–5, §9.4)
- En çok bir şey seçilir: açık page'in bir canvas node'u ya da canvas node'u olmayan bir belge thing'i.
- Canvas'ta tıklanan nokta, üstten başlayarak kutusu noktayı içeren ilk görünür node'u bulur. Tasarımın kendi `interaction.pointer.passthrough`'u true olan node'lar atlanır, çünkü çalışan uygulamada da girdiyi altlarına geçirirler; child'ları yine seçilir. Bu yüzden çizilen editor'ün overlay'i altındaki canvas'ı örtmez. Kutu yaklaşıktır: z sırası, kırpma ve dönüş hesaba girmez.
- Bir instance'a tıklamak onun root'unu seçer; seçili instance'a tekrar tıklamak içine bir kat girer. Girilen kapsamın dışına tıklamak en üst seviyeye döner. Fill thing'ler page dosyasında yazıldıkları için doğrudan seçilir.
- Seçili bir canvas node'unun düzenlenen node'u onu tanımlayan belge thing'idir (`source`). Template içindeki bir node'un satırları template dosyasınındır.
- Page'in root thing'i de seçilebilir bir thing'dir. Hiçbir node'a denk gelmeyen bir tıklama seçimi kaldırır; canvas'ın kendisi hiçbir zaman seçilmez.
- Bir örneğin node'una tıklamak onu o örnekte seçer; çerçeve sadece o node'un etrafındadır. Bütün örnekler aynı belge thing'lerinden çizildiği için düzenlenen node hangi örnekte seçilirse seçilsin aynıdır ([language/08](language/08-document-editor.md) §8.2 madde 4, §9.5 madde 4).

**Seçim işareti**
- Seçili canvas node'unun etrafında editor bir çerçeve çizer. Çerçeve `selection-mark` template'inin bir instance'ıdır: overlay'deki `selection`; sadece bir canvas node'u seçiliyken mount edilir ve girdiyi altına geçirir. Boyutu olmayan bir node'da bulunduğu noktada küçük bir kare çizilir. Template'in page'inde `frame` ve `point` örnekleri görünür.
- Belge thing'inin çizimi olmadığı için çerçevesi yoktur.

**Örnek adları**
- Adı olan her örneğin adı, Figma'daki frame başlıkları gibi, root'unun sol üst köşesinin hemen üstünde, soluk gri ve 11 px görünür ([language/08](language/08-document-editor.md) §9.5 madde 3). Ad `example-name` template'inin bir instance'ıdır: overlay'deki `name`, adı olan her örnek için bir tane. Template adın altında 4 px boşluk bırakır; yeri root'un çizildiği kutudan ve overlay'in content box'ından geometry readout'larıyla okunur; ad overlay'in sol altına hizalı olduğu için alt kenarıyla yerleşir, kendi yüksekliğini okumaz; canvas kaydırılınca ve zoom yapılınca root'u izler, kendi boyutu değişmez.
- Seçim çerçevesi gibi editor'ün bir işaretidir: girdiyi altına geçirir, bu yüzden ona tıklamak altında çizilen node'u seçer, altında bir şey yoksa seçimi kaldırır. Açık page'in bir thing'i değildir; o page'in Layers'ında ve Properties'inde görünmez, root'un yerleşimini ve boyutunu değiştirmez.
- Record biçimindeki bir örneğin ve örneği olmayan bir root'un adı görünmez.

**Layers panel (sol, Pages'in altında)**
- Açık page dosyasının belge ağacını olduğu gibi gösterir: önce page'in root thing'i (örneğin `screens/playground.dsn`'deki `thing playground`), sonra child'ları bir kademe içeride. Satırda thing'in adı görünür ([language/08](language/08-document-editor.md) §9.4 madde 4).
- Bir instance'ın satırı template'inin adını adın yanında soluk gösterir, örneğin `select tool-button`. Page'in hiçbir örneğinin mount edilmiş bir node'unu çizmediği thing'in satırı soluktur; Figma gizli katmanları böyle gösterir. Bir thing herhangi bir örnek onu çiziyorsa çizilmiş sayılır.
- Page'in root thing'i tasarlanmış gerçek bir thing'dir: kendi layout'u, state'i ve mantığı vardır. Eski playground'daki gibi canvas'ın kendisi değildir ([lessons.md](lessons.md)).
- Ağaç, page'in kaç örneği olursa olsun bir kez gösterilir. Bir satıra tıklamak o thing'in açık page'deki ilk canvas node'unu, yani onu çizen ilk örnekteki node'unu, yoksa belge thing'ini seçer (§8.2 madde 5). Örneğin kapalı bir panelin içindekiler canvas'ta çizilmez; onlar buradan belge thing'i olarak seçilir.
- Seçimin kaynağı olan satır vurgulanır.
- Add seçiliyken bir satıra basmak o satırın thing'inin içine bir thing doğurur (`add`, `inside`). Canvas'ta çizilmeyen thing'lere, örneğin kapalı bir panelin içine, böyle eklenir. Yeni thing seçilir ve tool Select'e döner.

**Properties panel (sağ)**
- Sadece bir şey seçiliyken görünür.
- Panel `properties-panel` template'inin bir instance'ıdır. Başlık, Name satırı ve satırlar template'tedir. Satırları ve değerlerini playground hesaplar ve instance'a argument olarak verir. Bir satırın istediği komutu ya da bekleyen key'i template kendi event'iyle yukarı iletir (`rename`, `edit`, `pending`); playground'un instance'ı onları eskisi gibi işler ve komutları `run-command` ile çalıştırır.
- İlk satır Name'dir: düzenlenen thing'in adını olduğu gibi gösterir. Commit edilen ad `rename` olur ve seçim thing'i yeni adıyla izler. Page'in root'unu yeniden adlandırmak page'i yeniden adlandırır, çünkü root'un adı dosyanın adıdır ([language/08](language/08-document-editor.md) §8.10 madde 5); page açık kalır. Entry screen'i yeniden adlandırmak manifest'in `entry`'sini de yazar. Boş metin hiçbir şey çalıştırmaz. Reddedilen bir adın nedeni satırın altında görünür.
- Name'den sonra, düzenlenen thing bir instance'sa template'inin her parameter'ı için, parameter sırasıyla bir argument satırı gelir. Etiketi parameter'ın adıdır ve yazılmış argument'ı gösterir; yazılmamış bir argument'ın kutusu boştur. Parameter'ı olmayan yazılmış bir argument'ın (D3009) da, silinebilsin diye, parameter'lardan sonra bir satırı vardır.
- Sonra `data.schema`'da değer atanabilen her property'yi ontology sırasıyla listeler. Her satır property'nin canonical key metnini ve düzenlenen node'da yazılmış satırın değerini canonical Desen metni olarak gösterir (`format-value`); ifadeler de metinleriyle görünür, örneğin `$pages as $item key $item.name`. Yazılmamış bir property'nin kutusu boştur.
- Satırlar yazılabilir ([language/08](language/08-document-editor.md) §8.9 madde 3). Enter ya da input'tan çıkmak değeri commit eder: metin `check-value` ile kontrol edilir ve düzenlenen node'un satırına `set` edilir; boş metin ya da `none` satırı `remove` eder. `check-value` bir adın type'ının belirlediğini bilemez ve onu `run-command`'a bırakır ([language/05](language/05-expressions-types-functions.md) §15.9). Satırın hedefi düzenlenen thing'in identity'si, `@` ve `escape-identity` ile yazılmış key metnidir ([language/08](language/08-document-editor.md) §6.1). `check-value`'nun hatası ya da reddedilen komutun nedeni satırın altında görünür ve hiçbir şey yazılmaz; metin, başka bir thing gösterilene kadar input'ta kalır.
- Bir instance'ın içindeki thing'in satırları template dosyasınındır; onu düzenlemek template'in bütün instance'larını değiştirir (§8.2 madde 4).
- Keyed her path'in (`events.on`, `logic.when`, filter argument'ı olan event'ler) bir key satırı vardır: etiketi path ve key biçimidir, örneğin `events.on.<custom-event>`, ve input'u sadece key kısmını alır, örneğin `.press` ya da `($open, changes)` ([language/schema/00](language/schema/00-model.md) §17 madde 3). Key satırının commit'i `parse-key` ile okunur. Parse hatası, key biçimi gibi başlamayan bir metin ya da thing'de zaten bulunan bir key (D0106) key satırının altında görünür; aksi halde key satırının input'u temizlenir ve canonical key'le etiketli, boş bir bekleyen satır açılır. Key'in geri kalan biçimi (örneğin `events.on`'un tek bir event adı alması) bekleyen satırın değeri commit edilince `check-value` ile kontrol edilir. Bekleyen satır belgeye yazılmaz; bir değer commit ettiğinde üyeyi `set` eder ve sıradan bir satır olur. Seçim thing'den ayrılınca bekleyen satırlar düşer; thing'in identity'si değişince, örneğin yeniden adlandırılınca da düşerler.
- Bir keyed path'in yazılmış üyeleri canonical key'leriyle etiketli sıradan satırlardır (`events.on.press`, `logic.when($source, changes)`); path'in bekleyen satırlarından ve key satırından önce gelirler. Bir üyenin key'i düzenlenmez: onu temizleyip yeni key'i key satırından eklemek gerekir.
- Bütün satırlar key metinleriyle eşlenir; seçim değişince aynı key'in satırı yerinde kalır.
- Bu aşamada salt okunur satır yoktur; `property-row`'un `read-only` örneği o hali gösterir.

**Toolbar**
- Canvas'ın orta altında durur. İki tool içerir, **Add** ve **Select**, ve bir **Delete** butonu. Açılışta Select seçilidir. Üçü de `tool-button`'dır; Delete'in kapalılığı `enabled` argument'ıdır ve kapalı buton soluk yazılıdır.
- Add, tıklanan thing'in ya da Layers'ta basılan satırın içine, yoksa page'in root'una bir thing ekler ve hiçbir satır yazmaz. Select tıklananı seçer.
- Delete bir tool değildir: düzenlenen thing'i siler (`delete`) ve seçim kalkar. Hiçbir şey seçili değilken ya da seçim bir page'in root'uyken kapalıdır; root page'iyle birlikte Pages'ten silinir. `delete` hiçbir node yazmadığı için yeni bir hatayla reddedilmez ([language/08](language/08-document-editor.md) §8.4 madde 1); `create` engine'in adıyla hep geçerli bir page doğurur.
- Delete butonu Playground sürüm 1'de kalır; sezgisel arayüz aşamasında silme Delete/Backspace tuşuna taşınır ([founder-questions.md](founder-questions.md)).

## Başarı ölçütü

Playground sürüm 1 iki koşulla başarılıdır:
1. **Kendini kurar.** Boş bir yeni projeden başlayan bir ajan, sadece playground'un arayüzünü kullanarak playground'u kurar. Sonuç, yorumlar hariç, playground'un kendi package'ıyla byte byte aynıdır; kurulan editor aynı kurulumu yeniden yapar. Bir insan aynı adımları kontrol listesiyle izler. Değerler bu aşamada Desen metni olarak yazılır; sezgisel seçiciler sonra gelir.
2. **Okunur.** Editor'ün arayüzü editor'de açıldığında Figma canvas'ında çizilmiş bir tasarım kadar kolay okunur: durumları olan her template page'i onları adlarıyla yan yana gösterir, seçim çerçevesi dahil tekrar eden her parça bir template'tir ve Layers her instance'ın template'ini gösterir, hiçbir örneğin çizmediğini soluk gösterir.

Durum:
- (1)'in arayüzle kurulumu testle kanıtlandı. `the_playground_rebuilds_itself_through_its_own_ui` betiği çalışan playground'da sadece girdilerle oynatır; `the_rebuilt_playground_browses_like_the_original` kurulan editor'ün aynı gezindiğini, `the_rebuilt_playground_rebuilds_itself` kendini aynı karelerle yeniden kurduğunu gösterir.
- Zamanlama kapıları `scripts/check.sh`'ta değildir. Hedefler: seçim değişimi ≤ 16 ms, commit ≤ 50 ms, playground'u yeniden açmak ≤ 100 ms. Linux container'da (release) seçim değişimi 8,7 ms, yeniden açmak 29 ms, commit 62 ms'dir; commit hedefin üstündedir.
- Çizilen editor'ün seçili hali (Properties'i çizilmiş bir örnek) zamanlama yüzünden şimdilik yoktur; scroller'lar ekran dışını ayıklayınca ([performance.md](performance.md) yol haritası, adım 4) geri gelir. Bu, lead'in kararıdır ve kurucunun onayını bekler.
- Canlı ajan koşusu, insan koşusu ve (2) kurucunun gözden geçirmesini bekler: [playground-v1-human-run.md](playground-v1-human-run.md).

## Neyi kanıtlar

- Dil, checker, headless runtime, layout, text input, CPU renderer ve bir shell'in birlikte çalıştığını.
- Bir thing'in sadece property'lerle her şeye dönüşebildiğini.
- Editor'ün Desen'le yazılabileceğini: playground kendi package'ını açar, kendi tasarımını gerçek kaynağından çizer ve onu dilin editor komutlarıyla düzenler. Playground, Desen Editor'ün ilk ve en küçük halidir.
- Panelin `data.schema`'dan kendini kurduğunu, yani ontology büyüdükçe editor'ün kendiliğinden büyüdüğünü.
- Editor'ün kendini, sadece kendi arayüzüyle, boş bir projeden yeniden kurabildiğini.

## Bu sürümün dışında

- Başka projeleri açmak; kaydetme.
- Undo ve redo; thing taşımak.
- Sürükleyerek taşıma ve boyutlandırma, marquee, çoklu seçim.
- Seçiciler (toggle, dropdown, renk seçici) ve klavye kısayolları.
- Publish ve backend.
- Canvas'ta açılışta sığdırma.
- Canvas'ta editor'ün kullanmadığı görsel satırların çizimi: bu satırlar okunur ama görsel etkisi yoktur ([engine-scope.md](engine-scope.md)).
- Tasarımı canlı çalıştırma (preview). Canvas ifadeleri değerlendirir ama hiçbir davranış çalıştırmaz.

## Ortam

İlk shell web'dir. Web'de çalıştığı onaylanınca macOS shell'ine geçilir; ondan sonra testler tüm ortamlarda paralel çalışır.

## Engine önkoşulları

- `data.schema` eksiksiz olmalı; panel ondan üretiliyor.
- Desen'in function library'si şunları içermeli: bir değerin metnini parse etmek, bir değeri canonical metne çevirmek ve bir değeri bir property'nin type'ına göre kontrol etmek.
- `uid()` her açılışta farklı bir başlangıç değeri almalı; yoksa yeni thing'ler kayıtlı thing'lerle aynı kimliği alabilir.
- Sağ panelde yüzlerce satır var. Seçim değişince satırlar mount'lu kalır; seçim değişikliğinin süresi `playground_switch_times`, bir değeri commit etmenin süresi `playground_commit_times` ile ölçülür.
- Tasarımın kendi belgesini okuması (`data.package.files`, `parse-package`), bir page'i hiç davranış çalıştırmadan açması (`expand`, `examples`), belgeyi editor komutlarıyla düzenlemesi (`run-command`, `escape-identity`) ve yeni bir projeyi kontrol etmesi (`check`).
- Sıfır dependency ile text input (caret, selection, IME) yazmak Playground’un en büyük mühendislik parçası.

## Desen diliyle yazılmış hali

Playground, [playground.desen/](../playground.desen/) klasöründe language 1 ile yazılmış gerçek bir package'tır ve engine'in ilk kabul testidir. Contract, `bindings.json`, variables ve asset yoktur. İlk engine'in bu package için gerçeklemesi gereken language 1 alt kümesi [engine-scope.md](engine-scope.md)'dedir.

- [package.dsn](../playground.desen/package.dsn): manifest; app'in `entry`'si `playground` screen'idir.
- [screens/playground.dsn](../playground.desen/screens/playground.dsn): açılışta açtığı kendi belgesi, page'ler, canvas'ın ağacı, seçim ve isabet, komutlar; Pages ve Layers panelleri, canvas, overlay, toolbar ve Properties panel'inin instance'ı. `empty` ve örnek bir projeyle `in-use` örnekleri vardır.
- [templates/node-view.dsn](../playground.desen/templates/node-view.dsn): bir canvas node'unu 08 §9.3'teki gibi düzenleme modunda çizer (`structure.spread` ve recursion); page'i için bir example'ı vardır.
- [templates/tool-button.dsn](../playground.desen/templates/tool-button.dsn): toolbar'daki Add, Select ve Delete; Pages'teki + Screen ve + Template. Kapalı olup olmadığı `enabled` parameter'ıdır. `inactive`, `active` ve soluk `disabled` örnekleri vardır.
- [templates/page-item.dsn](../playground.desen/templates/page-item.dsn): Pages listesinin bir satırı ve açık page'i silen "×". `page`, `current` ve silmeyi bir kez daha soran `deleting` örnekleri vardır.
- [templates/layer-row.dsn](../playground.desen/templates/layer-row.dsn): Layers ağacının bir satırı: thing'in adı, instance'sa template'inin soluk adı. `thing`, `selected`, `nested`, `instance` ve soluk `undrawn` örnekleri vardır.
- [templates/selection-mark.dsn](../playground.desen/templates/selection-mark.dsn): canvas'taki seçim çerçevesi ve boyutu olmayan node'un küçük karesi; `frame` ve `point` örnekleri vardır.
- [templates/example-name.dsn](../playground.desen/templates/example-name.dsn): canvas'ta adı olan bir örneğin root'unun üstündeki adı.
- [templates/property-row.dsn](../playground.desen/templates/property-row.dsn): Properties panel'inin bir satırı: key metni, tek satırlık input ve hata metni. Commit edilen değeri kontrol eder ve yazacak `set` ya da `remove` komutunu ister. Name satırı da bu template'tir ve `rename` ister; key satırı da bu template'tir ve bir bekleyen satır ister. Mount olurken bir ret alan satır o reddi tutar; çizilen bir panel reddedilen satırını böyle gösterir. `written`, `empty`, `read-only`, `invalid` (`check-value`'nun mesajıyla), `refused` (`run-command`'ın nedeniyle), `name` ve `key` örnekleri vardır.
- [templates/properties-panel.dsn](../playground.desen/templates/properties-panel.dsn): Properties panel'i: başlık, Name satırı ve satırlar, her biri bir `property-row`. Satırların istediği komutları `rename`, `edit` ve `pending` event'leriyle host'a iletir. Tek örneği `selected`'dır: örnek projenin `featured` kartı seçiliyken editor'ün gösterdiği satırlardan birkaçı, reddedilen bir satır dahil.

## Nasıl çalıştırılır

Gereken tek şey Rust toolchain'idir; sürümü `rust-toolchain.toml` sabitler ve `wasm32-unknown-unknown` hedefini de kurar. Başka hiçbir dependency yoktur.

```
scripts/playground.sh
```

Script web shell'i WebAssembly olarak build eder, `crates/desen-shell-web/web/`'e kopyalar ve `desen serve` ile [http://127.0.0.1:8000/](http://127.0.0.1:8000/) adresinde sunar. Tarayıcı package'ı `/app.dsnpkg`'den alır; bu archive `playground.desen/` klasöründen her istekte yeniden kurulur. Bir `.dsn` dosyası değişince sayfayı yenilemek yeter; canvas da değişen dosyayı çizer.

Diğer komutlar:
- `cargo run -p desen-cli -- check playground.desen` package'ı kontrol eder.
- `cargo run -p desen-cli -- fmt playground.desen` dosyaları canonical metne yazar.
- `scripts/check.sh` yerel kapıdır: generator kontrolleri, fmt, clippy, bütün testler ve wasm build'i.
- Playground'un ekransız senaryosu `cargo test -p desen-shell-web --test playground` ile çalışır. Açılış, yeni proje, page'ler, canvas'ın çizimi, örneklerin yan yana çizimi ve adları, her template'in örnekleri, Layers'ta template adları ve soluk satırlar, seçim, seçim çerçevesi, Add, page eklemek ve silmek, yeniden adlandırmak, Delete, Properties'ten yazmak ve silmek, argument satırları, key satırları ve bekleyen satırlar, reddedilen komutlar ve yeniden açılış burada test edilir.
- Komut düzeyindeki yeniden kurma testi `cargo test -p desen-shell-web --test playground_rebuild` ile çalışır. Playground'un kendi package'ından, yeni bir projeden başlayıp onu UI'ın eylemleriyle (New project, + Screen, + Template, Pages, Layers, Add, Name, Properties satırları) yeniden kuran betiği üretir, betiği playground'un durumunda oynatır (belgeyi değiştiren her eylem `run-command`'dır, New project hariç) ve sonucu, yorumlar hariç, package'la byte byte karşılaştırır. Hiçbir eylemin kuramadığı bir node'u adıyla söyler. `DESEN_REBUILD_SCRIPT=<dosya>` betiği bir insanın izleyebileceği numaralı bir liste olarak yazar.
- Aynı betiği çalışan playground'un arayüzünde oynatan test ve kurulan editor'ün testleri (gezinme ve kendini yeniden kurma) release'te çalışır: `cargo test --release -p desen-shell-web --test playground_rebuild -- --ignored`. Görsel kontrolün kareleri `target/engine-tests/rebuild-*.png`'ye yazılır. Kurucunun kısa koşusu ve görsel kontrol listesi [playground-v1-human-run.md](playground-v1-human-run.md)'dedir.
- macOS'ta: `cargo run --release -p desen-shell-macos -- --package playground.desen`. Pencere açıldığı ekranın kullanılabilir alanıyla açılır; `--size` testler içindir. `--release` olmadan derlenen sürüm çok daha yavaş çalışır. Uygulamanın verisi `~/Library/Application Support/desen-dev/` altındadır; `--data` başka bir klasör seçer. Pencere testi `DESEN_WINDOW=1 cargo test -p desen-shell-macos --test smoke` pencereyi kendisi açıp kapatır ve uygulamayı öne getirmez. Bu test yazma, IME, pano ve kayıt denediği için kendi package'ını kullanır: playground'un görüntüleyiciden önceki düzenleyen hali (`crates/desen-shell-macos/tests/smoke.desen/`).

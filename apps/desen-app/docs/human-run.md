---
type: guide
status: current
scope: desen-app
acceptance: pending
---

# Desen App insan koşusu ve görsel kontrol

Son kabul kaydı: 2026-10-21

**21 Ekim sürüm kimliği dönüşümü.** Bu belgedeki tarihli Desen ürün numaraları kurucunun açık isteğiyle `0.x` geliştirme kataloğuna eşlendi. Bu yeni kimliklerle yeniden test veya public yayın yapılmış sayılmaz; hash, tarih ve ham kanıtlar özgün baytları anlatır. [Dönüşüm kaydı ve özgün belge hash’leri](../.desen/sdk/docs/records/development-version-migration/README.md) eski kimlikleri korur.

Bu belge kurucunun yaptığı gerçek kabulleri ve henüz yapmadığı kontrolleri ayırır. İşaretlenmemiş kutular agent testiyle kabul edilmiş sayılmaz. Güncel hesap akışı [hesaplarda](accounts.md), UI davranışı [kapsamda](version-1.md), kaynak/storage ayrımı [operasyon rehberindedir](deployment.md). Tam self-rebuild kısa koşusu 16 Ekim’de kaldırıldı; ürünün kendi içinde yapılabilirlik hedefi korunur.

## iOS düzenleme menüsü — 19 Ekim 2026

`sh scripts/web.sh` 8000'de açıkken `sh scripts/ios.sh` App'i açık simülatöre kurar ve açar. Bu kutular ajan testleriyle işaretlenmez.

- [ ] Girişte Email alanına metin yaz ve metne uzun bas. Callout açılsın; Desen'in öğeleri seçim varsa sırayla Cut, Copy, Paste, Select All, yoksa Paste, Select All olsun. Shell ikinci bir menü açmasın.
- [x] Select All'a bas: alanın bütün metni seçilsin, yeni bir callout açılsın ve Copy'ye erişilebilsin.
- [ ] Password alanına uzun bas: Desen'in öğeleri yalnız Paste ve Select All olsun.
- [ ] Callout açıkken öbür alana dokun: callout kapansın.
- [ ] Cut, Copy ve Paste'i callout'tan dene. Copy seçimi panoya yazsın; Cut panoya yazıp silsin; Paste panodaki metni imlecin yerine koysun. (Ajanlar bu çalışmada panoya dokunmaz.)

### Gerçek iPhone 12 Pro kabulü — 21 Ekim 2026

Aşağıdaki sonuçlar kurucunun normal imzalı uygulamadaki kendi denemesidir; yukarıdaki daha geniş kutuların yerine geçmez.

- [x] Seçimin içine dokunma/uzun basma seçimi korur ve menüyü açar; Tümünü seç sonrası Copy erişilebilir kalır.
- [x] Kopyala→metni sil→Yapıştır aynı metni getirir.
- [x] Menü açıkken klavyeden yeni yazı seçili metni değiştirir ve eski menüyü kapatır.
- [x] Try demo/Entry'de Japonca Romaji `nihon` adayı seçilir; İngilizce klavyeye geçip sonuna `x` yazılabilir. Doğru Japonca glif çizimi veya bütün IME uç durumları bu sonuçla kabul edilmez; mevcut ortak fontlarda bu glifler yoktur.

## Kaydırma ve hover — 12 Ekim 2026

- [ ] Thing veya kök adı hover işaretini gösterirken tuvali kaydır: hover işareti ve hover kaynaklı ad rengi kaybolsun; mevcut seçim ve tutamaçları kalsın.
- [ ] Kaydırma/momentum sürerken imleci hareket ettir: yeni hover işareti çıkmasın. Kaydırma bitince imleci sabit tut: işaret dönmesin. Sonraki gerçek hareketle tekrar görünsün; panelden ve pencere dışından dönüşte de tek hareket yeterli olsun.
- [ ] Space/middle pan ve zoom aynı kuralı izlesin. Tuval dışındaki Properties/Layers hover davranışları korunsun.

## Demo ve ortak editör — 11 Ekim 2026

Bu kutular ajan testleriyle işaretlenmez. Demo ve ortak editör 12 Ekim'de 0.1.0-dev.12 ile canlıya alındı. Ajanın gerçek tarayıcı kontrolü geçti. [Teslim ve sınırlar](../.desen/sdk/docs/founder-questions.md).

- [ ] Girişte Try demo’yu seç; boş `page-1` açılsın. Page/Template/Thing oluştur; Properties, seçim ve undo çalışsın. Open project, Save, History, Export ve Publish bulunmasın.
- [ ] Demo URL’sini yenile; belge tekrar boş olsun. Back to sign in giriş sayfasına dönsün; hesaplı proje listesi ve kayıt akışı ayrı çalışsın.
- [ ] App’in projesini aç; `demo`, `playground` Page’lerini ve ortak `editor-workspace` template’ini düzenleyebil. Template’in `in-use` örneğinde seçili Home kökü ve Properties görülsün.

## Yerinde ad düzenleme — 9 Ekim 2026

- [ ] Pages ve Templates listeleri yalnız kısa adları göstersin. Adlarına çift tıkla; Enter veya başka yere tıklama onaylasın, Escape vazgeçirsin. Ayrı Page name alanı bulunmasın.
- [ ] Page adını değiştirince içindeki Thing ve Entry adı korunsun. Template adını değiştirince instance’lar yeni tanımı kullansın. Geçersiz/çakışan ad belgeyi değiştirmesin; neden satırın altında görünsün.
- [ ] Web ve macOS’ta Layers’taki Thing adına çift tıkla, yeni adı yazıp Enter’a bas. Tuval ve Properties aynı adı göstersin; geri alma önceki adı getirsin.
- [ ] Tuvalde kök adına çift tıkla. Başka Thing’e tıklama adı onaylasın; Escape değişiklik yapmasın.
- [ ] Aynı parent içinde var olan veya geçersiz bir ad yaz: belge değişmesin, Name satırında ret nedeni görünsün.
- [ ] Add aracı açıkken Layers adına çift tıklamak Thing eklemesin. Instance içindeki ad kaynak template’i güncellesin; seçilen kopya korunsun. Çeşit adını düzenlemek ortak template adını değiştirmesin.

## Kayıt ve yayınlama — 9 Ekim 2026

`sh scripts/web.sh` arayüz, hesap API'si ve registry'yi aynı 8000 adresinde başlatır. `sh scripts/macos.sh` native App'i bu servislere bağlar; hesap kaydı ve yayın için servisler açık kalmalıdır. Aşağıdaki güncel hesap kontrolleri henüz insan kabulü sayılmaz.

- [ ] Girişten sonra New project ile bir hesap projesi oluştur. Save now ve otomatik kayıt klasör seçtirmeden hesaba yazsın; Saved ve Saved to your account bilgilerini gör.
- [ ] Bir Thing ekle/düzenle; önce Unsaved changes/Saving, sonra Saved gör. İlk yazma sürerken başka değişiklik yap; o da kaydedilsin.
- [ ] History’den adlandırılmış nokta oluştur; uygulamayı yeniden açıp girişten sonra projeler listesinden aynı projeyi seç. Aynı kayıtlar kalsın; oturum undo'su açılış belgesinin öncesine gitmesin.
- [ ] Eski kaydı Restore ile aç; sonraki kayıt silinmesin, yeni revision oluşsun. Oturum içi geri al eski kayda dönüşü geri alabilsin.
- [ ] Export, ardından Download ZIP'e bas; ZIP içinde tek kaynak `desen.package` ve kardeş `history/` dosyalarını gör. ZIP'i çıkarıp Open project ile içe aktar: kaynaklar yeni hesap projesine geçsin, klasör geçmişi hesabın geçmişi yerine yazılmasın. İptal edilen seçici belgeyi bozmasın.
- [ ] Hesaptaki asıl App projesini listeden aç; History/Publish template’lerini incele. Aktarılmış eski revision’lar aynı kaynakları göstersin. Ayrı kaynak importunda iç `desen.package/` klasörünü seç; yeni hesap projesi oluşsun, eski folder history taşınmasın.
- [ ] Eksik taslağı kaydet; Publish hata versin. Geçerli entry screen’i olan bir tasarımın kayıt revision’ını yayınla; sonuç kimlik ve sürümü göstersin.
- [ ] Başarılı yayından sonra komut görünsün; Copy command ile kopyala. Yayımlanmış bağımsız CLI'ı kurup ayrı boş geliştirici klasöründe bu tek `desen pull …` komutunu çalıştır; tasarım ve binding iskeleti gelsin. Yerel yayın komutu açık `--registry` adresi taşısın. Yayın başarısızsa yeni komut üretilmesin.
- [ ] Aynı klasörde `desen run` çalıştır; verilen yerel adresi açınca çekilen tasarım görünsün. Birden fazla package varsa `--package` seçimi istensin. Backend gerektirmeyen tasarım App/registry kapalıyken de açılsın; contract çağrıları gerçek binding'leriyle çalışsın. Aynı cihazdaki elle denemede 8000'i kullanan App sunucusunu önce kapat. Doğrulanan CLI sürümünü ve engine/runtime hash’lerini makbuza yaz; kaynaktaki veya bu rehberdeki eski sürüm adı public kanalın bugünkü sürümü sayılmaz.
- [ ] Yayından sonra tasarımı değiştir; önceki yayın değişmesin. Yeniden yayınla; yeni sürüm oluşsun.
- [ ] Web ve macOS’ta aynı kayıt/yayın akışlarını dene. Registry kapalıysa hata gör; kaydedilmiş tasarım ve son başarılı yayın bilgisi kaybolmasın.
- [ ] Geliştirici binding’leri doldurup `desen register --registry …` çalıştırsın. Tasarımcı yeni uygun sürüm yayınladığında App'in verdiği çekiş komutu kaynak kopyasını yenilesin ve binding metnini korusun; yerel kaynak değişikliğini ezmesin. Yeni binding isteyen bir yayında önceki uygun sürüm gelsin.
- [ ] Registry’yi aynı 8000 portunda yeniden aç; kayıtlı build için uygun sürüm seçimi sürsün. Yerel `.dsn` değişikliği veya çekiş sırasında değişen binding varsa güncelleme durup dosyaları korusun.

## Geri alma ve klavye — 8 Ekim 2026

- [ ] Open project ile bir package aç, henüz düzenleme yapmadan geri al: açılan belge değişmesin. Bir property düzenle, geri ve ileri al: açılıştaki ve düzenlenmiş değerler geri gelsin.
- [ ] Web ve macOS'ta bir thing ekle, tuvale tıklayarak klavye odağı ver: `mod+z` eklemeyi geri alsın, `mod+shift+z` geri getirsin. Mac'te `mod` Cmd, diğer platformlarda Ctrl'dür.
- [ ] Seçili thing'i Delete ve Backspace ile ayrı ayrı sil; geri ve ileri al. Toolbar Delete aynı sonucu versin. Seçim yokken belge değişmesin.
- [ ] Properties input'unda yazarken Delete/Backspace yalnız metni düzenlesin; seçili thing silinmesin. Enter'dan önce input undo'su çalışsın; commit sonrası çalışma alanında undo belge değerini geri alsın.
- [ ] Thing taşıma, boyutlandırma ve template kökünün sunum konumunu değiştirdikten sonra geri ve ileri al: geometri ve çizim değişiklikleri izlensin. Pan ve zoom geri alma adımı olmasın; normal scroll anchoring kuralı korunur.
- [ ] Geri aldıktan sonra yeni bir düzenleme yap: eski redo yolu kalmasın. Bu kontrollerde diagnostic çıkmasın.

## Kontrol gövdesi, metin ve toolbar — 5 Ekim 2026

- [ ] `tool-button` çeşitleri `Button` gösterir. Gövde ve `label` ayrı katmanlar olarak seçilip düzenlenebilir.
- [ ] `toolbar` template’inde Add/Select/Delete instance’ları görünür; Screen’de tek `toolbar` instance’ı vardır.
- [ ] Çalışan toolbar’da metne tıklamak da araç seçer. Canvas’taki toolbar örneğine tıklamak yalnız tasarımı seçer.
- [ ] Properties input’unda yazma, Enter, dropdown seçimi, renk önizlemesi ve hata çerçevesi çalışır.
- [ ] Web ve macOS’ta `toolbar` kökünü seç; Properties’i sonuna kadar aşağı ve tekrar yukarı kaydır. `R7205` çıkmasın; panel ve tuval yerleşimi korunmuş olsun.

## Seçim ve hover kenarlığı — 5 Ekim 2026

- [ ] Root adına gel: el imleci çıkmasın; isim sıradan Thing’de mavi, template/instance’ta mor; Thing’in dış kenarlığı seçim çizgisinin iki katı kalınlıkta olsun.
- [ ] Tuvalde iç Thing’in üzerine gel: hover çizilsin. Bağımsız kökün gövdesi kök hover’ı üretmesin; yalnız adı üretsin. Sıradan Thing’de seçim ve hover birlikte kalsın; ayrılınca yalnız seçim çizgisi kalsın. Seçili instance içi Thing’de kesikli hover eklenmesin.
- [ ] Zoom, pan ve döndürmeden sonra iki işaret Thing’i takip etsin. Hover resize/rotate imlecini ve tutamaçları engellemesin.
- [ ] `selection-mark` içindeki `hover` çeşidi 2 kalınlıkta ve tutamaçsız olsun; iki kenarlık da `outside` kullansın.

## Şablon çeşitleri — 5 Ekim 2026

- [ ] `tool-button` altında `inactive`, `active`, `disabled` dalları görünür. Bu dalların `label` child katmanı açılıp kapanır.
- [ ] `active` seçilince `Variant values` içinde `active: true`, `label: "Button"` görünür. Label’i değiştirince yalnız bu çizim değişir; toolbar değişmez.
- [ ] Boş parametre template’in yazılmış default’una bırakır. Yanlış tür ve yinelenen çeşit adı reddedilir.
- [ ] `+ Variant` seçili çeşidin değerlerini kopyalar; adını ve değerlerini düzenlemek mümkündür. Yeni bir kaynak Thing oluşmaz.
- [ ] Canvas’tan başka bir çeşidin çocuğunu seçince sağ panel o çeşidin bağlamını korur. Ortak property değişikliği bütün çeşitlere yansır.
- [ ] `property-row` içindeki state ve hover örnekleri ile `selection-handle` çeşitleri de aynı düzenleme yolunu kullanır.

## Katman ağacı ve macOS imleci — 5 Ekim 2026

- [ ] Page veya template içindeki çocuklu katmanı kapat/aç: yalnız alt satırları kapanır; tuvaldeki Thing görünmeye devam eder. Çocuğu olmayan katmanda ok yoktur.
- [ ] Kapalı katmanın içindeki Thing’i tuvalden seç: Layers’ta üst dallar açılır ve seçili Thing görünür.
- [ ] Aynı template'in iki instance'ını Layers'ta aç: iç Thing'ler ayrı satırlarda görünür. Birine basınca tam o instance'ın çocuğu seçilir; diğer satır vurgulanmaz ve Properties kaynak template'i gösterir.
- [ ] Instance içindeki kapalı dalın çocuğunu tuvalden seç: doğru üst dallar açılır. Page'in ikinci örneğinde de dene. Slot fill her runtime kopyasında kendi yuvasında bir kez; `structure.each` kopyaları runtime sırasıyla görünür. Mount edilmemiş node'lar ve canvas node'u olmayan kaynak Thing'ler soluk ve seçilebilir kalır.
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

- [ ] Page'de iç Thing'e basılı tut: hemen seçilsin ve sürüklenebilsin. Bağımsız kökü önce adından seç, ardından gövdesinden sürükle; bırakınca yeni konumda seçili kalsın.
- [ ] Zoom ve pan yaptıktan sonra sürükle: Thing pointer hareketini doğru mesafeyle izlesin.
- [ ] Instance altında olmayan iç Thing'i taşı: parent veya page kökü taşınmasın. Seçili instance'ı sürüklemek onun içine girmesin.
- [ ] Sürüklerken Escape'e bas: başlangıç konumu ve property ifadeleri korunsun.
- [ ] Template kökünü adından seçip gövdesinden sürükle: örnekleri birlikte yer değiştirsin, template'e konum satırı yazılmasın.
- [ ] Boş tuvali sürükle ve Add aracını dene: Thing taşınmasın; Add önceki ekleme davranışını sürdürsün.

## Sayfalar ve geri/ileri — 11 Ekim 2026

- [ ] App’te giriş yap, proje aç: adres `/projects/<id>` olsun ve başlatma ayarları URL’de görünmesin. Geri projelere, ileri editöre dönsün; çalışma belgesi ve oturum geri alması korunsun.
- [ ] Proje adresinde yenile: aynı hesap projesi açılsın. Çıkış yaptıktan sonra geri tuşu özel projeyi göstermesin.
- [ ] Run’dan docs’a git; Workflow ve Bindings sayfalarında geri/ileri ve yenilemeyi dene. Docs adresleri `/docs/` altında kalsın.
- [ ] App’in kendi projesinde Login, Projects ve Playground; Docs’ta Install, Workflow ve Bindings bağımsız Pages olarak görünsün.

## Proje oturumu

- [ ] Web ve macOS açılışında giriş, geçerli oturum varsa hesap projeleri görünsün; App'in tasarımı otomatik açılmasın. Girişten sonra projeler listesinden seçmeden editör açılmasın.
- [ ] New project pencere açsın; ana panelde paket kimliği input'u olmasın. Pencerede `desen/demo` yazıp Create project veya Enter ile boş page oluştur; hiçbir Screen/Thing/entry oluşmasın.
- [ ] Pencerede kimliği değiştirip Cancel veya Escape ile kapat: belge ve geri alma geçmişi korunsun. Hatalı kimlikte pencere açık kalsın ve hata alanın altında görünsün.
- [ ] Pencere açıkken Tab yalnız pencerenin kontrollerini dolaşsın; geri alma kimlik taslağını değiştirsin, arkadaki belgeyi değiştirmesin.
- [ ] Kendi App tasarımını hesaptaki proje listesinden aç; bağımsız template’leri, örnekleri ve geçmişi korunsun. Ayrı Open project denemesinde tüketici `desen.package/` kaynağını seç: yeni hesap projesi oluşsun; eski hesabın ve folder history’nin yerine yazılmasın.
- [ ] Açma seçicisini iptal et: belge, page, seçim ve geri alma geçmişi korunsun.
- [ ] Hatalı package klasörünü aç: hata panelde görünsün, mevcut belge korunsun.
- [ ] Bir düzenleme yap, sonra başka proje aç veya New project ve Create project ile yeni oturum başlat: geri al önceki projeyi getirmesin; yeni düzenleme geri/ileri alınabilsin.

## Başlarken

Komutları App reposunun kendi kökünden çalıştır; [README](../README.md) önkoşulları ve SDK kurulumunu gösterir. Zaten çalışan 8000 sunucusunu kullan; ikinci sunucu başlatma.

1. `sh scripts/web.sh` çalıştır ve http://127.0.0.1:8000/ adresini aç.
2. Giriş yap; projeler sayfası açılsın. Kendi tasarımını incelemek için hesaptaki App projesini seç. Save now ve otomatik kayıt bu projenin yeni revision’ını oluşturur. Open project yalnız dış kaynak importudur; geçmiş taşıması değildir.

## Görsel kontrol

Hesaptaki App projesini aç; ardından Page ve template’leri incele. Tüketici kopyasını ayrı kaynak importuyla açmak asıl tasarımın kalıcı geçmişini taşımaz.

- [ ] `editor-workspace` template’ini açınca canvas iki örneği soldan sağa çizer: `empty` ve `in-use`. Her örneğin adı kökünün hemen üstündedir. İkincisini görmek için canvas'ı sağa kaydır.
- [ ] `empty` boş editörü gösterir. `in-use` küçük bir örnek projeyi gösterir: Pages ve Layers’ta `home`, canvas’ta Home kökü seçili ve Properties açıktır.
- [ ] Pages çalışma alanlarını, Templates bağımsız tanımları kısa adlarıyla listeler; `selection-mark` ve `example-name` dahil.
- [ ] `tool-button`: üç çeşitte de `Button` yazısı vardır; `active` mavi ve beyaz yazılı, `disabled` soluktur. Gövdenin altında ayrı `label` katmanı bulunur.
- [ ] Toolbar'daki Delete hiçbir şey seçili değilken soluktur ve basılmaz; silinmesine izin verilen bir thing seçilince koyulaşır.
- [ ] `properties-panel`: tek örnek, `selected`: başlık, `featured` adıyla Name satırı, `title` argument satırı, birkaç satır, bir key satırı ve kırmızı kenarlı `structure.template` satırının altında reddin nedeni.
- [ ] `property-row`: `written`, `empty`, `read-only`, `invalid` (kırmızı kenar ve `check-value`'nun mesajı), `refused` (kırmızı kenar ve reddin nedeni), `name` ve `key`; sonuncuları görmek için sağa kaydır.
- [ ] `selection-mark`: `frame` (160×96 seçim), `hover` (iki kat kalın, tutamaçsız), `point` (8×8 kare), mor `template`, tutamaçlı mor `instance` ve tutamaçsız düz mor `instance-child` ve kesikli `instance-child-hover`.
- [ ] `layer-row`: `thing`, vurgulu `selected`, içeride `nested`, template adı soluk `instance`, soluk `undrawn`. Satırlar kendi page'lerinde içerikleri kadar geniştir.
- [ ] `page-item`: `page`, vurgulu ve kalın `current`, kırmızı "Delete" soran `deleting`.
- [ ] Çizilen toolbar instance’ını adından seç, ardından içindeki Select instance’ına gir: Layers’ta `select tool-button` vurgulanır; Properties `templates/toolbar.dsn` kaynağındaki `active`, `label` ve `structure.instance: tool-button` satırlarını gösterir.
- [ ] `in-use`’da çizilen Pages’in `home` satırını seç, ardından içindeki `body`, `name` ve `label` katmanlarına gir. Çerçeve satırı, gövdeyi, adı ve metni sarar; Properties `templates/page-item.dsn` kaynağını gösterir.
- [ ] Layers hiçbir örneğin çizmediğini soluk gösterir: `error`, workspace’teki `selection` ve `hover`, overlay’deki `name`, `properties-panel`. `page`, `layer` ve `board` soluk değildir, çünkü `in-use` onları çizer.
- [ ] Layers’ta `workspace/selection` veya `workspace/hover` seçilince yanında `selection-mark` görünür; Properties’te `box` bir argument satırıdır.
- [ ] Root’ların çevresinde çalışma alanı kutusu çizilmez. App’in seçim ve hover kenarlıklarıyla örnek adları görünür.
- [ ] Pan ve zoom çalışır; zoom-out'la iki örnek birlikte görünür.
- [ ] Bir örneğin adına tıkla: yalnız o örneğin kökü seçilir; adı tekrar tıklamak kökte kalır. Adsız örnek ve örneksiz kökte kaynak Thing’in adı görünür. Ad yalnız kendi hover’ında veya kök seçiliyken mavi/mor olsun; gövde ve child hover’ı adı renklendirmesin. Boş tuvale tıklayıp pointer’ı orada bırak: seçim ve hover kalkar, bütün adlar gri olur.
- [ ] Canvas'ta çizilen hiçbir şey çalışmaz: çizilen düğmelere basmak sadece seçer.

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

- [ ] `selection-handle` template’ini aç: normal örneği beyaz, hover örneği mavi. `selection-mark/corner` bir `selection-handle` instance’ıdır. Tuvalde seçili Thing’in yalnız üstüne gelinen tutamacı kenarlığıyla aynı renge döner; boyutlandırma ve döndürme çalışır.

- [ ] `selection-mark` çalışma alanında frame’in gövdesine ve çizgisine tıkla: yeni kök seçimi olmasın. Adından seç, sonra gövdesine tekrar tıkla: seçim çizgisi kalsın. İç Thing’lerin seçiminde tasarımın `passthrough` değeri etkisiz olsun. Seçili kökün dört tutamacında merkezden kenarlara dolaş: hover dolgusu mor kalır. İsim yazısı eski 4 px aralığındadır; etiketin altındaki boşluk tutamaç hover’ını örtmez; tutamaçtan çıkınca dolgu beyaza döner.

## Sürekli girdi — ayrı kabul

- [ ] Web'de Properties açıkken hızlı dairesel/zikzak pointer hareketi, pan ve zoom dene; görüntü son hareketi takip eder, diagnostic çıkmaz.
- [ ] Hareketten sonra dropdown, metin düzenleme, sürükleme, resize ve rotate çalışır; tutamaç imleci doğru kalır.
- [ ] Aynı akışı macOS App'te dene; iki ortamın akıcılığını karşılaştır.

## Template ve instance işaretleri — ayrı kabul

- [ ] Bağımsız template kökünün adına hover yap ve tıkla: işaret mor, sıradan kökte mavi olsun. Gövde kökü yeni seçmesin ve kök hover’ı üretmesin; ad yalnız kendi hover’ında veya kök seçiliyken renklensin.
- [ ] Instance ancestor'ı bulunmayan instance kökünü hover et ve seç (bağımsız kökte adını kullan): seçildiğinde dört tutamaç ve resize/rotate imleçleri görünsün; iki jest çalışsın. Sonuç instance'ın boyut/açı override'larına yazılsın, kaynak template değişmesin. Escape başlangıç belgesini korusun.
- [ ] Seçili olmayan instance hover'ında doğrudan altındaki bütün Thing'ler tutamaçsız 1 px kesikli mor olsun (3 px çizgi, 2 px boşluk, 1 px radius). Seçili instance'ın pasif child çizgileri olmasın; daha derin çocuklar topluca işaretlenmesin.
- [ ] Parent seçiliyken iç Thing'e tek tıkla: parent seçimi korunsun. Çift tıkla: ilk runtime child seçilsin; iç içe instance ve slot fill'de her çift tıklama bir adım olsun. İç seçim düz mor, hover kesikli mor olsun; seçili iç Thing'e hover kesikli çizgi eklemesin. İç seçimde tutamaç/resize/rotate olmasın ve sürükleme belgeyi değiştirmesin. Layers'tan doğrudan iç seçim çalışsın. Bağımsız template child'ı doğrudan seçilip taşınabilsin ve seçimi düz mor olsun.
- [ ] `selection-mark` çeşitleri ve `color`, `strokeStyle`, `strokeRadius`, `handles` parametreleri sağ panelden düzenlenebilsin. Pan, zoom ve dönüş sonrasında bütün çizgiler hedeflerini izlesin.


## AI hesap ve tasarım — 22 Ekim taşıması

Kaynak ve sonraki kota modalı gerçek Save → Publish → pull ile tüketiciye geçirildi; 23 Ekim yerel App 0.4.0 etkin. [AI akışı](ai-design.md), [sağlayıcı sınırları](ai-providers.md) ve [kota kanıtı](ai-usage.md) agent sonuçlarını kaydeder; aşağıdaki kutular yalnız insan denemesiyle işaretlenir.

- [ ] Mevcut 8000 App'inde giriş yap; New project veya kayıtlı projeyi aç. AI design görünsün; Try demo'da hesap/AI kontrolleri bulunmasın.
- [ ] ChatGPT ile giriş başlat; Continue in browser yalnız gerçek kullanıcı basışıyla açılsın. Gerçek hesabı bağla, Check connection ile sonucu gör. Claude'un resmi tarayıcı akışını da dene; URL yokken sahte bağlantı bulunmasın.
- [ ] 1. Account'ta gerçek ChatGPT/Claude etiketini ve 2. Model'de o hesabın gerçek modellerini ayrı seç. Hesap değişince önceki model temizlensin; eksik seçim/bekleme nedeni prompt yanında yazsın.
- [ ] Cancel sign-in yanıt gelmeden başarı demesin. Bağlanma yarışı varsa iptal doğrulanamadı bilgisi ve yenilenen gerçek hesap listesi görünsün. Disconnect uzak revoke doğrulanmadığında bunu saklamasın.
- [ ] Prompt gir, Generate proposal'a bas. Queued/running durum Refresh status'a basmadan ilerlesin; elle Refresh status da çalışsın. Hata gerçek nedeni göstersin, olmayan hesap/model/kota üretilmesin.
- [ ] Öneri gelmeden belge değişmesin. Apply proposal uygulasın; tek Undo önceki belgeyi, Redo öneriyi getirsin. Save now ve tekrar açma aynı kaynağı göstersin.
- [ ] Öneri beklerken property/page/seçimi değiştir; Undo ile geri dönsen de eski Apply engellensin. Generation sırasında paneli kapat/projeden ayrıl; geç yanıt belgeyi değiştirmesin ve sorgulama dursun.
- [ ] Gerçek hesapla iki farklı modeli ayrı dene; hata/izin/kota sonucunu olduğu gibi kaydet. Aboneliğin her model, bulut veya ticari kullanım hakkını garanti ettiği varsayılmasın.
- [ ] Export → Download ZIP URL indirmesi ve Web/macOS/iOS yayın seçimleri AI eklenmesinden sonra korunsun.

## Hesap kotaları — 23 Ekim ayrı kabul

- [ ] Kayıtlı projede Tokens & limits’i aç; Claude beş saatlik/haftalık kullanım yüzdesi, yenilenme UTC zamanı, gözlem ve kaynak gösterilsin. Refresh gerçek yeni sorgu yapsın; alttaki App tokenları ayrı kalsın.
- [ ] ChatGPT’nin mevcut SIWC bağlantısında sayısal kota alınamadığı açık görünsün; bildirilmemiş yüzde/reset sıfır veya tahmin olarak sunulmasın. Bu eksik ChatGPT kotasının tamamlandığı kabul edilmez.
- [ ] Escape kapatsın, klavye odağı açma düğmesine dönsün; yeniden açınca güncel veri gelsin.

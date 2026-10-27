---
type: implementation
status: current
scope: core
work: open
---

# Engine’in uyguladığı kapsam

Son içerik denetimi: 2026-10-21

**21 Ekim sürüm kimliği dönüşümü.** Bu belgedeki tarihli Desen ürün numaraları kurucunun açık isteğiyle `0.x` geliştirme kataloğuna eşlendi. Bu yeni kimliklerle yeniden test veya public yayın yapılmış sayılmaz; hash, tarih ve ham kanıtlar özgün baytları anlatır. [Dönüşüm kaydı ve özgün belge hash’leri](records/development-version-migration/README.md) eski kimlikleri korur.

Bu belge çalışan engine’in desteklediği alt kümeyi ve açık sınırlarını anlatır. Hedef language 1’in tamamıdır; yetkili kurallar [spec’tedir](language/README.md). Destek herhangi bir uygulamanın adına veya rolüne bağlı değildir. App arayüzünün kapsamı kendi kasasında, test girişleri [kaynak haritasındadır](source-map.md).

App’in kaynak alanı `apps/desen-app/` altında ayrıdır; düzenlenebilir tasarım backend storage’ındadır. Bu belge motorun genel yeteneklerini anlatır; motor App paketini, arayüzünü veya kabul testlerini içe almaz ([kaynak sınırı](decisions/app-source-boundary.md)).

## Sayfa geçişleri

`navigate screen [arguments] [replace]` ve `navigate back`, açık `navigation.transition: instant` ile çalışır. Destination'lar bağımsız mount taşır; örtülen destination'ın state'i, geri alma ve odağı korunur. `navigation.history` gerçek stack'i okur. Genel typed route eşleştirmesi launch ve çalışan link'lerde uygulanır. Web shell URL'yi ve geri/ileri geçmişini aynı core stack'ine bağlar; sayfa geçişinde engine veya WASM yeniden yüklenmez. `open url` izinli scheme ve gerçek kullanıcı etkinleştirmesiyle çalışır. Overlay `open`, `close` ve animasyonlu screen geçişleri henüz R7403 verir.

`lifecycle.appear/disappear`, gerçek yerleşimde görünürlük değişince tüm Thing'lerde çalışır; örtülme ve geri dönüş de buna dahildir. Unmount, son yerleşimde görünür olan Thing'in `disappear` olayını `destroy` öncesinde çalıştırır. `lifecycle.update` bildirimi henüz uygulanmadı.

## Tam olanlar ve alt küme olanlar

Properties panel `data.schema`'nın atanabilen her entry'sini listeler ve her satır belgenin her değerini gösterebilir ([sürüm 1](../apps/desen-app/docs/version-1.md) Properties panel). Bu yüzden değerin okunduğu, yazıldığı ve kontrol edildiği her şey tamdır:

- **Parser.** [01](language/01-syntax.md)'in bütün grameri; `parse-value` her key'in değerini, `parse-type` declaration type gramerini okur (§7.17).
- **Token alt-değer referansı.** `var(c.e, [0, "field"])` native AST/checker/evaluator yolundadır ([05](language/05-expressions-types-functions.md) §6.8). Bildirilen tip ve erişilebilir mode'ların varlığı doğrulanır; `get(var(...))` sabit çağrı yasağı kalır. Bütün statik çözüm ortak sabit iş bütçesini taşır; uzun whole-alias zincirleri iteratiftir. DTCG Shadow array elemanı codec'i bu referansı kullanır ([02](language/02-package.md) §8.12). Yeni SDK arşivi ve App kurulumu ayrı teslimdir; kurulu SDK bu kaynak değişikliğiyle güncellenmiş sayılmaz.
- **Formatter.** Canonical sıra, metin ve satır kırma ([08](language/08-document-editor.md) §3–§5). `format-value` her değeri yazar; round-trip testi app dosyalarını kapsar.
- **Property giriş bilgisi.** `value-controls(document, target)` schema veya instance parameter türünden tek değer seçeneklerini ve serbest literal türlerini verir ([05](language/05-expressions-types-functions.md) §15.9). Belgeye yazmaz ve komut tamamlanabilirliği aramaz; seçim `run-command` ile kontrol edilip yazılır. Bileşik değer, action ve declaration girdileri metin olarak korunur.
- **`data.schema`.** Her entry, `SchemaEntry`'nin bütün alanlarıyla ([schema/00](language/schema/00-model.md) §2) ve bütün domain'lerin satırları; engine kurulurken schema lint (§19).
- **Değer düzeyindeki checker.** `check-value` her key'in type'ını, aralığını ve action ya da declaration biçimini kontrol eder; bir argument'ın type'ı package olmadan bilinmediği için `any` sayılır ([05](language/05-expressions-types-functions.md) §15.9). Function imza tablosu (§15) ve `desen::` type'ları (§4) da tamdır, çünkü bir değere her function çağrısı ve her satırın type'ı yazılabilir.
- **Belge değerleri.** Plain değerler ve `expr` node'ları ([08](language/08-document-editor.md) §2) `any` içinde tutulur ve persistence'la kodlanır ([04](language/04-state-data-contract.md) §3.5).
- **Package belgeleri.** `parse-package` ve `format-package` bir package'ın dosyalarını `desen::Package` değerine ve geri çevirir; `format-package` line map'i de verir ([05](language/05-expressions-types-functions.md) §15.9, [08](language/08-document-editor.md) §1–§6). Asset'ler path'lerinden okunur, içerikleri çözülmez; vendor edilmiş klasörler byte byte korunur. Parse edilmiş dosyaların cache'i yoktur, bu yüzden maliyet okunan ya da yazılan bütün byte'lardır. Checker `desen::Package`'ı, belge node type'larını, `desen::Scope`'u, `desen::Example`'ı ve `desen::CanvasNode`'u tanır.
- **`data.package.files`.** Çalışan package'ın yüklendiği archive'ın entry'leri ([schema/04](language/schema/04-state-logic-data.md)); `parse-package(self.data.package.files).document` package'ın kendi belgesidir. Embedded package'lar bu engine'de çalışmaz.
- **Canvas: `expand`.** Canonical `pages/<page>.dsn#<thing>` veya `templates/<name>.dsn#<name>` identity’siyle bir üst düzey thing’i hiç handler çalıştırmadan açar ve bütün root’ları `list<desen::CanvasNode>` olarak döndürür ([08](language/08-document-editor.md) §9.1–§9.2). Runtime'ı canvas kipinde kullanır; node id’leri kaynak page ve thing’den başlar. Hatalı belgeler §11.1'deki gibi derlenir. Canvas'ta data source'lar, sample'lar ve dependency'lerin template'leri de açılır; çalışan bir package'ta bunlar hâlâ yoktur. Derlenen belgeler canonical dosyalarının içeriğine ve yazıldıkları hale göre önbelleklenir (aşağıda, checker önbelleği). Canvas'ta `data.package.files` forced değilse `{}`'dir; `data.schema.*` bu engine'in schema'sıdır; global readout'lar sadece `"*"` ile zorlanır. `scope.environment`'ın eksik alanları `expand`'i çağıran engine'in environment'ını, engine yoksa DEFAULT_ENVIRONMENT'ı alır; `safe-area`'sını vermeyen bir viewport'un inset'leri sıfırdır. `scope.environments[rootId]` varsa bağımsız kök alt ağacında ortak ortamın üstüne alan alan birleşir; diğer köklerin ortamını değiştirmez. `expand` engine'in environment'ından sadece çiziminin okuduğu readout'lara, her birine ayrı ayrı bağlıdır ([08](language/08-document-editor.md) §9.1 madde 3).
- **Örnekler: `examples`.** `structure.example`'ın record ve list biçimleri vardır ([03](language/03-things.md) §6). Checker list biçimini `desen::Example` record'ları olarak kontrol eder: D3805, D3806 ve her örnek için D3804. `examples(document, root)` bir root'un örneklerinin adlarını verir ([05](language/05-expressions-types-functions.md) §15.9). `expand` `scope.example`'ı alır ve örneği [08](language/08-document-editor.md) §9.1 madde 1'deki gibi çizer: adı root'un adımına eklenir (§6.2 madde 2), argument'ları `scope.arguments`'ın, `states` ve `forced`'u scope'unkilerin altına girer. `set(structure.instance, T)` argument değerlerini T'nin ana örneğinden alır. Bir thing’in `rename`’i ve bir thing’in `move`’u örnek yollarını yeniden yazar; page’in adı değiştiğinde thing ve örnek yolları değişmez (§8.10 madde 5). `state.local` ve `state.derived` declaration `rename`'i checker'ın çözdüğü `$x`, `@thing.$x`, history operand'ları ve key argument'larını taşır; yerel state'in `persistence`/`history` eş kayıtları ve aynı bağımsız ağacın örnek `states` key'leri de yeniden yazılır. Başka bağa veya çözülememiş ada capture yaratacak rename reddedilir. Parameter rename'i ve örnek `arguments` alanlarının yeniden yazılması henüz yoktur. Desen App açık page’in her bağımsız üst düzey thing’ini, her örneği için bir `expand` ile çizer. Page yerleşimi root’un başlangıç noktasıdır; o root’un örnekleri yan yana dizilir ([08](language/08-document-editor.md) §9.5 madde 1–2, 4) ve her root için tıklanarak seçilebilen bir thing/örnek başlığı gösterilir (§9.5 madde 3).
- **Editor komutları: `run-command` ve `run-commands`.** Tek bir `desen::Command`'ı veya atomik komut listesini core'un genel editor modeliyle uygular ([05](language/05-expressions-types-functions.md) §15.9, [08](language/08-document-editor.md) §8.1 madde 1, §8.3–§8.4): ikinci bir komut gerçeklemesi yoktur. Bu engine şunları taşır:
  - `open` ve `select` (belge thing'leri ve `none`);
  - `add` her placement'la: `area`, `inside`, `before`, `after`; isteğe bağlı `name` ile (ad kuralı, kardeşler arasında benzersiz; alınmış ad reddedilir);
  - `set` ve `remove`, bir thing'in argument ve property satırlarında;
  - `move` (thing'ler), `delete` ve `rename` (thing'ler ve page'ler), `create` (`page`, `template`), üst düzey thing için `place` ve ayrı `set-entry`. Screen rolü `set(structure.screen, true)` ile verilir; Template bağımsız `templates/` tanımı olarak yaratılır.
  - `create`, `delete` ve taslakta `rename`: `type`, `contract-type`, `data-member`, `action-member`. Üye yaratılması boş sample dosyasını da yaratır. `set` ve `remove`: type alanları, key ve alias; üye parametreleri, sonuç type'ı ve desteklenen option satırları (`errors`, `progress`, `paginated`).
  - Variables collection'ları: `create` (`kind: collection` ve `type`; type'ın zero value'su varsa `entry-1` ile, yoksa entry'siz), `delete` (okuyan `var()`'lar D1104 olur) ve `rename` (collection ve entry; her `var()` ve `var(c)` yeniden yazılır). `variables/<c>.dsn#<c>` identity'lerinde `set` ve `remove`: type, axis (yeni mode ilk mode'un değerini kopyalar; axis kaldırılınca entry ilk mode değerini alır), scope, metadata, group'lar, entry'ler ve mode değerleri; entry'yi aynı collection'da `before`/`after` ile taşıyan `move` ([08](language/08-document-editor.md) §8.3).

  `page` açık page'in dosyasıdır; sonuç komuttan sonra açık olan page'i verir. `add`, `create` ve `rename` adsız verilirse engine'in adını alır ([08](language/08-document-editor.md) §8.7 madde 2).

  `duplicate`, `add-asset`, `fix`, `undo` ve `redo`; `create`'in diğer kind'ları; Thing declaration entry'leri, type alanlarını ve parametreleri taşımak, sample içerikleri, manifest option satırları; field ve parameter `rename` işlemleri; canvas node'u ve declaration node'u seçmek henüz desteklenmez. Yayınlanmış type veya contract üyesini yeniden adlandırmak gerçek son yayın baseline'ını gerektirir; bu API baseline taşımadığı için işlem reddedilir.

  Tek komut sonuç belgesinin tamamını kontrol eder. `run-commands` birbirine bağlı declaration'ları bir listede kurar ve sonunda gerçek checker'dan geçirir. Son kontrol reddederse `document` değişmez; ayrı `draft` yalnız tasarımın düzeltme için gösterebileceği adaydır. Parse veya yapısal hata aday üretmez. Önceki kontrol önbellekten gelebilir (aşağıda).
- **Genel yazarlık API ve seçenek modeli.** `authoring::Session`, aynı parser/checker/editor üzerinden bellekte dosya açma, inspect/check/format, seçenek sorgusu, revision korumalı preview ve apply sunar; son kabul edilmiş komut işlemi host tarafından bir kez alınabilir. `desen api` ve `desen mcp` aynı oturumun yerel stdio taşımalarıdır; hesap, provider veya App işlemi içermez. `--package` ile IDE host'u klasörü işin kapsamıyla model çağrısından önce açar, `open` sunmaz ve değişiklik kümesini disk korumalı kaydeder: yalnız değişen dosyaları yazar, başka hiçbir girişe dokunmaz, beklemediği içeriği ezmez veya silmez ([sözleşme](authoring-api.md#paket-klasörü-ve-disk-korumalı-kayıt)); host'un sunduğu method'lar core'un tek `Methods` değeridir. Yeni dosyaları yalnız sahibine açık geçici klasörde hazırlar; değiştirilen dosyayı hazırlananla platformun ad değiş tokuşuyla tek adımda yer değiştirir (yol hiç boş kalmaz), yeni dosyayı yalnız boş yola bağlar. Son adımdan sonra girdilerini değiştirdiği her klasörü sync eder; sync edilemeyen klasör yazma hatasıdır. Ardından, özgün dosyaları bırakmadan, son çıktı kümesini diskle doğrular ve klasörü açılıştaki yoldan yeniden açar; taşınan özgün dosyaları bırakma, hiçbirini bırakmadan önce kendi okumasıyla doğrular. Ayrışmada (bırakmanın bu okumasında görülen dahil) yalnız kendi koyduğunu geri alıp dış içeriği korur, kalanları kurtarma makbuzu olarak adlar ve onaylamaz. Durdurulmuş bir kaydın bıraktığı geçici klasörün yanında başlamaz. Kalıcı yazdığı checkpoint'i ancak bundan sonra `Session::acknowledge` ile oturuma bildirir; değişiklik günlüğü yalnız son kayıttan sonrasını tutar, taze `open`'ın okuyucusunun reddedeceği dosyayı (ör. 1 MiB'ı aşan `.dsn`, D6008) checkpoint'e almaz; checkpoint'leri ve bekleyen işlemleri tek ölçüyle, kodlanmış kayıt byte'larıyla tutar ve tutamayacağı ya da kodlaması geri okunmayan düzenlemeyi kabulden önce `journal-full` ile reddeder ([günlük](authoring-api.md#değişiklik-günlüğü-ve-checkpoint)). Adsız `add`, `create` veya `rename` kaydının bulgusu, o node'a ad veren sonraki `rename` ile ya da node silinince kalkar; node, işlemi kabul eden çalıştırmanın izinden okunur, bu yüzden ara adımı tek başına geçersiz atomik işlemde de bilinir ([08](language/08-document-editor.md) §8.4 madde 6). Bugünkü sınırlar: kayıt manifest `engine`'ini yeniden hesaplamaz ([02](language/02-package.md) §5.3, [08](language/08-document-editor.md) §8.10 madde 8; planlı), bu yüzden eskimiş `engine` değeri olan package `not-runnable` (D6101) ile kaydedilemez; diskte değişen dosyayı [08](language/08-document-editor.md) §11.3'teki gibi birleştirmez, `stale-disk` ile reddeder (planlı; [kurucu sorusu](founder-questions.md) 6). `desen mcp` ortak agent hattının `desen-agent` parçalarını kullanır: ontoloji öncelikli rehber, açıklaması politikayı taşıyan ve `add`/`create`/`rename` için ad isteyen tek araç tanımı, MCP yaşam döngüsü ve `desen-work` bağlam mesajı. Mesaj kapsamı gösterir; oturum onu `open` alınca uygular. Kapsamlı oturum tabanın token politikasını açılışta bir kez okur ve onu zayıflatan adayı her modda, `existing` dahil, `policy-weakened` ile reddeder; review kapsanan satıra ya da `new` modunda `data.schema` sütunlarından türeyen tasarım değeri sınıfındaki satıra yazılan literal'i engelleyici `token-literal` bulgusuyla bildirir ([sözleşme](authoring-api.md#çalışma-kapsamı)). [Protokol](authoring-api.md) ve [test durumu](authoring-api-tests.md) ayrı kayıtlıdır.
- **Kısmi tipli değer kurucu.** `Editor::value_builder`, gerçek checker kapsamıyla skaler değer/referans, koşul ve temel operatörler, list/action listeleri, tipi bilinen record alanları, desteklenen `state.local` entry'leri, state action'ları ve unary contract çağrısı kurar. Record'un required alanları açıkça seçilmeden tamamlanmaz; nested/optional alanlar aynı taslağı kullanır. Bind argument'ında uygun yazılabilir görünür `$…` hücreleri ve doğrudan record alanları seçilir; aynı alanlara state action kurulabilir. Record üye yolu ayrı salt okunur gezginle kademeli açılır; index ve selector operand'ları aynı tipli taslak sorularıyla kurulup gezgine döner. Named optional record alanları checker/atanabilirlik/convert yolunda aynı kuralı taşır; aynı instance'ın canonical adımları aynı/prefix bind yolları D1103, salt okunur bind hedefi D2706'dır. Taslak belgeye yazılmaz; tamamlama açık hole ve snapshot kimliği kontrolünden geçer. Tipli map ve adsız record anahtar/değer soruları, aynı join konumundan alan adı önerileri eklendi; üç test aynı tabanda RED ve yeni kaynakta GREEN, core 1625 pass/0 fail/4 mevcut ignored verdi. İç içe listelerde aynı record konumu üzerinden join ad önerisi ve koşul dalına özgü checker kapsamı eklendi; optional leaf iç parçası `none` alabilir. Görünür okuma tipi ile declared yazma tipi ayrı sorgulanır. Yazma hedefindeki index/selector operand'ları gerçek daraltılmış okuma bağlamında kontrol edilir; hedefin declared tipi daraltılmaz. Optional index tanısı okumayla aynı D2301 kuralındadır. Sorgu yalnız seçili occurrence'ı tutar, normal runtime kapsam envanteri oluşturmaz. Doğrudan presence test, custom/capture/listen/handle handler kökleri ve payload alanları aynı checker sorgusunu kullanır. Whole `event` ve doğrudan record alan referansları checker'dan alınır; alan keşfi seed başına bir adım olup bütün tip DAG yollarını açmaz. Record descendant gezgini yalnız seçili prefix'in doğrudan alanlarını açar; Browse bir değer cevabı değildir, Use bütün taslakla yargılanır. Source/handle/file alanları ortak checker kataloğuyla, `self`/`parent` ve parametresiz thing capability'leri seçili prefix üzerinden keşfedilir. Named/optional receiver lookup ve presence daraltması ortak type view kullanır; son named/key kimliği korunur. Alias üzerinden literal kabulü, optional eşitliği, `??`, `in`, finite-match ve tree children denetimleri de bu görünümü kullanır; declared write tipi optional receiver'dan türetilmez. File/handle iç alanlarına yazma D2706'dır, bütün referans cell'i değiştirilebilir; source overlay izinleri ayrıdır. Nested index/selector, selector içi overlap koşulları, Back/Cancel ve birleşik nesting reddi API'de doğrulandı; Use ana satırı global judge'dan geçirir. Parametreli readout/payload ve concrete minimum-arity call paketi aynı sorulardan kurulup salt okunur sonuç gezginine döner. Altı son API testi tabanda offered-call yokluğunda RED ve aynı baytlarla GREEN; aynı harness ile core 1677 pass/0 fail/4 mevcut ignored verdi. Bu, canlı/runtime readout kabulü değildir. Generic list/collection ve numeric çağrıların ilk prototipleri checker’ın aynı argument matcher’ına bağlandı; gerçek cevap ile özel tanık ayrıdır. Beş son test tabanda reddedilip aynı baytlarla geçti; aynı GREEN harness core 1682 pass/0 fail/4 mevcut ignored verdi. İç koşul/list hole’ları aynı checker’dan toplu sorulur; authored değer ve presence daraltması korunur. Üç son regresyon tabanda reddedildi, yeni kaynakta önceki beş kontrolle 8/8; aynı harness core 1685 pass/0 fail/4 mevcut ignored verdi. Plain/Lit optional/variadic argument’lar tamamlanmış call prefix’ine tek tek eklenir; mevcut cevaplar ve varsayılanların yazılmaması korunur. Üç son test tabanda Add operation yokluğunda RED/yeni kaynakta GREEN; core 1688 pass/0 fail/4 mevcut ignored verdi. Append geçmişi tek gerçek başlangıç anchor’ını paylaşır; bütün büyüyen Vec geçmişini tutmaz, Back prefix’i gerektiğinde normal checker’dan geçirir. Tam çağrı check/format maliyetinin sabit olduğu iddia edilmez. Diğer iç ifade biçimleri, genel T/record/domain tanıklarının bütünü, callback/lambda, match ve kalan declaration biçimleri açıktır; §8.6'nın tamamı uygulanmış değildir. `Editor::options` ve `complete` yapısal seçenekleri aynı global geçerlilik kuralıyla kullanır.
- **Gözlenebilir veri sırası.** State, derived/projection, copy/parameter, changes watcher, persistence ve history iç içe map/record entry sırasını korur ([07](language/07-runtime.md) §5.3). Dilin `==` karşılaştırması değişmez. Atomik `run-commands` ve authoring preview/apply yalnız sıra değişen komutu da aynı authored belgeyle geçirir.
- **Checker önbelleği.** Checker son kontrol ettiği birkaç belgenin sonucunu tutar; bir komutun sonuç belgesi sonraki komutta ve canvas'ta yeniden kontrol edilmez. Bir belge hem canonical metniyle hem yazıldığı haliyle bulunur: checker ikisini de okur (D6202 belgeyi normal formuyla karşılaştırır, konumlar canonical metindendir). Normal formu olmayan bir node taşıyan belgenin canonical metni yoktur ve önbelleğe girmez. Canvas'ın derlenen belgeleri de böyle bulunur. Checker ayrıca dosya başına önbellekler: değişmeyen dosyayı yeniden hazırlamaz, başka dosyalardan okuduğu adlar ve kök arayüzleri değişmeyen bir dosyanın yürüyüşünü yeniden kullanır ([08](language/08-document-editor.md) §8.1 madde 3; [performans](performance.md)). `run-command`'ın maliyeti önbellekten bağımsızdır ([05](language/05-expressions-types-functions.md) §15.9).
- **İç içe canvas'lar.** Canvas'ta değerlendirilen bir `expand` bir canvas daha açar. En çok EMBED_DEPTH (4) canvas iç içe açılır; daha derin bir `expand` R7213 ile başarısız olur ve o canvas hiçbir şey göstermez ([08](language/08-document-editor.md) §9.1 madde 7, [07](language/07-runtime.md) §16). Desen App bu sınıra hiç varmaz: canvas'ta çizilen editor proje açmaz; `empty` örneğinde kendi canvas'ı boştur, `in-use` örneği ise state'indeki küçük örnek projenin screen'ini bir iç canvas'ta çizer (derinlik 2).
- **Genel CLI ve dağıtım.** Rust `desen check`, `fmt`, `pull`, `register` ve `run` uygular ([09](language/09-engine-publish-security.md) §11). Çekiş hash, kimlik, sürüm ve engine doğrular; kaynağı ve kardeşi binding iskeletini yazar. Kayıt gerçek binding metnini ve engine sürümünü kullanır; güncelleme yerel kaynakları ve binding metnini korur. `run`, kendi kurulumundaki web engine'i loopback'te sunar. `serve` geliştirme yardımcısı olarak kalır. Bağımsız dağıtım Node/npm istemez; npm aynı native CLI'a yönlendiren isteğe bağlı katman ve web SDK'dır. Public `desen.run` 0.1.0-dev.9 kurulumu Apple Silicon macOS ve x64 GNU/Linux'ta temiz prefix, gerçek HTTPS, araçsız `PATH`, `pull`, `check`, `register` ve kayıtlı sürümü yeniden çekme ile doğrulandı. Linux'ta çekilen paketlerin `run` HTTP çıktısı da sınandı; macOS'taki gerçek App kanıtı native shell ile alındı. Diğer hedefler doğrulanmadan yayımlanmaz. HTTPS macOS'ta işletim sisteminin libcurl'ü üzerinden yürür ([karar](decisions/native-cli-distribution.md), [dağıtım makbuzu](../apps/desen-app/docs/releases/beta9.md)).

Runtime, layout, text, renderer ve shell aşağıdaki genel alt kümeyi uygular; destek App’in kullandığı parçalarla sınırlanmış bir özel durum değildir. Canvas düzenleme modundadır: açık page’in üst düzey thing’lerini `expand` açar; tasarımın ifadeleri değerlendirilir ama handler'ları, trigger'ları ve lifecycle event'leri hiç çalışmaz ([08](language/08-document-editor.md) §9.1, §9.3). Canvas'ta çizilen package da bu alt kümeyle sınırlıdır.

## Platform ve uyumlu yayın

Web, macOS ve iOS ortak Core/Frame sözleşmesini kullanır. UIKit shell’i genel touch, klavye/IME, seçim menüsü, lifecycle, tick, çizim, saklama ve HTTP köprülerini taşır; App’e özel bir yol içermez. Native ortak politika `desen-shell-native`, Apple API paylaşımı `desen-shell-apple` alanındadır.

Kurulu build bir registry tanımlamışsa kendi gerçek binding byte’ları, engine sürümü ve platformu için uyumlu yayını sorgular. Ortak `desen-shell/src/update.rs` kararları; web’in `release.js` ve native’in yükleme/ağ/depolama uyarlamaları tarafından kullanılır. Hash/kimlik/sürüm/uyum doğrulanmadan kaynak etkinleşmez; geçerli Current/LastGood veya gömülü kaynak güvenli geri dönüşü sağlar. Registry tanımlamayan tüketici kendi kaynağını çalıştırır; düz `desen run` kendiliğinden uzak ürün dağıtımı oluşturmaz. Yeni build kaydı eski build’in uyum seçimini değiştirmez.

Geliştirme, simülatör, fiziksel telefon ve public servis kanıtları [native platform kararında](decisions/native-shell-publication.md) ayrılır. iOS shell’in varlığı App Store/TestFlight kabulü veya CPU renderer’ın ticari mobil yayına yeterli olduğu anlamına gelmez. Ortak CJK ve renkli emoji font eksiği sürer; platform fontuyla örtülmez.

## Dosya seçimi ve oturum

Genel `invoke` altyapısı `system.file.open/save`, `system.directory.open` ve `system.store.create/open/read/write/history/export` isteklerini taşır. Sonuç `network.response` üzerinden gelir; diğer system request'ler henüz R7403 verir. Dosya yolları göreli, depoya erişim shell'in çalışan package'a verdiği opak capability'dir. `open`, seçilen klasörde geçmiş yoksa yalnız dosyaları okur; capability ve geçmiş üretmez. `create`, `open` ve `export` kullanıcı etkinleştirmesi ister; `read`, `write` ve `history` verilmiş capability ile arka planda çalışır. Kalıcı revision geçmişi depo klasöründe, `desen.package` kaynaklarının dışında tutulur; başarı dayanıklı yazmanın makbuzudur. App klasör içe aktarma ve bootstrap yazarlığında bu genel depo yeteneklerini kullanır. Hesap projelerinin kayıt, geçmiş ve export akışları genel contract action'larıdır; engine App’i veya hesapları tanımaz. `clear-history $s` yalnız oturumdaki genel undo stack’ini temizler.

Yayınlama App'in genel contract action'ıdır. Genel binding adapter gerçek HTTP isteğini gönderir; registry servisi doğrulanan paketi immutable archive olarak kaydeder ve semver sonucunu verir. Bu çağrı engine'e App'e özel yayın komutu eklemez.

## Dil yapıları

**Dosya türleri** ([02](language/02-package.md) §3, [01](language/01-syntax.md) §6.2–§6.4):

| Dosya | Kullanılan |
|---|---|
| `package.dsn` | `desen 1` header'ı ([01](language/01-syntax.md) §7.14), `package`, `version`, `engine`, `entry` ([02](language/02-package.md) §5). `uses` ve `renames` yok. |
| `pages/*.dsn` | `page-file`: page başlığı, canvas placements ve sıfır ya da daha çok bağımsız thing ([01](language/01-syntax.md) §6.7). |
| `contract.dsn` | Adlandırılmış type'lar ve stream olmayan action üyeleri; App yayın isteğini bu genel interface ile tanımlar. |
| `samples/*.dsn` | Üye yaratılırken boş sample dosyası oluşturulur; parse ve format işlemleri dosyayı korur. |

`contract.dsn` kontrol edilir; stream olmayan action çağrıları binding adapter üzerinden çalışır. Genel editor modeli `types.dsn` declaration'larını da düzenler; App yayın sonucunun adlandırılmış type'ını `contract.dsn` içinde tanımlar. `variables/` desteği kısmidir (Bu sürümün dışında listesi). Sample oynatma, asset çözme ve çalışan package'ın `packages/` veya `embedded/` içeriğini yüklemesi bu kapsamın dışındadır. `.dsn` gramerleri tam parser'dadır.

**Satırlar.** `thing` satırı ve child'lar, property satırları, sadece instance'larda argument satırları (D3009), yorumlar ve note'lara bağlanmaları ([01](language/01-syntax.md) §3, §6.7). Canonical sıra ve boş satırlar [08](language/08-document-editor.md) §3, §4.1'dedir.

**Key biçimleri** ([01](language/01-syntax.md) §6.12, [06](language/06-behavior.md) §3):
- Kullanılanlar: plain key (leaf, shorthand'li group, alias, mode group, declaration, `structure.each`); argümansız event key (`interaction.pointer.click`, `input.commit`, `lifecycle.mount`, `lifecycle.layout`); filtreli `interaction.keyboard.shortcut`; `events.on.<name>`; `logic.when(e, changes)`. Runtime filtreli `key` ve `shortcut` satırlarını capture ve listen dahil aynı dispatch'te seçer.

**Değerler ve ifadeler:**
- Literal'ler: number (`-16` dahil), px length olarak number, duration (`16ms`, `500ms`), `#RRGGBB` color, text ve interpolation (text, number, path, symbol; [05](language/05-expressions-types-functions.md) §11), boolean, `none`, symbol, path değeri (`structure.each`), list, record, noktalı key'li record (`structure.example`) ([01](language/01-syntax.md) §5).
- Declaration değerleri: `state.local`, `state.derived`, `state.persistence` (`key "…"`), `state.history`, default'lu `structure.parameters`, payload'lı `events.custom` ([04](language/04-state-data-contract.md) §1.2). `structure.each` repeat'i `as $a, $b` ve `key e` ile ([03](language/03-things.md) §8).
- İfadeler: `$x`, `self`, `event`, `@name`, `@{e}`; member erişimi, capability okuması ve parametreli readout çağrısı ([05](language/05-expressions-types-functions.md) §6); `m[k]`, `xs[i]`, `x[tree f: v]` (§9); bir ve iki parametreli lambda'lar (§14.4); `+ - *`, `== != > >=`, `in`, `not in`, `and or not`, `??`, `? :` (§7); subject ve guard `match`, pattern olarak symbol, `a | b`, type test (`expr`) ve `_` (§10); narrowing (§8.5); `any` cast'leri (§12).
- `file` değerleri ([05](language/05-expressions-types-functions.md) §3.6): `name`, `type` ve `size` okunur. Bu engine image çözmez; PNG ya da JPEG imzalı bir dosyanın `image` alanını okumak runtime'da R7403'tür.

**Type'lar** ([05](language/05-expressions-types-functions.md) §3–§5): `text`, `number`, `boolean`, `length`, `path`, `time`, `duration`, `file`, `handle<T>`, `any`, `list<T>`, `map<T>`, `T?`, symbol union, inline record type; engine type'ları `desen::Point`, `desen::Rect`, `desen::SchemaEntry`, `desen::SchemaArgument`, `desen::Diagnostic`, `desen::Package`, `desen::Page`, `desen::Thing`, `desen::CanvasNode` (keyed, `key id`), `desen::Scope`, `desen::Example` ve `desen::Command` (§4; [08](language/08-document-editor.md) §1, §8.3, §9.2).

**Action kelimeleri** ([06](language/06-behavior.md) §2):
- Kullanılanlar: `set` (lvalue adımları `.f`, `[k]`, `[tree f: v]`; olmayan map key'ini yaratır), `let`, `add … to` (list), `remove … from` (map key'i), `emit N` ve `emit N { … }`, `if … then … else …`, action slot'unda guard `match`, action listeleri (boş `[]` kol değeri dahil), `undo`, `redo`, `clear-history`, `group-history`, `prevent`, action `each`, `navigate screen [arguments] [replace]`, `navigate back` ve `open url`; `invoke` (dosya/klasör seçimi, sürümlü depo ve stream olmayan contract action'ları) ve `cancel`.
- `focus` ve literal `focus none` genel odak isteklerini üretir; istekler ilk layout pass'inden sonra uygulanır.
- `copy` text veya JSON'a eşlenebilen değeri gesture chain içinde commit'te panoya yazar; özel JSON girdisi aynı package'a yapılan paste'te, sistem panosunun metni hâlâ eşleşiyorsa okunur. Handle sonucu bekleyen `copy` henüz desteklenmez (R7403).

**Yapı** ([03](language/03-things.md)):
- Template ve instance: `structure.template`, `structure.parameters`, argument'lar, `structure.example` (§2–§4, §6).
- Custom event'ler: template root'un `events.custom`'ı interface'tir, instance `events.on.press` ile tepki verir; template layer önce çalışır (§5, [06](language/06-behavior.md) §4.8).
- `structure.each`: list ve symbol list source'ları, instance üzerinde, keyed (§8).
- `structure.spread` ve property önceliği: açık satır spread'i yener, `none` veren satır spread'e düşer (§9, §11).
- Recursion: `node-view` kendini `structure.each` altında instance eder (§10).
- Launch screen'i `entry` belirler; diğer bağımsız Screen'lere `navigate` ve route üzerinden geçilir (§12–§13).
- `bind` parameter'ları yayın penceresinde kullanılır; route'lar App ve Docs'un Page adreslerini taşır. `things` slot'u ortak editör şablonuna hesaplı veya demo proje kontrollerini taşır. `structure.package` mevcut App tasarımında kullanılmaz; destek sınırları yukarıdadır.

## Property'ler

Desen App'in yazdığı ve okuduğu path'ler, domain'e göre:

| Domain | Yazılan satırlar | Okunanlar | Kurallar |
|---|---|---|---|
| IDENTITY | `identity.id` | `@{…}` araması | [schema/01](language/schema/01-geometry-layout.md) I1 |
| EXISTENCE | `existence.mounted` (ifade), `.visible` (ifade), `.enabled` (ifade) | effective `existence.visible`, `.enabled` | E1–E3 |
| GEOMETRY | `geometry.size` (shorthand), `.width`, `.height` (px, `fill`); `geometry.position` (`relative`, `absolute`), `.x`, `.y`, `.alignment` | `geometry.space.bounds(space)`, `geometry.space.content(space)`, `geometry.space.convert(p, from, to)` | G1, G3, G5, G13 |
| LAYOUT | `layout.flow` (`horizontal`, `vertical`, `overlay`, `free`), `layout.distribution.gap`, `.padding` (group, `horizontal` ve `vertical` alias'ları, `start`, `end`) | `layout.flow`, effective `layout.direction`, `layout.distribution.padding.start`, `.end`, `.top` | L1–L6, L9–L11, L13–L15 |
| APPEARANCE | `appearance.fill.color`, `appearance.border.width` (group, `top`, `start`, `end`), `.border.color`, `.border.radius`, `appearance.clipping` | — | [schema/02](language/schema/02-appearance-content.md) PA1, PA3, PA4, PA6, PA9, PA10 |
| CONTENT | `content.text.value`, `.size`, `.weight` (400, 600), `.fill`, `.font` (`mono`), `.vertical-alignment` | — | TX1–TX5, TX8, TX9, TX11, TX14 |
| INTERACTION | `interaction.pointer.click`, `.pointer.passthrough`, `interaction.cursor` (`pointer`, `crosshair`, `default`), `interaction.focus.focusable` | `event.position(space)` | [schema/03](language/schema/03-interaction-input.md) P1, P3–P5, P7 |
| MANIPULATION | `manipulation.movable.axis`, `.start`, `.move`, `.end`; `manipulation.resizable.axis`, `.lock-aspect-ratio`, `.start`, `.resize`, `.end` | `event.offset(space)`, `manipulation.dragging`, `manipulation.editable` | [schema/03](language/schema/03-interaction-input.md) C7, C8, M1 |
| SCROLL | `scroll.scrollable`, `scroll.axis`, `scroll.zoom.min`, `.max`, `scroll.pan.bounds`, `scroll.virtualization` | — | S1–S9, S12, S13 |
| INPUT | `input.value`, `input.type: line`, `input.readonly`, `input.commit` | `event.value` | I1–I7, I9, I10 |
| STATE | `state.local`, `state.derived`, `state.history` | `$x`, `state.history.can-undo`, `.can-redo` | [04](language/04-state-data-contract.md) §1–§2, §4 |
| LOGIC | `logic.when(e, changes)` | `event.value`, `event.previous` | [07](language/07-runtime.md) §6 |
| EVENTS | `events.custom` (payload'lı), `events.on.<name>` | `event.value` | [06](language/06-behavior.md) §4.8 |
| DATA | — | `data.schema.entries`, `data.package.files` (global) | [schema/04](language/schema/04-state-logic-data.md) DATA |
| NAVIGATION | `navigation.route`, `.transition: instant` | `navigation.history` | [schema/04](language/schema/04-state-logic-data.md) N1–N4, B3 |
| ACCESSIBILITY | `accessibility.role` (`heading`, `button`, `toolbar`), `.label`, `.state.selected`, `.state.current`, `.state.pressed` | — | [schema/05](language/schema/05-motion-responsive-system-structure.md) A1–A4 |
| LIFECYCLE | `lifecycle.appear`, `.disappear` (oturum kontrolü ve iptal); `.layout` (tamamlanan boyutlandırmayı yazar) | — | [07](language/07-runtime.md) §7.2–§7.3, §8.3–§8.4 |
| STRUCTURE | `structure.screen`, `.template`, `.instance`, `.parameters`, `.example`, `.each`, `.spread` | — | [03](language/03-things.md) |

- **Convention'lar** ([schema/03](language/schema/03-interaction-input.md) Evrensel davranışlar): C1 (butonlar ve satırlar), C13 (clipboard), C14 (üç scroller), C15 (canvas zoom'u), C17 (satır input'u).
- **Bind leaf'ler** ([schema/00](language/schema/00-model.md) §9): `input.value` two-way (`$text`, `$identity`); `input.selection`, `scroll.offset` ve `scroll.zoom.value` uncontrolled. `interaction.focus.focused` uncontrolled, tek ve iki yönlü source'ları izler.

### `data.schema`'nın tamamı okunabilir olmalı

- `self.data.schema.entries` her entry'yi ontology sırasıyla ve bütün alanlarıyla verir ([schema/00](language/schema/00-model.md) §2, §5, §10 madde 9). Panel satırlarını `class`, `shorthand`, `composite`, `key`, `arguments` (`required`) ve `path`'ten kurar; eksik bir entry panelde satırsız kalır.
- `check-value` ve `format-value` her key'in `type`, `range`, `static` ve `syntax` alanlarını kullanır.
- Canvas her spread edilebilir leaf'i `structure.spread` ile tasarımın thing'ine uygular; runtime cast'i ve coverage satırın type'ına göredir ([03](language/03-things.md) §9, [schema/00](language/schema/00-model.md) §7).

### Canvas'ta çizilen tasarım satırları

- İlk kabul testinde bir tasarım thing'inde görünür etkisi olması gerekenler editor'ün kendi görsel satırlarıdır (yukarıdaki GEOMETRY, LAYOUT, APPEARANCE ve CONTENT satırları ve INPUT'un `input.value`, `input.type: line`, `input.readonly` satırları; böylece [sürüm 1](../apps/desen-app/docs/version-1.md)'deki gibi `input.*` verilmiş bir thing input gibi görünür) ile canvas'ın `geometry.position` eşlemesidir (`fixed` → `absolute`, `sticky` → `relative`; [08](language/08-document-editor.md) §9.3 madde 5). Sonsuz çalışma alanındaki root kendi boyutuyla ölçülür; görünür canvas boyut referansı değildir. Screen root'ta `fill` checker ve runtime tarafından reddedilir; property seçenekleri aynı bağlamı kullanır. Çizimin viewport'u kendi yerel kutusunun ölçüsüdür (§9.3 madde 6).
- Diğer her spread edilebilir leaf kabul edilir, kontrol edilir, saklanır ve önceliğe girer; görsel etkisi Bu sürümün dışındadır.
- Canvas'ta etkisiz path'leri ([08](language/08-document-editor.md) §9.2 madde 2) `expand` `properties`'e hiç koymaz; `node-view` 08 §9.3'teki gibidir.

## Function'lar

| Grup ([05](language/05-expressions-types-functions.md) §15) | Function'lar | Kullanıldığı yer |
|---|---|---|
| collection (§15.4) | `count`, `filter`, `find`, `first`, `reverse`, `slice`, `some`, `sort`, `concat`, `flatten`, `compact`, `map`, `range`, `entries`, `keys`, `to-map` | panel filtresi, page'ler, belge ve canvas listeleri, seviye ve kapsam, `$texts` |
| text (§15.3) | `starts-with`, `split`, `join`, `trim` | identity'ler, seviye ve kapsam, commit |
| geometry (§15.2) | `inside`, `rect` | canvas isabeti, seçim işareti |
| time (§15.7) | `now` | canvas'ın saati (`state.local` default'u) ve tasarımın otomatik kayıt zamanlaması |
| data (§15.8) | `get`, `tree-path`, `tree-flatten`, `tree-entries` | belge identity'leri, isabet, Layers |
| document (§15.9) | `check-value`, `format-value`, `parse-key`, `parse-value`, `parse-type`, `parse-package`, `check`, `expand`, `examples`, `run-command`, `run-commands`, `value-controls`, `escape-identity`; `format-package` | panel satırları; seçilen projenin belgesi ve her örneği için canvas çizimi; Thing ve declaration komutları, ayrı declaration taslağı; belgeyi kayıt dosyalarına çevirmek |

- Function gibi çağrılan readout ve payload alanları: `geometry.space.bounds`, `geometry.space.content`, `geometry.space.convert` ([schema/01](language/schema/01-geometry-layout.md) G13), `event.position`, `event.delta` ve `event.offset` ([06](language/06-behavior.md) §4.2).
- Runtime'ın kütüphanesi bunlardan fazlasını taşır: Launch ve determinizm'deki R7403 listesinde olmayan her function'ı. Checker sabit çağrıları bu kütüphaneyle değerlendirir (Diagnostics › Bilinen sınırlar). Canvas'ta tasarımın ifadeleri de bu kütüphaneyle değerlendirilir.
- `check` bu engine'in checker'ının bildirdiği kodları (Diagnostics) ve required engine'i (`"N.0"`, bu build'in her yapısı minor 0'dadır) verir; `bindings` verilirse deploy check'in D45 kodlarını da ekler.
- `check-value` `parse-value`'yu içerir. `format-value(key, value, true)` tek satırdır; dosya yazdırma aynı printer'ı kırarak kullanır ([08](language/08-document-editor.md) §4.5).
- *env* function'ları ve CLDR ile tzdb verisi gerekmez ([05](language/05-expressions-types-functions.md) §14.6); number interpolation'ı locale'den bağımsızdır (§11).

## Engine davranışları

**Message, frame ve task** ([07](language/07-runtime.md) §2–§4):
- `load`, `launch`, `input`, `environment`, `tick`; frame adımları (§2.2). Motion adımında tasarım motion'ı yoktur, sadece engine animasyonları çalışır.
- Task'lar: launch, input, environment, layout, follow-up (release'ten sonra click), clock ve core gesture timer task'ı (autoscroll'un sentetik `move`'u; §3.5, §2.2 adım 2.3). Engine'in kendi zamanlamaları: caret'in yanıp sönmesi (§2.3), metin sürükleyerek seçme, taşıma ve boyutlandırma sırasında autoscroll ([06](language/06-behavior.md) §5.6). Tasarımın timer action'ları (`after`, `every`, `debounce`, `throttle`) yoktur.
- Transaction, savepoint, rollback (§4) ve follow-up bütçesi (§3.4).

**Reaktivite** ([07](language/07-runtime.md) §5–§9):
- Versiyonlu cell'ler, dinamik bağımlılık, lazy pull, derin eşitlik (§5).
- Reaktif `now(step)` en az 16 ms adımla Unix epoch'a hizalı saat kaynağıdır ([05](language/05-expressions-types-functions.md) §15.6). Değerlendirilmiş, mount'lu okuyucu düğümlerinin adımları uyandırma ister; son düğüm saat okumasını bırakınca veya unmount olunca kaynak bırakılır. Sessiz frame'de vade saati ilerletir ve bağımlı watcher'ları hesaplatır; kaçırılan adımlar message sırasıyla birleştirilir ([07](language/07-runtime.md) §3.5). Web ve macOS `schedule.due`'yu izler; web uzun vadeyi tarayıcının timeout sınırı içinde parçalara ayırır. Action ve default'taki okumalar görevin sabit saatini kullanır.
- `changes` watcher'ları: baseline, pending, round sırası (§6). `property-row`'un `$shown` izleyicisi ve başka bir seçimin hatasını ya da saklanmamış metnini tutan satırı sıfırlayan izleyicisi bunlardır.
- Maintenance: `existence.mounted`, keyed `structure.each` reconciliation, mount ve unmount sırası, `lifecycle.mount`, recursion sınırı (§8–§9).
- Performans: satırlar canonical key metniyle key'lenir ve seçim değişince mount'lu kalır; sadece gösterdikleri değer değişir. `scroll.virtualization` sadece layout ve paint'i keser ([schema/03](language/schema/03-interaction-input.md) S7). Ölçümler [engineering.md](engineering.md) Performans'tadır.

**Dispatch** ([06](language/06-behavior.md) §4):
- Bubble sırası, built-in'ler, emit kuyruğu (§4.4, §4.5, §4.8); template layer önce ([03](language/03-things.md) §5).
- Activation ve follow-up dispatch'ler (§4.9).
- Disabled ve passthrough thing'ler: canvas'ın çizdiği her thing ikisidir (§4.11, [schema/03](language/schema/03-interaction-input.md) `interaction.pointer.passthrough`).
- Hit-testing: ters paint sırası, clip, border radius köşeleri, passthrough (§4.12); hover ve cursor (§4.13, [schema/03](language/schema/03-interaction-input.md) P3–P5).
- Tüketilen input raporu (§9.5).

**Pointer** ([06](language/06-behavior.md) §5.1–§5.7): primary press, capture, release, click hedefi ve `count`; SLOP ve MULTI_CLICK ([07](language/07-runtime.md) §17). Genel `manipulation.movable` ve `.resizable` mouse/pen jestlerini üstlenir; böyle bir sürükleme click üretmez. Hareket axis ve bounds ile sınırlanan delta/offset olarak bildirilir; engine konum property'lerini değiştirmez. App'in sıradan canvas Thing'i bu olayları belge komutlarına bağlar. Seçim basışta yapılır ve bırakıldığında kalır.

**Touch** ([06](language/06-behavior.md) §5.8): bir dokunma dizisinin ilk teması press'i temas anında gönderir, hiçbir şey hover etmez. Claim'siz biten temas `release`, `interaction.gesture.tap` ve `click` üretir; focus, seçim ve caret yerleştirme tap'te olur. SLOP touch'ta 10 screen px'tir. SLOP'u geçen temas tek eksenli bir movable'ı yalnız baskın ekseninde claim eder; aksi halde wheel yönlendirmesinin o yönde seçeceği scroller'ı parmağın tersine kaydırır ve press'i iptal eder. İkinci temas ilk temasın press'ini ve claim'ini iptal eder. İki temasın uzaklığı touch SLOP'undan fazla değişince `interaction.gesture.pinch` başlar; `scale` başta 1'dir. Pinch, trackpad pinch'i gibi zoomable scroller'ı yakınlaştırır. Üçüncü temas yok sayılır. Web shell, core'un tüketmediği bir touch pinch'inde sayfayı tüketilmemiş ctrl+wheel'deki gibi kendisi yakınlaştırır. Düzenlenebilir metnin long-press ve seçim tutamaçları core'dadır (I3); iki temaslı rotate, touch'ta drag kaldırma, reorder ve kaydırma ataleti henüz yoktur.

**Genel taşıma** ([schema/03](language/schema/03-interaction-input.md) M1): `movable.axis`, `.bounds`, `.start`, `.move` ve `.end`; `position(space)`, `delta(space)` ve `offset(space)` payload'ları. Başlangıç kutusu jest boyunca korunur; tasarımın yazdığı yeni konum offset'e geri beslenmez. Odaktaki Thing ok tuşlarıyla, Shift ile 10 px adımla taşınabilir. Escape ve capture iptali `cancelled: true` ile biter; tasarım başlangıç değerlerini geri koyar. `manipulation.editable: false` kendi ve alt Thing'lerin hareketini engeller. Ancestor scroller'larda autoscroll aynı genel jest akışını kullanır. History'de jest ve tek ok tuşunun repeat dizisi birleşir. Drag-and-drop, reorder ve selection scope jestleri henüz desteklenmez; touch'ta movable yukarıdaki kurala uyar. Mouse/pen rotation desteği aşağıdadır.

Taşıma sırasında ilgili scroller'lar ve son hareketi/iptali gösteren layout anchoring düzeltmesini atlar; kamera doğrudan hareketi geri almaz ([schema/03](language/schema/03-interaction-input.md) S13). Olağan içerik değişimlerinde anchoring korunur.

**Input commit** ([sürüm 1](../apps/desen-app/docs/version-1.md) Properties panel; [06](language/06-behavior.md) §9.3, [schema/03](language/schema/03-interaction-input.md) I4):
- Enter ve ayrılma commit'i, `cause` ve `changed`.
- Focus'u input'tan alan bir press'te engine önce `input.commit`'i dispatch eder ve emit'lerini boşaltır, sonra press'i. Bu yüzden bir satırın komutu, press başka bir thing'i göstermeden önce çalışır.
- Composition sırasında Enter commit etmez ([06](language/06-behavior.md) §6.8).

**Genel boyutlandırma** ([schema/03](language/schema/03-interaction-input.md) C8, M1): `resizable.axis`, `.lock-aspect-ratio`, `.start`, `.resize` ve `.end`; gerçek kenar/köşe hit bölgeleri ve resize cursor'ları. Açık oran kilidi başlangıçta ölçülen oranı korur; sıfır boyuttan oran uydurulmaz. Engine boyut veya child satırı yazmaz. App'in kendi seçim template'i köşe kutucuklarını çizer, olayları genel boyut/konum komutlarına bağlar ve iptalde başlangıç belgesini korur. Child'lar mevcut flow, fill/fit, yüzde ve hizalama kurallarıyla yerleşir; ayrı bir auto-layout modu eklenmez.

**Genel döndürme** ([schema/03](language/schema/03-interaction-input.md) M1): mouse/pen köşe çevresindeki authored `rotatable.hit-size` ve `.hit-offset` alanlarından `start/rotate/end` üretir. Pivot, step snapping, yoğunluk, gerçek clip ve Escape korunur; engine geometriyi yazmaz. İki boyutlu z rotasyonu, scale/skew, translate ve origin yerleşim/çizim zincirinde kullanılır. İki parmak rotate ve üç boyutlu perspective bu kapsam değildir. [Regresyonlar](../crates/desen-core/src/engine/tests/resizable.rs) genel jestleri sınar.

**Focus ve klavye** ([06](language/06-behavior.md) §6–§7):
- Focusable olmak ve pointer press'in focus'u (§7.1, §7.4); scope kapanınca `previous`, Thing veya `skip` ile restore ve en yakın focusable ataya fallback (§7.5); `focus-visible` (§7.7); odaklananı gösterme (§7.8); Tab sırası (§7.9).
- Mount ve görünürlük değişiminde `autofocus`, bağlı `focused` değişimleri ve `focus` action'ları ilk layout pass'inden sonra spec sırasıyla çalışır (§7.2). Action operand'ının yolu ve key'leri çalışma anında sabitlenir; gerçek hedef reconciliation'dan sonra bulunur. Başarısız arama odağı korur; savepoint geri alınırsa isteği de düşer.
- Focus scope'ları: trap, yatay/dikey oklar, dört ok, grid, wrap, Home/End ve first/last/last-focused entry (§7.10). `selected`, seçim scope'ları henüz uygulanmadığı için ilk üyeye düşer. Typeahead erişilebilir adı (A4), yoksa okuma sırasındaki görünür alt ağaç metnini Unicode 16 NFC ve simple case fold ile arar; tampon 500 ms sonra veya odak kapsamdan çıkınca temizlenir (§7.11). İç içe kapsamlar ve template sınırları mount'lu ağacı izler.
- Key yönlendirme, key adları, auto-repeat ve aynı dispatch'te `key`/`shortcut` eşleşmesi (§6.1–§6.5). Built-in zincirinin kullanılan adımları (§6.6): 1 text düzenleme, 2 history, 4 Tab, 7 scope navigation ve typeahead, 8 activation, 10 clipboard, 12 scroll tuşları. `prevent` built-in zincirini iptal eder; text düzenlenirken komut modifier'ı olmayan düzenleme shortcut'ları eşleşmez.
- Activation tuşları web kuralıyla: Enter ve Space (§6.7).

**Text input ve IME:**
- C17: yazma, platform ailesine göre caret ve seçim tuşları, pointer ile caret, çift ve üç tık seçimi, metin sürükleyerek seçme, input'un kendi undo'su ve kaydırması, readonly ([schema/03](language/schema/03-interaction-input.md) I1–I10). `input.value` bir history state'ine bağlanıyorsa bind parameter'ları son hücreye kadar izlenir; input'un ayrı undo'su kapanır (I7).
- 18 Ekim ek UI kararı uygulandı: touch'ta çift dokunuş kelimeyi, üç dokunuş bütün input değerini seçer; mouse/pen üç tıkta paragrafı seçer. Ayrı touch press'lerinin konum toleransı 22 viewport px'tir. Aralık seçimi varken normal caret boyanmaz; başlangıç dairesi üstte, bitiş dairesi alttadır ve uçlarda normal caret ölçüsünde seçim rengi çubukları vardır. Tutamaç sürüklenirken uçlar birleşirse yalnız sabit mavi caret görünür; bırakma/iptal normal caret'i geri getirir. Tek caret'in altında daire yoktur; gerçek dikey caret'ten 10 viewport px sonrası sürükleme kurulur, kısa dokunuş normal focus ve klavye etkinleştirmesini korur. Aralık seçiminin iki dairesi aynı sahne layer'ının normal tasarımı üstündeki ortak etkileşim katmanındadır; gerçek owner/ancestor clip'leri ve üst sahne layer önceliği korunur. Ortak Core testleri ve 21 Ekim fiziksel iPhone kabulü [platform kararında](decisions/native-shell-publication.md) kendi sınırlarıyla kaydedilir. Bu sonuç bütün IME/dil ve cihaz durumlarının kabulü değildir.
- `secure-entry`: odakta ve ayrılınca her grapheme ortak paragraf yolunda `•` olarak çizilir; caret ve seçim gerçek metnin sınırlarını korur. Kopyalama, kesme, dışarı sürükleme, IME ve kendi undo'su kapalıdır; shell session güvenlidir, semantics değeri içermez (I8).
- Text-input protokolü: session ve text olayları ([09](language/09-engine-publish-security.md) §6).
- Web shell'de tuş, yapıştırma, `beforeinput` ve IME akışları desteklenir. İptal edilebilir `beforeinput` olmadan yalnız `input` olayıyla alanın DOM değerini değiştiren otomatik doldurma veya otomasyon akışı henüz motora aktarılmaz; sonraki session alanı motorun değeriyle eşler. Bu akış için genel `replace` desteği shell'de tamamlanmalıdır (§6.2).
- Clipboard ve tümünü seç: mod+c, mod+x, mod+v ve tarayıcının Edit menüsü ([schema/03](language/schema/03-interaction-input.md) M4, C13; [09](language/09-engine-publish-security.md) §4.4). Yapıştırılan metin mod+v'nin `key` input'unun `clipboard` alanıyla gelir; web shell onu tarayıcının `paste` olayından alır ([09](language/09-engine-publish-security.md) §4.4 madde 6).
- Unicode 16.0.0 verisiyle NFC, grapheme ve kelime sınırları, sıfır dependency ([07](language/07-runtime.md) §14 madde 9–10).
- Caret platform ayarıyla, yoksa CARET_BLINK ile yanıp söner ([07](language/07-runtime.md) §17).

**Scroll ve zoom** ([schema/03](language/schema/03-interaction-input.md) S1–S9, S12, S13):
- Scroller, offset, clip, wheel yönlendirme, shift+wheel, scrollbar; `unbounded` pan ve bir nokta etrafında zoom (S6); virtualization (S7); scroll tuşları (S9); anchoring (S13).
- Canvas'ta wheel ve iki parmak pan, ctrl+wheel zoom; web'de pinch ctrl+wheel olarak gelir ([09](language/09-engine-publish-security.md) §4.4). Trackpad momentum'u tarayıcının sıradan wheel input'ları olarak gelir ve wheel scroll'u kenarda durur ([09](language/09-engine-publish-security.md) §4.4 madde 3; C14, Platform hissi).
- Bilinen sınır: virtualization (S7) ekran dışındaki öğelerin yerleşimini ve çizimini atlar ama onları kurmayı atlamaz; mount edilen her thing iş yapar ([performance.md](performance.md) Neden). App'in ortak editöründeki `in-use` örneği, küçük örnek projenin `home` kökü seçili ve Properties paneli açık olarak çizilir. Genel ayıklama ve maddeleşme yol haritası hâlâ açıktır.

**Canvas'ta isabet ve seçim:**
- Desen App isabeti kendisi bulur ([08](language/08-document-editor.md) §9.4): canvas node'larının pre-order'ının tersi, `geometry.space.bounds(viewport)` ve effective `existence.visible`; sonra runtime instance hiyerarşisi (madde 2–3); App parent seçimini tek tıklamada korur, genel çift tıklama olayıyla ilk child’a geçer. Tasarımın `interaction.pointer.passthrough` değeri düzenleme seçimini etkilemez. Bağımsız kök adından seçilir ve kök hover'ı yalnız adından gelir; önceden seçili kök gövdesinden taşınabilir. Instance ancestor'ı bulunan iç Thing'lerde App resize/rotate bölgelerini açmaz; dış instance kökünde genel jestler kendi boyut/açı override'larını yazar. Bunlar App tasarımıdır; engine scroll offset'i ve zoom'dan geçen settled geometry'yi ([schema/00](language/schema/00-model.md) §10 madde 6–7) ve `@{}` id index'ini ([05](language/05-expressions-types-functions.md) §6.5) sağlar.
- Bilinen yaklaşıklık: `geometry.position.z`, clip eden atalar, transform ve yuvarlatılmış köşeler isabete girmez; dilde nokta isabeti readout'u yoktur.

**Layout** ([schema/01](language/schema/01-geometry-layout.md), [07](language/07-runtime.md) §7):
- Box model, direction, boyut (px, `fill`, `fit`), `horizontal`, `vertical`, `overlay` ve `free` flow'lar, self-alignment, `relative` ve `absolute` (L1–L6, L9–L11, L13–L15; G1, G3, G5).
- Layout phase, readout'lar, layout task ve sync step (§7): seçim işareti bounds okuduğu için layout feedback'ine girer; LAYOUT_PASSES ve R7205.

**Text** ([schema/02](language/schema/02-appearance-content.md)):
- Core'da shaping, BUNDLED_FONTS'un `sans` (400, 600) ve `mono` (400) face'leriyle; platform font'u yoktur (TX1–TX5; [07](language/07-runtime.md) §14 madde 12, §17).
- Satır kırma, dikey hizalama ve metrics, input'taki metin (TX8, TX9, TX11, TX14).
- Grapheme aralıklarıyla `runs` ve `run-styles`: font, boyut, ağırlık, italic ve tracking yerleşime; solid fill, background ve solid underline/strikethrough/overline çizime girer. Alan önceliği run → adlandırılmış stil → yerleşik stil → temel stildir; sonraki run yalnız verdiği alanları değiştirir (TX6–TX7). Tıklama handler'ından sonra link olayı, Tab/Enter, `focused-run`, aralığın reveal'ı, link semantics node'ları ve core'da link için assistive `activate` desteklenir. Varsayılan açma `https`, `mailto` ve `tel` içindir; `http` yalnız olayı üretir.
- `parse(text, markdown)`: CommonMark 0.31.2 ve GFM 0.29'un table, strikethrough ve autolink uzantıları; iç içe list/quote blokları ve table hücreleri dahil Block listesi ve text run'ları üretir ([05](language/05-expressions-types-functions.md) §16). Raw HTML düz metin olarak kalır; image alt metni stil aralıklarıyla döner. Task list ve özel uzantılar yoktur; tam uyumluluk corpus'u doğrulanmamıştır.
- Bilinen çizim sınırları: gradient text fill, dashed/dotted/wavy metin dekorasyonu ve text stroke çizilmez. Bidi sıralama ve package font aileleri henüz yoktur.
- Sayılar en kısa round-trip biçimiyle yazılır ([07](language/07-runtime.md) §14 madde 7).

**Boya ve semantics:**
- Kutu şekli, fill, solid border, clipping, boya sırası, kendi layer'ı olan thing'ler ([schema/02](language/schema/02-appearance-content.md) PA1, PA3, PA4, PA6, PA9, PA10). Caret, seçim vurgusu ve scrollbar'lar core'un rect part'larıdır ([09](language/09-engine-publish-security.md) §3.3).
- İki touch seçim tutamacının ayrı etkileşim katmanı PA9–PA10 istisnasıdır; normal içerik ve border sırası değişmez. Owner/ancestor transform, clip, opacity, blur, filter ve blend zinciri yardımcıya da uygulanır; backdrop yeniden boyanmaz. Yardımcılar normal içerikten ayrı birleştirilir.
- Rol, ad, state'ler ve link run node'ları semantics tree'ye girer ([schema/05](language/schema/05-motion-responsive-system-structure.md) A1–A4).
- Semantics tree'de olmayanlar: relation'lar ve verdikleri ad ve açıklama (A6); live region'lar ve duyurular (A5); `semantics.merge`; `level`, `position`, `set-size`, `orientation`, `shortcut` ve `language` satırları; `value.now`, `.min` ve `.max`; custom action'lar; `state.selected` ve `state.invalid` türetmeleri, çünkü bu engine selection scope'larını ve validation readout'larını tutmaz.
- Core'daki `assist` yalnız metin içi linklerin `activate` ve `focus` işlemlerini uygular; sıradan Thing'lerde `accessibility.actions.*` event dispatch'i ve varsayılan işlemler henüz uygulanmadı.

**Persistence** ([04](language/04-state-data-contract.md) §3):
- Engine `state.persistence`'ı taşır: SHA-256 adres, JSON blob (`expr` node'ları dahil), core'un store'undan okuma (store launch snapshot'ıyla başlar; [04](language/04-state-data-contract.md) §3.3), her commit'te `storage-write` ([09](language/09-engine-publish-security.md) §5.5). SHA-256 ve JSON kodlaması kendimizindir. App belgesi `state.persistence`'ı olmayan bir `state.local`'dır; hesap kaydı genel contract action'ları üzerinden App backend'ine gider.
- PERSISTENCE_QUOTA 1 MB; R7207, R7014, R7009.
- `state.persistence` yazımında "sessizce başarısız olmamalı" ([sürüm 1](../apps/desen-app/docs/version-1.md) Engine önkoşulları): tasarımın okuyabildiği bir kayıt hatası yoktur, tek yol runtime diagnostic kanalıdır ([10](language/10-diagnostics.md) §5.2). Web shell bu yüzden development'ta `diagnostics` çıktısını gösterir. Dosya kaydı farklıdır: `system.store` handle sonucu başarı makbuzunu veya hatayı tasarıma teslim eder.

**History** ([04](language/04-state-data-contract.md) §4):
- `state.history` her katmanda listelenen local state'ler için bir stack kurar. Mount ve ilk yerleşim başlangıç değerini kurar; undo adımı oluşturmaz. Task ve follow-up transaction yazımları birlikte kaydedilir; gesture, ok repeat'i ve ardışık text-input birleşmeleri genel kuralları izler. `group-history $x by k` ayrı task'ların aynı key'li step'lerini tek undo/redo adımında birleştirir; group dışındaki bir step, başka key, `undo`, `redo` ya da `clear-history` group'u bitirir, değişikliksiz task step eklemez (§4.3 madde 5). Yazma birleşmesi içindeki `group-history`, edit'ten önce veya sonra çağrılsa da kapanan birleşik step'i aynı gruba katar; bu geçişin gerçek assertion RED/GREEN'i ve pinli harnessleri `artifacts/claude-agent-token-handoff/codex-takeover/s6-typing` kaydındadır. Savepoint ve transaction rollback'i history'yi de geri alır. Başarısız savepoint içindeki `group-history`nin önceki committed adıma katılmaması ve sonraki iki Undo adımının ayrılığı `codex-takeover/s6-savepoint-existing` kaydında 1/0 ile ayrıca doğrulandı; tabanda GREEN olan bu kontrol yeni regresyon testi diye eklenmedi. En çok HISTORY_STEPS tutulur.
- `undo` ve `redo` normal state yazımlarıdır; watcher, persistence ve bind güncellemeleri çalışır. Snapshot'lar değişmez değerleri ve `file` referanslarını bellekte tutar; persistence'ın type kuralları değişmez. App’in yeni canlı arayüz adayında iki doğrulanmış parçanın gerçek Save/ACK2 sonrası tek Undo/Redo’su geçti; bu published-source veya tam App kapısı değildir ([App testleri](../apps/desen-app/docs/tests.md)). App belge ve template sunum konumlarını bu genel history ile geri alır; `run-command`'ın ayrı `undo`/`redo` komutları desteklenmez.

**Launch ve determinizm:**
- `load`: verilen `hash` ile archive'ın SHA-256 doğrulaması, archive, header, parse, check ve compile ([09](language/09-engine-publish-security.md) §7.1–§7.3); shell registry'den aldığı her archive'ı registry'nin hash'iyle yükler (§12.8); `bindings` çalışan package'ın adapter'ına yüklenir.
- Bu engine'in gerçeklemediği bir yapıyı kendi kodunda kullanan package load'da reddedilir: her kullanım konumuyla R7403'tür, `load-result`'ın sebebi `engine`'dir ([09](language/09-engine-publish-security.md) §7.3). `desen check` aynı kullanımları bildirir. Bu yapılar:
  - `scroll`, overlay açan `open`, `close`, handle sonucu bekleyen `copy`, `reload`, `after`, `every`, `debounce` ve `throttle` action'ları;
  - Dosya/klasör seçimi, dosya kaydı ve sürümlü depo dışındaki system `invoke` action'ları; sonucu stream olan contract `invoke` çağrıları;
  - `data.binding` key'i ve manifest'in `uses` item'ı;
  - `lower`, `upper`, `format-number`, `format-time`, `relative-day`, `format-relative` ve `highlight` function'ları; `numeric` ve `url` biçiminde `parse`; zone'u literal `utc` olmayan `time-parts` ve `make-time`.

  [Samples](samples/README.md) örnekleri bu yapıları kullandığı için bu engine'de yüklenmez.
- `launch`: her açılışta yeni seed ([09](language/09-engine-publish-security.md) §4.3), environment, storage snapshot'ı. Entry screen mount olur ([07](language/07-runtime.md) §11).
- Determinizm: sayılar, SplitMix64, sıralı map'ler ([07](language/07-runtime.md) §14). Headless testler kaydedilmiş message akışını yeniden oynatır ([09](language/09-engine-publish-security.md) §4.1).
- Runtime hatalarının konuma göre etkisi ve sınırlar [07](language/07-runtime.md) §15–§16'dadır.

**Binding adapter** ([04](language/04-state-data-contract.md) §10–§13):
- Adapter `load.bindings`'i okur; stream olmayan contract action'larının HTTP isteğini kurar, cevabı tipli JSON'la çözer ve hataları eşler. Eksik veya bozuk bindings yüklemeyi durdurmaz; çağrı `unbound` ile biter. Tasarımın `expand` gösterimleri bindings almaz. Bu destek `data.binding` source yüklemeyi veya `reload` action'ını kapsamaz; bunlar hâlâ R7403 ile reddedilir.
- `page`, `stream`, `multipart`, credential `store` veya `clear` kullanan bir binding runtime'da `unbound`'dur (R7302). JSON `file` değerleri salt okunur byte'larıyla RFC 4648 base64 olarak iki yönde taşınır.

## Diagnostics

Kodların anlamı ve seviyesi [10](language/10-diagnostics.md) §6'dadır.

**Parse:** D0 aralığının tamamı; D6001, D6002, D6004–D6009, D6102 (bilinmeyen ve tekrar eden item'lar), D6103. Asset'ler ve vendor edilmiş klasörler path'leriyle okunur: D6001, D6005 ve asset başına 16 MiB'lık D6008 onlara da uygulanır. Asset içerikleri (D6301–D6305), font adları (D6003, D6306) ve package'ın toplam boyutları (D6008) kontrol edilmez.

**Check, package için.** Desen App'in yapılarının kodları:

| Konu | Kodlar |
|---|---|
| manifest | D6101, D6102, D6104–D6106 |
| adlar, custom event'ler | D1001–D1008, D1601–D1603 |
| path'ler ve schema | D2101–D2106, D2108, D2110–D2114 |
| optional'lar, `match`, `event` | D2301–D2309 |
| type'lar | D2401–D2412 |
| ifadeler, function'lar | D2501–D2509, D2601–D2605 |
| key argument'ları, action'lar, yazma | D2701, D2704, D2706, D2707 |
| thing, template, instance | D3001, D3004, D3007–D3010, D3012–D3015 |
| state | D3102–D3105, D3110, D3113 |
| tekrar ve recursion | D3302–D3304, D3306 |
| event'ler | D3601, D3701, D3702, D3707 |
| `structure.example` | D3801, D3804, D3805, D3806 |
| accessibility (warning) | D5002, D5006 |
| belge | D6202, D6203 |

**Desen App sürüm 2.** Checker contract'ın kodlarını da bildirir: D4001–D4006, D4008–D4010. Deploy check D4501–D4513'ü core'da bildirir (`binding::deploy_check`); CLI'da `--bindings` ile çalışır.

**Bilinen sınır.** `check` function'ı ([05](language/05-expressions-types-functions.md) §15.9), `desen::Package`'a uyan ama dosyalara yazılamayan bir belgede (tam sayı olmayan `language`, klasörüne uymayan bir asset, aynı dosyaya düşen iki node, geçersiz bir vendored yol) D6204 bildirmez; `run-command` ve `expand` gibi R7005 ile başarısız olur.

**Check, tek değer için (`check-value`)** ([05](language/05-expressions-types-functions.md) §15.9):
- Panel sadece error'ları gösterir. Adlar ve package'tan gelen adaylar çözülmez ([05](language/05-expressions-types-functions.md) §15.9: okumalar, custom event'ler, asset, screen ve template adları, `alias::`, TYPENAME'ler, contract üyeleri), bu yüzden D10xx, D11xx, D16xx ve D40xx oluşmaz. Adların type'ı bilinmez; ondan doğan bir type hatası da oluşmaz, satırı yerinde `run-command` kontrol eder.
- Oluşabilenler: tek değerdeki D0 kodları; key biçimi ve class'ı (D2101, D2102, D2104, D2701); değerin türü ve type'ı (D2106, D2108, D2110–D2113, D2301–D2308, D24xx, D2503 dışındaki D25xx, D26xx, D2704, D2707); declaration entry'leri (D2411, D3010, D3103 sadece eksik ya da bozuk key için, D3104, D3105, D3110; key'in package'ta iki kez kullanılması `check`'in işidir); D3601, D3701, D3702, D6203.
- Panel atanabilen her entry'yi listelediği için D2108 bütün biçimler için gerekir: chord'lar, input mask'ları, SVG path data, URL'ler, keyframe'ler, aralıklar.
- Bilinen sınırlar: bu engine'in taşımadığı bir function'ın (Launch ve determinizm'deki R7403 listesi) sabit çağrısı check sırasında değerlendirilmez ([05](language/05-expressions-types-functions.md) §5.9 madde 2); onun için D2605 oluşmaz. Bir bağımlılık adı (`alias::name`) içeren sabit de değerlendirilmez. Yerleşim kuralları package olmadan bilinemez (örneğin `navigation.route` ve `system.window.title` için D3401); bu değerler saklanır ve etkisiz kalır. Keyed path'ler ve filter argument'ı olan event'ler key satırlarıyla yazılır ([schema/00](language/schema/00-model.md) §17 madde 3).

**Runtime ve load:** R7001–R7011, R7013–R7016, R7201–R7207, R7211, R7214, R7401, R7403. Teslimi tick'in `diagnostics` çıktısıyladır ([10](language/10-diagnostics.md) §5).

## Renderer ve shell

**Draw part'lar** ([09](language/09-engine-publish-security.md) §3):

| | Gereken | Bu sürümün dışında |
|---|---|---|
| `layer` | affine `transform` (scroll ve zoom için öteleme ve uniform scale), `clip` (rect ve radii) | projective transform, `opacity` < 1, `blend`, `filters`, `blur`, `backdrop`, `mask` |
| `rect` | bounds, radii, RGBA8 fill, dört kenar `solid`, `dashed`, `dotted` border | shadow'lar, gradient |
| `text` | glyph run'ları, RGBA8 paint | `stroke` |
| `path` | IME preedit'inin alt çizgisi (§3.3); glyph outline'larıyla aynı rasterizer | stroke'lu ve dash'li path'ler |
| `image` | — | hepsi |

- Resource'lar: `glyph` (outline command'ları). `color-layers` (emoji), `image` ve `media` Bu sürümün dışındadır.
- Kesik ve noktalı border deseni [schema/02](language/schema/02-appearance-content.md) PA4’teki kalınlık oranlarını izler; her köşede yeniden başlar. Bu ortak renderer desteğidir; App işaretlerinin rengi ve kullanımı App tasarımındadır.
- Kurallar: f32 çevirimi, row-major matris, premultiplied sRGB compositing, boya sırası, damage, resource yaşam döngüsü (§3.2), pixel snapping (§3.4). Hit-testing renderer'da değildir.

**Shell → core** ([09](language/09-engine-publish-security.md) §4):
- `load`: `DSNPKG1` archive'ı (§7.1); `hash` yok. `bindings` çalışan package için verilen dosyadır; core onu adapter'a verir.
- `launch`: shell'in kriptografik rastgelelik kaynağından `seed`, tam environment, storage snapshot'ı, varsa package'a göre `deep-link` ve `cursors`.
- `input`: mouse `pointer`'ı (`down`, `move`, `up`, `cancel`, `leave`), `wheel` (`phase` `none`), `key` (mod+v'de `clipboard` alanıyla), text olayları (§6.2), `clipboard`, `select-all`, `back`, `deep-link` ve hedef URL taşıyan `history-back`.
- `environment`: `desen::Environment` alanları (`platform.shell: web`), platform ayarları (tarayıcının açmadıkları `none`'dır ve fallback sabitleri kullanılır; [07](language/07-runtime.md) §17), `suspended`.
- `tick`: vsync'te ([07](language/07-runtime.md) §2.3).
- `data`: desteklenen sistem isteklerinin sonuçları genel request handle'larına ve `network.response` dinleyicilerine gider. `response`: stream olmayan contract HTTP cevabının başlığı, byte parçaları, ilerlemesi ve terminal sonucu handle'a gider. `drop` ve `assist` shell bağlantıları henüz tamamlanmadı. macOS shell trackpad pinch'ini `gesture` olarak gönderir.

**Core → shell** ([09](language/09-engine-publish-security.md) §5):
- `frame`, `inputs` (consumed), `schedule`, `diagnostics`, `load-result`.
- Request'ler: `storage-write`, `clipboard-write`, `cursor`, `text-input`, `edit-menu`, `edit-menu-close`, `file-open`, `directory-open`, `file-save`, `open-url`, `navigation`, `store` ve `request-cancel`. Tarayıcı native edit menüsünü istek üzerine açamaz; web shell `edit-menu`'yü yok sayar (§5.10).
- `system.file.save`: kullanıcı gesture'ında ad ve tam olarak bir `content` veya `url`; content UTF-8 text ya da file byte'larıdır. Public URL HTTPS, yerel geliştirmede yalnız `localhost`/`127.0.0.1`/`[::1]` HTTP olabilir; kullanıcı bilgisi yasaktır ve tam origin için media izni gerekir. Cookie, kimlik bilgisi, referrer ve redirect yoktur. Web save picker ya da indirme; macOS save picker, geçici dosyadan atomik yazma ve URL için disk üzerinde streaming kullanır. `handle<none>` picker yolunda yazma kapandıktan, web indirme fallback'inde tarayıcıya teslimden sonra gelir; fallback diske kayıt makbuzu vermez. iOS file-save henüz desteklenmez. İptal desteklenir ([schema/05](language/schema/05-motion-responsive-system-structure.md) S05, [09](language/09-engine-publish-security.md) §5.3).
- Web shell ilettiği input'ların tarayıcı default'larını engeller; mod+v'nin keydown'ı hariç, çünkü paste içeriğini tarayıcının `paste` olayı getirir. Canvas ctrl+wheel'i tükettiği için sayfa zoom'u olmaz (§5.10).
- `semantics`: core üretir; web shell'in onu tarayıcının accessibility ağacına bağlaması Bu sürümün dışındadır.
- `http` ve `http-cancel`: core binding adapter üzerinden üretir; shell isteği yürütür ve sonucu `response` ile döndürür.
- Gerekmeyen request'ler: `image-fetch`, `credential-*`, `clipboard-read`, `media-*`, `embed-*`, `window`, diğer system request'leri, `storage-delete` (core language 1'de göndermez).

**macOS shell:**
- Tuşlar ve IME `NSTextInputClient` ile gelir; pano `NSPasteboard`, cursor `NSCursor`, edit menüsü `NSMenu`'dür ([09](language/09-engine-publish-security.md) §4.4, §5.8, §5.10, §6).
- Kareler yeniden kullanılan IOSurface'lere sadece damage'ları kopyalanarak gösterilir.
- Saklanan değerler ayrı bir thread'de, senkronize yazılır. Aynı adrese sonradan gelen bir değişiklik kuyruktaki eskisinin yerini alır; bu yüzden bir çökme farklı adreslerin değişikliklerini gönderildikleri sırayla bırakmayabilir. Çıkışta hepsi diske yazılmış olur.

## Bu sürümün dışında

- Contract runtime'ının kalan kısmı: stream'ler, sample'lar, data source'lar, optimistic sync, pagination ve credential işlemleri ([04](language/04-state-data-contract.md) §5–§13). Stream olmayan action'lar ve tipli JSON cevapları desteklenir.
- Variables, token'lar ve mode'ların kalan kısmı ([02](language/02-package.md) §8, [04](language/04-state-data-contract.md) §7, [token planı](tokens.md)): DTCG'de composite içi yükseltilmiş tek-shadow alias, genel `var(collection.entry, [0])` alt-değer referansıyla korunur; import/export ve native satır yolu doğrulandı ([token planı](tokens.md)). App token modalının durumu [App kasasındadır](../apps/desen-app/docs/ai-design.md); extends'in sanal/parçalı alt group hedefleri ve modifier origin'leri dahil genişletilmesi, resolver source merge'de bu group ref'lerinin korunması, hedef package alias'ı, resolver file pointer/Local override, context source eşitliği, dependency font ve export entry identity'si uygulanmıştır ([karar](decisions/design-tokens.md)). Scope path seçenekleri, `outline` collection metadata/scope/group'ları ve `state.persistence`'ta `var(c)` için D2410 uygulanmıştır. Klasör ve tam belge bağlamında D2207/D2208 vendor edilmiş dependency/embedded axis'lerini de görür; eksik kaynak/manifest veya parse edilmeyen variables varsa bilinmeyen bildirimler için bu uyarılar bastırılır. Yalnız host `Package` alan Rust çağrısı açık bir `check::Context` olmadan dependency bilgisini taşımaz. Uygulananlar: `variables/*.dsn` parse, yazım ve normal formu, entry path'leri, metadata ve group'lar; variables dosyası denetimleri (D2201 döngünün her entry'sinde, D2202–D2205, D2209, entry değerinde D2406 ve D1104); `scope [strict]` (D2102, D2105, D2210); `var(c)` parametre type'ı (D2406, D1104, D4004) ve parametre `range`'i (D3016, D3017, D3110), hesaplanan argument'ın argument sınırında clamp'i; entry taşıma dahil genel collection komutları; `state.mode` için `modes` seçenekleri; `state.mode` uyarıları (D2207, D2208); bir mode'daki değeri satırın aralığı dışında kalan `var()` için D2108 ve bu token'ın seçeneklerden düşmesi; D1104 ile `var()` type kontrolü; canvas `scope.modes` dahil mode'a göre runtime çözümlemesi, thing'in kendi `state.mode`'undaki `var()`'ın parent'ın mode'larında çözülmesi ve döngüde satırın D2201 ile başarısız olması; border, typography (`tracking` dahil) ve transition (`desen::Transition`) composite satırları, `desen::Easing` token'ı alan easing satırları, `length` type'lı px mesafeleri (`%` parçası D2108), `list<Shadow>` token'ları; DTCG 2025.10 içe/dışa aktarımı (`tokens-import`, `tokens-export`, `desen tokens import|export`; [02](language/02-package.md) §8.12, D4601–D4613) ve scope, strict ve `var(c)`'ye göre süzülen `options`/`value-controls` token adayları.
- Dependency'ler, vendoring, library'ler, renames ([02](language/02-package.md) §5.4–§6); embedded package'lar ([07](language/07-runtime.md) §13).
- Asset'ler ve çözülmeleri ([02](language/02-package.md) §7); image, vector, video, audio, canvas shape'leri, embedded content ([schema/02](language/schema/02-appearance-content.md)).
- Navigation'ın overlay layer'ları ve animasyonlu geçişleri ([03](language/03-things.md) §12–§14, [07](language/07-runtime.md) §10). Route, deep link ve bağımsız destination desteği yukarıda tanımlıdır.
- Motion ([schema/05](language/schema/05-motion-responsive-system-structure.md) 18), iki temaslı rotate, drag and drop, reorder ve selection scope'ları ([schema/03](language/schema/03-interaction-input.md) 08). Mouse/pen `movable`, `resizable` ve `rotatable` genel desteği yukarıda tanımlıdır.
- Timer'lar ve yukarıda desteklendiği belirtilmeyen sistem handle'ları ([06](language/06-behavior.md) §2.6, §2.8, §3.6).
- Dosya/klasör seçimi, dosya kaydı ve sürümlü depo dışındaki system request'leri ve izinler ([schema/05](language/schema/05-motion-responsive-system-structure.md) 21, [09](language/09-engine-publish-security.md) §12).
- Runtime'da: `.$x` ve copy key'leri.
- Touch'ta iki temaslı rotate, drag kaldırma, reorder ve kaydırma ataleti; seçilebilir bağımsız text'in touch seçim tutamaçları; assistive action'ların shell'den iletilmesi ([06](language/06-behavior.md) §5.8, §8); semantics diff'in platforma bağlanması. Genel text input'ların uzun basması ve seçim sürüklemesi core'dadır; dikey caret ve iki tutamacın katman değişikliği yukarıda tanımlı uygulanmış kapsamdır. Web'in tamamlanmış gerçek input oturumunu koruyan klavye köprüsü fiziksel iPhone/iOS 27 Safari ve Chrome'da 0.1.0-dev.16 için doğrulandı; çok yavaş yerel simülatörde bütün native olaylardan sonra gelen Worker cevabı ayrı açık sınırdır. 21 Ekim fiziksel seçim/menü/IME sonucu [platform kararında](decisions/native-shell-publication.md) kayıtlıdır; daha geniş platform ve insan kontrolleri ayrı kalır.
- Locale'e bağlı formatlama ve `highlight` ([05](language/05-expressions-types-functions.md) §14.6, §15.3, §15.6, §16).
- Editor altyapısının kalan kısmı: tam §8.6 değer kurucu, `run-command`'ın `undo`/`redo` komutları, merge ve tasarım içinde çalışan preview ([08](language/08-document-editor.md) §7–§10). Genel Rust seçenek/API kapsamı yukarıdadır; API snapshot önizlemesi çalışan tasarım preview'ı değildir. Desen App kullanıcı tarafından seçilen projeyi `parse-package` ile okur, `run-command` ve `run-commands` ile düzenler; belge değişikliklerini genel `state.history` ile geri alır. Option set'lerini henüz kullanmaz ([sürüm 2](../apps/desen-app/docs/version-2.md)). App hesap kayıt/geçmiş/export/yayın akışlarını genel contract action'larıyla, klasör içe aktarma ve bootstrap yazarlığını genel `system.store` ile kurar. HTTP unary action ve file JSON aktarımı uygulanır; stream ve source yükleme kapsamı aşağıdaki sınırlara tabidir.
- GitHub repository bağlantısı, otomatik binding PR’ları ve yukarıda desteklendiği belirtilmeyen CLI komutları ([09](language/09-engine-publish-security.md) §7.4, §8–§11). Kayıtlı build için uyumlu yayın seçimi, manuel pull ve shell açılışındaki sürüm politikası uygulanmıştır.
- GPU renderer ([decisions.md](decisions.md) #13).
- Canvas'ta editor'ün kullanmadığı görsel satırların çizimi: gradient, gölge, effect, material, blur, blend, mask, opacity, üç boyutlu transform/perspective, `wrap` ve `grid` flow'ları, `sticky`, anchor, min ve max, renkli glyph'ler. Metindeki sınırlar Text bölümündedir.

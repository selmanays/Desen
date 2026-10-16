# Build log

Desen'in geliştirilmesinde yapılanların kısa kaydı. En yeni kayıt en üsttedir.

## 2026-10-16

**06:29 — Editöre dönüş ~51 ms kısaldı; 100 ms hâlâ açık.** Tutulan çizim artık okumadığı `scope.environments` girdilerinden bağımsız ([performans](performance.md), 16 Ekim).
- **Ölçüm.** Release, yük kapılı, 5 tur: dönüş ortancası 352,94 ms'den 301,91 ms'ye indi. Kayıt ve seçim değişmedi, bütçe içinde.
- **Testler ve mutasyonlar.** İki yeni test tabanda düşüyor. Beklenen 10 mutasyonun 10'u yakalanıyor; D11 hayatta kaldı, bu eşdeğerlik kanıtı değil.
- **Tanı kapısı.** trace21'in kapı kuralı sonuç görülmeden yazıldı.
- **İnceleme.** Codex'in ve çok-ajanlı incelemelerin bulduğu iki fixture hatası (D3004, D6106) ve iki test açığı kapatıldı.

## 2026-10-15

**23:14 — Property kaydı 50 ms'nin altında.** Denetim artık değişebileni hazırlıyor ve yürüyor ([performans](performance.md), 15 Ekim):
- **Hazırlık.** Değişmeyen dosya yeniden normalleştirilmiyor, yazdırılmıyor ve hash'lenmiyor.
- **Yürüyüş.** Bir dosyanın yürüyüşü, okuduğu adlar, kök arayüzleri ve dosyalar aynıysa yeniden kullanılıyor. Kök arayüzü; parametreler, custom event'ler, okunan satırlar ve satırların varlığıdır. Bir şablonun kök rengini değiştiren kayıtta, onu örnekleyen sayfalar yeniden yürünmüyor.
- **Şema fonksiyonları** sıralı dizinde aranıyor; dizgi hash'i kelimeleri yerinde okuyor.

Release, yük kapılı, 5 tur: kayıt ortancası 50,91–55,47 ms'den 46,53–46,95 ms'ye indi. Seçim 13,22–13,38 ms; editöre dönüş 351–357 ms, açık. Testlerde yeniden kullanılan her denetim bütün denetimle karşılaştırılıyor. 21 mutasyonun 21'i yakalanıyor. Yeni testler uyarlanmış ya da değişmemiş tabanda düşüyor. Çok-ajanlı inceleme ve Codex'in denetimi bir regresyon ile üç test açığı buldu; hepsi kapatıldı.

**07:22 — Kaydın her parçası tek başına ölçülür.** Üçüncü ve dördüncü bağımsız incelemeler kapandı:
- **Her alan adıyla.** Kayıt, anahtarı, runtime'ı ve dünyanın thing/slot/copy/watcher kayıtları bütün alanlarını adlarıyla sayıyor. Derlenen belgenin ve programın kutuları, okuma sahibi, rapor listesi ve thing'lerin geri alma yığınları da sayılıyor.
- **Parça parça ölçüm.** Test, her kaydın her parçasını tartı sırasının tersine tek başına bırakıp ayırıcıyla karşılaştırıyor. Kayıtların boş bıraktığı parçaları üç motor tasarımı dolduruyor. Dünyanın 33 parçasından 22'si böyle sınanıyor; 11'i hiçbir senaryoda dolmadı.
- **Boş yuva.** Son kayıt da gidince liste yuvasını geri veriyor. Motor yolu, hiçbir şey tutulmayınca sığdırmaya varmadan dönüyordu.

Yeni 48 testin hepsi uyarlanmış tabanda düşer; 71 mutasyonun 71'i son kaynakta yakalanır. 1.387 core testi, fmt ve Clippy geçti.

Yük kapılı ölçüm (son kod): seçim ~13,3 ms, kayıt ~78 → ~60 ms, yeniden açma ~355 ms. Kayıt profilinde her komutun tam paket denetimi örneklerin %27'si (kaba tahminle ~20 ms). Yeniden açmada en büyük paylar tasarımın türetilmiş listeleri, mount ve canvas açılışı; nedenleri ayrıca ölçülecek. Kayıt ve yeniden açma bütçeleri açık.

## 2026-10-14

**18:35 — Kaydın her parçası sayılır; ortam okumaları kesin.** İki bağımsız inceleme ve Codex'in denetimleri kapandı:
- **Eksik sayımlar.** Kaydın üst sınırı artık şunları da sayıyor: checker'ın çağrı tipleri, mount kümesi, saat adımları, hesaplama bütçeleri, istekler ve state geçmişleri. Hash tabloları silmelerden sonra en büyük kapasiteleriyle sayılıyor.
- **Alanlar adıyla.** Dünya ve graph alanlarını adlarıyla sayıyor. Dünya parça parça tartılıyor; saat adımları, hesaplama bütçeleri, istekler ve bir motorda state geçmişleri ayırıcıyla tek tek karşılaştırılıyor, öbür parçalar yalnız bütün tartının içinde.
- **Ortam okumaları.** Mount'un okudukları kalıcı; ağacın okudukları, okuduğu düğümlerden bağımlılık kapanışıyla bulunuyor. Takip edilen kayıt baştan açmayla aynı alanlara bağlı ve hiçbir bağımlılık kaçmıyor.
- **unsafe.** Sayan ayırıcı ayrı geliştirme crate'ine taşındı; `desen-core` yine koşulsuz `forbid(unsafe_code)` taşıyor.

Yeni 41 testin hepsi uyarlanmış tabanda (1710a1ae + testler + eksik API stub'ları) düşer; 29 mutasyonun 29'u yakalanır ve her koşunun tam çıktısı saklanır. 1.380 core testi, fmt ve Clippy geçti.

Yük kapılı ölçüm: seçim ~14,4 ms, kayıt ~83 → ~63 ms, yeniden açma ~370 ms. 1600 kayıtlık oturumda canlı yığının ölçülen son bölümünde yükselen eğilim yok; 1600. turda temel 280,4, bu aşama 319,7 MiB. Süresiz sınır bu ölçümden çıkmaz. Kayıt ve yeniden açma bütçeleri açık.

**10:35 — Kayıt ve oda sınırları ayırıcıyla doğrulandı.** Codex'in incelemesi ve bağımsız inceleme bulguları kapandı:
- **Oda.** Artık yalnız motorun tek başına tuttuğunu sayar. Kaplar iki sayımla ölçülür: oda "en az", kayıt "en çok". Önceki oda paylaşılan motor tiplerini de sayıyordu (222.794'e karşı 160.517 bayt). Ürün ve testler odayı aynı fonksiyonla hesaplar.
- **Kanıt.** Test derlemesine sayan bir ayırıcı eklendi; kayıtların ve odanın sınırı, kap sayımları ve thing tabloları ayırıcının verdiği baytla iki yandan doğrulanır.
- **Spec ve testler.** 08 §9.1'in bellek kuralı eski hâline döndü; yalnız maliyet cümlesi 05 §14.8 ile çelişmesin diye saklanan ağaçlara indi. Gevşeyen test eşiği ürünün odasına bağlandı, zayıf testler sıkılaştı, takip reddinin nedeni testte görünür oldu.

Yeni 31 testin hepsi uyarlanmış tabanda (1710a1ae + testler + eksik API stub'ları) düşer. 18 mutasyonun 18'i yakalanır; "hayatta kaldı" artık çıkış kodu 0 ve bütün testlerin geçmesini ister, çıktılar saklanır. 1.370 core testi, fmt ve Clippy geçti. Seçim ~14 ms; kayıt ~81 → ~63 ms; yeniden açma ~370 ms. Kayıt ve yeniden açma bütçeleri açık.

**03:55 — Açık çizim yerinde güncellenir; önbellek belleğe göre.** Engine `expand`'in açtığı ağaçları tutar. Belge yalnız property değerlerinde ayrılıyorsa ağaç baştan açılmaz: yalnız eskiyen thing'ler yeniden okunur, değişmeyen düğümler paylaşılır. Kayıtlar yukarıdan tartılır: yerini aldığını yalnız başka tutan kalmayınca düşer; program ve belge birer kez sayılır. Oda değerler yürünmeden aşağıdan sayılır. Her çağrıdan ve task'tan sonra en son kullanılan önce sığdırılır; sayı ve ayar yok. Codex'in paylaşım (eksik sayma) ve ifade (fazla sayma) bulguları testle doğrulanıp kapandı; ilk tasarımın her task'taki 17,5 ms'lik değer tartımı kaldırıldı. Yeni testler uyarlanmış tabanda (1710a1ae + testler + eksik API stub'ları) başarısız; 12 mutasyonun 11'i yakalandı, kalan biri gereksiz koddu ve silindi. Kayıt ~81 → ~65 ms, uzun oturumda ayak izi temelden büyük değil; seçim değişmedi, yeniden açma açık.

## 2026-10-13

**19:25 — Seçim bütçesi paylı.** Semantics değişmeyen düğümleri yeniden kurmaz ve layout'un kardeş sırasını kopyalamadan kullanır. `$ad` araması katman başına kurulan ad indeksinden gelir; listeleme adları kopyalamaz; sırası çıktıya yansımayan motor tabloları hızlı hash kullanır. Üç yeni test temel sürümde assertion ile başarısız; 1.339 core testi ve Clippy geçti. Dört bağımsız inceleyici önceki aşamalarda somut bulgu bırakmadı. Seçim ~26 → ~14,1 ms (bütçe ≤16 geçiyor); kayıt ~85 ms ve yeniden açma ~420 ms, bütçeleri açık.

**17:30 — Ortak sabit maliyetler.** Id indeksi yalnız id taşıyabilen Thing'ler, sıra veya hedef yığını değişince yeniden kurulur. Graph projection'sız node'larda yan tabloya dokunmaz; aynı sıralı record'lar yerinde karşılaştırılır. Çizim bildirim almayan Thing'lerin leaf değerlerini yeniden kullanır, kardeş sırası layout'tan gelir. Semantics layout'un viewport sınırlarını kullanır; sürüm kısa yolları yalnız aynı runtime'da geçerlidir. Yeni testler temel sürümde assertion ile başarısız; 1.335 core, 141 release App UI testi ve Clippy geçti. Codex incelemesinin dört bulgusu testle kapandı. Seçim ~25,9 → ~15,8 ms (sınırda), kayıt ~90,3 → ~83,4 ms, yeniden açma ~409 → ~380 ms; kayıt ve yeniden açma bütçeleri açık.

**15:45 — Kare işi değişenle orantılı.** Reaktif graph, tüketicilerin okuduğu node'lar değişince sahip Thing'i bildirir; layout ve semantics yalnız bildirilenleri kontrol eder, aynı listelemede yalnız bunları ve etkilenen alt ağaçları okur. `lifecycle.layout`, listen yoksa yalnız handler'ı olanlara gider; girdiler küçüldü. İki pipeline'ın bütün sonuçları her adımda eşit; sekiz yeni test temel sürümde kaynak assertion'ında başarısız. 1.327 core, 141 release App UI testi ve Clippy geçti. Codex incelemesinin altı bulgusu testle kapandı. Seçim 26,1 → 20,6 ms, kayıt 90,6 → 86,5 ms, yeniden açma ~410 → ~394 ms; üç bütçe hâlâ açık.

**10:45 — Tam kabul ve beta13 canlı teslim.** `d42f2a08` için tam kapı `check: ok` ile bitti; bütün release workspace, üç self-rebuild ve gerçek macOS smoke geçti. Aynı kaynak/derleme makbuzlarıyla Mac ve Linux CLI, App/Run/Docs runtime'ı canlıya verildi; beta12 geri dönüş için kaldı. Public byte/cache kontrolleri geçti ve hesaptaki dört proje değişmedi. Run'da 80 gerçek wheel inputu, sıfır diagnostic ve aynı hasar miktarı doğrulandı. Üç App hız bütçesi **25,70/88,29/406,29 ms** ile hâlâ başarısız; ilk ziyaretin 6,5 MB runtime indirmesi de açık. Eski kabul edilmemiş core denemeleri birleşmeye dahil değildir. Bu kayıt doğruluk/teslimat kabulüdür; hızın tamamlandığı iddiası değildir.

**05:55 — Tam UI denetiminde panel sırasını izleme.** Test sürücüsü aynı bütün argüman ve property’leri panel sırasıyla okur; her gerçek seçim, reveal ve değer assertion’ı korunur. İki eş App oturumuyla kapsam/değer eşitliği, sonra Input/Tick azalması doğrulanır. Gerçek temel sürüm iş sınırında başarısız, adayda başarılı; ilk derleme hatası kanıt sayılmadı. Bağımsız `delivery_audit` sekiz hata türünde engelleyici bulgu bırakmadı. Bu test iyileştirmesi ürün hızının kabulü değildir.

**05:55 — Değişmeyen paketin doğrulanmış çıktısını kullanma.** Genel CLI her istekte gerçek dosya ağacını ve byte’ları okur; aynı kaynak için checker, arşiv ve ETag yeniden üretilmez. Değişen/geçersiz kaynak, symlink ve path kontrolleri korunur; eski başarılı arşive kaçış yoktur. Gerçek temel sürümde altı doğrulama, adayda bir; 26 native CLI testi ve Clippy geçti. Bağımsız `delivery_audit/snapshot_review` engelleyici bulgu bırakmadı. Spec ve binding cache kuralları değişmedi.

**05:55 — Parçalı karede ortak çizim hazırlığı.** Çoklu hasar için dönüşümler ve kanıtlanabilen sınırlar kare başına bir kez hazırlanır; görünmeyen sıradan parçalar tekrar gezilmez. Efekt, clip, mask, bilinmeyen sınır ve diagnostic yolları eski doğrulamayı korur. Tam piksel/report eşitliğinden sonra örnek parça çağrıları 884 → 68; gerçek temel sürümde iş sınırı başarısız, adayda başarılı. 78 çizici testi ve Clippy geçti; bağımsız `renderer_audit` incelemesinde engelleyici yok. Bağımlılık, App ayarı veya gevşetilmiş bütçe eklenmedi.

**05:55 — Parçalı hasarda opaklık kanıtını koruma.** Çizici, birbirinden ayrılmış boyanan alanların birleşimini tam piksel kapsamıyla doğrular; web shell gereksiz alfa dönüşüm kopyasına düşmez. Piksel, report, saydamlık, boşluk ve hata oracle’ları korunur. İki gerçek temel sürüm regresyonu başarısız; adayda başarılı. Örnek shell kopyası 768 byte’tan sıfıra iner. Bağımsız `delivery_audit` ve `renderer_audit` incelemesi engelleyici bulgu bırakmadı; canlı süre kazanımı ayrıca ölçülecek.

**04:52 — Arayüz test sürücüsünde gereksiz kaydırma.** Açık accordion başlığı ekranın üstünde kalınca sürücü her property okumada başlığa dönüp alana geri kaydırıyordu. Gerçek semantics içindeki açık durumu başlık görünürlüğünden önce okunur; kapalı grupların açılması ve bütün değer kontrolleri korunur. Ürün/App tasarımı değişmedi. Yeni gerçek UI regresyonu eski sürücüde iki gereksiz wheel inputu nedeniyle başarısız; düzeltmeyle 1,49 saniyede geçti. Eski uzun kapı iptal edildi; değişmeyen tam kapı yeni sürücüyle yeniden çalıştırılır. Bağımsız `renderer_audit`, sekiz hata türünde engelleyici bulgu bırakmadı.

**03:26 — Genel web worker yaşamı ve piksel sunumu.** Wasm indirme/derlemesi worker yüklemesiyle paralel başlar; bağımsız permission sorguları beraber yürür. Görünür yüzey, gerçek worker desteği doğrulandıktan sonra devredilir; destek yoksa eski parça yolu çalışır. Aynı sıralı mesajlar ve hasarlı RGBA doğrudan worker'da sunulur. Eski raster yeni pencere ölçüsüne esnetilmez; gözlenen CSS ölçüsü aynı kareye ait DPR ile kullanılır. Odak Node kontrolleri, gerçek Wasm oracle ve tarayıcıdaki pencere/DPR geçişi geçti. Aynı 80 adımın bütün piksel ve çıktı hash'leri eşit; iki ters sırada ortanca 17,2/17,2 → 11,0/15,3 ms. Fiziksel FPS veya App bütçesi kabulü değildir. Gerçek temel sürüm regresyonları ve bağımsız `web_scheduler`/`renderer_audit` incelemesi hazır; tam kapı ve canlı teslim ayrıca kaydedilecek.

**03:25 — Genel web runtime'ının değişmez teslimi.** CLI, JS ve Wasm'ı tek içerik hash'i altında sunar; HTML erken preload taşır. Runtime bir yıl değişmez önbellekte kalır; kaynak ve binding güncelliği korunur. Mounted yol, eski hash'in 404'ü, özel/veri cache sınırları ve typed route çakışması denetlenir. `*` korunur ve ayrılmış alan için warning verir. Değişen normatif cümle: **09 §11**, `run` barındırıcısının runtime alanı; dilin N1 route türleri değişmedi. Altı yeni CLI regresyonu gerçek temel sürümde assertion ile başarısız; odak CLI/npm kontrolleri geçti. Bağımsız `delivery_audit` engelleyici bulgu bırakmadı. Beta13 Mac/Linux teslimi hazırlanıyor; npm yayını yapılmadı.

**03:24 — Sabit renk span'ında tekrar hesabını kaldırma.** CPU çizici sabit coverage aralığında kaynak alfa ve renk ölçeklemesini piksel başına tekrarlamaz. Yuvarlama, saydamlık, blend ve RGBA aynı kalır. 86 çizici testi geçti; bütün 65.536 alfa/coverage çifti scalar oracle ile karşılaştırıldı. Gerçek temel sürümde pikseller eşitken iş sayımı 83 → beklenen 3 kontrolünde başarısızdır. Bağımsız `renderer_audit` sekiz hata türünde engelleyici bulgu bırakmadı; yeni bağımlılık veya tasarımcı ayarı eklenmedi.

**03:23 — Güncel App için sıkı derleme fixture'ı.** `lowers_the_playground`, kayıtlı App'in kaydırmada hover'ı durduran iki state'ini ve dört handler'ını artık tam olarak bekler. Handler değeri doğru sıradaki satırdan okunur. Ürün kodu, App tasarımı ve spec değişmedi; assertion kaldırılmadı. Exact regresyon ve 1.318 debug core testi geçti. Bağımsız `delivery_audit` incelemesi engelleyici bulgu bırakmadı. Bütün kaynak için tam kapı web bakımının sonunda kaydedilecek.

## 2026-10-10

**09:23 — Onaylı npm ön sürüm yayını.** [PR #3](https://github.com/selmanays/Desen/pull/3), kurucunun açık onayıyla `desen@1.0.0-beta.3` yayınını kaydeder. Ön sürüm eki npm yayın sırasıdır; engine `1.0.0` ve uyumluluk kimliği korunur. 09 §8.3, prepack ve README aynı ayrımı taşır. Ürün engine'i ve App tasarımı değişmedi.
- 16 npm testi geçti; yeni gerçek prepack regresyonu `7c103da` doğrulayıcısında beklenen nedenle başarısız. 15 dosyalık tarball bağımsız incelendi; public paket checksum'u yerel paketle aynı. Temiz `desen@beta` kurulumu, CLI sürümü, gerçek Rust check/D2102, canonical fmt, browser export'ları ve WASM eşitliği doğrulandı.
- `0.0.1` ve `1.0.0-beta.0/1/2` tek tek kalıcı kaldırıldı; metadata ve tarball adresleri 404. npm'in otomatik eklediği `latest` etiketi E400 nedeniyle kaldı; iki etiket de `beta.3`'e işaret ediyor. Public Desen registry kurulumu `desen.run` için sunucu sağlanmasını bekler. Bağımsız inceleme: `integration_review`, sekiz hata türünde engelleyici bulgu yok.

**01:59 — Desen App ve ortak altyapının main'e integrasyonu.** Kurucunun onayıyla önceki App aşamaları ve bu bakım [PR #2](https://github.com/selmanays/Desen/pull/2) üzerinden aynı geçmişte toplanır. Boş/multi-root Page, bağımsız template ve varyantlar, tasarlanmış property/layer/mark akışları, hareket/boyutlandırma, proje açma/oluşturma ve kayıt/geçmiş/yerel yayın korunur. App paketi ortak ürün crate'lerine veya npm paketine gömülmez.

- Genel odak action/scope, autofocus, geri dönüş, yönlü gezinme ve Unicode typeahead uygulandı. Değişmeyen kaynak listesi, leaf bağımlılığı ve odak haritalarındaki tekrar işler kaldırıldı. Dil kuralı, App tasarımı veya hız bütçesi değiştirilmedi. Odak ve performans aşamaları bağımsız ajanlarca sekiz hata türüne göre incelendi; yeni regresyonların temel sürümde başarısızlığı doğrulandı.
- Kayıtlı geliştirici build'i gerçek binding metni ve engine sürümüyle tutulur. Güvenli pull, uygun yeni yayını alır, binding'i korur ve yerel kaynak değişikliğini reddeder. npm ve Mac mimarisine uygun registry paketleri hazırlandı; içerik ve checksum doğrulandı. Public servis/npm yayını yapılmadı; host/alan adı ve geçerli npm erişimi gerekiyor.
- Son `sh scripts/check.sh` bütünüyle geçti: 1.247 core, 125 App arayüz testi ve üç release yeniden kurma kanıtı (913,21 s), WASM/npm/web kontrolleri. Son gerçek macOS pencere smoke testi geçti. Release seçim ortancası 13,47/16 ms, property kaydı 36,64/50 ms, yeniden açma 8,83/100 ms. İnsan kabulü ayrıca kalır.
- İlk panel 36,98 ms, ilk Thing ekleme 58,56 ms; bu gerçek kurulum maliyetleri ve nadir hareket sıçramasının nedeni açık. WASM hareketinde 16 ms üstü kareler var; büyük liste/maddeleşme yol haritası kapanmadı. [Son ölçümler](performance.md). Web yalnız 8000'de ve macOS son ürün binary'siyle yeniden açıldı; binary/WASM kopyalarının hash eşitliği doğrulandı. Alttaki kayıtlar kendi tarihlerindeki dal durumunu anlatır.

## 2026-10-05

**01:46 — Genel Thing boyutlandırma ve App tutamaçları (yerel dal).** `manipulation.resizable` engine desteği tamamlandı; `lock-aspect-ratio` gerçek başlangıç oranını korur. Kenar/köşe, pointer capture, iptal, son bırakma hareketi, kamera ve autoscroll genel davranışlardır. Engine geometri veya görünür tutamaç üretmez.
- App'in `selection-mark` template'i dört küçük köşe Thing'ini çizer. App genel belge komutlarıyla boyutlandırır; karşı kenarın konumu gerçek yerleşmiş ölçüden gelir. Min/max ve fit türetmesi korunur; children'ın satırları değişmez, mevcut layout tekrar çözülür. Son bırakma ölçümü mevcut `logic.when` checkpoint'inde aynı belge/seçim/page kaydıyla tamamlanır. İlgili passthrough, P3, M1, S13 ve 08 §9.4 metinleri birlikte güncellendi.
- Sıradan property kaydı önce 50 ms sınırını aştı. Genel komut hazırlığı tam aynı değişmez belge için dört girişli önbellekte tutulur; tür dönüşümü bütün alanları doğruladıktan sonra değişmemiş değeri korur. Yeni girdinin doğrulaması, projection, diagnostic ve canonical byte maliyeti değişmez. Son release: property kaydı medyanı 45,89 ms / 50 ms (45,22–47,28), seçim 5,88 ms / 16 ms, yeniden açma 18,95 ms / 100 ms. Bütçeler değişmedi.
- 18 yeni regresyon temel `2fa36e1` üzerinde gerçek assertion'larla başarısız, dalda başarılı. Hazırlama sayısı için base'e yalnız test sayacı eklendi; ürün kodu değişmedi. Son tam kapı geçti: core 1.107, App web 72 test; üç tam arayüzden yeniden kurma testi 274,08 s'de geçti. Native pencere smoke kapatma/Quit koşuları exit 0. Bağımsız `resize_spec_audit`, engine/App ve son genel performans düzeltmelerini sekiz hata türüyle inceledi; engelleyici yok.
- Güncel WASM canlı web'de köşeden boyutlandırıldı; seçim kaldı ve yeni ölçüler Properties'te görüldü. Son normal release binary'leriyle web yalnız 8000'de ve macOS shell yeniden başlatıldı. Yeni insan adımları ayrı kabul bekler; native Thing boyutlandırmasının görsel kabulü yapılmadı. Mevcut ayrı R7205 kaydı açık kalır. Aşama `codex/thing-resizing` dalındadır; main ve GitHub değişmedi.

**00:16 — Genel Thing hareketi ve App tuvalinde sürükleme (yerel dal).** `manipulation.movable` için pointer capture, eksen/sınır, hareket olayları, koordinat okumaları, klavye, iptal ve üst scroller kaydırma desteği tamamlandı. App kendi `.dsn` tasarımıyla basışta seçer, hareketi gösterir, bırakınca belge komutuyla yazar ve seçimi korur. Page kökü, child ve template sunumu kendi veri modellerinde taşınır; App backend'i eklenmedi.
- S13 scroll anchoring, doğrudan hareket boyunca ve son yerleşimde hareketi geri almaz; normal belge değişikliklerinde sürer. Sabit ve absolute koordinat zincirleri test edildi. Aynı değişmez belgeyi yeniden derleme önbelleğinde ararken tekrar dönüştürme/yazdırma kaldırıldı; genel, sınırlı önbellek ve içerik doğrulaması korunur.
- 19 yeni regresyon temel commit `a037602` üzerinde gerçek assertion'larla başarısız, dalda başarılı. Son tam kapı geçti; üç arayüzden yeniden kurma testi 274,85 s. Release: seçim medyanı 6,22 ms / 16 ms (5,64–44,87), property kaydı 45,85 ms / 50 ms (44,63–47,74), yeniden açma 19,89 ms / 100 ms. Bütçeler değişmedi.
- Bağımsız hareket incelemesi engine/App değişikliklerini sekiz hata türüyle kontrol etti; son önbellek iyileştirmesini root ayrıca inceledi ve tam kapıyla doğruladı. Canlı web'de seçilmemiş Thing sürüklendi ve bırakınca seçili kaldı. Native pencere smoke testinin kapatma/Quit koşuları exit 0; canlı kontrol aracı Rust shell'i tanımadığı için macOS sürükleme görsel kabulü yapılmadı. Normal güncel web yalnız 8000'de ve macOS shell çalışır.
- Yeni insan adımları kabul bekler; mevcut ayrı R7205 kaydı açık kalır. Aşama `codex/thing-movement` dalındadır; main ve GitHub değişmedi.

## 2026-10-04

**21:33 — Desen App kaynak alanı (yerel dal).** Kurucunun adıyla Playground artık Desen App’tir. Paket `app/app.desen/`, ürün belgeleri `app/docs/`, başlatıcılar `app/scripts/`, kabul testleri `app/tests/` altında toplandı. Genel engine, renderer, shell ve CLI `crates/` altında kalır. Tek Git geçmişi korunur; mevcut paket/Page/Thing kimlikleri değiştirilmedi. App açılışta yeni konumdaki kendi paketini mevcut lifecycle eylemiyle açar. Genel web shell ve WASM, App için `target/app-web/` altında birleştirilir; kaynak shell klasörüne kopyalanmaz.
- Web, macOS ve byte eşitliğiyle yeniden kurma testleri test bağımlılıklarıyla `desen-app-tests` alanına taşındı. Private eval/runtime testlerinin kaynakları App alanındadır; mevcut `cfg(test)` host bağlamı ve API görünürlüğü korunur. Native smoke tasarımı ve App yerleşimine bağlı test kodu da taşındı; normal macOS derlemesi bunları içermez, açık `app-tests` geliştirme bağlamı içerir. Test fonksiyon listeleri ve tasarım paketi, bir belge bağlantısı dışında temel sürümle aynıdır.
- AGENTS, kaynak sınırı kararı, güncel ürün/spec referansları ve bağlantılar güncellendi. Tarihsel kayıtların metni yeniden yazılmadı. Genel belge kodlama fixture’ı aynı byte’larla `document-every-kind.json` adını aldı; Tasks komutu `trial.sh tasks` oldu. Bağımsız `app_boundary_review` incelemesinin yakaladığı yeni test yolu filtresi ve katalog bağlantısı düzeltildi; sekiz hata türünde engelleyici kalmadı.
- Son `sh scripts/check.sh` bütünüyle geçti; üç arayüzden yeniden kurma testi 262,70 s’de geçti. Release: seçim medyanı 6,07 ms / 16 ms, property kaydı medyanı 48,41 ms / 50 ms (46,96–51,13), yeniden açma 46,21 ms / 100 ms. Bütçeler korunur. Native pencere smoke koşusunun kapatma ve Quit denemeleri exit 0; normal binary test flag’ini açık hata ile reddeder ve derleme bağımlılık kaydı App test kaynağını içermez.
- Canlı web kendi tasarımını açtı; güncel release web yalnız 8000’de, macOS da yeni paket yoluyla çalışır. İnsan kabulü eklenmedi; ayrı R7205 kaydı açık kalır. Aşama `codex/app-source-boundary` dalındadır; main ve GitHub değişmedi.

**20:54 — Tasarım ekranının kamera ve cihazdan bağımsız ölçüsü (yerel dal).** Sonsuz scroller'ın kaydırılan eksenleri artık kullanılabilir boyut, yüzde veya `fill` referansı sağlamaz; görünür kutu kameradır. Screen root'ta `fill`, ortak checker türüyle reddedilir; dropdown ve runtime doğrulaması aynı kuralı kullanır. Child `fill` korunur. Playground örneklerinin Screen parametrelerine kurucunun seçtiği 1440×900 px yazıldı; çalışan uygulama gerçek viewport ölçüsünü okur.
- Genel `Scope.environments`, her bağımsız root kopyasına kendi ortamını verir; children ve iç içe çizimler bunu alır. Playground sıradan `.dsn` ifadeleriyle çizilen root'un yerel bounds ölçüsünü viewport olarak geçirir. Editöre özel kutu, isim testi veya ikinci çizim yolu eklenmedi. Etkilenen schema L4/L13, S3, Responsive ve 08 §9.1/9.2/9.3.6 cümleleri birlikte güncellendi.
- Belgeler gelişen aynı ürünü, mevcut dropdown'u, bellekteki düzenleme ile kaynak arşiv önbelleğinin farkını ve ortak 8000 portunu anlatır. Sınırsız tamamlanabilirlik araması kurucu beklentisi olarak yazılmaz. Eski Screen `fill` test tasarımları gerçek viewport okumalarına geçirildi; child kapsamı ve byte eşitliği korunur.
- Yeni regresyonlar temel kaynakta başarısız, dalda başarılı. Son `sh scripts/check.sh` bütünüyle geçti; üç arayüzden yeniden kurma testi 261,30 s'de geçti. Release: seçim medyanı 5,71 ms / 16 ms (max 42,08), property kaydı medyanı 47,00 ms / 50 ms (46,69–47,34), yeniden açma 45,46 ms / 100 ms. Bütçeler korunur. Bağımsız `screen_size_review` incelemesinde sekiz hata türünde engelleyici yok.
- Canlı web menüsünde Screen için `fill` yok; güncel WASM 8000'de sunuluyor, macOS güncel tasarımla yeniden başlatıldı. macOS canlı görsel etkileşimi bu turda doğrulanmadı. Properties kaydırırken yeniden görülen dört R7205 uyarısının kaynağı açık; kapanmış sayılmadı. Beş yeni insan adımı kabul bekler. Main ve GitHub değişmedi.

**16:09 — Zoom altında tam yerel kutu ölçüleri (yerel dal).** Engine kendi `bounds(local)` ve `content(local)` ölçüsünü viewport’a taşıyıp geri dönünce sayısal yuvarlama ekliyordu. Zoom 0,1 altında 320 px, 319,99999999999994 px oluyordu; bu ölçüyü yeniden kullanan sıradan `.dsn` tasarımının yerleşimi her karede R7205 üretiyordu. Kendi yerel kutusu artık tam ölçüsüyle döner; kendi Thing’i de aynı koordinat alanını belirtir. Mevcut eksik Thing ve tekil dönüşüm doğrulamaları korunur. G13 kuralı uygulanır; spec kuralı değişmedi.
- İki regresyon eski `f139f42` kaynakta başarısız: tam yerel kutu ölçüsü sapar ve sıradan tasarım beş karede durulamaz. Güncel tam kontrol seti geçti; üç arayüzden yeniden kurma testi 265,37 s’de geçti. Seçim medyanı 6,24 ms / 16 ms (min 5,67; max 55,79), property kaydı medyanı 48,42 ms / 50 ms (min 46,23; max 50,25), yeniden açma 22,79 ms / 100 ms. Mevcut ölçüm yöntemi ve bütçeler korunur.
- Bağımsız inceleme: `accordion_review`, sekiz hata türü ve koordinat hata yollarında engelleyici bulgu bulmadı. Güncel WASM yalnız 8000’de sunulur; sunulan dosyanın özeti derleme ile eşittir. macOS binary’si de derlendi; açık native oturum korunur. Disk dolunca geçici Rust derleme önbelleği temizlendi.
- Canlı `property-row` uyarıları görüldü, ancak temizlenen panel sonrasındaki sınırlı tekrarlar yeni uyarı üretmedi. Bu canlı olayın aynı ölçüm hatasından kaynaklandığı kesinleşmedi. Güncel derleme için tarayıcı kontrol bağlantısı kesildi; kurucunun tekrar denemesi bekleniyor. Main ve GitHub değişmedi.

**15:15 — Properties ana parent accordion’ları (yerel dal).** `property-group` sıradan Desen template’idir; başlık, yerel açık/kapalı state ve satır instance’ları kendi tasarımındadır. Yeni seçimde yazılmış bir satırı olan parent açık, diğerleri kapalı başlar. `false`, `0` ve `none` üreten yazılmış bir ifade de atamadır. Başlık belgeyi değiştirmez; aynı Thing’te elle açıp kapatma korunur, seçim değişince atamalar yeniden okunur. `existence.visible` kapalı satırların taslak ve hata state’lerini korur. Hiçbir property veya ham giriş kaldırılmadı; `closed/open` örnekleri template’in kendi çalışma alanındadır. Backend eklenmedi.
- Accordion, sınırsız `fit` scroller’ın iç içe virtual item tahminleriyle kendi viewport’unu yanlış ölçtüğü genel bir layout hatasını ortaya çıkardı. S3 gereği bu viewport gerçek içerikle ölçülür; sınırlı/max/aspect ratio viewport’larda sanallaştırma korunur. Sabit yükseklik, editör özel durumu veya gevşetilmiş pass sınırı eklenmedi. S3 ve S7.2 metinleri birlikte netleştirildi.
- İki yeni regresyon temiz `54d3a6d` kaynağında başarısız, güncel kaynakta geçiyor. Kontroller boş parentleri, atanmış false/sıfır değerlerini, seçim değişimini, belgeye yazmadan açıp kapatmayı ve kapanınca geçersiz taslağın korunmasını kapsar. Genel layout regresyonu gerçek boyutları ilk pass’te doğrular; 1.000 satırlı sınırlı listede culling sürer. 58 adımlık kısa insan senaryosu otomatik olarak 21,07 s’de geçti.
- `sh scripts/check.sh` bütünüyle geçti; üç arayüzden yeniden kurma testi 257,03 s’de geçti. Sonrasında yalnız ignored ölçüm senaryosu gerçek accordion tıklamasına uyarlandı; son workspace Clippy ve üç release ölçümü de geçti. Seçim medyanı 5,94 ms / 16 ms, property kaydı medyanı 48,48 ms / 50 ms (min 46,33; max 52,96), yeniden açma 21,99 ms / 100 ms. Mevcut medyan bütçeleri korunur.
- Bağımsız inceleme: `accordion_review`, tasarım, genel ölçüm düzeltmesi, spec ve test uyarlamalarını sekiz hata türüne göre inceledi; engelleyici bulgu yok. Güncel WASM/CLI ile yalnız 8000 portu ve aynı ürün değişikliklerinden derlenmiş macOS shell çalışıyor. Canlı web’de boş Thing’in tüm parentleri kapalı, `existence.visible: false` yazılı Thing’e dönünce yalnız existence açık görüldü. Altı yeni insan adımı ayrı kabul bekler; eski işaretler korundu. Main ve GitHub değişmedi.

**01:47 — Property seçiminde anlık metin, hover ve renk örnekleri (yerel dal).** Input’un yeni değeri başka bir okuyucu tarafından okununca eski çizimi güncel sayan genel önbellek düzeltildi. Önbellek kendi son okumasının zamanını mevcut `Scene::mark` / `unchanged_since` ile izler; focus değişikliği veya editöre özel dal eklenmedi. Menü hover rengi sıradan property ifadesidir. `field/swatch` zaten tasarımın Thing’iydi; `options-hover`, `color` ve `color-empty` örnekleriyle template kanvasında görünür hale geldi. Hiçbir property veya ham ifade girişi kaldırılmadı.
- Regresyon, temiz `2b58e77` kaynağında ilk karede 4 yerine 0 harf çizildiği için başarısız; düzeltmeyle 22 ilgili editing testi geçti. İki genişletilmiş Playground testi ikinci tıklama olmadan metnin piksellerini, gerçek pointer hover rengini ve dolu/boş renk örneklerini doğruladı.
- Son `sh scripts/check.sh` bütünüyle geçti; üç arayüzden yeniden kurma testi de geçti (448,62 s). Release: seçim medyanı 5,00 ms / 16 ms, property kaydı medyanı 44,67 ms / 50 ms, yeniden açma 20,48 ms / 100 ms. Bütçeler korunur.
- Yeni WASM, CLI ve macOS binary’si derlendi; web yalnız 8000 portunda, macOS aynı tasarımla yeniden başlatıldı. Canlı web’de renk ve hover örnekleri ile Layers’taki `swatch` görüldü. macOS canlı etkileşimi insan listesinde ayrıca bekler.
- Bağımsız inceleme: `controls_review`, UI/DSL ve genel önbellek difflerini ayrı ayrı sekiz hata türüne göre inceledi; engelleyici bulgu yok. Mevcut spec kuralı değişmedi. Sürüm belgesindeki eski “dropdown sonra gelir” kapsam cümleleri güncellendi. Yeni insan adımları ayrı kabul bekler; main ve GitHub değişmedi.

**01:21 — Property seçicisinin mevcut input tasarımıyla bütünleşmesi (yerel dal).** Ok ve renk örneği input’un kendi çocukları olarak hizalanır; ayrı beyaz düğme, sabit satır konumu ve tekrarlanan boolean/yön etiketleri kaldırıldı. Input’un kenarlığı ve yüksekliği korunur; temizleme satırı seçeneklerle aynı fonttadır. Property, ifade, sayı/birim/renk ipucu veya komut davranışı kaldırılmadı. Engine kodu değişmedi.
- Doğrulama: mevcut seçim/temizleme/serbest giriş regresyonu yeni çocuk identity’leriyle geçti. Son `sh scripts/check.sh` bütünüyle geçti; üç arayüzden yeniden kurma testi de geçti (481,17 s). Release: seçim medyanı 6,56 ms / 16 ms, property kaydı medyanı 48,82 ms / 50 ms, yeniden açma 22,60 ms / 100 ms. Bütçeler gevşetilmedi.
- Canlı web’de template’in tek çerçeveli seçicisi görüldü; yalnız 8000 portu ve aynı tasarımla macOS shell çalışıyor. Bağımsız inceleme: `controls_review`, sekiz hata türünde engelleyici yok. İnsan kabulü eklenmedi. Aşama yerel `codex/property-controls` dalındadır; main ve GitHub değişmedi.

## 2026-10-03

**23:26 — Property giriş kataloğu ve `.dsn` seçicileri (yerel dal).** 333 değer property’si parent/child sırasıyla sınıflandırıldı: 54 boolean, 66 sonlu seçenek, 105 sayı/birim, 5 renk, 18 metin, 33 karma ve 52 ham input. [Katalog](../app/docs/property-controls.md) şemadan üretilir; davranış/bildirim satırları ve ham kalan dallar ayrıca listelenir. Hiçbir property kaldırılmadı.
- `property-row` ve `properties-panel` sıradan Desen template’leridir. Boolean ve sonlu değerler açılır listeden seçilir; sayı/birim ipuçları ve renk örneği eklenir. İfade, metin ve bileşik değer girişi korunur. Açmak değer yazmaz; temizlemek satırı kaldırır. Genel `value-controls` yalnız açılan satırın şema/parameter giriş bilgisini okur; komut veya tamamlanabilirlik araması yapmaz. Seçim mevcut checker ve `run-command` yolunu kullanır.
- Doğrulama: üç yeni metadata testi ve arayüz seçim regresyonu ayrı `607626f` kaynaklarında başarısız, güncel sürümde geçti. Son `sh scripts/check.sh` bütünüyle geçti; üç arayüzden yeniden kurma testi de geçti (458,64 s). Release ölçümleri: seçim medyanı 5,16 ms / 16 ms, property kaydı medyanı 44,13 ms / 50 ms, yeniden açma 20,25 ms / 100 ms. Bütçeler ve yeniden kurma eşitliği korunur.
- Canlı web kontrolünde `property-row` template’i kanvasta açıldı; boolean ve açık dropdown örnekleri kendi Layers ağacında görüldü. Güncel WASM/CLI ile yalnız 8000 portu çalışıyor; macOS release binary’si başlatıldı. Yedi yeni insan kontrolü ayrı kabul bekler.
- Bağımsız inceleme: `controls_review`, sekiz hata türünde açık engelleyici bulgu yok. Optional type ipuçları ve composite alanların ham input sınırı düzeltildi; son caret gösterimi de yeniden incelendi. Aşama `codex/property-controls` dalındadır; main’e birleştirilmedi ve GitHub’a gönderilmedi.

**22:09 — Boş Page ve bağımsız Thing kökleri (yerel dal).** Çalışma alanının tek Thing ile eşitlenmesi kaldırıldı: `create(page)` yalnız Page oluşturur; tasarımcı Thing ekleyene kadar kanvas ve Layers boştur. Son Thing silinse de Page kalır. Birden çok kök, açık `structure.screen` rolü ve bağımsız template tanımları desteklenir. Kanvas konumu Page verisidir; genel `place` komutu ile yazılır. [Gerekçe](decisions/page-workspaces.md).
- Doğrulama: yeni regresyon, ayrı kaynak ve derleme diziniyle `68881c0` üzerinde başarısız; güncel sürümde geçiyor. `sh scripts/check.sh` bütünüyle geçti; üç arayüzden yeniden kurma testi de geçti (347,43 s). Release ölçümleri: seçim değişimi 4,36 ms / 16 ms, property kaydı 39,41 ms / 50 ms, yeniden açma 19,32 ms / 100 ms.
- Canlı web kontrolünde `+ Page` boş Layers ve boş kanvas oluşturdu; Add ile yalnız istenen Thing eklendi. Son WASM ve CLI ile yalnız 8000 portu çalışıyor. macOS release derlemesi tamamlandı ve yeni binary başlatıldı. Yeni altı insan kontrolü ayrıca onay bekler; otomatik sonuçlar insan kabulü sayılmadı.
- Bağımsız inceleme: `version_docs`, sekiz hata türünde engelleyici bulgu yok. İsimsiz köklere yeni tıklanabilir başlık eklenmedi; template ayrımı ve mevcut bütçeler korundu. Bu aşama `codex/empty-screen-workspaces` dalındadır; main'e birleştirilmedi ve GitHub'a gönderilmedi.

**21:52 — Playground sürüm adlandırması (yerel dal).** Aynı editörün ardışık sürümleri `playground-v1.md` ve `playground-v2.md` olarak tanımlandı; engine kapsamı ve insan kontrol listesi yeniden adlandırıldı. Tasks kanıt tasarımıdır; sürüm 2 aynı Playground’u geliştirir. Önceki insan listesinin adımları ve işaretleri korundu. Bağımsız inceleme: `version_docs`, sekiz hata türünde bloklayıcı yok; 38 yeni bağlantı ve diff biçimi doğrulandı. Bu aşama uygulama davranışını değiştirmez.

## 2026-09-29

**09:20 — Playground sürüm 1, aşama 12: playground'da layout bir sonraki kareye kalmıyor.**
- Kurucunun gördüğü tekrar eden R7205 başsız bir testte yeniden üretildi (`the_editors_layout_settles_in_every_frame`): geniş pencerede açılış, playground page'ini açmak, kesirli pencere boyutları (web shell'in mantıksal boyutu cihaz pikseli ÷ density), canvas'ın birçok noktasında ctrl+wheel zoom, wheel ve shift+wheel kaydırma, canvas'ta ve Layers'ta seçim, her page'i açmak; hiçbir karede R7205 yok. Temel commit'te zoom'lardan sonraki bir kaydırma (`pan (-90, 60)`) kırıyor ve kareler bitmiyor: her kare R7205 veriyor ve bir sonrakini istiyor.
- Zincir: kaydırma root'ları taşıyor (pass 1) → overlay'in `$titled`'ı root'ların `bounds(viewport)`'unu okuyor, `name`'in `position.y`'si `$title.box.y − overlay.y − kendi bounds(viewport).height` (pass 2) → ad taşınınca kendi bounds'u değişiyor ve `y` yeniden hesaplanıyor (pass 3) → … Engine bounds'un boyunu dönüştürülmüş köşelerin farkından alıyordu (`(y + h) − y`); bu fark `y`'ye göre son bitte değişiyor. Ad her pass'te 1 ulp'lik iki değer arasında gidip geliyordu (−83.70600529986957 ↔ −83.70600529986959): 3 pass bitmiyor, her kare R7205.
- Engine düzeltmesi: sadece ölçekleyen ve taşıyan bir matrix bir kutunun köşesini taşıyor, boyunu ölçekliyor; taşınan kutu boyunu birebir koruyor (`Matrix::apply_rect`; `geometry.space.bounds`, `.content` ve `.convert` onu kullanıyor). Döndüren ya da perspektifli bir matrix'te köşelerin sınır kutusu aynı. Schema/01 G13 zaten "o space'teki settled border box" diyor.
- Tasarım düzeltmesi: ad artık kendi yüksekliğini okumuyor. Overlay'in sol altına hizalı (`geometry.position.alignment: bottom-left`, schema/01 G5) olduğu için alt kenarıyla yerleşiyor; `y` root'un üstü eksi overlay'in content box'ının altı. Görünüm aynı: ad root'un sol üst köşesinin hemen üstünde, 4 px alt padding'iyle. playground-v1.md bunu söylüyor.
- Sapma: incelemede önerilen `geometry.position.anchor.to: @{$title.root}` (schema/01 G6, G7) adı aritmetiksiz yerleştirirdi, ama bu engine anchor leaf'lerini layout'a okumuyor (ad overlay'in köşesinde kaldı); anchor'ı bağlamak bu aşamanın dışında, bu yüzden hizalama kullanıldı.
- Testler: yeni playground testi, `a_thing_placed_by_its_own_height_settles` (engine) ve `a_translated_box_keeps_its_size` temel commit'te başarısız, dalda geçiyor; iki düzeltmeden her biri tek başına playground testini geçiriyor. Test sürücüsü her diagnostic kodunu tutuyor, piksellerini karenin boyutuna göre ayarlıyor, istenen pencerede açabiliyor ve Layers satırını pencerenin kendi yüksekliğinde arıyor. Test bir adım 200 karede oturmazsa da başarısız. Yeniden kurma testleri ve insan koşusu değişmedi.
- Kapı: bu container'da `gen_normalization.py` (unicodedata 14), `gen_math_reference.py --check` (main'de de) ve root olarak macOS storage testi kırık; gerisi yeşil. Release medyanları (5 koşu), dal / temel: seçim değişimi 7,77 / 8,10 ms, commit 62,9 / 64,9 ms, yeniden açmak 29,4 / 30,5 ms. `playground_commit_times`'ın 50 ms kapısı bu container'da iki tarafta da aşılıyor.

**08:05 — Playground sürüm 1, aşama 11: kapalı tool-button ve template olarak Properties paneli.**
- `tool-button`'ın yeni `$enabled: boolean = true` parameter'ı var: root'un `existence.enabled`'ı ondan geliyor, kapalıyken yazı soluk. Page'i `inactive`, `active` ve "Delete" yazılı soluk `disabled` örneklerini gösteriyor. Toolbar'daki Delete koşulunu kendi `existence.enabled` satırı yerine `enabled` argument'ıyla veriyor. Dil değişmedi.
- Yeni `templates/properties-panel.dsn`: başlık, Name satırı ve satırlar; tek örneği `selected`. Örnek, örnek projenin `featured` kartını editörün gösterdiği gibi gösteriyor: argument satırı, birkaç satır, bir key satırı ve reddedilmiş `structure.template` satırı. Bir test aynı kartı çalışan editörde seçip satırları, sırayı, metinleri ve reddin nedenini örnekle karşılaştırıyor.
- Playground'daki panel artık bu template'in instance'ı. Satırları ve değerlerini playground hesaplıyor; satırların `run` ve `pend` event'lerini template `edit`, `pending` ve `rename` olarak yukarı iletiyor, instance onları eskisi gibi `run-command` ile işliyor. Görünüm, key'ler, kaydırma ve mount etme aynı; `in-use`'da seçim yok.
- Sapma: template'in içi kapalı olduğu için panelin örneği bir satırın state'ini veremiyor. Bu yüzden `property-row`'un `$heldFor`'u artık mount olurken `$refusal`'dan başlıyor: ret alarak mount olan satır onu gösteriyor. Çalışan editörde böyle bir mount yok; davranış değişmedi. Reddedilen metin örnekte satırın gösterilen metni olarak veriliyor.
- Testler yeni identity'lere geçti (`…/properties-panel/.row[…]`, `.name`, `.title`; panelin parçaları template page'inde). Page sayısı dokuz, playground page'inde 28 thing. Yeni testler: `disabled` soluk, çalışan Delete kapalıyken soluk ve açıkken koyu, `properties-panel` page'i örneğini satırlarıyla çiziyor. İnsan koşusu yeniden üretildi (56 adım); görsel kontrole iki page eklendi.
- Kapı ve süreler: kapı yeşil; bu container'da `gen_normalization.py` (Python'un unicodedata'sı 14) ve `gen_math_reference.py` main'de de kırık, macOS storage testi root olarak kırık. Release medyanları (5 koşu), dal / main: seçim değişimi 7,65 / 7,54 ms, commit 66,1 / 66,5 ms, yeniden açmak 36,3 / 39,3 ms.

**08:02 — Playground sürüm 1, aşama 10b: sabit nokta, görsel kareler, insan koşusu, dokümanların kapanışı.**
- `the_rebuilt_playground_browses_like_the_original`: UI'la kurulan package X'te ve K'da `browse` senaryosu her tick çıktısında aynı (kare, piksel, semantics, request, girdi sonucu, schedule, diagnostic); sadece `load:` satırı farklı. X'te tek bir rengi değiştirmek testi ilk tick'te kırıyor.
- `the_rebuilt_playground_rebuilds_itself`: X'te başlatılan playground'da betik X'i byte byte yeniden kuruyor (X2 = X). K'daki ve X'teki kurulum 13.760 tick çıktısında aynı: kare, CPU renderer'ın pikselleri, semantics, request, girdi sonucu, schedule ve diagnostic. Plan schedule'ı ve maliyet diagnostic'lerini dışarıda bırakmaya izin veriyordu; gerek kalmadı.
- Sürücü her tick'i bir satırla izliyor ve her kareyi çiziyor; K'daki koşu 80 s'den yaklaşık 290 s'ye çıktı. Üç test K'daki koşuyu paylaşıyor; X'in kurulumu onun yanında başlıyor (X, K'nın yorumsuz hali; sonda K'daki koşunun tam onu bıraktığı kontrol ediliyor). check.sh üçünü release'te tek satırda çalıştırıyor: bu container'da 305 s.
- Görsel kareler (`target/engine-tests/`): `rebuild-launch.png`, sekiz `rebuild-page-<ad>.png`, `rebuild-selected-selection.png` (Layers'tan seçilen çizili `select`'in çerçevesi) ve `rebuild-entered-instance.png` (`in-use`'daki Pages satırına ikinci tıklama içindeki `name`'e giriyor). Açılan page ve çerçevenin yeri kontrol ediliyor.
- Yeni [playground-v1-human-run.md](../app/docs/human-run.md): kurucunun kısa koşusu ve görsel kontrol listesi. Kısa koşu (55 adım) tam betikten kesiliyor (`short_run.rs`): New project, `tool-button` ve toolbar'ın alt ağacı; editor'ün state'ini okuyan altı satır (`$tool`, `$picked`, …) yazılmıyor ve listede adlandırılıyor. Bir test onu ekransız editörde oynatıp sonucu K'yla karşılaştırıyor ve dokümandaki listenin güncel olduğunu kontrol ediyor (dev'de 10 s); öbürü çalışan playground'un arayüzünde oynatıyor (17 s).
- Dokümanlar: playground-v1.md'ye Başarı ölçütü ve durumu; sürümün dışında kalanlar birleşen işe göre (page silmek Playground sürüm 1'de); Delete butonu sezgisel arayüzde Delete/Backspace'e taşınacak; `check-value` adın type'ını `run-command`'a bırakıyor; bu aşamada salt okunur satır yok. playground-v2.md Playground sürüm 1'i bekliyor. founder-questions: "Desen arayüzü…" sonucunu yazıyor, Delete sorusu karara bağlandı. language/README, agent.md ve engine-scope.md'deki eski cümleler düzeldi.
- Plandan sapmalar: insan koşusu :8004 değil, script'in varsayılanı :8000 (lead'in talimatı); liste `DESEN_REBUILD_SCRIPT`'in çıktısı değil, betikten üretilen Türkçe bir blok; `selected` örneği olmadığı için seçim karesi toolbar düğmesinde; fazladan `rebuild-entered-instance.png`. Canlı ajan koşusu lead'in.
- Açık kalanlar: zamanlama kapıları check.sh'ta değil; bu container'da seçim değişimi 8,7, yeniden açmak 29, commit 62 ms (hedef 50). Çizilen editor'ün seçili hali kurucunun onayını bekliyor.
- Kapı: bu container'da `gen_math_reference.py --check` main'de de kırık (girdileri platformun libm'ine bağlı), macOS storage testi root olarak kırık, unicode üreticileri Python 3.14 istiyor. Gerisi yeşil.

**06:55 — Playground sürüm 1, aşama 10a: playground kendi UI'ıyla kendini yeniden kuruyor.**
- Yeni test `the_playground_rebuilds_itself_through_its_own_ui`: aşama 6'nın betiği (478 adım) çalışan playground'da bir insanın ya da agent'ın yapacağı gibi oynatılıyor. Sürücü (`playground_rebuild/driver.rs`) sadece 09 protokolünü konuşuyor: Load, Launch, Tick ve Input (pointer, wheel, SelectAll, metin, Enter) gönderiyor; sadece tick çıktısını okuyor: diff'lerden kurduğu semantics ağacı, focus, request'ler ve diagnostic'ler. Kontrolleri rol ve erişilebilir adla ya da semantics id'sinin sonuyla buluyor (`/layer[…]`, satırın key'i); Layers'ı ve Properties'i satır pencereye girene kadar wheel'le kaydırıyor; board'un altındakileri sadece canvas aşamasında görüyor.
- Her adımdan sonra kişinin gördüğü kontrol ediliyor: alanın metni, hiçbir satırın altında hata olmaması, düzenlenen thing'in Layers satırının vurgusu, Add'den sonra yeni `thing-<n>`'nin seçili olması ve Select'in geri gelmesi. Üç hata adımı tam olarak `check-value`'nun hatasını ya da reddin nedenini gösteriyor ve Layers'ı değiştirmiyor. Bir page'den çıkarken Layers K'nın adlarının sırasını izliyor.
- Betikten sonra her page açılıyor: Layers K'nın thing'leri (identity'leriyle), her thing Layers'tan yeniden seçilip Properties'te belgenin metnini gösteriyor; canvas'ta semantics ağacının gösterdiği root ve en çok üç node tıklanıyor, vurgu ve Properties kontrol ediliyor. Sonunda `$document` bir kez okunuyor: `format-package`'ı, notlar hariç, K'yla byte byte aynı (C1').
- Engine'e ek: `Engine::state(identity, ad)`, bir thing'in gördüğü state'i protokol dışında okuyor; sürücü onu sadece sondaki okuma için kullanıyor. Plan 10a'yı sadece test sayıyordu; `$document`'ı okumanın başka yolu yoktu.
- UI'da boşluk bulunmadı: betiğin her adımı UI'la yapılabiliyor. Canvas'ta tıklanabilen node'u semantics ağacı gösteren page'ler sınırlı: `example-name`, `node-view` ve `selection-mark`'ın çizdiği her şey girdiyi geçiriyor ya da ağaçta yok; playground'un, `page-item`'ın ve `property-row`'un root'unun rolü olmadığı için ağaçta düğümü yok ve canvas'ta tıklanmıyor.
- Süre: dev'de bir dakikanın üstünde (ilk sürüm 75 s), bu yüzden check.sh onu release'te kendi satırında çalıştırıyor; bu container'da release'te 80 s (adımlar ve page kontrolleri), 7.971 input, 13.760 tick. Bir adımı atlamak, Package input'unun adını değiştirmek, Add'in Select'e dönmemesi, satır hatalarını gizlemek ve satırın belgeyi yazmaması testi adımı ya da farklı satırı adıyla kırıyor.

**04:45 — Playground sürüm 1, aşama 8b: her template'in örnekleri; Layers template'leri adlandırıyor; çizilen editor kullanımda.**
- Template page'leri durumlarını yan yana gösteriyor: tool-button `inactive`, `active`; page-item `page`, `current`, silmeyi bir kez daha soran `deleting`; layer-row `thing`, `selected`, `nested`, `instance`, soluk `undrawn`; property-row `written`, `empty`, `read-only`, `invalid`, `refused`, `name`, `key`. `invalid` `check-value`'nun, `refused` `run-command`'ın gerçek mesajını tutuyor; bir core testi ikisini de editörün kendisinden alıp karşılaştırıyor.
- Layers satırı yatay: thing'in adı ve instance'sa template'inin soluk adı (`format-value`). Hiçbir örneğin mount edilmiş node'unu çizmediği thing'in satırı soluk (`$sources`).
- Playground root'unun örnekleri `empty` ve `in-use`. `in-use`'un state'i küçük bir örnek proje (`home` screen'i, `card` template'i) tutuyor: `get(parse-package({…}), ["document"])` sabit bir çağrı, çünkü member erişimi sabit değil (05 §5.9). Çizilen editor Pages, Layers, iç canvas'ında `home` ve Properties'i dolu gösteriyor. Seçili kart kapalı bir grubun içinde, belge thing'i olarak seçili: çizim yerleşim görmediği için canvas node'unun çerçevesi yerine konamaz.
- `$nodes` üzerindeki doğrusal `find`/`some` taramaları map'lere döndü (`$origins`, `$firsts`); seçim değişiminde yaklaşık 3 ms kazandırdı. 08 §8.2 madde 5, §9.5 madde 4 ve playground-v1.md: Layers satırı thing'i çizen ilk örnekteki node'u seçer.
- Plandan sapmalar: `selected` örneği yok; üç örnekle seçim değişimi 37, commit 214 ms oldu ve `in-use` Properties panelini zaten gösteriyor. tool-button'un kapalı hali örnek olamıyor: `existence.enabled` bir leaf, örnek onu yazamıyor (açık soru). Örnek satırları formatter'ın tek satırında, uzun.
- Zamanlama kapıları kırık (bu container, dal / temel): seçim değişimi 17,9–19,1 / 7,5–10,3 ms; commit 133–150 / 49–50 ms; playground'u yeniden açmak 148–150 / 15,5–16,2 ms. Nedeni iç canvas değil, `in-use`'un çizilen Properties paneli: yaklaşık 1.230 thing, her belge değişiminde baştan `expand` ediliyor ve engine mount edilmiş her thing için kare başına iş yapıyor (performance.md 3–5. adımlar yok). Seçim olmadan `in-use` 7,8 ve 58 ms.
- Testler: on yeni test temel commit'te başarısız, dalda geçiyor; `add_inside_a_closed_thing_selects_the_new_document_thing` pin. Örnek adımı artık playground root'unun identity'sinde (`[empty]`), mevcut testler buna göre güncellendi.
- Durma çözüldü (8b2, lead'in kararı): `in-use` örnek projesini tutuyor ama seçim yok; çizilen editor Pages, Layers ve `home`'u gösteriyor, Properties paneli çizilmiyor. Seçili editörü çizen örnek artık yok (`selected`'ın yerini tutan da buydu); scroller'lar ekran dışını ayıklayınca (performance.md 4. adım) geri gelecek. Beş test seçimsiz hale göre yeniden yazıldı; hepsi 8b commit'inde başarısız. Bu container'da medyanlar (8b2 / 8b / 8b öncesi): seçim değişimi 9,9–12,6 / 24–26 / 7,6–10,1 ms; commit 65–80 / 135–154 / 53–57 ms; playground'u yeniden açmak 34–37 / 164–230 / 19–22 ms. Commit bu container'da 8b öncesi gibi 50 ms'nin üstünde; 8b öncesine göre fark commit'te 12–23, yeniden açmada yaklaşık 15 ms.

**04:03 — Playground sürüm 1, aşama 9: örneklerin adları canvas'ta.**
- Adı olan her örneğin adı, Figma'daki frame başlıkları gibi, root'unun sol üst köşesinin hemen üstünde görünüyor (08 §9.5 madde 3). Ad yeni `templates/example-name.dsn`'in bir instance'ı: overlay'deki `name`, adı olan her örnek için bir tane; 11 px, #6B6B6B, girdiyi altına geçiriyor, alt padding'i 4 px.
- Yeri root'un çizildiği kutudan, overlay'in kutusundan ve adın kendi yüksekliğinden geometry readout'larıyla okunuyor; sabit bir konum yok. Kutular viewport space'inde okunuyor: overlay'i space olarak vermek, açılışta adı olan bir page açıldığında overlay'in ilk layout'undan önce R7011 veriyor (schema/00 §10 madde 8). Canvas kaydırılınca ve zoom yapılınca ad aynı karede root'u izliyor, kendi boyutu değişmiyor.
- Ad açık page'in bir thing'i değil: o page'in Layers'ında ve Properties'inde yok, isabet almıyor; ona tıklamak altındaki node'u seçiyor, altında bir şey yoksa seçimi kaldırıyor. Record biçimindeki bir örneğin ve örneği olmayan bir root'un adı yok. Editor'ün kendi page'i açıkken `name` sıradan bir thing olarak Layers'ta görünüyor.
- Plandan sapmalar: örnek adları `$canvases`'ı değiştirmeden overlay'de eşleniyor (`examples()` ikinci kez çağrılıyor, index'le eşleniyor), çünkü aşama 8b root'u aynı anda değiştiriyor. `$titled` `list<any>` tipli: checker filtrelenmiş bir list'in elemanlarını daraltmıyor. Plandaki `y - 18` yerine adın okunan yüksekliği ve template'in 4 px alt padding'i var.
- Testler: iki yeni playground testi temel commit'te başarısız, dalda geçiyor. Yeni page ve overlay thing'i yüzünden page ve thing sayıları testlerde güncellendi; Layers paneli bir satır kısaldığı için `layer_row` odaklı bir alan varken beklemeden kaydırıyor ve seçim zamanlaması her satırı basmadan önce görünür yapıyor. Bu container'da seçim değişimi medyanı dalda 7,1–7,3, temelde 6,5–8,1 ms; commit dalda 51–53, temelde 47–50 ms (farkın bir kısmı yeni template dosyası).

**03:20 — Playground sürüm 1, aşama 6: yeniden kurma betiği ve komut düzeyindeki kâhin (durdu, 6b'de çözüldü).**
- Yeni test `playground_rebuild`: playground'un kendi package'ından (K), yeni bir projeden başlayıp onu UI'ın eylemleriyle yeniden kuran betiği üretiyor, playground'un durumunda `run-command` ile oynatıyor ve `format-package`'ı, yorumlar hariç, K'yla byte byte karşılaştırıyor. Betik K'yı ve playground'un durumunu birlikte yürüyor; UI'ın zaten gösterdiği bir satıra ya da ada eylem yazmıyor. Kapsama bekçisi hiçbir eylemin kuramadığı her node'u adıyla söylüyor; kendi testi variables, package dışı bir dosya, satırı olmayan bir argument ve key, `check-value`'nun reddettiği bir değerle. İki küçük package da (Rect parameter'ı ve list biçimli örnekler; birbirinin instance'ını kuran iki template) byte byte yeniden kuruluyor. `DESEN_REBUILD_SCRIPT` betiği numaralı bir liste olarak yazıyor.
- Durdu: bekçi K'nın iki satırını UI'ın kuramadığını buldu. Properties satırı değeri önce `check-value` ile okuyor; o da adları `any` sayınca iki geçerli satırı reddediyor: `screens/playground.dsn#playground@state.derived` (`entries($a ?? {})`, D2601) ve `templates/property-row.dsn#property-row/field@input.commit` (`"{slice($a, 0, 1)}"`, D2504). Spec bu hataları üretiyor (05 §12, §14.2); 05 §15.9 sadece D2507'yi muaf tutuyor. Ayrıca normatif 08 §8.9 madde 3 satırın metni `parse-value` ile okuduğunu söylüyor, playground-v1.md ve playground `check-value` diyor. Çözüm (6b, lead'in kararı): `check-value` bir adın bilinmeyen type'ından doğan hiçbir diagnostic'i bildirmez. Checker'da çözülemeyen bir node'a bağlı sonuç da (member, dal, `??`, aritmetik, formunu ya da type variable'ını onun seçtiği çağrı) bilinmez ve her type'a uyar; adlardan bağımsız hatalar yine bildirilir. 05 §15.9, 10 §2.5 madde 4 ve 08 §8.9 madde 3 (satır `check-value` ile okur) bunu söylüyor.
- Betik 429 adım, K byte byte yeniden kuruluyor, 29 not (107 yorum satırı) atılıyor. Bu container'da üretim yaklaşık 3,5 s, oynatma 3,3 s. Üç test 6b'den sonra yeşil; engine'e ek, minimal cover'ın sabit testinin dışa açılması ve 6b'nin checker değişikliği.
- Plandan sapmalar: Pages ve Layers seçimi playground'daki gibi `$page` ve `$selection`'ı yazıyor, komut çalıştırmıyor; `delete` ve `add area` kullanılmıyor; editor'ün reddettiği bir satır bir sonrakinden sonra, satırı henüz olmayan bir satır sonraki turda deneniyor.

**03:08 — Playground sürüm 1, aşama 8a: canvas her örneği çiziyor; seçim işareti bir template.**
- Canvas açık page'i `examples(document, page)`'in her elemanı için bir `expand` ile çiziyor; her çizimin scope'u aynı, sadece `example` değişiyor. Root'lar örnek sırasıyla soldan sağa, üstleri hizalı, aralarında 80 px, canvas'ın başından 40 px içeride diziliyor (workspace yatay flow, `alignment: start`; yerleşim geçici, 08 §9.5). Board'un boyut satırı yok, root'ların etrafında editöre ait kutu yok.
- `fill` bir root: canvas iki eksende kaydırıldığı için her örnekte content box'ın hem genişliğini hem yüksekliğini alıyor (schema/03 S3); ikinci örnek pencerenin sağ kenarının ötesinde başlıyor ve kaydırınca görünüyor.
- Tıklama node'u tıklanan örnekte seçiyor (`$drawing`: isabet eden node'u tutan çizim); çerçeve sadece onun etrafında. Layers ağacı bir kez gösteriyor ve ilk örnekteki node'u seçiyor. Name satırıyla yeniden adlandırma seçimi aynı örnekte tutuyor.
- Yeni `templates/selection-mark.dsn`: çerçeve ve boyutsuz node'un küçük karesi, `frame` ve `point` örnekleriyle. Overlay'deki `selection` onun bir instance'ı; sadece bir canvas node'u seçiliyken mount ediliyor.
- Plandan sapmalar: `$drawn` (örnek adı + ağaç) yazılmadı, okuyan yok; aşama 9 ekler. Board'da `key $root.id` yok, çünkü default key zaten o (D3304). Overlay thing'i plandaki gibi `visible` değil `mounted` ile gizleniyor.
- Testler: yedi yeni test (altı playground, bir core playground) ve yeniden yazılan `the_overlay_frames_the_selected_canvas_node` temel commit'te başarısız, dalda geçiyor. Sayfa ve template sayıları (7 page, 6 template) ve `overlay/selection` adı testlerde güncellendi. Seçim değişimi medyanı dalda 5,9–6,4, temelde 6,0–6,6 ms; commit dalda 44–46, temelde 41–45 ms.

**02:31 — Playground sürüm 1, aşama 5: yeni proje.**
- Sidebar'ın başında Project paneli var: `Package` input'u (başlangıçta `desen/project-1`) ve New project butonu. Buton kutudaki kimlikle en küçük app'i kuruyor: `package.dsn` ve boş `screens/screen-1.dsn`. Dosyaları `parse-package` ile okuyup `check` ile kontrol ediyor; hata yoksa belgeyi değiştiriyor, açılış page'ini açıyor, seçimi kaldırıyor. Hata varsa, ya da metin başka bir kimlik olarak okunuyorsa (arkasında yorum olan bir kimlik gibi), hiçbir şey değişmiyor ve neden input'un altında görünüyor. Kayıt yok; yenilemek editor'ün kendi package'ını açıyor.
- Spec: yeni 08 §8.11 proje açmayı ve yeni projeyi komut değil, çalışan editor'ün eylemi olarak tanımlıyor. 08 §8.1 madde 1, §8.3, 05 §15.9 `run-command`, agent.md ve playground-v1.md bu istisnayı söylüyor.
- Engine: `check` function'ı bu build'de yoktu (R7403). Artık var: checker'ın diagnostic'leri, required engine ve `bindings` verilirse deploy check. Maliyeti canonical byte'lar ÷ 16.
- Plandan sapma: el `$pending = []` yazmıyor. Seçimi `none` yapmak `$source`'u değiştiriyor ve `logic.when($source, changes)` bekleyen satırları zaten düşürüyor.
- Testler: yedi yeni test (üç playground, bir core playground, üç `check`) ve `the_drawn_editor_starts_no_project` (pin) temel commit'te başarısız, dalda geçiyor. Project paneli Layers'ı aşağı ittiği için test yardımcısı Layers satırını görünene kadar kaydırıyor ve önce bir wheel dizisi kadar bekliyor (schema/03 S8); `lowers_the_playground` ve `layers_show_the_open_page_tree_root_first` yeniden yazıldı. Bu container'da seçim değişimi medyanı dalda 5,4–5,5, temelde 5,2–5,3 ms; commit dalda 39–43, temelde 35–36 ms (daha büyük playground belgesi).

**01:09 — Playground sürüm 1, aşama 4: argument, key ve bekleyen satırlar.**
- Properties artık schema/00 §17'nin bütün satırlarını gösteriyor. Name'den sonra instance'ın template'indeki her parameter için bir argument satırı var; parameter'ı olmayan yazılmış bir argument'ın da satırı var, silinebilsin diye. Keyed her path'in (`events.on`, `logic.when`, filter argument'ı olan event'ler) bir key satırı var: `events.on.<custom-event>` gibi etiketli, input'u sadece key kısmını alıyor.
- Key satırı `parse-key` ile okuyor. Parse hatası, path'in key biçimi gibi başlamayan bir metin ve thing'de zaten bulunan bir key (D0106) satırın altında görünüyor; aksi halde canonical key'le boş bir bekleyen satır açılıyor. Bekleyen satır bir değer commit edince üyeyi `set` ediyor ve sıradan bir satır oluyor; seçim thing'den ayrılınca ya da thing yeniden adlandırılınca düşüyor. Satırlar key metinleriyle eşli, seçim değişince yerinde kalıyor.
- Spec: schema/00 §17 madde 5 playground'un bütün satırları gösterdiğini, madde 3 keyed path'leri ve key kısmı kuralını söylüyor; 05 §15.9 `check-value`'nun tek segmentli bir key'i `any` type'lı bir argument olarak okuduğunu yazıyor. playground-v1.md ve engine-scope.md güncel.
- İlk sürüm seçim değişimini bu container'da yaklaşık 0,8 ms büyüttü: yazılmış her key keyed her path için ayrı ayrı süzülüyordu. Sabit satırların key'leri bir map'te; keyed üyeler seçim başına bir kez bulunuyor. Seçim değişimi medyanı dalda yaklaşık 5,9, temelde 5,5 ms (gürültü içinde); commit dalda 41, temelde 38 ms. Commit farkı satırlardan değil, her commit'te kontrol edilen ve çizilen daha büyük playground belgesinden.
- Testler: yedi yeni playground testi temel commit'te başarısız, dalda geçiyor; `check_value_reads_an_argument_without_its_type` pin. Üç core testi (`lowers_the_playground`, `entries_keep_the_assignable_rows`, `the_property_row_checks_what_the_designer_commits`) aşamaya göre yeniden yazıldı.

**00:20 — Playground sürüm 1, aşama V2: canvas'ın content box'ı.**
- Yeni readout `geometry.space.content(space)`: bir thing'in settled content box'ı, yani bounds'un padding'lerle içeri çekilmiş hali, istenen space'te; border onu değiştirmez, scroller'ınki kaymaz ([schema/01](language/schema/01-geometry-layout.md) G13, L1). Her thing için var.
- Mount sırasında, ilk layout'undan önce okunan bir thing'in `bounds`'u ve `content`'i artık R7011 değil, schema/00 §10.7'deki sıfır boyutlu rect; `fixed` bir thing için viewport origin'inde. Değer aynı karenin layout pass'lerinde oturuyor.
- Playground'da `$viewport` (1280×800) ve board'un iki boyut satırı kalktı. Editor canvas'ın content box'ını `@workspace.geometry.space.content(local)` ile okuyup `expand`'e viewport olarak veriyor. `fill` bir root canvas'ı sıradan scroller kuralıyla dolduruyor (1280×800 pencerede 960×720). Pencere değişince root ve çizim aynı karede izliyor.
- Safe area: bir kutu için verilen viewport, `safe-area` vermezse inset taşımaz; canvas ve embedded package'lar aynı kurala uyuyor ([08](language/08-document-editor.md) §9.1 madde 3, §10 madde 8).
- `expand` artık engine'in bütün environment'ına değil, sadece çiziminin okuduğu readout'lara ayrı ayrı bağlı. Properties'te yazmaya başlamak (modality değişimi) canvas'ı yeniden açmıyor; modality okuyan bir çizim onu izliyor. İç içe canvas'larda da böyle.
- Testler: yeni testler temel commit'te başarısız ya da derlenmiyor (`Layout::content` yok), dalda geçiyor. Bu container'da seçim değişimi medyanı dalda 5,1–7,8 ms, temelde 5,2–5,3 ms; commit medyanı dalda 33–36 ms, temelde 35–37 ms.

## 2026-09-28

**23:36 — Playground sürüm 1, aşama 3: page ve thing oluşturmak, yeniden adlandırmak, silmek.**
- Pages başlığında + Screen ve + Template var: `create` engine'in adıyla bir page doğuruyor ve açıyor, seçim kalkıyor. Açık page'in satırındaki "×" eski playground'daki gibi bir kez daha soruyor ve page'i tek bir `delete` ile siliyor; sonra açılış page'i açılıyor. Son page silinmiyor. Kurucunun istediği bu özellik bir yeniden yazımda kaybolmuştu.
- Properties'in başında Name satırı var: `rename`. Page'in root'unu yeniden adlandırmak page'i yeniden adlandırıyor; 08 §8.10 madde 5 bunu yazıyor. Toolbar'daki Delete düzenlenen thing'i siliyor, root'ta kapalı. `types.dsn` kalktı.
- Spec: 08 §8.2 madde 2 ve 05 §15.9 aynı şeyi söylüyor: açık page silinince açılış page'i açılır ve seçim kalkar. Engine başka bir page'in seçili thing'ini tutuyordu; artık kaldırıyor. Başka bir page'in adına yeniden adlandırmak artık "harf büyüklüğü" hatası değil, "zaten var" diyor.
- Testler: sekiz yeni playground testi ve iki genişleyen core testi temel commit'te başarısız, dalda geçiyor. Bu container'da seçim değişimi medyanı temelde 5,4, dalda 5,4–5,8 ms; commit temelde 34, dalda 38–41 ms. Engine aynı; fark playground'un büyüyen belgesinden.

**23:20 — Playground sürüm 1, aşama V: uydurma ekran boyutu yok (engine kısmı; playground kısmı durdu).**
- `expand` bir engine'den çağrılınca `scope.environment`'ın eksik alanları o engine'in environment'ını alıyor (editor'de cihazınki) ve environment değişince çizim yeniden hesaplanıyor; engine yoksa DEFAULT_ENVIRONMENT. İç içe canvas dıştaki çizimin environment'ını alıyor. `expand` artık *env* ([08](language/08-document-editor.md) §9.1 madde 3 ve 7, [05](language/05-expressions-types-functions.md) §14.5, [07](language/07-runtime.md) §17).
- Canvas'ta global readout'lar sadece `"*"` ile zorlanıyor; schema/00 §10 madde 5 ve 9, 08 §9.1 madde 3 aynı şeyi söylüyor. Aşama 0'ın incelemesindeki atıf ve playground-v1.md boşlukları kapandı.
- Durdu: playground canvas'ın content box'ını sayı olarak okuyamıyor. `bounds` border box'ı veriyor; padding leaf'leri `length` okunuyor ve length'ten number'a dönüşüm yok; `responsive.container` sadece canvas'ın child'ı olan board üzerinden okunabiliyor, o da `$canvas`'tan doğuyor. Bu yüzden `$viewport` ve board'un iki satırı yerinde; bunun için dile genel bir content-box okuması (`geometry.space.content`) ekleniyor (aşama V2). Satırlar silinince `fill` bir root'un canvas'ın content box'ını zaten doldurduğu denendi (1280×800 pencerede 960×720).
- Testler: yeni üç test temel commit'te başarısız, dalda geçiyor. Seçim değişimi medyanı bu container'da dalda 5,7–6,6 ms, temelde 5,8–5,9 ms.

**22:50 — Playground sürüm 1, aşama 2: checker önbelleği ve commit süresi.**
- Her `run-command` belgenin tamamını iki kez kontrol ediyordu, canvas yeni belgeyi bir kez daha. Checker artık son dört belgenin sonucunu thread başına tutuyor; bir commit yeni belgeyi bir kez kontrol ediyor. 08 §8.1 madde 3'ün dosya başına önbelleği sonra gelecek. Anahtar canonical metin ve yazıldığı haliyle belgenin kendisi: yalnız metin, normal formda olmayan belgeyi (D6202) normal formuyla karıştırırdı; yalnız belge, anahtarları başka sırada yazılmış bir record'u. Canvas'ın derleme önbelleği de artık böyle.
- `run-command`'ın maliyeti önbellekten bağımsız, kontrol edilen canonical metnin byte'ları ([05](language/05-expressions-types-functions.md) §15.9, §14.8).
- Yeni `playground_commit_times`: açık page'in root'una 20 yeni renk commit ediliyor, kapı medyan ≤ 50 ms. Mac'te commit medyanı yaklaşık 20 ms, seçim değişimi 2,9 ms. Bulut container'ında commit temel commit'te 48–65 ms, dalda 34–47 ms.
- Testler: dört core testi ve bir playground testi. Temel commit'te önbelleği olmayan bir sayaçla üç core testi ve `playground_commit_times` başarısız; `the_check_cache_tells_documents_apart` önbelleğin anahtarını koruyor ve orada `checked` olmadığı için derlenmiyor.

**22:30 — macOS penceresi açıldığı ekranın boyutunda.**
- `--size` verilmezse pencere artık sabit 1280×800 değil, açıldığı ekranın kullanılabilir alanıyla (menü çubuğu ve Dock hariç) açılıyor; önceki bir çalıştırmadan kaydedilmiş pencere boyutu varsa o geliyor. Kurucunun kuralı: çalışan bir tasarım açıldığı ekrana göre davranır, uydurma bir ekran boyutu olmaz.
- Duman testi sabit koordinatlarla çalıştığı için `--smoke` artık `--size` istiyor; test 1280×800'ü kendisi veriyor.

**22:15 — Playground sürüm 1, aşama 7b: `expand` adlı örnekleri çiziyor.**
- `scope.example` root'un bir örneğini adıyla seçiyor; `none` ana örnek, bilinmeyen bir ad R7005. Adlı bir örnek root'un adımına ekleniyor (`#tab[active]`), bu yüzden altındaki her node'un id'si onu taşıyor; `source` taşımıyor ([08](language/08-document-editor.md) §6.2 madde 2, §9.1 madde 1).
- Örneğin argument'ları `scope.arguments`'ın, `states` ve `forced`'u scope'unkilerin altına giriyor; yollar tam runtime identity'ye çevriliyor. Check hatalı bir `structure.example` satırı bütünüyle yok sayılıyor. `none` olmayan `scope.example` için R7403 kalktı.
- Editor'de yeni bir instance'ın argument'ları ana örnekten geliyor. Bir thing'in ya da page'in rename'i ve bir thing'in move'u (`-<n>` ekiyle) örnek yollarını yeniden yazıyor; copy key'leri korunuyor. State ve parameter rename'i bu engine'de olmadığı için onların yeniden yazımı da yok.
- Playground değişmedi; örnekleri 8a'da çizecek. Testler: yeni on test temel commit'te başarısız (biri "pin"), dalda geçiyor. Seçim değişimi medyanı bu container'da temelde 5,2–5,3 ms, dalda 5,2–5,5 ms.

**21:35 — Playground sürüm 1, aşama 7a: adlı örnekler (dil, checker, saklanan biçim).**
- `structure.example` record biçimini koruyor ve adlı örneklerin list biçimini kazandı: her örnek bir `desen::Example` (`name`, `arguments`, `states`, `forced`). İlk örnek ana örnek; spec'te yeni bir instance'ın required argument'ları ondan gelir ([03](language/03-things.md) §6), engine'de 7b'de. `arguments`, `states` ve `forced` `none` olabilir. Mevcut dosyaların hiçbiri değişmedi; schema'daki satır type'ı değiştiği için schema digest'i değişti.
- Checker list biçimini bir scope gibi kontrol ediyor: argument'lar parameter'lara, `states` page dosyasındaki `state.local` entry'lerine, `forced` readout'ların type'larına göre. Yeni kodlar: D3805 (aynı adlı iki örnek) ve D3806 uyarısı (page'in uygulayamadığı bir key); D3804 her örnek için ayrı; `none` bir değer sayılmıyor.
- Yeni document function `examples(document, root)` örneklerin adlarını yazıldığı sırayla veriyor; record, örneksiz root ve check hatalı satır için `[none]` ([05](language/05-expressions-types-functions.md) §15.9). Örneklerin çizimi, identity adımı (`#tool-button[active]`) ve canvas'taki yerleşimi 08 §6.2, §9.1 ve §9.5'e yazıldı; `expand` onları 7b'de çizecek. O zamana kadar `none` olmayan bir `scope.example` R7403.
- 08 §9.1'deki örnek scope'u yeni bir madde değil, madde 1'in paragrafı: böylece §9.1 madde 2–7'ye verilen onlarca referans aynı kaldı.

**21:20 — Playground sürüm 1, aşama 1: E1'in komut yüzeyi düzeltildi.**
- `run-command` artık açık page'in dosyasını alıyor (`page`) ve komuttan sonra açık olan page'i döndürüyor. `create` ve `rename` adsız verilirse engine'in adını alıyor ([05](language/05-expressions-types-functions.md) §15.9, [08](language/08-document-editor.md) §8.7 madde 2). Yeni `escape-identity` bir identity parçasını 08 §6.1 madde 3'ün kaçışıyla yazıyor.
- `desen::Command` 08 §8.3'te "Komut değeri" olarak yazıldı; 08 §8.1 madde 5 yenilendi.
- Add tek komut ve satır yazmıyor: tıklanan thing'in içine ya da page'in root'una bir thing ekliyor; konum satırları kalktı. Add seçiliyken Layers'ta bir satıra basmak o thing'in içine ekliyor; canvas'ta çizilmeyen thing'lere de böyle ulaşılıyor.
- `$page` açık page'in dosyasını tutuyor ve her komut onu alıp güncelliyor. Properties satırları canonical key metnini (`$key`) alıyor ve hedefi `escape-identity` ile yazıyor.
- Testler: yeni beş test temel commit'te başarısız, dalda geçiyor. Seçim değişimi medyanı Mac'te yaklaşık 2,9 ms.

**20:20 — Playground sürüm 1, aşama 0: canvas paket dosyalarını okumuyor.**
- Canvas'ta forced olmayan `data.package.files` artık boş (`{}`); çizilen bir tasarım, çalışan editor'ün dosyalarını okuyup kendini açamıyor. `data.schema.*` canvas'ı çizen engine'in schema'sı ([08](language/08-document-editor.md) §9.1 madde 3, [schema/00](language/schema/00-model.md) §10 madde 5).
- Testler: 1342 test geçti; seçim değişimi medyanı yaklaşık 2,9 ms.

**18:40 — E1: açık projede Add ve yazılabilir Properties, sadece bellekte.**
- Dilde yeni bir document function var: `run-command(document, command, selection)` bir editor komutunu belgeye uygular ve sonraki belgeyi, komutun bıraktığı seçimi ya da reddin nedenini döndürür ([05](language/05-expressions-types-functions.md) §15.9). Komut yeni `desen::Command` değeridir ([08](language/08-document-editor.md) §8.3). Core'un B1a komut modeli üstünde çalışır; ikinci bir komut gerçeklemesi yok. Engine'in taşımadığı komutlar reddediliyor, yok sayılmıyor.
- Playground belgeyi sadece bununla değiştiriyor. Add tıklanan thing'in içine ya da page'in root'una bir thing doğuruyor; `free` bir parent'ta tıklanan noktaya konuyor. Properties satırları `set` ve `remove` çalıştırıyor, reddin nedeni satırın altında görünüyor. Instance içindeki bir thing template dosyasında düzenleniyor.
- Hiçbir şey saklanmıyor ve sayfa yenilenince değişiklikler kayboluyor; bunun için kod yok: belge `state.persistence`'ı olmayan sıradan bir state. Çalışan editor yüklediği programı çalıştırdığı için düzenleme onu etkilemiyor. Çizilen editor hâlâ proje açmıyor.
- Checker'da bir satırı ilgilendiren kurallar (D3013, D3302, D3012, D3801 …) artık satırın identity'sini taşıyor ([10](language/10-diagnostics.md) §2.2 madde 4). Önce thing'inkini taşıdıkları için bir `set` bu hataları kendi hatası saymıyordu.
- Seçim değişimi medyanı yaklaşık 2,9 ms. Bir commit release'te yaklaşık 26 ms, Add yaklaşık 38 ms: her komut belgenin tamamını iki kez kontrol ediyor, canvas yeni belgeyi bir kez daha derliyor.
- Bu adımda yok: "+ Page" (`create`), silme, undo ve redo, kaydetme ve publish.

**17:00 — S1c düzeltmeleri: çizilen editor proje açmıyor.**
- Kurucunun kararı: proje açmak çalışan editor'ün işi. Playground kendi package'ını açılışta, `lifecycle.mount`'ta açıyor. `$document` artık `desen::Package` tipli bir `state.local`; default'u tipin zero value'su, yani boş package. Canvas'ta hiçbir şey çalışmadığı için çizilen editor proje açmıyor: iç içe editor'ler ve R7213 kalktı.
- Kurucunun kararıyla page'in root'u canvas'a doğrudan, 40 px içeride çiziliyor; etrafında editor'e ait bir kutu yok. Root'un `fill` boyutu önizleme viewport'unu (1280×800) dolduruyor; aynı değer `expand`'e de gidiyor ([08](language/08-document-editor.md) §9.3 madde 6).
- İsabet, tasarımın `interaction.pointer.passthrough`'u true olan node'ları atlıyor; çizilen editor'ün overlay'i artık canvas'ını örtmüyor (08 §9.4 madde 1).
- 08 §9.1 madde 7 iç içe canvas'ları tanımlıyor; 07 §16'daki EMBED_DEPTH onları da sınırlıyor.
- Çizilen editor'de page satırı kalmadığı için instance'ın içine girmek, playground'a bir screen ekleyen bir test package'ında deneniyor.

**15:10 — S1c: playground kendi package'ını gösteriyor.** Editor'ün kendi package'ını açmasının üçüncü aşaması.
- Açılışta boş bir sayfa yok: playground kendi belgesini `data.package.files`'tan okuyor, entry screen'ini açıyor ve canvas'ta kendi tasarımını `expand` ile çiziyor. Altı page dosyalarıyla listeleniyor; bir template page'i example'ıyla çiziliyor.
- Seçim 08 §8.2 ve §9.4'teki gibi: instance'a ilk tıklama root'unu seçiyor, ikincisi içine giriyor. Layers page dosyasının ağacını olduğu gibi gösteriyor; tasarımın kendi canvas'ı da sıradan bir thing. Properties düzenlenen node'un satırlarını ifadeleriyle birlikte salt okunur gösteriyor.
- Eski karalama modeli kalktı: `Document`, saklanan belge, Add, yaşam kuralı, "+ Page" ve page silme. Görüntüleyici hiçbir şey saklamıyor. Düzenleme sonraki aşama.
- Engine: canvas'ta çağrılan `expand` bir canvas daha açıyor; kendini çizen editor sonsuza inmesin diye en çok EMBED_DEPTH (4) canvas iç içe açılıyor, sonraki R7213. Spec bunu söylemiyor; okuma lead'in onayında.
- macOS'un pencere testi yazma, IME ve kayıt denediği için playground'un eski halini kendi package'ı olarak kullanıyor.

**13:55 — S1b: `expand` geldi.** Editor'ün kendi package'ını açmasının ikinci aşaması.
- `expand(document, root, scope)` bir screen'i ya da template'i canvas'ın çizeceği `desen::CanvasNode` ağacı olarak açıyor ([08](language/08-document-editor.md) §9.1–§9.2). İkinci bir evaluator yok: runtime canvas kipinde package'ı çalıştırır gibi mount ediyor; handler, trigger ve lifecycle event hiç çalışmıyor.
- Node id'leri runtime identity'leri; headless bir koşunun identity'leriyle birebir aynı.
- Scope'un her alanı etkili: argument'lar, state'ler, data ve status'ler, zorlanmış readout'lar, mode'lar, environment, saat ve `uid` seed'i. Data source'lar ve sample'lar, dependency'lerin template'leri de canvas'ta açılıyor.
- Hatalı belgeler §11.1'deki gibi derleniyor; derlenen belgeler içeriklerine göre önbelleğe alınıyor.
- Playground'un bütün page'leri diagnostic'siz açılıyor; Tasks ekranının listesi `scope.statuses` ile dört durumu arasında geçiyor.
- S1a'nın kabul edilen üç spec metni 05 §15.9, 08 §6.3 ve 08 §10'a girdi. `check` hâlâ R7403.

**12:10 — S1a: package belgeleri değer oldu.** Editor'ün kendi package'ını açmasının üç aşamasından ilki.
- `parse-package` bir package'ın dosyalarını `desen::Package` değerine, `format-package` belgeyi yeniden dosyalara çeviriyor ([05](language/05-expressions-types-functions.md) §15.9). Belge [08](language/08-document-editor.md) §1'in bütün alanlarını adıyla ve sırasıyla taşıyor: asset'ler, dependency'ler ve embedded klasörler dahil. `format-package` line map'i de veriyor (§6.3).
- Yeni global readout `data.package.files` çalışan package'ın archive'ındaki dosyaları veriyor ([schema/04](language/schema/04-state-logic-data.md)). Bir tasarım kendi belgesini `parse-package(self.data.package.files).document` ile okuyor.
- Runtime'da `file` değerleri var; `name`, `type` ve `size` okunuyor.
- Playground ve tasks package'ları kendi belgelerinden byte byte geri yazılıyor. Loader, `desen check` ve `parse-package` artık aynı okuyucuyu kullanıyor; asset ve vendor path'leri de D6001 ve D6005 alıyor.
- `check` ve `expand` hâlâ R7403; `expand` S1b'de geliyor.

**10:50 — Page eklemek artık bir thing eklemek değil.** Kurucu "+ Page"in yeni bir thing eklenmiş gibi hissettirdiğini fark etti. Playground page'i bir thing gibi seçiyor ve yaşam kuralını page'e de uyguluyordu; editör spec'i ise page'i projenin bir birimi sayar ([08](language/08-document-editor.md) §8.2–§8.3). Artık:
- "+ Page" page'i adıyla ("Page 2") doğuruyor ve hiçbir şey seçmeden açıyor; bir page'e tıklamak onu açıp seçimi kaldırıyor.
- Boş page kalıyor; açık page'in satırındaki "×" onu iki basışta siliyor, son page silinmiyor.
- Page canvas'ın kendisi: seçilmiyor ve Layers'ta görünmüyor. İlk denemede page'in root'unu Layers'a koymuştum; kurucu yakaladı, kaldırıldı.

Kapı yeşil. Hataların dersi [lessons.md](lessons.md)'de.

**10:34 — Isınma.**
- Mac gece macOS 27 ve Xcode 27'ye güncellendi; lisans onaylanınca bütün kapı yeni sistemde geçti.
- `web/` klasörü `crates/desen-shell-web/web/`'e taşındı; her platformun shell'i artık kendi crate'inde.
- Sayfa adresindeki `?bindings=`, `?package=` ve `?wasm=` sadece sayfanın kendi origin'ini gösterebiliyor. Bir link'le uygulamaya başka bir backend, tasarım ya da engine verilemez.

## 2026-09-27

**22:39 — Gecenin dört dalı birleşti.**
- **21:21, macOS shell (2. parti).** Klavye, IME, pano, imleç, menüler, platform ayarları ve değişikliklerinin izlenmesi eklendi. Bir karenin ekrana aktarılması release'te 2560×1600 px'te 16–28 ms'den yaklaşık 1 ms'ye indi; kayıtlar artık ana thread'i bekletmiyor.
- **21:32, Playground sürüm 2 A2 ve A3.** Core'da saf bir binding adapter var: `bindings.json`'ı okuyor, D4501–D4513'ü dosyadaki yerleriyle bildiriyor, request kuruyor, cevabı tipli JSON'la çözüyor ve hataları eşliyor. Checker D4001–D4010'u bildiriyor; cevap anahtarı hâlâ tam üç R7403 veriyor.
- **21:58, Playground sürüm 2 B1a.** Core'un `editor` modülü yapısal komutları ve seçenek setlerini taşıyor. Tasks ekranının yapısı seçerek kuruluyor (50 satır; 21 satır B1b'ye kaldı) ve 2.000 seçimlik rastgele yürüyüş hiç hata eklemiyor.
- **22:39, scroll'un eksikleri kapandı.** Gösterme, focus'u uygulayan layout'ta anchoring'den sonra hesaplanıyor; focus'un gittiği ayıklanmış bir öğe önce yerleşiyor (S7 madde 7, S13 madde 3, 06 §7.8). Tasarımın yazdığı zoom da görünümün merkezini koruyor; aynı anda yazılan offset olduğu gibi uygulanıyor (S6).

**23:32 — Runtime eksikleri kapandı; yoldaki işler bitti.**
- Aynı task'ta silinen bir öğenin anahtarına yapılan yeniden adlandırma artık spec'teki gibi: yeniden adlandırılan kopya anahtarı alıyor, silinenin kopyası unmount oluyor (07 §9 madde 5).
- Controlled'dan uncontrolled'a geçen bir bind leaf son değerini tutuyor (schema/00 §9.3 madde 5). Geri alınan bir handler bu değeri kirletemiyor (07 §4.3). Bıraktığı transaction'daki built-in yazma kalıcı (07 §4.1 madde 4).
- Tek yönlü `edge` leaf'lerde (focus, `input.selection`) kullanıcının yaptığı değişiklik artık etkili (schema/00 §9.2 madde 3).
- Her biri bağımsız incelemeden, mutasyon testlerinden ve deneme kapısından geçti; playground çıktıları birebir aynı.
- Kalan küçük durumlar "Bilinen eksikler"de. Kurucunun isteğiyle burada durdum; Playground sürüm 2'nin A4 aşaması ve performans yol haritasının 2–6. adımları, kurucu "devam" deyince başlayacak.

**20:23 — Metin girişinin üç eksiği kapandı.**
- Her task'ın sonunda odaktaki input, task'ın değere ve satırlara yazdıklarıyla eşitleniyor; environment task'ı da dahil.
- Satırlar son layout'tan değil, o anki değerlerinden okunuyor. Bir satırla biten session commit'ini onu bitiren task'ta yapıyor (06 §9.3 madde 3).
- Core bir composition'ı kendisi bitirince session `reset: true` taşıyor (09 §6.1 madde 5).
- Playground çıktıları değişmedi, deneme kapısı yeşil.
- Kalan iki sınır durumu "Bilinen eksikler"de.

**17:36 — Playground sürüm 2 A1, web HTTP taşıması birleşti.**
- `http` request'i sınıra ve web wire'ına eklendi (etiket 15; eski fixture'lar baytı baytına aynı).
- Web shell request'i fetch ile gönderiyor: head gelene kadar timeout, `http-cancel`, `credentials: omit`, önbellek yok, sıralı response parçaları, multipart ve WebSocket. Sadece https ve loopback http gidiyor.
- `?bindings=` load mesajıyla iletiliyor; verilmezse yükleme yolu aynı.
- Playground'un çıktıları değişmedi (deneme kapısı yeşil). Canlı denemede GET 200, POST 201, 409, timeout ve iptal doğru.
- İnceleme testleri 19 kasıtlı bozmayla sınadı; 16'sını yakaladılar. Core yanıtları A4'e kadar okumuyor; macOS'un HTTP gönderimi A4'ten önce ayrı bir adım.

**16:13 — macOS shell'in temeli ve Playground sürüm 2'nin S0 aşaması birleşti.** 1.091 test geçiyor, `scripts/check.sh` ve deneme kapısı yeşil.
- **macOS shell (1. parti).**
  - AppKit'e hiçbir kütüphane olmadan, doğrudan Objective-C runtime'ı üzerinden bağlanıyor. Bağımsız bir inceleme bütün `unsafe` blokları doğru buldu: çağrı imzaları, bellek, ana thread ve ömürler.
  - Pencere, Retina, ekranın yenilenme hızında tick, mouse, trackpad (kaydırma fazları ve momentum) ve pinch zoom çalışıyor. Tasarım diskte saklanıyor.
  - Gizli bir pencere uygulamayı web'deki gibi askıya alıyor. Güncellenen bir uygulamada yeni paket açılıyor. Sistem saati geri alınsa da engine'in saati donmuyor.
  - Playground'un ilk karesi web shell'inkiyle baytı baytına aynı.
  - İki shell'in ortak parçası `desen-shell` crate'ine ayrıldı.
  - Core'a trackpad pinch zoom'u eklendi. Enter native shell'de activation tuşu değil, Space öyle (06 §6.7).
  - Ölçüm: tam pencere bir kare release'te yaklaşık 21 ms. Bunun 7 ms'si yeni görüntünün ekrana aktarılması; ikinci partide yeniden kullanılan bir buffer'la düşecek.
- **Playground sürüm 2, S0.**
  - Tasks'ın cevap anahtarı, iki `bindings.json`, yerel API, `scripts/trial.sh` ve deneme kapısı kuruldu. `desen check` cevap anahtarında tam olarak üç R7403 veriyor.
  - Deneme kapısını iki ajan bilerek bozmaya çalıştı: playground dosyası, kareler, kayıt baytları, kayıt anahtarı, schema satırları, devre dışı testler ve package kimliği. Kapı her birini yakaladı.
  - Son denemede, kapının kendi kopyasını "hep ok de" diye değiştiren bir commit kapıyı atlatabildi. Bu yüzden kapı artık main'in checkout'undan çalışıyor ve dalı yargılıyor.
  - Yedeklenen tasarım yeni kodla hatasız yükleniyor ve baytı baytına aynı geri yazılıyor.

**13:54 — Performans yol haritasının 1. adımı tamam.** Dört dal birleşti; 1.000 test geçiyor. Ölçümler release build'de, native:

| | Önce | Sonra |
|---|---|---|
| Playground: panel açılışı (1.196 thing kurulur) | 60 ms | 31 ms |
| Playground: seçim değişimi | 70–80 ms | 2,5 ms |
| Playground: Enter ile commit | 7,6 ms | 5,6 ms |
| 10.000 öğe: açılış | 3,8 sn | 0,37 sn |
| 10.000 öğe: bir öğeyi düzenlemek | 0,85–1,8 sn | 88 ms |
| 10.000 öğe: kaydırma karesi | 371 ms | 133 ms |

- **Property modeli:** Atanamayan property'ler artık reaktif node yaratmıyor; thing başına node sayısı 58'den 14,5'e düştü. Property'ler string yerine derlemede doğrulanan sayısal kimliklerle taşınıyor.
- **Metin:** Sadece gereken an şekilleniyor; şekillenmiş metin paylaşılan, sınırlı bir önbellekte tutuluyor. Panel açılışında şekillenen paragraf 792'den 72'ye indi.
- **Algoritmalar:** Anahtar eşleştirme, reaktif graf ve state hücresi sayımı karesel olmaktan çıktı; 10.000 öğede ölçümler artık doğrusal büyüyor.
- **Playground:** Satırlar path'le anahtarlanıyor ve seçim değişince yerinde kalıyor.
- **Doğrulama:** Her dalda çıktıların birebir aynı kaldığı, kare, piksel ve semantics özetleriyle doğrulandı.
- **Kalan:** 10.000 öğede kaydırma hâlâ O(N). Engine her karede bütün thing'leri yokluyor. Bunu yol haritasının 4–6. adımları çözer.

**13:40 — Playground sürüm 2 onaylandı, S0 başladı** ([playground-v2.md](../app/docs/version-2.md)). Kurucu küçük uygulama denemesini onayladı. Uygulama içi tarayıcıdaki playground kaydı `.work/backup/`'a yedeklendi. S0; iskeleti, yerel API'yi, deneme scriptini ve playground'u koruyan kapıları kuruyor. Ardından ikinci bir ajan, playground'u bilerek bozarak kapıların bunu yakaladığını kanıtlayacak. A1, macOS shell'in temeli birleşince; A4, performans dalgasının son ajanı birleşince başlayacak.

**13:27 — macOS shell başladı.** Kurucu onayladı. İkinci bir shell, core'un web'e özgü varsayım taşımadığını sürekli kanıtlayacak. AppKit'e hiçbir kütüphane olmadan, doğrudan Objective-C runtime'ı üzerinden bağlanılıyor (decisions.md #6). İlk parti temeli kuruyor: pencere, piksellerin ekrana basılması, ekranın yenilenme hızında tick, package yükleme ve launch, mouse ve trackpad (web'in veremediği kaydırma fazları ve momentum dahil), boyut ve Retina ölçeği, diskte kalıcılık. İkinci parti klavyeyi, IME ile metin girişini, panoyu, imleci, menüleri ve platform ayarlarını ekleyecek.

**13:21 — Web'de içerik kararı** ([web.md](web.md)). Kurucunun sorusu üzerine arama motorlarının ve ajanların sayfaları nasıl okuduğu kaynaklarıyla araştırıldı ve bağımsız olarak sorgulandı. Sorunun kaynağı tembellik değil, canvas ve içeriksiz sunucu yanıtı. Sunucuda gerçek HTML zorunlu oldu; tarayıcı devralırken içerik azalmıyor; sonuç sayfalarının URL'i var; font'lar wasm'dan çıkıyor. Performans tasarımının sayfada aramayı erteleyen D12 kararı geri çekildi.

**12:56 — 5. dalga birleşti.** 961 test geçiyor, `scripts/check.sh` yeşil.
- **Layout artık derinlikte üstel değil.** Baseline'lar layout başına bir kez çözülüyor. Ölçülen boyutlar layout sonuna kadar saklanıyor. Bir flow çocuklarını sadece okuduğu kadar ölçüyor. Eskiden 64 seviye iç içe baseline satırı 60 saniyede bitmiyordu; şimdi 256 seviye yaklaşık 0,5 ms sürüyor. Her flow ve hizalama türü 256 derinlikte zaman sınırıyla test ediliyor. Sonuçların değişmediği, bütün layout sahnelerinin ve 1.500 rastgele ağacın çıktısının birebir karşılaştırılmasıyla ve basit bir referans çözücüye karşı rastgele testlerle doğrulandı.
- **Metin girişi.** Focus bir layout task'ında kaybolunca IME'nin bitmiş metni artık kaybolmuyor. Aynı türden dört hata daha düzeldi: bir outcome'un yarısı hesaplanıp atılıyordu. Yapıştırmanın `position`'ı son pointer konumunu veriyor.

**12:08 — Tembel maddeleşmenin tasarımı kabul edildi** ([performance.md](performance.md)). Üç yaklaşım yazıldı ve üç mercekten (anlam, ölçek, vizyon) değerlendirildi. Kazanan tasarımda "mount" dilin kavramı olarak kalıyor ve anlamı değişmiyor. Engine'in bir thing için kurduğu her şey, gözlenemeyen bir önbellek oluyor. `scroll.virtualization` kalkıyor ve her scroller otomatik olarak ayıklıyor. Maliyet sınırları spec'e karmaşıklık garantisi olarak giriyor. Reddedilen tasarım, ekran dışındaki öğeleri uyutuyordu; aramaların `none` dönmesi ve lifecycle'ın kaydırmaya bağlı olması tasarımın anlamını değiştiriyordu. Spec değişiklikleri engine'le birlikte, yol haritasının adımlarında girecek.

**11:24 — Performans araştırması.** Playground'da seçim karesi yaklaşık 60 ms sürüyordu. Ölçüm, profil ve 100–10.000 öğelik liste testleriyle incelendi:
- Karenin %73'ü engine'in her thing'in yaklaşık 50 property'sini okumasıydı. Bu okumaların %88'i atanmamış property'lerdi ve her biri kalıcı bir reaktif node yaratıyordu. Layout %1, çizim %2 sürüyordu.
- Üç yerel düzeltmenin prototipi kareyi, piksel aynı kalarak 70 ms'den 32 ms'ye indirdi. Panel satırlarını path'e göre anahtarlamak seçim değişimini 80 ms'den 5 ms'ye indirdi.
- Büyük listelerde engine ölçeklenmiyor. 1.000 öğede kaydırma karesi 16 ms, 10.000'de 371 ms; tek bir öğeyi düzenlemek karesel büyüyor. Üç sebebi var: sanallaştırma öğeleri kurmayı atlamıyor; engine her karede bütün thing'leri yokluyor; anahtar eşleştirmede karesel kod var.
- Temel sağlam: reaktif çekirdek, anahtarlı kimlik, frame modeli ve core ile renderer arasındaki ayrım.

Kararlar (decisions.md #13, #18–#20): performans mimarinin garantisidir ve tasarımcı hiçbir performans ayarı yapmaz; GPU renderer ticari mobil yayından önce şarttır ve web'de core bir Worker'da çalışır; görselleri core arayüzü bekletmeden çözer; web'de semantics tree DOM'a yansıtılır. Ölçülen düzeltmeler uygulanıyor ve genel tembel maddeleşmenin tasarımı hazırlanıyor.

**09:35 — 4. dalga birleşti.** 941 test geçiyor, `scripts/check.sh` yeşil.
- **Statik bilgi kanalı.** Checker her ifade node'u için statik bilgileri (tip testleri, `??`'nin hedef tipi, çağrının seçilen overload'u ve sonuç tipi) node adresiyle kaydediyor. `compile::Program` bunları taşıyor, evaluator `Env::statics` ile okuyor. Bununla şunlar spec'teki gibi çalışıyor: `any ?? b` cast'i, record ve map ayrımıyla `put`, `merge` ve `delete-at`, boş `sum`'ın zero value'su ve checker'ın seçtiği overload'un runtime'da çalışması.
- **Sabit çağrılar.** Engine'in taşımadığı bir function'ın sabit çağrısı artık panelde yanlış bir D2605 vermiyor (örneğin `upper("a")`).
- **Emit kuyruğu.** Enter ve ayrılma commit'leri ve clipboard komutları built-in event olarak kuyruğa giriyor; engine kuyruğu boşalana kadar işliyor (06 §4.8, §9.3).
- **R7403.** Load kapısı gerçeklenmeyen yapıları R7403 ile bildiriyor. `desen check` de aynı kapıyı çalıştırıyor, bu yüzden `docs/samples` örnekleri artık R7403 hatalarıyla çıkıyor.
- **Tarayıcıda bulunan bir playground hatası.** `any ?? text` cast'i spec'teki gibi çalışınca, `identity.metadata: { label: 5 }` Layers satırını R7006 ile boş bırakıyordu. Spec'e göre etiket sadece text'tir (schema/01 I3); playground artık text olmayan bir değerde sıradaki adı gösteriyor. Testi eklendi.
- **THING_DEPTH.** Runtime 256'dan derin thing'leri mount etmiyor (R7214); engine her scene'de aynı sınırı uyguluyor ve layout'taki sessiz kesme kalktı. Tam derinlikte bir ağacın layout, boya ve isabet testi 1 MiB stack'te (wasm'ın stack'i) test ediliyor.

**08:30 — 3. dalga birleşti.** 920 test geçiyor, `scripts/check.sh` yeşil. Playground tarayıcıda yeniden denendi: açılış, seçim, panel kaydırma ve Tab'la odağın gösterilmesi çalışıyor.
- **Runtime:** Kardeşler child sırasıyla unmount oluyor. Live state sınırı (R7206) her commit'te denetleniyor ve aşan transaction bütünüyle geri alınıyor. Aralıklar süre, açı ve `every item` biçimlerini okuyor. `increment` time üzerinde çalışıyor. Lifecycle listener'ları çalışıyor. Built-in event'ler için emit kuyruğu hazır.
- **Load:** Başarısız her load tek bir R7401 ve sebebinin konumlu diagnostic'lerini veriyor. Engine'in gerçeklemediği bir yapıyı kullanan package artık runtime'da R7005'le değil, load'da reddediliyor.
- **Checker ve evaluator:** Adlı type'lı union'lar, `symbol | symbol`, `check-value`'nun konumları ve kodları, iç içe `none` type'ı düzeldi. İkinci, kullanılmayan sabit evaluator'ı silindi.
- **Syntax, renderer, CLI:** `0% + N` katlanıyor. Renderer glyph'leri spec'teki gibi tam konumlarında çiziyor ve derin katmanları iteratif geziyor.
- **Semantics:** Core artık semantics diff'ini üretiyor (09 §5.9): rol, ad, state'ler, bounds, `activate` action'ı; ekleme, güncelleme ve silme.
- **Scroll:** Anchoring (S13) çalışıyor. Scroll modeli f64'e geçti; büyük offset'lerde wheel delta'ları kaybolmuyor.

Spec'e dört karar eklendi (Açık kararlar'da): THING_DEPTH ve R7214, R7403, overload seçiminin statik olması ve `inside`'ın Rect formunun önce gelmesi.

**07:00 — 3. dalga başladı.** Yedi ajan ayrı worktree'lerde çalışıyor:
- İncelemenin kalan 26 küçük bulgusu: runtime, load, eval ve types, check, syntax, renderer ve CLI.
- Playground'un ilk sürümü kapsamında olup eksik kalan iki engine parçası: semantics diff ve scroll anchoring (S13).
- Engine'in gerçeklemediği bir yapıyı kullanan package artık runtime'da R7005'le değil, load'da R7401'le reddedilecek. R7005'in anlamı "domain dışı argüman"dır.

**06:50 — playground-v1.md'nin kuralları tarayıcıda tek tek denendi.** Hepsi yazıldığı gibi çalışıyor:
- **Açılış temizliği:** Yeni doğmuş thing seçiliyken sayfa kapanınca bir sonraki açılışta o boş thing yok oluyor.
- **Pages:** "+ Page" boş bir Page 2 doğurup açıyor. Page 1'e dönülünce boş Page 2 yok oluyor.
- **Hatalı değer:** `existence.opacity: abc` input'un altında "Expected `number?`, found the symbol `abc`." hatasını ve kırmızı kenarlığı gösteriyor, değer atanmıyor. `0.5` yazılınca kare yarı saydam oluyor.
- **Silme:** Input'u boşaltmak ya da `none` yazmak property'yi siliyor.
- **Etiket:** `identity.metadata: { label: "Header" }` Layers satırını "Header" yapıyor.
- **Seçim:** Canvas'ta bir thing'e tıklamak onu seçiyor, boş alana tıklamak seçimi kaldırıyor. Seçim yokken panel kapanıyor, canvas genişliyor ve toolbar yeni ortaya kayıyor.
- **Yaşam kuralı:** Property almamış yeni thing, seçim ondan ayrılınca yok oluyor.
- **Tıklamadan önce commit:** Enter'a basmadan yazılan değer, boş alana tıklanınca önce doğru thing'e atanıyor, sonra seçim kalkıyor.
- **Canvas:** Wheel dikey, shift+wheel yatay kaydırıyor. ctrl+wheel imlecin altındaki noktayı sabit tutarak zoom yapıyor.
- **Kalıcılık:** Sayfa yenilenince thing'ler geri geliyor.

Bir kusur bulunup düzeltildi. Zoom'lu ya da kaydırılmış canvas'ta doğum noktası `182.2903527312764` gibi ham değerlerle yazılıyordu; artık tam piksele yuvarlanıyor (playground-v1.md'ye eklendi).

**06:00 — Playground tarayıcıda çalışıyor.** `scripts/playground.sh` ile açılıyor. Tarayıcıda denenip doğrulananlar:
- **Açılış:** Pages ve Layers panelleri, canvas ve Add/Select toolbar'ı çiziliyor. Metinler Google Sans ile, input değerleri mono fontla çiziliyor.
- **Add:** Tool'a tıklanıyor, sonra canvas'a tıklanınca yeni doğmuş thing ekleniyor. Tıklanan noktada doğum işareti çıkıyor, Layers'ta `thing-1` seçili geliyor ve tool Select'e dönüyor.
- **Properties paneli:** `data.schema`'dan üretiliyor, sanallaştırılmış olarak kayıyor ve scrollbar'ı görünüyor.
- **Değer yazma:** `geometry.size: 120` Enter'la atanıyor ve doğum noktası `geometry.position.x`/`.y` olarak kendiliğinden yazılıyor. `appearance.fill.color: #0D99FF` ile mavi kare, `appearance.border.radius: 24` ile köşeler yuvarlanıyor.
- **Seçimi bırakmak:** Boş alana tıklayınca seçim kalkıyor ve panel kapanıyor.
- **İç içe thing:** Karenin içine tıklanınca `thing-2`, Layers'ta `thing-1`'in altında bir kademe içeride doğuyor.
- **Kalıcılık:** Sayfa yenilenince tasarım `localStorage`'dan geri geliyor.
- **Performans (native release):** Panel açılışı 57 ms, tekerlekle kaydırma 5,5 ms, commit 7,5 ms. Tarayıcıda 50 ms'yi aşan bir iş yok.

**05:50 — İnceleme.** Birleşen kod dört alanda tarandı ve 18 doğrulanmış bulgu çıktı. Bunların 16'sı üç ajana düzeltmeye verildi. Kalan ikisi engine'e bağlı; biri web shell bağlantısıydı ve engine ajanı onu kapattı.

**05:15 — 2. dalga birleşti: dil ve runtime tamam.**
- `eval`: ifadeler, operatörler, `match`, cast'ler, function kütüphanesi. Playground'un kendi ifadeleri gerçek dosyalardan okunup doğru sonuç veriyor.
  - CLDR, tzdb, tam büyük-küçük harf dönüşümü, markdown ve URL gerektiren function'lar R7005 ile başarısız oluyor. Bunlar raporlandı.
- `check`: checker, `check-value`, `desen check` ve `desen fmt`. `desen check playground.desen` hatasız, `desen fmt` hiçbir dosyayı değiştirmiyor. Örnek sample'larda sadece iki doğru uyarı çıkıyor (etiketsiz listbox ve input).
- `runtime`: şunların hepsi çalışıyor:
  - thing ağacı, template'ler ve instance'lar, `each` reconciliation, spread ve öncelik
  - action'lar, event dispatch ve custom event'ler, watcher'lar, transaction ve savepoint'ler
  - persistence (SHA-256 adres, JSON blob), launch
  - Ekransız playground testleri: açılış, Add, yaşam kuralı, property yazma ve yeniden açılışta geri gelme, Pages paneli.
  - Seçim değişince yaklaşık 1.200 thing'lik panel 8,6 ms'de yeniden kuruluyor.
- `paragraph`: paragraf düzeni, font registry, layout ölçümü, input ve etkileşim adaptörleri.
- Lexer'da bir hata bulundu ve düzeltildi: interpolation içindeki bir parantezde metin yazılabiliyordu (D0017).
- **Disk.** Ajanların build dizinleri diski doldurdu. Birleşen worktree'ler kaldırıldı ve dev build'lerde debug bilgisi azaltıldı; şu an 13 GB boş.

**04:35 — Engine ajanı başladı (3. dalga).**
- Önce runtime'dan bağımsız kısmı kuruyor: mesaj ve frame döngüsü, paragraflı layout, paint, hit-testing ve çıktılar.
- Runtime main'e gelince onu bu yapıya bağlayacak; ardından input yönlendirmesini ve readout'ları ekleyecek.
- Son adımda web shell'e bağlayacak ve playground'u ekransız uçtan uca çalıştıracak.

Evaluator ile paragraf düzeninin ara hali main'e birleştirildi. Schema'daki bütün options facet'leri §15.2 notasyonunda yazıldı, 513 satır notu İngilizceye çevrildi.

**04:15 — Çizim zinciri uçtan uca çalışıyor.** Runtime olmadan, playground'un iskeleti elle verilen property değerlerinden çizildi ve pikseller doğru yerlerde çıktı: kenar çubuğu, canvas, köşeleri yuvarlatılmış toolbar, properties panel, 1 ve 2 density. Zincir: property değerleri → layout → paint → CPU renderer. Engine'e bu arada şunlar eklendi: property'leri layout ve paint girdilerine çeviren eşleme, hit-testing (06 §4.12), etkin cursor (P3–P5) ve web shell'in CPU renderer bağlantısı.

**03:55 — Engine'in ilk parçaları ve yapıştırma.**
- Engine'in mesaj akışı hazır: aynı pointer'ın ardışık move'ları ve progress'ler birleşiyor, zaman geri gitmiyor.
- `load` adımları hazır: hash, archive, header, engine gereksinimi ve parse. Playground arşivden okunuyor.
- Yapıştırılan içerik artık mod+v `key` input'unun `clipboard` alanıyla geliyor (09 §4.4). Wire biçimi 2. sürüme geçti.
- `desen serve --package` paketi her istekte yeniden arşivliyor. `scripts/playground.sh` build edip sunuyor.

**03:45 — 2. dalga başladı.**
- `eval`: ifade anlamı ve function kütüphanesi.
- `check`: checker, `check-value`, `desen check` ve `desen fmt`.
- `runtime`: thing ağacı, template ve instance'lar, `each`, spread, action'lar, event'ler, watcher'lar, transaction'lar, persistence ve launch.
- `paragraph`: paragraf düzeni ve diğer modüllere adaptörler.

Bu dalganın ortak arayüzleri önce yazıldı:
- `eval::Env`: evaluator ile runtime arasındaki sınır.
- `Value::Thing`: runtime'daki thing referansı.
- `types::lower`: belge tip node'larını ve schema tip metinlerini semantik tiplere çeviriyor. Schema'daki 288 leaf tipinin hepsi okunuyor.

**03:40 — 1. dalga birleşti.**
- `syntax`: bütün gramer, belge modeli, note'lar ve canonical printer. Playground ve örneklerdeki 42 `.dsn` bloğu birebir round-trip ediyor. 1.500 rastgele belge ve 3.000 bozulmuş metinde panic yok.
- `schema`: 785 entry, schema/00 §2'deki bütün alanlar, §19 lint'i.
- `base`: deterministik math (1 ulp içinde), SHA-256, JSON, ECMAScript sayı metni, SplitMix64, `DSNPKG1`.
- `unicode`: NFC, grapheme ve kelime sınırları. Resmî Unicode 16 conformance testlerinin hepsi ve Node Intl.Segmenter ile birebir karşılaştırma geçiyor. Satır kırma UAX #14'e göre çalışıyor.
- `text`: TrueType ve variable font okuma, Google Sans 400–700 düz ve italic, kerning ve mark konumları (CoreText ile aynı sonuç), shaping.
- `render`: CPU renderer. Anti-aliasing, katmanlar, köşe yuvarlama, kenarlıklar, gradient'ler, gölgeler ve glyph'ler çalışıyor. Tam kare 8,2 ms, damage'lı yeniden çizim 0,25 ms.
- `shell`: wasm C ABI'si, ikili wire biçimi (Rust ve JS birebir), tarayıcı katmanı (pointer, klavye, IME, clipboard, storage, cursor) ve `desen serve`.

**03:35 — Layout, paint ve etkileşim birleşti.**
- `layout`: bütün flow'lar (grid ve wrap dahil), boyutlar, min/max, konumlar, scroll, zoom, virtualization ve space dönüşümleri. 76 test. 5352 node'luk bir ağaç 0,79 ms'de yerleşiyor.
- `paint`: Frame üretimi, kararlı id'ler, damage, pixel snapping, glyph resource yaşam döngüsü ve scrollbar'lar. 48 test.
- `interaction`: tuş adları ve chord'lar, pointer jest makinesi (click sayımı, SLOP, claim'ler), focus ve Tab sırası, wheel/scroll/zoom, metin düzenleme modeli (C17, IME, undo). 107 test.
- Eksik bırakılanlar raporlandı: anchor'lar, touch, typeahead, snapping ve momentum.

**02:52 — Etkileşim ajanı başladı.** Pointer jest makinesi, tuş adları ve chord'lar, focus ve Tab sırası, wheel/scroll/zoom ve metin düzenleme modeli (C17), saf ve test edilebilir bileşenler olarak yazılıyor.

**02:50 — Reaktif graf tamam.** Runtime'ın temeli: versiyonlu cell'ler, lazy derived node'lar, dinamik bağımlılık, eşit sonuçta okuyucuları kirletmeme, döngü tespiti (R7010), savepoint'le geri alma (07 §4–§5). 9 test.

**02:47 — Tip modeli tamam.** Normal form, atanabilirlik ve eşdeğerlik (05 §3.7–§3.8), zero value'lar (§2.3), `desen::` engine tipleri (§4).

**02:45 — Layout ve paint ajanları başladı.** Layout: box model, flow'lar, scroll ve zoom. Paint: Frame üretimi, kararlı id'ler, damage, pixel snapping.

**02:40 — 1. dalga başladı.** Yedi ajan ayrı git worktree'lerinde paralel çalışıyor:
- `syntax`: lexer, parser, belge modeli, note'lar, canonical printer, NFC.
- `schema`: `data.schema`'nın bütün entry'leri ve lint.
- `base`: deterministik math, SHA-256, JSON, SplitMix64, `DSNPKG1` archive.
- `unicode`: UAX #29 (grapheme, kelime), UAX #14 (satır kırma).
- `text`: TrueType ve variable font okuma, outline'lar, shaping, kerning.
- `render`: CPU renderer.
- `shell`: web shell'in platform katmanı, JS katmanı, `desen serve`.

**02:35 — M0 tamam.** Cargo workspace (Rust 1.90.0, 2024 edition), crate iskeleti, `desen-frame` sınır tipleri (09 §3–§6), spec'ten üretilen `data.schema` sırası ve diagnostic registry'si (10 §6). `scripts/check.sh` yerel kapıdır: generator kontrolleri, fmt, clippy, testler ve wasm build'i.

**02:20 — Doküman düzeltmeleri başladı.** Sample ve playground incelemesinin bulduğu çelişkiler üç kümede düzeltiliyor (editor komutları, dil anlamı, Playground ve engine sınırı), ardından bütün dokümanlarda çelişki taraması yapılıyor.

## Sıradaki işler

Bir sonraki oturumda ilk bakılacaklar. Yapılanlar buradan silinir.
- **React karşılaştırması.** Aynı playground React'le yazılır ve aynı ölçümlerle karşılaştırılır ([founder-questions.md](founder-questions.md), 2026-09-28).
- **iOS planı.** Önce core'a dokunmatik girdi, sonra iOS shell'i. Rust'ın iOS target'larını indirmek onay ister.
- **Playground sürüm 1'in kapanışı:** canlı ajan koşusu, kurucunun kısa koşusu ve görsel kontrolü ([playground-v1-human-run.md](../app/docs/human-run.md)).
- **"Devam" denince, Playground sürüm 1 kapandıktan sonra:** Playground sürüm 2'de A4 ve sonrası ([playground-v2.md](../app/docs/version-2.md)), performans yol haritasının 0. ve 2–6. adımları ([performance.md](performance.md)).
- **İndirme onayları:** font'lar ve Unicode `LineBreak.txt` (aşağıda, Açık kararlar).

## Bilinen eksikler

Spec'e göre engine'in henüz yapmadığı ya da geç yaptığı şeyler. Her biri düzeltilecek; kapananlar buradan silinir.
- **Metin girişi.** Bir task'ın watcher'larının odaktaki input'a yazdıkları ancak sonraki task'ta modele ulaşıyor; eşitleme settle'dan önce çalışıyor. Bir handler'ın yazdığı satırlar, aynı task'ın built-in düzenlemesine henüz yansımıyor. Pencere focus kaybının etkileri environment task'ında değil, hemen ardındaki task'ta çalışıyor (06 §5.11 madde 2).
- **Bind leaf'ler.** Bir satırın bıraktığı `scroll.offset`'e scroll tuşları (S9), pinch'in başladığı andaki scroller seçimi ve sürükleyerek kaydırma hâlâ son layout'taki kaynağa göre davranıyor; wheel doğru. Engine tasarımın offset yazımını değerin değişmesinden anlıyor: offset'i ve zoom'u ayrı task'larda ama aynı layout'tan önce yazmak "aynı task'ta" sayılıyor, offset'i aynı değere yazmak ise görülmüyor (S6). Hiçbiri playground'da oluşmuyor.
- **macOS IME.** Tek bir tuş basışında yazma, composition ve yeniden yazma arka arkaya gelirse shell hem bir `key` hem bir `insert` gönderebiliyor (09 §6.3 madde 1). Nadir.
- **Gösterme.** Bir layout task'ının içinde yapılan bir focus hareketi bir frame geç gösterilir (06 §7.8). Bugün bunu yapan bir kod yolu yok.
- **Optional'ı adlandıran type'lar.** `type Maybe = text?` ile yazılan bir alan ya da parameter contract'ta ve binding adapter'da optional. Record literal'lerinin checker'ı, runtime cast'i ve template parameter'ları onu henüz required sayıyor (05 §3.3 madde 1).

## Açık kararlar (sabah onayın gereken)

- **THING_DEPTH (07 §8.7).** Layout 256'dan derin thing'leri spec'te karşılığı olmadan sessizce atlıyordu. Yerine bir sınır kondu: 256'dan derine düşecek bir thing mount edilmez ve R7214 verilir. RECURSION_DEPTH ve EMBED_DEPTH ile aynı kalıptır.
- **R7403 (09 §7.3).** Language 1'in bir kısmını gerçekleyen bir engine build'i, gerçeklemediği bir yapıyı kullanan package'ı load'da reddeder ve her kullanımı konumuyla bildirir; `desen check` de aynı kullanımları gösterir. Liste engine-scope.md'dedir. Bu yüzden `docs/samples` örnekleri ilk engine'de açılmaz.
- **Overload seçimi (05 §14.2).** Seçim statiktir ve runtime checker'ın seçtiği overload'u çalıştırır. Bir overload argument'larını kendi çağrısıymış gibi kontrol eder. `inside`'ın Rect formu artık önce gelir; önceki sırada hiç seçilemiyordu, çünkü her Rect aynı zamanda bir Point'tir.
- **Spec netleştirmeleri.** Engine yazılırken spec'in sustuğu yerler, uygulamanın okumasıyla dolduruldu: R7206'nın neyi geri aldığı (built-in yazımları dahil), listener'ların ne zaman bağlanıp ayrıldığı, cell sayımı, semantics diff'inin uygulanma sırası ve sadece focus değişince de gittiği, adlandırılmış type'lı union'lar, `0% + 5`. A1 ile A4 çelişiyordu: artık presentational bir node descendant'larının metniyle sadece role'ü içerikle adlandırılıyorsa adlanır (ARIA'daki gibi).
- **Semantics'te iki boşluk (ilk sürümün dışında, sonra karar).** Bir node'un hangi assist action'larını listelediği ve custom action'ların etiketiyle nasıl taşınacağı tanımsız. `level`, `position`, `set-size`, `orientation`, `shortcut`, `language` ve `value.*` satırlarının SemanticsNode'da nerede taşınacağı da tanımsız. Önerim: action'lar capability'ye göre listelensin ve custom'lar için `{ name, label }` alanı eklensin; satırlar `states` içinde, satır adıyla taşınsın.
- **`any ?? []` tuzağı (05 §12 madde 3).** `a ?? b`'de `a` `any` ise `a`'nın değeri `b`'nin tipine cast edilir. Beklenen tip yoksa `[]`'in tipi `list<never>`'dır, bu yüzden `let $x = $any ?? []` dolu her list'te R7006 verir. Spec şimdi bunu açıkça yazıyor. Önerim: bu konumda `never` elemanlı bir literal'in hedefi `list<any>` ve `map<any>` olsun.
- **Referans biçimi.** `§` sadece başlık numarasıdır; bir madde `§8.7 madde 3`, İngilizce metinde `§8.7 item 3` diye anılır (language/README.md). Mevcut 33 referans bu biçime getirildi.

- **Web'de native edit menüsü (U9.4).** Tarayıcı kendi context menüsünü istek üzerine açamıyor. 09 §5.10'a göre web shell `edit-menu` isteğini yok sayıyor; kopyala, kes ve yapıştır tuş chord'larıyla ve tarayıcının Edit menüsüyle çalışıyor. İki yol var:
  - Tarayıcının menüsünü odaktaki metin alanında kendiliğinden açmasına izin vermek. Bu durumda tasarımın `prevent`'i web'de menüyü iptal edemez.
  - Kısıtı decisions.md #15'e not olarak eklemek.
- **Shadow token'ı.** tokens.md artık shadow token'ını `list<Shadow>` type'lı bir leaf token'ı olarak tanımlıyor. `appearance.effect.shadow` birden çok gölge taşıyan bir leaf olduğu için bu seçildi. Tek bir `Shadow` token'ı da listenin elemanı olabiliyor. U7.2 "composite token bir group'a verilir" diyordu; shadow bu açıdan istisna oldu. Onayın gerekiyor.
- **playground-v1.md örneği.** Properties panel örneğindeki `manipulation.draggable [true]` satırı `[move]` oldu. Bu satırın type'ı `move | copy | link` olduğu için `true` geçersizdi.
- **language.md'de iki netleştirme.** Anlam değişmedi, onaylanmış metin daha kesin hale geldi:
  - Satır kırma eşikleri açıkça yazıldı: 4'ten fazla eleman ya da 2 seviyeden derin iç içelik. U10'daki kuralın aynısı.
  - `none` bir satırı atanmamış bıraktığında önce daha zayıf kaynağın (template satırı ya da spread), o da yoksa schema default'unun geçerli olduğu yazıldı. 03 §11 ile uyum için.

- **Font'lar.** İnternetten indirmeden, diskteki açık lisanslı dosyalar kullanıldı. `sans` için Google Sans variable font'ları seçildi (SIL OFL 1.1): ağırlıklar 400–700, düz ve italic. `mono` için Liberation Mono 1.04 kullanıldı; lisansı Liberation 1.x lisansıdır ve 700 ağırlığı yoktur. Tam OFL metni ve daha iyi bir mono font için indirme onayı gerekiyor.
- **Unicode verisi.** Spec Unicode 16.0.0'ı sabitliyor. Resmî UCD dosyaları diskte yok, bu yüzden veriler şöyle toplandı:
  - Normalizasyon: Python 3.14'ün `unicodedata`'sı. Bu doğrudan 16.0.0'dır.
  - Grapheme ve kelime sınırları: macOS ICU'sundan alındı ve Node 24'ün ICU 77'siyle (Unicode 16.0) birebir karşılaştırılıyor.
  - Satır kırma (`Line_Break`): macOS ICU'sundan, 16.0'da atanmış karakterlerle sınırlı olarak alındı. Ancak macOS ICU'su Unicode 17.0'dır ve bu veri 16.0 karşılığıyla doğrulanamıyor.

  Resmî `LineBreak.txt` ve test dosyalarını indirme onayı gerekiyor. Generator ara dosyaları UCD biçiminde yazıyor, bu yüzden resmî dosyalar geldiğinde kod değişmez.

---
type: record
status: historical
scope: core
---

# Kaynak ayrımı öncesi test kataloğu

Bu eski katalog kaynak sahipliği düzenlenmeden önceki durumun tarihsel kaydıdır. Güncel test girişi [testler rehberidir](../tests.md); eski sayılar, App yolları ve test yerleşimleri bugünkü şart değildir. Aşağıdaki tam açıklama kökeni korur.

Bu belge o tarihteki testlerin ne işe yaradığını teknik olmayan bir dille anlatır. Sayılar, kaynakta `#[test]` işaretiyle yazılmış testlerin sayısıdır (17 Ekim). Çalışma anında bir testin içinde birden çok kontrol bulunabilir.

Önce iki ayrımı bilmek yeterli:

- **Desen** bir tasarım dili ve onu çalıştıran motordur (engine). Testlerin büyük çoğunluğu Desen'i sınar.
- **Desen App** (editör), Desen ile yapılmış sıradan bir uygulamadır. Onun testleri yalnız App'in doğru çalıştığını sınar; Desen'in mimarisinin ölçüsü değildir.

## Mobil metin seçimi

`engine/tests/touch_selection.rs`, uzun basmanın bir kez kelime seçmesini, bırakmanın tıklama üretmemesini ve seçim uçlarını sürüklemeyi sınar. Girdi tutulan parmağın altından kaysa da uzun basma o girdinin kelimesini seçer ve callout'u o girdi ister; ikincil basmanın bağlam menüsü düştüğü yerde yeniden hit-test edilir. Seçili aralığın içine tek dokunuş ve uzun basma aralığı korur, callout ister ve olağan dokunuş gibi etkinleştirir; fareyle kurulmuş aralıkta dokunuş tutamaçları gösterir. Dışarıdaki dokunuş, iki/üç dokunuş ve kelime seçimi olağan kalır. Menüden gelen Tümünü Seç yalnız gösterilen menünün token'ıyla bir kez çalışır ve callout'u yeni seçimle yeniden açar. Callout açıkken seçili kelimenin üstüne yazmak onu değiştirir ve core bir kez `edit-menu-close` gönderir; kapanan callout'un Tümünü Seç'i bir şey seçmez. Değeri değiştirmeyen Copy'de core kapatma isteği göndermez. Eski, tekrarlanan ya da bilinmeyen token; aynı toplu işte focus gidip gelmesi, pencere blur'u, readonly'ye geçişle biten oturum ve düzenlenemez hale gelen hedef hiçbir şey seçmez. Arka plandaki menünün hedefi focus alır. Emoji/birleşik harf, sağdan sola metin ve sarılmış satırlarda gerçek harf konumunu kullanır. Salt okunur metinde seçim yapılır ama yazı değişmez. İptal, ikinci parmak ve pencere odağı kaybı eski sürüklemeyi sürdüremez. Kenarda tutulan parmak yeni hareket gelmeden metni kaydırır.

Aynı testler uzun basmanın kendi saatinde çalışmasını, aynı andaki bırakma/iptalin önce gelmesini ve bu karede doğan zamanlayıcının sonraki kareyi beklemesini de doğrular. Web `text-input.test.mjs`, yazılım klavyesinin `selectionchange` olayını Unicode code point aralığına çevirir; IME ve başka odaktaki seçimi karıştırmaz. Bunlar gerçek telefon kabulünün yerine geçmez.

18 Ekim'deki ek UI kararı için yeni aday hazırlanıyor: seçim yokken mavi nokta çizilmemesi, dikey imleci ancak yeterince hareket ettikten sonra sürükleme ve kısa dokunuşta klavyeyi koruma; çift dokunuşla kelime, üç dokunuşla bütün metin seçme; iki seçim noktasının normal tasarımın üstünde görünmesi. Kontroller normal border sırasını, gerçek kırpmayı, dönüşümü ve üst sahne layer önceliğini de kapsamalı. Yeni kaynağın bu kontrolleri, tam kapısı ve fiziksel telefon kabulü henüz tamamlanmadı; önceki adayın sonucu buna taşınmaz.

`e849d547` önizlemesinde kurucu noktaların görünümünü ve dikey imleç sürüklemeyi doğruladı; çift ve üç dokunuşu reddetti. Sonraki regresyonlar ayrı touch press'lerinin farklı konum ve kimliklerini, yoğunluk 1/2/3'ü ve caret yakınındaki küçük temas hareketini de kapsar. Son adayın fiziksel sonucu açık kalır.

`227b0e2a` kaynağında kurucu önceki davranışları akıcı buldu. Son görsel regresyon, aralık seçimi ve uç sürüklemesi boyunca caret boyanmadığını; seçim tek konuma döndüğünde yeniden boyandığını sınar. Seçim rengi, tutamaçlar ve metin oturumunun gerçek caret geometrisi ayrıca korunur. `4746b0d1` görsel düzeltmesi telefonda kabul edildi. Sonraki uç geometrisi testi başlangıç dairesini üstte, bitişi altta; iki mavi çubuğu gerçek normal caret ile aynı ölçüde sınar. Her iki uçta collapse, yeniden genişletme, crossing ve yeniden tutma; collapse bırakılınca normal caret'e dönüş; ortak etkileşim katmanı ve yoğunluk 1/2/3 kapsam içindedir.

## Kapı: `scripts/check.sh`

Birleştirmeden önce çalışan tam kontroldür. Sırayla:

1. Üretilmiş tabloların (şema, property kontrolleri, tanı kodları, Unicode ve matematik tabloları) kaynaklarıyla güncel olduğunu denetler.
2. Kod biçimini (`cargo fmt`) ve kod uyarılarını (`clippy`, uyarı hata sayılır) denetler.
3. Önce `desen-core` (dil ve motor) testlerini hata ayıklama derlemesinde, sonra bütün projenin testlerini ürün derlemesinde (release) çalıştırır. `#[ignore]` ile işaretli testler burada çalışmaz: ölçümler (ör. `architecture_metrics`), `app_authoring.rs`'nin elle çalışan koşucuları, `app_digest.rs`'in özet yazan testleri (onları `scripts/trial-guard.sh` çalıştırır) ve 8000 portunu isteyen HTTP testi. Native smoke da `DESEN_WINDOW=1` olmadan pencere açmaz.
4. Web sürümünü (WebAssembly) ürün derlemesiyle derler. macOS kabuğunun macOS dışında da derlenebildiğini `cargo check` ile denetler; AppKit bölümü bu denetimin dışındadır. macOS uygulamasını kurmaz.
5. Dağıtım (`tools/distribution`) ve sunucuya yayın (`tools/deployment`) betiklerinin Python testlerini çalıştırır. CLI'ı ve wasm'ı ürün derlemesiyle derleyip npm paketini hazırlar (`npm/desen/build.sh`); bu adım hiçbir şey indirmez ya da kurmaz. Sonra npm paketinin ve web kabuğunun JavaScript testlerini çalıştırır.

Hepsi geçince `check: ok` yazar. Kapı, Cargo çıktısını `CARGO_TARGET_DIR` ile başka bir klasöre yazarak da çalışır: CLI ikilisi ve wasm dosyası o klasörden okunur (`tools/distribution/build.sh`, `worker.test.mjs`); npm ve web hazırlık dosyaları yine depodaki `target/` altına yazılır.

## Desen'in kendisi

### Dil: yazım, okuma, denetim ve derleme (`crates/desen-core/src/syntax`, `check`, `types`, `schema`, `diag`, `compile`; `crates/desen-core/tests/`)

- **Yazım (22 + 50 test).** Bir `.dsn` dosyasının doğru okunduğunu ve tek bir standart (kanonik) biçimde geri yazıldığını sınar; zaten standart biçimdeki metin bayt bayt aynı kalır. Hatalı yazımın doğru yerde ve doğru kodla bildirildiğini de sınar.
- **Denetim (74 test).** Bir paketteki hataların (yanlış tip, olmayan isim, döngü, eksik parametre…) yakalandığını, bir düzenlemeden sonra yalnız etkilenen dosyaların yeniden denetlendiğini ve bunun baştan denetimle aynı sonucu verdiğini sınar.
- **Tipler (18) ve şema (39).** Hangi tipin hangisine atanabildiğini, birleşim (union) tiplerinin sadeleşmesini, yazılan tiplerin motor tiplerine çevrilmesini ve sıfır değerlerini sınar. Her property'nin şemadaki tanımının tutarlı olduğunu da sınar.
- **Tanı kodları** (`diag`, 3 test). Kod listesinin sıralı ve tekrarsız olduğunu, kodların bulunduğunu ve tanıların dosya ve yere göre sıralandığını sınar.
- **Derleme** (`compile`, 11 test). Denetlenen paketin çalışma anının kullandığı programa çevrildiğini sınar. Bu motorun henüz çalıştırmadığı yapıların (zamanlayıcılar, `close`, geçişli `navigate`, bazı fonksiyonlar) paket açılmadan, yeriyle birlikte reddedildiğini de sınar. Testlerden biri App paketini de derler.
- **Gidiş-dönüş ve rastgele metinler** (`roundtrip.rs`, `random_documents.rs`). Belgenin yazılıp tekrar okununca değişmediğini sınar. Rastgele üretilmiş belgeler, App paketinden bozularak üretilen metinler ve rastgele baytlarla okuyucunun (parser) çökmediğini de sınar.
- **Paket denetimi** (`tests/check.rs`, 6 test). App paketinin ve Tasks denemesinin denetimden hatasız geçtiğini sınar. Örnek paketlerin ve garip değerlerin denetimi çökertmediğini de sınar.
- **Sayfalar** (`pages.rs`, 17 test). Bir page'in boş ya da çok köklü olabildiğini sınar. Köklerin birbirinden bağımsız olduğunu, screen ve template rollerinin yalnız açıkça yazılınca geçerli olduğunu da sınar.
- **Örnekler ve denemeler** (`runtime_samples.rs`, `trials.rs`, `trial_binding.rs`). `docs/samples/` paketlerinin çökmeden ya çalıştığını ya da bu motorun desteklemediği bir yapı yüzünden düzgünce reddedildiğini (R7403) sınar. `trials/` dosyalarının standart biçimde yazıldığını, App'in kimliğini almadığını ve `bindings.json` kurallarına uyduğunu sınar. Tasks denemesinin iki `bindings.json` dosyasının aynı istekleri ve aynı değerleri verdiğini de sınar.
- **Tek testlik dosyalar.** `editor_tasks.rs`: Tasks ekranının yapısı editör komutlarıyla ve editörün sunduğu seçeneklerle kurulabilir (adlar, metin, sayı ve renkler elle yazılır). `page_creation_regression.rs`: yeni bir page'e thing ekleyip silince page yine boş kalır. `unicode_normalize.rs`: NFC ve NFD sonuçları ICU örnekleriyle aynıdır.

### Temel parçalar (`base`, 48 test)

Motorun kendi yazdığı temel parçaları sınar: paket arşivi, JSON okuma ve yazma, sayıların yazılışı ve okunuşu, base64, SHA-256 ve rastgele sayı üreteci. Matematik fonksiyonlarını yüksek hassasiyetli referans değerlerle karşılaştırır. Bunlar her makinede aynı sonucu vermelidir.

### İfadeler ve fonksiyonlar (`eval`, 115 test)

Hesap, karşılaştırma, metin, liste, kayıt ve tarih fonksiyonlarının sonuçlarını sınar. Dilin kendi araçlarını da sınar: belge düzenleme komutu `run-command` (reddedilen bir komut hiçbir şeyi değiştirmez), paket fonksiyonları (`parse-package`, `check`, `format-package`), Markdown okuma ve property kontrollerinin listesi (`value-controls`). Ayrıca bir ifadenin kaç adım çalıştığını ve gereksiz bellek ayırmadığını sayaçlarla ölçer: örneğin `$a.b` gibi bir okumanın hiç ad listesi kurmadığı.

### Çalışma anı (`runtime`, 249 test; `reactive`, 19; `value`, 15; `binding`, 45)

- Bir tasarımın açılışını, state'lerin değişmesini, watcher'ların ve geri alma geçmişinin çalışmasını sınar. Zamanlayıcı eylemleri (`after`, `every`, `debounce`) bu motorda henüz yok; bunları kullanan bir paketin açılmadan reddedildiğini `compile` testleri sınar.
- Listelerin anahtarla eşlenmesini: bir öğe eklenince ya da sırası değişince yalnız gerekenin yeniden kurulduğunu sınar.
- Bağımlılık grafiğinin yalnız değişenleri yeniden hesapladığını sayaçlarla sınar.
- Bir işlem yarıda kalınca durumun geri alındığını ve isteklerin (dosya, ağ, depolama) doğru sırayla gidip geldiğini sınar.
- **Sınırlar.** Canlı state sınırı, derinlik sınırı ya da watcher döngü bütçesi aşılınca işlemin durduğunu ve geri alındığını sınar.
- **Kalıcı state.** Kaydedilen değerlerin yeniden açılışta geri geldiğini sınar.
- **`expand` ile çizim** (`canvas.rs`, 94 test). Bir tasarımın örneklerinin verilen state, mod, ortam ve saatle çizildiğini sınar. Çizimde handler'ların hiç çalışmadığını ve dosya açılmadığını da sınar.
- **Bırakılan handle'ın dosyaları** (`a_kept_drawing_does_not_keep_the_files_of_a_handle_the_page_let_go`). Bir sayfa, bir dosya isteğinin handle'ını `expand` ile çizdirdiği bir tasarıma verir, sonra handle'ı bırakır. Test dosyalardan yalnız zayıf referans tutar. Handle bırakılınca önbellekteki çizim dosya baytlarını tutmamalıdır. Düzeltmeden önce bu test tam bu noktada düşüyordu.
  - Bir handle'ı başka bir yer hâlâ tutuyorsa defter onu bırakmaz; bu kural değişmedi.
  - Bir çizime doğrudan verilen dosya referansları bu testin kapsamı dışındadır ve ayrıca doğrulanmadı.
- **Tutulan çizimler ve bellek.** `expand` ile açılan ağaçların bellekte tutulmasını sınar:
  - tuttukları belleğin motorun kendi odasını aşmadığını;
  - bırakılınca ayırıcıya geri verilenin hiçbir zaman hesaplanan ağırlığı aşmadığını, yani hesabın gerçek kullanımın altında kalmadığını (sayan ayırıcıyla);
  - yerinde güncellemenin baştan açmayla aynı sonucu verdiğini.
- **Değerler** (`value`). Değerlerin eşitliğini ve özetini (hash) sınar. Metnin Unicode NFC biçiminde tutulduğunu, kayıtlarda anahtar sırasının korunduğunu ve bir değerin tuttuğu bellek hesabını da sınar.
- **Bağlama** (`binding`). Bir uygulamanın `bindings.json` dosyasının pakete uyduğunu (dağıtım denetimi, D4501–D4513 kodları) sınar. Sözleşme çağrılarının doğru HTTP isteklerine (yol, sorgu, gövde), gelen cevapların da doğru değerlere ya da doğru hata türüne dönüştüğünü sınar. Cevaplar 16 MiB ile sınırlıdır; `http` adresleri yalnız yerel makine için kabul edilir.

### Görünüm: yerleşim, metin, çizim (`layout` 109, `text` 82, `paint` 48, `unicode` 52; `crates/desen-render-cpu` 77)

- **Yerleşim.** Kutuların boyut ve konumlarını, kaydırmayı, yapışkan başlıkları, ızgarayı ve sanal listeleri sınar. Dönüşümlerin (transform) yerleşimi değiştirmediğini, derinlik ve ızgara hücre sınırlarını da sınar.
  - 6 test, çok derin iç içe ağaçların 1 saniyeden kısa sürede yerleştiğini denetler. Bu bir hız hedefi değil, işin derinlikle katlanarak büyümediğinin kontrolüdür.
  - 4 test (`layout/tests/playground.rs`) App'in editör düzeninin elle kopyalanmış bir hâlini 1280×800'lük bir alanda sınar: kenar çubuğu 240 px, Properties 320 px, araç çubuğu kenardan 16 px. App paketini okumaz; App'in düzeni değişirse bu beklentiler kendiliğinden güncellenmez.
  - Sayıya elle çalışan `layout_5000_nodes` ölçümü de dahildir.
- **Metin ve Unicode.** Satır kırmayı, yazı tipi okuma ve seçimini, harf ve sözcük sınırlarını, normalleştirmeyi, büyük/küçük harf dönüşümünü, imleç ve seçimi sınar. Harf ve sözcük sınırları Unicode 16'nın resmî test dosyalarıyla karşılaştırılır. Satır kırma macOS'taki ICU'dan alınmış örneklerle, harf genişlikleri CoreText'ten kaydedilmiş değerlerle karşılaştırılır. Sağdan sola yönde yalnız satır hizasının döndüğü sınanır; karışık yönlü metni yeniden sıralama (bidi) motorda henüz yok.
- **Çizim ve piksel.** Karenin parçalarını, hasar bölgelerini, piksellere hizalamayı ve kaydırma çubuklarını sınar. CPU çizicisinin 77 testinden 13 kontrol pikselleri kayıtlı referans görüntülerle karşılaştırır; diğerleri seçilmiş pikselleri ve tek tek parçaları (bulanıklık, karışım, yol, bölge) sınar. `examples/throughput.rs` test değildir; çiziciyi 1280×800'lük bir karede elle ölçen bir programdır, eşiği yoktur.

### Motor (`engine`, 264 test)

- Mesajların (yükleme, açılış, tıklama, klavye, tekerlek) bir kareye dönüşmesini, isabet testini, odak ve erişilebilirlik ağacını sınar.
- Bir değişiklikte yalnız değişen Thing'lerin yeniden okunduğunu sayaçlarla sınar. Bildirimli yol ile her şeyi denetleyen yolun aynı sonucu verdiğini karşılaştırır.
- Ayrıca bir thing'i doğrudan taşımayı ve boyutlandırmayı, sayfalar arası gezinmeyi ve geri gitmeyi, odaktaki metin alanının düzenlenmesini (IME, seçim, yapıştırma), saatleri, kopyala-yapıştır ve dosya seçici isteklerini, klavyeyle geri alma yönlendirmesini, kaydırma çapasını, sanal listeleri ve derinlik sınırını sınar. 264'e elle çalışan `architecture_metrics` ölçümü de dahildir.
- **Dokunma** (`tests/touch.rs`, 9 test). Bir dokunuşun düğmeye click ve tap gönderdiğini ve odağı basışta değil tap'te taşıdığını sınar. Dokunulan bir metin alanının yazı aldığını, listede parmakla sürüklemenin listeyi parmakla birlikte kaydırıp basışı iptal ettiğini de sınar. İki parmağın uzaklığı SLOP'u aşınca pinch'in start, change ve end evrelerini verdiğini ve ilk basışı iptal ettiğini de sınar. Beş ek test, tamamlanan dokunuşun yazı girişini gerçekten etkinleştirdiği bilgisinin kabuğa doğru verildiğini sınar: aynı alana yeniden dokunma ve tasarımın kendi odak komutları çalışır; engelleme, kaydırma, iptal, ikinci temas, pencerenin odağını kaybetmesi, alanın kapanması ya da düzenlenemez olması eski sonucu kullanmaz. Bu bilgi, dokunulacak alanı önceden tahmin etmez.
- **Desen metin tutamaçları** (`tests/touch_selection.rs`). Farklı yoğunluklarda merkez dışından tutup seçimi sıçratmadan taşıma, yakın uçları daraltma/genişletme ve karşı uçtan geçip yeniden tutma, gerçek clip ve normal kontrolleri koruma sınanır. Aynı seçim modeli iOS web, Android web ve macOS native ortam değerlerinde kullanılır; normal, boş ve çok satırlı metinde art arda tap, klavye etkinleştirme ve yazma da denetlenir. Unicode, RTL, satır kırılması, readonly, autoscroll ve iptal kapsamı korunur. Yeni dikey imleç, iki/üç dokunuş ve ortak etkileşim katmanı adayının durumu üstteki mobil metin bölümündedir. Motor kontrolleri fiziksel telefonda kullanım kabulü değildir.
- Üç motor testi gerçek App paketini (`app/project`) yükler. Bunlardan `loads_the_playground`, App'te `playground` ekranı ve tam 17 template bekler; App'e template eklenir ya da çıkarılırsa bu motor testi düşer. Derleme, çalışma anı, denetim ve gidiş-dönüş testlerinin bazıları da App paketini büyük bir gerçek örnek olarak kullanır.

### Etkileşim ve editör modeli (`interaction` 113, `editor` 69)

- **Etkileşim.** Tıklama ve sürükleme, odak ve Tab sırası, tekerlek, kaydırma çubuğu ve yakınlaştırma, klavye kısayolları ve metin alanı modelini (imleç, seçim, IME, pano, alan içi geri alma) sınar. Dokunmada press'in temas anında gittiğini ve hover olmadığını sınar. Claim'siz biten temasın release, tap ve click ürettiğini, 10 px'lik SLOP'u, tek eksenli movable'ın yalnız kendi ekseninde claim edildiğini de sınar. Sürüklemenin wheel'in seçeceği scroller'ı kaydırıp press'i iptal ettiğini ve ikinci temasın ilkini iptal ettiğini de sınar.
- **Editör modeli.** Genel belge düzenleme komutlarını (aç, seç, ekle, değer yaz, kaldır, taşı, sil, ad değiştir, sayfa oluştur, yerleştir, giriş ekranını seç) sınar. Her komut için sunulan seçeneklerin belgeye hata eklemediğini (2.000 adımlık rastgele yürüyüş dahil), sözleşme tanımlarının yazılmasını ve toplu komutların bir bütün olarak uygulanmasını da sınar. Editör modelinde belge için geri alma komutu henüz yok; metin alanındaki geri alma etkileşim testlerinde, tasarım geçmişindeki geri alma çalışma anı ve motor testlerinde sınanır. `editor` sayısına elle çalışan `measure_the_option_sets` ölçümü de dahildir.

### Kabuklar, CLI ve servisler

- **Kabuklar.** Ortak kabuk (`desen-shell`), web kabuğu (`desen-shell-web`, Rust ve JavaScript testleri), native ortak katman (`desen-shell-native`, 82), Apple köprüleri (`desen-shell-apple`, 36, biri yalnız elle), macOS kabuğu (`desen-shell-macos`) ve iOS kabuğu (`desen-shell-ios`, 18: dokunma, okumalar, klavye, düzenleme menüsü) için (bu dört sayı 19 Ekim) şunları sınar: mesajların iki yönde doğru kodlanması, tuşlar, imleç, pano, dosya kaydetme, depolama, Worker'da çizim ve sunum, gezinme; HTTP istekleri, zaman aşımı ve iptal; dosya ve klasör seçici; metin girişi ve IME; yeni paket açılmazsa son çalışan pakete dönüş; açılışta WebAssembly'nin yüklenmesi; saat ve tick planı (aynı anda tek motor adımı); fare, trackpad ve pinch. İki parmak pinch'inin, çekirdek tüketmezse sayfayı yakınlaştırdığını ve Safari'nin aynı parmaklar için gönderdiği `gesture` olaylarının ikinci kez yakınlaştırmadığını da sınar (`touch.test.mjs`).
  - iOS kabuğunun `app-tests` özelliği yalnız geliştirme içindir. `ios_smoke.rs` UIKit'in seçicilerini doğrudan çağırır; klavye ya da dokunma kanıtı değildir. `ios_observation.rs` (`DESEN_OBSERVE`) gerçek UIKit'in ilettiklerini yalnız sayı ve doğru/yanlış olarak yazar: dokunma evreleri, sahne geri çağrıları, display link ve tick, yapıştırmanın ana thread adımları, çekirdeğin kaydırma ve zoom değişimi, düzenleme menüsünün gösterilme, kapanma, kabul ve ret sayıları. Açık metin oturumu için yalnız kod noktası sayısını, seçimi ve değerin sha256 önekini yazar; değeri ve şifre alanının hiçbir bilgisini yazmaz. Gerçek giriş kabulü için genel fixture `app/tests/fixtures/native-input.desen`'dir.
  - **iOS düzenleme menüsü.** `edit_menu.rs`'nin 7 testi platformsuz modeli sınar:
    - Bir tick'in son isteği açılır; aynı tick'te sonra gelen kapatma onu iptal eder.
    - Yeni bir menüden, kapatmadan, UIKit'in tamamladığı kapanıştan ya da görünümün kapanmasından sonra eski menünün eylemi kabul edilmez; seçilen Select All yalnız canlı menünün token'ını taşır.
    - UIKit'in sunduğunu bildirdiği (`willPresent`) menü, yenisi gelmeden kapatılır; yenisi kapanış tamamlanınca açılır ve en son istenen kazanır. Eski bir kapanışın tamamlanması bekleyeni açmaz, aradaki kapatma onu iptal eder; sunulmamış menü hemen değişir. Bir tick'in istekleri uygulanırken tamamlanan kapanış adım attırmaz: aynı isteklerde sonra gelen kapatma kazanır.
    - Her komut kendi standart eylemine eşlenir.

    `ios_smoke.rs` `menu` adımı gerçek UIKit'te çalışır:
    - Uzun basmayı smoke verir. UIKit'in sunduğu menü, çekirdeğin isteğiyle aynı olmalıdır.
    - Uzun basmanın seçtiği kelime, basma bitip bir tick geçince aynı değer ve aynı odakta aynı kalır.
    - Select All bütün değeri seçer; çekirdek yeni callout ister ve UIKit onu aynı metin oturumunda daha yeni bir nesil olarak sunar.
    - Menü adımı uzun basmadan önce ilk alanı düz bir dokunuşla yeniden odaklar; düzenlenebilir oturum, first responder ve düzenleme viewport'u gelince caret'i başa koyar ve seçimin boş olduğunu doğrular.
    - Alan noktaları ölçüldükleri viewport'a bağlıdır (üçüncü bir viewport için ALT seti de): biri bir alan düzenlenmeden önce, biri düzenlenirken (klavye açık) ölçülür. `focus` dahil her alan dokunuşu yerleşmiş viewport'a uyan ölçümü kullanır; uyan yoksa bekler ve ne beklediğini söyler. Bir dokunuş indiği noktada kalkar.
    - Eski menünün eylemi reddedilir: aynı metin oturumunda yeni menüden sonra, UIKit kapatınca ve odak taşınınca.
    - Şifre alanında Cut ve Copy yoktur.

    UIKit'in kendi seçme yolu ayrı bir gerçek UI kabulüyle sınandı: gerçek uzun basma, görünen menü, gerçek Select All dokunuşu, çekirdekte bütün değerin seçilmesi. Pano kullanılmaz.
  - **Kapanış.** Görünüm kapanınca sahip olduğu her şey o anda biter:
    - `Driver`'ın 5 testi: ilk kapanış kalıcıdır. Oturum, ödünçteyken de tam bir kez biter. Kapanış sırasında hesaplanan sonuç ve kalan istekler uygulanmaz.
    - `desen-shell-apple` testleri: kapalı HTTP istemcisi kuyruğunu boşaltır, yeni istek ve indirme başlatmaz. Kapanan metin odağı geri gelmez. Görünümün sonu basılı tuşu da düşürür.
    - `close-resources` adımı genel fixture `app/tests/fixtures/close-resources.desen` ile ve 8000'deki geliştirme sunucusu `--test-holds` ile açıkken çalışır. Koşuyu başlatan betik koşu başına bir nonce üretir; koşu nasıl biterse bitsin uygulamayı durdurur ve nonce'u temizletir. HTTP probe'u şöyle sınanır:
      - Sunucu probe'un kendi isteğini ve sürüm sorgusunu tutar. Bu ikisi tutulurken ve probe'un istemcileri onları gerçekten beklerken probe kapanır.
      - Kapanıştan sonra iki istemci de kapanır; yeni istek ve indirme reddedilir.
      - Sonra sunucu istekleri bırakır. İşleyicileri bırakmayla biter (süre sınırıyla biten FAIL'dir) ve Foundation iki oturumun delegate'ini bırakır. Hiçbir şey teslim edilmez. Metin probe'u odak ve menü aldıktan sonra kapanır; oturum ve ticket biter, kapalı görünüme gelen geç metin çağrıları hiçbir şeyi değiştirmez, eski menü eylemi hiçbir yere ulaşmaz.
  - **Menülü görünümün kapanışı (`menu-teardown`).** Altı probe vardır: menüsüz, menü önce kapatılmış, menü açıkken kapanmış; her biri smoke görünümünün içinde ve kendi penceresinde. Her probe kapandıktan sonra, test onu hâlâ tutarken şunlar doğrulanır:
    - menü modeli bitmiştir, link görünümü bırakmıştır, durumda köprü kalmamıştır;
    - interaction çıkarılmıştır, odak bırakılmıştır;
    - menülü probe'da UIKit'in verdiği eski eylem ne probe'a ne smoke görünümüne ulaşır.

    Sonra test görünümü bırakır. Menüsüz görünüm beklemede serbest kalmalıdır. Menü göstermiş görünümü UIKit bir süre daha tutabilir; 09 §5.10 madde 4 bu ömür için bir şey istemez, bu yüzden bu yalnız yazılır. Görünüm sonradan serbest kalırsa link ve eski eylem, görünüme dokunmadan yeniden sınanır.
  - `menu-reference` adımı yalnız karşılaştırmadır. Kendi çekirdeği, oturumu, metin girişi ve DesenView'ı olmayan düz bir UIView, aynı sırada açılıp kapanır. Desen'in blok yardımcısını kullanır. Yalnız yazar, yargılamaz.
  - Kablolama negatifleri:
    - Menü istek kolları genel kola konunca `menu` adımı, UIKit menü göstermeden süre sınırında durur.
    - HTTP, sürüm sorgusu ve metin kapanışı çağrıları ayrı ayrı çıkarılınca `close-resources` adımı her biri kendi adlı kontrolünde düştü (19 Ekim).
    - Metin kapısı çıkarılan vakanın ilk koşusu kendi kontrolüne varmadan, HTTP probe'unun "istek uçuşta" ön koşulunda durdu. Bu kanıt sayılmadı. Tutulan isteklerle ön koşul belirlenik hâle geldi; vaka ondan sonra kendi kontrolünde düştü.

    Koşuyu `ios-smoke-accept.sh` değerlendirir. Koşu yalnız şu durumda geçer: başlatıcı 0 ile çıkmıştır, her adım sırayla `ok` yazmıştır ve son satır `smoke: ok`'tur. Simctl'in çıkış kodu uygulamanın sonucundan ayrı tutulur. Kaynak ağacı ve kurulu çalıştırılabilir sabitlenir. Kanıtlar `target/codex-ios-shell-supervision-20261018/` altındadır.
  - `touch.test.mjs`, Safari'nin eksi işaretli parmak kimliklerinin motora giderken birbirine karışmadığını ve aynı temas boyunca korunduğunu da sınar. Tarayıcıdaki yakalama ve aktif temas listesi özgün kimlikleri tutar.
  - Yakalama kaybı, pencere odağı kaybı ve askıya alma aktif sürüklemeyi bir kez iptal eder. Normal bırakmadan sonraki otomatik yakalama kaybı, tamamlanan dokunmanın klavye iznini silmez (`touch.test.mjs`).
  - `text-input.test.mjs`, tarayıcı olaylarını taklit eden iki bütünlüklü testtir: dokunmadan sonra gelen uyumluluk fare basışı açık metin alanından odağı çalmaz ve motora ikinci bir girdi göndermez. Motorun oturumu kapatma isteğinin odağı yine bıraktırdığını, canvas dışındaki normal HTML kontrollerinin ve metin girişlerinin doğal odağını koruduğunu, masaüstü fare girdisinin de motora iletildiğini sınar. İkinci test, klavye isteğinin yalnız motorun doğruladığı son dokunuşa ait olduğunu ve bir kez kullanıldığını sınar; sonuç beklenirken, iptal, yeni temas, başka oturum veya kapanma sonrasında eski isteği kullanmaz. Gerçek iOS klavyesinin açıldığını kanıtlamaz.
  - `worker-canvas.test.mjs`, ayrı bir gerçek Worker'da piksel aktarımını kontrollü olarak bekletir. Motorun kesin metin oturumu ve dokunuş sonucu beklerken sayfaya ulaşır; sonraki komut ve kare aktarımı geçemez. Piksellerin aynı kaldığını ve aktarım hatası yanıt gönderildikten sonra olsa da motor bağlantısının kapandığını sınar. Bu bekleyişin bir süre eşiği yoktur; olayların sırası sınanır.
  - macOS'ta `tests/appkit.rs` pencere açmadan, ana thread'de çalışır. Görünümün girdileri motora ilettiğini, motor meşgulken gelen girdinin kuyruğa alınıp sırayla ulaştığını ve görünüm bırakılınca motorun serbest kaldığını sınar; panoyu, düzenleme menüsünü ve imleçleri de sınar. `#[test]` işareti taşımadığı için sayılmaz ama kapıda çalışır.
  - Bir macOS HTTP testi (`native_http_reads_the_existing_local_server_off_thread`) yalnız elle, 8000 portundaki sunucu açıkken ve `DESEN_HTTP_TEST_URL` verilince çalışır.
  - Web kabuğunun 6 testi (`tests/pipeline.rs` 2, `tests/engine.rs` 4) App panellerinin elle kopyalanmış sabit bir sahnesini çizer; App paketini okumaz.
- **CLI** (`desen-cli`, 78 test). `check`, `fmt`, `run`, `serve`, `pull`, `register` komutlarının çıktısını ve çıkış kodlarını, paketleme ve dağıtımı sınar. `serve` yerel sunucusunun klasör dışına, gizli dosyalara ve klasör listesine izin vermediğini de sınar. İki test App paketini kullanır: App'in `desen check`ten temiz geçtiği ve App ile run sitesi için üretilen bağlama dosyalarının sözleşmelerine uyduğu. Tasks denemesinin cevap anahtarında yalnız bu derlemede olmayan yapıların hata verdiği de sınanır.
- **Sürüm denetimi.** Açılıştaki sürüm denetiminin ortak kararlarını (`desen-shell` `update`: sorgu, cevap, arşiv denetimi, aday sırası, kimlik kapısı, eski düzen), native yürütmesini (`desen-shell-native` `load`, `update`, `app_package`) ve web yürütmesini (`release.test.mjs`, `fallback.test.mjs`: app başına önbellek, Web Locks ile keep/prune, aynı adreste başka app, geciken cevap) sınar. Gerçek registry'ye karşı eski build'in uyumlu yayını ve platform hedefleri `services/registry` testlerindedir.
- **Paketleme** (`tools/distribution/bundle`, 18 test). `.app` ve `.desen` çıktılarının kendi özel hazırlık klasöründe kurulup doğrulandıktan sonra geri alınabilir biçimde yerleştirildiğini; paket denetimini, Mach-O platform/mimari bütünlüğünü, her dilimin çıktının bildirdiğinden yeni bir sistem istemediğini, profil süresini, cihaz/simülatör sınırını ve yetkilerin bu bundle'a daraltılmasını sınar.
- **Depo ve servisler** (`desen-store` 23, `services/app` 25, `services/registry` 25 test). Proje kaydını, geçmişi, yarıda kalan bir yazmadan sonra kurtarmayı, dışa aktarmayı, hesapları ve oturumları, yayını ve dağıtımı sınar. Yayınlanan bir sürümün değişmediğini ve bir değişikliğin küçük mü büyük mü sürüm sayılacağını da sınar. Proje yayın hedeflerinin kaydını, yayının yalnız seçili platformlara ulaşmasını, makbuzun commit'ten önce bütçeye girmesini ve arşivin kimlik+sürümle indirilmesini de sınar.
- **Betikler.**
  - `tools/distribution` (Python): sürüm paketinin her seferinde aynı üretildiğini; kurulumun yanlış sağlama toplamı, bozuk arşiv ya da güvensiz sunucu karşısında durduğunu sınar.
  - `tools/deployment` (Python): Markdown içeriğinin cevaplara bozulmadan konduğunu; geliştirme vekil sunucusunun adresi ve çerezleri koruduğunu, bilinmeyen adresi ve çok büyük ya da yavaş isteği reddettiğini sınar. Vekilin geliştirme denetimleri için tuttuğu istekler (`--test-holds`, varsayılan kapalı) de sınanır:
    - Rastgele bir nonce ve en çok iki yuva ile kurulurlar; durum yalnız sayaçlardan oluşur.
    - İstek bırakılınca 204, süre sınırında 504 alır. Süre dolduktan sonra gelen bırakma sonucu değiştirmez.
    - Bilinmeyen ya da silinmiş nonce 404 alır.
    - Kabul sınırlıdır, denetim isteklerine her zaman yer kalır.
    - Sunucu durunca hepsi bırakılır.
  - `npm/desen` (JavaScript): npm paketinin doğru ve doğrulanmış `desen` programını seçtiğini, `check`, `fmt`, `pull`, `register`, `run` komutlarını ona ilettiğini sınar.
  - `trials/tasks/api/test_server.py` (16 Python testi): Tasks denemesinin yerel API'sini sınar. Ağ soketi açtığı için kapı çalıştırmaz; elle `python3 -B -m unittest discover -s trials/tasks/api` ile çalışır.

## Desen App'in testleri (`app/tests/`)

Bunlar App'in bir uygulama olarak doğru çalıştığını sınar; App için hız hedefi koymazlar. Bazılarında takılan bir koşuyu durduran bir süre sınırı vardır ve geçen süre ekrana basılır; bu süreler değerlendirilmez.

- **`app_web.rs`, `app_web/` ve `support/` içindeki iki dosya (`marks.rs`, `instance_layers.rs`) (143 test).** `app_web/publish.rs` Publish hedeflerini, yayına sabit çıktıları, arşiv indirmeyi ve aynı editörde New/Open sonrası geç gelen cevapları sınar. Ekransız bir editör oturumu açar ve şunları dener:
  - yeni proje, page'ler, Layers, seçim, Properties'ten yazma, ad değiştirme;
  - silme, geri alma, hesap ve bulut projeleri, yayın;
  - tuvalde sürükleme, boyutlandırma, döndürme, kısayollar ve tuval geçmişi; varyantlar;
  - kaydetme, otomatik kaydetme, sürüm geçmişi ve geri yükleme; klasör içe aktarma; şablon işaretleri ve örnek katmanları;
  - demo sayfası; yerleşimin denenen birkaç pencere boyutunda (ör. 787×837, 1280×800, 2400×1300) ve yakınlaştırma, kaydırma, seçim ve sayfa açma sırasında her karede oturması.
- **`app_authoring.rs` (12 test).** Bir tasarım değişikliğini App'in görünen kontrolleriyle uygulayıp Save'e basan araçtır; App'in kendi tasarımı bu yolla kaydedilir.
  - 7 test `#[ignore]` ile kapalıdır ve yalnız elle çalışır; çoğu `DESEN_AUTHORING_*` ayarlarını ister. Bunlar değişikliği yerel ya da hesap projesine uygular, kayıtlı projeyi hesaba aktarır, yayımlar ve iki arayüz denemesi yapar.
  - Bu koşucularda 45 dakikalık bir üst sınır vardır; her eylemden önce bakılır, takılan tek bir eylemi durdurmaz. İlerleme ve geçen süre basılır, değerlendirilmez.
  - Kapıda çalışan 4 test, yamanın değer yazma, ekleme ve silme adımlarını doğru ürettiğini sınar; ikisi yamayı çalışan App'te görünen Delete kontrolleriyle de oynatır.
- **`app_script.rs` (11 test).** Bir paketi App'in görünen kontrolleriyle kuran betiğin doğruluğunu sınar:
  - App'in kendi paketi (büyük bir örnek olarak) `desen check`'ten hatasız geçer, standart biçimdedir ve kısaltılabilen satır grupları zaten en kısa hâlindedir;
  - kapsam koruması, hiçbir eylemin kuramadığı bir yapıyı adıyla söyler;
  - başka paketler ile `contract.dsn` ve tip dosyaları betikle, editör komutları düzeyinde, beklenen dosyalarla aynı kurulur; bildirim kontrolleri bir kez de çalışan App'te gerçek fare ve klavye olaylarıyla denenir;
  - örnek seçenekler bildirim kontrollerinin dışında kalır;
  - yanlış bir değer reddedilir ve hiçbir şeyi değiştirmez (küçük bir pakette);
  - betiğin satırları çalışan editörün satırlarıdır;
  - bulut izi, sonradan oluşturulan projelerin kimliklerini de sabit adlarla yazar; iki ayrı oturum aynı izi verir;
  - sayfa ve görsel inceleme özgün App'i seçer ve çerçeveler.

  Eski adı `app_rebuild.rs` idi. App'i baştan kuran 8 test çıkarıldı (aşağıda).
- **Yardımcı klasörler.** `playground_rebuild/` adı eskidir; App'i baştan kurma hattı kaldırıldı. Klasör artık `app_script.rs` ile `app_authoring.rs`'in kullandığı sürücüyü ve köprüleri taşır. Sürücü 3 test getirir ve bunlar iki koşuda da çalışır: görünen bir Properties alanını okumak ek giriş ve kare istemez; alanları panel sırasıyla okumak kaynak sırasından daha az giriş ve kare ister; hesap bağlantısı kendi adres alanı dışına çıkan yolları reddeder. `playground_scenario/` App senaryosunu, `support/` ortak yardımcıları taşır.
- **`app_digest.rs` (3 test).** İkisi `#[ignore]` ile kapalıdır, onları `scripts/trial-guard.sh` çalıştırır: biri App senaryosunun bütün çıktılarının özetini, öbürü `data.schema` girdilerini ve App'in Properties satırlarını yazar. Normal test, aynı derlemenin iki kez aynı özeti verdiğini sınar.
- **`scripts/trial-guard.sh` (deneme koruyucusu).** Yalnız arka uç denemelerinin dalları için, birleştirmeden önce main'in checkout'undan elle çalıştırılır. Dalı ortak tabanıyla karşılaştırır ve şu durumlarda düşer: App paketi, `docs/samples/` ya da korunan App test dosyaları değişmiş; `trials/` altında bir paket `desen/playground` kimliğini almış; tabanda çalışan bir App testi artık çalışmıyor; App senaryosunun özeti, şema girdileri ya da Properties satırları değişmiş. Web kabuğunun depolama testini de çalıştırır.
- **`app_pixels.rs` (2 test).** App'in ilk karesinin macOS yolundan çıkan piksellerinin web kabuğununkilerle bayt bayt aynı olduğunu yoğunluk 1 ve 2'de sınar.
- **`app_macos.rs` (3 test).** App'i macOS kabuğunun oturumunda pencere açmadan çalıştırır: yüklenip ilk kareyi çizer ve son yüklenen paketi diske yazar; Layers'tan seçim Properties'i açar, hiçbir şey saklanmaz; yeniden açılışta son yüklenen paket çalışır; girişler kimlikleriyle geri döner.
- **Native smoke** (`app/tests/native/smoke.rs`, `crates/desen-shell-macos/tests/smoke.rs`). App paketini (`app/project`) değil, ayrı ve küçük bir kabuk tasarımını açar: `app/tests/fixtures/smoke.desen`, araç çubuğu, tuval, Pages, Layers ve Properties panelleri olan küçük bir editör. Gerçek bir macOS penceresinde iki kez çalışır: biri pencereyi kapatarak, biri uygulamadan çıkarak biter. Sırayla şunları dener:
  - ilk karenin pencere görünmeden önce hazırlanması ve uygulama etkinleşmeden (kullanıcının odağını almadan) gösterilmesi, açılışta pencere ortamının ve kullanıcı ayarlarının gelmesi, katmanın kareyi aynen ve düz göstermesi;
  - ekran yenilemesinin ve zamanlayıcının tick planına uyması, görünmeyen pencerede uygulamanın beklemeye geçip yeniden uyanması;
  - fareyle tıklama ve bir thing'i bırakma; bir alana metin yazma, birleştirilen metni (IME) onaylama, kopyalama ve yapıştırma;
  - imlecin fareyi izlemesi, sağ tıkla düzenleme menüsünün açılması ve odak gidince kapanması;
  - ortamın ayarlara ve görünüme uyması, farenin yakalanması, ⌘ dahil tuşların basılıp bırakılması, sistem yoluyla kaydırmanın tuvali kaydırması;
  - yeniden sunulan bir karenin katmanda aynen kalması, yeniden boyutlandırmanın yeni boyutu hemen göstermesi;
  - pencerenin kapanması (görüntü bağlantısı, zamanlayıcı ve motor bırakılır, görünümün durumu serbest kalır) ya da uygulamadan çıkış (bekleyen kayıtlı değerler diske yazılmıştır). Koşucu her koşudan sonra son yüklenen paketin diskte pakete eşit olduğunu, çıkış koşusundan sonra kayıtlı değer dosyalarının adres adlı ve boş olmadığını da denetler.

  App için hız hedefi yoktur; test, ayrı kabuk fixture'ında işlevleri ve kapanışı sınar. Her adımın 15 saniyelik, her koşunun 120 saniyelik bir sınırı vardır; bunlar takılan bir koşuyu durdurur, hız ölçüsü değildir. Her adımın süresi, yeniden boyutlandırmadaki tick süresi ve iki koşunun toplam süresi yalnız hata tanısı için basılır; hiçbiri değerlendirilmez.

  Yalnız elle çalışır: `DESEN_WINDOW=1 cargo test -p desen-shell-macos --features app-tests --test smoke`. `DESEN_WINDOW=1` olmadan pencere açmaz, "skipped" yazıp başarılı biter. `#[test]` değil, kendi `main`'i olan tek bir koşudur; test sayılarına girmez.
- **`app/tests/core/` (19 test: `eval.rs` 9, `runtime.rs` 10).** Motorun kendi koşusuna (`cargo test -p desen-core`) eklenir; `desen-app-tests` ile çalışmaz ve yukarıdaki `eval`/`runtime` sayılarına dahil değildir. App paketini ekransız açıp App'in kendi ifadelerini, açılışını, Layers'ı, seçimi ve yeni projeyi sınar. `account.rs` test değildir; hesap cevaplarını taklit eden bir yardımcıdır.
- **Motorun dosyalarındaki App testleri.** Motorun kendi dosyalarında App paketini ya da App düzeninin bir kopyasını kullanan testler de vardır ve oradaki sayılara dahildir: `layout/tests/playground.rs` (4 test), `runtime/tests/canvas.rs` içindeki bazı testler (App'in sayfaları ve örnekleri), App paketini yükleyen 3 motor testi ve web kabuğunun App panelleri kopyasını çizen 6 testi (yukarıda).

## Mimari ölçümler (`crates/desen-core/src/engine/tests/metrics.rs`)

Desen'in hızını ve belleğini tek bir uygulamaya bağlı olmadan ölçer:

```bash
cargo test --release -p desen-core --lib architecture_metrics -- --ignored --nocapture
```

- **Tasarımlar.**
  - Anahtarlı bir kart listesi;
  - aynı liste, kart başına yedi Thing ile;
  - az Thing'li ama büyük bir listenin türetilmiş değerleri.

  Her biri iki ölçekte ölçülür (1.000 ve 10.000 öğe; türetilmiş için 10.000 ve 100.000).
- **Her adım:** yükleme (paketi okuma, denetim ve derleme), açılış (mount, kareler duruluncaya kadar), bir düğmeye on tıklama, sessiz bir kare. Her tıklamanın görevi bir hedef değeri (listede ortadaki kartın başlığı, türetilmişte ilk sayı) ve bir sayacı (`$gen`) yazar; listede ortadaki kart görünür alanın dışındadır. Tıklamanın süresi, kareler duruluncaya kadar ölçülür.
- **Raporlananlar:**
  - **Süreler** (ms). Ortanca, %90 ve en kötü değer. Yükleme, açılış ve sessiz kare için her tekrardan bir süre gelir, toplam üç; bu yüzden bu adımlarda %90 ile en kötü değer hep aynıdır. Değişiklik için 30 süre vardır: üç tekrarın her birinde on tıklama. Ortanca ve %90, sıralanmış süreler arasında (N−1)·q'nun yuvarlandığı sıradaki değerdir; çift sayıda sürede ortanca, ortadaki iki değerin üstteki olanıdır. Süre kare çıktılarını toplamayı içerir; doğrulama ve özet hesabı süreye girmez.
  - **Makineden bağımsız sayılar.** Mount edilen Thing, karedeki parça ve hasar sayısı; değişiklik için yalnız ilk tıklamadan.
  - **Bellek** (KiB). Thread'in ayırıcı sayımının, koşunun başındaki sayıma göre net farkı. Yüklemeden, açılıştan ve on tıklamadan sonra alınır, sessiz kareden sonra alınmaz; o sırada testin kendi tamponları bırakılmıştır. Motor kapandıktan sonra kalan da raporlanır.
    - Basılan bellek üç tekrarın ilkinden gelir; tekrarlar arasında karşılaştırılmaz.
    - Bu sayı koşu sırasında dolan önbellekleri (derlenmiş belgeler, şekillenmiş metin) de içerir. Şema tabloları thread başına bir kez dolar ve silinmez; ilk vakanın ilk tekrarı onları da sayar. Bu yüzden motor kapandıktan sonra kalan bayt tek başına sızıntı demek değildir.
    - İstenen baytları sayar; ayırıcının kendi ek maliyetini saymaz.
    - Koşudan önce tutulan önbellekleri, işlemin bellek ayak izini (RSS) ve motorun bayt odasını ölçmez.
  - **Davranış özeti.** Yükleme cevabının ve her kare çıktısının tam metninden alınan kısa bir özet (SHA-256'nın ilk 16 hanesi). Diğer cevaplar ve motorun iç durumu özete girmez. Test onu aynı derlemenin üç tekrarında karşılaştırır; iki derlemeyi, basılan özetlere bakan kişi karşılaştırır. Davranışı ve çıktısının yazılış biçimi aynı olan iki derleme aynı özeti verir; yazılış biçimi değişirse davranış aynı kalsa da özet değişir.
- **Eşik yok.** Süreler yalnız raporlanır, geçer/kalır hükmü verilmez.
- **Sürelerin sınırları.**
  - Altı vaka ve her birinin üç tekrarı aynı süreçte ve thread'de koşar. Yeni bir motor kurmak süreç önbelleklerini boşaltmaz; önbellekler tekrarlar ve vakalar arasında paylaşılabilir. Ayrı, soğuk bir süreçte ölçüm yapılmıyor.
  - Testlerde sayan ayırıcı küresel ayırıcı olduğu için süreler onun ek maliyetini de içerir.
  - Bu yüzden süreler iki derlemeyi aynı makinede karşılaştırmak içindir; ürünün mutlak hızı değildir.
- **Kendi kontrolleri.**
  - Yükleme başarılı olur ve hiç tanı olmaz.
  - Açılış çizer.
  - Her tıklama beklenen değeri yazar (listede ortadaki kartın başlığı, türetilmişte ilk sayı) ve sayaç her tıklamada bir artar.
  - Kareler en çok 16 güncelleme turunda (tick) durulur; sessiz kare hiçbir şey çizmez ve tanı vermez.
  - Thing ve parça sayıları ile davranış özeti üç tekrarda aynıdır (hasar özetin içindedir); bellek karşılaştırılmaz.
- **Diğer ölçümler.** Hepsi elle çalışır (Rust olanlar `--ignored` ile), süre basar ve süre sınırı yoktur. Farklı katmanları ölçerler; bellek ya da davranış özeti vermezler. Hiçbiri App paketini yüklemez:
  - `crates/desen-core/src/runtime/tests/lists.rs` (`measure_keyed_list`): yalnız çalışma anı, yerleşim yok; 1.000, 3.000 ve 10.000 kartlık anahtarlı listede açılış, düzenleme, ekleme ve değiştirme süreleri;
  - `crates/desen-core/src/layout/tests/perf.rs` (`layout_5000_nodes`): yalnız yerleşim; 5.000 kutuluk bir ağacın ilk ve 200 tekrarın ortalama yerleşim süresi;
  - `crates/desen-core/src/editor/tests.rs` (`measure_the_option_sets`): belge düzenleme modelinde, küçük bir belgede sabit tohumlu 2.000 adımlık rastgele bir yürüyüş; seçenek kümelerinin boyutunu ve soru başına süreyi basar;
  - `crates/desen-shell-web/tests/lists.rs` (`list_times`): motor ve CPU çizici birlikte; 1.000 ve 10.000 kartlık listede açılış, kaydırma, son kartı düzenleme, ekleme ve değiştirme süreleri;
  - `tools/performance/web-scroll.mjs`: WebAssembly'de, tarayıcı olmadan kaydırma süresi.

  `tools/web-presentation.mjs` ve `tools/performance/web-transport.js` tarayıcıda elle kullanılan tanı araçlarıdır; test değildir.

## 16–17 Ekim'de kaldırılanlar

Kurucu kararıyla App'in hızı artık takip edilmiyor ve App'in kendini kendi arayüzüyle baştan kurduğu test hattı kaldırıldı.

- **App hız testleri.**
  - `app_web.rs` içinden üç ölçüm testi: `playground_times` (açılış, seçim, sayfa açma, ekleme ve kayıt sürelerini basardı; tek sınırı editöre dönüş içindi), `playground_switch_times` (seçim) ve `playground_commit_times` (kayıt). Ayrıca `playground_times`'ın çağırdığı yardımcı `measure_sustained_input_frames` (hareket, kaydırma ve yakınlaştırma kareleri).
  - `app/tests/tools/motion.mjs`.
  - `crates/desen-shell-web/tests/engine.rs` içinden `playground_frame_times` (17 Ekim): App'in panellerinin elle kurulmuş bir taklidinde (şemanın her yaprağı için bir Properties satırı) ilk kare, girdi ve panel kaydırma sürelerini basardı. App paketini yüklemese de iş yükü App'e özeldi. Yalnız onun kullandığı `Instant` içe aktarması ile sahne yardımcısındaki okuma sayacı, ilk alan ve `len` de kaldırıldı. Aynı dosyadaki dört doğruluk testi duruyor.
  - Native smoke'taki sunum süresi ölçümü ve onun için süre döndüren `present_again`. Sunum artık yalnız sonucunu döndürüyor; karenin doğru kalması kontrolü duruyor.
  - `app_script.rs` içinde betik üretimini ve yeniden oynatmayı ölçen süreler.
- **Kendini baştan kurma hattı.**
  - Kaldırılan 8 test:
    - `the_playground_rebuilds_itself_through_its_own_ui`
    - `the_rebuilt_playground_browses_like_the_original`
    - `the_rebuilt_playground_rebuilds_itself`
    - `the_script_rebuilds_the_playground_through_run_command`
    - `every_node_of_the_answer_key_has_a_step`
    - `the_rebuild_adds_after_its_first_nested_branch`
    - `the_human_short_run_is_cut_from_the_script`
    - `the_human_short_run_plays_through_the_ui`
  - Yalnız bunların kullandığı kodlar: `playground_rebuild/short_run.rs`, `compare::c1`, sürücüdeki `launch_traced`, `trace` ve `check_layers_so_far`. Sürücünün her kareyi kaydeden iz kodu (`Trace`) ise duruyor; artık hiçbir test onu açmıyor.
  - `scripts/check.sh` içindeki üç ürün derlemesi yeniden kurma koşusu.
  - `app/docs/human-run.md` içindeki kısa koşu.
  - Yanlış değerlerin reddi artık tam App'i baştan kurmadan, küçük bir pakette sınanıyor.
- **Kapı ve belge bağlantıları.**
  - `scripts/trial-guard.sh` içindeki seçim süresi kontrolü (5. adım).
  - Hız bütçeleri ve yeniden kurma komutları:
    - `AGENTS.md`;
    - `app/docs/version-1.md` ve `version-2.md`;
    - `docs/engineering.md` ve `docs/engine-scope.md`;
    - `docs/decisions/thing-resizing.md` ve `thing-movement.md`;
    - `docs/deployment-beta11.md` (App ortancaları, açılış süreleri ve 16/50/100 ms bütçe cümlesi);
    - `app/docs/human-run.md` ("hız bütçeleri başarısız" cümlesi).
  - `docs/performance.md` yeni mimari ölçüm tanımına çevrildi.

Önceki App ölçümleri artık hedef ya da kapı değil. 16 Ekim'de `docs/build-log.md`'nin eski kayıtlarındaki App sürelerinin ve bütçe başlıklarının çoğu da çıkarıldı; kayıtların geri kalanı duruyor. Eski sayılar tarih olarak şuralarda kalıyor:
- git geçmişindeki eski `docs/build-log.md` ve `docs/performance.md`;
- `docs/founder-questions.md` ve `docs/lessons.md` içindeki eski notlar;
- `target/claude-perf/` (yalnız bu makinede; git'te yok).

## Evrensellik denetimi (16 Ekim)

`f4bc9ea2`'ye kadar 11–16 Ekim'deki 55 commit ve o sırada birleşmemiş 7 commit kaynak düzeyinde denetlendi. Ürün kodunda şunlara bağlı bir istisna bulunmadı:
- bir uygulamanın adı, rolü, yolu ya da kimliği;
- ona göre ayarlanmış bir sabit;
- gevşetilmiş bir bütçe ya da lifecycle kuralı.

Bu dalın sonradan gelen handle düzeltmesi (`e0375f32`) de geneldir: bir çizim yalnız, handle'ını hiçbir state tutmadığında bırakılır; uygulama adı, yolu ya da ona göre bir sabit yoktur.

Tutulan çizimlerin ortak oda sınırı motorun tuttuğu baytlardan hesaplanır; App ayarı değildir. Derlenmiş belge ve denetim önbelleklerinin giriş sayıları sabit ve geneldir.

Bu, mekanizmaların evrensel olduğunu gösterir. Her tasarımda aynı hız ya da bellek kazancının garantisi değildir; o, yukarıdaki mimari ölçümlerle görülür.

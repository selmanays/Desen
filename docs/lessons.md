# Lessons

Yaptığım hatalardan çıkan dersler: neyi neden yanlış anladığım ve doğrusunu söyleyen kaynak. En yeni ders en üsttedir.

## 2026-10-16 — Test fixture'ı da geçerli bir Desen olmalı

**Hata.** Çizim anahtarı testinin fixture'larında iki dil kuralını çiğnedim:
- `existence.mounted` içinde `self` okudum. Spec 05 bunu yasaklar (D3004). Çok-ajanlı karşı-inceleme yakaladı.
- Kökleri ekran yapmadım. Manifestin `entry: home` girdisi bu yüzden D6106 verdi. Belge hep Error taşıdığı için takip reddedildi ve aday kendi testinde düştü. Sonuç sıfırdan açılışla eşit olduğu için oracle hatayı göstermedi. Codex buldu.

**Kural.** Yeni bir testin her fixture'ı gerçek checker'la sınanır; test de fixture'ın diagnostic vermediğini doğrular. Bir fixture yazılmadan önce kullandığı her satırın normatif kuralı okunur.

## 2026-10-16 — Anlık CPU değeri süren yük değildir

**Hata.** Bir sürecin `ps` ile alınan %CPU örneğini (%262) süren bir yük gibi raporladım. Codex toplam CPU süresine baktı: o süreç bir çekirdeğin ortalama ~%29'unu kullanıyordu.

**Kural.** Süren yük, toplam CPU süresinin geçen süreye oranıyla raporlanır. Anlık örnek yalnız anlık bir değer olarak yazılır.

## 2026-10-15 — Bir okumanın karşılaştırması, okunanı aynı kuralla bulmalı

**Hata.** Başka bir dosyanın kökünden okunanı yalnız dosya ve kök adıyla kaydettim. Yeniden kullanımda kökü ilk eşleşmeyle buldum; oysa model aynı adın son ekran kökünü kullanıyordu. Bir sayfada aynı adlı iki kök olunca, yeniden kullanılan denetim bütün denetimden farklı olabilirdi. Önceki tabanda bu durum dosya okumasıyla yakalanıyordu; hatayı benim değişikliğim getirdi. Çok-ajanlı karşı-inceleme buldu.

**Kural.** Bir okuma, yürüyüşün okuduğu şeyi tam olarak tanımlamalı. Tanımlayamıyorsa, örneğin iki kök aynı adı taşıyorsa, okuma eşleşmez ve yürüyüş yeniden yapılır. Yeni bir yeniden kullanma kuralı commit'ten önce karşı-incelemeden geçer.

## 2026-10-15 — Arka planda başlayan süreç Ctrl-C almaz

**Hata.** Mutasyon koşusunu `nohup … &` ile başlattım ve SIGINT ile durdurmak istedim. Arka plandaki süreç SIGINT'i yok saydı ve bir sonraki mutasyona geçti. SIGTERM ile kapattığımda ağaçta mutasyonlu bir dosya ve yetim bir cargo süreci kaldı. Dosyayı bilinen anchor'la geri aldım ve ağacın kaydedilen diff'le aynı olduğunu doğruladım.

**Kural.** Uzun koşan betiklerin, adımlar arasında denetlenen bir durma dosyası olur. Bir koşu yalnız o dosyayla durdurulur. Durduktan sonra ağaç kaydedilen diff'le karşılaştırılır.

## 2026-10-15 — Hayatta kalan mutasyon eşdeğerlik kanıtı değildir

**Hata.** Denetimde yürüyüşlerin yeniden kullanımında iki mutasyon hayatta kaldı. İkisini kod okumasına dayanarak "eşdeğer" diye raporladım:
- R8, dosya okumalarını kaydetmiyordu. Gerekçem, ad okumalarının da dosyayı denetlemesiydi; bu bütün okuma yolları için bir ispat değildi.
- R11, ortak `replay` yolunu değiştiriyordu. Hem yeniden kullanılan denetim hem verify'ın sıfırdan referansı o yoldan geçtiği için, ikisinin eşitliği değişikliği yakalayamazdı.

Bunu Codex gösterdi.

**Kural.**
- Hayatta kalan bir mutasyon ya yapıyla öldürülebilir hâle getirilir ya da kanıt sınırıyla açık bırakılır.
  - Yapıyla: her mekanizmanın tek başına gerekli olduğu bir yapı kurulur. Örneğin ad okuması yalnız çözümlemeyi, dosya okuması içeriği denetler.
  - Oracle'la: değiştirilen koddan bağımsız bir referans eklenir. Örneğin olgular, `replay` dışında doğrudan yazılarak karşılaştırılır.
- Bir oracle, sınadığı kodla aynı yolu paylaşıyorsa o yoldaki hatayı göremez.

## 2026-10-15 — Kendi işlerimiz ölçüm kapısını bekletmesin

**Hata.** Yük kapılı bir ölçüm üç saati aşkın bekledi.
- Beklemenin başında kendi tasarım iş akışımızın ajanları çalışıyordu.
- Makinede macOS depolama servisleri ve tarayıcı da yüksekti.
- Bekleme süresince dakika dakika kayıt yoktu; nedeni sonradan tam ayrıştırılamadı.

**Kural.**
- Kapı, beklerken her 5 dakikada yükü ve en meşgul süreçleri kaydeder.
- Bir ölçüm kapıda beklerken bu kampanyanın iş akışı ya da derlemesi başlatılmaz; derlemeler ve mutasyonlar ölçümden önce biter.
- Başka uygulamalar ve macOS servisleri kapatılmaz; uzayan bir bekleyişin nedeni kanıtıyla bildirilir.

## 2026-10-15 — Bütünün testi parçayı sınamaz

**Hata.** Üç hata yaptım:
- Tek tek ölçülmeyen parçaların "bütün tartının testlerinde sınandığını" yazdım. Oysa o testlerin payı en az 87 KB'tı ve küçük bir parçanın eksik sayılmasını örtüyordu: iki mutasyon hayatta kaldı. Üçüncüsü, kayıtta hep boş kalan bir listenin sayımıydı; onu ancak listeyi dolduran bir test yakalar.
- Boş yuva düzeltmesini yalnız test yardımcısının yolundan sınadım. Motorun kendi yolu, hiçbir şey tutulmayınca sığdırmaya varmadan dönüyordu.
- Bir commit'i Clippy koşmadan yaptım.

İlk ikisini bağımsız inceleme buldu.

**Kural.**
- Bir parça iddiası, o parçayı tek başına bırakan bir ölçümle sınanır; bütünün testi yalnız bütünü sınar.
- Bir düzeltme ürünün kendi yolundan sınanır.
- Her commit'ten önce fmt, Clippy ve testler koşar.

## 2026-10-14 — Uyarlanmış tabanı adıyla raporla

**Hata.** Yeni testlerin "temel sürümde assertion ile düştüğünü" yazdım. Oysa testler tabanda, eksik API'leri boş ya da 0 döndüren stub'larla koştu. Bir test kendi assertion'ına varmadan yardımcıda panikledi; çoğu da yalnız tabanda kayıt tutulmadığı için ön koşulda düştü. Bunu Codex gösterdi.

**Kural.** Taban kanıtı neyin üzerinde koştuğunu söyler: değişmemiş taban mı, stub'lı taban mı. Her düşüşün yeri (test gövdesi, yardımcı, stub) ve mesajı sınıflanıp saklanır. Taban kanıtı testin özellik olmadan geçmediğini gösterir. Mutasyon yalnız denenen hatanın bir testçe yakalandığını gösterir; her testin ya da assertion'ın ayrı bir hata yakaladığını göstermez.

## 2026-10-14 — Bir sınırın her parçası sayılır, her parçası sınanır

**Hata.** Bağımsız inceleme, sınırları doğruladığımı söylediğim turda dört açık daha buldu:
- **Üst sınır eksik saydı.** Programın tartısı, checker'ın kaydettiği çağrı tiplerini saymıyordu. Kaydın `mounted` kümesi de "en az" sayılıyordu.
- **Hash tablosu varsayımı.** Hash tablosunun "en çok" sayımı `capacity()`'den kovaları buluyordu. Oysa silmeler kovaları bırakır, `capacity()` düşer.
- **Spec ihlali.** Takip edilen kaydın ortam okumalarını "yalnız büyür" diye bıraktım; spec, kaydın yalnız kullandığı alanlara bağlı olduğunu söyler. İlk düzeltmem okumaları graph bağlarından çıkardı ve iki yönde açık verdi. Mount'ta okunup sonra atılan ya da yeniden hesaplanan düğümlerin alanları kayboldu; eksik bildirim, ortam değişince çizimin bayat kalması demektir. Geri alıp yalnız bir yönü korumak da çözüm değildi.
- **unsafe kuralı.** Sayan ayırıcıyı `desen-core`'a koydum ve onun `forbid(unsafe_code)` kuralını test derlemesinde gevşettim; 09 §1 ve engineering.md'ye aykırıydı.

Ayrıca dokümana kayıtlı koşusu olmayan bir sayı ve tek örnekli bir ayak izi yazdım. Bir ölçüm ikilisini de iki çalışma ağacının paylaştığı hedef dizininde derledim: Cargo öbür ağacın çekirdeğini yeniden kullandı ve "son kod" ikilisi temel kodla bağlandı. Bunu ancak iki sürümün sayıları birebir aynı çıkınca fark ettim.

**Kural.**
- Bir sınır iddiası, yapının her alanını ve kabın her doluluk geçmişini (silme dahil) kapsar; her biri ayırıcıyla sınanır.
- Bir güvenlik kuralı test kolaylığı için gevşetilmez; araç kuralın dışında, ayrı bir crate'te durur.
- Bir bağımlılık kümesi daraltılırken iki şart ayrı ayrı sınanır: hiçbir bağımlılık kaçmaz ve kullanılmayan bildirilmez. Mount'un okudukları kalıcıdır; ağacın okudukları, okuduğu düğümlerden bağımlılık kapanışıyla bulunur.
- Dokümandaki her sayının kayıtlı bir koşusu olur; gürültülü ölçüm tekrarlanır ve aralıkla yazılır.
- Her ölçüm ikilisinin derleme kaydında, ölçülen crate'lerin doğru ağaçtan derlendiği kontrol edilir.

## 2026-10-14 — Sınırı ölçerek doğrula, kanıtı saklayarak say

**Hata.** Dört hata yaptım:
- **Alt sınır fazla saydı.** Motorun odasını "alt sınır" diye yazdım. Oysa thread genelinde paylaşılan motor tiplerini de sayıyordu; ayırıcıyla ölçünce oda, bırakılınca geri gelenden fazla çıktı.
- **Oracle gevşedi.** Bu düzeltme sırasında testteki eşiği ürünün "en az" sayımı yerine "en çok" sayımla hesapladım. Bunu Codex yakaladı.
- **Formül iki kopyaydı.** Odanın formülü üründe ve testte ayrı ayrı yazılıydı; testteki kopya ürünü denetlemiyordu.
- **Mutasyon kanıtı eksikti.** Mutasyon sonucunda "hayatta kaldı" derken çıkış kodunu ve test özetini istemedim, çıktıyı da saklamadım. Bunu da Codex gösterdi.

**Kural.**
- Bir alt ya da üst sınır iddiası, ayırıcının gerçekten verdiği baytla iki yandan ölçülür.
- Bir testin eşiği, ürünün kullandığı sınır tarafıyla aynı sayımı kullanır.
- Ürün formülünün test kopyası yazılmaz; test aynı fonksiyonu çağırır.
- Bir mutasyon ancak çıkış kodu 0, her test özeti "ok" ve test sayısı temel koşuyla aynıysa "hayatta kaldı" sayılır. Her koşunun tam çıktısı saklanır.

## 2026-10-14 — Bir tutucunun bıraktığı, belleğin bıraktığı değildir

**Hata.** Kayıt tartısını simetrik tuttum: güncelleme yaptığını ekleyip yerini aldığını düşüyordu. Değer başka bir tutucuda (scope, parametre hücresi) yaşamaya devam ederken iki kez düşüldü, tartı tuttuğunun altına indi. Bunu Codex buldu. Aynı hesap "yeni program eskisinin yerini tutar" diyordu; oysa değişmeyen thing'ler eski programın literal'lerini tutmayı sürdürüyordu. Ayrıca motor odasını tam değer tartımıyla hesapladım ve App'te bunun her task'ta 17,5 ms tuttuğunu ancak ölçünce gördüm.

**Kural.** Bir üst sınırdan yalnız gerçekten serbest kalan düşülür: Rc sayısı yalnız bırakılanı gösteriyorsa. Alt sınıra tahmini ek pay konmaz; yalnız kesin tutulan baytlar sayılır. Bir doğruluk mekanizmasının maliyeti, iddia edilmeden önce App'te ölçülür.

## 2026-10-13 — Kod okumasından çıkan eşdeğerliği kanıt diye yazma

Font notunda, engine sıfır ağırlıklı varyasyonları atladığı için `opsz`/`GRAD` verisini çıkarmanın çıktıyı "bit bit değiştirmeyeceğini" kesin bir sonuç gibi yazdım. Codex bunun yalnız kod okumasından çıkan bir çıkarım olduğunu, somut dönüşüm ve eşdeğer çıktı doğrulaması bulunmadığını gösterdi. Bir dönüşümün çıktıyı değiştirmediği ancak dönüşüm gerçekten yapılıp bütün girdilerde eskiyle karşılaştırılınca söylenir. O zamana kadar "beklenir" yazılır, neyin doğrulanmadığı da belirtilir. Tahmini sayılar tahmin diye işaretlenir.

## 2026-10-13 — Yüzeyi devretmeden gerçek worker desteğini ve ölçüyü doğrula

İlk worker yüzeyi adayında desteği yalnız ana tarafta sınadım; devredilmiş yüzey geri alınamaz. Ayrıca pencereyi değiştirirken fiziksel kutuyu farklı DPR ile birleştirmek yanlış raster ölçüsü verdi. Gerçek worker desteği devirden önce sorgulanmalı; CSS ölçüsü aynı kareye ait DPR ile kullanılmalı. Node regresyonlarını gerçek tarayıcıdaki pencere değişimiyle tamamla; geçersiz fixture veya yanlış helper yüzünden düşen test temel sürüm kanıtı sayılmaz.

## 2026-10-12 — Tanı çalışmasını teslimin yerine koyma

Performans tanısını uzatıp kaynakta hazır Demo ve Run/Docs'un canlı teslimini beklettim. Kurucu süreci kapatmamı istedi. Tanı sonucunu ürün kazanımı sayma; sonuç vermeyen denemeleri bırak, kalan teslimleri doğrula ve başarısız bütçeleri açıkça raporla.

## 2026-10-11 — Derlenen kaynağı doğrula

Tanı kopyasıyla paylaşılan Cargo hedefi eski binary'yi `fresh` saydı; yeni kaynak ölçüme hazır sanıldı. Ölçümden önce gerçek kaynak yolları doğrulanınca hata bulundu ve ürün yeniden derlendi; eski binary ile ölçüm yapılmadı. Tanı kopyasına ayrı hedef ver. Kabul binary'sinin kaynak yollarını ve hash'lerini doğrula; `fresh` veya dosya tarihi tek başına kanıt değildir.

## 2026-10-11 — Ölçümün gerçek başlangıcını doğrula

Eski WASM hareket betiği hesap girişinden önceki açılışı varsayıyordu; ilk tick `R7302` verdi. Bu koşuyu ölçüm sayma veya tanıyı susturma. Her iki sürüme aynı olağan binding cevaplarını ver; açılan kaynak dosyalarını, Page'i ve seçilen Thing'in Properties adını ayrıca doğrula. Tek tıklamanın hata vermemesi seçimin kanıtı değildir; eski native sonuçlar bu eksik doğrulama nedeniyle tanısal olarak kalır.

## 2026-10-11 — Kaynak paketini lint sonucu gelmeden dondurma

Dar testler geçince son lint koşusunu beklemeden dağıtım kaynağını dondurdum; lint düzeltmesi eski paketi geçersiz kıldı. Ortak şablona taşınan App'in bazı eski test yolları da ancak bütün core testleri çalışınca bulundu. Etkin sunucu değişmedi, eski hazırlık korundu ve derleme durduruldu. Kaynağı bütün ilgili testler ve lint geçtikten sonra dondur; her yeni paket ayrı hash ve dosya adı taşımalı.

## 2026-10-11 — Geri dönüşü korunmuş sayfalarla sınama

Proje açarken listeyi `replace` ile kaldırdım; tarayıcı Geri eski belgeye çıktı ve runtime yeniden başladı. Listeyi normal `navigate` ile koruyan test, ortak bakımın yalnız öndeki ağacı dolaştığını da ortaya çıkardı: arkadaki kirli yapılar R7202 döngüsünde kalıyordu. Bakım bütün mount edilmiş sayfaları kapsamalı; Geri testi aynı belge, mount ve Undo geçmişinin korunduğunu da doğrulamalı. İşlem limiti artırılmaz, kirli iş gizlenmez.

## 2026-10-11 — Operatör kayıtlarını servis kullanıcısıyla oluştur

İlk yayın sahipliği kayıtlarını root ile oluşturdum; `0600` dosyaları App servisi okuyamadı ve gerçek hesap yayını 503 verdi. Üretim sahiplik ve rol komutlarını servisin `desen` kullanıcısıyla çalıştır. İzni genişletme: mevcut iki kaydın yalnız dosya sahibini düzeltirken içerik hash'i ve `0600` korundu; ardından gerçek hesap yayını ayrıca sınanmalı.

## 2026-10-11 — Sayfa yapısını gerçek navigation ile doğrula

İlk canlı tasarımda giriş, projeler ve editörü aynı screen içinde template/mounted değişimiyle kurdum. Bu yapı gerçek sayfa geçmişini temsil etmiyordu; kurucu bağımsız ekranların Page olmasını hatırlattı. Ayrı Page ve genel destination/route kullan; template'i paylaşılan parçalar için ayır. Back/Forward'u yalnız tek bir hareketle sınama: yenileme, iptal ve aynı tick'teki diğer navigation isteklerini de gerçek shell sınırında doğrula.

## 2026-10-11 — Karşılaştırma yardımcısının maliyetini de ölç

Cloud trace karşılaştırması her gözlenmiş kayıt zamanı için tüm metni tekrar tarıyordu; uzun UI koşusu ilerledikçe testin kendi maliyeti büyüdü. Aynı metadata öneklerini ve tam sayı tokenlarını tek taramada eşleştir; kaynak, hash, kimlik ve engine zamanlarını koru. Regresyon ve bağımsız eşdeğerlik incelemesi geçmeden bu değişikliği test güvencesi sayma.

## 2026-10-11 — Yayın sahipliği kararı kalıcı kayıtla aynı kilitte olmalı

Registry'nin örnek içi Mutex'i, ayrı süreçteki operator yayınının hesap sahipliği kabulü ile Store commit'i arasına girmesini önlemiyordu. Store'un daha sonra aldığı kilit de erken sahiplik kaydını korumuyordu. Her kimlik için ortak dosya kilidi, güncel yayını okuma, sahiplik kararı ve kalıcı kayıt boyunca tutulmalı; aynı süreci paylaşan tek Registry testi yeterli değildir.

## 2026-10-10 — Güvenli session canvas maskelemesini kanıtlamaz

`secure-entry` için shell'in password alanı ve değersiz semantics node'u çalışıyordu; canvas ham karakter gliflerini çiziyordu. I8'in her grapheme için `•` kuralı ortak paragraf şekillendirmesinde uygulanmalı. Güvenli giriş testi frame'deki glif ve outline'ları, çok byte'lı caret sınırlarını, odaktan ayrılmayı ve ilk düzenlemenin kaydırmasını birlikte doğrulamalı.

## 2026-10-10 — Dağıtımı gerçek tarayıcı başlıklarıyla doğrula

Sunucuda düz HTTP kontrolünün geçmesi, HTTPS tarayıcısının çalıştığını göstermedi. Modül isteğinin gerçek Origin'i yerel CLI adresiyle uyuşmadı; nginx'in varsayılan HTTP/1.0 isteği de hesap API'sinde reddedildi. Genel public origin tanımı ve açık upstream HTTP/1.1 gerekir. Yükleme, giriş ve kayıt gerçek tarayıcıyla doğrulanmadan dağıtımı tamamlanmış sayma. Üretilmiş docs yanıtlarının web sunucusu tarafından okunabilir izinleri de sınanmalı.

Autosave için `debounce` önerirken spec'teki tanımı çalışan engine desteği sandım; gerçek Load denetimi R7403 verdi. Checker'ın geçmesi runtime desteğini kanıtlamaz; zamanlama aynı engine'de hem bekleme hem sonraki kayıtla sınanmalı. 12 Ekim bakım testi de Screen geçişini açık `instant` yazmadığı için launch'ta R7403 verdi; bu koşu davranış veya kaynak kanıtı sayılmadı. Fixture, desteklenen geçişi iki Screen'e açıkça yazarak düzeltildi.

Yerel yayında eski registry binary'si `system.file.save` çağrısının yeni `file` içerik türünü reddetti. Kaynak testi, çalışan aracın güncel olduğunu kanıtlamaz; yayında kullanılan CLI, registry ve runtime aynı son kaynaktan derlenmeli.

Yayın sonrası yeniden kurma testi, araçların yazdığı sürüm numarasını tasarımcının yeni taslağından bekledi. Ham kaynağın canonical denetimi korunmalı; yeniden kurma yalnız yayın sürümünü yeni taslağın `0.0.0` değerine ayırmalı. Tasarım dosyaları, kimlik ve engine karşılaştırması gevşetilmemeli.

## 2026-10-10 — Çekişi taşırken atomik güncellemeyi yeniden kanıtla

Eski npm çekişindeki dosya dosya yerleştirmeyi Rust’a taşımak, spec 09 §11’deki atomik klasör değişimini sağlamıyordu. Bağımsız inceleme bunu yakaladı. Tam paket önce hazırlanmalı; işletim sistemi klasörleri tek işlemle değiştirmeli. Binding geçici dosyası kendi hedef diskinde hazırlanmalı; kurulum checksum’u da seçilen manifest arşiviyle eşleşmeli.

## 2026-10-10 — Canlı kayıt yazımıyla kaynak testlerini çakıştırma

App'in kayıtlı kökünü yeniden açarken aynı kaynak klasörünü okuyan tam kontrolü çalıştırdım. Tarayıcının geçici `.crswap` dosyaları paket testlerine denk geldi. Gerçek kayıt ve yeniden açılış tamamlandıktan sonra kaynakları doğrulayıp kontrolü çalıştır; geçici dosyayı yok sayarak paket kuralını gevşetme.

## 2026-10-10 — Klasör okuyucusunu işletim sistemi dosyalarıyla sınama

Proje açma testleri temiz klasörlerle geçti; gerçek klasördeki gizli metadata güvenli yol kontrolüne takıldı. Paket spec'i bu girişleri zaten dışlar. Dosya taraması ile açık kaynak anahtarı doğrulaması ayrı tutulmalı; açma, ilk kayıt ve yeniden kayıt gizli dosyaları okumadan ve silmeden çalışmalı.

## 2026-10-10 — Çekişe gereksiz kimlik klasörleri ekleme

Paket sahibini ve adını kaynak klasörünün üstüne iki katman olarak ekledim; `desen` sahibiyle iç içe iki `desen` klasörü oluştu. Kimlik zaten manifest'tedir. Kurucu repo kökünde standart kaynak klasörünü seçti; çoklu tasarım için açık hedef seçimi yeterlidir.

## 2026-10-10 — Hazırlanmış örneği arayüzden oluşturulmuş sayma

Dosyalarını elle yazdığım örneği App'te düzenlemek, kaydetmek ve yayımlamak; boş projeden App'te oluşturulabileceğinin kanıtı değildi. Üstelik örneğin dolu sample sonucunu yazan bir App denetimi yoktu. Eski statik runtime kopyasını aynı sunucuda bırakmak da npm `run` ile karıştırılmasına yol açtı. Yeni deneme gerçekten New project'ten başlamalı; tasarım dosyaları sonradan elle tamamlanmamalı ve eski runtime kopyaları sunulmaya devam etmemeli.

## 2026-10-10 — Paket çekmek çalıştırmak değildir

Kopyalanan komutla pull başarılı olunca geliştirici akışını hazır saydım; npm paketinde tasarımı çalıştıracak komut henüz yoktu. Çekiş kanıtı çalışma kanıtının yerine geçmez. Bu akışın kabulü, yayımlanan npm sürümünün çekilmiş tasarımı gerçek tarayıcıda çalıştırmasını da kapsamalı.

## 2026-10-10 — İlk çekişe backend bağlantı adımlarını yükleme

Geliştiriciye tasarımı çekmeyi anlatırken binding düzenleme ve build kaydını aynı başlangıç tarifine ekledim. İlk pull bunları istemiyordu; yayın adresini ortam değişkeniyle kurma ve elle komut yazma yükünü de kullanıcıya bıraktım. Yayın sonucu kopyalanabilir komutu sunmalı; geliştirici tasarımı tek komutla alıp bağlantıları kendi çalışma aşamasında kurmalı. Standart global npm kurulumu doğrudan `desen` komutunu sağlar.

## 2026-10-10 — Kaynak paketi kayıtlı proje diye sunma

Örneği yalnız `.desen` kaynaklarıyla hazırladım; kullanıcı aynı klasöre kaydedebileceğini bekledi. İlk kayıt boş depo istedi ve kaynak klasörünü reddetti. Spec'teki kaynak açma ile geçmişli proje açma ayrımını okuyup gerçek Save, yeniden açma ve Publish akışlarıyla örneği hazırlamalıydım. Örnek artık App'in oluşturduğu proje kökünü ve kardeş `history/` klasörünü içeriyor; sonraki kayıtta seçici açılmadığı doğrulandı.

## 2026-10-10 — Örnek paketin App'te açılışını da doğrula

Bağımsız npm örneğini `.dsn` dosyalarıyla hazırlayıp checker, yayın ve runtime akışını doğruladım; App'te açılış tamamlanmadan hazır diye sundum. Kurucu kartı editörde göremedi. Chrome'da gerçek Open project, klasör seçimi ve okuma izniyle kart açıldı; page, template, katmanlar ve Properties paneli görüldü. Runtime'ın çalışması, tasarımcının aynı paketi App'te açabildiğinin yerine geçmez.

## 2026-10-10 — Hareket ölçümü gerçek düzenleme oturumunu açmalı

App boş başlamaya geçince eski WASM hareket betiği kaynak projeyi açmadan ölçüyordu. İlk panelin bulunduğunu da doğrulamıyordu. Betik artık gerçek Open project eylemiyle paketi açar ve seçili koşulda Properties panelini doğrular. Başlangıç akışı değişince performans fixture'ını da kontrol et; eski betiğin çalışması doğru senaryoyu ölçtüğünü kanıtlamaz.

## 2026-10-09 — Şemada bulunmak çalışan davranışın kanıtı değildir

Yeni proje penceresine focus-scope ve autofocus satırları yazdım; gerçek engine bağlantıları henüz uygulanmamıştı. Ayrıca entry türünü okumadan Thing referansı kullandım. Satırlar kaldırıldı; App mevcut enabled, state history ve klavye handler'larıyla pencere etkileşimini tanımlar. Property türünü checker ile, işlevini gerçek girdiyle doğrula.

Yeni template'in test beklentilerini tararken Core'un ayrı biçim testindeki eski template sayısını atladım; sonradan eklediğim klavye handler'larının tam listesi de eski kaldı. Tam kapıyı tekrarlatmadan önce bütün tüketici testlerini ve son kaynak değişikliklerini birlikte kontrol et.

## 2026-10-09 — Test, tasarımın metin seçimini gizlememeli

Yerinde adlandırma testinin Ctrl+A yardımcısı, çift tıklamada yazılmış `input.selection` aralığının düzenleme modeline ulaşmadığını gizledi. Canlı denemede yeni metin eski ada eklendi. Genel bind bağlantısı düzeltildi; test artık çift tıklama sonrası doğrudan yazar. Kullanıcının yapmayacağı bir yardımcı adımla eksik davranışı tamamlama.

## 2026-10-09 — Teknik açma yollarını ayrı ürün seçenekleri yapma

Geçmişsiz kaynak ve sürümlü depo açmayı iki ayrı buton olarak sundum. Bunlar farklı proje türleri değil; tek açma akışı seçilen klasördeki geçmişi yüklemeli, yoksa yalnız dosyaları açmalı. Altyapı ayrımını tasarımcının seçim yapmak zorunda olduğu bir ayrım haline getirme.

## 2026-10-09 — İlk kayıt kesilince yeniden deneme mümkün olmalı

İlk depo oluşturma kesilince geride kalan dosyalar boş klasör şartına takılıyor, yeniden kayıt denemesini engelliyordu. İlk yazımdan önce sahiplik kaydı oluşturuldu; tamamlanmamış kayıt yalnız sahip olduğu dosyaları temizleyip güncel snapshot ile yeniden denenebilir. Commit edilmiş geçmiş bu temizliğin dışında kalır.

## 2026-10-09 — Çalışma kopyasının sahipliğini doğrula

Depodaki güncel dosya kopyasını eşitlerken ilk sürüm dışarıdan eklenen dosyaları korumuyordu. Geçmişin sahip olmadığı dosya varsa eşitleme başlamadan işlem reddedilir; kullanıcının dosyası ve son commit edilmiş kopya korunur. Klasör seçimini, içindeki her dosyayı değiştirme yetkisi sayma.

## 2026-10-09 — Kalıcı yazmadan önce tam cevap sınırını hesapla

İlk kontrol yalnız dosya byte'larını sayıyordu. Kalıcı commit sonrasında makbuz alanlarıyla cevap sınırı aşılırsa başarı tasarıma teslim edilemiyordu. Şimdi `create` ve `write` tam okuma cevabının dosya ve makbuz maliyetini yazmadan önce kontrol eder. Kalıcı değişiklik yapıp sonra yalnız cevap boyutundan dolayı başarısızlık bildirme.

## 2026-10-08 — Shell testi çalışan App'i güncellemez

Kısayol turunda native shell testini çalıştırdım ama App'in release dosyasını yeniden derlemedim; kullanıcı macOS'ta eski engine'i denedi. Ayrıca smoke testi Cmd girdisini gerçek key-window yolundan geçirmiyordu. Güncel release derlemesini açıp Cmd+Z, Cmd+Shift+Z, Backspace ve Delete'i etkin pencerede denedim. Test başarısını çalışan ürünün güncelliği veya sınanmayan platform yolu için kanıt sayma.

## 2026-10-08 — Farklı işlemlerin bütçelerini karıştırma

Deneme raporunda ilk panel için 16 ms, ilk Add için 50 ms hedefi yazıldı; mevcut kapılar bunları tanımlamıyor. Kaydı düzelttim. Seçim ve property kaydının ortanca bütçelerini ilk kurulumun bütçesi veya kurucunun kararı gibi sunma.

## 2026-10-08 — Test düzeneğinin erişim yolunu önce doğrula

Yeni performans testinde readout'u `Leaf::of` ile okumaya çalıştım; bu API readout sınıfını kabul etmez. Alan adını düzeltmek de erişim yolunu düzeltmedi ve gereksiz yeniden derleme doğurdu. Bu hataları regresyon kanıtı saymadım. Test çağrılarını kaynak ve mevcut geçen testlerle doğrula; eski sürüm test düzeneğinden değil, gerçek davranış veya iş miktarı assertion'ından dolayı başarısız olmalı.

Parametre paylaşımı denemesinin ilk fixture'ı da checker kurallarına uymadı; bu başarısızlık kanıt sayılmadı. Pahalı test derlemesinden önce örnek paketi gerçek checker'dan geçir. Deneme anlamlı hız kazancı vermediği için ürün koduna alınmadı.

History dosya testindeki ilk `as file` yazımı da parser hatası verdi; bu koşu eski sürümün davranışına karşı kanıt değildir. Geçerli `match` daraltmasıyla test yenilendi: eski checker `file?` history snapshot'ını D2410 ile reddederken güncel test aynı dosya referansının geri geldiğini doğrular. Eski sürümün hangi assertion ve hata türüyle başarısız olduğunu ham kayıttan kontrol et.

Node tanı izinde Performance API işaretlerinin dışa aktarıldığı varsayımı da tutmadı; bu izi kare gecikmesinin nedeni için kanıt saymadım. Saat eşleşmesini küçük, App içermeyen gerçek bir bellek büyüme iziyle ayrıca doğruladım. Gözlem aracının beklenen çıktısını pahalı senaryodan önce denetle.

## 2026-10-08 — Ölçüm sayısını ham kayıttan aktar

`a85f76e` commit notunda eski kaydırma p95 aralığının altını 16,11 ms yazdım; ham sonuç 15,90 ms idi. Belge ve sonraki commit notu düzeltildi. Sayıları doğrudan saklanan sonuçtan aktar; uç değerleri veya yoğun yükteki koşuları çıkarmadan raporla.

## 2026-10-08 — Karşılaştırmanın temel kaynağı sabit olmalı

Alpha dönüşümü denemesinin ilk geniş kıyasında iki yol da değiştirilmiş ürün dosyasını okuyordu; bu sonuç geçersizdi. Eski kaynağın sabit kopyasıyla kıyası tekrar yaptım; başka görüntülerdeki yavaşlamayı görünce denemeyi üründen çıkardım. Temel kaynak, binary ve derleme seçeneklerini ölçümden önce doğrula; eşit piksel çıktısı tek başına hız kazancı değildir.

## 2026-10-07 — İfade normal biçimi ile tip bağlamı aynı şey değildir

Performans için normalleştirilmiş ifade düğümlerini doğrudan paylaşmayı denedim. Tip bilgisi düğüm adresine bağlı olduğundan farklı kaynak bağlamlarında paylaşım güvenli kabul edilemez; bu denemeyi teslimden önce çıkardım. Değişmez veri paylaşımı, bağlama bağlı checker bilgilerini birbirine taşımamalı. Belge seçimi ve sabit şema paylaşımı bu denemeden bağımsızdır.

## 2026-10-06 — Mount, kaynak seçiminin sırasını değiştirmez

Layers'ı genişletirken kaynak satırında önce mount edilmiş node'u aradım; bu, aynı Thing'in sonraki örneğini seçtirebilirdi. §8.2 madde 5 ilk mevcut CanvasNode'u ister; mount yalnız çizilip çizilmediğini belirler. İlk örnekte kapalı, sonraki örnekte açık instance vakası artık test edilir.

## 2026-10-06 — Gizlenen tutamaç jesti kapatmaz

Instance seçiminde `handles: false` yalnız köşe kutularını gizliyordu; etkin eksen resize/rotate bölgelerini, imleçlerini ve jestlerini koruyordu. Görünümle etkileşimi birlikte sınamak gerekir. Kurucunun önceki isteğiyle App instance ve instance içi seçimlerde `axis: none` yazdı. Sonraki isteği instance kökünde tutamaçları geri açtı; `axis: none` yalnız instance içindeki Thing'lere uygulanır. Genel engine davranışı değişmez.

## 2026-10-05 — Tek seçim karesi sürekli girdi deneyimini kanıtlamaz

Native seçim süresi, web'de sürekli girdi ve yüksek ekran yoğunluğunun çizim maliyetini göstermiyordu. Gerçek WASM’i ve input→engine→çizici→sunum yolunu profille; #13’te yazılı Worker sınırının kodda bulunduğunu da doğrula. Ortanca, üst dilim ve tek kare sıçramalarını ayrı raporla.

## 2026-10-05 — Süreyi yazdırmak hız kapısı değildir

Seçim ve yeniden açma testleri süreyi yazdırıyor ama sınırı doğrulamıyordu. Testin yeşil olması bütçenin karşılandığını göstermiyordu. Ölçülen değeri sınırla karşılaştır; sistem yükünde çıkan yüksek sonucu da kaydet. Hücre sayacının ortak ifade alt ağaçlarını baştan sayması profilde görüldü; tam sayımla eşitliği koruyarak değişen alanları saymak gerekir.

## 2026-10-05 — Gerçek kapsayıcı ölçümüne tahmin karıştırma

İç içe sanal listede dış öğenin `fit` ölçüsünü alt öğelerin ortalamasından hesaplayıp ölçülmüş diye saklamak, kaydırınca tekrar tekrar düzeltme gerektiriyordu. Düz liste ve zoom testleri bunu yakalamadı; Properties kaydırma akışı yakaladı. Gerçek ölçüm aynı sanallaştırma alanındaki içeriğe dayanmalı; bunun için pencere dışındaki öğeleri çizmek veya geçiş sınırını artırmak gerekmez.

## 2026-10-05 — Hover bağlantısı arayüzden de kurulabilmeli

İlk hover bağlantısı `@name[key]` kullanıyordu. Tam tasarım geçerliydi, fakat arayüzden kurulurken `structure.each` henüz yazılmadığı için referans reddedildi. Etikete açık bir identity verip mevcut dinamik referansı kullandım; kontrolü gevşetmeden adım adım kurulum düzeldi. Canlı görünümün doğru olması, kendini yeniden kurma kanıtının yerini tutmaz.

## 2026-10-05 — App kontrolünün gövdesi ve metni ayrı düzenlenebilmeli

Gövde ve metni aynı Thing’de kurmak geçerli Desen sözdizimiydi, fakat kurucunun istediği App tasarım pratiğini karşılamıyordu. Kontrollere ayrı child metin ekle; örnek buton metnini genel tut, instance’ın argument kullanımını görünür kıl. Araç seçimi gibi tekrar kullanılabilir etkileşimi Screen’de bırakma; template’in kendi bağlanabilir state’i ve özel olaylarıyla kur.

## 2026-10-05 — İmleç isteği platformda görünür kalmalı

Önceki native test motorun gönderdiği imleci ve oluşturulan nesneyi kontrol ediyordu. AppKit’in `ActiveAlways` ile `CursorUpdate` birleşiminde bildirimi kapattığını kaçırdı. Test artık gerçek view’ın tracking ayarını da denetler; cursor update’in saklanan imleci yeniden uygulaması sınanır.

## 2026-10-05 — Kontrol sürerken kaynak paketi değiştirme

Son girinti düzeltmesini tam kontrol sürerken yaptım; yeniden kurma koşusu böylece güncel paketin kanıtı olmaktan çıktı. Kontrolün okuduğu kaynaklar koşu boyunca sabit kalmalı. Hız ölçümü de başka ağır testlerle aynı anda alınmamalı. Son paket için kontrolü yeniden başlattım.

## 2026-10-05 — Hover düzeltirken etiketin yerini değiştirme

Etiketin dolgu kutusu tutamacı örtüyordu. Tıklama alanını metne daraltmak yerine yazıyı 4 px’ten 24 px’e uzaklaştırdım; kurucu eski yerini istedi. Ayrıca görünür ölçüyü yoğunluğa bölmek Retina’da çizgiyi ve tutamacı inceltti. Kamera ölçeği ile fiziksel ekran yoğunluğu farklıdır; App’in görünür ölçüsü renderer’ın yoğunluk dönüşümünü ikinci kez uygulamamalıdır.

## 2026-10-05 — Hover’ı gerçek pointer hareketiyle bütün köşelerde denetle

Önceki kontrol alt sağ köşeye giriş/çıkışı ve zorlanmış hover örneğini doğruladı. Üst köşedeki isim örtüşmesini ve aynı parent içinde hareket ederken konum okumasının eski kalmasını kaçırdı. Canlı hover, dört köşenin bütün bölgelerinde ve iki ekran yoğunluğunda sınanmalı; hover düzeltmesi isimden seçim davranışını da korumalıdır. Genel pointer okumasının bağımlılığını düzeltmek gerekir; App’e zorla yenileme eklemek sorunu örter.

## 2026-10-05 — Seçim filtresini davranış yalıtımıyla birlikte değerlendir

Frame’in seçilememesini `passthrough` filtresiyle açıkladım ama filtrenin düzenleme yalıtımıyla çeliştiğini belirtmedim. Handler’ların çalışmaması tek başına yeterli değildir: App kaynak davranış property’sini kendi seçim kuralına taşıdığında da tasarımın çalışma davranışı düzenlemeyi etkiler. 08 §9.3 madde 7 ile §9.4 madde 1 birlikte okunmalıdır.

## 2026-10-05 — Yeniden kullanılacak parçayı kendi template’inde göster

Tutamaçları seçim template’inin inline Thing’leri olarak bıraktım; ayrı normal/hover örnekleri yoktu. Kurucu bunları bağımsız template ve instance olarak istedi. Çizim ve iki görünüm kendi template’inde, yerleşim ve kullanım bağlantısı parent instance’ında tutulur; engine çizim eklemez.

## 2026-10-05 — Geçişi yalnız çapraz yönde sınama

Resize’den rotate’e geçiş testinde yalnız çapraza yakın hareketi denedim. İki eksende birden dışarı çıkmayı bekleyen kare bölge, yatay ve dikey yaklaşımda boşluk bırakıyordu; kurucu canlı denemede yakaladı. Test artık bu yönleri ve bir ekseni Thing kenarının içinde kalan yaklaşımları da iki ekran yoğunluğunda denetler.

## 2026-10-05 — Etkileşim alanını engine ölçüsüyle sabitleme

Tutamaçları rahatlatmak için engine sabitlerini büyütmeyi önerdim. Kurucu iki davranışın algılama alanlarını tasarımcının yönetmesi gerektiğini düzeltti. Engine genel hit-test’i yürütür; alanın ölçüsü ve uzaklığı tasarım property’lerinde yazılır.

## 2026-10-05 — Cursor adını doğrulamak görünürlüğü doğrulamaz

Döndürme testinde `rotate` isteği kontrol edildi; web’de yerleşik karşılığı olmayan imlecin görseli eksikti. Test artık gerçek web shell ve renderer üzerinden görünür bitmap’i de denetler. Canlı tarayıcı bağlantısı kurulamadığında bunu işlevin canlı doğrulaması gibi sunmamak gerekir.

## 2026-10-05 — Tıklanabilir etikette kaydırma yolunu koru

İsim etiketini tıklanabilir yapınca kaydırmanın scroller’a ulaşmasını önce kontrol etmedim; test hatasını örtü hesabına bağlayan ilk teşhisim yanlıştı. Etiket scroller’ın kardeşiyken wheel ona ulaşmıyordu. Çözüm App ağacında etiketi scroller’ın `absolute` child’ı yapmaktır ([schema/03 S2](language/schema/03-interaction-input.md)); test aracının tıklama ve kaydırma mantığı değiştirilmedi. Ayrıca seçim rengi isteğini her durumda mavi diye yorumladım; kurucu yalnız seçiliyken mavi olmasını netleştirdi. Bu koşul App’in boolean template parametresinde tutulur.

## 2026-10-05 — Önbelleğin gerçek çağrı yolunu ölç

Komut hazırlama önbelleğinin birim testte çalışması, App'in kaydetme yolunda kullanılacağını göstermedi. Typed state dönüşümü aynı belgeyi yeniden oluşturduğu için kimlik değişiyor, süre hâlâ bütçeyi aşıyordu. Bütün alanlar doğrulandıktan sonra değişmeyen değer korununca gerçek release ölçümü 50,67 ms'den 45,89 ms'ye indi. Performans sonucunu çağrı yolunda ölç; bütçeyi veya doğrulamayı değiştirme.

## 2026-10-05 — Son hareketin ölçüm sırası

Resize end, son pointer hareketinin layout ölçüsünden önce çalışabilir. İlk konum hesabım eski boyutu kullandı; min/max ve başlangıca geri dönme testleri bunu yakaladı. Konum gerçek yerleşmiş boyuttan türetilmeli; son ölçüm mevcut layout checkpoint’inde, aynı belge/seçim kaydıyla tamamlanmalı. Boyut ve konum taslaklarını ayırmak başlangıca dönüşte eski ifadeleri korur.

## 2026-10-04 — Geçici derlemeyi zamanında temizle

Regresyonları eski sürümde doğrulayan ayrı derlemeyi testlerden sonra hemen temizlemedim; sonraki kontrol disk alanı yüzünden durdu. Derlemeden önce alanı ölçmek, işi biten geçici kopyayı kaldırmak ve gerektiğinde artımlı derleme önbelleğini kapatmak gerekir. Kaynak dosyaları ve test kapsamı değiştirilmez.

## 2026-10-04 — Test kaynağı ürün derlemesinden ayrı olmalı

İlk kaynak taraması native smoke kodunun test amaçlı olmasını yeterli saydı; oysa normal macOS binary’sine de giriyordu. App yerleşimine bağlı beklentiler App test alanına taşındı ve açık geliştirme derlemesine ayrıldı. Kaynak sınırı yalnız klasör adıyla değil, normal derlemenin gerçek bağımlılık kaydıyla doğrulanmalıdır.

Test dosyasını taşıyınca eski adına bakan koruma filtresi bazı testleri listeden düşürdü. Bağımsız inceleme bunu yakaladı; yeni App kaynakları da filtreye alındı. Taşınan testlerin fonksiyon listeleri ve üretilen belge bağlantıları ayrıca kontrol edildi.

## 2026-10-04 — Geçen test yanlış kuralı da koruyabilir

Editörün kendini kurma testi, görünür canvas kutusunu Screen boyutu sayan eski kuralı da yeniden üretiyordu. Test ve spec'in uyuşması, kuralın vizyonla uyuştuğunu kanıtlamaz. Sonsuz alanda kamera ile tasarım Thing'inin ölçüsü ayrıdır; kurucu Screen root'ta `fill` değerini de geçersiz kıldı. Eski kapsam cümleleri güncel özellikleri anlatmalı; tarihsel kararlar yeni kuralın yerini alamaz.

Seçeneklerin tamamlanabilmesi hedefini bütün olası devamları hesaplama talebi gibi yorumlayan bendim. Bu yöntemi kurucuya atfetmek ve hedefi belirsiz diye anlatmak yanlıştı. Kanıt, aynı editörle tam tasarımın adım adım kurulmasıdır.

## 2026-10-04 — Ara template’in event’i ve state ömrü

Accordion template’inin kendi `edit` event’ini aynı isimle yukarı iletmek event’i tekrar kendisine gönderdi; mevcut testler R7203 ile yakaladı. Ara template farklı event adlarıyla panelin mevcut komut yoluna bağlandı. Ayrıca kapatmak için unmount kullanmak satırın geçersiz taslağını kaybettirirdi; schema/01 E1’in mevcut visibility davranışı state’i koruyarak grubu kapatır.

## 2026-10-04 — Doğru değer, çizilen metni kanıtlamaz

Seçim testi belgenin ve input’un değerini doğruluyordu; ilk karede metnin çizilmediğini yakalamadı. Regresyon artık ikinci bir tıklama yapmadan gerçek harfleri ve pikselleri kontrol ediyor. Koşullu bir kontrolün Layers’ta bulunması da görsel örnek yerine geçmez: renk önizlemesinin dolu ve boş durumları template’in kendi örneklerinde gösterilmelidir.

## 2026-10-04 — İşlev testi görsel uyumu kanıtlamaz

Property seçicisini input üzerine ayrı beyaz bir düğme olarak koydum; kenarlığı örtüyor ve alanın yüksekliğine uymuyordu. İşlev ve yeniden kurma testleri geçtiği halde bu görüntüyü hazır saydım. Kontrol, input’un kendi çocuğu olarak onun kutusuna hizalanmalı; aynı tasarımın yazı, kenarlık ve boşlukları canlı görünümde ayrıca kontrol edilmelidir.

## 2026-10-03 — Kapalı seçicilerde gereksiz izleyici

Property satırlarına koşulsuz seçim izleyicisi eklemek, Thing değişince yüzlerce follow-up çalıştırdı ve testte R7202 üretti. Yalnız açık menünün eski Thing’i gösterdiğini izlemek yeterlidir. İşlem bütçesi korunur; seçim kontrolü sadece açıldığında metadata okur.

## 2026-09-28 — Spec'teki bir varsayılan, tasarımın gerçeği sanıldı

**Ne oldu.** Canvas'ta `fill` boyutlu bir kökü 1280×800'lük bir "önizleme ortamı"na göre çizdim; macOS penceresi de hep 1280×800 açılıyordu. Kurucu bunun mimariye aykırı olduğunu söyledi: çalışan bir tasarım açıldığı ekrana göre davranır, kökün boyutu kendi özelliklerinden gelir, uydurma bir ekran boyutu olmaz.

**Neden saptım.** Spec'te (07 §17) "canvas DEFAULT_ENVIRONMENT'ı kullanır" yazıyordu. Bir varsayılanı, bir tasarım kuralı gibi kabul ettim ve "bu değer gerçekte neyi temsil ediyor?" diye sormadım.

**Doğrusunu söyleyen kural vardı.** 08 §10 madde 8: gömülü bir tasarım, onu gösteren thing'in içeriğini kendi ekranı sayar. Canvas da aynıdır: `fill` bir kök canvas alanını sıradan scroller kuralıyla doldurur, sabit boyutlu bir kök kendi boyutunda kalır, çizilen ekran da çizildiği boyutu okur. Pencere ise açıldığı ekranın kullanılabilir alanıyla açılır.

**Güncel ayrım (4 Ekim).** Çalışan gömülü uygulama ile sonsuz alandaki tasarım örneği aynı ortam değildir. Tasarım örneği kendi root ölçüsünü viewport olarak kullanır; Screen root'ta `fill` geçersizdir ([08](language/08-document-editor.md) §9.3).

**Ders.**
- Spec'teki bir varsayılan, bir kararın gerekçesi değildir. Gerçek bir değerin yerine duruyorsa (ekran, pencere, veri), o gerçek değer aranır.
- Aynı soruyu başka bir yerde çözen bir kural varsa (gömülü paketin ekranı), yeni bir değer uydurmadan önce o kural uygulanır.

## 2026-09-28 — Sunum sorunu editöre ait kutularla çözülmeye çalışıldı

**Ne oldu.** Çizilen ekranın canvas'ta sınırı görünmüyordu. Önce ekranın etrafına kenarlıklı bir "çerçeve" önerdim, sonra görünmez ve seçilemeyen bir "önizleme penceresi". Kurucu ikisini de reddetti: canvas'ta sadece tasarımcının thing'leri vardır; kök de onlardan biridir, seçilir ve özellikleri görünür.

**Neden saptım.** Görsel bir sorunu, tasarımcının thing'inin kendi özelliklerinin canvas'ta ne anlama geldiğini sormak yerine, editöre yeni bir kavram ekleyerek çözmeye çalıştım.

**Doğrusu.** Kök doğrudan canvas'a çizilir ve kendi boyutuyla yerleşir; `fill` ise onu gösteren canvas alanını doldurur (bir üstteki ders).

**Ders.** Canvas'ta bir sorun çıktığında önce tasarımcının thing'ine ve onun kendi özelliklerine bakılır. Editöre kutu, çerçeve ya da tasarımcının seçemeyeceği bir katman eklemek çözüm değildir.

## 2026-09-28 — Proje açmak, tasarımın durağan bir değerine yazıldı

**Ne oldu.** S1c'de editör kendi package'ını açtı, ama canvas'ta çizilen editör de kendi package'ını açıp kendini yeniden çizdi. Editörler iç içe dört kat indi, en içteki canvas boş kaldı. Kurucu bunun olamayacağını gösterdi.

**Neyi neden yanlış yaptım.**
- S1c'nin görev tanımında belgeyi durağan bir değer olarak tarif ettim: "belge, package'ın kendisidir". Canvas'ın bir tasarımı çizerken onun state'ini ve türetilmiş değerlerini de hesapladığını düşünmedim. Bu yüzden çizilen her editör aynı değeri hesaplayıp projeyi yeniden "açtı".
- Tüneli görünce modeli sorgulamak yerine onu "gerçek bir sonuç, hile değil" diye açıkladım.

**Doğrusu.** Proje açmak çalışan editörün bir eylemidir: bugün açılışta, ileride Open Project ile. Canvas hiçbir eylemi, açılış olayını ya da handler'ı çalıştırmaz ([language/08](language/08-document-editor.md) §9.1 madde 3). Bu yüzden çizilen bir editörde proje açık değildir ve canvas'ı boştur. İç editörün bir proje açması ancak canlı bir önizlemede, çalışırken mümkündür.

**Ders.**
- Bir şeyin olması (proje açmak, veri yüklemek) bir eylemdir; tasarımın durağan bir değerine yazılırsa, tasarım her çizildiğinde o şey yeniden olur.
- Tuhaf bir sonuç (kendini dört kez çizen bir editör) modeli sorgulama işaretidir, açıklanacak bir özellik değildir.

## 2026-09-28 — Page eklemek, bir thing eklemek sanıldı

**Ne oldu.** Kurucu, playground'da "+ Page"e basınca yeni bir thing eklenmiş gibi hissedildiğini fark etti: yeni page seçiliyor, Properties paneli açılıyor ve köşede yeni thing'lere çizilen küçük kare çıkıyordu. İlk açıklamamda bunların çoğunu "bilinçli" saydım ve sadece kareyi gizlemeyi önerdim. Kurucu öneriyi doğru bulmadı.

**Neyi neden yanlış anladım.** Page'i bir thing sandım. Playground page'i belgenin en üstündeki bir thing olarak saklıyor; [playground-v1.md](../app/docs/version-1.md) de "Page'ler de thing'dir ve aynı kurala uyar" diyordu. Davranışı açıklarken sadece bu ikisine baktım. İkisi aynı kısa yolu tarif ettiği için birbirini doğruladı ve ben de davranışı tasarımın gereği sandım.

**Doğrusunu söyleyen doküman vardı.** Editör spec'i ([language/08](language/08-document-editor.md) §8.2–§8.3) page'i bir thing olarak değil, projenin bir birimi olarak tanımlar:
- her screen ve template kendi page'idir;
- page'i `create` ekler ve `open` gibi açar; `open` seçimi kaldırır;
- page `delete` ile silinir.

Page'in bir root thing'i vardır, ama page o thing değildir. Bu komut seti normatiftir. playground-v1.md'nin kısa yolu onunla çelişiyordu ve çelişki hiçbir yerde işaretlenmemişti. 08'e ancak kurucu itiraz edince baktım.

**Aynı gün ikinci hata: sayfanın root satırı.** Düzeltirken 08'in "Layers page dosyasının belge ağacını gösterir" cümlesini mekanik uyguladım ve page'in root'unu Layers'ın en üstüne koydum. Kurucu her sayfanın içinde sayfa adında bir thing çıktığını ve onu seçince bütün ayarların boş göründüğünü fark etti. 08'de page bir screen dosyasıdır ve root'u tasarımcının tasarladığı ekrandır. Playground'da ise page'in root'u sonsuz canvas'ın kendisidir; tasarımcının koyduğu bir şey değildir. Spec'in bir cümlesini, anlattığı kavramın bu editörde karşılığı olup olmadığını sormadan uyguladım.

**Ders.**
- Bir davranışa "bilinçli" demeden önce normatif spec'e bakılır: editör için language/08, dil için language/, engine için language/09. Kod ile uygulama dokümanı (playground-v1.md gibi) birbirini doğruluyor diye doğru sayılmaz; ikisi aynı kısa yoldan türemiş olabilir.
- Spec'e bakmak yetmez: bir kuralın bu editördeki karşılığı sorulur. Tasarımcıya sadece tasarımcının tasarladığı şeyler gösterilir; editörün kendi altyapısı (canvas, sayfanın taşıyıcısı) gösterilmez.
- Bir uygulama dokümanı spec'ten bilerek ayrılıyorsa, ayrıldığı yerde bunu ve nedenini yazar.
- Bir şeyin bir thing'den oluşması, onun canvas'a eklenen bir thing gibi davranacağı anlamına gelmez.

**Düzeltme.** "+ Page" artık 08'deki `create` gibi çalışıyor: page adıyla doğuyor, açılıyor ve hiçbir şey seçilmiyor. Page yaşam kuralına uymuyor ve açık bir komutla siliniyor. Page canvas'ın kendisi: seçilmiyor ve Layers'ta görünmüyor ([playground-v1.md](../app/docs/version-1.md), Pages panel).

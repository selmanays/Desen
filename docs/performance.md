# Performans mimarisi

Son güncelleme: 2026-10-15

İlke [decisions.md](decisions.md) #18'dedir: engine sadece görüneni ve değişeni hesaplar, tasarımcı hiçbir performans ayarı yapmaz. Bu doküman ilkenin nasıl gerçekleneceğini söyler. Kabul edilmiş bir tasarımdır; spec değişiklikleri engine'le birlikte, yol haritasının adımlarında girer. O zamana kadar geçerli kurallar spec'tekilerdir.

## Neden

27 Eylül ölçümleri [build-log.md](build-log.md)'dedir (11:24): 10.000 öğede açılış 3,8 sn, kaydırma 371 ms, bellek 1,2 GB. Engine her mount edilmiş thing için iş yapıyordu; sanallaştırma yerleşimi ve çizimi atlıyor, öğeleri kurmayı atlamıyordu. Aşağıdaki yol haritası bu daha büyük işi kapsar.

## 16 Ekim — Tutulan çizim okumadığı ortam girdilerinden bağımsız

Dönüşte `editor-workspace` çizimleri yeniden açılıyordu. Anahtar bütün `scope`'u, dolayısıyla bütün `scope.environments` haritasını karşılaştırıyordu. Bu harita, board'daki her mount edilmiş çocuğun sınırlarını taşır. 08 §9.1'e göre saklanan ağaçlar sonucu, diagnostic'leri ve maliyeti değiştirmez.

- **Okuma kaydı.** Çizim, bir bağımsız kökün ortamından okuduğu her readout'u değeriyle ve kaynağıyla kaydeder. Kaynak, kökün girdisi ya da çağıran motordur.
- **Daraltılmış anahtar.** Tutulan çizim iki koşulda kullanılır:
  - scope yalnız `environments` girdilerinde ayrılıyordur; haritanın verilmiş ya da boş olması iki tarafta aynıdır;
  - kaydedilen her okuma, yeni haritadan aynı değeri aynı kaynaktan verir.

  Kaynak farklıysa ıskalanır, çünkü kökün girdisinden gelen bir değer motor hücresine bağımlılık kurmamıştır.
- **Yeni scope.** İsabette runtime yeni haritayı okur: harita yenilenir, bağlamlar boşaltılır, anahtarın scope'u değişir, eski scope bırakılanlara girer.
- **Bellek.** Yeni scope üst sayımla eklenir, eskisi alt sayımla düşülür. Türlerle paylaşılan anahtar metinleri hiç düşülmez. Bu yüzden her isabet yaklaşık 624 B'lık kalıcı bir üst hesap fazlası bırakır; `doubled()` bunu 2× ile sınırlar. Bu değer inceleme tahminidir; iki şüpheci doğruladı.

**Tanı (kabul değil).** trace21 (cdc9efd7 + gözlemci, tek koşu, tick 351,19 ms):
- Dönüş tick'inde 3 ıskalama var; üçü de `templates/editor-workspace.dsn#editor-workspace`, derinlik 1.
- Her ıskalama için tutulan çizimler arasında yalnız `scope.environments`'ta ayrılan 2, 1 ve 2 aday var.
- Kapı kuralı sonuç görülmeden yazıldı (`target/claude-perf/proof-drawkey/classify-trace21.py`).

**Doğruluk.**
- İki yeni test var: ortam okumaları ve ağırlık. Tabanda önceden yazılan satırlarda düşerler; diğer 1394 test geçer.
- Adayda şunlar geçti: tam core (1396/0/3), app_web (141/0/3), release core testleri, fmt ve Clippy.
- D1–D10'un her biri beklenen testle yakalanıyor. D11 (ilk okuma yerine son okumanın tutulması) hayatta kaldı; eşdeğerlik kanıtı sayılmadı.
- İlk aday koşusu fixture hatasıyla durdu. Fixture'lar D6106 taşıyordu (girdi bir ekran değildi), bu yüzden takip Error nedeniyle reddediliyordu. Fixture'lar artık gerçek checker'la sınanıyor.

**Ölçüm.** Release, yük kapılı (1 dk yük <3), dönüşümlü, 5 tur, ortanca ms. İki ikili aynı ağaçta ve aynı hedefte derlendi (`target/claude-perf/memory/ab-dk/`):

| Ölçüm | cdc9efd7 | + çizim anahtarı | Bütçe |
|---|---:|---:|---|
| Property kaydı | 45,92–46,92 | 45,77–46,60 | ≤50: ikisi de 5/5 |
| Seçim | 13,02–13,12 | 12,90–13,14 | ≤16: ikisi de 5/5 |
| Editöre dönüş | 348,50–353,94 | 298,92–304,50 | ≤100: ikisi de 0/5, açık |

- Dönüş her turda 46,85–54,02 ms kısaldı; ortanca 352,94'ten 301,91 ms'ye indi. Kayıt ve seçimdeki fark gürültü düzeyinde.
- "Dönüş" yalnız property satırından `editor-workspace`'e dönülen tick'tir. Soğuk web yüklemesi ve fiziksel kaydırma/FPS ayrı ölçülür.

## 15 Ekim — Denetim yalnız değişebileni hazırlar ve yürür

Her komut bütün paketi baştan normalleştiriyor, yazdırıyor, hash'liyor ve bütün ağaçları yürüyordu. 08 §8.1 madde 3'e göre denetim dosya başına önbelleklenir.

- **Hazırlanan dosya.** Bir dosyanın normal formu, kanonik metni, işaretleri ve metin özeti, yazılı dosya değişmedikçe önceki denetimden alınır. Kanonik hash her dosyanın yolundan ve özetinden kurulur; düzenlemeden sonraki denetim yalnız yazdırdığı dosyanın metnini hash'ler.
- **Yürüyüş.** Her dosyanın ağaçlarını yürüyüşü saklanır: bildirdikleri, runtime için sırayla yazdıkları ve başka dosyalardan okudukları. Okumalar üç türlüdür:
  - **Ad okuması:** bir şablonun, ekranın ya da koleksiyonun hangi dosyada olduğu, ya da hiçbirinde olmadığı.
  - **Kök arayüzü okuması:** başka bir dosyanın kök thing'inden, dosya ve kök adıyla, yürüyüşün kullandığı kadarı. Bunlar parametreler (ad, yazılı tip, varsayılanın varlığı), custom event'ler, değeri okunan bir satır ya da yalnız varlığı okunan bir satırdır. Dosyada o adla iki kök varsa okuma eşleşmez.
  - **Dosya okuması:** okunan dosyanın kalan içeriği.

  Dosyanın kendisi, manifest, tipler ve contract aynıysa ve her okuma aynı sonucu veriyorsa yürüyüş yeniden kullanılır. Yazmalar sırayla yeniden uygulanır, böylece olgular bütün yürüyüşün bıraktığı gibi olur. Bir şablonun kök rengini değiştiren bir kayıtta, onu örnekleyen sayfalar artık yeniden yürünmüyor.
- **Şema fonksiyonları** adla, sıralı bir dizinde ikili aramayla bulunuyor.

**Doğruluk.**
- Testlerde yeniden kullanan her denetim, bütün bir denetimle şunlarda karşılaştırılır: tanılar, normal form, kanonik özet ve olgular. Olgular düğüm düğüm eşleştirilir.
- Her bütün denetimin olguları, yazmaların doğrudan uyguladığı bir referans tabloyla da karşılaştırılır.
- Ad ve dosya okumalarının 12 mutasyonunun 12'si yakalanıyor (`memory/mutations4/T-*`, `U-*`). İlk koşularda R4–R9 ve R11 hayatta kalmıştı; R8 ile R11'in eşdeğer olduğu kanıtlanmadan yapı ve oracle değiştirildi.
- Kök arayüzü okumalarıyla birlikte 21 mutasyonun 21'i yakalanıyor (`X-*`, `X2-*`, `X3-*`, `X4-*`). V2, V3 ve V8 önce hayatta kaldı: test bir adımda iki okumayı birlikte değiştiriyordu. Codex bunu gösterdi; test her adımda tek okuma değiştirecek biçimde yeniden yazıldı.
- Çok-ajanlı bir karşı-inceleme bir regresyon buldu: aynı adlı iki kökte okuma, modelin kullandığı kökten farklı birini karşılaştırıyordu. Artık o adla iki kök varsa okuma eşleşmiyor.
- Yeni testler uyarlanmış tabanda düşer: taban + yalnız sayaç saplaması (`proof-m1b/`, `proof-c/`).

**Bellek.** Denetim önbelleği, App'in üç düzenlemesinden sonra 13,91 MB'tan 14,46 MB'a çıktı (aynı oturum, e3177afd'ye karşı).

**Kabul ölçümü.** Release, yük kapılı (1 dk yük <3), dönüşümlü; ortanca ms. cdc9efd7 sütunu, ded4d4e3 ile 5 turun aralığıdır (`memory/ab-f2/`). Öbürleri 3 turdur (`memory/ab-m1/`, `ab-m1b/`, `ab-c/`):

| Ölçüm | d767df18 | e3177afd | 66e7c375 | ded4d4e3 | cdc9efd7 | Bütçe |
|---|---:|---:|---:|---:|---:|---|
| Property kaydı | 60,50–61,14 | 52,93–54,11 | 51,28–51,71 | 50,91–55,47 | 46,53–46,95 | ≤50: yalnız cdc9efd7 geçiyor |
| Seçim | | 13,14–13,71 | 13,34–13,77 | 13,13–13,60 | 13,22–13,38 | ≤16: hepsi geçiyor |
| Editöre dönüş | | 357,9–360,1 | 353,9–359,3 | 358,99–363,01 | 351,15–357,14 | ≤100: hiçbiri geçmiyor, açık |

- **ded4d4e3 (hash).** Kazancı gürültüden ayrılmadı: aynı turlarda 66e7c375 51,33–51,60 ms ölçüldü.
- **cdc9efd7 (kök arayüzü okumaları).** Kayıt beş turun beşinde 50 ms'nin altında kaldı. Bundan önceki 3 turluk koşuda da üçünde geçti; o koşunun ilk iki turu mutasyonların hemen ardından, 5 dk yük 6–9 iken koştu (`memory/ab-f/`). O koşuda cdc9efd7'nin dönüşü iki turda 402,12 ve 477,00 ms ölçüldü. Sessiz tekrarda bu sıçrama görülmedi; nedeni kanıtlanmadı.

**Kalan iş (tanı, kabul değil).**
- **Kayıt döngüsü profili** (66e7c375, macOS `sample`; paylar `Engine::send`'e göre, örtüşür):
  - tasarımın liste fonksiyonları %59 (çoğu lambda gövdeleri);
  - `run_command` %17, içinde denetim %15,5;
  - çizim %11;
  - `examples` derlemesi %4,4.
- **Dönüş tick'i** (e3177afd + iz, tek koşu): App'in derived değerleri 31 hesaplamada ~112,9 ms own süre tuttu. Bunların 28'i (~95,0 ms) aynı düğümün son dört sonucundan biriyle aynı sonucu verdi; önceki sonuçları saklamanın üst sınırı budur. Sonuçları, çizim önbelleğiyle aynı ortak oda sınırında tutmak teknik kapsamdadır. Ayrı bir bütçe, oda hesabının değişmesi ya da Page, state, mount veya lifecycle ömrünün değişmesi kurucu kararıdır.

## 14 Ekim — Açık çizimin yerinde güncellenmesi ve belleğe göre önbellek

Kayıtta ve bir template'e dönüşte `expand`, açık ağacı her seferinde baştan kuruyordu.

- **Önbellek kaydı.** Her engine, `expand` çağrılarının açtığı ağaçları tutar. Bir kayıt (kodda `Drawing`), tek bir kök thing'in açılmış hâlidir. Kök, bir page'in üst düzey thing'i ya da bir template tanımının köküdür. Kayıt tek bir example, scope, ortam ve iç içe derinlik içindir. İçinde ağacın runtime'ı (thing'ler ve graph), program, scope, belge ve verdiği ağaç bulunur. Kullanıcı dilinde yeni bir kavram değildir; eski "4 tasarım" dört kayıttı.
- **Yerinde güncelleme.** Belge yalnız property değerlerinde ayrılıyorsa kayıt baştan açılmaz:
  - değişen satırlar yeniden hesaplanır ve yalnız eskiyen thing'ler yeniden okunur;
  - yalnız değişen düğümler ve ataları yeniden kurulur, değişmeyenler paylaşılır;
  - yapı, not ya da hata değişirse, ya da mount'un okuduğu bir satır değişirse ağaç baştan açılır.

  Sonuç baştan açmayla aynıdır; App template'lerinde 101 sabit düzenlemeyle denendi.
- **Kayıt yukarıdan tartılır.** Güncelleme yaptığını ekler, yerini aldığını listeler. Listedeki değer ancak listeden başka tutan kalmayınca, serbest kalan baytıyla düşülür. Kaydın kendi bölümü programla ya da belgeyle tekilleştirilmez. Program ve belge, kayıtlar arasında birer kez sayılır.
- **Oda aşağıdan sayılır.** Motorun değerleri yürünmez. Oda, motorun tuttuğu şunlardan oluşur:
  - slotlar;
  - program;
  - eleman boyutlarıyla thing tabloları;
  - sonuçların, tartıldıkları anda yalnız motorun tuttuğu baytları.

  Bir sonuç değişince hemen düşülür, yalnız oda gerekince yeniden tartılır. Tartılırken başkasının da tuttuğu bir değer odaya girmez; thread genelinde paylaşılan motor tipleri de böyledir. Tartıldıktan sonra başkası da tutarsa, motor onu tuttukça odada kalır.
- **İki sayım.** Kaplar iki yoldan sayılır: oda "en az", kayıt "en çok":
  - vektör tamponu kapasitesiyle sayılır, iki yolda da kesindir;
  - B-ağacı en az giriş başına anahtar+değer, en çok yarı dolu düğüm sınırıyla sayılır;
  - hash tablosu en az kapasite×giriş, en çok kova sayısıyla sayılır. Silmeler kovaları yerinde bırakır; bu yüzden en çok sayım, tablonun en büyük kapasitesinden yapılır.
- **Ortam okumaları.** Kayıt, çağıran engine'in ortamından iki kümedeki alanlara bağlıdır:
  - mount'un okudukları, hesaplama içinde de olsa: mount'un kurduğu, ağaç yeniden açılana kadar kalır;
  - ağacın düğümlerinin şimdi okuduğu düğümlerden, graph bağımlılıklarının kapanışıyla bulunanlar.

  Böylece hiçbir bağımlılık kaçmaz. Yalnız eski bir satırın, artık okunmayan türetilmiş bir değerin ya da üstteki satırın gölgelediği bir satırın okuduğu alan düşer. Kayıt, baştan açmayla aynı alanlara bağlıdır; App'in 101 düzenlemesinde de.
- **Alanlar adıyla sayılır.** Şu yapılar alanlarını tek tek adlandırarak sayar:
  - kayıt, anahtarı, runtime'ı ve programı;
  - dünya, graph ve canvas;
  - history ve istekler;
  - dünyanın thing, slot, copy ve watcher kayıtları.

  Bunlardan birine yeni bir alan eklemek, sayımda adı geçmeden derlenmez. Kayıt parça parça tartılır; dünyası da parçalarını adlarıyla verir.
- **Her parça tek başına sınanır.** Test, her kaydın her parçasını tartı sırasının tersine tek tek bırakır. Yalnız kaydın listedeki yeri tek başına bırakılamaz; onun yerine ayırıcının tek kayıtlık bir listeye verdiği ölçülür. İki parçanın tuttuğu bir değer, böylece onu sayan parçayla gider. Her parçanın ayırıcıya geri verdiği, tartının o parça için saydığını aşmaz:
  - 10 kayıt senaryosunda kaydın 10 kendi parçası ve dünyanın 13 parçası dolar;
  - kayıtların boş bıraktığı 9 parçayı 3 motor tasarımı doldurur: history, persistence, watcher'lar, gezinme hedefleri, diagnostics, raporlar, işaretler, store ve canlı sayaçlar.

  Dünyanın 33 parçasından 22'si böyle sınanır. 11'i hiçbir senaryoda dolmadı; onlar için ayırıcı kanıtı yok: boş thing/slot listeleri, layout handler'ları, ad değişiklikleri, taşımalar, paket dosyaları, bekleyen gezinme, kirli üst öğeler, görünürlük olayları, emit'ler, iç içe kayıtlar ve yerini alan değerler. İç içe kayıtların tartısı kayıt tartısının kendisidir; o, bütün kayıt testlerinde sınanır.

  Bütün tartının testleri tek başına yetmezdi: o testlerin payı en az 87 KB'tır ve bundan küçük bir parçanın eksik sayılmasını yakalayamaz. Diagnostics kutusu (M35) ve listedeki yer (M38) bu yüzden önce hayatta kaldı. Rapor listesi (M37) başka bir nedenle kaldı: liste her kayıtta boştur, sayılmaması tartıyı hiç değiştirmez; onu yalnız listeyi dolduran test yakalar.

  Runtime'ın tutucu raporları listesi bir kayıtta yapı gereği boştur; test onu bir kez doldurup tartısını ölçer. Canvas hiç task çalıştırmadığı için task, transaction, emit ve istek durumu boş kalır; test derlemesi bunu her kayıtta denetler. Tartı da bu yüzden bir task'ın tuttuğu istekleri saymaz; motor testi istekleri ve emit'leri dışarıda bırakır.
- **Sığdırma.** Her `expand` çağrısından ve her task'tan sonra yapılır. En son kullanılan önce tutulur, sığmayan hemen bırakılır. Sınırı tasarım ya da tasarımcı seçmez; App'e özel kod yoktur. Ürün ve testler odayı aynı fonksiyonla hesaplar.

Codex'in bulduğu iki hata bu yapıyla kapandı:
- **Eksik sayma.** Bir tutucunun bıraktığı değer, başka bir tutucu tutarken düşülüyordu. Örnekte scope'taki 512 KiB argüman iki kez düşüldü.
- **Fazla sayma.** İfade düğümleri yerinde tuttukları işlenenleri iki kez sayıyordu.

İlk tasarım motor değerlerini her task'ta tartıyordu; App'te bu ortanca 17,5 ms, en çok 89,8 ms tuttu. Yeni tasarım değer yürümüyor.

**Sınırlar ayırıcıyla doğrulandı.** Geliştirme crate'i `desen-counting-allocator`, testlerde her thread'in ayırıcıdan aldığı baytı tutar; ürün derlemelerine girmez ve `desen-core` `unsafe` içermez. İddialar bu ayırıcının istenen baytları üzerindedir. Sayılar son kaynakla (d767df18) `target/claude-perf/memory/allocator-bounds-d767df18.log`'dadır:
- **Kayıtlar.** 10 senaryoda kayıtları bırakmak, tartılarından fazla bayt geri vermez. Örneğin 1000 child × 8 kayıtta tartı 28.920.856, geri gelen 27.545.888 bayt. Checker'ın kaydettiği iç içe çağrı tipleri sayılmasa, "checker'ın kaydettiği çağrı tipleri" senaryosunda tartı 3.538.370, geri gelen 3.714.058 bayt olur (mutasyon M19, son kaynakta).
- **Oda.** Engine bırakılınca geri gelenden fazla değildir: oda 143.762, geri gelen 160.517 bayt. Paylaşılan parçaları da sayan oda 216.858 (M1), programı "en çok" sayan oda 238.498 bayt çıkıyor (M14); ikisi de son kaynakta.
- **Başkasının da tuttuğu.** Engine'in tuttuğu ama testin de tuttuğu 1 MiB'lık bir metin odaya girmez: oda 79.412, geri gelen 96.105 bayt.
- **Thing tabloları.** 3000 thing'de oda payı 3.007.296 bayt; tablolar bırakılınca 3.775.256 bayt geri gelir.
- **Dünyanın parçaları.** Her biri ayrı tartılır ve bırakılınca geri gelenden az değildir:
  - saat adımları 34.160'a karşı 23.472;
  - hesaplama bütçeleri 1.024'e karşı 1.024;
  - istekler 96'ya karşı 96;
  - bir motorun state geçmişleri 688'e karşı 472;
  - thing'lerin geri alma yığınları 50.408'e karşı 44.024 bayt.
- **Kaydın parçaları.** Runtime (okuma sahibi ve rapor listesi) 48'e karşı 48, kaydın listedeki yeri 3.608'e karşı 3.608 bayt. Öbür parçalar yukarıdaki parça testinde.
- **Programın parçaları.** Program ve belge, kayıtlar arasında birer kez sayılır; kaydın kendi bölümünde değildir. Önbellekler boşaltılıp bırakılınca:
  - derlenen belgenin kutusu 56'ya karşı 56, programın kutusu 408'e karşı 408, diagnostics 768'e karşı 768;
  - program 89.992'ye karşı 4.672: "en çok" sayım, programın thread genelinde paylaşılan parçalarını da sayar.
- **Kaplar.** Sayımlar ayırıcının verdiği baytı iki yandan sınırlar; hash tabloları silmelerden sonra da.

71 mutasyonun 71'i son kaynakta (d767df18) testlerle yakalanır (`target/claude-perf/memory/mutations4/M-*`, `L-*`):
- M1–M38 sayımları, sığdırmayı, takibi ve ortam okumalarını bozar;
- M39 boş yuvayı geri vermez;
- P01–P23 ve Q01–Q09, kaydın ya da dünyanın adlı bir parçasını hiç saymaz.

Daha önceki bir kaynakta M35 (diagnostics kutusu), M37 (rapor listesi) ve M38 (listedeki yer) hayatta kalmıştı; testleri o yüzden eklendi (`J-*`, `K-*`). Mutasyon yalnız denenen her hatayı en az bir testin yakaladığını gösterir; her testin ya da her assertion'ın ayrı bir hata yakaladığını göstermez. Sınıflama sıkıdır: "hayatta kaldı" ancak çıkış kodu 0 ve bütün testler geçtiyse denir; her koşunun tam çıktısı saklanır.

Yeni 48 testin hepsi uyarlanmış tabanda düşer: 1710a1ae'ye testler ve eksik API'leri boş ya da 0 döndüren stub'lar eklendi. 47'si bir assertion'da düşer. Biri (`histories_weigh_at_least_what_they_hold`) kendi assertion'ına varmadan, tabanda adlı dünya parçası olmadığı için yardımcıda panikler. Çoğu, tabanda kayıt tutulmadığı için ön koşulda düşer. Bu, testlerin özellik olmadan geçmediğini gösterir; tabanda 48 ayrı kusur olduğunu göstermez (`proof8/base-fail-round8-scope.txt`).

Release, ikililer son koddan (d767df18) sabit, dönüşümlü 5 tur. Her koşu ancak 1 dakikalık yük 3'ün altındayken başladı; yük ve en meşgul süreçler her koşudan önce kayıtlıdır (`memory/ab-idle5/order.log`). Ortanca ms:

| Ölçüm | Temel 1710a1ae | Bu aşama | Bütçe |
|---|---:|---:|---|
| Seçim | 13,09–15,25 | 13,15–13,43 | ≤16, geçiyor |
| Property kaydı | 77,66–78,80 | 59,63–60,56 | ≤50, açık |
| Yeniden açma | 357,86–363,96 | 349,91–356,71 | ≤100, açık |

İzlemeli koşuda (son kod, 400 tur) şunlar ölçüldü:
- **Kayıtlar ve oda.** Kayıtlar sığdırmadan önce en çok 80,4 MB, oda 1,6–57,7 MB. Bir şey tutarken yapılan 10.542 sığdırmanın 41'i kayıt bıraktı.
- **Sayfa ziyaretleri.** İz döngüsü toolbar, properties-panel ve editor-workspace sayfalarını gezer. Her ziyarette motorun odası 57,7'den 43,2–45,6 MB'a iniyor ve kayıtlar ~62'den ~39 MB'a budanıyor; ardından editor-workspace kökü baştan açılıyor. İz, hangi anahtarın bırakıldığını yazmıyor ve aynı kök için yerinde takipler de var. Bu yüzden baştan açılışın nedeni kesinleşmedi. Bu döngü kabul testinin döngüsünden de farklıdır.
- **Tekil değer tartımı.** 51 kez çalıştı: ortanca 0,93 ms, 24'ü 1 ms'yi aştı, en çok 8,6 ms.
- **Yerinde güncelleme.** 870 takibin hepsi yerinde oldu; ortanca 1,80 ms.

**Uzun oturum.** 1600 kayıt (200'ü yeni değer, gerisi iki değer sırayla), 160 seçim ve 32 kez üç sayfa ziyareti; yük kapılı, iki koşu (`memory/ab-idle5/`). Kayıt ortancası sayan ayırıcı olmayan koşulardan alındı. Canlı yığın, sayan ayırıcılı koşularda ölçüldü: ayırıcının thread'e verdiği ve geri aldığı istenen baytların farkı. Bu, işletim sisteminin fiziksel sayfalarını ölçmez. Ayırıcı yalnız ölçüm ikilisine eklendi, commit edilmedi.

| | Temel | Bu aşama |
|---|---:|---:|
| Kayıt ortancası | 66,06 / 66,23 ms | 46,47 / 46,26 ms |
| Canlı yığın, açılış | 174,1 MiB | 206,6 MiB |
| Canlı yığın, 400–1000. tur | 279,4–279,5 MiB | 318,7–320,2 MiB |
| Canlı yığın, 1050–1600. tur | 280,4 MiB | 319,6–321,2 MiB |
| Canlı yığın, 1600. tur | 280,4 MiB | 319,6 MiB |

- **Ölçülen son bölümde yükselen eğilim yok.** İki koşu da aynı değerleri verdi. Bu aşamanın eğrisi tam düz değil: 50 turda bir alınan değerler, aralarında 1,5 MiB olan iki değer arasında gidip geliyor. İki sürümde de 1050. turda ortak bir ~0,9 MiB'lık adım var.
- **Fark gerçek ama kaynağı ölçülmedi.** 1600. turda ~39,2 MiB'lık fark gerçek bir canlı ayırma farkıdır; 32,5 MiB'ı açılışta zaten var. İzde kayıtların oturum sonundaki tartısı 56,4 MB'tır, yani bir üst sınır. Fark bu sınırın içinde kalıyor, ama hangi parçadan geldiğini bu ölçüm göstermiyor.
- **Ayak izi ayrı bir ölçüdür.** Uzun oturumların sonunda fiziksel ayak izi temelde 325–333 MiB, bu aşamada 338–343 MiB; tepe 352–359'a karşı 357–358 MiB. Ayak izi canlı yığınla aynı şeyi ölçmüyor ve koşudan koşuya salınıyor; önceki bir koşuda 470 MiB'a vardı.
- **İddianın sınırı.** Ölçüm 1600 işlemle sınırlıdır; toplam App belleğinin süresiz sınırlı kaldığı buradan çıkmaz. Mekanizma ve testlerle kanıtlanan, kayıtların odayla sınırlı olduğudur.

Tartı ile ölçülen bellek ayrıdır. Fiziksel ayak izi macOS `footprint` ile alındı; `ps` RSS'i serbest bırakılan sayfaları da saydığı için kullanılmadı. Son kodla, her senaryo ayrı süreçte (`memory/ab-idle5/core-memory-v7.log`):
- **128 MiB okunmayan scope, oda 1 MiB.** Sığdırmadan sonra metinleri tutan kalmadı; yeniden 128 MiB ayırınca ayak izi büyümedi. Sığdırılmasa 112 MiB büyüyor.
- **1000 child, 8 kayıt.** Tartı 27,6 MiB, ayak izi büyümesi 22 MiB. Bırakılınca yerlerine açılan 8 kayıt ayak izini büyütmedi.
- **200 uzun ifade, 8 kayıt.** Tartı 7,1 MiB, ayak izi büyümesi 4,3 MiB.
- **2000 "one"/"two" kaydı.** Tartı bütün tartının 1,00–1,23 katı arasında; hiç yeniden açma yok; ayak izi 500. adımdan sonra büyümüyor.

**Kayıt ~78 → ~60 ms (≤50 açık), seçim bütçe içinde, yeniden açma ~355 ms (≤100 açık).** Son kodun profilleri (`memory/prof7/`, macOS `sample`, 15 sn) kalan işin nerede olduğunu gösteriyor. Her pay, `Engine::send`'in örneklerine oranla, alt çağrılarıyla birlikte verilmiştir. Paylar örtüşür, toplanamaz:
- **Kayıt döngüsü.** Döngü yazma ve ek kareleri de içerir; profilde Enter karesinin ortancası 65,77 ms. Kabul koşusunun 60 ms'siyle karıştırılmamalı. Her komutun tam paket denetimi (`check::checked`) örneklerin %27'si. Döngünün bir turu ortalama ~77 ms sürdüğüne göre denetim kayıt başına kabaca ~20 ms eder. Bu doğrudan bir ölçüm değil, kaba bir tahmindir. Öbür paylar: tasarımın liste işlevleri (`collection`) %52, kare çizimi %16, canvas çizimi %5.
- **Yeniden açma döngüsü.** Property satırı sayfası ile çalışma alanı arasında gidip gelir; ortancası 231 ms. Kabul testi ise bunu oturumda bir kez, daha önceki adımlardan sonra ölçer (~355 ms). Paylar: tasarımın türetilmiş listeleri (`collection`) %55; App'in kendi şeylerinin mount/unmount'u (`reconcile_children`) %27; canvas'ta bir ağacın baştan açılması (`canvas::open` ve mount'u) %21. Bu açılışların neden kayıttan gelmediği ölçülmedi.

## 13 Ekim — Seçim bütçesi paylı

Önceki aşamadan sonra seçim 16 ms çevresinde kaldı; profil, kare başına bütün Thing'leri gezen sabit işleri ve tasarımın büyük listelerdeki ad aramalarını gösterdi.

- **Semantics**, adı içerik metninden gelemeyen ve okumaları, olguları, yeri ve sınırları değişmeyen düğümü yeniden kurmaz. Kardeş sırası, okuma sırası yazılmadıkça layout'unkidir; kopyalanmaz.
- **`$ad` araması** her katmanın bildirimlerini tek tek karşılaştırmaz: program kurulurken her katman adlarını aynı öncelikle (parametre, local, derived, data source) indeksler.
- **Listeleme** her Thing'in adlarını kopyalamaz; ad haritaları ve sıralı olması gerekmeyen motor tabloları (record indeksi, alan izleri, çizim kimlikleri, odak gözlemi) sırasız hızlı hash tablosu kullanır. Çıktıya sırası yansıyan tablolar değişmedi.

Üç yeni test gerçek temel sürümde assertion ile başarısız: listeleme 5 Thing'in adını kopyaladı (beklenen 0), 200 ek bildirimle arama 201 bildirim gezdi (beklenen 1), sırası değişmeyen kardeşler kopyalandı (5, beklenen 2). Dört bağımsız inceleyici önceki üç aşamada sekiz hata türüne göre somut bulgu bırakmadı.

Makine yükü 7–11, swap yoğun; dönüşümlü koşu, ortanca ms:

| Ölçüm | Temel | Önceki aşama | Bu aşama |
|---|---:|---:|---:|
| Seçim (≤16) | 25,64 / 26,36 / 25,95 | 17,74 / 15,97 / 17,42 | 14,32 / 14,04 / 14,12 |
| Property kaydı (≤50) | 88,14 / 91,08 | 94,21 / 86,43 | 83,22 / 86,07 |
| Yeniden açma (≤100) | 441,23 / 444,19 | 412,11 / 462,17 | 415,44 / 423,39 |
| İşaretçi hareketi | 70,40 / 82,02 | 43,49 / 43,04 | 43,19 / 43,44 |
| Panelde wheel | 69,48 / 93,09 | 45,06 / 44,20 | 38,62 / 41,62 |

**Seçim bütçesi ~2 ms payla geçiyor; kayıt ve yeniden açma açık.** Kayıtta kalan iş: her komutta tam paket denetimi (~%17), açık sayfanın baştan `expand`'i (~%21) ve tasarımın bütün düğümler üzerindeki listeleri (~%33). Yeniden açmada aynı `expand` ve ~13.600 Thing'in kurulup dizilmesi var. İkisi de artımlı denetim, artımlı `expand` ve yol haritasının maddeleşme adımlarını ister; kare içi iyileştirmeler bu bütçeleri kapatmaz.

## 13 Ekim — Ortak sabit maliyetler

İlk aşamadan sonra seçim karesinin profili çizim, semantics ve id indeksini öne çıkardı; kayıt ve yeniden açmada graph ve değer karşılaştırmaları göründü.

- **Id indeksi** yalnız id taşıyabilen Thing'ler mount/unmount olunca, kalan kopyaların sırası değişince veya hedef yığını değişince yeniden kurulur. Id'siz satırların gelip gitmesi onu artık baştan kurmaz. Yığına giren ekran kendi id'lerini hemen bulur; eskiden ancak başka bir yapı değişikliğinden sonra buluyordu.
- **Graph**, projection tutmayan node'lar için yan tabloya hiç dokunmaz.
- **Record eşitliği** aynı sırada kurulmuş anahtarları yerinde karşılaştırır; kalanlar eski aramayla bakılır.
- **Çizim**, bildirim almayan Thing'in son çizimde okuduğu leaf değerlerini yeniden kullanır; runtime değişince her kayıt yeniden doğrulanır. Kardeş sırası layout'un tuttuğu sıradan gelir, z farkı varsa kararlı sıralanır.
- **Semantics**, layout'un görünürlük geçişinde hesapladığı viewport sınırlarını kullanır; okuma ağacı değiştirince bu önbellek geçersizdir.
- Layout ve semantics'in sürüm kısa yolu yalnız aynı runtime için geçerlidir: farklı runtime'ların sayaçları birbirine bir şey söylemez.

Her değişiklik için yeni test gerçek temel sürümde assertion ile başarısız (6 id indeksi yeniden kurulumu, 62 tablo erişimi, 40 anahtar araması, 330 boya okuması, yeniden hesaplanan sınırlar, aynı sürümde eski genişlik, yığındaki ekranın boş araması). Codex'in salt-okuma incelemesinin bulguları (runtime değişiminde boya kaydı, aynı sürümlü runtime, kimliksiz sahne, geçiş bütçesinden sonra stil) testle doğrulanıp düzeltildi; gereksiz kalan semantics era kontrolü kaldırıldı.

Makine yükü 9–12 iken üç dönüşümlü koşu, ortanca ms (s7'nin son hali bu yükte ölçülemedi; yük 25–75 iken en düşük seçim 15,5–15,9 ms):

| Ölçüm | Temel | Aşama |
|---|---:|---:|
| Seçim (≤16) | 25,49 / 25,74 / 26,55 | 15,65 / 15,80 / 16,05 |
| Property kaydı (≤50) | 89,85 / 91,55 / 89,48 | 82,67 / 84,22 / 83,39 |
| Yeniden açma (≤100) | 409,75 / 410,51 / 406,24 | 375,98 / 386,45 / 376,57 |
| İşaretçi hareketi | 67,61 / 66,83 / 64,86 | 43,45 / 42,31 / 43,70 |
| Panelde wheel | 65,55 / 67,99 / 66,96 | 45,07 / 43,49 / 44,09 |

**Seçim bütçenin sınırında; kayıt ve yeniden açma açık.** Kayıtta kalan iş belge `expand`'i (~18 ms), her komutta tam paket denetimi (~13 ms) ve tasarımın büyük listeler üzerindeki ifadeleridir. Yeniden açma, ekran dışındaki binlerce Thing'in kurulmasıdır; yol haritasının maddeleşme adımlarını gerektirir.

## 13 Ekim — Kare işi değişenle orantılı

Seçim karesinin profili, sürenin yarısından fazlasının değişmeyen Thing'leri yoklamaya gittiğini gösterdi: layout her geçişte bütün Thing'lerin okuduğu node'ları tek tek kontrol ediyor, semantics aynısını tekrarlıyor, `lifecycle.layout` dağıtımı bütün ağacı dolaşıyordu.

- Reaktif graph, bir tüketicinin okuduğu node'lar bayatlayınca, yazılınca veya silinince sahibi olan Thing'i bildirir. Layout ve semantics yalnız bildirilen Thing'lerin okumasını kesin kontrolle doğrular. Bildirim kutusu tüketicinindir; runtime yalnız zayıf referans tutar, runtime taşınınca alıcıları da taşınır. Core'da global sayaç yoktur.
- Listeleme aynıyken bir geçiş yalnız bildirilen, her geçişte okunan (scroller, düzenlenen input) ve ebeveynden aktarılan değeri değişen alt ağaçları okur. Görünüm değişince, bir düğüm ağaçtan düşünce veya liste değişince tam geçiş yapılır.
- `events.listen` olmayan pakette `lifecycle.layout` yalnız handler'ı olan Thing'lere, `pre_order` sırasıyla gider.
- Geçişin bekleyen layout stilleri girdilerden ayrıldı; girdi 848 bayttan küçüldü.

Her adımda bildirimli ve tam kontrollü iki pipeline'ın stil, sınır, olgu, Frame, hit ve diagnostic sonuçları eşit. Sekiz yeni test gerçek temel sürümde kaynak assertion'ında başarısız (tıklama başına 72 kontrol, sessiz layout'ta 6–18 okuma, tuş başına 30 ziyaret). Codex'in salt-okuma incelemesi altı kenar durumu buldu (iki pipeline, ölü kayıt, global sayaç, runtime takası, listen adayı, boşalan metin); her biri testle doğrulanıp düzeltildi.

Aynı App, release, makine yükü 6–15 iken üç dönüşümlü koşu, ortanca ms:

| Ölçüm | Temel | Aşama |
|---|---:|---:|
| Seçim (≤16) | 26,08 / 26,20 / 26,07 | 20,71 / 20,90 / 20,25 |
| Property kaydı (≤50) | 90,56 / 90,82 / 90,55 | 86,43 / 86,39 / 86,74 |
| Yeniden açma (≤100) | 410,88 / 406,42 / 512,54 | 409,49 / 387,50 / 386,62 |
| İşaretçi hareketi | 67,88 / 66,20 / 66,28 | 51,96 / 46,77 / 50,97 |
| Panelde wheel | 67,66 / 67,60 / 75,82 | 62,86 / 52,96 / 56,60 |

**Üç bütçe hâlâ aşılıyor.** Seçimde kalan büyük işler çizim, semantics, id indeksi ve tasarımın binlerce öğe üzerindeki `find` ifadeleridir.

## 13 Ekim — Web yükleme ve sunum zinciri

Canlı Run incelemesinde boşta sürekli çizim bulunmadı: kaydırma ve geçişler durunca tick, vsync ve yeni Frame duruyor. Kaydırmada maliyet, CPU çizimi ile değişen piksellerin worker'dan sayfaya taşınmasında. Destekleyen tarayıcılarda genel web shell görünür yüzeyin sahipliğini worker'a verir; RGBA baytları Wasm belleğinden doğrudan o yüzeye yazılır. Diğer tarayıcılar mevcut parça aktarımını korur. Worker desteği yüzey devredilmeden önce sınanır. Engine mesajları, input onayları ve kare sırası değişmez.

Yayımlanmış `desen/run-site@1.1.1`, aynı temel Wasm ve 1440×900 / yoğunluk 2 ile iki ters sırada 80 kaydırma adımı karşılaştırıldı:

| Tarayıcıdaki adım | Eski parça aktarımı | Worker yüzeyi |
|---|---:|---:|
| Ortanca | 17,2 / 17,2 ms | 11,0 / 15,3 ms |
| p90 | 22,3 / 21,5 ms | 13,5 / 17,5 ms |

Her koşuda 80 input onayı, 80 değişen kare ve 208.139.108 hasarlı piksel aynı. Son RGBA ve bütün çıktıların SHA-256 değerleri eşit. Bunlar ekran FPS garantisi veya App seçim/kayıt bütçesi kabulü değildir. Daha yavaş çıkan ara bitmap aktarımı çıkarıldı. CPU çizicide sabit renk span'ının kaynak alfa hesabı piksel başına tekrarlanmaz; bütün alfa/coverage çiftleri aynı RGBA sonucunu verir. Kaynak ölçekleme işi genel testte 83 → 3 oldu.

Eski raster yeni pencereye esnetilmez. Gözlenen CSS ölçüsü ve o kareye ait piksel oranı birlikte kullanılır; pencere ve DPR değişimi gerçek tarayıcıda kontrol edilir. Wasm indirme/derleme ile worker yükleme paraleldir. JS ve Wasm tek içerik özetiyle adreslenir ve değişmez önbelleğe girer; tasarım ve binding'ler güncelliğini korur.

İlk ziyarette runtime'ın yaklaşık 6,5 MB sıkıştırılmış indirmesi hâlâ bir ağ maliyetidir. Bu aşama font kapsamını azaltmaz ve sunucuda ilk görünür HTML'i üretmez; bunlar [web.md](web.md) içindeki ayrı mimari adımlardır. Ana klasörde korunan, kabul edilmemiş core denemeleri bu aşamaya dahil değildir. Yukarıdaki web ölçümleri alttaki açık üç App hız bütçesini kapatmaz.

Claude'nin yeni incelemesindeki üç tekrar işi gerçek temel sürümde başarısız olan testlerle doğrulandı: parçalı hasarın opaklık kanıtı gereksiz alfa kopyasını kaldırır; dönüşüm ve güvenli çizim sınırları kare başına bir kez hazırlanır; CLI aynı gerçek kaynak byte'ları için doğrulanmış paketi kullanır. Örnek iş sayımları sırasıyla **768 → 0 byte**, **884 → 68 parça çağrısı**, **6 → 1 checker çağrısı**; piksel ve diagnostic sonuçları aynıdır.

Beta13 canlı Run'da 1280×720 / yoğunluk 2 ile 16 ısınma ve 80 gerçek wheel inputu kontrol edildi: 80 onay, 92 kare, sıfır diagnostic ve 156.762.582 hasarlı piksel. Worker çizimi ve sunumunu içeren adım ortancası **5,5 ms**, p90 **6,3 ms**; eski canlı ölçümde **8,2 / 9,1 ms** idi. Eski ölçümde başka bir kabul testi çalışıyordu; bu iki kayıt kontrollü hız kıyası veya fiziksel FPS garantisi değildir. Önbelleği kapalı ilk ziyarette 6,5 MB indirme hâlâ yaklaşık iki saniye sürdü; önbellekli ayrı yüklemede ilk kare 316,7 ms'de geldi. İlk ziyaret gecikmesi açık kalır. Kanıtlar `target/web-lifecycle-measure/` altında saklanır.

## 11–13 Ekim — Güncel App kabulü

**Üç hız bütçesi açık.** Güncel 34 dosyalı `r1175` App, 13.622 mantıksal Thing içeriyor. Tam kapıdan sonra `d42f2a08` release binary aynı test gövdeleriyle bir kez ölçüldü:

| Ölçüm | Son korunan kod | Değişmeyen sınır |
|---|---:|---:|
| Seçim ortancası | 25,70 ms | 16 ms |
| Property kaydı ortancası | 88,29 ms | 50 ms |
| Yeniden açma | 406,29 ms | 100 ms |

Üç hız kapısı da başarısız. Bütün ön davranış kontrolleri geçti; ortanca, min/max ve sıçramaları içeren ham çıktılar saklanıyor. 12 Ekim'de tamamlanmayan tam kapı, test sürücüsündeki gereksiz kaydırmalar giderildikten sonra 13 Ekim'de `d42f2a08` üzerinde bütünüyle geçti: **`check: ok`**, 1.318 debug core testi, bütün release workspace, üç self-rebuild ve web/CLI kontrolleri. Gerçek macOS pencere smoke testi de geçti. Beta13 aynı doğrulanmış kaynak ve Wasm ile canlıya verildi; beta12 geri dönüş için korundu. Üç public runtime'ın byte ve cache doğrulamaları geçti; hesaptaki dört projenin kimliği ve revizyonu korundu. Bu doğruluk ve teslimat kabulü, hız bütçelerinin kabulü değildir. Alttaki eski 32 dosyalı App ölçümleri güncel tasarımın kabulü değildir.

### Korunan değişiklikler

- İfade değerlendirmesinde gereksiz geçici listeler ve değişmeyen dönüşüm çıktıları kaldırıldı. Kayıt oluşturucu bilinen alan sayısı için belleği baştan ayırır. Değerlendirme sırası, adım bütçesi ve hatalar korunur.
- Daha önce başarıyla hesaplanmış reaktif okuyucu, okuduğu güvenli record alanlarını ve map key'lerini izler. İlk okuma, hata sonrası tekrar ve runtime referansı içeren değerler bütün kaydı izler. Tekrar öğesi alias'ı da aynı genel graph cell'e bağlıdır; remount ve rollback olağan yoldadır.
- Scene, çözümlenmiş property düğümünü mount kuşağı ve presence bağımlılığıyla yeniden kullanır. CPU çizicinin bütün alanı yazacak `fill` işlemi önce aynı alanı sıfırlamaz; olağan reset korunur.
- Belge komutları değişmeyen DSL dosyalarının Value/AST kimliğini korur. Dosya sırası, normalizasyon, compaction ve çapraz dosya ad değişiklikleri kontrol edilir. Paylaşım writer'ın aynı kökü ve mevcut dört girişli önbelleğin ömrüyle sınırlıdır; bilinmeyen/kopyalanmış girdiler tam yolu kullanır. Checker, canonical byte maliyeti, taze `expand`, callback'ler ve mantıksal mount korunur.
- Layers ara kayıtları tam kaynak ağacı yerine yalnız panelin okuduğu alanları taşır; Inspector tam kaynağı okur. Sıra, tekrar eden kimlikler, instance altları ve varyantlar korunur. Bu App değişikliği arayüzden 24 işlemle kuruldu, gerçek Save akışıyla `r1175` kaydedildi; kaynak ve revizyon aynıdır.
- Bakım, kirlenen fiziksel parent'lara giden yolları dolaşır; temiz alt ağaçlarda child uzlaştırması yapmaz. Güncel çocuk sırası, yeni mount'lar, lifecycle, watcher ve rollback davranışları korunur. Genel kaynak testinde tek parent değişikliğinin ziyaret sayısı **206 → 1** oldu; aynı testin davranış karşılaştırmaları iki yolda da geçti.
- Composite ve spread property kaynakları, başarılı sıcak okumada yalnız tüketilen alanı izler. Başarısız dönüşüm bütün kayda bağlı kalır; sonraki değişiklikte hata yeniden bildirilir. Kaynağın değerlendirmesi aynı kalırken ilgisiz leaf hesabı kalkar: genel testte **2 → 1**. İlk okuma, runtime referansları, öncelik ve adım maliyetleri korunur.
- Belge komutları, zaten canonical olan girdinin değişmeyen dosyalarını yeniden normalleştirmez; ağaç yapısı aynıysa arena yeniden kurulmaz. Yeni veya belirsiz dosyalar tam yolu kullanır. Başlangıç girdisinin tam denetimi, alan sırası, ad değişiklikleri, checker ve byte/adım maliyetleri korunur. Genel testte normalleştirilen değer sayısı **8 → 2**, yeniden kurulan ağaç sayısı **4 → 0** oldu.
- Canvas ağacının salt okunur dolaşımı Slot/Copy ve çocuk listelerini ödünç alır. Her kopya için bütün kardeş listesini kopyalayan karesel iş kalkar; property hesabı ve çıktı kurulumu aynı sırada sürer. 1.450 occurrence içeren genel testte kopyalanan kardeş/parametre/çocuk kimlikleri **10.460/504/945 → 0/0/0** oldu.

Yeni kaynak tüketimi testleri kendi gerçek temel sürümlerinde önce davranış kontrollerini geçip son kaynak assertion'ında başarısız oldu. Korunan dosya paylaşımı, tek App kıyasında kayıt süresini **94,01 → 89,93 ms** azalttı; seçim **27,29 → 26,77 ms**, yeniden açma **405,82 → 406,73 ms** oldu. Küçük kazanç, bütçelerin kapandığı anlamına gelmez. Kanıtlar: `target/file-snapshots/outcome.json`, `target/layers-metadata-authoring/before-after-outcome.json` ve `target/oct11-general-performance/`.

Bakım değişikliğinin tek gerçek App kıyası: seçim **27,01 → 24,90 ms**, kayıt **91,19 → 91,41 ms**, yeniden açma **410,21 → 400,76 ms**. Mantıksal Thing sayıları ve test gövdeleri aynı kaldı. Bu tek çift tutarlılık kanıtı değildir; kayıt ve yeniden açmanın ana maliyeti kapanmadı. Kaynak, davranış, temel sürüm ve release makbuzları: `target/dirty-parent-maintenance/validation-v2/outcome.json`.

Property kaynaklarının alan takibiyle tek App kıyası: seçim **25,32 → 25,21 ms**, kayıt **93,21 → 90,55 ms**, yeniden açma **406,91 → 406,40 ms**. Geniş hız kazancı kanıtlanmadı; genel bağımlılık doğruluğu ve iş sayımı nedeniyle küçük değişiklik korundu. Üç bütçe hâlâ başarısız; eski kayıttaki 627,95 ms sıçrama dahil bütün örnekler saklandı. Kanıt: `target/assigned-field-reads/outcome.json`.

Artımlı belge işleminin tek App kıyası: seçim **24,68 → 24,68 ms**, kayıt **89,71 → 85,88 ms**, yeniden açma **400,54 → 395,84 ms**. Bu tek çift tutarlılık kanıtı değildir. Tam yolla karşılaştırma taşıma, silme, çapraz dosya ad değişikliği, atomik komutlar, draft/refusal ve bilinmeyen girdilerde aynı sonucu verdi. Aynı test gerçek `94c9515` temelinde bütün davranış kontrollerini geçip son iş sayımı assertion'ında başarısız oldu. App, test gövdeleri ve 13.622 Thing sayısı sabit; bütün çıktılar saklandı. Harness her tekil örneği yazmaz. Kanıt: `target/incremental-editor/outcome.json`.

Ödünç Canvas dolaşımının tek App kıyası: seçim **24,72 → 24,78 ms**, kayıt **86,25 → 85,73 ms**, yeniden açma **395,43 → 398,74 ms**. Belirgin App kazancı gösterilmedi; bu tek çift regresyon veya tutarlılık kanıtı değildir. Düzeltme, yeni önbellek veya kalıcı alan eklemeden kanıtlanmış karesel kopyalamayı kaldırdığı için korundu. Aynı test gerçek `36fb3c3` temelinde bütün değer, UID, mounted, dependency, diagnostic ve sıra kontrollerini geçip yalnız son kaynak assertion'ında başarısız oldu. Kanıt: `target/borrowed-canvas-tree/outcome.json`.

### Çıkarılan denemeler

Gerçek App'e net kazanç taşımayan adaylar üründe bırakılmadı. Her kıyas tek kez yapıldı; kurtarma ölçümü veya gevşetilmiş sınır yok:

| Deneme | Seçim / kayıt / yeniden açma, ms | Sonuç |
|---|---|---|
| Scene değişim kuyruğu | 26,88/94,51/405,71 → 41,24/92,81/440,88 | Çıkarıldı |
| İlk başarılı okumadan alan takibi | 27,73/94,83/407,11 → 28,21/94,83/441,02 | Çıkarıldı |
| Küçük graph kenarını inline saklama | 27,09/90,14/405,76 → 27,36/89,28/400,18 | Net App kazancı kanıtlanmadı; düğüm başına +8 bayt nedeniyle çıkarıldı |
| Sabit metin ayarı dönüşümlerini paylaşma | 24,71/86,53/401,12 → 24,87/86,45/396,54 | Ek depolamayı haklı çıkaran App kazancı gösterilmedi; çıkarıldı |

Inline denemesinin bin öğeli genel fixture'ında 5.000 heap ayırma kaldırıldı; bu, App'teki dağılım veya hız kazancı değildir. İlk üç adayın davranış testleri ve bağımsız incelemesi geçti, fakat hız sınırları geçmedi. Önceki graph projection ve `expand` sonucu paylaşımı denemeleri de daha yavaş çıktığı için tamamen çıkarılmıştı. Kaynaklar hash düzeyinde geri doğrulandı. Ham sonuçlar ve kaldırma makbuzları `target/scene-frontier/`, `target/first-field-reads/`, `target/inline-graph-edges/` ve ortak performans klasöründedir.

Metin denemesinin genel testi, aynı yaşayan Pipeline üzerinde bind, dinamik alanlar, hata, yeniden mount ve metin bağlamını korudu; gerçek temel sürüm yalnız son dönüşüm sayımı kontrolünde başarısız oldu (**1.408 → 11**). Adayın 1.313 core testi ve bağımsız incelemesi geçti. Ancak Program başına 32 bayt, indeks slotu başına 8 bayt ve kullanılan Def planı başına 280 bayt ek depolama, tek App kıyasındaki küçük farkla gerekçelenemedi. Dokuz kaynak/test dosyası `4205100` ile birebir geri doğrulandı. Kanıt: `target/typed-text-inputs/outcome.json`.

### Son tanı ve sıradaki iş

Aynı App'in pahalı karesindeki çağrı adresleri, işletim sistemi örneklerinden ayrıldı. Bu izler kabul süresi veya kesin faz süresi değildir:

- Sıcak property kaydında 1.599 örnek: bellek ayırma/bırakma %19,64; karşılaştırma/kayıt arama %15,38; kontrol/parse/format/hash %13,01; ifade/koleksiyon çıktısı %12,82; Env/Graph %10,51; diğer işler %28,64.
- Yeniden açma tick'inde 326 örnek: task/veri akışı %45,1; Scene girdileri %18,7; semantics %9,5; diğer frame işleri %9,5; çizim hazırlığı %6,7; layout sonrası reaktif işler %5,2; layout solver %4,3; CPU çizici %0,9. Örtüşen mount ve `expand` alt ağaçları bu paylara ayrıca eklenmez.

Hesap oluşturma ve dosya sistemi fixture'ı yeniden açma timer'ından öncedir; yaklaşık 400 ms bu fixture'a atfedilmez. Temiz dalların bakım maliyeti azaltıldı; kalan büyük maliyet reaktif veri akışı ve gerçek kurulumdur. Sonraki iyileştirme bu işlerin ortak kaynağına odaklanmalı; gerçek yeni nesneler ve callback'ler atlanmayacak.

`21906d08` kaynak kopyasındaki ayrı tanı, yalnız ilk ölçülen kayıt ve yeniden açma tick'inde temiz slot/copy ve watcher taramalarını çakışmayan sürelerle ölçtü: %0,25 ve %0,24. Bu taramalar ana hedef değildir. `collect` içindeki eager girdi/release işi kayıtta 25,44 ms, yeniden açmada 129,95 ms; yeniden açmanın Scene girdi okuması 77,49 ms tuttu. Eager sınırı değerlendirme, girdi değişimini uygulama ve release işlerini birlikte kapsar. Tanı araçlarının maliyeti bu sürelerde vardır; bunlar kabul ölçümü değildir. Henüz ayrıştırılmamış süreler bir nedene atfedilmedi. Kaynak ve gözlem makbuzları: `target/checkpoint-scan-diagnostic/summary.json`.

`36fb3c3` üzerindeki tek ayrı tanıda değişken adının lexical hedefini bulma, kayıtta 2,50 ms (%2,90), yeniden açmada 16,61 ms (%4,05) tuttu. Süreler observer maliyetini içerir; boş probe kalibrasyonu gerçek maliyet düzeltmesi değildir ve çıkarılmadı. Bu küçük pay nedeniyle bağlama planı optimizasyonu başlatılmadı. Ürün kodu değişmedi; kabul ölçümü değildir. Kanıt: `target/lexical-resolve-diagnostic/outcome.json`.

Aynı temel üzerindeki tek geniş faz tanısı, ilk kaydın 84,54 ms ve yeniden açma tick'inin 397,91 ms içindeki örtüşmeyen işleri ayırdı:

| Tanı bölgesi | Kayıt | Yeniden açma |
|---|---:|---:|
| Source ve Mounted girdileri | 25,55 ms | 77,90 ms |
| Canvas değerlendirme, derleme ve tree | 21,83 ms | 60,22 ms |
| Checker | 17,71 ms | 0 ms |
| Scene, yerleşim, readout, semantics ve paint | 9,17 ms | 184,07 ms |
| Bakımın kendi işleri | 1,16 ms | 52,15 ms |
| CPU renderer | 0,72 ms | 3,10 ms |

Bu tanı kabul ölçümü değildir; geniş bölgelerin kendi içindeki alt nedenleri tek başına kanıtlamaz. Source/bakım süreleri saf VM süresi değildir. CPU renderer bu izde baskın çıkmadı. Buradan seçilen karesel Canvas dolaşımı yukarıdaki aşamada düzeltildi; bütün tree süresinin kazanıldığı ileri sürülmez. Kanıt: `target/critical-path-diagnostic/outcome.json`.

Son tanılarda, yeniden açmanın item/index/key/decode işi toplam 2,17 ms; Source okumasının kendi süresi 77,83 ms, kopya karşılaştırması 0,056 ms tuttu. Kayıtta Source okumasının kendi süresi 20,86 ms, karşılaştırma 0,003 ms oldu. Source okumasındaki 22 yeniden hesaplamanın 20’si derived, ikisi Source; Param hesaplaması yok. Yeniden açmanın 40.185 yeniden hesaplaması ilk kurulumu da içerir; tek başına gereksiz tekrar ölçüsü değildir. Dönüşüm ve eşitlik ziyaretleri de sayıldı; sayılar bunların bütçe aşımına neden olduğunu kanıtlamaz. Kurucu 12 Ekim'de kalan teslimlerin bitirilmesini ve sürecin raporla sonlandırılmasını istedi. Ajan yeni tanı denemelerini durdurup Demo ve yayın teslimine döndü; bu teknik seçim kurucunun hız bütçelerinden vazgeçtiği anlamına gelmez. Tanı süreleri ölçüm aracının maliyetini içerir, kabul kanıtı değildir. Kanıtlar: `target/structural-source-diagnostic/outcome.json`, `target/source-pull-diagnostic/outcome.json`, `target/source-eval-work-diagnostic/outcome.json`.

Eski 1.148,58 ms property kaydı ve 223,19 ms seçim sıçramaları da saklanır; nedenleri kapanmış sayılmaz. Ham izler: `retained-r1175-os-sample-20261011T195404Z/` ve `snapshot-reopen-os-sample-20261011T204238Z/`.

## 10 Ekim — Değişmeyen girdilerin tekrar işlenmesi

Ortak runtime, aynı kaynak kuşağındaki değişmez Source listesinin indeksini ve kopya taramasını yeniden yapmaz. Gerçek liste değişikliği, yeniden mount ve rollback olağan denetimi korur. Scene okuyucusu değeri çözümlerken bağımlılık gerekip gerekmediğini de belirler; değişmez girdiler için geçici kayıt ekleyip silme kalkar. Dinamik ve hatalı okumalar izlenir. Yeni genel odak desteği, etkin odak verileri veya ağaç değişmedikçe aynı haritaları yeniden kurmaz; kayıp, geri dönüş, istek ve IME işlemleri sürer. Üç iş sayımı regresyonu kendi temel sürümlerinde gerçek assertion hatası verdi.

Hareket ölçüm aracı, boş başlayan App'te gerçek Open project eylemiyle kaynak paketini açar ve seçili koşulda Properties'i doğrular. Tarayıcı sunumu ayrı araçla Worker dönüşü, input onayı ve piksel aktarımı olarak ölçülür; bu sayılar fiziksel ekran FPS garantisi değildir. Bütün örnekler ve sıçramalar tutulur. Önceki tarihli sonuçlar kendi sürümlerine aittir.

Son release koşusu, derlemeler ve diğer ölçümler durduktan sonra:

| Ölçüm | Güncel | Mevcut sınır |
|---|---:|---:|
| Seçim ortancası | 13,47 ms | 16 ms |
| Property kaydı ortancası | 36,64 ms | 50 ms |
| Yeniden açma | 8,83 ms | 100 ms |
| İlk Properties paneli | 36,98 ms | Ayrı ilk işlem eşiği yok |
| İlk Thing ekleme | 58,56 ms | Ayrı ilk işlem eşiği yok |
| Native pan / zoom, yoğunluk 2, ortanca | 12,84 / 12,19 ms | Hareket hedefi 16 ms |
| WASM pan / zoom, yoğunluk 2, ortanca | 15,42 / 15,08 ms | Hareket hedefi 16 ms |

Native pan/zoom p95’i 14,72/14,36 ms; WASM p95’i 19,21/17,18 ms. Aynı App paketiyle sırayla ölçülen `bd69eb5` temelinin WASM ortancası 14,34/14,88 ms, p95’i 16,72/16,87 ms idi; temel genel odak desteğini içermiyordu. Yeni yeteneklerle bütün hareket karelerinin hızlandığı söylenemez. Tarayıcıdaki ayrı 96 girdili koşuda Worker dönüşü ortancası temel/güncel 18,1/19,2 ms, input onayı 34,1/35,9 ms, piksel aktarımı 0,4/0,3 ms çıktı. Bunlar aktarımın tek başına gecikmeyi açıklamadığını gösterir.

**Mevcut üç hız kapısı geçti; bütçeler değişmedi. İlk panelin gerçek kurulum maliyeti, büyük liste/maddeleşme yol haritası ve nadir sıçramanın nedeni açıktır.** İlk temel WASM koşusunda 122,55 ms sıçrama vardı; sonraki izde tekrarlanmadı ve nedeni kanıtlanmadı. Son koşularda da 16 ms üstü örnekler vardır; performans bütünüyle kapanmış sayılmaz. Ham ölçümler `target/oct10-performance/` altında tutulur.

## 8 Ekim — Açık ilk işlemlerin devamı

`eaf23ea` temelinin ürün kodu `5b26ee7` ile aynıdır. `eaf23ea → f55880c` son kıyası, aynı App paketi ve ölçüm betikleriyle ayrı süreçlerde iki ters sırada yapıldı; derlemeler eşzamanlı çalışmadı. İlk süreçteki daha yüksek süreler dahil bütün örnekler tutuldu:

| Ölçüm | Temel | Güncel |
|---|---:|---:|
| İlk Properties paneli, native | 41,20–49,35 ms | 33,35–36,16 ms |
| İlk Thing ekleme, native | 52,91–55,04 ms | 43,22–47,20 ms |
| Property kaydı ortancası, native | 29,56–29,84 ms | 23,87–23,98 ms |
| Seçim ortancası, native | 11,50–11,78 ms | 10,68–11,01 ms |
| Yeni WASM prosesindeki pahalı ilk pan karesi | 19,97–20,44 ms | 14,13–15,20 ms |
| Aynı WASM koşusunun pan p95’i | 14,38–15,66 ms | 12,62–12,84 ms |

Checker’ın hazırladığı canonical metin/hash başlangıcı aynı girdiyi derleyen Canvas tarafından kullanılır. CPU çizici normal blend’de tam opak ve tam kaplı aralıkları kopyalar; bütünüyle saydam aralıklar piksel değiştirmez. Eksik `mounted` satırı ayrı reaktif düğüm kurmaz; açık satırlar eski yoldadır. Şema kataloğunun değişmez alanları paylaşılır, semantics tükettiği dinamik yaprakları izler ve NFC hızlı yolundaki geçici metin kopyası kaldırılır. Son referans araması, aynı mount kimliğinin ardışık okumalarında tekrar kullanılır; kimlik haritası değişince temizlenir. Bu son iş, dört ayrı kıyasta da ilk panel süresini azalttı. Parametre ve record indeksi paylaşımı denemeleri tutarlı kazanç vermediği için ürüne alınmadı.

Tam kapı geçti: 1159 core, 98 App arayüz testi, üç release arayüzden yeniden kurma testi ve web kontrolleri. Gerçek macOS pencere testi geçti. Yeni regresyonların temel sürümde gerçek assertion hatası verdiği ve değişikliklerin sekiz hata türüyle bağımsız incelendiği doğrulandı. Referans testinde cache temizliğini kaldıran deneme ayrıca eski referansı yakaladı. Ayrı WASM oracle’ı 431 işlemde tam wire çıktısını ve 234 karenin bütün RGBA piksellerini eşit buldu. Mevcut 16/50/100 ms kapıları değiştirilmedi ve geçti; yeniden açma 6,77–7,56 ms oldu.

WASM pan kıyasındaki bütün güncel kareler 16 ms altında; en pahalıları 14,23–15,20 ms. Ayrı native tanı aynı 576 hareket karesinin hem duvar hem gerçek test thread’i CPU süresini kaydetti: en pahalı kare 16,00 ms, CPU süresi 14,61 ms. Önceki 19,86 ms sıçrama tekrarlanmadı; nedeni kanıtlanmış sayılmaz. Native süreler engine ve CPU çizimini; WASM kıyası ayrıca wire yolunu kapsar. Worker aktarımı, tarayıcı sunumu veya FPS ölçülmedi. **İlk panelin kalan kurulum maliyeti ve büyük liste/maddeleşme yol haritası açıktır; ayrı ilk işlem eşiği yoktur.** App tasarımı, dil davranışı, bağımlılıklar ve bütçeler değişmedi. Bu bölüm yerel `f55880c` aşamasını anlatır; henüz birleştirilmedi veya push edilmedi. Alttaki bölümler geçmiş sonuçlardır.

## 8 Ekim önceki bakım

Ortak Rust yollarında canonical metnin tekrar üretilmesi, ifade scope'u için geçici alan ayırma, runtime okumasında tür/argüman kopyalama ve watcher anahtarında aynı kardeş listesini tekrar tarama kaldırıldı. Kardeş indeksleri yalnız ilgili watcher turuna aittir; eylemden sonraki tur yeniden kurar. Büyük argüman listeleri eski heap yolunda kalır. Bunlar bütün değerlendirme veya watcher işine yeni bir karmaşıklık garantisi vermez.

Son üç değişiklik:

- CPU çizici, ilk boyanın alanı bütünüyle örten sade opak kutu olduğu kanıtlanırsa, hemen üstüne yazılacak pikselleri önce sıfırlamaz. Belirsiz clip, mask, etki, köşe ve saydamlık eski yolu kullanır; çizim ve diagnostic üretimi sürer.
- Scene tüketicisi, başarıyla çözülmüş değişmez property için tekrar değişiklik kontrolü tutmaz. Dinamik ifadeler, bind, çözülemeyen/hatalı değerler ve nesnenin mount kuşağı izlenmeye devam eder.
- Web shell, bütün kare için gerçek opaklık kanıtı varsa host piksellerini doğrudan sunar. Alpha dönüşümü ve ikinci tam buffer kopyası kalkar. Önceki kanıt yalnız aynı boyutta korunur. Opaklık kanıtı kaybolursa olağan dönüşümün bütün buffer'ı bir kez güncellenir; eski pikseller taşınmaz.

`7e6c721 → 5b26ee7` kıyası yalnız bu son üç değişikliği ölçer. Aynı App paketi ve değişmeyen ölçüm betikleri iki ters sırada çalıştırıldı; derleme eşzamanlı çalışmadı:

| Ölçüm | Önce | Sonra | Mevcut sınır |
|---|---:|---:|---:|
| İlk panel, native | 37,14–39,14 ms | 36,48–36,59 ms | Ayrı ilk işlem eşiği yok |
| İlk Thing ekleme, native | 51,05–51,19 ms | 50,15–50,35 ms | Ayrı ilk işlem eşiği yok |
| Seçim ortancası, native | 11,48–11,53 ms | 11,26–11,33 ms | 16 ms |
| Property kaydı ortancası, native | 29,66–29,94 ms | 29,65–29,68 ms | 50 ms |
| Yeniden açma, native | 7,08–7,17 ms | 7,04–7,13 ms | 100 ms |
| Web kaydırma p95, yoğunluk 2 ve seçili Thing | 15,47–16,23 ms | 13,86–14,28 ms | Hareket hedefi 16 ms |
| Web zoom p95, yoğunluk 2 ve seçili Thing | 14,61–14,74 ms | 13,53–13,71 ms | Hareket hedefi 16 ms |

İki tam web koşusunda 2304 ölçülen hareket karesinin tamamı 16 ms altında; en pahalı kare 14,83 ms. Bu engine, CPU çizim, alpha dönüşümü ve wire okuma süresidir; Worker aktarımı, tarayıcı sunumu veya FPS ölçümü değildir. Ayrı, yeni prosesle başlayan tanıda ilk pan geçişinin en pahalı karesi 18,34–20,18 ms oldu. O karede WASM belleği büyümedi; Node prosesinin CPU ölçümü V8'in bütün thread'lerini kapsadığı için nedeni buradan çıkarılamaz. Eski 75–80 ms hareket karesi tekrarlanmadı; sebebi çözülmüş sayılmaz. Bütün örnekler tutulur.

Saat eşlemesi ayrıca küçük, App içermeyen gerçek bir bellek büyüme iziyle doğrulandı. Tek ek derleme izinde 19,26 ms süren ilk pan karesinin ana thread derlemesi yalnız 0,063 ms, bellek büyümesi sıfırdı; doğrudan derleme/büyüme gecikmeyi açıklamadı. Arka plandaki derleme örtüşmesi tek başına nedensellik değildir. Bu izler kabul ölçümünün yerine geçirilmedi.

İlk panel ve ekleme gerçek kurulum/yerleşim maliyeti taşır; ilk paneli seçimin ortanca sınırıyla, ilk eklemeyi property kaydının sınırıyla ölçmek yeni kural olurdu. Bu bakım onları azaltır, büyük liste/maddeleşme yol haritasını kapatmaz. Release derleme `opt-level=3`, LTO ve tek codegen birimi kullanır; sorun Rust'ın seçilmemesi değil, gereksiz tekrar ve kopyalardı. Ürün bağımlılığı, `unsafe`, App'e özel koşul, tasarım değişikliği veya gevşetilmiş bütçe eklenmedi.

`5b26ee7` tam kapıdan geçti: 1152 core, 98 App arayüzü, üç release yeniden kurma ve gerçek WASM piksel/çıktı eşitliği. Gerçek macOS pencere testi ve mevcut üç hız kapısı geçti. Yeni regresyonların baseline'da gerçek assertion hatası doğrulandı; birleşik değişiklikler bağımsız ajan tarafından sekiz hata türüne göre incelendi. Web 8000 ve macOS aynı güncel kaynakla yeniden açıldı; canlı Properties kaydırması diagnostic üretmedi. İnsan kabulü ayrı kalır. Alttaki tarihli ölçümler geçmiş aşamaların sonuçlarıdır.

## 7 Ekim ilk işlemlerde ortak paylaşım

İlk Properties açılışı ve Thing ekleme ayrı profillendi. İlk panelde yeni nesnelerin kurulumu ve yerleşim/çizim; eklemede ayrıca belge komutu, checker ve yeni çizimin genişletilmesi maliyetliydi. Profiler altındaki süreler kabul ölçümü değildir.

Beş ortak tekrar giderildi:

- Seçim ve sayfa açma komutları değişmeyen `Package`'ı `Rc` ile paylaşır; gerçek değişiklik ayrı belge üretir.
- Sabit şema tipi, aralık ve mevcut şema değeri thread başına bir kez hazırlanır. Runtime state'leri paylaşılmaz; ek bir varsayılan yazılmaz.
- Scene, tanımın atayamadığı ve bind olmayan leaf'in değişmez şema değerini reaktif okumaya çevirmeden alır. İfade okuyucuları presence bağımlılığını, Scene önbelleği gerçek mount kaydını ve okuduğu atanmış leaf'leri izler.
- Görünmez ancestor altındaki yerleşim girdisi ve metnin görsel stili hazırlanmaz (schema/01 E1). Son ölçüm korunur; görünür olunca güncel kurallar okunur. Nesneler monte kalır; state, timer ve trigger çalışması sürer. Dahili yerleşim kaydı bir tasarım değeri üretmez.
- Genel `add` komutu mevcut `x/y` alanlarıyla bağımsız page root'unu tek düzenlemede konumlandırır; normal biçim ve checker bir kez çalışır. App'in ekleme eylemi iki komut yerine bunu kullanır. Kabul edilen sonuç `add` ardından `place` ile aynıdır; eksik/geçersiz koordinat veya child hedefi hiçbir şey eklemeden reddedilir. Eski iki komut korunur; [08 §8.3](language/08-document-editor.md) güncellendi.

**Rust denetimi.** Web ve native ürünler zaten `opt-level=3`, LTO ve tek codegen birimiyle derlenir. Değerler `Rc`, reaktif düğümler kuşaklı arena kullanır. Bu yolların kaybı debug derleme değil, gereksiz kopya ve tekrar hesaptı. Yeni bağımlılık veya `unsafe` eklenmedi. İfade normal biçimlerini bağlamdan bağımsız paylaşma denemesi checker'ın adresle tuttuğu tip bilgisi nedeniyle çıkarıldı. Parametre dönüşümü önbelleği de App ölçümünde belirgin kazanç vermediği için çıkarıldı.

Yoğun yükteki erken koşularda temel sürümün de seçim/kayıt kapıları aşıldı; bunlar kabul sayılmadı. Derlemeler durduktan ve yük azaldıktan sonra `24e485a` temeli ve son kod kendi App paketleriyle sırayla iki kez ölçüldü (ikinci koşuda sıra ters):

| Ölçüm | Temel | Güncel | Sınır |
|---|---:|---:|---:|
| İlk panel açılışı | 50,45–51,37 ms | 45,41–45,56 ms | İlk kurulum maliyeti açık |
| Thing ekleme | 95,23–120,53 ms | 71,00–77,07 ms | İlk kurulum ve belge maliyeti açık |
| Seçim ortancası | 13,54–14,00 ms | 13,67–13,78 ms | 16 ms |
| Kayıt ortancası | 41,05–42,34 ms | 40,56–40,59 ms | 50 ms |
| Yeniden açma | 8,36–9,14 ms | 8,11–8,35 ms | 100 ms |

İki koşuda mevcut kapılar geçti. Bunlar release engine/CPU çizici süreleridir; Worker aktarımı ve tarayıcı sunumu dahil değildir. Önceki 47/92 ms ile farklı koşulların sayıları doğrudan karşılaştırılmaz. İlk işlemler hâlâ pahalıdır: binlerce nesnenin başlangıç kurulumu ve değişen belgenin tam checker/normal biçim işi sürer. Büyük liste ve maddeleşme yol haritası kapanmadı; Rust kullanımı tek başına ölçek garantisi değildir.

Altı regresyonun önceki davranışta başarısızlığı doğrulandı. Son kodda tam kapı (1130 core, 98 App arayüzü, üç release yeniden kurma, gerçek WASM piksel/çıktı eşitliği) ve gerçek macOS pencere testi geçti. App görünümü, kaynak sınırları, yerleşim geçiş sınırı ve hız bütçeleri korunur.

### Devamı: değişmez girdiler ve görünmeyen tüketiciler

Ortak çekirdekte altı tekrar daha kaldırıldı:

- Değişmez literal property sonuçları tanım başına paylaşılır; dinamik, bind ve hatalı kaynaklar olağan değerlendirmede kalır. Mount bağımlılığı korunur.
- `mounted` satırı olmayan kopya, yeniden hesaplanan düğüm yerine kendi sabit hücresini tutar. Açık ve dinamik satırlar, yaşam döngüsü ve rollback aynı kalır.
- Görünmeyen ancestor altındaki metnin içeriği ve semantics özellikleri tüketilmez; görünür olunca güncel değer okunur. State ve watcher çalışması sürer (schema/01 E1).
- Aynı belgenin checker önbelleği canonical metni yeniden yazmadan bulunur. İç içe record sırası da karşılaştırılır; hata konumları ve düzeltmeleri korunur.
- Değişmez şema/tanı katalogları ve şemadaki readout başlangıç değerleri thread başına paylaşılır. Her runtime'ın hücreleri, ortamı ve state'i bağımsızdır.
- Metin aramasında grapheme indeksinin tamamı yalnız gerektiğinde kurulur. Eşleşmelerin Unicode sınırları ileri yürüyen cursor'larla izlenir. Bu, sınır taramasını doğrusallaştırır; bütün substring aramasına yeni bir karmaşıklık garantisi vermez.

`c07abde` temeli ve güncel release binary, her ölçüm için ayrı süreçte sırayla iki kez çalıştırıldı; ikinci koşuda sıra ters çevrildi. Derlemeler bu sırada duruyordu:

| Ölçüm | Temel | Güncel | Sınır |
|---|---:|---:|---:|
| İlk panel açılışı | 44,49–45,38 ms | 40,20–40,49 ms | İlk kurulum maliyeti açık |
| Thing ekleme | 71,06–71,99 ms | 62,96–63,05 ms | Belge ve ilk kurulum maliyeti açık |
| Seçim ortancası | 13,30–13,40 ms | 13,31–13,59 ms | 16 ms |
| Kayıt ortancası | 40,12–40,34 ms | 39,89–39,99 ms | 50 ms |
| Yeniden açma | 8,24–8,48 ms | 7,43–7,49 ms | 100 ms |
| Kaydırma p95, yoğunluk 2 | 15,22–17,05 ms | 15,25–15,27 ms | Hareket hedefi 16 ms |
| Zoom p95, yoğunluk 2 | 16,31–17,86 ms | 15,71–15,83 ms | Hareket hedefi 16 ms |

Mevcut üç kapı geçti. Zoom'un en pahalı karesi 17,78 ms; her karenin hedefi tuttuğu söylenemez. İlk panel ve ekleme hâlâ pahalıdır. Bunlar engine/CPU çizici süreleridir; Worker aktarımı ve tarayıcı sunumu dahil değildir. Değişmeyen App paketiyle normalization'ın tek çağrısı yaklaşık 1 ms çıktı; yalnız bu maliyeti azaltmak için yeni dosya/ifade paylaşımı eklenmedi.

Dokuz yeni regresyon ve genişletilen checker önbellek testi önceki davranışta başarısızdır. Güncel kodda tam kapı (1139 core, 98 App arayüz testi, üç release yeniden kurma ve gerçek WASM piksel/çıktı eşitliği) ile gerçek macOS pencere testi geçti. Bağımsız ajanlar değişiklikleri ve sekiz hata türünü denetledi. App tasarımı, dil kuralları, bağımlılıklar ve bütçeler değiştirilmedi. Bu bakım, büyük liste/maddeleşme yol haritasını tamamlamaz.

### 8 Ekim: indeksler ve değişmeyen belge girdileri

- Canvas derleme önbelleği aynı girdiyi canonical metin/hash üretmeden bulur. İfade içindeki record sırası, dış dosyalar ve girdinin gerçek türü karşılaştırılır. Ortam ve örnek scope'u her çağrıda günceldir; 256 düzey sınırı ve derleme byte hesabı korunur.
- Hücre sayacı eşit, paylaşılmayan Expr alt ağacını geçici field/list değerlerine dönüştürmez. Eşitlik her Expr kökünde bir kez karşılaştırılır; farklı değerlerin tam hücre hesabı ve sınırı değişmez.
- Derleyici property kaynaklarının yerlerini bit indeksleriyle hazırlar. Runtime bu yerleri ve sabit literal sonuçları doğrudan okur; kaynak önceliği, bind ve hata yolları korunur.
- Bilinen değişmez değer derinliği tekrar yürünmez. Derinliği bilinmeyen record için eski sınırlı yürüyüş sürer.

`5f91f99` ve bu değişikliklerin release binary'leri ayrı süreçlerde sırayla iki kez ölçüldü; ikinci koşuda sıra ters çevrildi, derleme çalışmıyordu:

| Ölçüm | Önce | Sonra |
|---|---:|---:|
| İlk panel | 40,02–41,22 ms | 39,11–40,27 ms |
| Thing ekleme | 63,73–64,61 ms | 57,97–58,36 ms |
| Seçim ortancası | 13,34–13,77 ms | 12,71–12,82 ms |
| Kayıt ortancası | 39,57–39,97 ms | 34,88–34,98 ms |
| Yeniden açma | 7,52–8,24 ms | 7,43–7,69 ms |
| Kaydırma p95, yoğunluk 2 | 15,46–15,51 ms | 14,26–14,39 ms |
| Zoom p95, yoğunluk 2 | 15,10–15,70 ms | 14,27–14,47 ms |

Mevcut üç hız kapısı geçti. Bu native koşularındaki kaydırma/zoom karelerinin tamamı 16 ms altında; en pahalıları 15,61/14,91 ms. İlk panel ve ekleme maliyeti hâlâ açık. Beş yeni regresyon eski davranışta gerçek assertion hatası verir. Tam kapı (1144 core, 98 App arayüzü, üç release yeniden kurma, gerçek WASM piksel/çıktı eşitliği) geçti; bağımsız inceleme tamamlandı. Bu aşamanın gerçek macOS pencere kontrolü bekliyor.

Aynı kodun release WASM modülünde 96 karelik ölçüm, yoğunluk 2 ve seçili Thing ile kaydırma ortancasını **22,28 ms** (p95 27,44), zoom'u **18,75 ms** (p95 25,00) verdi. Bu süre engine, CPU çizim, alpha dönüşümü ve wire okumasıdır; Worker aktarımı ve tarayıcı sunumu dahil değildir. Native kapıların geçmesi web hareket hedefini kapatmaz. Web'deki piksel işi ve değişmeyen property okumalarının denetimi ayrıca profilleniyor.

### 8 Ekim: değişmeyen yapı ve opak çizim

- Scene'in sıralı Thing listesi bütünüyle aynıysa kabul edilmiş node, parent ve derinlik bilgisi yeniden kullanılır. Eksik parent, yinelenen kimlik, derinlik reddi veya alan ayırmanın başarısız olduğu liste bu yola girmez. Property, ortam, yerleşim ve hit sonuçları olağan biçimde güncellenir.
- CPU çizici, opak düz bir kutunun tam kaplı iç satırlarını aynı piksellerden kopyalar. Kesirli kenarlar, yarı saydam boya ve gradient eski hesapla çizilir; görüntü değişmez.
- Ayrılmaya başlayan Thing, `destroy` çalışmadan önce yapı bağımlılığını geçersiz kılar. Türetilmiş `@thing` okuması artık eski referansı tutmaz (05 §6.3.6, 07 §5.1/5.3).

`db8d349` binary'si ve birleşik kod aynı paketle sırayla iki kez ölçüldü; ikinci koşuda sıra ters, derleme durmuştu:

| Native ölçüm | Önce | Sonra |
|---|---:|---:|
| İlk panel | 39,17–42,31 ms | 37,91–38,04 ms |
| Thing ekleme | 58,69–60,38 ms | 55,58–57,18 ms |
| Seçim ortancası | 12,27–12,40 ms | 11,62–11,68 ms |
| Kayıt ortancası | 34,27–34,29 ms | 33,77–34,44 ms |
| Kaydırma ortancası, yoğunluk 2 | 13,09–13,17 ms | 11,80–12,10 ms |
| Zoom ortancası, yoğunluk 2 | 13,29–13,52 ms | 11,76–11,86 ms |

Mevcut üç kapı geçti. Kaydırma p95'i 12,39–13,99 ms, en pahalı karesi 20,77 ms; bütün karelerin 16 ms altında olduğu söylenemez. İlk panel ve eklemenin ilk kurulum maliyeti sürüyor. Bunlar engine/CPU çizici süreleri; Worker aktarımı ve tarayıcı sunumu dahil değil.

Ayrı ölçümlerde anlamlı kazanç vermeyen adla Thing bulma önbelleği, ek çizim sınırı takibi, SIMD derleme seçeneği ve kendi `visible: false` değerine göre görsel girdileri erteleme denemesi ürüne alınmadı. Alpha dönüşümü denemesi başka piksel dağılımlarını yavaşlattığı için çıkarıldı. Bütçeler, App paketi, dil davranışları ve bağımlılıklar korunur. Üç regresyon eski kaynakta gerçek assertion hatası verir; bağımsız inceleme tamamlandı. Tam kapı (1146 core, 98 App arayüz testi, üç release yeniden kurma ve gerçek WASM piksel/çıktı eşitliği) ile gerçek macOS pencere testi geçti. Güncel web’de toolbar seçimi, Properties kaydırması, pan ve zoom diagnostic üretmedi.

Aynı modüllerin gerçek release WASM kıyasında yoğunluk 2 ve seçili Thing ile kaydırma ortancası 17,61–17,76 ms’den **15,18–15,39 ms**’ye, zoom 17,07–17,35 ms’den **15,01–16,02 ms**’ye indi. Kaydırma p95’i 16,84–16,90 ms; zoom p95’i 15,96–19,04 ms ve en pahalı karesi 79,71 ms. Bu uç değer çıkarılmadı; nedeni kanıtlanmadı. Derlemeler durmuştu. Worker aktarımı ve tarayıcı sunumu bu ölçüme dahil değildir. Web hareket hedefi, ilk panel ve ekleme işi hâlâ açık; native kapıların geçmesi bunları kapatmaz.

### 8 Ekim: opaklık kanıtı ve asenkron kare talebi

Çizici, gerçekten yeniden boyadığı opak bölgeyi genel host’a bildirir. Web bu bölgeyi alpha taraması yapmadan kopyalar; kanıtlanmayan, maskeli veya saydam alan eski dönüşümü kullanır. Boşluk içeren dikdörtgen birleşimi opaklık kanıtı sayılmaz. Piksel oracle’ı bütün blend türlerini, clip, mask, resize ve hata durumlarını karşılaştırır.

Worker meşgulken gözlenen uygun kare talebi artık tek kayıt olarak korunur. Önceki çıktı uygulanınca hâlâ gereken talep güncel zamanla gönderilir; tick’ler birikmez. Sonradan tek başına gelen input eski bir vsync’i kullanamaz. Genel host kuralı 07 §2.3 ve 09 §4.8’de birlikte açıklanır. Bu zamanlama düzeltmesinin tarayıcı FPS kazancı henüz ölçülmedi.

Önceki birleşik sürüm ile güncel gerçek Cargo release WASM, iki ters sırada aynı paketle ölçüldü; derleme çalışmıyordu:

| Yoğunluk 2, seçili Thing | Önce ortanca / p95 | Sonra ortanca / p95 |
|---|---|---|
| Kaydırma | 15,06–15,08 / 15,90–16,58 ms | 14,34–14,56 / 15,11–15,47 ms |
| Zoom | 14,23–14,86 / 15,27–16,24 ms | 13,75–14,02 / 14,68–15,10 ms |

Güncel en pahalı kaydırma karesi 15,95 ms, zoom karesi 16,01 ms’dir. Önceki 79,71 ms uç değeri bu iki koşuda tekrarlanmadı; nedeni çözülmüş sayılmaz. Ölçüm engine, CPU çizim, alpha dönüşümü ve wire okumasıdır; Worker aktarımı ve tarayıcı sunumunu içermez. Harici ANE işi koşu sınırlarında çoğunlukla %97–100 CPU kullanıyordu; örnek çıkarılmadı.

Native kapılar geçti: seçim 11,58–11,64 ms, kayıt 33,89–33,98 ms, yeniden açma 7,22–7,26 ms. İlk panel 37,73–38,47 ms, Thing ekleme 55,73–56,19 ms kaldı. Bu iki ilk işlem için gerçek fresh-process faz ölçümü sürüyor; sıcak belge önbelleğiyle tekrarlanan eski profil onların checker maliyetini kanıtlamaz. Büyük liste/maddeleşme yolu ayrı kalır. Ürün bağımlılığı, App tasarımı ve bütçeler değişmedi.

## 6 Ekim değişmeyen ağaçların tekrar kullanımı

- Ortak runtime'ın yapı kaydı aynı kaldığında engine monte Thing listesini yeniden kurmaz. Ağacı dolaşırken her parent için geçici child listesi de oluşturulmaz.
- Yerleşim girdileri değişmediyse aynı kayıt korunur; üstten gelen görünürlük, etkinlik ve düzenlenebilirlik yeniden hesaplanır. Child indeksleri yalnız yapı değişince kurulur.
- `each` sıralaması artık yapı kaydını günceller. Böylece `structure.children` okuyan türetilmiş değerler eski sırayı tutmaz; liste önbelleği de gerçek sırayı izler. Bu, 07 §5 ve §9'daki mevcut kuralların düzeltmesidir.

App tasarımı, ürün davranışları ve hız bütçeleri değişmedi. Yapı tekrarını ve eski sıra okumasını yakalayan iki regresyon düzeltmeden önce başarısızdır; güncel kodda geçer. Tam kontrol seti (1124 core, 98 App arayüz testi ve üç release yeniden kurma koşusu), gerçek macOS pencere testi ve gerçek WASM piksel/çıktı eşitliği geçti. Güncel web'de toolbar kökü ve iç instance seçimi, Properties ve tuval kaydırması diagnostic üretmedi.

Kurucu diğer bilgisayar işlerinin sürdüğünü bildirdi; başlangıçtaki yoğun yük ve profiler altındaki süreler kabul sayılmadı. Derlemeler bittikten ve makine yükü azaldıktan sonra `37d9b4b` temelinin saklanan release binary'si ile güncel binary aynı App paketiyle sırayla ölçüldü:

| Ölçüm | Temel | Güncel | Sınır |
|---|---:|---:|---:|
| Seçim ortancası, üç koşu | 14,80–14,90 ms | 13,23–13,29 ms | 16 ms |
| Kayıt ortancası, üç koşu | 40,83–40,99 ms | 40,35–40,72 ms | 50 ms |
| Yeniden açma | — | 8,17 ms | 100 ms |
| Kaydırma, yoğunluk 2 | 16,14 ms | 13,97 ms | hareket hedefi 16 ms |
| Zoom, yoğunluk 2 | 16,18 ms | 14,14 ms | hareket hedefi 16 ms |

Üç seçim/kayıt koşusu ve yeniden açma kapısı geçti. Hareket koşusunda kaydırma/zoom p95'i 14,65/15,02 ms'dir; zoom'un en pahalı karesi 16,05 ms'dir. Ortancaların geçmesi her karenin hedefi tuttuğu anlamına gelmez. İlk panel açılışı 47,31 ms, yeni Thing ekleme 92,48 ms ve seçim koşularındaki en pahalı kare 50,58 ms ile ilk kurulum ve pahalı geçişler açık kalır. Büyük liste yol haritası sürer; Worker aktarımı ve tarayıcı sunumu bu engine/çizici ölçümlerine dahil değildir.

## 6 Ekim ortak önbellek bakımı

Seçim ve property kaydındaki maliyet için üç genel düzeltme yapıldı:

- Yerleşim girdisi, metin veya çocuk sırası değişen alt ağacın eski sanal ölçümü geçersizdir. Değişen öğe yeniden ölçülür; eski ölçüm grup ortalamasına girmez. Seçim geçişindeki `R7205` bu eksiklikten doğuyordu.
- Yerleşim girdisi önbelleği yalnız gerçekten okuduğu property sonuçlarını izler. Boya veya semantics için yapılan bağımsız okumalar aynı Thing'in yerleşimini gereksiz yere yeniden okutmaz.
- Hatasız belgenin tam checker kontrolünde bulunan statik tür bilgisi, aynı değişmez düğümleri derleyen Canvas tarafından kullanılır. Hatalı belgelerin ayıklama ve yeniden kontrol yolu korunur.

App tasarımı, özellikler, üç yerleşim geçişi sınırı ve 16/50/100 ms bütçeleri değişmedi. İki yeni regresyon testi eski commit'te başarısızdır; güncel düzeltmeyle geçer. Tam kontrol setinin normal testleri ve üç release yeniden kurma koşusu kapanmadan önce geçti; kalan biçim/lint, web derlemesi ve JS kontrolleri bilgisayar açılınca tamamlandı. Gerçek macOS pencere testi ve canlı web'de toolbar kökünden iç instance'a geçiş ile Properties kaydırması geçti; diagnostic çıkmadı.

`a68d167` temelinin saklanan release binary'si ve güncel binary, aynı App paketiyle sırayla üçer kez ölçüldü. Tablo, her koşudaki 20 işlemin ortancalarının aralığıdır:

| Ölçüm | Temel | Güncel | Sınır |
|---|---:|---:|---:|
| Seçim ortancası | 15,15–15,22 ms | 14,67–14,86 ms | 16 ms |
| Kayıt ortancası | 46,20–48,24 ms | 40,79–41,23 ms | 50 ms |
| Yeniden açma | — | 9,06 ms | 100 ms |

Üç seçim/kayıt koşusu ve yeniden açma kapısı geçti. Önceki 19,79/56,07 ms kayıtları bu oturumda temel binary'de tekrarlanmadı; iyileşme aynı oturumdaki karşılaştırmayla değerlendirilir. Bilgisayar kapanmadan önceki yoğun harici yük altında alınan süreler kabul sonucu sayılmadı.

**Kalan sınırlar.** Bu kapılar ortancaları denetler. Güncel ölçümde ilk Properties açılışı 55,87 ms, yeni Thing ekleme 95,62 ms; seçim koşularındaki en pahalı kare 49,30 ms'dir. Yoğunluk 2'de sürekli pan/zoom ortancası 16,29/16,41 ms, p95 17,52/17,29 ms'dir; 16 ms hareket hedefi ve büyük liste yol haritası açık kalır. Ortanca kapılarının geçmesi bu tek seferlik maliyetleri kapatmaz. Worker aktarımı ve tarayıcı sunumu bu engine/çizici ölçümlerinin dışındadır.

## 6 Ekim instance katmanları

Tam kontrol seti, üç yeniden kurma koşusu ve gerçek macOS pencere testi geçti. Aynı release test binary'siyle mevcut App ve önceki `9fd4f36` paketi sırayla ölçüldü:

| Ölçüm | Önceki paket | Mevcut App | Sınır |
|---|---:|---:|---:|
| Seçim ortancası | 19,67 ms | 19,79 ms | 16 ms |
| Kayıt ortancası | 49,25 ms | 56,07 ms | 50 ms |
| Yeniden açma | — | 9,58 ms | 100 ms |

**Seçim ve kayıt kapıları geçmedi.** Yeni katmanların kayıt maliyeti bu karşılaştırmada yaklaşık 7 ms arttı. Başka bir tarayıcı testi işlemciyi yoğun kullanırken iki paket de çok daha yüksek süreler verdi; bu ölçümler kabul sonucu değildir. Ara metadata'yı küçültme denemesi hız kazandırmadı ve App'e alınmadı. Sınırlar değişmedi; genel performans işi açık kalır.

## 6 Ekim seçim işaretleri

Tam kontrol ve üç yeniden kurma testi geçti. Ağır koşular bittikten sonra release ölçümü: commit **46,58 ms**, yeniden açma **8,23 ms**; bu iki kapı geçti. Seçim ortancası **16,10 ms**, yalnız seçim testinin tekrarlarında **16,51 / 16,38 ms**: **16 ms kapısı geçmedi**. Aynı test binary’siyle önceki `b2984c3` App paketi **15,81 ms** verdi. Bu aşama performans yönünden kapanmış sayılmaz; sınır veya işlevler değiştirilmedi.

## 5 Ekim bakımı

- Değişmeyen şema türleri ve imzaları tekrar çözülmez. Paylaşılan yerel state türü, aynı derinlikte bir kez denetlenir; doğrulama kuralları korunur.
- Canlı hücre sayacı değişen ifade düğümünün alanlarını karşılaştırır; ortak alt ağaçları baştan saymaz. Tam sayımla eşitlik ve `LIVE_CELLS` sınırı korunur.
- İç içe sanal listede gerçek `fit` ölçümüne alt öğelerin tahminleri karışmaz. Pencere dışındaki öğeler ölçü için dizilmez veya çizilmez; ayrı scroller bağımsız kalır. Üç geçiş sınırı değişmez.

Mac release, diğer ağır koşular bittikten sonra: seçim ortancası **14,70 ms** (sınır 16), commit ortancası **47,97 ms** (sınır 50), yeniden açma **10,31 ms** (sınır 100). Seçim ve yeniden açma testleri de artık sınır aşımında başarısızdır. Ara koşularda sistem yüküyle seçim 22,97 ms ve commit 51,74 ms görüldü; bunlar kabul sonucu sayılmadı. Bu bakım, aşağıdaki maddeleşme yol haritasını tamamlanmış saymaz.

## Sürekli girdi — 5 Ekim

Web profili engine ve CPU çiziminin tarayıcının ana iş parçacığını tuttuğunu gösterdi. [Karar #13](decisions.md) uygulanır: engine, WASM belleği ve çizici Worker'dadır. Ana tarafta input, platform istekleri ve sunum kalır. Tek sıralı mesaj akışı korunur; bitmemiş karenin arkasına yeni tick birikmez. Yalnız değişen piksel dikdörtgenleri aktarılır.

Ortak katmanda değişmeyen yerleşim girdisi ve üst öğenin Facts'ı ödünç alınır; bütün Style yeniden kopyalanmaz. Aynı mount kimliklerinin haritaları korunur; sıra değişimi, kaldırma ve yeniden mount yeni listeye yansır. Çizici kaplamayı değiştiği kenarlarda hesaplar, sabit kaplamalı aralıkları toplu doldurur. Tam opak boya ve alpha dönüşümü blok kopyalar. Kesirli kenarlar, saydamlık, clip ve damage sonucu aynı kalır; tasarım property’si veya App ayrımı eklenmez.

Ölçüm: `cargo test --release -p desen-app-tests --test app_web playground_times -- --ignored --nocapture` engine/çizici ayrımını; `node app/tests/tools/motion.mjs` gerçek release WASM’de 96 karelik yön değişimi ve zoom'u ölçer. İkincisi Worker aktarımı ve tarayıcı sunumunu içermez. Bu araçların süre yazdırması 16 ms hedefinin karşılandığı anlamına gelmez; aşağıdaki büyük liste yol haritası da açık kalır.


Aynı 1280×800 tasarımda, seçili Thing ve açık Properties ile 96 hareket karesi; release WASM, yoğunluk 2:

| İşlem | Önce ortanca / p95 | Sonra ortanca / p95 |
|---|---|---|
| Pan | 72,40 / 80,84 ms | 20,14 / 21,70 ms |
| Zoom | 81,07 / 154,68 ms | 19,36 / 20,25 ms |

Yoğunluk 1'de boş seçimle pan 21,63 → 6,46 ms, zoom 20,72 → 6,33 ms. Bunlar engine ve CPU çizimidir; Worker aktarımı ve tarayıcı sunumu ayrıca süre alır. **16 ms hareket hedefi yoğunluk 2'de karşılanmadı.** Genel sahne dolaşımı ve piksel sunumu hâlâ maliyetlidir; aşağıdaki yol haritası açık kalır. Son macOS tam ekran sunum ölçümü 21,11 ms, 64×64 hasarda 0,11 ms'dir.

Tam kapı, üç arayüzden yeniden kurma ve gerçek macOS pencere koşusu geçti. Worker ve doğrudan WASM aynı sekiz karede bütün pikselleri ve çıktıları üretti. Release kapıları: seçim 14,79 ms, commit 45,04 ms, yeniden açma 8,75 ms. Bunların geçmesi sürekli hareket hedefini kabul edilmiş saymaz; insan kontrolü [listede](../app/docs/human-run.md) bekliyor.

## Model: mount ve maddeleşme

- **Mount dilin kavramıdır ve anlamı değişmez** ([language/07](language/07-runtime.md) §8). Mount edilmiş bir thing'in state'i, watcher'ları, timer'ları, lifecycle'ı, aramaları, Tab sırası ve semantics tree'deki yeri vardır; ekranda olsun olmasın.
- **Maddeleşme engine'in önbelleğidir.** Engine bir thing için kurduğu her şeyi (hücreler, graph node'ları, layout node'u, şekillenmiş metin, draw part'lar, semantics node'u) istediği an atıp yeniden kurabilir. Yeni kural (07 §5.9): kurmak hiçbir değer çalıştırmaz, başarısız olabilecek hiçbir şeyi değerlendirmez, `uid()` ya da sıra numarası tüketmez. Her message akışı için sonuç, her şeyi her an maddeleşmiş tutan bir engine'inkiyle bit bit aynıdır.
- **Yerleşim terimleri** (schema/03 S7): her scroller'ın içindeki `each` kopyaları her layout'ta ya *yerleşir* ya da *ayıklanır*. Ayıklanan öğe yerini tutar ama yerleşmez, çizilmez, isabet almaz ve semantics diff'ine girmez. Focus, erişilebilirlik imleci, bir capture ya da metin seçimi tutan öğe *tutulur* ve nerede olursa olsun yerleşir.

## Kararlar

1. **Her scroller ayıklar; `scroll.virtualization` kalkar.** Sadece hız için var olan bir ayar tasarımcıya açılmaz (#18, #15).
2. **Spec'in değişen yerleri sadece geometri ve erişilebilirliktir.** Tasarımın davranışı değişmez. Değişiklikler aşağıdaki listededir.
3. **Kaydırma ekseninde boyutlar 1/64 px'e yuvarlanır.** Böylece öğe konumları O(log N)'lik bir ağaçla toplanır ve determinizm bozulmaz (07 §14).
4. **Pencere kenarındaki öğeler kare başına bütçeyle doldurulur.** Görünen alan her zaman tamdır.
5. **Semantics tree'nin anlamı aynı kalır, diff'i görünenleri ve ekran dışındaki içeriği ayrı taşır** ([web.md](web.md)). Duyurular ve ilişkiler tree üzerinde karar verilir. Scroller'lar birer node'dur ve bounds scroller'a görelidir; böylece bir kaydırma karesi yalnızca bir node'u ve giren ya da çıkan öğeleri değiştirir.
6. **Maliyet sınırları spec'e karmaşıklık garantisi olarak girer (yeni 07 §18).** Mesajsız bir kare O(1)'dir. Bir kare O(değişen + tasarımın istediği iş + yerleşimi değişen öğeler + log N) iş yapar. Bir kopyayı mount etmek O(1)'dir. Ayıklanmış bir öğe, tanımının üretmeyeceği değerler dışında O(1) bellek tutar. Sayısal hedefler [engineering.md](engineering.md)'deki ölçüm kapılarıdır.
7. **Doğruluk bir oracle ile korunur.** Her kayıtlı message akışı üç modda çalışır: her şeyi maddeleştiren, normal ve her karede her şeyi atan. Bu üç modun state'i, Frame'leri, semantics diff'leri, request'leri ve diagnostic'leri bit bit aynı olmalıdır.

## Spec değişiklikleri

Yol haritasının 3. adımında girer.

| | Değişiklik | Yer |
|---|---|---|
| 1 | Her scroller ayıklar; `scroll.virtualization` silinir, kalan satırı D2102'dir. | schema/03 S7 |
| 2 | Boyut ve aralıklar 1/64 px'e yuvarlanır. Bir öğenin ölçülmüş boyutu yerleştiği boyuttur, ölçüm sırasına bağlı değildir. Ölçülmemiş öğe, kendi satırlarının sabitlediği boyutu grup ortalamasından önce kullanır. | S7 |
| 3 | Tutulan öğeler pencere dışında da yerleşir. | S7 |
| 4 | Pencere kenarı MARGIN_ITEMS bütçesiyle dolar; kalan iş R7205 değildir. | S7, 07 §7.5 |
| 5 | Ayıklanan öğe `lifecycle.update` almaz; property'leri okunduğunda değerlendirilir. | S7, 07 §5.4 |
| 6 | Ayıklanan öğenin descendant'ları hiç yerleşmemiş gibi okunur. | S7 |
| 7 | `scroll S to start` ve `end` o uçtaki öğeleri önce yerleştirir; ayıklanmış bir öğedeki snap noktası tahmini kutusundan alınır. | S7, 06 §2.5 |
| 8 | Sanal öğeler üstündeki `fit` grid kolonu o ana kadar ölçülenlerle boyutlanır. | S7, schema/01 L8 |
| 9 | Semantics diff'i sadece görünen node'ları taşır. Scroller'lar node'dur, bounds scroller'a görelidir, `index` görünen kardeşleri sayar. | schema/05 A1, A2, A6; 09 §5.9 |
| 10 | Görünmeyen bir thing'i adlandıran `assist` o thing'e uygulanır. | 06 §8 |

## Yol haritası

| Adım | İş |
|---|---|
| 0 | 10.000 ve 100.000 öğelik liste ölçümleri, native ve WebAssembly'de. Bugünün rakamları kaydedilir. |
| 1 | Ölçülen düzeltmeler: atanmamış property'ler için node yok, property kimlikleri, metni ancak gerekince şekillendirmek, karesel algoritmaların giderilmesi. (Tamam: seçim değişimi 80 ms'den 2,5 ms'ye, 10.000 öğede bir düzenleme 1,8 sn'den 88 ms'ye indi.) |
| 2 | Oracle: üç modda aynı akışı çalıştıran test düzeneği. |
| 3 | Spec değişiklikleri ve `scroll.virtualization`'ın kaldırılması. |
| 4 | Her scroller'da ayıklama, boyut ağacı, tutulan öğeler, kenar bütçesi. |
| 5 | Sadece yerleşen ve görünen thing'ler için sunum (layout, metin, çizim, semantics). |
| 6 | Semantics diff'inin yeni biçimi: görünen node'lar, ekran dışı içerik alanları ([web.md](web.md)) ve sıra değişince kaymayan bir kardeş referansı. |
| 7–11 | Kopyaların adres olarak tutulması; tablolar, planlar ve overlay'ler; kolon olarak değerlendirilen watcher'lar; geçici scope'lar; tembel indeksler. |
| 12 | Kapalı ekranlar ve görünmeyen alt ağaçlar da önbellekten düşer. |
| 13 | Telefon ve WebAssembly ölçümleri; sabitlerin ayarı; ölçüm kapılarının dondurulması. |

1–6. adımlar 10.000 öğelik listeleri akıcı yapar. 7–12. adımlar 100.000 öğede açılışı ve belleği sınırlar. Projeksiyon: 10.000 öğede kaydırma karesi 371 ms'den 1–2 ms'ye, bir alanı düzenlemek 1,8 sn'den 0,3 ms'nin altına, bellek 1,2 GB'tan birkaç MB'a iner.

## Açık sorular

- FOLLOW_UP_TRANSACTIONS (100), büyük bir listede her satırın mount'ta çalışan watcher'larını keser. Bir maintenance'ın yarattığı round'ların ayrı bir bütçesi olmalı mı?
- VIRTUALIZATION_MARGIN, MARGIN_ITEMS ve 1/64 px telefondaki ölçümlerle kesinleşir.
- `existence.mounted` ile süzülen bir listede `set-size` kaynağı mı, mount edilenleri mi sayar?
- Kaydırmayan ama kesen kapsayıcılarda ayıklama.
- 1 milyon ve üstü öğe: `bindings.json`'dan bilinen bir toplam ve sayfaların bellekten düşmesi.

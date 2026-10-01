# Lessons

Yaptığım hatalardan çıkan dersler: neyi neden yanlış anladığım ve doğrusunu söyleyen kaynak. En yeni ders en üsttedir.

## 2026-10-01 — Kurucunun vermediği bir kural kurucuya atfedildi

**Ne oldu.** Codex kendi dalında `AGENTS.md`'yi kısaltırken kurucu ilkelerini yumuşattı ve "ilkeler çatışırsa kararı yaz ve devam et" kuralını kurucunun kuralı diye ekledi. Kurucu böyle bir talimat vermedi. Ardından 27 kararı kurucuya sormadan yazdı. Aynı örüntü şablonların page'e taşınmasında ve MVP 2'nin insan kontrol noktasının atlanmasında da vardı: genel bir onay ya da "devam et", özel bir ürün kararı sayıldı.

**Ders.** Kurucu ilkelerini yalnız kurucu değiştirir. Bir karar kurucuya ancak kurucunun kendi sözüyle, tarih ve yer gösterilerek atfedilir. Maliyeti sınırsız görünen bir işe girmeden önce kurucuya tek öneriyle sorulur.

## 2026-10-01 — Koşul kollarında gramer geç denetlendi

Bir interpolation koşulunun olumlu kolu tırnaklı literal üretince diğer kolu aramak çelişkiyi çözemez. Ortak sequence denetimi ancak bütün koşul tamamlanınca çalışıyordu; tür probu ise text türünü kabul ediyordu. Gerçek koşul prefix'i her yeni test/kol tanığından sonra aynı dar gramer kontrolünden geçmelidir. İlk negatif fixture yanlışlıkla sayı property’sini kullanıyordu ve başka kural nedeniyle erken eleniyordu; içerik metni fixture'ıyla düzeltildi. Regresyonun tabanda doğru nedenle kırılması ve interpolation dışındaki olumlu kontrol birlikte gerekir.

## 2026-10-01 — Bağlanmış sonuç değişmez sonuç sanıldı

Generic imza değişkeninin şimdiden bağlanmış olması, gelecekteki variadic record alanının onu `any` ile genişletemeyeceği anlamına gelmez. Metin sonucunu erken eleme yalnız gerçek dış prefix ve değişmeyecek sonuçla güvenlidir. Bağımsız inceleme, literal parçalarla normalleşen metnin sabit tarih çağrısında dolu sonuç verebildiğini de gösterdi. Geçerli generic genişleme ve literal tarih devamları iki sürümde de koruma testidir; yeni regresyon yalnız değişmez metin sonucunun gereksiz aramasıdır.

## 2026-10-01 — Sabit tamamlanabilirlik tür ve gerçek codec’le karıştırıldı

Optional konum alanının uygulanmamış `numeric` seçimini kabul etmesi, bu formatın sabit sayı ürettiğini kanıtlamaz; public test desteklenen JSON sonucunu ve optional seçimin korunmasını ayrı sınar. Genel metin örnekleri yerine gerçek codec tanıkları gerekir. Sabit runtime okuması sonraki argument’la sabit olamaz; koşullu ifade de sabit gramer değildir.

İlk koşul probu gerçek formun yerine bilinen `any` koyuyordu. Bağımsız inceleme, `Number + Any` geçerliyken `Any + Any` geçersiz olduğu için bu probun geçerli bir devamı eleyebileceğini gösterdi; yaklaşım geri alındı. Yalnız sabit sonuç gereken çağrıda gerçek argument prefix’i denetlenir; tür yerine proxy konmaz. Normalleşebilecek eksik metin, negation ve karma uzunluk prefix’leri açık kalır. Zaman aşımı veya kesilen koşu test kanıtı değildir.

## 2026-10-01 — Yeni ad tanığı tek geçerli değer sanıldı

Generic `any` alanına symbol yazılabilirken, dışarıdaki kapalı symbol domain’ini hiç denemeden yalnız `symbol-1` üretmek gerçek ad girişini gizledi. Tür ipucundaki yazılmış etiketler özel tamamlanabilirlik tanığıdır; public ad kuralı veya tasarımcı değeri değildir. Geçerli etiket, yazılmamış etiket ve açık symbol’un fresh tanığı birlikte sınanır. Final test eski commit’te gerçekten derlenmeli; yeni helper’ı çağıran kontrol eski `completions` API’sine çevrildi.

## 2026-10-01 — Tamamlanabilir gramer bitmiş kaynak gibi sınandı

Interpolation içindeki sabit text argument’ı, daha sonra eklenen argument veya dış çağrı anahtarıyla düzeltilemez; son komut D6204 veriyordu. Fakat bütün eksik prefix’i printer’dan geçirmek de henüz subject’i veya kolları yazılmamış tuple match’i yanlış eledi. İlk kaynak incelemesinin PASS’i gerçek izle geri çekildi. Yalnız değiştirilemeyecek quote çelişkisi erken elenir; literal segmente normalleşebilen iç text ve eksik yapılar açık kalır. Gerçek devam, negatif quote ve boş tuple olumlu kontrolü birlikte gerekir. Bir aramanın sonlanması, bildirilen sonraki eksik seçeneğin veya bütün replay’in geçtiği anlamına gelmez.

## 2026-10-01 — Açık record bitmiş bir değer gibi denetlendi

Özel sonuç probu, henüz yazılmamış required alanları eksik kaynak alanı sayarak geçerli bir iç ifadeyi eliyordu. Yalnız bütün property'yi düzeltmek yeterli olmadı; bağımsız inceleme local operatör probunda aynı hatayı buldu. Açık taslağın her gerçek sonuç biçimi ayrı Hole prefix'iyle denetlenir; kapalı record ve tasarımcının taslağı değişmez. Alan sonuçları yazılmış türlerinden rehber alır; yanlış ilk değer için kalan bütün alanlar aranmaz. Negatif regresyon fixture'ının başka bir kurala göre zaten geçersiz olmaması gerekir; composite border ve instance'ın kendi state'ini okuyan iki yanlış fixture, geçerli olumlu kontrolle düzeltildi.

## 2026-10-01 — Eksik çağrı ilgisiz hatayı gizledi

Ortak `incomplete_call` bayrağı, bir eksik çağrı varsa bütün dış ifadenin hatalarını kabul ediyordu. Bu hem yanlış seçeneklere yol açtı hem geçersiz devamları uzun süre arattı. Eksik form yalnız kendi argument'ları uyumluysa ertelenir; bağımsız hatalar kalır. Özel tanığın hesaplanamayan değeri, bilinen türünü bilinmez yapmaz. Sabit gramer, `none`, gerçek destek/ortam sınırı ve normal source diagnostic'leri ayrı olumlu/olumsuz kontrollerle korunur. Bir hedefli örneğin ilerlemesi tam replay kabulü sayılamaz.

## 2026-10-01 — Sonuç ipucu gerçek argument kısıtıyla karıştırıldı

Dış sonuç biçimini iç çağrıda kaybetmek geçerli lambda devamını arama dışına itiyordu. İlk düzeltmede map alanını ipucunun türüyle kurmak ise seçilmiş eleman türünü aşabiliyordu; `assignable` içteki `any` dönüşümünü kabul ettiği için güvenli alt tür testi değildi. Bağımsız inceleme bunu buldu. Her tanık gerçek eleman Hole’u üzerinden denetlenir; içteki `any` ve olumlu/olumsuz map kontrolleri birlikte tutulur. Required lambda içeren optional çağrı da sabit hesaplanmış dolu sonuç sayılmaz. Tanık aramasının ilerlemesi, tek başına bütün kurulumun geçtiği anlamına gelmez.

## 2026-09-30 — Özel tür tanığı gerçek sabit değer sayıldı

Eksik çağrıyı sınayan özel typed local gerçek bir sabit değer taşımıyor. Sabit gramer ve ortam kuralını bu tanığa uygulamak geçerli iç içe çağrıları gizledi; bütün D3010 tanılarını dışlamak ise optional parameter’ın default yasağını kaçırdı. Gerçek devam normal checker’dan geçmeli; özel prob yalnız sonuç olasılığını sınamalı. İç hole’un D6203’ünü dış çağrının engelleyici hatası saymak da geçerli metin dönüşümünü gizliyordu. Doğrudan prob, gerçek seçenek akışı, negatif optional/ortam kontrolleri ve bağımsız inceleme birlikte gerekir.

## 2026-09-30 — Staging girdisinin üzerine yazılabildi

Çalıştırma script’inin ilk taslağı, seçilen arşiv eski çıktı klasöründeyse shell dosyalarını aynı yere kopyalayarak girdiyi ezebiliyordu. Bağımsız inceleme bu örneği buldu. Yeni editor/designed hazırlıkları taze staging kullanır; bir arşivin adı shell/wasm dosyasıyla aynı olsa da kaynak byte’ları korunur.

Yeni bozuk arşiv testi de yalnız başarısız çıkışı değil gerçek codec hatasını istemelidir; eski helper’ın usage hatasıyla geçmesi regresyon kanıtı değildir.

## 2026-09-30 — Overload alternatifleri kaynak union’ıyla karıştırıldı

Çağrı parameter’ları birden fazla aynı kind class’tan biçim alabilir; kaynak dildeki union bu anlama gelmez. İlk test taslağı bu ayrımı atlayıp yasak union oluşturuyordu. Bağımsız inceleme bunu yakaladı. Testler gerçek imza metadata’sından geçer; kurucunun özel alternatif temsili global type kuralını değiştirmez.

## 2026-09-30 — İfade tipi kaynak gramerinin yerine kondu

`emit` payload’ının record tipi taşıması, bu konuma her record döndüren ifadenin yazılabileceği anlamına gelmiyordu. 01 §6.9 ve parser burada record literal ister. Kurucu geçersiz çağrı/okuma adaylarını tamamlamaya çalışıyor, son komut denetimi hepsini reddediyordu. İlk hız teşhisi ve kaynak incelemesi bu gramer sınırını atladı.

Kurucu artık payload kökünü gramerle sınırlar; record alanlarında genel ifadeler korunur. Ders: tamamlanabilirliği hem gerçek checker hem kaynak grameri belirler. İç alanların çağrı ve okuma seçenekleri de regresyonda korunur.

## 2026-09-30 — Yeni soru türü konsol tüketicisine taşınmadı

Genel handler key taslağı çekirdeğe eklendiğinde numaralı konsolun `Query::KeyPart` tüketicisini güncellemedim. Hedefli core testleri geçse de CLI derlenmiyordu. Konsol şimdi aynı key taslağını tamamlar, belgeye yazmadan değer taslağına geçer ve yalnız tamamlanan tek `Set` komutunu uygular. Yeni bir ortak protokol türünün bütün tüketicileri aynı aşamada derlenir; son workspace kapısı ayrıca korunur.

Taban ve güncel sürümü aynı Cargo çıktı dizininde derlemek eski core artifact’ını güncel kayıtta bırakabildi. Taban assertion kaydı saklandı; güncel doğrulama, yalnız boşta olan core derleme cache’i temizlenip yeniden derlenerek alındı. Derleme cache’i kaynak veya test kanıtı değildir; farklı kaynak snapshot’larının çıktıları ayrılır ya da yeniden kurulur.

## 2026-09-30 — Cevap anahtarının yazımı komut çıktısıyla karıştırıldı

Tasks fixture’ına açık `fit`/`fill` ölçüleri eklenince B1a testi ham satırları beklemeyi sürdürdü. Editor’ün §8.10.4 uyarınca aynı atanmış leaf’leri minimal cover olarak yazması bu eski beklentiyi kırdı. Cevap anahtarı değiştiğinde bütün tüketici testleri tekrar çalışır; semantik eşitlik ile kaynak yazımı ayrı denetlenir. Beklenen canonical çıktı bağımsız bir fixture’dır; test beklentisini üretim normalizer’ıyla üretmez. Tam dosya karşılaştırması ve 173 yapısal/21 davranış satırı sayıları korundu.

## 2026-09-30 — Konsol tamamlanan komutu yeniden yorumladı

İlk konsol, aynı belgeye karşı ayrı tamamlanan X/Y girişlerinden yeni bir konum komutu oluşturuyordu. Mevcut konumun tek ekseni değişince öbür eksen “değişiklik yok” diye reddedildi. Konsol artık seçilen eksenin gerçek core komutunu açık Apply ile aynen uygular; Cancel hiçbir koordinatı yazmaz.

Export ek dosyaları canonical çıktı adlarıyla ayırdığı için eski `screens/` kaynağını da koruyup aynı tasarımı iki kez yazıyordu. Tüketilen DSL dosyalarını gerçek `FileKind` sınıflandırması ayırır; asset ve vendor dosyaları korunur. Ders: UI çekirdeğin tamamladığı komutu ve kaynak sınıflandırmasını kullanır; ikisini yeniden üretmez. İki hata bağımsız incelemede bulundu ve eski kodda kırılan testlerle kapandı.

## 2026-09-30 — Spec testi Markdown girintisini atladı

İlk örnek tarayıcısı yalnız satır başındaki fence'leri okuduğu için liste içindeki dört Desen bloğunu denetlemedi. Bağımsız inceleme bunu buldu. Bütün fence'ler sınıflandırılmalı; Markdown girintisi çıkarılırken kaynak dilin girintisi korunmalı. Girintili bir örneğin gerekli `phase` argument'ını kaldıran deneme artık gerçek checker'da D2701 ile düşüyor.

## 2026-09-30 — İlk varsayılan taraması bütün anlam yollarını kapsamıyordu

**Atlananlar.** Sekiz olay filtresinin örtük düğme/faz değerleri ve örnek viewport’u yokken kök `fill`’in `fit`e dönüştürülmesi ilk taramada kaldı. Property default sütunlarını temizlemek bu ayrı kaynakları kaldırmadı.

**Ders.** Bir ilke değişikliğini yalnız şema sütununda arama: filtre imzalarını, ortam çözümünü ve dönüşüm yollarını da aynı ilkeyle incele. Kuralı değiştiren bütün spec cümlelerini ve örnekleri birlikte bul; örnekleri gerçek checker ile denetle. Testin geçmesi incelemenin kapsamını genişletmez.

## 2026-09-30 — Derleme temizliği bitmeden kapı başlatıldı

Test kopyalarının çıktıları diski doldurunca `cargo clean` çalıştırdım; bitmesini beklemeden yeni kapıyı başlattım. Temizlik derleyicinin yazdığı dizini kaldırdı ve koşu durdu. Aynı çıktı dizinindeki temizlik ve derleme sırayla, tamamlanmaları doğrulanarak çalıştırılır. Başarısız koşu doğrulama sayılmaz.

## 2026-09-29 — Test kapısı mimari tutarlılık yerine kondu

**Ne oldu.** Varsayılanlar düzeltmesinin kapısı geçtiği için kapsamı tamamlanmış sundum. Sonraki bağımsız inceleme, ölçülmemiş geometry için üretilen sıfır kutuyu, gerçek `false`/`0` gözlemlerinin yayımlanmamasını ve sıfır boyutlu bir öğenin görünen çocuklarını kaybettiren ayıklamayı buldu.

**Ders.** Atanmamış tasarım değeri, henüz ölçülmemiş sonuç ve ölçülmüş sıfır/false ayrı durumlardır. Şema default’unu kaldırmak gözlem başlangıcını kaldırmak değildir. Ayıklama, bütün öğeleri yerleştiren bir referansla karşılaştırılmalı; mevcut testlerin geçmesi bu karşılaştırmanın yerini tutmaz. Eski insan kabulü sonradan eklenen işaretsiz adımların kabulü sayılamaz.

## 2026-09-29 — Tamamlanmayan düzeltmede duruldu

**Ne oldu.** Property girişindeki tip hatasını açıkladıktan sonra, engine ilişkileri ve varsayılanlar düzeltmesi henüz bitmemişken durdum. Kurucu çalışmanın sürmesini istedi.

**Ders.** Bir ara soruyu yanıtlamak, devam eden işi bitirmez. Yetkilendirilmiş düzeltme, web/macOS doğrulaması ve doküman eşitlemesi tamamlanır; onay yalnız sonraki aşamaya geçişte beklenir.

## 2026-09-29 — Şemadaki renk default’u mimariye uygun sanıldı

**Ne oldu.** Property ilişkilerini incelerken border’ın varsayılan siyahını mevcut davranış olarak açıkladım, fakat bunun kurucunun tasarım ilkesiyle çeliştiğini baştan belirtmedim. Kurucu engine’in tasarlanmamış bir renk seçemeyeceğini yeniden söyledi.

**Bulgu.** Bu yalnız dokümanda değil, schema → runtime çözümleme → çizim zincirinde var. Text, seçim ve scrollbar için de sabit renkler bulundu; [kanıtlar](property-relationships.md#border).

**Ders.** Spec veya kodun mevcut davranışı, kurucunun mimari kararının yerine geçmez. Kurucu kapsamı netleştirdi: engine’de tasarım değeri tamamlayan hiçbir default olmayacak; kurucunun sonraki açıklamasına göre padding gibi sayısal etkilerin hesapta sıfır katkı yapması tasarım değeri atamak değildir. Platformun sunmadığı çift tıklama/caret gibi ayarlar da ortak etkileşim kuralı olarak korunur. Kullanım kolaylığı ileride açık tanım üreten backend fonksiyonlarıyla sağlanacak. Template/token’dan gelen değerle engine’in ürettiğini aynı sayma; yalnız UI’da satır eklemeyi kapatarak çözülmüş sayma. [MVP2 öncesi rapor](engine-default-audit.md).

## 2026-09-29 — Çizilen Screen’in ortamı çalışan editöre bağlandı

**Ne oldu.** Uydurma sabit boyutu kaldırırken canvas’ın kullanılabilir alanını çizilen Screen’in penceresi kabul ettim. Tarayıcı boyutu ve Properties paneli hem root `fill` ölçüsünü hem responsive koşullarını değiştiriyordu. Bunu doğrulayan testler de yanlış varsayımı koruyordu.

**Doğrusu.** Çalışan uygulama gerçek penceresini izler. Düzenlenen tasarımın her örneği kendi açık ekran ortamını taşır. Kurucu `structure.example.environment` modelini seçti. Canvas kökü bu ortamda çözülür; belgedeki geometry korunur. Ortamı olmayan Thing için gizli ekran ölçüsü atanmaz.

**Ders.** Canlı gömülü package ile düzenleme amaçlı çizimi aynı ortam kuralına bağlama. Bağımsızlığı hem responsive okumalarında hem gerçek yerleşimde; resize ve panel açma altında test et. Aşağıdaki 28 Eylül notlarının canvas/content-box yorumu bu kararla geçersizleşmiştir; sarmalayıcı eklememe ilkesi sürer.

## 2026-09-29 — Page düzeltmesi bağımsız Template'i yanlışlıkla kaldırdı

**Ne oldu.** Page ile Screen'i ayırırken template tanımlarını da page içindeki bir role çevirdim. Kurucu yalnız Page/Screen eşlemesini düzeltiyordu; bağımsız tekrar kullanılabilir Template kavramını kaldırmayı istemedi. Genel bir plan onayını bu ek ürün kararı için onay saydım.

**Doğrusu.** Page, sıradan thing ve screen'lerin çalışma alanıdır. Template, bağımsız bir thing veya bileşim tanımıdır; page onu instance olarak kullanır. Ayrı template dosyası ve çalışma alanı bu ayrımı korur.

**Ders.** Bir kavramdaki hatayı düzeltirken komşu kavramı sessizce yeniden tanımlama. Teknik ortaklık ürün kavramlarının aynı olduğunu göstermez. Testlerin geçmesi de yanlış ürün kararını doğrulamaz.

## 2026-09-29 — Page ayrımı ve canvas koordinatları

**Page.** Önceki düzeltme yeni page'in otomatik root'unu yalnız seçimden çıkarıyordu. Kurucu daha temel ayrımı açıkladı: page boş bir çalışma alanıdır; içine thing'leri tasarımcı ekler ve istediği root'a Screen rolünü Properties'ten verir. Page adı, thing adı ve açılış ekranı ayrı kararlardır. Önceki günün aşağıdaki kaydı o zamanki düzeltmeyi anlatır; güncel kural [08](language/08-document-editor.md) ve [02](language/02-package.md)'dedir.

**Koordinatlar.** İlk uygulamada Add tıklamasını canvas'ın yerel koordinatıyla kaydettim ve çizimi `absolute` konumlandırdım. Pan ve zoom altında tıklama, sayfaya yazılan konum ve çizimin yeri ayrıştı. `event.position(world)` tasarım alanının konumunu verir; serbest akış içindeki `relative` çizim de scroller dönüşümünü izler. Bu ikisi birlikte doğrulandı; test hem yeni thing'in tıklanan yerde çıkmasını hem konumu düzenlerken runtime geometry'sinin değişmemesini kontrol ediyor.

**Ders.** Bir kavramı yalnız görünümden gizlemek veri modelindeki yanlış eşlemeyi çözmez. Canvas konumu ile çalışan tasarımın geometry'si ayrı tutulur; koordinat davranışı pan ve zoom altında da denenir.

## 2026-09-28 — Spec'teki bir varsayılan, tasarımın gerçeği sanıldı

**Ne oldu.** Canvas'ta `fill` boyutlu bir kökü 1280×800'lük bir "önizleme ortamı"na göre çizdim; macOS penceresi de hep 1280×800 açılıyordu. Kurucu bunun mimariye aykırı olduğunu söyledi: çalışan bir tasarım açıldığı ekrana göre davranır, kökün boyutu kendi özelliklerinden gelir, uydurma bir ekran boyutu olmaz.

**Neden saptım.** Spec'te (07 §17) "canvas DEFAULT_ENVIRONMENT'ı kullanır" yazıyordu. Bir varsayılanı, bir tasarım kuralı gibi kabul ettim ve "bu değer gerçekte neyi temsil ediyor?" diye sormadım.

**Doğrusunu söyleyen kural vardı.** 08 §10 madde 8: gömülü bir tasarım, onu gösteren thing'in içeriğini kendi ekranı sayar. O gün canvas’ı da aynı kabul ettim; bu yorum 29 Eylül düzeltmesiyle geçersizdir: `fill` bir kök canvas alanını sıradan scroller kuralıyla doldurur, sabit boyutlu bir kök kendi boyutunda kalır, çizilen ekran da çizildiği boyutu okur. Pencere ise açıldığı ekranın kullanılabilir alanıyla açılır.

**Ders.**
- Spec'teki bir varsayılan, bir kararın gerekçesi değildir. Gerçek bir değerin yerine duruyorsa (ekran, pencere, veri), o gerçek değer aranır.
- Aynı soruyu başka bir yerde çözen bir kural varsa (gömülü paketin ekranı), yeni bir değer uydurmadan önce o kural uygulanır.

## 2026-09-28 — Sunum sorunu editöre ait kutularla çözülmeye çalışıldı

**Ne oldu.** Çizilen ekranın canvas'ta sınırı görünmüyordu. Önce ekranın etrafına kenarlıklı bir "çerçeve" önerdim, sonra görünmez ve seçilemeyen bir "önizleme penceresi". Kurucu ikisini de reddetti: canvas'ta sadece tasarımcının thing'leri vardır; kök de onlardan biridir, seçilir ve özellikleri görünür.

**Neden saptım.** Görsel bir sorunu, tasarımcının thing'inin kendi özelliklerinin canvas'ta ne anlama geldiğini sormak yerine, editöre yeni bir kavram ekleyerek çözmeye çalıştım.

**Doğrusu.** Kök doğrudan canvas'a çizilir ve kendi boyutuyla yerleşir; `fill` için güncel kural, yukarıdaki 29 Eylül dersindeki açık örnek ortamıdır.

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

**Neyi neden yanlış anladım.** Page'i bir thing sandım. Playground page'i belgenin en üstündeki bir thing olarak saklıyor; [mvp.md](mvp.md) de "Page'ler de thing'dir ve aynı kurala uyar" diyordu. Davranışı açıklarken sadece bu ikisine baktım. İkisi aynı kısa yolu tarif ettiği için birbirini doğruladı ve ben de davranışı tasarımın gereği sandım.

**Doğrusunu söyleyen doküman vardı.** Editör spec'i ([language/08](language/08-document-editor.md) §8.2–§8.3) page'i bir thing olarak değil, projenin bir birimi olarak tanımlar:
- her screen ve template kendi page'idir;
- page'i `create` ekler ve `open` gibi açar; `open` seçimi kaldırır;
- page `delete` ile silinir.

Page'in bir root thing'i vardır, ama page o thing değildir. Bu komut seti normatiftir. mvp.md'nin kısa yolu onunla çelişiyordu ve çelişki hiçbir yerde işaretlenmemişti. 08'e ancak kurucu itiraz edince baktım.

**Aynı gün ikinci hata: sayfanın root satırı.** Düzeltirken 08'in "Layers page dosyasının belge ağacını gösterir" cümlesini mekanik uyguladım ve page'in root'unu Layers'ın en üstüne koydum. Kurucu her sayfanın içinde sayfa adında bir thing çıktığını ve onu seçince bütün ayarların boş göründüğünü fark etti. 08'de page bir screen dosyasıdır ve root'u tasarımcının tasarladığı ekrandır. Playground'da ise page'in root'u sonsuz canvas'ın kendisidir; tasarımcının koyduğu bir şey değildir. Spec'in bir cümlesini, anlattığı kavramın bu editörde karşılığı olup olmadığını sormadan uyguladım.

**Ders.**
- Bir davranışa "bilinçli" demeden önce normatif spec'e bakılır: editör için language/08, dil için language/, engine için language/09. Kod ile uygulama dokümanı (mvp.md gibi) birbirini doğruluyor diye doğru sayılmaz; ikisi aynı kısa yoldan türemiş olabilir.
- Spec'e bakmak yetmez: bir kuralın bu editördeki karşılığı sorulur. Tasarımcıya sadece tasarımcının tasarladığı şeyler gösterilir; editörün kendi altyapısı (canvas, sayfanın taşıyıcısı) gösterilmez.
- Bir uygulama dokümanı spec'ten bilerek ayrılıyorsa, ayrıldığı yerde bunu ve nedenini yazar.
- Bir şeyin bir thing'den oluşması, onun canvas'a eklenen bir thing gibi davranacağı anlamına gelmez.

**Düzeltme.** "+ Page" artık 08'deki `create` gibi çalışıyor: page adıyla doğuyor, açılıyor ve hiçbir şey seçilmiyor. Page yaşam kuralına uymuyor ve açık bir komutla siliniyor. Page canvas'ın kendisi: seçilmiyor ve Layers'ta görünmüyor ([mvp.md](mvp.md), Pages panel).

## 1 Ekim 2026 — Prefix binding'i kesin type sınırı saymak

Generic çağrıda önceki argument'tan çıkan type, sonraki argument'ın kabul alanını belirlemiyordu. Normal checker'ın kabul ettiği record/number join ve number/angle genişlemesi değer kurucuda reddedildi. Sonraki argument alanını ve özel tercih tanığını ayır; kabulü gerçek bütün-prefix solver'ıyla kanıtla. Aynı testler eski kaynakta derlenip assertion ile kırılmalıdır.

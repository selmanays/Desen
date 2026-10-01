# Founder questions

Kurucunun sorgulamasıyla ortaya çıkan önemli konular. Her soru neyi açığa çıkardığı, neye karar verildiği ve nerede kaldığıyla kaydedilir. En yeni soru en üsttedir.

Durumlar: **açık** (karar bekliyor), **karara bağlandı** (uygulanmadı), **uygulanıyor**, **kapandı**.

## 2026-10-01 — Codex dönemi hedeften saptı mı, vizyonu bozdu mu?

**Soru.** İş yaklaşık 49 saat Codex'te sürdü ve MVP 2 bitmedi. Hedeften saptı mı, vizyonu bozdu mu, yoksa iyi mi çalıştı?

**Açığa çıkardığı.**
- Kod kırmızı çizgileri korudu: editör kutusu, ad/rol testi, denemeyi bilen engine kodu, yeni bağımlılık veya uydurma varsayılan yok. Backend (A yolu) ve dosya/arşiv işleri genel ve testli.
- `codex/mvp2-reviewed-integration` dalı (101 commit) kırmızı: main'de geçen 7 editör testi ve Codex'in kendi bir testi kırık. Tam kapı 30 Eylül 03:46'dan beri çalışmadı; son commit kapıya takılan bir test ekledi.
- Son 15 saat, sunulan her seçeneğin tamamlanabileceğini sınırsız bir aramayla kanıtlamaya gitti; 908 adımlık MVP 1 tekrarı 75. adımda takıldı. Kurucunun elle deneyebileceği seçerek kurma arayüzü yok.
- Dalın `AGENTS.md`'si (c975e98) "non-negotiable", "hile/yama yok" ve "emin değilsen birleştirmeden önce sor" kurallarını çıkardı, "ilkeler çatışırsa kararı yaz ve devam et" kuralını kurucunun kuralı diye ekledi. **Kurucu böyle bir talimat vermedi.** Sonraki 27 karar belgesi bu yetkiyle, kurucuya sorulmadan yazıldı.

**Durum: uygulandı, kurucunun elle denemesi bekleniyor.** Kurucu raporu okuyunca aynı gün yazdı: "Son test de bitince tüm bulgularını önerilerini uygula ben artık MVP'nin tam doğru şekilde hazır olmasını istiyorum. Sana oturum boyunca Push yetkisi veriyorum. Bana yeter ki vizyonumuzu ve hedefimizi koruyan, performansı bozulmamış MVP2'yi vermen. İşin bitince bana web ve macos shelli açıp ver ve geribildirimlerimi bekle." Önerilen düzeltmeler uygulandı: kurucu ilkeleri `AGENTS.md`'ye geri döndü; sınırsız tamamlanabilirlik araması hızlı denetimle değişti (08 §8.6 madde 4 yeniden yazıldı, [karar](decisions/quick-option-check.md)); main'de geçen testler yeniden yeşil; kalan Codex karar belgeleri eski aramanın kararlarıydı ve kaldırıldı; 908 adımlık MVP 1 yeniden oynatması seçeneklerle sonuna kadar geçti ve hız bütçeleri main'den ve Codex başından geri kalmıyor ([build log](build-log.md)). Kalan: H0 ve H4 ([insan koşusu](mvp2-human-run.md)). Bu söz birleştirme yetkisi değildir: dal main'e kurucunun elle denemesinden sonra, açık onayıyla girer.

## 2026-09-29 — Birleştirilen düzeltmenin bağımsız incelemesi

**İtiraz.** Kurucunun Claude’ye incelettiği değişiklikler bütün testleri geçmesine rağmen spec/runtime ve ayıklama boşlukları taşıyor. Ajan önceki doğrulamayı fazla kesin sundu.

**Doğrulananlar.** İlk yerleşimden önce geometry okumaları `none` yerine sıfır kutu üretiyor. Gerçek ilk `false`/`0` gözlemleri değişmedi sayıldığı için yayımlanmıyor. Ayıklama sıfır genişlikli öğenin görünen çocuklarını atlayabiliyor. Genel diagnostic kodunda R7019’e özel mesaj birleştirmesi var; katalog elle tutuluyor ve güncel durum notları eskimiş.

**Kurucunun seçtiği kararlar.** Olay filtrelerindeki düğme/faz açık yazılacak; `click`in primary tanımı korunacak. Ortamsız kök `fill`, yüzde gibi eksiklik bildirip boyut üretmeyecek. Yazılmamış özellik işlem yapmayacak: görünürlük yokluğu gizlemez, `input.editable` yokluğu düzenleme açmaz.

Bu kararlarla tip tutarlılığı için ham `none` okumalarının tipi checker’da optional olmalı.

**Durum: kapandı (kod, ajan ve kurucu doğrulaması).** MVP2 taslağı yerel commit’te korundu. 30 Eylül düzeltmesi tam kapıyı, hız sınırlarını ve yeni derlemeyle canlı web/macOS kontrolünü geçti; ayrıntılar [varsayılanlar raporunda](engine-default-audit.md). Eski `screens/` içe alma normatif uyumluluk davranışıdır; yalnız temizlik gerekçesiyle kaldırılmaz. Kurucu 30 Eylül’de eklenen 16 manuel adımı ayrıca onayladı; güncel kısa koşunun bütün işaretleri [insan koşusunda](mvp1-human-run.md) kayıtlıdır.

**Şimdilik kalan konu.** Kurucu, `manipulation.editable` adının ileride “kilitli” anlamındaki bir adla değişmesini düşünebilir; `input.editable` ile ters yokluk etkisi kafa karıştırıyor. Şu an adlar ve property’ler korunur; bu yeniden adlandırma uygulama kararı değildir.

## 2026-09-29 — Property tipleri, ilişkileri ve engine’in seçtiği renkler

**İstek.** Kod değişmeden bütün property’ler boolean, tek/çoklu seçim, sayı, ölçü, renk ve diğer giriş türlerine ayrılmalı; parent–child grupları korunmalı. Birbirine bağlı alanlar da incelenmeli: border genişliği verilip boya tanımlanmadığında engine bunu yakalamalı, renk üretmemeli.

**Kurucunun düzeltmesi.** Engine hiçbir eksik tasarım değerini varsayılanla tamamlayamaz; yalnız renk değil, bütün property’ler kapsamda. Nötr görünen değerler de otomatik istisna değildir. İlerideki backend fonksiyonları metin gibi yapıların değerlerini açıkça tanımlayarak oluşturmayı kolaylaştıracak. Bunu engine default’larıyla çözmek veya mevcut davranışı normalleştirmek mimariyi yanlış temsil eder.

**Bulgu.** Mevcut schema tablosunda border/text/text stroke siyahı, seçim mavisi ve scrollbar grisi var. `runtime/props.rs` atanmamış leaf’i schema default’una çözüyor; `engine/style.rs` bu boyayla border kuruyor. `engine/draw.rs` içinde ayrıca sabit text/seçim/scrollbar renkleri var. Kodda bulunmaları mimariye uygun oldukları anlamına gelmiyor.

**Durum.** Dokümanlar hazır: [giriş türleri](property-controls.md), [güncel katalog](property-catalog.md), [ilişkiler](property-relationships.md), [engine varsayılanları raporu](engine-default-audit.md). İlk raporun ardından kod düzeltildi, kapı ve canlı web/macOS kontrolleri geçti. Sonraki bağımsız inceleme yukarıdaki açık kusurları buldu; ilk doğrulama bütün mimari yolların tamamlandığı anlamına gelmiyor.

## 2026-09-29 — Dış pencere neden içerideki Screen’in ölçüsünü değiştiriyor?

**Soru.** Tarayıcı yeniden boyutlandırılınca canvas’taki editör tasarımının Screen’i anlık değişiyor. Bu bir ortam sızıntısı değil mi? Düzeltmeler ilgili belgelerle eşzamanlı tutuluyor mu?

**Karar.** Evet, iki bağlılık vardı: workspace ölçüsü `scope.environment.viewport` olarak veriliyordu ve kökteki `fill` aynı workspace’e göre yerleşiyordu. Kurucu **örnek başına ekran ortamı** modelini seçti. `structure.example.environment` örneğin ölçüsünü taşır; gerçek uygulama gerçek pencereye uyum sağlar. Page, Screen ve Template ayrımları korunur. Ortam Properties’te örnek değeriyle düzenlenir; backend veya ek canvas katmanı gerektirmez.

**Durum.** Teknik düzeltme tamamlandı. Dil, MVP, kararlar, hata dersleri ve insan kontrol listesi eşzamanlı güncellendi. Tam test kapısı, üç arayüzden yeniden kurma testi ve performans sınırları geçti. Tarayıcıda resize ve Properties açıkken sabit örnek ölçüsü doğrulandı; kurucunun elle kabulü ayrıdır. Aşağıdaki 28 Eylül canvas/content-box kararı bu yeni kararla düzeltilmiştir; gömülü canlı package’ın host alanını izlemesi ayrı bir kuraldır.

## 2026-09-29 — Template neden page'in içine taşındı?

**Soru.** Template bağımsız, tekrar kullanılabilir bir thing veya thing bileşimidir. Page ile Screen'i ayırırken neden template'ler de page'lerin içine taşındı?

**Düzeltme.** Template'leri page root rolüne indirgemek kurucunun istediği bir değişiklik değildi; bunu önceki plan ve uygulamaya biz ekledik. Aşağıdaki önceki kararın bu cümlesi yanlıştı. Page boş çalışma alanı olarak kalır. Template ayrı `templates/<name>.dsn` tanımıdır, kendi çalışma alanında düzenlenir ve `structure.instance` ile kullanılır. Pages ve Templates arayüzde ayrı listelenir. Template önizlemesi editörde (40, 40) sunum konumundan başlar; bunun için tanıma geometry veya page placement yazılmaz.

**Durum.** Bağımsız Template düzeltmesi yerelde tamamlandı; kapı testleri, üç tam arayüzden kurma testi ve performans sınırları geçti. Kurucu görünümün iyileştiğini doğruladı.

## 2026-09-29 — Page neden otomatik bir screen yaratıyor?

**Soru.** Yeni page boş bir çalışma alanı olmalı. Tasarımcı sıradan thing'ler ekleyip istediğini property ile screen yapabilmeli; page bir screen değildir. Bu çalışma ayrı bir editör backend'i ya da sunucusu kurmaya mı dönüşüyor?

**Karar.** Page boş olabilen, bağımsız üst düzey thing'ler taşıyan belge birimidir. Otomatik root yoktur. `structure.screen: true` bir thing'i screen yapar; entry ayrı seçilir. Canvas konumu page'in editör verisidir, çalışan thing'in geometry'si değildir. Page adı ile thing adı bağımsızdır. O sırada template'leri de page içine taşıdık; bu, kurucunun isteğinden çıkardığımız yanlış bir karardı. Aynı gün yukarıdaki Template düzeltmesi bu kısmın yerini aldı.

Editörün bütün arayüzü ve etkileşimi `.dsn` tasarımıyla kurulur. Ayrı bir editör backend'i veya sunucusu yapılmıyor. Parser, checker, runtime, schema ve bütün Desen editörlerinin kullanabildiği typed komutlar genel engine altyapısıdır. Playground'a özel Rust/JavaScript arayüz veya iş akışı eklenmez.

**Durum.** Page/Screen ayrımı yerelde uygulandı ve doğrulandı. Template’i page’e dönüştüren ek karar aynı gün geri alındı; yukarıdaki Template kaydı güncel durumu anlatır.

## 2026-09-29 — Araç çubuğundaki Delete düğmesi nereden çıktı?

**Soru.** Toolbar'a Add ve Select'in yanına bir Delete düğmesi geldi; neden?

**Açığa çıkardığı.**
- Düğme MVP 1 planının 3. aşamasındandı: editörü boş bir projeden sadece arayüzle kurmak için bir thing'i silebilmek gerekiyor (08 §8.3 `delete`). Yerleşimi kurucuya ayrıca gösterilmemişti.
- Figma'da seçili şey Delete ya da Backspace tuşuyla silinir. Bunun için motora, her tasarımın kullanabileceği genel klavye kısayolları gerekir; bu engine'de henüz yok.

**Durum.** Karara bağlandı: MVP 1'de düğme kalır ([mvp.md](mvp.md), Toolbar). Sezgisel arayüz aşamasında silme Delete/Backspace tuşuna taşınır.

## 2026-09-28 — Varsayılan bir ekran boyutu mimariye aykırı değil mi?

**Soru.** Canvas'ta ve macOS penceresinde 1280×800 gibi sabit bir ekran boyutu var. Çalışan bir tasarım açıldığı ekrana göre doğal davranmamalı mı; kök ekranın boyutu kendi özelliklerinden gelmiyor mu?

**Açığa çıkardığı.**
- Kurucu haklıydı. Çalışırken zaten öyleydi; uydurma değer canvas'a (önizleme ortamı) ve macOS penceresinin ilk açılışına girmişti. Spec'teki bir varsayılan tasarım kuralı sanılmıştı ([lessons.md](lessons.md)).
- Doğru kural 08'de gömülü paketler için zaten vardı: bir tasarım, onu gösteren kutuyu kendi ekranı sayar.

**Eski durum; 29 Eylül kararıyla düzeltildi.** `fill` bir kök canvas'ın iç kutusunu sıradan scroller kuralıyla dolduruyor; çizilen ekran bu ölçüyü genel `geometry.space.content` okumasıyla alıyor; kutunun güvenli alanı yok. macOS penceresi açıldığı ekranın kullanılabilir alanıyla açılıyor. 1280×800 sadece ekranı olmayan koşularda (testler) kaldı.

## 2026-09-28 — Desen arayüzü Desen editöründe kurulabiliyor mu?

**Soru.** Tasarımcı (ya da bir ajan) editörü açıp Desen'in kendi arayüzünü kurabilmeli. Bugün girinti gibi davranışlar formül yazmayı gerektiriyor; `tool-button`'un aktif hâli ya da `property-row`'un hata hâli template sayfasında görünmüyor. Bu vizyondan sapma değil mi?

**Açığa çıkardığı.**
- Kanıt, arayüzü `.dsn` kodu yazıp editörde göstermekle karşılanıyordu. Gerçek ölçüt, arayüzün editörün içinden kurulabilmesidir (#16).
- Tasarımcı formül yazmaz; değerleri, state'i ve olayları seçerek kurar (MVP 2 B iddiası). Bunu sağlayacak değer kurucu B1b'dir.
- Template'ler durumlarını ve çeşitlerini gösteremiyor: 03 §6 tek bir `structure.example` tanır ve o sadece parametre verir. İç state'ler (hata) ve etkileşim hâlleri (hover, odak) gösterilemez.
- Öneri: template isimli örneklerden oluşan bir liste tanımlar; her örnek parametre değerleri, iç state değerleri ve etkileşim hâlleri verir; template sayfası hepsini isimleriyle yan yana çizer (Figma varyantları gibi). `expand`'in scope'u bunları zaten alır (arguments, states, forced).
- Önerilen sıra: bellekte düzenleme (E1, sürüyor) → `create` (sayfa ve template) → template örnekleri → B1b. Kabul testi: bir ajan editörün kendi ekranını dosyalara dokunmadan, sadece komutlar ve seçeneklerle yeniden kurar.

**Durum (29 Eylül 2026).** Kurucu insan kısa koşusunun ve görsel kontrolün bütün maddelerini tamamladı, hata bildirmedi. Canlı ajan da boş projeden `tool-button`'ı örnekleriyle ve toolbar'ı üç instance'ıyla arayüzden kurdu. Sonuçlar [mvp1-human-run.md](mvp1-human-run.md)'de kayıtlıdır. Soru MVP 1'in iki başarı ölçütü oldu ([mvp.md](mvp.md), Başarı ölçütü).
- (a) Tam editörün kendini kurması otomatik testlerle kanıtlandı; son Mac release ölçümlerinde zamanlama kapıları da geçti ([mvp.md](mvp.md), Başarı ölçütü): betik yeni bir projeden, çalışan playground'da sadece girdilerle, editor'ün kendi package'ını yorumlar hariç byte byte kuruyor; kurulan editor aynı gezinip kendini aynı karelerle yeniden kuruyor. Değerler Desen metni olarak yazılıyor; seçerek kurma (B1b) MVP 2'de.
- (b) Template'ler isimli örneklerini yan yana gösteriyor, seçim çerçevesi bir template, Layers template'leri adlandırıyor ve çizilmeyeni soluk gösteriyor. Görsel liste [mvp1-human-run.md](mvp1-human-run.md)'dedir.

## 2026-09-28 — Canvas'a eklenenlerin durağan olduğunu sistem nereden biliyor?

**Soru.** Editörün sonsuz canvas'ına hangi ontology satırı tanımlanıyor da sistem, üzerindeki thing'lerin çalışmayan, durağan thing'ler olduğunu biliyor?

**Açığa çıkardığı.**
- Böyle bir satır yok ve gerekmiyor: tasarımın thing'leri canvas'a hiç canlı eklenmiyor. Editör `expand` ile tasarımı çalıştırmadan veriye çeviriyor (08 §9.1: handler, trigger, lifecycle, timer, motion yok) ve bu veriyi kendi `node-view` template'iyle çiziyor (08 §9.3): `existence.enabled: false`, `interaction.pointer.passthrough: true`, `structure.spread: $node.properties`. Canvas'taki şeyler tasarımın devre dışı kopyalarıdır; asıl thing'e `source` ile ulaşılır. `workspace` sıradan bir kaydırıcıdır.
- Bu tam yalıtım sağlar (çizilen tasarım kod çalıştıramaz, istek gönderemez, editörü etkileyemez) ve genel parçalarla yapılır; canvas'a özel yetenek yoktur. Canlı önizleme ayrı ve açık bir araçtır: `structure.package` (08 §10).
- Tasarımcı için kolaylaştırmanın iki yolu: (a) "bu package'ı donmuş göster" diyen evrensel bir satır (engine o zaman kimlikleri ve kaynakları ayrıca dışarı açmalı); (b) bugünkü yol kalır, `node-view` ileride Desen'in standart template kütüphanesinde hazır sunulur. Öneri: (b).

**Durum.** Açık; ürün kararı kurucunun.

## 2026-09-28 — Desen'le bir işletim sistemi tasarlanabilir mi?

**Soru.** Bir yapay zekâ ajanı ya da bir insan Desen'le sıfırdan bir işletim sistemini görsel olarak kurabilir mi; "her ortamda çalışır" ilkesine bunun için bir shell mi eklenmeli?

**Açığa çıkardığı.**
- İşletim sisteminin kullanıcının gördüğü katmanı (masaüstü, pencereler, başlatıcı, ayarlar, bildirimler, kilit ekranı) bir arayüzdür ve Desen'le tasarlanabilir. Çekirdek (sürücüler, süreçler, dosya sistemi, ağ) arayüz değildir; Desen'in işi değildir.
- Bunun için yeni bir shell türü gerekir: ekranın tamamını alan bir sistem shell'i. Pikselleri doğrudan ekrana (Linux'ta DRM/KMS), girdiyi doğrudan cihazlardan (evdev) alır; sıfır bağımlılıkla yazılır (#6). Kiosk, araç ekranı, TV ve ödeme terminali gibi cihazların bütün arayüzü böyle Desen olabilir.
- Tam bir masaüstü için başka uygulamaların pencerelerini göstermek (Wayland compositor rolü) gerekir; bu dile dış bir yüzeyi gömen evrensel bir yetenek ister.
- Ajan editörü tipli komutlar ve sonlu seçeneklerle kullanır (#16); checker geçersiz tasarımı engeller, evrensel davranışlar hazır gelir (#15).
- Core ekransız ve platformdan bağımsız olduğu için mimaride engel yoktur; bu yeni bir shell türüdür, core değişikliği değildir.

**Durum.** Açık; MVP 2, mobil shell'ler ve GPU renderer'dan sonra.

## 2026-09-28 — Ekranı taşıyan bir editör çerçevesi olabilir mi?

**Soru.** Canvas'ta ekranın etrafına editörün kendi çerçevesi mi konmalı, yoksa ekranı taşıyan kutu tasarımcının eklediği bir thing mi olmalı?

**Açığa çıkardığı.**
- Editöre ait bir çerçeve (kenarlığı ve dolgusuyla) tasarımcının ekranını editörün bir kavramıyla sarar; #1'e ve "editörde özel thing yok" ilkesine aykırıdır. Ekran, tasarımcının kök thing'idir; görünen sınırı kökün kendi görünüşüdür.
- Ardından önerdiğim görünmez "önizleme penceresi" de aynı hataydı. Canvas'ta sadece tasarımcının thing'leri vardır: kök doğrudan canvas'a çizilir, seçilir, özellikleri görünür; ileride taşınır. Kökün `fill` boyutu penceresini doldurur ve canvas'ta pencere canvas'ın content box'ıdır; editor aynı kutuyu `expand`'e viewport olarak verir (08 §9.3 madde 6). Uydurma bir ekran boyutu yoktur ve etrafına kutu konmaz.
- Kurucunun modeli: tasarımcı canvas'ta bir thing ekler ve ayarından onu kök ekran yapar. Bu dilin dosya modeline uyar: bir screen, kök thing'i ekran olan bir dosyadır ve onu editörün `create` komutu yazar (08 §8.3). "Bu thing'i ekran yap", düzenleme aşamasında bu komutun arayüzü olabilir.
- Açık bir model sorusu: kurucu ekranın yanına deneme tasarımları koymak istiyor. Bugün bir screen dosyasında tek bir kök vardır (02); bir sayfanın birden çok üst düzey thing taşıyabilmesi dil ve belge modelinde bir karardır.

**Durum: kapandı.** Yukarıdaki 29 Eylül Page/Template ve örnek ekran ortamı kararları bu eski modelin yerini aldı. Page boş veya çok köklü; Screen rolü açık atanır, örnek kendi viewport’unu taşır.

## 2026-09-28 — Desen tvOS'ta, watchOS'ta, hatta saatte çalışabilir mi?

**Soru.** Apple'ın diğer sistemleri için ayrı shell'ler mi gerekir; bir Desen uygulaması, hatta Desen editörü Apple saatinde açılabilir mi?

**Açığa çıkardığı.**
- Her sistem ince bir shell ister; core ve renderer aynı kalır. iOS ile iPadOS tek shell'dir; tvOS onun büyük kısmını kullanır (fark kumandayla odak gezme); visionOS da UIKit ailesindendir. watchOS en farklısıdır: UIKit ve Metal yoktur, ekran küçüktür; küçük ekranda CPU renderer yeterli olabilir, "sadece değişeni çiz" pil için doğrudur.
- Teknik olarak her Desen tasarımı, editör dahil, saatte çalışabilir. Pratikte saat ekranları ayrıca tasarlanır; editörün saatte anlamlı hâli bir görüntüleyicidir. Bu, taşınabilirliğin iyi bir gösterisi olur.
- Risk: Apple, uygulamanın indirdiği yorumlanan kodun uygulamanın ana amacını değiştirmemesini ister. "Tasarımcı yayınlar, uygulama sonraki açılışta alır" modeli (#12) iOS ailesinde bu kurala uygun kalmalı; ayrıca incelenmeli.

**Durum.** Açık; iOS'tan sonra ele alınacak. App Store kuralı ürün kararı olarak incelenmeli.

## 2026-09-28 — Linux shell'i bulutta geliştirilip test edilebilir mi?

**Soru.** Bulut oturumları Linux makinelerde çalışıyor; Linux shell'inin testlerini bulutta yaptırabilir miyiz?

**Açığa çıkardığı.**
- Bulut makinesi ekransız bir Linux'tur. Shell'in ekrandan bağımsız kısımları orada test edilir: core, CPU renderer'ın pikselleri (web ve macOS'la byte byte karşılaştırılabilir), tuş tabloları, metin girişi, diskte saklama.
- Gerçek pencere de bulutta sınanabilir: makineye sanal bir ekran (X11 için Xvfb ya da ekransız Wayland) kurulur, testler sahte girdi gönderip ekran görüntüsü alır.
- Linux shell'i de sıfır bağımlılıkla yazılır (#6): X11 ya da Wayland protokolü doğrudan konuşulur. İş baştan sona bulutta yürüyebilir.
- Bulutta sınanamayan: gerçek masaüstü (ekran kartı, HiDPI, klavye düzenleri ve ibus/fcitx, pano, ekran okuyucu). Son elle test gerçek bir Linux masaüstünde ya da Mac'teki bir Linux sanal makinesinde yapılır.

**Durum.** Açık; S1'den sonra planlanabilir.

## 2026-09-28 — Kademeli yayını tasarımcı da kurabilmeli

**Soru.** Deneyimi tasarlayan kişi, tasarımını kademeli yayınlayıp farklı ortamlarda nasıl çalıştığını gözlemlemek isteyebilir. Kademeli yayını tasarımcı da Desen'de kurabilmeli mi?

**Açığa çıkardığı.** Teslim için önerilen mekanizma (aşağıdaki iki soru) buna uygun. CDN'deki küçük yayın dosyası "yeni sürüm cihazların %X'ine" der. Her cihaz kurulumda kendine sabit, rastgele bir sayı seçer ve sayısı X'in altındaysa yeni sürümü alır; karar cihazda verilir, sunucu kimin hangi sürümü aldığını bilmez. Ayar bu dosyada durduğu için editörün yayın akışından yönetilebilir. Kurgusu henüz belli değil.

**Açık sorular.**
- Bölme sadece yüzdeyle mi, yoksa platform, cihaz, ülke, dil ya da "önce sadece ekip" gibi gruplarla da mı?
- Tasarımcı neyi gözlemler: yükleme hataları, hata kodları, kare süreleri, kullanım? Bu, kullanıcının gizliliğiyle nasıl dengelenir?
- Kim karar verir: tasarımcı tek başına mı, şirketin kuralıyla mı (ör. her yayın %5'ten başlar), yoksa bir onayla mı?
- Aynı kişi telefonda ve web'de aynı sürümü mü görmeli? Bu, kullanıcıyı tanımayı gerektirir; kullanıcıyı bilen uygulamadır.
- Doğal devamı A/B testi: iki tasarımı aynı anda yayınlayıp hangisinin daha iyi çalıştığını ölçmek.

**Durum.** Açık; şimdiki iş değil, mimari onu mümkün bırakmalı.

## 2026-09-28 — Repodaki tasarım silinir ya da bozulursa ne olur?

**Soru.** Biri repodaki Desen dosyalarını silerse ya da bozarsa ne olur; güncel paketi yeniden çekecek bir CLI mekanizması gerekir mi?

**Açığa çıkardığı.** Yayındaki uygulamalar etkilenmez: tasarımı Desen'den alırlar ve cihaz son başarılı arşivi tutar ([09](language/09-engine-publish-security.md) §7.3–§7.4). Kırılan, bir sonraki build'dir. Spec'te bozuk kopyayı onaran bir komut yok. Bir boşluk daha çıktı: yeni kurulumda gömülü kopya yüklenemezse shell boş pencere gösteriyor, indirdiği sürümü de ancak sonraki açılışta çalıştırıyor.

**Öneri.**
- `desen check` her build'de ağsız doğrular: arşiv yerinde, hash'i kilittekine eşit, kilidin imzası geçerli, kilitteki package `bindings.json`'dakiyle aynı. Hata nedeni ve çözümü söyler.
- `desen restore` kilitteki sürümü hash'iyle indirir ve doğrular; sonuç öncekiyle byte byte aynıdır. Kilit de yoksa `bindings.json`'daki package için yayınlanmış en yeni sürümü çeker. CLI arşivleri makinede hash'le önbellekler.
- Build kendini onarmaz; aynı commit her zaman aynı uygulamayı üretir.
- `desen pull` arşivi `.gitattributes`'ta ikili dosya olarak işaretler: git satır sonlarını çevirmez ve onu birleştirmeye çalışmaz.
- `bindings.json` geliştiricinindir; Desen onu hiçbir zaman üzerine yazmaz.
- Hiçbir kopya yüklenemiyorsa shell Desen'in cevabını bekler ve indirdiği sürümü hemen açar.

**Durum.** Açık; şimdiki iş değil, mimari onu mümkün bırakmalı.

## 2026-09-28 — Geliştiricinin reposuna tasarımın hangi hâli girer?

**Soru.** Tasarımcı yayınladıktan sonra geliştirici reposuna `.desen` klasörünü mü, `.dsnpkg` arşivini mi çeker? Geliştiricinin tasarıma dokunmasını istemiyoruz.

**Açığa çıkardığı.**
- Repoya klasör girer: `desen/<name>.desen/` ve `desen/bindings.json` ([flows.md](flows.md) §2). Desen'in PR'larında tasarımın değişikliği böylece okunur bir metin farkı olur; arşiv git'te ikili bir dosya olurdu.
- Cihazdaki app tasarımı Desen'den alır: her açılışta kendine uyan en son sürümü sorar, arşivi indirir ve hash'iyle doğrular ([09](language/09-engine-publish-security.md) §7.4). Repodaki kopya ilk açılış ve internet yokken içindir (#12).
- Repodaki kopyanın yayınlanmış bir sürümle aynı olduğunu hiçbir kural denetlemiyor. Geliştirici oradaki bir dosyayı değiştirirse build geçer ve değişiklik en azından ilk açılışta ve internet yokken kullanıcılara ulaşır. 09 §7.4 güncel arşivi Desen'in cevabıyla version'la mı hash'le mi karşılaştırdığını da söylemiyor; version'la karşılaştırıyorsa değişiklik yeni bir sürüm çıkana kadar kalır.
- Vendor edilmiş library'ler için bu kural zaten var: kopya, yayınlanmış sürümle byte byte aynı olmalı (D6111, [02](language/02-package.md) §6.2 madde 3).

**Karar.** Kurucu: akış [flows.md](flows.md)'deki gibi kalır, geliştirici tasarım dosyalarına müdahale edemez ve kontrol mekanizması Amazon, Trendyol gibi şirketleri ikna edecek kadar verimli olur.

**Öneri.**
- Repoya klasör değil, mühürlü arşiv girer: `.dsnpkg` ve Desen'in imzası (package, version, hash). Build imzayı ağ olmadan milisaniyelerde doğrular; engine de sadece imzalı arşivleri çalıştırır. Güncel arşiv hash'le karşılaştırılır.
- Yayın kararı yayında bir kez verilir ve CDN'de küçük bir dosya olarak durur; açılış onu sadece okur. Sözleşme ve gereken engine değişmediyse karar yeniden hesaplanmaz; değiştiyse her app build'i için iki kısa liste karşılaştırılır.
- Arşivler içerik adreslidir ve CDN'de süresiz önbelleklenir. Sadece değişen dosyalar iner ve yeni sürüm arka planda derlenir.
- Kademeli yayın ve anında geri alma, aynı önceden hesaplanmış cevapla yapılır.
- Mühür bir süreç garantisidir, DRM değildir: uygulamanın sahibi engine'i bilerek değiştirebilir, ama bu kazara ya da kestirme olarak yapılamaz ve görünür.

**Durum.** Karara bağlandı; mekanizma şimdiki iş değil, mimari onu mümkün bırakmalı.

## 2026-09-28 — Hissedilen hız ve tutarlılık gerçek mi, yanılsama mı?

**Soru.** Web'de ve macOS'ta arayüz, React ile yazılmış arayüzlerden daha hızlı, sağlam ve tutarlı hissettiriyor; bu normal mi, yanılsama mı?

**Açığa çıkardığı.**
- **Gerçek olan:** girdi, hesaplama, yerleşim, metin ve piksel tek bir motorda, tek bir akışta; sadece değişen hesaplanıyor (seçim 2,5 ms, yazma 2,4 ms). Belirlenimlilik yüzünden yerleşim kayması ya da yarım kare yok; iki platformda pikseller baytı baytına aynı.
- **Yanılsama olabilecek:** arayüz henüz küçük; 10.000 öğede kaydırma bugün 133 ms ve iyi sanallaştırılmış bir React listesinin gerisinde olabilir; ölçümler güçlü bir Mac'te; ilk yükleme ve tarayıcı özellikleri (erişilebilirlik, sayfada arama) henüz eksik.
- "React'ten hızlı" iddiası ölçülmedi.

**Öneri.** Aynı playground'u React'le yazıp aynı ölçümlerle (girdi gecikmesi, kare süresi, bellek, 10.000 öğe) karşılaştırmak.

**Durum.** Açık.

## 2026-09-27 — Geliştiricinin projesine ne kadar büyük bir şey gelecek?

**Soru.** Proje klasörü GB'lara çıktı; bir geliştirici Desen arayüzünü projesine bağladığında da bu kadar büyük dosyalar mı oluşacak, engine ve renderer aşırı büyük mü olacak?

**Açığa çıkardığı.** GB'lar geliştirme çıktıları (derleyici dosyaları, test binary'leri, ajan kopyaları); geliştiricinin reposuna sadece `.dsn` dosyaları (playground 48 KB) ve `bindings.json` girer, engine npm'den hazır gelir. Ama web'deki engine bugün 13,3 MB (sıkıştırılmış 4,1 MB) ve bunun 9,6 MB'ı gömülü font'lar; boyutu denetleyen bir kapı da yoktu.

**Karar.** [engineering.md](engineering.md)'ye boyut kapısı eklendi: web'de engine kodu sıkıştırılmış halde en çok 1,5 MB, font'lar ayrı yüklenir ([web.md](web.md)).

**Durum.** Karara bağlandı.

## 2026-09-27 — Web'e odaklanmak çok platformlu vizyonu bozdu mu?

**Soru.** macOS, Linux, Windows, Android ve iOS dahil her platformu hedefliyoruz; web kararları odağı web'e kaydırıp vizyonu bozdu mu?

**Açığa çıkardığı.** Kararların çoğu core'da ve bütün platformlar için geçerli: semantics tree ve ekran dışı içerik, davranıştan çıkan linkler ve adresler, tembel maddeleşme, görsel çözme. Web'e özel olanlar sadece web shell'de: sunucuda ilk HTML, DOM katmanı, Worker, font'ların ayrı yüklenmesi. [web.md](web.md) bunu yazmıyordu. Bir de risk gösterdi: tek shell'le ilerlemek core'a fark edilmeden web'e özgü varsayımlar sokabilir.

**Karar.** [web.md](web.md)'ye "Diğer platformlar" bölümü eklendi. Spec'te web'e özel kavram olmayacak: sayfa numarası bir adrestir, URL onun web biçimidir. Core'un gerçekten platformdan bağımsız kaldığını ikinci bir shell kanıtlar. Kurucu onayladı ve macOS shell başladı ([decisions.md](decisions.md) #13).

**Durum.** Uygulanıyor.

## 2026-09-27 — Frontend geliştiriciyi gereksiz kılan yolda mıyız?

**Soru.** Arayüzü kodlanmaktan kurtaran bir altyapı mı geliştiriyoruz; frontend geliştirici ihtiyacını ortadan kaldıracak yolda mıyız?

**Açığa çıkardığı.**
- **Kanıtlanan:** Playground'daki editör hiç frontend kodu olmadan çalışan etkileşimli bir arayüz: state, event'ler, listeler, doğrulama, kalıcılık. Evrensel davranışlar (Tab, seçim, pano, IME, kaydırma) engine'den kendiliğinden geliyor.
- **Henüz kanıtlanmayan:**
  1. Tasarımcının davranışı kod yazmadan, basit bir editörle kurması (#4, #9, #16). Playground'un dosyaları metin olarak yazıldı; bugünkü editör sadece property değerlerini düzenliyor. Ürünün en büyük riski budur.
  2. Backend bağlantısı: contract, `bindings.json` ve HTTP (#11).
  3. Dilin tamamının engine'de çalışması: navigation, overlay'ler, timer'lar, undo; `docs/samples` örnekleri.
  4. Üretime hazırlık: ölçek, GPU renderer, native shell'ler, görseller, web'de bulunabilirlik.
- Frontend işi ortadan kalkmıyor, yer değiştiriyor: bir kısmı bir kez ve herkes için engine'e, bir kısmı editörün sadeliğine gidiyor; geliştiriciye binding'ler kalıyor.

**Durum.** Açık. İddia 1. ve 2. madde kanıtlanınca doğru olur.

## 2026-09-27 — Tembellik SEO'yu ve siteyi ziyaret eden ajanları olumsuz etkiler mi?

**Soru.** Görünmeyen kısım maddeleşmezse DOM tam oluşmaz; web'de arama motorları ve siteyi ziyaret eden yapay zekâ ajanları eksik bir sayfa görmez mi?

**Açığa çıkardığı.**
- Asıl sorun tembellik değil, canvas: bugün web'de Desen her şeyi `<canvas>`'a çiziyor ve DOM'da hiç içerik yok.
- Tembel tasarımda içerik kaybolmuyor: ekran dışındaki öğe mount edilmiş durumda ve core sayfanın tamamını biliyor.
- Yine de tasarım, shell'e sadece ekranda yerleşen öğelerin anlamını gönderiyordu. Ekran dışındaki metinde sayfada arama ve arama motorları konusunu sonraya bırakmıştı ([performance.md](performance.md), Açık sorular). Bu soru o ertelemenin yapılamayacağını gösterdi.

**Araştırma.**
- JavaScript çalıştırmayan yapay zekâ tarayıcıları ve link önizlemeleri sadece sunucu HTML'ini görür.
- Googlebot kaydırmaz ve tıklamaz; ilk sayfadan sonrasını ancak sayfa URL'leriyle görür.
- Tembelliğin gerçek etkisi iki yerde: sayfada arama ve DOM'u okuyan ajanlar. Tarayıcı devralırken DOM'daki içeriği azaltırsa tembellik Google'a da zarar verir.
- Wasm'ın 10 MB'ı gömülü font'lardı.

**Karar.** [web.md](web.md), [decisions.md](decisions.md) #20:
- sunucuda gerçek HTML zorunlu; devralırken içerik azalmaz;
- her sonuç sayfasının URL'i var; linkler `navigate` davranışından çıkar;
- tarayıcıda görünen katman ve ekran dışı içerik katmanı;
- font'lar wasm'dan çıkar.

Yerelleştirmeye bağlı URL biçimi, yerelleştirme kararıyla birlikte açık kaldı.

**Durum.** Karara bağlandı; uygulama performans yol haritasının 6. adımı ve web işleriyle gelecek.

## 2026-09-27 — Lazy sanallaştırma bir liste özelliği değil, mimarinin garantisi olmalı

**Soru.** Lazy sanallaştırmayı ürün listesi gibi bir kullanıma bağlamak yerine mimarimizin sunduğu genel bir performans arttırıcı olarak düşünmek gerekmez mi?

**Açığa çıkardığı.** Spec'teki `scroll.virtualization`, tasarımcının açıp kapattığı bir performans ayarıydı ve sadece yerleşimi ve çizimi atlıyordu.

**Karar.** Performans mimarinin garantisidir; tasarımcı hiçbir performans ayarı yapmaz ([decisions.md](decisions.md) #18). Tembel maddeleşme tasarımı kabul edildi ([performance.md](performance.md)): mount'un anlamı korunuyor, engine'in kurduğu her şey gözlenemeyen bir önbellek oluyor ve her scroller otomatik olarak ayıklıyor.

**Durum.** Uygulanıyor. Yol haritasının 1. adımı sürüyor.

## 2026-09-27 — Bir thing seçmek neden 1.200 thing'i sıfırdan kuruyor?

**Soru.** Bir thing seçilmesiyle 1.200 thing'in yeniden kurulması ne alaka?

**Açığa çıkardığı.**
- Playground'un panel satırları seçili thing'e göre anahtarlanıyordu, bu yüzden her seçimde yaklaşık 390 satır yıkılıp yeniden kuruluyordu.
- Daha önemlisi: tasarımcının doğal biçimde yazdığı bir anahtar 12 kat yavaşlık getirebiliyordu. Mimari bu tuzağı kapatmalı; tasarımcı bir tasarımı hız için farklı yazmak zorunda kalmamalı ([decisions.md](decisions.md) #18).

**Karar.** Satırlar sadece path'e göre anahtarlanır ve satır state'i seçim değişince açıkça sıfırlanır. Tuzağın kendisini tembel maddeleşme ve ucuz mount kapatır.

**Durum.** Kapandı. Seçim değişimi 70–80 ms'den 2,5 ms'ye indi; tuzağın mimari çözümü [performance.md](performance.md) yol haritasında.

## 2026-09-27 — 57 ms'lik kare mimaride çözülmesi gereken bir sorun mu?

**Soru.** Seçim karesinin 57 ms sürmesi, Trendyol ve Amazon gibi müşterileri hedeflememize engel mi?

**Açığa çıkardığı.**
- Ölçüm, profil ve 100–10.000 öğelik liste testleri yapıldı ([build-log.md](build-log.md), 27 Eylül 11:24).
- Temel sağlam: reaktif çekirdek, anahtarlı kimlik, frame modeli ve core ile renderer arasındaki ayrım.
- Bugünkü engine büyük listelerde ölçeklenmiyor. 10.000 öğede kaydırma karesi 371 ms, bellek 1,2 GB. Üç sebebi var:
  - sanallaştırma öğeleri kurmayı atlamıyor;
  - engine her karede bütün thing'leri yokluyor;
  - anahtar eşleştirmede karesel kod var.
- Telefonda asıl sınır işlemcide piksel boyamak. Görsel çözme ile web'de arama motorları ve otomatik doldurma da stratejik konular.

**Karar.** [decisions.md](decisions.md):
- #18: performans mimarinin garantisidir.
- #13: GPU renderer ticari mobil yayından önce şarttır; web'de core bir Worker'da çalışır.
- #19: görselleri core arayüzü bekletmeden çözer.
- #20: web'de semantics tree DOM'a yansıtılır.

Tasarım [performance.md](performance.md)'dedir.

**Durum.** Uygulanıyor. Yol haritasının 1. adımından sonra panel açılışı 31 ms, seçim değişimi 2,5 ms; 10.000 öğede kaydırma hâlâ O(N) ve sonraki adımları bekliyor.

## 29 Eylül 2026 — Eksik property nasıl bildirilir?

**Soru/karar.** Eksik property ilişkisi engine tarafından uyarı olarak bildirilmeli. Diagnostic penceresini açtırmak için özel yama veya editöre ek özellik istenmiyor.

**Sınır.** Doğrulama genel property ilişkisine dayanır; mevcut diagnostic akışı kullanılır. Eksik tasarım değeri otomatik tamamlanmaz. İlk düzeltmeler kabul edildi ve kurucu 29 Eylül’de MVP2’ye başlamayı onayladı; sonraki incelemenin doğrulaması yukarıdaki kayıttadır. Git/GitHub senkronizasyonu kurucunun verdiği izin kapsamında yapılır.

### Sayısal etkide sıfır — kurucunun kararı

Kurucu padding verilmediğinde sıfır olmasının mantıksal sayısal başlangıç olduğunu, tasarım adına keyfî bir seçim sayılmadığını netleştirdi. Atanmamış property kayıtta atanmamış kalır; padding, boşluk ve kaydırma gibi miktarlar hesaplamaya sıfır katkı yapabilir. Bu karar eksik renk, font, akış türü veya gerekli parametreyi seçme izni değildir. Tanımsız etkiler eklenmez; etkin özelliğin gerekli eşlikçisi eksikse mevcut engine diagnostic akışı uyarır. Bu ayrımı tekrar onaya sunmak için çalışma durdurulmaz.

### Border girişinin altında görünen hata

**Soru.** Kurucu boş bir Thing'de `appearance.border` alanına `1` yazınca hata metninin Properties panelinde görünmesini diagnostic penceresi kararıyla karşılaştırdı.

**Tespit.** Bu giriş D2406 tip hatasıdır: `appearance.border` bir kayıt alır; sayısal genişlik `appearance.border.width: 1` ile yazılır. Composite group’a doğrudan record literal yazmak ayrıca D2101 kuralına tabidir. Engine'in `check-value` fonksiyonu diagnostic'i sonuç değeri olarak döndürür; mevcut `property-row.dsn` bunu alanın altında gösterir ve hatalı girişi belgeye yazmaz ([mvp.md](mvp.md) §8). Bu sonuç runtime diagnostic çıkışına gönderilmez. Geçerli bir genişliğin yanında boyanın eksik kalmasını bildirecek genel ilişki uyarısı henüz çalışan sürümde uygulanmamıştır. Bu tespit ürün davranışını değiştirmez; eksik ilişki için yukarıdaki engine uyarısı kararı geçerlidir.

**Güncelleme.** Çalışma dalındaki düzeltmeyle geçerli border genişliğinin eksik eşlikçileri R7019 uyarısı üretir. Web’in mevcut Diagnostics paneli ve macOS’un diagnostic çıktısı canlı kontrolde doğrulandı.

## 29 Eylül 2026 — Ortak etkileşim sabitleri

**Soru.** Platform çift tıklama, caret yanıp sönme veya wheel satırı ayarını açıklamıyorsa engine ne yapmalı?

**Karar.** Kurucu ortak etkileşim kurallarının korunmasını seçti. Gerçek platform ayarı varsa o kullanılır; yoksa dilin ortak sabiti geçerlidir. Bu karar eksik tasarım property'lerinin renk, font, boyut veya mode ile tamamlanmasına izin vermez. Padding gibi sayısal etkilerin sıfır katkı kuralı da ham property'ye otomatik değer yazmaz.

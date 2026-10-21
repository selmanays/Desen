---
type: record
status: historical
scope: core
---

# Desen vizyon hedefi değerlendirmesi

Bu, 15 Ekim 2026 tarihli araştırma ve görüş kaydıdır; güncel kapsam veya kabul kararı değildir. Sonraki değişiklikler için [bugünkü kapsamı](../engine-scope.md) ve [test rehberini](../tests.md) oku. App hız hedefleri ve kendini baştan kurma test hattı 16 Ekim'de kaldırıldı; vizyon korunur.

Kaydedilme tarihi: 15 Ekim 2026

## Mevcut durum ve vizyona uzaklık

**Yönümüz vizyona uygun. Çalışan ve önemli bir temelimiz var; ancak anlattığın altyapıyı genel kullanıma hazır sunabilecek noktada henüz değiliz.** Bugünkü aşamayı **“mimarisi çalışan, ilk ciddi uygulamasıyla sınanan altyapı”** olarak tanımlarım.

Bunu mevcut kaynak, kapsam belgeleri ve kayıtlı test sonuçlarına dayanarak söylüyorum; bu incelemede yeni test veya performans ölçümü çalıştırmadım.

### Neyi gerçekten başarmışız?

#### 1. Tasarım ile çalışan ürünün ortak temeli var

App’in arayüzü Desen ile tanımlanıyor. Genel motor, editörün tasarımından ve hesap hizmetlerinden ayrı tutuluyor. Bu ayrım, aynı altyapının başka ürünlerde kullanılabilmesi için doğru temel. [Kaynak sınırları](../decisions/app-source-boundary.md)

Daha önemlisi, editörün kendi arayüzü üzerinden yeniden kurulmasını; ortaya çıkan ürünün kaynak, kare, piksel ve davranış çıktılarının karşılaştırılmasını sağlayan testler mevcut. Bu, senin vizyonun açısından güçlü bir mimari kanıt. **Fakat belirli bir kurulum betiğinin başarısı, AI’ın serbest bir ihtiyacı anlayıp herhangi bir uygulamayı üretebildiğini henüz kanıtlamıyor.** [Test hattının tarihsel kaydı ve kaldırılması](../tests.md#1617-ekimde-kaldırılanlar)

#### 2. İnsan ve AI’ın aynı belgeyi değiştirebilmesinin zemini var

Genel düzenleme komutları, tipli seçenekler ve geçersiz değişikliği reddeden kontroller uygulanmış. AI desteği sonradan eklenirken ikinci bir belge modeli kurmak zorunda kalmayacak şekilde ilerlenmiş.

Ancak kodun kendisi, seçenek modelinin yapısal bölümünün tamamlandığını; ifadeler, eylemler ve bildirimler için adım adım değer kurucunun henüz eksik olduğunu söylüyor. **Komut altyapısına, tam üretim yeteneğinden daha yakınız.** [Editor modeli](../../crates/desen-core/src/editor/mod.rs#L1)

#### 3. Editörden bağımsız çalıştırma yolu gerçek

Paket çekme, doğrulama, bağlantıları tanımlama ve bağımsız CLI ile çalıştırma yolu var. Bu, Desen’in bir editör dosya biçiminin ötesine geçtiğini gösteriyor.

Dağıtım kanallarının olgunluğu ise eşit değil: npm belgesi yayımlanmış paketin eski runtime içerdiğini ve yeni SDK hazırlığının henüz npm’e yüklenmediğini belirtiyor. [CLI ve SDK durumu](../../npm/desen/README.md)

### Vizyonun önünde hangi büyük mesafeler kalmış?

| Alan | Bugünkü değerlendirmem |
|---|---|
| **Dil ve ortak belge modeli** | Çalışan temel var. |
| **Çalışan ürünü editörde düzenleme** | Mevcut kapsamda güçlü kanıt var. |
| **AI’ın üretip tekrar geliştirmesi** | Araç temeli var; ürünleşmiş, uçtan uca model kanıtı eksik. |
| **Genel uygulama yetenekleri** | Önemli parçalar henüz uygulanmamış. |
| **Her ortamda güvenilir çalışma** | Web/macOS temeli var; geniş platform vaadi için erken. |
| **Ticari kullanıma hazır deneyim** | Performans ve insan kabulü açıkları sürüyor. |

Özellikle **genel uygulama yeteneklerindeki eksikler küçük rötuşlar değil**:

- Görsel ve asset gösterimi, bazı görsel özellikler.
- Tasarım değişkenleri, token ve modlar.
- Veri kaynakları, stream, pagination ve credential işlemleri.
- Paket bağımlılıkları ve kütüphaneler.
- Touch ve erişilebilirlik ağacının platforma bağlanması.

Bunlar kapsam belgesinde açıkça dışarıda bırakılmış; desteklenmeyen bazı dil yapıları kodda da reddediliyor. Dolayısıyla **dilin tarif edilmiş olmasıyla motorun bütün dili çalıştırmasını ayrı değerlendirmeliyiz.** [Motor kapsamı](../engine-scope.md#L328), [uygulanan sınırlar](../../crates/desen-core/src/compile/support.rs#L1)

### AI vizyonuyla ilgili önemli bir ayrım da var

Mevcut AI belgesi, App içinde tasarım araçlarını seçerek kullanan bir ajanı anlatıyor. Senin tarif ettiğin vizyon ayrıca **dışarıdaki modellerin Desen üretmesini ve mevcut Desen ürünlerini geliştirmesini** kapsıyor.

Bu iki yol birlikte çalışabilir. Fakat dış modeller için giriş noktası, örnekler, doğrulama/düzeltme döngüsü ve karşılaştırmalı üretim testleri ayrıca ürünleştirilmeli. Mevcut ajan belgesi bunu tamamlanmış bir yetenek olarak sunmuyor. [AI planı](../agent.md)

### Şu anki performans işi doğru yatırım mı?

**Evet.** Genel denetimi ve hesaplamayı değişen işle orantılı hâle getirmek, bütün Desen ürünlerine fayda sağlayabilecek bir yatırım.

Ancak son belgelenmiş kabul ölçümlerinde seçim yaklaşık **13–14 ms**, property kaydı **51–53 ms**, editöre dönüş **357–360 ms**. Son iki hedef açık. Bunlar soğuk web açılışının veya gerçek tarayıcı kaydırma akıcılığının kabulü de değil. [Ölçüm kaydı](../performance.md#L11)

### Ne kadar yakınız?

**Sınırlı kapsamlı bir AI üretim pilotunu sınayabilecek temele yakınız. Genel amaçlı, her ortamda hazır çıktı veren platforma henüz yakın olduğumuzu söylemem.** Kalan işin içinde hâlâ temel yetenek geliştirme var.

Bence sıradaki en değerli kanıt şu olmalı:

> İki farklı model aynı gerçek uygulamayı Desen ile üretsin; tasarımcı arada düzenlesin; modeller bu değişiklikleri koruyarak geliştirsin; uygulama gerçek veriye bağlanıp desteklenen ortamlarda çalışsın.

**Özetle: Vizyona aykırı bir temel görmüyorum. Mimari iddianın önemli bölümünü göstermişiz; şimdi bunun farklı uygulamalarda, modellerle ve gerçek kullanım koşullarında tekrar edebildiğini kanıtlamamız gerekiyor.**

## Pazar fırsatı ve hedef konumlandırma

**Evet, Desen için anlamlı bir pazar fırsatı görüyorum. Tarif ettiğin vizyon, makalenin anlattığı değişime uygun bir yerde duruyor.** Fakat başarıyı “AI arayüz üretebiliyor” özelliği getirmeyecek. Desen’in, üretilen arayüzün çalıştırılması, değiştirilmesi ve sahiplenilmesinde belirgin bir üstünlük sağlaması gerekecek.

Desen’i burada **dil, çalıştırma altyapısı ve insanla AI’ın birlikte üretim ortamı** olarak değerlendiriyorum. Editör, bu bütünün önemli bir parçası.

### Makalenin gösterdiği tehdit ne kadar gerçek?

Makaleden çıkardığım güçlü sonuç şu: **Bir yazılımın özelliklerini yeniden üretmenin maliyeti düşüyor.** Bu durum, değerinin büyük bölümünü standart ekranlar ve kolay taklit edilen özelliklerden alan ürünleri fiyat baskısına sokabilir.

Ancak makaledeki “SaaS’ın büyük bölümü yok olacak” tahminleri ölçülmüş pazar sonuçları değil. Yazarın gözlemlerini, örneklerini ve gelecek öngörülerini ayırarak okumak gerekiyor. Makale PDF (15 Ekim incelemesinde kullanılan kişisel PDF; kaynak yedeğinde korunur)

İki somut ayrıntı bu ayrımı gösteriyor:

- Makaledeki Adobe alternatifleri ailesinden **EffectCraft**, kendi açıklamasında hâlâ alpha olduğunu ve müşteri işlerinde After Effects’in yerini almaya hazır olmadığını söylüyor. Hızlı geliştirme gerçek; profesyonel eşdeğerlik henüz kanıtlanmış değil. [EffectCraft’ın durum açıklaması](https://github.com/storytold/effectcraft#where-it-stands)
- **Claude Dashboards** gerçekten veriye bağlanıp arayüz üretiyor. Anthropic bunu hızlı ve keşif amaçlı sorular için konumlandırıyor; daha derin analizlerde mevcut araçlara aktarımı destekliyor. [Anthropic’in duyurusu](https://claude.com/resources/articles/dashboards-and-motion)

Dolayısıyla tehdidi ciddiye alıyorum. Fakat “artık bütün yazılım kolayca değiştirilebilir” sonucuna katılmıyorum. Çalışan ilk örnek ile yıllarca güvenle kullanılan ürün arasında hâlâ önemli bir mesafe var.

**Desen’in fırsatı bu mesafeyi kısaltmak olabilir.**

### Desen’in asıl değerini nerede görüyorum?

Senin tarif ettiğin zincir şu:

**İhtiyaç → AI’ın Desen üretmesi → doğrudan çalışan arayüz → tasarımcının aynı ürünü düzenlemesi → yeniden yayımlama**

Bu zincirde tasarım, uygulama ve sonraki değişiklikler aynı yapıda kalabiliyorsa ciddi bir değer ortaya çıkar.

Örneğin AI bir müşteriye özel teklif hazırlama arayüzü üretsin. Tasarımcı düzeni ve etkileşimi değiştirsin. Daha sonra başka bir model yeni bir karşılaştırma adımı eklesin. Ortaya çıkan ürün, desteklenen ortamlarda aynı işlevleri koruyarak çalışsın.

Buradaki ekonomik fayda yalnız ilk ekranın hızlı hazırlanması değildir:

- Tasarımın ayrı bir uygulamaya yeniden çevrilmesi gerekmez.
- İnsan müdahalesi sonraki AI değişikliklerinde korunabilir.
- Model değişse bile ürünün kaynak yapısı devam eder.
- Bir hata, tasarımda mı uygulamada mı oluştu diye iki ayrı yapıda aranmaz.

**Editörün stratejik önemi de burada:** İnsan, AI’ın ürettiği gerçek ürüne doğrudan müdahale edebilir. Tasarımcının sahipliği, dosyayı indirebilmenin ötesinde, ürünün davranışını anlayıp değiştirebilmesiyle güçlenir.

### En ciddi rekabet zaten bu alanda oluşuyor

Araştırmada Desen’e en yakın gördüğüm gelişme **A2UI** oldu. Google’ın başlattığı bu yaklaşım, ajanların arayüz tanımları üretmesini ve bunların farklı istemcilerde yerel bileşenlerle görüntülenmesini hedefliyor. Angular, Flutter ve başka görüntüleyiciler mevcut. Yani “AI’ın konuşabildiği ortak arayüz dili” fikri artık rekabetin doğrudan konusu. [A2UI](https://a2ui.org/)

**MCP Apps** ise etkileşimli HTML arayüzlerini sohbet uygulamalarının içine taşıyor. Bu, başka bir katman: üretilen veya hazırlanmış arayüzün kullanıcıya ulaştırılması. [MCP Apps](https://modelcontextprotocol.io/extensions/apps/overview)

Benim çıkarımım şu: **Desen’in karşılaşacağı büyük risklerden biri, ekiplerin başka bir arayüz biçimini varsayılan olarak benimsemesi.**

Bu yüzden Desen’in iki şeyi birlikte yapmasını öneririm:

1. Kendi dilinin ve çalıştırma modelinin üstünlüğünü kanıtlamak.
2. Mevcut ajan ve dağıtım ekosistemlerine bağlanmayı kolaylaştırmak.

Örneğin Desen çıktısının uygun bir bağlantı üzerinden sohbet içinde kullanılabilmesi, ardından bağımsız bir ürün olarak çalışmaya devam etmesi değerli olabilir. Bunun uygulanabilirliği ayrıca doğrulanmalı; protokoller arasında bütün özelliklerin kayıpsız taşınacağını varsaymıyorum.

### Öncelikli fırsat alanları

Bunları doğrulanması gereken pazar hipotezleri olarak görüyorum:

| Fırsat | Müşterinin ihtiyacı | Desen’in sunabileceği değer |
|---|---|---|
| **AI ürünleri geliştiren ekipler** | Ajanın kullanıcıya form, karşılaştırma, seçim ve onay akışları sunması | Modelin üretebildiği, doğrulanabilen ve doğrudan çalışan arayüz |
| **Müşteriye özel ürün üreten küçük ekipler ve ajanslar** | Her projede tasarım ile uygulama arasındaki işi azaltmak | Tasarımcı ve AI’ın aynı çalıştırılabilir ürünü değiştirmesi |
| **Kurumsal tasarım ve ürün ekipleri** | AI üretimi büyürken marka, erişilebilirlik ve değişiklik kontrolünü korumak | Ortak kurallar, incelenebilir değişiklikler ve düzenlenebilir kaynak |

**İlk giriş için benim tercihim, kendi AI ürününü geliştiren bağımsız ekipler olurdu.** Bu ekiplerde hem üretim ihtiyacı hem model değiştirebilme isteği hem de kendi kullanıcı deneyimini sahiplenme ihtimali güçlü olabilir. Büyük model şirketlerinin Desen’i benimsemesini beklemek, başlangıç dağıtımı için fazla belirsiz kalır.

İlk kullanım da yalnız grafik gösteren bir dashboard olmamalı. Kullanıcının seçenekleri karşılaştırdığı, veri girdiği ve bir işlemi onayladığı gerçek bir akış, Desen’in davranış ve düzenleme avantajını daha iyi sınar.

### Tercih edilmek için neleri kanıtlamalı?

#### 1. AI için Desen üretmek gerçekten daha verimli olmalı

Modeller zaten React ve benzeri teknolojilerle üretim yapabiliyor. “React gerektirmiyor” tek başına müşteriye yeterli neden vermeyebilir.

Desen’in şu konularda üstünlük göstermesi gerekir:

- Daha az hatalı üretim.
- Daha az düzeltme ve insan müdahalesi.
- Daha düşük toplam üretim maliyeti.
- Mevcut ürünü değiştirirken daha az gerileme.

Yeni bir dilin öğrenilme yükünü; açık şema, iyi örnekler, anlaşılır hata mesajları ve hızlı doğrulama azaltabilir.

#### 2. Ortamlar arasında davranış tutarlı olmalı

Aynı dosyanın açılması başlangıçtır. Metin girişi, odak, klavye, kaydırma, erişilebilirlik ve farklı ekran boyutlarında kullanım da güvenilir olmalı.

**Desen kendi çalıştırma altyapısını sunduğunda, bu sorumluluğu da üstleniyor.** Bu zor bir yatırım; başarılı olursa tercih edilme nedeninin önemli bölümüne dönüşebilir.

#### 3. Sahiplik pratikte hissedilmeli

Kullanıcının kaynağına erişebilmesi, değişikliklerini koruyabilmesi ve yayımladığı ürünü Desen’in çevrimiçi hizmetlerine sürekli bağımlı olmadan çalıştırabilmesi güçlü bir güven unsuru olur.

Bu özellikler, makalede eleştirilen platform bağımlılığına karşı somut bir cevap sağlayabilir.

#### 4. Hazır çıktı gerçek iş akışını kapsamalı

Veri bağlantısı, yüklenme ve hata durumları, yetkilendirilmiş işlemler ve sürüm geçişleri belirsiz kalırsa müşteri yine önemli miktarda uygulama işi yapar.

Desen’in bu sınırları açıkça tanımlaması gerekir: Neyi dil çözüyor, neyi çalıştırma altyapısı, neyi bağlı hizmetler?

### İş modeli açısından düşüncem

Yalnız editör koltuğu veya üretilen ekran sayısı üzerinden büyümeyi hedeflemezdim. Üretim ucuzladıkça bu alanlarda fiyat baskısı oluşabilir.

**İncelenmeye değer gelir alanları:** ekip çalışması, güvenilir yayımlama, sürüm ve geri dönüş yönetimi, kurumsal dağıtım, özel ortamda çalıştırma ve destek. Temel dilin ve çalıştırmanın erişilebilir olması ise benimsenmeyi kolaylaştırabilir. Bunun doğru fiyatlandırması gerçek müşterilerle sınanmalı.

### Ben olsam ilk hangi kanıtı arardım?

Birkaç pilot ekiple aynı gerçek ürünü hem mevcut yöntemleriyle hem Desen ile üretmelerini isterdim. İlk gösterimi değil, **üçüncü ve dördüncü değişikliği** de ölçerdim.

İki farklı modelin aynı ürünü geliştirebilmesi, tasarımcının arada yaptığı değişikliklerin korunması ve desteklenen iki ortamda davranışın tutarlı kalması özellikle önemli olurdu.

Asıl soru şu: **Ekip, sonraki projesinde Desen’i kendi isteğiyle tekrar seçiyor mu ve bunun için ödeme yapıyor mu?**

Benim genel değerlendirmem olumlu: AI üretiminin ucuzlaması, Desen’in varlık nedenini güçlendirebilir. Daha çok kişiye ve işe özel arayüz üretilmesi mümkün; bu benim pazar çıkarımım, kesinleşmiş bir sonuç değil.

**Desen için en güçlü konumlandırma bence şu: “İnsanların ve AI’ın aynı arayüzü üretip düzenlediği, doğrudan çalıştırılabilir arayüz altyapısı.”** Bunu gerçek projelerde daha az düzeltme, güvenilir davranış ve korunmuş sahiplikle kanıtlayabilirsen, pazarda yer açılması için güçlü bir neden var.

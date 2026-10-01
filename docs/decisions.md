# Desen Decisions

Son güncelleme: 2026-10-01

## Amaç

Desen geleneksel frontend'i ortadan kaldırır. Tasarımcı Desen Editor'de tasarlar ve tasarladığı şey, hiç backend yokken bile çalışan bir arayüzdür. Geliştirici arayüzü kodlamaz, sadece binding yapar. Tasarım koda, kod da tasarıma dönüştürülmez; tasarımın sahibi her zaman tasarımcıdır.

## Nasıl çalışır

1. Tasarımcı editor'de tasarlar ve yayınlar. Çıktı bir **design package**'tır: arayüzü mantıksal olarak tanımlar ve hiçbir programlama diline bağlı değildir.
2. Geliştirici npm'deki `desen` package'ıyla tasarımı reposuna çeker. Reponun hangi dilde olduğu fark etmez.
3. Desen repoya bir **binding file** (`bindings.json`) koyar. Geliştirici bağlantıları sadece bu dosyayı düzenleyerek yapar; design package'a dokunmaz.
4. Arayüzü her ortamda Desen'in engine'i çalıştırır.
5. Repoya bağlandıktan sonra da tasarımın sahibi tasarımcıdır. Tasarımcı yeni bir sürüm yayınladığında:
   - tasarımın istediği her data ve action binding file'da karşılanıyorsa ve uygulamadaki engine yeterliyse güncelleme otomatik olarak production'a gider;
   - değilse GitHub'da PR açılır ve güncelleme geliştiriciyi bekler.

Adım adım akışlar: [flows.md](flows.md).

## Kararlar

1. **Tek yapı taşı thing.** Görünümü, davranışı ve state'i taşıdığı property'lerle belirlenir. Children'ı olan thing'e things denir; bu ayrı bir tür değil, sadece bir ad. Bir senaryo kurulamıyorsa yeni tür ya da bir component'e özel capability eklenmez; ontology evrensel bir capability ile genişletilir. Ölçüt: bu ontology ile yapılan Desen Editor, tasarımcının yaratıcılığıyla kendisinden daha gelişmiş bir editor üretebilmeli.
2. **Aynı kelime, farklı niyet.** [Ontology](thing-ontology.md)'de birden fazla alanda geçen kelimeler tekrar değil. Bir kavramın gerçek adı ontology'deki tam path'idir: `navigation.transition` ile `motion.transition` ayrı kavramlardır.
3. **Tasarımcı geliştirici işi yapmaz.** Deneyimi tasarlar. Geliştirici binding'leri işin başında ya da ortasında sağlar, tasarımcı bunları editor'de tasarımına bağlar.
4. **Editor çok basit kalır.** Tasarımcı ile geliştirici arasındaki sınırı temiz tutmak zor olsa da editor'ün basitliğinden ödün verilmez.
5. **Her ortamda çalışır.** Yayınlanan tasarım web, desktop ve mobile native'de çalışır; tek bir platforma odaklanmıyoruz.
6. **Kendi core'umuz, sıfır dependency.** Makepad dahil hiçbir framework'e ya da dış library'ye bağımlı değiliz. Dokunduğumuz tek dış şey, çizim ve input için kaçınılmaz olan platform API'leri (browser, işletim sistemi, GPU).
7. **Core headless çalışır.** Tasarımı çalıştırır ve hesaplar ama çizmez. Renderer'lar core'a takılan ayrı parçalardır; core hiçbirini bilmez.
8. **Rust, Desen'in backend'i içindir.** Arayüzü çalıştıran engine Rust ile yazılır. Editor'ün çıktısı ise Rust değil, dilden bağımsız bir design package'tır.
9. **Editor Desen'le yapılır.** İlk engine'den sonra editor thing'lerle Desen'in içinde inşa edilir; kendi package'ını açar, düzenler, yayınlar. Çalışan kopyasını değiştirmez; bozuk bir sürümden öncekine dönülür.
10. **Design package Desen diliyle yazılır.** `store.desen/` klasöründe `.dsn` dosyaları bulunur: `package.dsn`, `contract.dsn`, `types.dsn`, `variables/`, `pages/`, `templates/`, `samples/`, ayrıca `assets/`. Kurallar [language.md](language.md)'dedir.
11. **Binding, data ve action'lardan oluşur; ilk bağlantı türü HTTP.** Contract "ne lazım" der, `bindings.json` "nereden gelir". Sol tarafı Desen yazar, sağ tarafı geliştirici doldurur. Tasarımcı status'leri tasarlar; engine status'ü HTTP cevabından çıkarır.
12. **Uygulama kendine uyan en son tasarımı alır.** Her açılışta kendi binding'leri ve engine'iyle çalışan en son sürümü Desen'den ister; repodaki kopya ilk açılış ve offline durum içindir.
13. **İlk renderer CPU'da çizer.** Core her thing'i beş draw part'a indirir: rect, text, image, path, layer. Saf Rust bir CPU renderer bunları çizer; her platformda ince bir shell onu ekrana bağlar. İlk shell web'dir; web'de çalıştığı onaylanınca macOS gelir ve testler tüm ortamlarda paralel çalışır. GPU renderer aynı part'larla eklenir ve ticari bir mobil yayından önce şarttır, çünkü telefonda sınırı piksel boyamak koyar. Web'de core ile renderer tarayıcının ana thread'ini bırakıp bir Worker'da çalışır.
14. **Desen dilinde her şey bir property'dir.** Tek node keyword'ü `thing`'dir. Bir thing'in görünümü, davranışı, state'i ve template ya da instance oluşu birer property satırıdır; ayrı bloklar yoktur. Property adları ontology path'leridir. Dili sadece core okur.
15. **Evrensel etkileşimleri engine sağlar.** Enter ile onaylamak, Tab ile focus değiştirmek, metin seçmek, kopyala-yapıştır, scroll ve zoom gibi bilgisayar kullanmanın evrensel yolları capability'lerin yerleşik davranışıdır. Tasarımcı bunları tasarlamaz; bir thing'e ilgili capability verildiğinde kendiliğinden gelir. Davranışlar platformu izler: web shell tarayıcıyı, native shell'ler işletim sistemini; işletim sisteminin kullanıcı ayarları (çift tıklama süresi, tuş tekrarı gibi) engine'e iletilir. Input'larda ve seçilebilir metinde platformun kendi edit menüsü gelir. Platform hissini değiştiren ayarlar (imleç yanıp sönmesi, scroll ivmesi, sınırda sekme) tasarımcıya açık değildir.
16. **AI agent editor'ü bir insan gibi kullanır.** Agent Desen dilinde kod yazmaz; editor'ün typed komutlarını, engine'in `data.schema` ve belgeden ürettiği sonlu seçenekler arasından seçerek kullanır. İlk hedef model TypeSafe'in Jev'idir; metin gereken yerlerde bir text model çağrılır. Ayrıntılar: [agent.md](agent.md).
17. **Mimari token'a hazırdır, token sistemi sonra gelir.** Renk, uzunluk, sayı, süre, açı, font ya da bileşik type'lı her property literal bir değer ya da `var(...)` ile bir token alabilir. Token'lar type'lıdır; bileşik olabilirler (border, typography, shadow). Belge referansı saklar, çözümleme core'dadır ve mode'lara hazırdır. DTCG gibi hazır bir standart kullanılmaz. Ayrıntılar: [tokens.md](tokens.md).
18. **Performans mimarinin garantisidir.** Engine sadece görüneni ve değişeni hesaplar: değerler okununca hesaplanır, görünmeyen içerik gerekince maddeleşir, layout, metin, çizim ve erişilebilirlik sadece değişen yerde yeniden yapılır. Tasarımcı hiçbir performans ayarı yapmaz ve bir tasarımı hız için farklı yazmak zorunda kalmaz. Bir bileşene ya da senaryoya özel hızlandırma eklenmez. Mimarisi: [performance.md](performance.md).
19. **Görselleri core çözer, arayüzü bekletmeden.** Çözme güvenlik için core'daki Rust kodundadır ([language/09](language/09-engine-publish-security.md) §12.4). Arayüzün thread'ini bekletmez, görselin gösterildiği boyutta yapılır ve önbelleğe alınır.
20. **Web'de uygulama bir web sayfası gibi bulunur ve doldurulur.** Her ekranın ilk hali sunucuda aynı core ile gerçek HTML olarak üretilir; arama motorları ve ajanlar kullanıcının gördüğünü görür. Tarayıcıda canvas görüntüyü çizer ve core'un semantics tree'si DOM'a yansıtılır; böylece ekran okuyucular, ajanlar, otomatik doldurma ve sayfada arama çalışır. Tarayıcı devralırken DOM'daki içerik azalmaz; sonuç sayfalarının kendi URL'i vardır. Ayrıntılar: [web.md](web.md).
21. **Çizilen tasarımın ekran ortamı örneğe aittir.** `structure.example.environment` aynı Screen’in farklı ekran ölçülerindeki örneklerini tanımlar. Çalışan editörün penceresini veya panelini değiştirmek bu ölçüleri değiştirmez. Çalıştırılan uygulama gerçek pencereye uyum sağlar; örnek ortamı onun geometry’sine yazılmaz. Canvas’ta gizli ekran ölçüsü veya editöre ait sarmalayıcı üretilmez. Ayrıntılar: [language/03](language/03-things.md) §6 ve [language/08](language/08-document-editor.md) §9.
22. **Engine tasarım değerlerine varsayılan atamaz.** Eksik renk, typography, geometri, davranış veya başka bir tasarım değeri engine’in seçimiyle tamamlanmaz. Padding gibi tanımlanmamış sayısal etkiler hesaplamaya sıfır katkı yapabilir; ham property atanmamış kalır. Platformun açıklamadığı çift tıklama, caret ve wheel satırı ayarları için ortak etkileşim sabitleri kurucunun ayrıca verdiği kararla korunur; tasarım değeri tamamlamak için kullanılamaz. Tasarımcıya her property’yi tek tek girdirmemek için ilerideki backend oluşturma fonksiyonları gerekli değerleri açıkça tanımlayacak. Engine tanımlanmış kaynakları çözer, gerekli bir alan eksikse bunu ilişkileriyle birlikte bildirir. İlk düzeltme main’e alındı ve kurucu MVP2’ye izin verdi. Bağımsız incelemenin bulduğu readout ve ayıklama eksikleri 30 Eylül’de düzeltildi; tam kapı, hız sınırları ve canlı web/macOS kontrolü geçti. Kurucunun ek kararı: düğme/phase filtreleri açık yazılır; örneğin viewport’u yoksa kök fill/yüzde R7005 verir ve boyut üretmez; yazılmayan özellik işlem yapmaz. Ham property ve ölçülmemiş readout için checker yokluğu hesaba katar; gerçek ölçümün false/0 sonucu yayımlanır. [Giriş türleri](property-controls.md), [ilişkiler](property-relationships.md), [varsayılanlar raporu](engine-default-audit.md).

## Ayrı karar gerekçeleri

- [Bind için bildirilmiş hücre tipi](decisions/declared-bind-types.md): optional okumayı hücre tipinden ayırmak ve mevcut yazma kurallarını korumak.

- [Generic argument kabul alanı](decisions/generic-argument-domains.md): prefix binding'ini tercih tanığından ayırmak ve numeric genişlemeyi gerçek binder ile izlemek.

- [Tamamlanmış ifadenin gerçek tanığı](decisions/completed-expression-witnesses.md): aynı checker kontrolünü koruyarak tamamlanmış operandları yeniden aramamak.
- [Somut container tanığının sırası](decisions/typed-container-witness-order.md): kurulabilir record/map/list'i derin member gezinmesinden önce aynı checker ile denemek.

- [Text codec tamamlanabilirliği](decisions/parse-codec-witnesses.md): gerçek codec tanıkları ve uygulanmamış literal formatın sabit hesaplama sınırı.
- [Metin sonucunun kararlılığı](decisions/text-result-stability.md): gerçek metin prefix'ini erken denetlemek; generic genişleme ve literal normalleşme devamlarını korumak.
- [Generic symbol girişinin sonuç domain’i](decisions/symbol-domain-witnesses.md): gerçek ad girişini dışarıda yazılmış etiketlerle sınamak; public ad kuralını korumak.
- [Tamamlanamayacak metin prefix’i](decisions/call-prefix-grammar.md): mevcut quote çelişkisini erken elemek, gelecekteki grameri açık tutmak.
- [Eksik yapının özel prefix tanığı](decisions/record-field-witnesses.md): public ad kuralını koruyarak yazılmış sonuç biçimini ve gelecekteki alan/kol Hole'larını denetlemek.
- [Eksik çağrının özel tamamlanabilirlik denetimi](decisions/unfinished-call-probes.md): eksik form ile bağımsız tip hatası, bilinen tür ile hesaplanmamış sabit değerin ayrılması.
- [Sticky altında ayıklama kanıtı](decisions/sticky-culling-proof.md): kesinleşmemiş dönüşümde görünür içeriği korumanın yerleşim maliyeti ve devamındaki otomatik iyileştirme.
- [Erişilebilirlikte ölçü yokluğu](decisions/semantics-measurement.md): ölçülmemiş node'u ağaçta tutarken dikdörtgen uydurmamak.
- [Tek origin üzerinde canlı deneme](decisions/single-origin-trial.md): yalnız 8000 talimatı, package kimliğiyle belge ayrımı ve ortak archive cache'inin açık sınırı.
- [Seçeneklerle yeniden kurmada lambda adları](decisions/typed-replay-lambda-names.md): otomatik lambda parametre adları için dar AST karşılaştırması, introspection sınırı ve ayrı runtime/çizim kanıtları.
- [Sabit çağrıda koşullu ortam](decisions/conditional-constant-environment.md): genel `env` bayrağıyla argument'a bağlı gerçek ortam gereksinimini, ikinci bir kural tablosu kurmadan ayırmak.

- [Tipli editör prototipi](decisions/typed-editor-prototype.md): H0 insan ölçümünü varsaymadan arayüz hazırlığı ve yeni `.dsn` artifact’inin runtime kanıtını engine regresyonundan ayırmak.

- [Dosya kaydetmede gerçek sonuç](decisions/file-save-observation.md): platform callback’i yoksa başarılı yazma varsaymamak ve açık tarayıcı desteği sınırı.

- [Genel file.save içeriği](decisions/file-save-content.md): text veya gerçek file byte’larını aynı request ile kaydetme.

- [Container argument alternatifleri](decisions/container-alternatives.md): ilk biçim yerine bütün uyumlu record/list biçimlerini seçilebilir tutma.
- [Biçimli giriş tanıkları](decisions/input-format-witnesses.md): özel codec gerektiren metnin seçeneklerden gizlenmesini, tasarıma değer yazmadan önlemek.


- [Tasarımcının arşivini çalıştırma](decisions/trial-archive-launch.md): tam dosyaları normal shell’e verme, açık binding ve tek port.

- [Dosya map’i ve package archive codec’i](decisions/file-map-archive-codec.md)

- [Embedded capability sınırı](decisions/embedded-capability-refusal.md): sub-engine üreticisi olmayan kullanımın açık R7403 reddi.

- [İç içe çağrıda sonuç biçimi](decisions/result-shape-witnesses.md): dış tür bilgisini özel tanıkta korumak, gerçek map elemanını denetlemek ve hesaplanamaz optional sonucu dolu saymamak.
- [Sabit değerlerin sonuç probu](decisions/value-completion-probes.md): tür kanıtını gerçek constant fold ve yapısal geçerlilikten ayırmak; ağaç sonuçlarında somut alan uydurmamak.
- [Tamamlanabilirlikte okuma sırası](decisions/completion-read-order.md): kısa gerçek yolları önce denemek ve binary prefix’i unresolved sağ operand’ıyla bütün ifadede denetlemek.

- [Hesaplanmış receiver üzerinden alan okuma](decisions/computed-read-receivers.md): aynı typed kurucu, member navigasyonu ve bind kuralları.

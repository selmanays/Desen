---
type: decision
status: current
scope: core
---

# Desen Decisions

Bu belge Desen’in onaylı yönünü ve temel ilkelerini toplar. Uygulanan desteğin veya bir testin geçtiğinin kanıtı değildir; güncel kaynaklar [bilgi haritasındadır](README.md).

Son güncelleme: 2026-10-23

## Amaç

Desen'in hedefi tasarımı doğrudan çalışan arayüz kaynağı yapmaktır. Tasarımcı deneyimi kurar; geliştirici kendi backend'ini contract'a binding ile bağlar. Bu belge onaylı yönü tanımlar. Bir maddenin burada bulunması uygulanmış olduğunu göstermez; bugünkü destek [kapsamda](engine-scope.md), hedef/gerçek akış ayrımı [flows.md](flows.md)'dedir.

## Nasıl çalışır

1. Tasarımcı editor'de tasarlar ve yayınlar ya da geliştirici kendi IDE'sinde bir agent'la aynı genel yazarlık hattı üzerinden üretir ([ortak hat](decisions/shared-agent-pipeline.md)). Çıktı iki yolda da bir **design package**'tır: arayüzü mantıksal olarak tanımlar ve hiçbir programlama diline bağlı değildir. App'te başlayan tasarımın sahibi tasarımcıdır; IDE'de başlayan paket sonradan Open project ile App'e alınabilir.
2. Geliştirici bağımsız Rust `desen` komutuyla tasarımı reposuna çeker. Node/npm gerekmez; npm isteğe bağlı kurulum ve web SDK kanalıdır. Reponun hangi dilde olduğu fark etmez ([dağıtım](decisions/native-cli-distribution.md)).
3. App'ten yayımlanan pakette Desen repoya bir **binding file** (`bindings.json`) koyar. Geliştirici bağlantıları sadece bu dosyayı düzenleyerek yapar; design package'a dokunmaz.
4. Arayüzü her ortamda Desen'in engine'i çalıştırır.
5. App'ten yayımlanan pakette repoya bağlandıktan sonra da tasarımın sahibi tasarımcıdır. Tasarımcı yeni bir sürüm yayınladığında:
   - tasarımın istediği her data ve action binding file'da karşılanıyorsa ve uygulamadaki engine yeterliyse güncelleme otomatik olarak production'a gider;
   - değilse GitHub'da PR açılır ve güncelleme geliştiriciyi bekler.

Adım adım akışlar: [flows.md](flows.md).

## Kararlar

1. **Tek yapı taşı thing.** Görünümü, davranışı ve state'i taşıdığı property'lerle belirlenir. Children'ı olan thing'e things denir; bu ayrı bir tür değil, sadece bir ad. Bir senaryo kurulamıyorsa yeni tür ya da bir component'e özel capability eklenmez; ontology evrensel bir capability ile genişletilir. Ölçüt: bu ontology ile yapılan Desen App, tasarımcının yaratıcılığıyla kendisinden daha gelişmiş bir editor üretebilmeli.
2. **Aynı kelime, farklı niyet.** [Ontology](thing-ontology.md)'de birden fazla alanda geçen kelimeler tekrar değil. Bir kavramın gerçek adı ontology'deki tam path'idir: `navigation.transition` ile `motion.transition` ayrı kavramlardır.
3. **Tasarımcı geliştirici işi yapmaz.** Deneyimi tasarlar. Geliştirici binding'leri işin başında ya da ortasında sağlar, tasarımcı bunları editor'de tasarımına bağlar.
4. **Editor çok basit kalır.** Tasarımcı ile geliştirici arasındaki sınırı temiz tutmak zor olsa da editor'ün basitliğinden ödün verilmez.
5. **Her ortamda çalışır.** Yayınlanan tasarım web, desktop ve mobile native'de çalışır; tek bir platforma odaklanmıyoruz.
6. **Kendi core'umuz, sıfır dependency.** Makepad dahil hiçbir framework'e ya da dış library'ye bağımlı değiliz. Dokunduğumuz tek dış şey, çizim ve input için kaçınılmaz olan platform API'leri (browser, işletim sistemi, GPU).
7. **Core headless çalışır.** Tasarımı çalıştırır ve hesaplar ama çizmez. Renderer'lar core'a takılan ayrı parçalardır; core hiçbirini bilmez.
8. **Rust, Desen'in backend'i içindir.** Arayüzü çalıştıran engine Rust ile yazılır. Editor'ün çıktısı ise Rust değil, dilden bağımsız bir design package'tır.
9. **Editor Desen'le yapılır.** İlk engine'den sonra editor thing'lerle Desen'in içinde inşa edilir; kendi package'ını açar, düzenler, yayınlar. Çalışan kopyasını değiştirmez; bozuk bir sürümden öncekine dönülür.
10. **Design package Desen diliyle yazılır.** `desen.package/` klasöründe `.dsn` dosyaları bulunur: `package.dsn`, `contract.dsn`, `types.dsn`, `variables/`, `pages/`, `templates/`, `samples/`, ayrıca `assets/`. Kurallar [language.md](language.md)'dedir.
11. **Binding, data ve action'lardan oluşur; ilk bağlantı türü HTTP.** Contract "ne lazım" der, `bindings.json` "nereden gelir". Sol tarafı Desen yazar, sağ tarafı geliştirici doldurur. Tasarımcı status'leri tasarlar; engine status'ü HTTP cevabından çıkarır.
12. **Uygulama kendine uyan en son tasarımı alır.** Her açılışta kendi binding'leri ve engine'iyle çalışan en son sürümü Desen'den ister; repodaki kopya ilk açılış ve offline durum içindir.
    Native uygulamada yeni binding yapılandırması veya engine gerektiren build platformun dağıtım kanalından verilir; iOS App Store dağıtımında kullanıcı yeni uygulama sürümünü kurar. Bu olana kadar eski kurulum kendi uyumlu tasarım sürümlerini alır. Yeni build'in kaydı eski build'in binding'lerini değiştirmez ([release](language/09-engine-publish-security.md) §10.3).
13. **İlk renderer CPU'da çizer.** Core her thing'i beş draw part'a indirir: rect, text, image, path, layer. Saf Rust bir CPU renderer bunları çizer; her platformda ince bir shell onu ekrana bağlar. İlk shell web'dir; web'de çalıştığı onaylanınca macOS gelir ve testler tüm ortamlarda paralel çalışır. GPU renderer aynı part'larla eklenir ve ticari bir mobil yayından önce şarttır, çünkü telefonda sınırı piksel boyamak koyar. Web'de core ile renderer tarayıcının ana thread'ini bırakıp bir Worker'da çalışır.
14. **Desen dilinde her şey bir property'dir.** Tek node keyword'ü `thing`'dir. Bir thing'in görünümü, davranışı, state'i ve template ya da instance oluşu birer property satırıdır; ayrı bloklar yoktur. Property adları ontology path'leridir. Dili sadece core okur.
15. **Evrensel etkileşimleri engine sağlar.** Enter ile onaylamak, Tab ile focus değiştirmek, metin seçmek, kopyala-yapıştır, scroll ve zoom gibi bilgisayar kullanmanın evrensel yolları capability'lerin yerleşik davranışıdır. Tasarımcı bunları tasarlamaz; bir thing'e ilgili capability verildiğinde kendiliğinden gelir. Davranışlar platformu izler: web shell tarayıcıyı, native shell'ler işletim sistemini; işletim sisteminin kullanıcı ayarları (çift tıklama süresi, tuş tekrarı gibi) engine'e iletilir. Input'larda ve seçilebilir metinde platformun kendi edit menüsü gelir. Platform hissini değiştiren ayarlar (imleç yanıp sönmesi, scroll ivmesi, sınırda sekme) tasarımcıya açık değildir.
16. **AI agent genel yazarlık hattını kullanır, App arayüzünü değil.** Hedef: agent Desen dilinde kod yazmaz; insan editor'ünün de kullandığı typed genel komutları, engine'in `data.schema` ve belgeden ürettiği sonlu seçenekler arasından seçerek yazarlık API'si ve CLI (`desen api`, `desen mcp`) üzerinden kullanır. Bugün yazarlık API'sinin düşük seviyeli `$desen` değer girdisi de kullanılır ([authoring-api.md](authoring-api.md)). IDE ve App tek hattı paylaşacak: agent rehberi, araç tanımı, MCP yaşam döngüsü ve doğrulanmış değişiklik kümesi framework'e ait olacak; App bu hattın bir istemcisi olacak (aşamalı; bugünkü durum [agent.md](agent.md#bugün-ve-plan) tablosunda). Sağlayıcı, hesap ve kota App backend'inde ya da geliştiricinin host'unda kalır. Typed choice sağlayıcısının ilk hedefi Jev'dir; genel hat bugün LLM agent'larıyla da çalışır. Typed choice ve text model kullanımı [agent.md](agent.md)'dedir. Ayrıntılar: [ortak hat kararı](decisions/shared-agent-pipeline.md).
17. **Token'ların kaynağı `.dsn`, değişim biçimi DTCG olacak.** Renk, uzunluk, sayı, süre, açı, font ya da bileşik type'lı her property literal bir değer ya da `var(...)` ile bir token alabilir. Token'lar type'lıdır; bileşik olabilirler (border, typography, shadow). Kanonik kaynak package'ın `variables/*.dsn` collection'larıdır; belge referansı saklar, çözümleme ve mode'lar core'dadır. Hedef: içe/dışa aktarım DTCG 2025.10 raporlarıyla (Format, Color, Resolver; W3C standardı değildir) açık eşlemeyle yapılacak; temsil edilemeyen değer tanı alacak, dönüşüm uydurulmayacak. Collection'lar kapsamlarını ve strict setlerini, template parametreleri izinli collection'larını ya da aralıklarını authored satırlarla söyleyecek (planlı; bugünkü durum [kapsam](engine-scope.md) ve [tokens.md](tokens.md)). Ayrıntılar: [token kararı](decisions/design-tokens.md).
18. **Performans mimarinin garantisidir.** Engine sadece görüneni ve değişeni hesaplar: değerler okununca hesaplanır, görünmeyen içerik gerekince maddeleşir, layout, metin, çizim ve erişilebilirlik sadece değişen yerde yeniden yapılır. Tasarımcı hiçbir performans ayarı yapmaz ve bir tasarımı hız için farklı yazmak zorunda kalmaz. Bir bileşene ya da senaryoya özel hızlandırma eklenmez. Mimarisi: [performance.md](performance.md).
19. **Görselleri core çözer, arayüzü bekletmeden.** Çözme güvenlik için core'daki Rust kodundadır ([language/09](language/09-engine-publish-security.md) §12.4). Arayüzün thread'ini bekletmez, görselin gösterildiği boyutta yapılır ve önbelleğe alınır.
20. **Web'de uygulama bir web sayfası gibi bulunur ve doldurulur.** Her ekranın ilk hali sunucuda aynı core ile gerçek HTML olarak üretilir; arama motorları ve ajanlar kullanıcının gördüğünü görür. Tarayıcıda canvas görüntüyü çizer ve core'un semantics tree'si DOM'a yansıtılır; böylece ekran okuyucular, ajanlar, otomatik doldurma ve sayfada arama çalışır. Tarayıcı devralırken DOM'daki içerik azalmaz; sonuç sayfalarının kendi URL'i vardır. Ayrıntılar: [web.md](web.md).

## Çalışma alanları

[Page ile Thing ayrımı](decisions/page-workspaces.md): boş çalışma alanı Thing oluşturmaz; screen rolü tasarımcıya aittir.

[Kaynak ve bilgi sahipliği](decisions/source-and-knowledge-architecture.md): Desen ile yapılan ürünler `apps/` altında tüketici repo düzenini kullanır; düzenlenebilir tasarımlar backend storage'ında, genel Desen motoru ve belgeleri ayrı alanlarda kalır. [App kaynak sınırının](decisions/app-source-boundary.md) sıradan tasarım ilkesi korunur.

[Native shell ve platform yayını](decisions/native-shell-publication.md): ortak iOS shell, build başına uyumlu Desen güncellemesi ve App'in Publish hedefleri için 18 Ekim kapsamı ve kabulü.

[Ortak agent ve yazarlık hattı](decisions/shared-agent-pipeline.md): IDE ve App aynı genel agent hattını paylaşacak (aşamalı); agent App arayüzünü sürmez; IDE'de başlayan paketin klasörü Open project'e kadar kaynaktır.

[Design token'ları ve DTCG](decisions/design-tokens.md): `variables/*.dsn` kanonik kaynaktır; DTCG 2025.10 açık eşlemeli içe/dışa aktarım biçimi, setler ve aralıklar authored satırlar olacak (planlı).

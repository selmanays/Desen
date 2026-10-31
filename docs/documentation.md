---
type: guide
status: current
scope: core
---

# Belge ve kanıt standardı

Bir konu için tek yetkili kaynak bulunur; özetler o kaynağa bağlanır. Belgeler herkesin anlayacağı kısa bir girişle başlar, teknik ayrıntı ardından gelir. Klasör taşımak veya Obsidian kullanmak doğruluğu kendiliğinden sağlamaz; değişiklik ve doğrulama aynı aşamada yapılır.

## Sahiplik

Desen dili, genel motor, shell, CLI ve platform kararları kök `docs/` kasasındadır. Uygulamaya ait arayüz, backend, operasyon, manuel kabul ve yol haritası `apps/<uygulama>/docs/` içindedir. Run Docs'un İngilizce public içeriği `apps/desen-docs/content/` altında kalır; geliştirme belgesi değildir. README ve AGENTS dosyaları kendi alanının girişidir, spec'in ikinci kopyası olmaz.

[Kaynak haritası](source-map.md) işten yetkili belgeye, kod alanına ve uygun teste götürür. Haritanın makine girdisi [map.json](../tools/knowledge/map.json)'dır; yeni bir sahiplik sınırı değişince ikisi birlikte güncellenir.

Uygulamanın kaynak belgesi üst checkout'a ihtiyaç duymadan okunmalıdır. Uygulama içinden genel kurala giden bağlantılar, kurulumun yönettiği `.desen/sdk` referansına gider. SDK içindeki belgeler sürüm/hash ile sabitlenmiş upstream referanslarıdır; kopya bir otorite veya düzenlenecek ikinci spec değildir. Uygulama kendi kilidini ve kurulum makbuzunu taşır; belge alias'ı gerçek content-addressed Cargo pin'inin yerine geçmez.

Temiz klonda SDK henüz kurulmamışsa bakım denetimi dosya/klasör hedefini sahibinin `desen-source.lock.json` envanterinden doğrular; olmayan hedef, eski pin veya yol kaçışı hata kalır. İçerik gerektiren SDK başlık/satır bağlantıları `unverified_sdk_fragments` olarak ayrıca bildirilir, doğrulanmış sayılmaz. Kurulu SDK'da hash ve gerçek fragment denetimi yapılır; bakım için kurulum/indirme gerekmez.

## Belge biçimi

Her kasa belgesinde üç YAML alanı vardır:

```yaml
type: guide
status: current
scope: core
```

| Alan | Değerler ve anlamı |
| --- | --- |
| `type` | `index`: yönlendirme; `specification`: kural; `decision`: seçim/gerekçe; `implementation`: uygulanan kapsam; `guide`: çalışma tarifi; `plan`: hedef; `record`: tarihli kayıt; `generated`: araç çıktısı |
| `status` | `current`: geçerli başvuru; `planned`: hedef, tamamlanma kanıtı değil; `historical`: yalnız kendi tarihindeki durum |
| `scope` | `core`, `desen-app`, `desen-docs`, `desen-run`, `trials` |

İsteğe bağlı `work` alanı `open` veya `closed`, `acceptance` alanı `pending`, `accepted` veya `not-required` olur. Yalnız açık işin yetkili notu `work: open`, gerçekten insan kabulü bekleyen not `acceptance: pending` taşır. Bütün planları otomatik açık işe çevirme; park edilmiş konuları yeniden etkinleştirme. Otomatik test insan kabulü değildir. Bu alanlar ikinci bir iş listesi oluşturmaz, asıl nota yönlendirir; anlam değiştiğinde notla birlikte güncellenir.

H1 başlığının ardından sade bir özet gelir. Giriş, belgenin hangi soruyu cevapladığını ve yetki sınırını söyler. Üretilmiş belgeler üreticilerinden değiştirilir; şema tabloları veya property kataloğu elle yamalanmaz. Yalnız metadata değişti diye teknik onay tarihi yenilenmez.

Teknik belgede uygulanmış destek ve ileri tasarım ayrılır. Aynı sayfada bulunmaları gerekiyorsa bölüm başlığı ve durum tablosu açık olur. Kodun varlığı çalıştırılmış test, testin başarısı insan kabulü değildir. Bir kontrol çalıştırılmadıysa sonuç “çalıştırılmadı”dır.

## Değişiklikle birlikte bakım

1. Önce ilgili spec ve kararı oku; bugünkü destek sınırını kontrol et.
2. Davranış değişirse yetkili kuralı, kapsamı ve ilgili uygulama rehberini aynı değişiklikte düzelt. Geçici hedefi uygulanmış gibi yazma.
3. Komut veya yol değişirse README, AGENTS, kaynak haritası, test rehberi ve bağlı üreticileri tara. Yeni geliştirme dosyalarının sahibi ve `scripts/`–`tools/` seçimi [mühendislik yerleşim kuralına](engineering.md#scripts-ve-tools-yerleşimi) uyar; mevcut konu alanı kişisel bir alternatifle çoğaltılmaz.
4. Gerekli kontrollerin gerçek sonucunu kaydet; yeni regresyonun taban sürümde başarısızlığını göster. Açık insan kutularını agent çalışmasıyla işaretleme.
5. Birleşen aşama için build-log'a İstanbul saatiyle tek kısa Türkçe kayıt ekle. Henüz birleşmemiş işi birleşmiş diye yazma.

Belge, kaynak sahipliği veya ortak bakım aracı değişince `sh scripts/check-maintenance.sh` ayrı monorepo bakım kapısı olarak çalıştırılır. Metadata, bağlantı ve kaynak haritası denetimi bu kapınındır; core ürün kapısına veya App'in kendi kapısına başka uygulama kaynaklarını gerektirtmez. Değişen uygulama kendi kontrolünü, değişen genel ürün kendi kontrolünü ayrıca tamamlar. Bu yerel kapılar kurulmuş global CI veya telemetry sistemi değildir.

Bağlantılar repo içinde göreli standart Markdown'dır; kişisel mutlak yol temel bilgi kaynağı olamaz. Başlık bağlantısı kullan; kayan satır numaralarını Markdown'a sabitleme. Kod satırı gerektiğinde kaynak sürümünü de belirt. Obsidian'a özel sorgu veya görünüm olmadan da her karar bulunabilmeli.

## Zorunlu agent iş akışı

Obsidian kullanımı bu projede isteğe bağlı araç tercihi değildir. Her agent yeni oturumda ve her yeni kullanıcı mesajında, kullanıcı tekrar hatırlatmadan bu akışı uygular. Kod değişmeyen bir soru/ilerleme mesajında da ilgili belge gözden geçirilir; gereksiz belge değişikliği veya günlük kopyası üretilmez.

1. **Başlangıç ve her mesaj:** gerçek uygulama durumunu kontrol et; açıkken doğru kasayı CLI/MCP ile doğrula. README/kaynak haritasından ilgili konuyu keşfet, arama yap ve yetkili güncel kural/kapsam/kararı Obsidian üzerinden oku. Aynı konudaki takipte de yeni ve başarılı bir içerik okumasıyla ilgili not/bölümü yeniden kontrol et; bütün tarihçeyi dökme. Arama sonucu dosya adları, önceki mesajdan kalan bağlam veya yalnız kullanım makbuzu bu mesajın belge okuması sayılmaz. Sıra: durum/kasa kimliği → README/kaynak haritası → konu araması → yetkili notun içeriği. Yetkili içerik README/kaynak haritasının kendisiyse aramadan sonra ilgili bölümü yeniden oku; ilk gezinme okuması son adımı karşılamaz.
2. **Her değişiklik:** kod, ayar, test, komut, yol veya belge değişikliğinden önce ilgili notları incele. Davranış/karar değiştiğinde sahibinin yetkili belgesini aynı değişiklikte güncelle. Obsidian açıkken kasa notuna yazma CLI/MCP üzerinden yapılır; üretilmiş belge veya atomik toplu dönüşüm kendi aracıyla yapılabilir, fakat öncesinde ve sonrasında gerçek Obsidian okuması gerekir. Kasa dışındaki kaynak/README/AGENTS normal dosya araçlarıyla düzenlenir.
3. **Doğrulama:** güncellenen notu Obsidian üzerinden geri oku; gerçek dosya farkını ve bağlantıları kontrol et. Sahte bir değişiklik, yalnız dosya yolunu yazdırma veya önceki mesajın başarılı çağrısı bugünkü kullanım kanıtı değildir.
4. **Erişim sorunu:** kapalı uygulama gerçek süreç kontrolüyle saptanırsa Markdown erişimi açık gerekçeli yedektir. Uygulama açık fakat erişilemiyorsa mevcut CLI/bağlı MCP yolunu düzeltmeyi dene, gerçek hatayı bildir. Sessizce kapalı sayma veya Obsidian kullanılmış gibi raporlama; zorunlu dosya çalışması yedekle sürerse eksik erişim açık kalır. Ek kurulum ve global ayar izni mevcut kurallara tabidir.
5. **Kapanış:** kısa bir belge makbuzu ver: okunan/güncellenen notlar ve `Obsidian: CLI`, `MCP` veya gerçek yedek gerekçesi. Davranış sözleşmesinin varlığı, her modelin onu uyguladığının teknik garantisi değildir; gerçekleşen çağrı/geri okuma ile iddia kur.

Kök ve beş tüketici `AGENTS.md` dosyası bu zorunluluğu kendi girişinde taşır. `CLAUDE.md` yalnız aynı yerel `AGENTS.md` dosyasını import eder; ikinci kural metni değildir. Yeni oturum normal giriş dosyalarını yükler. Eski kuralı yüklemiş açık sohbetin kuralları sessizce güncellendiği varsayılmaz: ilgili AGENTS açıkça yeniden okunur. [Codex giriş sırası](https://developers.openai.com/codex/guides/agents-md) ve [Claude import/yükleme davranışı](https://code.claude.com/docs/en/memory#agentsmd) istemcinin sözleşmesini açıklar; agentın söylediği tek başına kullanım kanıtı değildir.

## Agent erişimi

Kalıcı kaynak Git içindeki Markdown'dır; bu dosya biçimi Obsidian açıkken CLI/MCP kullanma zorunluluğunu kaldırmaz. `rg` kaynak kodu bulmak, Git farkını incelemek ve yukarıda tanımlanan gerçek yedek durumunda not okumak içindir. Resmî CLI kasa kimliğini doğrulayan sarmalayıcıyla kullanılır:

```sh
python3 -B tools/knowledge/obsidian.py core status
python3 -B tools/knowledge/obsidian.py core search query=template
python3 -B tools/knowledge/obsidian.py app read file=README
python3 -B tools/knowledge/obsidian.py docs search query=bindings
python3 -B tools/knowledge/obsidian.py run read file=README
```

Sarmalayıcı `core`, `app`, `docs`, `run`, `tasks`, `release-card` adlarını ilgili gerçek kasa yoluna ve Obsidian'ın kurulu CLI'ına bağlar; yanlış kasada sessizce çalışmaz. `~/.zshrc` veya global PATH değişikliği gerekmez. MCP temel Markdown erişimi için şart değildir; ek bir sunucu veya eklenti kurmak mevcut indirme/kurulum yetkisinden ayrı değerlendirilir.

31 Ekim SD taşımasında eski yol küçük bir uyumluluk bağlantısı olarak kaldı. Kasa kayıt kimliği, görünen adıyla değil gerçek klasör yoluyla seçilir; CLI’ın döndürdüğü mutlak yol aynı fiziksel klasörü gösteriyorsa kimlik doğrulanır. Başka kasa, göreli veya boş yanıt kabul edilmez. Taşıma sonrasında yalnız çalışma dizinine güvenmek yanlış etkin kasayı seçebilir; bağımsız uygulama akışı da kendi gerçek klasörüne ait tek kayıt kimliğini CLI’a verir.

`status` gerçek süreç durumunu ve CLI kimlik yanıtını ayırır: `open-ready` gerçek erişimdir; `closed` uygulama kapalıyken dosya yedeğine izin verir; `open-unavailable` ve `unknown` hata durumudur. Kayıttaki `open:true`, yalnız process adı veya `--path` sonucu CLI kullanımını doğrulamaz.

23 Ekim'de CLI `create`/`append` içeriğinin büyük notlarda değiştiği görüldü: ~80–140 KB'lık notlarda çok baytlı karakterler bozuldu (U+FFFD), 16 KB'lık parçalarda da tekrarladı; ayrıca içerikteki literal `\n`/`\t` dizileri çözülüp satır sonu ve sekmeye dönüştü. Bu yüzden not, içerik base64 olarak resmî CLI `eval` ile gönderilip `app.vault.process` ile (SHA-256 ön koşuluyla) yazılır; ardından CLI geri okuma ve disk eşitliği ile U+FFFD yokluğu denetlenir.

Bağımsız uygulama üst checkout'taki bu sarmalayıcıyı veya kurulu SDK'nın eski kopyasını aramaz. Kendi `docs/` klasöründen yerel resmî CLI çalıştırır; `vault info=path` çıktısı gerçek kendi kasa yoluyla eşleşmeden okuma/yazma yapılmaz. Kasa adlarının hepsi `docs` olabileceği için yalnız `vault=docs` adıyla seçim yapılmaz. Kendi AGENTS'i kurulmuş `OBSIDIAN_CLI`, PATH veya macOS bundled CLI yolunu ve bağımsız komutları gösterir.

Obsidian yalnız açık kasanın içini çözümler. Başka kasaya veya kod klasörüne giden geçerli göreli repo bağlantısı onun `unresolved` listesinde görünebilir; bu sayı repo link denetiminin kırık bağlantı sayısı değildir. Dış belge için kasa seçiciden ilgili kasayı açıp README/kaynak haritasını kullan veya sarmalayıcıda scope seçerek oku. Kod ve klasör hedeflerini repo araçlarıyla aç. Taşınabilir Markdown bağlantısını kişisel mutlak yola veya makineye bağlı `obsidian://` adresine çevirmek çözüm değildir. Kasa içi gerçek eksikler düzeltilir; denetim çıktıları bu iki sınıfı ayrı tutar.

Yeni bilgisayarda altı belge klasörünü önce Obsidian kasası olarak aç. `python3 -B tools/knowledge/obsidian.py core navigation` seçilen kasanın Bookmarks görünümüne altı kasanın yerel README bağlantısını resmî CLI ile ekler; aynı URL'yi çoğaltmaz. Diğer kasalarda `app`, `docs`, `run`, `tasks`, `release-card` scope'uyla tekrarlanır. Bu bağlantılar makineye ait mutlak yollar içerir; yalnız Git dışı yerel `bookmarks.json` içinde kalır. Kaynak Markdown'a, paylaşılan ayara veya yayımlanan kanıta kişisel yol kopyalanmaz.

Kasadaki `knowledge.base` zorunlu tür/durum/kapsam alanlarını ve varsa açık iş/kabul işaretlerini listeler. Güncel/planlanan/tarihsel görünümler yanında `Kararlar`, `Açık işler` ve `Kabul bekleyenler` bulunur; boş görünüm sahte kayıtla doldurulmaz. `.obsidian/` içindeki paylaşılan ayarlar ve şablonlar Git'te tutulabilir; kişisel pencere düzeni, cache ve kullanıcıya özgü state tutulmaz. Kasa dışı kaynak bağlantısında standart Markdown hedefi vardır; grafik görünümü tek erişim yolu değildir.

## Log, açık iş ve tarihçe

| Kaynak | İçeriği |
| --- | --- |
| Build-log | Birleşmiş aşamanın problemi, sonucu, doğrulaması ve sınırı; güncel backlog taşımaz |
| Kapsam ve uygulama planı | Bugünkü açık teknik işler; uygulama işleri kendi kasasında |
| Kurucu soruları | Ürün sorusu, karar ve özellikle ertelenmiş konular; park edilmiş konu başka bir backlog'a kopyalanmaz |
| Dersler | Gerçek hata, nedeni, tekrarını önleyen kural ve kaynağı |
| Tarihsel makbuz | Kaynak kimliği ve kendi tarihindeki sonuç; sonraki teslimi doğruladığı varsayılmaz |

Eski bir iddia geçersizleştiğinde güncel giriş düzeltilir, kayıt yerine geçen karara bağlanır. Gerekli tam eski metin Git geçmişinde ve sabitlenmiş kanıt paketinde korunur. Devam eden işler tarihsel logdan çıkarılarak güncel yetkili kaynağına yönlendirilir; ürün hedefi sessizce silinmez.

Derleme/test logu ham çıktıyı, sonuç makbuzu kaynak commit/tree ve çalışma farkı hash'ini, komutu, profili/hedefi, başlangıç/bitiş zamanını, çıkış kodunu ve kanıt dosyalarını bağlar. Zaman dilimi yazılır; okunabilir build-log kaydı İstanbul saatidir. Beklenen başarısız taban kontrolü, yarıda kesilmiş koşu ve başarı ayrı sonuçtur; yalnız son satırı alıp koşunun tamamını başarılı sayma.

Servis çalışma logu test kanıtı veya tasarım geçmişi değildir. Bugün App/registry süreçleri yaşam döngüsü ve hata çıktısını stdout/stderr'a verir; ortak yapılandırılmış telemetry sistemi uygulanmış değildir. Yeni servis tanısında olay adı, zaman, seviye ve gerekiyorsa kişisel veri taşımayan ilişki kimliği kullanılır. Parola, oturum/cookie, token, özel dosya gövdesi ve kısa ömürlü indirme grant'ı yazılmaz; tam URL yerine route şablonu kullanılır. Ortak bir logging bağımlılığı eklemek bu belge düzenlemesinin parçası değildir.

## Kanıt ve derleme alanı

Kalıcı veri [sahiplik kararındaki](decisions/source-and-knowledge-architecture.md#kalıcı-veri-sınırı) uygulama/servis kökünde saklanır; repo kökünde ortak `storage/` kurulmaz. Sırlar sahibinin Git dışı `.private/` alanındadır. `target/` yeniden üretilebilir derleme alanıdır. Deneyin kaynak snapshot'ı, patch'i, hash'leri, gerekli logları ve sabitlenmiş kanıt programı `artifacts/` altında manifestle korunur. Manifest kaynak commit/tree/farkını, komutu, profili, ortamı, sonucu ve dosya hash'lerini taşır. Kimlik bilgileri ve açık kullanıcı verileri makbuza kopyalanmaz.

Önemli yerel kanıtlar aşama kapanmadan repo dışında doğrulanmış bir snapshot'a alınır; [yedek aracı](../tools/storage/README.md#verified-local-evidence-backup) gerçek dosya hash/izin/link envanterini geri okur. Kaynak yazıcıları durur, yeni hedef adı seçilir; eski yedek veya kaynak silinmez. Makineye ait hedef `.private/evidence-backup.json` içinde Git dışında tutulabilir. Snapshot'ın kesim zamanı ve kapsadığı kaynak açıkça kaydedilir; daha sonra yazılan kapanış makbuzu otomatik olarak o kopyanın içinde sayılmaz.

Kurucunun harici diski olmadığı için 22 Ekim'de seçilen hedef aynı SSD'deki repo dışı yerel yedektir. Yanlış silmeye/sonraki dosya değişikliğine karşı ayrı bir kopyadır; fiziksel disk kaybına karşı koruma, Time Machine, cloud veya zamanlanmış yedekleme kurulmuş sayılmaz. Kaynak içindeki tarihsel symlink yalnız link metniyle korunur; dış hedef verisinin yedeklendiği iddia edilmez.

Kaynak sabitlendikten sonra yazılan sonuç özeti ayrı bir kayıttır; önceki derlenmiş kaynak hash'ini veya çalıştırılmış kanıtı geriye dönük değiştirmez. Sonradan değişen belge durumunu yeni tarihli notla bağla; bütün son dosyalar eski kaynak makbuzuyla test edilmiş gibi gösterilmez.

Başka makinede bulunmayan yerel kanıt bağlantısı doğrulanmış yeni sonuç sayılmaz. Kontrol aracı onu ayrı “yerel kanıt” listesinde bildirir; normal doküman/kod bağlantıları yine zorunludur. Tarihsel dış dosya gerekiyorsa adı ve kökeni yazılır, kişisel yol güncel talimata dönüşmez.

Kontroller [tools/knowledge/README.md](../tools/knowledge/README.md)'de, test türleri [testler rehberinde](tests.md) tanımlıdır. Anlam bakımından incelemenin yerini bağlantı kontrolü alamaz.

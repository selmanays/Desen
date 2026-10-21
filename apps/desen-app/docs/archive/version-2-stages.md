---
type: record
status: historical
scope: desen-app
---

# Desen App sürüm 2: önceki aşamaların kaydı

Bu belge 9–19 Ekim aşamalarının tarihsel kaydıdır. Bugünkü açılış/kayıt akışı [hesaplar](../accounts.md), güncel hedefler [sürüm 2](../version-2.md), gerçek insan kabulü [insan koşusu](../human-run.md) tarafından belirlenir. Alttaki eski dosya seçme, hız/self-rebuild ve platform durumu ifadeleri yeni talimat değildir.

**21 Ekim sürüm kimliği dönüşümü.** Bu kayıttaki Desen ürün numaraları kurucunun açık isteğiyle `0.x` geliştirme kataloğuna eşlendi. Bu yeni kimliklerle yeniden test veya public yayın yapılmış sayılmaz; hash, tarih ve ham kanıtlar özgün baytları anlatır. [Dönüşüm kaydı ve özgün belge hash’leri](../../../../artifacts/20261021-development-versioning/history-document-originals/catalog.json) eski kimlikleri korur.

## Yayın hedefleri ve native çıktılar — 19 Ekim 2026

Publish penceresi projenin yayın hedeflerini gösterir: Web, macOS app, kurulu çalıştırıcı için macOS paketi ve iOS app. Seçim, hesabın proje kaydında dağıtım verisi olarak tutulur (`publish-targets`, `set-publish-targets`); tasarım kaynağında platform ayrımı yoktur. Yayın, seçili hedeflerin platformlarını taşır ve registry onu yalnız o platformlardaki build'lere verir. Yayından sonra gösterilen çıktılar o yayının seçimidir; sonradan değiştirilen hedef sonraki yayına uygulanır. Native çıktıların kaynağı olan arşiv iki dokunuşla indirilir; `.app`, `.desen` ve iOS yapısını geliştirici `desen-bundle` ile kendi bindings ve imzasıyla üretir.

App'in kendi tasarımı bu değişikliği gerçek App ile, iki geçişte kaydetti: dosya projesinde Store Save (`r1262`, `r1382`), hesap projesinde güncel hesap App'iyle Save now ve yeni oturumda yeniden açma. App'in kendi projesinde dört hedef görünür düğmelerle seçildi. Fiziksel iPhone kabulü profil ve erişilebilir adres beklediği için açıktır.

## Ortak editör ve Try demo — 11 Ekim 2026

Girişte **Try demo**, ayrı `demo` Page’ini açar. Hesaplı `playground` Page’i ve demo, aynı `editor-workspace` template’ini kullanır. Layers, tuval, toolbar, Properties ve Declarations bu ortak tasarımın içindedir; hesap, dosya, geçmiş ve yayın kontrolleri yalnız hesaplı Page’in `project` slotuna yerleştirilir.

Demo belgesi template’in sıradan yerel state’idir. Dosya açma, kaydetme, dışa aktarma, yayınlama ve hesap çağrısı içermez. Yeni runtime boş taslak kurduğu için yenileme tuvali sıfırlar; engine, shell veya backend’de demo modu yoktur. Aynı düzenleme komutları, seçim, taşıma ve oturum undo’su kullanılır. Ortak template’in `in-use` örneği seçili Thing ve Properties panelini de gösterir. Ajan kontrolleri insan kabulünün yerine geçmez.

**12 Ekim teslimi.** App 0.0.6 ve bağımsız 0.1.0-dev.12 canlıdır. Gerçek tarayıcıda Demo düzenleme ve yenileme geçti; güncel core testleri ve native pencere testi geçti. Tam kapı sayfa incelemesinde durduruldu, üç tam yeniden kurma ve hız kabulü tamamlanmadı. [Güncel kabul durumu](../../.desen/sdk/docs/performance.md) eski aşama ölçümlerinin yerine geçer.

## Hesaplar ve canlı dağıtım — 10 Ekim 2026

Güncel açılış giriş → hesaba bağlı projeler → editördür. Yeni proje, kayıt, geçmiş, ZIP ve yayın hesabın backend sözleşmelerini kullanır; davranış ve görünüm yine App tasarımındadır. Open project klasörün yalnız kaynaklarını yeni hesap projesine aktarır; klasör geçmişini içe almaz. [Hesap akışı](../accounts.md) ve [canlı dağıtım kararı](../../.desen/sdk/docs/decisions/live-app-deployment.md) güncel sınırı anlatır. Aşağıdaki 9 Ekim dosya deposu aşaması tarihsel tabandır; hesap projesi kaydetmek cihaz klasörü seçtirmez ve oradaki geçmiş açma/kayıt seçeneklerini sunmaz.

## Kayıt, geçmiş ve yayınlama — 9 Ekim 2026

Bu aşama aynı App tasarımına Save project, Save now, History, Export ve Publish akışlarını ekler. Arayüzler `project-history`, `project-publish` ve `declaration-editor` template’lerinde düzenlenir. Otomatik kayıt ilk başarılı kayıttan sonra değişen belgeyi 500 ms aralıkla yazar; kaydedildi bilgisi yalnız kalıcı yazma makbuzuyla gelir. Adlandırılmış kayıt noktaları aynı geçmiştedir. Restore eski kaydı çalışma belgesine getirir; kaydedilince yeni revision oluşur ve sonraki kayıtlar korunur. Oturum içi undo proje açılışında yeniden başlar; kalıcı kayıt geçmişinden ayrıdır. İnsan kabulü [human-run.md](../human-run.md)'deki işaretlenmemiş kontrolleri bekler.

Tasarımcı ilk kayıtta boş bir depo klasörü seçer. Kaynak package ve geçmiş kardeştir:

```text
proje-klasörü/
  desen.package/          # package.dsn, pages/, templates/, contract.dsn…
  history/
    index.json
    revisions/
    objects/
```

App’in kendi kayıtlı projesi `app/project/`, kart örneği `apps/trials/release-card/project/` altında aynı düzeni kullanır. Bu tarihsel dosya deposu aşamasında Open project kaynakla birlikte geçmişi açıyordu; güncel hesap App'i bu klasörden yalnız kaynak aktarır. Çalıştırıcı ve CLI yalnız içindeki `desen.package/` kaynağını okur.

Web'de yazılabilir klasör seçme API'si varsa kullanıcı boş depo klasörünü seçer. İzin reddi veya iptal açık hata/iptal sonucu verir; sessizce başka yere kaydetmez. Bu API yoksa kayıt tarayıcının IndexedDB deposuna yapılır ve App gerçek konumu gösterir. Tarayıcı verisi silinirse bu kayıt da silinebilir; Export kaynak ve geçmişi birlikte taşınabilir ZIP olarak verir. Tek Open project, sıradan `desen.package` klasörünü veya kaynak ve kardeş `history/` klasörünün olduğu proje klasörünü açar. Seçilen klasörde geçmiş varsa yüklenir; yoksa ilk kayda kadar yalnız tasarım açılır. Seçilen klasörün dışındaki dosyalar okunmaz. Klasör seçme API'si olmayan web sürümünde aynı açma akışı tarayıcı kayıtlarını veya klasör içe aktarmayı sunar. İçe alınan gerçek geçmiş doğrulanıp tarayıcı deposuna taşınır; App bu konumu gösterir, kaynak cihaz klasörüne yazmaz. Hata/iptal mevcut belgeyi ve son başarılı kaydı korur.

Native dosya deposu disk kilidiyle, web cihaz klasörü aynı origin içindeki tarayıcı kilidiyle yazılır. Web ve native'in aynı cihaz klasörüne eşzamanlı yazması ortak kilitle korunmaz; bu aşama böyle bir ortak düzenleme garantisi vermez. IndexedDB işlemleri kendi deposunda atomiktir.

Publish bir kayıt revision’ını seçer. Ayrı `services/registry/` servisi checker, canonical kaynak, required engine, pin ve semver kontrollerinden sonra değişmez archive/hash/sürüm üretir. Dönen kaynak eksik vendor dosyalarını çalışma kopyasına taşır; aynı anda değişen pinler ezilmez. Yayınlanmış sürüm, sonra yapılan düzenlemelerle değişmez. Başarılı yayının ardından `project-publish` şablonu gerçek yayın kimliğini içeren tek `desen pull …` komutunu gösterir. Makbuz adresi varsayılan `https://desen.run/` değilse komuta `--registry …` eklenir; Copy command genel `copy` action'ıyla panoya yazar.

Geliştirici bağımsız Rust `desen` komutunu kurar; npm isteğe bağlıdır; ardından kendi reposunda App'in verdiği tek komutla repo kökünde `desen.package/` ve kardeşi, sağ tarafları boş `bindings.json` alır. Birden fazla tasarım için çekişte `--package` ile ayrı kaynak hedefi seçilir. İlk çekiş binding kurulumu veya build kaydı istemez. Kimlik, sürüm, engine ve archive hash’i doğrulanır. `desen run`, çekilen tasarımı CLI'ın kurulumundaki web engine ile yerel tarayıcı uygulaması olarak çalıştırır; birden fazla package varsa `--package` ile seçilir. Çalıştırma registry veya App sunucusuna bağlı değildir; tasarımın kullandığı backend bağlantıları geliştiricinin binding dosyasından gelir. Checker ve formatter aynı Rust core’un native komutlarıdır. Geliştirici backend bağlantılarını kurduğunda binding’lerini doldurup `desen register --registry …` ile uygulama build’ini kaydeder. Sonraki çekiş, bu dosyanın tam hash’i ve gerçek engine sürümü için deploy check’ten geçen en yeni yayını alır; yeni uyumsuz yayın önceki uygun sürümü değiştirmez. Registry kaydı yeniden başlatmada korunur. Yerel kaynak değişikliği veya çekiş sırasında değişen binding güncellemeyi durdurur; geliştiricinin binding metni byte byte korunur.

`sh tools/distribution/build.sh` native CLI ve web runtime arşivini kendi sunucumuz için hazırlar. `sh npm/desen/release.sh` isteğe bağlı katmanı ve web SDK’yı doğrulanmış npm tarball’ına, `sh services/registry/release.sh` registry’yi kendi işletim sistemi/mimarisi için checksum’lı pakete hazırlar. Registry paketindeki Linux servis ve HTTPS proxy örnekleri gerçek alan adı, host, kalıcı disk ve sertifika ister. Kurucunun onayıyla npm ön sürümü `0.1.0-dev.3` yayımlandı; `npm install desen@beta` kurulumu doğrulandı. Public registry ve App dağıtımı, 10 Ekimde sağlanan VPS üzerinde bu sürümün hesap aşamasındadır. GitHub bağlantısı/otomatik binding PR’ları ve uygulamanın açılışta yayın sorgulaması bu yerel servis aşamasının dışında kalır.

`sh apps/desen-app/scripts/web.sh` aynı 8000 portunda App ile registry API’sini başlatır. `sh apps/desen-app/scripts/macos.sh` native App'i açar; registry'yi ayrıca başlatmaz. Yerel geliştirmede macOS hesap, kayıt ve yayınlama için aynı 8000 sunucusunu kullanır. Native App servise ayrı bindings dosyasıyla bağlanır; token tasarım dosyasına veya yayınlanan pakete girmez. Hesap yetkisi güncel App backend'inde doğrulanır; engine ve shell hesap modelini bilmez.

Birbirine bağlı contract tanımları Declarations bölümünde taslak olarak hazırlanır. Apply declarations, genel `run-commands` ile hepsini tek checker kontrolü ve tek undo adımında uygular. Geçersiz ara taslak görünür; kabul edilene kadar asıl belge değişmez. Değerler halen metin/ifade girişidir; kodsuz davranış kurucu bu aşamanın dışındadır.

**Ajan doğrulaması — 9 Ekim.** `scripts/check.sh`, üç tam arayüzden yeniden kurma testi ve native macOS smoke geçti. İnsan kabul kutuları ajan testiyle işaretlenmez.

Canlı macOS App'te kendi paketini açma, ayrı test klasörüne ilk kayıt, adlandırılmış kayıt noktası, yeni Page'in otomatik kaydı, eski noktaya dönüp yeni revision oluşturma, yeniden açma ve beş revision içeren ZIP dışa aktarma denendi. App üzerinden yerel registry'ye `desen/playground@0.0.1` yayımlandı; npm istemcisiyle çekilen kaynak checker'dan geçti, `publish` için bağlantısı boş binding dosyası oluştu. Gerçek tarayıcı IndexedDB'sinde kayıt, çakışma, geçmiş, ZIP ve yeniden açma geçti. Web cihaz klasörü seçicisinin canlı kontrolü ayrı tutulur; IndexedDB testi bu pencerenin insan kabulü değildir.

**Tek açma akışı — 9 Ekim.** Eski ayrı buton, state ve yanıt işleyicisi kaldırıldı. Tam kapı, 114 App arayüz testi, üç tam yeniden kurma ve macOS pencere testi geçti. Gerçek tarayıcı deposuna beş revision içeren klasör aktarıldı; yeniden açmada geçmiş ve dosyalar korundu, geçici test kaydı temizlendi. Canlı macOS App'te aynı butonla geçmişli depo ve mevcut App kaynak klasörü açıldı; kaynak açılışında eski kayıt yetkisi temizlendi. Web'de cihaz klasörü seçicisinin insan kabulü bu backend kontrolünden ayrı kalır.

**Tek komutla geliştiriciye aktarım — 10 Ekim.** Yayın makbuzu kimlik ve gerçek registry adresini taşır; App bunu Copy command düğmesiyle paylaşır. Hazırlanan `0.1.0-dev.4` paketi standart global npm kurulumuyla doğrudan `desen` komutunu sağladı. Canlı App yayını boş bir geliştirici reposuna bu komutla çekildi; kaynak ve boş bağlantı iskeleti doğrulandı. Tam kapı, 126 App testi ve macOS pencere testi geçti; üç tam yeniden kurma 904 saniyede tamamlandı. Bağımsız incelemede engel bulunmadı. `0.1.0-dev.4`, npm’de `beta` etiketiyle yayımlandı. Gerçek npm kurulumu ve ikinci boş repoda aynı tek komutla çekiş doğrulandı; npm arşiv hash’i hazırlanan paketle eşleşti.

**Geliştirici çalıştırma komutu — 10 Ekim.** Kurucu komut adını `desen run` olarak seçti. `0.1.0-dev.5` npm’de `beta` etiketiyle yayımlandı ve doğrudan npm’den global kuruldu. 29 npm testi geçti; yeni komutun yardım testi önceki commit'te başarısız oldu. Bağımsız incelemede engel bulunmadı. Çekilmiş kart, App/registry kapalıyken gerçek tarayıcıda npm engine’iyle açıldı. Bu aşama yalnız npm CLI ve belgeleri değiştirdi; engine ve App kaynakları önceki tam kapının doğruladığı haliyle kaldı. Native CLI'ın mevcut `serve` komutu korunur.

**Bağımsız Rust CLI — 10 Ekim.** `pull`, `register` ve `run` genel Rust CLI'a taşındı; npm web SDK ve aynı komuta yönlendiren isteğe bağlı kurulum kanalıdır. Tam kapı, üç yeniden kurma testi ve bağımsız inceleme geçti. Apple Silicon macOS'ta bağımsız arşivden kurulan CLI, Node/npm/Rust araçları olmadan App'ten yayımlanan kartı çekti, build kaydı yaptı ve tarayıcıda çalıştırdı; kartın davranışı denendi. App tasarımı değişmedi. `0.1.0-dev.8` paketleri yerelde hazırdır; npm'de `0.1.0-dev.7` kalır, `desen.run` için genel sunucu kurulumu beklenir. [Dağıtım kararı](../../.desen/sdk/docs/decisions/native-cli-distribution.md) kapsamı ve platform sınırını açıklar.

## Property girişleri: ilk uygulanan aşama

Sağ panelin [property giriş kataloğu](../property-controls.md) şemadan üretilir; hiçbir property kaldırılmaz. Boolean ve sabit seçenekler `.dsn` içindeki `property-row` seçicisiyle yazılır. Sayı/birim ve renk girişi kolaylaştırılır; metin, ifade ve bileşik değerler mevcut input'ta kalır. Bu aşama aşağıdaki tam davranış kurucusunu veya backend işlerini tamamlanmış saymaz.

Aşağıdaki Tasks yol haritası 4 Ekim planının kaydıdır. Güncel kayıt/yayın aşaması web ve macOS HTTP taşımasını ve contract bildirimi düzenlemeyi kullanır; bunlar artık bekleyen altyapı işleri değildir. Bu yetenekler kodsuz davranış kurucunun veya insan kabulünün tamamlandığı anlamına gelmez.

Desen App sürüm 2, ürünleşen Desen editörünün devamıdır; aynı `apps/desen-app/desen.package/` tasarımı geliştirilir. İlk sürüm [sürüm 1](../version-1.md)'dedir. Bu sürüm vizyonun henüz kanıtlanmamış iki iddiasını ölçer ([founder-questions.md](../../.desen/sdk/docs/founder-questions.md)):

- **(A)** Uygulama backend'e sadece `bindings.json` ile bağlanır.
- **(B)** Davranış kod yazmadan kurulur.

Ayrıntılı İngilizce plan ve inceleme yerel `.work/trial-*.md` dosyalarındadır.

## Deneme uygulaması: Tasks

Desen App'te kurulacak bir görev listesi ve ona ekleme yapan bir form. Tasks, bu sürümün yeteneklerini ölçen küçük bir kanıt tasarımıdır; her parçası bir iddiayı kanıtlar.

Tasks denemesi `sh scripts/trial.sh tasks` ile, yerel API `sh scripts/trial.sh api` ile çalıştırılır. Bunlar Desen App’in başlatıcısı değildir; App için `sh apps/desen-app/scripts/web.sh` kullanılır. İki arayüz aynı anda başlatılmaz: arayüz portu 8000’dir.
- **Liste:** yükleniyor, boş, hata (tekrar dene düğmesiyle) ve hazır durumlarının hepsini gösterir.
- **Form:** boş başlık bir mesaj gösterir ve hiçbir şey göndermez. Kayıt sürerken form kilitlidir ve düğmede "Adding…" yazar.
- **Hata eşleme:** aynı başlık 409 döner, `duplicate` hatasına eşlenir ve bir mesaj gösterir.
- **Yenileme:** eklemeden sonra liste `bindings.json`'daki `refreshes` ile kendiliğinden yenilenir; tasarımda bunun için hiçbir şey yoktur.
- **API biçimi:** API listeyi `{data: …}` içinde döner; bu da `bindings.json`'da çözülür.

Tasks denemesinin contract'ı hazır bir cevap anahtarıdır. App'teki Declarations bölümü type ve contract üyelerini, parametrelerini ve sonuç türlerini genel belge komutlarıyla düzenler; bu metinle çalışan girişler kodsuz davranış kurucunun yerine geçmez.

## Kanıt ölçütleri

| İddia | Düzey | Kanıt |
|---|---|---|
| A | ekransız | Senaryolu sahte bir backend'e karşı belirlenimli test |
| A | canlı | Tarayıcıda yerel API'ye karşı |
| A | backend değişimi | Farklı biçimde ikinci bir API; sadece `bindings.json` değişir, kareler birebir aynı kalır |
| B | bugün | Tasarımcı panele Desen satırı yazar. **Kodsuz değildir.** |
| B | model | Ekranın her satırı [language/08](../../.desen/sdk/docs/language/08-document-editor.md) §8.3 komutlarıyla, parametreleri §8.5–§8.6 seçenek setlerinden seçilerek kurulabilir. Kanıtı bir replay ajanıdır. Serbest giriş sadece metin, sayı, renk ve adlar içindir. |
| B | insan | Bir tasarımcı aynı seçenekleri gösteren bir editörde ekranı yardımsız kurar. **Asıl iddia budur.** |

Desen App'in kendi belge modeli üstüne dar bir seçici yazılmaz. Bu, insan arayüzüyle ajanın aynı seçenekleri kullanması kuralına aykırı ikinci bir seçenek modeli olurdu ve mimari hakkında hiçbir şey kanıtlamazdı.

Sunulan her seçenekten geçerli bir değere ilerleyebilmek ürün hedefidir. Seçenekler type kurallarından gelir; bitirilen değer checker ve mevcut `complete`/`run-command` yolu ile kontrol edilir. Kanıt, tam tasarımın aynı editörde adım adım kurulmasıdır. Bütün olası devamların önceden hesaplandığı varsayılmaz.

## Denemelerin yalıtımı

Sürüm 2, aynı Desen App'i ve testlerini geliştirir. Kurucu ve ajanlar arayüzü her zaman `apps/desen-app/scripts/web.sh` ile 8000'de kontrol eder. Deneme kaynakları ayrı package'larda tutulur.

| Alan | Kural |
|---|---|
| Sürüm geçişi | Sürüm 1'in kalan kabul kontrollerinden sonra sürüm 2 dalları main'den açılır; kapının tabanı o main'dir. Desen App tasarımı ve genel `data.schema` özellikleri bu sürümün kapsamında geliştirilir. |
| Tasarımın kaynağı | Kayıt ve açma akışı yukarıdaki kayıt aşamasındadır. Son başarılı arşiv önbelleği ayrı bir yükleme yedeğidir; tasarımcının kayıt geçmişinin yerine geçmez. |
| Klasörler | Deneme `apps/trials/` altında durur: cevap anahtarı olan package, `bindings.json`'lar, yerel API. Tasarımcının çıktıları `.work/` ya da `target/` altına yazılır. Editörün tasarımı `apps/desen-app/desen.package/` içinde geliştirilir. Deneme build çıktıları `target/trial-web/`'e yazılır; web shell'in kodu (`crates/desen-shell-web/web/*.js`) genel ve geriye uyumlu eklemelerle değişir. |
| Package'lar | Tasks cevap anahtarı `desen/tasks-trial`, editör denemesi `desen/editor-trial` package'ıdır. Desen App'in kendisi `apps/desen-app/desen.package/` içinde geliştirilir. |
| Çalıştırma | Arayüz ve ajan kontrolleri aynı 8000 sunucusunu kullanır. Geliştirme sayfaları `?fallback=0` ile açılır; böylece yükleme hatasında önbellekteki eski arşiv bir "geçti" sonucu oluşturmaz. Canlı backend denemesinin yerel HTTP API'si ayrı bir servistir; arayüz için yeni port açılmaz. |
| `bindings.json` | Normal `desen run`, package, WASM, bindings ve mount önekini HTML'deki başlatma verisiyle verir; URL tasarımın route'udur. Bindings dosyası okunamazsa shell başlamaz ve nedeni panelde görünür. Web SDK'nın `start` seçenekleri veya belirtilmeyen seçenekler için aynı origin'deki `?bindings=`, `?package=`, `?wasm=` parametreleri geliştirme yoludur; normal CLI başlatma verisinin yerine geçmezler. Web SDK'nın arşiv yedeği de aynı bindings'le yüklenir. |
| Dallar | Her aşama kısa ömürlü bir dalda yapılır ve kapılar geçince birleşir. Aynı dosyalarda çalışan performans işiyle paralel yürümez. |
| Engine | Engine denemeyi bilmez; hiçbir özel durum, bayrak ya da yol yoktur. Yeni yapılar spec'in kendi özellikleridir ve bir yapı alt küme için tamamlanana kadar R7403 ile reddedilmeye devam eder. |

**Her birleşmede kapılar:**
- `scripts/check.sh` yeşildir.
- Deneme kapısı (`scripts/trial-guard.sh DAL`) main'in checkout'undan çalıştırılır ve deneme dalını yargılar; dalın kendi kopyası yargıç olamaz, çünkü aday dal onu zayıflatabilir. Mevcut kapı altyapı denemesi için yazılmıştır; Desen App ve schema değişiklikleri başladığında beklentileri sürüm planına göre güncellenmelidir. Dalın kapıya ve `check.sh`'a yaptığı değişiklikler gözden geçirilmek üzere gösterilir. Sürümün kontrolleri şunları korur:
  - app'in mevcut yetenekleri ve onları sınayan testler;
  - shell'in `state.persistence` için sunduğu saklama protokolü ve kodlaması uyumludur (`crates/desen-shell-web/web/tests/storage.test.mjs`); `crates/desen-shell-web/web/` altındaki her fark gözden geçirilmek üzere listelenir;
  - app senaryosunun kareleri, request'leri, saklama request baytları, diagnostic'leri ve semantics çıktıları sürümün beklenen davranışıyla uyuşur;
  - paneli kuran atanabilen `data.schema` entry'lerinin uyumluluğu korunur.
- Belge uyumluluğu: her tür değeri içeren package dosyaları hatasız okunur ve canonical metne aynı yazılır. Kayıt aşaması ayrıca yeniden açma, geçmiş, gerçek dosya baytları ve başarısız yazmanın belgeyi korumasını sınar.

## Aşamalar

| Aşama | İş | Sonuç | Gün |
|---|---|---|---|
| S0 | İskelet ve kapılar: cevap anahtarı package'ı, yerel API, deneme scripti, uyumluluk testi, deneme kapısı. **Tamam.** | Temel | 1–2 |
| A1 | HTTP taşıma: genel `http` request'i web ve macOS shell'lerinde gönderilir. | A: altyapı | 2–3 |
| A2 | Binding adapter: `bindings.json` okuma, request kurma, tipli JSON, hata eşleme. **Tamam;** runtime'a A4'te bağlanır. | A: eşleme | 3–4 |
| A3 | Contract kontrolleri (D40xx). **Tamam.** | A ve B için gerekli | 1–2 |
| A4a | Source'lar: response task'ı ve bir yükleme, ekransız | A: liste | 2–3 |
| A4b | Argüman değişimi, bayat cevaplar, unmount, `reload` | A: liste tam | 2–3 |
| A5 | Contract `invoke`, stream handle'ları, `refreshes`; sistem dosya/klasör seçimi sürüm 1'de | A: form | 2–3 |
| A6 | Kabul testi, backend değişimi, canlı deneme | **A kanıtlandı** | 1–2 |
| B1a | Komutlar ve yapısal seçenekler. **Tamam:** Tasks ekranının yapısı seçerek kuruluyor; kalan 23 ifade/bildirim satırı B1b'nin; çalışan ekranın iki viewport boyut okuması da bunların içindedir. | B: mekanizma | 3–4 |
| B1b | Değer kurucu: ifadeler ve action'lar; sunulan her seçenekten adım adım geçerli değere ilerlemek, bitişte checker kontrolü | B: mekanizma | 5–7 |
| B2 | Replay ajanı ekranı sadece seçerek kurar; ikinci bir ekranla da denenir. | **B modelde kanıtlandı** | 2–3 |
| H0 | Ucuz insan denemesi: numaralı seçimlerle çalışan bir konsol | Seçerek kurmanın bir insan için işleyip işlemediği | 1–2 |
| — | **Kontrol noktası:** H aşamalarına B2 ve H0'ın ölçümleriyle karar verilir. | | |
| H1–H4 | Desen App arayüzünün geliştirilmesi (seçiciler, dosya açma ve kaydetme, çalıştırma), tasarımcı oturumu | **B insanda kanıtlandı** | 15–21 |

A ve B yolları birbirinden bağımsızdır ve paralel yürüyebilir. A yolu, performans dalgasının `runtime/mount.rs` ve `reactive/` üzerindeki işi birleştikten sonra A4'e girer.

## Riskler

- **Kalan mekanizmalar.** Genel contract çağrıları ve HTTP taşıması yayın akışında kullanılır. B1b'nin kodsuz değer kurucusu ve Tasks'in kalan insan kanıtları ayrı işlerdir.
- **Seçerek kurmanın bir tasarımcıya zor gelme ihtimali.** Bu yüzden H0, H aşamalarından önce gelir.
- **Performans işiyle aynı dosyalar.** Sıra buna göre kurulur.
- **Seçerek kurmayı tamamlayabilmek.** Type kuralları ve checker ile sunulan adımlar aynı editörün arayüzünde denenir. Tam tasarıma ulaşamayan bir seçenek veya eksik adım başarısızlık olarak kaydedilir.

# MVP 2: İlk uygulama denemesi

Son güncelleme: 2026-10-01 · Çalışma dalında A1–A6: web/macOS HTTP, binding, source ve handle yaşam döngüsü; iki backend için ekransız kabul ve canlı deneme geçti. B1b çekirdeği record/list/map, koşul/Match, okuma, operatör, çağrı/lambda, state ve contract action’ları, Let/Emit, altı declaration değeri, tekrar, indeks, metin şablonu, handler key ve açık symbol kurmayı destekliyor. Font seçenekleri gerçek package envanterinden gelir. Desen function köprüsü ve numaralı konsol aynı seçenek/taslak API’sini kullanır. B2 tam playground replay’i ve H0 insan oturumu sürüyor; bütün MVP2 veya insan arayüzü kabulü tamam değildir. Birleşme için son tam kapı ve uyumluluk denetimi ayrıca gerekir; tek-konu aşamalarının kanıtları [build log’dadır](build-log.md).

İlk MVP'de Desen diliyle yazılmış bir editörün çalıştığı gösterildi; kendini kurma ölçütü [mvp.md](mvp.md)'dedir. MVP 2 vizyonun henüz kanıtlanmamış iki iddiasını ayrı ayrı ölçer ([founder-questions.md](founder-questions.md)):

- **(A)** Uygulama backend'e sadece `bindings.json` ile bağlanır.
- **(B)** Davranış kod yazmadan kurulur.

**MVP2 öncesi düzeltme:** [Property giriş sınıflandırması](property-controls.md), [tam katalog](property-catalog.md), [property ilişkileri](property-relationships.md) ve [engine varsayılanları raporu](engine-default-audit.md) hazırlandı. Kurucunun kesin ilkesi: engine hiçbir eksik tasarım değerini varsayılanla tamamlayamaz; kapsam yalnız renk değildir. Desteklenen schema/runtime/çizim yolları düzeltildi; R7019 eksik ilişkiyi mevcut engine diagnostic kanalında bildiriyor. İlerideki backend oluşturma fonksiyonları değerleri açıkça tanımlayarak tasarımcı işini kolaylaştıracak; bu kolaylık engine default’uyla sağlanmayacak. İlk düzeltmenin tam kapısı, üç arayüzden yeniden kurma testi, performans sınırları ve canlı web/macOS kontrolleri geçti; sonraki inceleme ve düzeltmenin kanıtı aynı raporun 8. bölümündedir.

Ayrıntılı İngilizce plan ve inceleme yerel `.work/trial-*.md` dosyalarındadır.

**Bağımsız inceleme sonrası sıra:** MVP2’nin ilk typed değer kurucu taslağı yerel çalışma commit’inde korundu. MVP1 tabanındaki readout, checker ve ayıklama kusurları düzeltildi; tam kapı, hız sınırları ve canlı web/macOS kontrolü geçti. Taslak bu tabana uyarlandı; B1b’nin kalan kontrolleri tamamlanıyor. Taslak henüz MVP2 kabulü değildir. Kurucu 30 Eylül’de sonradan eklenen 16 manuel adımı ayrıca onayladı; MVP1 tabanının güncel insan kabulü tamam.

**H1 dosya önkoşulu:** Genel `system.file.open/save` engine ve shell yaşam döngüsü [ayrı aşamada](mvp2-system-files.md) uygulanır. Bu altyapı kanıtı H1–H4 editör UI’sini, tam archive codec’ini veya insan kabulünü tamamlanmış saymaz.

**Font seçenekleri:** `assets font` ve type'ı `font` olan parameter/record parçaları engine family'lerini, package fontlarını ve doğrudan dependency fontlarını aynı genel seçenek sorgusundan alır. Kaynak dışındaki package dosyaları taslak baseline'ında korunur. Bu seçenek desteği renderer'ın desteklediği font kapsamını genişletmez.

**B1b başlangıcı:** Taslak güncel tabana uyarlandı. Tipli record alanları, list elemanları, iç içe koşullar ve görünen lexical okumalar aynı komut modelinden seçilir. Tasarım hiçbir ara adımda değişmez; bütün parçalar tamamlandığında tek `set` uygulanır. Seçenekler hızlı bir tür ve yapı denetiminden geçer; bu denetim tasarıma değer yazmaz. Bu aşama bütün B1b veya insan arayüzü kabulü değildir.

**B1b okumalar:** Record alanları, `self`/`parent`/`@thing` capability ağacı ve handler'ın gerçek `event` alanları aynı checker kapsamında seçilir. Koşulun olumlu/olumsuz dalı kendi narrowing olgularını taşır. Navigasyon receiver'ı tasarıma yazılmaz; yalnız terminal seçim yazılır. Optional boolean okumaları test yerine doğrudan sunulmaz. Çağrı, declaration ve indeks dilimleri aşağıdadır.

**B1b operatörler:** Unary ve binary ifadeler aynı seçenek/taslak API’sinde kurulur. Operandlar gerçek checker ile sınanır; `and` ve `or` sağ tarafı kendi narrowing olgularını taşır. Operatörler Desen function köprüsünden de seçilebilir. Repeat/key ve action dilimleri aşağıdadır; B2 ve insan arayüzü kabulü henüz tamam değil.

**B1b çağrılar:** Library function’ları ve callable capability/event okumaları aynı taslakta konumsal argümanlarla kurulur. Argümanlar gerçek overload denetiminden, lambda gövdesi gerçek kapsam ve tip çıkarımından geçer. Parametre adları §8.6’ya göre `x<n>`/`i<n>` üretilir; imza default’ları kaynağa yazılmaz. Desen tüketicisi aynı köprüden çağrı ve lambda kurup çıkan tasarımı çalıştırır. Bu dilim B2’nin Tasks 21 satırını, ikinci ekranını veya insan arayüzü kabulünü tamamlamaz.

**B1b declaration:** `state.local`, `state.derived` ve `data.binding` entry’leri aynı seçenek/taslak API’siyle kurulur. Ad ve tür de seçilir; başlangıç ve argüman ifadeleri mevcut değer kurucusuna gider. Optional alias başlangıç değersiz kullanılabilir. Sonuç tek `set` komutudur; [bu dilim](mvp2-declaration-values.md) bütün B1b veya B2 kabulü değildir.

**B1b tekrar ve parçalar:** `structure.each` source, açık veya üretilmiş alias ve inline key ile kurulur. List/map indeksleri ve literal/ifade parçalı metin şablonu aynı taslağı kullanır. Alias kapsamını, gereken key'i, index türünü ve interpolation sınırını gerçek checker belirler. Desen tüketicisi çıkan tasarımı çalıştırır. B2 ve insan arayüzü kabulü sürüyor.

**B1b handler ve action:** Filtre, handle subscription, trigger ve custom event/listener key’leri aynı seçenek modelinde kurulur; `finish-key` bir `LineRef` verir. If/Match, contract Invoke/Reload, lexical Let ve custom Emit mevcut checker kapsamını kullanır. Açık symbol/any değerlerinde ad girişiyle symbol literal kurulur; kapalı enum sonlu seçeneklerini korur.

**B1b arayüz bildirimleri:** `structure.parameters`, `state.persistence` ve `events.custom` aynı taslak ve tek `set` yoluyla kurulur. Parameter’ın required/optional/bind kuralı, persistence’ın gerçek local hücresi ve package’a özgü anahtarı, custom event’in payload record kuralı gerçek checker’dan gelir. İç içe sabit çağrı seçenekleri aynı denetimden geçer. Hedefli testler ve bağımsız inceleme geçti; tam entegrasyon kapısı ve insan kabulü ayrıca bekler.

**B2 Tasks ve ikinci ekran:** Tasks’ın 21 davranış satırı ve bütün yapısı bağımsız canonical fixture ile eşit kuruldu; aynı özgün runtime kabul senaryosu iki binding için bütün tick ve CPU çıktılarında eşit. Scorecard ayrıca gerçek pointer, state, semantics ve glyph/CPU çizimini doğruladı. İki replay’de kod girişi yoktur; final taban kırılması ve sayılar build log’dadır. Bu kanıtlar H0 veya bütün MVP2 kabulü değildir.

**H3 hazırlığı:** `trials/editor.desen`, bütün sunulan seçenekleri ve literal/ad girişlerini mevcut Desen köprüsünden kullanan bir prototiptir. Sekiz gerçek pointer/metin senaryosu taslağın atomikliğini, page/template ayrımını, çıkan tasarımın runtime/CPU davranışını ve gerçek arşiv aç/kaydet/yeniden açmayı sınar. Asset byte’ları, parse edilemeyen dosyalar ve engine diagnostic’leri korunur. Bu hazırlığın [kararı ve kanıt sınırı](decisions/typed-editor-prototype.md) ayrıdır; H0/H4 insan kabulü, canlı shell panelleri ve tam entegrasyon kapısı tamam değildir.

**B2 MVP1 yeniden oynatması:** Özgün MVP1 kurulum arşivinin 908 adımı seçeneklerle oynatılır: 905 geçerli kurulum ve üç ayrı tipli ret. Kod girişi yoktur; serbest girişler yalnız metin, sayı, renk, yol ve ad içindir. Oynatma sonuna kadar geçer ve çıkan package özgün playground'la eşittir (editörün yazmadığı gereksiz `state.local` tipleri hariç, [08](language/08-document-editor.md) §8.10 madde 3); süre ve sayılar [build log'dadır](build-log.md). `scripts/check.sh` bunu release'de çalıştırır. Yalnız bağlı lambda adları [ayrı kararın](decisions/typed-replay-lambda-names.md) sınırında eşlenir; diğer adlar ve değerler aynı kalır. Gerçek runtime/CPU çıktısı ayrıca karşılaştırılır; source introspection eşitliği veya korunan MVP1 byte kapısının değiştiği iddia edilmez. Bu kanıt H0 veya bütün MVP2 kabulü değildir.

İnsan kabulü için ayrı [H0/H4 deneme listesi](mvp2-human-run.md) vardır; otomatik veya canlı ajan sonucu bu kutuları doldurmaz.

## Deneme uygulaması: Tasks

Bir görev listesi ve ona ekleme yapan bir form. Uygulama bilerek küçüktür; her parçası bir iddiayı kanıtlar.
- **Liste:** yükleniyor, boş, hata (tekrar dene düğmesiyle) ve hazır durumlarının hepsini gösterir.
- **Form:** boş başlık bir mesaj gösterir ve hiçbir şey göndermez. Kayıt sürerken form kilitlidir ve düğmede "Adding…" yazar.
- **Hata eşleme:** aynı başlık 409 döner, `duplicate` hatasına eşlenir ve bir mesaj gösterir.
- **Yenileme:** eklemeden sonra liste `bindings.json`'daki `refreshes` ile kendiliğinden yenilenir; tasarımda bunun için hiçbir şey yoktur.
- **API biçimi:** API listeyi `{data: …}` içinde döner; bu da `bindings.json`'da çözülür.

Contract MVP 2'de hazır verilir; editörün contract'a üye ekleme adımı ([flows.md](flows.md)) bu denemenin dışındadır.

## Kanıt ölçütleri

| İddia | Düzey | Kanıt |
|---|---|---|
| A | ekransız | Senaryolu sahte bir backend'e karşı belirlenimli test |
| A | canlı | Tarayıcıda yerel API'ye karşı |
| A | backend değişimi | Farklı biçimde ikinci bir API; sadece `bindings.json` değişir, kareler birebir aynı kalır |
| B | bugün | Tasarımcı panele Desen satırı yazar. **Kodsuz değildir.** |
| B | model | Ekranın her satırı [language/08](language/08-document-editor.md) §8.3 komutlarıyla, parametreleri §8.5–§8.6 seçenek setlerinden seçilerek kurulabilir. Kanıtı bir replay ajanıdır. Serbest giriş sadece metin, sayı, renk, yol ve adlar içindir. |
| B | insan | Bir tasarımcı aynı seçenekleri gösteren bir editörde ekranı yardımsız kurar. **Asıl iddia budur.** |

Playground'un kendi belge modeli üstüne dar bir seçici yazılmaz. Bu, insan arayüzüyle ajanın aynı seçenekleri kullanması kuralına aykırı ikinci bir seçenek modeli olurdu ve mimari hakkında hiçbir şey kanıtlamazdı.

## İzolasyon

**Çalıştırma düzeni:** Ekransız kanıtlar geçtikten sonra canlı deneme yalnız `127.0.0.1:8000` kullanır. `scripts/trial.sh prepare` build dosyalarını hazırlayıp kapanır; `app` aynı listener'da web dosyalarını ve API'yi sunar. Mevcut playground yedeği, tarayıcı projesi ve insan kontrol işaretleri korunur. Gerekçe: [tek origin kararı](decisions/single-origin-trial.md).

MVP 2'nin hiçbir aşaması playground'a, testlerine ve kayıtlı tasarımınıza dokunmaz.

| Alan | Kural |
|---|---|
| MVP 1 | MVP 1'in aşamaları playground'u ve `data.schema`'yı (`structure.example`'ın type'ı) değiştirir. Deneme dalları MVP 1 bittikten sonra main'den açılır; kapının tabanı o main'dir. |
| Kayıtlı tasarım | :8000'deki kayıtlı tasarımın yedeği `.work/backup/`'a alınmadan çalışan süreç değiştirilmez. Deneme playground'un kaynak package'ına veya belge anahtarına yazmaz. Dönüşte playground kendi package'ıyla yeniden açılır; insan kontrol işaretleri değişmez. |
| Klasörler | Deneme `trials/` altında durur: cevap anahtarı olan package, `bindings.json`'lar, yerel API. Tasarımcının çıktıları `.work/` ya da `target/` altına yazılır. `playground.desen/` ve `docs/samples/` değişmez. Deneme build çıktılarını `crates/desen-shell-web/web/`'e değil `target/trial-web/`'e yazar; web shell'in kodu (`crates/desen-shell-web/web/*.js`) sadece genel ve geriye uyumlu eklemelerle değişir. |
| Package'lar | Kimlikler `desen/tasks-trial` ve `desen/editor-trial`; persisted state adresleri package kimliğini içerdiği için playground'unkiyle çakışamaz. `desen/playground` kimliğini kullanan bir deneme package'ı kapıda reddedilir. Origin başına last-good archive slotu ortaktır; onu package kimliği ayırmaz. Denemede `fallback=0` zorunludur. |
| Portlar | Tek listener `127.0.0.1:8000`: statik web dosyaları ve `/api/tasks` birlikte sunulur. Script başka `PORT` değerini reddeder; `api`, aynı listener'ın web dosyalarını da sunan uyumluluk adıdır. `editor` ve `designed` modları uygulanmıştır; güncel canlı kabul ayrıca kaydedilir. Sayfa açık `package`, `wasm` adresleri ve `fallback=0` ile açılır; `bindings` yalnız seçilmişse adresdedir. API yalnız kendi loopback Host'unu ve aynı origin'i kabul eder; başka origin 403, başka Host 421, JSON olmayan POST 415 alır. Origin'siz native HTTP isteği kabul edilir. |
| `bindings.json` | Sayfa adresindeki bir parametreyle verilir (`?bindings=`), mevcut `?package=` gibi. Verilmezse playground'un yükleme yolu birebir aynı kalır. Sayfanın adını verdiği dosya okunamazsa shell başlamaz ve nedeni panelde görünür; son başarılı arşiv aynı bindings'le yüklenir. Adres parametreleri (`?bindings=`, `?package=`, `?wasm=`) sadece sayfanın kendi origin'ini gösterebilir: bir link'le başka bir backend, tasarım ya da engine verilemez. |
| Dallar | Her aşama kısa ömürlü bir dalda yapılır ve kapılar geçince birleşir. Aynı dosyalarda çalışan performans işiyle paralel yürümez. |
| Engine | Engine denemeyi bilmez; hiçbir özel durum, bayrak ya da yol yoktur. Yeni yapılar spec'in kendi özellikleridir ve bir yapı alt küme için tamamlanana kadar R7403 ile reddedilmeye devam eder. |

**Her birleşmede kapılar:**
- `scripts/check.sh` yeşildir.
- Deneme kapısı (`scripts/trial-guard.sh DAL`) main'in checkout'undan çalıştırılır ve dalı yargılar; dalın kendi kopyası yargıç olamaz, çünkü aday dal onu zayıflatabilir. Dalın kapıya ve `check.sh`'a yaptığı değişiklikler gözden geçirilmek üzere gösterilir. Şunları doğrular:
  - playground dosyalarında ve testlerinde fark yoktur; birleşme tabanında çalışan, yolunda ya da adında `playground` geçen her test dalda da çalışır;
  - kayıtlı tasarımın `localStorage` anahtarı (`desen:<hex adres>`) ve kodlaması değişmemiştir (`crates/desen-shell-web/web/tests/storage.test.mjs`); `crates/desen-shell-web/web/` altındaki her fark gözden geçirilmek üzere listelenir;
  - playground senaryosunun bütün çıktıları birebir aynıdır: kareler, request'ler, kayıt baytları, diagnostic'ler ve semantics;
  - atanabilen `data.schema` entry'leri değişmemiştir, çünkü paneli onlar kurar.
- Uyumluluk testi: her tür değeri içeren bir playground belgesi kayıttan hatasız yüklenir ve baytı baytına aynı geri yazılır.
- Playground'un seçim karesi ölçüm kapısı geçer: release build'de 20 seçim değişiminin medyanı en çok 16 ms'dir (30 Eylül medyanı 7,58 ms).

## Aşamalar

| Aşama | İş | Sonuç | Gün |
|---|---|---|---|
| S0 | İskelet ve kapılar: yedek, cevap anahtarı package'ı, yerel API, deneme scripti, uyumluluk testi, deneme kapısı. **Tamam.** | Temel | 1–2 |
| A1 | HTTP taşıma: web ve macOS shell’de gönderim. **Tamam.** | A: altyapı | 2–3 |
| A2 | Binding adapter: `bindings.json` okuma, request kurma, tipli JSON, hata eşleme; runtime bağlı. **Tamam.** | A: eşleme | 3–4 |
| A3 | Contract kontrolleri (D40xx). **Tamam.** | A ve B için gerekli | 1–2 |
| A4a | Source’lar: response task’ı ve yükleme, ekransız. **Tamam.** | A: liste | 2–3 |
| A4b | Argüman değişimi, bayat cevaplar, unmount, `reload`. **Tamam.** | A: liste tam | 2–3 |
| A5 | `invoke`, handle’lar, `refreshes`. **Tamam.** | A: form | 2–3 |
| A6 | Kabul testi, backend değişimi, canlı web/macOS denemesi. **Geçti;** [kanıt](tasks-trial.md). | **A kanıtlandı** | 1–2 |
| B1a | Komutlar ve yapısal seçenekler. **Tamam:** Tasks ekranının yapısı seçerek kuruluyor; kalan 21 satır B1b'nin. | B: mekanizma | 3–4 |
| B1b | Değer kurucu: ifadeler ve action'lar; seçenekler tür ve yapı denetiminden geçer, yazılan değer her zaman global geçerlidir | B: mekanizma | 5–7 |
| B2 | Replay ajanı ekranı sadece seçerek kurar; ikinci bir ekranla da denenir. MVP 1'in kendini kurma betiği ([mvp.md](mvp.md)) aynı adımları seçeneklerle tekrar kullanır. | Hedef: **B modelde kanıtlandı** | 2–3 |
| H0 | Numaralı seçim konsolu hazır; otomatik executable kontrolleri geçti. **İnsan oturumu bekliyor.** | Seçerek kurmanın bir insan için işleyip işlemediği | 1–2 |
| — | **Kontrol noktası:** H aşamalarına B2 ve H0'ın ölçümleriyle karar verilir. | | |
| H1–H4 | Deneme editörü (seçiciler, dosya açma ve kaydetme, çalıştırma), tasarımcı oturumu | Hedef: **B insanda kanıtlandı** | 15–21 |

A ve B yolları ayrı kanıtlar taşır. A runtime ve canlı kontrolü tamamlandı; B yolu aynı genel komut/seçenek modelinin kodsuz kurulabildiğini doğrulamaya devam ediyor.

## Riskler

- **Asıl zorluk uygulama değil.** A ve B’nin kalan runtime/kurucu davranışları ile kabul kanıtları işin çoğunu oluşturur.
- **Seçerek kurmanın bir tasarımcıya zor gelme ihtimali.** Bu yüzden H0, H aşamalarından önce gelir.
- **Performans işiyle aynı dosyalar.** Sıra buna göre kurulur.
- **Hızlı denetim bazı çıkmazları sunabilir.** Seçenekler bütün devamlar aranmadan, tür ve yapı denetimiyle sunulur; bir seçim değeri tamamlanamaz bırakabilir. Çıkmazlar gerçek akışlarda sayılır ve build log'da raporlanır; yazılan değer her zaman bütünüyle denetlenir ([karar](decisions/quick-option-check.md)).

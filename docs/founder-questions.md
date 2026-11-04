---
type: record
status: current
scope: core
---

# Founder questions

Kurucunun sorgulamasıyla ortaya çıkan önemli konular. Her soru neyi açığa çıkardığı, neye karar verildiği ve nerede kaldığıyla kaydedilir. En yeni soru en üsttedir.

**21 Ekim sürüm kimliği dönüşümü.** Bu kayıttaki Desen ürün numaraları kurucunun açık isteğiyle `0.x` geliştirme kataloğuna eşlendi. Bu yeni kimliklerle yeniden test veya public yayın yapılmış sayılmaz; hash, tarih ve ham kanıtlar özgün baytları anlatır. [Kalıcı dönüşüm kaydı ve özgün belge hash’leri](records/development-version-migration/README.md) eski kimlikleri korur.

Durumlar: **açık** (karar bekliyor), **karara bağlandı** (uygulanmadı), **uygulanıyor**, **kapandı**.

Tarihli alt kayıtlar o anki durumu korur; sonraki karar eski kaydın ürün hedefini sessizce kaldırmaz. Güncel platform tesliminin yetkili özeti [native shell kararında](decisions/native-shell-publication.md), App'in insan kabulü [kendi kasasındadır](../apps/desen-app/docs/human-run.md). Özellikle 18 Ekim'deki “iOS henüz yok” incelemesi başlangıç durumudur; 21 Ekim geliştirme teslimini geçersiz kılmaz. Park edilmiş konular yalnız bu kayıtta yaşar.

## 2026-11-03 — Web’in gerçek macOS dosya dışa aktarım sınırı

**Gözlem.** Düzeltilmiş Core, iki gerçek FileOpen grant’ini aynı browser File nesneleri olarak teklif etti. Buna rağmen kurucunun gerçek fare bırakmasında alıcı0 dosya gördü; kaynakta dropped=true yalnız platform effect makbuzudur, içerik teslimini kanıtlamaz. [Ham ret](../artifacts/claude-agent-token-handoff/codex-takeover/a8-closure-20261103/browser-cua-files-final-2/receipt.json) değişmezdir. Native macOS uygulamasının gerçek iki dosya/bütün byte aktarımı ayrı geçti.

**Kaynak ayrımı.** Chromium CDP mouse yolu native macOS panosunu atlayıp doğrudan DragTargetDrop kullanabilir; trusted=true ve CUA iç aktarımı2 dosya sonucu OS kabulü sayılmaz. Güncel [macOS pasteboard writer](https://github.com/chromium/chromium/blob/main/content/app_shim_remote_cocoa/web_drag_source_mac.mm#L112) filename/filesystem-file listesini sunmaz; tek binary/download metadata ayrı yoldur. Çalışan binary’nin exact kaynak revision eşliği iddia edilmez; canlı0 sonucu bu sınırla örtüşür.

**Kurucu kararı: uygulandı ve4 Kasım’da teslim edildi.** Kurucu “Evet, bu platform sınırını uygula” dedi. Web dışına dosya sürükleme açık `unsupported` ile bütünüyle reddedilir; text+file teklifi sessiz metin fallback’i yapmaz. Dosya alma, Engine içi dosya sürükleme ve native uygulamanın gerçek çoklu dosya aktarımı korunur. Browser temporary backing denemesi kaldırılır; bu kopyanın OS aktarımını sağladığı önceki yorumu yanlıştı. Son framework/SDK0.9.1/App/aynı8000 otomatik teslimi [A8 kaydıyla](tests.md#3-kasım--a8-etkileşim-ve-erişilebilirlik-doğrulaması) kapandı; fiziksel insan kabulü ayrı kaldı. Yeni extension/native bridge veya indirme/kurulum yetkisi çıkarılmaz.

## 2026-11-01 — Sekiz işin ürün geliştirme hedefi

**Soru.** Kurucu sekiz işin sonunda Desen ile üretim için gerçek ürün geliştirebileceğimiz altyapıya ulaşılıp ulaşılmayacağını sordu.

**Yanıt ve sınır.** Evet, amaç App/genel yazarlık hattı ile tasarlanan arayüzün geliştiricinin backend binding’lerine bağlandığı yeniden kullanılabilir altyapıdır; [ürün ilkeleri](decisions.md) değişmedi. Sekiz kapsamın son doğrulamaları ve App teslimi bitmeden üretime hazır veya kusursuz denmez; her ürünün kendine ait kabul/yayın işi ayrıca vardır. Önceki 6–7 saat tahmini yanlıştı. Bağımsız yeni hedef açmadan özgün A1–A8 açıkları kapatılır. **Durum: uygulanıyor.**

Kurucu aynı gün3–4 saat sonra biten ana iş olup olmadığını ve çalışmanın dağılıp dağılmadığını tekrar sordu. Bu sürede yeni bir A1–A8 başlığı uçtan uca kapanmadı; geçen dar düzeltmeler yeni SDK/App teslimi sayılmaz. Erken geniş tanı koşusu yönetim hatası olarak kaydedildi; aynı programla ilgili dar kontroller bitirilip tam kapılar son kaynağa toplanır. Özgün kapsam korunur; yeni bağımsız hedef açılmaz.

## 2026-11-01 — Emoji dosyası ve şekillendirme hatası

**Karar: onaylandı, uygulama sürüyor.** Kurucu Mozilla Twemoji v0.7.0 fontunun indirilmesini ve şekillendirme sınırında kaynak metni koruyan, başarısız glyph üretimini yayımlamayan, açık tanı veren genel davranışı onayladı. İlk sorudaki R7214 zaten THING_DEPTH için ayrıdır; yeni davranış R7215 kullanır, R7214 değiştirilmez. Başarısız paragraph/run eski ya da kısmi glyph/metric bırakmaz; diğer geçerli çizim sürer. Sessiz başka font ya da uydurma glyph ile hata gizlenmez.

[Exact kaynak makbuzu](../artifacts/claude-agent-token-handoff/codex-takeover/sdk053/completion-audit-20261101/approved-emoji-source1/import-receipt.json)1.474.284B font, SHA2566d90152ee0d29e82fe2a87793af5aa4b7ad13e6538360889e141e81ed299ee8e, COLR0/CPAL ve bütün tablo checksum'larını taşır. Lisans/attribution korunur. Bu Twemoji14 kaynağı tek başına engine Unicode16'nın bütün RGI dizilerinin kapsandığı anlamına gelmez; kurulu motor/App desteği henüz ilan edilmez. Font baytlarının yeni teslimi minor sürüm gerektirir.

## 2026-10-31 — Doğrulanmış SDK kurulum yetkisi

**Kurucu kararı.** “sdk kurulumunu bana sormana gerek yok”. Bu proje kapsamındaki doğrulanmış, yerelde üretilen Desen SDK arşivlerini kurma ve pin güncelleme işi Codex’e devredildi; her farklı arşiv için yeniden onay sorulmaz. Kaynak/arşiv hash, envanter/boyut/mod, değişmez SDK ve bağımsız tüketici doğrulamaları korunur. Diğer indirme/kurulum, global ayar ve yayın yetkileri bu karardan çıkarılmaz. [Agent talimatı](../AGENTS.md#working-with-the-founder) güncellendi. **Durum: kapandı.**

## 2026-10-30 — Tarayıcı sürüklemesinde veri sabitleme zamanı

**Soru ve öneri.** Worker motoru, tarayıcının senkron native `dragstart` callback’inden sonra yanıtlayabilir. Hazırlanmış metin/dosyanın gerçek sürüklemeyle farklılaşmaması için basış task’ı tamamlandıktan sonra aynı kaynak sahibi payload/effect snapshot’ını hem yerel hem dış sürüklemede kullanma önerildi. Mevcut kaynak bunları SLOP’taki ClaimStart’ta alır; [M2](language/schema/03-interaction-input.md) bu erken sabitlemeyi açıkça seçmez.

**Durum: uygulanıyor.** Kurucu gerçek basış işlemi tamamlandığında metin/dosya ve effect verisini sabitlemeyi onayladı. Aynı snapshot yerel ve dış sürüklemede kullanılır; SLOP/lift gerçek claim başlangıcını korur. Dört gerçek BASE assertion’ından sonra aynı testler GREEN verdi; trusted browser aktarımı ayrıca açıktır. Kaynak/preview görüntüsünün basışta rezervasyonu bu veri onayından çıkarılmaz; ayrı soru aşağıdadır.

## 2026-10-29 — Sekiz açık neden günlerdir kapanmadı, vizyon korunuyor mu?

**Soru.** Kurucu sekiz açığın kapanmasını istediğini; uzun süren alt işlerin gerekçesini ve mimarinin vizyona sadık kalıp kalmadığını sordu. Çalışmayı durdurmayı veya geri almayı istemedi.

**Yanıt ve çalışma kararı.** Sekiz kapsam [27 Ekim uygulama sırasıdır](architecture-api-plan.md#27-ekim-2026--yetkilendirilmiş-uygulama-sırası). Paralel, derlenmemiş taslakları çoğaltmak doğrulanmış teslim değildir; entegrasyon ve kapanışın gecikmesi Codex yönetim hatasıdır. Önceki süre tahminleri güvenilir gerçekleşme ölçümü değildi. Mevcut başarısızlıklar dar kök nedenleriyle kapatılır; kod, değişmeyen assertion/bütçe, App sunumu ve son kapılar birlikte doğrulanmadan başlık tamamlandı sayılmaz. Yeni bağımsız hedef açılmaz; bu karar mevcut kapsamı azaltmaz.

**Durum.** Açık. Tek belge modeli, genel motor/App sınırı, ortak authoring hattı, kalıcı veri sahipliği ve [kurucu ilkeleri](decisions.md) korunur. Geliştirme dalının bütün kapıları geçmeden kusursuzluk iddiası verilmez.

## 2026-10-29 — Dosyadan görüntünün kimliği ve kalıcılığı

**Kurucu onayı — 29 Ekim 2026.** `file.image` gerçek PNG/JPEG görüntüsü verir; image storable’dır. Mevcut kalıcılık biçimi yalnız gerçek paket asset referansını (`stem` / `alias::stem`) adlandırır. Seçilen dosyadan üretilen görüntü için sahte asset adı veya paket üretilemez.

**Öneri ve soru.** Genel değişmez görüntü kaynağı özgün PNG/JPEG baytlarını taşır; kayıt/yeniden açma aynı decoder ve ortak sınırlardan geçer. Dosya nesnesi yerine gerçek içerik eşitliği kullanılır. Paket asset’lerinin mevcut kimlik/kodlaması korunur. Kurucu “Evet, bu genel görüntü değerini ekle” cevabıyla bu genel anlam/biçim eklemesini onayladı. Genel değer, codec ve native asset importu kaynakta entegre edildi; derleme/gerçek kayıt-yeniden açma doğrulaması, yeni SDK ve App teslimi henüz tamamlanmadı. Bağımsız renderer, native medya ve diğer kapsam sürer. [Somut karar paketi](../artifacts/claude-agent-token-handoff/codex-takeover/architecture-completion/parallel-20261028/a7-rendering/packet-17/decision-package.md), [değer kuralı](language/05-expressions-types-functions.md#36-file-thing-expr-any-action) ve [kalıcılık](language/04-state-data-contract.md#35-kodlama).

## 2026-10-28 — Kalan işleri ayrı oturumlarda paralel geliştirme

**İstek.** Kurucu A1–A9 kalanlarının ayrı oturumlarla hızlandırılmasını istedi.

**Uygulama.** A1–A8 için ayrı Codex geliştirme oturumları, ana oturumda tek entegrasyon/doğrulama. Yan oturumlar sabit tabandan dosya sahipliğine göre kod/test patch paketleri üretir; ortak çalışma ağacına, vault notlarına ve canlı verilere yazmaz. Böylece kod hazırlığı paralel, bu 8 GB RAM'li makinede Cargo ve ağır doğrulama sırayladır. Yeni cache/worktree kopyası oluşturulmaz; 15 GB disk rezervi ve bütün eski kalite/onay sınırları korunur. [Plan ve sahiplik](architecture-api-plan.md#28-ekim-2026--paralel-codex-oturumları).

## 2026-10-28 — Disk rezervi yeniden 2,8 GB’a indi

**İtiraz.** Kurucu yaklaşık 40 GB alan açmış olmasına rağmen Desen çalışmasının diski yeniden doldurduğunu ve çökme riski yarattığını söyledi; güvenli temizliği devam eden işin önüne aldı.

**Düzeltme.** Yeni Cargo başlatılmadı. Kullanılmayan kesin compiler cache adayları kaldırıldı; gerekli eski programlar eş kopyaları birlikte değerlendirilip decoded SHA/bayt/izinleri korunarak fiziksel sıkıştırıldı. Alan kazandırmayan gruplar geri alındı. 21 manifest dışı Finder `.DS_Store` dosyası temizlendi; 61 snapshot için ilgili son tam doğrulama ve özgün kontrol manifestleri eşliği korundu. 28 Ekim 10:25Z ölçümü 17,46 GB gerçek boş alan verdi; 20 GB hedefi gerçekleşmiş sayılmaz. [Değişmez denemeler ve sonuç](../artifacts/claude-agent-token-handoff/codex-takeover/architecture-completion/disk-recovery-20261028/cleanup-summary.json) ayrıdır.

**Çalışma kuralı.** [Yeni Cargo öncesi en az 15 GB](engineering.md#derleme-ve-disk-rezervi); kapanmış deney cache’ini geciktirmeden kaldır, kanıtları dar delta olarak yedekle. Kaynak, kullanıcı projeleri/history/sırlar ve kurulu SDK korunur. Aynı SSD yedeği disk kaybına koruma değildir. Bu temizlik mimari görevin tamamlanması değildir.

## 2026-10-28 — Çalışmayı kesmeden süre ve tamamlananlar

**Soru.** Kurucu çalışmayı durdurmadan kalan süreyi ve tamamlanan işleri kısa özetlemeyi istedi.

**Kesit.** `084bd810` kaynağında tipli kurucuya record/map, referans/indeks, çağrı/lambda, operatör, metin şablonu ve temel match akışları eklendi; son core 1734/0/4 mevcut ignored, agent 23/0, lint ve bakım geçti. A1 bütünü ve yeni SDK/App teslimi değildir; [güncel kalanlar](architecture-api-plan.md) belirleyicidir. Native pattern kapsam/usefulness açıkları üzerinde çalışılıyor.

**Süre.** Owner A1 ve App entegrasyonu için 12–24 saat çalışma, GPU/platform dahil bütün kapsam için 1–2 hafta düşük güvenli tahmin verdi. Bu ölçülmüş kalan iş, teslim tarihi, insanın kabul ettiği yeni deadline veya garanti değildir. Önceki 6–7 saat tahmini fazla iyimserdi; kapsam ve kalite azaltılmadı. **Durum: uygulanıyor; çalışma kesilmez.**

## 2026-10-27 — Genel mimarinin ve App sunumunun kalanları

**Soru.** Kurucu genel mimaride kalanları ve altyapının desteklediği hâlde Desen App'in arayüzünde sunmadığı yetenekleri sordu.

**Güncel ayrım.** `cc1c7b6b` kaynağında App 0.5.3'ün kendi token kullanımı ve İngilizce kontrolleri teslimdir. [Mimari planında](architecture-api-plan.md) tam tipli değer kurucu, kimlik temelli üç yönlü merge ve geniş iki-model/iki-ortam pilotu açıktır. Genel veri-source/stream/pagination, çalışan dependency/library, asset/media/GPU, kalan navigation/etkileşim ve assistive köprüleri [engine kapsamına](engine-scope.md), büyük liste/tembel maddeleşme hedefi [performans planına](performance.md) bağlıdır. Renderer'ın bağımsız frame desteği engine→frame desteğiyle aynı sayılmaz.

**App farkı.** [App sürüm 2](../apps/desen-app/docs/version-2.md) tam kodsuz bileşik davranış kurucusunu hâlâ hedef olarak tutar; mevcut serbest ifade girişi bunun yerine geçmez. DTCG import/export genel API/CLI'da vardır; Tokens modalında dosya aktarım kontrolü yoktur. Genel collection group/entry sıralama yetenekleri ve kısmi typed builder App'te tam görsel iş akışı olarak sunulmaz. Güvenli ortak mode axis rename ise genel API'da da eksiktir; yalnız App düğmesi eksiği değildir. Editör canvas'ı olayları çalıştıran program preview'ı değildir ([App kapsamı](../apps/desen-app/docs/version-1.md), [token/AI kapsamı](../apps/desen-app/docs/ai-design.md)).

**Durum: uygulanıyor.** Kurucu ardından bütün eksiklerin vizyondan sapmadan sırasıyla giderilmesini yetkilendirdi. Uygulama sırası [mimari planında](architecture-api-plan.md#27-ekim-2026--yetkilendirilmiş-uygulama-sırası); başlangıç A1 ortak değer kurucudur. Sabit teslim tarihi verilmedi. Claude canlı kontrolü kurucu tarafından ertelenmiştir; insan kabulü ve uygulama eksiği ayrı kalır. Tarihli eski backlog satırları güncel teslimleri yeniden açmaz.

## 2026-10-26 — App arayüzünün kendi tokenlarını kullanması

**Soru.** Kurucu, yeni token sisteminin Desen App’in kendi arayüzünde kullanılıp kullanılmadığını ve App’in bunun çalışan örneği olmasını sordu.

**İlk yanıtın kesiti.** O sırada yayımdaki 0.5.1’in 57 `.dsn` dosyasında `var(...)` kullanımı yok; `variables/` koleksiyonu yok. Renk, mesafe, radius ve tipografi değerleri sabit kaynak değerleridir. Token düzenleme modalının uygulanmış olması App’in kendi tasarımının tokenlara taşındığını göstermez ([App kapsamı](../apps/desen-app/docs/ai-design.md#token-yapılandırması)).

**Durum: kapandı — uygulama ve yerel teslim.** Kurucunun “hadi şimdi bunu yap” ve App-owned UI İngilizce talimatı uygulandı. 0.5.3’te 9 koleksiyon/108 entry/766 native referans vardır; mevcut görsel değerler korunur. Gerçek token değişimi, Undo/Redo, hesap Save, yeni runtime piksel/ölçüsü ve ilk koleksiyon metadata koruması sınandı. Save/Publish/pull ile aynı 8000’e teslim edildi; son tam App kapısı ve canlı tarayıcı kontrolü geçti. [App notu](../apps/desen-app/docs/ai-design.md#appin-kendi-tokenları-ve-ingilizce-arayüz--26-ekim) makbuzları taşır; insan kabulü ayrı kalır.

## 2026-10-26 — Claude canlı kontrolünü bekletme

**Karar: şimdilik bekliyor.** Kurucu, gerçek Claude/Sonnet çağrısının yeniden sağlayıcı girişi istemesi üzerine “Claude kontrolünü şimdilik beklet” dedi. Bu sağlayıcıyla yeni model çağrısı veya giriş zorlanmaz; sonuç başarılı sayılmaz. ChatGPT'nin gerçek iki checkpoint/Save/ACK, Durdur, tek Undo/Redo ve yeniden açma kanıtı ayrı tamamlandı.

**Ayrı hata bildirimi.** Ardından bağlı ChatGPT hesabına rağmen sürekli Sign in görünmesini ve Claude Sign in düğmesinin giriş formunu açmamasını bildirdi. Hesap durumu ve boş hata menüsü 0.5.1’de düzeltildi; 0.5.3’te App-owned kontroller İngilizce oldu. Claude üretim sınamasının ertelenmesi bu tamamlanmış UI düzeltmelerini iptal etmez. [Güncel App durumu](../apps/desen-app/docs/ai-design.md).

## 2026-10-26 — Tekrarlanan yedekler ve uzak Git

**Soru.** Kurucu diskin yeniden dolduğunu, yaklaşık 20 GB görünen yedeklerin gerekip gerekmediğini ve her committe uzak Git güncellemesinin kodu koruyup korumayacağını sordu. Önceki 6–7 saat tahmini gerçekleşmedi; yeni sabit bitiş garantisi verilmedi.

**Karar ve uygulama.** Kurucu `codex/authoring-ai-new-architecture` dalını düzenli güncel tutmayı onayladı. 63 yerel commit uzak dala gönderildi, `6752750e` eşliği doğrulandı; bu işin sonraki doğrulanmış commitleri aynı dala gönderilir. Bu izin main'e merge veya dağıtım değildir. Git yalnız commitlenmiş ve gönderilmiş kaynağı korur; hesap projeleri, history, özel veriler ve Git dışı test kanıtı ayrı sahiplerinde kalır. On eski kanıt snapshot'ının tüm envanter/hash/bayt/mode/linkleri korunan tek snapshot ile karşılaştırılıp eş doğrulandı; eski cutoff manifestleri ayrı katalogda saklanarak kopyalar kaldırıldı. APFS ortak blokları nedeniyle 18,9 GB mantıksal kopya silinmesi 18,9 GB fiziksel kazanım değildir. Sonraki kanıtlar tam ağacı tekrar çoğaltmak yerine gerekli bazını belirten dar delta olarak korunur ([yedekleme usulü](../tools/storage/README.md#retaining-evidence-without-repeated-full-copies)).

**Durum: uygulandı.** Aynı SSD snapshot'ı disk kaybına karşı koruma değildir; kullanıcı verisi veya tekil kanıt silinmedi. [Gönderim](../artifacts/claude-agent-token-handoff/codex-takeover/git-sync-20261026/first-push.json) ve [yedek sadeleştirmesi](../artifacts/claude-agent-token-handoff/codex-takeover/cleanup-20261026/superseded-backups-receipt.json) ayrı makbuzlardır.

## 2026-10-24 — IDE host'unda paket klasörü ve kayıt

**Bağlam.** `desen mcp|api --package` IDE host'u uygulandı: klasörü işin kapsamıyla model çağrısından önce açar, modele `open` sunmaz ve değişiklik kümesini disk korumalı kaydeder ([sözleşme](authoring-api.md#paket-klasörü-ve-disk-korumalı-kayıt)). Soru 3 kapandı; kalan beş ürün sorusu açıktır ve her birinin önerisi bugünkü davranıştır.

1. **Kaydı kim başlatır?** Öneri: model iş bitince `desen_save`'i bir kez çağırır; IDE'nin araç onayı geliştiricinin son kapısıdır; otomatik kayıt yoktur.
2. **`--mode` zorunlu mu?** Öneri: zorunlu kalsın; işin kapsamı geliştiricinin kararıdır, uydurma varsayılan olmasın.
3. **Gizli girişler.** Kapandı: kayıt artık yalnız değişen dosyaları yazar ve başka hiçbir şeye dokunmaz ([08](language/08-document-editor.md) §8.10 madde 8-9). Gizli girişler her okuyucuda olduğu gibi yok sayılır ([02](language/02-package.md) §2.1); ne açılışı ne kaydı engeller, kayıt onları olduğu gibi bırakır.
4. **Pull ile gelen tüketici kopyası.** Öneri: pull güvenilir bir işaret yazana kadar reddedilmesin; sürüm metninden çıkarım yapılmaz. Bugün yalnız kaydedilmiş tasarımcı projesinin kaynağı reddedilir.
5. **IDE'den yeni paket.** Öneri: bu aşamanın dışında kalsın; `--package` var olan `package.dsn` ister. Yeni paket ayrı bir host eylemi olsun (ör. `--new owner/name`), dosya kayda kadar yazılmasın.
6. **Diskte değişen dosya.** Öneri: şimdilik `stale-disk` ile ret kalsın ve hiçbir dosyaya dokunulmasın; [08](language/08-document-editor.md) §11.3'ün birleştirmesi ileride genel editor özelliği olarak gelsin, spec'e bu sınır yazılsın.

**Durum: açık.**

## 2026-10-23 — Ortak ajan hattı, DTCG tokenları ve Claude devri

**İstek ve karar.** Kurucu ontoloji yerine `structure.spread` içine yığılmış üretimin düzeltilmesini; anlamlı ad/kimlik, yeniden kullanılabilir template, DTCG açık standardıyla uyumlu fakat harici bağımlılıksız token sistemi ve parametrelerde tanımlı set/aralık kullanımını istedi. Boş projede başlangıç, mevcut projeye devam ve seçili alanda çalışma artık etkin geliştirme kapsamıdır.

IDE ile App aynı genel agent/yazarlık hattını kullanacak; geliştirici App olmadan paket/IDE ile başlayabilecek. Agent'lar App arayüzünü kullanmayacak. App genel hattın düzenlenebilir görüntüleme, insan düzenleme, kayıt/yayın istemcisi olacak. Hazır token/bileşen/sayfa parçaları doğrulanmış canlı değişikliklerle gösterilecek; API bağlantıları binding sınırında kalacak. Önceki agent, token ve tasarımcıyla başlama anlatımları bu yeni karara göre S1'de güncellendi: [agent](agent.md), [token](tokens.md), [ilkeler](decisions.md) #16/#17, [akışlar](flows.md) ve [paket](language/02-package.md) §8. Tarihli kanıtlar korunur.

**App deneyimi.** Sol panel istemi yerine Add seçildiğinde toolbar input olur, Esc Select'e döner. Sağdaki Ayarla üst popover'ı açar; bağlantıdan sonra solunda iki sağlayıcıyı birleştiren model listesi görünür. Gereksiz ready/check-provider kontrolleri kaldırılır, geç hazır olma nedeni düzeltilir. Çalışırken input etkin, Durdur ve ayrı iç sohbet penceresi vardır. Şimdilik yalnız yazılı butonlar kullanılır. Brief'teki “Figma Variants paneli” Variables paneli (token/mode yapılandırması) olarak okunur.

**Öneriyle ilerlenen ürün soruları.** Kurucu aksini söyleyene kadar şu önerilerle ilerlenir:

1. Toolbar etiketleri: kurucunun yazdığı 'Ayarla' ve 'Durdur' kullanılır; yeniden onay beklenmez (Codex denetim #2).
2. Canlı üretim: tek Undo bütün üretimi geri alır; Durdur uygulanmış birimleri korur; çakışan insan düzenlemesi üretimi durdurur; autosave yalnız uygulanmış birimleri kaydeder.
3. Seçim kapsamı: kapsam dışında yalnız tabanda olmayan yeni tanımlar eklenebilir. Tür listesi tektir: template, type, variables collection ve token (mevcut bir collection'a tabanda olmayan yeni entry; mevcut entry, type, axis ve politika satırları değişmeden); Page yalnız `new` modunda. Tabanda olup kapsam dışında kalan tanımı değiştirmek reddedilir; oturumun kendi eklediği tanımlar sonraki adımlarda düzenlenebilir; instance seçimi template tanımını kapsamaz ([ortak agent hattı](decisions/shared-agent-pipeline.md) madde 5).
4. Adlar: thing adları İngilizce kebab-case; görünen metin istemin dilinde.
5. Sabit literal `structure.spread` bütün yazarlar için checker uyarısı olur, hata değil.
6. Boş proje: agent önce açık authored renk, boşluk, radius ve tipografi collection'larını kurar; strict kapsam collection başına isteğe bağlıdır, agent yeni projede strict kurar.

**Durum: uygulanıyor — 23 Ekim'de Claude oturumu devraldı.** Devir tam kapsam ve teknik notla yapıldı; doğru checkout/dal gerçek komut çıktısıyla doğrulandı. İki karar notu yazıldı: [ortak agent hattı](decisions/shared-agent-pipeline.md) ve [design token'ları](decisions/design-tokens.md). Uygulama artifacts altındaki devir planına göre küçük, test edilen aşamalarla ilerler. Mevcut kirli dal/kanıtlar korunur. App kapısının ikinci koşusu 23 Ekim'de check: ok ile bitti ([App testleri](../apps/desen-app/docs/tests.md)); App freeze'i kalktı. Yeni istek önceki seçim/proje bağlamı ertelemesini kaldırır. App kasasındaki [sürüm 1 notunun](../apps/desen-app/docs/version-1.md) 1. başarı ölçütü (“ajan, sadece app'in arayüzünü kullanarak”) bu kararla çelişir; güncellemesi bekleyen App kasası işidir. Bu kararın ürün aşamalarından henüz hiçbiri tamamlanmadı; bu kayıt tamamlanma iddiası değildir.

## 2026-10-23 — Bağlı AI hesaplarının beş saatlik ve haftalık kotası

**İstek.** Kurucu, aynı App modalında ChatGPT ve Claude’un beş saatlik/haftalık kullanım yüzdelerini ve yenilenme zamanlarını istedi; servis bağlantıları binding sınırında kalacak.

**Durum: Claude yerelde etkin; ChatGPT kota erişimi açık.** Onaylı App-private resmî CLI ile gerçek Rust collector → aynı ai-usage binding’i → ordinary DSN modalı beş saatlik/haftalık yüzde ve UTC resetleri gösterdi. Gerçek Save → Publish0.4.0 → pull tamamlandı; bağlantı-iptali düzeltmesiyle tam App kapısının ikinci koşusu 23 Ekim'de check: ok verdi ([App testleri](../apps/desen-app/docs/tests.md)); insan kabulü ayrıca izlenir. Mevcut ChatGPT SIWC girişinden destekli sayısal kota doğrulanamadı; başka uygulamanın hesabı veya sessiz ikinci Codex girişi kullanılmıyor. Güncel geliştirme, erişim sınırları ve kabulün tek sahibi [App AI kullanımıdır](../apps/desen-app/docs/ai-usage.md). Seçim/proje bağlamı ertelemesi aynı günkü yeni ortak agent isteğiyle kaldırıldı; üstteki karar geçerlidir.

## 2026-10-23 — Desen Agent proje ve seçim bağlamı

**Soru.** Kurucu agentın seçili kısmı düzenleme ve çalıştığı projenin tamamını anlama kapasitesini sordu; mevcut mimarinin bu iş bittikten sonra açıklanmasını, bu alanda yeni geliştirmeye şimdilik başlanmamasını istedi.

**Bugünkü sınır.** App gizli yol bileşenleri filtrelenmiş canonical paket kaynaklarını, açık sayfayı, seçili identity’yi ve revision’ı model bağlamına verir. Seçim bir hedef bilgisidir; yalnız o alana yazmayı zorunlu kılan bir yetki kilidi değildir. Kaynak erişimi eksiksiz görsel/işlevsel anlayış garantisi vermez. Güncel uygulama ve kabul [App AI notunda](../apps/desen-app/docs/ai-design.md) izlenir.

**Durum: uygulanıyor — 23 Ekim sonraki istek.** İlk erteleme aynı gün kurucunun ortak agent hattı, yeni/mevcut proje ve seçili alan geliştirmesi talebiyle kaldırıldı. Üstteki yeni karar geçerlidir; bu tarihli başlangıç sınırı tamamlanmış yetenek sayılmaz.

## 2026-10-22 — Scripts/tools yerleşimi agent tercihine kalmasın

**İstek.** Kurucu, repo iş akışları ile uzman geliştirme araçlarının ayrımının AGENTS ve ilgili belgelerde bağlayıcı olmasını; mevcut yanlış yerleşimlerin çağrılarıyla birlikte düzeltilmesini istedi.

**Karar ve uygulama.** [Yerleşim standardı](engineering.md#scripts-ve-tools-yerleşimi) önce sahibi, sonra repo iş akışı/uzman araç görevini seçtirir. Mevcut konu ailesi kullanılır; aile yoksa tek dosyalık araç doğrudan `tools/` altında kalabilir. Uzantı/satır sayısı ölçüt değildir; boş klasör veya yalnız düzen için wrapper üretilmez. Kök ve beş bağımsız tüketicinin girişleri aynı kuralı kendi sahipliğinde taşır. Bakım kapısı `scripts/check-maintenance.sh`, üç genel/uygulama aracı kendi konu/owner `tools/` alanı ve App katalog üreticisi kendi `tools/` alanına taşındı: toplam beş dosya. Mevcut SDK/pin ve tarihli kanıt değiştirilmedi.

**Durum: kapandı — 22 Ekim 2026, doğrulanmış kaynak düzeni.** Yeni bakım komutu checkout dışından 107 testle geçti. App/Docs Python kontrolleri, katalog üretimi, Docs kapısı/hazırlığı üst checkout bulunmayan kopyalarda mevcut SDK ile doğrulandı. [Son temiz kaynak ve bakım makbuzu](../artifacts/20261022-tools-scripts-placement/final-maintenance/result.json), [bağımsız inceleme](../artifacts/20261022-tools-scripts-placement/audit/review.json) ve [aday SDK export kontrolü](../artifacts/20261022-tools-scripts-placement/future-sdk-export/result.json) kapsamı bağlar; tam Rust kapıları yeniden koşulmuş sayılmaz. Birleşen sonuç build-log'a eklenir.

## 2026-10-22 — Kalan Nginx/TLS ve Claude doğrulamaları

**İstek ve izin.** Kurucu kalan iki gerçek doğrulamanın tamamlanmasını, gerektiğinde giriş/izin ihtiyacının söylenmesini istedi. Nginx'in gerekli Homebrew bağımlılıklarıyla kurulmasına ayrıca açıkça izin verdi; servis başlatılmadı. Claude'un resmî girişinde mevcut tarayıcı oturumu yeterli oldu.

**Durum: kapandı — 22 Ekim 2026, yerel doğrulama.** Nginx 23/23 native TLS/proxy kontrolü geçti. Claude altı kapsamda gerçek okuma ve kökte yazma/geri okuma yaptı; başlangıçtaki eksik içerik okumaları talimatta açıklaştırılıp yeniden sınandı. Başarısız denemeler korunur. [Ayrı doğrulama kaydı](records/nginx-and-agent-verification.md) model örneklerini, fixture sınırını ve kanıtları bağlar. Public deployment veya gelecekteki her model çağrısı garantisi verilmez.

## 2026-10-22 — İlk planın tamamı gerçekten uygulandı mı?

**İstek.** Kurucu ilk onaylanan planın bütün maddelerinin tekrar denetlenmesini, tamamlandı denip eksik kalan her şeyin düzeltilmesini ve gerçekten sınanmadan kapanış yapılmamasını istedi.

**Bulgular.** Bağımsız kaynak/storage sınırı korunmuş; eski App komutları, Git dışı web tasarım ayrıntıları, dört çelişkili template örneği, eksik Bases görünümleri, kişisel Obsidian ignore boşlukları, uygulama target'larını dışarıda bırakan rapor, registry nginx teslim yolları ve kanıt yedeği eksik kalmıştı. Genel metadata/link kapısının geçmesi bu davranışları doğrulamıyordu.

**Yedek kararı.** Kurucu harici diski olmadığını ve hedefi agentın seçmesini söyledi. Repo dışı yerel APFS snapshot seçildi; aynı fiziksel SSD'nin kaybına karşı koruma sayılmayacak. Time Machine/cloud kurulmayacak.

**Durum: kapandı — 22 Ekim 2026, doğrulanmış yerel kapsam.** Sekiz eksik alan düzeltildi; 107 bakım/13 deployment testi, temiz kaynak, native örnek/Bases ve bağımsız Git kontrolleri geçti. Tam yerel yedek 173982 dosya/33 linkle iki ayrı geri okumada doğrulandı. [On aşamalı matris](records/source-architecture-plan-audit.md) her maddeyi kendi kaynak/kanıtıyla bağlar; nginx/TLS çalıştırılması, OAuth nedeniyle Claude model yanıtı ve aynı SSD’nin fiziksel kaybına karşı koruma tamamlanmış sayılmaz.

## 2026-10-22 — Obsidian her agent mesajında neden kullanılmadı?

**İtiraz.** Kurucu en baştan her oturum/konuşma/değişiklikte Obsidian açıkken gerçek CLI/MCP ile belge keşfi, okuma ve güncelleme istemişti. Claude, AGENTS'te bunu gerektiren kural olmadığını söyledi. Önceki kapanış, araç erişiminin kurulmasıyla zorunlu çalışma davranışını aynı kazanım saymıştı; bu tamamlandı iddiası eksikti.

**Düzeltme.** [Zorunlu iş akışı](documentation.md#zorunlu-agent-iş-akışı) her yeni kullanıcı mesajını, değişiklikle birlikte bakım/geri okumayı ve gerçek erişim makbuzunu tanımlar. Kök ve bağımsız uygulama girişleri aynı şartı taşır; Claude girişleri yerel AGENTS'i import eder. Denemeler de kendi kasasını kullanır. Kapalı uygulama, açık fakat erişilemeyen uygulama ve doğrulanmış CLI erişimi ayrılır; sessiz yedek veya geçmiş başarı kullanım kanıtı sayılmaz.

**Durum: kapandı — 22 Ekim 2026, zorunlu girişler ve gerçek CLI erişimi.** Altı AGENTS/CLAUDE girişi tamamlandı ve main ile birleştirildi. Altı kasada gerçek kimlik, arama, okuma, not yazma/geri okuma ve tekrarsız gezinme doğrulandı; bakım kapısının 97 testi geçti. Claude'un yerel `/context` çıktısı kök/beş tüketicide girişleri yüklediğini, üst checkout bulunmayan kopyada yerel kuralların bağımsızlığını doğruladı. Model yanıtı denemesi süresi dolmuş OAuth oturumu nedeniyle tamamlanamadı; modelin her gelecekteki çağrıya uyduğu iddia edilmiyor. Açık eski sohbet ilgili AGENTS'i açıkça yeniden okumalıdır. [Aşama kaydı](build-log.md#2026-10-22) ve [yerel CLI makbuzu](../artifacts/20261022-obsidian-workflow/final-native-attempt-2/result.json) doğrulanmış sınırı korur.

## 2026-10-22 — Son mimari denetimdeki bütün bulgular düzeltilecek

**İstek.** Kurucu kaynak düzeninde vizyondan sapma, mantıksız yaklaşım ve kötü pratik kalıp kalmadığını son kez denetlememizi istedi; çıkan yedi bulgunun tamamının düzeltilmesine ve iş bitince uzak Git'in güncellenmesine açıkça izin verdi.

**Kapsam.** Core/Shell opak veri sınırı, SDK pin geçişinin hata halinde geri alınması ve salt okunur doğrulama, özel recovery dosyalarının Git dışında kalması, App komutlarının kendi workspace'ine göre düzeltilmesi, SDK kurulmadan temiz klonda belge kontrolü, iOS hedefleri dahil kurulum sözleşmesi ve sürüm göçünün Git içinde kalıcı provenans kaydı.

**Durum: kapandı — 22 Ekim 2026.** Yedi bulgu ve ek SDK kurulum kimliği çakışması düzeltildi. Altyapı, App, diğer tüketici ve bakım kapıları geçti; 8000 sunucusu normal runtime ile doğrulandı. Kaynak main ile birleştirildi ve uzak main eşliği doğrulandı. [Birleşmiş aşamanın sonucu](build-log.md#2026-10-22) kapıları, yerel kanıtları ve kaynak sınırını bağlar. Tarihçe göçü yeniden çalıştırılmadı; eski başarısız makbuzlar korunur.

## 2026-10-21 — Resmî dağıtım öncesi bütün ürünler 0 sürümünde kalacak

**İstek ve karar.** Kurucu, Desen ve referans uygulamaların henüz resmî dağıtılmadığını belirterek bütün etkin ürün sürümlerinin `0.` ile başlamasını istedi. İlgili ürün için açıkça istemedikçe hiçbir agent `1.0.0` veya daha büyük major veremez. Yeni geliştirme ürününün başlangıcı `0.1.0`; düzeltme patch, yetenek veya uyumsuz değişiklik minor artırır. Her çalışma/Save için otomatik bump yapılmaz; bağımsız ürünler tek sürüme zorlanmaz.

**Yetkili kaynak.** [Sürümleme standardı](versioning.md) ürün sürümünü dil/schema/protokol sürümünden, optimize derleme profilinden ve değişmez tarihsel kanıttan ayırır. Agent girişleri aynı temel kuralı kendi repo sınırlarında taşır.

**Ek talimat.** Kurucu sonraki mesajında geçmiş Desen ürün sürümü kayıtlarının da `0.x` düzenine alınmasını açıkça seçti. Bu ayrı operatör göçü, özgün belge/veri yedeği ve eski → yeni kimlik/hash kataloğuyla yapılır; normal agent çalışmasında tarihçe yeniden yazılmaz. Ham test logları ve özgün checksum'lar korunur, yeni kimlikler eski testin yeni baytları doğruladığı anlamına gelmez.

**Durum: kapandı — yerel kaynak, tarihçe ve genel CLI kurulumu doğrulandı.** 22 Ekim 2026, 00:00 İstanbul: [11 deponun etkinleştirilmesi](../artifacts/20261021-development-versioning/historical-activation.json) özgün yedekler korunarak doğrulandı. Ardından App, Run, Docs ve Release card gerçek Save/Publish ve normal CLI pull/check/register ile `0.1.1` oldu; [dört akış makbuzu](../artifacts/20261021-development-versioning/project-version-migration.json) kayıtlı/pulled kaynak eşliğini, bindings'in byte eşliğini ve dört eski başla Save isteğinin `409` ile reddini kaydeder. Eski tarihsel katalog dönüşümleri bu yeni testlerle aynı işlem sayılmaz.

**Son yerel doğrulama — 22 Ekim, 00:31 İstanbul.** [Altyapının tam kapısı](../artifacts/20261021-development-versioning/framework-gate-result.json) çıkış `0`, `check: ok`; App'in [33 backend ve 4 yayın UI odaklı testi](../artifacts/20261021-development-versioning/app-focused-checks.json) geçti. [Canlı kapanış](../artifacts/20261021-development-versioning/final-live-closure.json) 13 HTTP yanıtı ve 16 normal runtime dosyasını, dört arayüzün `0.1.1` sürümünü ve dört Docs metninin kaynak eşliğini doğruladı. [Tarihçe denetiminde](../artifacts/20261021-development-versioning/final-historical-audit.json) 11 depoda 1963 revision ve 1946 özgün revision'ın korunması doğrulandı. İzin hatasıyla biten [ilk kapı denemesi](../artifacts/20261021-development-versioning/framework-gate-attempt-1/result.json) ayrı başarısız kayıt olarak kaldı; yeni başarıya dönüştürülmedi. Genel kurulum sonraki ayrı onaylı adımda doğrulandı.

**Genel kurulum — 22 Ekim, 01:33 İstanbul.** Kurucunun açık onayıyla hazır yerel `0.1.0-dev.17` paketi çevrimdışı global npm kurulumu ile güncellendi. [Kurulum makbuzu](../artifacts/20261021-development-versioning/global-install-result.json) PATH'teki `desen` komutunun ürün sürümü `0.1.0` bildirdiğini, arşivin 34 dosyasının kurulumla byte eşliğini ve App kökünde gerçek bindings denetiminin geçtiğini kaydeder. Özgün kurulum kurtarma kopyası korunur. Ayrı `desen-engine 1.0.0` değeri dil/runtime uyumluluğudur; ürünün resmî çıkış numarası değildir.

**Dağıtım sınırı.** Yerel native/web ürün derlemesi ve bu makinenin Apple Silicon `0.1.0-dev.17` [teslim hazırlığı](../artifacts/20261021-development-versioning/local-distribution.json) geçti. Linux teslimi, public dağıtım veya npm yüklemesi bu kapanışla yapılmış sayılmaz. Sonradan değişen belge kaynakları, önceki `949652…` SDK derlemesine geriye dönük dahil gösterilmez.

## 2026-10-21 — Büyüyen repoda kaynak, storage ve bilgi sahipliği

**Sorular.** Kurucu App tasarımı eski `app/`, backend'i eski `services/app/` iken aynı ürünün dağılmasını; site/denemelerin konumunu, belgelerdeki tekrar ve çelişkileri, agentların yön kaybetmesini ve `target/` büyüklüğünü sorguladı. Next.js karşılaştırmasında geliştirici reposuna hangi Desen dosyalarının geldiğini netleştirdi.

**Karar.** Desen App, Run ve Docs `apps/` altında gerçek tüketici repo düzenini kullanacak: yayımlanmış `desen.package/`, kardeş `bindings.json` ve uygulamaya ait kod/test/belgeler. Düzenlenebilir projeler ve tasarımcı geçmişleri App backend'inin kendi `apps/desen-app/storage/` alanında, diğer hesap projeleriyle aynı mekanizmayla saklanacak. Registry kendi `services/registry/storage/`, CLI teslimleri kendi `tools/distribution/storage/` alanını kullanacak; sırlar sahibinin `.private/` dizininde kalacak. Tasarım kaynağı → gerçek Save → Publish → normal pull ilişkisi korunacak. `deploy/` yayımlanmış repo kopyası değildir. Kalıcı veri derleme cache'inden ayrılacak; depolama kimlikleri fiziksel kökten bağımsız tutulacak. Soğuk depolama sağlayıcısı bugün eklenmeyecek.

**Bilgi düzeni.** Kök `docs/` Desen'in, her uygulamanın kendi `docs/` alanı o ürünün Obsidian kasası olacak. Basit özet, teknik devam, tek yetkili kaynak, güncel kapsam/plan/tarihçe ayrımı ve agent erişimi birlikte kurulacak. Kurucu bütün planın uygulanmasına ve Obsidian yapılandırmasında bilgisayar kullanımına izin verdi. Public dağıtım, npm yükleme ve Git push bu yerel düzenleme izninden çıkarılmaz.

**Durum: kapandı — yerel uygulama ve doğrulama, 21 Ekim 2026.** Kabul edilmiş sahiplik ve [gerçek kapanış sonuçları](decisions/source-and-knowledge-architecture.md#21-ekim-2026-yerel-doğrulama) yetkili kararda, bakım kuralı [belge standardındadır](documentation.md). Bu kapanış yeni public dağıtım, merge/push veya insan kabulü anlamına gelmez.

**Doğrudan bağımsızlık şartı.** Özel export işlemiyle bağımsızlaşan kopya yeterli değildir. Uygulamalar kendi workspace/test/build alanı ve gereken yerde sabitlenmiş SDK kurulumu ile üst Desen checkout'undan bağımsız çalışır. Kök kapı App testlerini yüklemez; portföy çalıştırma açık kök/profil verilen dış araçtadır. Kendi kaynak köklerinden kapılar ve normal ürün runtime'ı doğrulandı; [bağımsızlık sınırı](decisions/source-and-knowledge-architecture.md#gerçek-bağımsız-çalışma-sınırı) bu sözleşmeyi korur.

**Sahiplik düzeltmesi.** İlk uygulamada bütün veri repo kökünde ortak `storage/` içine kondu; bu, kurucunun her uygulamanın kendi backend/verisini sahiplenmesi kararını karşılamadı. Doğru kökler ve üç ayrı ortam değişkeni [sahiplik kararına](decisions/source-and-knowledge-architecture.md#kalıcı-veri-sınırı) işlendi. Fiziksel veri ve iki sır dosyası kendi beş sahip konumuna taşındı; kaynak/yedek/hedef byte eşliği, izinler ve yeni kökten dört projenin işlemleri [ayrı makbuzlarla](../apps/desen-app/docs/deployment.md#sahiplik-düzeltmesinin-tamamlanması) doğrulandı. Eski root storage boşaltılıp kaldırıldı; kurtarma yedeği korundu. Test başarısı mimari kararı değiştirmez.

**Yerel sonuç.** Dört Obsidian kasası, resmî CLI erişimi, Bases/grafik görünümü ve bilgi denetimi kuruldu. Dört kayıtlı projenin history'si ve sahip verileri korundu; gerçek Save/Publish ile App `0.1.0`/`r0000000000001395` ve sonraki normal runtime/pull doğrulamaları [operasyon kaydındadır](../apps/desen-app/docs/deployment.md#21-ekim-yerel-geçiş-kaydı). Ayrı core/App kapıları `check: ok`, diğer uygulama ve bakım kapıları, gerçek macOS penceresi ve normal App/Docs/Run tarayıcı kontrolleri geçti. Önceki AppKit modalında kesilen kapı başarısız kendi kaydı olarak kaldı; son başarı onun sonucu değiştirilerek yazılmadı. Tasks'ın 16 Rust/16 API sonucu bütün Tasks UI kabulü sayılmadı; insan kutuları işaretlenmedi.

## 2026-10-21 — Oturumun sonunda main, uzak Git ve VPS aynı sürüme gelecek mi?

**İstek.** Kurucu, bu oturum tamamlanınca değişikliklerin main ile birleştirilip uzak Git'e gönderilmesinin ve VPS'te çalışan kodun da güncellenmesinin hedef olduğunu netleştirdi.

**Uygulama sınırı.** Önce bu oturumun değişiklikleri eski veya başka kirli çalışmalardan ayrılacak ve gerekli kontroller tamamlanacak. Ardından main birleştirmesi, uzak Git gönderimi ve ilgili web/servislerin VPS dağıtımı ayrı sonuçlarla doğrulanacak. Yerel kaynak aktarımı veya push, canlı dağıtımın tamamlandığı anlamına gelmez. Yeni yetki, credential, kurulum, ödeme ve sözleşme sınırları korunur.

**Durum: kapandı — 21 Ekim 2026, 16:55 İstanbul.** Son genel kapı `check: ok`, ayrı App web/authoring ve gerçek macOS smoke geçti; seçim/menü ve gerçek IME aday seçimi iPhone 12 Pro'da kurucu tarafından kabul edildi. Ürün kaynağı `1dd67a17` main ve origin/main'e taşındı. Aynı kaynağın Linux derlemesi/174 testi ve gerçek VPS geçişi tamamlandı; beş süreç, 36 runtime dosyası ve dış HTTPS yanıtları doğrulandı. Son belge commit'i ürün kodunu değiştirmez. Eski ilgisiz işler ve kullanıcı verileri korundu. CJK/renkli emoji font açığı, ticari GPU önkoşulu ve ham outputs kanıt sınırı sürer.

## 2026-10-21 — Basit seçim sorunu neden 8–9 saat sürdü?

**Soru.** Kurucu aynı seçme/menü sorununun uzamasını ve başka iş yapılıp yapılmadığını sordu; açıklamadan sonra mola istedi.

**Açıklama.** Son çalışma aynı iOS metin seçimi üzerindeydi. UIKit’e değişim bildirirken yeni seçimin erken görünmesi geri bildirimle seçimi çökertiyordu; genel düzeltme yazıldı. Kabulü uzatan kendi araç hatalarımız da var: taban/aday derlemelerinde eski Cargo parçaları karıştı; klavye açılınca viewport402’den222’ye inerken eski noktalarla dokunan smoke, menüye ulaşmadan takıldı. Ek denetim ve yardımcı betik döngüsü de gereğinden fazla büyüdü. Sürenin tamamı platformun zorunlu maliyeti sayılmaz.

**Durum: kapandı.** Kurucu daha sonra devam istedi. Simülatörün on adımı ve son genel kapı geçti; iPhone 12 Pro'da seçim, Kopyala/Yapıştır ve yazmaya başlayınca eski menünün kapanması kurucu tarafından doğrulandı. Git/VPS teslimi ayrı üst kayıtta izleniyor.

## 2026-10-20 — iPhone'da Tümünü seç sonrası Kopyala'ya ulaşamama

**Gözlem.** Gerçek yapıştırma kontrolünde kurucu, Tümünü seç komutundan sonra menünün kapandığını; seçili metne tekrar dokununca seçimin kaybolup menünün açılmadığını bildirdi. Üç dokunuşla bütün metni seçip uzun basınca menü açılıyor, fakat seçim yalnız basılan kelimeye daralıyor. Bu yüzden Kopyala/Yapıştır kontrolü tamamlanamadı; provider sonucuna ilişkin kabul yok.

**Tanı ve karar.** Tümünü seç sonrasında Core güncel seçim ve komutlarla yeni callout istemiyor. Kurucu ayrıca seçili metnin içine tek dokunma veya uzun basmada mevcut seçimin korunup menünün açılmasını; dışına dokunmada imlecin taşınmasını seçti. Ortak metin normu, genel Core davranışı ve regresyonlar birlikte güncelleniyor. C2 tabanlı ayrı çalışma alanı kullanılıyor; yeni regresyon önce tabanda başarısız olmalı. Bu konu ertelenmiş canvas seçim zamanı araştırması değildir.

**Durum: kapandı.** Ortak Rust düzeltmesi 27 odaklı seçim/menü testini ve son genel kapıyı geçti. Yeni regresyonların tabandaki davranış hataları ayrıca doğrulandı. Normal imzalı paket iPhone 12 Pro'ya kuruldu; kurucu seçim içi dokunma/uzun basma, Tümünü seç sonrası Kopyala ve Kopyala→sil→Yapıştır akışını kabul etti. Ek eski-menü sorunu da giderildi; yazınca menünün kapandığını doğruladı.

## 2026-10-20 — iOS shell Rust iken Python ve JSON dosyaları neden var?

**Soru.** Kurucu, Claude sohbetinde sürekli Python ve JSON görüp iOS shell işinde Rust ile neden ilerlenmediğini sordu.

**Açıklama.** iOS shell, ortak native/Apple katmanı, güncelleme ve paketleyici Rust. Geçici Python dosyaları Rust binary’lerini çalıştıran test/yayın denetimini, hash ve uzak işlem kayıtlarını yönetiyor; cihazdaki uygulamanın Python çalışma zamanı yok. Geliştirme başlatıcısı yerel bindings ayarlarını mevcut Python aracıyla hazırlayabiliyor. JSON bir veri biçimi; bazı dosyalar gerçek bindings/güncelleme kaydı, bazıları yalnız denetim makbuzu. Rust bunları okuyor/yazıyor.

**Sınır.** Bu doğrulama işleri gerekli; Python tercihi zorunlu değil. Geçici denetim betikleri bu görevde gereğinden fazla büyüdü. Ürün mantığı Rust’ta kalır; bu soru bütün yardımcı araçları yeniden yazma veya mevcut kanıtları silme yetkisi sayılmaz.

## 2026-10-19 — Canvas seçim zamanını ileride değerlendirme

**Gözlem ve düzeltme.** Kurucu native iPhone'da hesabına başarıyla girdi. Önce canvas seçiminin web'den farklı olarak temas başında oluştuğunu bildirdi; tekrar kontrol edince web'de de temas başında seçildiğini doğruladı.

**Karar.** Mevcut davranış korundu; ilk gözleme bağlı seçim değişiklikleri ve yeni regresyonlar geri alındı. App tasarımı gerçek kayıt akışıyla eski haline döndü; kayıt geçmişi korundu. Kurucu seçim zamanına ileride yeniden bakılmasını, şimdilik bu konunun bırakılmasını istedi.

**Durum: açık — ertelendi.** Bu kayıt yeni bir dil, engine, shell veya App davranış şartı getirmez.

## 2026-10-19 — Web ve native iOS giriş ekranında yakınlaştırma farkı

**Gözlem.** Kurucu iPhone’daki native App giriş ekranını iki parmakla yakınlaştıramadı; web shell’in masaüstü ve mobil kullanımında yakınlaştırma gördüğünü bildirdi. Web’dekinin tarayıcının sayfa yakınlaştırması mı, Desen’in kendi tasarım davranışı mı olduğundan emin değil.

**İstek.** Önce bu ayrım kanıtlanacak. Yalnız tarayıcı sayfa yakınlaştırmasıysa yeni özellik istenmiyor. Desen’in kendi davranışında ortamlar arası fark varsa kök nedeni ortak mimaride giderilecek; App/giriş ekranına özel yama veya yeni yakınlaştırma kısıtlaması eklenmeyecek.

**Durum: uygulanıyor.** Normatif zoom hedefi, authored tasarımlar, web shell’in tüketilmeyen girdiye verdiği sayfa yakınlaştırma karşılığı ve iOS çoklu dokunma yolu karşılaştırılıyor. Kaynak incelemesi, gerçek web ve simülatör gözleminden ayrı kaydedilecek; henüz iOS arızası veya yeni özellik gereği kararı verilmedi.

## 2026-10-18 — Native iOS shell ve Publish ortamları

**İstek.** Kurucu iOS shell'in Claude Code ortamında geliştirilmesini, Codex'in süreci yönetip on dakikalık aralıklarla denetlemesini istedi. Ortak web/macOS mimarisi ve Desen yayınına bağlantı korunacak; bağlı iPhone'a geliştirme kurulumu veya TestFlight ile gerçek uygulama aktarımı kanıtlanacak.

**Publish.** Desen App'te web, macOS ve iOS hedefleri seçilecek; kendi projesinde hepsi açık olacak. macOS için bağımsız çalıştırıcı dahil uygulama ve kurulu Desen çalıştırıcısına tasarım paketi seçenekleri bulunacak. iOS native çıktı kullanacak. Responsive tasarım eklenmeyecek. App'in kendi içinde düzenlenebilmesi, gerçek Save akışı ve ilgili testler korunacak.

**Başlangıç incelemesi.** Registry'nin binding/engine uyumlu release seçimi var; shell açılışında yayın sorgulama henüz bağlanmamış. Bu eksik ortak katmanda tamamlanacak. Hazır Xcode/simülatör, bağlı iPhone ve geliştirme imzası görüldü; TestFlight dağıtımı doğrulanmadı. Kurucu eksik `aarch64-apple-ios-sim` Rust hedefinin kurulumunu ayrıca onayladı.

**Apple katmanı adı.** Kurucu geliştirmede görünen `desen-shell-apple` adının macOS shell'inin yerine geçip geçmediğini sordu. Kaynakta `desen-shell-macos` adı korunuyor; yeni Apple katmanına ortak Objective-C, Foundation, ağ ve çizim köprüleri taşınıyor. Bu bir ortak yardımcı katmandır; macOS'un AppKit ve iOS'un UIKit shell'leri ayrı kalır. Ortak katman, platformların farklı uygulama yaşam döngülerini tek davranışa indirgeme gerekçesi değildir. Açıklamadan sonra kurucu bu ayrımla devam edilmesini, shell uyumunun ve App'in kendi içinde tasarlanabilmesinin testlerle korunmasını açıkça istedi.

**Durum: uygulanıyor — son teslim.** [Kapsam ve kabul](decisions/native-shell-publication.md) içindeki geliştirme, gerçek Save/Publish, paketleme ve cihaz kanıtları toplandı; son kapı geçti. Main/uzak Git ve son VPS güncellemesi üst kayıtta izleniyor. Eksik ham yayın yanıtı, ortak CJK/emoji fontları ve ticari GPU önkoşulu açık sınırlar olarak korunur.

**Kurucuya iki ürün sorusu (19 Ekim).**
- Hedef seçmemiş bir proje yalnız Web için yayınlanır; hedeflerden önceki tek çıktı buydu. Öneri: bu varsayılan kalsın, native hedefler tasarımcının seçimiyle açılsın. **Durum: açık.**
- App'te Layers'ta kardeş sırasını değiştiren bir kontrol yok; yeni Publish düzeni bu yüzden mevcut kontrollerle iki geçişte (sil ve yeniden ekle) kaydedildi. Öneri: Layers'a genel "yukarı/aşağı taşı" kontrolü (motorun `move` komutuyla) eklensin. **Durum: açık.**

## 2026-10-18 — Tasarlanan uygulamayı başka bilgisayarda kolayca çalıştırma

**Soru.** Kurucu, Desen'de tasarlanan uygulama başka kullanıcıya dosya olarak verildiğinde nasıl kolayca çalışacağını ve bu dağıtımın mimaride düşünülüp düşünülmediğini sordu.

**Mevcut temel.** Paket kaynak olarak dağıtılır; engine yüklerken derler. macOS shell'i verilen `.dsnpkg` arşivini veya uygulama bundle'ındaki `app.dsnpkg` kaynağını açabilir. Bağımsız CLI'ın `run` komutu tarayıcıda çalıştırır. Bunlar son kullanıcı için tamamlanmış çift tıkla açma ve uygulama dışa aktarma akışı değildir.

**Öneri.** Son kullanıcıya dağıtımda önceden derlenmiş platform çalıştırıcısı ve tasarımı birleştiren bağımsız uygulama çıktısı sunmak; macOS'ta kullanıcı bu `.app` çıktısını açar. Ham paket dosyasını çift tıkla açacak ortak Desen çalıştırıcısı ayrı bir seçenek olabilir. Bunlar kurucunun onayladığı ürün kararları değildir.

**iOS sorusu.** Kurucu aynı modelin iOS'ta farklı bir yaklaşım gerektirip gerektirmediğini sordu. Mevcut iPhone desteği web shell üzerinden; ayrı native iOS shell'i henüz yok. Native yol ortak Core ve renderer'ın iOS için derlenmesi, iOS giriş/çizim/yaşam döngüsü köprüsü ve tasarımın imzalı uygulamaya gömülmesidir. Kullanıcı Rust kurmaz. App Store dağıtımı ve sonradan işlev değiştiren paket indirme ayrı konulardır: [Apple §2.5.2 ve §4.7](https://developer.apple.com/app-store/review/guidelines/) uyarınca kaynak veya iç program olarak çalışması tek başına serbest güncelleme hakkı vermez. Bu yol henüz uygulanmış veya Apple tarafından kabul edilmiş değildir.

**Kurucunun itirazı ve düzeltme.** Her tasarım güncellemesini mağazaya yönlendirme önerisi, Desen'in [§7.4 yayın modelini](language/09-engine-publish-security.md) gereksiz daralttı. Kurucu oyunların uygulama içi güncellemelerini örnek göstererek arayüzün neden yayımlanamayacağını sordu. [Güncel Apple sözleşmesi §3.3.1(B)](https://developer.apple.com/support/terms/apple-developer-program-license-agreement/) yorumlanan kodun indirilmesini koşullu olarak kabul eder; uygulamanın temel amacını değiştirmeme, OS güvenliğini aşmama ve başka uygulamalara mağaza oluşturmama şartları vardır. §3.3.1(C) ve App Review kuralları da ayrıca geçerlidir. Hedef, motor/shell güncellemesini native dağıtımla, uyumlu Desen paketi güncellemesini mevcut yayın modeliyle yürütmektir. Desen davranış da taşıdığı için bütün paket değişikliklerinin yalnız veri olduğu veya otomatik kabul edileceği söylenemez. Native iOS uygulaması ve somut güncelleme akışının kabulü henüz doğrulanmadı.

**Kurucunun önerdiği entegrasyon.** Yeni binding veya binding yapılandırması gerekiyorsa geliştirici repoyu günceller ve yeni iOS build'ini App Store'dan dağıtır. Eski kurulum uyumsuz tasarıma geçmez; kendi son uyumlu sürümünde çalışır. Mevcut registry kaydı `owner/name`, engine version'ı ve gerçek binding byte'larının hash'ine bağlıdır; yeni build kaydı eskisini değiştirmez. `Registry::released` uyumsuz yeni yayınları atlayıp en yeni uyumlu yayını seçer; mevcut `registered_builds_keep_the_latest_compatible_release_across_restart` regresyonu bu ayrımı kapsar. Native dağıtım kuralı §10.3'e açıkça yazıldı. Binding uyumu platform kabul garantisi sayılmadı.

**Durum: kısmen karara bağlandı.** Build başına uyumlu yayın seçimi korunacak; native iOS uygulaması, dağıtım ve dışa aktarma akışı henüz uygulanmadı. Ortak dosya açıcı ve dışa aktarma ürün ayrıntıları açık.

## 2026-10-18 — Desen'in metin tutamaçlarını bütün shell'lerde geliştirme

**Karar.** Native metin seçimine dönülmeyecek. Thing'in metin düzenleme yeteneklerinin Desen'e ait seçim ve caret tutamaçları mobilde kolay tutulup sürüklenebilmeli; iki uçla seçim genişletilip daraltılmalı. Davranış mevcut bütün shell'lerde ortak Core'dan gelmeli.

**Uygulama.** Görünen daire ile parmağın tutma alanı ayrılıyor; piksel yoğunluğu hedefi küçültmüyor. Yakın uçlardan parmağa en yakın olanı seçiliyor; ilk tutuşta caret sıçramıyor. Gerçek owner/ancestor kırpması, üst sahne layer'ının önceliği, sabit seçim ucu ve iptal kuralları korunuyor.

**Cihaz geri bildirimi.** `cc2d7b2f` önizlemesinde tutma, seçim ve klavye çalıştı. Sonraki görüntüde metni saran üst Thing'in border'ı seçim noktalarının üzerinden geçiyordu. Kurucu seçim yokken mavi nokta istemedi; çift dokunmanın kelimeyi, üç dokunmanın bütün metni seçmesini istedi. Bu ek kapsam için eski tam kontrol kaynak değişmeden iptal edildi; geçmiş sayılmıyor.

**Ek UI kararı.** Kurucu seçim yokken mavi nokta olmayacağını ve doğrudan dikey imleçten sürükleneceğini onayladı. Bu tutuş hareket SLOP_TEXT_CARET'i aşınca sürükleme olur; kısa dokunuş olağan focus ve klavye etkinleştirmesini korur. İki seçim dairesi, normal tasarımın üstündeki ortak etkileşim katmanında kalır; metin kutusunun içine taşınmaz. Yardımcılar ayrı katmandadır; metin, seçim rengi ve normal yanıp sönen caret normal sırasında boyanır. Gerçek clip ve üst sahne layer önceliği korunur. Çift dokunuş kelimeyi, üç dokunuş bütün input metnini seçer; mouse/pen'in üç tıkla paragraf seçimi değişmez. Native seçim kapsam dışı kalıyor.

**Sonraki cihaz sonucu.** `e849d547` kaynağında noktaların tam görünmesi, sürüklenmesi ve seçim yokken dikey imleçten sürükleme doğrulandı. Çift dokunuş kararsızdı; üç dokunuş bütün metni seçmedi. Yeni teknik düzeltme ardışık touch konumlarını 22 viewport px içinde sayar; dikey caret adayında 10 viewport px hareket payı bırakır. Bunlar metin seçimi isteğinin uygulanmasıdır; sayılar kurucunun ayrıca söylediği değerler değildir. Yeni regresyonlar kaymış temasları ve yoğunluk 1/2/3'ü kapsar; fiziksel kabul açık kalır.

**227b0e2a cihaz sonucu.** Kurucu bütün önceki davranışların düzgün ve akıcı çalıştığını bildirdi. Tek ek isteği, seçim aralıkken veya tutamacı sürüklenirken kenarda görünen siyah caret'in gizlenmesi. Ortak Core çizimi yalnız tek konumlu seçimde caret boyayacak; oturum ve uç geometrisi korunacak. Bu son görsel düzeltme `4746b0d1` önizlemesinde kurucu tarafından kabul edildi.

**Üst/alt uç kararı.** Kurucu yeni örneğinde başlangıç dairesinin üstte, bitiş dairesinin altta olmasını; aynı renkteki uç çubuklarının normal caret ile aynı ölçüde çizilmesini istedi. Tutamaç sürüklenirken uçlar eşitlenirse yalnız mavi caret kalacak. Bu geçici görünüm gerçek tutamaç claim'ine bağlıdır; bırakma/iptal normal caret'i geri getirir. Tek caret'i doğrudan sürükleme ve native seçimden vazgeçme kararı korunur.

**Durum: uygulanıyor.** Önceki native deneyin reddi geçerli. Bu ek UI kararını içeren yeni kaynağın motor, shell, tam kapı ve fiziksel telefon kabulü henüz tamamlanmadı. Önceki `cc2d7b2f` cihaz yanıtı yeni kaynak için kabul sayılmayacak.

## 2026-10-18 — Native seçimden vazgeçme ve özel Desen seçimine dönme

**Karar.** Kurucu native metin seçimi ve imleç yardımcıları çalışmasını iptal etti. Native deneyinden önceki son commit'teki özel Desen dokunmatik seçim/imleç yapısı, `79f65361a1b6b9b1e52525e936d1aff5881dbc0a`, geri getirildi; şimdilik geliştirilmeyecek. Sonradan commitsiz denenen geniş tutma alanı bu tabana eklenmedi.

**Cihaz sonucu.** V4 native önizlemesi fiziksel telefonda tamamen reddedildi. Önceki dar testler ve masaüstü kontrolleri bu insan kabulünün yerine geçmez. Native adaylar teslim edilmiş veya kabul edilmiş sayılmıyor; deneyin kaynakları ve kanıtları korunur.

**Sınır.** Bu geri dönüş OS klavyesini, IME'yi, mevcut metin giriş istemcisini veya önceden var olan edit menüsü/pano köprüsünü kaldırmaz. Native seçim devri, `platform`/`custom` politikası ve ona bağlı yeni authored sözleşme geri alınır. Geçerli sözleşme, seçilen tabanın [uzun basma ve seçim kuralları](language/06-behavior.md) (§5.8–5.9), [I3 metin düzenlemesi](language/schema/03-interaction-input.md) ve [shell metin giriş protokolüdür](language/09-engine-publish-security.md) (§5.10–6.2).

**Durum: kapandı.** Kaynak ve belgeler bu tabana döndürüldü. Tam depo kontrolü `check: ok` ve gerçek macOS pencere kontrolü geçti. Native seçimden bağımsız IME çizim önbelleği ve güvenli composition düzeltmeleri korundu. Özel yapının geri gelmesi, telefondaki önceki kullanım kusurlarının çözüldüğü veya yeni bir fiziksel kabul alındığı anlamına gelmez. Bu yapının geliştirilmesi sonraya bırakıldı.

## 2026-10-17 — Thing metni ile platformun düzenleme yardımcıları

**Tarihsel karar; 18 Ekim'de iptal edildi.** Metin düzenleme ve seçim Desen'in genel yetenekleri olarak kalacaktı. Shell'ler platformun kopyala/yapıştır menüsüne ve metin düzenleme/seçim yardımcılarına varsayılan köprü sunacaktı; tasarımcı native yardımcıları kullanmamayı seçebilecekti. Ayrı bir Input bileşeni bulunmaması ve `input.*` grubunun Thing yeteneği olması bu deneyden bağımsızdır.

**Deneyin bulguları.** Önceki adayda macOS aralık/karakter geometrisi ve native menü için dar kontroller geçti; ortak kaynak ve gerçek platform kabulü tamamlanmadı. Web adayında ilk dokunuşta klavyenin açılmaması, çift caret, tutulup sürüklenemeyen seçim uçları ve dışarı dokununca kapanmayan menü fiziksel cihazda açık kaldı; aday teslim sayılmadı. Kurucu deney sırasında etkin `platform` metninin native yardımcı hareketlerini tarayıcının yönetmesini onaylamıştı: asenkron `context`/`long-press.prevent` native UI'ı sonradan iptal edemiyordu. Bu istisna ve native varsayılan artık geçerli sözleşme değildir; güncel karar üstteki 18 Ekim kaydıdır.

**18 Ekim ek kanıt.** Kurucunun iPhone görüntüsünde seçim uçları metin satırında kesiliyordu. Otomatik metin viewport'u ile sahne clipping'i ayrıldı; ilk düzenleme öğesinin sonradan değiştirilmesi engellendi. Sonraki masaüstü kontrolünde native metnin pointer hedefi olmaması da görüldü. Bu adayların dar kontrolleri telefon kabulü sayılmadı; seçim uçları, ilk dokunuş ve güvenli metin yardımcıları bu adaylarda açık kaldı.

**Ara cihaz sonucu: teslim reddedildi.** `3d4e5a53` önizlemesinde tutamaçlar tam görünüyordu; fakat hareketleri tutarsızdı, ikinci seçim rengi görünüyordu ve klavye hâlâ ikinci dokunuşta açılıyordu. Aday canlıya alınmadı, kendi geçici önizlemesi kapatıldı. Kendi tam kontrolü kaynak değişmeden durdurulup log'u korundu; geçmiş sayılmıyor. Sonraki düzeltmeler ve V4 de kabul almadı; çalışma 18 Ekim'de iptal edildi.

## 2026-10-17 — Telefonda metin seçimi ve imleci sürükleme

**İstek.** Kurucu mobil tarayıcılarda metni seçemediğini ve imleci harfler arasında sürükleyemediğini bildirdi.

**İlk yaklaşım ve karar.** Genel uzun basma ve özel dokunmatik seçim tutamaçları aday olarak denendi. Telefonda kelime seçilse de uçlar rahat tutulup sürüklenemedi. Sonra native platform köprüsü denendi; kurucu 18 Ekim'de bu çalışmadan vazgeçip özel Desen yapısının geri getirilmesini istedi. Her iki deneyin kaynak ve kanıtları korunur.

**Durum: sonraya bırakıldı.** Özel Desen yapısı seçilen tabandan geri getirildi; metin seçimi ve imleç kullanımının geliştirilmesi şimdilik sürdürülmeyecek. Güncel kapsam üstteki 18 Ekim kaydıdır.

## 2026-10-17 — Telefonda klavye için tahmin gerekiyor mu?

**Soru.** Kurucu, önerilen önbildirimin neden klavyeyi yanlışlıkla açabileceğini ve bunu yapmayan bir yol olup olmadığını sordu. Riskli öneriyi onaylamadı; Claude'nin kotası dolunca işi Codex'e devretti.

**Doğrulanan.** Touch odağı gerçek tap'te core'da belirlenir; web shell metin oturumunu Worker cevabından sonra alır. Mevcut testler bu oturumu ve metin iletimini doğrular, iOS yazılım klavyesini doğrulamaz. Kurucu iPhone'da iOS 27 Safari ile canlı giriş sayfasında ilk dokunuşun klavyeyi açtığını, ardından klavyenin hemen kapandığını ve çizilen metin imlecinin kaldığını bildirdi. Bu gözlem, ilk açılmanın engellendiği varsayımını desteklemez; kapanma nedeni ayrı bulunmalıdır.

**Önerinin sınırı.** Sonraki tap'in hedefini önceden bildirmek, gerçek tap kararını beklemeden platform odağı açar. Arada alan kapanır veya tap engellenirse bu tahmin yanlış olabilir. Sıklığı ölçülmedi; başka yolun imkânsız olduğu da kanıtlanmadı. Semantics sınırları core'un örtülme, clipping ve prevent kurallarının yerine geçmez.

**Ek cihaz gözlemi.** Aynı iPhone'da Chrome da aynı açılıp kapanmayı gösteriyor. Bu insan gözlemidir; simülatörde Chrome denendiği veya motorunun ayrıca doğrulandığı anlamına gelmez.

**Sıra.** Normal HTML input'u ile gerçek Worker/text-input akışını aynı iOS ortamında ayır; doğrulanan kusura genel bir düzeltme ve eski sürümde başarısız regresyon ekle. Tahmine dayalı odak veya motoru ana thread'e taşıma uygulanmış değildir.

**Durum: fiziksel cihazda doğrulandı ve webde yayımlandı (17 Ekim 2026).** Genel düzeltme, geciken native mouse olayının DOM odağını canvas'a taşımasını engeller. Yalnız core'un tamamlanmış gerçek metin etkinleştirme sonucu aynı oturumu yeniden odaklayabilir; tahmin, ek tick veya ana thread'de ikinci motor yoktur. Bitmiş core yanıtı OffscreenCanvas piksel aktarımından önce iletilir; sonraki Worker komutları aktarımı geçemez. `6a9479c0` tam kapısı `check: ok` ile, macOS native kontrolleri de başarıyla bitti. Kurucu kendi iPhone/iOS 27 cihazında Safari ve Chrome ile gözlem kodu olmayan aynı adayın e-posta ve şifre alanlarında ilk dokunuş, açık kalan yazılım klavyesi ve yazmayı doğruladı. App, Run ve Docs 0.1.0-dev.16'ya geçti; 33 public dosya hash'i aynı adayla eşleşti. Kullanıcı değişiklikleri ve history korundu. Npm 0.1.0-dev.16, kurucunun açık onayıyla beta etiketi altında yayımlandı; indirilen public arşiv onaylı SHA256 `dea41da8…60581e391` ile birebir aynı.

**Açık sınır.** Küçük genel simülatör senaryoları geçti; ağır/yavaş yerel simülatörde gerçek giriş sayfasının motor cevabı bütün native olaylardan sonraya kaldığında ilk dokunuşta klavye açılmadı. Bu sonuç kapandı veya her yükte/cihazda kabul sağlandı sayılmıyor. Fiziksel cihaz kabulü ile bu simülatör koşulu ayrı makbuzlarda tutuluyor.

## 2026-10-16 — Mimari ölçümü ve App'in yeri

**Karar.** Kurucu, Desen App'in süre ölçümlerinin Desen mimarisinin ölçüsü olmadığını söyledi. App, Desen ile yapılmış bir uygulamadır.
- App'in hız takibi ve App'in kendi arayüzüyle kendini baştan kurduğu test hattı kaldırıldı.
- Yerine farklı tasarımlarda ve ölçeklerde mimari ölçümler geldi.
- Testler sade Türkçeyle [testler rehberinde](tests.md) açıklandı.

Layers panelinde derin dalların kapalı başlaması App için onaylandı. Bu yalnız App kararıdır, öncelikli değildir. Kaydedilmemiş öneri olarak bekliyor.

**Durum: uygulanıyor.**
- Tutulan çizimin, sayfanın bıraktığı handle'ın dosyalarını önbellek boşalana kadar tutması genel bir bellek kusuruydu; düzeltildi ve testle sınandı.
- Bir çizime doğrudan verilen dosya referansları bu düzeltmenin kapsamı dışındadır ve ayrıca doğrulanmadı.
- Genel maddeleşme yol haritası (adım 3–5, 7) kurucu onayı bekler.

## 2026-10-13 — Çizim önbelleği, hızlı geri dönüş ve bellek

**Soru.** Tasarımı hazır tutarken belleğin sürekli büyümesi nasıl önlenecek? Neden dört sonuç tutuluyor; adet yerine bellek kullanımına göre yönetmek daha doğru değil mi ve bu App'in mi engine'in mi işi?

**Bulgu.** Ölçüm, `property-row` template'inden `editor-workspace` template'ine dönüldükten sonraki motor ve CPU çizimi işlemidir; uygulama yeniden başlatma veya WASM indirme süresi değildir. Ölçülen sürüm derlenmiş kaynağı paylaşır, fakat `expand` çizimin çalışan ağacını yeniden kurar. Claude'nin ilk taslağı engine düzeyinde en son dört `expand` sonucunun çalışma durumunu tutuyordu. 14 Ekim'deki ayrı çalışma ağacında bu adet sınırı kaldırıldı; kayıtlar engine'in hesaplanan canlı bellek bütçesine göre tutuluyor. Bayt hesabının doğruluğu ve gerçek App'teki hız/bellek dengesi hâlâ inceleniyor. İç `Drawing` kaydı, seçilen bir Page içindeki üst düzey Thing veya bağımsız Template için hesaplanan sonucu ve çalışma durumunu kapsar; Page'in kendisi değildir. `structure.each` kökü çoğaltırsa tek kayıt bütün kopyaları ve alt ağaçlarını taşır. Anahtarı kök, scope, environment ve iç içe açılma derinliğidir; aynı template farklı girdilerle birden fazla kayıt oluşturabilir. "Dört tasarım" bu iç kaydı doğru açıklamaz; Desen'in kullanıcıya açık yeni bir kavramı veya proje sınırı değildir. İlk taslaktaki dört sayısının ölçümle seçildiğini gösteren gerekçe incelenen kaynak ve commit'te bulunmadı; adet sınırı toplam bayt sınırını kanıtlamaz.

**Beklenti ve durum.** Kurucu hem hızlı geçiş hem sürekli büyümeyen bellek istiyor; sabit dört kayıt yerine bellek kullanımına göre otomatik yönetim yapılmasını açıkça istedi ve talimat Claude'ye iletildi. Desen App'in ve kullanıcıların Desen içinde kuracağı daha gelişmiş ürünlerin aynı genel mekanizmadan otomatik yararlanması gerekir. App zaten sıradan `expand` çağrısını kullanır; önbelleği bilmesi veya özel bir ayarı etkinleştirmesi gerekmez. Tasarımcıdan Engine kapasitesini, önbellek ayarını veya sınırını bilmesi beklenmez. App dışındaki genel kullanım ve uzun oturum bellek dengesi somut testlerle doğrulanmalıdır. Değişmeyen işin yeniden kullanımı, görünmeyen içeriğin gerektiğinde hazırlanması ve yeniden üretilebilir önbelleğin bırakılması mevcut [performans yol haritasında](performance.md) yer alır. Geçiş hızı, uzun oturum bellek dengesi ve çıktı doğruluğu birlikte henüz doğrulanmadı. **Durum: uygulanıyor.**

## 2026-10-13 — Soğuk açılışta font baytları ve spec kapsamı

**Açığa çıkardığı.** İlk ziyaretin ~6,1 MB sıkıştırılmış indirmesinin ~%73'ü wasm'a gömülü üç font dosyası. Gömülü Google Sans Latin, Yunan ve Kiril dışında ~20 yazı sistemi daha taşıyor (Etiyopik, İbranice, Devanagari ve diğer Hint yazıları, Tay, Khmer, Gürcü, Ermeni…). Spec ise bunların bundle edilmediğini söyler ([02](language/02-package.md) §7.6 madde 3, [07](language/07-runtime.md) §17); engine'in shaper'ı da yalnız `latn`, `grek` ve `cyrl` yazılarını tanır; diğerlerini yazıya özgü şekillendirme olmadan `DFLT` ile çizer. 7.536 glyph'ten yaklaşık 1.200'ü Latin, Yunan, Kiril ve sembollere doğrudan bağlı. Ayrıca `gvar` verisinin ~%60'ı (dosyanın ~%30'u) `opsz` ya da `GRAD` tepesi olan varyasyonlardır. Engine bu eksenleri default'ta bırakır; iki dosyanın `avar`'ı default'u 0'a eşler, `axis_scalar` orada bu varyasyonlara tam 0 verir, engine de bunları verilerini okumadan atlar. Bu yüzden yalnız bunları çıkaran bir dönüşümün engine çıktısını değiştirmemesi **beklenir**, ama bu bir çıkarımdır, kanıt değil. Somut dönüşüm yazılmadı. Bütün glyph'lerin dört ağırlıkta outline ve advance karşılaştırması, piksel testleri ve font'u tarayıcıda kullanacak DOM katmanının (`opsz` otomatik seçimi) etkisi henüz doğrulanmadı. Codex'in 13 Ekim notu doğru: yalnız 07 §17'nin blok listesine indirmek, combining işaretleri (U+0301) ve politonik Yunanca (U+1F04) gibi bugün çizilen karakterleri düşürür. Liste Latin, Yunan ve Kiril yazı sistemlerinin tamamını söylemiyor.

**Öneri.** Spec ile font'u yazı sistemi düzeyinde aynı kapsama getirmek: Latin, Yunan ve Kiril'in bütün blokları (combining işaretler ve politonik Yunanca dahil) ile noktalama ve sembol blokları kalır. Diğer yazı sistemleri, 02 §7.6'nın söylediği gibi package font'una bırakılır. Kullanılmayan eksen verisi çıkarılır. Kaba tahmin (glyph sayısından; gerçek alt küme alınmadı): font baytları ~%60–70 azalır, ilk indirme ~6,1 MB'tan ~3 MB'a iner. Ardından web.md #6 uygulanır: font'lar wasm'dan çıkıp ayrı, değişmez dosyalar olarak paralel yüklenir; App, Run ve Docs aynı font önbelleğini paylaşır.

**Karar gerektiren.** (1) Bu yazı sistemlerindeki metin bugün çiziliyor; kararla package font'u gerektirecek. Bu bir çıktı değişikliğidir, kalite kararı kurucunundur. (2) Font baytları değişir: engine minor'ü gerekir. Google Sans'ın değiştirilmiş sürümü için OFL ve marka koşulları (gerekirse ad değişikliği) kontrol edilmeli. (3) Doğru alt küme için `fonttools` kurulumu gerekir; kurulum izne bağlıdır.

**Durum: açık.**

## 2026-10-13 — Yayımlanan arayüzlerde kaydırma, ilk yükleme ve pencere boyutu

**İstek.** Kurucu Run'daki takılmalı kaydırmayı, ilk açılıştaki siyah beklemeyi ve pencere değişirken metnin esnemesini genel Desen zincirinde düzeltmemizi istedi. Sürekli render olabileceğini bir teori olarak sundu; kalite azaltma veya App'e özel ayar istemedi. Claude'den paralel öneri alınmasına izin verdi: “gerekirse değil aynı anda paralelde aynı görevi ona da verip önerisini alabilirsin”. Canlı doğrulamayı ve doğrulanan dalların main'e taşınmasını istedi.

**Tanı ve uygulama.** Boşta sürekli çizim bulunmadı. Genel web shell, destekleyen worker'a görünür yüzeyi devreder; aynı piksellerin sayfa tarafında yeniden taşınması kalkar. Gerçek worker desteği devirden önce sınanır. Pencere değişimi eski rasterı esnetmez. CLI bütün runtime dosyalarını tek içerik hash'i altında önbellekler; Wasm derlemesi worker yüklemesiyle paraleldir. Genel CPU çizicide sabit renk hesabı span başına yapılır. [Ölçümler ve sınırlar](performance.md).

**Durum: uygulanıyor.** Kaydırma kıyası aynı bütün pikselleri ve olay sonuçlarını üretti. İlk ziyaretin yaklaşık 6,5 MB sıkıştırılmış ağ maliyeti, font teslimi ve sunucu HTML'i ayrı açık mimari işlerdir.

## 2026-10-12 — Kaydırırken hover işaretinin durması

**İstek.** Kurucu, tuval kaydırılırken ve kaydırma sürerken imlecin altından geçen Thing’lerde hover işareti istemedi. Kaydırmanın bitmesi işareti geri getirmeyecek; sonraki gerçek imleç hareketi yeniden başlatacak. Mevcut seçim korunacak.

**Uygulama.** Genel `scroll.active` readout’u mevcut wheel dizisi, momentum girdileri, pan, pinch ve scrollbar sahipliğini bildirir. App’in ortak editör tasarımı bununla hover aramasını durdurur ve yeniden başlamayı gerçek pointer hareketine bağlar. Genel engine hover kuralı değişmez; App’e özel motor davranışı veya yeni bekleme süresi eklenmez.

**Doğrulama.** Yeni App regresyonu önce eski tasarımda başarısız oldu. Core’da 97 kaydırma testi ve App’te 29 tuval testi geçti. Gerçek App Kaydet akışı yerel `r1183` kaydını, hesap Kaydet/Yayınla akışı App `0.0.7` yayınını oluşturdu; diğer üç hesap projesi korundu. Yerel web ve canlı demoda hover’ın kaydırma boyunca ve durduktan sonra kapalı kaldığı, sonraki hareketle döndüğü görüldü; seçim korundu. Yeni WASM ile App `0.0.7` canlıda doğrulandı; macOS shell de yeniden derlendi. Bağımsız inceleme sekiz hata türüne göre yeni bir ihlal bulmadı. Kanıtlar `target/scroll-hover-20261012/` altında. Tam kapı ve genel hız kabulü bu dar değişiklikle kapanmış sayılmaz.

## 2026-10-11 — Genel performans, kaynak sınırları ve tarayıcı demosu

**İstek.** Canlı ölçümlerle genel Desen performansı iyileştirilecek; engine, renderer, shell ve App sınırları ve App'in kendi içinde tasarlanabilirliği denetlenecek. Run'ın İngilizce karşılama ve belgeleri geliştiriciye akışı anlatacak. Login'deki Try demo ayrı Page'de editörü açacak; belge yalnız çalışma belleğinde kalacak, yenilemede boş başlayacak; açma, kaydetme ve yayınlama olmayacak.

**Durum: işlevsel teslim tamamlandı; performans kabulü açık.** Demo ortak editör tasarımını paylaşır; engine veya shell demo kipini bilmez. Bellekteki state'in yeni mount'ta yeniden kurulması yenileme davranışını sağlar. Tasarım değişiklikleri gerçek App kayıt akışıyla yapılır; geçmiş elle yazılmaz. İnsan kabulü kurucu adına yapılmaz.

**12 Ekim teslimi.** App 0.0.6, Run 0.1.0 ve Docs 0.0.1 gerçek kayıt/yayın kaynaklarıyla eşleşir; normal CLI çekişi, denetim ve build kaydıyla 0.1.0-dev.12 çalıştırıcısında canlıdır. Try demo, Thing/Properties düzenleme, undo, Page/Template oluşturma ve dolu belgenin yenilemede sıfırlanması gerçek tarayıcıda doğrulandı. Run/Docs'un İngilizce giriş, kurulum, iş akışı ve bindings içerikleri geliştirildi; sayfa adresleri ve geri/ileri çalıştı. Bağımsız denetim yeni kaynak sınırı veya sekiz hata türü ihlali bulmadı; engine bağımlılıksızdır. Native pencere testi geçti. Linux'ta public kurulum ve üç yayının pull/check/register/run akışı Node/npm/Rust araçları olmadan geçti. Beş servis, paket kaynakları ve korunan hesap kayıtları doğrulandı. Git push/merge ve npm yüklemesi yapılmadı.

Güncel tam kapı sayfa testinde 20:29 boyunca çıktı alamayınca durduruldu; üç tam yeniden kurma testi çalışmadı. Kurucu kalan işi bitirip raporlamamızı istedi; ajan tanı denemelerini sonlandırarak işlevsel teslimi yaptı. Bu, kurucunun eksik kabulü onayladığı anlamına gelmez. [Güncel ölçümler ve açık nedenler](performance.md). Kanıtlar: `target/final-validation-20261012/`, `target/current-release-delivery/`, `target/final-app-publication/`.

## 2026-10-11 — Gerçek sayfalar, tarayıcı geçmişi ve proje sahipliği

**İstek.** Geri/ileri ve yenilemede siyah bekleme, URL'deki başlatma ayarları ve hesapta görünmeyen ürün kaynakları düzeltilecek. Kurucu `selmanaycom@gmail.com` hesabını süper admin seçti; App, Run ve Run Docs için üç ayrı proje istedi. Farklı ekranlar gerçek Page olmalı; template yalnız ortak parçaları taşımalı.

**Uygulama: kapandı.** Giriş, projeler ve editör; docs kurulum, iş akışı ve bindings içerikleri ayrı Page'lerdir. Genel destination yaşamı core'da, tarayıcı geçmişi web shell'dedir. Canlı App ve Docs'ta Back/Forward aynı motor oturumunda, temiz URL'lerle çalıştı; açık proje URL'sini yenilemek de geçti. Üç tasarım süper admin hesabından gerçek Save/Publish ile yayımlandı; hesap kaydı, sabit yayın, normal geliştirici çekişi ve aktif sunucu kaynakları birebir eşit. Tam kapı, native pencere testi ve bağımsız inceleme geçti. İnsan kabul kutuları işaretlenmedi; npm yüklemesi ve Git push/merge yapılmadı. Kanıtlar ve sınırlar [0.1.0-dev.11 makbuzunda](../apps/desen-app/docs/releases/beta11.md).

## 2026-10-10 — Normal IME oluşumunda caret kaydırması

**Bekleyen bulgu.** Güvenli giriş incelemesinde normal IME'nin ilk uzun preedit metni için caret kaydırmasının önceki paragrafla hesaplandığı görüldü. `Compose` seçim değişimini bildirir, değeri henüz değiştirmez; kabul edilmiş değer yazımı için düzeltilen reveal yolu bu olaya girmez.

**Beklenti.** Oluşum sırasında güncel gösterim paragrafıyla caret input kutusunda tutulmalı; iptal, wrapped multiline ve autoscroll aynı genel I9 kurallarını korumalı.

**Durum: açık.** Ayrı uygulama kusuru olarak bekler. `secure-entry` IME'yi engeller; tamamlanan güvenli giriş maskelemesi bu normal IME kusurunu çözmüş sayılmaz.

## 2026-10-10 — Canlı App, hesaplar ve geliştirici sitesi

**İstek.** Kurucu Contabo VPS ve `desen.run` alan adını sağladı; `desen.app` DNS kurulumu ile iki sitenin canlı ve birlikte güncellenmesini istedi. App önce giriş, sonra son projeler sayfası ve editörü açacak. Hesap bağlantısı gerçek binding ile App backend'ine yapılacak. İngilizce landing/docs ve App'in yeni arayüzleri gerçek App'te tasarlanıp kaydedilecek; canlı siteler normal yayın ve geliştirici çekişiyle kurulacak.

**Kurucunun kararı.** “Projeler hesaplara bağlı olarak sunucuda saklansın. Auth kütüphanelerine yalnız App backend’inde izin veriyorum; engine sıfır bağımlılıkta kalsın. Planı onaylıyorum.” Markdown ve Linux dağıtımındaki eksikler genel yetenek olarak tamamlanır; yerel yayın token'ı canlı browser binding'ine taşınmaz. Arayüzler gerçek App'te tasarlanıp kaydedilir; VPS normal yayın/çekiş akışını kullanır. Erişim sırları bu kayıtta tutulmaz.

**Uygulama: kapandı — 11 Ekim.** İki alan adı HTTPS ile canlıdır. App 0.0.3 ve Run 0.0.1 gerçek App Save/Publish akışından sonra normal CLI ile sunucuya çekildi. Web'de giriş, hesap projesi, otomatik kayıt ve yenilemeden sonra yeniden açma; macOS'ta giriş, hesap projesi ve gerçek ZIP kaydı doğrulandı. 0.1.0-dev.9 temiz macOS/Linux kurulum ve geliştirici çekişi kanıtları geçti. Tam kapı ve üç arayüzden yeniden kurma testi geçti; son App backend dosya adı düzeltmesi ayrı test ve incelemeyle doğrulandı. npm yüklemesi ve Git push/merge yapılmadı. Ayrıntı ve açık bulgular [dağıtım makbuzunda](../apps/desen-app/docs/releases/beta9.md); manuel kabul kutuları kurucu adına işaretlenmedi.

## 2026-10-10 — Geliştirici dağıtımında npm zorunluluğu

**Soru.** npm bağımsızlık ilkesini ihlal ediyor mu; ana geliştirici aracı kendi sunucumuzdan indirilebilir, npm isteğe bağlı kalabilir mi?

**Kurucunun kararı.** “pull, register ve run genel Rust CLI’da olsun; desen kendi sunucumuzdan npm ve Node gerektirmeden kurulabilsin. npm isteğe bağlı kalsın, belgeleri de güncelle.” Uygulama bu talimatla yürür; public sunucu kurulumu veya npm yüklemesi yapılmış sayılmaz. Kapsam ve platform sınırı [bağımsız CLI kararında](decisions/native-cli-distribution.md).

**Ayrım.** Kurucu npm’in bir marketplace olduğunu hatırlattı. npm kullanmak tek başına mimari bağımlılık değildir. Motor ve bağımsız CLI Node’dan bağımsızdır. `npm install desen@beta` web SDK’yı, global npm kurulumu aynı Rust komutuna yönlendiren katmanı sağlar; bu npm katmanı Node 22+ ister. Kendi sunucusundaki arşiv, Node kullanmayan CLI kurulumu için alternatiftir.

**Uygulama: kapandı.** Rust CLI, bağımsız arşiv/kurulum ve npm yönlendirmesi hazır. Tam kapı ve üç arayüzden yeniden kurma testi geçti; bağımsız inceleme tamamlandı. Apple Silicon macOS'ta yerel arşivden kurulan CLI, PATH'te Node/npm/Rust araçları olmadan App'ten yayımlanmış kartı çekti, denetledi, build kaydetti ve gerçek tarayıcıda çalıştırdı; düğmenin tasarlanmış davranışı da denendi. App tasarımı değişmedi. `0.1.0-dev.8` arşivi ve npm tarball'ı yerelde hazır; public npm `0.1.0-dev.7` olarak kalır. Genel sunucu kurulumu ve yeni npm yayını ayrı adımlardır.

## 2026-10-10 — App'in kendi projesini ortak kayıt düzenine taşıma

**Kurucunun isteği.** App'in kendi tasarımı da release-card gibi kayıtlı proje kökünü kullansın; taşıma gerçek App kaydetme akışıyla yapılsın ve belgeler güncellensin.

**Durum: kapandı.** Chrome'da Open project → Save project ile `app/project/` oluşturuldu: kaynaklar `desen.package/`, geçmiş kardeşi `history/` altında. Yirmi kaynak dosyanın içeriği değişmedi. Kök yeniden açıldı; History ilk kaydı gösterdi. Başlatıcılar, test yolları ve belgeler yeni konuma taşındı. Tam kontrol, üç arayüzden yeniden kurulum testi ve bağımsız inceleme geçti; engine veya App davranışı değişmedi.

## 2026-10-10 — Proje açarken geçersiz göreli yol

**Soru.** Paket seçildiğinde `invalid relative path` hatası neden çıkıyor; çözüm App'e özel mi?

**Durum: kapandı.** Klasördeki gizli işletim sistemi dosyaları görünür kaynak yolları gibi doğrulanıyordu. Mevcut paket kuralı genel `system.store` okuyucularına uygulandı: web ve macOS gizli girişleri okumadan dışlar, kayıtta yerinde korur. App tasarımı değişmedi; açık yol ve geçmiş doğrulaması korundu. Yedi yeni test eski davranışta başarısız oldu; web store kontrolleri, 18 native store testi, App'in 127 arayüz testi ve macOS smoke geçti. Bağımsız inceleme tamam; gizli dosyası olan gerçek örnek Chrome'da klasör seçimiyle açıldı. Çalışan web ve macOS sürümleri güncellendi.

## 2026-10-10 — Çekişte iç içe klasörler

**Kurucunun isteği.** Boş klasöre çekişin iki iç içe `desen` klasörü üretmesini sorguladı; öneriler arasından “Repo kökünde desen.package” düzenini seçti.

**Durum: kapandı.** Yeni çekiş repo kökünde `desen.package/` ve kardeşi `bindings.json` üretir. Çoklu tasarım için açık `--package` hedefi kullanılır. Paket kimliği manifest'te kalır; önceki çekişler kendiliğinden taşınmadan yerinde güncellenebilir. 36 npm testi ve bağımsız inceleme geçti. 0.1.0-dev.7 npm'de yayımlandı; resmi kurulum ve boş klasöre gerçek çekiş doğrulandı.

## 2026-10-10 — Paket adı, yayın adresi ve gerçek App denemesi

**Kurucunun isteği.** Kaynak klasörünün standart adını `desen.package` seçti; `.dsn` dosya uzantısı korunur. Önceden hazırlanmış `npm-release-trial` kimliğinin kaynağını ve aynı 8000 portundaki eski runtime/binding bağlantısını sorguladı. Yeni örnek boş projeden App içinde oluşturulup kaydedilmeli ve yayımlanmalı.

**Durum: kapandı.** App düzenlemesi ve gerçek arayüz denemesi tamam; 0.1.0-dev.6 public npm'de yayımlandı ve resmi npm kurulumu doğrulandı. Eski `/npm-trial/` kopyası test betiğinin çıktısıydı; npm `run` çıktısı değildi. Eski örnek, kurucunun kayıtlarıyla birlikte depo dışına yedeklendi. Kimlik New project'te açıkça yazılır ve Project başlığında görünür. Yeni kaynak ve pull klasörleri standart adı kullanır; eski kayıt konumları taşınmadan açılır. npm yayın servisi varsayılanı `https://desen.run/`, App sitesi bundan bağımsızdır. Public sunucu henüz yok; yerel yayının gerçek adresi kopyalanan komutta kalır.

## 2026-10-10 — Çekilen tasarımı çalıştırma komutu

**Kurucunun isteği.** `desen pull` ile tasarımı kendi klasörüne çektikten sonra geliştiricinin bunu yine npm komutuyla çalıştırmasını istedi. Ardından komut adını “desen serve yerine desen run” olarak seçti; dağıtım alan adının da `desen.run` olacağını hatırlattı.

**Durum: kapandı.** npm `desen run`, standart package bulma kuralıyla tasarımı seçip paketteki web engine ile loopback'te çalıştırır. `--package`, `--bindings` ve `--port` açık seçeneklerdir. `0.1.0-dev.5` yayımlandı; gerçek npm kurulumu ve çekilmiş tasarımın tarayıcıda açılması doğrulandı. Bu yerel çalışma komutu public registry kurulumu veya yeni bir App backend'i değildir. Native CLI'ın mevcut `serve` komutu korunur; bu aşama native `run` desteği eklemez.

## 2026-10-10 — Yayından geliştiriciye tek komut

**Talimat.** Kurucu, yayın sonrası App'in kopyalanabilir bir `desen` komutu göstermesini ve geliştiricinin tek komutla kendi reposuna tasarımı çekmesini istedi. Doğrudan terminal komutu standart global npm kurulumuyla sağlanır. İlk pull binding kurulumunu beklemez; gerçek backend bağlantısı geliştiricinin sonraki işidir. Yayın adresi komutta taşınır; tasarım kaynağına yazılmaz. Yerel denemeye özel ürün kodu eklenmez.

## 2026-10-10 — Açılmış örnekte kayıt yeniden klasör istiyor

**Soru.** Release-card açıldıktan sonra Save project neden klasör istiyor ve dolu kaynak klasörünü reddediyor?

**Bulgu: kapandı.** Örnek yalnız geçmişsiz `.desen` kaynağı olarak hazırlanmıştı; schema/05 S7 gereği bu açılış kayıt konumu üretmez. İlk Save boş proje kökü ister; sonraki kayıtlar ve otomatik kayıt aynı konuma gider. Kurucunun değişiklikleri gerçek App akışıyla `apps/trials/release-card/saved-project/` içine kaydedildi. Kök yeniden açıldı, Save now seçicisiz çalıştı ve App içinden yerel `0.1.0` yayını gerçek npm ile çekildi. Ürün kodu değiştirilmedi; örnek ve açılacak klasör tarifi düzeltildi.

## 2026-10-10 — Codex tarayıcısında klasör açma

**Soru.** Aynı örnek Chrome'da açılırken Codex içindeki tarayıcıda neden Pages boş kalıyor?

**Bulgu: açık.** Kurucu Open project'e kendi basıp klasörü seçtiğinde `showDirectoryPicker`, klasör yerine `AbortError: The user aborted a request` döndürdü. İzin kontrolü ve dosya okuma başlamadı; oturum değişmedi. Desen bu sonucu iptal saydığı için mevcut boş belge korundu. Chrome aynı klasörü okuma izniyle açtı. Codex tarayıcısının seçim/izin işlemini neden iptal bildirdiği henüz belirlenmedi; Desen kaynakları değiştirilmedi.

**Kurucunun kararı.** “Bu sorun kalsın şimdilik” diyerek incelemeyi erteledi.

## 2026-10-10 — Bağımsız tasarımla npm denemesi

**Talimat.** Kurucu npm testlerinin App'in kendi tasarımı yerine App'te düzenlenebilen ayrı bir örnekle hazırlanmasını istedi. `apps/trials/release-card/` kartı, gerçek yayın servisini bir contract action üzerinden okur. Tasarımcı kayıt/yayın akışı App'te; geliştirici pull, binding ve runtime denemesi aynı 8000 sunucusunda yapılır. Public registry kurulumu bu denemenin kapsamı değildir.

## 2026-10-10 — Ortak bakım ve GitHub main'e birleştirme

**Talimat.** Kurucu performans, genel odak yönetimi ve dağıtımın sonraki aşamasını tamamlayıp güncel kodu GitHub main'e birleştirmemizi istedi. Bu mesaj Git push ve birleştirme onayıdır. App'in tasarımı ortak engine yeteneklerini kullanmaya devam eder.

**Kapsam.** İlk paneldeki tekrar işler, gerçek hareket ölçümü, genel focus action/scope desteği ve kayıtlı geliştirici build'ine güvenli paket güncelleme. Dağıtım paketi hazırlamak bunları yayımlamış olmak değildir.

**Kurucunun dağıtım kararı.** Alan adı `desen.run`, npm paket adı `desen` olacak. Kurucu henüz sunucu olmadığını belirtti. Gerçek registry kurulumu sunucu sağlanana kadar bekler; npm yayını için geçerli erişim ayrıca gerekir. Bu cevaplar DNS değişikliği, hosting satın alma veya npm yayını onayı sayılmaz.

**npm yayın onayı.** Kurucu bu kayıttan sonra güncel paketin ön sürüm olarak yüklenmesini ve eski npm sürümlerinin kalıcı silinmesini açıkça istedi. Ayrıca `0.1.0-dev.3` önerisini onayladı: npm ön sürüm eki yayın sırasıdır; taşınan engine `1.0.0` kalır. 09 §8.3 ve paket doğrulaması bu ayrımı açıkça taşır. Bu onay public Desen registry'si için sunucu kurulumu değildir.

**Yayın tamamlandı.** Public npm'de yalnız `0.1.0-dev.3` kaldı; dört eski sürümün metadata ve tarball adresleri 404 veriyor. Yeni paket temiz klasöre `desen@beta` ile kuruldu; checksum, gerçek Rust check/fmt ve browser export'ları doğrulandı. npm temizlikte `latest` etiketini de aynı beta sürümüne taşıdı; kaldırma isteğini E400 ile reddetti. `beta` ve `latest` aynı ön sürüme işaret ediyor; kararlı `1.0.0` yayımlanmadı.

## 2026-10-09 — Yeni proje kimliğini pencerede sorma

**Talimat.** Paket kimliği ana panelde sürekli açık bir input olmasın; New project penceresinde sorulsun. Akış App'in kendi `project-new` template'inde kurulur. Create project yeni oturumu başlatır; Cancel ve Escape mevcut oturumu korur. Entry input'u şimdilik kalır; gelecekteki düzenlemesi ertelendi.

**Durum: kapandı.** Tam kapı, 125 App testi, üç arayüzden yeniden kurma ve macOS pencere testi geçti. Yeni iki test eski pakette başarısız, güncel pakette başarılı. Web ve macOS canlı denemeleri tamamlandı; kurucunun insan kontrolü ayrı listededir.

## 2026-10-09 — Page ve template adlarını listede düzenleme

**Talimat.** Pages ve Templates kısa adlarıyla gösterilsin; çift tıklamayla yerinde düzenlensin, ayrı Page name alanı kalksın. Ortak `page-item` tasarımı genel input ve `rename` komutunu kullanır. Gerçek dosya yolları ve template referansları korunur.

**Açıklama.** O sıradaki Package input’u New project için hazırlanan kimlikti; açık package’ı yeniden adlandırmıyordu. Entry çalışan tasarımın başlangıç Screen’idir; editörde açık page’den bağımsızdır.

## 2026-10-09 — Yerinde Thing adlandırma

**Talimat.** Layers’taki Thing adları ve tuvaldeki kök adları çift tıklamayla düzenlenebilsin; akış App tasarımında kurulsun. Genel input ve belge komutları kullanılır. Görünen çeşit adı ortak Thing adına dönüştürülmez; kendi örnek entry’sini düzenler. İnsan kontrolü `apps/desen-app/docs/human-run.md` listesindedir.

Canlı kontrol, mevcut `input.selection` bind’inin metin modeline uygulanmadığını gösterdi. Evrensel input bağlantısı spec’teki aralığı uygular; adlandırma davranışı App şablonlarında kalır.

## 2026-10-09 — Tek proje açma akışı

**Karar: kapandı.** Kurucu iki açma seçeneğinin farkını ve gerekliliğini sordu; tek Open project akışında birleştirilmesini istedi. Seçilen klasörde geçmiş varsa yüklenir, yoksa yalnız tasarım açılır; geçmiş ilk kayıtta oluşur. Eski ayrı kontrol ve ona bağlı state/handler kaldırılır. Geçmiş bozuksa hata verilir; dosya erişimi seçilen klasörle sınırlıdır.

## 2026-10-08 — Kaydetme geçmişi ve yayınlama planı

**Kurucunun isteği.** Tasarım dosyası otomatik kaydedilsin; tasarımcı adlandırdığı kayıt noktaları oluşturabilsin. Yayınlanan tasarım gerçek ortamlarda kullanılacak paket olsun; geliştirici npm’deki `desen` ile reposuna çekip binding’lerini bağlayabilsin. Yeni arayüzler de App’in Desen tasarımında kurulsun. Önce mimari ve klasör önerisi sunulsun; uygulama için onay beklensin.

**Durum: uygulama onaylandı.** Kurucu, sunulan kayıt ve yayınlama planına “onaylıyorum” dedi. `.desen/` tasarım kaynağının dışında `history/` ile kalıcı kayıt geçmişi; seçilmiş konuma otomatik kayıt; tarayıcı desteği olmadığında cihaz içi kalıcı depo ve açık dışa aktarma uygulanacak. Oturum içi `state.history`, kalıcı kayıt geçmişi ve yayın sürümleri ayrı kalacak. Önce kayıt ve geçmiş, sonra ayrı `services/registry/` servisi ile npm/CLI çekme akışı doğrulanacak. Bu onay uzak servis dağıtımı, npm yayını, Git birleştirme veya push onayı değildir.

## 2026-10-08 — Boş başlangıç, yeni proje ve gerçek proje açma

**Kurucunun talimatı.** App kendi paketini otomatik açmasın; boş başlasın. Yeni proje ve mevcut projeyi açma mevcut arayüzün Desen tasarımında kurulsun. Open project ile App’in kendi paketi de açılabilsin. App’e backend veya ayrı ekran eklenmesin.

**Karşılığı: kapandı.** Genel `system.directory.open()` seçilen klasörü göreli yollarla `map<file>` olarak verir. App dosyaları mevcut `parse-package` ve checker ile denetler. Başarılı yeni/açma genel `clear-history` ile oturum sınırı kurar; iptal/hata önceki belgeyi korur. Aşağıdaki önceki “Yeni proje: sonraya bırakıldı” kaydı bu açık talimatla sonlanmıştır.

**Doğrulama.** Tam kapı, 105 App arayüz testi, üç arayüzden yeniden kurma ve macOS pencere testi geçti. Gerçek `app/app.desen` klasörü web ve macOS seçicilerinden açıldı; iki ortamda New project boş page verdi, macOS seçicisi iptal edilince mevcut belge korundu. Bağımsız kaynak incelemesi tamamlandı. İnsan kontrolü ayrı listededir; henüz kabul sayılmadı. Birleştirme ve push yapılmadı.

## 2026-10-08 — Tasarımda klavye kısayolları

**Soru ve kurucunun yaklaşımı.** Tasarımcı kendi ürününün kısayol kombinasyonlarını belirleyebilmeli. App'in geri al, ileri al ve sil kısayollarını sonsuz tuval Thing'inde tanımlamak, oradaki Thing ekleme davranışının mantıksal devamıdır.

**Uygulama.** Kurucu “tamam hadi yap bunu” diyerek uygulamaya geçilmesini istedi. Kapsam, kuralın yazıldığı Thing ve klavye odağıdır. Tuş kombinasyonları ve çağırdıkları işlemler App tasarımında; eşleştirme, yönlendirme ve genel `state.history` engine'dedir. Input'un kendi metin undo'su korunur. `run-command` undo/redo desteği ayrı ve henüz yoktur.

**Son kontrol.** Tam kapı geçti: 1186 core, 103 App arayüz testi ve üç arayüzden yeniden kurma dahil. Güncel macOS pencere testi geçti. Güncel web ve macOS release pencerelerinde açılışın geri alınmaması, boyutlandırmanın tek geri ve ileri alınması denendi. İlk panel ve nadir sıçrama aşağıdaki bekleyen konulardır. İnsan kabulü ayrı; birleştirme ve push yapılmadı.

## 2026-10-08 — History başlangıcı ve yeni proje sınırı

**Kurucunun kararı: uygulandı; insan kontrolü açık.** Geri alma, belgenin açılmasıyla başlayan çalışma oturumunda yapılan düzenlemelere aittir; ilk yükleme geri alınmaz. Mount ve ilk yerleşim başlangıcı ortak history'de kurulmuştur.

**Boyutlandırma: uygulandı; insan kontrolü açık.** Kurucunun kabul ettiği genel `lifecycle.layout` olayıyla son aday ölçülür; belge ve sunum konumu birlikte yazılır. Geç bırakma ve aynı frame'de sayfa/seçim değiştirme regresyonları geçer. İlk açılışta `$page` boşken de gerçek açık workspace korunur. Bütün Layout yazmaları aynı history adımına katılmaz.

**Yeni proje: sonraya bırakıldı.** Kurucu mevcut Yeni proje butonunu teyit etti; bu alanın ileride geliştirileceğini, şimdi buraya özel bir davranış gerekmediğini söyledi. Bu tur Yeni proje veya `reset-history` geliştirmesi yapılmaz. Belge açma/değiştirme akışının oturum sınırı ileride genel açma mekanizmasıyla tamamlanır; mevcut §8.11 hedefi kabul edilmiş uygulama gibi sunulmaz.

## 2026-10-08 — Seçimlerle koşul ve işlem kurma

**Kurucunun talimatı.** İfade gücünü kısıtlamadan seçimlerle davranış kurma konusunu sonraya bırak.

**Durum: şimdilik bekliyor.** Hazır senaryolar yerine iç içe kurulabilen ifade/action parçaları yaklaşımı konuşuldu; tam kapsamlı kurucu henüz uygulanmış veya kanıtlanmış değildir. Bu talimat yeni geliştirme başlatmaz.

## 2026-10-08 — Performansta sonraya bırakılan iki konu

**Kurucunun talimatı.** İlk Properties panelinin kalan kurulum maliyetini ve geçmişteki nadir hareket sıçramasının açıklanmamış nedenini kaydet; bunlara sonra bakılacak.

**Durum: 10 Ekim bakımı yapıldı; kalan maliyet ve sıçrama nedeni açık.** Değişmeyen kaynak, bağımlılık ve odak verilerindeki tekrarlar kaldırıldı. İlk kurulum maliyeti sürüyor; nadir hareket sıçramasının nedeni kanıtlanmadı. Bu kayıt konuları çözülmüş veya kabul edilmiş saymaz. Ölçümler [performans kaydındadır](performance.md).

## 2026-10-08 — Properties içindeki logic kuralları

**Soru.** Kurucu App kökü seçiliyken `logic.when` başlıklarının ve değerlerinin neden kod biçiminde göründüğünü; gerekli olup olmadığını ve App'in kendi içinde tasarlanmasıyla uyumunu sordu.

**Karşılığı.** Üç yazılı satır, seçilen Thing'in belge içindeki davranış tanımlarıdır. Başlık koşulu içeren tam anahtar, input ise action metnidir. Son boş satır, şemadan gelen yeni koşul ekleme alanıdır. Kurallar App'in yerel state'ini izler: eski boyutlandırma kaydını temizler, seçimle Layers dallarını açar ve düzenlenen Thing değişince geçici property satırlarını/hata mesajını temizler. Bunlar ortak `logic.when` ve state action'larıyla `.dsn` tasarımında kurulmuştur. Mevcut koşul, satır temizlenip yeni anahtar eklenerek değiştirilir; action kendi input'unda düzenlenir. Bugünkü App ifadeleri ve action'ları metinle kurdurur; tamamen kodsuz değildir. Açık belgenin değişmesi çalışan App'i anlık olarak yeniden programlamaz.

**Belge bulgusu.** `08` §8.9 madde 2'nin “Tasarımcı Desen dilini görmez” ifadesi, hemen sonraki metin input'u kuralı ve sürüm 1'in mevcut davranışıyla hedef/mevcut durum ayrımını net kurmuyor. Bu soruda yeni arayüz geliştirmesi veya spec değişikliği yapılmadı.

## 2026-10-07 — İlk panel, Thing ekleme ve Rust kullanımı

**İstek.** Kurucu ilk panel açılışı ve Thing ekleme maliyetini sorguladı; ortak mimaride çözüm ve Rust kullanımının denetlenmesini istedi. 8 Ekim’de açık işleri yama, hile veya kısayol kullanmadan tamamlamamızı istedi.

**Karşılığı.** Değişmeyen belge ve sabit şema bilgileri paylaşılır; Scene gereksiz reaktif hücre kurmaz. Görünmez ancestor altındaki görsel yerleşim/metin hazırlığı ertelenir; mount davranışları ve son ölçümler korunur. Genel `add`, mevcut `x/y` alanlarıyla bağımsız page root'unu tek belge düzenlemesinde kurar; App iki komut yerine bunu kullanır. Görünüm ve eklenen sonuç değişmez.

**Durum: ortak bakım uygulandı; ilk panelin kalan maliyeti ve büyük ölçek açık.** Son referans aramasının yeniden kullanımı ilk panelde de kazanç verdi. Son WASM kıyasında bütün çıktı ve pikseller temel sürümle eşit. Tam kapı ve gerçek macOS pencere testi geçti. Worker aktarımı/tarayıcı sunumu ve FPS ölçülmedi; insan kabulü ayrı. App’e özel koşul veya yeni bağımlılık yok. Birleştirme veya push yapılmadı. [Ölçümler ve Rust denetimi](performance.md).

## 2026-10-06 — Performans iyileştirmelerinin kapsamı

**İstek.** Kurucu App'in bir kanıt uygulaması olduğunu vurguladı; iyileştirmelerin genel Desen mimarisine yapılmasını ve Rust'ın gücünden yararlanılmasını istedi.

**Karşılığı.** Profilde bulunan gereksiz ağaç dolaşımı, yerleşim girdisi kopyaları ve child indekslerinin yeniden kurulması ortak engine'de giderilir. Tekrar kullanım gerçek yapı ve property değişimlerine dayanır. App'e özel bir koşul, ayar veya bütçe değişikliği eklenmez.

**Durum: bu ortak bakım uygulandı; ilk kurulum ve pahalı geçişler açık.** Tam kontrol, üç yeniden kurma, gerçek macOS pencere testi ve canlı web kontrolü geçti. Yoğun başlangıç yükündeki ölçümler kabul sayılmadı. İlk panel açılışı ve ekleme maliyetleri sürer; insan kabulü ayrı kalır. [Kontroller ve sınırlar](performance.md).

## 2026-10-06 — Seçim, property kaydı ve R7205 bakımı

**İstek.** Kurucu seçim geçişindeki `R7205`'in vizyona sadık, evrensel mimariyle çözülmesini istedi. Hedef büyük ekiplerin de kullanabileceği Desen'dir.

**Karşılığı.** Ortak engine'de eski sanal alt ağaç ölçümü geçersiz kılınır; yerleşim önbelleği kendi okuduğu property sonuçlarını izler; hatasız belgenin checker tür bilgisi aynı düğümlerin derlenmesinde tekrar kullanılır. App'e özel yol, tasarım değişikliği veya bütçe gevşetmesi yoktur. Ölçüm geçerliliği schema/03 S7'de netleştirilir.

**Durum: bu bakımın otomatik ve canlı kontrolleri kapandı; insan kabulü ayrı.** Eski commit'te hatayı yakalayan iki regresyon testi güncel kodda geçer. Tam kontrol seti, üç arayüzden yeniden kurma ve gerçek macOS pencere testi geçti. Canlı web'de seçim geçişi ve Properties kaydırması diagnostic üretmedi. İlk panel açılışı, ekleme, pahalı tek kareler ve yoğunluk 2'de hareket hedefi açık kalır; büyük liste yol haritası da sürer. [Ölçümler ve sınırlar](performance.md).

## 2026-10-06 — Dünden beri vizyon ve mimari sınırı

**Soru.** Kurucu 5–6 Ekim değişikliklerinin vizyonu ve mimariyi bozup bozmadığını teyit istedi.

**İnceleme.** `2fa36e1`–`466e9d6` değişikliklerinde App'e özel engine koşulu veya ürün koduna App paketi bağımlılığı saptanmadı. App görünüm ve akışı kendi `.dsn` tasarımında; engine hareket/boyut/açı olaylarını, genel yerleşimi ve çizimi sağlar. Resize/rotate isabet ölçüleri App'te yazılıdır. `AGENTS.md` ilkeleri ve ürün bağımlılıkları bu aralıkta değiştirilmemiştir. Bu kod incelemesi yeni bir tam test koşusu değildir; bütün olası tasarımlar için kusursuzluk garantisi vermez.

Seçim geçişindeki `R7205`'in sonraki bakımı üstte kaydedilmiştir. İnsan kontrolleri ve büyük ölçekli performans işleri açıktır; sınır incelemesi bunların kabulü değildir.

## 2026-10-06 — Hover çizgisi ve instance içinde çift tıklama

**İstek.** Kurucu kesikli mor işareti yalnız hover için istedi. Instance içindeki Thing tek tıklamayla seçilmeyecek; parent seçiliyken child'a çift tıklamayla girilecek. Template ve instance içindeki seçili Thing düz mor olacak.

**Karşılığı.** App mevcut `interaction.pointer.double-click` olayını kullanır; her çift tıklama gerçek runtime ağacında bir parent–child adımıdır. Slot fill aynı sınırı izler. Layers'tan doğrudan seçim korunur; iç Thing'in taşıma ve tutamaç kısıtları değişmez. Template tanımının normal çocukları doğrudan seçilebilir. Seçili iç Thing'in düz çizgisinin üzerine kesikli hover eklenmez; yalnız seçim pasif child çizgilerini açmaz. `selection-mark` örnekleri düz iç seçim ve kesikli iç hover'ı ayrı gösterir.

**Kontrol.** 97 App arayüz testi, 12 kurulum/inceleme testi, 1121 core testi ve gerçek macOS pencere testi geçti. Çift tıklama regresyonu önceki pakette başarısızdır. Web’de tek tıklama parent’ta kaldı; çift tıklama iç metni düz mor ve tutamaçsız seçti.

**Durum: uygulandı; insan kontrolü açık.** Önceki kayıttaki hover ve seçimde aynı kesikli çizgi kararı bu istekle değişmiştir. Uzun, ignored üç yeniden kurma koşusu bu turda tekrar çalıştırılmadı. Önceki performans ve R7205 bulguları açık kalır.

## 2026-10-06 — Instance tutamaçları ve iç katmanlar

**İstek.** Kurucu önceki instance tutamaçlarını kapatma isteğini değiştirdi: instance kökü boyutlandırılıp döndürülsün; yalnız instance içindeki kesikli işaretler tutamaçsız kalsın. Sık noktalı görünümün yerine daha boşluklu çizgi, iç Thing'ler için Layers'tan seçim istedi.

**Karşılığı.** Instance ancestor'ı bulunmayan instance kökü mevcut seçim jestlerini kullanır; genel `set` komutları instance'ın boyut/açı override'larını yazar. İç Thing'ler, slot fill'ler ve iç içe instance'lar tutamaçsız ve sürüklenemez kalır. İç işaretler `dashed`, 1 px kalınlık, 3 px çizgi, 2 px boşluk ve 1 px köşe radius'u kullanır. Layers kaynak ağacına instance'ların bütün örnek ve kopyalardaki runtime içlerini ekler; özel satır tam kendi node'unu seçer, Properties `source`'u düzenler. Slot fill her runtime kopyasında bir kez gösterilir; kapalı üst dallar canvas seçimiyle açılır. Engine veya komut modeli değişmez.

**Kontrol.** Tam kontrol seti ve üç arayüzden yeniden kurma koşusu geçti. Dört yeni Layers testi eski pakette başarısızdır. Web'de instance kökünün tutamaçları ve Layers'tan iç metin seçimi görüldü; gerçek macOS pencere testi geçti. Bağımsız inceleme tamamlandı.

**Durum: uygulandı; performans ve insan kontrolü açık.** İnsan adımları [koşu listesinde](../apps/desen-app/docs/human-run.md). Önceki `R7205` bulgusu bu turda kapandı sayılmaz.

## 2026-10-06 — Instance içi noktalı işaret

**İstek ve karşılığı.** Kurucu iç işaretleri daha kısa, noktaya yakın ve köşelerde iri birleşimler olmadan istedi. App’in `selection-mark/instance-child` örneği ve hover/seçim instance’ları mevcut `dotted` stilini kullanır; kalınlık 1 ekran pikselidir. Yuvarlak noktalar ve küçük köşe uçları ortak PA4 çiziminden gelir. Hover ve seçim görünümü aynı kalır. Dört ilgili test ve 93 arayüz testi geçti; nokta kontrolü önceki paketle başarısızdır. Web’de görsel doğrulandı, macOS güncel tasarımla açıldı; bağımsız inceleme tamamlandı. Önceki hız ve R7205 bulguları açık kalır.

**Sonraki istek.** Kurucu bu görünümü fazla sık buldu; yukarıdaki yeni karar daha boşluklu kesikli çizgi kullanır. Bu kayıt önceki uygulama ve kontrolleri anlatır.

## 2026-10-06 — Kök adıyla seçim ve instance jestleri

**İstek.** Kurucu, görünür tutamaçları olmayan instance’larda resize/rotate imleçlerinin ve jestlerinin hâlâ çalıştığını; ikinci tıklamada Properties açık kalırken seçim çizgisinin kaybolduğunu bildirdi. Bağımsız köklerin gövdeden yeni seçilmemesini veya hover işareti almamasını; yalnız ad hover’ının kök hover’ını ve ad rengini, ad tıklamasının kök seçimini üretmesini istedi.

**Karşılığı.** App instance ve instance içi seçimlerde işaretin eksenini `none` yapar. Bağımsız kök gövdesi yeni kök seçimi ve hover üretmez; önceden seçili kök gövdesinden taşınabilir, seçili instance’a hareketsiz ikinci tıklama içine girebilir. Her bağımsız kökün adı vardır: örnek adı yoksa kaynak Thing’in adı gösterilir. Ad yalnız kendi hover’ında veya kök seçiliyken renklidir. Kesik çizginin ikinci tıklamada görünmemesi web’de eski renderer derlemesiyle tekrarlandı; yeni derlemede çizgi görünür. Tam kontrol seti, üç arayüzden yeniden kurma ve native pencere testi geçti. İnsan adımları işaretsizdir.

**Sonraki istek.** Yukarıdaki yeni karar instance kökünde tutamaçları ve jestleri geri açar; instance içindeki Thing'ler pasif kalır. Kök adıyla seçim kuralı sürer.

**Açık bulgu.** `toolbar/select` kökünden `Add` instance’ına geçerken tek `R7205` çıkıyor; Properties yerleşimi sonraki karede tamamlanıyor. Aynı adımlar `b2984c3` paketinde de aynı uyarıyı verdi. Kök neden henüz doğrulanmadı; bu eski yerleşim sorunu bu seçim düzeltmesiyle kapandı sayılmaz.

## 2026-10-05 — Template ve instance işaretleri

**İstek.** Template hover/seçim mor olsun; instance köşe tutamaçlarını göstermesin. Kurucu, instance’ın doğrudan altındaki bütün Thing’lerin iki durumda da aynı kesik mor çizgiyle, seçim kalınlığında görünmesini ve instance içindeki Thing’lerin sürüklenmemesini istedi.

**Sonraki istek.** Instance köşelerini kapatma isteği 6 Ekim'deki yeni kararla değişti; iç Thing'lerin sürüklenmemesi sürer.

**Karşılığı.** Mevcut `CanvasNode.template`, kaynak belge ve runtime ağaç bilgisi kullanılır. `selection-mark` renk, çizgi türü ve tutamaç görünümünü parametrelerle taşır; iç işaretler bu şablonun pasif instance’larıdır. Sürükleme yalnız gerçek instance ancestor’ı bulunmayan Thing’lerde hazırlanır; slot fill’ler de içeridedir. App backend’i eklenmez. CPU renderer’ın mevcut `dashed` ve `dotted` değerlerini atladığı testte bulundu; eksik çizim desteği PA4’teki ortak kurala göre tamamlandı. Doğrulama üstteki seçim kaydında; insan koşusu listede.

## 2026-10-05 — Sürekli girdide genel mimari maliyeti

**İstek.** Kurucu hızlı yön değişimi ve zoom'daki takılmayı bildirdi; web'in macOS'tan daha belirgin olduğunu söyledi. İncelemenin bütün Desen mimarisini kapsamasını istedi.

**Karşılığı.** Web engine/çizimi mevcut #13 kararına uygun Worker'a taşınır. Ortak engine'de gereksiz yerleşim girdisi kopyası; çizicide sabit kaplamayı ve opak rengi piksel piksel tekrar işleme giderilir. Mesaj sırası ve piksel sonucu korunur. App tasarımı değişmez. Tam kapı, üç yeniden kurma ve gerçek macOS pencere koşusu geçti; bağımsız inceleme yapıldı. Ağır web ölçümünde pan/zoom 72–81 ms’den 19–20 ms’ye indi. 16 ms hareket hedefi hâlâ açık; bu sonuç tam akıcılık kabulü sayılmaz. Ölçüm ve sınırları [performance.md](performance.md)’dedir. İnsan kontrolü listede bekliyor.

## 2026-10-05 — Kaydırma uyarısı ve genel hız bakımı

**İstek.** Kurucu bakımın App’e özel yama olmadan yapılmasını istedi; `toolbar` kökü seçiliyken Properties kaydırmasında `R7205` gördü. macOS imlecinin son derlemeyle düzeldiğini ayrıca bildirdi.

**Neden ve karşılığı.** İç içe sanal listelerde dış öğenin gerçek `fit` ölçümü, alt öğelerin tahminlerini içeriyordu; kaydırınca ölçüm tekrar değişiyordu. Gerçek ölçüm aynı alandaki içeriği ölçer, pencere dışındaki öğeleri dizmez veya çizmez. Ayrı scroller bağımsız kalır. Hız profilinde değişmeyen dil şeması tekrar çözülüyor ve paylaşılan tür dalları tekrar denetleniyordu. Şema türleri/imzaları paylaşılır; yerel state türünün aynı derinlikteki denetimi tekrar yapılmaz. Hücre sayacı da değişen ifade düğümünün ortak alt ağaçlarını baştan saymaz. Belge doğrulaması, hücre sınırı, üç geçiş sınırı korunur. Seçim ve yeniden açma testleri artık süreyi yalnız yazdırmaz, sınırı da doğrular. İmleç için mevcut AppKit tracking ve görünür imleci yeniden uygulama testleri korunur.

**Kontrol.** Yeni regresyonlar eski davranışta başarısızdır. Tam kontrol, üç arayüzden yeniden kurma ve gerçek macOS pencere koşusu geçti. Üç boyutta 252 Properties kaydırması ve canlı web’de aşağı/yukarı kaydırma `R7205` üretmedi. Web 8000 ve macOS son kaynakla açık. **Durum: uygulandı; insan koşusu listede bekliyor.**

## 2026-10-05 — Dış kenarlık ve aynı şablonda hover çeşidi

**İstek.** Root ismi el imleci göstermesin; isim veya çizimde hover, seçimin iki katı kalınlıkta dış kenarlık ve mavi isim üretsin. Seçim ve hover birlikte kalsın. Kurucu hover’ın aynı `selection-mark` şablonunda tutamaçsız çeşit olmasını istedi.

**Karşılığı.** App tasarımında aynı şablon iki instance olarak kullanılır; hover çeşidi `strokeWidth: 2` taşır ve jest/tutamaç eksenini açmaz. İki çizgi `outside` kullanır, ortak geometri hesabı dönüşümleri takip eder. İsimdeki `pointer` satırı kaldırılır; görünüm mevcut hover okumalarından gelir. Engine veya backend geliştirmesi gerekmedi; insan kontrolü ayrı listede bekliyor.

## 2026-10-05 — Kontrol gövdesini metinden ayır; toolbar’ı template yap

**İstek.** Kurucu, App kontrollerinde gövde ile metnin ayrı Thing’ler olmasını, buton örneklerinin `Button` yazmasını ve araç seçme mantığının bağımsız `toolbar` template’ine taşınmasını istedi.

**Karşılığı.** Buton, liste kontrolü, seçim oku ve input çerçevesi child metinden ayrıldı. Toolbar kendi Add/Select seçimini `bind` ile host’a iletir; Delete özel olaydır. Screen yalnız instance ve belge komutu bağlantısını taşır. Engine veya backend geliştirmesi gerekmedi. İnsan kontrolü ayrı listede bekliyor.

**Kontrol.** Tam kontrol seti, arayüzden yeniden kurulum ve gerçek macOS pencere testi geçti.

## 2026-10-05 — Bütün katmanları açma/kapama ve macOS imleci

**İstek.** Açma/kapama bütün çocuklu katmanlarda çalışsın; yapraklarda görünmesin. Tutamaç hover’ı ve jestler çalışırken imlecin pırpırlayıp normale dönmesi düzelsin. Kurucu bunun macOS App’te olduğunu belirtti.

**Karşılığı.** App’in `layer-row` template’i bütün kaynak ağacında kullanılır; kapatma belgeyi veya canvas’ı değiştirmez, canvas seçimi üst dalları açar. Native shell, AppKit’in desteklemediği `ActiveAlways + CursorUpdate` birleşimini kullanıyordu. Hover sürekli izlenir; imleç için key window’da çalışan ayrı tracking alanı kurulur. Engine veya tutamaç tasarımına özel bir davranış eklenmez. **Doğrulama.** Yeni katman testi eski pakette başarısız, güncel pakette başarılıdır. AppKit tracking testi önce hatayı yakaladı; düzeltme sonrası ve gerçek pencere smoke koşusu geçti. Tam kontrol seti ve üç arayüzden yeniden kurma testi geçti. **Durum: uygulandı; insan kontrolü bekliyor.**

## 2026-10-05 — Çeşitleri şablon altında seçmek ve düzenlemek

**İstek.** Kurucu bütün çeşitli App şablonlarını hiyerarşik göstermeyi; çeşidi canvas veya Layers’tan seçince değerlerini sağ panelden düzenlemeyi ve yeni çeşit oluşturmayı istedi. Parametre ve ifadelerin input olarak kalmasını kabul etti; hover gibi durumlar da genel mekanizmayı kullanmalı.

**Uygulama.** Mevcut `structure.example` argument/state/forced alanları ortak tanımdan ayrı düzenlenir. Her dal aynı kaynak ağacını gösterir. `+ Variant` seçili örneği kopyalar; genel `set` ve checker ile yazılır. Çeşit adı runtime davranışı seçmez; davranışın mevcut parametre/state/readout bağı korunur. **Doğrulama.** Beş yeni App testi eski pakette başarısızdır; güncel 83 App testi, tam kontrol seti ve üç yeniden kurma testi geçti. Canlı web’de hiyerarşi, çeşit seçimi ve inspector doğrulandı. **Durum: uygulandı; insan kontrolü bekliyor.**


## 2026-10-05 — İsimlerin eski yeri ve görünür seçim ölçüleri

**İstek.** İsim yazıları eski yerine dönsün; seçim çizgisi ve tutamaçlar küçük ve ince görünmesin.

**Karşılığı.** Yazı root’un 4 px üstündedir. Etiketin boş dolgu alanı kaldırılır; metin App katmanında tutamaçların üstünde kalırken görünür köşe karesini örtmez. Kamera ölçeği ters çevrilir; ekran yoğunluğuna ikinci kez bölünmez. Tutamaç görünür 8 px, çizgi 1 px’tir; Retina’da da aynı görünür ölçü korunur. Algılama alanları App’in 16 / 16 / 6 görünür px tercihini fiziksel ölçüye çevirir. Engine ve dört instance kurulumu değişmez. **Durum: uygulandı; insan kontrolü bekliyor.**

## 2026-10-05 — Tutamaç hover’ı ve dört instance’ın kurulması

**İstek.** Canlı tutamaç hover’ını düzelt; `structure.each` ile dört instance üretimini şimdilik koru ve gerekçesini açıkla.

**Tanı ve çözüm.** İsim etiketi üst köşenin girdisini örtüyordu. İlk düzeltmede App seçim katmanı üste alındı ve etiket uzaklaştırıldı; kurucu bunu istemedi. Güncel yerleşim üstteki kayıttadır. Ayrıca genel `pointer.position(local)` okuması pointer değişimini bağımlılık olarak izlemiyordu. Engine güncel koordinatı handler’dan önce yayımlar; yalnız bu okumaya bağımlı ifadeler yenilenir. Dört köşe ve iki ekran yoğunluğu gerçek pointer girdisiyle sınanır.

**Doğrulama.** Tam kontrol seti, üç arayüzden yeniden kurma testi, dört köşede canlı web kontrolü ve iki native smoke koşusu geçti. Hız sorunu kapanmış sayılmadı.

**Şimdilik korunan tercih.** `structure.each` dört gerçek template instance’ı üretir; tek yerleşim ifadesi ve sabit köşe anahtarları için seçildi. Zorunlu bir App pratiği değildir. Dört sabit köşeyi ayrı instance olarak kurmak mevcut Layers arayüzünde daha kolay incelenebilir; görünüm paylaşımı zaten template tarafından sağlanır. Kurucu bu tur çoğaltmayı değiştirmemeyi istedi. **Durum: uygulandı; insan kontrolü bekliyor.**

## 2026-10-05 — Tasarımın pointer davranışı App seçimini etkilememeli

**Soru.** Tuval yalnız gösterim yapıyorsa tasarımın `passthrough` değeri neden frame’in seçilmesini engelliyor?

**Tanı.** `node-view` girdiyi kapatıyor; tasarımın handler’ı çalışmıyor. Fakat App’in kendi click/press filtresi kaynak node’un `passthrough` değerini okuyup seçimden çıkarıyor. Çalışma davranışının anlamı böylece düzenleme seçimine taşınıyor. 08 §9.4 madde 1 bu filtreyi tarif ederken §9.3 madde 7 tasarımın App arayüzünü etkilemeyeceğini söylüyor; çelişki var. Önceki tanı mekanizmayı açıkladı ama bu ihlali belirtmedi. **Çözüm.** Kurucunun devam talimatıyla App’in click/press filtresi kaynak `passthrough` değerini okumaktan çıkarıldı; §9.4 aynı yalıtım kuralına bağlandı. Çalışan tasarımın pointer davranışı korunur. **Durum: uygulandı; insan kontrolü bekliyor.**

## 2026-10-05 — Tutamaç ayrı template; frame tıklamasının tanısı

**İstek.** Tutamaç normal ve hover örnekleri olan bağımsız bir template olsun; seçim kenarlığı bunu instance olarak kullansın. Frame’in gövde/kenar tıklamasıyla seçilememesi yalnız tanılansın.

**Karşılığı.** `selection-handle` çizimi ve iki durumunu taşır; `selection-mark/corner` dört instance üretir. Hover ve pointer konumu tutamaç template’inin içinde okunur; örnekler `hovered` argument’ıyla normal/hover durumunu açıkça gösterir. Frame, çizgi ve tutamaçlar `passthrough: true` olduğu için App’in mevcut seçim filtresi bunları atlar; isim etiketi doğrudan kökü seçer. Dolgusuz olması neden değildir. Bu turda yalnız tanı istendi; sonraki sızıntı düzeltme talimatıyla üstteki kayıtta giderildi. **Durum: uygulandı; insan kontrolü bekliyor.**

## 2026-10-05 — İki tutamaç davranışının alanlarını tasarımcı yönetir

**Karar.** Kurucu, resize ve rotate algılama alanlarının engine sabiti olmasını reddetti; iki davranışın parametrelerle ayrı yönetilmesini istedi. `resizable.hit-size`, `rotatable.hit-size` ve `rotatable.hit-offset` tasarım değerleridir. Genişlik yoksa pointer alanı üretilmez; sıfır genişlik alanı kapatır. Ortak noktada resize önceliklidir. App seçim template’i 16 px resize, 16 px rotate ve 6 px uzaklık yazar; bu ölçüler App tasarım tercihi, engine varsayılanı değildir. Kurucu ilk denemede geçişte boşluk gördü; yalnız çapraz testin yetersiz olduğu doğrulandı. Rotate bölgesi köşenin dış çevresini kapsar; dört köşe, beş yaklaşım yönü ve iki ekran yoğunluğu test edilir. **Durum: uygulandı; insan kontrolü bekliyor.**

## 2026-10-05 — Tutamacın dışından döndürme

**İstek.** Köşe merkezinden biraz uzakta sürükleme döndürsün; davranış App seviyesinde tasarlanabilsin.

**Karşılığı.** Mevcut `manipulation.rotatable` köşe jesti ve iki boyutlu transform aktarımı genel engine özelliği olarak tamamlanır. App template’i jesti etkinleştirir; App instance’ı bildirilen açıyı belge komutuna bağlar. Engine App’i tanımaz. Kurucu tutamaçların biraz küçültülmesini istedi. App tasarımında ölçü 10 fiziksel px olarak ayarlandı; kamera ve Thing ölçeği bu ölçüyü büyütmez. **Durum: uygulandı; insan kontrolü bekliyor.**

## 2026-10-05 — Tuvaldeki isim etiketinden seçim

**İstek.** Thing üstündeki ada tıklamak ilgili kökü seçsin; isim yalnız kök seçiliyken seçim kenarlığıyla aynı renkte olsun. Davranış App seviyesinde tasarlansın.

**Karşılığı.** `example-name` template’i sıradan click ile `press` üretir; App instance’ı etiketin bağlı olduğu örnek kökünü seçer. Seçili kökün adı mevcut seçim mavisini, diğer adlar mevcut griyi kullanır. Engine değişmez. **Durum: uygulandı; insan kontrolü bekliyor.**

## 2026-10-05 — Genel boyutlandırma ve oran kilidi

**İstek.** Yeniden boyutlandırma sağ panel property'leriyle kurulabilsin; oran kilitliyse orantılı, değilse serbest olsun. Children mevcut layout kurallarını izlesin. Seçim köşelerindeki küçük kutucuklar ve davranışları App'in kendi tasarımında tanımlansın; App backend'i veya ayrı auto-layout özelliği eklenmesin.

**Karşılığı.** Mevcut `manipulation.resizable` engine desteği tamamlandı; yeni boolean `lock-aspect-ratio` ölçülen başlangıç oranını korur. `geometry.size.aspect-ratio`'nun numeric fit türetmesi korunur. App seçim template'i görünür tutamaçları çizer; boyut komutları children'ı yeniden yazmaz. [Teknik sınır](decisions/thing-resizing.md). **Durum: uygulandı; yeni insan adımları kabul bekliyor.** Otomatik doğrulama insan kabulü sayılmaz.

## 2026-10-04 — Thing sürükleme genel Desen özelliği olmalı

**İstek.** Sağ paneldeki property'lerle sürükleme davranışı tasarlanabilsin. App'e özel backend yapılmasın; gereken eksik genel engine desteği tamamlansın. App'in sonsuz tuvalinde Thing'e basınca seçim başlasın, önceden seçmek gerekmesin ve bırakınca seçim kalsın.

**Karşılığı.** Genel `manipulation.movable` olayları ve App'in kendi `.dsn` tasarımındaki belge komutları kullanılır. Engine Thing konumunu kendisi değiştirmez. Page kökü, iç Thing ve template sunumu kendi veri modellerinde taşınır; iptal başlangıç belgesini korur. [Sınır ve gerekçe](decisions/thing-movement.md). **Durum: kapandı (uygulama).** Tam kapı ve native pencere smoke testi geçti; canlı web sürükleme doğrulandı. macOS canlı sürükleme ve yeni insan adımları kabul bekler. Otomatik test ve canlı kontrol insan kabulü sayılmaz.

## 2026-10-04 — Desen App ve genel sistemlerin kaynak ayrımı

**İstek.** Playground/editör bundan sonra Desen App, kısaca app olarak anılsın. Tasarımcıya verilecek ürün ile mimarinin kanıt uygulaması aynıdır. Aynı kök içinde App’in kodları genel engine/geliştirici ve ticari sistemlerin kodlarıyla karışmasın; açılışta kendi taşınan paketini açmaya devam etsin.

**Karşılığı.** Paket, ürün belgeleri, başlatıcılar ve App testleri `app/` alanındadır; genel sistemler `crates/`, `docs/`, `tools/`, `scripts/` ve `apps/trials/` altında kalır. Native App test beklentileri yalnız geliştirme test derlemesine girer. [Kaynak sınırı](decisions/app-source-boundary.md) aynı Git geçmişini ve mevcut paket kimliklerini korur; ayrı Git/lisans kararı verilmiş sayılmaz. Tam kapı, kendini kurma ve native pencere testleri geçti. Bu taşıma yeni görünüm/davranış veya insan kabulü eklemez.

## 2026-10-04 — Tasarım ekranı kendi ölçüsünü taşımalı

**Karar.** Kurucu, sonsuz tuvaldeki ekranın cihaz veya görünür canvas boyutunu kullanmasını hata olarak tanımladı. Boyut Screen Thing'ine atanır; Screen root'ta `fill` engine tarafından reddedilir ve seçenek olarak sunulmaz. Playground tasarım örnekleri için 1440×900 px seçildi. Child Thing'lerin parent'larını doldurması korunur.

**Belge düzeltmeleri.** Playground ana ürünün gelişen sürümüdür; mevcut dropdown anlatılır. Henüz editörde kaydetme yoktur, kaynak arşiv önbelleği tasarım kaydı değildir. Bütün UI/ajan kontrolleri 8000'de yürür. Tam tasarımı aynı editör içinde adım adım kurma hedefi sürer; bütün olası devamları hesaplama talebi kurucuya ait değildir.

**Doğrulama.** Pencere/camera değişimi ve root'un kendi ölçüsünü değiştirme regresyonları geçti; Screen checker, seçenek ve runtime kontrolleri aynı kuralı izliyor. Tam kapı ve üç arayüzden yeniden kurma testi geçti. Canlı web menüsünde `fill` sunulmuyor. Yeni insan adımları kabul bekler; ayrı R7205 kaydı açık kalır.

## 2026-10-04 — Aynı ürünün gelişimi ve kendini kurma kanıtı

**İstek.** Playground ana ürünün gelişen tasarımıdır. Bugünkü sınırlı imkânlar ve zor property girişi hata sayılmadan, vizyonla çatışan ve ajanları yanlış yönlendiren noktalar incelensin; güncel editörün kendi arayüzünden kurulabildiği doğrulansın.

**Bulgu.** Güncel tasarımdan üretilen tam UI yeniden kurma testi tekrar geçti (233,65 s); dropdown, renk örneği ve accordion da kuruluyor. Davranışlar bugün ham Desen ifadeleriyle giriliyor; bu test yardımsız insan kullanımının kabulü değildir. İnceleme sırasında Screen çizimi gerçek canvas kutusunu viewport sayıyordu; pencere değişince örnek de boyut değiştiriyordu. Bu yanlış kural sonraki “Tasarım ekranı kendi ölçüsünü taşımalı” kararıyla düzeltildi. Sürüm 1'deki “gerçek bir ürün tasarlamak değil” cümlesi, eski dropdown kapsamı ve sürüm 2'de kayıt/port talimatları güncel ürün tanımıyla birlikte okununca yanıltıcı. İnceleme tek başına uygulamayı değiştirmedi; sonraki açık kurucu talimatıyla ekran bağımlılığı ve bu eski belge cümleleri düzeltildi.

## 2026-10-04 — Property-row tuvalinde zoom ve R7205

**İstek.** Web’de `property-row` template’i açıkken zoom sırasında çıkan yerleşim uyarısının kaynağı düzeltilsin. macOS aynı engine uyarılarını log’da bildirir.

**Bulgu.** Kendi yerel kutusu gereksiz viewport dönüşümünden geçirilince zoom 0,1 altında 320 px, 319,99999999999994 px okunuyordu. Bu ölçüyü yeniden kullanan sıradan bir `.dsn` tasarımı her karede R7205 üretiyordu. Engine kendi yerel bounds/content ölçüsünü tam döndürecek şekilde düzeltildi; eksik Thing ve tekil dönüşüm kontrolleri korundu. Uyarı ve üç pass sınırı değiştirilmedi. Canlı `property-row` olayının aynı nedenden kaynaklandığı henüz kesinleşmedi. Daha sonraki web kontrolünde Playground Screen seçiliyken Properties paneli kaydırıldığında dört R7205 uyarısı yeniden görüldü; mesaj sayısı durdu. Kaynağı henüz doğrulanmadı; bu uyarı kapandı sayılmadı.

## 2026-10-04 — Properties ana parentleri accordion olsun

**İstek.** Ana parentler kapalı gelsin; içindeki parametrelerden en az biri atanmışsa o parent açık gelsin. Tasarım ve davranış Desen template’iyle, backend geliştirmeden kurulsun.

**Karşılığı.** `property-group` template’i bütün satırları parentlerine göre toplar; ataması olan grubun başlangıç state’i açıktır. Elle açıp kapatma aynı Thing’te korunur; seçim değişince atamalar yeniden okunur. Kapalı satırlar mevcut visibility kuralıyla taslaklarını korur. `closed/open` örnekleri kendi çalışma alanındadır. İnsan kontrolü ayrı kabul bekler.

## 2026-10-04 — Seçim neden görünmüyor; renk önizlemesi tasarımın içinde mi?

**İstek.** Seçilen değer input’ta hemen görünsün; seçenekler hover rengi alsın. Renk önizlemesi editörün içinde kurulabilsin ve kendi tasarımında görülebilsin.

**Karşılığı.** İlk karede eski metni tutan genel çizim önbelleği düzeltildi; odak değiştiren bir çözüm eklenmedi. Hover sıradan property ifadesidir. Önizleme zaten `property-row/field/swatch` Thing’idir, ancak tür bilgisi eksik örneklerde çizilmiyordu. `color`, `color-empty` ve `options-hover` örnekleri eklendi. Aynı tasarım mevcut property input’larından kurulabilir; ifadeleri seçerek kurma henüz yapılmış sayılmaz. İnsan kabulü ayrı listededir.

## 2026-10-03 — Property girişlerinin seçilebilir olması

**İstek.** Bütün property’leri boolean, seçenek, sayı/birim, renk ve diğer girişler olarak parent/child sırasıyla belirle; uygun alanları editörün kendi `.dsn` tasarımında seçilebilir yap. Hiçbir property kaldırılmasın; uygun biçimi henüz olmayanlar mevcut input’ta kalsın.

**Karşılığı.** [Katalog](../apps/desen-app/docs/property-controls.md) şemadan üretilir. `property-row` template’i boolean ve sonlu değerleri açılır listeden yazabilir; sayı/birim ve renk girişi ipucu taşır. İfade ve bileşik değer girişi korunur. `value-controls` yalnız giriş bilgisi okur; seçimi mevcut checker ve `run-command` yazar. İnsan denemesi ayrı listededir; otomatik test geçmesi kurucunun kabulü sayılmaz.

## 2026-10-03 — Playground sürümleri ve boş çalışma alanı

**İstek.** Playground sürüm 1 ve sürüm 2 aynı editörün ardışık sürümleridir. Yeni çalışma alanı, tasarımcı Thing ekleyene kadar boş olmalıdır.

**Karşılığı.** `create(page)` yalnız Page belgesi oluşturur; `add` gerçek Thing ekler. Template’ler bağımsız kalır. Ayrımın nedeni [karar belgesinde](decisions/page-workspaces.md), uygulanan kapsam [sürüm 1](../apps/desen-app/docs/version-1.md) belgesindedir. İnsan denemesi yeni ve ayrı işaretlerle bekler.

## 2026-09-29 — Araç çubuğundaki Delete düğmesi nereden çıktı?

**Soru.** Toolbar'a Add ve Select'in yanına bir Delete düğmesi geldi; neden?

**Açığa çıkardığı.**
- Düğme Playground sürüm 1 planının 3. aşamasındandı: editörü boş bir projeden sadece arayüzle kurmak için bir thing'i silebilmek gerekiyor (08 §8.3 `delete`). Yerleşimi kurucuya ayrıca gösterilmemişti.
- Figma'da seçili şey Delete ya da Backspace tuşuyla silinir. Bunun için motora, her tasarımın kullanabileceği genel klavye kısayolları gerekir; bu engine'de henüz yok.

**Durum.** Karara bağlandı: Playground sürüm 1'de düğme kalır ([playground-v1.md](../apps/desen-app/docs/version-1.md), Toolbar). Sezgisel arayüz aşamasında silme Delete/Backspace tuşuna taşınır.

## 2026-09-28 — Varsayılan bir ekran boyutu mimariye aykırı değil mi?

**Soru.** Canvas'ta ve macOS penceresinde 1280×800 gibi sabit bir ekran boyutu var. Çalışan bir tasarım açıldığı ekrana göre doğal davranmamalı mı; kök ekranın boyutu kendi özelliklerinden gelmiyor mu?

**Açığa çıkardığı.**
- Kurucu haklıydı. Çalışırken zaten öyleydi; uydurma değer canvas'a (önizleme ortamı) ve macOS penceresinin ilk açılışına girmişti. Spec'teki bir varsayılan tasarım kuralı sanılmıştı ([lessons.md](lessons.md)).
- Doğru kural 08'de gömülü paketler için zaten vardı: bir tasarım, onu gösteren kutuyu kendi ekranı sayar.

**Durum.** Kapandı. `fill` bir kök canvas'ın iç kutusunu sıradan scroller kuralıyla dolduruyor; çizilen ekran bu ölçüyü genel `geometry.space.content` okumasıyla alıyor; kutunun güvenli alanı yok. macOS penceresi açıldığı ekranın kullanılabilir alanıyla açılıyor. 1280×800 sadece ekranı olmayan koşularda (testler) kaldı.

**Güncel kural.** Yukarıdaki canvas ölçüsüne bağlama yaklaşımı 4 Ekim kararıyla geçersizdir; tasarım ekranı kendi boyutunu taşır ([08](language/08-document-editor.md) §9.3).

## 2026-09-28 — Desen arayüzü Desen editöründe kurulabiliyor mu?

**Soru.** Tasarımcı (ya da bir ajan) editörü açıp Desen'in kendi arayüzünü kurabilmeli. Bugün girinti gibi davranışlar formül yazmayı gerektiriyor; `tool-button`'un aktif hâli ya da `property-row`'un hata hâli template sayfasında görünmüyor. Bu vizyondan sapma değil mi?

**Açığa çıkardığı.**
- Kanıt, arayüzü `.dsn` kodu yazıp editörde göstermekle karşılanıyordu. Gerçek ölçüt, arayüzün editörün içinden kurulabilmesidir (#16).
- Tasarımcı formül yazmaz; değerleri, state'i ve olayları seçerek kurar (Playground sürüm 2 B iddiası). Bunu sağlayacak değer kurucu B1b'dir.
- Template'ler durumlarını ve çeşitlerini gösteremiyor: 03 §6 tek bir `structure.example` tanır ve o sadece parametre verir. İç state'ler (hata) ve etkileşim hâlleri (hover, odak) gösterilemez.
- Öneri: template isimli örneklerden oluşan bir liste tanımlar; her örnek parametre değerleri, iç state değerleri ve etkileşim hâlleri verir; template sayfası hepsini isimleriyle yan yana çizer (Figma varyantları gibi). `expand`'in scope'u bunları zaten alır (arguments, states, forced).
- Önerilen sıra: bellekte düzenleme (E1, sürüyor) → `create` (sayfa ve template) → template örnekleri → B1b. Kabul testi: bir ajan editörün kendi ekranını dosyalara dokunmadan, sadece komutlar ve seçeneklerle yeniden kurar.

**Durum.** Uygulanıyor; kalanlar kurucuyla yapılacak: canlı ajan koşusu, insan kısa koşusu ve görsel gözden geçirme. Soru Playground sürüm 1'in iki başarı ölçütü oldu ([playground-v1.md](../apps/desen-app/docs/version-1.md), Başarı ölçütü).
Değerler Desen metni olarak yazılıyor; seçerek kurma (B1b) Playground sürüm 2'de.
- (b) Template'ler isimli örneklerini yan yana gösteriyor, seçim çerçevesi bir template, Layers template'leri adlandırıyor ve çizilmeyeni soluk gösteriyor. Görsel liste [playground-v1-human-run.md](../apps/desen-app/docs/human-run.md)'dedir.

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

**Durum.** Açık; Playground sürüm 2, mobil shell'ler ve GPU renderer'dan sonra.

## 2026-09-28 — Ekranı taşıyan bir editör çerçevesi olabilir mi?

**Soru.** Canvas'ta ekranın etrafına editörün kendi çerçevesi mi konmalı, yoksa ekranı taşıyan kutu tasarımcının eklediği bir thing mi olmalı?

**Açığa çıkardığı.**
- Editöre ait bir çerçeve (kenarlığı ve dolgusuyla) tasarımcının ekranını editörün bir kavramıyla sarar; #1'e ve "editörde özel thing yok" ilkesine aykırıdır. Ekran, tasarımcının kök thing'idir; görünen sınırı kökün kendi görünüşüdür.
- Ardından önerdiğim görünmez "önizleme penceresi" de aynı hataydı. Canvas'ta sadece tasarımcının thing'leri vardır: kök doğrudan canvas'a çizilir, seçilir, özellikleri görünür; ileride taşınır. Kökün `fill` boyutu penceresini doldurur ve canvas'ta pencere canvas'ın content box'ıdır; editor aynı kutuyu `expand`'e viewport olarak verir (08 §9.3 madde 6). Uydurma bir ekran boyutu yoktur ve etrafına kutu konmaz.
- Kurucunun modeli: tasarımcı canvas'ta bir thing ekler ve ayarından onu kök ekran yapar. Bu dilin dosya modeline uyar: bir screen, kök thing'i ekran olan bir dosyadır ve onu editörün `create` komutu yazar (08 §8.3). "Bu thing'i ekran yap", düzenleme aşamasında bu komutun arayüzü olabilir.
- Açık bir model sorusu: kurucu ekranın yanına deneme tasarımları koymak istiyor. Bugün bir screen dosyasında tek bir kök vardır (02); bir sayfanın birden çok üst düzey thing taşıyabilmesi dil ve belge modelinde bir karardır.

**Durum.** Çalışma alanı ayrımı 2026-10-03 isteğiyle uygulandı: Page boş veya çok köklüdür; screen rolü tasarımcının Thing’e verdiği `structure.screen` satırıdır. Yukarıdaki açıklamalar önceki modelin kaydıdır. Güncel kural: [Page ile Thing ayrımı](decisions/page-workspaces.md).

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
- Repoya kaynak klasörü girer: güncel varsayılan düzen repo kökündeki `desen.package/` ve kardeşi `bindings.json` ([flows.md](flows.md) §2). Desen'in PR'larında tasarımın değişikliği böylece okunur bir metin farkı olur; arşiv git'te ikili bir dosya olurdu.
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
- **Gerçek olan:** girdi, hesaplama, yerleşim, metin ve piksel tek bir motorda, tek bir akışta; sadece değişen hesaplanıyor. Belirlenimlilik yüzünden yerleşim kayması ya da yarım kare yok; iki platformda pikseller baytı baytına aynı.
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

**Durum.** Kapandı. Tuzağın mimari çözümü [performance.md](performance.md) yol haritasında.

## 2026-09-27 — 57 ms'lik kare mimaride çözülmesi gereken bir sorun mu?

**Soru.** Seçim karesinin yavaş olması, Trendyol ve Amazon gibi müşterileri hedeflememize engel mi?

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

**Durum.** Uygulanıyor. Yol haritasının 1. adımından sonra 10.000 öğede kaydırma hâlâ O(N) ve sonraki adımları bekliyor.

## 2026-10-20 — iOS shell neden uzadı, ne kadar kaldı?

**Soru.** “Ne kadar kaldı bu işin bitmesine, iOS shell işi neden bu kadar uzun sürdü?”

**Durum: kapandı — 21 Ekim.** Native geliştirme kabulü, gerçek yayın/güncelleme zinciri ve son main/uzak Git/VPS teslimi tamamlandı. Kurucu fiziksel seçim/menü ve gerçek Romaji aday seçimini kabul etti. Çevrimdışı Current açılışı doğrulandı; fiziksel bozuk-Current/LastGood dalı ayrıca ölçülmüş sayılmaz. CJK/renkli emoji çizimi ve ticari mobil GPU önkoşulu açık sınırdır.

**Yönetim.** Codex denetimi fazla parçaladı; tek yayın yanıtının gövdesini önceden doğrulamaması da eksik outputs kanıtı ve ek hazırlık doğurdu. Geçmiş başarılı kontroller tekrarlanmadan mevcut somut R2 paketi tamamlanacak; eksik kanıtlar tamamlandı sayılmayacak. Süre tahmini garanti değildir.

## 2026-10-21 — Onay döngüsü neden işi uzattı?

**Soru.** Kurucu işin uzamasını ve Claude’un sürekli manuel onay beklemesini sordu.

**Karar.** Önceki genel bypass yasağını bu oturum için açıkça değiştirdi; “bypass moduna al” isteğiyle doğru Claude oturumunda Bypass permissions seçildi. Yayın/push/npm, indirme/kurulum, sudo ve yeni hesap/yetki onayları aynı kaldı. Küçük rutin komutları gereğinden fazla parçalama yönetim hatasıdır.

**Durum: kapandı — 21 Ekim.** Genel düzeltmeler ve taban regresyonları tamamlandı; kurucu fiziksel seçim/menü akışını kabul etti. Son kaynak main/uzak Git ve VPS'ye teslim edildi. Yeni test veya yardımcı betik kampanyası başlatılmaz.



## 30 Ekim 2026 — Native trackpad swipe eşiği

Mac’in `swipeWithEvent:` olayı yalnız sistemin tanıdığı yönü ve konumu bildirir; SWIPE’ın 30 screen px ve 300 screen px/s ölçümünü açmaz. Kurucu 30 Ekim’de gerçek Mac OS swipe’ının ayrı sistem girdisi olarak kabulünü onayladı. Ham touch’ın SWIPE mesafe/hız sabitleri korunur. [06 §5.10](language/06-behavior.md#510-diğer-pointer-inputu) ve [07 §17](language/07-runtime.md#17-engine-sabitleri) bu ayrımı taşıyacak; uygulama, test ve platform kabulü ayrıca doğrulanır.


## 30 Ekim 2026 — Seçili metinden sürükleme başlangıcı

M2 seçili metni sürüklemeyi ister; I3 ve TX13 basışta seçimi siler. Kurucu 30 Ekim’de seçimin içindeki basışta seçimi korumayı; sürüklemede seçili metni taşımayı ve yalnız tıklayıp bırakınca normal caret yerleştirmeyi onayladı. Touch’ın mevcut lift kuralı korunur. I3/TX13 ve M2 aynı davranışa bağlanacak; bu karar tek başına uygulanmışlık veya test kabulü değildir.


## 30 Ekim 2026 — Basış sonrası sürükleme verisi

Kurucu, metin/dosya ve effect verisinin gerçek basış işlemi tamamlandığında sabitlenmesini; uygulama içi ve dışı sürüklemenin aynı snapshot’ı kullanmasını onayladı. SLOP/lift gerçek claim başlangıcını belirlemeye devam eder; payload orada yeniden seçilmez. Prevent, iptal, canlı owner/file yetkisi ve sequence sınırları korunacak. Uygulama ve trusted native/browser aktarımı ayrıca doğrulanır.

## 30 Ekim 2026 — Sekiz açığın teslim sınırı

Kurucu, sekiz açığın günler sürmesini ve yeni işlere sapılıp sapılmadığını sordu; işi durdurmadan, geri almadan ve vizyonu bozmadan bitirmemizi istedi. Kapsam özgün A1–A8’dir; yeni ürün başlığı açılmaz. Ortak native uygulama, aynı testli kaynak, yeni SDK, App’in genel API ile gerçek Save/Publish/pull teslimi ve son kapılar ayrı doğrulanır. Codex’in ilk süre tahmini ve başlık düzeyindeki kapanış planı yetersizdi; dar test ilerlemesi bütün görevin bitişi diye sunulmaz. Güncel madde durumu [kapsam tablosunda](engine-scope.md#özgün-a1a8-çalışma-kaynağı-ve-teslim-sınırı) tutulur.


## 30 Ekim 2026 — Web dış sürüklemesinde kaynak ve preview rezervasyonu

Worker, tarayıcının senkron `dragstart` callback’ine yetişmeyebilir. Mevcut onay payload/effect içindir. Gerçek basıştaki kaynak ve gerçek raster preview piksellerini aynı sequence için sabitlemek; sonraki hareketle başka kaynak/görüntü seçmemek ayrıca soruldu. İşlenmiş iptal/kapanış geçerlidir; henüz işlenmemiş değişiklik host tarafından bilinemez. Alternatif, eşzamanlı web motorunun performans/mimari etkisini değerlendirmektir.

**Durum: onaylandı, uygulanıyor.** Kurucu “Basıştaki öğeyi ve resmi sabitle” seçeneğini kabul etti. Aynı gerçek basışın kaynak sahibi ve gerçek raster preview pikselleri ayrılır; hareket sırasındaki görünüş/draggable ayarı aynı hareketin kaynağını yeniden seçmez. İşlenmiş iptal/kapanış ve gerçek file/sequence/owner yetkisi korunur. Varsayılan Worker mimarisi değişmez. Üretici ve gerçek browser aktarımı henüz doğrulanmadı.

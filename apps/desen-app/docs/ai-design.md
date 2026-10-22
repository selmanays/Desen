---
type: implementation
status: current
scope: desen-app
work: open
---

# AI ile tasarım

22 Ekim taşımasında mevcut App hesap projesi genel kontrollerle düzenlendi; gerçek Save `r0000000000001797`, yeni oturumda yeniden açma ve Publish `desen/playground@0.2.0` geçti. Yayın manifest'i ayrıca Save ile `r0000000000001798` oldu. Normal check/register/pull sonrası tüketici 51 yayımlanmış dosyayla byte eşit; 27 action binding'inin hash'i değişmedi, designer history tüketiciye girmedi. Yayın archive SHA-256: `0198668f2392ec6d9fe765b34bcdbd21168d8796bdec3352b97716bc1c1cb0e7`. Portföy taşıma kanıtındaki `after-source-receipt.json` ve `normal-pull-receipt.json` bu sonucu kaydeder; önceki 1397 history metadata kaydı ve yayın hedefleri korunmuştur. Önceki kayıtlı r1397’nin 37 kaynak dosyası ayrıca önce/sonra byte eşit doğrulandı; bütün eski revision/object kaynaklarının anlamsal zincir denetimi yapılmış sayılmaz.

Gerçek authoring/Save/Publish uyumlu primary `0.1` araçlarıyla yapıldı. Ayrı olarak SDK `0.2.0` yeni pin'den kuruldu ve bootstrap verify geçti (source `6c87ff8c…`, installed `cef6208f…`); 51 dosyalı [aday](../artifacts/ai-design-migration/README.md) ve 27 binding yeni CLI `0.2.0` ile [sıfır diagnostic](../artifacts/ai-design-migration/proposal-check/result.json) verdi. Yeni SDK ile ayrı AI UI koşusu 13/13, kendi tam App kapısı üçüncü koşusunda 347 Rust testiyle geçti (10 ignored, hata yok, check: ok). [App’e ait kabul manifesti](../artifacts/ai-design-migration/acceptance/manifest.json) logları, 155 kaynak kimliğini ve test programlarını korur. Bunlar normal ürün runtime’ı veya canlı sağlayıcı kabulü değildir. Adayın `0.1.1` manifest'i tarihli hazırlık girdisi olarak korunur; normal pull ile gelen tüketici `0.2.0`'dır.

Normal panic=abort ürün derlemesi tamamlandı; aynı App 8000’de çalışıyor. [HTTP makbuzu](../artifacts/ai-design-migration/normal-runtime-http.json) 51 yayımlanmış dosya ve 27 binding eşliğini, ayrı portföy koşusu 46 public HTTP kontrolünü doğrular. Bunlar tarayıcı, model veya insan kabulü değildir.

22 Ekim son gerçek denemede kullanıcı Desen yazarlık oturumunu yeniledi; mevcut ChatGPT/Claude bağlantıları ve gerçek katalogları kullanıldı. Aynı mobil login istemi, hesap projesine yazmayan boş private Session ile iki sağlayıcıya birer kez gönderildi. GPT-6.1-sol 5,327 saniyede HTTP200 / unexpected-content-type verdi; parse edilmiş medya türü boştu, model ilerlemesi başlamadı. Bu, başlığın gerçekten yokluğu veya auth/kota nedeni için yeterli kanıt değildir. Claude Sonnet 281,722 saniyede invalid-proposal verdi; süre aşımı olmadı, doğrulanmış tasarım oluşmadı. İki iş release ve editor close ile temizlendi; App Apply/Save yapılmadı ([güncel pilot](../artifacts/ai-design-migration/live-guided-providers-1/result.json)). Etkin kaynak, SDK rehberini ve sınırları korunmuş çift yönlü iletişim düzeltmesini içerir ([pilot runtime’ı](../artifacts/ai-design-migration/provider-failures/guidance/runtime/activation.json)). Sonraki güvenli ret tanısı paketi de normal panic=abort backend olarak aynı 8000’de etkinleştirildi; altı komut ve üç HTML girişinin HTTP200 eşliği doğrulandı ([etkinleştirme](../artifacts/ai-design-migration/provider-failures/diagnostics-activation-1/activation.json)). Bu açılış sonrası yazarlık oturumu gerçek 401 verdi; yeni giriş bekleniyor ([oturum kontrolü](../artifacts/ai-design-migration/live-catalog-diagnostics-backend/result.json)). Bu paketle yeni model denemesi henüz yapılmadı.

Önceki Claude authentication_failed / HTTP401 sonrasında kullanıcı sağlayıcı bağlantısını yenilemişti; araçsız yanıt ve gerçek Desen MCP yetenek çağrısı başarılıdır. Güncel üretim rehberiyle ayrı 300 saniyelik private CLI izi 33 çağrı/33 tamamen yazılmış yanıt, 29 başarılı yanıt ve iki kabul edilmiş apply gösterdi; model süre içinde Completed vermedi. Son kaynak/runnable ve Rust proposal replay doğrulanamadı. Bu iz önceki App invalid-proposal nedenini açıklamaz ([pinli iz](../artifacts/ai-design-migration/provider-failures/claude-production-guidance-trace-1/manifest.json)). Eski 301,7 saniyelik App timeout, 59 saniyelik keşif izleri ve güncel invalid-proposal ayrı kanıtlardır; canlı başarılı öneri ve insan kabulü bekler.

Yetkili yerel authoring oturumu normal App hesabını kullanır. [Yerel giriş yardımcısı](../artifacts/ai-design-migration/authoring-login.py) kullanıcının kendi Terminal'inde görünmez parola girişiyle 8000 App API'sine bağlanır; seçilen projeye erişim doğrulanmadan private jar'ı değiştirmez. Tarayıcı girişi ayrı oturumdur; parola veya tarayıcı cookie'si sohbete alınmaz.

## Sıradan App arayüzü

Hesapla girişten sonra New project, kayıtlı proje veya kaynak importu ile açılan editörde AI design bulunur. Try demo aynı editörün AI ve hesap işlemleri kapalı kullanımını açar. Panel ve bütün auth/generation davranışları ordinary Desen state, event ve contract action'larıdır; engine veya shell App'i tanımaz.

Sign in with ChatGPT/Claude gerçek backend girişini başlatır. Continue in browser yalnız sağlayıcının gerçek HTTPS URL'si varsa ve kullanıcı bastığında açılır. Claude'un resmi yerel akışı tarayıcıyı kendisi açabilir; URL yokken bu düğme üretilmez. Check connection giriş durumunu sorgular. Token, parola veya callback sırrı belgeye, model prompt'una ya da binding dosyasına girmez. Sağlayıcı hazırlığı bağlı hesap demek değildir; [sağlayıcı kapsamı](ai-providers.md) erişim ve izin sınırlarını taşır.

Bağlanınca gerçek hesap/model kataloğu yenilenir. 1. Account satırları gerçek etiketi ChatGPT/Claude önekiyle gösterir; 2. Model ayrı seçilir. Varsayılan hesap veya model seçilmez. Hesap değişince model temizlenir; boş katalog ve hatalar gerçek yanıtları gösterir. Kota veya kullanılabilir model uydurulmaz. Prompt yanındaki açıklama eksik seçimi, giriş beklemesini ve devam eden işlemi görünür kılar.

Explicit Cancel sign-in kendi yanıtını bekler. Başarıdan önce iptal edildi denmez. Callback önce bağlandıysa backend 409 dönebilir; arayüz iptalin doğrulanamadığını söyler ve gerçek hesap listesini yeniler. Panel kapanışı/proje değişimi/çıkış temizliği geç gelen yanıtları kabul etmez. Disconnect mevcut generation bağlamını kapatır; uzak revoke doğrulanmadıysa bunu açıkça bildirir.

## Generation ve Apply

Generate proposal seçili gerçek hesap/model, prompt, canonical dosyalar, page, seçim ve o anki revision'ı yakalar. Önce sunucunun editor bağlamı açılır; gerçek kimlik gelmeden start gönderilmez. Yenileme zamanı sunucu grant'ının yarısından mutlak olarak hesaplanır; start yanıtını beklerken de ayrı handle ile yenilenir.

Queued/running iş iki saniyede bir mevcut revision ile sorgulanır. Açık bir status handle varken yenisi gönderilmez; bitişte, panel kapanışında veya editörden ayrılınca durur. Refresh status elle de kullanılabilir. Geç yanıt yalnız mevcut editor bağlamına aitse kabul edilir; kapanış teyidi kaybolursa backend lease süresi temizliği sınırlar.

Üretim ayrı öneridir; belgeyi değiştirmez. Apply canonical dosyalar, page, seçim, revision ve editor kimliğini yeniden denetler. Edit/Undo ile aynı görünen kaynağa dönmek veya sürükleme/resize/rotate sürmesi eski öneriyi geçerli yapmaz. Typed source girdileri genel parser'dan geçer; ordinary komutlar atomik run-commands ile denetlenir. Kabul edilen öneri tek document history adımıdır; Undo önceki belgeyi geri getirir. Hesap Save ve kalıcı history ayrı gerçek işlemlerdir.

## Binding ve teslim

13 AI action: providers, connections, auth-start/status/cancel, disconnect, editor-open/renew/close, start/status/cancel/release. Ayrı backend/binding eşlemesi App'e aittir; gerçek host izinleri üretimden önce tekrar doğrulanır. AI hata eşlemesi 400/409, 401, 403, 404, 413, 429 ve 502/503/504'ü kapsar; bağlantı hatası sahte hesap veya model üretmez.

Mevcut ExportLink ve system.file.save(url:...) indirmesi, native/iOS yayın hedefleri ve bütün eski kaynaklar korunur. Öneri tüketici klasörüne elle yazılmaz. Genel authoring kontrolleriyle mevcut hesap projesine uygulanır; Save makbuzu ve fresh reopen eşitliği doğrulanır. Sonra [gerçek Publish ve normal pull](publishing.md) kullanılır. Yeni SDK gerekiyorsa yeni pin kurulur; kurulu SDK düzenlenmez. Designer history tüketiciye taşınmaz veya elle birleştirilmez.

## Kanıt sınırı

[AI UI testleri](../tests/acceptance/tests/app_web/ai.rs) App'e ait scratch backend ve açık test transport'u kullanır: auth gesture/cancel yarışı, gerçek katalog seçimi, lease/start kapanışı, canonical Apply/Save/tek Undo, status yenilemede overlap/late response koruması. Ortak [Cloud fixture](../tests/acceptance/tests/support/cloud.rs) gerçek App HTTP handler'ına gider; URL download desteği korunur. Test varlıkları App'in kendi fixtures alanındadır; framework App testlerini import etmez.

Bu taşıma için CLI/package/binding ve SDK bütünlük kontrolü ile gerçek Save/fresh reopen/Publish/register/pull tamamlandı; [dar Python yapılandırma kabulü](ai-providers.md#22-ekim-yapılandırma-kabulü) ayrı kayıttadır. İlk App kapısında eksik ortak PackageFiles helper’ı App içinde paylaşıldı; ikinci koşuda kalan eski şablon/layer/handler beklentileri ve expression fixture başlangıçları gerçek authored kaynakla eşleştirildi. Hiçbir assertion veya kapsam kaldırılmadı. Tam kapının üçüncü koşusunda model 39/39, script 14/14, source 6/6 ve web 156/156 geçti; assertion veya bütçe gevşetilmedi. Ayrı 13 AI UI testi yeni kaynakta geçti, exact taban 37 dosyayla aynı binary’de 13 amaçlanan assertion hatası verdi. Bir Python taban hatası ve 84 backend tanımı için ortak API-yokluğu derleme kanıtı ayrıca vardır; sonuncusu exact base App kaynağını güncel SDK bağımlılıklarıyla derler, 84 runtime hatası sayılmaz. Tarihli eski kanıt yeni workspace kabulüne dönüşmez. Gerçek ChatGPT/Claude hesabı, iki model, uzak kota/revoke, native pencere ve ticari/cloud uygunluk ayrı [insan kabulünde](human-run.md) bekler. Genel typed builder'ın tamamı veya Cursor desteği uygulanmış sayılmaz.

---
type: implementation
status: current
scope: desen-app
---

# AI hesapları ve tasarım işleri

AI backend'i bu App'in [src/ai/](../src/ai/) alanındadır; genel authoring API kilitli SDK'dan gelir. Engine, CLI ve SDK ürünlerine sağlayıcı/auth bağımlılığı eklenmez. Yeni SDK pin'i ve App Cargo kilidinin [bağımlılık eşliği](decisions/ai-auth-dependencies.md) doğrulandı; yeni App kapısı 347 Rust testiyle check: ok verdi. Önceki dalın testleri bu kaynak için sonuç değildir. Arayüz ve gerçek Save/Publish/pull durumu [ayrı nottadır](ai-design.md). Yeni kaynak SDK pininin [arşiv ve kurulum kararı](decisions/authoring-sdk-migration.md) ayrı kayıtlıdır.

## Açık yerel yapılandırma

Varsayılan backend bağlı hesap veya model varmış gibi davranmaz. `scripts/dev-config.py --personal-ai-owner OWNER_EMAIL --chatgpt-local --claude-code /absolute/path/claude` yalnız mevcut hesabı seçer; hesap oluşturmaz. Aynı seçenekler `DESEN_PERSONAL_AI_OWNER`, `DESEN_CHATGPT_LOCAL=1`, `DESEN_CLAUDE_CODE` ile yerel başlatıcıya verilebilir. En az bir sağlayıcı açıkça seçilmelidir; Claude yolu verilmesi programı kurmaz veya güncellemez. Bağımsız App'in mevcut storage/registry/teslim kökleri [operasyon rehberindeki](deployment.md) gibi kalır; üst checkout veya komşu uygulama aranmaz.

Bu yerel host yalnız `http://127.0.0.1:8000` ve gerçek Desen hesap kimliğiyle çalışır. Desen girişi ile sağlayıcı izni ayrı işlemlerdir. Mevcut özel `storage/ai/{chatgpt,claude}` düzeni seçili App storage kökü altında korunur; kod taşıması hesap/profil verisini taşımaz, kopyalamaz veya yeniden oluşturmaz. Dizinler özel izinlidir. Mutlak Claude config yolu değişirse macOS Keychain erişimi etkilenebilir; bu nedenle bağımsızlık gerekçesiyle profil yolu değiştirilmez. Sırlar .dsn, history, export, model context veya log'a girmez.

## Sağlayıcı sınırları

ChatGPT bağlantısı resmî Sign in with ChatGPT akışını, state/nonce/PKCE, OIDC imza/JWKS/issuer/audience kontrolünü ve izinli HTTPS uçlarını kullanır. Model kataloğu gerçek bağlantıdan okunur; Responses function tool `desen` namespace'i içindedir. İlk Responses isteği tool_choice:required ile Desen aracı ister; doğrulanmış gerçek function call sonrasındaki devamlar auto olur. Tam output_item.done öğeleri output_index sırasıyla tutulur; ancak gerçek Completed ve geçerli terminal zarfından sonra işlenir. Boş terminal liste bu tamamlanmış akıştan kurulur; dolu terminal listeyle çelişki, eksik/tekrar öğe, EOF veya failure kabul edilmez. Bütün output öğeleri stateless devamda bir kez korunur; çağrı/namespace, argüman ve mevcut toplam kaynak sınırları sürer. Bu ilk çağrı politikası kabul edilmiş apply garantisi vermez; Completed ve öneri/replay kontrolleri sürer, gizli retry veya otomatik Apply yoktur. Stateless devamda bütün önceki output öğeleri korunur. Gerçek provider kapsamı/uygunluğu veya ticari izin bu kodla verilmiş sayılmaz. [Resmî akış](https://developers.openai.com/siwc/quickstart), [namespace sınırı](https://developers.openai.com/siwc/token-sharing-open-source/preview-limitations).

Claude bağlantısı kurulu, değiştirilmemiş resmî Claude Code programının `auth login/status/logout` ve stream-json/SDK MCP protokolünü kullanır. Kendi HOME/CLAUDE_CONFIG_DIR ve çalışma dizini vardır; token dosyaları okunmaz veya başka CLI oturumundan kopyalanmaz. `claude.ai`, first-party ve API-key kaynağı taşımayan gerçek durum doğrulanır; Console/üçüncü taraf faturası sessiz fallback değildir. Model adları SDK katalog yanıtından gelir. MCP çağrıları worker'ın aynı private authoring Session'ına gider. [CLI](https://code.claude.com/docs/en/cli-reference), [resmî SDK](https://code.claude.com/docs/en/agent-sdk/custom-tools).

Bağlantı/model kullanıcı tarafından seçilir; sabit model, otomatik hesap seçimi veya uydurulmuş kota yoktur. Claude ile tek başarılı private tasarım pilotu vardır; daha sonraki timeout ve ChatGPT hataları nedeniyle güncel ürün/insan kabulü bekler ([güncel kanıt sınırı](ai-design.md#kanıt-sınırı)).

## HTTP ve iş yaşam döngüsü

`/app/v1/ai` yolları normal contract/binding eylemleridir:

| İşlem | Yol |
| --- | --- |
| Sağlayıcı/katalog | GET `/providers`, GET `/connections` |
| Bağlama | POST `/auth`, `/auth/{login}/status`, `/auth/{login}/cancel`, `/connections/{connection}/disconnect` |
| Editör lease | POST `/editors`, `/editors/{editor}/renew`, `/editors/{editor}/close` |
| Tasarım işi | POST `/designs`, `/designs/{job}/status`, `/designs/{job}/cancel`, `/designs/{job}/release` |

İşler hesap + gerçek auth oturumu + sunucunun ürettiği editor lease ile sınırlıdır. Süre, adım, süreç, katalog ve byte sınırları açıktır. Lease yenileme sona ermiş editörü diriltmez; release terminal işi bırakır. Çıkış yalnız ilgili oturumun bekleyen auth/işlerini iptal eder; diğer cihaz korunur. Sağlayıcı I/O'su proje/metadata kilidini tutmaz. Geç tamamlanma iptal edilmiş işi diriltmez.

OAuth callback yalnız dar loopback navigation kontrolünden sonra cookie olmadan state tüketir. Normal hesap yetkisi, native download grant'ları, revision kontrolü, sıkıştırılmış ZIP ve history-preserving adoption korunur. İndirme ve AI aynı oturum revokasyonunu kullanır.

AI `PackageFiles` girişi normal App decoder'ının aynı flat map veya `source`/`assets` ayrımını kullanır. Ortak entry çıkarımı, decoder'ın dosya/byte/path/base64/tekrar ve ağaç sınırlarını değiştirmez; kaynak metni ile text/file ve MIME ayrımı authoring'e korunarak geçer. Dosya yolları veya metin bu adaptasyonda yeniden normalize edilmez.

İki adapterin ortak model yönergesi kendi pinli SDK’sının yayımlanmış API rehberini ve belge identity/komut bölümlerini derleme sırasında alır; ikinci bir elle yazılmış protokol şeması tutulmaz. Model özel Session’da değişikliklerini apply eder; tasarımcının App Apply işlemi daha sonra bu öneriyi gerçek belgeye aktarır. Claude üretiminde bu rehber resmî --system-prompt alanındadır; kullanıcı mesajı yalnız prompt/revision/snapshot JSON bağlamını taşır. Katalog keşfi açık boş sistem talimatıyla çalışır; CLI varsayılan coding-agent rehberi sessizce eklenmez. Tasarımcı bağlamı argv’ye girmez; tools/permissions, oturum ve süre/byte/adım sınırları değişmez ([resmî SDK davranışı](https://raw.githubusercontent.com/anthropics/claude-agent-sdk-python/v0.1.69/src/claude_agent_sdk/_internal/transport/subprocess_cli.py), [sistem talimatı kapsamı](https://code.claude.com/docs/en/agent-sdk/modifying-system-prompts)). Bu model bağlamı engine veya CLI ürününe sağlayıcı bağımlılığı eklemez.

Claude taşıması büyük stdin yazarken stdout’u da mevcut toplam byte sınırı içinde tüketir. Tek, sınırlı writer ve her yazının teyidi çerçeve sırasını, süre/iptal kontrolünü ve süreç temizliğini korur; üretim bütçesi artırılmaz. Bu genel kilitlenme regresyonu canlı timeout’un tek nedeni olarak gösterilmez.

Worker gerçek Session üzerinden typed command trace üretir. InvalidProposal için loga sabit ret aşaması yazılır: kabul edilmiş apply yokluğu, değişmeyen kaynak, runnable ret veya replay/codec/aynı-origin uyuşmazlığı ayrılır. Ek tek satır, modelin işlediği çağrı/başarı/ret ve kabul edilmiş private transaction sayılarını sabit method/hata-kodu sınıflarıyla ayırır. Bilinmeyen değer yalnız other olur; prompt, dosya, değer, kimlik ve ham hata metni yazılmaz. Başarılı iş sessizdir; kontrol, bütçe ve Failure sonucu değişmez. Öneri `parse-value`/`parse-type` command-inputs ile atomik `run-commands`'a hazırlanır; gerçek Apply ve tek Undo normal editör işlemleridir. Aradaki kaynak/page/selection değişimi Apply'ı engeller; üç yönlü merge yoktur. Typed builder tam dil kapsamı vaat etmez.

ChatGPT yanıt biçimi tanısı her HTTP turunda sıfırlanır; araçsız Completed veya inference hatasında en çok tek satır sabit event/item/content sınıfı, refusal bayrağı, terminal output şekli ve tool_choice sınıfı yazar. Ham metin, argüman, kimlik veya bilinmeyen type değeri tutulmaz. ResourceLimit için ek sabit sınıf sse-events/stream-bytes/sse-event-bytes/other olur; toplam olay, başarısız okumada tüketilen byte dahil attempted wire, event bütçe byte’ı ve üç gerçek sınır sayısı ayrılır ([limit kanıtı](../artifacts/ai-design-migration/provider-failures/resource-limit-diagnostics/manifest.json)). Bu gözlem çağrı yürütmesini, süre/byte/adım sınırlarını veya kabul kurallarını değiştirmez ([pinli kanıt](../artifacts/ai-design-migration/provider-failures/responses-shape-diagnostics/manifest.json)).

Hatalar sabit kind ile döner. Güvenli provider code, gerçek HTTP status/request ID varsa tutulur; raw message/body tutulmaz. OpenAI HTTP200 akış dışı içerik unexpected-content-type, bozuk completed zarfı malformed-response olarak ayrılır; ikisi de doğrudan HTTP502 verir. Belgelenmiş server_error kodu korunur. Claude assistant.error alanındaki altı resmî kod sabit eşlenir; hata metni model ilerlemesi olmaz. authentication_failed yeniden sağlayıcı girişi gerektirir; Desen oturumunun sona erdiği anlamına gelmez. Bilinmeyen hata dizeleri tutulmaz. Content-Type absent/empty/invalid-text/present olarak ayrılır. Yalnız gerçekten absent başlıkta, mevcut ağ süresi ve kalan stream byte sınırı içinde toplam en çok 4096 byte ile parçalı SSE başlangıcı tanınır; okunan bütün byte'lar aynı parser'a bir kez geri verilir. İlk UTF-8 BOM atlanır, budget içinde sayılır. Açık yanlış/boş/geçersiz başlık override edilmez. Reddedilen gövdeden yalnız sabit sınıf ve tam bounded JSON içindeki mevcut allowlist kodu tutulur; kind unexpected-content-type kalır. Raw header/body veya bilinmeyen kod yazılmaz. Başlık yokluğunda içerik incelemesi [RFC 9110 §8.3](https://www.rfc-editor.org/rfc/rfc9110.html#section-8.3), ilk BOM ayrıştırması [WHATWG SSE](https://html.spec.whatwg.org/multipage/server-sent-events.html#interpreting-an-event-stream) ile uyumludur. Başarı hâlâ gerçek response.completed, namespace/tool ve proposal kontrollerini gerektirir. Yerel süre sınırı `timeout` (doğrudan HTTP504), auth bitişi `reauthentication`, incomplete ve gerçek EOF farklıdır. Timeout otomatik yeniden model çağrısı veya faturalama değişimi başlatmaz.

Tanımlar: [AI HTTP](../tests/ai_http.rs), [auth ve native grant birleşimi](../tests/ai_auth_http.rs), [backend unit testleri](../src/ai/tests.rs). Bu aktarımda kendi App kapısında çalıştırılıp geçtiler; [App’e ait makbuz](../artifacts/ai-design-migration/acceptance/manifest.json) kaynak ve çalıştırıcı kimliğini korur. Genel test ve insan kabulü [test rehberinde](tests.md) ayrıdır. Auth kitaplığı kararı [buradadır](decisions/ai-auth-dependencies.md).


## 22 Ekim yapılandırma kabulü

[Bağımsız Python kabulü](../tests/test_paths.py) ayrı geçici App'te gerçek paths/dev-config kaynaklarını çalıştırdı: owner + ChatGPT + mutlak Claude yolu yalnız backend argv'sine geçti; açık üç veri kökü ve 8000 origin'i korundu, komşu checkout veya gerçek veri gerekmedi. Aynı tek test güncel kaynakta geçti; `8fdf227b` snapshot'ında desteklenmeyen AI argümanları nedeniyle beklenen biçimde düştü. [Kaynak/hash ve iki ham sonuç](../artifacts/ai-design-migration/config-acceptance/result.json) korunur. Bu sonuç Cargo/SDK/App kapısı veya canlı giriş/model kabulü değildir; sağlayıcı programı çalıştırılmadı, gerçek credential okunmadı.

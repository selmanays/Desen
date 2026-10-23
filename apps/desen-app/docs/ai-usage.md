---
type: implementation
status: current
scope: desen-app
work: closed
acceptance: pending
---

# Token kullanımı ve sağlayıcı limitleri

Ekran yalnız Desen App’in toplamaya başladığı andan sonraki gerçek gözlemleridir; bütün ChatGPT/Claude hesabının tüketimi veya kalan abonelik bakiyesi değildir. Geçmiş işler geriye dönük doldurulmaz. Bildirilmeyen alan none kalır; sıfır yalnız sağlayıcının bildirdiği sıfırdır.

## Sözleşme

App backend 0.3.0 kaynağında authenticated GET /app/v1/ai/usage, ai-usage(): AiUsageOverview normal eylemidir. Overview: since-ms, updated-ms ve providers. Sağlayıcı satırı provider, availability, jobs, reported-jobs, partial-jobs, yedi nullable token sayacı, limits ve usage-url taşır. Sayaçlar input-tokens, uncached-input-tokens, output-tokens, cache-read-tokens, cache-write-tokens, reasoning-tokens, total-tokens alanlarıdır. AiStatus.usage aynı token/availability/limits ölçümünün optional iş snapshot’ıdır.

Availability token kapsamıdır: gerçek sayı yoksa unavailable; eksik ölçüm varsa partial; bütün turların gerçek ölçümü varsa available. Sayılar yalnız bildirilmiş alt toplamları biriktirir. İş sayısı ölçüm kaydı bırakabilen worker denemeleridir; hiç başlamamış işler geriye dönük doldurulmaz. Hiç kayıt yoksa zamanlar none, providers boş listedir. Zaman birimi epoch milisaniyedir.

Limit gözlemi bağlantı kimliği, allowed/warning/limited durumu, optional five-hour/seven-day/seven-day-opus/seven-day-sonnet/overage penceresi, optional 0–1 utilization, epoch milisaniye reset ve gözlem zamanıdır. Boş limits bilinmeyen kotadır; kalan miktar hesaplanmaz. Bu rota mevcut Desen hesap yetkisini kullanır; sağlayıcı isteği veya editor lease gerektirmez.

## Ölçüm anlamı

OpenAI gerçek Responses terminal usage’ını HTTP turu başına bir kez toplar. Input zaten cache read/write alt kümelerini; output reasoning alt kümesini içerir. Bunlar toplam tokene yeniden eklenmez. Cache bilgisi eksikse uncached tahmini üretilmez. Resmî güncel şema input_tokens_details.{cached_tokens,cache_write_tokens} ve output_tokens_details.reasoning_tokens alanlarını tanımlar ([Responses](https://developers.openai.com/api/reference/resources/responses/methods/create), [cache](https://developers.openai.com/api/docs/guides/prompt-caching)).

Claude final modelUsage varsa onu kullanır; assistant snapshot veya result.usage ile tekrar toplamaz. Input toplamı uncached + cache read + cache creation’dır. Final sonuç yoksa aynı message.id’nin tekrarlanan input/cache snapshot’ları bir kez sayılır; assistant output_tokens başlangıç placeholder’ı final output sayılmaz. Hatalı result’ın sıfırlanmış usage alanı önceden bilinen input’u silmez. Eksik sonuç partial kalır ([resmî kullanım rehberi](https://code.claude.com/docs/en/agent-sdk/cost-tracking)). Optional rate_limit_event yalnız gerçekten gelen sabit alanları tutar; kurulu CLI’nin her alanı bildirdiği varsayılmaz ([SDK türleri](https://github.com/anthropics/claude-agent-sdk-python/blob/main/src/claude_agent_sdk/types.py)).

Sayısal abonelik-kota endpoint’i uydurulmaz. Kullanıcı tıklamasıyla [ChatGPT Usage](https://chatgpt.com/settings/usage) veya [Claude Usage](https://claude.ai/settings/usage) açılır. Adresler doğrudan [SIWC oturum rehberi](https://developers.openai.com/siwc/token-sharing-open-source/profiles-and-sessions) ve [Claude maliyet rehberinin](https://code.claude.com/docs/en/costs) gerçek bağlantılarıdır.

## Kalıcılık ve arayüz

App storage kökündeki özel ai/usage/ iki sağlayıcı aggregate’i, son 64 iş detayı ve sınırlı limit gözlemleri tutar. Prompt, kaynak, e-posta, cookie, auth/editor oturumu veya credential yazılmaz. Güncellemeler serileştirilir; private dosya atomik değiştirilir. Aynı bağlantı/pencere için en yeni observed-at-ms korunur; işlerin bitiş sırası eski limit gözlemini yenisinin üzerine yazmaz. Disk I/O job metadata kilidi altında değildir. Kayıt hatası tasarımı bozmaz; ölçüm endpoint’i unavailable olur, bozuk ledger sessizce ezilmez. Süreç/disk arızasında bildirilememiş kullanım sonradan uydurulamaz.

Yayımlanmış ordinary DSN modalı Project toolbar’daki Tokens & limits ile ayrı GET açar. Close/Esc/backdrop/disappear yalnız usage isteğini iptal eder; geç ve başka hesaba ait cevaplar uygulanmaz. Gerçek UTC zamanları ve eksik kapsam gösterilir; provider limitleri tokenlardan ayrıdır. Focus trap ve toolbar’a dönüş ordinary DSN’dir; generation job/lease akışı değişmez. Son normal canlı kontrolde Escape pencereyi kapattı; fare kullanmadan Return yeniden açtı, yani odak toolbar’daki açma düğmesine döndü ([ek canlı klavye makbuzu](../artifacts/ai-design-migration/usage-readiness-closing-1/live-keyboard.json)). Gerçek Save/Publish/pull ve agentın canlı ekran kontrolü tamamlandı; kurucunun insan kabulü ayrıdır.

## Kanıt durumu

İlk dört provider unit ve dört authenticated HTTP testi d811c45b üretimiyle assertion hatası verdi. Bir OpenAI happy-path fixture’ı yanlış revision yüzünden ölçümden önce düşüyordu; ilk ret bu test için ölçüm kanıtı değildir. Fixture seçili root ile düzeltildi; özgün d811 Responses parser’ı (114223b8…) + yeni ilgisiz backend seam’leriyle iki test gerçek availability assertion’ında düştü. Bu [dar hybrid karşıkanıt](../artifacts/ai-design-migration/ai-usage-backend-1/openai-corrected-red/red.json), bütün backend’in özgün baz koşusu diye sunulmaz. [İlk kaynak/log/executable](../artifacts/ai-design-migration/ai-usage-backend-1/red.json) değiştirilmeden korunur.

Birleşik güncel backend 155/155 geçti: 100 lib + 6 adoption + 7 auth HTTP + 19 AI HTTP + 23 App testi. Clippy, fmt, SDK before/after ve diff kontrolü geçti; 37 Rust/manifest/lock/pin girdisi koşu öncesi/sonrası aynıydı. [Gerçek sonuç, komut ve altı executable](../artifacts/ai-design-migration/ai-usage-backend-1/validation.json) korunur. Kapsam: turlar arası token toplamı, cache alt kümeleri, Claude tekrar/placeholder/hata sonucu, gerçek limit gözleminin sırası, hesap izolasyonu, restart/release, eşzamanlı kayıt, 64 detay sonrası aggregate ve bozuk ledger koruması.

Son ordinary DSN adayı 487 genel authoring kontrolünden geçti. Yeni dört UI testi eski 51 dosyada assertion-red, son 53 dosyada green verdi; root-disable karşıkoşusu otomatik polling hatasını yakaladı. Son 17 AI UI testi Tab/Esc/focus, geç yanıt ve modal açıkken işin tamamlanmasını kapsadı ([pinli kanıt](../artifacts/ai-design-migration/ai-usage-modal-1/ui-proof/final-validation.json)). Fixture görselindeki tarih/sayılar hesap ölçümü değildir.

Gerçek ilk authoring koşusu kaynak child ile runtime kopyasını karıştıran sürücü kontrolünde durdu; r1807/52 dosyalı normal autosave korundu. Genel kaynak-kimliği filtresi iki assertion-red→green ile düzeltildi; kalan 436 gerçek UI adımı Save/r2124→Publish0.3→Save/r2125 yolunu tamamladı. 23 selection-only adımlı fresh reopen canonical eşit geçti; yanlış sıfır-adım operator reddi korunup bitmiş yayın tekrarlanmadı. Normal check/register/pull sonrası 53 dosya yayımla byte eşit, 28 binding’de eski 27 eylem aynı, SDK ve özgün cookie jar değişmedi ([teslim](../artifacts/ai-design-migration/ai-usage-modal-install-1/installation.json)). Aynı normal backend/sunucu ve Desen oturumu korundu. Canlı modal gerçek GET sonucunu gösterdi; Refresh ve Close/reopen geçti ([gerçek ekran](../artifacts/ai-design-migration/ai-usage-modal-install-1/live-modal-final.jpg), [makbuz](../artifacts/ai-design-migration/ai-usage-modal-install-1/live-ui.json)).

Gerçek Sonnet ölçümleri iki tamamlanmış işte input 562498 (uncached 14219 + cache read 429023 + cache write 119256), output 23635, total 586133’tür. İlk iş dört metin iyileştirmesi, ikincisi boş page-3’ten mobil formdur. Sonraki GPT-6.1-Sol işinde input 161878, output 299, total 162177; uncached 161878 ve bildirilen cache read/write/reasoning sıfırdır. Claude reasoning none’dır. GET karşılaştırması Claude toplamının değişmediğini, başlangıç zamanının korunduğunu doğruladı ([dört gerçek ölçüm](../artifacts/ai-design-migration/provider-failures/usage-readiness-live-usage-1/manifest.json)).

ChatGPT limit olayı bildirmedi. Claude’ın son gerçek five-hour allowed gözleminde utilization none; reset ve observed UTC zamanları ekranda ayrı gösterilir. Bu geçmiş gözlem sorgu anındaki taze kota değildir. Kalan abonelik miktarı hesaplanmaz; bütün hesabın kullanımı ve ticari uygunluk kanıtı verilmez. Tam App kapısı 391 passed/12 ignored ile check: ok verdi; insan kabulü [test rehberinde](tests.md) ayrı izlenir; [AI sağlayıcıları](ai-providers.md), [AI tasarımı](ai-design.md).

---
type: decision
status: current
scope: desen-app
work: closed
---

# AI akışında kaynak birimleri

401b2543 ile gerçek ChatGPT denemesinde 18 araç çağrısı, bir kabul edilmiş private apply ve 4097/4096 SSE olayı görüldü; wire 3,40/16,78 MB idi ([makbuz](../../artifacts/ai-design-migration/provider-failures/thing-reference-live-browser-1/chatgpt-resource-limit.json)). Ham parça sınırı tasarımı tamamlanmadan kesti. Düzeltmenin 92 lib testi ve normal derlemesi geçti; 40e5c643 aynı 8000’de etkinleşti. GPT-6.1-Sol ile kayıtlı tasarımın tek iyileştirme denemesi Completed → gerçek App Apply → Saved → taze yeniden açılışta aynı görünüm akışını geçti ([UI makbuzu](../../artifacts/ai-design-migration/provider-failures/output-item-accounting-live-browser-1/chatgpt-ui-receipt.json)).

## Karar

Transport verisi byte ile, gerçek output öğeleri ayrı sayılır. Korunan byte ve süre sınırları içinde, aynı tamamlanmış araç girdisinin farklı SSE parçalanması kabul sonucunu değiştirmemeli. Resmî protokol `custom_tool_call_input.delta` olayını aynı output öğesinin kısmi girdisi olarak tanımlar ([OpenAI akış sözleşmesi](https://developers.openai.com/api/reference/resources/responses/streaming-events#response.custom_tool_call_input.delta)).

Önceki 4096 ham SSE olayı guard’ı kaldırıldı. Sayısal 4096 sınırı artık HTTP turları boyunca bütün gerçek output öğelerine uygulanır; reasoning ve message dahil edilir. Sayı aynı kalsa da ölçülen birim değiştiği için bu bir kaynak politikası değişikliğidir. Bir turdaki output_index, added/done/terminal yollarında yalnız bir kez sayılır. Terminal-only yanıt da hesaba girer; henüz bitmemiş ayrılmış slot bütçeyi tüketir. Call ID tekrar kontrolü ve gerçek Completed sonrası araç yürütme sürer.

| Kaynak | Korunan sınır ve hesap |
| --- | --- |
| Toplam wire | 16 MiB; bütün satır, comment, bilinmeyen olay ve boş delta dahil |
| Tek event data | 1 MiB; bütün data satırları birlikte |
| Tutulan serialized context | 1 MiB; geçmiş, öğe ve identity verisi dahil |
| JSON parser | Mevcut depth ve sayısal geçici bellek sınırları |
| Worker | Mevcut 128 adım, retained byte, auth, lease ve iptal kontrolleri |
| Ağ süresi | Mevcut HTTP istek başına 30 saniye; OpenAI için genel 300 saniye sınırı varmış gibi yorumlanmaz |

Tek read_until satırının geçici tamponu kalan wire +1 byte’a ulaşabilir. 1 MiB event data sınırı bütün işlem için peak bellek garantisi değildir.

Ham olay sayısı tanıda kalır. Hiçbir olay byte/parse hesabından atılmaz. Toplam byte ve parser sınırları transport işini sonlu tutar; fiziksel parça guard’ının değiştiği açıkça kaydedilir. Model veya bileşen başına performans ayarı eklenmez. Claude’un kendi 300 saniyelik sınırı bu değişikliğin dışındadır.

## Doğrulama

155d0f48 tabanındaki iki yeni test gerçek assertion ile düştü: 4097’nci ham olay aynı SDK apply girdisini kesiyordu; ikinci HTTP turundaki beşinci output öğesi araç çağrısı olarak sızıyordu ([RED ve taban kapanışı](../../artifacts/ai-design-migration/provider-failures/stream-output-item-accounting-1/manifest.json)). İlk global sayım matrisi korunur; tamamlanmamış added-only rezervasyon ve retained context senaryoları RED sonrasında eklenmiş olup yalnız son GREEN’de doğrulandı.

Son 92 lib testi, clippy, format ve SDK verify geçti; 88 kaynak girdisi önce/sonra eşittir. Az parça ve 4096’dan fazla nonempty delta aynı gerçek Session apply, typed trace, canonical kaynak ve replay sonucunu verdi. Terminal-only, done ve added/done/terminal yolları global sınırı ve çift sayımın yokluğunu; wire/frame/context, unknown olay, boş delta ve comment koşuları kalan sınırları doğrular. Malformed/duplicate/EOF/foreign namespace/iptal retleri korunur. Önceki 51 entegrasyon ve tam App/UI kapısı yeniden koşulmadı ([son kanıt](../../artifacts/ai-design-migration/provider-failures/stream-output-item-accounting-1/manifest.json)).

Normal panic=abort 40e5c643 paketi aynı kaynaklarla üretildi ([build manifesti](../../artifacts/ai-design-migration/provider-failures/stream-output-item-accounting-1/runtime/manifest.json)) ve aynı 8000’de etkinleşti; altı komut ve üç HTML girişi doğrulandı ([aktivasyon](../../artifacts/ai-design-migration/provider-failures/output-item-accounting-activation-1/activation.json)). Muhasebe düzeltmesi bu testler ve tek gerçek akışla doğrulandı; genel model güvenilirliği, işlevsel backend login veya insan kabulü verilmez.

Kaynak: [adapter](../../src/ai/openai/responses.rs), [regresyonlar](../../src/ai/openai/tests.rs), [AI sözleşmesi](../ai-providers.md), [App testleri](../tests.md).

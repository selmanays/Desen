---
type: record
status: historical
scope: core
---

# Web içerik taslağı ve incelemesinin özeti

22 Ekim 2026 belge denetiminde, yalnız yerel `.work/` alanında bulunan üç notun teknik gerekçesi bu kasada erişilebilir hale getirildi. Bu kayıt eski öneriyi ve ona getirilen düzeltmeleri korur; yeni spec, uygulanmış destek veya yeniden yapılmış internet araştırması değildir. Kabul edilmiş hedefin yetkili kaynağı [web planı](../web.md), bugünkü destek [kapsam](../engine-scope.md), normatif dil [spec](../language/README.md)'tir.

## Kaynak kimliği

Özgün notların tarihleri güvenilir bir ortak kayıt taşımıyor; bu başlık yeni bir teknik onay tarihi vermez. Aşağıdaki SHA-256 değerleri özetlenmeden önceki dosyaların tam baytlarını tanımlar. Özgünler silinmedi; yerel kanıt kopyaları ayrıca korundu. Temiz klon bu özeti okuyabilmek için o gizli klasöre ihtiyaç duymaz.

| Yerel özgün dosya | SHA-256 |
| --- | --- |
| `.work/web-content-design.md` | `cefbd21f446b10c19980e0bfc6fde5766cc4a5613b1ad316a4104a563d6db3b6` |
| `.work/web-content-research.md` | `e47d0177ac37dba0b958d2e30e73423fdce2a758fe772d6d78847dc96eecfb2f` |
| `.work/web-content-verdict.md` | `8909eb7d02972202fc8f4d6cc7b4404062839385b96f56a7a8533a391bed7c18` |

Araştırma botları, tarayıcı desteğini ve dış servis limitlerini o zamanki kaynaklarla incelemişti. Bu değişken bilgiler bugün yeniden doğrulanmış sayılmaz. Sabit viewport, bayt veya gecikme tahminleri yeni ürün varsayılanı ya da performans bütçesi yapılmaz.

## Taslak ne öneriyordu?

| Alan | Korunan teknik öneri |
| --- | --- |
| Üç içerik kümesi | Anlam ağacı tüm ilgili mount edilmiş node'ları, görünen küme yerleşmiş pencereyi, taşınan küme bunlara ek olarak sınırlı ekran dışı içeriği kapsar. Görünmez içerik ve örtülmüş hedeflerin koşulları normatif modelle ayrıca çözülmelidir. |
| Sunumdan bağımsız içerik | Rol, ad, açıklama, metin, link, görsel adresi, dil ve sıra bilgisi leaf değerlerinden okunur; içerik almak tek başına layout, shaping veya paint gerektirmez. Korumalı input değeri taşınmaz; ekran dışı içerik canlı input veya focus değildir. |
| Artımlı diff | İçerik proaktif ve sınırlı bütçeyle alınır; taslak `content { budget, limit }` mesajı ve `exposed`, `url`, `image`, `input` alanlarını öneriyordu. Reaktif okuyucu yaratarak kayıtları bellekte sabitlemekten kaçınılır. Kaymayan kardeş referansı ve gerçek protokol biçimi uygulama/spec aşamasına aittir. |
| Maliyet modeli | Başlangıç doldurması parçalanır, sonraki iş değişen taşınan içerikle sınırlanır. Paylaşılan girdinin etkisi sınırlı kümede değerlendirilir. Eski nottaki node başına bellek, süre ve hafta tahminleri çalıştırılmış ölçüm değildir. |
| DOM eşleme | Heading/link/image/list/button/input/table rollerinin gerçek HTML karşılıkları kullanılır; anlam sırası ve core kimliği korunur. Kaynak dosya yolları public DOM'a yazılmaz. Canvas'ın çizimi ile DOM anlamı çelişmez. |
| Pointer, focus ve scroll | DOM katmanı tıklanabilir hedef olur; girdi core'a iletilir. Gerçek scroll container iki yönde senkronlanır, shell'in kendi yazdığı scroll tekrar giriş sayılmaz. Linklerin orta/yardımcı tuşla açılması tarayıcı sözleşmesine uyar; yerel sürükleme core jestini devralmaz. |
| Input ve autofill | Görünen alan gerçek input/textarea kullanır; multiline, keyboard type, güvenli alan ve autocomplete eşlenir. `assist set-value`, focus ve scroll eylemleri aday protokol genişletmeleriydi; IME, seçim, parola kaydı ve browser heuristics gerçek platformla doğrulanmalıdır. |
| Sunucuda ilk görünüm | Aynı paket/hash ve geliştirici binding'iyle ayrı engine isteği çalıştırılır. Taslak yalnız anonim `data` yanıtlarını işlemeyi, action/kimlik bilgisi/cookie göndermemeyi ve timer'ı ilerletmemeyi önerir. Veri bekleme, istek ortamı ve çıktı sınırları ölçülüp spec'e geçirilmeden sabit sayı kabul edilmez. |
| HTML çıktısı | Görünür metin, gerçek linkler, title/açıklama, dil, canonical ve sayfalama bağlantıları ilk yanıttadır. Route bulunmaması ile veri/backend hatalarının HTTP durumları açık eşlenmelidir. Backend yanıt kaydı da toplam çıktı boyutuna dahildir; özel veri HTML'e sızdırılmaz. |
| Devralma | Sunucunun ilk veri yanıtları anahtarla tekrar kullanılabilir; eşleşmeyen istemci isteği normal yoldan yürür. Input değerleri, focus, scroll ve erken tıklamalar taşınır. Yalnız aynı seed ile farklı viewport/çevrenin bütün istekleri eşleşeceği varsayılmaz. |

## İnceleme ilk taslağı nasıl düzeltti?

1. **İçerik kaybı:** sunucu DOM'unu yalnız görünen pencereye indirmek metin ve link kaybettiriyordu. Kabul edilmiş plan devralmada bunları azaltmama kuralını seçti; önceki/sonraki sayfa linkleri de korunur.
2. **Ajan görünümü:** ekran görüntüsü, ham HTML ve DOM/erişilebilirlik ağacı farklıdır. Ekran dışı içeriğin yalnız gizli stub olması bütün ajanların onu okuduğunu kanıtlamaz. `hidden="until-found"` veya `content-visibility` tercihi karşılaştırmalı shell denemesiyle seçilir.
3. **Gizli sekme/bölüm:** ilişkili kontrolün açtığı ürün açıklaması gibi içerik de bulunabilir olmalıdır. `relations.controls` ve kontrol eylemi adayı, responsive alternatifleri yanlış çoğaltmadan incelenmelidir.
4. **Link saflığı:** erken hesaplanan hedef `uid()`/`now()` gibi etkili okumalar veya handler'ın önceki yazımlarıyla değişemez. Template'in emit payload'ı doğru scope'ta çözümlenmelidir. Link çıkarmak click davranışını değiştirmez.
5. **Sayfa numarası:** doğrudan n. sayfadan başlamak `each` indeksini ve erişilebilir konumu kaydırıyordu. Kabul edilen hedef istemcide 1…n yükleme ve n'ye kaydırma, sunucuda n. sayfadan HTML'dir. Query anahtarı çakışması ve mevcut spec numaraları uygulama sırasında ayrıca çözülmelidir; eski taslaktaki N4 etiketi yeni normatif kural değildir.
6. **Devralma ayrıntıları:** doğrudan DOM taşıma yerleşim sıçraması doğurabilir; yeni katmanın hazırlanıp atomik değiştirilmesi bir prototip adayıdır. Erken buton tıklamaları kaybolmaz. Gömülü veri yanıtları çıktının boyut ve mahremiyet hesabından çıkarılmaz.
7. **Server güvenliği ve metadata:** eski taslaktaki ilk görseli `og:image` saymak tahmindi; davranış/haritalama kararı verilmeden uygulanmaz. Boş title/açıklama uyarısı ve HTML cache ömrünün veri ömrünü aşmaması planda korunur. Dil URL biçimi henüz kararlaştırılmadı.
8. **Sayfada arama:** sonradan “arama başladı” mesajı beklemek geç kalır; metin önce DOM'da olmalıdır. `beforematch`, highlight, text fragment, mobil menüden arama ve desteklenmeyen tarayıcı yedeği ayrı sınanır. Opaque highlight'ın canvas metnini kapatması olası prototip sorusudur.
9. **Font ve görsel ilk görünüm:** tarihli Wasm boyutlarının önemli bölümü font'tu. Ayrı teslim, aynı font baytını DOM ve engine'de kullanma ve ilk yerleşim doğruluğu birlikte ele alınır. Gerçeğe sadık ilk HTML/CSS görünümü önerisi yeni bir renderer teslim edilmiş sayılmaz.

## Kabul edilmiş hedef ve açık taslak ayrımı

[Web planındaki](../web.md#kararlar) sunucu HTML'i, devralmada içerik korunması, sayfa adresleri, güvenli link çıkarma, görünür/içerik katmanları, font teslimi ve önceden arama içeriği hedefleri geçerlidir. Bunlar normatif spec veya çalışan engine yerine kullanılmaz. İleri tasarım için bu özetin aday mesaj/alanları kopyalanıp uygulanmış ilan edilmez.

Yerelleştirme URL'i, içerik stub biçimi, prototip maliyetleri, poster ayrıntısı, cursor sayfalama, JSON-LD haritalaması, Markdown yanıtı ve WebMCP önceki notlarda farklı olgunlukta önerilerdi. Güncel karar/açık konu sahibi [web planı](../web.md#açık) ve [kurucu sorularıdır](../founder-questions.md); bu tarihsel liste ikinci bir backlog oluşturmaz.

## Özgün araştırmanın başvurduğu birincil kaynaklar

Bu bağlantılar araştırmanın kökenini gösterir; 22 Ekim belge taşıması bunların güncelliğini veya ürünün bunlara uyumunu yeniden sınamadı. Teknik uygulama sırasında güncel kaynaklar yeniden doğrulanmalıdır.

- [Google JavaScript SEO](https://developers.google.com/search/docs/crawling-indexing/javascript/javascript-seo-basics), [lazy loading](https://developers.google.com/search/docs/crawling-indexing/javascript/lazy-loading), [sayfalama](https://developers.google.com/search/docs/specialty/ecommerce/pagination-and-incremental-page-loading), [Googlebot](https://developers.google.com/search/docs/crawling-indexing/googlebot), [JavaScript sorunları](https://developers.google.com/search/docs/crawling-indexing/javascript/fix-search-javascript).
- [Google yerelleştirilmiş içerik](https://developers.google.com/search/docs/specialty/international/locale-adaptive-pages), [spam kuralları](https://developers.google.com/search/docs/essentials/spam-policies), [ürün işaretleme](https://developers.google.com/search/docs/appearance/structured-data/merchant-listing).
- [WHATWG HTML rendering](https://html.spec.whatwg.org/multipage/rendering.html), [MDN beforematch](https://developer.mozilla.org/en-US/docs/Web/API/Element/beforematch_event), [MDN content-visibility](https://developer.mozilla.org/en-US/docs/Web/CSS/Reference/Properties/content-visibility), [MDN aria-setsize](https://developer.mozilla.org/en-US/docs/Web/Accessibility/ARIA/Reference/Attributes/aria-setsize).
- [Microsoft Playwright MCP](https://github.com/microsoft/playwright-mcp), [web.dev ajan etkileşimi](https://web.dev/articles/ai-agent-site-ux), [Chrome WebMCP denemesi](https://developer.chrome.com/blog/ai-webmcp-origin-trial).
- [Flutter web erişilebilirliği](https://docs.flutter.dev/ui/accessibility/web-accessibility), [Flutter web FAQ](https://docs.flutter.dev/platform-integration/web/faq), [Figma canvas erişilebilirliği](https://www.figma.com/blog/building-accessibility-into-a-canvas-based-product/), [Google Docs canvas duyurusu](https://workspaceupdates.googleblog.com/2021/05/Google-Docs-Canvas-Based-Rendering-Update.html).

Özgün notların ticari site örnekleri, üçüncü taraf yorumları ve tarihe bağlı browser/servis sayıları burada güncel doğruluk kanıtı olarak çoğaltılmadı. Tasarım gerekçesi ve ona getirilen düzeltmeler korunurken aynı konunun üç ayrı etkin otoriteye dönüşmesi önlendi.

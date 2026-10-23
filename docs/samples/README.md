---
type: plan
status: planned
scope: core
---

# Samples

Bu örnekler dilin hedef yeteneklerini gerçek arayüzler üzerinden anlatır; bugünkü engine'in hepsini çalıştırdığını göstermez. Uygulanan alt küme [kapsamda](../engine-scope.md), kurallar [spec'tedir](../language/README.md). Tasarımın yeni tür veya bileşene özel yetenek istememesi ontology'yi sınar: [thing-ontology.md](../thing-ontology.md).

1. [Canvas](canvas.md)
2. [Tabs](tabs.md)
3. [Dropdown](dropdown.md)
4. [Context menu](context-menu.md)
5. [Button](button.md)
6. [Chat](chat.md): Diğer sample'ların template'lerini birlikte kullanan büyük örnek.

## Gösterim

Kod blokları Desen language 1 package dosyalarıdır (`.dsn`) ve canonical formatter'ın yazdığı biçimdedir. Dilin onaylanmış çekirdeği [language.md](../language.md), ayrıntılı spec'i [language/](../language/README.md)'dir.

Her sample aynı sırayla ilerler: package'ın dosya tablosu, dosyaların kodu, o sample'a özel Core ve Renderer ilkeleri, ontology'ye katkısı ve son olarak **Agent ile kurulum**. Bu son bölüm aynı tasarımı agent'ın Desen kodu yazmadan, editor komutları ve engine'in sunduğu sonlu seçeneklerle nasıl kurduğunu adım adım gösterir ([agent.md](../agent.md)). Bu bölümler typed choice sağlayıcısının döngüsünü anlatır; içlerindeki literal değerler ve ad adımları 23 Ekim [token](../decisions/design-tokens.md) ve [ortak agent hattı](../decisions/shared-agent-pipeline.md) kararlarından öncedir, o kararlara göre agent çıktısı tanımlı set'lerin token'larını ve anlamlı adları kullanır ([agent.md](../agent.md) madde 5).

## Tüm sample'lar için ilkeler

Core:
- Bir property'nin değeri bir literal, bir token referansı (`var(color.primary)`) ya da state okuyan bir expression olabilir. Belge token referansını saklar; core onu aktif mode'a göre çözer.
- Bir değer değişince sadece ona bağlı property'ler yeniden hesaplanır.
- Bir thing'in declaration'ları (`state.local`, `state.derived`, `structure.parameters`, `data.binding`) o thing'de ve descendant'larında görünür. `existence.enabled: false` descendant'lara da geçer.
- Döngü hep aynıdır: event → handler → action → state → yeniden hesap. Side effect'ler (contract `invoke`, HTTP, clipboard, cursor) task sonunda shell'e request olarak gider.
- Evrensel etkileşimler (Enter ile commit, Tab ile focus, text selection, copy ve paste, IME, scroll ve zoom gesture'ları, activation tuşları) capability'lerin built-in davranışıdır. Sample'lar onları yazmaz; gerekirse bir handler ile tepki verir ya da `prevent` ile iptal eder.
- Her sample'ın message stream'i kaydedilip engine'in Rust test suite'inde headless bir senaryo olarak yeniden oynatılabilir.

Renderer:
- Dili ve token'ları görmez. Core'dan sadece Frame alır ve sadece beş draw part çizer: rect, text, image, path, layer.
- Core sadece bir şey değiştiğinde Frame üretir; renderer sadece Frame'in `damage` bölgesini yeniden boyayabilir.
- Opacity, clip, mask, blur, filter'lar, backdrop blur ve blend layer düzeyinde uygulanır.

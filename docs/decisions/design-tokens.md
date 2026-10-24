---
type: decision
status: current
scope: core
---

# Design token'ları ve DTCG uyumu

Kurucu 23 Ekim 2026'da token sisteminin uygulanmasını istedi. Bu karar [Desen ilkelerinin](../decisions.md) 17. maddesini ve [token planındaki](../tokens.md) "DTCG yerine kendi formatımız" yönünü günceller. Bu not tamamlanma kanıtı değildir; uygulanan kısım [kapsamda](../engine-scope.md) izlenir.

## Karar

1. **Kanonik kaynak `.dsn`.** Token'lar package'ın `variables/*.dsn` collection'larında kalır. Belge `var(c.e)` referansını saklar, çözümleme core'dadır ([paket](../language/02-package.md) §8, [state](../language/04-state-data-contract.md) §7).
2. **Açık standartla uyum.** Hedef: değişim biçimi Design Tokens Community Group'un kararlı 2025.10 raporlarıdır: [Format](https://www.designtokens.org/TR/2025.10/format/), [Color](https://www.designtokens.org/TR/2025.10/color/) ve [Resolver](https://www.designtokens.org/TR/2025.10/resolver/). Üçü 28 Ekim 2025 tarihli Final Community Group Report'tur; W3C standardı değildir. "Uygulama" uyarısı taşıyan sonraki Editor's Draft hedef değildir. İçe ve dışa aktarım core'un bağımlılıksız JSON okuyucusu ile yazılacak; harici DTCG kütüphanesi kullanılmaz (planlı; bugünkü durum [kapsam](../engine-scope.md) ve [tokens.md](../tokens.md)).
3. **Açık eşleme, uydurma dönüşüm yok.** Hedef: türler, alias (`{group.token}` ile `var()`), composite'ler ve Resolver modifier/context ile mode axis eşlemesi spec'te tablo olarak yazılacak. Temsil edilemeyen değer (rem, sRGB dışı renk, Desen adına uymayan ad, alt değere işaret eden `$ref`) açık tanıyla reddedilir ya da uyarıyla bildirilir. Temel boyut, palet veya font uydurulmaz (planlı; bugünkü durum [kapsam](../engine-scope.md) ve [tokens.md](../tokens.md)).
4. **Tanımlı setler ve aralıklar.** Hedef: bir collection hangi ontology path'lerine hizmet ettiğini ve strict olup olmadığını kendi authored satırlarıyla söyler. Strict bir set bir property'yi kapsıyorsa seçenekler yalnız o token'ları sunar ve literal değer tanı üretir. Template parametreleri bir collection'la veya aralıkla sınırlanabilir; collection sınırı `var(c)` type'ı olarak yazılır, çünkü built-in type adları major 1 boyunca donmuştur ve `token<c>` yazımı onlarla çelişirdi ([05](../language/05-expressions-types-functions.md) §3.1). Engine collection adına anlam vermez ve varsayılan katalog uydurmaz (planlı; bugünkü durum [kapsam](../engine-scope.md) ve [tokens.md](../tokens.md)).
5. **Boş ve mevcut proje.** Hedef: boş projede (`new` modu) agent önce renk, boşluk, radius ve tipografi başlangıç collection'larını authored değer olarak oluşturur. Mevcut projede var olan collection'ları kullanır; eksik bir değer için mevcut bir collection'a yeni token entry'si ya da yeni bir collection ekleyebilir (izinli `additions` türleri). Kapsam dışındaki mevcut entry'leri değiştirmez; tabandaki politikayı hiçbir modda zayıflatmaz (`policy-weakened`). Kapsam, [ortak agent hattındaki](shared-agent-pipeline.md) tek `WorkScope` politikasıdır. Agent rastgele literal üretmez; parametrelerde token referansı kullanır ve kaynak referansı korunur (planlı; bugünkü durum [kapsam](../engine-scope.md) ve [tokens.md](../tokens.md)).
6. **Yapılandırma sıradan tasarımdır.** App'te planlanan token modalı Figma Variables paneline benzeyen bir Desen tasarımıdır; kurucunun brief'indeki "Variants paneli" token/mode yapılandırması olduğu için Variables paneli olarak okunur. Modal collection, entry ve mode'ları genel editor komutlarıyla düzenler. API, kalıcılık veya binding ayrıntısı tasarıma sızmaz.

## Neden

Mimari token'a hazırdı ama denetim, düzenleme komutları, setler ve standart değişim biçimi yoktu; agent da bu yüzden literal değer üretti. Açık standart, tasarımın başka araçlarla paylaşılmasını sağlar; kanonik `.dsn` ise referansları, mode'ları ve tek doğrulama hattını korur.

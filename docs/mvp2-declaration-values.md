# MVP2 declaration değerleri

Bu dilim `state.local`, `state.derived` ve `data.binding` değerlerini mevcut `begin-value` → seçenekler → `finish-value` akışına ekler. Ara adımlar taslaktadır; son komut tek `set` olur. İnsan arayüzü ve B2 kabulü ayrı kalır.

- Entry’nin engine adı veya seçilmiş ad girişi, ardından türü ve ifadesi seçilir. Türü yazılmayan local entry skaler literal ister. Yeni kurulan entry’nin literal type’ına eşit türü §8.10 uyarınca yazılmaz; önceden yazılı entry append sırasında korunur. Optional local entry başlangıç değeri yazılmadan bırakılabilir; `= none` sunulmaz.
- Türler built-in/named/optional, list, map, record ve symbol biçimleriyle kurulur. Handle/source seçenekleri gerçek contract ve system result türlerinden gelir. Bir tür ancak mevcut ifade seçenekleriyle tamamlanabiliyorsa sunulur. Bu, henüz bütün ifade biçimlerinin veya serbest map alanlarının kurulduğu anlamına gelmez.
- Function çağrısıyla üretilebilen türler de başlangıç değeri aramasına katılır; bu, record alanları, list item’ları ve named action argümanlarında aynı değer kurucusudur. Local türün yasallığı ve çağrının kapsam/parametre kuralları gerçek checker’dan gelir. Özel tamamlama tanığı taslağa veya belgeye değer eklemez.
- Local başlangıç değerleri önceki entry’leri okuyabilir; kendi veya sonraki entry’yi okuyamaz. Derived ve binding reaktiftir. Taslak için oluşturulan geçici belge aynı checker’ın Model ve kapsamını kullanır; tasarıma yazılmaz.
- Data binding gerçek contract data üyesini ve named argument’larını seçer. Gerekli argümanın optional ifadesi mevcut source kapısı anlamını korur. Atlanan optional argümana değer yazılmaz.
- Var olan entry’ler korunur; entry seçilerek adı korunup tür/değer yeniden kurulabilir. Entry silme/yeniden adlandırma, diğer declaration key’leri ve genel type dosyası oluşturma bu dilimde yoktur.

Yeni testler ad/tür/argüman seçimlerini, erken yazmama ve bayat taslak reddini, optional alias’ı, initializer kapsamını, reaktif runtime değişimini, gerçek HTTP request’ini ve Desen function köprüsünü denetler. Aynı testlerin değişiklik öncesi tabanda assertion ile kırılması aşama kanıtına kaydedilir.

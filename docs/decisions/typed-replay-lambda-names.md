# Seçeneklerle yeniden kurmada lambda adları

## Gerekçe

Desen’in hedefi, tasarımcının editörü veya daha gelişmiş bir ürünü aynı genel seçeneklerle kurabilmesidir. [MVP2 B2](../mvp-2.md) bu kurma yolunu ölçer. [08 §8.6 madde 10](../language/08-document-editor.md#86-değer-kurma), lambda parametrelerini seçenek sunmadan `x<n>` ve `i<n>` diye adlandırır. Mevcut playground kaynağındaki `$e` ve `$p` gibi adlar dilde geçerlidir, fakat bu kurucu onları seçtirmez.

B2’nin özgün kaynağı byte byte üretmesini istemek, bu adlandırma kuralıyla çelişir. Kaynak metni doğrudan yazmak da seçeneklerle kurma iddiasını bozar. Teknik karar: B2 karşılaştırmasında yalnız lambda bağlarının ad farkına izin vermek. Dilin normal formu, kurucunun adlandırma kuralı ve MVP1’in mevcut byte eşitliği kapısı değişmez.

## Karşılaştırmanın sınırı

- Her değer sunulmuş seçenekler ve doğrulanmış literal/ad girişleriyle kurulur; son komut gerçek global checker’dan geçer. Cevap anahtarı doğrudan belgeye kopyalanmaz.
- Cevap anahtarı ile üretilen belgenin canonical AST’si karşılaştırılır. Yalnız lambda parametre adı ve ona gerçekten bağlı değişken okumaları farklı olabilir. Parametre sayısı, sırası ve okumaların bağlandığı parametre aynı kalır; iç içe lambda kapsamları ayrı izlenir.
- Serbest değişkenler, declaration ve tekrar alias adları, thing/dosya adları, property key’leri, type’lar, literal’ler, operandlar, container sırası ve diğer bütün kaynak yapısı aynıdır. Metin içinde geçen adlar değiştirilmez. Mevcut yorum karşılaştırma kuralına yeni bir istisna eklenmez.
- Karşılaştırıcı üretim formatter’ını değiştirmez ve kaynağa ad yazmaz. Yanlış serbest değişken, ters bağlanan parametre, yanlış dış kapsam yakalama ve değişen literal/property için negatif kontroller gerekir. Tamamlanmayan veya reddedilen satırlar ayrıca sayılır; karşılaştırmadan çıkarılarak tamamlanmış sayılmaz.

Bu, **lambda bağları bakımından aynı kaynak yapısı** kanıtıdır; byte eşitliği veya bütün gözlemlenebilir davranışların eşitliği iddiası değildir. Desen kendi kaynağını okuyabilir: örneğin Properties panelindeki lambda kaynak metni yeni adları gösterebilir. Böyle bir ekran farkı genel bir “kareler aynıdır” iddiasının altına gizlenmez.

## Ayrı kanıtlar

B2’nin ürettiği package ayrıca gerçek runtime’da çalıştırılır; seçilen etkileşim, state, semantics, glyph ve CPU çizim senaryoları kendi somut beklentileriyle denetlenir. Bu senaryoların geçmesi, sınanmayan her kaynak introspection görüntüsünün aynı olduğunu kanıtlamaz. Ölçülen senaryolar ve kalan farklar aşama kaydında belirtilir.

Özgün `playground.desen/`, MVP1’in üç arayüzden yeniden kurma testi ve mevcut uyumluluk kapıları korunur. Bu karar bir B2 tamamlanma kaydı veya H0 insan kabulü değildir. İleride birebir eski lambda adlarını seçme gereği doğarsa genel dil/editör kuralı olarak ayrıca değerlendirilir; test içinde kaynak yazdıran bir kestirme eklenmez.

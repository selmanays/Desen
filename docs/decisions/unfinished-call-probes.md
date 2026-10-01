# Eksik çağrının özel tamamlanabilirlik denetimi

## Sorun

Bir dış çağrı henüz tamamlanmamışken tek bir ortak bayrak, bütün ifadedeki tip hatalarını erteleyebiliyordu. Örneğin gelecekte eklenecek `sort` anahtarı, mevcut `map` gövdesinin yanlış türde olduğunu gizliyordu. Tersi yönde, iç literal'deki boş alan bir overload prefix'ini tamamen geçersiz sayabiliyordu.

## Karar

Özel seçenek denetimi yalnız kendi mevcut argument'ları daha uzun bir overload'a uyan çağrının eksik form hatasını erteler. Daha önce bulunan bağımsız hatalar korunur. Mevcut argument'ların bağladığı sonuç türü korunur; yalnız gelecekteki düz argument veya lambda sonucu tarafından değişebilecek tür değişkenleri açık kalır. Alternatif sonuçlar mevcut özel replay mekanizmasıyla ayrı sınanır; kaynak dilde union üretilmez.

Eksik çağrı hesaplanmış bir sabit değildir. Dış sabit çağrı da onu değerlendirip eksik argument'ları gerçek değer sayamaz. Dolu optional sonuç ihtimali ancak mevcut sabit gramer, gerçek function desteği ve ortam sınırı içinde denenir; `none` dolu bir değere dönüşmez. Açık `utc` ile tamamlanabilecek bir çağrı, henüz yazılmamış zone'u `local` sayarak elenmez.

Özel tanığın türünü bilmek ve sabit değerini hesaplayabilmek ayrı bilgilerdir. Bilinen tür, henüz değer hesaplanamadığı için `any` yapılmaz. İç literal'deki D6203 yalnız bu özel denetimde ertelenir; başka bir hata overload'ı eler.

## Mimari ve sınır

Bu davranış [08 §8.6](../language/08-document-editor.md#86-değer-kurma)'daki tamamlanabilir seçenek şartının uygulanmasıdır. Kaynak checker, evaluator, tasarım değeri, authored `any` ve constant gramer kuralları değişmez. Tanıklar taslağa veya belgeye yazılmaz. İsim/rol testi, arama bütçesi veya kaldırılmış seçenek yoktur. Normatif kural değişmediği için eski spec cümlesi değişmez.

Hedefli testlerin ve bağımsız incelemenin kanıtı build log'dadır. Tam playground replay'i, bütün entegrasyon kapısı, hız kabulü ve insan oturumu ayrı bekler.

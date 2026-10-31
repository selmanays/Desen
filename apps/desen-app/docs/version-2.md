---
type: plan
status: planned
scope: desen-app
work: open
---

# Desen App sürüm 2

Bu plan aynı Desen App'i geliştirir; ayrı bir editör ürünü yoktur. Kaydetme, hesap projeleri ve yayın bugün uygulanmıştır. Kalan hedef tasarımcının bileşik davranışları Desen ifadesi yazmadan, insan ve agent için aynı genel seçeneklerle kurabilmesidir. Bir mekanizmanın veya otomatik senaryonun geçmesi bu insan iddiasını tamamlamaz.

Başlıktaki “sürüm 2” ikinci tasarım aşamasıdır; ürünün `2.0.0` dağıtımı değildir. App'in etkin ürün sürümü kurucu açıkça istemedikçe `0.` ile başlar; çalışma kuralı [AGENTS.md](../AGENTS.md) içindedir.

## Bugünkü taban

| Parça | Durum ve yetkili kaynak |
| --- | --- |
| Giriş → hesap projeleri → editör | Uygulandı; [hesaplar](accounts.md) |
| Save/autosave, durable history, restore ve export | Uygulandı; [hesaplar](accounts.md), [App testleri](tests.md) |
| Publish, hedef seçimi, normal pull/register ve uyumlu güncelleme | Uygulandı; [yayınlama](publishing.md), [genel platform sınırı](../.desen/sdk/docs/decisions/native-shell-publication.md) |
| Ortak editör ve Try demo | Uygulandı; [UI kapsamı](version-1.md) |
| Boolean/sonlu değer seçimi ve tür ipuçları | Uygulandı; [üretilen property kataloğu](property-controls.md) |
| Type/contract bildirimleri | Genel native typed declaration kurucusu ve aynı atomik komut yolu yeni arayüzde; [212 kontrol ve gerçek teslim](tests.md#31-ekim--sdk-052-ve-yeni-arayüz) |
| Bileşik ifade/action/declaration kurucusu | Genel typed soru/referans/operand/adım yolu App’te sunulur; son yargı native checker ve normal komut sahibindedir. Her olası ifade için sınırsızlık veya yardımsız insan kabulü iddiası yoktur |
| Yardımsız insan tasarımcı denemesi | [İnsan kontrol listesi](human-run.md); işaretlenmemiş kutular açık |

Teknik destek sınırı [engine-scope](../.desen/sdk/docs/engine-scope.md)'tadır. [Önceki aşama kayıtları](archive/version-2-stages.md) bugünkü backlog değildir. App hız bütçesi veya kaldırılmış tam self-rebuild hattı yeniden eklenmez; App'in aynı araçlarla kendi içinde yapılabilirliği ürün hedefi olarak korunur.

## Kanıtlanacak iki iddia

**A — Backend bağlantısı.** Arayüzün contract'ı sabit kalırken gerçek backend bağlantısı yalnız `bindings.json` ile değişebilir. Farklı biçimli ikinci API karşısında aynı tasarımın sonuçları karşılaştırılır. Genel unary HTTP taşıması zaten kullanılıyor; reactive data, stream ve pagination kapsamı ayrıca engine planına bağlıdır.

**B — Kodsuz davranış.** İnsan ve agent aynı editor komutları ile aynı schema/type seçeneklerini kullanarak tasarımı kurabilir. Bugünkü serbest ifade girişi B'nin kanıtı değildir. Son kontrol gerçek checker ve `run-command`/`run-commands` yolunda yapılır; App'e özel ikinci seçenek modeli yazılmaz.

## Sıra

| Adım | Çıktı | Kabul |
| --- | --- | --- |
| Kalan değeri kurma mekanizması | İfade, action ve declaration parçaları için genel typed seçenekler | Sunulan adımlar checker'a uygun tamamlanabilir; geçersiz bitiş belgeyi değiştirmez |
| Modelde bütün tasarımı kurma | Tasks ve farklı ikinci tasarım, aynı komut ve seçenek yolu | Sadece gerçek serbest literal/ad/metin girişi; sonucu kaynak ve davranış olarak doğrulama |
| Küçük insan denemesi | Numaralı seçimlerle düşük maliyetli konsol veya mevcut genel kontrol | Tasarımcı yöntemi anlayıp yardımsız ilerleyebiliyor mu? |
| App arayüzünü geliştirme | Aynı seçenekleri gösteren tasarlanmış kontroller | Bir tasarımcı ekranı yardımsız kurar; dil yazmak zorunda kalmaz |

Sonraki arayüz ayrıntıları insan denemesinden gelen ürün kararıyla belirlenir. Tahmini gün sayıları ve eski tablo tamamlama işaretleri bugünkü teslim kanıtı değildir.

## Deneme düzeni

Tasks ayrı bir deneme reposudur; tasarım, iki binding ve yerel API'yi birlikte tutar. Engine denemeyi bilmez. App kontrolleri kendi repo kökünden `sh scripts/web.sh` ile aynı 8000 sunucusunu kullanır; yeni UI portu açılmaz. Deneme API'sinin ayrı süreç olması ikinci UI değildir.

Yeni yetenek önce normatif sözleşmeye göre geliştirilir; testler ve mevcut özellikler korunur. Kaldırılmış hız/baştan-kurma kapıları geri getirilmez. App'in güncel kontrolü kendi kökünden `sh scripts/check.sh` ve [App test rehberindeki](tests.md) uygun dar kontroldür. Eski deneme guard'ı tarihsel arşivdedir; güncel komut veya App/schema değişikliğinin insan ve kaynak incelemesinin yerine geçmez.

Kayıtlı tasarım backend storage'ında açılıp gerçek Save now ile kaydedilir, Publish ve normal pull tüketici repo paketini günceller. App reposunun `desen.package/` tüketici paketi ikinci bir tasarım çalışma kopyası değildir. [Kaynak sahipliği](../.desen/sdk/docs/decisions/source-and-knowledge-architecture.md) geçerlidir.

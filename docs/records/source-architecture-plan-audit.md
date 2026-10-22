---
type: record
status: current
scope: core
work: closed
---

# Kaynak ve bilgi planının madde bazında denetimi

Bu kayıt, 21 Ekim'de onaylanan on aşamalı planı ve sonraki kurucu düzeltmelerini mevcut kaynakla eşleştirir. Önceki “tamamlandı” bildirimi eksikti: dosya/bağlantı kapısı, komut örneğini, görünümü veya yedeği kendiliğinden doğrulamıyordu. Her satır yalnız belirtilen kaynak ve gerçek kontrol kadar geçerlidir.

## Hangi plan denetlendi?

Sohbetteki son planın [özgün metni](../../artifacts/20261022-plan-reaudit/original-approved-plan.txt) ve [kaynak/hash kaydı](../../artifacts/20261022-plan-reaudit/original-plan-provenance.json) korunur. Sonraki açık talimatlar ilk metnin önündedir: storage App'e aittir; uygulamalar dönüşümsüz bağımsız repo gibi çalışır; Obsidian her oturum/mesajda zorunludur; ürünler `0.x` kalır; onaylı tarihçe dönüşümü, global CLI ve Git gönderimi kapsam içindedir.

## On aşamanın karşılığı

| Aşama | Bugünkü karşılık ve gerçek kontrol |
| --- | --- |
| 1. Sahiplik ve ağaç | [Yetkili karar](../decisions/source-and-knowledge-architecture.md): uygulamalar `apps/`, düzenlenebilir projeler App storage'ı, registry/CLI teslimi kendi sahibinde. Cargo metadata kökte yalnız 14 altyapı/araç, App'te 2 yerel üye gösterir; canlı parent/sibling kaynak bağımlılığı bulunmadı. |
| 2. Tasarım → Save → Publish → pull | Önceki [normal runtime ve proje/pull doğrulamaları](../decisions/source-and-knowledge-architecture.md#21-ekim-2026-yerel-doğrulama) ile [güncel sürüm göçü](development-version-migration/README.md) ayrı kanıtlardır. Bu denetimde ürün Rust/runtime/tasarım baytları değişmedi; eski makbuz/hash eşliği korundu. Yeni bir Save/Publish veya history göçü çalıştırılmadı. |
| 3. Kaynak ve belge envanteri | Kaynak haritası, sahip README/AGENTS girişleri, SDK kilitleri ve tarihli taşıma/arşiv envanterleri korunur. Bu sefer güncel rehberdeki inline komutlar ve normatif örnekler ayrıca sınandı; yalnız Markdown link denetimine güvenilmedi. |
| 4. Kayıpsız kalıcı veri taşıma | [Sahiplik kararı](../decisions/source-and-knowledge-architecture.md#kalıcı-veri-sınırı), App operasyon kaydı ve özgün recovery korunur. Gerçek proje klasörlerinde paket/history vardır; eski ortak veri kökleri yoktur. Bu denetim aktif veri yazmadı, history üretmedi veya eski yedeği etkinleştirmedi. |
| 5. Uygulama kaynaklarını toplama | Backend/test/script/paket kendi uygulamasındadır. App'in insan koşusu ve v2 komutları kendi repo köküne düzeltildi; olmayan guard yerine güncel kapı bağlandı. Dört gerçek script shell sözdizimiyle kontrol edildi. Registry örnek nginx'ine installer/release yolları eklendi. |
| 6. Gerçek bağımsızlık | Önceki dönüşümsüz dış-kök koşuları ve kendi SDK kurulumları korunur. Güncel Cargo path bağımlılıkları kendi owner kökünün içindedir; SDK alias/pinleri değişmedi. Yerel kişisel Obsidian state'i altı bağımsız Git fixture'ında dışarıda kalır, ortak ayarlar takip edilebilir. |
| 7. Belgeleri içerikçe düzeltme | Eski App komutları/guard, `.work` otoritesi ve normatif dört template örneği düzeltildi. Özgün taslaklar/hash'leri [web arşiv özetiyle](../archive/web-content-design-review.md) keşfedilebilir. Dört eski template fixture'ı native CLI'da düşer; düzeltilmiş örnek `check → fmt → check` geçer. Manuel kabul kutuları/tarihi değişmedi. |
| 8. Obsidian ve agent yolu | Altı kasa, altı yerel AGENTS/CLAUDE girişi, bookmark/template/grafik ve gerçek CLI erişimi var. Eksik `Kararlar`, `Açık işler`, `Kabul bekleyenler` görünümleri eklendi; 18 gerçek native sorgu çalıştı. İş/kabul işaretleri asıl nota gider; planned notlar kendiliğinden etkinleşmez. |
| 9. Test/log/kanıt/cache/yedek | Sahip kapıları ve kısa build-log standardı korunur. Target raporu kök ve beş uygulamayı ayrı sayar; kanıtı cache'den ayırır, hiçbir dosya silmez. Ayrı yerel snapshot aracı gerçek clone/geri okuma ve hata testleriyle hazırlandı. Tam artifacts snapshot’ı ve ayrı verify geri okuması başarılı: 173982 dosya ve 33 link, 20501242572 mantıksal bayt. Aynı SSD sınırı aşağıdadır. |
| 10. Senkronizasyon ve son kabul | Son bakım kapısı, temiz kaynak denetimi, değişen araçların regresyonları ve gerçek CLI/Bases/not geri okumaları kapanış girdisidir. Önceki uzun ürün kapıları aynı kalan ürün kaynaklarının kendi kanıtıdır; bu aşamanın Python/şablon değişikliğinin testi yerine geçmez. |

## Bu denetimde bulunan eksikler

App rehber komutları, gizli web ayrıntıları, template örnekleri, üç Bases görünümü, kişisel state ignore'ları, eksik target envanteri, registry nginx teslim yolları ve kanıt yedeği ayrı olarak ele alındı. [Yerel kontrol kanıtları](../../artifacts/20261022-plan-reaudit/) taban hatasını, aday sonucunu ve kaynak hash'lerini korur. Sürüm koruyucuları altı sahipte geçti; 61 önceki makbuz hash'i, 15 özgün belge ve iki sürüm eşleme snapshot'ı doğrulandı.

## Kapsam ve açık çevre sınırları

- Core/App ürün kodu ve tasarım paketi bu aşamada değişmedi; tam Rust/platform kapılarını yeniden çalışmış gibi bildirmiyoruz.
- İlk denetimde Nginx yoktu. Kurucunun sonraki kurulum izniyle [gerçek Nginx/TLS koşusu](nginx-and-agent-verification.md#nginxtls) 23/23 geçti. Yerel fixture TLS/proxy doğrulandı; public alan adı/sertifika veya deployment kapsam dışıdır.
- İlk `/context` kontrolünden sonra OAuth yenilendi. [Gerçek Claude model denemeleri](nginx-and-agent-verification.md#claude-araç-kurulumu-yerine-gerçek-davranış) altı kapsamda keşif/okumayı, takip mesajını ve CLI yazma/geri okumayı sınadı. İlk eksik davranışlar korunur; açık eski sohbet yeni AGENTS'i yeniden okumalıdır.
- Kurucunun harici diski yoktur. Seçilen repo dışı yerel yedek aynı SSD'dedir; disk kaybına karşı koruma, Time Machine/cloud veya zamanlanmış iş kurulmuş sayılmaz.
- İnsan kontrol kutuları ve mevcut ürünün ileri özellikleri bu depo düzenleme planının kapanışıyla tamamlanmış olmaz.

## Kapanış

Sekiz eksik alan düzeltildi. [Bakım ve deployment kapıları](../../artifacts/20261022-plan-reaudit/pre-backup-gate/result.json) 107 + 13 testle, [üst checkout ve SDK bulunmayan temiz kaynak](../../artifacts/20261022-plan-reaudit/pre-backup-clean-source/result.json) 1004 dosyayla geçti. [Native template örnekleri](../../artifacts/20261022-plan-reaudit/knowledge/template-examples/direct-native.json), [18 Bases sorgusu](../../artifacts/20261022-plan-reaudit/workflow-views/native-result.json), [bağımsız Git ignore kontrolü](../../artifacts/20261022-plan-reaudit/knowledge/independent-ignore-review.json), [mimari sınır taraması](../../artifacts/20261022-plan-reaudit/architecture/result.json) ve [güncel Claude girişleri](../../artifacts/20261022-plan-reaudit/final-contexts/result.json) ayrı kanıtlardır.

[Tam yedek makbuzu](../../artifacts/20261022-plan-reaudit/full-evidence-backup/result.json) b4061b63 kaynak aşamasındaki artifacts kesimini, 186774 girdiyi ve bağımsız verify sonucunu bağlar; manifest SHA-256 `4a6e0a1d8db9abb99040834875dad8c4986c7315cfcd8c6e9c45fe171daffc87`'dir. Yedek dosyaları değiştirilmeden, daha sonra gelen giriş/kapanış kanıtı ayrı tutulur. İşlem sırasındaki gözlenen boş alan farkı yaklaşık −985 MB'dir; bu, her APFS bloğunun kesin fiziksel maliyet hesabı değildir.

Sonradan güncellenen kapanış notlarının bakım ve temiz kaynak sonucu [son kapı makbuzunda](../../artifacts/20261022-plan-reaudit/final-maintenance/result.json) kendi tree kimliğiyle tutulur. Nginx native/TLS ve Claude model yanıtı daha sonraki [ayrı gerçek doğrulamada](nginx-and-agent-verification.md) tamamlandı; önceki makbuzun kapsamına geriye dönük eklenmez. Public deployment ve fiziksel disk kaybı koruması sağlanmış sayılmaz.

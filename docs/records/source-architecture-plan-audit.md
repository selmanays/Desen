---
type: record
status: current
scope: core
work: open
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
| 9. Test/log/kanıt/cache/yedek | Sahip kapıları ve kısa build-log standardı korunur. Target raporu kök ve beş uygulamayı ayrı sayar; kanıtı cache'den ayırır, hiçbir dosya silmez. Ayrı yerel snapshot aracı gerçek clone/geri okuma ve hata testleriyle hazırlandı. Tam artifacts yedeği ve bağımsız geri okuma kapanışta ayrıca sonuçlandırılacak. |
| 10. Senkronizasyon ve son kabul | Son bakım kapısı, temiz kaynak denetimi, değişen araçların regresyonları ve gerçek CLI/Bases/not geri okumaları kapanış girdisidir. Önceki uzun ürün kapıları aynı kalan ürün kaynaklarının kendi kanıtıdır; bu aşamanın Python/şablon değişikliğinin testi yerine geçmez. |

## Bu denetimde bulunan eksikler

App rehber komutları, gizli web ayrıntıları, template örnekleri, üç Bases görünümü, kişisel state ignore'ları, eksik target envanteri, registry nginx teslim yolları ve kanıt yedeği ayrı olarak ele alındı. [Yerel kontrol kanıtları](../../artifacts/20261022-plan-reaudit/) taban hatasını, aday sonucunu ve kaynak hash'lerini korur. Sürüm koruyucuları altı sahipte geçti; 61 önceki makbuz hash'i, 15 özgün belge ve iki sürüm eşleme snapshot'ı doğrulandı.

## Kapsam ve açık çevre sınırları

- Core/App ürün kodu ve tasarım paketi bu aşamada değişmedi; tam Rust/platform kapılarını yeniden çalışmış gibi bildirmiyoruz.
- Nginx şablonu düzeltildi; 8000 origin'inde installer ve manifest HTTP 200 verdi. Bu makinede nginx yok; native `nginx -t`, gerçek TLS/proxy koşusu veya public deployment yapılmadı. Örnek yapılandırma seçilen host'ta etkinleştirilmeden önce sınanmalıdır.
- Claude'un yerel `/context` raporu giriş yüklemesini doğrular. Model yanıtı denemesi OAuth nedeniyle doğrulanamadı; açık eski sohbet AGENTS'i yeniden okumalıdır.
- Kurucunun harici diski yoktur. Seçilen repo dışı yerel yedek aynı SSD'dedir; disk kaybına karşı koruma, Time Machine/cloud veya zamanlanmış iş kurulmuş sayılmaz.
- İnsan kontrol kutuları ve mevcut ürünün ileri özellikleri bu depo düzenleme planının kapanışıyla tamamlanmış olmaz.

## Kapanış

Düzeltmeler ve tam yerel kanıt yedeği doğrulanıyor. Son bakım/temiz kaynak ve yedek sonuçları geldikten sonra bu bölüm gerçek kaynak ve makbuzlarla güncellenecek.

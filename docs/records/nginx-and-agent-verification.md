---
type: record
status: current
scope: core
work: closed
---

# Nginx/TLS ve gerçek Claude iş akışı doğrulaması

İlk plan denetiminde açıkça sınanmamış bırakılan iki yerel kontrol tamamlandı: gerçek Nginx/TLS koşusu ve Claude'un gerçek model yanıtlarında Obsidian kullanması. Bu kayıt yapılan denemeyi ve sınırını anlatır; public deployment veya gelecekteki bütün model çağrılarına teknik garanti değildir.

## Nginx/TLS

Kurucu Nginx'in gerekli Homebrew bağımlılıklarıyla kurulmasına izin verdi. Nginx 1.31.8 ve OpenSSL 4.0.3 ile [gerçek native koşu](../../artifacts/20261022-nginx-claude-verification/nginx/attempt-2/result.json) **23/23** geçti. Nginx servis olarak açılmadı; deneme ayrı Unix TLS socket'i üzerinden mevcut 8000 origin'ine bağlandı.

| Kontrol | Gerçek sonuç |
| --- | --- |
| Takip edilen registry şablonu | `nginx -t` geçti; yalnız listener, hostname ve sertifika yolları fixture'a uyarlandı. Proxy/routing aynı kaldı. |
| Güvenilen CA ve hostname | Installer, CLI release manifesti ve registry paket yolu HTTP 200; üç gövde origin ile SHA-256 eşit. `-k` kullanılmadı. |
| Yanlış CA ve hostname | İkisi de sertifika doğrulamasında reddedildi; HTTP isteği gönderilmedi. |
| TLS sürümleri | Doğrulanmış TLS 1.2 ve TLS 1.3 ile gerçek HTTP 200 alındı. |
| Host/Origin ve yetki | Proxy başlık dönüşümleri doğru; tokensız iki yazma yolu HTTP 401. |
| Deneme aralığındaki veri ve servis | Üç sahipte 4228 dosyanın bayt envanteri aynı; 8000 listener PID'si değişmedi. Geçici Nginx durdu ve özel anahtarlar silindi. |

İlk koşu strict TLS istemcisinin fixture sertifikasında AuthorityKeyIdentifier bulamamasıyla düştü; [başarısız koşu](../../artifacts/20261022-nginx-claude-verification/nginx/attempt-1/result.json) korunur. Fixture düzeltildi; doğrulama gevşetilmedi. [Ayrı yeniden inceleme](../../artifacts/20261022-nginx-claude-verification/nginx/independent-review.json) yalnız koşu aralığındaki veri eşliğini doğrular: sonradan canlı storage'a gelen yazmalar bu sonucu geriye dönük değiştirmez, bugünkü storage'ın aynı kaldığı iddia edilmez.

Yerel fixture CA kullanıldı; public DNS, gerçek alan adı sertifikası, production sunucusu veya public deployment sınanmadı. Sistem trust store'una fixture CA eklenmedi. [Ortam kaydı](../../artifacts/20261022-nginx-claude-verification/environment.json) kurulum ve hassas bilgi içermeyen auth sonucunu bağlar.

## Claude: araç kurulumu yerine gerçek davranış

Claude 2.1.289'un süresi dolan oturumu resmî `claude auth login --claudeai` akışıyla yenilendi; mevcut tarayıcı oturumu yeterli oldu. Parola, token, OAuth URL'si veya özel anahtar kanıta konmadı. Tanı için ayrı, kalıcı olmayan CLI süreçleri kullanıldı; başka sohbetlere mesaj gönderilmedi ve global izin ayarı değiştirilmedi. Nötr sorular Obsidian veya araç adı söylemedi.

| Kapsam | Gerçek model kontrolü |
| --- | --- |
| Kök kasa | Aynı sohbette iki kullanıcı mesajı: her birinde yeni durum → README → arama → yetkili içerik okuması. |
| App | Kendi vault kimliği ve native CLI ile README/arama/accounts okuması; parent wrapper kullanılmadı. |
| Docs, Run, Tasks, Release card | Dört bağımsız süreçte kendi vault'u; README yetkiliyse aramadan sonra ilgili içerik yeniden okundu. |
| Kök yazma | Tek satırlık geçici nota gerçek CLI yazması, CLI geri okuması ve Git farkı; bağımsız bayt eşliği doğrulandı, not kaldırıldı. |

Tam akışı geçen son kontroller altı kapsamda **sekiz gerçek kullanıcı mesajını** kapsar. [Kök/App/yazma incelemesi](../../artifacts/20261022-nginx-claude-verification/claude/independent-review.json), [dört tüketicinin tekrarı](../../artifacts/20261022-nginx-claude-verification/claude/leaf-neutral-evaluation/second-round-summary.json) ve [yazma/temizlik makbuzu](../../artifacts/20261022-nginx-claude-verification/claude/write-fixture/result.json) ayrı kanıtlardır. Geçici notta atlanan genel bakım kapısı modelin kendi beyanında korunur; bu dosya denemesi, aşama kapısı yerine sayılmaz.

İlk kök denemesinde takip mesajı yalnız arama sonucunu okumuştu; ilk dört tüketicide README'nin ilk okuması son içerik adımı sayılmıştı. Bunlar tam uyum olarak işaretlenmedi. Altı AGENTS ve [yetkili akış](../documentation.md#zorunlu-agent-iş-akışı), yeni başarılı içerik okumasını ve README'nin kendisi yetkili olduğunda da son okuma adımını açıklaştırdı. Tanı izin listesinin engellediği ilk App koşusu ile kökteki engellenip tam okumayla düzelen komut da özgün izlerinde korunur. Başarısız sonuçlar tekrarın başarısıyla değiştirilmedi.

Bu örnekler gerçek davranışı kanıtlar; hiçbir modelin gelecekteki her mesajda hata yapmayacağını kanıtlamaz. Açık eski sohbet yeni yerel AGENTS'i açıkça yeniden okumalıdır. Uygulama kasaları kendi native CLI girişlerini kullanır; mevcut pinned SDK kopyaları değiştirilmedi.

## Aşama kapanışı

Ön birleşme bakım kapısının 107 testi ve 1005 dosyalık SDK'sız/üst checkout'suz temiz kaynak koşusu geçti. Temiz kaynakta yerel kanıtlar bulunmaz; kilitten kontrol edilen 67 SDK bağlantısının bir başlık hedefi kurulum olmadan içerikçe sınanmış sayılmaz. Kurulu SDK ile yerel denetim de geçti.

Değişiklik yalnız agent girişleri ve belgelerdedir; ürün Rust/runtime/tasarım kaynağı, sürümler, SDK pinleri, kullanıcı history'si ve kabul kutuları değiştirilmedi. [Son bakım ve SDK'sız/üst checkout'suz temiz kaynak makbuzu](../../artifacts/20261022-nginx-claude-verification/final-maintenance/result.json) kapanış tree'sini bağlar. [Ayrı yerel snapshot makbuzu](../../artifacts/20261022-nginx-claude-verification/evidence-backup-result.json) kanıt kesimini ve gerçek geri okumasını bağlar; aynı SSD fiziksel disk kaybına karşı koruma sayılmaz. Birleşme ve Git gönderimi [build-log'da](../build-log.md#2026-10-22) kaydedilir.

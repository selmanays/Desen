# H1 önkoşulu: genel dosya işlemleri

`system.file.open` ve `system.file.save`, contract handle'larıyla aynı transaction, kimlik, 64 açık handle sınırı ve `network.response` yolunu kullanır. İstek yalnız commit sonrasında çıkar. Rollback ve aynı task'taki cancel istek göndermez; sonraki cancel `request-cancel` üretir. Geç callback yok sayılır; oluşturan Thing'in unmount olması işlemi iptal etmez. Gesture yoksa platform penceresi açılmadan takip eden task'ta `denied`/R7102 gelir.

Açılan dosya shell'in opak referansını, gerçek adını, türünü (bilinmiyorsa boş metin) ve boyutunu taşır. 16 MiB üzerindeki dosyanın byte'ları yoktur; `parse-package` R7005 ile reddeder; yokluğu boş dosyayla tamamlamaz. Belgedeki binary içerik gerçek, paylaşılmış byte snapshot'ını taşır; opak ve okunamayan dosya bir AST içerik değeri olarak saklanmaz. Byte'ları bulunan dosyalar mevcut parser tarafından okunabilir. Byte'ları gözlemlenemeyen dosya `image:none` diye tahmin edilmez; bu build'in desteklemediği image decoder okuması R7403 verir. Kaydetme `content: text | file` veya izinli `https` URL'sinden tam birini alır; file içeriği kendi gerçek byte’larıdır. Byte’ları bulunmayan file R7005 verir. macOS geçici dosyayı tamamladıktan sonra hedefi değiştirir; indirme hatası, cancel veya kapanma eski dosyayı korur. Web gerçek picker/yazma cevabı olmayan tarayıcıda `unsupported` verir ([karar](decisions/file-save-observation.md)).

Native panel beklerken View, Session veya registry üzerinde mutable borrow tutulmaz. Cancel ve pencere kapanması retained panel registry'sini boşaltıp gerçek panelin `cancel:` callback'ini çağırır; dönüşte geç seçim işlenmez. Web’in programatik kapatamadığı chooser’ın geç seçimi işlenmez. Fixture yeniden girişi sınar; gerçek modal pencereyle canlı kabul ayrıca bekler.

Kanıtlar: public Engine + Data mesajları; web'in mevcut request API'si; gerçek native View/Session/Filesystem ve port kullanmayan Foundation taşıma fixture'ı. Native fixture sadece kullanıcı seçiminin platform callback'ini ve ağın byte kaynağını belirler; ürünün yazma ve callback yolları çalışır.

Bu aşama diğer system request'lerini açmaz. Deneme editörünün UI'si ve insan oturumu bekler. Genel `file.save content:text | file` sözleşmesi tam dosya byte’larını kaydeder; asset ve vendor dosyalarını bir package archive’ında birleştirmek ayrı genel codec’in işidir.

## Aşama kanıtı

Core 8, web 9 ve native 11 kontrol geçti; clippy temiz. Başlangıç commit'i `8ba28c1` üzerinde eklenen testler assertion ile kırıldı. İlerleme regresyonları ayrıca düzeltme öncesi shell'lerde encoded uzunluğa göre yanlış `progress: 1` üretimini yakaladı; CORS'ta gizlenen kodlama da web testindedir. Bağımsız inceleme `file_stage_review`: sekiz hata türü PASS. Birleşme kapısı, canlı panel ve H0/H4 insan oturumu ayrıca bekler.

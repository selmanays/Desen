# Tek origin üzerinde canlı deneme

## Gerekçe

Kurucu bu oturumda yalnız 8000 portunun kullanılmasını istedi. Eski planın
ayrı origin'lerle yaptığı ayrım bu talimatla birlikte uygulanamaz. Desen'de
backend bağlantısı geliştiricinin bindings dosyasıyla kurulur;
[kararlar](../decisions.md) 3 ve 11 gereği Tasks API'si editöre veya engine'e
özel bir sunucu davranışı eklemez.

## Karar

Web dosyaları ve demo `/api/tasks` rotası tek `127.0.0.1:8000` listener'ında
sunulur. Port doluysa açılış açıkça başarısız olur; başka porta geçmez.
Package, wasm ve bindings adresleri açık verilir. `prepare` yalnız
`target/trial-web/` dosyalarını üretir; canlı süreç başlatmaz. Archive gerçek
core paketleyicisiyle hazırlanır, demo server bu byte'ları sunar.

Kayıtlı playground belgesinin adresi owner/name içerir; `desen/tasks-trial`
başka adrestedir. Başlamadan mevcut belge ve last-good archive
`.work/backup/`'a yedeklenir;
playground kaynakları ve kayıt byte'ları değiştirilmez. Deneme sonunda
playground kendi açık package'ıyla yeniden yüklenir.

## Sınır

Web shell'in last-good archive cache'i bugün origin başına tek slottur.
Başarılı Tasks yüklemesi bu slotu güncelleyebilir; package kimliği onu
ayırmaz. `fallback=0`, hatalı trial'ın eski archive ile çalışmasını önler.
Bu aşama cache modelini değiştirmez ve canlı kabulü geçmiş sayılmaz.
Canlı web ve macOS kontrolleri hazır dosyalar üzerinden ayrıca yapılır.

# Tasarımcının tam arşivini çalıştırma

30 Eylül 2026 · Teknik karar.

MVP2’de uygulama denemesi, tasarımcının kaydettiği tam arşivi normal web shell’e verir. `scripts/trial.sh designed <archive> --bindings <file>` yalnız bu byte’ları sunar; Tasks cevap anahtarından dosya veya satır eklemez. Binding geliştiricinin açık dosyasıdır. Binding gerekmeyen tasarımlarda bu argument verilmez. `editor` aynı yöntemle sıradan `trials/editor.desen` tasarımını açar.

`prepare --editor` ve `prepare --designed <archive>` canlı süreç açmadan dosyaları hazırlar. Bütün canlı kipler yalnız 8000 kullanır. Shell URL’inde package, wasm ve `fallback=0` açıktır; eski başarılı arşiv yeni deneme yerine geçemez. Yeni editor/designed çalıştırmaları `target/trial-web/` altında taze staging dizinleri kullanır; eski çıktı içindeki bir girdi yeni hazırlıkta üzerine yazılmaz. Arşivin kendisi önceden hazırlanmış çıktı klasöründe bulunursa da aynı byte’lar korunur.

Archive helper’ın genel `--inspect` işlemi gerçek core archive codec’i ve checker ile tam dosya kümesini denetler ve gerçek package kimliğini döndürür. Script, deneme kimliğinin kayıtlı playground kimliğiyle çakışmasını reddeder. Engine’de package adına bağlı bir koşul yoktur. Inspect hiçbir kaynak dosyasını yeniden biçimlendirmez veya yazmaz.

Bu çalıştırma yolu, 08 §10’un canlı embedded preview’ını eklemez. Ayrı uygulama denemesi MVP2’nin mevcut kapsamıdır. H0/H4 insan ölçümleri kurucunun kendi oturumunda kaydedilecektir.

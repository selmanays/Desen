---
type: index
status: current
scope: desen-docs
---

# Desen Docs geliştirme kasası

Bu kasa geliştirici sitesinin nasıl üretildiğini anlatır. Kullanıcıya gösterilen İngilizce rehberler [content/](../content/) içindedir; Desen dilinin yetkili kuralı [kök spec](../.desen/sdk/docs/language/README.md), bugünkü motor desteği [kapsamdır](../.desen/sdk/docs/engine-scope.md).

| Konu | Kaynak |
| --- | --- |
| Repo, tüketici paket ve içerik hattı | [README](../README.md) |
| İlk kullanım | [Overview](../content/overview.md), [Install](../content/install.md) |
| Geliştirici akışı | [Workflow](../content/workflow.md) |
| HTTP bağlantısı örneği | [Bindings](../content/bindings.md), [bindings.json](../bindings.json) |
| Hazırlık ve doğrulama | [scripts/](../scripts/), [tests/](../tests/), [deployment.json](../deployment.json) |
| Metadata ve agent erişimi | [Ortak belge standardı](../.desen/sdk/docs/documentation.md) |

Düzenlenebilir site projesi App hesabının storage'ındadır. Buradaki `desen.package/` normal pull tüketicisidir; tasarımcı geçmişi eklenmez. Bağımsız çalıştırma `DESEN_CLI=/kurulu/desen sh scripts/run.sh`, kendi kontrolü `DESEN_CLI=/kurulu/desen sh scripts/check.sh` ile bu repo kökünden yapılır. Çalıştırma için kilitli SDK'nın genel proxy aracı kurulur; framework kaynağı derlenmez. İçerik sözleşmesi `read-document(document: text): text` döndürür; HTTP cevabı raw HTML veya record yerine Markdown taşıyan JSON string'dir.

Public Markdown'a kasa frontmatter'ı eklenmez; kullanıcıya giden içerik olarak işlenir. İçerikte desteklenmeyen özellik veya eski public sürüm iddiası yazılmaz. Kaynak dağıtım numarası ile gerçekten yayımlanmış kanal sürümü ayrı doğrulanır. [Bilgi görünümü](knowledge.base) bu geliştirme belgelerini filtreler; agent temel erişimde bu kasanın Markdown'ını doğrudan okur; monorepo'nun Obsidian sarmalayıcısı bu reponun zorunlu bağımlılığı değildir.

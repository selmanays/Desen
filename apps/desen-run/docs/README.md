---
type: index
status: current
scope: desen-run
---

# Desen Run geliştirme kasası

Agentlar her yeni oturum ve kullanıcı mesajında Obsidian üzerinden bu kasada belge keşfi ve okuma yapar; ilgili değişikliği belgesine işler ve geri okur. Bu zorunlu akışın bağımsız komutları [yerel AGENTS'tedir](../AGENTS.md). Araç erişiminin kurulmuş olması, kullanıldığı anlamına gelmez.

Run yayın sitesinin sıradan Desen tüketicisidir. Bu kasa tasarımın ve uygulama yapılandırmasının sahibidir; ortak registry, CLI ve dil kuralları [Desen kasasında](../.desen/sdk/docs/README.md) kalır.

| Konu | Kaynak |
| --- | --- |
| Kaynak ve tüketici akışı | [README](../README.md) |
| Yayımlanmış tasarım | [desen.package/](../desen.package/) |
| HTTP bağlantısı ve origin | [bindings.json](../bindings.json), [deployment.json](../deployment.json) |
| Yayın/geliştirici modeli | [Genel kararlar](../.desen/sdk/docs/decisions.md), public workflow (`apps/desen-docs/content/workflow.md`, ayrı uygulama reposu) |
| Ortak servis sınırı | [Canlı dağıtım kararı](../.desen/sdk/docs/decisions/live-app-deployment.md) |
| Belge/kanıt bakımı | [Belge standardı](../.desen/sdk/docs/documentation.md) |

Esas tasarım hesabın backend storage'ında kaydedilir; bu repo normal Publish → pull çıktısını kullanır. Run host'unda registry bulunması kaynak sahipliğini değiştirmez. Uygulamaya özel kopya, görünüm, origin ve hazırlık tarifi genel motora taşınmaz.

Çalıştırma `DESEN_CLI=/kurulu/desen sh scripts/run.sh`, bağımsız test kapısı kilitli SDK kurulumundan sonra `DESEN_CLI=/kurulu/desen sh scripts/check.sh` ile kendi kökünden yapılır. Runtime üst framework kaynağını derlemez. [Bilgi görünümü](knowledge.base) tür ve duruma göre listeler. Obsidian açıkken [yerel AGENTS'in](../AGENTS.md) CLI/MCP akışı uygulanır; Markdown dosya yedeği yalnız oradaki gerçek erişim koşullarıyla kullanılır; monorepo Obsidian sarmalayıcısı bağımsız Run reposunun zorunlu bağımlılığı değildir.

Yerel bilgi görünümünde kararlar, açık işler ve kabul bekleyenler de seçilebilir. İsteğe bağlı `work`/`acceptance` alanlarının değerleri ve bakım kuralı [yerel AGENTS](../AGENTS.md) içinde tanımlıdır; yalnız plan olan belge otomatik açık iş, agent testi insan kabulü sayılmaz.

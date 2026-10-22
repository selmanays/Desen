---
type: decision
status: current
scope: desen-app
---

# App AI auth bağımlılığı

Kurucunun önceki açık onayı yalnız App backend'inde `openidconnect = 4.0.1` kullanımını kapsar. Aynı sabit sürüm, `default-features = false` ve `reqwest-blocking`, `rustls-tls`, `timing-resistant-secret-traits` feature'ları [App Cargo.toml](../../Cargo.toml) içinde taşınır. Core/runtime/CLI ürünleri ve kurulu SDK'ya dış bağımlılık eklenmez. Argon2 hesap parolası sınırında kalır.

`openidconnect` MIT lisanslıdır. HTTPS istemcisi onun reqwest re-export'u ve rustls hattıdır; ayrı HTTP/JWT/crypto ürünü eklenmez. TLS doğrulaması, HTTPS-only, redirect kapatma ve host whitelist; OIDC/JWKS imza, issuer/audience/nonce ve access-token hash kontrolü App adapterinde açıktır. State/PKCE tek kullanımı, initiating auth oturumu, deadline, revokasyon, özel kalıcılık ve süreç sınırları App sorumluluğudur; kitaplık bunların yerine geçmez. [Kitaplık](https://docs.rs/openidconnect/4.0.1/openidconnect/), [lisans ve kaynak](https://github.com/ramosbugs/openidconnect-rs).

Bağımsız App Cargo.lock'ı offline üretildi. Rust1.90 ile tam `cargo metadata --offline --locked --format-version 1` çözümlemesi, önceki onaylı 243 crates.io paketinin sürüm/source/checksum ve gerçekleşen feature kümelerinin birebir korunduğunu doğruladı; Argon2/OIDC doğrudan feature seçimleri de aynı. Bağımsız App ve kurulu SDK'nın first-party yolları/sürümleri eski workspace'ten farklıdır; monorepo lock'u kopyalanmadı. Bu metadata doğrulaması indirme, derleme veya test çalıştırmadı. API anahtarıyla ayrı faturalandırmaya fallback yapılmaz. Kütüphane onayı sağlayıcı abonelik kapsamı, OSS/ticari uygunluk veya dağıtım izni değildir; [sağlayıcı sınırları](../ai-providers.md) geçerlidir.

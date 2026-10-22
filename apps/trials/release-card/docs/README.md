---
type: guide
status: current
scope: trials
---

# App içinde oluşturulan yayın denemesi

Agentlar her yeni oturum ve kullanıcı mesajında Obsidian üzerinden bu kasada belge keşfi ve okuma yapar; ilgili değişikliği belgesine işler ve geri okur. Bu zorunlu akışın bağımsız komutları [yerel AGENTS'tedir](../AGENTS.md). Araç erişiminin kurulmuş olması, kullanıldığı anlamına gelmez.

Release card, gerçek App kontrolleriyle oluşturulup kaydedilen/yayımlanan küçük denemedir. Düzenlenebilir proje ve geçmişi App hesabının storage'ındadır; buradaki `desen.package/` normal CLI pull ile alınmış geliştirici tüketicisidir. Eski test ve npm sonuçları [tarihli kayıtta](archive/authoring-and-publication-2026-10-21.md) korunur; güncel kanal veya kapı sonucu değildir.

**21 Ekim sürüm kimliği dönüşümü.** Tarihli ürün numaraları kurucunun açık isteğiyle `0.x` kataloğuna eşlendi. [Özgün belge ve dönüşüm kaydı](../../../../artifacts/20261021-development-versioning/history-document-originals/catalog.json) önceki kimlikleri ve hash'leri korur; bu dönüşüm eski testleri yeni baytlarla yapılmış saymaz. Yerel operatör kanıt arşivi bağımsız tüketici klonuna taşınmayabilir.

## Bugün yeniden deneme

1. Çalışan Desen App'i aç ve giriş yap.
2. Hesabın proje listesinden mevcut Release card projesini aç. Kaynak ve kalıcı geçmiş birlikte gelir. Başka bir hesapta yeni kopya istenirse Open project ile tüketici [desen.package/](../desen.package/) içe aktarılır; bu eylem eski history'yi taşımaz.
3. Başlık/rengi düzenle; gerçek Save now ve autosave hesaptaki projeye yeni revision yazar. Repo tüketici paketini veya arşivlenmiş kanıtı yerinde güncellemez.
4. Publish'te kayıtlı revision'ı yayımla; gerçek Copy command'ını geliştiriciyle paylaş. Geliştirici normal pull/check/run kullanır.

```text
release-card/            # geliştiricinin tüketici reposu
  desen.package/
  bindings.json
  docs/
```

21 Ekim'de eski `project/`, geçmişi koruyan operatör aktarımı ile hesaba alındı; eski geçmişin yedi değişmez dosyası byte olarak korundu. Kaynak/history dosyaları elle üretilmez. Tasarımın buton gövdesi ve metni ayrı Thing'lerdir; tıklama kendi state'ini değiştirir. Bu arayüzün ayrıca uygulama backend'i yoktur.

## Geliştirici tüketicisi

Bu tüketici reposunun kökünden:

```sh
desen pull desen/release-card --registry http://127.0.0.1:8000/
desen check
```

22 Ekim yerel Save → Publish → normal CLI pull/check/register akışında dönen sürüm `0.1.1` oldu; [yeni makbuz](../../../../artifacts/20261021-development-versioning/project-version-migration.json) kayıtlı kaynakla tüketicinin byte eşliğini, bindings'in korunmasını ve eski başla Save isteğinin `409` ile reddini doğrular. Komut `owner/name` kimliği alır; `@version` seçicisi desteklenmez.

21 Ekim'in önceki Publish → normal pull/check/register kaydı geliştirme kataloğunda `0.1.0` olarak gösterilir; o tarihli sonuç bugünkü `0.1.1` kaynağını doğrulamaz. Geliştiricinin `bindings.json` API adresi gerçek yerel origin olan `http://127.0.0.1:8000` olarak yapılandırıldı; CLI bunu App adresinden bulmaz. Eski aktarımın kanıt sınırı [tarihli kayıttadır](archive/authoring-and-publication-2026-10-21.md).

Komuttaki registry gerçek yayın makbuzundan alınır; public yayın için varsayılan `https://desen.run/` geçerlidir. İlk çekiş repo köküne `desen.package/` ve kardeş `bindings.json` getirir, designer history içermez. `desen.app` editörün adresidir; registry adresi değildir. Aynı cihazda UI denemesi için önce App'in 8000 sunucusunu durdur, sonra bu tüketici kökünde `desen run` kullan; ikinci UI portu açma.

## Bağımsız kontrol ve kaynak sınırı

```sh
DESEN_CLI=/absolute/path/desen sh scripts/check.sh
```

Bu normal CLI tüketicisidir; Rust SDK veya parent checkout gerekmez. Kontrol gerçek paket/bindings'i ve geçici kopyada formatter eşliğini sınar. Düzenlenebilir esas proje App hesabındadır; bu kaynak kopyasında history bulunmaz. Dilin yetkili kuralları Desen altyapı reposuna aittir; burada olmayan bir `.desen/sdk` kurulumu varsayılmaz. Public geliştirici kullanım rehberi [Desen Docs](https://desen.run/docs/) üzerinden okunabilir.

Eski kaynak, ekran görüntüleri, hash makbuzları ve yayın sayıları [tarihsel kayıtta](archive/authoring-and-publication-2026-10-21.md) korunur. Bunlar yeni bağımsız kapı veya insan kabulü diye sunulmaz.

## Scripts ve tools yerleşimi

Önce kaynak sahibi seçilir; bu uygulamanın işi kendi reposunda kalır. `scripts/` repo iş akışının kurulum, başlatma ve kontrol girişlerini, küçük yerel koruyucuları ve önkoşullarını taşır. Uzmanlaşmış yeniden kullanılabilir araç kodu `tools/` içindedir: mevcut `tools/<konu>/` ailesi kullanılır; birlikte çalışan araçlar test, destek modülü, veri ve belgeleriyle gruplanır. Uygun ailesi olmayan tek bağımsız araç doğrudan `tools/` altında kalabilir; sırf araç olduğu için alt klasör açılmaz. Yalnız o aracı derleyen veya sınayan yardımcı yanında kalır. Dil, uzantı ve uzunluk yer seçme ölçütü değildir; sırf düzen için boş klasör veya ince sarmalayıcı eklenmez. Yeni dosyadan önce mevcut sahip ve README incelenir; taşıma çağıranları, belgeleri ve ilgili kontrol kapısını birlikte günceller. [Yerel AGENTS](../AGENTS.md#scripts-and-tools-placement) ayrıntılı kuraldır; üst checkout veya kardeş uygulama aranmaz.

Yerel bilgi görünümünde kararlar, açık işler ve kabul bekleyenler de seçilebilir. İsteğe bağlı `work`/`acceptance` alanlarının değerleri ve bakım kuralı [yerel AGENTS](../AGENTS.md) içinde tanımlıdır; yalnız plan olan belge otomatik açık iş, agent testi insan kabulü sayılmaz.

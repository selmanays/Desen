---
type: specification
status: current
scope: core
---

# Packages

Bir tasarım paketinde hangi dosyanın nerede duracağını belirler. Kaynak, geliştirici bağlantısı ve tasarımcı geçmişi farklı sorumluluklardır. Bu bölüm normatiftir.

Bu bölüm bir design package'ın diskteki biçimini tanımlar: klasör düzeni ve dosya kuralları, dosya türleri ve language header, namespace'ler, manifest, dependency'ler ve vendoring, asset'ler ve font'lar, ve token'a hazır biçim olan variables dosyaları. Dosyaların satır grameri [01-syntax](01-syntax.md)'tedir. Thing'lerin, state'in, contract'ın, ifadelerin ve type'ların anlamı kendi bölümlerindedir; bu bölüm onlara bağlantı verir.

## 1. Package klasörü

1. Package bir klasördür. Araçların yeni kaynak klasörü adı `desen.package`'tır; içindeki Desen dosyalarının uzantısı `.dsn`'dir. Kayıtlı tasarımcı projesinin kaynakları `<proje>/desen.package/`, geliştirici ilk çekişi repo kökündeki `desen.package/` altında durur. Tasarımcı geçmişi kaynakla kardeştir; geliştirici çekişine girmez. Birden fazla tasarım için geliştirici `--package` ile kaynak hedefini açıkça seçer ([09](09-engine-publish-security.md) §11). Engine klasörün adına bakmaz; package'ı manifest'teki `owner/name` tanımlar (§5.2). Önceden oluşturulmuş `<name>.desen` klasörleri okunabilir; araçlar kullanıcının mevcut dosyalarını kendiliğinden taşımaz.
2. Klasörde sadece şu girişler bulunur:

| Path | İçerik | Var olması |
|---|---|---|
| `package.dsn` | manifest (§5) | zorunlu (D6007) |
| `contract.dsn` | contract type'ları, `data` ve `action` üyeleri ([04](04-state-data-contract.md)) | isteğe bağlı; yoksa contract boştur |
| `types.dsn` | package type'ları ([05](05-expressions-types-functions.md)) | isteğe bağlı |
| `variables/<collection>.dsn` | bir variable collection (§8) | isteğe bağlı |
| `pages/<page>.dsn` | boş olabilen bir çalışma alanı; bağımsız üst düzey thing'ler | isteğe bağlı |
| `templates/<name>.dsn` | bağımsız tekrar kullanılabilir thing tanımı | isteğe bağlı |
| `samples/<member>.dsn` | bir contract üyesinin sample'ı ([04](04-state-data-contract.md)) | isteğe bağlı |
| `assets/images/<name>.png`, `<name>@2x.png`, `<name>@3x.png` (ya da `.jpg`) | bir image ve density variant'ları (§7.3, §7.4) | isteğe bağlı |
| `assets/vectors/<name>.svg` | bir vector (§7.2) | isteğe bağlı |
| `assets/fonts/<family>/<weight>.ttf`, `<weight>-italic.ttf` | bir font family'nin face'leri (§7.5) | isteğe bağlı |
| `packages/<alias>/` | vendor edilmiş bir `uses` dependency'si (§6.2) | araçlar yazar, salt okunur |
| `embedded/<owner>/<name>@<x.y.z>/` | vendor edilmiş bir embedded package (§6.5) | araçlar yazar, salt okunur |

3. `bindings.json` package'ın parçası değildir. Geliştiricinin reposunda, package klasörünün dışında durur ([04](04-state-data-contract.md)). Package klasöründeki bir `bindings.json` D6001'dir.
4. Language 1'de `examples/` ve `tests/` klasörleri yoktur (D6001).
   - Bir template'in ya da screen'in editor'deki örnekleri root'undaki `structure.example` property'sinden gelir ([03](03-things.md) §6).
   - Package test dosyaları language 1'in dışındadır. Engine testleri Rust test suite'indedir.

## 2. Dosya kuralları

1. **Gizli girişler.** Adı `.` ile başlayan her dosya ve klasör, her derinlikte, bütün okuyucularca yok sayılır.
   - Package hash'ine ve archive'a girmez ([09](09-engine-publish-security.md)).
   - Hiçbir araç böyle bir giriş yazmaz.
   - `.DS_Store`, `.git` ve `.desen-merge` bu kurala girer.
2. **Bilinmeyen girişler.** §1'deki düzene uymayan her dosya ve klasör D6001'dir. Buna şunlar dahildir:
   - düzende olmayan bir alt klasör;
   - düzende olmayan bir uzantı. `.jpeg` uzantısının fix-it'i dosyayı `.jpg` olarak yeniden adlandırır. Başka bir biçimin (`.webp`, `.gif`, `.otf`, `.woff2` gibi) diagnostic'i onun nasıl dönüştürüleceğini söyler;
   - stem'i NAME ([01](01-syntax.md)) olmayan bir `.dsn`, image ya da vector dosyası;
   - hiçbir `uses` alias'ına karşılık gelmeyen bir `packages/<alias>/` klasörü;
   - hiçbir `structure.package.source` metninin adlandırmadığı bir `embedded/…` klasörü;
   - normal dosya olmayan bir giriş: symbolic link ya da device ([09](09-engine-publish-security.md) §7.1).

   Font dosyalarının ve family klasörlerinin adları §7.5'e tabidir (D6306).
3. **Dosya başlıkları.**
   - `templates/`, `variables/` ve `samples/` altındaki her dosya, klasörünün türünden tam olarak bir declaration taşır (§3). `pages/` altındaki dosya bir `page` başlığı ve sıfır ya da daha çok üst düzey `thing` taşır.
   - `contract.dsn` sadece `type`, `data` ve `action` declaration'ları taşır. `types.dsn` sadece `type` declaration'ları taşır.
   - Başka türden bir declaration, ya da tek declaration'lık bir dosyada ikinci bir declaration D6002'dir.
   - Page başlığının, template root'unun, collection ve sample başlığının adı dosyanın stem’ine eşittir (D6004); page’in thing adları bağımsızdır. Fix-it dosyayı yeniden adlandırır.
4. **Boş ve eksik dosyalar.** Hiç declaration'ı olmayan bir `.dsn` dosyası, yani boş ya da sadece yorumdan oluşan bir dosya, D6006'dır. `package.dsn` yoksa D6007'dir.
5. **Dosya adı olan adlar.** Page, template, collection, sample, image ve vector stem'i, font family ve dependency alias adları bir dosya ya da klasör adı olur. Her biri için:
   - en çok 64 karakterdir;
   - grubunda ASCII case folding altında tektir; page'ler kendi grubudur (§4);
   - case folding altında bir Windows device adı değildir: `con`, `prn`, `aux`, `nul`, `com1`–`com9`, `lpt1`–`lpt9`.

   İhlal D6005'tir.
6. **Boyut sınırları.** Aşılan her sınır D6008'dir.
   - bir `.dsn` dosyası: en çok 1 MiB;
   - bir asset dosyası: en çok 16 MiB;
   - package'ın kendi dosyaları (`packages/` ve `embedded/` hariç): toplam en çok 64 MiB;
   - klasörün tamamı: en çok 256 MiB.
7. **Belgede path yoktur.** Package'ın belgesi (`desen::Package`, [08](08-document-editor.md)) dosya path'i tutmaz. `format-package` klasörü declaration türlerinden ve adlardan yeniden kurar. Vendor edilmiş klasörler byte byte korunur (§6.2).

## 3. Dosya türleri ve language header

### 3.1 Dosya türleri

Bir dosyanın türünü bulunduğu yer belirler. İlk declaration satırı bu türe uyar; uymazsa D6002'dir.

| Dosya | İlk satırı | İçeriği | Anlamı |
|---|---|---|---|
| `package.dsn` | `desen N`, sonra `package owner/name` | manifest | §5 |
| `contract.dsn` | `type`, `data` ya da `action` | contract declaration'ları | [04](04-state-data-contract.md) |
| `types.dsn` | `type` | package type'ları | [05](05-expressions-types-functions.md) |
| `variables/<c>.dsn` | `variables c: T` | bir collection | §8 |
| `pages/<p>.dsn` | `page p` | optional `placements`, ardından sıralı üst düzey thing'ler | [03](03-things.md), [08](08-document-editor.md) |
| `templates/<t>.dsn` | `thing t` | `structure.template: true` taşıyan tek root ve alt ağacı | [03](03-things.md) |
| `samples/<m>.dsn` | `sample m` | bir sample | [04](04-state-data-contract.md) |

- Manifest, contract, types, variables ve samples dosyaları bir tasarımı değil package'ı anlatır. Bu yüzden `thing` ile başlamazlar ve kendi declaration satırlarıyla yazılırlar.
- Page bir thing, scope ya da runtime parent değildir. Page adı dosya adıyla aynıdır; thing adları ondan bağımsızdır. `structure.screen: true` üst düzey thing'e screen rolü verir ([03](03-things.md)); bu rolü taşımayan thing sıradandır. Bir page boş olabilir, birden çok screen ve sıradan thing taşıyabilir. Template page'den bağımsız bir tekrar kullanım tanımıdır; kendi `templates/<name>.dsn` dosyasında durur ve page'e `structure.instance` ile yerleştirilir.
- `placements` page'in editör yerleşim verisidir: üst düzey thing adından sonlu `{ x, y }` sayıları içeren bir noktaya map. Thing'in `geometry.position` satırlarını, runtime yerleşimini ya da viewport'unu değiştirmez. Eksik yerleşim `{ x: 0, y: 0 }` demektir. Sonlu sayı olmayan koordinat veya yanlış point biçimi parse sırasında D2406’dır; aynı page’de bulunmayan bir üst düzey thing’i adlandıran key D1007’dir.

**Eski screen kaynaklarını içe alma.** Desen App sürümü okuyucusu eski `screens/<name>.dsn` dosyalarını tek yönlü olarak page modeline alır ve root’una `structure.screen: true` ekler. `templates/` canonical ve bağımsız kalır. `format-package`, page'leri `pages/`, template tanımlarını `templates/` altında yazar. `desen fmt` dosya başına çalışır, klasör taşımaz ve kabul ettiği eski screen dosyasının biçimini korur.

### 3.2 Language header

1. `package.dsn`'in ilk satırı language header'dır: `desen N`. Satırın tam byte biçimi ve onu okuyan sabit mini-reader [01](01-syntax.md)'dedir (D0114).
2. N, package'ın bütün dosyalarının language major'üdür. Header sadece `package.dsn`'de bulunur. Başka bir dosyadaki header D0114'tür.
3. Engine'in çalıştırmadığı bir major D6009'dur. Bir engine'in hangi major'leri çalıştırdığı [09](09-engine-publish-security.md)'dadır.
4. Vendor edilmiş ve embedded her package'ın kendi `package.dsn`'i ve kendi header'ı vardır. Onların major'ü N ya da N−1'dir (§6.1, §6.5).
5. `desen N` ile `package` satırı arasındaki yorumlar manifest'in `before` note'udur. `package.dsn`'in file head'i yoktur ([01](01-syntax.md), [08](08-document-editor.md)).

## 4. Namespace'ler

1. Import yoktur. Her ad bir gruba aittir ve grubunda tektir (D1105).

| Grup | Üyeleri | Başka bir package'tan erişim |
|---|---|---|
| pages | page adları | hiçbir zaman |
| roots | page'lerde işaretlenmiş screen'ler ve bağımsız template tanımları (package genelinde tek grup) | template'ler `alias::name` ile, sadece `structure.instance`'ta ([03](03-things.md)); screen'ler hiçbir zaman |
| types | `contract.dsn` ve `types.dsn` type'ları (tek grup) | `alias::Type` |
| collections | variable collection'ları | language 1'de hiçbir zaman (§8.9) |
| members | contract'ın `data` ve `action` üyeleri (tek grup) | hiçbir zaman |
| samples | sample'lar; her biri üyesinin adını taşır | hiçbir zaman |
| images | image stem'leri | `alias::name` |
| vectors | vector stem'leri | `alias::name` |
| fonts | font family'leri | `alias::name` |

2. **Başka bir package'a erişim.** Bir package `alias::` önekini sadece kendi `uses` alias'ları için yazabilir (D1106). Qualified bir adın neye çözüldüğü [05](05-expressions-types-functions.md)'tedir.
3. **Bare yazılan adlar.** Screen ve template adları (`entry: home`, `structure.instance: button`, `navigate settings`), image ve vector stem'leri (`content.vector: arrow-up`) ve font family adları (`content.text.font: inter`) değer pozisyonunda bare yazılır. Bu yüzden her biri symbol member kuralına uyar ([01](01-syntax.md)):
   - küçük bir ASCII harfle başlar;
   - ifadelerde ayrılmış bir kelime, built-in bir type adı, `bind` ya da `_` değildir.

   İhlal D1005'tir. Bare bir adın bir symbol mü, bir asset mi, bir screen mi yoksa bir template mi olduğunu checker beklenen type'a göre seçer ([05](05-expressions-types-functions.md)).
4. **`desen`.** `desen::` öneki engine type'larına ayrılmıştır (`desen::Point`). `desen` bir `uses` alias'ı olamaz (D6107).

## 5. Manifest

### 5.1 Biçim

Manifest `package.dsn`'dir: header, `package owner/name` satırı ve onun altındaki item'lar. Grameri [01](01-syntax.md)'dedir. Bir app'in canonical manifest'i:

```
desen 1

package acme/chat
  version: "3.2.0"
  engine: "1.4"
  entry: chat-app
  uses
    icons: "acme/icons@1.3.0"
    ui: "acme/ui@2.1.0"
```

Bekleyen rename'leri olan bir library'nin manifest'i:

```
desen 1

package acme/ui
  version: "2.1.0"
  engine: "1.2"
  uses
    icons: "acme/icons@1.3.0"
  renames
    template chip -> tag
    parameter button.$label -> button.$text
    event menu.select -> menu.choose
```

### 5.2 Package kimliği

- `package owner/name` package'ın registry'deki kimliğidir.
- `owner` ve `name` ayrı ayrı `[a-z0-9]+(-[a-z0-9]+)*` biçimindedir ve her biri en çok 64 karakterdir (D6103).
- Kimlik persistence adreslerine ([04](04-state-data-contract.md)) ve `bindings.json`'ın `package` anahtarına girer.

### 5.3 Item'lar

1. Item'lar şu sırayla yazılır ve her biri en çok bir kez bulunur: `version`, `engine`, `entry`, `uses`, `renames`.
2. `version` ve `engine` zorunludur.
3. Başka bir item, iki kez yazılmış bir item, sırası bozuk bir item ya da eksik bir zorunlu item D6102'dir. `overrides` language 1'de bir item değildir (§8.9); parser onu bilinmeyen item olarak bildirir ([01](01-syntax.md) §6.3).

| Item | Kural |
|---|---|
| `version` | `"MAJOR.MINOR.PATCH"`: ondalık, baştaki sıfırlar olmadan, pre-release ya da build eki olmadan (D6104). `"0.0.0"` package'ın hiç yayınlanmadığını gösterir. Değeri sadece publish yazar ve [09](09-engine-publish-security.md)'daki semver kurallarıyla hesaplar. |
| `engine` | `"MAJOR.MINOR"`. MAJOR header'daki N'ye eşittir (D6105). Değer package'ın hesaplanan required engine'ine eşittir ([09](09-engine-publish-security.md)); eskimiş bir değer D6101'dir ve fix-it'i vardır. Editor değeri her kayıtta, publish de check'ten önce yeniden yazar; tasarımcı D6101 görmez. `desen fmt` bu değeri değiştirmez. |
| `entry` | Çalıştırılacak screen'in adıdır. Varsa o thing `structure.screen: true` taşır ve required parameter'ı yoktur (D6106). Entry'siz belge düzenlenebilir bir taslaktır; çalıştırma entry gerektirir. Bir thing'i screen yapmak entry'yi kendiliğinden yazmaz. |
| `uses` | Dependency pin'leri, satır başına bir tane, alias'a göre sıralı (§6.1). |
| `renames` | Son yayınlanan version'dan beri yapılan yeniden adlandırmalar (§5.5). |

### 5.4 Package türleri

| | App | Library |
|---|---|---|
| `entry` | var | yok |
| screen tanımları | olabilir | yayınlanan library'de olamaz (D6112) |
| `contract.dsn` ve contract üyeleri | olabilir | olamaz (D6112) |
| `samples/` | olabilir | olamaz (D6112) |
| `pages/`, `types.dsn`, `variables/`, `assets/` | olabilir | olabilir |
| bir `uses` dependency'si olmak | olamaz (D6108) | olabilir |
| embedded package olmak | olabilir | olabilir ([schema/05](schema/05-motion-responsive-system-structure.md)) |

Entry'siz taslağın screen içermesi editörde hata değildir; library yayınlama ve dependency doğrulaması library kısıtlarını ayrıca uygular. Bu yüzden bir app başka bir package'ın içinde sadece embedded çalışır. Library'lerin contract'ı olmadığı için network erişimleri de yoktur.

### 5.5 Renames

`renames`, package'ın son yayınlanan version'ından beri yeniden adlandırılan ve başka bir yerde adıyla anılan item'ları listeler. Host'lardaki `desen upgrade` ve release PR'ındaki `bindings.json` anahtar taşımaları bu satırları okur ([09](09-engine-publish-security.md), [04](04-state-data-contract.md)).

Bir satır `kind old -> new` biçimindedir:

| Kind | Adın biçimi | Kullanan package |
|---|---|---|
| `template` | `NAME` | library |
| `parameter` | `NAME.$param`: bir template'in ya da screen'in parameter'ı | library (template'ler), app (screen'ler) |
| `event` | `template.event` | library |
| `type` | `TYPENAME` | ikisi de: bir library type'ı ya da bir contract type'ı |
| `field` | `Type.field` | ikisi de |
| `image`, `vector`, `font` | `NAME` | library |
| `screen`, `data`, `action` | `NAME` | app |

1. Editor, son yayınlanan version'da var olan bir item'ı yeniden adlandırdığında bir rename satırı yazar.
2. Rename zincirleri birleşir: `a -> b` ve ardından `b -> c`, `a -> c` olur. Bir item eski adına döndürülürse satırı silinir.
3. İki taraf aynı kind'ı ve aynı biçimi kullanır. Sol taraf son yayınlanan version'daki bir item'ı, sağ taraf bu version'daki bir item'ı adlandırır.
4. Satırlar yazıldıkları sırayı korur.
5. Publish satırları yeni version'a yazar ve çalışma kopyasından siler ([09](09-engine-publish-security.md)).
6. Şunlar D6110'dur:
   - iki kez görünen bir kaynak ya da hedef;
   - yanlış bir biçim;
   - package türünün kullanamadığı bir kind, ya da tablodaki kind'lardan biri olmayan bir kind;
   - bilinmeyen bir kaynak ya da hedef. Bilinmeyen kaynak kontrolü sadece registry'ye ulaşılabildiğinde çalışır.

## 6. Dependency'ler ve vendoring

### 6.1 Pin'ler ve alias'lar

1. Bir `uses` entry'si `alias: "owner/name@MAJOR.MINOR.PATCH"` biçiminde tam bir pin'dir. Kötü biçimli bir pin D6107'dir.
2. Alias bir NAME'dir. Aynı alias'ı iki kez yazmak D0106'dır ([01](01-syntax.md) §7.13). Alias `desen` olamaz ve her `owner/name` en çok bir kez pin'lenir (D6107).
3. Hedef bir library'dir ve language major'ü N ya da N−1'dir (D6108).

### 6.2 Vendoring

1. Hedefin yayınlanmış klasörü olduğu gibi `packages/<alias>/`'a kopyalanır. Buna hedefin kendi `packages/` ve `embedded/` klasörleri de dahildir; transitive dependency'ler bu yüzden iç içe durur: `packages/ui/packages/icons/`.
2. Editor ve `desen upgrade` bir pin eklendiğinde ya da değiştiğinde vendor eder. Publish, eksik kalan her pin'i vendor eder ([09](09-engine-publish-security.md)).
3. Vendor edilmiş byte'lar registry'deki yayınlanmış version'a eşittir. Eşit değilse, ya da bir pin'in klasörü yoksa, D6111'dir.
   - Eksik klasörü `check` her zaman bildirir.
   - Byte farkını publish her zaman, `desen check` ise registry'ye ulaşabildiğinde kontrol eder.
4. `packages/` ve `embedded/` iç içe geçmesi 8 seviyeyi aşamaz (D6108).
5. Araçlar vendor edilmiş bir klasörü hiçbir zaman düzenlemez ya da yeniden biçimlendirmez. Editor onu salt okunur gösterir. `format-package` onun byte'larını olduğu gibi yazar ([08](08-document-editor.md)).
6. Required engine vendor edilmiş package'ları da kapsar ([09](09-engine-publish-security.md)).

### 6.3 Görünürlük

1. Bir package bir dependency'nin şunlarını adlandırabilir: template'lerini (`structure.instance: ui::button`), `types.dsn` type'larını (`ui::Size`) ve asset'lerini (`ui::check`, `ui::inter`).
2. Transitive bir dependency host'a görünmez. Onun template'leri, type'ları ve asset'leri host'a sadece doğrudan dependency'nin yerleştirdikleri aracılığıyla ulaşır.
3. Transitive bir type'ın değerleri yine de literal olarak verilebilir; bunu yapısal assignability sağlar ([05](05-expressions-types-functions.md)).
4. Bir dependency hiçbir zaman screen içermez; `open` ve `navigate` sadece bu package'ın screen'lerini hedefler ([06](06-behavior.md)).

### 6.4 Diamond'lar

1. Vendor edilmiş her kopya bağımsız bir package örneğidir: kendi variables'ı, type'ları ve asset'leri vardır.
   - Örnek: host `icons@2.0.0`'ı, `ui` ise `icons@1.3.0`'ı kullanır. `packages/icons/` ile `packages/ui/packages/icons/` ayrı kopyalardır ve hiçbir zaman çakışmaz.
2. Kopyalar içerik hash'i başına bir kez derlenir ve sadece kod olarak paylaşılır.
3. Mode axis adları bütün kopyalarda ortaktır ([04](04-state-data-contract.md)).

### 6.5 Embedded package'lar

1. Bir `structure.package.source` literal bir `"owner/name@x.y.z"` metni olduğunda ([schema/05](schema/05-motion-responsive-system-structure.md)), o version `embedded/<owner>/<name>@<x.y.z>/`'e vendor edilir.
2. Editor kaynak metni eklendiğinde ya da değiştiğinde, publish eksik kalan her kaynağı vendor eder. Kaynak runtime'da hiç fetch edilmez.
3. Embedded bir package bir app ya da bir library olabilir. Language major'ü N ya da N−1'dir (D6108).
4. §6.2'nin 3.–5. kuralları embedded klasörler için de geçerlidir (D6111, D6108).

## 7. Asset'ler

### 7.1 Referanslar

1. Bir asset, type'ının beklendiği her yerde stem'iyle bare yazılır: `content.image: banner`, `content.vector: arrow-up`, `content.text.font: inter`. Bir dependency'nin asset'i `alias::stem` ile yazılır.
2. Bare bir adı checker beklenen type'a göre bir asset'e, bir symbol'e, bir screen'e ya da bir template'e çözer. Çözümleme ve diagnostic'leri (D1004, D1107) [05](05-expressions-types-functions.md)'tedir.
3. Image'lar, vector'ler ve font'lar ayrı gruplardır (§4). `arrow.png` ile `arrow.svg` birlikte bulunabilir; ikisini de kabul eden bir pozisyonda bare `arrow` D1004'tür.

```
thing welcome
  layout.flow: vertical

  thing banner
    content.image: banner

  thing title
    content.text.value: "Welcome"
    content.text.font: inter
    content.text.weight: 600

  thing done
    content.vector: ui::check
```

### 7.2 Vector'ler (`.svg`)

1. **XML.** Dosya UTF-8 XML 1.0'dır.
   - Yasaktır: DOCTYPE, entity declaration'ları, beş önceden tanımlı entity ve sayısal karakter referansları dışındaki referanslar, XML declaration dışındaki processing instruction'lar ve CDATA.
   - XML yorumları yok sayılır.
2. **Root.** Root, SVG namespace'indeki `<svg>`'dir. Başka bir namespace bulunamaz.
3. **Element'ler.** `svg`, `g`, `path`, `rect`, `circle`, `ellipse`, `line`, `polyline`, `polygon`.
4. **Attribute'lar.** Sadece şunlar, SVG'nin element üzerinde izin verdiği yerde:
   - root'ta `viewBox` (zorunlu), `width` ve `height`;
   - geometri: `d x y width height rx ry cx cy r x1 y1 x2 y2 points`;
   - yok sayılan `id`;
   - sunum: `fill fill-opacity fill-rule stroke stroke-width stroke-opacity stroke-linecap stroke-linejoin stroke-miterlimit stroke-dasharray stroke-dashoffset opacity transform`.
5. **Değerler.**
   - Uzunluklar birimsiz ya da `px`'tir.
   - Paint'ler `none`, `currentColor` ya da 3, 4, 6 veya 8 haneli hex'tir. `currentColor`'ın değerini `content.vector.fill` verir ([schema/02](schema/02-appearance-content.md)).
   - Transform'lar `matrix translate scale rotate skewX skewY`'dir.
   - Sunum attribute'ları `g` boyunca SVG'nin tanımladığı gibi miras alınır.
6. **Sınırlar.** En çok 10.000 element, 32 iç içe geçme derinliği ve 1 MiB path verisi.
7. Her ihlal D6301'dir. Diagnostic, sorunlu yapıyı adlandırır ve onun dışa aktaran araçta düzleştirilmesini ya da dönüştürülmesini önerir.

### 7.3 Image'lar (`.png`, `.jpg`)

1. **PNG.** PNG 1.2'nin her color type'ı ve bit derinliği, Adam7 interlacing dahil.
   - `tRNS` uygulanır.
   - Renk uzayı chunk'ları (`gAMA cHRM sRGB iCCP`) yok sayılır; piksel'ler sRGB kabul edilir.
   - Bir APNG'nin varsayılan görüntüsü gösterilir; animasyon chunk'ları yok sayılır.
2. **JPEG.** Baseline ve progressive Huffman, 8-bit hassasiyet, 1 component (gri) ya da 3 component (YCbCr), her chroma subsampling.
   - EXIF orientation uygulanır.
   - ICC profilleri yok sayılır.
   - Arithmetic coding, 12-bit, lossless, CMYK ve YCCK D6302'dir.
3. **Bozuk dosyalar.** Bozuk ya da yarım bir dosya (bir CRC hatası, bozuk bir marker) D6302'dir.
4. **Sınırlar.** Genişlik ve yükseklik ayrı ayrı en çok 16.384, genişlik × yükseklik en çok 67.108.864'tür (D6303). Aynı sınırlar runtime'da kullanıcı dosyalarına ve indirilen image'lara da uygulanır ([schema/02](schema/02-appearance-content.md)).

### 7.4 Density variant'ları

1. `name.png`, `name@2x.png` ve `name@3x.png`, `name` stem'inin 1, 2 ve 3 density'li variant'larıdır. Hepsi tek bir asset'tir.
2. Bir stem'in bütün variant'ları aynı uzantıyı kullanır (D6304).
3. **Logical size**, en düşük density'li variant'ın piksel boyutunun density'sine bölümüdür. Her variant'ın piksel boyutu, logical size × density'ye 1 px içinde eşittir (D6304).
4. Paint sırasında hangi variant'ın seçildiği ve `content.image.natural-size` [schema/02](schema/02-appearance-content.md)'dedir.

### 7.5 Font'lar (`.ttf`)

1. **Family.** `assets/fonts/` altındaki her klasör bir font family'dir; klasörün adı family'nin adıdır (`assets/fonts/inter/` → `inter`).
2. **Face dosyaları.** Bir face `<weight>.ttf` ya da `<weight>-italic.ttf`'tir. Weight, baştaki sıfırlar olmadan 1 ile 1000 arasında bir tamsayıdır. Bir family en az bir düz (italic olmayan) face içerir. Family klasörü NAME değilse, bir dosya adı bu biçime uymuyorsa ya da düz face yoksa D6306'dır.
3. **Outline'lar.** Sadece TrueType `glyf` outline'ları.
4. **Zorunlu tablolar.** `cmap` (Unicode, subtable 4 ya da 12), `head hhea hmtx maxp loca glyf OS/2 post`.
5. **Varsa kullanılan tablolar.** `kern GDEF GSUB GPOS`, ve renkli glyph'ler için `CPAL` ile `COLR` version 0.
6. **Yok sayılan tablolar.** Bütün hinting tabloları ve instruction'lar (`fpgm prep cvt`), ve `name`.
7. **Reddedilenler.** `CFF`, `CFF2`, variable font'lar (`fvar gvar`), bitmap renkli font'lar (`sbix CBDT`), collection'lar (`ttcf`), WOFF ve WOFF2 D6305'tir. Diagnostic bir dönüştürme önerir.
8. Weight eşleştirme, italic, fallback zinciri ve glyph seçimi [schema/02](schema/02-appearance-content.md)'dedir.

### 7.6 Engine'in font family'leri

1. Her engine üç family taşır: `sans`, `mono` ve `emoji`. Face'leri ve kapsadıkları karakterler engine sabiti `BUNDLED_FONTS`'tur ([07](07-runtime.md)). Byte'ları her engine version'ı için sabittir; değiştirmek yeni bir engine minor'ü gerektirir.
2. `sans`, `mono` ve `emoji` package font klasörü adı olamaz (D6003).
3. `BUNDLED_FONTS`'un kapsamadığı bir yazı sistemine (CJK, Arapça, İbranice, Hint ve Tay yazıları gibi) ihtiyaç duyan bir package o yazı sistemi için bir font taşır. Platform font'ları hiçbir zaman kullanılmaz.
4. `content.text.font`'un varsayılanı `sans`'tır ([schema/02](schema/02-appearance-content.md)). Bir `font` collection'ı örneği §8.7'dedir.

### 7.7 Kullanılmayan asset'ler

Bir app'te, package'ın hiçbir dosyasının başvurmadığı bir asset D6307'dir. Bir library'nin asset'leri host'larının kullanımı için vardır; library'de bu uyarı yoktur.

## 8. Variables dosyaları

Variables dosyaları package'ın token'larını, yani design variable'larını Desen diliyle tanımlar ([tokens.md](../tokens.md)). Burada dosya biçimi tanımlanır. `var(collection.entry)` referansının belgede saklanması, çözümlenmesi ve mode seçimi [04](04-state-data-contract.md)'te; referansın type'ı ve assignability'si [05](05-expressions-types-functions.md)'tedir. Token'ların kanonik kaynağı bu collection'lardır. DTCG 2025.10 (Format, Color, Resolver) yalnız içe ve dışa aktarım biçimidir; açık eşlemesi ve temsil edilemeyen değerlerin tanıları uygulamayla birlikte bu bölüme yazılır ([token kararı](../decisions/design-tokens.md)).

### 8.1 Collection

1. `variables/<c>.dsn` tam olarak bir collection tanımlar. İlk satırı `variables c: T`'dir: collection'ın adı ve değer type'ı. Adı dosyanın stem'ine eşittir (D6004).
2. Satırın altında sırasıyla şunlar bulunur:
   - isteğe bağlı bir axis satırı: `mode axis: m1 | m2 | …`;
   - metadata satırları (§8.11);
   - isteğe bağlı bir `scope` satırı (§8.10);
   - `group` satırları (§8.11);
   - sıfır ya da daha fazla entry. Entry'siz bir collection geçerlidir ve hiçbir token sunmaz.

   Axis ilk satırdır. Metadata, `scope` ve `group` satırları entry'lerden önce herhangi bir sırayla yazılabilir; formatter onları bu sırayla yazar ([01](01-syntax.md) §6.5, [08](08-document-editor.md) §3.3).
3. Collection adları NAME'dir ve collections grubunda tektir (§4).

```
variables color: color
  mode scheme: light | dark
  background
    light: #FFFFFF
    dark: #1E1E1E
  surface
    light: #FFFFFF
    dark: #2C2C2C
  primary
    light: #0D99FF
    dark: #0C8CE9
  on-primary: #FFFFFF
  focus: var(color.primary)
```

### 8.2 Type

1. Her collection değer type'ını T açıkça bildirir: `variables color: color`, `variables radius: length`, `variables font: font`, `variables strings: text`.
2. T şunlardan biridir, ya da bunların optional'ı:
   - `boolean`, `number`, `length`, `duration`, `angle`, `color`, `text`, `symbol`, `path` ya da `datapath`;
   - bir asset türü: `image`, `vector`, `font`;
   - bir symbol union;
   - bir record type, `list<…>` ya da `map<…>`;
   - `types.dsn`'deki, bir dependency'nin `types.dsn`'indeki ya da `desen::` namespace'indeki adlandırılmış bir type.
3. T'nin kendisi `none`, `var(c)` ya da onun optional'ı ise, ya da T veya içindeki herhangi bir type `any`, `time`, `thing`, `file`, `expr`, `handle<…>`, `source<…>` ya da `stream<…>` ise D2203'tür. `bind` D0118, `action` D2410'dur.
   - Adlandırılmış yerel type'ın yazılmış tanımı da denetlenir. Bilinmeyen type veya hole kendi diagnostic'ini alır; toparlama için kullanılan `any` D2203 nedeni değildir. Yanındaki bağımsız yasak parça yine D2203'tür ([10](10-diagnostics.md) §2.5 madde 4).
4. Her entry değerinin type'ı T'dir (§8.5).

### 8.3 Axis ve mode'lar

1. Bir collection'ın en çok bir axis'i vardır. Axis satırı mode'ları sırasıyla listeler.
2. Mode adları axis içinde tektir (D2204).
3. Mode adları `state.mode`'da symbol olarak yazılır. Bu yüzden symbol member kuralına uyarlar (D1005, [01](01-syntax.md)).
4. Bir package içinde aynı axis adını bildiren bütün collection'lar aynı mode'ları aynı sırayla listeler (D2202). Farklı package'lar farklı olabilir.
5. Mode seçimi, varsayılan mode ve axis adlarının package'lar arasında ortak olması [04](04-state-data-contract.md)'tedir.

### 8.4 Entry'ler

1. Bir entry'nin adı bir **entry path**'idir: bir INT ya da `.` ile birleşmiş NAME'ler, sonuncusu INT olabilir: `primary`, `on-primary`, `4`, `brand.primary`, `inset.2` ([01](01-syntax.md) §6.5). INT, baştaki sıfırlar olmadan yazılır. Referansta aynı yazılır: `var(color.brand.primary)`, `var(space.4)`. Path'in önekleri group'lardır (§8.11); bir path hem bir entry'nin adı hem daha uzun entry'lerin öneki olabilir (`brand` ve `brand.primary`).
2. Entry adları collection içinde tektir; tekrar D0106'dır ([01](01-syntax.md) §7.13).
3. Bir entry iki biçimden birindedir:
   - **tek değer:** `name: value`. Değer her mode'da geçerlidir;
   - **mode başına değer:** `name` satırı ve altında her mode için tam olarak bir satır, axis sırasıyla: `mode: value`.
4. Eksik, fazla ya da sırası bozuk bir mode satırı D2205'tir; fix-it satırları axis sırasına dizer. Axis'i olmayan bir collection'da mode başına değer de D2205'tir. Formatter mode satırlarını hiçbir zaman yeniden sıralamaz.
5. Entry'ler yazıldıkları sırayı korur ([08](08-document-editor.md)).

### 8.5 Değerler

1. Her değer bir sabittir ([05](05-expressions-types-functions.md) §5.9). Sabit argument'lı saf bir function çağrısı da sabittir: `alpha(#0D99FF, 0.5)`.
2. Başka her şey D2209'dur: `$`, `@`, `self`, `parent` ya da `event` okuması; argument'larından biri sabit olmayan ya da saf olmayan (*env* işaretli, `now`, `uid`; [05](05-expressions-types-functions.md) §14.5) bir function çağrısı; bir operatör, `? :`, `match`, interpolation ve action.
3. Değer T'ye atanabilir olmalıdır (D2406, [05](05-expressions-types-functions.md)).
4. Bir `var(c.p)` referansı sadece bu package'ın var olan bir collection'ını ve onun bir entry'sinin tam path'ini adlandırır; bir group öneki ya da bilinmeyen path D1104'tür.
5. `var()` referansları bir döngü oluşturamaz (D2201). Bir referans aynı collection'daki bir entry'yi de adlandırabilir: `focus: var(color.primary)`.
6. `var()` içeren bir değer, referans verdiği entry'nin mode'una göre okuyan thing'de çözülür ([04](04-state-data-contract.md)).

### 8.6 Composite token'lar

1. T bir record type olduğunda collection'ın entry'leri **composite token**'dır. Border, typography, shadow ve transition değerleri böyle tanımlanır.
2. Bir composite token onu kabul eden bir group'a verilir ve o group'un leaf'lerini birlikte atar. Hangi group'un hangi record'u kabul ettiği ve hangi leaf'leri atadığı o group'un `composite` sütunudur ([schema/00](schema/00-model.md) §7.3). Assignability [05](05-expressions-types-functions.md)'tedir.
3. Bir composite token'ın alanları başka token'lara referans verebilir.

```
variables border: { width: length, color: color, style: solid | dashed | dotted }
  mode scheme: light | dark
  default
    light: { width: 1, color: #D9D9D9, style: solid }
    dark: { width: 1, color: #4A4A4A, style: solid }
  focus: { width: 2, color: var(color.primary), style: solid }
```

### 8.7 Scale'ler ve diğer örnekler

1. Type'ı `number` ya da `length` olan bir collection bir **scale**'dir. Entry'leri, yazıldıkları sırayla, onun adımlarıdır. Bir collection'ı scale yapan sadece type'ıdır, adı değildir: engine'in ayrılmış scale adları kataloğu yoktur. Aşağıdaki `space` ve `radius` adları örnektir.
2. Editor'ün ve agent'ın option set'leri ([08](08-document-editor.md) §8.5, [agent.md](../agent.md)) bir property için referansı o property'nin type'ına atanabilen token'ları sunar; bir scale'in adımları da bu token'lardır ([schema/00](schema/00-model.md) §15). `scope`'u olan bir collection'ın token'ları yalnız kapsadığı satırlarda sunulur; satırları bir scale'e collection'ın kendi `scope` satırı bağlar (§8.10). Schema satırları collection adı yazmaz.
3. Package'ta type'ı uyan token yokken sunulacak varsayılan değerler açık bir sorudur ([schema/00](schema/00-model.md) §15). Language 1 varsayılan adım, palet ya da ayrılmış scale adı tanımlamaz.

```
variables space: length
  0: 0
  1: 4
  2: 8
  3: 12
  4: 16
  6: 24
  8: 32
```

```
variables radius: length
  sm: 4
  md: 8
  lg: 12
```

Bir font collection'ının değerleri T'ye göre package'ın font family'lerine ya da engine'in family'lerine çözülür:

```
variables font: font
  body: inter
  code: mono
```

Bir `text` collection'ı, örneğin çeviri metinlerini, mode başına tutabilir. Mode'lar generic'tir: aşağıdaki `locale` sıradan bir axis adıdır. Engine'in ayrılmış bir `locale` axis'i ve BCP-47 prefix fallback'i yoktur; mode'u `state.mode` seçer ([04](04-state-data-contract.md) §7). Formatlama locale'i her zaman environment'tan gelir ([07](07-runtime.md) §14 madde 11). Localization stratejisi sonra kararlaştırılır (§8.9).

```
variables strings: text
  mode locale: en | tr
  cancel
    en: "Cancel"
    tr: "Vazgeç"
  send
    en: "Send"
    tr: "Gönder"
```

### 8.8 Kullanım

Strict bir collection kapsamadıkça (§8.10) aynı property bir literal de bir token da alabilir. `pages/settings.dsn`:

```
page settings

thing settings
  layout.distribution.padding: var(space.4)
  appearance.fill.color: var(color.surface)
  appearance.border: var(border.default)
  appearance.border.radius: var(radius.md)
  structure.screen: true

  thing title
    content.text.value: "Settings"
    content.text.font: var(font.body)
    content.text.size: 18
```

### 8.9 Planlı ve sonraya kalanlar

[Token kararı](../decisions/design-tokens.md) DTCG 2025.10 içe ve dışa aktarımını belirler; eşleme §8.12'dedir. Kararın kapsam ve strict setleri §8.10'da, metadata ve group'ları §8.11'de, template parametresi sınırları (`var(c)`, `range`) [04](04-state-data-contract.md) §1.2'de tanımlıdır.

Token, collection ve mode'ları (light, dark, brand gibi) yöneten arayüz bir dil özelliği değildir. [08](08-document-editor.md) §8'in genel komutlarıyla çalışan sıradan bir tasarımdır.

Şunlar sonra gelecek. Language 1'de yoktur ve burada ayrıntılandırılmaz:
- localization stratejisi (§8.7);
- library'ler arası token paylaşımı:
  - bir host'un bir dependency'nin collection'larını okuması. Language 1'de bir package sadece kendi collection'larını okur: `var()` package öneki almaz; `var(alias::…)` D0102'dir ([01](01-syntax.md) §6.10);
  - bir dependency'nin variable'larını host'tan override etmek. Language 1'de manifest'in `overrides` item'ı yoktur; bilinmeyen item D6102'dir;
  - collection ve variable rename'leri. `collection` ve `variable` rename kind'ı yoktur (D6110). Bir package içindeki collection ve entry rename'i kendi `var()` referanslarını yeniden yazar ([08](08-document-editor.md) §8.10 madde 5); rename satırı gerekmez.

### 8.10 Kapsam ve strict

1. **Satır.** `scope [strict] p1, p2, …` collection'ın token politikasıdır; en çok bir tanedir ([01](01-syntax.md) §6.5). Her path bir schema path'idir (D2102). Formatter path'leri ontology sırasına dizer ve tekrarı düşürür.
2. **Kapsam `data.schema`'dan türer.** Bir scope path'i kendisinde ya da altında duran her token satırını kapsar: `tokens` sütunu `true` olan, static olmayan bir leaf, mode group, alias ya da shorthand'li veya composite group; değer type'ı (shorthand ya da composite type'ı) T'nin atanabildiği bir type ise ([schema/00](schema/00-model.md) §14). Collection ve satır adları okunmaz. T için hiçbir şey kapsamayan path uyarı D2105'tir.
3. Bir satır, kendi key'i ya da değer verdiği bir leaf ([schema/00](schema/00-model.md) §7.4) kapsanıyorsa kapsanmıştır: `appearance.border.radius`'u kapsayan scope `appearance.border.radius.top-start` satırını da kapsar.
4. **`strict`'siz scope** token'ların nerede sunulacağını söyler: scope'u olan collection'ın token'ları yalnız kapsadığı satırlarda, scope'suz collection'ınkiler type'ı uyan her yerde sunulur ([schema/00](schema/00-model.md) §15.2). Literal geçerli kalır.
5. **`strict`.** Strict bir collection'ın kapsadığı satırda değer, o satırı kapsayan strict collection'ların token'larından gelir: böyle bir c'nin `var(c.e)`'si, negatifi, `none`, yalnız bunlardan kurulmuş `? :` dalları ve `match` kolları, ya da type'ı böyle bir c ile `var(c)` yazılmış bir `$x` okuması. Başka her değer (literal, başka bir collection'ın token'ı, hesaplanmış değer, böyle tiplenmemiş bir `$x`) D2210'dur. Seçenekler bu yüzden o satırda yalnız bu token'ları sunar, serbest literal girişi sunmaz ([schema/00](schema/00-model.md) §15.1 madde 3).
6. Template parametreleri `var(c)` type'ıyla bir collection'a, `range` ile bir aralığa sınırlanır ([04](04-state-data-contract.md) §1.2). Kapsamlı bir agent oturumu tabandaki politikayı zayıflatamaz (`policy-weakened`, [yazarlık API'si](../authoring-api.md#çalışma-kapsamı)).

```
variables radius: length
  scope strict appearance.border.radius
  sm: 4
  md: 8
```

`appearance.border.radius: var(radius.md)` geçerlidir; `appearance.border.radius.top-start: 4` ve `appearance.border.radius: var(space.2)` D2210'dur.

### 8.11 Metadata ve group'lar

1. Bir collection, bir group ve bir entry şu metadata satırlarını taşıyabilir, her birinden en çok bir tane (D0106):
   - `description "…"`: bir açıklama;
   - `deprecated true`, `deprecated false` ya da `deprecated "…"`: kullanımdan kalkma ve isteğe bağlı nedeni;
   - `extension "k": v`: k bir vendor key'idir (NFC, key başına bir satır), v düz bir sabittir (D0105).
2. Collection'ın metadata'sı başlığın altında, entry'ninki entry'nin gövdesinde, mode satırlarından önce durur ([01](01-syntax.md) §6.5).
3. **Group.** `group p` satırı entry path öneki p'nin metadata'sını taşır; gövdesinde yalnız metadata satırları vardır. Group bir değer ya da token değildir ve entry tanımlamaz: entry path'leri group satırı olmadan da yazılır, `var(c.p)` bir group'u adlandırmaz (§8.5 madde 4). Formatter group'ları path'e, extension'ları key'e göre sıralar.
4. Language 1'de metadata hiçbir denetimi, çözümlemeyi ya da seçeneği değiştirmez; belge onu saklar, editor komutları onu yazar ([08](08-document-editor.md) §8.3).

```
variables color: color
  description "Marka renkleri"
  extension "com.acme": { figma: "1:2" }
  group brand
    description "Marka"
  brand.primary: #0D99FF
    deprecated "brand.main kullan"
  brand.main: var(color.brand.primary)
```

### 8.12 DTCG aktarımı

1. **Biçim.** Değişim biçimi DTCG 2025.10 Format, Color ve Resolver raporlarıdır (28 Ekim 2025 Final Community Group Report; W3C standardı değildir). Kanonik kaynak `.dsn` kalır. İçe aktarım yazarlık API'sinin `tokens-import`'u, dışa aktarım `tokens-export`'udur ([yazarlık API'si](../authoring-api.md)); CLI karşılıkları `desen tokens import` ve `desen tokens export`'tur ([09](09-engine-publish-security.md) §11). Kodlar D4601–D4613'tür ([10](10-diagnostics.md) §6.2).
2. **Type eşlemesi.** Tek tablo iki yönde okunur; tabloda olmayan bir collection type'ının DTCG biçimi yoktur (D4612).

   | DTCG `$type` | Desen collection type'ı | Kural |
   |---|---|---|
   | `color` | `color` | Yalnız `srgb`; kanal ve alpha `round(c × 255)` ile 8 bite iner. Yuvarlanan değer ya da bileşenlerden farklı `hex` W D4610'dur; başka renk uzayı ve `none` bileşeni D4607'dir. |
   | `dimension` | `length` | Yalnız `px`; `rem` D4607'dir, taban boyut varsayılmaz. `%` parçalı length dışa aktarılmaz. |
   | `fontFamily` | `font` | İlk aile; engine'in, package'ın veya doğrudan dependency'nin yazıldığı biçimdeki `alias::name` ailesi olmalıdır (D4607). Yedek aileler W D4611 ile düşer. |
   | `fontWeight` | `number` | Yeni collection `content.text.weight`'e scope'lanır; yalnız o path'e scope'lu bir `number` collection'ı `fontWeight` olarak çıkar. |
   | `duration` | `duration` | `s` ms'ye çevrilir. |
   | `cubicBezier` | `desen::Easing` | Bézier bir `{ x1, y1, x2, y2 }` record'udur. Adlı bir easing sayılarıyla, Desen değeri `run.desen` uzantısında yazılır ve öyle geri okunur. |
   | `number` | `number` | — |
   | `strokeStyle` | `solid \| dashed \| dotted` | Dash dizisi biçimi D4607'dir. |
   | `border` | `desen::Border` | — |
   | `shadow` | `desen::Shadow`, `list<desen::Shadow>` | Liste değeri olan group `list<desen::Shadow>` olur. |
   | `gradient` | `list<desen::Stop>` | 0..1 dışındaki konum clamp'lenir, W D4611. |
   | `typography` | `desen::Typography` | `letterSpacing` ↔ `tracking`, bir px length. Dışa aktarım beş alanın hepsini ister. |
   | `transition` | `desen::Transition` | `timingFunction` ↔ `easing`; dışa aktarım üç alanın hepsini ister. |

3. **Adlar ve yapı.** En üst group collection'dır; iç group'lar entry path'ini (`brand.primary`) ve metadata'sı olan `group` satırlarını verir. `$description`, `$deprecated` ve `$extensions` §8.11 metadata'sına eşlenir. Desen adına uymayan ad D4606'dır. Group `$extends` ve group `$ref` çözülmüş hedef group ile derin birleştirilir; yerel token aynı path'teki token'ı bütünüyle değiştirir, group type constraint'leri çelişemez (D4604). `$root` ve root group'un `$extends`'i D4608'dir.
4. **Referanslar.** `{c.e}` alias'ı `var(c.e)`'dir. Hiçbir şeyi adlandırmayan alias ve bir alias döngüsünün her üyesi D4604'tür. Dosyanın ilk segmentini hiç tanımlamadığı bir alias, hedef package'ın uyumlu type ve tek/liste şekilli collection entry'sini adlandırabilir. Dosyada aynı ilk segment varsa eksik üyeyi package tamamlamaz. Bir Shadow array elemanının tamamına işaret eden `$ref`, `var(c.e, [i])` olur ([05](05-expressions-types-functions.md) §6.8). Listeye yükseltilen collection'daki tek Shadow'un array içi alias'ı `[0]` seçer; listeler flatten edilmez. Diğer değer parçaları D4607'dir. Native Shadow alt-değerinin dışa aktarım pointer'ı yazılı bir array'i göstermelidir: seçili kaynak mode'unda, sabit entry'de ise bütün erişilebilir hedef mode'larında indeks var olmalı ve aynı array path'i kullanılabilmelidir. Farklı mode'ların farklı yazılı array path'leri gerektirmesi veya hedefin seçili export'ta olmaması D4612'dir; ilk mode sessizce seçilmez. Özgün Desen referansı `run.desen` ile saklanır; eşdeğer whole-alias zincirleri her çözülmüş context'te karşılaştırılır.
5. **Mode'lar.** Resolver'ın iki ya da daha çok context'li bir modifier'ı bir axis'tir: adı modifier'ın, mode'ları context'lerin adıdır; `default` ilk mode olur. Dışa aktarım mode axis'i olan collection'lar için ayrıca bir resolver dosyası yazar: her axis bir modifier'dır. Tek context'li modifier ve set adları W D4611 ile bildirilir. Dosya source pointer'ı yalnız supplied file içinden okunur; `Local` ve dosya source override'ları aynı adlı üst üyeyi sığ değiştirir. `run.desen` uzantısındaki source her context'te ilgili `$value` ile aynı değeri vermelidir (D4603); farklı type veya yalnız context'te bulunan entry sessizce düşürülmez.
6. **Komutlar.** İçe aktarım sıradan editor komutları üretir ([08](08-document-editor.md) §8.3) ve sonucu `preview` gibi bir öneri olarak verir; `apply` öneriyi kabul eder. Kapsamlı oturumda çalışma kapsamı geçerlidir: yeni collection eklenebilir, kapsam dışındaki mevcut entry değişmez. Package'ın kendi dışa aktarımını içe aktarmak hiçbir komut üretmez. Değer, palet ya da font uydurulmaz.
7. **Dışa aktarım.** Deterministiktir: aynı package aynı baytları verir (iki boşluk girinti, LF, son satır sonu). Bütün collection'lar istendiğinde DTCG biçimi olmayan collection W D4613 ile atlanır; adıyla istenen collection'da bu D4612'dir ve hiçbir şey dışa aktarılmaz. Entry'ye ait ret tanısı o entry'nin belge identity'sini taşır.

Native codec'e verilmiş JSON File payload'ı da mevcut 16 MiB dosya byte sınırını korur (D6008, §2.6). Dosyanın UTF-8 decode metni runtime Value::Text değildir; whitespace uzunluğu tek başına runtime text reddi doğurmaz. Oluşan command/metadata Value'ları ile doğrudan verilen Text girdisi [05](05-expressions-types-functions.md) §14.8 ve mevcut runtime sınırlarına tabidir.

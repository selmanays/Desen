---
type: record
status: historical
scope: core
---

# İlk engine aşamasının durum kaydı

Bu, build-log sonunda kalmış ilk engine aşamasının görev ve karar listesidir. Bugünün backlog'u değildir; güncel destek [kapsamda](../engine-scope.md), açık kurucu konuları [kendi kaydındadır](../founder-questions.md). Eski ifadeler tarihsel köken için korunur; karar veya kurulum izni sayılmaz.

## Sıradaki işler

Bir sonraki oturumda ilk bakılacaklar. Yapılanlar buradan silinir.
- **React karşılaştırması.** Aynı playground React'le yazılır ve aynı ölçümlerle karşılaştırılır ([founder-questions.md](../founder-questions.md), 2026-09-28).
- **iOS planı.** Önce core'a dokunmatik girdi, sonra iOS shell'i. Rust'ın iOS target'larını indirmek onay ister.
- **Playground sürüm 1'in kapanışı:** canlı ajan koşusu, kurucunun kısa koşusu ve görsel kontrolü ([playground-v1-human-run.md](../../apps/desen-app/docs/human-run.md)).
- **"Devam" denince, Playground sürüm 1 kapandıktan sonra:** Playground sürüm 2'de A4 ve sonrası ([playground-v2.md](../../apps/desen-app/docs/version-2.md)), performans yol haritasının 0. ve 2–6. adımları ([performance.md](../performance.md)).
- **İndirme onayları:** font'lar ve Unicode `LineBreak.txt` (aşağıda, Açık kararlar).

## Bilinen eksikler

Spec'e göre engine'in henüz yapmadığı ya da geç yaptığı şeyler. Her biri düzeltilecek; kapananlar buradan silinir.
- **Metin girişi.** Bir task'ın watcher'larının odaktaki input'a yazdıkları ancak sonraki task'ta modele ulaşıyor; eşitleme settle'dan önce çalışıyor. Bir handler'ın yazdığı satırlar, aynı task'ın built-in düzenlemesine henüz yansımıyor. Pencere focus kaybının etkileri environment task'ında değil, hemen ardındaki task'ta çalışıyor (06 §5.11 madde 2).
- **Bind leaf'ler.** Bir satırın bıraktığı `scroll.offset`'e scroll tuşları (S9), pinch'in başladığı andaki scroller seçimi ve sürükleyerek kaydırma hâlâ son layout'taki kaynağa göre davranıyor; wheel doğru. Engine tasarımın offset yazımını değerin değişmesinden anlıyor: offset'i ve zoom'u ayrı task'larda ama aynı layout'tan önce yazmak "aynı task'ta" sayılıyor, offset'i aynı değere yazmak ise görülmüyor (S6). Hiçbiri playground'da oluşmuyor.
- **macOS IME.** Tek bir tuş basışında yazma, composition ve yeniden yazma arka arkaya gelirse shell hem bir `key` hem bir `insert` gönderebiliyor (09 §6.3 madde 1). Nadir.
- **Gösterme.** Bir layout task'ının içinde yapılan bir focus hareketi bir frame geç gösterilir (06 §7.8). Bugün bunu yapan bir kod yolu yok.
- **Optional'ı adlandıran type'lar.** `type Maybe = text?` ile yazılan bir alan ya da parameter contract'ta ve binding adapter'da optional. Record literal'lerinin checker'ı, runtime cast'i ve template parameter'ları onu henüz required sayıyor (05 §3.3 madde 1).

## Açık kararlar (sabah onayın gereken)

- **THING_DEPTH (07 §8.7).** Layout 256'dan derin thing'leri spec'te karşılığı olmadan sessizce atlıyordu. Yerine bir sınır kondu: 256'dan derine düşecek bir thing mount edilmez ve R7214 verilir. RECURSION_DEPTH ve EMBED_DEPTH ile aynı kalıptır.
- **R7403 (09 §7.3).** Language 1'in bir kısmını gerçekleyen bir engine build'i, gerçeklemediği bir yapıyı kullanan package'ı load'da reddeder ve her kullanımı konumuyla bildirir; `desen check` de aynı kullanımları gösterir. Liste engine-scope.md'dedir. Bu yüzden `docs/samples` örnekleri ilk engine'de açılmaz.
- **Overload seçimi (05 §14.2).** Seçim statiktir ve runtime checker'ın seçtiği overload'u çalıştırır. Bir overload argument'larını kendi çağrısıymış gibi kontrol eder. `inside`'ın Rect formu artık önce gelir; önceki sırada hiç seçilemiyordu, çünkü her Rect aynı zamanda bir Point'tir.
- **Spec netleştirmeleri.** Engine yazılırken spec'in sustuğu yerler, uygulamanın okumasıyla dolduruldu: R7206'nın neyi geri aldığı (built-in yazımları dahil), listener'ların ne zaman bağlanıp ayrıldığı, cell sayımı, semantics diff'inin uygulanma sırası ve sadece focus değişince de gittiği, adlandırılmış type'lı union'lar, `0% + 5`. A1 ile A4 çelişiyordu: artık presentational bir node descendant'larının metniyle sadece role'ü içerikle adlandırılıyorsa adlanır (ARIA'daki gibi).
- **Semantics'te iki boşluk (ilk sürümün dışında, sonra karar).** Bir node'un hangi assist action'larını listelediği ve custom action'ların etiketiyle nasıl taşınacağı tanımsız. `level`, `position`, `set-size`, `orientation`, `shortcut`, `language` ve `value.*` satırlarının SemanticsNode'da nerede taşınacağı da tanımsız. Önerim: action'lar capability'ye göre listelensin ve custom'lar için `{ name, label }` alanı eklensin; satırlar `states` içinde, satır adıyla taşınsın.
- **`any ?? []` tuzağı (05 §12 madde 3).** `a ?? b`'de `a` `any` ise `a`'nın değeri `b`'nin tipine cast edilir. Beklenen tip yoksa `[]`'in tipi `list<never>`'dır, bu yüzden `let $x = $any ?? []` dolu her list'te R7006 verir. Spec şimdi bunu açıkça yazıyor. Önerim: bu konumda `never` elemanlı bir literal'in hedefi `list<any>` ve `map<any>` olsun.
- **Referans biçimi.** `§` sadece başlık numarasıdır; bir madde `§8.7 madde 3`, İngilizce metinde `§8.7 item 3` diye anılır (language/README.md). Mevcut 33 referans bu biçime getirildi.

- **Web'de native edit menüsü (U9.4).** Tarayıcı kendi context menüsünü istek üzerine açamıyor. 09 §5.10'a göre web shell `edit-menu` isteğini yok sayıyor; kopyala, kes ve yapıştır tuş chord'larıyla ve tarayıcının Edit menüsüyle çalışıyor. İki yol var:
  - Tarayıcının menüsünü odaktaki metin alanında kendiliğinden açmasına izin vermek. Bu durumda tasarımın `prevent`'i web'de menüyü iptal edemez.
  - Kısıtı decisions.md #15'e not olarak eklemek.
- **Shadow token'ı.** tokens.md artık shadow token'ını `list<Shadow>` type'lı bir leaf token'ı olarak tanımlıyor. `appearance.effect.shadow` birden çok gölge taşıyan bir leaf olduğu için bu seçildi. Tek bir `Shadow` token'ı da listenin elemanı olabiliyor. U7.2 "composite token bir group'a verilir" diyordu; shadow bu açıdan istisna oldu. Onayın gerekiyor.
- **playground-v1.md örneği.** Properties panel örneğindeki `manipulation.draggable [true]` satırı `[move]` oldu. Bu satırın type'ı `move | copy | link` olduğu için `true` geçersizdi.
- **language.md'de iki netleştirme.** Anlam değişmedi, onaylanmış metin daha kesin hale geldi:
  - Satır kırma eşikleri açıkça yazıldı: 4'ten fazla eleman ya da 2 seviyeden derin iç içelik. U10'daki kuralın aynısı.
  - `none` bir satırı atanmamış bıraktığında önce daha zayıf kaynağın (template satırı ya da spread), o da yoksa schema default'unun geçerli olduğu yazıldı. 03 §11 ile uyum için.

- **Font'lar.** İnternetten indirmeden, diskteki açık lisanslı dosyalar kullanıldı. `sans` için Google Sans variable font'ları seçildi (SIL OFL 1.1): ağırlıklar 400–700, düz ve italic. `mono` için Liberation Mono 1.04 kullanıldı; lisansı Liberation 1.x lisansıdır ve 700 ağırlığı yoktur. Tam OFL metni ve daha iyi bir mono font için indirme onayı gerekiyor.
- **Unicode verisi.** Spec Unicode 16.0.0'ı sabitliyor. Resmî UCD dosyaları diskte yok, bu yüzden veriler şöyle toplandı:
  - Normalizasyon: Python 3.14'ün `unicodedata`'sı. Bu doğrudan 16.0.0'dır.
  - Grapheme ve kelime sınırları: macOS ICU'sundan alındı ve Node 24'ün ICU 77'siyle (Unicode 16.0) birebir karşılaştırılıyor.
  - Satır kırma (`Line_Break`): macOS ICU'sundan, 16.0'da atanmış karakterlerle sınırlı olarak alındı. Ancak macOS ICU'su Unicode 17.0'dır ve bu veri 16.0 karşılığıyla doğrulanamıyor.

  Resmî `LineBreak.txt` ve test dosyalarını indirme onayı gerekiyor. Generator ara dosyaları UCD biçiminde yazıyor, bu yüzden resmî dosyalar geldiğinde kod değişmez.

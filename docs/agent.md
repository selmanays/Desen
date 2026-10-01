# AI Agent

Son güncelleme: 2026-09-29

Ürünün nihai halinde Desen Editor'ün içinde bir AI agent olacak. Agent Desen dilinde kod yazmaz. Tıpkı bir insan tasarımcı gibi editor'ün araçlarını kullanır: Select ve Add tool'ları ile properties panel'i. Kararlarını olabildiğince bir typed choice model ile verir; ilk hedef TypeSafe'in [Jev](https://docs.typesafe.ai/introduction) modelidir. Metin üretmesi gereken yerlerde, örneğin bir button'ın label'ı için, bir text model çağırmaya kendisi karar verir.

## Örnek: "Bana bir login sayfası yap"

Agent tasarımı adım adım, her adımda bir seçim yaparak kurar:

1. **Hangi işlem?** Seçenekler editor'ün komutlarıdır (`open`, `select`, `add`, `set`, `remove`, `duplicate`, `move`, `delete`, `create`, `add-asset`, `rename`, `fix`, `undo`, `redo`; [08](language/08-document-editor.md) §8.3) ve agent'ın kendi `done` seçimi.
2. **Nereye?** Add seçildiyse engine yerleştirme seçeneklerini sunar: mevcut bir thing'in içi, page'in boş alanı, bir thing'in öncesi ya da sonrası.
3. **Hangi property?** Ontology ağacı adım adım seçilir: önce alan (`appearance`), sonra grup (`fill`), sonra property (`color`). Var olan bir satırı değiştirmek ya da silmek için ilk adımda thing'in var olan satırları da sunulur.
4. **Hangi değer?** Engine property'nin type'ına uygun seçenekleri sunar. Örneğin `layout.flow` için `horizontal`, `vertical` ve diğerleri; bir renk için package'ın design variable'ları.
5. **Metin gerekiyor mu?** Değer bir text ise (örneğin "Sign in"), agent text model çağırmaya karar verir ve dönen metin değer olur.
6. **Bitti mi?** Agent tasarımın isteği karşılayıp karşılamadığını Score ya da Noul sorularıyla değerlendirir. Örneğin: "bu page'de bir password input'u var".

Her soru atomiktir, yani tek ve net bir şey sorar. Aynı adımın soruları paralel sorulur.

Oturum bir projeyi açarak ya da yeni bir proje başlatarak başlar. Bunlar da `done` gibi editor komutu değil, agent'ın seçimleridir ([08](language/08-document-editor.md) §8.11).

## Mimariye getirdikleri

1. **Editor işlemleri typed komutlardır.** Proje açmak ve yeni proje başlatmak dışında ([08](language/08-document-editor.md) §8.11) editor'deki her işlem tipleri belli bir komuttur; tam liste [08](language/08-document-editor.md) §8.3'tedir: `select`, `add`, `set`, `remove`, `duplicate`, `move`, `delete`, `rename`, page açmak için `open`, page ve package seviyesindeki tanımlar (type, contract üyesi, token collection) için `create`, canvas yerleşimi için `place`, başlangıç screen’i için `set-entry` ve asset için `add-asset`. İnsan tasarımcının arayüzü ve agent aynı komutları kullanır. Undo ve history de bu komutlar üzerinden çalışır.
2. **Her komutun parametresi sonlu bir seçenek kümesinden gelir.** Engine bu kümeyi o anki belgeden ve `data.schema`'dan üretir:
   - **Yerleştirme:** mevcut thing'ler ve boş alanlar.
   - **Property:** thing'in var olan satırları ya da ontology ağacı, kademe kademe ([schema/00](language/schema/00-model.md) §15.7).
   - **Değer:** type'a göre değişir:
     - symbol union'ların üyeleri ve boolean'lar;
     - aynı type'taki token'lar (design variable'lar): renkler, spacing, radius, kenarlık, font ([tokens.md](tokens.md));
     - number ve length değerleri için package'ta tanımlı ölçek adımları;
     - action'lar için mevcut state'ler ve thing'ler;
     - text için "text model ile üret" seçeneği ya da package'taki mevcut metinler.
3. **İfadeler de seçimle kurulur.** Bir değer sabit değilse agent onu da kademe kademe seçer:
   - önce ifadenin türü: sabit, token, state ya da parameter, capability'nin runtime değeri, bir thing'e referans, operatör (`==`, `and`, `not`, `+`…), function çağrısı, koşul (`? :`), `match` (konulu ya da konusuz), metin şablonu (`"{$count} items"`), list ya da record kurma, action;
   - sonra parçaları: operatörün iki tarafı, function'ın argument'ları, koşulun kendisi ve iki dalı, `match`'in konusu ve kolları, list ve record'un elemanları.

   Her parçanın seçenekleri yine engine'den gelir. Böylece agent `self.interaction.pointer.hovered ? #F5F5F5 : #FFFFFF` gibi bir değeri tek harf yazmadan kurar.
4. **Uzunluğu değişken şeyler döngüyle kurulur.** List elemanları, record alanları, state tanımları ya da `match` kolları gibi sayısı belli olmayan şeylerde agent her adımda "bir tane daha ekle" ya da "bitir" arasında seçim yapar.
5. **Adlar engine'den gelir.** Yeni bir thing, state, parameter, symbol ya da record alanına engine kendiliğinden bir ad verir (`thing-3`, `symbol-1` gibi; [08](language/08-document-editor.md) §8.7). Agent anlamlı bir ad isterse text model'i çağırmaya karar verebilir. Text model'in asıl işi görünen metinlerdir.
6. **`data.schema` seçenekleri de tanımlar.** Her property'nin kaydı, değerlerinin nasıl listeleneceğini de söyler. Ontology'ye eklenen her yeni capability, agent'a da kendiliğinden yeni bir seçenek olarak açılır.
7. **Geçerlilik kurgu gereğidir.** Seçeneklerin hepsi geçerli değerlerden oluşur ve her komuttan sonra checker çalışır; değer kurarken ara adımlar çıkmaza varabilir, yazılan değer bütünüyle denetlenir. Agent geçersiz bir package üretemez, olmayan bir property uyduramaz.
8. **Agent'a verilen bağlam:** kullanıcının isteği, o anki belge ve adımın bağlamı. Belge, `data.schema` ile birlikte agent'ın anlayacağı yapıda verilir.
9. **Model bağımsızlığı.** Agent'ın arayüzü "typed soru, typed cevap" biçimindedir ve Jev'e özel değildir. Jev ilk sağlayıcıdır, text model ayrı bir sağlayıcıdır. Sağlayıcılar değişse de editor ve engine değişmez.
10. **Aynı seçenek modeli tasarımcı arayüzünü de besler.** MVP'deki text input'ların yerini ileride tam da bu seçenekleri gösteren seçiciler alacak. Tasarımcı dostu arayüz ile agent aynı modeli kullanır.

## Açık noktalar

- **Büyük isteklerin planlanması.** "Login sayfası" gibi bir isteğin adımlara bölünmesi Jev'in ardışık seçimleriyle mi yapılacak, yoksa önce bir text model mi plan çıkaracak? Sample'lardaki anlatım şimdilik ilkini varsayar: her adımda bir sonraki işlemi Jev seçer.
- **Token'ı olmayan değerler.** Package'ta token tanımlıysa boşluk, renk, radius, kenarlık ve font gibi değerler agent'a doğrudan token seçenekleri olarak sunulur ([tokens.md](tokens.md)); token sistemi geliştikçe bu açık nokta kendiliğinden küçülür. Hiç token tanımlı değilse bu tür değerler varsayılan seçeneklerle üretilebilir; ama bu varsayılanlar henüz kurgulanmadı, açık soru olarak kalıyor.
- **Seçenek sayısı.** Jev'in tek bir soruda kaç seçeneği iyi değerlendirdiği ölçülmeli. Ontology ağacının kademe kademe seçilmesi bu yüzden önemli.
- **Zamanlama.** Ürünün içindeki agent MVP'de yok; MVP 1'in kabulünde dışarıdan bir ajan editörü sadece arayüzüyle kullanır ([mvp.md](mvp.md), Başarı ölçütü). Ama `data.schema`'nın seçenek modeli ve editor komutları şimdiden bu hedefe göre tasarlanır.

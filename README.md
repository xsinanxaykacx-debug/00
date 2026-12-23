# EXOR Analytics

Rust 2021 tabanlı maç/oran veri analiz altyapısı.

## Kaynak veri

Depo köküne yerel `DATA.csv` dosyasını koyun. Kaynak CSV GitHub'a yüklenmez.

## Windows PowerShell

```powershell
cargo build --release
cargo test
cargo run --release -- inspect --csv .\DATA.csv
cargo run --release -- init --db .\data\exor.db
cargo run --release -- import --csv .\DATA.csv --db .\data\exor.db
```

İçe aktarma 254 kolonlu kaynak düzenini doğrular; ilk 21 kolonu maç/sonuç bilgisi, kalan 233 kolonu `Market | Sonuç` oran alanı olarak ele alır. Başlık yapısı beklenenden farklıysa içe aktarma başlamadan durur.

## Veri kuralları

- CSV noktalı virgül ayırıcıyla ve UTF-8 metin olarak okunur.
- Oranlardaki ondalık virgül sayısal REAL değere dönüştürülür.
- Boş oran hücreleri atlanır; sıfır veya sahte oran üretilmez.
- 1.00 veya altı, sayısal olmayan oranlar `import_quarantine` tablosuna kaydedilir.
- Tarih ISO `YYYY-MM-DD` biçimine çevrilir; çözümlenemeyen tarih ham haliyle tutulup karantinaya yazılır.
- Skor metinleri ham olarak korunur; sayısal gol alanları bağımsız saklanır.
- Kaynakta açıklaması net olmayan `Tgol`, `TÇ`, `MS2,5AÜ` değerleri `source_fields` tablosunda ham saklanır; anlamları tahmin edilmez.
- Aynı veritabanına ikinci kez aktarım engellenir. İlk aktarım tek SQLite transaction içinde tamamlanır; hata olursa işlem geri alınır.
- `DATA.csv` Git'e eklenmez.

## Şema

- `matches`: maç kimliği, tarih, lig, takımlar ve skor/sonuç alanları.
- `odds`: maç başına market/sonuç/oran satırları.
- `source_fields`: henüz anlamı doğrulanmamış kaynak metadata alanları.
- `import_quarantine`: bozuk veya kurala uymayan ham değerler ve nedenleri.
- `import_runs`: tamamlanan aktarım özeti.

Orijinal CSV, kaynak satır numarası (`matches.source_row`) üzerinden denetlenebilir.

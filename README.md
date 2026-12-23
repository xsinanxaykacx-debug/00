# EXOR Analytics

Rust 2021 tabanlı maç/oran veri analiz motoru. Kaynak CSV'yi akış halinde okuyup SQLite'a normalize eder.

## Kaynak veri

Depo köküne yerel `DATA.csv` dosyasını koyun. Kaynak CSV GitHub'a yüklenmez; `.gitignore` içinde hariç tutulur.

Kaynak düzeni:
- 254 kolon: ilk 21 kolon maç/sonuç bilgisi, kalan 233 kolon oran alanıdır.
- Oran başlıkları `Market | Sonuç` biçiminde ayrıştırılır. Market ve sonuç adları kaynaktan aynen alınır; eksik sonuç/market eşleri üretilmez.
- CSV ayıracı noktalı virgüldür; oran ondalık virgülle gelebilir (ör. `2,95`).

## Windows PowerShell

```powershell
cargo fmt --all -- --check
cargo test --all-targets
cargo build --release
cargo run --release -- inspect --csv .\DATA.csv
cargo run --release -- import --csv .\DATA.csv --db .\data\exor.db
```

`import` komutu veritabanı klasörünü ve şemayı kendisi hazırlar. İçe aktarma öncesi 254 kolonlu başlık yapısı doğrulanır. Aynı veritabanına ikinci kez aktarım engellenir; yeni bir aktarım için ayrı/boş DB dosyası kullanın. `stats` komutu maç/oran sayıları, tarih aralığı, lig/takım/market kapsamı, sonuç ve Tgol dağılımları ile karantina özetini SQLite üzerinden raporlar.

## Veri kuralları

- Maç bilgileri `matches`, oranlar `odds`, ham sınıflandırma/kod alanları `source_fields` tablolarında tutulur.
- `Tgol` kaynak sınıfıdır: `01 → TG01`, `23 → TG23`, `45 → TG45`, `6+ → TG6+`. Bu değer skor toplamından türetilmez.
- `total_goals` gerçek maç sonu skorundan hesaplanan sayısal gol toplamıdır. Kaynak `Tgol` sınıfı ile skorun sınıfı uyuşmazsa kayıt karantinaya yazılır; kaynak sınıfı esas alınır.
- `Tgol`, `TÇ`, `MS2,5AÜ` ve ham sonuç kodları ayrıca saklanır.
- Boş oran hücreleri için odds satırı oluşturulmaz; sıfır veya sahte oran üretilmez.
- Ondalık virgül sayısal REAL değere çevrilir. Sayısal olmayan veya 1.00 ve altındaki oran değerleri `import_quarantine` tablosuna kaydedilir.
- Desteklenmeyen tarih biçimleri ham haliyle tutulur ve karantinaya yazılır.
- Kolon sayısı bozuk CSV satırları sessizce atılmaz; ham satır ve hata nedeni karantinaya yazılır.
- İçe aktarma tek SQLite transaction içinde yürür. İşlem başarısız olursa maç/oran aktarımı geri alınır.
- `DATA.csv` Git'e eklenmez.

## SQLite tabloları

- `matches`: maç kimliği, tarih, lig, takımlar, devre/maç skorları ve sonuçlar.
- `odds`: maç başına market/sonuç/oran satırları.
- `source_fields`: kaynak sınıflandırmalarının ve ham kodların korunmuş hali.
- `import_quarantine`: hatalı veya çözümlenemeyen ham değerler.
- `import_runs`: tamamlanan aktarım özeti.

Orijinal CSV satırı `matches.source_row` üzerinden izlenebilir.

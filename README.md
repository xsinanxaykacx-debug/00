# EXOR Analytics

Rust 2021 tabanlı maç/oran veri analiz altyapısı.

## Kaynak veri

İlk kurulumda depo köküne `DATA.csv` koyun. Kaynak CSV GitHub'a yüklenmez; yerelde tutulur.

## İlk çalıştırma (Windows PowerShell)

```powershell
cargo build --release
cargo run --release -- inspect --csv .\DATA.csv
cargo run --release -- init --db .\data\exor.db
```

İlk aşamada `inspect` CSV başlıklarını, ayraç karakterini, satır sayısını ve örnek kayıtları raporlar. CSV'nin gerçek başlıkları incelenmeden kolonları marketlere eşlemek veya veri aktarmak güvenli değildir. Bu nedenle ilk sürüm otomatik ve tahmine dayalı oran eşlemesi yapmaz.

## Mimari

- `domain`: maç, market ve oran modelleri
- `data`: SQLite bağlantısı ve şema
- `importer`: CSV keşfi ve sonraki aşamada kontrollü aktarım
- `query`: güvenli filtreleme
- `analytics`: istatistik ve backtest
- `validation`: veri kalite kontrolleri

Ana veri modeli `matches` + `odds` şeklindedir. Orijinal CSV korunur; eşlemesi yapılamayan hiçbir kolon atılmaz. Aktarım aşamasında bilinmeyen alanlar ayrıca kaynak alan tablosunda saklanacaktır.

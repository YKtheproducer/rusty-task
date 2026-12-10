# Windows canlı makro testleri

Testler Rusty Task'ın kaydetme, oynatma ve bağımsız EXE oynatma yollarını
sırayla çalıştırır. Windows'ta kilidi açık ve odak alabilen bir masaüstü
ile `tkinter` içeren Python 3.10 veya üzeri gerekir. Betikler girdi
gönderirken kendi test pencerelerinin odakta olduğunu ve fare
koordinatlarını kapladığını denetler.

```powershell
cargo build --release
python tools/run_parity_suite.py --repeat 3 --artifact-dir target/parity-artifacts
```

| Kontrol | Karşılaştırma |
|---|---|
| Kayıt | Betiğin gönderdiği kısa tuş vuruşu, sağ ve sol Ctrl tuşları, aynı koordinat toplamına sahip fare hareketleri, 256 piksellik hareket ve tıklama |
| Normal oynatma | TinyTask 1.77 ile önceden kaydedilen örneğin olay sırası, olaylar arasındaki süre ve toplam süre |
| Derlenen EXE oynatma | Aynı olay ve süre kontrolleri, pencerenin gizli kalması, otomatik oynatma ve işlemin kapanması |

Varsayılan örnekteki dört eski kayıt durdurma olayı doğrulanarak oynatma
girdisinden çıkarılır. Bu iki oynatma kontrolü depodaki orijinal
`sample1.rec` dosyasını kullanır. TinyTask 1.77'nin kendisini çalıştırmaz.

- `--port` farklı bir Rusty Task EXE dosyası, `--golden` farklı bir oynatma
  kaydı seçer. Özel kayıt için test penceresi üzerinde güvenle uygulanabilecek
  girdiler kullanılır.
- `--timeout` kontrol başına üst süredir. Varsayılan 30 saniyedir. Windows
  Job Object, zaman aşımında test işlemini ve başlattığı alt işlemleri
  sonlandırır.
- `--max-gap-drift-ms` her olay aralığı ve toplam süre için toleranstır.
  Varsayılan 60 ms'dir.
- `--artifact-dir` her kontrolün dosyalarını ve günlüklerini eşsiz bir
  dizinde saklar. Bu seçenek olmadan geçici dizin normal kapanışta kaldırılır.

Çıkış kodu 0 tüm kontrollerin geçtiğini, 1 en az bir kontrolün
başarısız olduğunu, 2 ise hiçbir başarısızlık görülmeden en az bir
kontrolün atlandığını gösterir. Masaüstü gerektirmeyen betik testleri
`python -m unittest discover -s tools -p "test_*.py"` ile çalışır.

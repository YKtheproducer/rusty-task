# Parite doğrulama araçları

Bu betikler portu **çalışan orijinal programın yanında** sınar: aynı betikli
girdi iki uygulamada da kaydedilir ve olay akışları karşılaştırılır.

```bat
cd C:\Users\Kaganpcc\Projects\tinytask-rs
cargo build --release
python tools\run_parity_suite.py
```

| Betik | Ne yapar |
|---|---|
| `recorder_parity.py` | Orijinal TinyTask 1.77 (Downloads altındaki kopya) ile port aynı girdiyi kaydeder; olay akışlarını karşılaştırır. |
| `player_parity.py` | Port orijinal `sample1.rec` kaydını oynatır; başka bir port örneği (başsız) oynatmayı kaydeder; akış + zamanlama farklarını ölçer. |
| `compiled_exe_parity.py` | Port bir kaydı bağımsız exe'ye derler (`--compile`), onu çalıştırır (gizli pencere, otomatik oynatma, kendi kapanma) ve oynatmayı kaydederek doğrular. |

Çıktılar `%TEMP%\tt-parity-*` altına yazılır; golden girdi olarak
`core/tests/golden/sample1.rec` (orijinal program tarafından kaydedilmiş)
kullanılır.

Not: Betikler pencereleri `PostMessage` ile sürer ve modern dosya
iletişim kutusunu klavye/koordinat ile kullanır; ekranı kaplayan başka
pencereler (tam ekran terminal vb.) betiği etkileyebilir.
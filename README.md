# Rusty Task — TinyTask 1.77 uyumlu Rust portu

TinyTask 1.77'nin davranışsal olarak uyumlu, Rust ile sıfırdan yazılmış
reimplementasyonu: klavye ve fare girdisini kaydeder, `.rec` dosyalarına
kaydeder ve aynı formatta oynatır. Ekran görüntüsü + girdi enjeksiyonu ile
çalışır; hiçbir süreç belleği okunmaz.

> Orijinal program: TinyTask 1.77 — "Copyright © 2019, All Rights Reserved".
> Bu depo orijinal ikiliyi dağıtmaz; yalnızca davranış analizi için kullanıldı.
> Rust kodu bu repo altında yeni yazılmıştır; lisans seçimi kullanıcıya aittir
> (öneri: MIT + üstteki atıf notu).

## Hızlı başlangıç

```bat
cd C:\Users\Kaganpcc\Projects\rusty-task
cargo build --release
target\release\rusty-task.exe
```

Araç zinciri: Rust 1.100+ (MSVC). Harici crate bağımlılığı **yok** — Win32
çağrıları elle yazılmış FFI ile yapılır, derleme tamamen çevrimdışı çalışır.
Tek exe, konsol penceresi açılmaz (Windows subsystem + comctl32 v6 manifestı
gömülü).

- Pencere ekranın ortasında açılır; tek pencere + 6 düğmeli araç çubuğu:
  **Aç**, **Kaydet**, **Kayıt** (kırmızı yuvarlak), **Oynat** (yeşil üçgen),
  **Exe**, **Menü** — TinyTask gibi kompakt.
- Alt şeritte kısa ipuçları gösterilir ("Recording…", "20 events" gibi).
- Varsayılan kısayollar: **Ctrl+Shift+Alt+R** kayıt başlat/durdur,
  **Ctrl+Shift+Alt+P** oynatma başlat/durdur (INI ile değiştirilebilir).
- Oynatmayı **PAUSE** veya **ScrollLock** durdurur.
- Ayarlar `target\release\rusty-task.ini` içinde (`[RustyTask]` bölümü,
  orijinal anahtarlar + `playback_loops`, `continuous_playback`, `sample_ms`).

## Mimari

```
core/   başsız çekirdek (test edilebilir, Win32'siz)
        event.rs      20 baytlık olay kaydı + .rec doğrulama kuralları
        recording.rs kayıt tamponu, "durdur tıklaması" kuyruk kırpması
        plan.rs       oynatma planı: hız kuralları, 100x hızlı sıçrama
        settings.rs   hız semantiği, kısayollar, INI modeli
        ini.rs        [RustyTask] okuma/yazma (atomik kaydetme)
        compile.rs    derlenen-exe: gömülü kayıt okuma/yazma (legacy + native)
app/    Win32 sunum katmanı (sıfır bağımlılık)
        ffi.rs        elle yazılmış Win32 bildirimleri
        mainwin.rs    pencere, mesaj döngüsü, araç çubuğu, bağlam menüsü
        recorder.rs   10 ms anket kayıt motoru (ayarlanabilir hassasiyet)
        player.rs     oynatma motoru: SendInput + QPC zamanlama
        dialogs.rs    dosya seçiciler, sayı istemi, hakkında
        menu.rs       hız/döngü/kısayol/araç çubuğu menüleri
```

## Parite kanıtları

Orijinal ikili (sha256 `75e06ac5…`) yerel Ghidra ile tersine mühendislikten
geçirildi; tüm kurallar `PARITY.md` içinde kayıtlıdır. Doğrulama:

| Test | Sonuç |
|---|---|
| `.rec` formatı (20 bayt kayıt, başlık yok, doğrulama kuralları) | birebir |
| Kayıt farklılaması: orijinal ve port aynı betikli girdiyi kaydetti | 19/19 olay **birebir aynı** (tipler, tuş/tarama kodları, koordinatlar) |
| Oynatma: port orijinal kaydı oynattı, başka bir örnek kaydetti | 15/15 olay **birebir aynı**, boşluklar ±60 ms |
| Golden testler (`cargo test`) | 21 test yeşil |

## Orijinalden farklı yapılan sağlamlaştırmalar

1. **Unicode yollar** — tüm dosya işlemleri W API ile; ANSI sabit tamponlar yok.
2. **Atomik kayıt** — `.rec` ve INI temp+rename ile yazılır (orijinal siliyor,
   sonra yazıyordu → çökme riski).
3. **Zamanlama** — `QueryPerformanceCounter` + hibrit uyku/spin; `GetTickCount`
   49.7 gün taşması ve timer-tabanlı sürüklenme yok.
4. **Arka plan kısayollar** — kısayol ve durdurma tuşları `GetAsyncKeyState`
   ile okunur; pencere odakta değilken de çalışır (orijinal kuyruk durumuna
   bakıyordu ve tuşu kaçırıyordu).
5. **Derlenen-exe döngü hatası** — döngü marker'ı 0 ise orijinal derlenen exe
   hiç oynatma yapmıyordu; port `>= 1` kırpıyor.
6. **Tek seferlik tetikleme** — kısayol basılı tutulduğunda sürekli
   toggle yapma hatası (edge-trigger).
7. **Doğrulama uyarısı** bozuk `.rec` için "yine de yükle" onayı korundu.
8. **Yapışkan tuş koruması** kayıt/oynatma başında ve hata yollarında.
9. Yükseltilmiş (admin) hedeflere girdi gönderilemezse net hata raporu.

## Tanılama anahtarları

| Anahtar | Davranış |
|---|---|
| `--selftest-record <ms> <dosya>` | UI'sız kayıt: <ms> boyunca kaydeder ve `.rec` yazar |
| `--compile <girdi.rec> <çıktı.exe>` | UI'sız derleme: kaydı bağımsız exe'ye gömer |
| `--dialogtest` | Kaydetme diyalogunu açar, sonucu stdout'a yazar |
| `<dosya>.rec` (argüman) | Dosyayı yükler (sürükle-bırak / komut satırı) |

Bir exe'ye gömülü kayıt (derlenen exe) çalıştırıldığında pencere gizlenir,
kayıt otomatik oynatılır ve bittiğinde program kendini kapatır — orijinalin
davranışıyla aynı.

## Lisans / atıf

Orijinal yazılımın telif bildirimi yukarıdadır. Bu depodaki Rust kodu
kullanıcıya aittir. Orijinal ikili hiçbir şekilde yeniden dağıtılmaz.
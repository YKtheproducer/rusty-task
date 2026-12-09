# Rusty Task — TinyTask 1.77 uyumlu Rust portu

**[English](README.en.md) | [Türkçe](README.md)**

**TinyTask 1.77 ile birebir uyumlu, Rust ile sıfırdan yazılmış klavye/fare makro
kaydedici ve oynatıcı.** Tek statik `.exe` (371 KB, hiçbir çalışma zamanı
bağımlılığı yok), konsol penceresi yok, kurulum gerektirmez. Orijinalin `.rec`
dosyalarını olduğu gibi okur ve orijinalin kabul edeceği dosyaları yazar.

Ekran görüntüsü + girdi enjeksiyonu ile çalışır; hiçbir süreç belleği
okunmaz — bu yüzden oyunların korumaları tarafından engellenmez.

> Orijinal program: TinyTask 1.77 — "Copyright © 2019, All Rights Reserved".
> Bu depo orijinal ikiliyi dağıtmaz; yalnızca davranış analizi için kullanıldı.
> Rust kodu bu repo altında yeni yazılmıştır (MIT + üstteki atıf notu).

## Neden Rusty Task?

| | Orijinal TinyTask 1.77 | Rusty Task |
|---|---|---|
| Dil / çalışma zamanı | C (ANSI Win32) | Rust, statik bağlı (VC++ runtime gerekmez) |
| Dosya yolları | ANSI sabit tamponlar (Türkçe/Unicode yollarda kayıp) | Tam Unicode |
| Zamanlama | `GetTickCount` + timer (49.7 günde taşar, sürüklenir) | `QueryPerformanceCounter` + hibrit bekleme |
| Kaydetme | Dosyayı silip yazma (çökmede ver kaybı) | Atomik temp + rename |
| Kısayollar | Pencere odakta değilken kaçırır | Fiziksel tuş durumu: her zaman çalışır |
| Hotkey | Basılı tutulduğu sürece tekrar tetiklenir | Tek seferlik tetikleme |
| Derlenen exe | Döngü ayarı 0 ise hiç oynamıyor | Döngü `>= 1` kırpma |
| Bellek erişimi | Yok (ekran + girdi) | Yok (ekran + girdi) |
| Dış bağımlılık | — | **Yok** (elle yazılmış Win32 FFI, tek dosya) |

Doğrulama: orijinal ikili ile **canlı farklılama testleri** — kayıt akışı
birebir, oynatma akışı birebir (±60 ms zamanlama), derlenen exe birebir.
Ayrıntılar `PARITY.md` içinde.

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
- Araç çubuğu kaybolursa **Ctrl+Shift+Alt+S** geri getirir.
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

## Advanced mod (görüntü-tabanlı oynatma)

Klasik modda adımlar arasındaki süreler kayıttan okunur (sabit zamanlayıcı).
Advanced modda ise oynatma, ekranda bir görselin belirmesini bekler:

1. Sağ tık → **Playback Mode → Advanced (waits for visuals)**.
2. İzlemek istediğin arayüz öğesinin üzerine fareyi getir → sağ tık →
   **Add Visual Wait (cursor area)…** (ekrandan 96×96 örnek alınır).
3. Kaydı kaydet → şablon .rec dosyasının yanına xxx.wait00.png olarak
   yazılır.
4. Oynat → motor ekranı yakalar, şablonu arar (NCC eşleştirme,
   çok ölçekli arama ~100 ms) ve bulunca bir sonraki adıma geçer.

Görsel bulunamazsa zaman aşımına kadar bekler (Vision Timeout menüden
ayarlanır, varsayılan 8 sn) ve oynatmaya devam eder. Klasik modda aynı
kayıt sabit sürelerle oynar.

Ekran görüntüsü yakalama GDI BitBlt ile, şablonlar PNG (image kütüphanesi),
eşleştirme kendi matcher'ımızla (bağımlılık yok, testli). 12 birim testi:
konum bulma, eşik, zaman aşımı, değişim algılama.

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
# Rusty Task — TinyTask 1.77 uyumlu Rust portu

**[English](README.en.md) | [Türkçe](README.md)**

**TinyTask 1.77 kayıt biçimini destekleyen, Rust ile yazılmış klavye ve fare
makro kaydedicisi ve oynatıcısı.** Tek statik Windows çalıştırılabilir
dosyası olarak sunulur. Kayıt Windows girdi kancalarını, oynatma Windows
girdi enjeksiyonunu, görsel beklemeler ekran görüntülerini kullanır.

> Orijinal program: TinyTask 1.77 — "Copyright © 2019, All Rights Reserved".
> Bu depo orijinal ikiliyi dağıtmaz; yalnızca davranış analizi için kullanıldı.
> Rust kodu bu repo altında yeni yazılmıştır (MIT + üstteki atıf notu).

## Neden Rusty Task?

| | Orijinal TinyTask 1.77 | Rusty Task |
|---|---|---|
| Dil / çalışma zamanı | C (ANSI Win32) | Rust, statik bağlı (VC++ runtime gerekmez) |
| Dosya yolları | ANSI sabit tamponlar (Türkçe/Unicode yollarda kayıp) | Tam Unicode |
| Zamanlama | `GetTickCount` + zamanlayıcı | Kayıtta QPC zaman damgası, oynatmada mutlak hedef zaman |
| Kaydetme | Dosyayı silip yazma | Geçici dosya ve yeniden adlandırma, gerekirse doğrudan yazma |
| Kısayollar | Pencerenin girdi durumuna bağlı | Windows genel tuş durumu |
| Hotkey | Basılı tutulduğu sürece tekrar tetiklenir | Tek seferlik tetikleme |
| Derlenen exe | Döngü ayarı 0 ise hiç oynamıyor | Döngü `>= 1` kırpma |
| Bellek erişimi | Yok (ekran + girdi) | Yok (ekran + girdi) |
| Derleme bağımlılıkları | — | PNG için `image` dahil Rust paketleri ve elle yazılmış Win32 bağları |

Depodaki örnek kayıtlar TinyTask 1.77 uyumluluğuna dair geçmiş ölçümleri
korur. Güncel test yöntemi ve sonuçları [10 Aralık raporunda](CHANGES-2026-12-10.md)
ve [test kılavuzunda](tools/README.md) yer alır.

## Hızlı başlangıç

```bat
cd C:\Users\Kaganpcc\Projects\rusty-task
cargo build --release
target\release\rusty-task.exe
```

Kararlı Rust MSVC araç zinciriyle derlenir. Cargo ilk derlemede kilitli
paket bağımlılıklarını edinir. Windows çalıştırılabilir dosyası VC++ çalışma
zamanını statik bağlar ve ortak denetimler bildirimini içerir.

- Kompakt Windows penceresinde **Aç**, **Kaydet**, **Kayıt**, **Oynat**,
  **Exe** ve **Menü** düğmeleri bulunur. Kayıt veya oynatma sırasında
  etkin düğme **Durdur** olur.
- Pencere başlık çubuğundan taşınabilir. **Tab** veya sağ ve sol ok tuşlarıyla düğme
  seçilir, **Enter** ya da **Boşluk** ile çalıştırılır. Sağ tık da
  **Menü** düğmesiyle aynı menüyü açar.
- İsteğe bağlı alt şerit kayıt ve oynatma durumunu gösterir. Pencere son
  konumunu hatırlar ve kaydedilmiş özel araç çubuğu görselini kullanır.
- Varsayılan kısayollar: **Ctrl+Shift+Alt+R** kayıt başlat/durdur,
  **Ctrl+Shift+Alt+P** oynatma başlat/durdur (INI ile değiştirilebilir).
- Oynatmayı **PAUSE** veya **ScrollLock** durdurur.
- Araç çubuğu kaybolursa **Ctrl+Shift+Alt+S** geri getirir.
- Ayarlar `target\release\rusty-task.ini` içinde (`[RustyTask]` bölümü,
  orijinal anahtarlar ile `playback_loops` ve `continuous_playback`).
  `sample_ms` belirtilirse 1–100 ms arası eski örnekleme modu kullanılır.
  Bu ayar yoksa Windows girdi kancaları kısa tuş vuruşlarını, tuş tekrarlarını
  ve fare olaylarını geliş sırasıyla yakalar.

## Mimari

```
core/   başsız çekirdek (test edilebilir, Win32'siz)
        event.rs      20 baytlık olay kaydı + .rec doğrulama kuralları
        recording.rs kayıt tamponu, "durdur tıklaması" kuyruk kırpması
        plan.rs       oynatma planı: hız kuralları, 100x hızlı sıçrama
        settings.rs   hız semantiği, kısayollar, INI modeli
        ini.rs        [RustyTask] okuma/yazma
        compile.rs    derlenen-exe: gömülü kayıt okuma/yazma (legacy + native)
app/    Win32 sunum katmanı
        ffi.rs        elle yazılmış Win32 bildirimleri
        mainwin.rs    pencere, mesaj döngüsü, araç çubuğu, bağlam menüsü
        recorder.rs   girdi kancalarıyla kayıt ve isteğe bağlı eski örnekleme
        player.rs     mutlak hedef zamanlarla girdi oynatma
        dialogs.rs    dosya seçiciler, sayı istemi, hakkında
        menu.rs       hız/döngü/kısayol/araç çubuğu menüleri
```

## Geçmiş uyumluluk ölçümleri

Tablo, 9 Aralık 2026 tarihli örnekleri ve ölçümleri özetler.
Orijinal programın davranışı [PARITY.md](PARITY.md) dosyasında açıklanır.

| Test | Sonuç |
|---|---|
| `.rec` formatı (20 bayt kayıt, başlık yok, doğrulama kuralları) | birebir |
| Kayıt farklılaması: orijinal ve port aynı betikli girdiyi kaydetti | 19/19 olay **birebir aynı** (tipler, tuş/tarama kodları, koordinatlar) |
| Oynatma: port orijinal kaydı oynattı, başka bir örnek kaydetti | 15/15 olay **birebir aynı**, boşluklar ±60 ms |
| Güncel otomatik testler | `cargo test --workspace` |

## Orijinalden farklı yapılan sağlamlaştırmalar

1. **Unicode yollar** — tüm dosya işlemleri W API ile; ANSI sabit tamponlar yok.
2. **Kaydetme** sırasında `.rec` ve INI için geçici dosya oluşturulur ve
   yeniden adlandırılır. Bu işlem başarısızsa doğrudan yazılır ve yazım
   kesintiye uğrayabilir.
3. **Zamanlama** için mutlak hedef zamanlar ve yüksek çözünürlüklü zamanlayıcı
   kullanılır. Normal girdi gönderiminde harcanan süre sonraki olaylara birikmez.
4. **Arka plan kısayollar** — kısayol ve durdurma tuşları `GetAsyncKeyState`
   ile okunur; pencere odakta değilken de çalışır (orijinal kuyruk durumuna
   bakıyordu ve tuşu kaçırıyordu).
5. **Derlenen-exe döngü hatası** — döngü marker'ı 0 ise orijinal derlenen exe
   hiç oynatma yapmıyordu; port `>= 1` kırpıyor.
6. **Tek seferlik tetikleme** — kısayol basılı tutulduğunda sürekli
   toggle yapma hatası (edge-trigger).
7. **Doğrulama uyarısı** bozuk `.rec` için "yine de yükle" onayı korundu.
8. Kayıt, başlangıçta basılı girdilerin ilk bırakma olaylarını atlar.
   Oynatma tamamlandığında, durdurulduğunda veya hata verdiğinde kendisinin
   basılı bıraktığı tuşları ve fare düğmelerini bırakır.
9. Fare hareketi gönderilemezse oynatıcı hata bildirir. Klavye ve fare düğmesi
   için kullanılan eski Windows API'leri teslim durumunu bildirmez.

Kısayollar Windows'un ortak tuş durumunu okur. Kaydedilmiş oynatma kısayolu,
Pause veya Scroll Lock oynatmayı durdurabilir. Pencere odağı, ekran düzeni ve
Windows zamanlaması gerçek zamanlı oynatmayı etkileyebilir.

## Advanced mod (görüntü-tabanlı oynatma)

Klasik modda adımlar arasındaki süreler kayıttan okunur (sabit zamanlayıcı).
Advanced modda ise oynatma, ekranda bir görselin belirmesini bekler:

1. Sağ tık → **Playback Mode → Advanced (waits for visuals)**.
2. İzlemek istediğin arayüz öğesinin üzerine fareyi getir → sağ tık →
   **Add Visual Wait (cursor area)…** (ekrandan 96×96 örnek alınır).
3. Kaydı kaydet → şablon .rec dosyasının yanına xxx.wait00.png olarak
   yazılır.
4. Oynat → motor ekranı yakalar, şablonu arar (NCC eşleştirme,
   çok ölçekli arama) ve bulunca bir sonraki adıma geçer.

Görsel bulunamazsa zaman aşımına kadar bekler (Vision Timeout menüden
ayarlanır, varsayılan 8 sn) ve oynatmaya devam eder. Klasik modda aynı
kayıt sabit sürelerle oynar.

Ekran görüntüsü yakalama GDI BitBlt ile, şablonlar PNG (image kütüphanesi),
eşleştirme uygulamanın kendi algoritmasıyla yapılır. Testler konum bulma,
eşik, zaman aşımı, iptal ve değişim algılamayı kapsar.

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
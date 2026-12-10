# TinyTask 1.77 — Tersine Mühendislik Defteri (Rusty Task portu için)

**[English](PARITY.en.md) | [Türkçe](PARITY.md)**

> Durum: 1. Adım (Keşif/Analiz) **tamamlandı**. Patika tersine mühendislikten geçirildi
> (yerel Ghidra 12.1.4 + REA araçları; REA'nın uzak sağlayıcıları kurulu olmadığı için
> derin analiz yerel Ghidra ile yapıldı, REA PE araçları import/resource kanıtı verdi).

## 1. Hedef kimliği (observed)

| | |
|---|---|
| Dosya | `C:\Users\Kaganpcc\Downloads\tinytask-1-77-0-0\tinytask-1-77.exe` |
| SHA-256 | `75e06ac5b7c1adb01ab994633466685e3dcef31d635eba1734fe16c7893ffe12` |
| Biçim | PE32, i386, 36.352 bayt, image base 0x400000 |
| Sürüm/kimlik | "TinyTask 1.77", class `TinyTaskClass`, "Copyright © 2019, All Rights Reserved", build date "Nov 4 2019 @ 03:40:02" |
| Bölümler | .text 0x1000 (raw 0x200), .rdata 0x5000 (raw 0x3a00), .data 0x6000 (raw 0x4600), .rsrc 0x7000 (raw 0x5000) |
| Kaynaklar | RT_ICON 4002, RT_GROUP_ICON 4001, RT_VERSION, RT_MANIFEST, RT_BITMAP 4002 (araç çubuğu), 3× RT_DIALOG |
| Import özeti | KERNEL32 (dosya G/Ç, INI, Heap), USER32 (GetAsyncKeyState/keybd_event/mouse_event/SetCursorPos/GetCursorPos/SetKeyboardState/MapVirtualKeyA/GetKeyState/VkKeyScanA — **polling tabanlı**, SetWindowsHookEx YOK), GDI32 (BitBlt → araç çubuğu), comdlg32 (GetOpen/SaveFileName), SHELL32 (ShellExecute) |

REA kanıt kimlikleri: import tablosu `ev_e22ce4d81502a6d647da22db8e6d5b4fa7ad98923ab55aca64b710280d210908`, kaynaklar `ev_49d9ceea41a45225c69138afc87ba3a42d75b3f3f17426be3d94da282fa013f4`.

## 2. Fonksiyon haritası (Ghidra decompile, 42 fonksiyon)

| RVA | Rol |
|---|---|
| `0x401000` | WinMain: sınıf kaydı, pencere, INI yükleme, exe-embed modu, mesaj döngüsü |
| `0x401489` | Ana pencere yordamı: tüm WM_COMMAND menüleri (0x8000–0x801b), zamanlayıcılar, kaydet/yükle/derle |
| `0x401489::0x8002` | Kayıt başlat/durdur hazırlığı (tuş temizliği, ScrollLock kapatma) |
| `0x401489::0x8003` | Oynatma başlat/döngü |
| `0x4032fd` | **Kayıt poll döngüsü** (10 ms) |
| `0x4034c6` | **Oynatma motoru** (zamanlayıcı başına bir olay) |
| `0x402f8e` | `.rec` yükleyici + doğrulama |
| `0x403ea0` | Dosya yazıcı (append destekli) |
| `0x403d51` | Dosya okuyucu |
| `0x403c71` | Dosya boyutu (NULL → kendi exe'si) |
| `0x403842` | Araç çubuğu için monokrom maske üretimi |
| `0x40392f` | Araç çubuğu görseli (default kaynak 4002 / özel BMP) + pencere boyutu |
| `0x403b09` | Dosya var mı (wildcard dizin çözümlemesi, `.`/`..` atlama) |

## 3. Olay kaydı formatı (4.1) — `Event` = 20 bayt, little-endian, sıralı dizi; `.rec` = bu dizinin ham baytları (başlık YOK)

```
offset  boyut  anlam
0x00    u32    tip    (WM_KEYDOWN/UP değerleriyle aynı sayısal uzay)
0x04    u32    data1  (tuş: vk | tarama<<8 ; fare: x)
0x08    u32    data2  (tuş: tarama kodu ; fare: y)
0x0c    u32    tick   (GetTickCount() ms, mutlak)
0x10    u32    hwnd   (GetForegroundWindow() — olay anındaki ön plan pencere)
```

Tip sabitleri (kayıtta üretim / oynatmada yorum):

| tip | anlam | data1 | data2 |
|---|---|---|---|
| 0x100 | tuş basım (WM_KEYDOWN) | vk \| tarama<<8 | tarama |
| 0x101 | tuş bırakma (WM_KEYUP) | vk \| tarama<<8 | tarama |
| 0x200 | fare hareket (WM_MOUSEMOVE) | x | y |
| 0x201 | sol tuş basım | x | y |
| 0x202 | sol tuş bırakma | x | y |
| 0x204 | sağ tuş basım | x | y |
| 0x205 | sağ tuş bırakma | x | y |

- Tuş olaylarında sağ/alt tuş durumu tutulmaz; ayrı modifier tuş olayları gelir.
- Koordinatlar ekran-absolute (GetCursorPos uzayı); fare tıklaması olaylarında da x,y yazılır ama
  oynatma tıklamada imleci **taşımaz** (mevcut konumda tıklar).
- `hwnd` alanı: kayıttan sonra kuyruktan kırpma (bkz. 4.3) ve `F11`? hayır — kuyruk kırpma
  "TinyTask penceresine sol tık" bitiş işaretidir.

### Yükleme doğrulaması (`0x402f8e`) — birebir kopyalanacak
```
geçersizse (boyut < 2) || (ilk bayt != 0) || (boyut % 20 != 0)
   → "This file does not appear to be a valid recording." uyarısı (caption: dosya yolu)
   → Kullanıcı "Hayır" derse yükleme iptal; "Evet" derse yine yüklenir
```
Not: ilk kaydın tipinin düşük baytı 0 olmalı (0x100/0x200 uyumlu, 0x201 başlarsa uyarı).
Sonra olay sayısı = (tahsis boyutu − 0x1000) / 20 (dosya + 0x1000 sıfır dolgu ayrılır).

## 4. Kayıt davranışı (`0x4032fd`) — 10 ms anket

1. Her 10 ms'de bir: sanal tuş kodları 1..0xff'te `GetAsyncKeyState` değişimi ara.
   - vk 1 (sol tuş): basış → 0x201, bırakma → 0x202 (x,y = imleç)
   - vk 2 (sağ tuş): basış → 0x204, bırakma → 0x205 (x,y = imleç)
   - diğer: basış → 0x100, bırakma → 0x101, data1 = vk | (MapVirtualKey(vk,0) << 8), data2 = MapVirtualKey(vk,0)
2. Tuş değişimi yoksa imleç değişimi ara: `(x + y) & 0xff` imza değiştiyse 0x200 (x,y).
3. Olay başına `GetForegroundWindow()` ve `GetTickCount()` yazılır.
4. Tampon başlangıçta 20.000 bayt büyür; sayaç +1.
5. Kayda başlarken önce:
   - `mouse_event(LEFTUP)` (yapışkan sol tuş bırak)
   - tüm tuşları (0x14/0x90/0x91 hariç) fiziksel olarak bırak (keybd_event KEYUP),
   - `SetKeyboardState(sıfır)` + 0..0xff `GetAsyncKeyState` boşaltma,
   - ScrollLock açıksa VkKeyScan(0x91) ile toggle kapat,
   - 1 ms bekle; durum = KAYIT; başlangıç `tick` saklanır; imleç imzası ve tuş durumları başlatılır.
6. Durdururken: süre kaydedilir; kuyruk kırpma (bkz 4.3).

## 4.3 Kuyruk kırpma (kayıt sonu)

Sondan başa doğru: tip != 0 VE DEĞİLSE (tip==0x201 VE hwnd==TinyTask penceresi) olan olayları atla;
ilk "TinyTask penceresine sol tık" olayında dur → sayaç = o olayın indeksi (yani o tık ve sonrası atılır).
Kalan kuyruk 20 baytlık 0 kayıtla sıfırlanır. Böylece Durdur tıklaması kayda karışmaz.

## 5. Oynatma davranışı (`0x4034c6`) — her timer tick'te bir olay

- **Durdurma**: PAUSE (0x13) veya ScrollLock (0x91) `GetKeyState` high-bit → dur.
- Olay tipine göre yorum:
  - 0x100/0x101: `keybd_event(vk, MapVirtualKey(vk,0), (extended?1:0) | (tip==0x101?2:0), 0)`
    - extended: vk 0x21..0x2e (PageUp..Delete) veya 0x11/0x5b/0x5c/0x5d
  - 0x200: `mouse_event(MOVE|ABSOLUTE, x*65535/SM_CXSCREEN, y*65535/SM_CYSCREEN)` + `SetCursorPos(x,y)`
  - 0x201/0x202: `mouse_event(LEFTDOWN|LEFTUP)` — imleç taşınmaz; kuyrukta sonraki tıklama için
    "mouse kullanıldı" bayrağı
  - 0x204/0x205: `mouse_event(RIGHTDOWN|RIGHTUP)`
- **Bekleme (sonraki olaya gecikme)** = `tick[i+1] − tick[i]`, ardından hız kuralı:
  - dahili hız 0 → değişmez (1x), 1 → ×2 (½x), 2..99 → ÷hız, 100 → özel hızlı mod
- **100x (max) modu**: yalnızca fare hareketi (0x200) zincirlerini sıçrar: her 6. harekette bir
  taşıma olayı + `SetCursorPos` + `Sleep(1)`; hareket dışı olayda durur; sonrasında timer 1 ms
  (hiç taşıma yoktuyse) / 75 ms (sıçrama yapıldıysa).
- **Bitiş**: son olaydan sonra bir şey tıklandıysa `Sleep(GetDoubleClickTime()/2)`;
  ardından ana pencereye WM_COMMAND 0x8003 ile "bitti" postalanır.
- **Döngü**: `0x8003` yeniden girdiğinde döngü sayacı +1; sonraki tur için sayaç sıfırlanır ve
  25 ms timer kurulur (koşul: (hi << 16 == 0) && (döngü sayacı < döngü sınırı || sürekli mod)).
  Döngü sınırı INI'dan gelmez (varsayılan 0); menüden ayarlanır (>= 2 → o değer, değilse 1).

## 6. Hız sözlüğü (INI/sürüm)

| INI `speed` | Menü etiketi | Davranış |
|---|---|---|
| 0 (varsayılan) | "Play Speed: 1x" | gecikme olduği gibi |
| 1 | "Play Speed: ½x" | gecikme ×2 |
| 2 | "Play Speed: 2x" | gecikme ÷2 |
| 3..99 | "&Play Custom Speed: %dx" | gecikme ÷N |
| 100 | "Play Speed: 100x" | hızlı sıçrama modu |

- Özel hız penceresi "Playback speed multiplier (1-100)" der; kod 1..1000 kabul eder, üst sınır 1000.
  **(Parite tuzağı): özel 1 = ½x**; menüdeki "1x" gerçekten normal hızdır.

## 7. Derleme-EXE (çift mod) — `Compile`

- `.rec` kaydet (menu 0x8001): hedef dosyayı sil → olay dizisini ham yaz.
- `.exe` derle (menu 0x8004): kendi exe'sini hedefe kopyala → kopya üzerinde:
  - `@@@`? hayır: 5 baytlık `@@@@@` (0x406044 = döngü) ve `$$$$$` (0x40604c = hız) alanlarını
    `%05d` biçiminde döngü sayısı ve hız değeriyle değiştir (kaynaklar her yerde aranır),
  - PE imzası + 0x58'deki 4 baytlık checksum alanını sıfırla,
  - dosya sonuna olay dizisini ekle (append),
  - "Compile successful!" mesajı.
- Çalıştırma: kendi boyutu 36352 (> tam orijinal boyutu) ise embed modu:
  - INI yüklenmez; 0x406044/0x40604c marker'ları okunur (atoi → hız & 0xff, döngü),
  - olaylar kendi dosyasının **36372? değil 36352 offsetinden** okunur,
  - pencere gizli (SW_HIDE), oynatma bitince otomatik kapanma.
- **BULUNAN HATA**: döngü marker'ı 0 (ör. INI'da döngü hiç ayarlanmamış) ise derlenen exe
  hiç oynatma yapmaz (0 < 0 sağlanmaz). Rust portta: embed derlemede döngü >= 1 kırpma.

## 8. INI ayarları (exe yolundan türetilen `<ad>.ini`, `[TinyTask]`)

| anahtar | varsayılan | anlam |
|---|---|---|
| window_x / window_y | ekran ortası | pencere konumu |
| speed | 0 | dahili hız değeri (bkz. §6) |
| speed_custom | 8 | özel hız çarpanı |
| record_key | 0 | 0 = Ctrl+Shift+Alt+R, 1 = PrintScreen, 8 = F8, 12 = F12 |
| play_key | 0 | 0 = Ctrl+Shift+Alt+P, 1 = PrintScreen, 8 = F8, 12 = F12 |
| topmost | 0 | her zaman üstte |
| hide_captions | 0 | başlık şeridi yüksekliği (0/12) |
| toolbar_padding | 5 | buton dolgusu |
| toolbar_image | (boş) | özel araç çubuğu BMP yolu |

Kapatırken tüm ayarlar yazılır. `bash` yok; INI okuma/yazma Win32 `GetPrivateProfile*` ile.

## 9. Araç çubuğu / pencere (app katmanı portu için)

- 6 buton: Open(0x8000) Save(0x8001) Record(0x8002) Play(0x8003) Menu(0x8005) + bant kaynağı
  `RT_BITMAP 4002`, 7 hucre (6. hücre = kayıt vurgusu), buton genişliği = resim/7.
- WM_PAINT: iki BitBlt (normal + maska), IMAGEBAK...; sağ tık 0x8005 = bağlam menüsü.
- WM_LBUTTONDOWN: `((x & 0xffff) - (pad>>1)) / (pad + btnW)` → 0..5 kırpma → WM_COMMAND 0x8000+i.
- Özel BMP: en/7 >= 10, boy >= 10, en <= ekran genişliği değilse uyarı + stoğa dönüş.
- Menüler: ½x/1x/2x/100x/özel hız, sürekli oynatma, döngü sayısı, kayıt/oynatma kısayolu
  (çakışma kontrolü), her zaman üstte, başlıkları göster, özel/varsayılan araç çubuğu, web sitesi,
  hakkında. Özel hız/döngü istemleri MessageBox içine enjekte edilen STATIC-edit ile alınır.

## 10. Uyumluluk Defteri (port takibi)

| Modül | Durum | Not |
|---|---|---|
| core/event.rs | planlandı | 20 bayt kayıt, LE encode/deocode |
| core/recording.rs | planlandı | tampon, kuyruk kırpma, sayaç |
| core/codec.rs | planlandı | .rec yaz/oku + doğrulama (birebir) |
| core/settings.rs | planlandı | INI anahtarları |
| core/schedule.rs | planlandı | hız kuralları, 100x sıçrama planı |
| core/compile.rs | planlandı | marker'lar, append, embed okuma |
| app (pencere/araç çubuğu/menü) | planlandı | Win32 kaydı |
| app recorder | planlandı | 10 ms anket (parite) + yüksek hassasiyet modu |
| app player | planlandı | SendInput + hassas zamanlayıcı |

Bu bölüm ve 9 Aralık 2026 ölçümleri tarihsel başvurudur. Güncel değişiklikler
ve doğrulama sonuçları [10 Aralık raporunda](CHANGES-2026-12-10.md) yer alır.

## 11. İlk sürüm için planlanan sağlamlaştırmalar ("daha hatasız")

1. Unicode/wide dosya yolları (orijinal ANSI `*A` API'leri).
2. Zamanlama: `QueryPerformanceCounter` + elit timer bekleme (GetTickCount 49.7 gün taşması yok).
3. Atomik kayıt (temp + rename) — orijinal dosyayı silip yazma sırasında çökme riski.
4. Döngü marker'ı >= 1 kırpma (embed modundaki "hiç oynamama" hatası).
5. Daha kısa varsayılan anket aralığı (1–2 ms) ile kaçırılan tuş vuruşlarının önlenmesi
   (parite modu ayrı bir seçenek: `sample_ms`, varsayılan parite 10).
6. Çok monitör/virtual-screen doğru eşleme (SM_CXVIRTUALSCREEN), yüksek DPI farkındalığı.
7. Tampon/sınır kontrolleri (255 baytlık sabit tamponlar kaldırıldı).
8. Yükseltilmiş (admin) hedeflere girdi gönderilemezse net hata raporu.
9. Oynatma sonu/yeni oynatma arasında "yapışkan tuş" koruması (başlat/bitir temizliği + hata yolu).
10. Yapılandırma yazımı atomik; bozuk INI'de varsayılanlara düşüş.

## 11.1 Geçmiş doğrulama sonuçları (2026-12-09)

| Doğrulama | Yöntem | Sonuç |
|---|---|---|
| `.rec` formatı | orijinal ikiliden golden kayıt + round-trip | 380 bayt, 19 olay, bayt bazında birebir |
| Kayıt farklılaması | iki program da aynı betikli girdiyi kaydetti | 19/19 olay birebir (tipler, tarama kodları, x/y) |
| Oynatma paritesi | port orijinal kaydı oynattı, başka örnek kaydetti | 15/15 olay birebir, boşluklar ±60 ms |
| Hız semantiği | birim testleri (½x/2x/Nx/100x burst) | kurallar birebir port edildi |
| Derle-EXE | port bir exe derledi, çalıştırdı; başka bir örnek kaydetti | 15/15 olay birebir, otomatik oynatma + kendi kapanma ✓ |

## 11.2 Bring-up sırasında bulunan ve düzeltilen port hataları

1. **Manifest eksikliği**: modern ortak dosya iletişim kutusu (GetSaveFileNameW)
   comctl32 v6 bildirimi olmayan süreçte `__fastfail` (0xC0000409) ile çöküyordu.
   `app/build.rs` manifest'i PE'ye gömer (`/MANIFEST:EMBED /MANIFESTINPUT`).
2. **Yeniden girişilir re-entrancy panic'i**: `thread_local RefCell` ödünç alımı
   modal diyalog çağrısı boyunca tutuluyordu; diyalogun kendi pompası WM_TIMER'ı
   yeniden gönderince çift ödünç → panic → FFI sınırından abort (0xC0000409).
   Çözüm: `with_app()` — uygulamayı maple çıkar, çalıştır, geri koy.
3. **Kuyruk durumu kısayol okuması**: `GetKeyState` pencere arka plandayken tuşları
   kaçırıyordu (kayıt bazen başlamıyordu). `GetAsyncKeyState` (fiziksel durum)
   kullanıldı.
4. **QPC bekleme hatası**: `wait_ms` hedefi Sleep'ten SONRA hesaplanıyordu →
   beklemeler ~2x uzun sürüyordu. Başlangıç damgası önce alınacak şekilde düzeltildi.
5. **Client alanı küçük kalma**: pencere çerçevesi (WS_SYSMENU ile gelen başlık
   çubuğu) yüksekliğin çoğunu yiyordu; client 17 px kalıyor, araç çubuğu
   çizilemiyordu. `AdjustWindowRectEx` ile pencere boyutu istenen CLIENT
   boyutundan hesaplanıyor.
6. **Konsol penceresi**: `#![windows_subsystem = "windows"]` eklendi (orijinal
   gibi tek pencere, siyah konsol yok).
7. **Araç çubuğu glifleri**: varsayılan GUI font ▶/●/≡ gliflerini çizemiyordu;
   butonlar GDI primitifleriyle (Ellipse/Polygon/FillRect) ve Türkçe etiketlerle
   yeniden çizildi.
8. **İpucu şeridi butonların üzerine biniyordu**: şerit artık araç çubuğunun
   ALTINDA ayrı bir şeritte.
9. **Menü + modal diyalog**: bağlam menüsünün (TrackPopupMenu) modal döngüsü
   içinden sayı istemi/hakkında gibi modal pencereler açılıyordu; menü bozuluyor,
   düğmeler/öğeler kayboluyordu. Menü komutları artık menü kapanınca çalıştırılıyor
   (menu_open + pending_menu_cmd), modal sonrası araç çubuğu yeniden çiziliyor.
10. **Show hotkey**: Ctrl+Shift+Alt+S araç çubuğunu gizlenmiş/minimize/ekran dışı
    durumlarından geri getirir (tam ekran oyunlar topmost pencereleri de bastığı için).


## 11.3 Orijinal yazılımdaki doğrulanmış kusurlar (portta düzeltildi)

- Kayıt durdurma tıklaması sonrası kuyruk kırpma yalnızca sol tuş için çalışıyor.
- 100x modunda sağ tıklama `DAT_00406d18` bayrağını temizliyor (hareket
  patlaması tıklama sonrası da devam edebiliyor) — parite için korundu,
  `plan.rs` yorumlarında belgelendi.
- Özel hız penceresi "(1-100)" der; kod 1..1000 kabul edip üst sınır 1000 koyuyor.
- Döngü marker'ı 0 olan derlenmiş exe hiç oynatmıyor.
- Kaydetmeden önce hedef dosyayı siliyor (yarım yazma riski).
- Hotkey basılı tutulduğu sürece 50 ms aralıklarla tekrar tetikleniyor.

## 12. Lisans / atıf

Orijinal: TinyTask 1.77 — "Copyright © 2019, All Rights Reserved" (ücretsiz yazılım).
Port, TinyTask 1.77 kayıt biçimiyle uyumlu bir Rust uygulamasıdır.
Orijinal ikili hiçbir şekilde dağıtılmaz; yalnızca yerelde analiz edildi. Rust kodunun lisansı
kullanıcıya aittir; öneri: MIT VEYA ISC + üstteki atıf notu.
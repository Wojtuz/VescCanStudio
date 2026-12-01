# Handoff

Stan na 2026-12-01. Dokument dla osoby lub agenta, który przejmuje projekt.
Obsługa programu jest w [README.md](README.md), a propozycje zmian
w [POMYSLY.md](POMYSLY.md).

## Co to jest

LibVescCan Studio to program w Rust (egui) w stylu cangaroo. Odbiera i wysyła
surowe ramki CAN i ramki libVescCan przez CANable ze SLCAN lub candleLightem.
Jest pisany pod Windows, Linux i macOS.

## Najważniejsze na start

- **Nic nie było testowane na prawdziwym sprzęcie.** To pierwszy krok, który
  warto zrobić. Zacznij przy odłączonym silniku, od trybu „Tylko nasłuch”.
- **Program może wprawić silnik w ruch.** Nie osłabiaj tych zasad:
  - po uruchomieniu i po rozłączeniu nic nie jest wysyłane cyklicznie;
  - Esc i STOP zatrzymują całe wysyłanie cykliczne;
  - „Tylko nasłuch” blokuje wysyłanie także w wątku obsługującym adapter;
  - wartości spoza zakresu są odrzucane, a nie przycinane.
- **STOP nie zatrzymuje silnika.** Przerywa wysyłanie cykliczne, a w SLCAN nie
  usuwa ramek, które adapter już przyjął.

## Ustalenia z właścicielem

- Nowy program jest pisany od zera w Rust. **Starego kodu w Pythonie nie
  zmieniamy ani nie commitujemy.** Leży w katalogu nadrzędnym.
- Interfejs i dokumentacja są po polsku.
- Tabela po stronie libVescCan nie pokazuje wartości. Pojawiają się
  w osobnym panelu po kliknięciu ramki, razem z wykresami.
- Po stronie libVescCan jest zawsze drzewko: urządzenie → Command / Status →
  ramki. Urządzenia są ułożone według VESC ID, a ramki według numeru komendy.
- Kliknięcie VESC ID przełącza zapis dziesiętny i `0xXX`.

Decyzje podjęte podczas pisania, które właściciel może zmienić:

- „Kolejno” i „Według ID” dotyczą tylko RAW.
- Ramki TX są w drzewku pod urządzeniem, do którego zostały wysłane.
- Ramki z nieznaną komendą są w dodatkowym folderze „Nieznane”. Puste foldery
  nie są pokazywane.
- Kliknięcie VESC ID nie zaznacza ramki ani nie otwiera panelu.
- Każda zmienna ma osobny wykres.

## Repozytoria

- **To repo** (`rust/`) zawiera tylko nowy program. Gałąź to `main`. W chwili
  pierwszego commita nie było zdalnego repozytorium, a właściciel prosił, żeby
  **jeszcze nigdzie nie pushować**. Przed pushem zapytaj o zgodę.
- **Katalog nadrzędny to osobne repozytorium** ze starym kodem. Też nie ma
  commitów, a `.gitmodules` i `vendor/libVescCan` były w nim w indeksie
  jeszcze przed rozpoczęciem tej pracy. Komendy git dla nowego programu
  uruchamiaj w `rust/`. W katalogu nadrzędnym nie używaj `git add .`, bo doda
  stary kod, a `rust/` tylko jako odnośnik do osobnego repo.
- **libVescCan** to submoduł `vendor/libVescCan` na commicie
  `5bf7b13bdfe128af18db3f6e08ea4207d68d6ad7`. Nie zmieniaj jego plików.
- Katalogi `rust/` i nadrzędny zachowały stare nazwy. Zmieniła się nazwa
  programu, pakietu i pliku wykonywalnego.

## Budowanie i sprawdzanie

Wszystkie polecenia uruchamiaj w katalogu z `Cargo.toml`:

```sh
git submodule update --init
cargo run --release
cargo test
cargo clippy --all-targets
cargo fmt --check
cargo test screenshots -- --ignored
```

Ostatnie polecenie zapisuje obrazy okna w `target/screenshots/`. Obejrzyj je
po każdej zmianie interfejsu, bo testy nie wykryją np. uciętego tekstu.

Na Windowsie otwarty program blokuje podmianę pliku `.exe`. Objawia się to
błędem „Odmowa dostępu” podczas budowania wersji release.

## Budowa kodu

| Plik | Zawartość |
|---|---|
| `build.rs` | kompiluje libVescCan i poprawia kopię jej nagłówków |
| `native/bridge.c` | połączenie Rusta z C; wymienia tylko tablice liczb |
| `src/vesc.rs` | katalog ramek (pola, jednostki, zakresy), kodowanie i dekodowanie |
| `src/frame.rs` | ramka CAN i jej walidacja |
| `src/can/mod.rs` | lista adapterów, wątek połączenia, wysyłanie cykliczne |
| `src/can/slcan.rs` | SLCAN przez port szeregowy |
| `src/can/gsusb.rs` | candleLight (gs_usb) bezpośrednio przez USB |
| `src/can/demo.rs` | symulowana magistrala |
| `src/store.rs` | historia 100 000 ramek, grupy, filtr i podział na urządzenia |
| `src/history.rs` | wartości w czasie dla wykresów, osobno od historii ramek |
| `src/inspector.rs` | panel „Szczegóły” i wykresy |
| `src/compose.rs` | formularz wysyłania |
| `src/app.rs` | okno, tabela RAW, drzewko, lista nadawania i testy interfejsu |
| `src/main.rs` | start programu, nazwa i skopiowanie starych ustawień |

Przepływ danych: adapter → wątek połączenia → kolejka zdarzeń →
`App::update_state` → `Store` (tabele) i `History` (wykresy). Polecenia
z interfejsu wracają do wątku osobną kolejką. Kolejka zdarzeń ma limit,
a ramki pominięte po jego przekroczeniu są liczone.

## Pułapki

- **Kolejność pól** w `src/vesc.rs` musi być taka sama jak w `native/bridge.c`.
- **Poprawki do libVescCan:**
  - `build.rs` zamienia stałe MUX na `#define`, bo MSVC ich nie przyjmuje
    (C2099), i poprawia odczyt liczb bez znaku;
  - `bridge.c` poprawia napięcie STATUS_9 powyżej 32,767 V. Próg to dokładnie
    32768 po skalowaniu, a wcześniejszy próg 32767 powodował niezdefiniowane
    zachowanie;
  - gdy po aktualizacji makra odczytu będą inne, budowanie celowo się zatrzyma.
- **Zakres i32** jest celowo trochę mniejszy od pełnego. libVescCan liczy na
  `f32`, więc tuż przy granicy wartość zmieniała znak.
- **Długość ramek:** status może być dłuższy, niż oczekuje libVescCan, ale
  polecenie musi mieć dokładną długość. Zwykły VESC używa komend 5 i 6
  do czegoś innego.
- **SLCAN w CANable:** nie ma polecenia `L`. Tylko nasłuch włącza `M1` przed
  `O`. Nie wysyłaj pustego `CR`, bo według komentarza w kodzie canable2-fw
  może to powtórzyć ostatnią wysłaną ramkę. Wiadomo to z kodu firmware, a nie
  z testów na sprzęcie.
- **Znaczenie TX:** w gs_usb adapter potwierdził ramkę, a w SLCAN tylko ją
  przyjął.
- **Linux i gs_usb:** na czas połączenia program odłącza sterownik jądra,
  więc `canX` znika.
- **Klikanie w tabelach:** wiersze przesuwają się między wciśnięciem
  a puszczeniem przycisku. `App::clicked` wybiera to, co było pod kursorem
  w chwili wciśnięcia. Nie zastępuj tego zwykłym `response.clicked()`.
  Pilnuje tego test `rows_can_be_clicked_while_frames_keep_coming`.
- **Czas w testach interfejsu:** `egui_kittest` domyślnie przesuwa zegar
  o 0,25 s na krok, więc dłuższe przytrzymanie przestaje być kliknięciem.
  W takich testach ustaw `with_step_dt`.
- **Pauza:** `Store` jest kopiowany, a `History` nie, bo może mieć ok. 120 MB.
  Zapamiętuje tylko chwilę, na której ma się zatrzymać widok.
- **Duże wykresy:** z każdego odcinka zostają minimum i maksimum, żeby
  nie zniknęły krótkie skoki.
- **Ustawienia:** ich folder zależy od nazwy w `src/main.rs`. Przy pierwszym
  uruchomieniu program kopiuje `app.ron` z folderu „VESC CAN Studio”, jeśli nie
  ma jeszcze nowych ustawień. Starych nie usuwa.
- **Czcionka** nie ma niektórych znaków, np. „●” i „→”. Takie znaki przerywają
  testy interfejsu, a w programie są widoczne jako prostokąty.

## Co sprawdzono

Dokładny stan jest w [README.md](README.md#co-sprawdzono). W skrócie:

- **Windows:** testy, clippy, budowanie release i uruchomienie.
- **Linux:** tylko testy w WSL, na wersji debug zbudowanej na Windowsie
  kompilatorem Zig. Okno jednej z wcześniejszych wersji działało na Waylandzie
  z `LIBGL_ALWAYS_SOFTWARE=1`. Z domyślną grafiką WSLg się nie uruchamia,
  a na X11 w tym WSL brakowało `libxkbcommon-x11`.
- **macOS:** tylko `cargo check`, bez linkowania i uruchomienia.
- **UBSan:** po poprawkach nie zgłosił nic przy 520 tys. zdekodowanych losowych
  ramek. Program użyty do tego testu nie jest częścią repozytorium. Kompilator
  Zig w trybie debug sam włącza UBSan, który przerywa program błędem
  `Illegal instruction`. Nie wyłączaj go, tylko znajdź przyczynę.
- **Nie sprawdzono:** żadnego adaptera, pełnego obciążenia magistrali,
  godzinnego zapisu, przybliżania wykresów Ctrl + kółkiem ani dwukliku.

Do kompilacji na inne systemy dodano przez `rustup` targety
`x86_64-unknown-linux-gnu`, `aarch64-apple-darwin` i `x86_64-apple-darwin`.
Do zwykłego budowania nie są potrzebne. Skrypty użyte do tej kompilacji były
tymczasowe i nie ma ich w repozytorium.

## Następne kroki

1. Test SLCAN i candleLight z prawdziwym CANable, najpierw w trybie
   „Tylko nasłuch”.
2. Budowanie i uruchomienie na macOS i zwykłym Linuksie, najlepiej od razu w CI.
3. Wybór licencji przez właściciela.
4. Dalsze zmiany według [POMYSLY.md](POMYSLY.md).

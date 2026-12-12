# Handoff

Stan na 2026-12-01. Dokument dla osoby lub agenta, który przejmuje projekt.
Obsługa programu jest w [README.md](README.md), a propozycje zmian
w [POMYSLY.md](POMYSLY.md).

## Co to jest

VescCanStudio to program w Rust (egui) w stylu cangaroo. Odbiera i wysyła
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

- Program jest pisany od zera w Rust. Stara wersja w Pythonie nigdy nie była
  w commitach. 2026-12-01 na prośbę właściciela przeniesiono ją z katalogu
  nadrzędnego do Kosza systemu Windows.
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

- **To repo** leży bezpośrednio w katalogu `vesc-can-studio`. 2026-12-11
  przeniesiono je tam z podkatalogu `rust/`, a dawne repo katalogu
  nadrzędnego (jeden commit z `LICENSE`) trafiło do Kosza. Gałąź to `main`.
  Właściciel sam wypycha repo na GitHuba. Nie pushuj bez jego zgody.
- **Licencja:** MIT, plik `LICENSE`. README wymienia libVescCan i cangaroo,
  na którym wzorowano program (bez kopiowania kodu, cangaroo jest na GPL-2.0).
- **libVescCan** to submoduł `vendor/libVescCan` na commicie
  `ec357dfb1384e5d601933d2501da1bf4b164c802`, czyli ostatnim z
  [AlvaroBajceps/libVescCan#19](https://github.com/AlvaroBajceps/libVescCan/pull/19).
  W chwili zmiany (2026-12-11) PR nie był jeszcze scalony. Po scaleniu przesuń
  submoduł na commit z gałęzi `master`. Nie zmieniaj plików submodułu.
- Program nazywa się **VescCanStudio** (plik wykonywalny `VescCanStudio`,
  pakiet `vesc-can-studio`). Wcześniejsze nazwy to LibVescCan Studio
  i VESC CAN Studio.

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
| `src/can/replay.rs` | odtwarzanie nagrania jako „adapter” |
| `src/recording.rs` | nagrywanie ramek do pliku candump i odczyt takich plików |
| `src/i18n.rs` | tłumaczenia na angielski: tabela par i makro `t!` |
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

Bezpieczeństwo nadawania jest w wątku połączenia (`src/can/mod.rs`): rampa
(`Ramp`) liczy kolejne wartości przy każdym wysłaniu, a `StopAll` wysyła raz
zero (`vesc::zero_of`) do każdego ID, któremu zadawano duty, prąd, hamowanie
lub RPM. To samo dzieje się przy rozłączeniu i zamknięciu programu
(`Worker::close`). Ponowne łączenie jest w `App` (`Reconnect`): wątek po błędzie się
kończy, więc wszystkie cykle znikają same, a program co sekundę szuka tego
samego adaptera.

**Tłumaczenia.** Tekstem źródłowym jest polski. `tr("…")` zwraca tekst
angielski z tabeli w `src/i18n.rs`, gdy włączony jest angielski. Teksty
z parametrami pisze się `t!("polski {}", "English {}", x)`. Każdy nowy tekst
w interfejsie trzeba dopisać do tabeli. Test
`english_leaves_no_polish_on_the_screen` szuka polskich liter na ekranie, ale
polskich słów bez takich liter nie wykryje.

## Pułapki

- **Kolejność pól** w `src/vesc.rs` musi być taka sama jak w `native/bridge.c`.
- **Układ ramki zależy od komendy i VESC ID.** `vesc::message` najpierw szuka
  układu dla danego urządzenia, a potem ogólnego. ID urządzeń są w `src/vesc.rs`
  i `native/bridge.c` i muszą być takie same. Maski bitów pochodzą z nagłówków
  libVescCan. Nieznanym urządzeniom nie przypisuj znaczenia bajtów.
- **Opisy flag** są w `src/vesc.rs` obok nazw i pochodzą z README libVescCan.
  Nie zgaduj ich, bo użytkownik na ich podstawie ustawia urządzenia. Test
  wymaga opisu każdej flagi. W „Szczegółach” flagi są poza siatką, bo jej
  komórki nie zawijają tekstu i długi opis rozpychałby panel.
- **`SET_CONFIG` wymaga potwierdzenia**, bo same zera też są poleceniem i mogą
  odciąć zasilanie. Zmiana VESC ID usuwa potwierdzenie, a zmiana układu także
  wartości. Nie usuwaj tych zabezpieczeń.
- **Nieznana zapisana komenda** (np. 33) musi pozostać błędem. Wcześniej program
  zamieniał ją na SET_DUTY.
- **STATUS_9:** pierwsze cztery pola mają te same miejsca co w starym układzie,
  bo odwołują się do nich zapisane wybory wykresów.
- **Poprawka do libVescCan:** `build.rs` poprawia odczyt liczb bez znaku w kopii
  nagłówków. Gdy po aktualizacji makra odczytu będą inne, budowanie celowo się
  zatrzyma. Obejścia dla stałych MUX i napięcia STATUS_9 nie są już potrzebne.
- **Zakres i32** jest celowo trochę mniejszy od pełnego. libVescCan liczy na
  `f32`, więc tuż przy granicy wartość zmieniała znak.
- **Długość ramek:** status może być dłuższy, niż oczekuje libVescCan, ale
  polecenie oraz STATUS_9, STATUS_13 i HEARTBEAT_STATUS (`exact`) muszą mieć
  dokładną długość. Zwykły VESC używa komend 5 i 6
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
  W takich testach ustaw `with_step_dt`. Na obciążonym komputerze w zadanym
  czasie może zmieścić się tylko jedna klatka, dlatego `run` w testach dodaje
  na końcu jeszcze trzy.
- **Pauza:** `Store` jest kopiowany, a `History` nie, bo może mieć ok. 120 MB.
  Zapamiętuje tylko chwilę, na której ma się zatrzymać widok.
- **Duże wykresy:** z każdego odcinka zostają minimum i maksimum, żeby
  nie zniknęły krótkie skoki.
- **Ustawienia:** ich folder zależy od nazwy w `src/main.rs`. Przy pierwszym
  uruchomieniu program kopiuje `app.ron` z folderu „LibVescCan Studio”
  albo „VESC CAN Studio”, jeśli nie ma jeszcze nowych ustawień. Starych nie
  usuwa.
- **Czcionka** nie ma niektórych znaków, np. „●” i „→”. Takie znaki przerywają
  testy interfejsu, a w programie są widoczne jako prostokąty.

## Co sprawdzono

W skrócie:

- **Windows:** testy, clippy, budowanie release i uruchomienie.
- **Linux:** testy w WSL na wersjach debug i release, zbudowanych na Windowsie
  kompilatorem Zig. Plik release z `dist/` uruchamia się w WSLg także
  z domyślną grafiką (3 z 3 prób po 8 s). Poprzedni plik w 3 z 7 prób zamknął
  się wcześniej z kodem 0. Nie ustalono przyczyny (mogło to być ręczne
  zamknięcie okna) i później to się nie powtórzyło. Wersja debug wymagała `LIBGL_ALWAYS_SOFTWARE=1`,
  a przyczyny nie ustalono. Na X11 w tym WSL brakowało `libxkbcommon-x11`.
- **macOS:** plik uniwersalny zlinkowany na Windowsie, **nigdy nie uruchomiony**.
  Zamiast SDK Apple użyto własnych plików `.tbd` z nazwami bibliotek i opcji
  `-undefined dynamic_lookup`, więc brakujący symbol wyjdzie na jaw dopiero na
  Macu. Podpis ad hoc części dla Apple Silicon jest poprawny, a część dla
  Intela nie ma podpisu. Przed publikacją zbuduj program na prawdziwym Macu.
- **UBSan:** po poprawkach nie zgłosił nic przy 1,64 mln zdekodowanych losowych
  ramek. Program użyty do tego testu nie jest częścią repozytorium. Kompilator
  Zig w trybie debug sam włącza UBSan, który przerywa program błędem
  `Illegal instruction`. Nie wyłączaj go, tylko znajdź przyczynę.
- **Sprzęt:** właściciel sprawdził działanie z adapterami.
- **Nie sprawdzono:** pełnego obciążenia magistrali, godzinnego zapisu,
  przybliżania wykresów Ctrl + kółkiem ani dwukliku. Zera po Esc, rampa,
  ponowne łączenie i nagrywanie mają testy tylko na symulowanej magistrali.

Do kompilacji na inne systemy dodano przez `rustup` targety
`x86_64-unknown-linux-gnu`, `aarch64-apple-darwin` i `x86_64-apple-darwin`.
Do zwykłego budowania nie są potrzebne. Skrypty użyte do tej kompilacji były
tymczasowe i nie ma ich w repozytorium. Użyto Ziga 0.14.1
z PyPI (pakiet `ziglang`). Jest zainstalowany w katalogu tymczasowym, który
może zniknąć. W razie potrzeby zainstaluj tę samą wersję ponownie.

Gotowe pliki są lokalnie w `dist/`, którego też nie ma w repozytorium.
`.cargo/config.toml` wbudowuje runtime C w plik `.exe`. Plik dla Linuksa
zlinkowano Zigiem dla glibc 2.28. Przy kompilacji na inny system podawaj
`-fwrapv -fno-strict-aliasing` wprost: gdy wykrywanie kompilatora się nie uda,
`build.rs` może je pominąć.

## Następne kroki

1. Sprawdzenie na sprzęcie zer po Esc, rampy i ponownego łączenia po
   wyjęciu kabla, dla SLCAN i candleLight.
2. Budowanie i uruchomienie na macOS i zwykłym Linuksie, najlepiej od razu w CI.
3. Dalsze zmiany według [POMYSLY.md](POMYSLY.md).

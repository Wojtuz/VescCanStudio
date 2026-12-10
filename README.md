# VescCanStudio

VescCanStudio to program do podglądu i wysyłania ramek na magistrali CAN,
przygotowany dla urządzeń komunikujących się protokołem libVescCan (sterowniki
VESC, HotSwap, MUX i inne). Pokazuje ramki na żywo, zamienia je na nazwane
wartości, rysuje ich wykresy i pozwala zbudować ramkę z formularza, a potem
wysłać ją raz lub cyklicznie. Obsługuje też zwykłe, surowe ramki CAN.

Działa z adapterem CANable z firmware **SLCAN** albo **candleLight (gs_usb)**,
na Windows, Linux i macOS. Stan testów jest opisany [na końcu](#co-sprawdzono).

Pomysły na zmiany są w [POMYSLY.md](POMYSLY.md), a informacje dla osoby
przejmującej projekt w [HANDOFF.md](HANDOFF.md).

## Na czym bazuje

- **[libVescCan](https://github.com/AlvaroBajceps/libVescCan)** (licencja MIT).
  Kodowanie i dekodowanie ramek wykonuje ta biblioteka w C, wbudowana
  w program. Jest submodułem w `vendor/libVescCan`, w wersji z nowym HotSwapem
  (commit `9701bf5`). Pliki submodułu pozostają niezmienione. Podczas
  budowania `build.rs` poprawia odczyt liczb bez znaku w kopii nagłówków.
- **[cangaroo](https://github.com/normaldotcom/cangaroo)** (fork
  [HubertD/cangaroo](https://github.com/HubertD/cangaroo)) był inspiracją
  układu okna i sposobu pracy. VescCanStudio napisano od nowa w Rust i nie
  zawiera kodu cangaroo.

## Uruchamianie gotowych plików

Gotowe pliki są lokalnie w `dist/`, którego nie ma w repozytorium. Nie wymagają
instalacji. Sumy kontrolne są w `dist/SHA256SUMS.txt`.

- **Windows (x64):** uruchom `windows-x64/VescCanStudio.exe`. Plik nie jest
  podpisany, więc SmartScreen może pokazać ostrzeżenie. Nie wymaga Visual C++
  Redistributable.
- **Linux (x86_64, glibc 2.28 lub nowsza):** przenieś na Linuksa
  `VescCanStudio-linux-x64.tar.gz`, a potem w folderze z tym plikiem:

  ```sh
  tar xzf VescCanStudio-linux-x64.tar.gz
  ./VescCanStudio
  ```

- **macOS (11 lub nowszy, Apple Silicon i Intel):** **tego pliku nie
  uruchomiono jeszcze na żadnym Macu.** Przenieś na Maca
  `VescCanStudio-macos-universal.tar.gz`, a potem w folderze z tym plikiem:

  ```sh
  tar xzf VescCanStudio-macos-universal.tar.gz
  ./VescCanStudio
  ```

  Plik nie ma podpisu dewelopera Apple ani notaryzacji, więc macOS może go
  zablokować. Jeśli wiesz, skąd pochodzi plik, i mu ufasz, zezwól na
  uruchomienie w ustawieniach prywatności i bezpieczeństwa. Jeśli program się
  nie uruchomi, zbuduj go bezpośrednio na Macu.

Sterowniki i uprawnienia opisuje [sekcja o adapterach](#przygotowanie-adaptera).

## Budowanie

Potrzebne są aktualny [Rust](https://rustup.rs) (edycja 2024; sprawdzono z
wersją 1.100.1) i kompilator C:

| System | Kompilator C |
|---|---|
| Windows | Visual Studio Build Tools, składnik „Programowanie aplikacji klasycznych w C++” |
| Linux | `gcc`, np. `sudo apt install build-essential` |
| macOS | `xcode-select --install` |

W katalogu z plikiem `Cargo.toml`:

```sh
git submodule update --init
cargo run --release
```

Gotowy program to jeden plik: `target/release/VescCanStudio` (na
Windowsie z końcówką `.exe`). Każdą wersję najprościej zbudować na docelowym systemie.

## Przygotowanie adaptera

O tym, czy adapter działa jako SLCAN, czy candleLight, decyduje wgrany firmware.

### Windows

- **SLCAN:** adapter pojawia się jako port COM.
- **candleLight:** interfejs musi używać sterownika WinUSB. Jeśli połączenie się
  nie udaje, zamknij inne programy używające adaptera. Jeśli to nie pomoże,
  ustaw WinUSB w programie [Zadig](https://zadig.akeo.ie). Upewnij się, że
  wybrany jest interfejs candleLight, bo zmiana sterownika innego urządzenia
  może je unieruchomić.

### Linux

- **SLCAN:** port to zwykle `/dev/ttyACM0`. Dodaj się do grupy `dialout`
  (na Archu `uucp`), a potem wyloguj się i zaloguj ponownie:

  ```sh
  sudo usermod -aG dialout "$USER"
  ```

- **candleLight:** utwórz plik `/etc/udev/rules.d/70-candlelight.rules`:

  ```
  SUBSYSTEM=="usb", ATTR{idVendor}=="1d50", ATTR{idProduct}=="606f", TAG+="uaccess"
  SUBSYSTEM=="usb", ATTR{idVendor}=="1209", ATTR{idProduct}=="2323", TAG+="uaccess"
  ```

  Wczytaj reguły, a potem odłącz i podłącz adapter:

  ```sh
  sudo udevadm control --reload
  ```

  Dla innego obsługiwanego adaptera dopisz jego identyfikatory. Pełna lista jest
  w `KNOWN_IDS` w `src/can/gsusb.rs`.

  Program korzysta z adaptera bezpośrednio przez USB. Na czas połączenia odłącza
  sterownik `gs_usb`, więc interfejs `canX` **znika**. Przy rozłączeniu oddaje
  adapter sterownikowi. Interfejs `canX` trzeba potem ponownie skonfigurować
  i włączyć.

- **Okno:** na X11 potrzebna jest biblioteka `libxkbcommon-x11` (Debian/Ubuntu:
  `sudo apt install libxkbcommon-x11-0`). Jeśli program kończy się błędem
  grafiki lub połączenia z Waylandem (tak było w WSLg), włącz renderowanie
  programowe:

  ```sh
  LIBGL_ALWAYS_SOFTWARE=1 ./target/release/VescCanStudio
  ```

### macOS

- **SLCAN:** wybierz port `/dev/cu.*`. Porty `/dev/tty.*` są ukryte, bo ich
  otwarcie może czekać na sygnał z urządzenia.
- **candleLight:** program łączy się bezpośrednio przez USB. Nie przewiduję
  potrzeby instalowania sterownika, ale nie sprawdzono tego na Macu.

## Obsługa

1. Wybierz adapter i bitrate, a potem kliknij **Połącz**. Jeśli adaptera nie ma
   na liście, kliknij **Odśwież**. Do wypróbowania programu bez sprzętu służy
   tryb demo.
2. **Tylko nasłuch** oznacza, że adapter nie nadaje i nie potwierdza ramek (ACK).
   Jeśli na magistrali nie ma innego aktywnego węzła, nikt nie potwierdzi ramek.
3. Lewa sekcja pokazuje surowe ramki: **Header, Typ, DLC i Payload**. Prawa
   to drzewko ramek libVescCan na żywo: urządzenia według VESC ID, w każdym
   foldery **Command** i **Status**, a w nich ramki według numeru komendy.
   Ramki z komendą nieznaną libVescCan są w folderze **Nieznane**. Puste
   foldery są ukryte. Ramki TX są pod urządzeniem, do którego zostały wysłane.
   Kliknięcie wiersza urządzenia lub folderu zwija go albo rozwija.
   Zaznaczenie jest wspólne dla obu sekcji. Kliknięcie **VESC ID** (nagłówka
   kolumny lub samej liczby) tylko przełącza całą kolumnę między zapisem
   dziesiętnym a `0xXX`. Filtr VESC ID przyjmuje oba zapisy.
4. **Kolejno** i **Według ID** dotyczą tylko sekcji RAW: pierwsze pokazuje
   historię, drugie grupuje ramki. **Pauza** zatrzymuje cały widok, ale odbiór
   trwa dalej.
5. Na dole można złożyć ramkę libVescCan lub RAW i zobaczyć, co zostanie
   wysłane. **Wyślij raz** wysyła ją jednorazowo. Po **Dodaj do listy** można
   włączyć **Cyklicznie** (co najmniej 5 ms).
6. **STOP nadawania** lub **Esc** zatrzymuje wszystkie wysyłki cykliczne. Po
   uruchomieniu programu żadna nie włącza się sama.

> **STOP nie jest wyłącznikiem bezpieczeństwa.** Nie wysyła do silnika polecenia
> zatrzymania. W SLCAN nie usuwa też ramek, które adapter już przyjął, i mogą one
> jeszcze trafić na magistralę. Przy próbach z silnikiem miej osobny, sprzętowy
> sposób odcięcia zasilania.

Ustawienie CubeMars dla SET_POS dzieli wysyłaną wartość przez 100. Włączaj je
tylko dla sterowników, które tego wymagają.

### HotSwap, SET_CONFIG i ramki zależne od urządzenia

Znaczenie bajtów niektórych ramek zależy od VESC ID. Dla innych ID niż podane
program pokazuje surowe bajty i nie zgaduje ich znaczenia:

| Ramka | Rozpoznawane urządzenia |
|---|---|
| `SET_CONFIG` (103) | HotSwap (`0x92`), Analog MUX (`0xA0`) |
| `STATUS_13` (43) | HotSwap (`0x92`) |
| `HEARTBEAT_STATUS` (235) | pierwszy bajt jest wspólny dla wszystkich, drugi tylko dla HotSwap (`0x92`) |

- `STATUS_9` ma nowy układ i **nie jest zgodny ze starszym firmware**. Takie
  ramki mają ten sam numer i długość, więc program nie zawsze może je odróżnić
  i może pokazać błędne wartości.
- `MUX_CONFIG_1` (33) nie ma już w libVescCan. Analog MUX ustawia się przez
  `SET_CONFIG`. Zapisana wcześniej ramka 33 nie zostanie wysłana.
- Czasu do celu i numerów baterii nie ma na wykresach, bo niektóre ich wartości
  mają specjalne znaczenie, np. „brak danych”.
- Ramka o dobrej długości, której zawartość odrzuca libVescCan (np. naładowanie
  powyżej 100%), ma w drzewku dopisek „złe dane”.

> **`SET_CONFIG` ustawia cały stan urządzenia, a nie jedną opcję.** Stan zostaje
> aktywny bez limitu czasu, także po STOP i rozłączeniu. W HotSwapie z rezystorami
> wyłączenie AUTO i wszystkich HS może odciąć zasilanie. Dlatego przed wysłaniem
> z formularza libVescCan trzeba zaznaczyć potwierdzenie. Zmiana ramki lub
> VESC ID je usuwa, a ramka dodana do listy je zachowuje. **Ramki RAW nie
> wymagają potwierdzenia.**

Reset baterii działa tylko przy zmianie bitu z 0 na 1, więc wysyłanie cykliczne
tej samej wartości go nie powtarza. Przed kolejnym resetem trzeba wysłać 0 w tym
bicie, a pozostałe ustawienia zostawić bez zmian.

### Opisy flag

W formularzu każda flaga ma obok nazwy krótki opis. Można kliknąć także sam opis.
W **Szczegółach** opisy są przy aktywnych flagach, pod pozostałymi wartościami.
Opisy pochodzą z README libVescCan. Dla `STATUS_10` biblioteka podaje tylko
nazwy, więc opisy są ich tłumaczeniem.

### Wartości i wykresy

Kliknięcie ramki w dowolnej tabeli otwiera panel **Szczegóły**: rozbiór
nagłówka, payload, wszystkie wartości i wykresy zmiennych liczbowych.
**Zamknij** chowa panel.

- Po kliknięciu ramki w drzewku lub w widoku RAW **Według ID** wartości
  zmieniają się na bieżąco. W widoku RAW **Kolejno** panel pokazuje klikniętą
  ramkę, a bursztynowa linia zaznacza ją na jej wykresach. **Pokaż najnowszą**
  włącza wartości na bieżąco.
- **Wykres** wybiera dane do narysowania. Wybór dotyczy danego rodzaju ramki
  i jest wspólny dla wszystkich VESC ID. Każda zmienna ma osobny wykres,
  a wszystkie mają wspólną oś czasu, taką samą jak kolumna „Czas s”.
- **Przypnij** zostawia wykres widoczny po kliknięciu innej ramki. Można tak
  porównać np. prąd dwóch silników albo polecenie z odpowiedzią.
- **Czas zapisu** (od 10 s do 1 h, domyślnie 1 min) określa, ile danych
  zachować. Zapisywane są wszystkie poprawnie zdekodowane ramki libVescCan,
  także te, których nie kliknięto i które ukrywa filtr. Po wydłużeniu czasu
  wcześniej usunięte dane nie wracają, a skrócenie od razu usuwa starsze.
- Przeciąganie przesuwa wykresy, Ctrl + kółko je przybliża, a dwuklik lub
  **Cały zapis** wraca do widoku na bieżąco. **Pauza** zatrzymuje też wykresy.

Wybrane wykresy i czas zapisu są zapamiętywane, ale **same dane są tylko
w pamięci** i znikają po zamknięciu programu lub kliknięciu **Wyczyść**. Nie ma
zapisu do pliku. Limit to 2,5 mln ramek (ok. 120 MB na próbki); po jego
przekroczeniu najstarsze są usuwane wcześniej. Punkty na wykresie łączy
linia prosta, także wtedy, gdy przez jakiś czas nie było ramek.

Ustawienia z czasów, gdy program nazywał się LibVescCan Studio lub VESC CAN
Studio, są kopiowane przy pierwszym uruchomieniu. Stary folder zostaje na
miejscu.

## Ograniczenia

- Obsługiwany jest tylko klasyczny CAN (do 8 bajtów), bez CAN FD.
- Jednocześnie działa jedno połączenie. Program nie obsługuje SocketCAN.
- W candleLight wiersz TX pojawia się po potwierdzeniu ramki przez adapter.
  W SLCAN oznacza tylko, że ramkę **przekazano adapterowi**, a nie że trafiła
  na magistralę.
- Czas ramek mierzy komputer, nie adapter. Nie nadaje się do dokładnych
  pomiarów odstępów.
- Historia mieści 100 000 ramek. Gdy program nie nadąża z odbiorem, część ramek
  może zostać pominięta. Pominięte przez program są liczone.
- Nie ma nagrywania do pliku.

## Testy

```sh
cargo test
cargo clippy --all-targets
```

`cargo test screenshots -- --ignored` zapisuje obrazy interfejsu w
`target/screenshots/`.

## Co sprawdzono

**Żadnego adaptera nie sprawdzono na prawdziwym sprzęcie, na żadnym systemie.**
Obsługa SLCAN powstała na podstawie kodu firmware CANable. Testy używają
symulacji, a na Linuksie także pseudoterminala zamiast portu szeregowego.

| System | Wynik |
|---|---|
| Windows 11 | Testy i clippy przechodzą, wersja release się buduje, uruchamia i poprawnie zamyka. |
| Linux (Ubuntu 24.04 w WSL2) | Testy przechodzą w wersjach debug i release zbudowanych na Windowsie. Na Waylandzie z renderowaniem programowym wcześniejsza wersja programu działała przez całą 6-sekundową próbę. Z domyślnymi ustawieniami grafiki w WSLg wersja debug się nie uruchomiła i nie ustalono przyczyny, ale obecny gotowy plik release działał z nimi przez pełne 8 s w 3 z 3 prób, a z renderowaniem programowym w 2 z 2. Poprzedni plik (z 2026-12-01) w 3 z 7 prób z ustawieniami domyślnymi zamknął się wcześniej z kodem 0. Nie ustalono dlaczego i później to się nie powtórzyło. X11, natywnego Linuksa i budowania na Linuksie nie sprawdzono. |
| macOS (Apple Silicon i Intel) | Uniwersalny plik zlinkowano na Windowsie bez SDK Apple. Sprawdzono jego strukturę, a w części dla Apple Silicon także podpis. Programu nie uruchomiono i nie wykonano testów na Macu. |

Pierwsze próby na każdym systemie wykonaj przy odłączonym silniku. Zacznij od
trybu **Tylko nasłuch**, a potem sprawdź wysyłanie.

## Licencja

VescCanStudio jest udostępniany na licencji MIT, patrz [LICENSE](LICENSE).
Biblioteka libVescCan ma własną licencję MIT
([vendor/libVescCan/LICENSE](vendor/libVescCan/LICENSE)). Pozostałe biblioteki
wbudowane w program mają własne licencje. Ich listę zawiera `Cargo.lock`.

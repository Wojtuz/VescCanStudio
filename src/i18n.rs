//! Polish (the original) or English texts.
//!
//! Every text is written in Polish in the code. `tr` looks up its English
//! version when English is on; a text missing from the table stays Polish, and
//! a test checks that the windows have none left.

use std::collections::HashMap;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicBool, Ordering};

#[cfg(not(test))]
static ENGLISH: AtomicBool = AtomicBool::new(false);

// Tests run in parallel, so each one has its own language.
#[cfg(test)]
thread_local! {
    static ENGLISH: AtomicBool = const { AtomicBool::new(false) };
}

pub fn set_english(on: bool) {
    #[cfg(not(test))]
    ENGLISH.store(on, Ordering::Relaxed);
    #[cfg(test)]
    ENGLISH.with(|e| e.store(on, Ordering::Relaxed));
}

pub fn english() -> bool {
    #[cfg(not(test))]
    return ENGLISH.load(Ordering::Relaxed);
    #[cfg(test)]
    ENGLISH.with(|e| e.load(Ordering::Relaxed))
}

/// The text in the current language.
pub fn tr(polish: &'static str) -> &'static str {
    if !english() {
        return polish;
    }
    TABLE.get(polish).copied().unwrap_or(polish)
}

/// `format!` with a Polish and an English template. Arguments must be
/// explicit, because a template from a macro cannot capture variables.
#[macro_export]
macro_rules! t {
    ($pl:literal, $en:literal $(, $arg:expr)* $(,)?) => {
        if $crate::i18n::english() { format!($en $(, $arg)*) } else { format!($pl $(, $arg)*) }
    };
}

static TABLE: LazyLock<HashMap<&'static str, &'static str>> =
    LazyLock::new(|| PAIRS.iter().copied().collect());

const PAIRS: &[(&str, &str)] = &[
    // Connection bar and status bar.
    ("Wybierz adapter z listy", "Choose an adapter from the list"),
    ("Wybierz adapter", "Choose an adapter"),
    ("Odśwież", "Refresh"),
    ("Tylko nasłuch", "Listen only"),
    (
        "Adapter nie nadaje i nie potwierdza ramek (ACK)",
        "The adapter neither transmits nor acknowledges frames (ACK)",
    ),
    ("Przerwij ponowne łączenie", "Stop reconnecting"),
    ("Połącz", "Connect"),
    ("Rozłącz", "Disconnect"),
    ("STOP nadawania [Esc]", "STOP transmitting [Esc]"),
    (
        "Zatrzymuje całe wysyłanie cykliczne. Potem raz wysyła zero (np. SET_CURRENT 0) do każdego silnika, któremu wysłano DUTY, CURRENT, BRAKE, RPM lub HANDBRAKE.",
        "Stops all periodic sending. Then sends zero once (e.g. SET_CURRENT 0) to every motor that was sent DUTY, CURRENT, BRAKE, RPM or HANDBRAKE.",
    ),
    ("ponowne łączenie…", "reconnecting…"),
    ("rozłączono", "disconnected"),
    ("rozłączanie…", "disconnecting…"),
    ("łączenie…", "connecting…"),
    ("nasłuch", "listening"),
    ("połączono", "connected"),
    ("połączono, błędy na magistrali", "connected, bus errors"),
    ("połączono, error passive", "connected, error passive"),
    ("Szacunek bez bitów wypełniających (bit stuffing)", "Estimate without stuff bits"),
    ("Ukryj komunikat", "Hide the message"),
    ("Język programu", "Program language"),
    // View bar and tables.
    ("Kolejno", "In order"),
    ("Według ID", "By ID"),
    ("Filtr", "Filter"),
    ("ID hex lub nazwa ramki", "hex ID or frame name"),
    ("Pauza", "Pause"),
    ("Zatrzymuje widok. Ramki są dalej odbierane.", "Freezes the view. Frames are still received."),
    ("Wyczyść", "Clear"),
    ("Liczba", "Count"),
    ("Okres ms", "Period ms"),
    ("Czas s", "Time s"),
    ("Typ", "Type"),
    ("· kliknij ramkę, aby zobaczyć wartości", "· click a frame to see its values"),
    ("Ramka", "Frame"),
    ("Kliknij, aby przełączyć dec / hex", "Click to switch dec / hex"),
    ("Nieznane", "Unknown"),
    // Transmit form and list.
    ("Wyśle:", "Sends:"),
    ("Wyślij raz", "Send once"),
    ("Okres", "Period"),
    ("Dodaj do listy", "Add to list"),
    ("Zapisz zmiany", "Save changes"),
    ("Lista nadawania", "Transmit list"),
    ("Zadane wartości", "Set values"),
    ("Pokaż zadane wartości, np. prąd w A", "Show the set values, e.g. current in A"),
    ("Pokaż ID i bajty ramki", "Show the frame ID and bytes"),
    ("Dodaj ramkę, aby wysyłać ją cyklicznie.", "Add a frame to send it periodically."),
    (
        "Nadawanie wymaga połączenia bez trybu „Tylko nasłuch”.",
        "Transmitting needs a connection without \"Listen only\".",
    ),
    ("Cyklicznie", "Periodic"),
    ("Rampa", "Ramp"),
    (
        "Przy wysyłaniu cyklicznym wartości liczbowe zmieniają się stopniowo, od ostatnio wysłanej (lub od zera) do zadanej",
        "When sending periodically, numeric values change gradually from the last one sent (or from zero) to the set one",
    ),
    ("Czas narastania", "Ramp time"),
    ("Raz", "Once"),
    ("Edytuj", "Edit"),
    ("Usuń", "Remove"),
    (
        "Przed wysłaniem SET_CONFIG zaznacz potwierdzenie.",
        "Tick the confirmation before sending SET_CONFIG.",
    ),
    ("Ramka libVescCan", "libVescCan frame"),
    ("Ramka RAW", "RAW frame"),
    (
        "AUTO i wszystkie HS są wyłączone. Z rezystorami może to odciąć zasilanie.",
        "AUTO and all HS are off. With resistors this can cut the power.",
    ),
    (
        "Ta ramka ustawia cały stan urządzenia. Zostaje on aktywny bez limitu czasu, także po STOP i rozłączeniu.",
        "This frame sets the whole device state. It stays active with no time limit, also after STOP and disconnecting.",
    ),
    ("Rozumiem, pozwól wysłać", "I understand, allow sending"),
    ("Komendy", "Commands"),
    ("Statusy (symulacja)", "Statuses (simulation)"),
    ("Silnik CubeMars (wyślij pozycję ÷ 100)", "CubeMars motor (send position ÷ 100)"),
    // Details and charts.
    ("Szczegóły", "Details"),
    ("Zamknij", "Close"),
    ("Kliknij ramkę, aby zobaczyć jej wartości.", "Click a frame to see its values."),
    (
        "Brak wykresów. Wybierz dane w kolumnie „Wykres”.",
        "No charts. Choose data in the \"Chart\" column.",
    ),
    ("Brak zapisanych danych.", "No recorded data."),
    ("najnowsza ramka", "latest frame"),
    ("Pokaż najnowszą", "Show latest"),
    (
        "Wartości będą się zmieniać z każdą nową ramką",
        "The values will change with every new frame",
    ),
    ("Kopiuj", "Copy"),
    ("Wykres", "Chart"),
    ("Przypnij", "Pin"),
    ("Odepnij", "Unpin"),
    (
        "Wykres zostanie widoczny po kliknięciu innej ramki",
        "The chart stays visible after clicking another frame",
    ),
    ("Czas zapisu", "Recording time"),
    (
        "Dotyczy wszystkich ramek libVescCan. Skrócenie usuwa starsze dane. Zapis jest tylko w pamięci.",
        "Applies to all libVescCan frames. Shortening it removes older data. The recording is only in memory.",
    ),
    ("Cały zapis", "Whole recording"),
    (
        "Przeciąganie: przesuwanie, Ctrl + kółko: przybliżanie, dwuklik: cały zapis.",
        "Drag: pan, Ctrl + wheel: zoom, double click: whole recording.",
    ),
    ("brak danych w tym zakresie", "no data in this range"),
    // Recording.
    ("Nagrywaj", "Record"),
    ("Folder nagrań", "Recordings folder"),
    (
        "Zapisuje wszystkie ramki RX i TX do pliku w formacie candump. Nagranie można odtworzyć, wybierając je z listy adapterów.",
        "Writes all RX and TX frames to a file in the candump format. To play a recording back, choose it in the adapter list.",
    ),
    ("Nagranie nie zawiera ramek", "The recording contains no frames"),
    ("Koniec nagrania", "End of the recording"),
    // Connection errors.
    ("Demo (bez sprzętu)", "Demo (no hardware)"),
    ("Wątek CAN zakończył się niespodziewanie", "The CAN thread ended unexpectedly"),
    ("Tryb nasłuchu: ramka nie została wysłana", "Listen-only mode: the frame was not sent"),
    (
        "Nie wysłano ramki: kolejka adaptera jest pełna. Brak ACK? Sprawdź bitrate, okablowanie, terminację i czy na magistrali jest drugi węzeł",
        "Frame not sent: the adapter queue is full. No ACK? Check the bitrate, wiring, termination and whether there is a second node on the bus",
    ),
    ("To urządzenie nie ma interfejsu gs_usb", "This device has no gs_usb interface"),
    ("Ten adapter nie obsługuje trybu nasłuchu", "This adapter does not support listen-only mode"),
    ("Adapter zwrócił niepełne parametry", "The adapter returned incomplete parameters"),
    ("Adapter zgubił ramki (przepełnienie)", "The adapter lost frames (overflow)"),
    ("Pominięto ramkę CAN FD", "Skipped a CAN FD frame"),
    (
        "Adapter odrzucił tryb nasłuchu (M1), kanał nie został otwarty",
        "The adapter rejected listen-only mode (M1); the channel was not opened",
    ),
    (
        "Adapter nie odbiera danych (przekroczony czas zapisu)",
        "The adapter does not accept data (write timeout)",
    ),
    ("Adapter został odłączony", "The adapter was disconnected"),
    ("Adapter odrzucił polecenie (BELL)", "The adapter rejected a command (BELL)"),
    ("Uszkodzona linia SLCAN", "Corrupt SLCAN line"),
    ("Podaj ID szesnastkowo, np. 00000117", "Enter the ID in hex, e.g. 00000117"),
    (
        ". Dodaj użytkownika do grupy dialout (Arch: uucp) i zaloguj się ponownie",
        ". Add the user to the dialout group (Arch: uucp) and log in again",
    ),
    (". Port może być używany przez inny program", ". The port may be in use by another program"),
    (
        "Zamknij inne programy używające adaptera. Jeśli to nie pomoże, w Zadig ustaw sterownik WinUSB dla interfejsu candleLight.",
        "Close other programs that use the adapter. If that does not help, set the WinUSB driver for the candleLight interface in Zadig.",
    ),
    (
        "Zamknij inne programy używające adaptera i sprawdź regułę udev (opis w README).",
        "Close other programs that use the adapter and check the udev rule (see the README).",
    ),
    (
        "Zamknij inne programy używające adaptera i podłącz go ponownie.",
        "Close other programs that use the adapter and plug it in again.",
    ),
    ("ID jest za długie", "The ID is too long"),
    ("DLC ramki RTR może wynosić 0–8", "The DLC of an RTR frame can be 0–8"),
    // Frame catalogue.
    (
        "Znaczenie bajtów zależy od urządzenia. Dla tego VESC ID nie jest znane, więc są surowe.",
        "The meaning of the bytes depends on the device. It is not known for this VESC ID, so they are raw.",
    ),
    ("Duty (−1…1)", "Duty (−1…1)"),
    ("Prąd", "Current"),
    ("Prąd hamowania", "Brake current"),
    ("Prędkość", "Speed"),
    ("Pozycja", "Position"),
    ("Punkt zero", "Zero point"),
    ("tymczasowy", "temporary"),
    ("trwały", "permanent"),
    ("Przyspieszenie", "Acceleration"),
    ("Prąd wzgl. (−1…1)", "Relative current (−1…1)"),
    ("Hamowanie wzgl. (−1…1)", "Relative braking (−1…1)"),
    ("Hamulec ręczny", "Handbrake"),
    ("Hamulec ręczny wzgl. (−1…1)", "Relative handbrake (−1…1)"),
    ("Kamera", "Camera"),
    ("Bajt 0", "Byte 0"),
    ("Bajt 1", "Byte 1"),
    ("Bajt 2", "Byte 2"),
    ("Bajt 3", "Byte 3"),
    ("Bajt 4", "Byte 4"),
    ("Bajt 5", "Byte 5"),
    ("Bajt 6", "Byte 6"),
    ("Bajt 7", "Byte 7"),
    ("Sterowanie", "Control"),
    ("włącz lewe HS (bez AUTO)", "turn on the left HS (without AUTO)"),
    ("włącz środkowe HS (bez AUTO)", "turn on the center HS (without AUTO)"),
    ("włącz prawe HS (bez AUTO)", "turn on the right HS (without AUTO)"),
    ("tryb automatyczny, pomija ręczne HS", "automatic mode, ignores the manual HS"),
    ("stan wysoki, jeśli to wyjście", "high, if it is an output"),
    ("Reset baterii", "Battery reset"),
    ("lewa", "left"),
    ("jedna próba resetu lewej baterii", "one attempt to reset the left battery"),
    ("środkowa", "center"),
    ("jedna próba resetu środkowej baterii", "one attempt to reset the center battery"),
    ("prawa", "right"),
    ("jedna próba resetu prawej baterii", "one attempt to reset the right battery"),
    ("eFuse (przyszłe)", "eFuse (future)"),
    ("wył.", "off"),
    ("wł.", "on"),
    (
        "Układ dla HotSwap. Z rezystorami AUTO pomija ręczne ustawienia HS, a bez AUTO nie ma automatycznej kontroli baterii. Bez rezystorów wszystkie HS pozostają włączone. Reset działa raz, przy zmianie bitu z 0 na 1, i nie gwarantuje usunięcia błędu. Żeby go powtórzyć, najpierw wyślij 0.",
        "HotSwap layout. With resistors, AUTO ignores the manual HS settings, and without AUTO there is no automatic battery control. Without resistors all HS stay on. A reset works once, when the bit changes from 0 to 1, and does not guarantee that the fault is cleared. To repeat it, send 0 first.",
    ),
    ("Kanał", "Channel"),
    ("Układ dla Analog MUX.", "Analog MUX layout."),
    ("Zużyte", "Used"),
    ("Odzyskane", "Regenerated"),
    ("Temp. FET", "FET temp."),
    ("Temp. silnika", "Motor temp."),
    ("Prąd wej.", "Input current"),
    ("Pozycja PID", "PID position"),
    ("Tachometr", "Tachometer"),
    ("Napięcie", "Voltage"),
    ("Pozycja dokładna", "Precise position"),
    ("Waga A", "Weight A"),
    ("Waga B", "Weight B"),
    ("Waga C", "Weight C"),
    ("Odległość", "Distance"),
    ("Temp.", "Temp."),
    ("Naładowanie", "Charge"),
    ("Czas do celu", "Time to target"),
    ("co najmniej 254 min", "at least 254 min"),
    ("brak danych", "no data"),
    ("Stan baterii", "Battery status"),
    ("całkowicie rozładowana", "fully discharged"),
    ("całkowicie naładowana", "fully charged"),
    ("rozładowywanie lub spoczynek", "discharging or resting"),
    ("mało energii lub czasu (RCA lub RTA)", "little energy or time left (RCA or RTA)"),
    ("alarm: zakończ ładowanie", "alarm: terminate charge"),
    ("alarm: zakończ rozładowywanie", "alarm: terminate discharge"),
    ("alarm: za wysoka temperatura", "alarm: over-temperature"),
    ("alarm: przeładowanie", "alarm: overcharge"),
    ("Zabezpieczenia", "Safety"),
    ("za niskie napięcie", "undervoltage"),
    ("za wysokie napięcie", "overvoltage"),
    ("za duży prąd rozładowania", "discharge overcurrent"),
    ("za duży prąd ładowania", "charge overcurrent"),
    ("zwarcie", "short circuit"),
    ("temperatura", "temperature"),
    ("proces ładowania", "charging process"),
    ("trwała awaria", "permanent failure"),
    (
        "Prąd dodatni oznacza ładowanie. Czas do celu to czas do rozładowania, gdy jest flaga DSG (także w spoczynku), a bez niej czas do naładowania.",
        "Positive current means charging. The time to target is the time to empty when DSG is set (also at rest), and otherwise the time to full.",
    ),
    ("Komunikacja", "Communication"),
    ("Tryb", "Mode"),
    ("zatrzymanie awaryjne", "emergency stop"),
    ("zatrzymanie", "stop"),
    ("konfiguracja", "configuration"),
    ("jazda", "driving"),
    ("ramię robota", "robot arm"),
    ("próbnik głębinowy", "deep sampler"),
    ("próbnik powierzchniowy", "surface sampler"),
    ("jazda, autonomia", "driving, autonomous"),
    ("ramię, autonomia", "arm, autonomous"),
    ("próbnik głębinowy, autonomia", "deep sampler, autonomous"),
    ("próbnik pow., autonomia", "surface sampler, autonomous"),
    ("Temp. VTX", "VTX temp."),
    ("Temp. płytki", "Board temp."),
    ("Błąd", "Error"),
    ("przegrzanie", "overheating"),
    ("za duży prąd", "overcurrent"),
    ("enkoder", "encoder"),
    ("przegrzanie MOSFET", "MOSFET overheating"),
    ("utyk", "stall"),
    ("Stan HotSwap", "HotSwap status"),
    ("Status eFuse", "eFuse status"),
    ("Temp. rezystorów", "Resistor temp."),
    ("Nr lewej baterii", "Left battery no."),
    ("Nr środkowej baterii", "Center battery no."),
    ("Nr prawej baterii", "Right battery no."),
    ("Sterownik", "Controller"),
    ("Lewa bateria", "Left battery"),
    ("Środkowa bateria", "Center battery"),
    ("Prawa bateria", "Right battery"),
    (
        "Układ dla HotSwap. libVescCan nie określa jeszcze kodowania statusu eFuse, więc ten bajt jest surowy.",
        "HotSwap layout. libVescCan does not define the eFuse status encoding yet, so this byte is raw.",
    ),
    ("Bajt urządzenia", "Device byte"),
    (
        "Znaczenie ostatniego bajtu zależy od urządzenia, więc jest surowy.",
        "The meaning of the last byte depends on the device, so it is raw.",
    ),
    ("Układ dla HotSwap.", "HotSwap layout."),
    ("Stan", "Status"),
    ("działa poprawnie", "working correctly"),
    ("ostrzeżenie", "warning"),
    ("błąd", "error"),
    ("błąd SPI", "SPI error"),
    ("błąd I2C", "I2C error"),
    ("Ostatni reset", "Last reset"),
    ("lewe HS włączone", "left HS on"),
    ("środkowe HS włączone", "center HS on"),
    ("prawe HS włączone", "right HS on"),
    ("tryb automatyczny aktywny", "automatic mode active"),
    ("stan wysoki na S1", "S1 high"),
    ("stan wysoki na GPIO1/S2", "GPIO1/S2 high"),
    ("rezystory wykryte przy starcie", "resistors detected at startup"),
    ("eFuse wykryty przy starcie", "eFuse detected at startup"),
    ("zarezerwowane (0)", "reserved (0)"),
    ("Zasilanie", "Power"),
    ("wszystkie wył.", "all off"),
    ("wybrana", "selected"),
    ("sąsiednie", "adjacent"),
    ("wszystkie wł.", "all on"),
    ("Moc", "Power"),
    ("Pasmo", "Band"),
    ("nieznana flaga", "unknown flag"),
    ("brak", "none"),
    ("Ten układ ramki nie pasuje do VESC ID", "This frame layout does not match the VESC ID"),
    ("Nieprawidłowa liczba pól", "Wrong number of fields"),
    ("libVescCan nie zakodowało tej ramki", "libVescCan did not encode this frame"),
    ("ramka spoza libVescCan", "not a libVescCan frame"),
    ("brak definicji w libVescCan", "not defined in libVescCan"),
    ("libVescCan odrzuca zawartość tej ramki", "libVescCan rejects the contents of this frame"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_text_has_one_translation() {
        assert_eq!(TABLE.len(), PAIRS.len(), "a Polish text is listed twice");
    }
}

# Pomysły na ulepszenia

To propozycje, a nie ustalony plan. W każdej grupie najważniejsze są na górze.
Nakład: **S** to mała zmiana, **M** średnia, **L** duża.

## Budowanie
1. **Okno w WSLg (M).** Z domyślną grafiką program kończy się zerwaniem
   połączenia z Waylandem. Trzeba sprawdzić, czy dzieje się tak też na
   zwykłym Linuksie.

## Bezpieczeństwo wysyłania

1. **Limity wartości (S).** Własny maksymalny prąd, duty i ERPM dla każdego
   urządzenia, sprawdzane przed wysłaniem. Teraz ogranicza je tylko zakres
   kodowania libVescCan, np. ±2000 A.
2. **Rampa jako szybkość (S).** Teraz ustawia się czas narastania, więc mała
   zmiana trwa tyle samo co duża. Opcja „A/s” lub „ERPM/s” byłaby bardziej
   przewidywalna. Przydałaby się też rampa przy zatrzymaniu, jako osobna,
   wyraźnie włączana opcja.

## Zapis i analiza danych

1. **Sterowanie odtwarzaniem (M).** Nagranie odtwarza się teraz od początku
   do końca w oryginalnym tempie. Przydałyby się pauza, przewijanie,
   szybsze tempo i odtwarzanie w pętli.
2. **Więcej formatów nagrań (S).** Teraz tylko candump (`.log`). ASC i TRC
   otwierają programy Vector i PEAK. Wysyłanie nagrania na magistralę tylko
   jako osobna, wyraźnie włączana opcja.
3. **Eksport wykresów do CSV (S).** Widoczny zakres lub cały zapis.
4. **Przerwy na wykresach (S).** Teraz przerwę w danych łączy prosta linia,
   która może wyglądać jak prawdziwe pomiary.
5. **Kilka zmiennych na jednym wykresie (M).** Tylko w tej samej jednostce,
   np. prądy dwóch silników, z legendą i stałym kolorem każdej zmiennej.
6. **Pomiar między dwoma punktami (M).** Dwa kursory pokazujące różnicę czasu
   i wartości oraz średnią.
7. **Schodkowe wykresy poleceń (S).** Polecenie obowiązuje do następnego, więc
   ukośna linia między dwoma poleceniami wprowadza w błąd.

## Drzewko i urządzenia

1. **Własne nazwy urządzeń (S).** Np. „23 – lewy przód”, zapisywane
   w ustawieniach.
2. **Ostrzeżenie o braku danych (S).** Wyszarzenie urządzenia lub ramki, gdy
   nie przychodzi znacznie dłużej niż zwykle.
3. **Widoczne błędy (M).** Oznaczenie błędu ze STATUS_11 i nietypowych stanów
   przy urządzeniu, także gdy jest zwinięte.
4. **„Zwiń wszystko” i „Rozwiń wszystko” (S).** Przydatne przy wielu
   urządzeniach. Można też zapamiętywać zwinięte foldery.
5. **Wysyłanie z drzewka (S).** Kliknięcie urządzenia ustawia jego VESC ID
   w formularzu, ale niczego nie wysyła.
6. **Wykresy z folderu Data (S).** Kliknięcie wartości w Data mogłoby od razu
   włączać jej wykres, bez otwierania ramki.

## Połączenie

1. **SocketCAN na Linuksie (M).** Pozwala używać innych adapterów i dzielić
   interfejs `canX` z innymi programami.
2. **Czas z adaptera (M).** Dokładniejszy niż czas z komputera. Wymaga
   firmware, który go wysyła.
3. **Kilka adapterów naraz (L).** Wymaga oznaczenia magistrali przy każdej
   ramce, w całym programie.
4. **CAN FD (L).** libVescCan używa tylko klasycznego CAN, więc przydałoby się
   to wyłącznie w sekcji RAW.

## libVescCan i kod

1. **Zgłoszenie poprawki autorom libVescCan (S).** Chodzi o odczyt liczb bez
   znaku. Po jej przyjęciu można usunąć obejście z `build.rs`. Wymaga zgody
   właściciela projektu na publikację zgłoszenia.
2. **Sprawdzanie katalogu ramek (M).** Nazwy, jednostki i zakresy
   w `src/vesc.rs` są wpisane ręcznie. Test porównujący je z libVescCan
   wykryłby różnice po aktualizacji biblioteki.
3. **Test UBSan w CI (S).** Na Linuksie wykrył dwa błędy, które na Windowsie
   nie dawały objawów. Wystarczy dołączyć do repo krótki program, który
   dekoduje losowe ramki.
4. **Podział `src/app.rs` (S).** Wydzielenie drzewka i tabeli RAW. To
   największy plik w projekcie.
5. **Lista bibliotek (S).** Repo ma licencję MIT. Przed udostępnieniem
   gotowych plików trzeba dołączyć informacje o licencjach bibliotek, w tym libVescCan (MIT).
6. **Tłumaczenia w osobnym pliku (S).** Teksty angielskie są w tabeli
   w `src/i18n.rs`. Plik z tłumaczeniami ułatwiłby dodanie kolejnego języka.

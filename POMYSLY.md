# Pomysły na ulepszenia

To propozycje, a nie ustalony plan. W każdej grupie najważniejsze są na górze.
Nakład: **S** to mała zmiana, **M** średnia, **L** duża.

## Najpierw: sprawdzenie na sprzęcie

1. **Test z prawdziwym CANable (M).** SLCAN i candleLight na każdym systemie:
   połączenie, odbiór, wysyłanie, tylko nasłuch, odłączenie kabla w trakcie
   pracy i BUS OFF. Do tej pory działanie sprawdzały tylko symulacje, więc
   od tego zależy sens pozostałych punktów.
2. **Budowanie i testy na trzech systemach w CI (M).** Programu nigdy nie
   zlinkowano na macOS ani nie zbudowano na Linuksie. CI wykryje to przy każdej
   zmianie i może od razu tworzyć gotowe pliki do pobrania.
3. **Test obciążenia (M).** Magistrala 1 Mbit/s obciążona w pełni i godzinny
   zapis: zużycie pamięci, płynność okna i liczba utraconych ramek.
4. **Okno w WSLg (M).** Z domyślną grafiką program kończy się zerwaniem
   połączenia z Waylandem. Trzeba sprawdzić, czy dzieje się tak też na
   zwykłym Linuksie.

## Bezpieczeństwo wysyłania

1. **Zatrzymanie silników (M).** Osobny przycisk, który wysyła do wybranych
   urządzeń np. `SET_CURRENT 0`. Obecny STOP tylko przestaje nadawać. Trzeba
   ustalić, które polecenie jest bezpieczne dla każdego sterownika: prąd równy
   zero pozwala silnikowi obracać się z rozpędu.
2. **Limity wartości (S).** Własny maksymalny prąd, duty i ERPM dla każdego
   urządzenia, sprawdzane przed wysłaniem. Teraz ogranicza je tylko zakres
   kodowania libVescCan, np. ±2000 A.
3. **Płynna zmiana wartości (M).** Ograniczenie szybkości narastania zamiast
   skoku do zadanej wartości.

## Zapis i analiza danych

1. **Nagrywanie surowych ramek do pliku (M).** Formaty candump i ASC otwierają
   też inne programy. Nagranie powinno trafiać na dysk na bieżąco, żeby
   awaria programu nie kasowała danych.
2. **Odtwarzanie nagrań (M).** Z pliku do tabel i wykresów, bez sprzętu.
   Wysyłanie nagrania na magistralę tylko jako osobna, wyraźnie włączana opcja.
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

## Połączenie

1. **Ponowne łączenie (M).** Po odłączeniu i podłączeniu adaptera. Wysyłanie
   cykliczne musi pozostać wyłączone.
2. **SocketCAN na Linuksie (M).** Pozwala używać innych adapterów i dzielić
   interfejs `canX` z innymi programami.
3. **Czas z adaptera (M).** Dokładniejszy niż czas z komputera. Wymaga
   firmware, który go wysyła.
4. **Kilka adapterów naraz (L).** Wymaga oznaczenia magistrali przy każdej
   ramce, w całym programie.
5. **CAN FD (L).** libVescCan używa tylko klasycznego CAN, więc przydałoby się
   to wyłącznie w sekcji RAW.

## libVescCan i kod

1. **Zgłoszenie poprawek autorom libVescCan (S).** Odczyt liczb bez znaku,
   stałe nieakceptowane przez MSVC i zakres napięcia STATUS_9. Po ich
   przyjęciu można usunąć obejścia z `build.rs` i `bridge.c`. Wymaga zgody
   właściciela projektu na publikację zgłoszenia.
2. **Sprawdzanie katalogu ramek (M).** Nazwy, jednostki i zakresy
   w `src/vesc.rs` są wpisane ręcznie. Test porównujący je z libVescCan
   wykryłby różnice po aktualizacji biblioteki.
3. **Test UBSan w CI (S).** Na Linuksie wykrył dwa błędy, które na Windowsie
   nie dawały objawów. Wystarczy dołączyć do repo krótki program, który
   dekoduje losowe ramki.
4. **Podział `src/app.rs` (S).** Wydzielenie drzewka i tabeli RAW. To
   największy plik w projekcie.
5. **Licencja i lista bibliotek (S).** Nowe repo nie ma jeszcze pliku
   `LICENSE`. Wybór należy do właściciela. Przed udostępnieniem gotowych plików
   trzeba dołączyć informacje o licencjach bibliotek, w tym libVescCan (MIT).

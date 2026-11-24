# Shiftalarm

Een wekker voor ploegwerk, in Rust.

Een wekker heeft een naam, een kleur, een uur, een eerste dag en een aantal dagen na
elkaar. Met **Herhalen** begint die periode telkens opnieuw: elke 3 dagen, elke 2
weken, elke 5 weken, wat je wil. Voorbeeld: *Vroege, 04:45, 7 dagen, elke 3 weken*.

- **Kalender**: per maand, een jaar terug en een jaar vooruit. Elke dag toont een
  gekleurd balkje met de naam van de wekker die dan afgaat. Tik op een dag en zet
  daar een wekker uit (of weer aan) voor alleen die dag; die dag wordt doorstreept.
- **Wekkers**: de lijst, met een schakelaar per wekker. Tik op een wekker om hem aan
  te passen of te verwijderen.
- **Afgaan**: het scherm kleurt in de kleur van de wekker, met *Stop* en *Sluimer 5
  min*, ook boven het vergrendelscherm en met het scherm voluit. De bel begint zacht,
  zwelt aan, en stopt vanzelf na de belduur van die wekker (5 tot 60 seconden).
- **Geluid** (gsm): per wekker het wekkergeluid van de gsm of een eigen geluid (mp3,
  m4a, ogg, opus, wav, flac, amr, mid; geen nummers uit streamingapps). Een geluid dat
  je één keer oplaadt (*+ geluid toevoegen*) blijft in de lijst en is bij elke wekker
  met één tik te kiezen; bij het aantikken hoor je het 5 seconden. Is het bestand weg,
  dan klinkt het wekkergeluid van de gsm.

Bovenaan staat altijd wanneer de volgende wekker afgaat.

De wekkers staan in `%APPDATA%\shiftalarm\wekkers.json`.

## Code

| Bestand | Wat |
|---|---|
| `src/schedule.rs` | wanneer een wekker afgaat; datums in woorden |
| `src/store.rs` | bewaren en inladen |
| `src/ui.rs` | alle schermen; weet niets van vensters, de tests tikken erop |
| `src/lib.rs` | venster, klok en bel |
| `src/sound.rs` | het belgeluid (Windows) |
| `examples/schermen.rs` | tekent elk scherm naar een PNG in `schermen/` |

```
cargo test                          alle tests
cargo run                           de wekker
cargo run --example schermen        de schermen als PNG
```

## Android

De map `android/` is een gewoon Gradle-project (pakket `be.dhaeyer.shiftalarm`,
minSdk 26, targetSdk 36). Het scherm is het Rust-deel (`libshiftalarm.so`, een
`NativeActivity`); een klein Kotlin-deel doet wat alleen Android kan:

| Bestand | Wat |
|---|---|
| `MainActivity.kt` | randen van het scherm, terugknop, naam typen met het gsm-toetsenbord, geluid kiezen en voorbeluisteren |
| `Alarms.kt` | zet de eerstvolgende wekker bij Android (`setAlarmClock`); Rust rekent uit welke |
| `RingService.kt` | belt: gekozen geluid, trillen, melding over het vergrendelscherm |
| `RingActivity.kt` | het belscherm met Sluimer en Stop, scherm voluit |
| `Receivers.kt` | afgaan, en na een herstart of andere tijdzone de wekker opnieuw zetten |
| `src/android.rs` | de brug aan de Rust-kant |

Zo gaat de wekker ook af als de app dicht is of de gsm herstart.

### Twee versies uit dezelfde code

| | `eigen` | `playstore` |
|---|---|---|
| Taal | Nederlands | Engels |
| **Deel deze app** | ja: stuurt het geïnstalleerde installatiebestand door, zoals NetClean en Tolk | nee, en ook geen FileProvider |
| Gebouwd als | APK, voor op de eigen gsm | bundel (.aab) voor de Play Store |

Wat maar in één versie hoort, staat in `android/app/src/eigen` of
`android/app/src/playstore` (`Share.kt`, `strings.xml`, het manifest voor delen). Het
Rust-deel vraagt bij het starten aan `MainActivity` welke taal (`language()`) en of
delen kan (`canShare()`); de teksten zelf staan in `src/lang.rs`, `src/schedule.rs` en
`src/ui.rs` als `t("Nederlands", "English")`. Beide versies hebben hetzelfde pakket,
dus ze staan niet tegelijk op één toestel.

```
bash android/bouw.sh                      testversie (eigen, .debug), naast de echte app
bash android/bouw.sh release              eigen APK + Play Store-bundel, ondertekend
bash android/bouw.sh release installeer   en de eigen versie meteen op de gsm
```

De sleutel `android/shiftalarm-release.jks` staat niet in git; het wachtwoord is dat
van Proton Pass-item *Tolk release keystore*. Gaat de app via de Play Store, dan is
dit de *uploadsleutel*: Google ondertekent de app zelf.

## Bouwen

Op de pc blokkeert **Smart App Control** de Rust-compiler en elk zelfgebouwd
programma. Het Rust-deel wordt daarom op VM 110 gebouwd (`android/bouw.sh` doet dat
zelf); Gradle draait wel gewoon op de pc. Testen:

```
tar -cf - Cargo.toml Cargo.lock src examples | ssh -F ~/.ssh/codex-ssh.conf codex-vm110 "sudo -u david -H bash -lc 'rm -rf ~/build/shiftalarm && mkdir -p ~/build/shiftalarm && tar -C ~/build/shiftalarm -xf - && source ~/.cargo/env && cd ~/build/shiftalarm && CARGO_TARGET_DIR=~/.cache/shiftalarm-target cargo test'"
```

## Nog niet

- Op een computer gaat de wekker alleen af als het programma openstaat.
- Minuten gaan per 5.

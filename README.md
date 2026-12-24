# FanCtl

**Contrôle natif des ventilateurs de votre PC sous Windows** — interface Rust ultra-réactive (egui/eframe), pont C++ vers le matériel (Super I/O, MSR Intel, NVML).

[![Release](https://img.shields.io/github/v/release/nationalstaat/FanCtl?style=flat-square&color=7c8fe6)](https://github.com/nationalstaat/FanCtl/releases/latest)
[![Téléchargements](https://img.shields.io/github/downloads/nationalstaat/FanCtl/total?style=flat-square&color=7c8fe6)](https://github.com/nationalstaat/FanCtl/releases)
[![Licence](https://img.shields.io/github/license/nationalstaat/FanCtl?style=flat-square)](LICENSE)
[![Plateforme](https://img.shields.io/badge/Windows-10%20%2F%2011%20x64-0078D6?style=flat-square&logo=windows11&logoColor=white)](#compatibilité-matérielle)
[![Rust](https://img.shields.io/badge/Rust-2021-orange?style=flat-square&logo=rust&logoColor=white)](#compilation)

![Aperçu de FanCtl](docs/capture.png)

## Sommaire

- [Points forts](#points-forts)
- [Téléchargement et installation](#téléchargement-et-installation)
- [Compatibilité matérielle](#compatibilité-matérielle)
- [Utilisation](#utilisation)
- [Fonctionnement et précautions](#fonctionnement-et-précautions)
- [Compilation](#compilation)
- [Installateur Windows](#installateur-windows)
- [Architecture](#architecture)
- [Tests](#tests)
- [Limites connues](#limites-connues)
- [Licence et crédits](#licence-et-crédits)

## Points forts

- **Trois modes par ventilateur**
  - **Auto** : régulation matérielle d'origine (BIOS / contrôleur embarqué), aucune écriture.
  - **Manuel** : curseur 0–100 %, écriture PWM **immédiate** depuis le thread d'interface (aucune file d'attente).
  - **Courbe** : 5 points température → PWM déplaçables à la souris, évalués à chaque cycle de scrutation par le thread dédié.
- **Jauges vivantes** : anneau 270° sobre, icône de ventilateur 5 pales au centre qui tourne à la vitesse réelle du ventilateur (tr/min mesurés, sinon sortie PWM).
- **Capteurs en direct** : températures, vitesse (tr/min), PWM lu, historiques sparkline.
- **Intervalle de scrutation réglable** : 25 / 50 / 100 / 250 / 500 ms ; le cycle de lecture matériel est mesuré et affiché en microsecondes.
- **Sécurité au quotidien** : bouton « Tout en auto », restauration automatique du mode d'origine à la fermeture (`fb_shutdown` + `Engine::drop`).
- **Configuration persistante** : modes, consignes, courbes et intervalle enregistrés dans `%APPDATA%\FanCtl\config.json`.
- **Rapport d'identification matérielle** consultable depuis l'interface.
- **Interface en verre sombre** sur fond GIF pixel-art animé, embarqué dans l'exécutable et décodé en interne à sa cadence d'origine (140 ms/image). Aucun fichier externe requis.
- **Mode simulation intégré** : sans pilote d'accès matériel, l'application bascule sur 4 ventilateurs et 4 capteurs simulés (profil de charge dynamique) pour tester l'interface.

## Téléchargement et installation

### Installateur Windows (recommandé)

1. Téléchargez **`FanCtl-Setup-x.y.z.exe`** depuis la page [Releases](https://github.com/nationalstaat/FanCtl/releases/latest).
2. Lancez l'installateur : il installe FanCtl dans `C:\Program Files\FanCtl`, crée les raccourcis (menu Démarrer, bureau en option) et ajoute un désinstalleur dans « Applications ».
3. Au premier lancement, Windows demande l'élévation (UAC) : FanCtl en a besoin pour accéder aux ports E/S du Super I/O.

> L'installateur et l'application ne sont pas signés numériquement. SmartScreen peut afficher « Éditeur inconnu » : cliquez sur **Informations complémentaires → Exécuter quand même**, ou vérifiez l'empreinte SHA-256 du fichier avec `SHA256SUMS.txt` fourni dans la release.

### Version portable

Téléchargez `FanCtl-x.y.z-portable.zip`, extrayez-le où vous voulez et lancez `fanctl.exe` (gardez `fanbridge.dll` à côté).

### Pilote d'accès matériel (PawnIO)

- Si PawnIO n'est pas installé, un bandeau ambre dans le panneau latéral propose **« Installer PawnIO »** : l'installeur officiel 2.2.0 embarqué dans `fanctl.exe` est extrait dans `%TEMP%`, lancé en `-install -silent`, puis supprimé.
- Installation manuelle possible : `drivers\PawnIO_setup.exe -install -silent`.
- Vérification : `sc.exe query PawnIO` doit renvoyer `RUNNING`.
- Alternative : déposer `WinRing0x64.dll` + `WinRing0x64.sys` ou `inpoutx64.dll` + `inpoutx64.sys` à côté de `fanctl.exe`.

## Compatibilité matérielle

| Composant | Prise en charge | Détails |
| --- | --- | --- |
| **Super I/O** (ventilateurs carte mère) | Écriture + lecture | ITE IT87xx, Nuvoton NCT67xx, Fintek F718xx — tables dans `cpp/superio.cpp` |
| **Température CPU** | Lecture | MSR DTS Intel uniquement ; sur AMD, les autres capteurs Super I/O restent lisibles |
| **GPU NVIDIA** | Lecture seule | Températures, PWM et vitesse via NVML si exposés ; jamais de pilotage du ventilateur GPU |
| **GPU AMD / Intel** | Non géré | — |
| **Laptops / cartes non listées** | Simulation | Contrôleur embarqué (EC) non géré → mode simulation intégré |
| **Pilotes** | PawnIO recommandé | Compatible VBS/HVCI ; WinRing0x64 et inpoutx64 acceptés s'ils sont fournis |

**En résumé** : l'application se lance sur tout Windows 10/11 x64 et reste utilisable partout (interface + simulation). Le pilotage réel des ventilateurs fonctionne sur les cartes mères de bureau équipées d'un Super I/O de la liste, avec droits administrateur et PawnIO (ou WinRing0x64 / inpoutx64).

Le pont C++ essaie les backends dans cet ordre :

1. **PawnIO** (recommandé) : ouvre `\\.\PawnIO`, charge les modules signés `LpcIO.bin` (ports E/S, Super I/O) et `IntelMSR.bin` (MSR DTS) embarqués dans `fanbridge.dll`, puis exécute les opérations par IOCTL.
2. **WinRing0x64.dll** + `WinRing0x64.sys`.
3. **inpoutx64.dll** + `inpoutx64.sys`.

### Statuts du pont (`fb_status`)

| Code | Statut | Signification |
| --- | --- | --- |
| 0 | OK | Backend matériel actif (PawnIO, WinRing0 ou InpOut) et Super I/O détecté |
| 1 | NEED_ADMIN | Pilote présent mais processus non élevé → bouton « Relancer en administrateur » |
| 2 | NEED_DRIVER | Aucun pilote utilisable → bouton « Installer PawnIO » |
| 3 | NO_SUPERIO | Pilote chargé mais aucun canal ventilateur Super I/O exploitable |
| 4 | NOT_INIT | Pont non initialisé |

En cas de statut non nul, l'application bascule sur le backend simulation (4 ventilateurs, 4 températures) et le bandeau ambre explique la cause.

## Utilisation

### Modes de régulation

| Mode | Comportement |
| --- | --- |
| Auto | Régulation matérielle d'origine ; FanCtl ne fait que lire. |
| Manuel | Le curseur écrit le PWM immédiatement (0–100 %). Le mode passe en Manuel dès le premier glissement. |
| Courbe | Choisissez le capteur source (liste déroulante) puis déplacez les points de la courbe ; le thread de scrutation applique le PWM évalué à chaque cycle. |

Le bouton **Tout en auto** repasse tous les canaux pilotables en régulation matérielle. À la fermeture, `Engine::drop` arrête le thread puis appelle `fb_shutdown`, qui restaure le mode automatique sur chaque canal.

### Barre supérieure

- **FanCtl** suivi de la capsule d'état : backend actif, élévation, durée du dernier cycle de scrutation.
- À droite : nombre de ventilateurs et capteurs, bouton **Rapport** (identification matérielle complète).

### Mode diagnostic

```powershell
fanctl.exe --diag [fichier] [--test-pwm <id> <pourcentage>]
```

Initialise le pont sans interface graphique, écrit le backend, le statut, l'élévation, le rapport d'identification (avec l'état brut des registres PWM pour les chips ITE), puis un instantané (températures, tr/min, PWM, mode, durée de scrutation) et sort. Avec `--test-pwm`, applique une consigne manuelle à un ventilateur, relit le PWM et le régime à +150 ms / +650 ms / +1850 ms, puis restaure l'état d'origine et relit à nouveau. Le mode `--diag` ne déclenche pas l'auto-élévation : lancez-le depuis une console administrateur (ou via `Start-Process -Verb RunAs`).

### Fichier de configuration

`%APPDATA%\FanCtl\config.json` :

```json
{
  "poll_ms": 100,
  "fans": {
    "IT8613E/Fan 2": {
      "mode": "Curve",
      "manual_pct": 50.0,
      "curve": {
        "temp": "CPU Package",
        "points": [[30.0, 22.0], [45.0, 32.0], [60.0, 52.0], [75.0, 78.0], [85.0, 100.0]]
      }
    }
  }
}
```

Les clés sont `<nom du contrôleur>/<nom du canal>`. Les courbes sont bornées à 20–100 °C et 0–100 %, triées par température, avec 8 points maximum.

## Fonctionnement et précautions

- **Droits administrateur** : au démarrage, `fanctl.exe` se relance automatiquement via UAC (`ShellExecuteW("runas")`) et quitte l'instance non élevée. `FANCTL_NO_ELEVATE=1` désactive cette relance (développement, tests, captures).
- **Régulation manuelle du ventilateur CPU** : elle désactive la protection thermique d'origine tant que les modes Manuel ou Courbe sont actifs. Vérifiez vos courbes avant de quitter le mode Auto.
- **Restauration à la fermeture** : si FanCtl est fermé proprement, chaque canal repasse en régulation matérielle. En cas d'arrêt brutal, redémarrez le PC ou relancez FanCtl puis « Tout en auto ».
- **Configuration** : la sauvegarde est différée de 600 ms après la dernière modification. Le désinstalleur conserve `%APPDATA%\FanCtl` (supprimez-le manuellement pour repartir de zéro).
- **Télémétrie** : aucune. Tout est local.

## Compilation

Prérequis :

- Rust (`stable-x86_64-pc-windows-gnu`) ;
- MinGW-w64 `g++` + `windres` (testé avec `C:\msys64\mingw64\bin`, GCC 16.2). `build.rs` cherche `CXX`, puis `C:\msys64\mingw64\bin\g++.exe`, `C:\mingw64\bin\g++.exe`, puis `g++` dans le `PATH`. Le dossier du compilateur est placé en tête du `PATH` pour que `cc1plus`/`ld` chargent bien les DLL runtime de MSYS2.

```powershell
cargo build --release
```

Le build produit :

- `target\release\fanctl.exe` (installateur PawnIO embarqué, icône et informations de version liées dans l'exe) ;
- `target\release\fanbridge.dll` (copiée à côté par `build.rs`) ;
- `assets\icon.ico` (icône multi-tailles 16→256 px générée par `src/icon.rs`).

## Installateur Windows

L'installateur est construit avec [Inno Setup](https://jrsoftware.org/isinfo.php) (script `installer\fanctl.iss`, français + anglais, installation 64 bits dans `Program Files`, raccourcis, désinstalleur).

```powershell
# une seule fois
winget install --id JRSoftware.InnoSetup -e

# build complet (cargo + ISCC) -> dist\FanCtl-Setup-1.0.0.exe
pwsh -NoProfile -ExecutionPolicy Bypass -File scripts\build-installer.ps1
```

Pour un build CI ou un tag :

```powershell
ISCC.exe /DMyAppVersion=1.0.0 installer\fanctl.iss
```

La release GitHub (`v*`) est publiée automatiquement par `.github/workflows/release.yml` : build Windows, installateur, archive portable, `SHA256SUMS.txt` et notes de version.

## Architecture

```
src/
  main.rs      point d'entrée eframe, mode --diag, icône de fenêtre, élévation UAC
  icon.rs      générateur d'icône normalisé (fenêtre, exe, assets/icon.ico, installateur)
  app.rs       interface : barre supérieure, panneau capteurs, cartes ventilateurs, jauge animée
  backdrop.rs  fond animé : décodage continu du GIF embarqué (140 ms/image) et voiles sombres
  engine.rs    moteur temps réel : thread de scrutation, ArcSwap<View>, écriture PWM directe
  ffi.rs       déclarations FFI et enveloppe sûre autour de fanbridge.dll
  win.rs       élévation (jeton, relance UAC), installeur PawnIO embarqué
  config.rs    modes, courbes (interpolation linéaire), configuration persistante
  theme.rs     palette graphite, surfaces en verre, polices natives Windows, style egui
  widgets.rs   composants peints à la main : jauge 270° avec icône ventilateur animée, curseur, courbe, sparkline
assets/
  backdrop.gif   GIF pixel-art utilisé comme fond sombre de l'interface
  icon.ico       icône multi-tailles générée par build.rs
cpp/
  fb_api.h        ABI C POD (fb_init, fb_shutdown, fb_poll, fb_set_pwm, fb_set_auto, fb_identify, fb_status)
  io.cpp          backend PawnIO (modules LpcIO/IntelMSR embarqués), puis WinRing0x64.dll, puis inpoutx64.dll
  pawnio/         modules PawnIO signés LpcIO.bin / IntelMSR.bin (release 0.2.11, LGPL-2.1, COPYING fourni)
  superio.cpp     détection et registres ITE IT87xx, Nuvoton NCT67xx, Fintek F718xx
  hardware.cpp    backend matériel : Super I/O + MSR Intel (DTS) + NVML, restauration à l'arrêt
  nvml.cpp        températures / ventilateur GPU en lecture seule
  sim.cpp         backend simulation
  fanbridge.cpp   moteur C++ et exports C
drivers/
  PawnIO_setup.exe  installeur officiel PawnIO 2.2.0 (signé namazso.eu), embarqué dans l'exe
installer/
  fanctl.iss        script Inno Setup de l'installateur Windows
scripts/
  build-installer.ps1  build release + installateur + empreinte SHA-256
.github/workflows/
  release.yml       CI de publication (tag v* -> installateur + zip portable + release GitHub)
build.rs         génère pawnio_bins.hpp et l'icône, compile cpp/*.cpp en fanbridge.dll, lie la ressource Windows
```

Côté performances : le thread `fanctl-poller` lit le matériel et publie un instantané immuable via `ArcSwap` ; l'interface ne prend jamais de verrou pour lire l'état. Les écritures PWM passent par un mutex court et appellent directement le pont. Le GIF est décodé sur un thread dédié et envoyé image par image vers une texture GPU unique ; l'interface se rafraîchit à ~60 Hz lorsqu'il y a des ventilateurs pour animer les rotors.

## Tests

```powershell
cargo test
```

Le test d'intégration du moteur démarre le backend simulation dans un dossier `%APPDATA%` temporaire et vérifie : détection des 4 ventilateurs et 4 capteurs, écriture manuelle immédiate et relecture PWM, pilotage par courbe via le thread de scrutation, intervalle de scrutation, retour global en auto, persistance différée de `config.json` et arrêt propre.

## Limites connues

- **GPU NVIDIA** : températures, PWM et vitesse (si exposée par NVML) sont en **lecture seule** ; le ventilateur GPU est marqué « Lecture seule » et n'est jamais piloté par FanCtl. Sur RTX 2060, NVML expose le PWM mais pas la vitesse de rotation (`rpm=-1`).
- **Machine de développement** (Acer Predator PO3-600, i5-9400F, RTX 2060, BIOS Acer R01-C1, Windows 11, VBS/HVCI actifs) : le Super I/O détecté est un **ITE IT8613E** (config 0x4E, base 0x0A30) ; 5 canaux ventilateurs sont exposés dont 4 pilotables, 4 températures carte, le CPU Package via MSR DTS et le GPU via NVML. Les canaux sans ventilateur branché renvoient `rpm=-1`.
- **Sémantique PWM ITE** : bit 7 du registre de contrôle (`0x15/0x16/0x17/0x1E` pour l'IT8613E) = 1 → régulation automatique, 0 → manuel avec duty dans `0x63/0x6B/0x73/0x7B`. Le duty est écrit avant le passage en manuel, et l'état d'origine (contrôle + duty + registre principal `0x13`) est restauré au retour en Auto.
- **Canaux non reliés** : un canal dont le BIOS n'utilise pas la sortie PWM peut rester à une consigne nulle ou ne pas réagir à l'écriture ; le rapport d'identification et `--diag --test-pwm` permettent de vérifier canal par canal.
- **Signature de code** : les binaires ne sont pas signés ; SmartScreen peut demander une confirmation au premier lancement.
- **Windows uniquement** : rendu OpenGL (glow), FFI Windows, UAC et pilotes matériels Windows. Pas de version Linux/macOS.

## Licence et crédits

- Code FanCtl : [MIT](LICENSE).
- [PawnIO](https://github.com/namazso/PawnIO) (namazso) : modules `LpcIO.bin` / `IntelMSR.bin` (LGPL-2.1, `cpp/pawnio/COPYING`) et installeur officiel 2.2.0 embarqué tel quel.
- Interface : [egui / eframe](https://github.com/emilk/egui), [image](https://github.com/image-rs/image), [arc-swap](https://github.com/vorner/arc-swap), [serde](https://serde.rs).
- Détail des composants tiers : [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

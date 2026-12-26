# FanCtl

**Contrôle natif des ventilateurs de votre PC sous Windows et Linux** — interface Rust ultra-réactive (egui/eframe), pont C++ vers le matériel (Super I/O, MSR Intel, NVML) sous Windows, backend `hwmon` (sysfs) sous Linux.

[![Release](https://img.shields.io/github/v/release/nationalstaat/FanCtl?style=flat-square&color=7c8fe6)](https://github.com/nationalstaat/FanCtl/releases/latest)
[![Téléchargements](https://img.shields.io/github/downloads/nationalstaat/FanCtl/total?style=flat-square&color=7c8fe6)](https://github.com/nationalstaat/FanCtl/releases)
[![Licence](https://img.shields.io/github/license/nationalstaat/FanCtl?style=flat-square)](LICENSE)
[![Plateforme](https://img.shields.io/badge/Windows-10%20%2F%2011%20x64-0078D6?style=flat-square&logo=windows11&logoColor=white)](#compatibilité-matérielle)
[![Plateforme](https://img.shields.io/badge/Linux-Arch%20%2F%20Omarchy-1793D1?style=flat-square&logo=archlinux&logoColor=white)](#linux--arch--omarchy)
[![Rust](https://img.shields.io/badge/Rust-2021-orange?style=flat-square&logo=rust&logoColor=white)](#compilation)

![Aperçu de FanCtl](docs/capture.png)

## Sommaire

- [Points forts](#points-forts)
- [Téléchargement et installation](#téléchargement-et-installation)
- [Compatibilité matérielle](#compatibilité-matérielle)
- [Linux / Arch / Omarchy](#linux--arch--omarchy)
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
  - **Auto** : régulation matérielle d'origine (BIOS / contrôleur embarqué / `pwmN_enable`), aucune écriture en dehors de la restauration.
  - **Manuel** : curseur 0–100 %, écriture PWM **immédiate** depuis le thread d'interface (aucune file d'attente).
  - **Courbe** : 5 points température → PWM déplaçables à la souris, évalués à chaque cycle de scrutation par le thread dédié.
- **Cadrans animés** — les sept pales accélèrent et ralentissent progressivement. La rotation est indicative et suit les tr/min mesurés. À défaut, elle suit le PWM lu ou la consigne.
- **Capteurs en direct** : températures, vitesse (tr/min), PWM lu, historiques sparkline.
- **Intervalle de scrutation réglable** : 25 / 50 / 100 / 250 / 500 ms ; le cycle de lecture matériel est mesuré et affiché en microsecondes.
- **Sécurité au quotidien** : bouton « Tout en auto », restauration automatique du mode d'origine à la fermeture (`fb_shutdown` + `Engine::drop`).
- **Configuration persistante** : modes, consignes, courbes et intervalle enregistrés dans `%APPDATA%\FanCtl\config.json` (Windows) ou `~/.config/fanctl/config.json` (Linux, `XDG_CONFIG_HOME` respecté).
- **Rapport d'identification matérielle** consultable depuis l'interface.
- **Tableau de bord graphite** — utilisez les icônes à côté de Ventilateurs pour passer de la grille à la liste compacte. Survolez un graphique pour lire les mesures et les extrêmes récents.
- **Mode simulation intégré** : sans accès matériel, l'application bascule sur 4 ventilateurs et 4 capteurs simulés (profil de charge dynamique) pour tester l'interface.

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

### Windows

| Composant | Prise en charge | Détails |
| --- | --- | --- |
| **Super I/O** (ventilateurs carte mère) | Écriture + lecture | ITE IT87xx, Nuvoton NCT67xx, Fintek F718xx — tables dans `cpp/superio.cpp` |
| **Température CPU** | Lecture | MSR DTS Intel uniquement ; sur AMD, les autres capteurs Super I/O restent lisibles |
| **GPU NVIDIA** | Auto, Manuel, Courbe | Via NVML si le pilote expose les commandes et les limites de vitesse. Lecture seule sinon. |
| **GPU AMD / Intel** | Non géré | — |
| **Laptops / cartes non listées** | Simulation | Contrôleur embarqué (EC) non géré → mode simulation intégré |
| **Pilotes** | PawnIO recommandé | Compatible VBS/HVCI ; WinRing0x64 et inpoutx64 acceptés s'ils sont fournis |

**En résumé** : l'application se lance sur tout Windows 10/11 x64 et reste utilisable partout (interface + simulation). Le pilotage réel des ventilateurs fonctionne sur les cartes mères de bureau équipées d'un Super I/O de la liste, avec droits administrateur et PawnIO (ou WinRing0x64 / inpoutx64).

Le pont C++ essaie les backends dans cet ordre :

1. **PawnIO** (recommandé) : ouvre `\\.\PawnIO`, charge les modules signés `LpcIO.bin` (ports E/S, Super I/O) et `IntelMSR.bin` (MSR DTS) embarqués dans `fanbridge.dll`, puis exécute les opérations par IOCTL.
2. **WinRing0x64.dll** + `WinRing0x64.sys`.
3. **inpoutx64.dll** + `inpoutx64.sys`.

### Linux (`hwmon`)

| Composant | Prise en charge | Détails |
| --- | --- | --- |
| **Canaux PWM** (`pwmN`, `pwmN_enable`) | Écriture + lecture | Tout contrôleur exposant `pwmN` dans `/sys/class/hwmon/hwmon*/` |
| **Ventilateurs** (`fanN_input`) | Lecture | Tr/min des canaux du même contrôleur |
| **Températures** (`tempN_input`, `tempN_label`) | Lecture | Jusqu'à 32 capteurs par contrôleur, classés CPU / GPU / carte |
| **Contrôleurs usuels** | Selon module noyau | `nct6775`, `nct6683`, `it87`, `asus-ec-sensors`, `asus-nb-wmi`, `dell-smm-hwmon`, `thinkpad_acpi` (`fan_control=1`)… |
| **Sans canal PWM exposé** | Simulation | Bandeau ambre + bouton « Réanalyser » |

Le backend `hwmon` parcourt `/sys/class/hwmon`, expose chaque canal `pwmN` comme un ventilateur « Fan N » (RPM via `fanN_input`), mémorise la valeur d'origine de `pwmN_enable` et `pwmN`, puis :

- **Manuel** : écrit `pwmN_enable = 1` (si présent) puis `pwmN = round(pourcentage × 255 / 100)` ; en cas d'échec d'écriture du duty, la valeur d'enable d'origine est remise.
- **Auto / fermeture** : réécrit le duty d'origine puis la valeur d'enable d'origine.

### Statuts du pont (`fb_status`)

| Code | Statut | Windows | Linux |
| --- | --- | --- | --- |
| 0 | OK | Backend matériel actif (PawnIO, WinRing0 ou InpOut) et Super I/O détecté | Au moins un canal PWM modifiable par l'utilisateur |
| 1 | NEED_ADMIN | Pilote présent mais processus non élevé → bouton « Relancer en administrateur » | Canaux PWM détectés mais aucun modifiable → bouton « Autoriser l'accès PWM » |
| 2 | NEED_DRIVER | Aucun pilote utilisable → bouton « Installer PawnIO » | Aucun canal PWM exposé par hwmon → bouton « Réanalyser » |
| 3 | NO_SUPERIO | Pilote chargé mais aucun canal ventilateur Super I/O exploitable | — |
| 4 | NOT_INIT | Pont non initialisé | Pont non initialisé |

En cas de statut non nul, l'application bascule sur le backend simulation (4 ventilateurs, 4 températures) et le bandeau ambre explique la cause.

## Linux / Arch / Omarchy

### Installation du paquet (Arch / Omarchy)

Depuis la [release GitHub](https://github.com/nationalstaat/FanCtl/releases/latest) (paquet préconstruit par la CI, `fanctl-*.pkg.tar.zst` + `SHA256SUMS-linux.txt`) :

```bash
sha256sum -c SHA256SUMS-linux.txt
sudo pacman -U fanctl-*.pkg.tar.zst
```

Ou en local depuis la racine du dépôt :

```bash
cd packaging/arch
makepkg -si
```

Le `PKGBUILD` compile la branche `main` (`git+https://github.com/nationalstaat/FanCtl.git#branch=main`) et installe :

- `/usr/bin/fanctl` ;
- `/usr/share/applications/fanctl.desktop` et `/usr/share/icons/hicolor/256x256/apps/fanctl.png` ;
- `/usr/lib/udev/rules.d/70-fanctl.rules` (droits PWM pour le groupe `wheel`) ;
- documentation et licence dans `/usr/share/doc/fanctl` et `/usr/share/licenses/fanctl`.

### Accès PWM sans root

Les attributs sysfs ne sont pas des nœuds de périphérique : `GROUP=` / `MODE=` d'une règle udev n'ont aucun effet dessus. La règle `70-fanctl.rules` utilise donc un `RUN+=` qui change le groupe et les droits des fichiers `pwmN` et `pwmN_enable` du contrôleur hwmon :

```udev
SUBSYSTEM=="hwmon", ACTION=="add|change", RUN+="/bin/sh -c 'for f in /sys$env{DEVPATH}/pwm[0-9]* /sys$env{DEVPATH}/pwm[0-9]*_enable; do [ -e $$f ] && chgrp wheel $$f && chmod g+rw $$f; done; true'"
```

- L'utilisateur doit appartenir au groupe `wheel` (cas par défaut sur Arch / Omarchy) ; vérifiez avec `id`.
- Le paquet installe la règle dans `/usr/lib/udev/rules.d/`. Sans paquet, le bouton **« Autoriser l'accès PWM »** du bandeau ambre l'écrit dans `/etc/udev/rules.d/70-fanctl.rules` via `pkexec` (paquet `polkit`), puis exécute `udevadm control --reload-rules`, `udevadm trigger --subsystem-match=hwmon --action=change` et `udevadm settle`.
- Installation manuelle équivalente :

```bash
sudo install -Dm644 packaging/linux/70-fanctl.rules /etc/udev/rules.d/70-fanctl.rules
sudo udevadm control --reload-rules
sudo udevadm trigger --subsystem-match=hwmon --action=change
sudo udevadm settle --timeout=5
```

- Aucune auto-élévation sous Linux : FanCtl tourne avec vos droits utilisateur. Si vous le lancez en root, tous les canaux sont directement modifiables.

### Modules noyau

```bash
ls /sys/class/hwmon/*/name
```

Si aucun canal `pwmN` n'apparaît, chargez le module de votre contrôleur (variable selon la carte mère) :

```bash
sudo modprobe nct6775      # Nuvoton NCT67xx
sudo modprobe nct6683      # Nuvoton NCT6683/6686/6687
sudo modprobe it87         # ITE IT87xx
# asus-ec-sensors, asus-nb-wmi, dell-smm-hwmon, thinkpad_acpi (fan_control=1)...
```

Consultez le rapport (**Rapport** dans la barre supérieure) : il liste tous les hwmon détectés, les canaux retenus, leur état `pwm`/`enable`/`rpm`, leurs droits et les modules à essayer.

### Affichage et simulation

- **Wayland** (Hyprland / Omarchy) et **X11** (Xorg) sont pris en charge par le même binaire (`wayland` + `x11` activés dans eframe).
- `FANCTL_FORCE_SIM=1 fanctl` force le mode simulation (statut OK, rapport « simulation forcée »).
- `fanctl --diag [fichier] [--test-pwm <id> <pct>]` fonctionne à l'identique sous Linux.
- Polices : DejaVu Sans / Noto / Liberation (sans, gras, mono) avec repli sur les polices embarquées d'egui.

## Utilisation

### Modes de régulation

| Mode | Comportement |
| --- | --- |
| Auto | Régulation matérielle d'origine ; FanCtl ne fait que lire. |
| Manuel | Le curseur écrit le PWM immédiatement (0–100 %). Le mode passe en Manuel dès le premier glissement. |
| Courbe | Choisissez le capteur source (liste déroulante) puis déplacez les points de la courbe ; le thread de scrutation applique le PWM évalué à chaque cycle. |

Le bouton **Tout en auto** repasse tous les canaux pilotables en régulation matérielle. À la fermeture, `Engine::drop` arrête le thread puis appelle `fb_shutdown`, qui restaure le mode automatique sur chaque canal.

En mode **Manuel**, le cadran et le curseur indiquent la consigne. **PWM lu** est la valeur renvoyée par le contrôleur. Un écart supérieur à deux points est signalé en orange. Au redémarrage, la consigne enregistrée peut différer du PWM réellement appliqué. Modifiez le curseur pour envoyer une nouvelle valeur. Les flèches gauche et droite permettent un réglage par pas de 1 %.

En mode **Courbe**, choisissez **La plus chaude** pour suivre le capteur valide le plus chaud. Survolez un point pour voir sa température et sa consigne.

### Fond animé

**Fond** ouvre un aperçu du GIF actif. **Changer le GIF** sélectionne un fichier local de 64 Mo maximum. **Enlever** coupe le décodage et affiche le fond graphite. **Restaurer** remet la scène pixel art intégrée. FanCtl mémorise le chemin du fichier dans `background.json`, à côté de `config.json`. Si le GIF devient inaccessible, FanCtl revient à la scène intégrée. Sous Linux, le sélecteur utilise Zenity ou KDialog.

### Barre supérieure

- Le logo et le nom **FanCtl** précèdent le mode de connexion et le niveau d'accès au matériel. Le panneau **Acquisition** indique la durée du dernier cycle.
- **Rapport** affiche les détails de détection. **Tout en auto** rétablit la régulation automatique des canaux pilotables.

### Mode diagnostic

```powershell
fanctl.exe --diag [fichier] [--test-pwm <id> <pourcentage>]
```

```bash
fanctl --diag [fichier] [--test-pwm <id> <pourcentage>]
```

Initialise le pont sans interface graphique, écrit le backend, le statut, l'élévation, le rapport d'identification (avec l'état des registres PWM pour les chips ITE sous Windows, ou l'état `pwm`/`enable`/droits hwmon sous Linux), puis un instantané (températures, tr/min, PWM, mode, durée de scrutation) et sort. Avec `--test-pwm`, applique une consigne manuelle à un ventilateur, relit le PWM et le régime à +150 ms / +650 ms / +1850 ms, puis restaure l'état d'origine et relit à nouveau. Le mode `--diag` ne déclenche pas l'auto-élévation : lancez-le depuis une console administrateur (ou via `Start-Process -Verb RunAs`) sous Windows.

### Fichier de configuration

Windows : `%APPDATA%\FanCtl\config.json`. Linux : `$XDG_CONFIG_HOME/fanctl/config.json` ou `~/.config/fanctl/config.json`. La variable `FANCTL_CONFIG_DIR` force le dossier (tests, usage portable).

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

Les clés sont `<nom du contrôleur>/<nom du canal>`. Les courbes sont bornées à 20–100 °C et 0–100 %, triées par température, avec 8 points maximum. Un capteur `temp` vide (ou introuvable) sélectionne automatiquement la température valide la plus chaude.

## Fonctionnement et précautions

- **Droits administrateur (Windows)** : au démarrage, `fanctl.exe` se relance automatiquement via UAC (`ShellExecuteW("runas")`) et quitte l'instance non élevée. `FANCTL_NO_ELEVATE=1` désactive cette relance (développement, tests, captures).
- **Accès PWM (Linux)** : pas de relance UAC ; l'accès repose sur la règle udev et le groupe `wheel` (ou l'exécution en root).
- **Régulation manuelle du ventilateur CPU** : elle désactive la protection thermique d'origine tant que les modes Manuel ou Courbe sont actifs. Vérifiez vos courbes avant de quitter le mode Auto.
- **Restauration à la fermeture** : si FanCtl est fermé proprement, chaque canal repasse en régulation matérielle. En cas d'arrêt brutal, redémarrez le PC ou relancez FanCtl puis « Tout en auto ».
- **Configuration** : la sauvegarde est différée de 600 ms après la dernière modification. Le désinstalleur Windows conserve `%APPDATA%\FanCtl` (supprimez-le manuellement pour repartir de zéro).
- **Télémétrie** : aucune. Tout est local.

## Compilation

### Windows

Prérequis :

- Rust (`stable-x86_64-pc-windows-gnu`) ;
- MinGW-w64 `g++` + `windres` (testé avec `C:\msys64\mingw64\bin`, GCC 16.2). `build.rs` cherche `CXX`, puis `C:\msys64\mingw64\bin\g++.exe`, `C:\mingw64\bin\g++.exe`, puis `g++` dans le `PATH`. Le dossier du compilateur est placé en tête du `PATH` pour que `cc1plus`/`ld` chargent bien les DLL runtime de MSYS2.

```powershell
cargo build --release
```

Le build produit :

- `target\release\fanctl.exe` (installateur PawnIO embarqué, icône et informations de version liées dans l'exe) ;
- `target\release\fanbridge.dll` (copiée à côté par `build.rs`) ;
- `assets\icon.ico` (icône multi-tailles 16→256 px générée par `src/icon.rs`) et `assets\icon.png` (256×256).

### Linux (Arch / Omarchy)

Prérequis (Arch) :

```bash
sudo pacman -S --needed base-devel rust cargo pkgconf \
  libx11 libxcursor libxi libxrandr libxkbcommon wayland mesa polkit
```

Debian / Ubuntu :

```bash
sudo apt install build-essential pkg-config \
  libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev \
  libx11-dev libxcursor-dev libxi-dev libxrandr-dev libgl1-mesa-dev
```

```bash
cargo build --release
cargo test
```

Le build produit `target/release/fanctl` (aucun pont C++ n'est compilé sous Linux ; `build.rs` génère seulement `assets/icon.png`). La CI `.github/workflows/linux.yml` compile en release, lance `cargo test`, vérifie l'icône et la règle udev sur `ubuntu-latest`, et construit le paquet Arch (`makepkg`) dans un conteneur `archlinux:base-devel`.

## Installateur Windows

L'installateur est construit avec [Inno Setup](https://jrsoftware.org/isinfo.php) (script `installer\fanctl.iss`, français + anglais, installation 64 bits dans `Program Files`, raccourcis, désinstalleur).

```powershell
# une seule fois
winget install --id JRSoftware.InnoSetup -e

# build complet (cargo + ISCC) -> dist\FanCtl-Setup-1.1.0.exe
pwsh -NoProfile -ExecutionPolicy Bypass -File scripts\build-installer.ps1
```

Pour un build CI ou un tag :

```powershell
ISCC.exe /DMyAppVersion=1.1.0 installer\fanctl.iss
```

La release GitHub (`v*`) est publiée automatiquement par `.github/workflows/release.yml` : build Windows, installateur, archive portable, `SHA256SUMS.txt`, paquet Arch x86_64 (`makepkg` dans un conteneur Arch) + `SHA256SUMS-linux.txt`, et notes de version.

## Architecture

```
src/
  main.rs      point d'entrée eframe, mode --diag, icône de fenêtre, élévation
  icon.rs      générateur d'icône normalisé (fenêtre, exe, assets/icon.ico, icon.png, installateur)
  app.rs       interface : barre supérieure, panneau capteurs, cartes ventilateurs, jauge animée
  backdrop.rs  lecture GIF, sélection et mémorisation du fond
  rotor.rs     animation des sept pales, cadran PWM et textures communes
  engine.rs    moteur temps réel : thread de scrutation, ArcSwap<View>, écriture PWM directe
  ffi.rs       constantes/structures communes, pont FFI Windows (fanbridge.dll), ré-export hwmon Linux
  hwmon.rs     backend Linux : /sys/class/hwmon, sauvegarde/restauration, simulation, rapport
  platform/
    mod.rs     aiguillage par plateforme
    windows.rs élévation (jeton, relance UAC), installeur PawnIO embarqué, libellés/messages Windows
    linux.rs   règle udev (pkexec), libellés/messages Linux
  config.rs    modes, courbes (interpolation linéaire), configuration persistante
  theme.rs     palette graphite, couleurs des modes, polices natives (Segoe UI / DejaVu-Noto-Liberation)
  widgets.rs   pictogrammes, curseur, éditeur de courbe et graphiques interactifs
assets/
  backdrop.gif   fond animé d'origine embarqué dans le binaire
  icon.ico       icône multi-tailles générée par build.rs (Windows)
  icon.png       icône 256×256 générée par build.rs (Linux, .desktop, paquet)
cpp/               (Windows) pont C++ : fb_api.h, io.cpp, pawnio/, superio.cpp, hardware.cpp, nvml.cpp, sim.cpp, fanbridge.cpp
drivers/
  PawnIO_setup.exe  (Windows) installeur officiel PawnIO 2.2.0 (signé namazso.eu), embarqué dans l'exe
installer/
  fanctl.iss        script Inno Setup de l'installateur Windows
packaging/
  linux/70-fanctl.rules  règle udev (groupe wheel) identique à celle installée par l'application
  linux/fanctl.desktop   entrée de menu
  arch/PKGBUILD          paquet Arch (branche main)
scripts/
  build-installer.ps1  build release + installateur + empreinte SHA-256
.github/workflows/
  release.yml       CI de publication Windows (tag v* -> installateur + zip portable + release GitHub)
  linux.yml         CI Linux (build release + tests + vérifications)
build.rs         icône PNG (toutes plateformes) ; Windows : pawnio_bins.hpp, .ico, ressource, fanbridge.dll
```

Côté performances : le thread `fanctl-poller` lit le matériel et publie un instantané immuable via `ArcSwap` ; l'interface ne prend jamais de verrou pour lire l'état. Les écritures PWM passent par un mutex court et appellent directement le pont (DLL sous Windows, état `hwmon` sous Linux). Les ventilateurs partagent une texture calculée au démarrage. Quand tous les rotors sont immobiles, la fréquence de rafraîchissement de la fenêtre diminue.

## Tests

```bash
cargo test
```

Le test d'intégration du moteur démarre le backend simulation dans un dossier temporaire (`FANCTL_CONFIG_DIR`) avec `FANCTL_FORCE_SIM=1` et vérifie : détection des 4 ventilateurs et 4 capteurs, écriture manuelle immédiate et relecture PWM, pilotage par courbe via le thread de scrutation, intervalle de scrutation, retour global en auto, persistance différée de `config.json` et arrêt propre.

## Limites connues

- **GPU NVIDIA (Windows)** — Le curseur respecte les limites du pilote avec un plancher de 30 %. À partir de 83 °C ou en cas de perte de la température, FanCtl tente de rendre la main au pilote. Une vitesse fixe doit être réactivée à chaque lancement.
- **Zone de notification Windows** — La croix masque la fenêtre et laisse les courbes actives. Un clic gauche sur l’icône rouvre FanCtl. Le clic droit propose le mode automatique ou une vitesse fixe pour tous les ventilateurs GPU pilotables. Pour les régler séparément, ouvrir FanCtl. « Quitter FanCtl » restaure le mode automatique des canaux contrôlés et ferme le programme.
- **Machine de développement** (Acer Predator PO3-600, i5-9400F, RTX 2060, BIOS Acer R01-C1, Windows 11, VBS/HVCI actifs) : le Super I/O détecté est un **ITE IT8613E** (config 0x4E, base 0x0A30) ; 5 canaux ventilateurs sont exposés dont 4 pilotables, 4 températures carte, le CPU Package via MSR DTS et le GPU via NVML. Les canaux sans ventilateur branché renvoient `rpm=-1`.
- **Sémantique PWM ITE** : bit 7 du registre de contrôle (`0x15/0x16/0x17/0x1E` pour l'IT8613E) = 1 → régulation automatique, 0 → manuel avec duty dans `0x63/0x6B/0x73/0x7B`. Le duty est écrit avant le passage en manuel, et l'état d'origine (contrôle + duty + registre principal `0x13`) est restauré au retour en Auto.
- **Canaux non reliés** : un canal dont le BIOS n'utilise pas la sortie PWM peut rester à une consigne nulle ou ne pas réagir à l'écriture ; le rapport d'identification et `--diag --test-pwm` permettent de vérifier canal par canal.
- **Linux** : le pilotage dépend des modules noyau exposant `pwmN` dans hwmon ; les contrôleurs sans pilote hwmon (certains EC de portables) restent en simulation. La compilation et les tests Linux tournent en CI (`ubuntu-latest`), sans validation sur toutes les cartes mères.
- **Signature de code (Windows)** : les binaires ne sont pas signés ; SmartScreen peut demander une confirmation au premier lancement.
- **Affichage** : rendu OpenGL (glow) ; Wayland et X11 pris en charge sous Linux, Windows 10/11 x64 uniquement sous Windows (pas de macOS).

## Licence et crédits

- Code FanCtl : [MIT](LICENSE).
- [PawnIO](https://github.com/namazso/PawnIO) (namazso) : modules `LpcIO.bin` / `IntelMSR.bin` (LGPL-2.1, `cpp/pawnio/COPYING`) et installeur officiel 2.2.0 embarqué tel quel.
- Interface : [egui / eframe](https://github.com/emilk/egui), [image](https://github.com/image-rs/image), [arc-swap](https://github.com/vorner/arc-swap), [serde](https://serde.rs), [png](https://github.com/image-rs/image-png) (génération d'icône au build).
- Détail des composants tiers : [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

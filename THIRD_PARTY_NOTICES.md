# Composants tiers

FanCtl est distribué sous licence MIT (voir `LICENSE`). Il embarque ou utilise les
composants tiers suivants, soumis à leurs propres licences.

## PawnIO

- **Modules signés** `LpcIO.bin` et `IntelMSR.bin` (`cpp/pawnio/`), issus de PawnIO 0.2.11.
  Licence LGPL-2.1 — texte complet dans `cpp/pawnio/COPYING`.
- **Installateur officiel** `drivers/PawnIO_setup.exe` (PawnIO 2.2.0, signé `namazso.eu`),
  redistribué tel quel et embarqué dans `fanctl.exe` pour l'installation du pilote.
- Projet : <https://github.com/namazso/PawnIO>

## Bibliothèques Rust

Les dépendances listées dans `Cargo.lock` (eframe/egui, image, arc-swap, serde,
serde_json, winit, glow, wayland/x11 sous Linux, `png` à la compilation, etc.) restent sous
leurs licences respectives (MIT, Apache-2.0, BSD, Zlib, MPL-2.0 selon les crates).

## Polices (Linux)

Sous Linux, FanCtl charge au démarrage les polices système DejaVu Sans, Noto Sans ou
Liberation Sans (et leurs variantes mono/gras) si elles sont présentes ; sinon il retombe
sur les polices embarquées d'egui. Les polices système ne sont pas redistribuées dans le
dépôt.

## Pilotes optionnels

- **WinRing0** et **InpOut** ne sont pas redistribués dans ce dépôt : FanCtl peut les
  utiliser s'ils sont installés séparément à côté de l'exécutable.

## Ressources graphiques

- `assets/backdrop.gif` : fond pixel-art animé fourni avec le projet.
- `assets/icon.ico` et l'icône de fenêtre : générées par `src/icon.rs` (aucune ressource externe).

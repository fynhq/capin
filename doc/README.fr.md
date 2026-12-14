<p align="center">
  <img src="../assets/icon/capin_icon_1024.png" alt="Capin logo" width="160" />
</p>

# Capin

Capin est un outil de capture d'écran, d'annotation, d'épinglage, d'OCR, de capture longue et d'enregistrement d'écran pour Windows 10+ et macOS 13+. Un seul raccourci capture une zone, une fenêtre ou un élément ; annotez sur place, épinglez le résultat, copiez le texte reconnu, assemblez de longues pages ou enregistrez un MP4 — simple, rapide, natif.

Les captures de fenêtre conservent l'ombre et les marges du système. Les captures de zone peuvent définir leur propre rayon d'angle et ombre. L'application en barre d'état utilise environ 5 Mo au repos sous Windows 11 (build de release) ; la mémoire augmente pendant une capture puis redescend. Tout est traité localement — aucun envoi, aucune télémétrie.

[English](../README.md) | [中文](README.zh-CN.md) | [日本語](README.ja.md) | [한국어](README.ko.md) | [Deutsch](README.de.md) | Français | [Español](README.es.md) | [Português](README.pt.md) | [Русский](README.ru.md)

## Installation

**Windows** — Téléchargez `Capin_Windows_<arch>_v<version>_setup.exe` depuis la [page Releases](https://github.com/fynhq/capin/releases) et exécutez-le. Le programme d'installation installe pour l'utilisateur courant et ne nécessite pas de droits administrateur ; la version portable `..._<arch>_...zip` s'extrait dans un dossier, lancez `Capin.exe` depuis celui-ci. La compilation n'est pas signée : si SmartScreen apparaît, choisissez **Informations complémentaires → Exécuter quand même**.

**macOS** — Téléchargez le dmg, glissez `Capin.app` dans `/Applications` (ou `~/Applications`) et lancez l'application, pas les binaires dans `Contents/MacOS`. La compilation n'est ni signée ni notariée ; si macOS la bloque, retirez l'attribut de quarantaine :

```sh
xattr -d -r com.apple.quarantine /Applications/Capin.app
```

La détection d'éléments nécessite l'autorisation Accessibilité dans **Réglages Système → Confidentialité et sécurité**. Après chaque nouvelle version, effacez les anciennes autorisations dans le Terminal, puis réautorisez dans Capin sous Réglages → Général → Autorisations (redémarrez Capin après avoir accordé l'enregistrement de l'écran) :

```sh
tccutil reset Accessibility io.github.fynhq.capin
tccutil reset ScreenCapture io.github.fynhq.capin
```

**Mise à niveau et désinstallation** — Les réglages restent dans le dossier de données utilisateur ; les captures et enregistrements vont dans les dossiers Images et Vidéos jusqu'à leur suppression manuelle. Il n'y a pas de mise à jour automatique : sous Windows, exécutez le nouveau setup par-dessus l'installation existante (ou remplacez le dossier portable) ; sous macOS, remplacez l'application, retirez à nouveau l'attribut de quarantaine et réautorisez. Pour désinstaller, utilisez Paramètres → Applications sous Windows (ou supprimez le dossier portable) et supprimez l'application sous macOS. Chaque version inclut `SHA256SUMS` ; vérifiez avec `sha256sum -c SHA256SUMS` (sous macOS, `shasum -a 256 -c SHA256SUMS`).

## Utilisation

- **Démarrer une capture** — cliquez l'icône de la barre d'état, utilisez le menu ou appuyez sur le raccourci global. Survolez une fenêtre ou un élément, faites défiler pour changer de niveau, tracez une zone ou cliquez sur le bureau vide pour tout l'écran. Maintenez Ctrl pour le mode fenêtre et cliquez pour annoter ; Échap, Cmd/Ctrl+W/Q ou de nouveau le raccourci de capture annulent ; le clic droit valide une annotation sans quitter.
- **Sélection et annotation** — `R` fait défiler libre / 1:1 / 4:3 / 16:9 ; la loupe affiche la couleur et la taille en pixels (`Maj` bascule hex/RVB, `C` copie la valeur). Annotez dans la surcouche avec rectangle/ellipse, flèches, surligneur, texte, flou, badges numérotés ou projecteur ; les captures de zone peuvent redimensionner le cadre d'export ensuite et masquent les objets extérieurs jusqu'à l'agrandissement. Entrée copie ; Espace masque la barre d'outils, F1 affiche les raccourcis, F5 actualise seulement l'image de base.
- **Éditeur** — `Ctrl/Cmd+C/S` copie/enregistre ; les objets se déplacent, se redimensionnent, se copient/collent, se suppriment et changent de style ; clic droit ou Échap quitte l'outil courant. Les épinglages prennent en charge rognage/rotation/miroir ; les captures longues prennent en charge le rognage et `Ctrl/Cmd+molette` pour zoomer, `Espace+glisser` pour panoramiquer, `Ctrl/Cmd+0/1` ajuster/100%.
- **Épinglages** — toujours au premier plan, opacité, zoom fluide, rotation, épinglages multiples, clics traversants, restauration au redémarrage, annotation et OCR automatique ; glissez depuis les zones vides ou les bords, Alt+glisser partout ; Échap ferme ; `Ctrl/Cmd+C/V/S` copie, colle un nouvel épinglage et enregistre tout l'épinglage quand aucun texte n'est sélectionné ; F1 affiche les raccourcis ; le menu contextuel propose rotation, édition, clics traversants, réglages et fermeture ; survoler un QR code ou code-barres reconnu permet de l'ouvrir ou de le copier ; le raccourci d'épinglage parcourt une seule chronologie des captures et images copiées des 7 derniers jours (ou fait clignoter l'épinglage courant).
- **Enregistrement** — sélectionnez une zone ou survolez une fenêtre puis cliquez sur enregistrer ; compte à rebours de 3 secondes, F9 pause/reprise, F10 arrêt ; MP4 via l'encodeur système (H.265/HEVC privilégié, repli H.264) à 30 fps, sans audio ni caméra ; le curseur est toujours capturé et le halo de démonstration est configurable ; l'arrêt enregistre un seul MP4 et peut ouvrir son dossier.
- **Réglages** — dossiers d'enregistrement, modèle de nom de fichier, raccourcis, lancement à la connexion, langue, couleur unique des annotations, OCR des épinglages et curseur/halo de démonstration de l'enregistrement se trouvent dans les Réglages ; les couleurs et largeurs d'annotation se choisissent dans la barre d'outils de l'éditeur. Toutes les données restent locales ; pas de télémétrie, de service cloud ni de compte.

## Compiler depuis les sources

Nécessite une toolchain Rust stable (1.99+ ; la CI épingle 1.100.0). `cargo build` et `cargo test` couvrent le cœur multiplateforme :

```sh
cargo build --release
cargo test
```

Les couches plateforme Windows/macOS et les paquets officiels sont compilés par la CI sur le système correspondant.

## Licence

Publié sous licence MIT. Voir [LICENSE](../LICENSE).

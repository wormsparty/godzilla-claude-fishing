N'essaye pas de builder la variante WASM, ce sera fait par la CI.

# LIGNE DE FOND (titre de travail)

Jeu 3D en Rust. On pêche tranquillement dans une baie. Puis quelque chose de colossal remonte du fond.

Ce fichier est à la fois la vision, le plan d'implémentation et les consignes pour l'agent qui code.
**État (2026-12-17) : M0, M1 et M4 terminés, M2, M3, M5, M6 et M7 codés. La partie se joue du début au générique.**
- Palettes validées par l'utilisateur : Calme, Présages, et Danger en variante C (rose clair).
- M2 : baie, ponton, port, ville, digue, phare, personnage, caméra, barque et vagues en place ; tour de la baie à pied et en barque vérifié par les tests de `sim`.
- M3 : pêche complète, 8 espèces, carnet, radio, café, banc, musique calme, bruitages, interface. Boucle vérifiée par un pêcheur simulé (`sim/tests/fishing.rs`).
- M4 : monstre et sons **validés par l'utilisateur** le 2026-12-17 ; version web publiée par la CI et vérifiée (WebGL2 et WebGPU).
- M5 : présages, émergence, silence, fondu des couleurs, musique de danger et lances s'enchaînent depuis l'acte 1, sans chargement. Vérifié par un pêcheur simulé (`sim/tests/story.rs`), par captures, et par l'enregistrement du son d'une partie.
- M5 dans la version web publiée : vérifié le 2026-12-17 dans Firefox sans fenêtre, 60 images/s (WebGPU) et 61 (WebGL2).
- M6 : lances au sol, frappes, vagues géantes, immeubles qui s'effondrent, rochers, chutes et reprises, jusqu'au phare, à pied ou en barque. Vérifié par un survivant simulé (`sim/tests/havoc.rs`) et par captures.
- M6 dans la version web publiée : vérifié le 2026-12-17 dans Firefox sans fenêtre, plan fixe de l'acte 4, 54 images/s (WebGPU) et 61 (WebGL2). Attaques non essayées dans le navigateur.
- M7 : trois treuils-harpons, la bête traînée vers le dépôt, sortie par la digue, explosions, plan final, titre et générique. Vérifié par un tireur simulé (`sim/tests/riposte.rs`) et par captures.
- **Prochaine étape :** faire essayer M5, M6 et M7 par l'utilisateur (difficulté, lisibilité, durée totale, sons ; **l'agent ne peut pas écouter les sons**), vérifier M7 dans la version web construite par la CI, puis M8 (finition).
- **Téléphone** (2026-12-17) : blocage sur « Chargement… » corrigé, contrôles tactiles et vue horizontale codés. À vérifier sur le téléphone de l'utilisateur (Brave, Android) une fois la version web publiée : prise en main, images par seconde.
- **Nouveau héros dans le jeu** (demandé par l'utilisateur, silhouette acceptée le 2026-12-17, « on affinera plus tard ») : modèle généré par `tools/forge/src/angler.rs`, animé par `game/src/figure.rs`. Mouvements à faire essayer à l'utilisateur.
- Dépôt git local, branche `main`. Ne committer que sur demande.

---

## 1. Règles non négociables

1. **Création originale.** Ni Godzilla ni aucun monstre, logo, cri, musique ou scène existants. L'image de référence fournie par l'utilisateur ne donne que des *principes de rendu* (§4) : ne pas la copier dans le dépôt, ni reproduire son personnage, sa pose, sa composition ou sa palette exacte.
2. **Ton sérieux.** Pas de gag ni de clin d'œil au joueur. Le cool vient du calme face au gigantesque.
3. **L'échelle avant tout.** Le monstre doit toujours paraître immense : lenteur, brume, son en retard, caméra basse.
4. **Compilable en WASM à chaque jalon.** Un jalon qui casse le build web n'est pas terminé.
5. **Simulation séparée de la présentation** (§6), pour rendre la coop P2P possible sans réécriture.
6. **Ne pas implémenter le réseau en phase 1.** Seulement respecter les contraintes du §9.

## 2. Déroulement

Une partie dure 15 à 20 minutes. Lieu unique : une baie avec ponton, barque à moteur, digue, phare, petit port, puis une ville de bureaux en arrière-plan. Le joueur circule librement, à pied ou en barque.

| Acte | Contenu | Passage à la suite |
|---|---|---|
| 1. Calme | Pêche, ciel bleu, musique douce | 3 prises **et** 4 min de jeu, ou 8 min au total |
| 2. Présages | Les oiseaux partent, la radio grésille, les poissons fuient tous dans le même sens, l'eau se retire, une lueur apparaît sous la surface | 60 à 90 s |
| 3. Émergence | La ligne se tend, impossible à ramener. La musique se coupe : 3 s de silence. Le monstre se lève | Séquence d'environ 40 s, joueur toujours aux commandes |
| 4. Dévastation | Fuite et survie, selon la position du joueur (ci-dessous) | Arrivée au phare |
| 5. Riposte | Accrocher le monstre avec le treuil-harpon du port et l'attirer vers le dépôt de carburant | 3 points d'ancrage posés |
| 6. Sortie | Le joueur s'éloigne sur la digue, tout explose derrière lui. Plan final, titre, générique | Fin |

**Idée centrale :** la lueur qui attire les poissons pendant l'acte 1 est le leurre du monstre. Le joueur croyait pêcher, c'est lui qu'on pêchait. Ne jamais l'expliquer par du texte, seulement le montrer.

**Acte 4, deux situations, une même attaque :**
- **Sur l'eau :** les ondes de choc lèvent des vagues énormes. Les prendre de face, garder de la vitesse, éviter les débris.
- **En ville :** les immeubles s'effondrent. Lire les fissures et les ombres, courir, traverser les rues avant la chute.

On peut passer d'une situation à l'autre. Un échec ramène au dernier point de passage en moins de 3 s.

## 3. Mécaniques

### Pêche
1. **Lancer :** maintenir clic gauche pour la puissance, relâcher. La souris vise.
2. **Attendre (10 à 35 s) :** l'attente est du jeu. Au choix :
   - de petites tractions (clic droit) attirent le poisson ; trop souvent, elles le font fuir ;
   - lire l'eau : ombres, ronds et oiseaux indiquent les bons endroits ;
   - régler la radio, boire un café, s'asseoir. Rester tranquille augmente la chance d'une belle prise.
3. **Touche :** 1 à 3 fausses touches (le bouchon frémit), puis la vraie (il plonge, son net). Ferrer dans une fenêtre de 0,6 s.
4. **Combat :** garder la tension dans la zone sûre. Clic gauche mouline, la souris oppose la canne à la fuite du poisson. Trop tendu casse, trop lâche décroche.
5. **Prise :** présentation courte du poisson, entrée dans le carnet. 8 espèces, dont 2 avec des marques de brûlure qui annoncent la suite.

La tension se lit sur la canne, la ligne et le son, pas sur une jauge (jauge optionnelle en accessibilité).

### Ton « film d'action »
Le héros trop cool pour regarder les explosions est une **référence d'ambiance**, pas une mécanique : ni jauge, ni bonus, ni touche dédiée. Elle guide la mise en scène :
- héros calme, gestes économes, aucune panique dans les animations ;
- contre-jours, silhouettes nettes, caméra basse aux moments forts ;
- explosions et effondrements calés sur la musique ;
- quelques moments forts mis en scène, surtout à l'acte 6. Rares, donc marquants.

Un éventuel ralenti est **purement visuel** : la simulation garde son rythme (nécessaire pour la coop).

### Contrôles
WASD par position physique des touches (`KeyCode`), donc ZQSD en AZERTY ; l'utilisateur est en QWERTZ, souris pour la caméra, molette pour sa distance, Maj courir, E interagir / monter en barque, Échap pause. Remappage prévu via une table d'actions.

**Écran tactile** (`game/src/touch.rs`, réglages dans `controls.ron`, `touch`) : pouce gauche pour marcher (pousser loin pour courir), pouce droit pour regarder, pincer pour la distance, et des boutons qui n'apparaissent que lorsqu'ils servent. Glisser depuis « Ligne » vise en même temps.

## 4. Direction artistique

Principes retenus de la référence : encre dominante, hachures qui suivent le volume, aplats francs, silhouettes lisibles, contours nerveux, trame légère.

**Palettes** (4 couleurs au plus par scène, données dans un fichier, interpolées sur commande) :

| Moment | Encre | Ombre | Aplat principal | Lumière |
|---|---|---|---|---|
| Calme | `#14202B` | `#3F6C80` | `#8EC9D6` | `#F3EBD8` |
| Présages | `#141726` | `#4A4A6A` | `#A79BB5` | `#EFD9C0` |
| Danger | `#0B090C` | `#7A1F4B` | `#FF86B4` | `#FFF1F4` |

Au réveil, les couleurs **glissent en fondu** vers le rose pendant le cri, et finissent sur le premier temps de la musique. (L'onde nette prévue au départ a été écartée par l'utilisateur après essai.)

**Rendu, dans l'ordre :**
1. Éclairage quantifié en 3 tons, converti en couleurs de palette (aucune couleur hors palette).
2. Hachures par textures de tons, choisies selon la luminosité. Direction donnée par un attribut de sommet (`flow`), sinon projection triplanaire. Ancrées à l'objet, densité stable à l'écran : pas d'effet rideau de douche.
3. Contours en post-traitement depuis profondeur, normales et identifiant d'objet. Épaisseur irrégulière, plus forte sur la silhouette.
4. Trame de points dans les demi-tons seulement.
5. Brume en 2 ou 3 plans aplatis, pour l'échelle et la lisibilité.
6. Vibration du trait à 8 images/s ; animation du monstre cadencée à 12 images/s. Les deux désactivables.

Explosions, fumée, écume : formes dessinées, aplats et contours, jamais de particules réalistes floues.

## 5. Le monstre : THALGRUN (nom de travail)

À concevoir pour une silhouette reconnaissable en une seconde, et distincte des kaijus connus :
- environ 140 m ; **quadrupède** en appui sur deux bras avant démesurés, arrière-train bas, pas de longue queue ni de plaques dorsales ;
- corps en dalles de basalte et tissus abyssaux, fissures lumineuses ;
- tête sans yeux visibles, gueule à ouverture **verticale** ;
- **couronne** de six bois courbes autour de la tête, portant des filaments lumineux (les leurres) ;
- épaves, filets et chaînes pris dans la carapace.

**Attaques** (chacune avec annonce lisible, impact, répit) :
- **Lances :** la couronne se charge, des lasers traversent le ciel puis s'abattent en lignes sur la baie ou la ville.
- **Frappe :** un bras s'abat, onde de choc sur le sol et l'eau.
- **Appel :** un cri courbe la brume, coupe l'électricité, souffle les vitres.
- ~~Filaments~~ : coupés à M7 (§11).

Comportement : machine à états dirigée par un *metteur en scène* qui choisit l'attaque selon la position des joueurs et le rythme. Il poursuit un but et ignore presque le joueur jusqu'à l'acte 5.

Locomotion : marche procédurale avec IK des appuis. Tout pas produit secousse, son retardé par la distance, vague ou poussière.

## 6. Technique

Versions vérifiées sur crates.io le 2026-12-16 ; `rustc` 1.99.1 et la cible `wasm32-unknown-unknown` sont installés.

| Besoin | Choix | Remarque |
|---|---|---|
| Moteur | `bevy` 0.20.1 | Consulter la doc **de cette version** avant de coder : l'API change à chaque version |
| Physique | `avian3d` 0.8.0 | Gros débris seulement, à partir de M6 (voir §11) |
| Audio | `bevy_kira_audio` 0.27.1 | Pistes synchronisées |
| Chargement | `bevy_asset_loader` 0.28.1 | |
| Particules | Système maison, instancié, sur CPU | `bevy_hanabi` dépend du calcul GPU, à éviter pour garder WebGL2 possible |
| Musique | `fundsp` 0.23.0, hors ligne | Dans l'outil, pas dans le jeu |

**Outils web :** `trunk`, `wasm-bindgen` et `wasm-opt` sont dans `.tools/bin` (hors git, à mettre dans le `PATH`). `mold` et `blender` manquent et ne sont pas requis.

**Web :** WebGPU en cible principale, WebGL2 en repli avec effets réduits. Donc : pas de compute shader obligatoire, pas de thread supposé, pas d'accès fichier direct, audio démarré après un clic, capture souris sur action du joueur.

```
Cargo.toml            workspace
crates/
  sim/                règles pures : pêche, vagues, monstre, destruction, actes. Sans rendu ni audio
  game/               application Bevy : rendu, caméra, audio, entrées, UI
  render_ink/         matériaux, hachures, contours, palettes (WGSL)
tools/
  forge/              génère le monstre et les immeubles en .glb
  music/              génère les pistes audio
assets/               config/*.ron, shaders, modèles, audio
web/                  index.html, config trunk
```

**Flux :** entrées → `PlayerCommand` → `sim` (60 Hz fixe) → `SimEvent` → rendu, son, caméra. Le rendu lit la simulation et ne l'écrit jamais. Dans `sim`, dépendre seulement de `bevy_ecs`, `bevy_math` et équivalents.

### Vagues
Hauteur = somme de vagues de Gerstner + ondes de choc actives `{origine, départ, amplitude, vitesse}`. C'est une fonction pure du temps et des événements, écrite **une fois en Rust et une fois en WGSL**, avec un test comparant les deux sur des points fixes. La barque flotte avec 4 à 6 points d'échantillonnage et suit donc exactement ce qu'on voit. Pas de simulation de fluide.

### Immeubles
Prédécoupés par `forge` en étages et morceaux. Intact = un seul maillage. États : intact → fissuré → effondrement → ruine. L'effondrement est animé dans la simulation (affaissement, bascule, poussière) ; seuls quelques gros débris dangereux utilisent la physique, le reste est visuel. Nombre de débris plafonné et recyclé.

### Monstre
`forge` le décrit en champs de distance, le convertit en maillage (surface nets), calcule squelette, poids et attribut `flow`, puis exporte en `.glb`. Un modèle fait par un artiste pourra le remplacer en gardant les mêmes noms d'os.

### Performance
- Natif : 60 images/s en 1440p sur la RTX 4060 Ti de développement, avec large marge.
- Web : 60 images/s en 1080p sur la même machine, 30 au minimum sur GPU intégré récent.
- Téléchargement web visé : moins de 40 Mo compressés. Mesurer à chaque jalon.

## 7. Son et musique

Tout est original, composé dans `tools/music`.

- **Calme :** 72 BPM, guitare feutrée, piano électrique, clapot. 3 pistes superposées selon l'activité.
- **Danger :** grave et menaçant, jamais entraînant. 108 BPM ressentis à moitié, basse énorme et grondante qui ne bouge presque pas, peaux et métal, pulsation, cuivres, chœur. Pas d'arpège ni de grosse caisse à chaque temps.
- **Transition :** la radio déforme le thème calme, silence de 3 s, cri, puis entrée de la basse sur un temps fort. Le thème danger **reprend la mélodie du thème calme**.
- Une horloge musicale expose mesure et temps : ciel, lances et explosions s'y calent. Les attaques s'alignent sur le temps, jamais au détriment de la réaction du joueur.
- Les sons lointains arrivent en retard (343 m/s). C'est un des meilleurs indices d'échelle. Exception : le cri, calé sur l'ouverture de la gueule.

## 8. Jalons

Chaque jalon se termine par : critères remplis, tests verts, build natif **et** web, captures regardées, état mis à jour en tête de ce fichier.

**M0, socle.** Workspace, fenêtre, build web servi par trunk, boucle fixe, commandes joueur, outils de test du §10.
→ Un cube s'affiche en natif et dans le navigateur ; un replay rejoué donne le même état.

**M1, style.** `render_ink` complet sur une scène test (sphère, immeuble, bloc rocheux, eau), palettes et onde de couleur.
→ Captures des 3 palettes validées **par l'utilisateur** avant d'aller plus loin. Hachures stables en mouvement.

**M2, baie et déplacements.** Terrain, ponton, port, ville simple, personnage, caméra, barque, vagues.
→ On fait le tour de la baie à pied et en barque ; la barque colle aux vagues.

**M3, pêche.** Boucle complète, 8 espèces, radio, café, carnet, musique calme.
→ 10 minutes agréables sans rien d'autre. Jalon à ne pas bâcler : sans vrai calme, pas de surprise.

**M4, monstre.** `forge`, maillage, squelette, marche, cri, état d'attente.
→ Silhouette identifiable en aplat noir ; impression d'échelle depuis le ponton. Validation de l'utilisateur.

**M5, bascule.** Présages, émergence, fondu des couleurs, transition musicale, lances dans le ciel.
→ Enchaînement continu de l'acte 1 à 3, sans coupure ni chargement. **C'est la démo à montrer.**

**M6, dévastation.** Ondes de choc, vagues géantes, effondrements, metteur en scène, points de passage.
→ Jouable de bout en bout sur l'eau et en ville ; images par seconde tenues au pire moment.

**M7, riposte et fin.** Treuil-harpon, sortie, mise en scène des moments forts, générique.
→ Partie complète de 15 à 20 min.

**M8, finition.** Menus, options, accessibilité, équilibrage, poids web, navigateurs (Chrome, Firefox, Safari).

**Phase 2, coop P2P.** Voir §9.

**Plus gros risques :** qualité du monstre procédural (M4), stabilité des hachures (M1), coût web des contours et de la destruction (M1, M6). Faire un prototype rapide de chacun au début du jalon concerné. À couper en premier si besoin : filaments, chœurs, nombre d'espèces.

## 9. Coop P2P : ce qu'il faut respecter dès la phase 1

Direction envisagée : 2 à 4 joueurs, WebRTC avec `matchbox_socket`, un joueur hôte fait autorité, prédiction locale de son propre personnage. Plus tolérant qu'un rollback complet pour un jeu coop avec physique. À confirmer en début de phase 2. Un petit serveur de mise en relation reste nécessaire, et un relais TURN pour certains réseaux.

Au 2026-12-16, `bevy_ggrs` et `bevy_matchbox` ciblent encore Bevy 0.19 ; `matchbox_socket` s'utilise sans Bevy.

Contraintes dès maintenant :
- jamais de « le joueur » unique : `PlayerId`, requêtes sur N joueurs, un test avec 2 joueurs simulés ;
- toute action passe par un `PlayerCommand` sérialisable ;
- hasard uniquement via un générateur à graine stocké dans la simulation ;
- temps = numéro de tick, jamais l'horloge système ;
- identifiants stables pour tout ce qui sera synchronisé, pas les `Entity` ;
- `SimEvent` et état sérialisables ;
- caméra, ralenti et pause n'influencent pas la simulation.

## 10. Travailler sur ce dépôt

Commandes à mettre en place en M0 :

```sh
cargo run -p game                                   # jouer
cargo run -p game -- --act 3 --seed 42              # démarrer à un acte
cargo run -p game -- --replay f.ron --shot out.png  # capture reproductible
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo run -p game -- --view 0 --palette danger --shot out.png   # point de vue fixe, sans fenêtre
PATH=$PWD/.tools/bin:$PATH trunk serve web/index.html           # version web de développement (WebGL2)
cargo run -p sim --example outing -- captures/outing.ron          # replay : ponton, embarquement, sortie en barque
cargo run -p sim --example fishing -- captures/fishing.ron 3 4    # replay : banc, radio, café, pêche (minutes, graine, `boat`)
cargo run -p game -- --replay captures/fishing.ron --from 4000 --shot out.png --shot-tick 4100   # capture sans relire tout le replay
cargo run --release -p music                        # recompose assets/audio (demande ffmpeg)
cargo run --release -p forge -- captures         # refait assets/models, avec des planches de silhouettes
cargo run -p game -- --board sheet --size 2560x880 --shot captures/hero.png --shot-tick 30   # planche du héros (sheet, close, play)
cargo run -p game -- --replay captures/fishing.ron --from 3900 --near 50 --shot out.png --shot-tick 4000   # gros plan du joueur (0 de face, 90 sa gauche, 180 de dos)
cargo run -p sim --example moments -- captures/fishing.ron   # ticks où le joueur change d'activité
cargo run -p game -- --act 3                        # émergence après 10 s, bascule après 30 s
cargo run -p game -- --act 4 --view 10 --shot-tick 480 --shot out.png   # le monstre déjà debout (vues 9 à 12)
cargo run -p sim --example flight -- captures/flight.ron town 1   # replay de l'acte 4 : quay, town ou boat ; affiche le tick des attaques
cargo run -p game -- --replay captures/flight.ron --from 3500 --eye 22,3.6,190,-14,14,172 --shot out.png --shot-tick 3780   # caméra fixe : œil, puis cible
cargo run --release -p game -- --replay captures/flight.ron --from 3300 --pace on --size 2560x1440   # temps des images, toutes les 5 s
cargo run -p sim --example story -- captures/story.ron 1   # replay des actes 1 à 3 ; affiche le tick des moments forts
cargo run -p game -- --touch on --size 1600x720 --shot out.png   # interface d'un téléphone (essayer aussi 1280x720)
WGPU_SETTINGS_PRIO=webgl2 cargo run -p game -- ...  # rendu natif avec les limites de WebGL2
cargo run -p sim --example finale -- captures/finale.ron 1   # replay des actes 5 et 6, jusqu'au générique ; affiche le tick des moments forts
tools/web_check/run.sh dist/web "?view=3" captures/web.png 8     # essai dans Firefox sans fenêtre
web/build.sh                                        # version web finale, WebGPU + WebGL2, dans dist/web
```

Passer par `cargo run`, ou définir `BEVY_ASSET_ROOT` à la racine du dépôt : lancé seul, le binaire ne trouve pas `assets/` et attend sans fin. Points de vue de `--view` : `VIEWS` dans `scene.rs`.

**Publication :** `.github/workflows/pages.yml` construit et publie la version web sur GitHub Pages à chaque push sur `main`. Les versions des outils y sont fixées : les changer en même temps que `Cargo.lock` et `Trunk.toml`.

Toutes les options : `crates/game/src/options.rs`. Sur le web, les mêmes par l'adresse : `?act=3&seed=42`.
Touches d'essai du style (M1) : 1, 2, 3 changent de palette en fondu ; Maj + 1, 2, 3 envoient l'onde.

- **Regarder le résultat.** Pour tout changement visuel, produire une capture et l'examiner. Un test vert ne dit rien du style.
- **Régler par les données.** Durées, palettes, forces, probabilités dans `assets/config/*.ron`, rechargés à chaud.
- **Tester la simulation sans fenêtre :** tension de ligne, probabilités de touche, vagues Rust/WGSL, enchaînement des actes, replays.
- Pas de `unwrap()` en jeu hors initialisation. Pas de nouvelle dépendance sans vérifier sa compatibilité Bevy 0.20 et WASM.
- Code et identifiants en anglais, textes du jeu en français via un fichier de traduction.
- Noter ici toute décision qui change le plan, avec sa raison.

## 11. Décisions

Validé par l'utilisateur le 2026-12-16 :
- Le monstre et la musique sont **générés par code** (`tools/forge`, `tools/music`).
- « Ne pas regarder l'explosion » donne le ton, ce n'est ni une mécanique ni une image à reproduire.

Laissé au choix de l'agent, donc retenu :
- **Vue :** troisième personne, pour montrer un personnage minuscule face au monstre.
- **Fin :** le monstre est repoussé et replonge, il n'est pas tué.
- **Héros :** personne taciturne, ciré sombre, sans nom ni dialogue.
- **Décor :** port imaginaire, sans pays identifiable.
- **Après la fin :** pas de mode libre en phase 1.

Prises pendant M0 et M1 (2026-12-16) :
- **Shaders en WESL**, le format de Bevy 0.20, et non en WGSL simple. Ils sont intégrés au binaire par `render_ink`, pas dans `assets/`.
- **Rendu en deux passes, sans prépasse :** la passe 3D écrit lumière, identifiant, encre, distance et normale dans une seule cible flottante (`packing.wesl`) ; `composite.wesl` dessine ensuite avec la palette. Moins coûteux, et identique en WebGL2. Conséquence : pas de MSAA ni de transparence dans la passe 3D ; le lissage vient de SMAA.
- **`flow` contient des coordonnées de surface en mètres** (traits le long de x), pas une direction : une direction seule ne suffit pas à ancrer les traits sur une forme courbe.
- **Deux binaires web**, car Bevy fixe l'API graphique à la compilation ; `web/choose.html` choisit dans le navigateur. `Trunk.toml` est à la racine, là où trunk le cherche.
- **`tools/forge` et `tools/music`**, ainsi qu'`avian3d`, l'audio et `bevy_asset_loader`, seront ajoutés au jalon qui les utilise.
- **Un replay contient la configuration de la simulation** : modifier `sim.ron` n'invalide pas les anciens.

Mesures de M1 : environ 2,5 ms par image en 1440p sur la RTX 4060 Ti (scène test) ; web 7,6 Mo (WebGL2) et 6,8 Mo (WebGPU) compressés ; 60 images/s dans Firefox en 720p.
À vérifier plus tard : capture de la souris dans le navigateur, rechargement à chaud des `.ron`, GPU intégré, Chrome et Safari, replay identique entre natif et web, cadrage des nuages près du zénith.

Demandé par l'utilisateur le 2026-12-16 : palette Danger en **noir et rose**, à la place de l'orange et violet.

Prises pendant M2 (2026-12-16) :
- **La baie est décrite une seule fois, dans `sim/src/bay.rs`** (terrain, et liste de solides : quais, ponton, immeubles, arbres). Le rendu et la caméra lisent cette description. Mer à y = 0, large vers -Z, ville vers +Z.
- **Collisions du personnage et de la barque faites maison, sans `avian3d` :** des disques contre des emprises au sol avec une hauteur suffisent ici, restent dans `sim`, déterministes et légers pour le web. `avian3d` est reporté aux débris de M6.
- **`SeaFrame` est l'état de la mer à un instant**, calculé par `sim` et transmis tel quel au shader : phases en double précision, donc pas de dérive. Formules dans `sim/src/sea.rs` et `render_ink/src/waves.wesl`, à modifier ensemble ; le test de `game/src/ground.rs` les compare sur la carte graphique (il est ignoré, avec un message, s'il n'y en a pas). Ondes de choc et niveau de la mer sont prêts pour les actes 2 et 4, mais rien ne les déclenche encore.
- **On ne marche pas dans l'eau profonde** : bords et pentes raides arrêtent le pas, pas de nage. On descend de la barque seulement là où l'on peut se tenir debout.
- **Barque à 4 places** (`SEATS`) ; la place 0 pilote. Sans pilote, la barque reste amarrée où on l'a laissée.
- **Soleil à l'ouest-nord-ouest**, pour éclairer la façade de la ville vue de l'eau.
- Pas encore d'indication à l'écran (« E pour embarquer ») : l'interface et le fichier de traduction arrivent avec M3.

Mesures de M2 : 2 à 3,3 ms par image en 1440p sur la RTX 4060 Ti ; web 7,6 Mo (WebGL2) et 6,9 Mo (WebGPU) compressés ; 60 images/s dans Firefox en 720p. Écart entre la coque et l'eau : 2,2 cm au plus à l'amarrage.

Prises pendant M3 (2026-12-17) :
- **Le passage à l'acte 2 n'est pas encore déclenché** (3 prises et 4 min, ou 8 min) : il n'y aurait rien à montrer avant M5.
- **Ferrer, mouliner et lancer sont le même bouton** (clic gauche) : un appui bref ferre, un appui tenu mouline. Se déplacer suffit pour se lever du banc.
- **Les bancs de poissons sont simulés** (`Shoals`) ; ombres, ronds et mouettes les montrent. Deux bancs suivent la lueur (`sim::glow`), une tache claire qui respire sous la surface et erre dans la baie : c'est le leurre du monstre, jamais expliqué. Les deux espèces brûlées n'apparaissent qu'après quelques prises, plus souvent près d'elle.
- **Aucun combat sans fin :** un poisson épuisé contourne les obstacles, puis est hissé s'il reste bloqué.
- **Le thème calme est décrit en degrés de gamme** (`tools/music/src/theme.rs`), pour être repris en mineur à M5. 3 pistes de 80 s ; la radio du ponton le remplace à proximité. Fichiers `.ogg` versionnés : la CI ne lance pas `music`.
- **Volumes et panoramique calculés par le jeu** (`audio.rs`), sans module spatial. Le retard des sons lointains viendra avec le monstre.
- **Interface dans les 4 couleurs de la palette**, police Cantarell réduite aux caractères français. Textes dans `assets/text/fr.ron`, réglages dans `config/ui.ron` (jauge de tension, aides) et `config/audio.ron`.
- **Les replays antérieurs à M3 ne se lisent plus** (configuration et état changés).

Mesures de M3 : 4 ms par image en 1440p sur la RTX 4060 Ti, simulation comprise ; `assets/` pèse 3 Mo. Un pêcheur parfait prend environ 12 poissons en 10 min. Version web non construite ni essayée localement.

Après le premier essai de l'utilisateur (2026-12-17) :
- **Pendant la pêche, l'eau n'a aucune tache sombre** (`shelter.w` de la mer), seulement des reflets clairs : ce qui est sombre dans l'eau est un poisson. Les taches reviennent dès l'acte 2. À l'écran, dire « les poissons », jamais « les ombres noires ».
- **Rien ne mord sans banc à moins de 12 m du bouchon.** Un banc à portée vient vers l'appât ; ailleurs, un message le dit. Un cercle montre où tombera le bouchon, et la caméra se dégage pendant la visée.
- **Prise en main du combat :** 3 s sans risque après le ferrage, puis 1,6 s d'alerte « Relâcher ! » avant la casse ; les 3 premiers poissons tirent moins fort (`ease`). Garder le bouton enfoncé casse encore environ une fois sur deux ensuite.
- La canne au repos est tenue en main, sur l'épaule. Les tours du fond ont des fondations jusque sous la pente.
- **Bouger l'appât (clic droit) est utile, pas obligatoire :** ça mord de toute façon, plus vite si on l'anime (`tug_gain`). Le rappel revient à chaque attente dès que l'appât reste immobile.

Prises pendant M4 (2026-12-17) :
- **Le monstre vit dans `sim/src/creature.rs`** : corps, quatre appuis qui ne glissent pas, humeur (attente, cri, marche). Les membres sont posés par le jeu (`game/src/creature.rs`), os par os, par IK. En attendant le metteur en scène de M6, il fait une ronde derrière la digue.
- **Il n'existe qu'à partir de l'acte 3**, en commençant la partie à cet acte. L'émergence et le passage depuis l'acte 1 sont pour M5.
- **Modèle chargé avant le début de la partie**, pour que rien ne coupe l'enchaînement de M5.
- **Chair en champs de distance, basalte, bois, dents et épave en polygones** : les arêtes franches donnent les traits. Un modèle d'artiste doit garder les noms d'os de `forge/src/rig.rs`, les noms de matériaux (`hide`, `basalt`, `horn`, `glow`, `wreck`), des os sans rotation au repos, et l'attribut `_FLOW`.
- **Il échappe à la brume** (`InkMaterial::looming`) : chair noire, arêtes claires, et seuls ses pieds s'effacent au loin. Avec la brume normale, il prenait la couleur des nuages. `shine` fait briller une surface par elle-même.
- **Seules les mains lèvent des vagues** ; la mer en retient 8 (`MAX_SHOCKS`) au lieu de 4, pour qu'aucune ne disparaisse à vue.
- **Sons lointains en retard** (343 m/s) : les pas, dans `audio.rs` (plus le cri : en retard sur la gueule, l'utilisateur y voyait un défaut). La secousse de la caméra arrive avant le son du pas.
- **Les replays antérieurs à M4 ne se lisent plus** (configuration et état changés).

Mesures de M4 : 2,5 à 4 ms par image en 1440p sur la RTX 4060 Ti ; modèle de 3,1 Mo (2 Mo compressé), 99 000 triangles, 50 os ; image identique au pixel près avec les limites de WebGL2. Version web de M4 non construite ni essayée.
Version web de M4, mesurée ensuite dans Firefox sans fenêtre en 720p : 52 images/s (WebGPU) et 61 (WebGL2) ; 8,5 et 9,2 Mo de wasm compressé.

Prises pendant M5 (2026-12-17) :
- **L'histoire est dans `sim/src/story.rs`**, durées dans `sim.ron` (`story`). L'acte 2 attend la fin d'un combat ; l'acte 3 ne finit pas avant M6, le monstre fait sa ronde en attendant.
- **La ligne se tend si elle est à l'eau, sinon l'émergence a lieu quand même** : on peut être en barque ou en promenade.
- **La lueur grossit, passe devant le ponton et part au large**, là où le monstre se lèvera ; les bancs la suivent. C'est le seul indice du leurre. Elle éclaire par elle-même, sinon la brume l'effaçait.
- **Le fondu vers le rose part avec le cri** et dure `drop_after` (5,6 s), pour finir sur le premier temps de la basse (`Unleashed`) : le monstre se lève dans les couleurs des présages.
- **Les lances sont tirées sur la grille musicale** (`sim::BPM` = 108, mesures 2 à 6) et ne font que traverser le ciel ; elles frapperont à M6. Leur bruit arrive en retard, sur la double croche suivante.
- **Les pistes du danger sont calées sur le tick de la bascule**, et recalées si elles dérivent de plus de 0,15 s. Au-delà de la fin d'un replay, la simulation s'arrête et la musique bégaie : c'est normal.
- **La vague de l'émergence passe par-dessus le ponton** sans emporter le personnage ; les conséquences sont pour M6.
- **Aucune indication à l'écran pendant l'émergence.**
- **`--act 3` commence à l'émergence** ; le monstre déjà debout est à `--act 4`.
- **Les replays antérieurs à M5 ne se lisent plus.**

Mesures de M5 : 2,3 à 3,1 ms par image en 1440p sur la RTX 4060 Ti à l'acte 1, 3 à 5,5 ms pendant l'acte 3 ; aucun à-coup à l'apparition ni à la bascule ; `assets/audio` pèse 6,8 Mo. Le rendu avec les limites de WebGL2 a été regardé en natif ; version web non construite ni essayée.

Après le premier essai de M5 par l'utilisateur (2026-12-17) :
- **Fondu à la place de l'onde.** Les nuages se fondent aussi : le dessin d'orage transparaît peu à peu sous celui du beau temps (`composite.wesl`). L'onde reste dans `render_ink`, pour les essais seulement (Maj + 1, 2, 3).
- **Musique de danger recomposée**, la première était trop joyeuse : pédale de ré grave, seconde mineure et triton, aucune tierce majeure appuyée. La mélodie de la pêche y est deux fois plus lente et deux octaves plus bas, aux cuivres. Garder du grondement au-dessus de 250 Hz, sinon rien ne reste sur de petites enceintes.
- **Pas du personnage presque inaudibles** : un frottement sourd, sans hauteur ni clic.

Prises pour le nouveau héros (2026-12-17) :
- **Chaque pièce a son matériau, nommé `matière:pièce`, et son propre contour** : c'est ce qui dessine les coutures et les rabats. Mieux que du relief, trop fin pour le maillage.
- **`game/src/angler.rs` pose le corps à partir d'intentions** (bassin, poignets, chevilles, direction des doigts), os par os, par IK. `rigged.rs` charge les deux modèles.
- **Le manteau a six pans** ; assis, ceux de derrière se froncent au lieu de traverser le siège.
- **Visage toujours dans l'ombre de la capuche**, col roulé jusqu'au menton.
- **`game/src/figure.rs` décide des gestes** à partir de l'état de la simulation : marche et course (les pieds ne glissent pas, un test le vérifie), assis, lancer, moulinet, combat, ligne bloquée, café, barre, prise. Chaque main a une tâche (`Task`) et passe de l'une à l'autre en fondu. La canne est placée d'abord (`tackle.rs`), les mains vont la chercher : garder les poignées à portée de bras, sinon elles la lâchent.
- **Réactions sobres :** le regard suit le bouchon, les oiseaux qui partent, puis le monstre ; appuis élargis quand la vague passe sur le ponton ou que la ligne tire. Aucun geste de panique.
- **Les pans du manteau suivent la cuisse depuis la hanche**, pas depuis leur attache, sinon le genou passe à travers. Vent et retard du tissu : `Posture::cloth`.
- 77 000 triangles et 33 os : à alléger encore avant la coop à 4.

Prises pendant M6 (2026-12-17) :
- **Tout est dans `sim/src/havoc.rs`** : metteur en scène (`direct`), immeubles (`crumble`), dégâts et reprises (`harm`). Réglages dans `sim.ron` (`havoc`). L'acte 4 commence seul, après les lances dans le ciel.
- **Pas d'`avian3d` :** rochers en trajectoire balistique et effondrements calculés par `sim`, donc déterministes et légers. Une ruine laisse toujours un passage ; `Building::settle` modifie la baie, dans `sim` et dans le jeu.
- **Chaque attaque est annoncée :** ligne claire bordée d'encre avant une lance, fissures puis ombre hachurée avant un mur, tache qui grandit sous un rocher, main levée avant une vague. Lances calées sur la musique, jamais au détriment du délai d'annonce (`warning`).
- **Reprise par joueur, sans retour en arrière du monde** (nécessaire pour la coop) : rideau d'encre, 1,3 s, puis retour au dernier endroit sûr, avec un répit.
- **S'arrêter, c'est s'accrocher :** à pied, une vague n'emporte que celui qui court. En barque, la prendre de face. Les ondes de choc meurent près du rivage (`shore`, en Rust et en WGSL).
- **Le phare s'allume et tourne** à l'acte 4 : c'est le but. Y arriver déclenche l'acte 5, vide jusqu'à M7.
- **`game/src/ruin.rs` dessine le reste.** Fumée et poussière : formes bosselées qui partagent un identifiant de contour par nuage, sans transparence, jamais sur la caméra. Les tours du fond tombent pour l'image seulement.
- **Les replays antérieurs à M6 ne se lisent plus.**

Mesures de M6 : en 1440p sur la RTX 4060 Ti, 3 à 6,4 ms par image en moyenne, 10,4 ms au pire moment ; image identique au pixel près avec les limites de WebGL2. Survivant simulé attentif : environ 3 min à pied, 1 min en barque, 0 ou 1 chute. Version web non construite ni essayée.

Prises pendant M7 (2026-12-17) :
- **Tout est dans `sim/src/riposte.rs`** ; réglages dans `sim.ron` (`riposte`). Le jeu dessine treuils et câbles (`winch.rs`) et les explosions (`blast.rs`).
- **Le treuil est le combat de pêche à l'envers :** maintenir pour enrouler, relâcher quand elle tire, sinon le câble casse. Les rôles s'échangent ; ne jamais l'expliquer par du texte.
- **Trois treuils, dans l'ordre :** pied du phare, digue près de la terre, quai près des cuves. Un losange clignote au-dessus du suivant. Chaque câble amène la bête plus près du dépôt, là où rien ne gêne. Câble laissé seul : il glisse, sans casser.
- **Filaments coupés** (premier sur la liste du §8) : à l'acte 5, les lances visent le treuil occupé et suffisent à faire lâcher prise.
- **Les explosions attendent que tous les joueurs soient sur la digue**, puis tombent sur la musique : une cuve par temps, puis tout d'un coup.
- **Plan final :** la caméra passe devant le héros, qui reste aux commandes ; il ne se retourne pas. Elle n'agit pas sur la simulation.
- **Elle replonge, elle ne meurt pas.** La lueur quitte la baie pendant le générique.
- **Après la fin :** couleurs des présages, thème calme, puis rideau d'encre sur le titre. Rien ne relance la partie : c'est pour M8.
- **Dans `fr.ron`, une liste de longueur fixe s'écrit entre parenthèses.** Un fichier illisible fait attendre le jeu sans fin, avec une erreur dans le journal.
- **Les replays antérieurs à M7 ne se lisent plus.**

Après un essai de l'utilisateur (2026-12-17) :
- **Caméra centrée derrière le héros**, jamais décalée sur le côté (inconfort, nausée). Elle tourne autour du haut de son corps (`EYE_HEIGHT`), pour le montrer en entier, la tête sous l'horizon ; plus haut, il sortait par le bas de l'image. Elle monte quand il pêche (`AIM_HEIGHT`), pour dégager le bouchon.
- **La molette règle la distance**, à pied et en barque : `zoom` dans `controls.ron`, `--zoom` pour les captures.
- **Tourner ne ralentit plus :** vitesse et direction sont adoucies séparément, dans `sim` (`steer`) et dans l'animation (`follow`). Interpoler le vecteur faisait passer la vitesse par zéro. Les replays d'avant se lisent, mais peuvent diverger : les refaire.
- **Aucun bruit fixé à l'écran ne doit décider de ce qui est dessiné**, ni aucune grande plaque : l'utilisateur y voit un pare-brise sale. Dans `composite.wesl`, la brume dépend de la vraie distance à l'œil et passe d'un plan à l'autre par petites touches (trame, ou trait par trait) ; les levées de plume (`lifts`) sont ancrées au décor ; les joints trop serrés (planches) s'effacent peu à peu (`crowding`).
- **Défaut connu, antérieur à ces changements :** à l'acte 5, avec environ une graine sur trois, une main de la bête s'enfonce de quelques mètres dans le quai (`FIXME` dans `sim/tests/riposte.rs`).

Mesures de M7 : en 1440p sur la RTX 4060 Ti, 3,2 à 5,2 ms par image en moyenne, 9,3 ms au pire moment ; image identique au pixel près avec les limites de WebGL2. Tireur simulé : acte 5 en 3 min 30 à 5 min 45 depuis le phare, puis environ 1 min 20 jusqu'au générique. Version web de M7 non construite ni essayée.

Prises pour les téléphones (2026-12-17) :
- **Ne jamais passer `--all-features` à `wasm-opt` :** il écrit alors des « compact imports », que Firefox lit mais pas Chromium ; le jeu restait sur « Chargement… » dans Chrome et Brave, ordinateur compris. `web/index.html` liste les fonctions que rustc utilise, et `web/build.sh` fait lire chaque module par Node (même moteur que Chromium) avant publication. Un essai dans Firefox seul ne suffit pas.
- **WebGL2 par défaut sur téléphone** (`choose.html`) ; `?api=webgpu` force l'autre.
- **La page ajoute `?touch=on`** si le doigt est le pointeur principal : textes plus grands (`touch_scale`), messages en haut, boutons. Un doigt posé active les contrôles de toute façon.
- **Vue horizontale :** les navigateurs ne l'imposent qu'en plein écran, après un toucher. Debout, un message le demande et le jeu se met en pause ; sur iPhone, il faut tourner le téléphone soi-même.
- **Image limitée à 720 lignes sur téléphone**, agrandie par la page (`fit`) : `#screen` est plus petit, puis mis à l'échelle.
- Une erreur fatale s'affiche à l'écran, et le son s'arrête quand la page est cachée.
- **Le mode mobile de Firefox sur ordinateur** simule `devicePixelRatio` mais pas `devicePixelContentBoxSize` : les doigts tombaient à côté des boutons. `web/index.html` retire cette mesure en mode tactile ; winit calcule alors la taille lui-même, comme dans Safari.
- **Cache du navigateur :** GitHub Pages fait garder les fichiers 10 min. Le `.js` et le `.wasm` ont une empreinte dans leur nom ; `web/build.sh` en ajoute une (`?v=`) aux adresses de `assets/`, pour qu'un nouveau jeu ne lise jamais d'anciens réglages.

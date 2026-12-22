<img src="crates/app/assets/logo.png" width="96" align="right" alt="Logo LMUEditor">

# LMUEditor

Éditeur de livrées Le Mans Ultimate, relié à Claude par MCP : on ouvre le template PSD d'une
voiture, on désigne une pièce ou un point (clic, épingle), et on construit la livrée en calques
(aplats sur des pièces, logos, textes), à la main ou en le demandant à Claude. L'export écrit
`customskin.tga` et `customskin_region.tga` pour le jeu.

LMUEditor ne modifie jamais le PSD. Dans le dossier du jeu, il n'écrit que la livrée active de
`UserData\Liveries`, quand on clique « Envoyer au jeu ».

## Compiler et lancer

```powershell
cargo build --release
C:\Users\didry\.cargo-target\lmueditor\release\LMUEditor.exe
```

Le dossier de compilation est hors de OneDrive (`.cargo/config.toml`). Au premier lancement,
« Dossiers du jeu et des livrées » (menu « Fichier ») indique le dossier des templates (`Support\LiveryTemplates`
du jeu ou une copie) et celui des livrées (`UserData\Liveries`, seulement mémorisé en v0).

L'accueil liste « Mes livrées ». « Nouvelle livrée » demande un nom et une voiture, puis range
la livrée dans son propre dossier ; le menu « … » d'une carte (ou un clic droit) la renomme, la
duplique, ouvre son dossier ou l'envoie à la corbeille. « Templates » ouvre un template seul.

```text
<Mes livrées>\BMW M4 LMGT3\Raccoon Racing Club\
    livree.json            le projet : voiture, template, calques, épingles, calques masqués
    customskin.tga         la livrée exportée, telle que le jeu la lit
    customskin_region.tga  sa carte des matières
    apercu.png             la vignette de l'accueil
    discussion.json        la discussion avec Claude (onglet « Claude »)
    sources\               logos, polices, scripts, et l'image de base (base.tga)
```

### Envoyer une livrée à un ami

« Envoyer à un ami… » (menu « … » d'une carte de l'accueil, ou menu « Fichier » d'une livrée
ouverte) met toute la livrée dans un seul fichier `.zip` : le projet, ses calques, l'image de
base, les logos et les dessins. La livrée exportée (`customskin.tga`, environ 50 Mo à 4096 ×
4096) n'y est pas : l'ami la refait d'un clic sur « Exporter ». Un logo pris ailleurs sur le disque y est
ajouté (`sources\partage\`), comme une police qui n'est pas l'une des polices habituelles de
Windows (`sources\polices\`) : l'ami n'a pas besoin des mêmes fichiers. Le template PSD n'y est
pas (c'est celui du jeu, l'ami l'a), ni la discussion avec Claude. Le message de fin cite les
fichiers que la livrée utilise mais qui sont introuvables.

L'ami clique « Ouvrir une livrée reçue » sur son accueil et choisit le fichier : la livrée
rejoint ses livrées (sous `<voiture>\<nom>`, `<nom> (2)` si le nom est pris), avec son template
retrouvé dans son dossier des templates, et s'ouvre. Il la renvoie de la même façon une fois
modifiée.

### Reprendre une livrée du jeu

« Importer du jeu » (accueil) liste les livrées du dossier `UserData\Liveries` du jeu et de ses
sous-dossiers (la livrée active `customskin.tga`, celles rangées dans `ancienne_livree\`, tout
TGA ou PNG qui s'y trouve), avec leur date et la présence de leur carte des matières. On en
choisit une, on lui donne un nom et sa voiture, et elle devient une livrée de la bibliothèque : l'image et sa carte des matières sont
copiées dans `sources\base.tga` et `sources\base_region.tga`, les fichiers du jeu ne sont pas
touchés. Case cochée, elle est aussitôt découpée en calques (ci-dessous).

Le fichier ne dit pas pour quelle voiture il est fait : LMUEditor la reconnaît d'après l'image
et la présélectionne (à vérifier). Une livrée n'est peinte que sur les pièces de sa voiture, le
reste est noir : cette répartition, réduite à une grille de 64 × 64, est comparée à celle des
pièces de chaque template (gardée dans le cache dès qu'un template a été ouvert une fois), ou
à défaut à la miniature que Photoshop garde dans le PSD. Si deux voitures différentes se
ressemblent trop, ou si l'image est peinte partout, rien n'est présélectionné.

**Découper en calques** (onglet « Livrée », sous l'image de base) refait l'image de base en
calques modifiables :

- la couleur qui couvre le plus la voiture devient la couleur de base (aplat de toutes les
  pièces), chaque pièce d'une autre couleur un aplat à elle ;
- ce qui se détache de la couleur de sa pièce (logos, numéros, lettrages, bandes) devient un
  calque image découpé dans la livrée, à sa place exacte et à sa taille (fichiers
  `sources\elements\element-001.png`…), limité à sa pièce. Les marques à moins de 6 px l'une
  de l'autre restent ensemble (les lettres d'un mot) ; une pièce sans couleur dominante
  (dégradé, photo, camouflage) est gardée entière en une image ; les points isolés de moins de
  4 px sont laissés à la couleur de la pièce ;
- une bande, un rectangle ou un disque d'une seule couleur devient une **zone** (rectangulaire
  ou ronde) à étirer et recolorer, pas une image ; sans carte des matières, c'est de la
  peinture ;
- un élément présent des deux côtés de la voiture (le même logo sur les deux portières) devient
  un seul calque avec sa **copie en miroir** : la modifier change les deux côtés ;
- ce que le template dessine par-dessus (ses stickers affichés, à partir d'environ 10 %
  d'opacité) n'est pas repris : le template le redessine ;
- avec une carte des matières, chaque aplat et chaque élément reprend sa matière (sticker,
  carbone, chrome…), sinon les éléments sont des stickers.

Les calques se placent sous ceux qui existaient déjà, puis l'image de base est retirée (le
fichier reste dans `sources`) : les calques seuls redonnent la même texture, au pixel près hors
des points isolés (le message de fin indique la part redonnée à l'identique). Un seul `Ctrl+Z`
annule le découpage : les calques ajoutés repartent et l'image de base revient.

### Éditer une livrée

L'écran d'une livrée : à gauche les onglets « Livrée » (ses calques), « Template » (les calques
du PSD), « Épingles » et « Claude » ; au centre la texture ; à droite l'inspecteur, qui ne montre
que la sélection : les réglages du calque sélectionné, ou la pièce cliquée avec « Peindre cette
pièce » et « Retirer le carbone ». Ce qui est sous le curseur (pièce, matière, couleur, calques
du template) s'affiche dans la barre du bas, comme le mode d'emploi de l'outil en main. En
haut, la barre de menus : « Fichier » (mes livrées, ouvrir un template, enregistrer, exporter,
envoyer au jeu, dossier de la livrée, dossiers du jeu), « Édition » (annuler, rétablir,
historique, désélectionner), « Calque » (tout ce qui s'ajoute : aplat, zone, bande, liseré, image,
texte, gomme à carbone ; dupliquer ou supprimer le calque sélectionné), « Affichage » (livrée, matières,
contours des pièces, maillage, épingles ; touches L, M, P, W, E) et « Aide » ; puis le nom de la
livrée (un point quand elle a des modifications non enregistrées), annuler / rétablir /
historique, le zoom et « Envoyer au jeu ». Les icônes sont celles de Phosphor (licence MIT),
embarquées dans l'exécutable.

Dans l'onglet « Livrée », « Ajouter » propose :

- **Image de base** (facultative) : un `customskin.tga` existant ou le rendu d'un script, copié
  dans `sources\base.tga` ; un script qui réécrit ce fichier met l'écran à jour tout seul. À
  l'import, les stickers du template absents de l'image (ceux que son script avait retirés ou
  recolorés) sont masqués, et restent réactivables dans l'onglet « Template ».
- **Aplat** : la pièce sélectionnée (ou toutes les pièces : la couleur de base) d'une couleur,
  ou seulement une **partie** de la pièce quand le profil de la voiture la nomme (le toit de la
  BMW, qui partage sa pièce avec le flanc gauche ; pare-soleil, capot, toit de la Corvette).
- **Zone rectangulaire, zone ronde** : un rectangle ou une ellipse de couleur, à placer,
  tourner et étirer (poignées des côtés), limité à une pièce.
- **Bande** : une bande sur l'axe de la voiture, avec un liseré de chaque côté (la bande
  centrale du skill : blanc, écart, rouge), à étirer et recolorer.
- **Liseré de bord** : des bandes de couleur le long des bords de la pièce choisie, du bord
  vers l'intérieur (par exemple 6 px de gris puis 8 px de rouge), autour de tous ses bords, de
  son contour seulement ou de ses ouvertures seulement (vitres, prises d'air, feux). Il est
  calculé au pixel près à partir du vrai bord de la pièce (distance exacte de chaque pixel au
  bord) : même largeur partout, sans trou, sans jonction, avec des courbes propres. Claude en
  pose avec `add_layer` (type `border`, `bands`, `edges`, `area` pour une seule ouverture).
- **Tracé** : une ligne lisse et antialiasée par des points (une bande qui traverse une pièce,
  une courbe), d'une épaisseur donnée, en une couleur ou en plusieurs à parts égales sur sa
  longueur (un tricolore en un seul calque), limitée à sa pièce : un tracé posé à cheval sur le
  bord d'une pièce s'arrête net sur ce bord. Sur la fiche d'une pièce, « Tracer le bord » en pose
  un qui fait le tour de la pièce, juste à l'intérieur ; Claude en dessine avec `add_layer`
  (type `path`) et `piece_edge`, qui donne les points du bord d'une pièce entre deux endroits.
- **Dessin** : ce que peignent les outils de dessin (voir ci-dessous), une image de
  `sources\dessins\` posée pixel pour pixel sur la texture.
- **Image** : un logo (SVG, PNG, JPEG, TGA ; un SVG est redessiné à la taille du calque, net à
  toutes les tailles), copié dans `sources\`, posé au point le plus dégagé de
  la pièce sélectionnée et limité à cette pièce. Options : retirer son fond uni, le recolorer
  d'une seule couleur, un contour (le bord blanc d'un autocollant), une ombre.
- **Texte** : une police Windows (Arial Black, Impact, Bahnschrift…), sa taille, sa couleur,
  un contour et une ombre. « Courbe » le pose sur un arc (la flèche en pixels, toujours aussi
  long que le texte) ; « Suivre un tracé » le pose le long d'un calque Tracé (une arche de roue,
  un bord de carrosserie suivi avec `piece_edge`), dont les points se glissent ensuite dans la
  vue, « Écart » l'éloignant de la ligne.

**Incliner, mettre en perspective, déformer** (zone, image, texte) : dans « Position »,
« Inclinaison » penche le calque comme une italique (ou le fait monter), « Perspective » le
resserre d'un côté comme une surface vue de biais, et « Coins › Déplacer » affiche ses quatre
coins dans la vue pour les glisser un par un. Les réglages s'additionnent ; la flèche à côté
remet le calque droit. La copie en miroir suit la déformation.

**Générer une livrée** (menu « Calque », ou « Pour commencer » sur une livrée vide) : on choisit
jusqu'à trois couleurs (base, deuxième, accent ; celles laissées sur « auto » sont choisies pour
aller avec les autres, « Couleurs au hasard » en tire trois qui vont ensemble, « Palette » prend
celles d'une palette) et un style : bandes au centre de la voiture, éclats en diagonale, deux
tons, dégradé, motif (chevrons, damier, rayures, camouflage, points), classique, ou un style
différent par variante. Le générateur compose quatre variantes en calques ordinaires (aplats,
zones, liserés), toutes modifiables ensuite. C'est un algorithme de l'appli, sans IA ni
connexion : il repère les flancs (les plus grandes pièces qui ont un reflet) et les pièces sur
l'axe (capot, toit, coffre), dessine sur un flanc et laisse la copie en miroir faire l'autre
côté. Les variantes arrivent comme **concepts** : une seule affichée à la fois, la barre
« Concepts » en haut de la vue passe de l'une à l'autre, « Garder celui-ci » garde la bonne.
« Autres variantes » remplace celles qui n'ont pas été gardées ; un `Ctrl+Z` retire tout. Elles se
placent au-dessus de la couleur de base de la livrée et sous tous ses autres calques.

**Palettes** (panneau de droite, rien de sélectionné) : les couleurs d'une équipe ou d'un
sponsor, gardées pour toutes les livrées dans `palettes.json`, à côté des logos. « + » en crée
une avec les couleurs de la livrée ouverte ; un clic sur une couleur la prend pour dessiner, le
« + » en bout de ligne y ajoute la couleur courante, un clic droit nomme une couleur ou la
retire. Le bouton nuancier à côté de chaque couleur (inspecteur, outils de dessin) propose toutes
les palettes. Claude les lit (`list_palettes`) et en enregistre (`save_palette`).

**Outils de dessin** (la barre à gauche de la texture, livrée ouverte) : on peint soi-même sur
la texture, le maillage (`W`) affiché ou non. Chaque outil porte son nom sous son icône, ils
sont rangés par groupes (sélection, peinture, zones, formes, notes), et `Échap` ramène à l'outil
de sélection. Une livrée vide propose par où commencer (couleur de base, logo, livrée existante) ;
« Aide › Raccourcis » ouvre une prise en main en cinq étapes. Un clic droit sur un calque le
duplique, le supprime ou le range dans un dossier.

| Outil | Touche | Ce qu'il fait |
| --- | --- | --- |
| Sélection | `V` | comme avant : choisir une pièce ou un calque, déplacer la vue, poignées |
| Crayon | `N` | des pixels entiers, sans adoucissement (taille 1 = un pixel) |
| Pinceau | `B` | un trait rond aux bords adoucis ; un trait ne fonce pas là où il repasse |
| Gomme | `X` | efface sur le calque de dessin sélectionné |
| Pot de peinture | `G` | remplit d'un clic : **dans les lignes** du maillage (sans les peindre), **lignes comprises** (la zone et les lignes qui l'entourent), **même couleur** (avec une tolérance) ou **pièce entière** |
| Pipette | `I` | prend la couleur d'un pixel (`Alt` + clic avec les autres outils) |
| Annoter pour Claude | `A` | des traits droits, comme à la règle (main levée en option), pour montrer quelque chose au Claude intégré : « un liseré le long de mon trait », « le logo ici ». Ils sont gardés avec la livrée, jamais exportés ; Claude les lit (`list_annotations`, leurs points servent tels quels à un tracé), les voit (`render_region`, overlay `annotations`) et peut les retirer (`remove_annotations`) |

| Lasso | `Q` | sélectionne une zone tracée à la main |
| Baguette magique | `J` | sélectionne d'un clic une face du maillage, une couleur ou une pièce |
| Plume | `C` | lignes et formes point par point : un clic par point, un clic sur le premier pour fermer, double-clic ou `Entrée` pour finir, `Retour arrière` retire le dernier, `Échap` annule ; « Remplir » en fait une forme pleine, « Courbe » la lisse |

**Sélection** : `Maj` ajoute à la sélection, `Alt` en retire, `Échap` la retire. La peinture,
le pot de peinture et la gomme restent dedans ; la barre du haut la remplit de la couleur, l'efface
du calque de dessin sélectionné, ou en fait un calque à part (« Copier en calque » : ce que la
texture montre là). Claude remplit « ta sélection » avec `draw` (forme `selection`).

**Formes et tracés modifiables** : avec la sélection, les points du tracé ou de la forme
sélectionnés se déplacent à la souris ; un double-clic (ou `Alt` + clic) sur un trait ajoute un
point, un clic droit sur un point le retire. Dans l'inspecteur, « Remplissage » remplit
l'intérieur, une épaisseur de 0 retire le trait. Claude dessine les mêmes formes (`fill` d'un
calque `path`).

**Historique** (bouton à côté de Annuler / Rétablir) : chaque modification nommée (« Ajout :
logo », « Déplacement : 87 »...) ; un clic sur une étape y revient. La livrée s'**enregistre toute
seule** 30 secondes après une modification, quand rien n'est en cours : une coupure ne perd presque
rien.

La barre du haut règle la couleur (avec celles de la livrée en un clic), la taille (`[` et `]`),
l'opacité, la limite du pot de peinture, « Règle » (le crayon et le pinceau tracent des traits
droits, `Maj` par pas de 15°) et « Rester dans la pièce » : le trait ne déborde pas
sur les pièces voisines de la texture, qui sont ailleurs sur la voiture. `Maj` + clic trace une
ligne droite depuis le dernier point ; la molette zoome, `Espace` + glisser ou le clic molette
déplacent la vue. Ce qui est peint va dans le calque de dessin sélectionné, sinon dans un
nouveau calque « Dessin » ; chaque trait s'annule avec `Ctrl+Z`.

**Bibliothèque de logos** (onglet « Logos ») : tes logos rangés une fois pour toutes tes
livrées, dans `%USERPROFILE%\LMUEditor\Logos` (un sous-dossier = une catégorie : Sponsors,
Constructeurs, Drapeaux…). « Ajouter » ou un glisser-déposer sur l'onglet les y copie, une
catégorie se crée avec le bouton dossier ; vignettes sur damier (les logos blancs se voient),
recherche sans accents, double-clic pour poser le logo sur la pièce sélectionnée (il est copié
dans la livrée), clic droit pour le supprimer. Sur un calque image, le bouton à côté du fichier
l'ajoute à la bibliothèque (un logo extrait d'une livrée importée, par exemple). Le Claude
intégré s'en sert aussi : `list_logos`, `view_logos` (il voit les logos pour choisir la bonne
version), `save_logo` (range une image que tu lui joins) et `add_layer` avec `logo` : son nom.

**Dégradé** (inspecteur, sous l'opacité, pour tout calque) : les couleurs du calque deviennent
un dégradé linéaire (avec un angle) ou radial, sur autant de couleurs que voulu, chacune avec son
opacité : un fondu vers le transparent se fait en mettant la dernière à 0 %. La forme du calque
reste (un texte, un tracé, un liseré en dégradé), et un léger tramage évite les bandes en jeu.

**Motif** (inspecteur, pour tout calque) : les couleurs du calque deviennent un motif dans sa
forme : rayures, damier, chevrons, trame de points ou camouflage, avec sa taille, son angle, son
épaisseur et ses couleurs (chacune avec son opacité : 0 % laisse voir le dessous entre les
motifs). « Fondu » amincit les rayures ou les points d'un bord à l'autre du calque : le fondu
tramé des livrées de course. Le camouflage prend autant de teintes que voulu, « Autre tirage »
change ses taches. Les bords sont adoucis.

**Fusion** : comment le calque se mélange au dessous, comme dans Photoshop : Produit (ombre,
salissure, le blanc ne change rien), Écran (reflet, lueur), Superposition (une texture qui garde
les couleurs), Obscurcir, Éclaircir. L'export en tient compte.

**Aligner** : déplacé à la souris, un logo, un texte ou une zone s'aimante au centre et aux bords
de sa pièce, à l'axe de la voiture et aux centres et bords des autres calques ; une ligne rose
montre où (`Alt` pour le placer librement). Dans l'inspecteur, « Aligner » le centre dans sa pièce
de gauche à droite (↔), de haut en bas (↕) ou le met sur l'axe.

Claude a les mêmes réglages (`pattern`, `blend`).

**Limiter au calque du dessous** (masque d'écrêtage) : le calque n'apparaît que là où le calque
juste en dessous dessine, comme dans Photoshop : une rayure, un motif ou un dégradé dans une bande,
un logo coupé à une zone. Une petite flèche le signale dans la liste. Claude a les mêmes réglages
(`gradient`, `clip_below` de `add_layer` et `update_layer`).

**Taille maximale** (bouton à côté de la largeur, de la taille ou des dimensions) : le calque
prend la plus grande taille que sa pièce permet autour de sa position, avec 12 px de marge
(6 px semblaient toucher le bord dans le jeu, d'après le skill), son contour compris, sans passer
sous un sticker ou une forme du template. Il bouge le moins possible : un logo de la portière
grandit sur la portière, pas sur le toit qui partage sa pièce. Un calque qui déborde rétrécit.

**Copie en miroir** (inspecteur, « Autre côté ») : le calque est aussi dessiné de l'autre côté
de la voiture, et la copie suit chaque modification. Un aplat ou une zone est reflété sur la
pièce symétrique ; un logo ou un texte reste lisible : retourné (180° moins son angle) sur
l'autre flanc, identique sur une pièce qui fait le tour de la voiture ou qui est sur l'axe (nez,
pare-chocs, capot, toit), comme les logos du côté droit de la livrée BMW du skill. « Sens »
force l'un ou l'autre ; « Séparer la copie » en fait un calque à part, à retoucher à la main.

**Actions toutes prêtes** (menu « Actions », livrée ouverte) : ce qu'on refait souvent, en un
clic, par de simples règles (sans Claude, hors ligne, instantané) ; chacune s'annule d'un
seul `Ctrl+Z` (`crates/core/src/actions.rs`).

- **Changer une couleur partout** : une couleur de la livrée en devient une autre dans tous
  les calques (aplats, zones, liserés, tracés, textes, contours, ombres, dégradés, motifs).
  « Couleurs proches » change aussi les nuances voisines en gardant leur écart.
- **Liseré autour de la pièce** sélectionnée : simple, double (le fond de la pièce entre deux
  bandes) ou large avec un filet, sur son contour, tous ses bords ou ses ouvertures, des deux
  côtés de la voiture. Sa couleur est par défaut celle de la livrée qui ressort le plus sur la
  pièce (contraste WCAG ; blanc ou noir si aucune ne ressort).
- **Placer le numéro** : sur la plus grande place libre des flancs (la portière en général,
  d'après le profil quand il nomme les pièces), copié de l'autre côté, et sur le dessus (toit
  ou capot, sur l'axe, lisible depuis la gauche), sur une plaque, un rond ou seul (avec un
  contour s'il ressort mal). Il évite les logos et textes déjà posés et les stickers du template.
- **Placer les sponsors** : les logos cochés de la bibliothèque (ou des fichiers), dans l'ordre
  d'importance : chacun va sur la place libre où il est dessiné le plus grand, avec la marge
  habituelle, copié de l'autre côté s'il est sur un flanc ; ils ne se chevauchent pas. Ils
  vont dans un dossier « Sponsors » (le numéro dans « Numéro »).

**Retirer le carbone du template** : sur la pièce sélectionnée, « Retirer le carbone »
(inspecteur, sous ses matières) fait de tout son carbone de la peinture ; pour un bout de pièce,
« Ajouter › Gomme à carbone » pose une zone invisible, à placer, étirer et tourner comme
une zone, sous laquelle le carbone devient peinture. Ce sont des calques « matière seule » (case
de l'inspecteur, pour un aplat ou une zone) : ils ne dessinent rien sur la texture, ils ne
changent que la carte des matières, à l'export comme dans la vue « Matières » (qui ne montre les
matières que sur les pièces). Ils s'annulent avec `Ctrl+Z`, et Claude en pose avec
`material_only`.

**Dossiers** : le bouton à côté de « Ajouter » crée un dossier (le calque sélectionné y
va) et le nomme aussitôt ; un double-clic le renomme. Un calque glissé sur un dossier y entre,
glissé entre les calques d'un dossier il en fait partie, glissé ailleurs il en sort ; le clic
droit sur un calque le range dans un dossier. Un dossier se replie (chevron ; ouvert ou fermé, il le reste à la réouverture), se masque (son œil
masque ses calques, à l'écran comme à l'export), se glisse avec tous ses calques, et se supprime
par clic droit, avec ou sans ses calques. Un découpage range ses calques dans « Aplats »,
« Zones » et « Logos et motifs ». Claude crée, renomme, masque, déplace et supprime des dossiers
et y range des calques avec l'outil `folder` (ou le champ `folder` de `add_layer` et
`update_layer`). Tout s'annule avec `Ctrl+Z`.

Le calque sélectionné se déplace, se redimensionne (coins) et tourne (poignée du haut, `Maj` par
pas de 15°) sur la texture ; ses réglages sont dans l'inspecteur à droite, avec les couleurs
déjà utilisées dans la livrée en un clic. Chaque calque peut écrire une **matière** dans la
carte des matières : peinture (qui repasse une pièce carbone du template en peinture), carbone,
autre (chrome, mat…) ou sticker. Les stickers du template restent par-dessus, comme dans le jeu.
Dans la liste, un calque se glisse pour changer d'ordre. `Ctrl+Z` / `Ctrl+Y` annulent et
rétablissent les calques, l'image de base et les calques du template affichés ou masqués (chaque
changement fait par Claude est une étape à lui, même pendant qu'on tape dans le chat), `Suppr` supprime le calque, `Ctrl+D` le duplique, les flèches le déplacent,
`Ctrl+C` / `Ctrl+V` le copient vers une autre livrée (son image suit).

« Fichier › Exporter sans envoyer au jeu » écrit `customskin.tga` et `customskin_region.tga` dans le dossier de la livrée
(4096 px, 24 bits, non compressés, au même format que le skill), sans les calques guides
(masque, régions, maillage). La carte des matières part de celle de l'image de base (ou du
template), marque logos et textes en sticker, garde le carbone du template, puis applique les
matières choisies pour les calques.

« Envoyer au jeu » exporte puis copie les deux fichiers à la racine du dossier
`UserData\Liveries` du jeu (réglé dans « Dossiers », détecté via Steam), où le jeu lit la livrée
active ; le Showroom la recharge tout seul. Une livrée qui s'y trouve et que LMUEditor n'y a pas
mise (la tienne d'avant, celle d'un autre outil) est d'abord rangée dans
`ancienne_livree\<date>\` ; celle que LMUEditor y avait envoyée est simplement remplacée. Les
fichiers passent par un fichier temporaire : le jeu ne lit jamais une texture à moitié copiée.
L'onglet « Livrée » indique quelle livrée est dans le jeu. `Ctrl+S`
enregistre ; la livrée est aussi enregistrée en revenant à l'accueil ou en fermant. Le PSD du
template n'est que référencé, jamais copié ni modifié.

Sur un template ouvert seul, une image s'affiche aussi par-dessus sans être copiée : bouton
« Ouvrir une livrée », glisser-déposer, ou en argument
(`LMUEditor.exe <template.psd> <customskin.tga>` ; `LMUEditor.exe <dossier de livrée>` ouvre
une livrée de la bibliothèque). TGA, PNG, JPEG et BMP sont acceptés ; si `<nom>_region.tga` est
à côté, la vue « Matières » et l'inspecteur prennent les matières de la livrée. `L` l'affiche
ou la masque.

| Où | Quoi |
| --- | --- |
| `%LOCALAPPDATA%\LMUEditor\cache` | calques décodés et pièces (cache, se reconstruit tout seul) |
| `%USERPROFILE%\LMUEditor\Livrées` | mes livrées (dossier modifiable dans « Dossiers ») |
| `%APPDATA%\LMUEditor\settings.json` | réglages (dossiers, modèle de Claude, demandes toutes prêtes à soi) |
| `%APPDATA%\LMUEditor\profiles\*.toml` | profils voiture perso (remplacent ceux de `profiles/`) |
| `<psd>.pins.json` à côté du PSD | épingles (dans `%APPDATA%\LMUEditor\pins` si le PSD est dans le dossier du jeu) |

Ces chemins sont ceux de Windows. Ailleurs :

| Windows | macOS | Linux |
| --- | --- | --- |
| `%USERPROFILE%` | `~` | `~` |
| `%APPDATA%` | `~/Library/Application Support` | `$XDG_CONFIG_HOME` ou `~/.config` |
| `%LOCALAPPDATA%` | `~/Library/Caches` | `$XDG_CACHE_HOME` ou `~/.cache` |

## Publier une version

Mettre le numéro de version dans `Cargo.toml` (`[workspace.package]`), puis soit lancer le
workflow « Release » à la main sur `main` (onglet Actions, « Run workflow »), soit pousser un tag
`v<version>` : `.github/workflows/release.yml` compile pour Windows, Linux et macOS (Apple
Silicon et Intel) et publie la release GitHub avec, pour chaque système, un installeur et une
archive à décompresser : `setup.exe` (Inno Setup, `packaging/windows`), `.dmg`, `.deb` et
AppImage (`packaging/linux`).

```powershell
git tag v0.1.1
git push origin v0.1.1
```

### Mises à jour

Au démarrage, LMUEditor (compilé en `--release`) demande à GitHub la dernière release ; si elle
est plus récente, une carte en bas à droite la propose. « Mettre à jour » télécharge le fichier de
la release qui correspond à l'installation (`crates/app/src/updater.rs`), vérifie sa somme SHA-256
et le met en place :

| Installation | Mise à jour |
|---|---|
| `setup.exe` Windows | le nouveau setup tourne en silencieux à la fermeture de l'éditeur (pour soi seul ou pour tous, comme avant) |
| `.zip` Windows, `.tar.gz` Linux | les fichiers du dossier sont remplacés |
| `.app` macOS | le bundle est remplacé par celui du `.zip` |
| `.deb` | `pkexec apt-get install` (mot de passe administrateur) |
| AppImage | le fichier est remplacé |

« Redémarrer maintenant » enregistre la livrée et relance la nouvelle version. « Fichier »,
« Rechercher les mises à jour… » vérifie à la demande ; `LMUEDITOR_NO_UPDATE_CHECK=1` coupe la
vérification au démarrage. Le numéro comparé est celui de `Cargo.toml` : le monter à chaque
release.

## Parler à Claude dans l'éditeur

L'onglet « Claude » (panneau de gauche) est une discussion avec Claude sur ce qui est ouvert :
« mets le toit en noir mat », « regarde mon épingle », « agrandis le logo de la portière »,
« découpe l'image de base en calques ». Claude agit avec les outils MCP de l'éditeur (ci-dessous)
et chaque changement s'annule avec `Ctrl+Z`. `Entrée` envoie, `Maj+Entrée` va à la ligne,
« Arrêter » interrompt la réponse en cours.

Le panneau pilote **Claude Code installé sur le PC** (`claude -p`, en JSON) : c'est l'abonnement
Claude de l'utilisateur qui sert, sans clé API. Il faut donc Claude Code installé et connecté
(lancer `claude` une fois dans un terminal). LMUEditor le cherche dans le `PATH`, puis dans
`%USERPROFILE%\.local\bin` et `%APPDATA%\npm` ; la variable `LMUEDITOR_CLAUDE` donne un autre
chemin. Claude Code y est lancé sans terminal ni accès aux fichiers, avec les seuls outils de
l'éditeur (le serveur HTTP `http://127.0.0.1:47821/mcp`, sans rien installer), depuis
`%LOCALAPPDATA%\LMUEditor\claude`.

Le trombone, une image collée (`Ctrl+V` : une capture, une image copiée) ou glissée sur l'onglet joint une image au message : Claude la voit, et
peut la poser sur la livrée comme logo. Les rendus de la texture que Claude regarde pour vérifier
son travail s'affichent dans la discussion, sous l'outil qui les a faits. Le menu à côté choisit
le modèle (Opus, Sonnet, Haiku, ou celui de Claude Code par défaut) ; le choix est gardé.

**Demandes toutes prêtes** : une discussion vide propose les demandes courantes, et le bouton
éclair du champ de saisie les garde sous la main ensuite. « Ajoute les sponsors », « Fais un
liseré sur cette pièce », « Décline en version nuit » et « Relis ma livrée » partent d'un clic ;
« Propose trois concepts » s'écrit dans le champ pour y ajouter son brief. « Garder ma demande »
enregistre ce qui est écrit comme demande à soi, pour toutes les livrées (la croix l'oublie).

**Concepts** : sur un brief, Claude construit trois pistes, chacune dans un dossier « concept »
(une ampoule dans la liste des calques). Un seul concept est affiché à la fois : la barre
« Concepts » en haut de la vue passe de l'un à l'autre, et « Garder celui-ci » supprime les
autres avec leurs calques et fait du concept gardé un dossier ordinaire (`Ctrl+Z` revient en
arrière).

**Relecture** : « Relis ma livrée » fait noter à Claude ses remarques sur le plan (lisibilité
d'un logo, alignements, raccord d'une bande entre deux pièces, miroir manquant, matière) : une
pastille numérotée à l'endroit exact, et la liste dans la carte « Relecture » en haut à droite de
la vue. Un clic sur une remarque (ou sur sa pastille) cadre l'endroit et sélectionne le calque
concerné ; la coche la retire une fois réglée, la corbeille les efface toutes. Elles sont gardées
avec la livrée, jamais exportées.

Une discussion par livrée : elle est gardée dans son dossier (`discussion.json`) et reprise à la
réouverture, Claude se souvenant de la conversation. Le bouton `+` du champ de saisie en démarre
une nouvelle. Quand le panneau est trop étroit pour les quatre noms d'onglets, seul l'onglet
ouvert garde le sien, les autres se réduisent à leur icône (leur nom au survol).

## Brancher Claude (MCP)

L'éditeur ouvert sert les outils MCP sur `http://127.0.0.1:47821/mcp` (port changeable avec la
variable `LMUEDITOR_MCP_PORT`). Le binaire `lmueditor-mcp.exe` est un serveur MCP **stdio** qui
relaie vers l'éditeur et répond `editor_not_running` quand il est fermé : c'est le branchement
conseillé (les deux ont été essayés avec Claude Code ; seul le stdio garde les outils disponibles
et renvoie une erreur claire quand l'éditeur est fermé, et l'app Claude de bureau n'accepte que
celui-là).

Installer le binaire à un endroit stable :

```powershell
cargo install --path crates/mcp
```

Claude Code :

```powershell
claude mcp add --scope user lmueditor -- "$env:USERPROFILE\.cargo\bin\lmueditor-mcp.exe"
```

App Claude (chat), dans `%APPDATA%\Claude\claude_desktop_config.json` :

```json
{
  "mcpServers": {
    "lmueditor": { "command": "C:\\Users\\didry\\.cargo\\bin\\lmueditor-mcp.exe" }
  }
}
```

Outils de lecture : `get_project`, `list_layers`, `get_selection`, `list_pins`, `probe`,
`render_region`, `get_view`, `list_livery_layers`, `list_palettes`, `list_remarks`. Exemple : poser une épingle « elf ici » sous
l'antibrouillard, puis demander « regarde mon épingle » → Claude répond « pièce 38, x = 460,
y = 3128 ».

Outils d'écriture, sur la livrée ouverte seulement (jamais sur le template) : `fill_piece`,
`add_layer` (aplat, partie de pièce, zone, bande, liseré de bord, tracé, image, texte, avec les mêmes réglages que
l'inspecteur : fond retiré, contour, ombre, matière, copie en miroir…), `update_layer`, `remove_layer`, `fit_layer` (la taille maximale, marge réglable), `draw` (dessin au pixel près sur un calque de dessin posé 1:1 sur la texture : pixels un par un, rectangles, lignes d'un pixel sans trou ou plus épaisses, polygones pleins, pot de peinture borné par les lignes du maillage, avec ou sans antialiasing, et gomme ; `render_region` agrandit une petite zone, chaque pixel en carré net, pour vérifier), `piece_edge` (les points du bord d'une pièce, entre deux endroits ou tout autour, décalés vers l'intérieur, pour un tracé qui le suit), `split_base` (découpe l'image de base en aplats et éléments, comme le bouton « Découper en calques »), `folder` (crée, renomme, masque, supprime ou déplace un dossier de calques, y range des calques ; `concept: true` en fait une des pistes proposées, `keep` garde celle choisie), `add_remarks` et `remove_remarks` (les remarques d'une relecture, numérotées sur le plan), `save_palette` (une palette pour toutes les livrées), les champs `curve` (texte sur un arc ou le long d'une ligne) et `warp` (inclinaison, perspective, coins) de `add_layer` et `update_layer`, `set_template_layers` (affiche ou masque des calques du template, comme les yeux de l'onglet « Template » : une flèche ou un logo du template dont la livrée ne veut pas ; le choix est gardé avec la livrée et s'annule avec `Ctrl+Z`), `export` (avec
`to_game: true`, il envoie aussi la livrée au jeu). L'éditeur les
applique à sa frame suivante, refuse un calque impossible à dessiner (pièce, couleur, police ou
image invalide) avec la raison, et chaque changement s'annule avec `Ctrl+Z`.

## Tests

```powershell
cargo test --release --workspace
```

Les tests comparent au code Python du skill (`tools/make_reference.py`, `tools/make_composite.py`)
sur les templates de `reference/LiveryTemplates/` (non versionnés) ; sans eux, ils sont sautés.
L'interface est testée sans fenêtre (`egui_kittest`) : l'accueil et ses dialogues, et le
parcours ouvrir, modifier, enregistrer, rouvrir. Pour garder une image de chaque étape de
l'accueil :

```powershell
$env:LMUEDITOR_UI_SHOTS = "C:\Temp\captures"; cargo test --release -p lmueditor-app -- --test-threads=1
```

Tests longs sur les 60 templates :

```powershell
cargo test --release -p lmueditor-core --test all_templates -- --ignored --nocapture
```

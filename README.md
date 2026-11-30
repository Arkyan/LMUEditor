# LMUEditor

Visualiseur de templates de livrées Le Mans Ultimate (v0), relié à Claude en lecture seule :
on ouvre le PSD du template, on désigne une pièce ou un point (clic, épingle), et Claude lit
cette désignation au lieu de deviner à partir d'une capture.

La v0 ne modifie jamais le PSD ni rien dans le dossier du jeu.

## Compiler et lancer

```powershell
cargo build --release
C:\Users\didry\.cargo-target\lmueditor\release\LMUEditor.exe
```

Le dossier de compilation est hors de OneDrive (`.cargo/config.toml`). Au premier lancement,
« Dossiers » (en haut à droite) indique le dossier des templates (`Support\LiveryTemplates`
du jeu ou une copie) et celui des livrées (`UserData\Liveries`, seulement mémorisé en v0).

L'accueil liste « Mes livrées ». « Nouvelle livrée » demande un nom et une voiture, puis range
la livrée dans son propre dossier ; le menu « … » d'une carte (ou un clic droit) la renomme, la
duplique, ouvre son dossier ou l'envoie à la corbeille. « Templates » ouvre un template seul.

```text
<Mes livrées>\BMW M4 LMGT3\Raccoon Racing Club\
    livree.json            le projet : voiture, template, épingles, calques masqués
    customskin.tga         l'image de la livrée (importée, ou écrite là par un script)
    customskin_region.tga  sa carte des matières
    apercu.png             la vignette de l'accueil
    sources\               logos, scripts : ce qui a servi à la faire
```

Dans une livrée, « Importer une image » (ou un glisser-déposer) copie le TGA dans ce dossier ;
un script qui y réécrit `customskin.tga` met l'écran à jour tout seul. `Ctrl+S` enregistre, et
la livrée est aussi enregistrée en revenant à l'accueil ou en fermant. Le PSD du template n'est
que référencé, jamais copié ni modifié.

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
| `%APPDATA%\LMUEditor\settings.json` | réglages (dossiers) |
| `%APPDATA%\LMUEditor\profiles\*.toml` | profils voiture perso (remplacent ceux de `profiles/`) |
| `<psd>.pins.json` à côté du PSD | épingles (dans `%APPDATA%\LMUEditor\pins` si le PSD est dans le dossier du jeu) |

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

Outils (lecture seule) : `get_project`, `list_layers`, `get_selection`, `list_pins`, `probe`,
`render_region`, `get_view`. Exemple : poser une épingle « elf ici » sous l'antibrouillard, puis
demander « regarde mon épingle » → Claude répond « pièce 38, x = 460, y = 3128 ».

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
$env:LMUEDITOR_UI_SHOTS = "C:\Temp\captures"; cargo test --release -p lmueditor-app
```

Tests longs sur les 60 templates :

```powershell
cargo test --release -p lmueditor-core --test all_templates -- --ignored --nocapture
```

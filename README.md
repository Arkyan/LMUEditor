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
« Dossiers du jeu » (en haut à droite) indique le dossier des templates (`Support\LiveryTemplates`
du jeu ou une copie) et celui des livrées (`UserData\Liveries`, seulement mémorisé en v0).

Une livrée s'ouvre par-dessus le template : bouton « Ouvrir une livrée », glisser-déposer du
fichier sur la fenêtre, ou en argument (`LMUEditor.exe <template.psd> <customskin.tga>`). TGA,
PNG, JPEG et BMP sont acceptés ; si `<nom>_region.tga` est à côté, la vue « Matières » et
l'inspecteur prennent les matières de la livrée. `L` l'affiche ou la masque, et elle se recharge
toute seule quand le fichier change sur le disque. La livrée n'est jamais modifiée.

| Où | Quoi |
| --- | --- |
| `%LOCALAPPDATA%\LMUEditor\cache` | calques décodés et pièces (cache, se reconstruit tout seul) |
| `%APPDATA%\LMUEditor\settings.json` | réglages (dossiers du jeu) |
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
Tests longs sur les 60 templates :

```powershell
cargo test --release -p lmueditor-core --test all_templates -- --ignored --nocapture
```

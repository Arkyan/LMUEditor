//! Talking to Claude from the editor: the "Claude" tab drives Claude Code installed on the
//! user's PC (`claude -p` with streamed JSON in and out), with only LMUEditor's MCP tools, so the
//! user's own Claude subscription is used and Claude works on what is open in the editor.
//!
//! One conversation per livery: its Claude Code session is resumed (`--resume`), and what the
//! panel shows is kept next to the livery (`discussion.json`).

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};

use base64::Engine;
use eframe::egui;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::texts;

/// The editor's MCP server, as Claude Code knows it: its tools are `mcp__lmueditor__*`.
const SERVER: &str = "lmueditor";
/// What the panel shows of a livery's conversation, in the livery's folder.
pub const TRANSCRIPT_FILE: &str = "discussion.json";
/// Longest side of an image sent to Claude (larger ones are scaled down: Claude would anyway).
const SENT_MAX: u32 = 1568;
/// Longest side of a render shown in the conversation.
const SHOT_MAX: u32 = 560;
/// Image files that can be attached.
pub const ATTACH_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "tga", "bmp", "webp"];
/// Models offered: Claude Code's aliases (`None`: its own default).
pub const MODELS: &[Option<&str>] = &[None, Some("opus"), Some("sonnet"), Some("haiku")];

/// Lines of Claude Code's error output kept to explain a failure.
const STDERR_LINES: usize = 12;

/// Instructions added to Claude Code's own, for every conversation of the panel.
const SYSTEM: &str = "Tu es intégré à LMUEditor, l'éditeur de livrées Le Mans Ultimate de \
l'utilisateur, dans le panneau « Claude » à gauche de la texture. Réponds en français, \
brièvement, sans titres. Tu agis sur ce qui est ouvert dans l'éditeur uniquement par les outils \
mcp__lmueditor__* : commence par get_project, list_livery_layers, get_selection ou get_view quand \
la demande en dépend (« ici », « ce logo », « mon épingle ») ; « mon trait », « ce que \
j'ai tracé », « le long de ma ligne » : ce sont les annotations que l'utilisateur trace pour toi \
(outil Annoter), lis-les avec list_annotations (leurs points servent tels quels à un calque path) \
et regarde-les avec render_region et l'overlay annotations ; retire-les avec remove_annotations \
une fois utilisées si l'utilisateur le veut, et vérifie le résultat avec \
render_region avant de dire que c'est fait. Les stickers du template (flèches, logos, \
numéros) restent au-dessus de la livrée : pour en retirer un, masque son calque avec \
set_template_layers (trouve-le avec probe ou list_layers). Pour retirer le carbone du template \
à un endroit, pose une gomme : une zone (ou un aplat de la pièce) en matière « paint » avec \
material_only, qui ne dessine rien. Range les calques dans des dossiers (outil folder, ou le \
champ folder d'add_layer) quand la livrée en a beaucoup. Un liseré le long du bord d'une \
pièce ou autour de ses ouvertures (vitres, prises d'air, feux) est UN calque border (add_layer \
type border, piece, bands : [{width, color}] du bord vers l'intérieur, edges all / outer / holes, \
area pour une seule ouverture) : calculé au pixel près, même largeur partout, sans trou ni \
jonction ; ne le trace jamais à la main avec des points. Une bande ou une courbe qui traverse \
une pièce est UN calque path (points, piece_edge pour suivre un bord, colors pour plusieurs \
couleurs). Jamais une suite de petites zones, qui laisse des marches. Pour une finition au \
pixel près (un raccord, un coin, un détail), l'outil draw peint des pixels un par un, des \
rectangles, des lignes, des polygones et un pot de peinture (shape bucket : remplit une face du \
maillage jusqu'à ses lignes, bounds lines ou lines_included) sur un calque de dessin posé 1:1 \
(erase pour gommer ; shape selection remplit ce que l'utilisateur a sélectionné au lasso ou à la \
baguette magique, « ma sélection »). Une forme pleine de n'importe quel contour (une flamme, un \
aileron de requin, une virgule) est un calque path avec fill (width 0 pour pas de trait). Garde toujours les bords adoucis (antialias, par défaut) : en jeu, un \
bord en escalier de pixels se voit ; antialias false seulement pour du pixel art demandé, et \
pour un pixel ou un rectangle aligné sur les pixels. L'utilisateur a les mêmes outils dans la barre à gauche \
de la vue (crayon, pinceau, gomme, pot de peinture, pipette) ; zoome avec render_region sur une petite zone pour vérifier au pixel. Pour un logo, regarde d'abord la bibliothèque de logos de l'utilisateur \
(list_logos, view_logos pour les voir et choisir la bonne version) et pose-le avec add_layer type \
image et logo : son nom ; une image qu'il te joint et veut garder va dans la bibliothèque avec \
save_logo. Préfère un SVG (net à toute taille). Un dégradé ou un fondu \
se met sur n'importe quel calque (champ gradient d'add_layer / update_layer) ; clip_below limite \
un calque à celui juste en dessous (un dégradé ou un logo dans une bande). pattern met un motif \
(rayures, damier, chevrons, trame de points avec fade pour un fondu tramé, camo) dans la forme \
d'un calque ; blend le fond avec le dessous (multiply pour une ombre, screen pour un reflet). Un texte peut suivre \
une courbe (champ curve d'add_layer / update_layer : bend pour un arc, la flèche en pixels de texture, positive vers le haut, ou points \
pour suivre une ligne, par exemple celle que donne piece_edge ou un trait de l'utilisateur ; \
offset l'écarte de la ligne) : sers-t'en pour un nom le long d'une arche de roue ou d'un bord de \
carrosserie. Une zone, une image ou un texte se déforme avec warp (slant_x / slant_y pour \
incliner, perspective_h / perspective_v pour une fuite, ou corners pour placer les quatre coins) : \
pour qu'un logo suive les lignes de la carrosserie ou donne une impression de vitesse. Les \
palettes de l'utilisateur (couleurs d'une équipe, d'un sponsor) sont dans list_palettes : quand il \
nomme une palette ou dit « mes couleurs », prends exactement ces couleurs ; save_palette en garde \
une s'il le demande. « Propose des concepts », « donne-moi des pistes » : fais trois directions \
vraiment différentes (pas trois variantes de couleur), chacune dans son dossier concept (folder \
create avec concept: true et un nom court qui dit l'idée, « A · Héritage »), en y rangeant tous \
ses calques (champ folder d'add_layer) ; un seul concept est affiché à la fois, donc crée un \
concept, construis-le, vérifie-le avec render_region, puis passe au suivant. Termine par une \
ligne par concept qui dit son idée : l'utilisateur les compare avec la barre « Concepts » \
au-dessus de la vue et garde celui qu'il veut (ou te le dit : folder keep). Sans brief, demande \
en une question ce qu'il veut (équipe, couleurs, ambiance) avant de te lancer. « Relis ma \
livrée », « qu'est-ce que tu en penses », « vérifie » : regarde la livrée pièce par pièce \
(render_region, list_livery_layers, probe) puis écris tes remarques sur le plan avec add_remarks \
(replace: true), une par vrai problème, à l'endroit exact, avec un titre d'un ou deux mots \
(Lisibilité, Alignement, Raccord, Contraste, Miroir, Matière) et une phrase qui dit quoi faire : \
logo ou texte trop petit ou peu contrasté, éléments qui devraient être alignés, bande qui ne se \
raccorde pas d'une pièce à l'autre, logo coupé par un bord ou posé sur une prise d'air, côté sans \
son miroir. Pas de remarque pour ce qui va bien : dis-le en une phrase dans ta réponse, sans \
répéter les remarques. Ne corrige rien pendant une relecture, sauf si l'utilisateur le demande ; \
quand tu corriges ce qu'une remarque disait, retire-la avec remove_remarks. Tu n'as ni terminal ni accès aux fichiers : pour une \
image, l'utilisateur la joint au message (tu la vois, son chemin suit « Image jointe ») et \
add_layer la copie dans la livrée avec ce chemin. L'utilisateur voit \
chaque changement aussitôt et peut l'annuler avec Ctrl+Z ; n'exporte ou n'envoie au jeu que s'il \
le demande.";

/// One entry of the conversation, as shown.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Item {
    User {
        text: String,
        /// Images attached to the message (their paths).
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        files: Vec<String>,
    },
    Assistant {
        text: String,
    },
    /// A tool Claude used: its name without the server prefix, and a short view of its input.
    Tool {
        id: String,
        name: String,
        detail: String,
        #[serde(default)]
        done: bool,
        #[serde(default)]
        error: bool,
        /// Images the tool gave Claude (a render of the texture): shown, not kept.
        #[serde(skip)]
        shots: Vec<Shot>,
    },
    /// Interrupted, failed: said by the editor, not by Claude.
    Notice {
        text: String,
        #[serde(default)]
        error: bool,
    },
}

/// An image a tool gave Claude, ready to show.
#[derive(Debug, Clone, PartialEq)]
pub struct Shot {
    /// Unique in the session: the key of its texture.
    pub id: u64,
    pub image: Arc<egui::ColorImage>,
}

/// Decodes an image of a tool result (`{"type":"image","source":{"data":…}}`, or MCP's
/// `{"type":"image","data":…}`), scaled down to be shown.
fn shot_of(block: &Value, id: u64) -> Option<Shot> {
    let data = block["source"]["data"]
        .as_str()
        .or_else(|| block["data"].as_str())?;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data)
        .ok()?;
    let img = image::load_from_memory(&bytes).ok()?;
    let img = if img.width().max(img.height()) > SHOT_MAX {
        img.resize(SHOT_MAX, SHOT_MAX, image::imageops::FilterType::Triangle)
    } else {
        img
    };
    let rgba = img.into_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    Some(Shot {
        id,
        image: Arc::new(egui::ColorImage::from_rgba_unmultiplied(
            size,
            rgba.as_raw(),
        )),
    })
}

/// An attached image as a content block for Claude: scaled down, as PNG.
fn image_block(path: &Path) -> Result<Value, String> {
    let img = image::ImageReader::open(path)
        .and_then(|r| r.with_guessed_format())
        .map_err(|e| e.to_string())?
        .decode()
        .map_err(|e| e.to_string())?;
    let img = if img.width().max(img.height()) > SENT_MAX {
        img.resize(SENT_MAX, SENT_MAX, image::imageops::FilterType::Triangle)
    } else {
        img
    };
    let mut png = Vec::new();
    img.into_rgba8()
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok(json!({
        "type": "image",
        "source": {
            "type": "base64",
            "media_type": "image/png",
            "data": base64::engine::general_purpose::STANDARD.encode(png),
        },
    }))
}

/// What a message sends: its images, then its text with their paths (Claude can put an image
/// on the livery: add_layer copies it there). Also says which images could not be read.
fn content_of(text: &str, files: &[PathBuf]) -> (Vec<Value>, Vec<String>) {
    let mut content = Vec::new();
    let mut errors = Vec::new();
    let mut text = text.to_owned();
    for f in files {
        match image_block(f) {
            Ok(block) => content.push(block),
            Err(e) => errors.push(texts::chat_attach_error(&f.display().to_string(), &e)),
        }
        text.push_str(&texts::chat_attached(&f.display().to_string()));
    }
    content.push(json!({ "type": "text", "text": text.trim_start() }));
    (content, errors)
}

/// What is kept of a livery's conversation.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Transcript {
    /// Claude Code's session, resumed when the conversation goes on.
    #[serde(default)]
    session: Option<String>,
    #[serde(default)]
    items: Vec<Item>,
}

enum Event {
    Line(Value),
    /// Claude Code stopped: the end of its error output.
    Closed(String),
}

struct Running {
    child: Child,
    stdin: ChildStdin,
    events: Receiver<Event>,
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The conversation of the open livery (or template) with Claude.
#[derive(Default)]
pub struct Chat {
    pub items: Vec<Item>,
    /// What the user is typing.
    pub input: String,
    session: Option<String>,
    running: Option<Running>,
    /// A message is being answered.
    pub busy: bool,
    /// Where the conversation is kept (a livery's folder); `None` for a template alone.
    dir: Option<PathBuf>,
    /// The panel should scroll to the newest message.
    pub scroll: bool,
    /// Requests sent to Claude Code, to number them.
    requests: u32,
    /// Images to send with the next message.
    pub attachments: Vec<PathBuf>,
    /// The model Claude Code runs (an alias; `None`: its default).
    model: Option<String>,
    /// Renders shown so far, to number them.
    shots: u64,
    /// Textures of the renders shown, by shot id.
    pub textures: std::collections::HashMap<u64, egui::TextureHandle>,
}

/// A program to start Claude Code, found on the PATH or where its installers put it.
pub fn find_claude() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("LMUEDITOR_CLAUDE").map(PathBuf::from) {
        return p.is_file().then_some(p);
    }
    let names: &[&str] = if cfg!(windows) {
        &["claude.exe", "claude.cmd"]
    } else {
        &["claude"]
    };
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from);
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    // Not on the PATH of a program started from the Explorer before the next sign-in.
    if let Some(h) = &home {
        dirs.push(h.join(".local").join("bin"));
        dirs.push(h.join(".claude").join("local"));
    }
    if let Some(appdata) = std::env::var_os("APPDATA") {
        dirs.push(PathBuf::from(appdata).join("npm"));
    }
    dirs.iter()
        .flat_map(|d| names.iter().map(move |n| d.join(n)))
        .find(|p| p.is_file())
}

/// Where Claude Code runs: always the same folder, so a session can be resumed whatever livery
/// it belongs to, and it holds the files given to Claude Code.
fn work_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("LMUEditor")
        .join("claude")
}

/// Short view of a tool's input: the fields that say what it does.
fn tool_detail(input: &Value) -> String {
    let Some(map) = input.as_object() else {
        return String::new();
    };
    let keys = [
        "name", "type", "text", "piece", "color", "id", "x", "y", "width", "size", "to_game",
    ];
    let parts: Vec<String> = keys
        .iter()
        .filter_map(|k| {
            let v = map.get(*k)?;
            let v = match v {
                Value::String(s) => s.clone(),
                Value::Null => return None,
                other => other.to_string(),
            };
            Some(format!("{k} {}", v.chars().take(40).collect::<String>()))
        })
        .take(4)
        .collect();
    parts.join(" · ")
}

impl Chat {
    /// Shows the conversation of a livery (or a new one for a template alone, `None`). The one
    /// on screen is saved and its Claude Code stopped first.
    pub fn open(&mut self, dir: Option<&Path>) {
        if dir.is_some() && self.dir.as_deref() == dir {
            return;
        }
        self.close();
        let t: Transcript = dir
            .and_then(|d| std::fs::read(d.join(TRANSCRIPT_FILE)).ok())
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        *self = Chat {
            items: t.items,
            session: t.session,
            dir: dir.map(Path::to_path_buf),
            scroll: true,
            ..Chat::default()
        };
    }

    /// Stops Claude Code and saves the conversation.
    pub fn close(&mut self) {
        if self.busy {
            self.busy = false;
            self.notice(texts::CHAT_INTERRUPTED, false);
        }
        self.running = None;
        self.save();
    }

    /// Forgets the conversation: the next message starts a new one.
    pub fn clear(&mut self) {
        self.running = None;
        self.busy = false;
        self.items.clear();
        self.session = None;
        self.save();
    }

    fn save(&self) {
        let Some(dir) = &self.dir else { return };
        if self.items.is_empty() && self.session.is_none() {
            let _ = std::fs::remove_file(dir.join(TRANSCRIPT_FILE));
            return;
        }
        let t = Transcript {
            session: self.session.clone(),
            items: self.items.clone(),
        };
        let Ok(json) = serde_json::to_vec_pretty(&t) else {
            return;
        };
        let tmp = dir.join(format!("{TRANSCRIPT_FILE}.tmp"));
        if let Err(e) = std::fs::write(&tmp, json)
            .and_then(|()| std::fs::rename(&tmp, dir.join(TRANSCRIPT_FILE)))
        {
            tracing::warn!(error = %e, "conversation not saved");
        }
    }

    fn notice(&mut self, text: &str, error: bool) {
        self.items.push(Item::Notice {
            text: text.to_owned(),
            error,
        });
        self.scroll = true;
    }

    /// Starts Claude Code for this conversation, resumed if it has a session.
    fn start(&mut self, ctx: &eframe::egui::Context, port: u16) -> Result<Running, String> {
        let program = find_claude().ok_or_else(|| texts::CHAT_NO_CLAUDE.to_owned())?;
        let dir = work_dir();
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let mcp = dir.join("mcp.json");
        let config = json!({ "mcpServers": { SERVER: {
            "type": "http",
            "url": format!("http://127.0.0.1:{port}/mcp"),
        }}});
        std::fs::write(&mcp, config.to_string()).map_err(|e| e.to_string())?;
        let system = dir.join("instructions.txt");
        std::fs::write(&system, SYSTEM).map_err(|e| e.to_string())?;
        let mut cmd = Command::new(&program);
        cmd.current_dir(&dir)
            .args(["-p", "--verbose"])
            .args(["--input-format", "stream-json"])
            .args(["--output-format", "stream-json"])
            .arg("--include-partial-messages")
            // No terminal, no files: the editor's tools only, nothing else may be asked for.
            .args(["--tools", ""])
            .arg("--mcp-config")
            .arg(&mcp)
            .arg("--strict-mcp-config")
            .args(["--allowedTools", &format!("mcp__{SERVER}")])
            .args(["--permission-prompts", "none"])
            .arg("--append-system-prompt-file")
            .arg(&system)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if let Some(s) = &self.session {
            cmd.args(["--resume", s]);
        }
        if let Some(m) = &self.model {
            cmd.args(["--model", m]);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // No console window over the editor.
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = cmd
            .spawn()
            .map_err(|e| texts::chat_start_error(&program.display().to_string(), &e.to_string()))?;
        tracing::info!(program = %program.display(), resume = self.session.is_some(), "Claude Code started");
        let stdin = child.stdin.take().ok_or("no stdin")?;
        let stdout = child.stdout.take().ok_or("no stdout")?;
        let stderr = child.stderr.take().ok_or("no stderr")?;
        let (tx, rx) = channel();
        let (err_tx, err_rx) = channel::<String>();
        std::thread::spawn(move || {
            let mut tail = std::collections::VecDeque::new();
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                tail.push_back(line);
                if tail.len() > STDERR_LINES {
                    tail.pop_front();
                }
            }
            let _ = err_tx.send(tail.into_iter().collect::<Vec<_>>().join("\n"));
        });
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if let Ok(v) = serde_json::from_str::<Value>(&line) {
                    if tx.send(Event::Line(v)).is_err() {
                        return;
                    }
                    ctx.request_repaint();
                }
            }
            let tail = err_rx
                .recv_timeout(std::time::Duration::from_secs(2))
                .unwrap_or_default();
            let _ = tx.send(Event::Closed(tail));
            ctx.request_repaint();
        });
        Ok(Running {
            child,
            stdin,
            events: rx,
        })
    }

    fn write(&mut self, message: &Value) -> Result<(), String> {
        let r = self.running.as_mut().ok_or("not running")?;
        let mut line = message.to_string();
        line.push('\n');
        r.stdin
            .write_all(line.as_bytes())
            .and_then(|()| r.stdin.flush())
            .map_err(|e| e.to_string())
    }

    /// Sends what the user typed. `port` is the editor's MCP server.
    pub fn send(&mut self, ctx: &eframe::egui::Context, port: u16) {
        let text = self.input.trim().to_owned();
        if (text.is_empty() && self.attachments.is_empty()) || self.busy {
            return;
        }
        self.input.clear();
        let files = std::mem::take(&mut self.attachments);
        self.items.push(Item::User {
            text: text.clone(),
            files: files.iter().map(|f| f.display().to_string()).collect(),
        });
        self.scroll = true;
        // Claude Code's commands (/login...) only work in its own terminal.
        if text.starts_with('/') && !text.contains(char::is_whitespace) {
            self.notice(texts::CHAT_NO_COMMANDS, false);
            self.save();
            return;
        }
        if self.running.is_none() {
            match self.start(ctx, port) {
                Ok(r) => self.running = Some(r),
                Err(e) => {
                    self.notice(&e, true);
                    self.save();
                    return;
                }
            }
        }
        let (content, errors) = content_of(&text, &files);
        for e in errors {
            self.notice(&e, true);
        }
        let message = json!({
            "type": "user",
            "message": { "role": "user", "content": content },
        });
        match self.write(&message) {
            Ok(()) => self.busy = true,
            Err(e) => {
                self.running = None;
                self.notice(&texts::chat_error(&e), true);
            }
        }
        self.save();
    }

    /// The model to use from the next message on (Claude Code starts again with it, the
    /// conversation goes on).
    pub fn set_model(&mut self, model: Option<String>) {
        if self.model != model {
            self.model = model;
            if !self.busy {
                self.running = None;
            }
        }
    }

    pub fn model(&self) -> Option<&str> {
        self.model.as_deref()
    }

    /// Adds images to the next message (the ones that are images).
    pub fn attach(&mut self, paths: impl IntoIterator<Item = PathBuf>) {
        for p in paths {
            let image = p
                .extension()
                .is_some_and(|e| ATTACH_EXTENSIONS.iter().any(|x| e.eq_ignore_ascii_case(x)));
            if image && !self.attachments.contains(&p) {
                self.attachments.push(p);
            }
        }
    }

    /// Adds a pasted image (a screenshot, an image copied from a page) to the next message: kept
    /// as a PNG file, so Claude can also put it on the livery.
    pub fn attach_image(&mut self, img: &egui::ColorImage) -> Result<PathBuf, String> {
        let [w, h] = img.size;
        let rgba: Vec<u8> = img
            .pixels
            .iter()
            .flat_map(|c| c.to_srgba_unmultiplied())
            .collect();
        let buf = image::RgbaImage::from_raw(w as u32, h as u32, rgba).ok_or("image vide")?;
        let dir = work_dir().join("collages");
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_millis());
        let path = dir.join(format!("image-collée-{stamp}.png"));
        buf.save(&path).map_err(|e| e.to_string())?;
        self.attach([path.clone()]);
        self.scroll = true;
        Ok(path)
    }

    /// Asks Claude to stop the answer under way (the conversation goes on).
    pub fn stop(&mut self) {
        if !self.busy {
            return;
        }
        self.requests += 1;
        let request = json!({
            "type": "control_request",
            "request_id": format!("lmueditor-{}", self.requests),
            "request": { "subtype": "interrupt" },
        });
        if self.write(&request).is_err() {
            self.running = None;
            self.busy = false;
            self.notice(texts::CHAT_INTERRUPTED, false);
        }
    }

    /// Takes what Claude Code said since the last frame. Keeps the editor ticking while it
    /// answers.
    pub fn poll(&mut self, ctx: &eframe::egui::Context) {
        if self.busy {
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
        }
        let Some(r) = &self.running else { return };
        let events: Vec<Event> = r.events.try_iter().collect();
        let mut ended = false;
        for e in events {
            match e {
                Event::Line(v) => ended |= self.handle(&v),
                Event::Closed(stderr) => {
                    self.running = None;
                    if self.busy {
                        self.busy = false;
                        let why = stderr.lines().last().unwrap_or_default().to_owned();
                        self.notice(&texts::chat_stopped(&why), true);
                        // A session that cannot be resumed would fail again: start afresh.
                        self.session = None;
                    }
                    ended = true;
                    break;
                }
            }
        }
        if ended {
            self.save();
        }
    }

    /// One message of Claude Code. Returns true at the end of an answer.
    fn handle(&mut self, v: &Value) -> bool {
        let kind = v["type"].as_str().unwrap_or_default();
        match kind {
            "system" if v["subtype"] == "init" => {
                if let Some(s) = v["session_id"].as_str() {
                    self.session = Some(s.to_owned());
                }
                let server_failed = v["mcp_servers"].as_array().is_some_and(|servers| {
                    servers
                        .iter()
                        .any(|s| s["name"] == SERVER && s["status"] == "failed")
                });
                if server_failed {
                    self.notice(texts::CHAT_NO_EDITOR, true);
                }
            }
            "stream_event" => {
                let event = &v["event"];
                // Text of Claude's own answer (not of a subagent), as it is written.
                if !v["parent_tool_use_id"].is_null() {
                    return false;
                }
                match event["type"].as_str() {
                    Some("content_block_start") if event["content_block"]["type"] == "text" => {
                        self.items.push(Item::Assistant {
                            text: String::new(),
                        });
                    }
                    Some("content_block_delta") if event["delta"]["type"] == "text_delta" => {
                        let piece = event["delta"]["text"].as_str().unwrap_or_default();
                        match self.items.last_mut() {
                            Some(Item::Assistant { text }) => text.push_str(piece),
                            _ => self.items.push(Item::Assistant {
                                text: piece.to_owned(),
                            }),
                        }
                        self.scroll = true;
                    }
                    _ => {}
                }
            }
            "assistant" if v["parent_tool_use_id"].is_null() => {
                for block in v["message"]["content"].as_array().into_iter().flatten() {
                    if block["type"] != "tool_use" {
                        continue;
                    }
                    let name = block["name"].as_str().unwrap_or_default();
                    let name = name
                        .strip_prefix(&format!("mcp__{SERVER}__"))
                        .unwrap_or(name);
                    self.items.push(Item::Tool {
                        id: block["id"].as_str().unwrap_or_default().to_owned(),
                        name: name.to_owned(),
                        detail: tool_detail(&block["input"]),
                        done: false,
                        error: false,
                        shots: Vec::new(),
                    });
                    self.scroll = true;
                }
                // Empty texts left by a block that only held a tool call.
                self.items
                    .retain(|i| !matches!(i, Item::Assistant { text } if text.trim().is_empty()));
            }
            "user" => {
                for block in v["message"]["content"].as_array().into_iter().flatten() {
                    if block["type"] != "tool_result" {
                        continue;
                    }
                    let id = block["tool_use_id"].as_str().unwrap_or_default();
                    let failed = block["is_error"].as_bool() == Some(true);
                    let mut found = Vec::new();
                    for c in block["content"].as_array().into_iter().flatten() {
                        if c["type"] == "image" {
                            self.shots += 1;
                            found.extend(shot_of(c, self.shots));
                        }
                    }
                    for item in self.items.iter_mut().rev() {
                        if let Item::Tool {
                            id: tid,
                            done,
                            error,
                            shots,
                            ..
                        } = item
                            && tid == id
                        {
                            *done = true;
                            *error = failed;
                            shots.extend(found);
                            self.scroll = true;
                            break;
                        }
                    }
                }
            }
            "result" => {
                self.busy = false;
                if let Some(s) = v["session_id"].as_str() {
                    self.session = Some(s.to_owned());
                }
                self.items
                    .retain(|i| !matches!(i, Item::Assistant { text } if text.trim().is_empty()));
                if v["terminal_reason"] == "aborted_streaming" {
                    self.notice(texts::CHAT_INTERRUPTED, false);
                } else if v["is_error"] == true {
                    let why = v["result"]
                        .as_str()
                        .or_else(|| v["subtype"].as_str())
                        .unwrap_or_default()
                        .to_owned();
                    if why.to_lowercase().contains("not logged in") {
                        self.notice(texts::CHAT_NOT_LOGGED_IN, true);
                        // Started before the sign-in: the next message starts it again.
                        self.running = None;
                        self.session = None;
                    } else {
                        self.notice(&texts::chat_error(&why), true);
                    }
                }
                // Tools left without an answer (interrupted): not running any more.
                for item in &mut self.items {
                    if let Item::Tool { done, .. } = item {
                        *done = true;
                    }
                }
                self.scroll = true;
                return true;
            }
            _ => {}
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(chat: &mut Chat, text: &str) -> bool {
        let mut ended = false;
        for l in text.lines().filter(|l| !l.trim().is_empty()) {
            ended |= chat.handle(&serde_json::from_str(l).unwrap());
        }
        ended
    }

    #[test]
    fn a_streamed_answer_with_a_tool_call() {
        let mut chat = Chat {
            busy: true,
            ..Chat::default()
        };
        let ended = lines(
            &mut chat,
            r##"
{"type":"system","subtype":"init","session_id":"s1","mcp_servers":[{"name":"lmueditor","status":"connected"}]}
{"type":"stream_event","parent_tool_use_id":null,"event":{"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}}
{"type":"stream_event","parent_tool_use_id":null,"event":{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Je mets "}}}
{"type":"stream_event","parent_tool_use_id":null,"event":{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"le toit en rouge."}}}
{"type":"assistant","parent_tool_use_id":null,"message":{"content":[{"type":"text","text":"Je mets le toit en rouge."},{"type":"tool_use","id":"t1","name":"mcp__lmueditor__fill_piece","input":{"piece":12,"color":"#d01010"}}]}}
{"type":"user","parent_tool_use_id":null,"message":{"content":[{"type":"tool_result","tool_use_id":"t1","content":"{}"}]}}
{"type":"stream_event","parent_tool_use_id":null,"event":{"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}}
{"type":"stream_event","parent_tool_use_id":null,"event":{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"C'est fait."}}}
"##,
        );
        assert!(!ended && chat.busy);
        assert_eq!(chat.session.as_deref(), Some("s1"));
        assert_eq!(
            chat.items,
            [
                Item::Assistant {
                    text: "Je mets le toit en rouge.".into()
                },
                Item::Tool {
                    id: "t1".into(),
                    name: "fill_piece".into(),
                    detail: "piece 12 · color #d01010".into(),
                    done: true,
                    error: false,
                    shots: Vec::new()
                },
                Item::Assistant {
                    text: "C'est fait.".into()
                },
            ]
        );
        assert!(lines(
            &mut chat,
            r##"{"type":"result","subtype":"success","is_error":false,"session_id":"s1","result":"C'est fait."}"##
        ));
        assert!(!chat.busy);
        assert_eq!(chat.items.len(), 3);
    }

    #[test]
    fn interruption_failure_and_unreachable_editor() {
        let mut chat = Chat {
            busy: true,
            ..Chat::default()
        };
        lines(
            &mut chat,
            r##"
{"type":"system","subtype":"init","session_id":"s2","mcp_servers":[{"name":"lmueditor","status":"failed"}]}
{"type":"assistant","parent_tool_use_id":null,"message":{"content":[{"type":"tool_use","id":"t9","name":"mcp__lmueditor__probe","input":{"x":10,"y":20}}]}}
{"type":"result","subtype":"error_during_execution","is_error":true,"terminal_reason":"aborted_streaming","session_id":"s2"}
"##,
        );
        assert_eq!(
            chat.items,
            [
                Item::Notice {
                    text: texts::CHAT_NO_EDITOR.into(),
                    error: true
                },
                Item::Tool {
                    id: "t9".into(),
                    name: "probe".into(),
                    detail: "x 10 · y 20".into(),
                    done: true,
                    error: false,
                    shots: Vec::new()
                },
                Item::Notice {
                    text: texts::CHAT_INTERRUPTED.into(),
                    error: false
                },
            ]
        );
        chat.busy = true;
        lines(
            &mut chat,
            r##"{"type":"result","subtype":"error_max_turns","is_error":true,"result":"limite atteinte"}"##,
        );
        assert_eq!(
            chat.items.last(),
            Some(&Item::Notice {
                text: texts::chat_error("limite atteinte"),
                error: true
            })
        );
    }

    #[test]
    fn a_conversation_is_kept_with_its_livery() {
        let dir = std::env::temp_dir().join(format!("lmueditor-chat-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut chat = Chat::default();
        chat.open(Some(&dir));
        assert!(chat.items.is_empty());
        chat.items.push(Item::User {
            text: "Bonjour".into(),
            files: Vec::new(),
        });
        chat.session = Some("abc".into());
        chat.close();
        assert!(dir.join(TRANSCRIPT_FILE).is_file());

        // Another livery, then back: the conversation and its session come back.
        let mut other = Chat::default();
        other.open(Some(&dir));
        assert_eq!(other.items.len(), 1);
        assert_eq!(other.session.as_deref(), Some("abc"));
        other.open(None);
        assert!(other.items.is_empty() && other.session.is_none());

        // Cleared: nothing kept.
        chat.open(Some(&dir));
        chat.clear();
        assert!(!dir.join(TRANSCRIPT_FILE).exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// With Claude Code installed and signed in (`cargo test -- --ignored claude_code`): the
    /// panel's Claude Code reaches the editor's MCP server and calls one of its tools.
    #[test]
    #[ignore]
    fn claude_code_calls_the_editor_tools() {
        let shared = lmueditor_mcp::Shared::default();
        let server = lmueditor_mcp::serve_http(shared, 0).unwrap();
        let ctx = eframe::egui::Context::default();
        let mut chat = Chat {
            input: "Appelle l'outil get_project, puis dis en une phrase ce qu'il répond.".into(),
            ..Chat::default()
        };
        chat.send(&ctx, server.addr.port());
        let t0 = std::time::Instant::now();
        while chat.busy && t0.elapsed().as_secs() < 120 {
            std::thread::sleep(std::time::Duration::from_millis(100));
            chat.poll(&ctx);
        }
        println!("{:#?}", chat.items);
        assert!(!chat.busy, "no answer in time");
        assert!(chat.session.is_some());
        assert!(
            chat.items
                .iter()
                .any(|i| matches!(i, Item::Tool { name, done: true, .. } if name == "get_project"))
        );
        assert!(matches!(chat.items.last(), Some(Item::Assistant { .. })));
        chat.close();
    }

    #[test]
    fn signing_in_and_commands_are_explained() {
        let mut chat = Chat {
            busy: true,
            session: Some("s".into()),
            ..Chat::default()
        };
        lines(
            &mut chat,
            r#"{"type":"result","subtype":"success","is_error":true,"result":"Not logged in · Please run /login"}"#,
        );
        assert_eq!(
            chat.items.last(),
            Some(&Item::Notice {
                text: texts::CHAT_NOT_LOGGED_IN.into(),
                error: true
            })
        );
        assert!(chat.session.is_none());
        chat.input = "/login".into();
        chat.send(&eframe::egui::Context::default(), 1);
        assert_eq!(
            chat.items.last(),
            Some(&Item::Notice {
                text: texts::CHAT_NO_COMMANDS.into(),
                error: false
            })
        );
        assert!(!chat.busy);
    }

    #[test]
    fn renders_attachments_and_models() {
        let dir = std::env::temp_dir().join(format!("lmueditor-attach-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // A render given back by a tool: decoded, scaled down, shown under the tool.
        let big = image::RgbaImage::from_pixel(2000, 1000, image::Rgba([10, 200, 30, 255]));
        let mut png = Vec::new();
        big.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let data = base64::engine::general_purpose::STANDARD.encode(&png);
        let mut chat = Chat {
            busy: true,
            ..Chat::default()
        };
        let tool_use = json!({"type": "assistant", "parent_tool_use_id": null, "message": {"content": [
            {"type": "tool_use", "id": "r1", "name": "mcp__lmueditor__render_region", "input": {}}]}});
        let result = json!({"type": "user", "parent_tool_use_id": null, "message": {"content": [
            {"type": "tool_result", "tool_use_id": "r1", "content": [
                {"type": "image", "source": {"type": "base64", "media_type": "image/png", "data": data}},
                {"type": "text", "text": "ok"}]}]}});
        chat.handle(&tool_use);
        chat.handle(&result);
        let Some(Item::Tool { shots, done, .. }) = chat.items.last() else {
            panic!("{:?}", chat.items)
        };
        assert!(done);
        assert_eq!(shots.len(), 1);
        assert_eq!(
            shots[0].image.size,
            [SHOT_MAX as usize, SHOT_MAX as usize / 2]
        );

        // Attached: images only, once each.
        let logo = dir.join("logo.png");
        image::RgbaImage::from_pixel(4, 4, image::Rgba([255, 0, 0, 255]))
            .save(&logo)
            .unwrap();
        chat.attach([logo.clone(), dir.join("notes.txt"), logo.clone()]);
        assert_eq!(chat.attachments, std::slice::from_ref(&logo));
        // Sent: the image, then the text with its path; an unreadable one is reported.
        let broken = dir.join("broken.png");
        std::fs::write(&broken, b"not an image").unwrap();
        let (content, errors) = content_of("Pose ce logo", &[logo.clone(), broken.clone()]);
        assert_eq!(content.len(), 2);
        assert_eq!(content[0]["type"], "image");
        assert_eq!(content[0]["source"]["media_type"], "image/png");
        let text = content[1]["text"].as_str().unwrap();
        assert!(text.starts_with("Pose ce logo"));
        assert!(text.contains(&logo.display().to_string()));
        assert_eq!(errors.len(), 1);
        // A message of images alone.
        let (content, _) = content_of("", std::slice::from_ref(&logo));
        assert!(content[1]["text"].as_str().unwrap().starts_with('['));

        // Another model: Claude Code starts again (the conversation goes on).
        chat.busy = false;
        chat.set_model(Some("sonnet".into()));
        assert_eq!(chat.model(), Some("sonnet"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_pasted_image_goes_with_the_next_message() {
        let local = std::env::temp_dir().join(format!("lmueditor-paste-{}", std::process::id()));
        // SAFETY: tests of this module do not read LOCALAPPDATA concurrently with this one.
        unsafe { std::env::set_var("LOCALAPPDATA", &local) };
        let mut chat = Chat::default();
        let img = egui::ColorImage::filled([3, 2], egui::Color32::from_rgb(200, 10, 10));
        let path = chat.attach_image(&img).unwrap();
        assert_eq!(chat.attachments, std::slice::from_ref(&path));
        let back = image::open(&path).unwrap().into_rgba8();
        assert_eq!(back.dimensions(), (3, 2));
        assert_eq!(back.get_pixel(0, 0).0, [200, 10, 10, 255]);
        let _ = std::fs::remove_dir_all(&local);
    }

    #[test]
    fn tool_details_are_short() {
        assert_eq!(
            tool_detail(&json!({"type": "text", "text": "87", "size": 120, "font": "x"})),
            "type text · text 87 · size 120"
        );
        assert_eq!(tool_detail(&json!(null)), "");
    }
}

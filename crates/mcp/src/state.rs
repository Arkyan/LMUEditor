//! What the editor shares with the MCP server: the opened template and what the user is
//! looking at or pointing to. The app writes it, the MCP tools only read it.

use std::path::PathBuf;
use std::sync::{Arc, RwLock};

use lmueditor_core::LayerInfo;
use lmueditor_core::cache::LayerCache;
use lmueditor_core::compose::Composite;
use lmueditor_core::edit::EditLayer;
use lmueditor_core::pieces::Pieces;
use lmueditor_core::pins::Pin;
use lmueditor_core::profile::LoadedProfile;

/// Visible area of the texture on screen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    pub x0: u32,
    pub y0: u32,
    pub x1: u32,
    pub y1: u32,
    /// Screen pixels per texture pixel.
    pub zoom: f32,
}

pub struct ProjectState {
    pub psd_path: PathBuf,
    pub size: u32,
    pub cache: LayerCache,
    pub composite: Arc<RwLock<Composite>>,
    pub pieces: Option<Arc<Pieces>>,
    pub profile: Option<LoadedProfile>,
    pub pins: Vec<Pin>,
    pub selection: Option<u16>,
    pub view: Option<View>,
    /// Livery shown over the template (already part of `composite`).
    pub livery: Option<PathBuf>,
    /// The livery's region map, used instead of the template's materials while it is shown.
    pub livery_materials: Option<Arc<Vec<u8>>>,
    /// The livery of the library being worked on: its name and its folder.
    pub document: Option<Document>,
}

/// A livery of the user's library, open in the editor.
#[derive(Debug, Clone, PartialEq)]
pub struct Document {
    pub name: String,
    pub dir: PathBuf,
    /// Its layers, bottom to top.
    pub layers: Vec<EditLayer>,
    /// Folders the layers are put in.
    pub folders: Vec<lmueditor_core::folders::Folder>,
    /// Strokes the user drew over the texture to show Claude something.
    pub annotations: Vec<lmueditor_core::annotations::Annotation>,
    /// What the review of the livery found, pinned on the texture.
    pub remarks: Vec<lmueditor_core::remarks::Remark>,
}

/// A change Claude asks for: the editor does it on its next frame and answers.
pub struct Command {
    pub tool: String,
    pub args: serde_json::Value,
    pub reply: Reply,
}

/// Where the editor answers a command.
pub type Reply = tokio::sync::oneshot::Sender<Result<serde_json::Value, String>>;
pub type ReplyReceiver = tokio::sync::oneshot::Receiver<Result<serde_json::Value, String>>;

/// A command's answer channel.
pub fn reply_channel() -> (Reply, ReplyReceiver) {
    tokio::sync::oneshot::channel()
}

/// Wakes the editor up (it only redraws when something happens).
pub type Waker = Arc<dyn Fn() + Send + Sync>;

impl ProjectState {
    pub fn layers(&self) -> &[LayerInfo] {
        &self.cache.layers
    }
}

#[derive(Default)]
pub struct EditorState {
    pub project: Option<ProjectState>,
    /// The user's logo library (a folder; a sub-folder is a category).
    pub logos_dir: Option<PathBuf>,
    /// Changes waiting for the editor.
    pub commands: Vec<Command>,
    pub waker: Option<Waker>,
}

pub type Shared = Arc<RwLock<EditorState>>;

pub fn shared() -> Shared {
    Arc::new(RwLock::new(EditorState::default()))
}

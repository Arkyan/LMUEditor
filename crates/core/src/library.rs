//! The library: the user's liveries, one folder each, sorted by car.
//!
//! ```text
//! <library>/
//!   BMW M4 LMGT3/
//!     Raccoon Racing Club/
//!       livree.json            the project: car, template, its layers, pins, visibility
//!       customskin.tga         the exported livery, as the game reads it
//!       customskin_region.tga  its region map
//!       apercu.png             thumbnail shown on the home screen
//!       sources/               logos, fonts, scripts, and the base image
//!         base.tga             an existing livery (or a script's) the layers go on
//! ```
//!
//! The template PSD is only referenced, never copied nor modified.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::edit::EditLayer;
use crate::game::TemplateEntry;
use crate::livery;
use crate::pins::{self, Pin};

pub const PROJECT_FILE: &str = "livree.json";
pub const THUMBNAIL_FILE: &str = "apercu.png";
pub const SOURCES_DIR: &str = "sources";
/// Name (without extension) of the exported livery, as the game expects it.
pub const SKIN_STEM: &str = "customskin";
/// Base image of a livery, in its `sources` folder (without extension).
pub const BASE_STEM: &str = "base";
/// Side of the thumbnail, in pixels.
pub const THUMBNAIL_SIZE: u32 = 512;
pub(crate) const VERSION: u32 = 1;

#[derive(Debug, thiserror::Error)]
pub enum LibraryError {
    #[error("i/o error: {0}")]
    Io(#[from] std::io::Error),
    #[error("unreadable project file: {0}")]
    Format(String),
    #[error("project file version {0} is newer than this editor")]
    Version(u32),
    #[error("not a livery folder: {0}")]
    NotAProject(PathBuf),
    #[error("image not written: {0}")]
    Image(String),
    #[error("archive: {0}")]
    Archive(String),
}

/// The template a livery is made for: its file name, and where it was when last opened.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TemplateRef {
    pub file: String,
    pub path: PathBuf,
}

/// Content of `livree.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LiveryProject {
    pub version: u32,
    pub name: String,
    /// Readable car name: `BMW M4 LMGT3`.
    pub car: String,
    pub template: TemplateRef,
    /// Base image the layers are drawn on (`sources/base.tga`), relative to the folder.
    #[serde(default)]
    pub livery: Option<String>,
    #[serde(default)]
    pub livery_hidden: bool,
    /// Template layers shown although the PSD hides them, and the reverse.
    #[serde(default)]
    pub shown_layers: Vec<usize>,
    #[serde(default)]
    pub hidden_layers: Vec<usize>,
    /// The livery's own layers, bottom to top.
    #[serde(default)]
    pub layers: Vec<EditLayer>,
    /// Folders the layers are put in.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub folders: Vec<crate::folders::Folder>,
    /// Folders shown closed in the layer list (how the list was left).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub closed_folders: Vec<u32>,
    #[serde(default)]
    pub pins: Vec<Pin>,
    /// Strokes drawn for Claude over the texture (never exported).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub annotations: Vec<crate::annotations::Annotation>,
    /// What a review of the livery found, pinned on the texture (never exported).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub remarks: Vec<crate::remarks::Remark>,
    /// RFC 3339 with the local offset.
    pub created: String,
    pub modified: String,
}

impl LiveryProject {
    /// Class, car and variant tags, read from the template's file name.
    pub fn template_entry(&self) -> TemplateEntry {
        TemplateEntry::from_path(PathBuf::from(&self.template.file), 0)
    }

    /// Where the template is now: where it was, else the same file in the templates folder.
    pub fn resolve_template(&self, templates_dir: Option<&Path>) -> Option<PathBuf> {
        if self.template.path.is_file() {
            return Some(self.template.path.clone());
        }
        templates_dir
            .map(|d| d.join(&self.template.file))
            .filter(|p| p.is_file())
    }

    /// Visibility of the template layers for this livery.
    pub fn visibility(&self, default: &[bool]) -> Vec<bool> {
        let mut v = default.to_vec();
        for &i in &self.shown_layers {
            if let Some(x) = v.get_mut(i) {
                *x = true;
            }
        }
        for &i in &self.hidden_layers {
            if let Some(x) = v.get_mut(i) {
                *x = false;
            }
        }
        v
    }

    /// Records the layers whose visibility differs from the PSD's.
    pub fn set_visibility(&mut self, default: &[bool], current: &[bool]) {
        let differing = |want: bool| {
            default
                .iter()
                .zip(current)
                .enumerate()
                .filter(|(_, (d, c))| d != c && **c == want)
                .map(|(i, _)| i)
                .collect::<Vec<_>>()
        };
        self.shown_layers = differing(true);
        self.hidden_layers = differing(false);
    }
}

/// A livery of the library: its folder and its project.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub dir: PathBuf,
    pub project: LiveryProject,
}

impl Entry {
    pub fn thumbnail(&self) -> Option<PathBuf> {
        Some(self.dir.join(THUMBNAIL_FILE)).filter(|p| p.is_file())
    }

    /// The livery image, if the project has one and the file is there.
    pub fn livery_path(&self) -> Option<PathBuf> {
        let file = self.project.livery.as_ref()?;
        Some(self.dir.join(file)).filter(|p| p.is_file())
    }
}

/// Default library: `%USERPROFILE%\LMUEditor\Livrées` (outside OneDrive: liveries are big
/// files rewritten often).
pub fn default_dir() -> PathBuf {
    crate::dirs::home()
        .unwrap_or_else(std::env::temp_dir)
        .join("LMUEditor")
        .join("Livrées")
}

/// A name usable as a Windows folder: no reserved character, no trailing dot or space.
pub fn safe_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => ' ',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect();
    let mut out = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    out = out.trim_end_matches(['.', ' ']).chars().take(80).collect();
    let out = out.trim_end_matches(['.', ' ']).to_owned();
    let reserved = [
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
        "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ];
    let stem = out.split('.').next().unwrap_or("").to_ascii_uppercase();
    if out.is_empty() {
        "Sans nom".to_owned()
    } else if reserved.contains(&stem.as_str()) {
        format!("_{out}")
    } else {
        out
    }
}

/// `<parent>/<name>`, or `<name> (2)`, `(3)`… if taken.
pub(crate) fn free_dir(parent: &Path, name: &str) -> PathBuf {
    let name = safe_name(name);
    let first = parent.join(&name);
    if !first.exists() {
        return first;
    }
    (2..)
        .map(|n| parent.join(format!("{name} ({n})")))
        .find(|p| !p.exists())
        .expect("a free folder name")
}

pub(crate) fn read(dir: &Path) -> Result<LiveryProject, LibraryError> {
    let bytes = match std::fs::read(dir.join(PROJECT_FILE)) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(LibraryError::NotAProject(dir.to_path_buf()));
        }
        Err(e) => return Err(e.into()),
    };
    let p: LiveryProject =
        serde_json::from_slice(&bytes).map_err(|e| LibraryError::Format(e.to_string()))?;
    if p.version > VERSION {
        return Err(LibraryError::Version(p.version));
    }
    Ok(p)
}

pub(crate) fn write(dir: &Path, project: &LiveryProject) -> Result<(), LibraryError> {
    std::fs::create_dir_all(dir)?;
    let json =
        serde_json::to_vec_pretty(project).map_err(|e| LibraryError::Format(e.to_string()))?;
    // Through a temporary file, so a crash never leaves half a project.
    let tmp = dir.join(format!("{PROJECT_FILE}.tmp"));
    std::fs::write(&tmp, json)?;
    std::fs::rename(tmp, dir.join(PROJECT_FILE))?;
    Ok(())
}

/// Reads the project of a livery folder.
pub fn load(dir: &Path) -> Result<Entry, LibraryError> {
    Ok(Entry {
        dir: dir.to_path_buf(),
        project: read(dir)?,
    })
}

/// Writes the project, dated now.
pub fn save(dir: &Path, project: &mut LiveryProject) -> Result<(), LibraryError> {
    project.modified = pins::now();
    write(dir, project)
}

/// Every livery of the library, most recently modified first. Folders that are not liveries
/// (or cannot be read) are skipped.
pub fn list(root: &Path) -> Vec<Entry> {
    let subdirs = |dir: &Path| -> Vec<PathBuf> {
        std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect()
    };
    let mut entries = Vec::new();
    let mut visit = |dir: PathBuf| -> bool {
        match load(&dir) {
            Ok(e) => {
                entries.push(e);
                true
            }
            Err(LibraryError::NotAProject(_)) => false,
            Err(e) => {
                tracing::warn!(dir = %dir.display(), error = %e, "livery skipped");
                true
            }
        }
    };
    for car in subdirs(root) {
        // A livery directly under the library, or the car folders that hold them.
        if !visit(car.clone()) {
            for dir in subdirs(&car) {
                visit(dir);
            }
        }
    }
    entries.sort_by(|a, b| {
        b.project
            .modified
            .cmp(&a.project.modified)
            .then_with(|| a.project.name.cmp(&b.project.name))
    });
    entries
}

/// Creates the folder of a new livery for a template: `<root>/<car>/<name>`.
pub fn create(root: &Path, name: &str, template: &Path) -> Result<Entry, LibraryError> {
    let entry = TemplateEntry::from_path(template.to_path_buf(), 0);
    let name = name.trim();
    let name = if name.is_empty() { "Sans nom" } else { name };
    let car_dir = root.join(safe_name(&entry.name));
    std::fs::create_dir_all(&car_dir)?;
    let dir = free_dir(&car_dir, name);
    std::fs::create_dir_all(dir.join(SOURCES_DIR))?;
    let now = pins::now();
    let project = LiveryProject {
        version: VERSION,
        name: name.to_owned(),
        car: entry.name,
        template: TemplateRef {
            file: template
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            path: template.to_path_buf(),
        },
        livery: None,
        livery_hidden: false,
        shown_layers: Vec::new(),
        hidden_layers: Vec::new(),
        layers: Vec::new(),
        folders: Vec::new(),
        closed_folders: Vec::new(),
        pins: Vec::new(),
        annotations: Vec::new(),
        remarks: Vec::new(),
        created: now.clone(),
        modified: now,
    };
    write(&dir, &project)?;
    Ok(Entry { dir, project })
}

/// Creates a livery from an existing image (a `customskin.tga` of the game, with its region
/// map): a new livery whose base image is a copy of it.
pub fn create_from_image(
    root: &Path,
    name: &str,
    template: &Path,
    image: &Path,
) -> Result<Entry, LibraryError> {
    let mut entry = create(root, name, template)?;
    let file = import_livery(&entry.dir, image)?;
    entry.project.livery = Some(file);
    save(&entry.dir, &mut entry.project)?;
    Ok(entry)
}

/// Renames a livery: its name, and its folder to match.
pub fn rename(dir: &Path, new_name: &str) -> Result<Entry, LibraryError> {
    let mut project = read(dir)?;
    let new_name = new_name.trim();
    if new_name.is_empty() || new_name == project.name {
        return Ok(Entry {
            dir: dir.to_path_buf(),
            project,
        });
    }
    let parent = dir.parent().unwrap_or(Path::new("."));
    let same_folder = dir
        .file_name()
        .is_some_and(|n| n.to_string_lossy() == safe_name(new_name));
    let new_dir = if same_folder {
        dir.to_path_buf()
    } else {
        let target = free_dir(parent, new_name);
        std::fs::rename(dir, &target)?;
        target
    };
    project.name = new_name.to_owned();
    save(&new_dir, &mut project)?;
    Ok(Entry {
        dir: new_dir,
        project,
    })
}

fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

/// Copies a livery (all its files) under a new name, next to the original.
pub fn duplicate(dir: &Path, new_name: &str) -> Result<Entry, LibraryError> {
    let mut project = read(dir)?;
    let new_name = new_name.trim();
    let new_name = if new_name.is_empty() {
        project.name.as_str()
    } else {
        new_name
    }
    .to_owned();
    let new_dir = free_dir(dir.parent().unwrap_or(Path::new(".")), &new_name);
    copy_dir(dir, &new_dir)?;
    project.name = new_name;
    project.created = pins::now();
    save(&new_dir, &mut project)?;
    Ok(Entry {
        dir: new_dir,
        project,
    })
}

fn remove_if_present(path: &Path) -> std::io::Result<()> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// Copies an image (and its region map) into the livery's `sources` folder as its base image,
/// `sources/base.<ext>`, and returns that path to record in the project. A file already in
/// the livery's folder is used where it is.
pub fn import_livery(dir: &Path, source: &Path) -> Result<String, LibraryError> {
    if let (Ok(d), Ok(s)) = (dir.canonicalize(), source.canonicalize())
        && let Ok(rel) = s.strip_prefix(&d)
    {
        return Ok(rel.to_string_lossy().replace('\\', "/"));
    }
    let ext = source
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_else(|| "tga".to_owned());
    let sources = dir.join(SOURCES_DIR);
    std::fs::create_dir_all(&sources)?;
    let region = sources.join(format!("{BASE_STEM}_region.{ext}"));
    match livery::region_path(source) {
        Some(r) => {
            std::fs::copy(r, &region)?;
        }
        // The previous image's region map does not describe the new one.
        None => remove_if_present(&region)?,
    }
    std::fs::copy(source, sources.join(format!("{BASE_STEM}.{ext}")))?;
    Ok(format!("{SOURCES_DIR}/{BASE_STEM}.{ext}"))
}

/// Copies a file (a logo, a font) into the livery's `sources` folder and returns its path
/// relative to the folder. Another file of the same name is not overwritten: the copy gets
/// a free name. A file already in the livery's folder is used where it is.
pub fn import_source(dir: &Path, source: &Path) -> Result<String, LibraryError> {
    if let (Ok(d), Ok(s)) = (dir.canonicalize(), source.canonicalize())
        && let Ok(rel) = s.strip_prefix(&d)
    {
        return Ok(rel.to_string_lossy().replace('\\', "/"));
    }
    let sources = dir.join(SOURCES_DIR);
    std::fs::create_dir_all(&sources)?;
    let stem = source
        .file_stem()
        .map(|s| safe_name(&s.to_string_lossy()))
        .unwrap_or_else(|| "fichier".to_owned());
    let ext = source
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy().to_lowercase()))
        .unwrap_or_default();
    let bytes = std::fs::read(source)?;
    let mut n = 1;
    loop {
        let name = if n == 1 {
            format!("{stem}{ext}")
        } else {
            format!("{stem} ({n}){ext}")
        };
        let target = sources.join(&name);
        match std::fs::read(&target) {
            Ok(existing) if existing == bytes => return Ok(format!("{SOURCES_DIR}/{name}")),
            Ok(_) => n += 1,
            Err(_) => {
                std::fs::write(&target, &bytes)?;
                return Ok(format!("{SOURCES_DIR}/{name}"));
            }
        }
    }
}

/// Older projects kept their base image as `customskin.<ext>` at the root of the folder,
/// where the export now goes: it moves to `sources/base.<ext>`. Returns true if it moved.
pub fn migrate_base(dir: &Path, project: &mut LiveryProject) -> Result<bool, LibraryError> {
    let Some(file) = project.livery.clone() else {
        return Ok(false);
    };
    let path = Path::new(&file);
    let at_root = path.components().count() == 1;
    let is_skin = path
        .file_stem()
        .is_some_and(|s| s.to_string_lossy().eq_ignore_ascii_case(SKIN_STEM));
    if !at_root || !is_skin {
        return Ok(false);
    }
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_else(|| "tga".to_owned());
    let sources = dir.join(SOURCES_DIR);
    std::fs::create_dir_all(&sources)?;
    let old = dir.join(&file);
    if let Some(region) = livery::region_path(&old) {
        std::fs::rename(region, sources.join(format!("{BASE_STEM}_region.{ext}")))?;
    }
    if old.is_file() {
        std::fs::rename(&old, sources.join(format!("{BASE_STEM}.{ext}")))?;
    }
    project.livery = Some(format!("{SOURCES_DIR}/{BASE_STEM}.{ext}"));
    Ok(true)
}

/// Writes the thumbnail of a livery from a square RGBA image.
pub fn save_thumbnail(dir: &Path, size: u32, rgba: &[u8]) -> Result<(), LibraryError> {
    let tmp = dir.join("apercu.tmp.png");
    image::save_buffer(&tmp, rgba, size, size, image::ExtendedColorType::Rgba8)
        .map_err(|e| LibraryError::Image(e.to_string()))?;
    std::fs::rename(tmp, dir.join(THUMBNAIL_FILE))?;
    Ok(())
}

/// Day of a project date (`2026-11-30T11:05:00+01:00` -> (2026, 11, 30)).
pub fn day_of(date: &str) -> Option<(u32, u32, u32)> {
    let mut parts = date.get(..10)?.split('-');
    let y = parts.next()?.parse().ok()?;
    let m = parts.next()?.parse().ok()?;
    let d = parts.next()?.parse().ok()?;
    ((1..=12).contains(&m) && (1..=31).contains(&d)).then_some((y, m, d))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("lmueditor-lib-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    const BMW: &str = "Template_GT3_BMWM4LMGT3_2025.psd";

    #[test]
    fn folder_names_are_safe() {
        assert_eq!(safe_name("Raccoon Racing Club"), "Raccoon Racing Club");
        assert_eq!(safe_name("  a/b\\c: d?  "), "a b c d");
        assert_eq!(safe_name("fin. "), "fin");
        assert_eq!(safe_name("   "), "Sans nom");
        assert_eq!(safe_name("con"), "_con");
        assert_eq!(safe_name("Écurie n°87"), "Écurie n°87");
        assert_eq!(safe_name(&"x".repeat(200)).len(), 80);
    }

    #[test]
    fn create_save_and_list() {
        let root = temp("create");
        let templates = root.join("templates");
        std::fs::create_dir_all(&templates).unwrap();
        let psd = templates.join(BMW);
        std::fs::write(&psd, b"psd").unwrap();
        let lib = root.join("lib");

        let a = create(&lib, "Raccoon", &psd).unwrap();
        assert_eq!(a.dir, lib.join("BMW M4 LMGT3").join("Raccoon"));
        assert!(a.dir.join(SOURCES_DIR).is_dir());
        assert_eq!(a.project.car, "BMW M4 LMGT3");
        assert_eq!(a.project.template.file, BMW);
        assert_eq!(a.project.template_entry().tags, ["2025"]);
        // Same name again: another folder, nothing overwritten.
        let b = create(&lib, "Raccoon", &psd).unwrap();
        assert_eq!(b.dir, lib.join("BMW M4 LMGT3").join("Raccoon (2)"));

        let mut p = a.project.clone();
        p.pins.push(Pin {
            id: "p1".into(),
            x: 446,
            y: 3135,
            piece: Some(38),
            comment: "elf ici".into(),
            created: pins::now(),
        });
        p.set_visibility(&[true, true, false, false], &[true, false, true, false]);
        assert_eq!(
            (&p.shown_layers[..], &p.hidden_layers[..]),
            (&[2][..], &[1][..])
        );
        p.modified = "2000-01-01T00:00:00+01:00".into();
        save(&a.dir, &mut p).unwrap();
        assert_ne!(p.modified, "2000-01-01T00:00:00+01:00");
        assert_eq!(load(&a.dir).unwrap().project, p);
        assert_eq!(
            p.visibility(&[true, true, false, false]),
            [true, false, true, false]
        );

        // Folders that are not liveries are ignored; a newer project file is skipped.
        std::fs::create_dir_all(lib.join("BMW M4 LMGT3").join("brouillons")).unwrap();
        std::fs::create_dir_all(lib.join("vide")).unwrap();
        let names: Vec<_> = list(&lib).into_iter().map(|e| e.dir).collect();
        assert_eq!(names.len(), 2);
        assert!(names.contains(&a.dir) && names.contains(&b.dir));
        assert!(list(&root.join("nowhere")).is_empty());

        // The template is found again in the templates folder after it moved.
        let moved = root.join("elsewhere");
        std::fs::create_dir_all(&moved).unwrap();
        std::fs::rename(&psd, moved.join(BMW)).unwrap();
        assert_eq!(p.resolve_template(None), None);
        assert_eq!(p.resolve_template(Some(&moved)), Some(moved.join(BMW)));
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn rename_duplicate_and_import() {
        let root = temp("rename");
        let lib = root.join("lib");
        let a = create(&lib, "Première", Path::new(BMW)).unwrap();
        std::fs::write(a.dir.join(SOURCES_DIR).join("logo.png"), b"logo").unwrap();

        // Import: copied as sources/base.<ext> with its region map.
        let out = root.join("out");
        std::fs::create_dir_all(&out).unwrap();
        std::fs::write(out.join("v3.TGA"), b"skin").unwrap();
        std::fs::write(out.join("v3_region.TGA"), b"region").unwrap();
        assert_eq!(
            import_livery(&a.dir, &out.join("v3.TGA")).unwrap(),
            "sources/base.tga"
        );
        let base = a.dir.join(SOURCES_DIR);
        assert_eq!(std::fs::read(base.join("base.tga")).unwrap(), b"skin");
        assert_eq!(
            std::fs::read(base.join("base_region.tga")).unwrap(),
            b"region"
        );
        // Already in the folder: nothing copied, its own path is kept.
        std::fs::write(base.join("essai.png"), b"png").unwrap();
        assert_eq!(
            import_livery(&a.dir, &base.join("essai.png")).unwrap(),
            "sources/essai.png"
        );
        // An image without a region map removes the stale one.
        std::fs::write(out.join("v4.tga"), b"skin4").unwrap();
        import_livery(&a.dir, &out.join("v4.tga")).unwrap();
        assert!(!base.join("base_region.tga").exists());

        // A project of the first version: its customskin.tga moves to sources/base.tga.
        std::fs::write(a.dir.join("customskin.tga"), b"old").unwrap();
        std::fs::write(a.dir.join("customskin_region.tga"), b"oldregion").unwrap();
        let mut p = load(&a.dir).unwrap().project;
        p.livery = Some("customskin.tga".into());
        assert!(migrate_base(&a.dir, &mut p).unwrap());
        assert_eq!(p.livery.as_deref(), Some("sources/base.tga"));
        assert_eq!(std::fs::read(base.join("base.tga")).unwrap(), b"old");
        assert_eq!(
            std::fs::read(base.join("base_region.tga")).unwrap(),
            b"oldregion"
        );
        assert!(!a.dir.join("customskin.tga").exists());
        assert!(!migrate_base(&a.dir, &mut p).unwrap());

        // Logos: copied into sources, a different file of the same name gets another name.
        std::fs::write(out.join("badge.PNG"), b"one").unwrap();
        assert_eq!(
            import_source(&a.dir, &out.join("badge.PNG")).unwrap(),
            "sources/badge.png"
        );
        assert_eq!(
            import_source(&a.dir, &out.join("badge.PNG")).unwrap(),
            "sources/badge.png"
        );
        let other = root.join("other");
        std::fs::create_dir_all(&other).unwrap();
        std::fs::write(other.join("badge.png"), b"two").unwrap();
        assert_eq!(
            import_source(&a.dir, &other.join("badge.png")).unwrap(),
            "sources/badge (2).png"
        );
        assert_eq!(std::fs::read(base.join("badge.png")).unwrap(), b"one");

        let renamed = rename(&a.dir, "Deuxième : la suite").unwrap();
        assert_eq!(renamed.project.name, "Deuxième : la suite");
        assert_eq!(
            renamed.dir,
            lib.join("BMW M4 LMGT3").join("Deuxième la suite")
        );
        assert!(!a.dir.exists());
        assert!(renamed.dir.join(SOURCES_DIR).join("base.tga").is_file());

        let copy = duplicate(&renamed.dir, "Copie").unwrap();
        assert_eq!(copy.project.name, "Copie");
        assert_eq!(
            std::fs::read(copy.dir.join(SOURCES_DIR).join("logo.png")).unwrap(),
            b"logo"
        );
        assert!(renamed.dir.is_dir());
        assert_eq!(list(&lib).len(), 2);

        assert!(matches!(
            load(&root.join("out")),
            Err(LibraryError::NotAProject(_))
        ));
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_livery_from_an_image_of_the_game() {
        let root = temp("fromgame");
        let game = root.join("Liveries");
        std::fs::create_dir_all(&game).unwrap();
        std::fs::write(game.join("customskin.tga"), b"skin").unwrap();
        std::fs::write(game.join("customskin_region.tga"), b"region").unwrap();
        let e = create_from_image(
            &root.join("lib"),
            "Du jeu",
            Path::new(BMW),
            &game.join("customskin.tga"),
        )
        .unwrap();
        assert_eq!(e.project.livery.as_deref(), Some("sources/base.tga"));
        assert_eq!(e.livery_path(), Some(e.dir.join("sources/base.tga")));
        assert_eq!(
            std::fs::read(e.dir.join("sources/base_region.tga")).unwrap(),
            b"region"
        );
        assert_eq!(load(&e.dir).unwrap().project.livery, e.project.livery);
        // The game's files are left as they are.
        assert!(game.join("customskin.tga").is_file());
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn thumbnail_and_dates() {
        let root = temp("thumb");
        save_thumbnail(&root, 2, &[255u8; 16]).unwrap();
        let img = image::open(root.join(THUMBNAIL_FILE)).unwrap();
        assert_eq!((img.width(), img.height()), (2, 2));
        assert_eq!(day_of("2026-11-30T11:05:00+01:00"), Some((2026, 11, 30)));
        assert_eq!(day_of("hier"), None);
        std::fs::remove_dir_all(&root).unwrap();
    }
}

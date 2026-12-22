//! Sharing a livery with a friend: the whole livery in one `.zip` file, that the friend
//! opens in their own LMUEditor to go on working on it.
//!
//! ```text
//! Raccoon Racing Club.zip
//!   Raccoon Racing Club/
//!     livree.json          the project, its file paths made relative to the folder
//!     sources/...          ...and every other file of the livery folder, but the
//!                          exported customskin.tga (the friend's export makes it again)
//!     sources/partage/     the files a layer took from outside the folder (a logo)
//!     sources/polices/     the fonts the friend may not have
//! ```
//!
//! The template PSD is not in it: it is the game's, the friend has it. The conversation with
//! Claude (`discussion.json`) stays with its author.

use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};

use crate::edit::{self, Kind};
use crate::library::{self, Entry, LibraryError, LiveryProject, PROJECT_FILE, SOURCES_DIR};
use crate::pins;

/// Extension of a shared livery.
pub const EXTENSION: &str = "zip";
/// Folder of `sources` for the files a layer took from outside the livery folder.
pub const OUTSIDE_DIR: &str = "partage";
/// Folder of `sources` for the fonts that travel with the livery.
pub const FONTS_DIR: &str = "polices";
/// Files of a livery folder that are not shared: the conversation with Claude, and the
/// temporary files of a save under way.
const PRIVATE: &[&str] = &["discussion.json"];

/// What an export did.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Shared {
    /// Files written in the archive, the project included.
    pub files: usize,
    /// Fonts added because the friend may not have them.
    pub fonts: Vec<String>,
    /// Files the livery uses that were not found: the friend will miss them too.
    pub missing: Vec<String>,
}

fn archive_error(e: impl std::fmt::Display) -> LibraryError {
    LibraryError::Archive(e.to_string())
}

/// Every file of a folder, as paths relative to it (`/` separators), sorted.
fn files_of(dir: &Path) -> std::io::Result<Vec<String>> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<String>) -> std::io::Result<()> {
        for entry in std::fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            if entry.file_type()?.is_dir() {
                walk(root, &path, out)?;
            } else if let Ok(rel) = path.strip_prefix(root) {
                out.push(rel.to_string_lossy().replace('\\', "/"));
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out)?;
    out.sort();
    Ok(out)
}

/// The livery the export writes at the top of the folder (`customskin.tga` and its region
/// map): left out of the archive, the friend's export makes it again from the layers. Each
/// one weighs as much as the texture, about 50 MB at 4096 × 4096.
fn is_export(file: &str) -> bool {
    !file.contains('/')
        && Path::new(file).file_stem().is_some_and(|s| {
            let s = s.to_string_lossy().to_ascii_lowercase();
            s == library::SKIN_STEM || s == format!("{}_region", library::SKIN_STEM)
        })
}

/// A base image and its region map (`customskin.tga`, `customskin_region.tga`).
fn livery_files(file: &str) -> Vec<String> {
    let p = Path::new(file);
    let mut out = vec![file.to_owned()];
    if let (Some(stem), Some(ext)) = (p.file_stem(), p.extension()) {
        let region = format!(
            "{}_region.{}",
            stem.to_string_lossy(),
            ext.to_string_lossy()
        );
        out.push(match file.rsplit_once('/') {
            Some((dir, _)) => format!("{dir}/{region}"),
            None => region,
        });
    }
    out
}

/// A path of the livery folder, relative and inside it (`sources/logo.png`).
fn inside(file: &str) -> bool {
    let p = Path::new(file);
    !p.is_absolute()
        && p.components()
            .all(|c| matches!(c, Component::Normal(_) | Component::CurDir))
}

/// A name for a file from outside, under `sources/<sub>/`, not yet taken.
fn free_name(taken: &[String], sub: &str, source: &Path) -> String {
    let stem = source
        .file_stem()
        .map(|s| library::safe_name(&s.to_string_lossy()))
        .unwrap_or_else(|| "fichier".to_owned());
    let ext = source
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy().to_lowercase()))
        .unwrap_or_default();
    (1..)
        .map(|n| {
            let name = if n == 1 {
                format!("{stem}{ext}")
            } else {
                format!("{stem} ({n}){ext}")
            };
            format!("{SOURCES_DIR}/{sub}/{name}")
        })
        .find(|p| !taken.iter().any(|t| t.eq_ignore_ascii_case(p)))
        .expect("a free name")
}

/// Writes the livery of `dir` in one archive, `out`, for a friend to open with
/// [`import`]. Files a layer takes from elsewhere on this machine (a logo, a font that is
/// not one of the usual ones) are put in the archive, and the project points to them there.
pub fn export(dir: &Path, out: &Path) -> Result<Shared, LibraryError> {
    let mut project = library::read(dir)?;
    let mut report = Shared::default();
    let base = project.livery.as_deref().map(|f| f.replace('\\', "/"));
    let mut paths: Vec<String> = files_of(dir)?
        .into_iter()
        .filter(|f| {
            f != PROJECT_FILE
                && !PRIVATE.contains(&f.as_str())
                && !f.ends_with(".tmp")
                && !f.ends_with(".tmp.png")
                && (!is_export(f) || base.as_deref().is_some_and(|b| livery_files(b).contains(f)))
        })
        .collect();
    // (path in the archive, file on this machine) of the files from outside the folder.
    let mut outside: Vec<(String, PathBuf)> = Vec::new();
    let mut bring = |paths: &mut Vec<String>, sub: &str, source: PathBuf| -> String {
        if let Some((name, _)) = outside.iter().find(|(_, s)| *s == source) {
            return name.clone();
        }
        let name = free_name(paths, sub, &source);
        paths.push(name.clone());
        outside.push((name.clone(), source));
        name
    };
    let font_dirs = edit::font_dirs();
    for layer in &mut project.layers {
        match &mut layer.kind {
            Kind::Image { file, .. } => {
                if inside(file) {
                    if !dir.join(&*file).is_file() {
                        report.missing.push(file.clone());
                    }
                } else if Path::new(file).is_file() {
                    *file = bring(&mut paths, OUTSIDE_DIR, PathBuf::from(&*file));
                } else {
                    report.missing.push(file.clone());
                }
            }
            Kind::Text { font, .. } => {
                let bare = Path::new(font.as_str()).components().count() == 1
                    && !Path::new(font.as_str()).is_absolute();
                if bare {
                    // A font of the system: the usual ones are on every machine, the others
                    // travel with the livery (unless it is one of the livery folder).
                    if edit::is_common_font(font) || dir.join(&*font).is_file() {
                        continue;
                    }
                    match font_dirs
                        .iter()
                        .map(|d| d.join(&*font))
                        .find(|p| p.is_file())
                    {
                        Some(path) => {
                            report.fonts.push(font.clone());
                            *font = bring(&mut paths, FONTS_DIR, path);
                        }
                        None => report.missing.push(font.clone()),
                    }
                } else if inside(font) {
                    if !dir.join(&*font).is_file() {
                        report.missing.push(font.clone());
                    }
                } else if Path::new(font.as_str()).is_file() {
                    report.fonts.push(font.clone());
                    *font = bring(&mut paths, FONTS_DIR, PathBuf::from(&*font));
                } else {
                    report.missing.push(font.clone());
                }
            }
            _ => {}
        }
    }
    report.missing.sort();
    report.missing.dedup();
    report.fonts.sort();
    report.fonts.dedup();

    let top = library::safe_name(&project.name);
    let json =
        serde_json::to_vec_pretty(&project).map_err(|e| LibraryError::Format(e.to_string()))?;
    // Through a temporary file: a failed export leaves no half archive where the user expects
    // the file.
    let tmp = out.with_extension(format!("{EXTENSION}.tmp"));
    let write = || -> Result<usize, LibraryError> {
        let file = std::fs::File::create(&tmp)?;
        let mut zip = zip::ZipWriter::new(std::io::BufWriter::new(file));
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .large_file(true);
        zip.start_file(format!("{top}/{PROJECT_FILE}"), options)
            .map_err(archive_error)?;
        zip.write_all(&json)?;
        let mut count = 1;
        for path in &paths {
            let source = outside
                .iter()
                .find(|(name, _)| name == path)
                .map(|(_, s)| s.clone())
                .unwrap_or_else(|| dir.join(path));
            let mut file = std::fs::File::open(&source)?;
            zip.start_file(format!("{top}/{path}"), options)
                .map_err(archive_error)?;
            std::io::copy(&mut file, &mut zip)?;
            count += 1;
        }
        zip.finish().map_err(archive_error)?.flush()?;
        Ok(count)
    };
    match write() {
        Ok(count) => {
            std::fs::rename(&tmp, out)?;
            report.files = count;
            tracing::info!(dir = %dir.display(), out = %out.display(), files = count, "livery shared");
            Ok(report)
        }
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            Err(e)
        }
    }
}

/// Name offered for the archive of a livery: `Raccoon Racing Club.zip`.
pub fn file_name(project: &LiveryProject) -> String {
    format!("{}.{EXTENSION}", library::safe_name(&project.name))
}

/// Opens a livery shared with [`export`] as a new livery of the library, under
/// `<root>/<car>/<name>` (`<name> (2)` if taken). The template is looked for where the
/// friend had it, then in `templates_dir` by its file name.
pub fn import(
    root: &Path,
    archive: &Path,
    templates_dir: Option<&Path>,
) -> Result<Entry, LibraryError> {
    let file = std::fs::File::open(archive)?;
    let mut zip = zip::ZipArchive::new(std::io::BufReader::new(file)).map_err(archive_error)?;
    // The project: the `livree.json` closest to the top of the archive.
    let mut found: Option<(usize, PathBuf)> = None;
    for i in 0..zip.len() {
        let entry = zip.by_index(i).map_err(archive_error)?;
        let Some(path) = entry.enclosed_name() else {
            continue;
        };
        if entry.is_file()
            && path.file_name().is_some_and(|n| n == PROJECT_FILE)
            && found
                .as_ref()
                .is_none_or(|(_, p)| path.components().count() < p.components().count())
        {
            found = Some((i, path));
        }
    }
    let Some((index, project_path)) = found else {
        return Err(LibraryError::NotAProject(archive.to_path_buf()));
    };
    let prefix = project_path.parent().unwrap_or(Path::new("")).to_path_buf();
    let mut json = Vec::new();
    zip.by_index(index)
        .map_err(archive_error)?
        .read_to_end(&mut json)?;
    let mut project: LiveryProject =
        serde_json::from_slice(&json).map_err(|e| LibraryError::Format(e.to_string()))?;
    if project.version > library::VERSION {
        return Err(LibraryError::Version(project.version));
    }

    let car_dir = root.join(library::safe_name(&project.car));
    std::fs::create_dir_all(&car_dir)?;
    let dir = library::free_dir(&car_dir, &project.name);
    std::fs::create_dir_all(dir.join(SOURCES_DIR))?;
    let extract = |zip: &mut zip::ZipArchive<_>| -> Result<(), LibraryError> {
        for i in 0..zip.len() {
            let mut entry = zip.by_index(i).map_err(archive_error)?;
            // `enclosed_name` refuses any path that would leave the folder (`../`, `C:\`).
            let Some(path) = entry.enclosed_name() else {
                continue;
            };
            let Ok(rel) = path.strip_prefix(&prefix) else {
                continue;
            };
            if !entry.is_file() || rel == Path::new(PROJECT_FILE) || rel.as_os_str().is_empty() {
                continue;
            }
            let target = dir.join(rel);
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let mut out = std::fs::File::create(&target)?;
            std::io::copy(&mut entry, &mut out)?;
        }
        Ok(())
    };
    if let Err(e) = extract(&mut zip) {
        let _ = std::fs::remove_dir_all(&dir);
        return Err(e);
    }
    // The friend's template, where it is on this machine.
    if let Some(path) = project.resolve_template(templates_dir) {
        project.template.path = path;
    } else if let Some(d) = templates_dir {
        project.template.path = d.join(&project.template.file);
    }
    project.modified = pins::now();
    if let Err(e) = library::write(&dir, &project) {
        let _ = std::fs::remove_dir_all(&dir);
        return Err(e);
    }
    tracing::info!(archive = %archive.display(), dir = %dir.display(), "shared livery imported");
    Ok(Entry { dir, project })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::{EditLayer, Placement};

    fn temp(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("lmueditor-share-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    const BMW: &str = "Template_GT3_BMWM4LMGT3_2025.psd";

    fn layer(id: u32, kind: Kind) -> EditLayer {
        EditLayer {
            id,
            name: format!("calque {id}"),
            visible: true,
            opacity: 1.0,
            kind,
            material: None,
            mirror: None,
            material_only: false,
            style: Default::default(),
        }
    }

    #[test]
    fn a_shared_livery_opens_on_another_machine() {
        let base = temp("roundtrip");
        let (mine, theirs) = (base.join("moi"), base.join("ami"));
        let templates = base.join("templates");
        std::fs::create_dir_all(&templates).unwrap();
        std::fs::write(templates.join(BMW), b"psd").unwrap();

        // My livery: a logo in its folder, a logo taken from elsewhere, my chat with Claude.
        let mut entry = library::create(
            &mine,
            "Raccoon Racing Club",
            &base.join("ailleurs").join(BMW),
        )
        .unwrap();
        std::fs::write(entry.dir.join("sources/logo.png"), b"logo").unwrap();
        std::fs::write(entry.dir.join("customskin.tga"), b"tga").unwrap();
        std::fs::write(entry.dir.join("discussion.json"), b"{}").unwrap();
        let elsewhere = base.join("Bureau").join("sponsor.PNG");
        std::fs::create_dir_all(elsewhere.parent().unwrap()).unwrap();
        std::fs::write(&elsewhere, b"sponsor").unwrap();
        let image = |file: &str| Kind::Image {
            file: file.to_owned(),
            width: 100.0,
            place: Placement {
                x: 10.0,
                y: 10.0,
                rotation: 0.0,
                clip: Default::default(),
                sticker: true,
                warp: Default::default(),
            },
            remove_background: false,
            recolor: None,
            outline: None,
            shadow: None,
        };
        entry.project.layers = vec![
            layer(1, image("sources/logo.png")),
            layer(2, image(&elsewhere.to_string_lossy())),
            layer(3, image(&elsewhere.to_string_lossy())),
            layer(4, image("sources/absent.png")),
        ];
        library::save(&entry.dir, &mut entry.project).unwrap();

        let out = base.join(file_name(&entry.project));
        let report = export(&entry.dir, &out).unwrap();
        assert_eq!(report.missing, vec!["sources/absent.png".to_owned()]);
        // The project and the two logos; not the conversation, nor the exported skin (the
        // friend's export makes it again).
        assert_eq!(report.files, 3);

        let got = import(&theirs, &out, Some(&templates)).unwrap();
        assert_eq!(
            got.dir,
            theirs.join("BMW M4 LMGT3").join("Raccoon Racing Club")
        );
        assert_eq!(got.project.name, "Raccoon Racing Club");
        assert_eq!(got.project.template.path, templates.join(BMW));
        assert!(!got.dir.join("discussion.json").exists());
        assert!(!got.dir.join("customskin.tga").exists());
        assert_eq!(
            std::fs::read(got.dir.join("sources/logo.png")).unwrap(),
            b"logo"
        );
        let files: Vec<String> = got
            .project
            .layers
            .iter()
            .map(|l| match &l.kind {
                Kind::Image { file, .. } => file.clone(),
                _ => unreachable!(),
            })
            .collect();
        assert_eq!(
            files,
            [
                "sources/logo.png",
                "sources/partage/sponsor.png",
                "sources/partage/sponsor.png",
                "sources/absent.png"
            ]
        );
        assert_eq!(
            std::fs::read(got.dir.join("sources/partage/sponsor.png")).unwrap(),
            b"sponsor"
        );
        // It is a livery of the friend's library, and opening it twice keeps both.
        assert_eq!(library::list(&theirs).len(), 1);
        let again = import(&theirs, &out, Some(&templates)).unwrap();
        assert_eq!(
            again.dir,
            theirs.join("BMW M4 LMGT3").join("Raccoon Racing Club (2)")
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn an_old_base_image_named_customskin_still_travels() {
        let base = temp("old-base");
        let mut entry = library::create(&base.join("lib"), "Ancienne", Path::new(BMW)).unwrap();
        std::fs::write(entry.dir.join("customskin.tga"), b"base").unwrap();
        std::fs::write(entry.dir.join("customskin_region.tga"), b"region").unwrap();
        entry.project.livery = Some("customskin.tga".into());
        library::save(&entry.dir, &mut entry.project).unwrap();
        let out = base.join("a.zip");
        assert_eq!(export(&entry.dir, &out).unwrap().files, 3);
        let got = import(&base.join("ami"), &out, None).unwrap();
        assert!(got.dir.join("customskin_region.tga").is_file());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn an_archive_cannot_write_outside_the_library() {
        let base = temp("slip");
        let out = base.join("piege.zip");
        {
            let mut zip = zip::ZipWriter::new(std::fs::File::create(&out).unwrap());
            let options = zip::write::SimpleFileOptions::default();
            let project = library::create(&base.join("src"), "Piège", Path::new(BMW))
                .unwrap()
                .project;
            zip.start_file("Piège/livree.json", options).unwrap();
            zip.write_all(&serde_json::to_vec(&project).unwrap())
                .unwrap();
            zip.start_file("Piège/../../evade.txt", options).unwrap();
            zip.write_all(b"x").unwrap();
            zip.finish().unwrap();
        }
        let root = base.join("lib");
        let got = import(&root, &out, None).unwrap();
        assert!(got.dir.join(PROJECT_FILE).is_file());
        assert!(!base.join("evade.txt").exists());
        assert!(!root.join("evade.txt").exists());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn a_zip_without_a_livery_is_refused() {
        let base = temp("none");
        let out = base.join("rien.zip");
        {
            let mut zip = zip::ZipWriter::new(std::fs::File::create(&out).unwrap());
            zip.start_file("a.txt", zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(b"x").unwrap();
            zip.finish().unwrap();
        }
        assert!(matches!(
            import(&base.join("lib"), &out, None),
            Err(LibraryError::NotAProject(_))
        ));
        let _ = std::fs::remove_dir_all(&base);
    }
}

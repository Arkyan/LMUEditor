//! The logo library: the user's logos (sponsors, makes, flags, numbers...), kept once for all
//! their liveries, in `%USERPROFILE%\LMUEditor\Logos`. A sub-folder is a category. A logo put
//! on a livery is copied into it: the library can change without breaking a livery.

use std::path::{Path, PathBuf};

use crate::library::safe_name;

/// Files the library holds.
pub const EXTENSIONS: &[&str] = &["svg", "png", "jpg", "jpeg", "tga", "bmp"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Logo {
    /// Its file name without extension ("TotalEnergies blanc").
    pub name: String,
    /// Its folder in the library ("Sponsors"; "" at the top).
    pub category: String,
    pub path: PathBuf,
}

impl Logo {
    /// A vector logo (SVG): sharp at any size.
    pub fn vector(&self) -> bool {
        has_ext(&self.path, &["svg"])
    }
}

/// Default library: `%USERPROFILE%\LMUEditor\Logos`.
pub fn default_dir() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("LMUEditor")
        .join("Logos")
}

fn has_ext(p: &Path, exts: &[&str]) -> bool {
    p.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| exts.iter().any(|x| x.eq_ignore_ascii_case(e)))
}

/// Whether a file can go in the library.
pub fn is_logo_file(p: &Path) -> bool {
    has_ext(p, EXTENSIONS)
}

/// The logos of the library (its folder and the folders in it, two levels deep), by category
/// then name.
pub fn list(dir: &Path) -> Vec<Logo> {
    let mut out = Vec::new();
    fn walk(root: &Path, dir: &Path, depth: u32, out: &mut Vec<Logo>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for e in entries.flatten() {
            let p = e.path();
            let hidden = e.file_name().to_string_lossy().starts_with('.');
            if hidden {
                continue;
            }
            if p.is_dir() {
                if depth < 2 {
                    walk(root, &p, depth + 1, out);
                }
            } else if is_logo_file(&p) {
                let category = p
                    .parent()
                    .and_then(|d| d.strip_prefix(root).ok())
                    .map(|c| c.to_string_lossy().replace('\\', "/"))
                    .unwrap_or_default();
                let name = p
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default();
                out.push(Logo {
                    name,
                    category,
                    path: p,
                });
            }
        }
    }
    walk(dir, dir, 0, &mut out);
    out.sort_by(|a, b| {
        (a.category.to_lowercase(), a.name.to_lowercase())
            .cmp(&(b.category.to_lowercase(), b.name.to_lowercase()))
    });
    out
}

/// The categories (folders) of the library, even empty ones, in order.
pub fn categories(dir: &Path) -> Vec<String> {
    let mut out: Vec<String> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir() && !e.file_name().to_string_lossy().starts_with('.'))
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    out.sort_by_key(|c| c.to_lowercase());
    out
}

/// Lower case, accents removed: "Équipe" finds "equipe".
pub(crate) fn fold(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'à' | 'â' | 'ä' | 'á' | 'À' | 'Â' | 'Ä' | 'Á' => 'a',
            'é' | 'è' | 'ê' | 'ë' | 'É' | 'È' | 'Ê' | 'Ë' => 'e',
            'î' | 'ï' | 'í' | 'Î' | 'Ï' => 'i',
            'ô' | 'ö' | 'ó' | 'Ô' | 'Ö' => 'o',
            'ù' | 'û' | 'ü' | 'ú' | 'Ù' | 'Û' | 'Ü' => 'u',
            'ç' | 'Ç' => 'c',
            c => c.to_ascii_lowercase(),
        })
        .collect()
}

/// The logos whose name or category hold every word of `query` (case and accents aside).
pub fn search<'a>(logos: &'a [Logo], query: &str) -> Vec<&'a Logo> {
    let words: Vec<String> = fold(query).split_whitespace().map(str::to_owned).collect();
    logos
        .iter()
        .filter(|l| {
            let hay = fold(&format!("{} {}", l.category, l.name));
            words.iter().all(|w| hay.contains(w.as_str()))
        })
        .collect()
}

/// The logo named `name` (case and accents aside), else the only one matching it.
pub fn find<'a>(logos: &'a [Logo], name: &str) -> Option<&'a Logo> {
    let n = fold(name.trim());
    logos
        .iter()
        .find(|l| fold(&l.name) == n || fold(&format!("{}/{}", l.category, l.name)) == n)
        .or_else(|| match search(logos, name).as_slice() {
            [one] => Some(*one),
            _ => None,
        })
}

/// Copies a file into the library, in `category` (made if needed; "" at the top), named
/// `name` (else as the file). A name taken gets " (2)", " (3)"... unless it is the same file.
pub fn add(dir: &Path, source: &Path, category: &str, name: Option<&str>) -> std::io::Result<Logo> {
    if !is_logo_file(source) {
        return Err(std::io::Error::other(format!(
            "{}: not an image the library takes (SVG, PNG, JPEG, TGA, BMP)",
            source.display()
        )));
    }
    let category = category
        .split(['/', '\\'])
        .filter(|c| !c.trim().is_empty())
        .map(safe_name)
        .collect::<Vec<_>>()
        .join("/");
    let folder = if category.is_empty() {
        dir.to_path_buf()
    } else {
        dir.join(&category)
    };
    std::fs::create_dir_all(&folder)?;
    let stem = name
        .filter(|n| !n.trim().is_empty())
        .map(safe_name)
        .or_else(|| source.file_stem().map(|s| safe_name(&s.to_string_lossy())))
        .unwrap_or_else(|| "logo".to_owned());
    let ext = source
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let bytes = std::fs::read(source)?;
    let mut n = 1;
    loop {
        let file = if n == 1 {
            format!("{stem}.{ext}")
        } else {
            format!("{stem} ({n}).{ext}")
        };
        let target = folder.join(&file);
        match std::fs::read(&target) {
            Ok(existing) if existing == bytes => break,
            Ok(_) => n += 1,
            Err(_) => {
                std::fs::write(&target, &bytes)?;
                break;
            }
        }
    }
    let file = if n == 1 {
        format!("{stem}.{ext}")
    } else {
        format!("{stem} ({n}).{ext}")
    };
    Ok(Logo {
        name: Path::new(&file)
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default(),
        category,
        path: folder.join(file),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logos_are_added_listed_and_found() {
        let root = std::env::temp_dir().join(format!("lmueditor-logos-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let lib = root.join("Logos");
        std::fs::create_dir_all(&root).unwrap();
        let src = root.join("total.svg");
        std::fs::write(
            &src,
            "<svg xmlns='http://www.w3.org/2000/svg' width='4' height='2'/>",
        )
        .unwrap();
        let a = add(&lib, &src, "Sponsors", Some("TotalEnergies blanc")).unwrap();
        assert_eq!(a.category, "Sponsors");
        assert!(a.path.is_file() && a.vector());
        // The same file again: the same logo; another file of that name: a second one.
        assert_eq!(
            add(&lib, &src, "Sponsors", Some("TotalEnergies blanc")).unwrap(),
            a
        );
        std::fs::write(
            &src,
            "<svg xmlns='http://www.w3.org/2000/svg' width='5' height='2'/>",
        )
        .unwrap();
        let b = add(&lib, &src, "Sponsors", Some("TotalEnergies blanc")).unwrap();
        assert_eq!(b.name, "TotalEnergies blanc (2)");
        std::fs::write(root.join("flag.png"), b"not really").unwrap();
        add(&lib, &root.join("flag.png"), "", Some("Drapeau")).unwrap();
        assert!(add(&lib, &root.join("notes.txt"), "", None).is_err());
        std::fs::create_dir_all(lib.join("Équipe")).unwrap();

        let all = list(&lib);
        let names: Vec<_> = all
            .iter()
            .map(|l| (l.category.as_str(), l.name.as_str()))
            .collect();
        assert_eq!(
            names,
            [
                ("", "Drapeau"),
                ("Sponsors", "TotalEnergies blanc"),
                ("Sponsors", "TotalEnergies blanc (2)")
            ]
        );
        assert_eq!(categories(&lib), ["Sponsors", "Équipe"]);
        assert_eq!(search(&all, "total SPONSORS").len(), 2);
        assert_eq!(search(&all, "drapéau").len(), 1);
        assert_eq!(
            find(&all, "totalenergies blanc").map(|l| &l.path),
            Some(&a.path)
        );
        assert_eq!(find(&all, "drap").map(|l| l.name.as_str()), Some("Drapeau"));
        assert!(find(&all, "total").is_none(), "two match: none chosen");
        let _ = std::fs::remove_dir_all(&root);
    }
}

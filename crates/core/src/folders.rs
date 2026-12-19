//! Folders of a livery's layers: named groups the user (or Claude) puts layers in, to find them
//! in a long list and show or hide them together. The layers stay one list, bottom to top; the
//! layers of a folder are kept together in it, where its topmost layer is.

use serde::{Deserialize, Serialize};

use crate::edit::EditLayer;

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Folder {
    pub id: u32,
    pub name: String,
    /// Hidden: its layers are not drawn (nor exported), whatever their own eye says.
    #[serde(default = "yes")]
    pub visible: bool,
    /// Ids of its layers.
    #[serde(default)]
    pub layers: Vec<u32>,
    /// One of the design directions proposed for the livery: only one concept is shown at a
    /// time, until the user keeps one.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub concept: bool,
}

/// Shows a concept and hides the others (the ordinary folders stay as they are).
pub fn show_concept(folders: &mut [Folder], id: u32) {
    if !folders.iter().any(|f| f.id == id && f.concept) {
        return;
    }
    for f in folders.iter_mut().filter(|f| f.concept) {
        f.visible = f.id == id;
    }
}

/// The concept shown (the first, if several are).
pub fn shown_concept(folders: &[Folder]) -> Option<u32> {
    folders
        .iter()
        .find(|f| f.concept && f.visible)
        .map(|f| f.id)
}

/// Keeps a concept: the others go with their layers, and it becomes an ordinary folder.
pub fn keep_concept(layers: &mut Vec<EditLayer>, folders: &mut Vec<Folder>, id: u32) -> bool {
    if !folders.iter().any(|f| f.id == id && f.concept) {
        return false;
    }
    let gone: Vec<u32> = folders
        .iter()
        .filter(|f| f.concept && f.id != id)
        .flat_map(|f| f.layers.iter().copied())
        .collect();
    layers.retain(|l| !gone.contains(&l.id));
    folders.retain(|f| !f.concept || f.id == id);
    if let Some(f) = folders.iter_mut().find(|f| f.id == id) {
        f.concept = false;
        f.visible = true;
    }
    true
}

/// Id for a new folder.
pub fn next_id(folders: &[Folder]) -> u32 {
    folders.iter().map(|f| f.id).max().unwrap_or(0) + 1
}

/// The folder a layer is in.
pub fn folder_of(folders: &[Folder], layer: u32) -> Option<&Folder> {
    folders.iter().find(|f| f.layers.contains(&layer))
}

/// Puts a layer in a folder (`None`: out of any), out of the one it was in.
pub fn put(folders: &mut [Folder], layer: u32, folder: Option<u32>) {
    for f in folders.iter_mut() {
        f.layers.retain(|&l| l != layer);
        if Some(f.id) == folder {
            f.layers.push(layer);
        }
    }
}

/// Puts a layer in a folder (`None`: out of any) and, into a folder, just above its layers, so
/// the folder stays where it is in the list.
pub fn put_and_place(
    layers: &mut Vec<EditLayer>,
    folders: &mut [Folder],
    layer: u32,
    folder: Option<u32>,
) {
    let top = folder
        .and_then(|f| folders.iter().find(|x| x.id == f))
        .and_then(|f| layers.iter().rposition(|l| f.layers.contains(&l.id)));
    if let (Some(top), Some(from)) = (top, layers.iter().position(|l| l.id == layer)) {
        let l = layers.remove(from);
        let at = if from <= top { top } else { top + 1 };
        layers.insert(at.min(layers.len()), l);
    }
    put(folders, layer, folder);
}

/// A folder by its name (case aside) or its id written as a number.
pub fn find(folders: &[Folder], key: &str) -> Option<u32> {
    let key = key.trim();
    folders
        .iter()
        .find(|f| f.name.eq_ignore_ascii_case(key))
        .or_else(|| {
            let id: u32 = key.parse().ok()?;
            folders.iter().find(|f| f.id == id)
        })
        .map(|f| f.id)
}

/// Keeps folders and layers in step: layers that no longer exist leave their folder, a layer is
/// in one folder at most, and the layers of a folder sit together in the list, where its
/// topmost one is (their order among themselves kept).
pub fn tidy(layers: &mut Vec<EditLayer>, folders: &mut [Folder]) {
    let mut seen = std::collections::HashSet::new();
    for f in folders.iter_mut() {
        f.layers
            .retain(|id| layers.iter().any(|l| l.id == *id) && seen.insert(*id));
    }
    let folder = |id: u32| folders.iter().position(|f| f.layers.contains(&id));
    // Where each folder goes: its topmost layer.
    let mut top = vec![None; folders.len()];
    for (i, l) in layers.iter().enumerate() {
        if let Some(f) = folder(l.id) {
            top[f] = Some(i);
        }
    }
    let mut out = Vec::with_capacity(layers.len());
    for (i, l) in layers.iter().enumerate() {
        match folder(l.id) {
            None => out.push(l.clone()),
            Some(f) if top[f] == Some(i) => {
                out.extend(layers.iter().filter(|m| folder(m.id) == Some(f)).cloned());
            }
            Some(_) => {}
        }
    }
    *layers = out;
}

/// The layers as they are drawn: those of a hidden folder are hidden.
pub fn drawn(layers: &[EditLayer], folders: &[Folder]) -> Vec<EditLayer> {
    let mut out = layers.to_vec();
    for f in folders.iter().filter(|f| !f.visible) {
        for l in out.iter_mut().filter(|l| f.layers.contains(&l.id)) {
            l.visible = false;
        }
    }
    out
}

/// Moves a folder's layers, together, to `to` (an index of the list, bottom to top, as it is
/// before the move).
pub fn move_folder(layers: &mut Vec<EditLayer>, folders: &[Folder], folder: u32, to: usize) {
    let Some(f) = folders.iter().find(|f| f.id == folder) else {
        return;
    };
    let before = layers[..to.min(layers.len())]
        .iter()
        .filter(|l| f.layers.contains(&l.id))
        .count();
    let (members, rest): (Vec<EditLayer>, Vec<EditLayer>) =
        layers.drain(..).partition(|l| f.layers.contains(&l.id));
    *layers = rest;
    let at = (to - before).min(layers.len());
    layers.splice(at..at, members);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::Kind;

    fn layer(id: u32) -> EditLayer {
        EditLayer {
            id,
            name: format!("l{id}"),
            visible: true,
            opacity: 1.0,
            kind: Kind::Fill {
                color: [0, 0, 0],
                piece: Some(1),
                area: None,
            },
            material: None,
            mirror: None,
            material_only: false,
            style: Default::default(),
        }
    }

    fn ids(layers: &[EditLayer]) -> Vec<u32> {
        layers.iter().map(|l| l.id).collect()
    }

    fn folder(id: u32, layers: &[u32]) -> Folder {
        Folder {
            id,
            name: format!("f{id}"),
            visible: true,
            layers: layers.to_vec(),
            concept: false,
        }
    }

    #[test]
    fn one_concept_is_shown_and_one_is_kept() {
        let mut layers: Vec<EditLayer> = (1..=6).map(layer).collect();
        let mut folders = vec![
            folder(1, &[1]),
            folder(2, &[2, 3]),
            folder(3, &[4]),
            folder(4, &[5]),
        ];
        for f in &mut folders[1..] {
            f.concept = true;
        }
        show_concept(&mut folders, 3);
        let shown: Vec<bool> = folders.iter().map(|f| f.visible).collect();
        assert_eq!(shown, [true, false, true, false]);
        assert_eq!(shown_concept(&folders), Some(3));
        // An ordinary folder is not a concept to show.
        show_concept(&mut folders, 1);
        assert_eq!(shown_concept(&folders), Some(3));
        assert!(!keep_concept(&mut layers, &mut folders, 1));
        // Kept: the other concepts go with their layers.
        assert!(keep_concept(&mut layers, &mut folders, 2));
        assert_eq!(ids(&layers), [1, 2, 3, 6]);
        assert_eq!(folders.iter().map(|f| f.id).collect::<Vec<_>>(), [1, 2]);
        assert!(folders[1].visible && !folders[1].concept);
        assert_eq!(shown_concept(&folders), None);
    }

    #[test]
    fn layers_of_a_folder_stay_together_where_its_top_one_is() {
        let mut layers: Vec<EditLayer> = (1..=6).map(layer).collect();
        let mut folders = vec![folder(1, &[2, 5]), folder(2, &[9, 4, 6])];
        tidy(&mut layers, &mut folders);
        // Folder 1 (2, 5) goes where 5 is; folder 2 loses 9 (gone), keeps 4 and 6 at 6.
        assert_eq!(ids(&layers), [1, 3, 2, 5, 4, 6]);
        assert_eq!(folders[1].layers, [4, 6]);
        // A layer in two folders stays in the first.
        let mut folders = vec![folder(1, &[1]), folder(2, &[1, 2])];
        tidy(&mut layers, &mut folders);
        assert_eq!(folders[1].layers, [2]);
    }

    #[test]
    fn put_hide_and_move() {
        let mut layers: Vec<EditLayer> = (1..=5).map(layer).collect();
        let mut folders = vec![folder(1, &[1]), folder(2, &[])];
        put(&mut folders, 3, Some(1));
        put(&mut folders, 1, Some(2));
        assert_eq!(
            (folders[0].layers.clone(), folders[1].layers.clone()),
            (vec![3], vec![1])
        );
        put(&mut folders, 1, None);
        assert!(folder_of(&folders, 1).is_none());
        assert_eq!(folder_of(&folders, 3).map(|f| f.id), Some(1));

        put(&mut folders, 2, Some(1));
        folders[0].visible = false;
        let drawn = drawn(&layers, &folders);
        let shown: Vec<bool> = drawn.iter().map(|l| l.visible).collect();
        assert_eq!(shown, [true, false, false, true, true]);

        // The folder (2, 3) moved to the top, then to the bottom.
        move_folder(&mut layers, &folders, 1, 5);
        assert_eq!(ids(&layers), [1, 4, 5, 2, 3]);
        move_folder(&mut layers, &folders, 1, 0);
        assert_eq!(ids(&layers), [2, 3, 1, 4, 5]);
        assert_eq!(next_id(&folders), 3);
    }

    #[test]
    fn a_layer_put_in_a_folder_lands_above_its_layers() {
        // Bottom to top: 1, 2 (folder 1), 3, 4.
        let mut layers: Vec<EditLayer> = (1..=4).map(layer).collect();
        let mut folders = vec![folder(1, &[2])];
        put_and_place(&mut layers, &mut folders, 4, Some(1));
        assert_eq!(ids(&layers), [1, 2, 4, 3]);
        put_and_place(&mut layers, &mut folders, 1, Some(1));
        assert_eq!(ids(&layers), [2, 4, 1, 3]);
        assert_eq!(folders[0].layers, [2, 4, 1]);
        // Out of it: it stays where it is.
        put_and_place(&mut layers, &mut folders, 4, None);
        assert_eq!(ids(&layers), [2, 4, 1, 3]);
        assert_eq!(find(&folders, "F1"), Some(1));
        assert_eq!(find(&folders, "1"), Some(1));
        assert_eq!(find(&folders, "nope"), None);
    }
}

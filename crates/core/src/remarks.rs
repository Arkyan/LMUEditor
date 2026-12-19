//! Remarks: what a review of the livery found ("this sponsor is hard to read on the stripe",
//! "the line does not meet across the door seam"), each pinned to a point of the texture.
//! Claude writes them, the user reads them on the plan and ticks them off. Kept with the
//! livery, never in its export.

use serde::{Deserialize, Serialize};

/// Longest a remark's text is kept.
pub const MAX_TEXT: usize = 600;
/// Most remarks a livery keeps.
pub const MAX: usize = 40;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Remark {
    pub id: u32,
    /// The point of the texture it is about.
    pub at: [f32; 2],
    /// What it is about, in a word or two ("Lisibilité", "Couture").
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub title: String,
    /// What is wrong and what to do about it.
    pub text: String,
    /// The livery layer it is about.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer: Option<u32>,
}

/// Id for a new remark.
pub fn next_id(list: &[Remark]) -> u32 {
    list.iter().map(|r| r.id).max().unwrap_or(0) + 1
}

/// Adds a remark (its text cut to what is kept, its point kept inside a texture of `size`),
/// and gives its id. `None`: it says nothing, or the list is full.
pub fn add(
    list: &mut Vec<Remark>,
    at: [f32; 2],
    title: &str,
    text: &str,
    layer: Option<u32>,
    size: u32,
) -> Option<u32> {
    let text: String = text.trim().chars().take(MAX_TEXT).collect();
    if text.is_empty() || list.len() >= MAX {
        return None;
    }
    let inside = |v: f32| {
        if v.is_finite() {
            v.clamp(0.0, size as f32)
        } else {
            0.0
        }
    };
    let id = next_id(list);
    list.push(Remark {
        id,
        at: [inside(at[0]), inside(at[1])],
        title: title.trim().chars().take(40).collect(),
        text,
        layer,
    });
    Some(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remarks_are_kept_inside_the_texture_and_numbered() {
        let mut list = Vec::new();
        assert_eq!(
            add(
                &mut list,
                [10.0, 20.0],
                " Couture ",
                " Le trait saute. ",
                Some(3),
                4096
            ),
            Some(1)
        );
        assert_eq!(
            add(&mut list, [-5.0, f32::NAN], "", "x", None, 4096),
            Some(2)
        );
        assert_eq!(add(&mut list, [0.0, 0.0], "t", "  ", None, 4096), None);
        assert_eq!(list[0].title, "Couture");
        assert_eq!(list[0].text, "Le trait saute.");
        assert_eq!(list[1].at, [0.0, 0.0]);
        list.remove(0);
        assert_eq!(next_id(&list), 3);
        let json = serde_json::to_string(&list[0]).unwrap();
        assert_eq!(json, r#"{"id":2,"at":[0.0,0.0],"text":"x"}"#);
    }
}

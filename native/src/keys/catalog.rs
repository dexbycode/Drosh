//! The modifier key row as data: which keys exist, how they are grouped and
//! how a stored layout maps back onto them.
//!
//! The catalog is the single source of truth. Kotlin renders it and persists
//! the layout, but the layout a user can store is only ever the one this
//! module returned: a slug that does not exist is dropped here, not trusted
//! there. That is what keeps a corrupt TOML file from producing a row the
//! engine then refuses to type.

use serde::{Deserialize, Serialize};

/// The one layout schema this build understands. A stored layout that names a
/// different one is from a future or a corrupt file and is rejected whole.
pub const SCHEMA: u32 = 1;

/// The most groups a layout may hold. Past this the row stops fitting above a
/// keyboard, which is the point of the limits.
pub const MAX_GROUPS: usize = 8;

/// The most keys a layout may place.
pub const MAX_KEYS: usize = 64;

/// How a key behaves when held.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeyKind {
    /// A sticky modifier: it produces no bytes, it arms the next key.
    Modifier,
    /// A literal character, typed through the encoder.
    Text,
    /// A cursor or editing key with a sequence rather than a character.
    Nav,
    /// A function key, F1 to F12.
    Function,
}

/// How a key is painted. The catalogue's answer, not the theme's: the theme
/// owns the colours, the row owns which key is a modifier.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeyStyle {
    #[default]
    Default,
    Modifier,
    Function,
}

/// One key in the row.
///
/// `id` is the key's stable identity inside a catalog; `slug` is its identity
/// across the boundary and in `settings.toml`. Slugs never change meaning: a
/// layout stored months ago still names the same keys, which is why a key is
/// only ever appended and never renumbered.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct KeySpec {
    pub id: u32,
    pub slug: String,
    pub label: String,
    pub kind: KeyKind,
    #[serde(default)]
    pub style: KeyStyle,
    #[serde(default)]
    pub repeatable: bool,
    /// The character a [`KeyKind::Text`] key types. `None` for every other
    /// kind; the label alone cannot carry it, because the label a user reads
    /// ("Space") is not the character that is sent (" ").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}

/// Key-repeat timing, in milliseconds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepeatSpec {
    pub initial_delay_ms: u32,
    pub period_ms: u32,
}

impl Default for RepeatSpec {
    fn default() -> Self {
        RepeatSpec {
            initial_delay_ms: 400,
            period_ms: 60,
        }
    }
}

/// The catalog: every key the row can show, and the arrangement in use.
///
/// `keys` is the palette and does not change with a stored layout; `groups`
/// is the arrangement, as key ids. `keys` and `RepeatSpec` are what the UI
/// needs to draw; `groups` is the only part a stored layout replaces.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct KeyRowCatalog {
    pub schema: u32,
    pub keys: Vec<KeySpec>,
    pub groups: Vec<Vec<u32>>,
    pub repeat: RepeatSpec,
}

impl KeyRowCatalog {
    /// The key with this id, if the catalog holds it.
    pub fn key(&self, id: u32) -> Option<&KeySpec> {
        self.keys.iter().find(|key| key.id == id)
    }

    /// The key with this slug, if the catalog holds it.
    pub fn key_by_slug(&self, slug: &str) -> Option<&KeySpec> {
        self.keys.iter().find(|key| key.slug == slug)
    }

    /// A stored-layout view of the arrangement: group after group of slugs.
    ///
    /// This is what Kotlin persists. Persisting ids instead would freeze the
    /// numbering into every settings file, and a renumber would then rewrite
    /// the user's layout.
    pub fn canonical_groups(&self) -> Vec<Vec<String>> {
        self.groups
            .iter()
            .map(|group| {
                group
                    .iter()
                    .filter_map(|id| self.key(*id).map(|key| key.slug.clone()))
                    .collect()
            })
            .collect()
    }
}

/// The keys the default layout places, in table order.
///
/// `(slug, label, kind, style, repeatable, text)`. The order is the id order:
/// entry `n` gets id `n + 1`. A new key is appended; existing entries are
/// never reordered, because their ids are pinned by a test that has to keep
/// passing.
type KeyRow = (
    &'static str,
    &'static str,
    KeyKind,
    KeyStyle,
    bool,
    Option<&'static str>,
);

/// The default row: modifiers and escapes, then arrows, editing keys, the
/// three text keys, and the function row.
fn default_keys() -> Vec<KeyRow> {
    use KeyKind::{Function, Modifier, Nav, Text};
    use KeyStyle::{Default, Function as FunctionStyle, Modifier as ModifierStyle};
    let mut keys: Vec<KeyRow> = vec![
        ("esc", "Esc", Nav, Default, false, None),
        ("ctrl", "Ctrl", Modifier, ModifierStyle, false, None),
        ("alt", "Alt", Modifier, ModifierStyle, false, None),
        ("shift", "Shift", Modifier, ModifierStyle, false, None),
        ("tab", "Tab", Nav, Default, false, None),
        ("up", "\u{2191}", Nav, Default, true, None),
        ("left", "\u{2190}", Nav, Default, true, None),
        ("down", "\u{2193}", Nav, Default, true, None),
        ("right", "\u{2192}", Nav, Default, true, None),
        ("home", "Home", Nav, Default, false, None),
        ("end", "End", Nav, Default, false, None),
        ("page_up", "PgUp", Nav, Default, false, None),
        ("page_down", "PgDn", Nav, Default, false, None),
        ("backspace", "BkSPC", Nav, Default, true, None),
        ("enter", "Enter", Nav, Default, false, None),
        ("space", "Space", Text, Default, false, Some(" ")),
    ];
    for (index, name) in [
        "f1", "f2", "f3", "f4", "f5", "f6", "f7", "f8", "f9", "f10", "f11", "f12",
    ]
    .into_iter()
    .enumerate()
    {
        let label = ["F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10", "F11", "F12"]
            [index];
        keys.push((name, label, Function, FunctionStyle, false, None));
    }
    keys
}

/// The default group arrangement, as slugs. It names the five groups the row
/// ships with: modifiers, arrows, editing keys, the text keys, the functions.
const DEFAULT_GROUPS: [&[&str]; 5] = [
    &["esc", "ctrl", "alt", "shift", "tab"],
    &["up", "left", "down", "right"],
    &["home", "end", "page_up", "page_down"],
    &["backspace", "enter", "space"],
    &[
        "f1", "f2", "f3", "f4", "f5", "f6", "f7", "f8", "f9", "f10", "f11", "f12",
    ],
];

impl Default for KeyRowCatalog {
    fn default() -> Self {
        let keys: Vec<KeySpec> = default_keys()
            .into_iter()
            .enumerate()
            .map(|(index, (slug, label, kind, style, repeatable, text))| KeySpec {
                id: index as u32 + 1,
                slug: slug.to_owned(),
                label: label.to_owned(),
                kind,
                style,
                repeatable,
                text: text.map(str::to_owned),
            })
            .collect();
        let groups = DEFAULT_GROUPS
            .iter()
            .map(|group| {
                group
                    .iter()
                    .filter_map(|slug| keys.iter().find(|key| key.slug == *slug))
                    .map(|key| key.id)
                    .collect()
            })
            .collect();
        KeyRowCatalog {
            schema: SCHEMA,
            keys,
            groups,
            repeat: RepeatSpec::default(),
        }
    }
}

/// A stored layout, as Kotlin reads it back from `settings.toml`.
///
/// The groups are slugs, not ids: the slug is the stable name, and the id is
/// an implementation detail of one catalog build.
#[derive(Clone, Debug, Deserialize)]
pub struct LayoutRequest {
    pub schema: u32,
    pub groups: Vec<Vec<String>>,
}

/// Why a stored layout was refused. The caller falls back to the default and
/// never shows the user a row Rust did not produce.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LayoutError {
    /// The stored schema is not the one this build reads.
    UnknownSchema(u32),
    /// Nothing survived validation: an empty row is not a row.
    Empty,
    /// More groups than the row can show.
    TooManyGroups(usize),
    /// More keys than the row can show.
    TooManyKeys(usize),
}

/// Resolve a stored layout against the catalog.
///
/// Unknown slugs are dropped with a warning, a duplicate keeps its first
/// position, and an empty group disappears. What comes back is the only
/// layout the caller may persist.
pub fn apply_layout(request: LayoutRequest) -> Result<KeyRowCatalog, LayoutError> {
    if request.schema != SCHEMA {
        return Err(LayoutError::UnknownSchema(request.schema));
    }
    if request.groups.len() > MAX_GROUPS {
        return Err(LayoutError::TooManyGroups(request.groups.len()));
    }
    let requested: usize = request.groups.iter().map(Vec::len).sum();
    if requested > MAX_KEYS {
        return Err(LayoutError::TooManyKeys(requested));
    }

    let catalog = KeyRowCatalog::default();
    let mut seen: Vec<&str> = Vec::new();
    let mut groups: Vec<Vec<u32>> = Vec::new();
    let mut placed = 0usize;

    for group in &request.groups {
        let mut resolved: Vec<u32> = Vec::new();
        for slug in group {
            let Some(key) = catalog.key_by_slug(slug) else {
                log::warn!("drosh-native: key row: unknown slug {slug:?} dropped");
                continue;
            };
            if seen.contains(&slug.as_str()) {
                continue;
            }
            seen.push(key.slug.as_str());
            resolved.push(key.id);
        }
        if resolved.is_empty() {
            continue;
        }
        placed += resolved.len();
        groups.push(resolved);
    }

    if groups.is_empty() {
        return Err(LayoutError::Empty);
    }
    if placed > MAX_KEYS {
        return Err(LayoutError::TooManyKeys(placed));
    }

    Ok(KeyRowCatalog { groups, ..catalog })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(groups: &[&[&str]]) -> LayoutRequest {
        LayoutRequest {
            schema: SCHEMA,
            groups: groups
                .iter()
                .map(|group| group.iter().map(|slug| (*slug).to_owned()).collect())
                .collect(),
        }
    }

    #[test]
    fn the_default_key_ids_are_pinned_so_a_renumber_is_a_failure() {
        let catalog = KeyRowCatalog::default();
        let ids: Vec<u32> = catalog.keys.iter().map(|key| key.id).collect();
        assert_eq!(ids, (1..=28u32).collect::<Vec<u32>>());
        let slugs: Vec<&str> = catalog.keys.iter().map(|key| key.slug.as_str()).collect();
        assert_eq!(
            slugs,
            [
                "esc", "ctrl", "alt", "shift", "tab", "up", "left", "down", "right", "home",
                "end", "page_up", "page_down", "backspace", "enter", "space", "f1", "f2", "f3",
                "f4", "f5", "f6", "f7", "f8", "f9", "f10", "f11", "f12",
            ]
        );
    }

    #[test]
    fn every_slug_is_unique_and_every_grouped_id_resolves() {
        let catalog = KeyRowCatalog::default();
        let mut slugs: Vec<&str> = catalog.keys.iter().map(|key| key.slug.as_str()).collect();
        slugs.sort_unstable();
        let count = slugs.len();
        slugs.dedup();
        assert_eq!(slugs.len(), count, "a slug appears twice");

        for group in &catalog.groups {
            for id in group {
                assert!(catalog.key(*id).is_some(), "group names the missing id {id}");
            }
        }
    }

    #[test]
    fn the_default_catalog_survives_a_json_round_trip() {
        let catalog = KeyRowCatalog::default();
        let json = serde_json::to_string(&catalog).expect("serialize");
        let back: KeyRowCatalog = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(back, catalog);
    }

    #[test]
    fn an_unknown_slug_is_dropped_and_the_row_still_loads() {
        let layout = apply_layout(request(&[&["esc", "nope", "tab"]])).expect("accepted");
        assert_eq!(layout.canonical_groups(), vec![vec!["esc", "tab"]]);
    }

    #[test]
    fn a_duplicate_slug_keeps_the_first_group_position() {
        let layout = apply_layout(request(&[&["esc"], &["tab", "esc"]])).expect("accepted");
        assert_eq!(layout.canonical_groups(), vec![vec!["esc"], vec!["tab"]]);
    }

    #[test]
    fn an_empty_group_disappears_from_the_result() {
        let layout = apply_layout(request(&[&["esc"], &[], &["tab"]])).expect("accepted");
        assert_eq!(layout.canonical_groups(), vec![vec!["esc"], vec!["tab"]]);
    }

    #[test]
    fn a_layout_with_no_usable_group_is_rejected() {
        assert_eq!(apply_layout(request(&[])), Err(LayoutError::Empty));
        assert_eq!(apply_layout(request(&[&["nope"]])), Err(LayoutError::Empty));
        assert_eq!(apply_layout(request(&[&[]])), Err(LayoutError::Empty));
    }

    #[test]
    fn too_many_groups_are_rejected() {
        let groups: Vec<&[&str]> = vec![&["esc"]; MAX_GROUPS + 1];
        assert_eq!(
            apply_layout(request(&groups)),
            Err(LayoutError::TooManyGroups(MAX_GROUPS + 1))
        );
    }

    #[test]
    fn too_many_keys_are_rejected() {
        let catalog = KeyRowCatalog::default();
        let all: Vec<&str> = catalog.keys.iter().map(|key| key.slug.as_str()).collect();
        let tripled: Vec<&str> = all.iter().chain(all.iter()).chain(all.iter()).copied().collect();
        assert_eq!(
            apply_layout(request(&[&tripled])),
            Err(LayoutError::TooManyKeys(all.len() * 3))
        );
    }

    #[test]
    fn a_layout_from_another_schema_is_rejected() {
        let mut layout = request(&[&["esc"]]);
        layout.schema = 99;
        assert_eq!(apply_layout(layout), Err(LayoutError::UnknownSchema(99)));
    }

    #[test]
    fn a_reordered_layout_is_accepted_and_reordered() {
        let layout = apply_layout(request(&[&["tab", "esc"]])).expect("accepted");
        assert_eq!(layout.canonical_groups(), vec![vec!["tab", "esc"]]);
    }

    #[test]
    fn an_accepted_layout_keeps_the_whole_palette_for_the_editor() {
        let layout = apply_layout(request(&[&["esc"]])).expect("accepted");
        assert_eq!(layout.keys.len(), KeyRowCatalog::default().keys.len());
    }
}

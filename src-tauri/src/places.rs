//! Places: the folders of this Host its user works in with Agents, as the
//! desk chose them with its own folder dialog, most recently used first.
//!
//! The Host keeps the list (not the window), so a Companion can name a Place
//! by its id and never by path: the phone works only where the desk already
//! works (mobile product definition §7.1). A Place is a convenience, never
//! authority: whatever runs or is read in it still goes through the command
//! that does it, with that command's own checks.

use std::path::Path;

use serde::Serialize;

use crate::{
    error::{AppError, AppResult},
    storage::{self, AppPaths},
};

/// How many Places the desk keeps, as it did before the Host kept them.
pub(crate) const KEPT: usize = 8;

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PlaceV1 {
    pub(crate) place_id: String,
    /// The folder on this Host (canonical path).
    pub(crate) folder: String,
    /// Its last component, as the desk names it.
    pub(crate) name: String,
    pub(crate) used_at: i64,
}

pub(crate) fn folder_name(folder: &str) -> String {
    Path::new(folder)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| folder.to_owned())
}

pub(crate) fn list(paths: &AppPaths) -> AppResult<Vec<PlaceV1>> {
    Ok(storage::list_places(paths)?
        .into_iter()
        .map(|(place_id, folder, used_at)| PlaceV1 {
            name: folder_name(&folder),
            place_id,
            folder,
            used_at,
        })
        .collect())
}

/// Records a folder the desk's user chose or worked in. Only an existing
/// folder, by its canonical path.
pub(crate) fn remember(paths: &AppPaths, folder: &str) -> AppResult<Vec<PlaceV1>> {
    let canonical = Path::new(folder)
        .canonicalize()
        .ok()
        .filter(|canonical| canonical.is_dir())
        .ok_or_else(|| AppError::InvalidInput("That folder is unavailable.".into()))?;
    storage::remember_place(paths, &canonical.to_string_lossy(), storage::now_ts(), KEPT)?;
    list(paths)
}

/// The folder of one Place, by its id. The only way a phone's request
/// reaches a folder.
pub(crate) fn resolve(paths: &AppPaths, place_id: &str) -> AppResult<PlaceV1> {
    list(paths)?
        .into_iter()
        .find(|place| place.place_id == place_id)
        .ok_or_else(|| {
            AppError::NotFound("That folder is no longer among this computer's places.".into())
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_keep_their_ids_and_the_most_recent_eight() {
        let root = std::env::temp_dir().join(format!("pastey_places_{}", uuid::Uuid::new_v4()));
        let paths = AppPaths::new(root.join("data"), root.join("logs"));
        std::fs::create_dir_all(&paths.app_data_dir).unwrap();
        storage::init_database(&paths).unwrap();
        let folders: Vec<std::path::PathBuf> = (0..10)
            .map(|index| {
                let folder = root.join(format!("project-{index}"));
                std::fs::create_dir_all(&folder).unwrap();
                folder
            })
            .collect();
        let first = remember(&paths, folders[0].to_str().unwrap()).unwrap();
        let id = first[0].place_id.clone();
        assert_eq!(first[0].name, "project-0");
        assert!(remember(&paths, root.join("missing").to_str().unwrap()).is_err());

        for folder in &folders[1..KEPT] {
            remember(&paths, folder.to_str().unwrap()).unwrap();
        }
        // Chosen again: first, with the same id; project-1 is now the oldest.
        let places = remember(&paths, folders[0].to_str().unwrap()).unwrap();
        assert_eq!(places.len(), KEPT);
        assert_eq!(places[0].place_id, id);
        assert_eq!(places.last().unwrap().name, "project-1");
        assert_eq!(resolve(&paths, &id).unwrap().name, "project-0");

        // A ninth folder: the least recently used one stops being a Place.
        remember(&paths, folders[KEPT].to_str().unwrap()).unwrap();
        let names: Vec<String> = list(&paths)
            .unwrap()
            .into_iter()
            .map(|place| place.name)
            .collect();
        assert_eq!(names.len(), KEPT);
        assert_eq!(names[0], "project-8");
        assert!(!names.contains(&"project-1".to_owned()));
        assert!(resolve(&paths, "not-a-place").is_err());
        let _ = std::fs::remove_dir_all(&root);
    }
}

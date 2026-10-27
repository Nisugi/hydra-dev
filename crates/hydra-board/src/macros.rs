//! A character's macros (`hydra_ui::macros`): the files they come from,
//! read as the hotbars are, and a macro's chain in the character's world,
//! for a key, a button, `.macro` and the page alike.

use std::path::{Path, PathBuf};

use hydra_ui::condition::World;
use hydra_ui::macros::{FILE, MacroDef, MacroFile, Runs};

/// Where `character` on `instance`'s own macros are kept, beside its
/// layout.
#[must_use]
pub fn character_path(layouts: &Path, instance: Option<&str>, name: &str) -> PathBuf {
    crate::kept::file(layouts, instance, name).with_extension("macros.toml")
}

/// Everyone's macros file and `name`'s own, under `data`.
#[must_use]
pub fn macros_paths(data: &Path, instance: Option<&str>, name: &str) -> [PathBuf; 2] {
    [
        data.join(FILE),
        character_path(&data.join("layouts"), instance, name),
    ]
}

/// The macros `name` on `instance` has, everyone's with its own over them,
/// and why a file did not read.
#[must_use]
pub fn macros_for(data: &Path, instance: Option<&str>, name: &str) -> (MacroFile, Vec<String>) {
    let mut problems = Vec::new();
    let mut read = |path: &Path| {
        MacroFile::load(path).unwrap_or_else(|why| {
            problems.push(why);
            MacroFile::default()
        })
    };
    let [every, own] = macros_paths(data, instance, name);
    let every = read(&every);
    let own = read(&own);
    (every.merged(own), problems)
}

/// The chain the macro `name` runs in `world` at `now`, held against
/// `runs`, which notes the run.
///
/// # Errors
///
/// No such macro, one its condition or state makes unavailable now, or one
/// that ran too recently or in this room already.
pub fn macro_chain(
    file: &MacroFile,
    name: &str,
    world: &World<'_>,
    (runs, now): (&mut Runs, std::time::Instant),
) -> Result<String, String> {
    let made = file
        .named(name)
        .ok_or_else(|| format!("There is no macro {}.", name.trim()))?;
    let chain = made.chain_in(world)?;
    if chain.trim().is_empty() {
        return Err(format!("The macro {} runs nothing.", made.name));
    }
    let room = world.state.room.id.as_deref();
    runs.allows(made, now, room)?;
    runs.note(&made.name, now, room);
    Ok(chain.to_owned())
}

/// `made` kept in the macros file at `path`, in place of the macro named
/// `was` (its old name), the rest of the file kept; a new one is added.
///
/// # Errors
///
/// The file does not read or would not be written, the name is not one
/// word, or another macro in the file has it.
pub fn keep(path: &Path, made: &MacroDef, was: Option<&str>) -> Result<(), String> {
    // The file read, changed and written with no other change to it made
    // meanwhile: the Macros page and `.macro` both change it.
    hydra_session::store::changing(path, || keep_held(path, made, was))
}

/// [`keep`], the file's lock held.
fn keep_held(path: &Path, made: &MacroDef, was: Option<&str>) -> Result<(), String> {
    let name = made.name.trim();
    if name.is_empty() || name.contains(char::is_whitespace) {
        return Err(format!("A macro's name is one word: `{name}` is not."));
    }
    let mut file = MacroFile::load(path)?;
    let taken = file.macros.iter().position(|had| {
        had.name.eq_ignore_ascii_case(name)
            && !was.is_some_and(|was| was.eq_ignore_ascii_case(&had.name))
    });
    if taken.is_some() {
        return Err(format!("There is a macro {name} already."));
    }
    let mut made = made.clone();
    name.clone_into(&mut made.name);
    let old = was.and_then(|was| {
        file.macros
            .iter()
            .position(|had| had.name.eq_ignore_ascii_case(was))
    });
    match old {
        Some(at) => file.macros[at] = made,
        None => file.macros.push(made),
    }
    write(path, &file)
}

/// The macro named `name` taken out of the file at `path`.
///
/// # Errors
///
/// The file does not read or would not be written, or has no such macro.
pub fn remove(path: &Path, name: &str) -> Result<(), String> {
    // The file read, changed and written with no other change to it made
    // meanwhile: the Macros page and `.macro` both change it.
    hydra_session::store::changing(path, || remove_held(path, name))
}

/// [`remove`], the file's lock held.
fn remove_held(path: &Path, name: &str) -> Result<(), String> {
    let mut file = MacroFile::load(path)?;
    let at = file
        .macros
        .iter()
        .position(|had| had.name.eq_ignore_ascii_case(name.trim()))
        .ok_or_else(|| format!("There is no macro {}.", name.trim()))?;
    file.macros.remove(at);
    write(path, &file)
}

fn write(path: &Path, file: &MacroFile) -> Result<(), String> {
    let folder = path.parent().map(Path::to_path_buf).unwrap_or_default();
    hydra_session::store::save_bytes(&folder, path, file.to_toml().as_bytes())
        .map_err(|why| why.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A macro kept is added, one kept under its old name replaces it, a
    /// name another has is refused, and a removed one is gone.
    #[test]
    fn a_macro_is_kept_replaced_refused_and_removed() {
        let dir = std::env::temp_dir().join(format!("hydra-macros-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a test folder");
        let path = dir.join(FILE);
        let made = |name: &str, chain: &str| MacroDef {
            name: name.to_owned(),
            chain: chain.to_owned(),
            ..MacroDef::default()
        };
        keep(&path, &made("barrage", "weapon barrage"), None).expect("kept");
        keep(&path, &made("flee", "stance def"), None).expect("kept");
        assert!(keep(&path, &made("Barrage", "x"), None).is_err(), "taken");
        assert!(keep(&path, &made("two words", "x"), None).is_err());
        keep(
            &path,
            &made("wb", "stance off, rt, weapon barrage"),
            Some("barrage"),
        )
        .expect("renamed");
        let file = MacroFile::load(&path).expect("reads");
        assert_eq!(
            file.macros
                .iter()
                .map(|m| m.name.as_str())
                .collect::<Vec<_>>(),
            ["wb", "flee"]
        );
        remove(&path, "FLEE").expect("removed");
        assert!(remove(&path, "flee").is_err());
        assert_eq!(MacroFile::load(&path).expect("reads").macros.len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

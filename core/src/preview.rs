//! Starting eidos to preview something from the mod being edited: a move's
//! animation (`--preview-move`, eidos docs/game-tables.md).
//!
//! The program is found the way the eidos launcher finds "latest": the
//! newest installed version under `<user folder>/versions`, then the
//! launcher's local build, then the program the user located. Versions
//! before 0.2.8 are passed over: they do not know the options. `KENON_EIDOS`
//! (a program or its folder) comes first, for a development build. The save
//! comes from the game's own
//! profile (`profiles/Black` or `profiles/White`), which eidos copies and
//! never writes.

use std::cmp::Ordering;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

use crate::pair::Pair;

use crate::data_root::eidos_user_folder;

const EXES: [&str; 5] = [
    "eidos.exe",
    "eidos",
    "eidos.AppImage",
    "eidos_boot.exe",
    "eidos_boot",
];

/// The first eidos with `--preview-move` and `--test-saves`.
pub const FIRST: &str = "0.2.8";

/// The first eidos with `--preview-serve`.
pub const FIRST_LIVE: &str = "0.3.2";

/// Why no eidos can be started.
#[derive(Debug, PartialEq, Eq)]
pub enum NoProgram {
    /// None where the launcher keeps them, and none located.
    Missing,
    /// Only versions before the one needed: the newest one.
    TooOld(String),
}

/// The eidos program inside a folder (or one folder below it), or the file
/// itself.
pub fn find_exe(path: &Path) -> Option<PathBuf> {
    if path.is_file() {
        return Some(path.to_path_buf());
    }
    let in_dir = |d: &Path| EXES.iter().map(|n| d.join(n)).find(|p| p.is_file());
    if let Some(p) = in_dir(path) {
        return Some(p);
    }
    let mut subs: Vec<_> = fs::read_dir(path)
        .ok()?
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| e.path())
        .collect();
    subs.sort();
    subs.iter().find_map(|d| in_dir(d))
}

fn numbers(id: &str) -> Vec<u64> {
    id.split('-')
        .next()
        .unwrap_or("")
        .split(|c: char| !c.is_ascii_digit())
        .filter_map(|s| s.parse().ok())
        .collect()
}

/// Version order as the launcher has it: by numbers, a release after its
/// own pre-release.
fn compare(a: &str, b: &str) -> Ordering {
    numbers(a).cmp(&numbers(b)).then_with(|| {
        let pre = |s: &str| s.contains('-');
        pre(b).cmp(&pre(a)).then_with(|| a.cmp(b))
    })
}

/// The eidos program to run. `located` is the one the user chose, used when
/// the launcher has none that can do it.
/// `first` is the first version that can do what is asked ([`FIRST`],
/// [`FIRST_LIVE`]).
pub fn program(located: Option<&Path>, first: &str) -> Result<PathBuf, NoProgram> {
    if let Some(p) = std::env::var_os("KENON_EIDOS").map(PathBuf::from) {
        if let Some(exe) = find_exe(&p) {
            return Ok(exe);
        }
    }
    program_in(eidos_user_folder().as_deref(), located, first)
}

fn program_in(
    user: Option<&Path>,
    located: Option<&Path>,
    first: &str,
) -> Result<PathBuf, NoProgram> {
    let mut old = None;
    if let Some(user) = user {
        match installed(user) {
            Some((exe, id)) if numbers(&id) >= numbers(first) => return Ok(exe),
            Some((_, id)) => old = Some(id),
            None => {}
        }
        if let Some(exe) = local_build(user) {
            return Ok(exe);
        }
    }
    if let Some(exe) = located.and_then(find_exe) {
        return Ok(exe);
    }
    Err(old.map_or(NoProgram::Missing, NoProgram::TooOld))
}

/// The newest version the launcher installed.
fn installed(user: &Path) -> Option<(PathBuf, String)> {
    let mut ids: Vec<String> = fs::read_dir(user.join("versions"))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| !n.ends_with(".partial"))
        .collect();
    ids.sort_by(|a, b| compare(b, a));
    for id in ids {
        if let Some(exe) = find_exe(&user.join("versions").join(&id)) {
            return Some((exe, id));
        }
    }
    None
}

/// The launcher's "Local build" folder.
fn local_build(user: &Path) -> Option<PathBuf> {
    let settings = fs::read_to_string(user.join("launcher/settings.json")).ok()?;
    let v: serde_json::Value = serde_json::from_str(&settings).ok()?;
    let local = PathBuf::from(v.get("local_build")?.as_str()?);
    find_exe(&local)
}

/// The game's own profile for a game code (IRB* Black, IRA* White, Black
/// too when the code is not known); none for another game's.
pub fn profile_dir(game_code: &str) -> Option<PathBuf> {
    let name = match game_code.get(..3) {
        Some("IRA") => "White",
        Some("IRB") => "Black",
        Some("IRE") => "Black 2",
        Some("IRD") => "White 2",
        _ if game_code.is_empty() => "Black",
        _ => return None,
    };
    Some(eidos_user_folder()?.join("profiles").join(name))
}

/// The arguments for a move animation preview. `--window` because eidos
/// runs headless when it gets other arguments.
pub fn move_args(
    profile: &Path,
    project: &Path,
    mv: usize,
    species: Option<(usize, usize)>,
) -> Vec<OsString> {
    let mut args: Vec<OsString> = vec![
        "--profile-dir".into(),
        profile.into(),
        "--window".into(),
        "--mod".into(),
        project.into(),
        "--preview-move".into(),
        mv.to_string().into(),
    ];
    if let Some((a, d)) = species {
        args.push("--preview-species".into());
        args.push(a.to_string().into());
        args.push(d.to_string().into());
    }
    args
}

/// The arguments for the live preview (eidos docs/preview-serve.md): `name`
/// is this start's own, which its pictures' memory is called by.
pub fn serve_args(
    profile: &Path,
    project: &Path,
    name: &str,
    game_code: &str,
    size: (u32, u32),
    one_screen: bool,
    sound: bool,
) -> Vec<OsString> {
    let game = match game_code.get(..3) {
        Some("IRA") => "white",
        Some("IRE") => "black2",
        Some("IRD") => "white2",
        _ => "black",
    };
    let mut args: Vec<OsString> = vec![
        "--profile-dir".into(),
        profile.into(),
        "--mod".into(),
        project.into(),
        "--preview-serve".into(),
        name.into(),
        "--game".into(),
        game.into(),
        // Not the layout of the player's own settings.
        "--layout".into(),
        if one_screen { "one" } else { "horizontal" }.into(),
        "--preview-size".into(),
        format!("{}x{}", size.0, size.1).into(),
    ];
    if sound {
        args.push("--preview-sound".into());
    }
    args
}

/// Where "Test in game" keeps a mod's test save:
/// `<eidos user folder>/kenon-tests/<mod folder name>`, so each mod keeps
/// one playthrough across edits.
pub fn test_folder(project: &Path, pair: Pair) -> Option<PathBuf> {
    let mut name = project.file_name()?.to_os_string();
    if pair == Pair::Second {
        name.push(" (Black 2 and White 2)");
    }
    Some(eidos_user_folder()?.join("kenon-tests").join(name))
}

/// The arguments for playing the mod on its test save (eidos
/// `--test-saves`: the profile's save is copied there the first time and
/// never written).
/// `game` names the one to start, for a game eidos does not start by itself
/// (Black 2 and White 2).
pub fn test_args(
    profile: &Path,
    project: &Path,
    folder: &Path,
    game: Option<&str>,
) -> Vec<OsString> {
    let mut args: Vec<OsString> = vec![
        "--profile-dir".into(),
        profile.into(),
        "--window".into(),
        "--mod".into(),
        project.into(),
        "--test-saves".into(),
        folder.into(),
    ];
    if let Some(game) = game {
        args.extend(["--game".into(), game.into()]);
    }
    args
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_order() {
        assert_eq!(compare("0.10.0", "0.9.0"), Ordering::Greater);
        assert_eq!(compare("1.0.0", "1.0.0-rc1"), Ordering::Greater);
        assert_eq!(profile_dir("IRAO").unwrap().file_name().unwrap(), "White");
        assert_eq!(profile_dir("IRBJ").unwrap().file_name().unwrap(), "Black");
        assert_eq!(profile_dir("IREO").unwrap().file_name().unwrap(), "Black 2");
        assert_eq!(profile_dir("ADAE"), None);
        assert_eq!(profile_dir("").unwrap().file_name().unwrap(), "Black");
    }

    fn touch(p: &Path) -> PathBuf {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, b"x").unwrap();
        p.to_path_buf()
    }

    #[test]
    fn which_program() {
        let dir = tempfile::tempdir().unwrap();
        let user = dir.path().join("eidos");
        let run = |located: Option<&Path>| program_in(Some(&user), located, FIRST);

        assert_eq!(program_in(None, None, FIRST), Err(NoProgram::Missing));
        assert_eq!(run(None), Err(NoProgram::Missing));
        let mine = touch(&dir.path().join("mine/eidos.exe"));
        assert_eq!(run(Some(&mine)), Ok(mine.clone()));
        assert_eq!(run(Some(mine.parent().unwrap())), Ok(mine.clone()));
        assert_eq!(
            run(Some(&dir.path().join("gone/eidos.exe"))),
            Err(NoProgram::Missing)
        );

        // An old install does not hide a program that can do it.
        touch(&user.join("versions/0.2.7/eidos.exe"));
        assert_eq!(run(None), Err(NoProgram::TooOld("0.2.7".into())));
        assert_eq!(run(Some(&mine)), Ok(mine.clone()));
        let local = touch(&dir.path().join("local/eidos"));
        let json = serde_json::json!({ "local_build": local.parent() }).to_string();
        touch(&user.join("launcher/settings.json"));
        fs::write(user.join("launcher/settings.json"), json).unwrap();
        assert_eq!(run(Some(&mine)), Ok(local));

        let new = touch(&user.join("versions/0.10.0-rc1/eidos.exe"));
        assert_eq!(run(Some(&mine)), Ok(new));
    }
}

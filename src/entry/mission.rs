//! Desktop bundles keep startup settings, the launch file and logs beside the game.
use anyhow::{Context, Result};
use std::ffi::OsString;
use std::path::Path;

fn mission_args(mut args: Vec<OsString>) -> Vec<OsString> {
    if args.is_empty() {
        args.push("-SPAWN".into());
    }
    args
}

fn mission_folder(exe: &Path) -> Result<&Path> {
    let dir = exe.parent().context("Missing executable directory")?;
    for file in [crate::util::config::FILENAME, "spawn.ini"] {
        let path = dir.join(file);
        anyhow::ensure!(path.is_file(), "缺少任务文件 {}", path.display());
    }
    Ok(dir)
}

// Resolve the same mod.ini Name and Version as the mod list before the
// single-instance check. A broken profile still uses normal startup diagnostics.
fn mission_title(dir: &Path) -> Option<String> {
    let config = crate::util::config::GameConfig::load_in(dir, dir).ok()?;
    let game = crate::app::mods::launch_mod(&config.paths, None).ok()??;
    let title = game.title.trim();
    (!title.is_empty() && !title.chars().any(char::is_control)).then(|| title.to_owned())
}

/// Run the packaged mission in this process. Resolve its folder before any
/// config read, asset probe or worker startup, even for shortcuts with a
/// different working directory.
pub fn run(args: Vec<OsString>) -> Result<i32> {
    let exe = std::env::current_exe()?;
    let dir = mission_folder(&exe)?;
    std::env::set_current_dir(dir)?;
    crate::util::config::set_settings_dir(dir.to_owned())?;
    crate::sim::parallel::start_worker_pool();

    let args = mission_args(args);
    if let Some(result) = crate::app::frontend::launch::try_probe(args.iter().cloned()) {
        return result;
    }
    if let Some(title) = mission_title(dir) {
        let _ = crate::app::MISSION_TITLE.set(title);
    }
    let log_path = super::init_logging();
    super::log_banner(log_path.as_deref());
    super::finish(super::run_with_args(false, args))
}

#[cfg(all(test, tests_root))]
mod tests {
    use super::*;
    use crate::app::frontend::launch::{AppLaunchMode, parse_launch_args};

    #[test]
    fn mission_title_comes_from_the_packaged_game_not_the_executable_or_map() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path();
        let game = dir.join("Mods").join("Kangwo");
        std::fs::create_dir_all(&game).unwrap();
        std::fs::write(dir.join("VERA.INI"), "[Paths]\nGameDir=game\nMod=Kangwo\n").unwrap();
        std::fs::write(
            game.join("mod.ini"),
            "[Mod]\nName=八年抗战\nVersion=v0.1.0-dev\n",
        )
        .unwrap();
        assert_eq!(mission_title(dir).as_deref(), Some("八年抗战 v0.1.0-dev"));
        std::fs::write(game.join("mod.ini"), "[Mod]\nName=Another Game\n").unwrap();
        assert_eq!(mission_title(dir).as_deref(), Some("Another Game"));
        std::fs::write(dir.join("VERA.INI"), "[Paths]\nGameDir=game\n").unwrap();
        assert_eq!(mission_title(dir), None);
    }

    #[test]
    fn double_click_opens_the_mission_instead_of_the_frontend() {
        let args = mission_args(Vec::new());
        assert!(matches!(
            parse_launch_args(args).unwrap(),
            AppLaunchMode::Spawn(_)
        ));
    }

    #[test]
    fn explicit_probe_and_spawn_keep_their_arguments() {
        for args in [
            vec!["--probe", "--map", "Mods/中文 地图/KW01.MAP"],
            vec!["-SPAWN"],
        ] {
            let args: Vec<_> = args.into_iter().map(OsString::from).collect();
            assert_eq!(mission_args(args.clone()), args);
        }
    }

    #[test]
    fn bundle_needs_its_own_profile_and_mission_even_when_renamed() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("测试 目录");
        std::fs::create_dir(&dir).unwrap();
        let exe = dir.join("抗倭.exe");
        for name in ["VERA.INI", "spawn.ini"] {
            assert!(mission_folder(&exe).unwrap_err().to_string().contains(name));
            std::fs::write(dir.join(name), b"[Settings]").unwrap();
        }
        assert_eq!(mission_folder(&exe).unwrap(), dir);
        assert_eq!(mission_folder(&dir.join("renamed.exe")).unwrap(), dir);
    }
}

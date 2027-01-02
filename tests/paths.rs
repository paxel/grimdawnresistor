mod common;

use std::path::{Path, PathBuf};

use grimdawnresistor::paths::{Environment, GamePaths, Os, PathSettings, game_dirs, save_dirs};

fn touch(path: &Path) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, b"x").unwrap();
}

fn make_game(dir: &Path) {
    touch(&dir.join("database/database.arz"));
    touch(&dir.join("resources/Text_EN.arc"));
}

fn make_saves(dir: &Path, character: &str) {
    touch(&dir.join("main").join(format!("_{character}")).join("player.gdc"));
}

fn linux(home: &Path) -> Environment {
    Environment {
        os: Os::Linux,
        home: Some(home.to_path_buf()),
        config_dir: Some(home.join(".config")),
        program_dirs: Vec::new(),
    }
}

fn windows(home: &Path, programs: &Path) -> Environment {
    Environment {
        os: Os::Windows,
        home: Some(home.to_path_buf()),
        config_dir: Some(home.join("AppData")),
        program_dirs: vec![programs.to_path_buf()],
    }
}

#[test]
fn finds_native_steam_with_cloud_saves_on_linux() {
    let home = common::temp_dir("paths-linux");
    let steam = home.join(".local/share/Steam");
    make_game(&steam.join("steamapps/common/Grim Dawn"));
    make_saves(&steam.join("userdata/42/219990/remote/save"), "Hero");

    let paths = GamePaths::locate(&PathSettings::default(), &linux(&home)).unwrap();
    assert_eq!(paths.game_dir, steam.join("steamapps/common/Grim Dawn"));
    assert_eq!(paths.save_dir, steam.join("userdata/42/219990/remote/save"));
    assert_eq!(paths.character_files().len(), 1);
}

#[test]
fn finds_flatpak_steam_a_second_library_and_proton_saves() {
    let home = common::temp_dir("paths-flatpak");
    let steam = home.join(".var/app/com.valvesoftware.Steam/.local/share/Steam");
    let library = home.join("games/SteamLibrary");
    std::fs::create_dir_all(steam.join("steamapps")).unwrap();
    std::fs::write(
        steam.join("steamapps/libraryfolders.vdf"),
        format!(
            "\"libraryfolders\"\n{{\n\t\"1\"\n\t{{\n\t\t\"path\"\t\t\"{}\"\n\t}}\n}}\n",
            library.display()
        ),
    )
    .unwrap();
    make_game(&library.join("steamapps/common/Grim Dawn"));
    let saves = library
        .join("steamapps/compatdata/219990/pfx/drive_c/users/steamuser/Documents/My Games/Grim Dawn/save");
    make_saves(&saves, "Hero");

    let env = linux(&home);
    assert_eq!(game_dirs(&env), vec![library.join("steamapps/common/Grim Dawn")]);
    assert_eq!(save_dirs(&env), vec![saves]);
}

#[test]
fn the_save_folder_played_last_wins() {
    let home = common::temp_dir("paths-newest");
    let steam = home.join(".local/share/Steam");
    make_game(&steam.join("steamapps/common/Grim Dawn"));
    let old = steam.join("userdata/1/219990/remote/save");
    let new = steam.join("userdata/2/219990/remote/save");
    make_saves(&old, "Old");
    make_saves(&new, "New");
    let earlier = std::time::SystemTime::now() - std::time::Duration::from_secs(86_400);
    std::fs::File::options()
        .write(true)
        .open(old.join("main/_Old/player.gdc"))
        .unwrap()
        .set_modified(earlier)
        .unwrap();

    let paths = GamePaths::locate(&PathSettings::default(), &linux(&home)).unwrap();
    assert_eq!(paths.save_dir, new);
}

#[test]
fn finds_steam_and_gog_on_windows() {
    let root = common::temp_dir("paths-windows");
    let home = root.join("Users/me");
    let programs = root.join("Program Files (x86)");
    make_game(&programs.join("GOG Galaxy/Games/Grim Dawn"));
    make_saves(&home.join("Documents/My Games/Grim Dawn/save"), "Hero");
    let env = windows(&home, &programs);
    let paths = GamePaths::locate(&PathSettings::default(), &env).unwrap();
    assert_eq!(paths.game_dir, programs.join("GOG Galaxy/Games/Grim Dawn"));
    assert_eq!(paths.save_dir, home.join("Documents/My Games/Grim Dawn/save"));

    make_game(&programs.join("Steam/steamapps/common/Grim Dawn"));
    make_saves(&programs.join("Steam/userdata/7/219990/remote/save"), "Cloud");
    assert_eq!(
        game_dirs(&env)[0],
        programs.join("Steam/steamapps/common/Grim Dawn")
    );
    assert_eq!(save_dirs(&env).len(), 2);
}

#[test]
fn given_paths_override_the_search() {
    let home = common::temp_dir("paths-override");
    let steam = home.join(".local/share/Steam");
    make_game(&steam.join("steamapps/common/Grim Dawn"));
    make_saves(&steam.join("userdata/42/219990/remote/save"), "Hero");
    let other_game = home.join("elsewhere/game");
    let other_saves = home.join("elsewhere/save");
    make_game(&other_game);
    make_saves(&other_saves, "Other");

    let settings = PathSettings {
        game_dir: Some(other_game.clone()),
        save_dir: Some(other_saves.clone()),
    };
    let paths = GamePaths::locate(&settings, &linux(&home)).unwrap();
    assert_eq!((paths.game_dir, paths.save_dir), (other_game, other_saves));

    let wrong = PathSettings {
        game_dir: Some(home.join("nothing")),
        save_dir: None,
    };
    assert!(GamePaths::locate(&wrong, &linux(&home)).is_err());
}

#[test]
fn nothing_installed_is_an_error_that_names_the_option() {
    let home = common::temp_dir("paths-none");
    let error = GamePaths::locate(&PathSettings::default(), &linux(&home)).unwrap_err();
    assert!(error.to_string().contains("--game-dir"));
}

#[test]
fn the_configuration_file_gives_paths_and_options_win_over_it() {
    let home = common::temp_dir("paths-config");
    let env = linux(&home);
    let file = env.config_file().unwrap();
    assert_eq!(file, home.join(".config/gdr/config.toml"));
    assert!(PathSettings::load(&file).unwrap().game_dir.is_none());

    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, "game_dir = \"/games/gd\"\nsave_dir = \"/saves/gd\"\n").unwrap();
    let from_file = PathSettings::load(&file).unwrap();
    assert_eq!(from_file.game_dir, Some(PathBuf::from("/games/gd")));

    let options = PathSettings {
        game_dir: Some(PathBuf::from("/option")),
        save_dir: None,
    };
    let merged = options.or(from_file);
    assert_eq!(merged.game_dir, Some(PathBuf::from("/option")));
    assert_eq!(merged.save_dir, Some(PathBuf::from("/saves/gd")));

    std::fs::write(&file, "game_dri = \"/typo\"\n").unwrap();
    assert!(PathSettings::load(&file).is_err());
}

#[test]
fn lists_databases_and_text_archives_of_base_game_and_expansions() {
    let dir = common::temp_dir("paths-content");
    make_game(&dir);
    touch(&dir.join("gdx1/database/GDX1.arz"));
    touch(&dir.join("gdx1/resources/Text_EN.arc"));
    touch(&dir.join("gdx3/database/GDX3.arz"));
    let paths = GamePaths {
        game_dir: dir.clone(),
        save_dir: dir.clone(),
    };
    // Windows finds a file under any spelling of its name, so only the
    // letters count here; that the path leads to a file is checked apart.
    let same_files = |found: Vec<PathBuf>, expected: &[&str]| {
        let plain = |path: &Path| PathBuf::from(path.to_string_lossy().to_lowercase());
        assert!(found.iter().all(|path| path.is_file()), "{found:?}");
        assert_eq!(
            found.iter().map(|path| plain(path)).collect::<Vec<_>>(),
            expected
                .iter()
                .map(|name| plain(&dir.join(name)))
                .collect::<Vec<_>>()
        );
    };
    same_files(
        paths.databases(),
        &[
            "database/database.arz",
            "gdx1/database/GDX1.arz",
            "gdx3/database/GDX3.arz",
        ],
    );
    same_files(
        paths.text_archives(),
        &["resources/Text_EN.arc", "gdx1/resources/Text_EN.arc"],
    );
}

#[test]
fn the_installed_game_has_its_expansions() {
    let (Some(game), Some(saves)) = (common::real_game_dir(), common::real_save_dir()) else {
        return;
    };
    let paths = GamePaths {
        game_dir: game,
        save_dir: saves,
    };
    assert!(!paths.databases().is_empty());
    assert_eq!(paths.databases().len(), paths.text_archives().len());
    assert!(!paths.character_files().is_empty());
}

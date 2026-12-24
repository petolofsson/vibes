use serde_json::Value;
use std::process::{Command, Output};

#[test]
fn closed_output_pipes_do_not_panic_or_hide_an_existing_failure() {
    for (args, code) in [
        (&["--json", "search", "night"][..], 1),
        (&["version"][..], 1),
        (&["--json", "invalid-command"][..], 2),
    ] {
        let (reader, writer) = std::io::pipe().expect("create output pipe");
        drop(reader);
        let output = Command::new(env!("CARGO_BIN_EXE_vibes"))
            .arg("--no-config")
            .args(args)
            .stdout(writer)
            .output()
            .expect("execute vibes");
        assert_eq!(output.status.code(), Some(code), "{args:?}");
        assert!(output.stderr.is_empty());
    }
}

fn run(args: &[&str], code: i32) -> Output {
    let home = tempfile::tempdir().expect("temporary home");
    let root = home.path().canonicalize().expect("resolve temporary home");
    let output = Command::new(env!("CARGO_BIN_EXE_vibes"))
        .env("XDG_CONFIG_HOME", &root)
        .env("XDG_RUNTIME_DIR", &root)
        .env("XDG_STATE_HOME", &root)
        .env("HOME", &root)
        .args(args)
        .output()
        .expect("execute vibes");
    assert_eq!(output.status.code(), Some(code));
    output
}

#[test]
#[cfg(target_os = "linux")]
fn local_errors_are_private_and_logging_can_be_disabled() {
    use std::fs;
    for (settings, skip, logged) in [
        ("", false, true),
        ("[logging]\nlevel='error'", false, true),
        ("[logging]\nenabled=false", false, false),
        ("", true, false),
    ] {
        let home = tempfile::tempdir().unwrap();
        let root = home.path().canonicalize().unwrap();
        let state = root.join("state");
        let config = root.join("config.toml");
        fs::write(&config, format!("schema_version=1\n{settings}")).unwrap();
        let mut command = Command::new(env!("CARGO_BIN_EXE_vibes"));
        command.env("HOME", &root).env("XDG_STATE_HOME", &state);
        if skip {
            command.arg("--no-config");
        } else {
            command.arg("--config").arg(config);
        }
        let out = command
            .args(["play", "--silent", "--background"])
            .arg(root.join("PRIVATE-CANARY.wav"))
            .output()
            .unwrap();
        assert!(matches!(out.status.code(), Some(1 | 4)));
        if logged {
            let log = fs::read_to_string(state.join("vibes/vibes.log")).unwrap();
            assert!(
                log.contains("ERROR component=audio code=file_unavailable ")
                    || log.contains("ERROR component=audio code=missing_dependency ")
            );
            assert!(!log.contains("CANARY") && !log.contains('/'));
        } else {
            assert!(!state.exists());
        }
    }
}

#[test]
fn log_config_only_accepts_supported_settings() {
    use vibes::config::{Config, LogLevel};
    let defaults = Config::parse("schema_version=1").unwrap().logging;
    assert!(defaults.enabled);
    assert_eq!(defaults.level, LogLevel::Warn);
    let timing = Config::parse(include_str!("../examples/playback-timing.toml"))
        .unwrap()
        .logging;
    assert!(timing.enabled);
    assert_eq!(timing.level, LogLevel::Timing);
    for field in ["level='debug'", "enabled='false'", "path='other'"] {
        assert!(Config::parse(&format!("schema_version=1\n[logging]\n{field}")).is_err());
    }
}

fn json(args: &[&str], code: i32) -> Value {
    let out = run(args, code);
    assert!(out.stderr.is_empty());
    let data: Value = serde_json::from_slice(&out.stdout).expect("parse CLI JSON");
    assert_eq!(data["version"], 1);
    assert_eq!(data["ok"], code == 0);
    data
}

#[test]
fn offline_cli() {
    let report = &json(&["doctor", "--json"], 0)["data"];
    assert_eq!(report["playback"], "simulated");
    assert_eq!(report["network"], "skipped");
    assert_eq!(report["ai"], "disabled");
    let songs = &json(&["--json", "search", "night"], 0)["data"];
    assert_eq!(songs["source"], "demo");
    assert_eq!(songs["total"], 120);
    assert_eq!(songs["results"].as_array().unwrap().len(), 50);
    let config = json(
        &[
            "--config",
            "examples/config.toml",
            "config",
            "check",
            "--json",
        ],
        0,
    );
    assert_eq!(config["data"]["schema_version"], 1);
    let version = json(&["--json", "version"], 0);
    assert_eq!(version["data"]["version"], env!("CARGO_PKG_VERSION"));
}

#[test]
fn safe_failures() {
    let missing = json(&["--json", "now-playing"], 5);
    assert_eq!(missing["error"]["code"], "no_session");
    for args in [
        vec!["--json", "--CANARY"],
        vec!["--json", "--config", "CANARY", "doctor"],
    ] {
        let rejected = json(&args, 2);
        assert!(rejected["error"]["code"].is_string());
        assert!(!rejected.to_string().contains("CANARY"));
    }
    let out = run(&["--demo"], 3);
    assert!(out.stdout.is_empty());
    assert!(String::from_utf8_lossy(&out.stderr).contains("interactive terminal"));
}

#[test]
fn config_init_lists_all_presets_and_never_overwrites() {
    use std::{fs, os::unix::fs::PermissionsExt};
    use vibes::{actions::Action, config::Config};
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    for (mode, canonical) in [("left", "left"), ("vim", "vim"), ("classic", "left")] {
        let dir = root.join(mode);
        let path = dir.join("config.toml");
        let init = || {
            Command::new(env!("CARGO_BIN_EXE_vibes"))
                .arg("--config")
                .arg(&path)
                .args(["config", "init", "--keymap", mode])
                .output()
                .unwrap()
        };
        assert!(init().status.success());
        let starter = fs::read_to_string(&path).unwrap();
        assert!(
            starter
                .lines()
                .any(|line| line == "# vibes_mode = []  # Vibes Mode")
        );
        assert!(starter.contains(&format!("keymap = \"{canonical}\"")));
        assert_eq!(fs::metadata(&dir).unwrap().permissions().mode() & 0o077, 0);
        assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o077, 0);
        let defaults = Config::parse(&starter).unwrap();
        assert_eq!(defaults.ui.theme, vibes::config::Theme::Terminal);
        let mut enabled = starter.clone();
        for action in Action::ALL {
            let comment = format!("# {} =", action.id());
            assert!(starter.contains(&comment));
            enabled = enabled.replace(&comment, &comment[2..]);
        }
        let explicit = Config::parse(&enabled).unwrap();
        for &action in Action::ALL {
            assert_eq!(defaults.keys.aliases(action), explicit.keys.aliases(action));
        }
        fs::write(&path, "CANARY").unwrap();
        assert_eq!(init().status.code(), Some(2));
        assert_eq!(fs::read_to_string(&path).unwrap(), "CANARY");
    }
}

#[test]
fn explicit_theme_overrides_saved_and_legacy_preferences() {
    use vibes::config::{InputOptions, Theme, files::Source};
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().canonicalize().unwrap().join("config.toml");
    let source = Source::Explicit(path.clone());
    let load = |theme| {
        source
            .load(
                InputOptions {
                    theme,
                    ..Default::default()
                },
                true,
            )
            .unwrap()
            .ui
            .theme
    };
    std::fs::write(&path, "schema_version=1\n[ui]\ntheme='cassis'").unwrap();
    assert_eq!(load(None), Theme::Cassis);
    assert_eq!(load(Some(Theme::Terminal)), Theme::Terminal);
    std::fs::write(
        &path,
        "schema_version=1\n[ui]\ntheme='rose'\nfollow_terminal=true",
    )
    .unwrap();
    assert_eq!(load(None), Theme::Terminal);
    assert_eq!(load(Some(Theme::Azur)), Theme::Azur);
    run(
        &["--no-config", "--theme", "terminal", "config", "check"],
        0,
    );
}

#[test]
fn config_discovery_explicit_override_and_recovery() {
    use std::{
        fs,
        os::unix::fs::{PermissionsExt, symlink},
    };
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let invoke = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_vibes"))
            .env("XDG_CONFIG_HOME", &root)
            .env("HOME", &root)
            .args(args)
            .output()
            .unwrap()
    };
    let dir = if cfg!(target_os = "macos") {
        root.join("Library/Application Support/vibes")
    } else {
        root.join("vibes")
    };
    let path = dir.join("config.toml");
    let check = ["config", "check"];
    let bad_path = root.join("unused/../config.toml");
    assert_eq!(
        invoke(&["--config", bad_path.to_str().unwrap(), "config", "init"])
            .status
            .code(),
        Some(2)
    );
    assert!(!root.join("unused").exists());
    assert!(invoke(&check).status.success());
    assert!(!dir.exists());
    assert!(invoke(&["config", "init"]).status.success());
    fs::write(&path, "schema_version=1\n[keys]\nhelp='Ctrl+C'").unwrap();
    let conflict = invoke(&check);
    assert_eq!(conflict.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&conflict.stderr).contains("help and quit"));
    assert!(invoke(&["--no-config", "config", "check"]).status.success());
    assert!(
        invoke(&["--config", "examples/config.toml", "config", "check"])
            .status
            .success()
    );
    fs::write(&path, "schema_version=1\n[keys]\nhelp='e'").unwrap();
    assert!(invoke(&check).status.success());
    fs::set_permissions(&path, fs::Permissions::from_mode(0o666)).unwrap();
    assert_eq!(invoke(&check).status.code(), Some(2));
    fs::rename(&path, dir.join("original")).unwrap();
    symlink("original", &path).unwrap();
    assert_eq!(invoke(&check).status.code(), Some(2));
    assert_eq!(invoke(&["config", "init"]).status.code(), Some(2));
    fs::rename(&dir, dir.with_extension("other")).unwrap();
    symlink(dir.with_extension("other"), &dir).unwrap();
    assert_eq!(invoke(&check).status.code(), Some(2));
}

#[test]
fn play_requires_a_terminal_and_does_not_echo_paths() {
    for args in [
        vec!["play", "--silent"],
        vec!["--demo", "play", "CANARY"],
        vec!["play", "--fixture", "CANARY", "second"],
        vec!["play", "--fixture", "--background", "CANARY"],
        vec!["play", "--background", "--lyrics", "CANARY.lrc", "CANARY"],
        vec!["login", "--background", "CANARY"],
        vec!["login", "--mpris"],
        vec!["--json", "play", "CANARY.wav"],
    ] {
        let out = run(&args, 2);
        assert!(!String::from_utf8_lossy(&out.stderr).contains("CANARY"));
        assert!(!String::from_utf8_lossy(&out.stdout).contains("CANARY"));
    }
    let out = run(&["play", "--silent", "CANARY"], 3);
    assert!(!String::from_utf8_lossy(&out.stderr).contains("CANARY"));
}

#[test]
fn setup_reports_each_live_blocker_separately_from_local_playback() {
    let report = &json(&["--json", "setup"], 0)["data"];
    let doctor = &json(&["doctor", "--json"], 0)["data"];
    assert_eq!(report["mpv"], doctor["mpv"]);
    assert_eq!(report["network"], "skipped");
    assert_eq!(report["demo"], true);
    assert_eq!(report["youtube_music"], doctor["youtube_music"]);
    assert!(
        !report["youtube_music"]
            .to_string()
            .to_lowercase()
            .contains("video")
    );
    let blocked = report["youtube_music"].as_array().unwrap();
    for (capability, reason) in [
        ("login", "registration_unchecked"),
        ("search", "catalog_unverified"),
        ("library", "library_unverified"),
        ("playback", "stream_authorization_missing"),
        ("renewal", "renewal_unverified"),
    ] {
        let item = blocked
            .iter()
            .find(|b| b["capability"] == capability)
            .unwrap();
        assert_eq!(item["reason"], reason);
        if capability == "search" {
            let message = item["message"].as_str().unwrap();
            assert!(message.contains("Use Search in vibes login"));
            assert!(message.contains("CLI search uses demo data"));
        } else if capability == "playback" {
            let message = item["message"].as_str().unwrap();
            assert!(message.contains("In-app playback needs permission"));
            assert!(message.contains("vibes --youtube --browser-player"));
        }
    }
    let out = run(&["search", "night"], 0);
    assert!(out.stdout.starts_with(b"Demo catalog\n"));
}

#[test]
fn setup_checks_installs_the_collection_preserves_edits_and_rejects_credentials() {
    use std::fs;
    let home = tempfile::tempdir().unwrap();
    let root = home.path().canonicalize().unwrap();
    let invoke = |args: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_vibes"))
            .env("XDG_CONFIG_HOME", &root)
            .env("HOME", &root)
            .env("BROWSER", "CANARY")
            .args(args)
            .output()
            .unwrap();
        for stream in [&out.stdout, &out.stderr] {
            assert!(!String::from_utf8_lossy(stream).contains("CANARY"));
        }
        out
    };
    let out = invoke(&["setup", "--check"]);
    assert!(out.status.success());
    assert!(String::from_utf8_lossy(&out.stdout).contains("⌃C Ask to quit"));
    assert_eq!(fs::read_dir(&root).unwrap().count(), 0);

    let path = root.join("CANARY.toml");
    let file = path.to_str().unwrap();
    let contents = "schema_version = 1\n[keys]\nhelp = 'Alt+E'\n";
    fs::write(&path, contents).unwrap();
    let out = invoke(&["--config", file, "setup"]);
    assert!(out.status.success());
    assert!(String::from_utf8_lossy(&out.stdout).contains("Alt+E Help"));
    assert!(String::from_utf8_lossy(&out.stdout).contains("12 installed"));
    let out = invoke(&["--config", file, "setup", "--json"]);
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["data"]["keys"]["help"], "Alt+E");
    assert_eq!(fs::read_to_string(&path).unwrap(), contents);
    assert_eq!(report["data"]["terminal_themes"]["current"], 12);
    for theme in vibes::config::Theme::PRESETS {
        let name = theme.name(false);
        let slug = theme.name(true).to_ascii_lowercase().replace(' ', "-");
        for (installed, bundled) in [
            (
                format!("ghostty/themes/{name}"),
                format!("assets/themes/{slug}.ghostty"),
            ),
            (
                format!("alacritty/themes/{slug}.toml"),
                format!("assets/themes/{slug}.toml"),
            ),
        ] {
            assert_eq!(
                fs::read(root.join(installed)).unwrap(),
                fs::read(bundled).unwrap()
            );
        }
    }
    let edited = root.join("ghostty/themes/Vibes Rosé");
    fs::write(&edited, "my palette").unwrap();
    let out = invoke(&["--config", file, "setup", "--json"]);
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["data"]["terminal_themes"]["preserved"], 1);
    assert_eq!(fs::read_to_string(&edited).unwrap(), "my palette");
    fs::write(&path, "token = 'CANARY'\n").unwrap();
    for args in [
        vec!["--config", file, "setup"],
        vec!["setup", "--token", "CANARY", "--json"],
    ] {
        assert_eq!(invoke(&args).status.code(), Some(2));
    }
}

#[test]
fn setup_refuses_redirected_theme_directories() {
    let home = tempfile::tempdir().unwrap();
    let root = home.path().canonicalize().unwrap();
    let outside = root.join("other");
    std::fs::create_dir(&outside).unwrap();
    std::os::unix::fs::symlink(&outside, root.join("ghostty")).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_vibes"))
        .env("XDG_CONFIG_HOME", root)
        .args(["--no-config", "setup", "--json"])
        .output()
        .unwrap();
    assert!(!out.status.success());
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["error"]["code"], "theme_install_failed");
    assert_eq!(std::fs::read_dir(outside).unwrap().count(), 0);
}

#[test]
fn login_validates_only_a_private_desktop_registration_without_echoing_it() {
    use std::{
        fs,
        os::unix::fs::{PermissionsExt, symlink},
    };
    let home = tempfile::tempdir().unwrap();
    let root = home.path().canonicalize().unwrap();
    let path = root.join("CANARY.json");
    let file = path.to_str().unwrap();
    let check = |file: &str, status: i32| {
        let reply = json(
            &["login", "--check", "--client-file", file, "--json"],
            status,
        );
        assert!(!reply.to_string().contains("CANARY"));
        reply
    };
    assert_eq!(check(file, 3)["error"]["code"], "client_missing");
    let contents = r#"{"installed":{"client_id":"CANARY.apps.googleusercontent.com","client_secret":"CANARY","auth_uri":"http://CANARY","token_uri":"http://CANARY"}}"#;
    fs::write(&path, contents).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(check(file, 3)["error"]["code"], "client_permissions");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    let checked = check(file, 0);
    assert_eq!(checked["data"]["playback"], "in-app-unchecked");
    let browser = json(
        &[
            "--youtube",
            "--browser-player",
            "--check",
            "--client-file",
            file,
            "--json",
        ],
        0,
    );
    assert_eq!(browser["data"]["playback"], "external");
    run(&["login", "--authorized-audio", "--browser-player"], 2);
    assert_eq!(checked["data"]["network"], "skipped");
    assert_eq!(checked["data"]["storage"], "memory");
    let home_check = json(
        &[
            "login",
            "--music-home",
            "CANARY-missing",
            "--check",
            "--client-file",
            file,
            "--json",
        ],
        0,
    );
    assert!(!home_check.to_string().contains("CANARY"));
    assert_eq!(home_check["data"]["network"], "skipped");
    let remembered = json(
        &[
            "login",
            "--remember",
            "--check",
            "--client-file",
            file,
            "--json",
        ],
        0,
    );
    assert_eq!(remembered["data"]["storage"], "system-keyring");
    assert_eq!(remembered["data"]["network"], "skipped");
    assert_eq!(checked["data"]["client"], "desktop");
    assert_eq!(
        checked["data"]["scope"],
        "https://www.googleapis.com/auth/youtube.force-ssl"
    );
    let restricted = json(
        &[
            "login",
            "--read-only",
            "--check",
            "--client-file",
            file,
            "--json",
        ],
        0,
    );
    assert_eq!(
        restricted["data"]["scope"],
        "https://www.googleapis.com/auth/youtube.readonly"
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), contents);
    let link = root.join("link");
    symlink(&path, &link).unwrap();
    check(link.to_str().unwrap(), 3);
    for invalid in [
        contents.replace("installed", "web"),
        contents.replace(".apps.googleusercontent.com", ""),
        "X".repeat(16385),
    ] {
        fs::write(&path, invalid).unwrap();
        assert_eq!(check(file, 2)["error"]["code"], "invalid_client_file");
    }
    fs::hard_link(&path, root.join("other")).unwrap();
    check(file, 3);
}

#[test]
fn interactive_login_rejects_demo_pipes_json_and_credential_arguments() {
    run(&["login"], 3);
    for args in [
        vec!["login", "--json"],
        vec!["login", "--read-only", "--comments", "--json"],
        vec!["--demo", "login", "--json"],
        vec!["login", "--token", "CANARY", "--json"],
        vec!["login", "--check", "--client-secret", "CANARY", "--json"],
    ] {
        let reply = json(&args, 2);
        assert_eq!(reply["error"]["code"], "invalid_input");
        assert!(!reply.to_string().contains("CANARY"));
    }
}

#[test]
fn cache_clear_is_local_scoped_and_repeatable() {
    use std::{fs, os::unix::fs::PermissionsExt};
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let cache = if cfg!(target_os = "macos") {
        root.join("Library/Caches")
    } else {
        root.clone()
    };
    let dir = cache.join("vibes/youtube");
    fs::create_dir_all(&dir).unwrap();
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
    let snapshot = dir.join("playlists-v1.json");
    let audio = dir.join("audio-v1-30");
    let pending = dir.join("audio-v1.tmp");
    let other = dir.join("other");
    fs::write(&snapshot, "PRIVATE-CANARY").unwrap();
    fs::write(&audio, "PRIVATE-CANARY").unwrap();
    fs::write(&pending, "PRIVATE-CANARY").unwrap();
    fs::write(&other, "keep").unwrap();
    for _ in 0..2 {
        let out = Command::new(env!("CARGO_BIN_EXE_vibes"))
            .env("XDG_CACHE_HOME", &root)
            .env("HOME", &root)
            .args(["--json", "cache", "clear"])
            .output()
            .unwrap();
        assert!(out.status.success());
        assert!(out.stderr.is_empty());
        let response = String::from_utf8(out.stdout).unwrap();
        assert!(!response.contains("PRIVATE-CANARY"));
        assert!(!snapshot.exists() && !audio.exists() && !pending.exists() && other.exists());
    }
}

#[test]
fn source_shortcuts_keep_login_checks_offline_and_spotify_separate() {
    assert_eq!(
        json(&["--youtube", "--check", "--read-only", "--json"], 3),
        json(&["login", "--check", "--read-only", "--json"], 3)
    );
    let spotify = json(&["--spotify", "--json"], 4);
    assert_eq!(spotify["error"]["code"], "spotify_unavailable");
    for args in [
        ["--demo", "--youtube", "--json"],
        ["--spotify", "--demo", "--json"],
        ["--spotify", "--youtube", "--json"],
    ] {
        assert_eq!(json(&args, 2)["error"]["code"], "invalid_input");
    }
}

#[test]
fn setup_installs_a_reusable_command_and_preserves_existing_entries() {
    use std::{fs, os::unix::fs::symlink};
    let home = tempfile::tempdir().unwrap();
    let root = home.path().canonicalize().unwrap();
    let bin = root.join(".local/bin");
    let link = bin.join("vibes");
    let exe = fs::canonicalize(env!("CARGO_BIN_EXE_vibes")).unwrap();
    let invoke = |check: bool, on_path: bool| {
        let mut cmd = Command::new(&exe);
        cmd.env("HOME", &root)
            .env("XDG_CONFIG_HOME", root.join("config"))
            .env(
                "PATH",
                if on_path {
                    bin.clone()
                } else {
                    root.join("empty")
                },
            )
            .args(["--no-config", "setup", "--json"]);
        if check {
            cmd.arg("--check");
        }
        let output = cmd.output().unwrap();
        assert!(output.status.success());
        let reply: Value = serde_json::from_slice(&output.stdout).unwrap();
        reply["data"]["command"].clone()
    };
    assert_eq!(invoke(true, true)["status"], "missing");
    assert!(!root.join(".local").exists());
    assert_eq!(
        invoke(false, true),
        serde_json::json!({"status":"installed","on_path":true})
    );
    assert_eq!(fs::read_link(&link).unwrap(), exe);
    assert_eq!(invoke(false, true)["status"], "current");
    assert_eq!(
        invoke(true, false),
        serde_json::json!({"status":"current","on_path":false})
    );
    let version = Command::new("vibes")
        .current_dir(&root)
        .env("PATH", &bin)
        .arg("--version")
        .output()
        .unwrap();
    assert!(version.status.success());
    assert!(version.stdout.starts_with(b"vibes "));

    fs::remove_file(&link).unwrap();
    fs::write(&link, "keep me").unwrap();
    assert_eq!(invoke(false, true)["status"], "preserved");
    assert_eq!(fs::read_to_string(&link).unwrap(), "keep me");
    fs::remove_file(&link).unwrap();
    symlink("missing", &link).unwrap();
    assert_eq!(invoke(false, true)["status"], "preserved");
    assert_eq!(fs::read_link(&link).unwrap().to_str(), Some("missing"));
}

#[test]
fn setup_reports_missing_path_and_refuses_a_redirected_bin_directory() {
    use std::{fs, os::unix::fs::symlink};
    let home = tempfile::tempdir().unwrap();
    let root = home.path().canonicalize().unwrap();
    let outside = root.join("other");
    let bin = root.join(".local/bin");
    fs::create_dir(&outside).unwrap();
    fs::create_dir(root.join(".local")).unwrap();
    symlink(&outside, &bin).unwrap();
    let mut setup = Command::new(env!("CARGO_BIN_EXE_vibes"));
    setup
        .env("HOME", &root)
        .env("XDG_CONFIG_HOME", root.join("config"))
        .env("PATH", &outside)
        .args(["--no-config", "setup"]);
    let output = setup.output().unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("~/.local/bin/vibes"));
    assert_eq!(fs::read_dir(&outside).unwrap().count(), 0);
    fs::remove_file(&bin).unwrap();
    let output = setup.output().unwrap();
    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout).contains("~/.local/bin first on PATH"));
}

#[test]
fn running_player_help_and_private_errors() {
    let help = String::from_utf8(run(&["--help"], 0).stdout).unwrap();
    for cmd in [
        "now", "play", "pause", "next", "prev", "volume", "queue", "add",
    ] {
        assert!(
            help.lines()
                .any(|line| line.split_whitespace().next() == Some(cmd)),
            "{cmd}"
        );
    }
    for args in [
        &["now"][..],
        &["play"],
        &["pause"],
        &["next"],
        &["prev"],
        &["volume", "70"],
        &["queue"],
        &["play", "CANARY"],
        &["add"],
    ] {
        let reply = json(&[&["--json"], args].concat(), 5);
        assert_eq!(reply["error"]["code"], "no_session");
        assert!(!reply.to_string().contains("CANARY"));
    }
    for args in [
        &["volume", "101"][..],
        &["volume", "-1"],
        &["volume"],
        &["like"],
        &["--demo", "next"],
        &["play", ""],
    ] {
        run(args, 2);
    }
    for path in [
        "./song",
        "missing.mp3",
        "/tmp/private",
        "C:\\private",
        "https://example.test",
        "Cargo.toml",
        ".env",
    ] {
        run(&["play", path], 3);
    }
}

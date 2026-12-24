//! User settings only. Never search the current project for configuration.
pub mod library;
pub mod meter;
pub mod music;
pub mod pins;
pub mod sign_in;
use super::{Config, InputOptions};
use crate::actions::{Action, Keymap};
use rustix::{
    fs::{self, AtFlags, Mode, OFlags},
    process::geteuid,
};
use std::{
    env,
    fs::File,
    io::{self, Read, Write},
    os::unix::fs::MetadataExt,
    path::{Component, Path, PathBuf},
};

pub fn default_path() -> Option<PathBuf> {
    let root = if cfg!(target_os = "macos") {
        env::home_dir()?.join("Library/Application Support")
    } else {
        env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .or_else(|| env::home_dir().map(|home| home.join(".config")))?
    };
    root.is_absolute().then(|| root.join("vibes/config.toml"))
}

pub fn state_dir() -> Option<PathBuf> {
    let root = if cfg!(target_os = "macos") {
        env::home_dir()?.join("Library/Application Support")
    } else {
        env::var_os("XDG_STATE_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| env::home_dir().map(|p| p.join(".local/state")))?
    };
    root.is_absolute().then(|| root.join("vibes"))
}

fn trusted(file: &File) -> io::Result<()> {
    let meta = file.metadata()?;
    if meta.uid() != geteuid().as_raw() || meta.mode() & 0o022 != 0 {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    Ok(())
}

fn read(path: &Path, automatic: bool) -> io::Result<String> {
    let (dir, file) = crate::files::regular(path)?;
    if automatic {
        trusted(&dir)?;
        trusted(&file)?;
    }
    let mut text = String::new();
    file.take(16385).read_to_string(&mut text)?;
    Ok(text)
}

#[derive(Clone, Debug)]
pub enum Source {
    BuiltIn,
    User(PathBuf),
    Explicit(PathBuf),
}

impl Source {
    pub fn path(&self) -> Option<&Path> {
        match self {
            Self::BuiltIn => None,
            Self::Explicit(path) | Self::User(path) => Some(path),
        }
    }

    pub fn load(&self, options: InputOptions, startup: bool) -> Result<Config, String> {
        if let Some(path) = self.path() {
            let automatic = matches!(self, Self::User(_));
            match read(path, automatic) {
                Ok(text) => return Config::parse_with(&text, options),
                Err(e) if automatic && startup && e.kind() == io::ErrorKind::NotFound => (),
                Err(_) => {
                    return Err("Cannot read config. Check file, ownership and permissions".into());
                }
            }
        }
        Config::parse_with("schema_version=1", options)
    }
}

fn template(map: Keymap) -> String {
    use std::fmt::Write;
    let name = match map {
        Keymap::Left => "left",
        Keymap::Vim => "vim",
    };
    let mut text = format!(
        "# vibes — keyboard shortcuts\nschema_version = 1\n\n[ui]\nkeymap = \"{name}\"\npadding = true\n\
        # Choose rose, absinthe, azur, dore, ambre or cassis.\n\
        theme = \"rose\"\n\
        # follow_terminal = false\n\
        # Enable playback icons if your terminal uses a Nerd Font.\n\
        # nerd_font = true\n\n[logging]\n\
        # Private local diagnostics. Choose warn (includes errors) or error.\n\
        enabled = true\nlevel = \"warn\"\n\n[keys]\n\
        # Remove the leading # on an action to override it. Save to apply.\n\
        # The first key is shown in hints. Uppercase means Shift.\n\
        # For example, change the help line to help = [\"F1\", \"?\"]\n\n"
    );
    for &action in Action::ALL {
        writeln!(
            text,
            "# {} = {:?}  # {}",
            action.id(),
            map.bindings(action),
            action.label()
        )
        .expect("formatting into a String is infallible");
    }
    text
}

/// Publish a complete starter file without ever replacing another entry.
pub fn init(path: &Path, map: Keymap) -> io::Result<()> {
    publish(path, template(map).as_bytes())
}

fn publish(path: &Path, contents: &[u8]) -> io::Result<()> {
    write_atomic(path, contents, false)
}

fn write_atomic(path: &Path, contents: &[u8], replace: bool) -> io::Result<()> {
    let name = path.file_name().ok_or(io::ErrorKind::InvalidInput)?;
    if path.components().any(|part| part == Component::ParentDir) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let dir = crate::files::parent(path, true)?;
    trusted(&dir)?;
    let tmp = format!(".vibes-{}.tmp", std::process::id());
    let mut file = File::from(fs::openat(
        &dir,
        &tmp,
        OFlags::WRONLY | OFlags::CLOEXEC | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW,
        Mode::RUSR | Mode::WUSR,
    )?);
    let result = (|| {
        file.write_all(contents)?;
        file.sync_all()?;
        if replace {
            fs::renameat(&dir, &tmp, &dir, name)?;
        } else {
            fs::linkat(&dir, &tmp, &dir, name, AtFlags::empty())?;
        }
        Ok(())
    })();
    if !replace || result.is_err() {
        fs::unlinkat(&dir, &tmp, AtFlags::empty())?;
    }
    result
}

#[derive(Default, serde::Serialize)]
pub struct ThemeInstall {
    pub installed: usize,
    pub current: usize,
    pub preserved: usize,
}

/// Both terminal formats use XDG paths, independently of the player's config.
pub fn install_themes() -> io::Result<ThemeInstall> {
    let root = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| env::home_dir().map(|home| home.join(".config")))
        .filter(|path| path.is_absolute())
        .ok_or(io::ErrorKind::InvalidInput)?;
    let mut result = ThemeInstall::default();
    for theme in super::Theme::ALL {
        for (name, contents) in theme.presets() {
            let path = root.join(name);
            match read(&path, true) {
                Ok(current) if current == contents => result.current += 1,
                Ok(_) => result.preserved += 1,
                Err(_) => match publish(&path, contents.as_bytes()) {
                    Ok(()) => result.installed += 1,
                    Err(err) if err.kind() == io::ErrorKind::AlreadyExists => result.preserved += 1,
                    Err(err) => return Err(err),
                },
            }
        }
    }
    Ok(result)
}

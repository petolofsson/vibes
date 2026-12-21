//! Best-effort, local diagnostics. The writer never receives formatted errors,
//! panic payloads, user text, media identifiers or terminal contents.
use rustix::{
    fs::{self, AtFlags, FileType, FlockOperation, Mode, OFlags},
    io::Errno,
    process::geteuid,
};
use std::{
    fs::File,
    io::{self, Write},
    os::unix::fs::MetadataExt,
    panic::Location,
    path::Path,
    sync::{
        OnceLock,
        atomic::{AtomicU8, AtomicU32, Ordering::Relaxed},
        mpsc::{self, SyncSender, TrySendError},
    },
    time::{Duration, Instant},
};
use time::OffsetDateTime;
use vibes::config::{LogLevel, Logging, files::state_dir};

#[cfg(test)]
mod tests;

const NAMES: [&str; 3] = ["vibes.log", "vibes.log.1", "vibes.log.2"];
const LIMIT: u64 = 1024 * 1024;
const OFF: u8 = 0;
const ERROR: u8 = 1;
const WARN: u8 = 2;
const TIMING: u8 = 3;
static LEVEL: AtomicU8 = AtomicU8::new(OFF);
static SIZE: AtomicU32 = AtomicU32::new(0);
static WRITER: OnceLock<Option<SyncSender<Job>>> = OnceLock::new();

pub(crate) fn configure(config: Logging) {
    LEVEL.store(
        match (config.enabled, config.level) {
            (false, _) => OFF,
            (_, LogLevel::Error) => ERROR,
            (_, LogLevel::Warn) => WARN,
            (_, LogLevel::Timing) => TIMING,
        },
        Relaxed,
    );
}

pub(crate) fn frame(width: u16, height: u16) {
    SIZE.store((u32::from(width) << 16) | u32::from(height), Relaxed);
}

pub(crate) fn warn(component: &'static str, code: &'static str) {
    record(WARN, component, code, None);
}

// Measure intervals between UTC markers without storing media IDs,
// playback positions, input events or a session identifier.
pub(crate) fn timing(code: &'static str) {
    record(TIMING, "stream", code, None);
}

pub(crate) fn error(component: &'static str, code: &'static str) {
    record(ERROR, component, code, None);
}

pub(crate) fn crash(location: Option<&Location<'_>>) {
    if LEVEL.load(Relaxed) == OFF {
        return;
    }
    let size = SIZE.load(Relaxed);
    let at = location.map_or_else(
        || "unknown".into(),
        |loc| {
            format!(
                "{}:{}:{}",
                source_name(loc.file()),
                loc.line(),
                loc.column()
            )
        },
    );
    let source = format!(" at={at} size={}x{}", size >> 16, size & 0xffff);
    record(ERROR, "runtime", "panic", Some(source));
}

fn source_name(file: &str) -> &str {
    // Drop registry paths, absolute build paths and remapped compiler prefixes.
    let file = file
        .strip_prefix(concat!(env!("CARGO_MANIFEST_DIR"), "/"))
        .unwrap_or(file);
    if file.starts_with("src/")
        && file.ends_with(".rs")
        && file.len() <= 128
        && !file.contains("..")
        && file
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"/_-.".contains(&b))
    {
        file
    } else {
        "external"
    }
}

struct Job {
    line: Option<String>,
    done: Option<SyncSender<()>>,
}

// Only the first report starts a thread. No timers or open log file while idle.
fn writer() -> Option<SyncSender<Job>> {
    let path = state_dir()?.join(NAMES[0]);
    let (tx, rx) = mpsc::sync_channel::<Job>(32);
    std::thread::Builder::new()
        .name("diagnostics".into())
        .spawn(move || {
            for job in rx {
                if let Some(line) = job.line {
                    let _ = append(&path, line.as_bytes());
                }
                if let Some(done) = job.done {
                    let _ = done.try_send(());
                }
            }
        })
        .ok()?;
    Some(tx)
}

fn identifier(value: &str) -> bool {
    (1..=48).contains(&value.len()) && value.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
}

fn record(level: u8, component: &'static str, code: &'static str, source: Option<String>) {
    if LEVEL.load(Relaxed) < level || !identifier(component) || !identifier(code) {
        return;
    }
    let Some(tx) = WRITER.get_or_init(writer) else {
        return;
    };
    let now = OffsetDateTime::now_utc();
    let severity = match level {
        TIMING => "TIMING",
        WARN => "WARN",
        _ => "ERROR",
    };
    let line = format!(
        "{}T{:02}:{:02}:{:02}.{:03}Z {severity} component={component} code={code} version={}{}\n",
        now.date(),
        now.hour(),
        now.minute(),
        now.second(),
        now.millisecond(),
        env!("CARGO_PKG_VERSION"),
        source.as_deref().unwrap_or_default()
    );
    if source.is_some() {
        finish(tx, Some(line));
    } else {
        let _ = tx.try_send(Job {
            line: Some(line),
            done: None,
        });
    }
}

/// Only on exit or panic, after terminal restoration. A stalled filesystem
/// must not prevent exit, even if the bounded queue has filled up.
pub(crate) fn flush() {
    if let Some(Some(tx)) = WRITER.get() {
        finish(tx, None);
    }
}

fn finish(tx: &SyncSender<Job>, line: Option<String>) {
    let deadline = Instant::now() + Duration::from_millis(250);
    let (done, rx) = mpsc::sync_channel(1);
    let mut job = Job {
        line,
        done: Some(done),
    };
    while let Err(TrySendError::Full(pending)) = tx.try_send(job) {
        if Instant::now() >= deadline {
            return;
        }
        std::thread::sleep(Duration::from_millis(1));
        job = pending;
    }
    let _ = rx.recv_timeout(deadline.saturating_duration_since(Instant::now()));
}

fn existing(dir: &File, name: &str) -> io::Result<Option<u64>> {
    let stat = match fs::statat(dir, name, AtFlags::SYMLINK_NOFOLLOW) {
        Err(Errno::NOENT) => return Ok(None),
        result => result?,
    };
    if FileType::from_raw_mode(stat.st_mode) != FileType::RegularFile
        || stat.st_uid != geteuid().as_raw()
        || stat.st_nlink != 1
        || stat.st_mode & 0o7777 != 0o600
    {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    Ok(Some(stat.st_size as u64))
}

fn append(path: &Path, line: &[u8]) -> io::Result<()> {
    let dir = vibes::files::parent(path, true)?;
    let directory = dir.metadata()?;
    if directory.uid() != geteuid().as_raw() || directory.mode() & 0o077 != 0 {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    // Serialize across processes, including name changes. Validate both backup
    // destinations before moving anything. Never open a link, FIFO or device.
    fs::flock(&dir, FlockOperation::NonBlockingLockExclusive)?;
    let size = existing(&dir, NAMES[0])?.unwrap_or_default();
    if size.saturating_add(line.len() as u64) > LIMIT {
        let previous = existing(&dir, NAMES[1])?;
        existing(&dir, NAMES[2])?;
        if previous.is_some() {
            fs::renameat(&dir, NAMES[1], &dir, NAMES[2])?;
        }
        fs::renameat(&dir, NAMES[0], &dir, NAMES[1])?;
    }
    let mut file = File::from(fs::openat(
        &dir,
        NAMES[0],
        OFlags::CREATE
            | OFlags::WRONLY
            | OFlags::APPEND
            | OFlags::CLOEXEC
            | OFlags::NOFOLLOW
            | OFlags::NONBLOCK
            | OFlags::NOCTTY,
        Mode::RUSR | Mode::WUSR,
    )?);
    let meta = file.metadata()?;
    if !meta.is_file()
        || meta.uid() != geteuid().as_raw()
        || meta.nlink() != 1
        || meta.mode() & 0o7777 != 0o600
        || meta.len().saturating_add(line.len() as u64) > LIMIT
    {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    file.write_all(line)
}

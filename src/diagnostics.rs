//! Private player log and debug-only local/demo timings.
pub(crate) mod log;
#[cfg(debug_assertions)]
pub(crate) mod trace;

use std::{
    io::{self, Write},
    path::PathBuf,
    sync::Mutex,
    time::Instant,
};

pub(crate) struct Timings {
    path: Option<PathBuf>,
    pub(crate) event: Metric,
    pub(crate) draw: Metric,
}

impl Timings {
    pub(crate) fn new() -> Self {
        let path = if cfg!(debug_assertions) {
            std::env::var_os("VIBES_TIMINGS").map(PathBuf::from)
        } else {
            None
        };
        let metric = || Metric {
            enabled: path.is_some(),
            ..Metric::default()
        };
        Self {
            event: metric(),
            draw: metric(),
            path,
        }
    }

    // Only attach a subscriber for these two records, after terminal restoration.
    pub(crate) fn finish(self) {
        let Some(path) = self.path else { return };
        let Ok(file) = vibes::files::create_private(&path) else {
            let _ = writeln!(io::stderr().lock(), "vibes: cannot create timing file");
            return;
        };
        let subscriber = tracing_subscriber::fmt()
            .without_time()
            .with_ansi(false)
            .with_target(false)
            .with_max_level(tracing::Level::DEBUG)
            .with_writer(Mutex::new(file))
            .finish();
        tracing::subscriber::with_default(subscriber, || {
            for (operation, metric) in [("event", self.event), ("draw", self.draw)] {
                tracing::debug!(
                    operation,
                    count = metric.count,
                    max_us = metric.max_us,
                    total_us = metric.total_us,
                    over_16ms = metric.slow
                );
            }
        });
    }
}

#[derive(Default)]
pub(crate) struct Metric {
    enabled: bool,
    count: u64,
    total_us: u128,
    max_us: u128,
    slow: u64,
}

impl Metric {
    #[must_use]
    pub(crate) fn start(&mut self) -> Option<Sample<'_>> {
        self.enabled.then(|| Sample(self, Instant::now()))
    }
}

pub(crate) struct Sample<'a>(&'a mut Metric, Instant);

impl Drop for Sample<'_> {
    fn drop(&mut self) {
        let us = self.1.elapsed().as_micros();
        self.0.count += 1;
        self.0.total_us += us;
        self.0.max_us = self.0.max_us.max(us);
        self.0.slow += u64::from(us >= 16_000);
    }
}

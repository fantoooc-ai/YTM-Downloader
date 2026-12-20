//! `YTM_FRAME_LOG=1`: once a second, on stderr, how long `view` and `update`
//! took and how far apart the frames were, to tell a jerk of the picture from
//! a slow `view`. Off (and free) unless the variable is set. Frames are then
//! asked for all the time, so an idle window is not idle.

use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

pub fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("YTM_FRAME_LOG").is_some())
}

#[derive(Clone, Copy)]
struct Series {
    count: u32,
    total: Duration,
    max: Duration,
    /// Samples above the frame budget of a 60 Hz screen.
    slow: u32,
}

impl Series {
    const fn new() -> Self {
        Self {
            count: 0,
            total: Duration::ZERO,
            max: Duration::ZERO,
            slow: 0,
        }
    }

    fn add(&mut self, time: Duration) {
        self.count += 1;
        self.total += time;
        self.max = self.max.max(time);
        self.slow += u32::from(time > Duration::from_millis(20));
    }

    fn text(&self) -> String {
        let avg = self.total.as_secs_f64() * 1000.0 / f64::from(self.count.max(1));
        format!(
            "{avg:.1}/{:.1} ms x{} (>20: {})",
            self.max.as_secs_f64() * 1000.0,
            self.count,
            self.slow
        )
    }
}

struct Stats {
    view: Series,
    update: Series,
    gap: Series,
    last_frame: Option<Instant>,
    since: Option<Instant>,
}

static STATS: Mutex<Stats> = Mutex::new(Stats {
    view: Series::new(),
    update: Series::new(),
    gap: Series::new(),
    last_frame: None,
    since: None,
});

fn record(add: impl FnOnce(&mut Stats)) {
    if let Ok(mut stats) = STATS.lock() {
        add(&mut stats);
    }
}

pub fn view<T>(build: impl FnOnce() -> T) -> T {
    if !on() {
        return build();
    }
    let start = Instant::now();
    let built = build();
    record(|stats| stats.view.add(start.elapsed()));
    built
}

pub fn update<T>(run: impl FnOnce() -> T) -> T {
    if !on() {
        return run();
    }
    let start = Instant::now();
    let done = run();
    record(|stats| stats.update.add(start.elapsed()));
    done
}

/// A frame was asked for; the gap to the one before is what the eye sees.
pub fn frame(now: Instant) {
    if !on() {
        return;
    }
    record(|stats| {
        if let Some(last) = stats.last_frame {
            stats.gap.add(now.duration_since(last));
        }
        stats.last_frame = Some(now);
        let since = *stats.since.get_or_insert(now);
        if now.duration_since(since) >= Duration::from_secs(1) {
            eprintln!(
                "gap {} | view {} | update {}",
                stats.gap.text(),
                stats.view.text(),
                stats.update.text()
            );
            stats.gap = Series::new();
            stats.view = Series::new();
            stats.update = Series::new();
            stats.since = Some(now);
        }
    });
}

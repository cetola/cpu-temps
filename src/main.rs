// SPDX-License-Identifier: MIT
mod config;
mod sys;
mod theme;

use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, ExitCode};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use cursive::event::{Event, Key};
use cursive::utils::markup::StyledString;
use cursive::view::Nameable;
use cursive::views::{Dialog, SelectView, TextView};
use cursive::Cursive;
use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};
use signal_hook::iterator::Signals;

const BAR: usize = 10;

#[derive(Clone, Default)]
struct Stats {
    throttled: Duration,
    cap_seconds: f64,
    lowest_cap: Option<u64>,
    worst_step: u64,
}

impl Stats {
    fn add(&mut self, s: &sys::Sample, dt: Duration) {
        if s.step == 0 {
            return;
        }
        self.throttled += dt;
        self.cap_seconds += dt.as_secs_f64() * s.cap as f64 / s.max as f64;
        self.lowest_cap = Some(self.lowest_cap.map_or(s.cap, |c| c.min(s.cap)));
        self.worst_step = self.worst_step.max(s.step);
    }

    fn average_cap_percent(&self) -> f64 {
        100.0 * self.cap_seconds / self.throttled.as_secs_f64().max(1e-9)
    }
}

struct Monitor {
    units: Vec<sys::Unit>,
    samples: Vec<sys::Sample>,
    stats: Vec<Stats>,
    start: Instant,
    last: Instant,
    error: Option<String>,
    theme: String,
}

impl Monitor {
    fn new(units: Vec<sys::Unit>) -> Result<Self, String> {
        let samples = sample_all(&units)?;
        let now = Instant::now();
        Ok(Monitor {
            stats: vec![Stats::default(); units.len()],
            units,
            samples,
            start: now,
            last: now,
            error: None,
            theme: "classic".to_string(),
        })
    }

    // The interval that just ended is counted with the state seen when it began.
    fn tick(&mut self) -> Result<(), String> {
        let now = Instant::now();
        let dt = now - self.last;
        self.last = now;
        for (stats, sample) in self.stats.iter_mut().zip(&self.samples) {
            stats.add(sample, dt);
        }
        self.samples = sample_all(&self.units)?;
        Ok(())
    }

    fn elapsed(&self) -> Duration {
        self.last - self.start
    }

    fn render(&self) -> StyledString {
        let alert = theme::alert(&self.theme);
        let mut out = StyledString::plain(format!(
            "{:<4} {:>6} {:>5} {:>5} {:>5}  {:<10} {:>8}  {:<w$} {:>4}\n",
            "CPU", "TEMP", "NOW", "CAP", "MAX", "STATE", "THROTTLD", "SHARE", "", w = BAR + 2
        ));
        let total = self.elapsed().as_secs_f64().max(1e-9);
        for ((unit, s), st) in self.units.iter().zip(&self.samples).zip(&self.stats) {
            let state = if s.step > 0 {
                format!("step {}", s.step)
            } else if s.cap < s.max {
                "capped".to_string()
            } else {
                "ok".to_string()
            };
            let share = st.throttled.as_secs_f64() / total;
            let filled = ((share * BAR as f64).ceil() as usize).min(BAR);
            let line = format!(
                "{:<4} {:>6} {:>5} {:>5} {:>5}  {:<10} {:>8}  [{}{}] {:>3.0}%\n",
                unit.name,
                s.temp.map_or("?".to_string(), |t| format!("{t:.1}C")),
                s.now / 1000,
                s.cap / 1000,
                s.max / 1000,
                state,
                human(st.throttled),
                "#".repeat(filled),
                ".".repeat(BAR - filled),
                share * 100.0
            );
            if s.step > 0 {
                out.append_styled(line, alert);
            } else {
                out.append_plain(line);
            }
        }
        out.append_plain("\n");
        for line in self.summary() {
            out.append_plain(line + "\n");
        }
        out.append_plain(format!(
            "\nRunning {}. Speeds in MHz. q quits and writes ~/cputemps.log",
            human(self.elapsed())
        ));
        out
    }

    // Cores that share a cooling device always throttle together: one line for them.
    fn summary(&self) -> Vec<String> {
        let mut lines = Vec::new();
        let mut i = 0;
        while i < self.units.len() {
            let mut j = i;
            while j + 1 < self.units.len() && self.units[j + 1].cooling == self.units[i].cooling {
                j += 1;
            }
            let st = &self.stats[i];
            if let Some(lowest) = st.lowest_cap {
                let name = if j > i {
                    format!("{}-{}", self.units[i].name, self.units[j].name)
                } else {
                    self.units[i].name.clone()
                };
                lines.push(format!(
                    "{:<6} throttled {} ({:.1}%), speed cap avg {:.0}% of max, lowest {} MHz, step {}",
                    name,
                    human(st.throttled),
                    100.0 * st.throttled.as_secs_f64() / self.elapsed().as_secs_f64().max(1e-9),
                    st.average_cap_percent(),
                    lowest / 1000,
                    st.worst_step
                ));
            }
            i = j + 1;
        }
        if lines.is_empty() {
            lines.push("no throttling on any cores".to_string());
        }
        lines
    }
}

fn sample_all(units: &[sys::Unit]) -> Result<Vec<sys::Sample>, String> {
    units.iter().map(sys::Unit::sample).collect()
}

fn human(d: Duration) -> String {
    let s = d.as_secs_f64().round() as u64;
    match (s / 3600, s / 60 % 60, s % 60) {
        (0, 0, s) => format!("{s}s"),
        (0, m, s) => format!("{m}m{s:02}s"),
        (h, m, _) => format!("{h}h{m:02}m"),
    }
}

fn timestamp() -> String {
    Command::new("date")
        .arg("+%F %T")
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map_or("unknown time".to_string(), |s| s.trim().to_string())
}

fn write_log(path: &PathBuf, entry: &str) -> std::io::Result<()> {
    OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?
        .write_all(entry.as_bytes())
}

// Ends the last interval and appends the session to the log.
fn finish(monitor: &Mutex<Monitor>, started: &str, log: &PathBuf) -> Result<(), String> {
    let mut m = monitor.lock().unwrap();
    if m.error.is_none() {
        m.error = m.tick().err();
    }
    let mut entry = format!("{started}  ran {}\n", human(m.elapsed()));
    for line in m.summary() {
        entry += &format!("  {line}\n");
    }
    if let Some(e) = &m.error {
        entry += &format!("  stopped early: {e}\n");
    }
    write_log(log, &entry).map_err(|e| format!("cannot write {}: {e}\n{entry}", log.display()))?;
    // The terminal may be gone (SIGHUP), so a failed print is ignored.
    let _ = write!(std::io::stdout(), "{entry}");
    m.error.clone().map_or(Ok(()), Err)
}

fn settings(siv: &mut Cursive, monitor: Arc<Mutex<Monitor>>, config_dir: PathBuf) {
    let mut menu = SelectView::<&str>::new();
    for (name, label) in theme::THEMES {
        menu.add_item(label, name);
    }
    let current = monitor.lock().unwrap().theme.clone();
    let row = theme::THEMES.iter().position(|(n, _)| *n == current);
    // The returned callback is for on_select, which is not used.
    let _ = menu.set_selection(row.unwrap_or(0));
    menu.set_on_submit(move |siv, name: &str| {
        siv.set_theme(theme::theme(name));
        let view = {
            let mut m = monitor.lock().unwrap();
            m.theme = name.to_string();
            m.render()
        };
        siv.call_on_name("table", |v: &mut TextView| v.set_content(view));
        siv.pop_layer();
        if let Err(e) = config::save_theme(&config_dir, name) {
            siv.add_layer(Dialog::info(format!("Could not save the theme: {e}")));
        }
    });
    siv.add_layer(
        Dialog::around(menu)
            .title("Color scheme")
            .button("Cancel", |siv| {
                siv.pop_layer();
            }),
    );
}

fn run() -> Result<(), String> {
    let root = std::env::var_os("SYS").map_or(PathBuf::from("/sys"), PathBuf::from);
    let log = PathBuf::from(std::env::var_os("HOME").ok_or("HOME is not set")?).join("cputemps.log");
    let config_dir = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .ok_or("HOME is not set")?
        .join("cputemps");
    let config = config::load(&config_dir)?;
    let monitor = Arc::new(Mutex::new(Monitor::new(sys::discover(&root, &config)?)?));
    let started = timestamp();
    let mut signals = Signals::new([SIGHUP, SIGINT, SIGTERM]).map_err(|e| e.to_string())?;

    monitor.lock().unwrap().theme = config.theme.clone();

    let mut siv = cursive::crossterm();
    siv.set_theme(theme::theme(&config.theme));
    let text = TextView::new(monitor.lock().unwrap().render())
        .no_wrap()
        .with_name("table");
    let (shared, dir) = (monitor.clone(), config_dir.clone());
    siv.add_layer(
        Dialog::around(text)
            .title(format!("CPU temps ({})", config.platform))
            .button("Settings", move |siv| settings(siv, shared.clone(), dir.clone()))
            .button("Quit", Cursive::quit),
    );
    siv.add_global_callback('q', Cursive::quit);
    // Esc closes an open menu first.
    siv.add_global_callback(Key::Esc, |siv| {
        if siv.screen().len() > 1 {
            siv.pop_layer();
        } else {
            siv.quit();
        }
    });
    siv.add_global_callback(Event::CtrlChar('c'), Cursive::quit);

    let shared = monitor.clone();
    siv.add_global_callback(Event::Refresh, move |siv| {
        let mut m = shared.lock().unwrap();
        if let Err(e) = m.tick() {
            m.error = Some(e);
            siv.quit();
            return;
        }
        let view = m.render();
        siv.call_on_name("table", |v: &mut TextView| v.set_content(view));
    });
    siv.set_fps(2);

    // The UI loop spins without running callbacks once its terminal is gone, so
    // after a grace period the signal thread writes the log and exits itself.
    let done = Arc::new(Mutex::new(false));
    let (sink, shared, flag) = (siv.cb_sink().clone(), monitor.clone(), done.clone());
    let (when, path) = (started.clone(), log.clone());
    std::thread::spawn(move || {
        if signals.forever().next().is_none() {
            return;
        }
        let _ = sink.send(Box::new(Cursive::quit));
        std::thread::sleep(Duration::from_secs(1));
        let done = flag.lock().unwrap();
        if !*done {
            let code = match finish(&shared, &when, &path) {
                Ok(()) => 0,
                Err(e) => {
                    let _ = writeln!(std::io::stderr(), "cputemps: {e}");
                    1
                }
            };
            std::process::exit(code);
        }
    });
    siv.run();
    drop(siv);

    let mut done = done.lock().unwrap();
    *done = true;
    finish(&monitor, &started, &log)
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            let _ = writeln!(std::io::stderr(), "cputemps: {e}");
            ExitCode::FAILURE
        }
    }
}

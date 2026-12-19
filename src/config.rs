// SPDX-License-Identifier: MIT
use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::Path;

const DEFAULTS: [(&str, &str); 2] = [
    ("config.ini", include_str!("../config/config.ini")),
    ("config-rk3588.ini", include_str!("../config/config-rk3588.ini")),
];

pub struct Config {
    pub platform: String,
    pub theme: String,
    cpus: HashMap<u32, String>,
    pub gpu: Option<String>,
    default: Option<String>,
}

impl Config {
    pub fn zone(&self, cpu: u32) -> Option<&str> {
        self.cpus.get(&cpu).or(self.default.as_ref()).map(String::as_str)
    }
}

fn pairs(path: &Path) -> Result<Vec<(String, String)>, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with(['#', ';']))
        .map(|l| {
            l.split_once('=')
                .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
                .ok_or(format!("{}: expected key = value: {l:?}", path.display()))
        })
        .collect()
}

fn create_missing(dir: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dir)?;
    for (name, text) in DEFAULTS {
        match fs::File::create_new(dir.join(name)) {
            Ok(mut file) => file.write_all(text.as_bytes())?,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

// Rewrites only the theme line, keeping comments and other settings.
pub fn save_theme(dir: &Path, theme: &str) -> std::io::Result<()> {
    let path = dir.join("config.ini");
    let mut lines: Vec<String> = fs::read_to_string(&path)?
        .lines()
        .filter(|l| l.split_once('=').is_none_or(|(k, _)| k.trim() != "theme"))
        .map(String::from)
        .collect();
    lines.push(format!("theme = {theme}"));
    let new = dir.join("config.ini.new");
    fs::write(&new, lines.join("\n") + "\n")?;
    fs::rename(new, path)
}

// "cpu4" or "cpu4-7"
fn cpu_range(key: &str) -> Option<std::ops::RangeInclusive<u32>> {
    let numbers = key.strip_prefix("cpu")?;
    let (first, last) = numbers.split_once('-').unwrap_or((numbers, numbers));
    Some(first.parse().ok()?..=last.parse().ok()?)
}

pub fn load(dir: &Path) -> Result<Config, String> {
    create_missing(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;

    let main = dir.join("config.ini");
    let mut platform = None;
    let mut theme = "classic".to_string();
    for (key, value) in pairs(&main)? {
        match key.as_str() {
            "platform" => platform = Some(value),
            "theme" if crate::theme::exists(&value) => theme = value,
            "theme" => return Err(format!("{}: unknown theme {value:?}", main.display())),
            _ => return Err(format!("{}: unknown key {key:?}", main.display())),
        }
    }
    let platform = platform.ok_or(format!("{}: no platform set", main.display()))?;

    let path = dir.join(format!("config-{platform}.ini"));
    let mut config = Config {
        platform,
        theme,
        cpus: HashMap::new(),
        gpu: None,
        default: None,
    };
    for (key, value) in pairs(&path)? {
        if key == "gpu" {
            config.gpu = Some(value);
        } else if key == "default" {
            config.default = Some(value);
        } else {
            let range = cpu_range(&key)
                .ok_or(format!("{}: unknown key {key:?}", path.display()))?;
            for cpu in range {
                config.cpus.insert(cpu, value.clone());
            }
        }
    }
    Ok(config)
}

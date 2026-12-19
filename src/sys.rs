// SPDX-License-Identifier: MIT
use crate::config::Config;
use std::fs;
use std::path::{Path, PathBuf};

pub struct Unit {
    pub name: String,
    pub cooling: PathBuf,
    temp: Option<PathBuf>,
    now: PathBuf,
    cap: PathBuf,
    max: u64,
}

// Frequencies are in kHz.
pub struct Sample {
    pub temp: Option<f64>,
    pub now: u64,
    pub cap: u64,
    pub max: u64,
    pub step: u64,
}

impl Unit {
    pub fn sample(&self) -> Result<Sample, String> {
        // devfreq reports Hz, cpufreq kHz.
        let scale = if self.name == "GPU" { 1000 } else { 1 };
        Ok(Sample {
            temp: self
                .temp
                .as_ref()
                .and_then(|p| number(p).ok())
                .map(|t| t as f64 / 1000.0),
            now: number(&self.now)? / scale,
            cap: number(&self.cap)? / scale,
            max: self.max / scale,
            step: number(&self.cooling.join("cur_state"))?,
        })
    }
}

fn read(path: &Path) -> Result<String, String> {
    fs::read_to_string(path)
        .map(|s| s.trim().to_string())
        .map_err(|e| format!("{}: {e}", path.display()))
}

fn number(path: &Path) -> Result<u64, String> {
    let text = read(path)?;
    text.parse()
        .map_err(|_| format!("{}: not a number: {text:?}", path.display()))
}

fn entries(dir: &Path, prefix: &str) -> Vec<PathBuf> {
    let Ok(list) = fs::read_dir(dir) else {
        return Vec::new();
    };
    list.filter_map(|e| Some(e.ok()?.path()))
        .filter(|p| file_name(p).starts_with(prefix))
        .collect()
}

fn file_name(path: &Path) -> &str {
    path.file_name().and_then(|n| n.to_str()).unwrap_or("")
}

fn by_type(root: &Path, prefix: &str, wanted: impl Fn(&str) -> bool) -> Option<PathBuf> {
    entries(&root.join("class/thermal"), prefix)
        .into_iter()
        .find(|d| read(&d.join("type")).is_ok_and(|t| wanted(&t)))
}

// A sensor named in the config must exist; a core with none configured shows "?".
fn zone(root: &Path, name: Option<&str>) -> Result<Option<PathBuf>, String> {
    let Some(name) = name else {
        return Ok(None);
    };
    by_type(root, "thermal_zone", |t| t == name)
        .map(|d| Some(d.join("temp")))
        .ok_or_else(|| {
            let mut found: Vec<String> = entries(&root.join("class/thermal"), "thermal_zone")
                .iter()
                .filter_map(|d| read(&d.join("type")).ok())
                .collect();
            found.sort();
            format!("no thermal zone {name:?}; this system has: {}", found.join(", "))
        })
}

pub fn discover(root: &Path, config: &Config) -> Result<Vec<Unit>, String> {
    let cpu = root.join("devices/system/cpu");
    let mut policies: Vec<(u32, PathBuf)> = entries(&cpu.join("cpufreq"), "policy")
        .into_iter()
        .filter_map(|p| Some((file_name(&p)["policy".len()..].parse().ok()?, p)))
        .collect();
    policies.sort();

    let mut units = Vec::new();
    for (first, policy) in policies {
        let kind = format!("cpufreq-cpu{first}");
        let cooling = by_type(root, "cooling_device", |t| t == kind)
            .ok_or(format!("no cooling device {kind}: cannot detect throttling"))?;
        for n in read(&policy.join("related_cpus"))?.split_whitespace() {
            let number_of_cpu = n.parse().map_err(|_| format!("bad CPU number {n:?}"))?;
            units.push(Unit {
                name: format!("cpu{n}"),
                cooling: cooling.clone(),
                temp: zone(root, config.zone(number_of_cpu))?,
                now: cpu.join(format!("cpu{n}/cpufreq/scaling_cur_freq")),
                cap: policy.join("scaling_max_freq"),
                max: number(&policy.join("cpuinfo_max_freq"))?,
            });
        }
    }
    if units.is_empty() {
        return Err(format!("no cpufreq policies under {}", cpu.display()));
    }

    let gpu = entries(&root.join("class/devfreq"), "")
        .into_iter()
        .find(|p| file_name(p).ends_with(".gpu"));
    if let Some(gpu) = gpu {
        let cooling = by_type(root, "cooling_device", |t| {
            t.starts_with("devfreq-") && t.contains("gpu")
        })
        .ok_or("no GPU cooling device: cannot detect GPU throttling")?;
        let max = read(&gpu.join("available_frequencies"))?
            .split_whitespace()
            .filter_map(|f| f.parse().ok())
            .max()
            .ok_or("no GPU frequencies listed")?;
        units.push(Unit {
            name: "GPU".to_string(),
            cooling,
            temp: zone(root, config.gpu.as_deref())?,
            now: gpu.join("cur_freq"),
            cap: gpu.join("max_freq"),
            max,
        });
    }
    Ok(units)
}

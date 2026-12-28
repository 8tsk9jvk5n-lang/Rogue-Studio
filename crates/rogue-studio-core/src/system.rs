//! Real local resource measurements. Nothing here is estimated or invented:
//! a value that cannot be measured is `None` and the UI says so.

use serde::Serialize;

use crate::{CoreError, CoreResult};
use sysinfo::{CpuRefreshKind, MemoryRefreshKind, Pid, ProcessRefreshKind, ProcessesToUpdate, RefreshKind, System};

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct HardwareInfo {
    pub os_name: Option<String>,
    pub os_version: Option<String>,
    pub arch: String,
    pub cpu_brand: Option<String>,
    pub physical_cores: Option<usize>,
    pub logical_cores: usize,
    pub total_memory_bytes: u64,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SystemSnapshot {
    /// `None` until two samples exist; CPU usage is a rate.
    pub cpu_usage_percent: Option<f32>,
    pub memory_used_bytes: u64,
    pub memory_total_bytes: u64,
    /// Resident memory of the Rogue Studio process itself.
    pub app_memory_bytes: Option<u64>,
    pub app_cpu_percent: Option<f32>,
    pub sampled_at: i64,
}

pub struct SystemMonitor {
    sys: System,
    pid: Option<Pid>,
    samples: u32,
}

impl SystemMonitor {
    pub fn new() -> CoreResult<Self> {
        let sys = System::new_with_specifics(
            RefreshKind::nothing()
                .with_cpu(CpuRefreshKind::nothing().with_usage())
                .with_memory(MemoryRefreshKind::nothing().with_ram()),
        )
        .map_err(|e| CoreError::System(e.to_string()))?;
        Ok(SystemMonitor { sys, pid: sysinfo::get_current_pid().ok(), samples: 0 })
    }

    pub fn hardware(&self) -> HardwareInfo {
        let cpus = self.sys.cpus();
        HardwareInfo {
            os_name: System::name().ok(),
            os_version: System::os_version().ok(),
            arch: std::env::consts::ARCH.to_string(),
            cpu_brand: cpus.first().map(|c| c.brand().trim().to_string()).filter(|s| !s.is_empty()),
            physical_cores: System::physical_core_count().ok(),
            logical_cores: cpus.len(),
            total_memory_bytes: self.sys.total_memory(),
        }
    }

    /// Refreshes only what the snapshot needs. Cheap enough to call every
    /// couple of seconds while a monitoring view is visible; the UI stops
    /// polling when the view is hidden.
    pub fn snapshot(&mut self) -> SystemSnapshot {
        self.sys.refresh_cpu_usage();
        self.sys.refresh_memory_specifics(MemoryRefreshKind::nothing().with_ram());
        let (app_memory_bytes, app_cpu_percent) = match self.pid {
            Some(pid) => {
                self.sys.refresh_processes_specifics(
                    ProcessesToUpdate::Some(&[pid]),
                    true,
                    ProcessRefreshKind::nothing().with_memory().with_cpu(),
                );
                match self.sys.process(pid) {
                    Some(p) => (Some(p.memory()), (self.samples > 0).then(|| p.cpu_usage())),
                    None => (None, None),
                }
            }
            None => (None, None),
        };
        let cpu = (self.samples > 0).then(|| self.sys.global_cpu_usage());
        self.samples = self.samples.saturating_add(1);
        SystemSnapshot {
            cpu_usage_percent: cpu,
            memory_used_bytes: self.sys.used_memory(),
            memory_total_bytes: self.sys.total_memory(),
            app_memory_bytes,
            app_cpu_percent,
            sampled_at: crate::now_millis(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_sample_does_not_invent_cpu_usage() {
        let mut m = SystemMonitor::new().unwrap();
        let first = m.snapshot();
        assert!(first.cpu_usage_percent.is_none());
        assert!(first.memory_total_bytes > 0);
        std::thread::sleep(sysinfo::MINIMUM_CPU_UPDATE_INTERVAL);
        let second = m.snapshot();
        let cpu = second.cpu_usage_percent.expect("second sample has CPU usage");
        assert!((0.0..=100.0).contains(&cpu));
    }

    #[test]
    fn hardware_reports_cores() {
        let h = SystemMonitor::new().unwrap().hardware();
        assert!(h.logical_cores >= 1);
        assert!(h.total_memory_bytes > 0);
    }
}

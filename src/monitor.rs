use super::*;
use std::time::Instant;
use windows_sys::Win32::{
    NetworkManagement::IpHelper::*,
    System::{ProcessStatus::*, Threading::*},
};
#[derive(Default)]
pub struct Stats {
    previous: Option<(u64, u64)>,
    net: Vec<(u32, u64, u64)>,
    sample: Option<Instant>,
    pub cpu: f32,
    pub ram: f32,
    pub used: f64,
    pub total: f64,
    pub private: f64,
    pub up: f64,
    pub down: f64,
    pub history: [f32; 32],
}
fn ticks(t: FILETIME) -> u64 {
    (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64
}
fn usage(old: (u64, u64), new: (u64, u64)) -> f32 {
    let elapsed = new.1.saturating_sub(old.1);
    if elapsed == 0 {
        return 0.;
    }
    100. * elapsed.saturating_sub(new.0.saturating_sub(old.0)) as f32 / elapsed as f32
}
pub fn speed(b: f64) -> String {
    if b >= 1048576. {
        format!("{:.1} MB/s", b / 1048576.)
    } else {
        format!("{:.0} KB/s", b / 1024.)
    }
}
impl Stats {
    pub unsafe fn update(&mut self) {
        let mut m: MEMORYSTATUSEX = std::mem::zeroed();
        m.dwLength = std::mem::size_of_val(&m) as _;
        if GlobalMemoryStatusEx(&mut m) != 0 {
            self.total = m.ullTotalPhys as f64 / 1073741824.;
            self.used = (m.ullTotalPhys - m.ullAvailPhys) as f64 / 1073741824.;
            self.ram = (100. * self.used / self.total) as f32;
        }
        let mut p: PROCESS_MEMORY_COUNTERS_EX = std::mem::zeroed();
        let len = std::mem::size_of_val(&p) as u32;
        if K32GetProcessMemoryInfo(
            GetCurrentProcess(),
            (&mut p as *mut PROCESS_MEMORY_COUNTERS_EX).cast(),
            len,
        ) != 0
        {
            self.private = p.PrivateUsage as f64 / 1e6;
        }
        let (mut idle, mut kernel, mut user) =
            (std::mem::zeroed(), std::mem::zeroed(), std::mem::zeroed());
        if GetSystemTimes(&mut idle, &mut kernel, &mut user) != 0 {
            let now = (ticks(idle), ticks(kernel) + ticks(user));
            if let Some(old) = self.previous.replace(now) {
                self.cpu = usage(old, now);
                self.history.rotate_left(1);
                self.history[31] = self.cpu;
            }
        }
        let mut table = null_mut();
        if GetIfTable2(&mut table) == 0 {
            let now = Instant::now();
            let dt = self
                .sample
                .replace(now)
                .map(|t| now.duration_since(t).as_secs_f64())
                .unwrap_or(1.)
                .max(0.001);
            let rows = std::slice::from_raw_parts(
                std::ptr::addr_of!((*table).Table).cast::<MIB_IF_ROW2>(),
                (*table).NumEntries as usize,
            );
            let mut next = Vec::new();
            self.up = 0.;
            self.down = 0.;
            for r in rows
                .iter()
                .filter(|r| r.OperStatus == 1 && r.Type != 24 && r.Type != 131)
            {
                if let Some(&(_, rx, tx)) = self.net.iter().find(|x| x.0 == r.InterfaceIndex) {
                    self.down += r.InOctets.saturating_sub(rx) as f64 / dt;
                    self.up += r.OutOctets.saturating_sub(tx) as f64 / dt;
                }
                next.push((r.InterfaceIndex, r.InOctets, r.OutOctets));
            }
            self.net = next;
            FreeMibTable(table.cast());
        }
    }
}
#[test]
fn counters() {
    assert_eq!(usage((100, 200), (125, 300)), 75.);
    assert_eq!(usage((10, 20), (0, 0)), 0.);
    assert_eq!(speed(1048576.), "1.0 MB/s");
}

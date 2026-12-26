//! The macOS side of sysmon (sysmon.rs), its `os` module. Everything else there is shared.
//! CPU from the kernel's tick counters, memory as Activity Monitor's "Memory Used" (app, wired and compressed pages, from
//! vm_stat), GPU and disk from the drivers' own statistics (IOKit), network from the interfaces' byte counters. No
//! permission is needed. macOS does not tell the CPU's clock: how hot the Mac runs (its thermal state) is shown there.
#![allow(unused_imports)]
use super::*;
use std::{ffi::{c_char, c_void, CStr}, time::Instant};
use objc2::rc::{autoreleasepool, Retained};
use objc2_foundation::{ns_string, NSDictionary, NSNumber, NSString};

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct CpuLoad { ticks: [u32; 4] } // user, system, idle, nice
extern "C" {
    fn mach_host_self() -> u32;
    fn host_statistics(host: u32, flavor: i32, info: *mut i32, count: *mut u32) -> i32;
}
#[link(name = "IOKit", kind = "framework")]
extern "C" {
    fn IOServiceMatching(name: *const c_char) -> *const c_void;
    fn IOServiceGetMatchingServices(port: u32, matching: *const c_void, found: *mut u32) -> i32;
    fn IOIteratorNext(iterator: u32) -> u32;
    fn IORegistryEntryCreateCFProperties(entry: u32, out: *mut *mut NSDictionary<NSString>, allocator: *const c_void, options: u32) -> i32;
    fn IOObjectRelease(object: u32) -> i32;
}
const HOST_CPU_LOAD_INFO: i32 = 3;

fn cpu_ticks() -> Option<CpuLoad> {
    // One port for as long as Sora runs (each call would take another).
    static HOST: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    let mut load = CpuLoad::default();
    let mut count = 4u32;
    (unsafe { host_statistics(*HOST.get_or_init(|| mach_host_self()), HOST_CPU_LOAD_INFO, &mut load as *mut CpuLoad as *mut i32, &mut count) } == 0).then_some(load)
}
/// The processor's idle and total time so far (ticks), for the mascot (senses.rs).
pub(crate) fn cpu_times() -> Option<(u64, u64)> { cpu_ticks().map(|t| (t.ticks[2] as u64, t.ticks.iter().map(|v| *v as u64).sum())) }
/// Busy share of the ticks between two readings, in percent (pure; tested).
pub(super) fn busy(before: [u32; 4], now: [u32; 4]) -> Option<f64> {
    let d: Vec<f64> = (0..4).map(|i| now[i].wrapping_sub(before[i]) as f64).collect();
    let total: f64 = d.iter().sum();
    (total > 0.0).then(|| (total - d[2]) / total * 100.0)
}
/// Activity Monitor's "Memory Used" in bytes from `vm_stat` output: anonymous (app) + wired + compressor pages (pure; tested).
pub(super) fn used_from_vm_stat(text: &str) -> Option<u64> {
    let page = text.lines().next()?.split("page size of ").nth(1)?.split_whitespace().next()?.parse::<u64>().ok()?;
    let count = |name: &str| text.lines().find(|l| l.starts_with(name)).and_then(|l| l.rsplit(':').next()).and_then(|v| v.trim().trim_end_matches('.').parse::<u64>().ok());
    let app = count("Anonymous pages")?.saturating_sub(count("Pages purgeable").unwrap_or(0));
    Some((app + count("Pages wired down")? + count("Pages occupied by compressor").unwrap_or(0)) * page)
}
fn total_memory() -> u64 {
    std::process::Command::new("/usr/sbin/sysctl").args(["-n", "hw.memsize"]).output().ok().and_then(|o| String::from_utf8_lossy(&o.stdout).trim().parse().ok()).unwrap_or(0)
}
/// What a driver class says about itself under `group`: one list of numbers for each of its devices.
fn drivers(class: &CStr, group: &NSString, names: &[&NSString]) -> Vec<Vec<Option<f64>>> {
    autoreleasepool(|_| unsafe {
        let (mut all, mut out) = (0u32, Vec::new());
        // The matching dictionary is used up by the call; port 0 is the default one.
        if IOServiceGetMatchingServices(0, IOServiceMatching(class.as_ptr()), &mut all) != 0 { return out; }
        loop {
            let device = IOIteratorNext(all);
            if device == 0 { break; }
            let mut dict = std::ptr::null_mut();
            if IORegistryEntryCreateCFProperties(device, &mut dict, std::ptr::null(), 0) == 0 {
                if let Some(stats) = Retained::from_raw(dict).and_then(|d| d.objectForKey(group)).and_then(|g| g.downcast::<NSDictionary>().ok()) {
                    out.push(names.iter().map(|n| stats.objectForKey(n).and_then(|v| v.downcast::<NSNumber>().ok()).map(|v| v.doubleValue())).collect());
                }
            }
            IOObjectRelease(device);
        }
        IOObjectRelease(all);
        out
    })
}
/// The busiest GPU's use in percent, the hottest one's temperature (Intel Macs' cards tell it, Apple's chips do not), and
/// the most memory one uses (named differently by Apple's chips, Intel's and AMD's cards).
fn gpu() -> (Option<f64>, Option<f64>, Option<f64>) {
    let all = drivers(c"IOAccelerator", ns_string!("PerformanceStatistics"), &[ns_string!("Device Utilization %"), ns_string!("Temperature(C)"),
        ns_string!("In use system memory"), ns_string!("vramUsedBytes"), ns_string!("inUseVidMemoryBytes")]);
    let top = |i: usize| all.iter().filter_map(|d| d[i]).reduce(f64::max);
    (top(0), top(1).filter(|t| *t > 0.0 && *t < 150.0), (2..5).filter_map(top).reduce(f64::max).filter(|b| *b > 0.0))
}
/// Every disk's time spent reading and writing so far, in seconds.
fn disks() -> Vec<f64> {
    drivers(c"IOBlockStorageDriver", ns_string!("Statistics"), &[ns_string!("Total Time (Read)"), ns_string!("Total Time (Write)")])
        .iter().map(|d| (d[0].unwrap_or(0.0) + d[1].unwrap_or(0.0)) / 1e9).collect()
}
/// Bytes in and out so far of each network card: Wi-Fi, Ethernet, a phone's hotspot (en0, en1, ...). VPN tunnels, bridges and
/// the loopback carry the same bytes a second time.
fn cards() -> Vec<(String, u32, u32)> {
    let mut out = Vec::new();
    unsafe {
        let mut list = std::ptr::null_mut();
        if libc::getifaddrs(&mut list) != 0 { return out; }
        let mut at = list;
        while let Some(i) = at.as_ref() {
            if !i.ifa_addr.is_null() && (*i.ifa_addr).sa_family as i32 == libc::AF_LINK && !i.ifa_data.is_null() {
                let (name, data) = (CStr::from_ptr(i.ifa_name).to_string_lossy().into_owned(), &*(i.ifa_data as *const libc::if_data));
                if name.starts_with("en") { out.push((name, data.ifi_ibytes, data.ifi_obytes)); }
            }
            at = i.ifa_next;
        }
        libc::freeifaddrs(list);
    }
    out
}
/// Bytes a second between two readings of the cards; their counters start over after 4 GB (pure; tested).
fn speed(before: &[(String, u32, u32)], now: &[(String, u32, u32)], secs: f64) -> (f64, f64) {
    now.iter().filter_map(|n| before.iter().find(|b| b.0 == n.0).map(|b| (n.1.wrapping_sub(b.1) as f64 / secs, n.2.wrapping_sub(b.2) as f64 / secs))).fold((0.0, 0.0), |a, s| (a.0 + s.0, a.1 + s.1))
}
struct Seen { at: Instant, cpu: Option<CpuLoad>, disks: Vec<f64>, cards: Vec<(String, u32, u32)> }
static LAST: Mutex<Option<Seen>> = Mutex::new(None);
/// One reading. Rates (CPU, disk, network) are measured since the previous call, so the first one has none.
pub(super) fn read() -> Stats {
    let mut s = Stats::default();
    s.mem_total = { static TOTAL: std::sync::OnceLock<u64> = std::sync::OnceLock::new(); *TOTAL.get_or_init(total_memory) };
    s.mem_used = std::process::Command::new("/usr/bin/vm_stat").output().ok().and_then(|o| used_from_vm_stat(&String::from_utf8_lossy(&o.stdout))).unwrap_or(0).min(s.mem_total);
    let pct = |v: f64| v.clamp(0.0, 100.0);
    let (gpu, temp, memory) = gpu();
    (s.gpu, s.gpu_temp, s.gpu_mem) = (gpu.map(pct), temp, memory);
    s.heat = u8::try_from(objc2_foundation::NSProcessInfo::processInfo().thermalState().0).ok().filter(|h| *h < 4);
    let now = Seen { at: Instant::now(), cpu: cpu_ticks(), disks: disks(), cards: cards() };
    let Ok(mut last) = LAST.lock() else { return s };
    if let Some(before) = last.as_ref() {
        let secs = now.at.duration_since(before.at).as_secs_f64().max(0.05);
        if let (Some(a), Some(b)) = (before.cpu, now.cpu) { s.cpu = busy(a.ticks, b.ticks).map(pct); }
        if before.disks.len() == now.disks.len() { s.disk = now.disks.iter().zip(&before.disks).map(|(n, b)| pct((n - b) / secs * 100.0)).reduce(f64::max); }
        if !now.cards.is_empty() { let (down, up) = speed(&before.cards, &now.cards, secs); (s.down, s.up) = (Some(down), Some(up)); }
    }
    *last = Some(now);
    s
}

#[cfg(test)]
mod tests {
    #[test]
    fn cpu_and_memory() {
        assert_eq!(super::busy([10, 10, 80, 0], [20, 20, 140, 0]), Some(25.0));
        let vm = "Mach Virtual Memory Statistics: (page size of 16384 bytes)\nPages free:                               10.\nPages wired down:                        100.\nAnonymous pages:                         300.\nPages purgeable:                          50.\nPages occupied by compressor:             20.\n";
        assert_eq!(super::used_from_vm_stat(vm), Some((250 + 100 + 20) * 16384));
    }
    #[test]
    fn network_speed_over_a_counter_that_starts_again() {
        let card = |n: &str, i, o| (n.to_string(), i, o);
        let (down, up) = super::speed(&[card("en0", u32::MAX - 99, 10), card("en1", 5, 5)], &[card("en0", 900, 510), card("en1", 5, 5), card("en7", 70, 70)], 2.0);
        assert_eq!((down, up), (500.0, 250.0), "a card just plugged in counts from its next reading");
    }
    #[test]
    fn it_reads_this_mac() {
        let first = super::read();
        assert!(first.mem_total > 0 && first.mem_used > 0 && first.cpu.is_none());
        std::thread::sleep(std::time::Duration::from_millis(300));
        let s = super::read();
        println!("{s:?}");
        assert!(s.cpu.is_some_and(|c| (0.0..=100.0).contains(&c)) && s.down.is_some() && s.heat.is_some());
    }
}

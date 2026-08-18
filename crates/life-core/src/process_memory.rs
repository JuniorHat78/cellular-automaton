#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProcessMemoryUsage {
    resident_bytes: usize,
    peak_resident_bytes: usize,
    private_bytes: Option<usize>,
    method: &'static str,
}

impl ProcessMemoryUsage {
    pub const fn new(
        resident_bytes: usize,
        peak_resident_bytes: usize,
        private_bytes: Option<usize>,
        method: &'static str,
    ) -> Self {
        Self {
            resident_bytes,
            peak_resident_bytes,
            private_bytes,
            method,
        }
    }

    pub const fn resident_bytes(self) -> usize {
        self.resident_bytes
    }

    pub const fn peak_resident_bytes(self) -> usize {
        self.peak_resident_bytes
    }

    pub const fn private_bytes(self) -> Option<usize> {
        self.private_bytes
    }

    pub const fn method(self) -> &'static str {
        self.method
    }
}

pub fn current_process_memory() -> Option<ProcessMemoryUsage> {
    platform::current_process_memory()
}

#[cfg(target_os = "windows")]
mod platform {
    use std::ffi::c_void;
    use std::mem::{size_of, zeroed};

    use super::ProcessMemoryUsage;

    type Handle = *mut c_void;

    #[repr(C)]
    struct ProcessMemoryCountersEx {
        cb: u32,
        page_fault_count: u32,
        peak_working_set_size: usize,
        working_set_size: usize,
        quota_peak_paged_pool_usage: usize,
        quota_paged_pool_usage: usize,
        quota_peak_non_paged_pool_usage: usize,
        quota_non_paged_pool_usage: usize,
        pagefile_usage: usize,
        peak_pagefile_usage: usize,
        private_usage: usize,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> Handle;
    }

    #[link(name = "psapi")]
    unsafe extern "system" {
        fn GetProcessMemoryInfo(
            process: Handle,
            counters: *mut ProcessMemoryCountersEx,
            size: u32,
        ) -> i32;
    }

    pub fn current_process_memory() -> Option<ProcessMemoryUsage> {
        // SAFETY: Windows returns a pseudo-handle valid for this process. The
        // counter buffer has the documented C layout and its byte size is
        // supplied in `cb` and to GetProcessMemoryInfo.
        unsafe {
            let mut counters: ProcessMemoryCountersEx = zeroed();
            let size = u32::try_from(size_of::<ProcessMemoryCountersEx>()).ok()?;
            counters.cb = size;
            if GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, size) == 0 {
                return None;
            }
            Some(ProcessMemoryUsage::new(
                counters.working_set_size,
                counters.peak_working_set_size,
                Some(counters.private_usage),
                "windows-get-process-memory-info",
            ))
        }
    }
}

#[cfg(target_os = "linux")]
mod platform {
    use super::ProcessMemoryUsage;

    pub fn current_process_memory() -> Option<ProcessMemoryUsage> {
        let status = std::fs::read_to_string("/proc/self/status").ok()?;
        let resident = parse_kib_field(&status, "VmRSS:")?;
        let peak = parse_kib_field(&status, "VmHWM:").unwrap_or(resident);
        let private = parse_kib_field(&status, "RssAnon:");
        Some(ProcessMemoryUsage::new(
            resident,
            peak,
            private,
            "linux-proc-status",
        ))
    }

    fn parse_kib_field(status: &str, name: &str) -> Option<usize> {
        let line = status.lines().find(|line| line.starts_with(name))?;
        let kib = line.split_whitespace().nth(1)?.parse::<usize>().ok()?;
        kib.checked_mul(1024)
    }
}

#[cfg(not(any(target_os = "windows", target_os = "linux")))]
mod platform {
    use super::ProcessMemoryUsage;

    pub fn current_process_memory() -> Option<ProcessMemoryUsage> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::current_process_memory;

    #[test]
    fn platform_sampler_reports_coherent_values_when_supported() {
        if let Some(memory) = current_process_memory() {
            assert!(memory.resident_bytes() > 0);
            assert!(memory.peak_resident_bytes() >= memory.resident_bytes());
            assert!(!memory.method().is_empty());
        }
    }
}

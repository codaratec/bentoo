// SPDX-License-Identifier: MIT
//! Working-set snapshots of an owned Windows JobObject, including nested jobs.
use super::*;
use std::ffi::c_void;
type Handle = *mut c_void;
#[repr(C)]
struct Counters {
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
}
#[link(name = "kernel32")]
unsafe extern "system" {
    fn QueryInformationJobObject(
        job: Handle,
        class: i32,
        info: *mut c_void,
        size: u32,
        returned: *mut u32,
    ) -> i32;
    fn OpenProcess(access: u32, inherit: i32, pid: u32) -> Handle;
    fn IsProcessInJob(process: Handle, job: Handle, result: *mut i32) -> i32;
    fn K32GetProcessMemoryInfo(process: Handle, counters: *mut Counters, size: u32) -> i32;
    fn WaitForSingleObject(handle: Handle, milliseconds: u32) -> u32;
    fn CloseHandle(handle: Handle) -> i32;
}
struct Process(Handle);
impl Drop for Process {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}
pub(in crate::check_runner) fn sample(job: Handle) -> io::Result<Option<u64>> {
    const LIMIT: usize = 4096;
    let mut capacity = 128usize;
    let pids = loop {
        // DWORD assigned/count, then ULONG_PTR pids. usize allocation keeps
        // the PID array naturally aligned on both Windows pointer widths.
        let size = 8 + capacity * std::mem::size_of::<usize>();
        let mut storage = vec![0usize; size.div_ceil(std::mem::size_of::<usize>())];
        let pointer = storage.as_mut_ptr().cast::<u8>();
        let success = unsafe {
            QueryInformationJobObject(job, 3, pointer.cast(), size as u32, std::ptr::null_mut())
        };
        let error = if success == 0 {
            Some(io::Error::last_os_error())
        } else {
            None
        };
        let assigned = unsafe { pointer.cast::<u32>().read() } as usize;
        let count = unsafe { pointer.add(4).cast::<u32>().read() } as usize;
        if assigned > LIMIT || count > capacity {
            return Err(invalid("owned memory process-count budget exceeded"));
        }
        if count < assigned
            || error
                .as_ref()
                .is_some_and(|e| e.raw_os_error() == Some(234))
        {
            if capacity >= LIMIT {
                return Err(invalid("owned process list did not stabilize"));
            }
            capacity = (capacity * 2).max(assigned).min(LIMIT);
            continue;
        }
        if let Some(error) = error {
            return Err(error);
        }
        let pids =
            unsafe { std::slice::from_raw_parts(pointer.add(8).cast::<usize>(), count) }.to_vec();
        break pids;
    };
    let mut total = 0u64;
    let mut observed = false;
    for pid in pids {
        let pid = u32::try_from(pid).map_err(invalid)?;
        // QUERY_LIMITED_INFORMATION + SYNCHRONIZE. No VM_READ, termination,
        // traversal of global Chrome processes, or unrelated process access.
        let process = Process(unsafe { OpenProcess(0x1000 | 0x0010_0000, 0, pid) });
        if process.0.is_null() {
            let error = io::Error::last_os_error();
            if error.raw_os_error() == Some(87) {
                continue;
            } // already exited
            return Err(error);
        }
        let mut member = 0;
        if unsafe { IsProcessInJob(process.0, job, &mut member) } == 0 {
            return Err(io::Error::last_os_error());
        }
        if member == 0 {
            // The original PID exited and was reused outside our job. Do not
            // query that unrelated process's memory.
            continue;
        }
        let mut counters: Counters = unsafe { std::mem::zeroed() };
        counters.cb = std::mem::size_of::<Counters>() as u32;
        if unsafe {
            K32GetProcessMemoryInfo(
                process.0,
                &mut counters,
                std::mem::size_of::<Counters>() as u32,
            )
        } == 0
        {
            if unsafe { WaitForSingleObject(process.0, 0) } == 0 {
                continue;
            }
            return Err(io::Error::last_os_error());
        }
        total = total
            .checked_add(counters.working_set_size as u64)
            .ok_or_else(|| invalid("resident memory overflow"))?;
        if total > MAX_RSS {
            return Err(invalid("resident-memory byte budget exceeded"));
        }
        observed |= counters.working_set_size > 0;
    }
    Ok(observed.then_some(total))
}

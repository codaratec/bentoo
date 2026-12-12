// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! One process-wide native console cancellation handler. The Arc stays alive
//! for the process lifetime, including any in-flight operating-system callback.
use std::{
    io,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, OnceLock,
    },
};
static FLAG: OnceLock<Arc<AtomicBool>> = OnceLock::new();
pub struct Guard {
    #[cfg(unix)]
    previous: usize,
    #[cfg(unix)]
    previous_term: usize,
    #[cfg(windows)]
    installed: bool,
}
fn request() {
    if let Some(flag) = FLAG.get() {
        flag.store(true, Ordering::Release);
    }
}
#[cfg(windows)]
#[link(name = "Kernel32")]
unsafe extern "system" {
    fn SetConsoleCtrlHandler(
        handler: Option<unsafe extern "system" fn(u32) -> i32>,
        add: i32,
    ) -> i32;
}
#[cfg(windows)]
unsafe extern "system" fn console_event(event: u32) -> i32 {
    if matches!(event, 0 | 1 | 2 | 5 | 6) {
        request();
        1
    } else {
        0
    }
}
#[cfg(unix)]
unsafe extern "C" {
    fn signal(signal: i32, handler: usize) -> usize;
}
#[cfg(unix)]
extern "C" fn interrupt(_signal: i32) {
    request();
}
pub fn install(flag: Arc<AtomicBool>) -> io::Result<Guard> {
    FLAG.set(flag)
        .map_err(|_| io::Error::other("native cancellation handler was already installed"))?;
    #[cfg(windows)]
    {
        let installed = unsafe { SetConsoleCtrlHandler(Some(console_event), 1) } != 0;
        if !installed {
            let error = io::Error::last_os_error();
            if error.raw_os_error() != Some(6) {
                return Err(error);
            }
        }
        Ok(Guard { installed })
    }
    #[cfg(unix)]
    {
        let previous = unsafe { signal(2, interrupt as *const () as usize) };
        if previous == usize::MAX {
            return Err(io::Error::last_os_error());
        }
        let previous_term = unsafe { signal(15, interrupt as *const () as usize) };
        if previous_term == usize::MAX {
            let error = io::Error::last_os_error();
            unsafe {
                signal(2, previous);
            }
            return Err(error);
        }
        Ok(Guard {
            previous,
            previous_term,
        })
    }
    #[cfg(not(any(windows, unix)))]
    {
        Err(io::Error::other(
            "native cancellation is unsupported on this platform",
        ))
    }
}
impl Drop for Guard {
    fn drop(&mut self) {
        #[cfg(windows)]
        if self.installed {
            unsafe {
                SetConsoleCtrlHandler(Some(console_event), 0);
            }
        }
        #[cfg(unix)]
        unsafe {
            signal(2, self.previous);
            signal(15, self.previous_term);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn console_cancellation_sets_the_runner_flag() {
        let flag = Arc::new(AtomicBool::new(false));
        let _guard = install(flag.clone()).unwrap();
        #[cfg(windows)]
        {
            assert_eq!(unsafe { console_event(0) }, 1);
            assert_eq!(unsafe { console_event(9) }, 0);
        }
        #[cfg(unix)]
        interrupt(2);
        assert!(flag.load(Ordering::Acquire));
    }
}

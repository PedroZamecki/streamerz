//! COM for the whole program (Windows). What Windows hands out through it (the voices, the sound devices, what
//! plays) is kept by the library that calls it, and Windows unloads all of that when the last thread that
//! started COM ends: the next call then crashed the program. Started here once, it lasts as long as we do.

/// Starts COM for every thread that doesn't start it itself. Call it before anything that needs it.
pub fn start() {
    static STARTED: std::sync::Once = std::sync::Once::new();
    // SAFETY: takes nothing from us, and is never undone. Without it, the call that follows says so itself.
    STARTED.call_once(|| unsafe {
        let _ = windows::Win32::System::Com::CoIncrementMTAUsage();
    });
}

#[cfg(test)]
mod tests {
    #[test]
    fn what_windows_hands_out_outlives_the_thread_that_asked_first() {
        for _ in 0..3 {
            std::thread::spawn(|| {
                let _ = crate::sound::devices();
                let _ = crate::voice::windows_voices();
            })
            .join()
            .unwrap();
        }
    }
}

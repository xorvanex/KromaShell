//! RAII guard for COM apartment initialization on worker threads.

use windows::{
    Win32::{
        Foundation::RPC_E_CHANGED_MODE,
        System::Com::{
            COINIT, COINIT_APARTMENTTHREADED, COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize,
        },
    },
    core::HRESULT,
};

/// Balances a successful `CoInitializeEx` call on the current thread.
///
/// Always bind to a named variable (e.g. `let _com = ComApartment::sta();`),
/// never `let _ = ...`, so the guard lives for the full worker scope.
pub struct ComApartment {
    uninitialize: bool,
}

impl ComApartment {
    /// Initializes COM with `flags`. Only calls `CoUninitialize` on drop when
    /// initialization succeeded (`S_OK` or `S_FALSE`).
    pub fn init(flags: COINIT) -> Result<Self, HRESULT> {
        // SAFETY: Initializes COM for the calling thread only; matched by
        // `CoUninitialize` in `Drop` iff `status.is_ok()`.
        let status = unsafe { CoInitializeEx(None, flags) };
        if status.is_ok() {
            Ok(Self { uninitialize: true })
        } else {
            Err(status)
        }
    }

    /// Initializes COM with `flags`, accepting a thread already initialized in
    /// the opposite apartment mode (`RPC_E_CHANGED_MODE`) without taking
    /// ownership of its uninitialization.
    pub fn init_or_existing(flags: COINIT) -> Result<Self, HRESULT> {
        match Self::init(flags) {
            Ok(guard) => Ok(guard),
            Err(status) if status == RPC_E_CHANGED_MODE => Ok(Self {
                uninitialize: false,
            }),
            Err(status) => Err(status),
        }
    }

    /// Initializes a single-threaded apartment (`COINIT_APARTMENTTHREADED`).
    #[must_use]
    pub fn sta() -> Option<Self> {
        Self::init(COINIT_APARTMENTTHREADED).ok()
    }

    /// Initializes a multi-threaded apartment (`COINIT_MULTITHREADED`).
    #[must_use]
    pub fn mta() -> Option<Self> {
        Self::init(COINIT_MULTITHREADED).ok()
    }
}

impl Drop for ComApartment {
    fn drop(&mut self) {
        if self.uninitialize {
            // SAFETY: Matches the successful `CoInitializeEx` call in `init`.
            unsafe { CoUninitialize() };
        }
    }
}

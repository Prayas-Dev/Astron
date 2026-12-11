use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

static GLOBAL_ESTOP: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone)]
pub struct CancelToken {
    local: Arc<AtomicBool>,
    estop: EmergencyStop,
}

impl CancelToken {
    pub fn new(estop: EmergencyStop) -> Self {
        Self {
            local: Arc::new(AtomicBool::new(false)),
            estop,
        }
    }

    pub fn cancel(&self) {
        self.local.store(true, Ordering::SeqCst);
    }

    pub fn is_cancelled(&self) -> bool {
        self.local.load(Ordering::SeqCst) || self.estop.is_tripped()
    }
}

#[derive(Debug, Clone)]
pub struct EmergencyStop {
    flag: Option<Arc<AtomicBool>>,
}

impl Default for EmergencyStop {
    fn default() -> Self {
        Self::global()
    }
}

impl EmergencyStop {
    /// Uses the process-wide global emergency stop flag.
    pub fn global() -> Self {
        Self { flag: None }
    }

    /// Creates an isolated emergency stop flag (useful for unit tests).
    pub fn isolated() -> Self {
        Self {
            flag: Some(Arc::new(AtomicBool::new(false))),
        }
    }

    pub fn trip(&self) {
        match &self.flag {
            Some(f) => f.store(true, Ordering::SeqCst),
            None => GLOBAL_ESTOP.store(true, Ordering::SeqCst),
        }
    }

    pub fn reset(&self) {
        match &self.flag {
            Some(f) => f.store(false, Ordering::SeqCst),
            None => GLOBAL_ESTOP.store(false, Ordering::SeqCst),
        }
    }

    pub fn is_tripped(&self) -> bool {
        match &self.flag {
            Some(f) => f.load(Ordering::SeqCst),
            None => GLOBAL_ESTOP.load(Ordering::SeqCst),
        }
    }

    pub fn new_token(&self) -> CancelToken {
        CancelToken::new(self.clone())
    }
}

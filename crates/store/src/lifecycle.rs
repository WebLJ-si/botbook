//! Reserve API blocking work before submission so cancellation cannot hide an issued mutation.
use botbook_core::{Error, Result};
use std::sync::{Arc, Mutex};

#[derive(Debug, Default)]
struct State {
    closing: bool,
    pending: usize,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Lifecycle(Arc<Mutex<State>>);

/// Kept inside the blocking closure, rather than its cancellable async caller.
pub struct ApiOperation(Lifecycle);

impl Lifecycle {
    pub fn reserve(&self) -> Result<ApiOperation> {
        let mut state = self.0.lock().map_err(|_| Error::Storage)?;
        if state.closing {
            return Err(Error::ServiceStopping);
        }
        state.pending = state.pending.checked_add(1).ok_or(Error::Storage)?;
        Ok(ApiOperation(self.clone()))
    }
    pub fn close(&self) -> Result<()> {
        self.0.lock().map_err(|_| Error::Storage)?.closing = true;
        Ok(())
    }
    pub fn pending(&self) -> Result<usize> {
        Ok(self.0.lock().map_err(|_| Error::Storage)?.pending)
    }
}

impl Drop for ApiOperation {
    fn drop(&mut self) {
        if let Ok(mut state) = self.0.0.lock() {
            state.pending -= 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closing_rejects_new_work_but_keeps_issued_work_until_completion() {
        let lifecycle = Lifecycle::default();
        let other = lifecycle.clone();
        let operation = other.reserve().unwrap();
        let (release, wait) = std::sync::mpsc::channel();
        let handle = std::thread::spawn(move || {
            let _operation = operation;
            wait.recv().unwrap();
        });
        lifecycle.close().unwrap();
        assert!(matches!(other.reserve(), Err(Error::ServiceStopping)));
        assert_eq!(lifecycle.pending().unwrap(), 1);
        release.send(()).unwrap();
        handle.join().unwrap();
        assert_eq!(lifecycle.pending().unwrap(), 0);
    }
}

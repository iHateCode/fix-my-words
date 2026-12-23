use std::sync::{Arc, Mutex, MutexGuard};

use fix_my_words_poc::types::*;

#[derive(Clone, Default)]
pub struct FakeKeyStore(Arc<Mutex<KeyStoreState>>);

#[derive(Default)]
pub struct KeyStoreState {
    pub key: Option<ApiKey>,
    /// Every call fails with this until it is set back to `None`.
    pub error: Option<KeyStoreError>,
    /// How many times the key was read, to show that a test run never opened the store.
    pub reads: usize,
}

impl FakeKeyStore {
    pub fn state(&self) -> MutexGuard<'_, KeyStoreState> {
        self.0.lock().unwrap()
    }
}

impl KeyStore for FakeKeyStore {
    fn read(&self) -> Result<Option<ApiKey>, KeyStoreError> {
        let mut state = self.state();
        state.reads += 1;
        state.error.map_or(Ok(state.key.clone()), Err)
    }

    fn save(&self, key: &ApiKey) -> Result<(), KeyStoreError> {
        let mut state = self.state();
        if let Some(error) = state.error {
            return Err(error);
        }
        state.key = Some(key.clone());
        Ok(())
    }

    fn remove(&self) -> Result<(), KeyStoreError> {
        let mut state = self.state();
        if let Some(error) = state.error {
            return Err(error);
        }
        state.key = None;
        Ok(())
    }
}

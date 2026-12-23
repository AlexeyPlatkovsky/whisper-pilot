//! Who uses the speech model right now. Only one user at a time: two decodes
//! would compete for the GPU, and a model must not go away under its user.

use crate::error::{AppError, Result};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) enum ModelUser {
    Transcription,
    Meeting,
    Recorder,
    /// Changing the selected model or deleting one.
    Settings,
}

impl ModelUser {
    fn activity(self) -> &'static str {
        match self {
            Self::Transcription => "A file is being transcribed. Wait until it is done.",
            Self::Meeting => "A Meeting is running. Stop it and wait until it is done.",
            Self::Recorder => "Recorder is running. Stop it and wait until it is done.",
            Self::Settings => "The speech model is being changed. Try again in a moment.",
        }
    }
}

type Holder = Mutex<Option<ModelUser>>;

fn lock(holder: &Holder) -> MutexGuard<'_, Option<ModelUser>> {
    holder.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Default)]
pub(crate) struct ModelClaims(Arc<Holder>);

impl ModelClaims {
    pub(crate) fn claim(&self, user: ModelUser) -> Result<ModelClaim> {
        let mut holder = lock(&self.0);
        if let Some(holder) = *holder {
            return Err(AppError::Busy(holder.activity()));
        }
        *holder = Some(user);
        Ok(ModelClaim(Arc::clone(&self.0)))
    }
}

/// The right to use the speech model, given back when this is dropped.
pub(crate) struct ModelClaim(Arc<Holder>);

impl Drop for ModelClaim {
    fn drop(&mut self) {
        *lock(&self.0) = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_one_user_holds_the_model_and_the_other_learns_who() {
        let claims = ModelClaims::default();
        let claim = claims.claim(ModelUser::Meeting).unwrap();

        for user in [ModelUser::Transcription, ModelUser::Meeting] {
            let error = claims.claim(user).err().expect("the model is in use");
            assert!(error.to_string().contains("Meeting is running"), "{error}");
        }

        drop(claim);
        assert!(claims.claim(ModelUser::Settings).is_ok());
    }

    #[test]
    fn a_claim_moves_to_a_worker_and_ends_with_it_even_after_a_panic() {
        let claims = ModelClaims::default();
        let claim = claims.claim(ModelUser::Recorder).unwrap();

        let worker = std::thread::spawn(move || {
            let _claim = claim;
            panic!("the worker failed");
        });

        assert!(worker.join().is_err());
        assert!(claims.claim(ModelUser::Transcription).is_ok());
    }
}

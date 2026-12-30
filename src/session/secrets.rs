//! Requests from the control API to list vault handles or paste a secret by
//! its handle. The app thread answers them in `secret_api.rs`; every paste
//! asks the user first. Nothing here ever carries a secret.

use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender, TrySendError};
use std::time::Duration;

use serde_json::Value;

/// How long a paste request waits for the user. The app closes its prompt a
/// little earlier, so the caller hears "not answered" instead of a timeout.
pub(crate) const ANSWER_TIMEOUT: Duration = Duration::from_secs(180);

#[derive(Clone, Debug)]
pub(crate) struct SecretPasteRequest {
    /// `SECRET_…`, as `SecretEntry::handle` spells it.
    pub handle: String,
    /// The terminal, pinned when the request arrived.
    pub pane_id: u64,
    pub press_enter: bool,
    /// Who is asking, shown to the user. The caller picks it: never trust it.
    pub client: String,
}

pub(crate) enum SecretRequest {
    /// Handles and labels, while the vault is unlocked.
    List,
    Paste(SecretPasteRequest),
}

pub(crate) struct QueuedSecret {
    pub request: SecretRequest,
    pub reply: SecretReply,
}

pub(crate) struct SecretReply(SyncSender<Result<Value, String>>);

impl SecretReply {
    pub(crate) fn finish(self, result: Result<Value, String>) {
        let _ = self.0.try_send(result);
    }
}

#[derive(Clone)]
pub(crate) struct SecretDispatcher(SyncSender<QueuedSecret>);

pub(crate) struct SecretInbox(Receiver<QueuedSecret>);

pub(crate) struct SecretPending(Receiver<Result<Value, String>>);

pub(crate) fn bounded(capacity: usize) -> (SecretDispatcher, SecretInbox) {
    let (sender, receiver) = mpsc::sync_channel(capacity);
    (SecretDispatcher(sender), SecretInbox(receiver))
}

impl SecretDispatcher {
    pub(crate) fn submit(&self, request: SecretRequest) -> Result<SecretPending, String> {
        let (reply, receiver) = mpsc::sync_channel(1);
        self.0
            .try_send(QueuedSecret {
                request,
                reply: SecretReply(reply),
            })
            .map_err(|error| match error {
                TrySendError::Full(_) => "Too many secret requests are waiting.".to_owned(),
                TrySendError::Disconnected(_) => "The app is closing.".to_owned(),
            })?;
        Ok(SecretPending(receiver))
    }
}

impl SecretInbox {
    pub(crate) fn try_next(&self) -> Option<QueuedSecret> {
        self.0.try_recv().ok()
    }
}

impl SecretPending {
    pub(crate) fn recv_timeout(&self, timeout: Duration) -> Result<Value, String> {
        match self.0.recv_timeout(timeout) {
            Ok(result) => result,
            Err(RecvTimeoutError::Timeout) => {
                Err("No answer in time (the user has not answered the request).".into())
            }
            Err(RecvTimeoutError::Disconnected) => Err("The app is closing.".into()),
        }
    }
}

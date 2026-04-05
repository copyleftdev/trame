/// Errors that can occur during transport operations.
#[derive(Debug)]
pub enum TransportError {
    /// An I/O error occurred.
    Io(std::io::Error),
    /// No messages are available.
    NoMessages,
    /// The envelope is invalid.
    InvalidEnvelope(String),
    /// Sending failed.
    SendFailed(String),
}

impl From<std::io::Error> for TransportError {
    fn from(err: std::io::Error) -> Self {
        Self::Io(err)
    }
}

impl std::fmt::Display for TransportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(err) => write!(f, "I/O error: {err}"),
            Self::NoMessages => write!(f, "no messages available"),
            Self::InvalidEnvelope(msg) => write!(f, "invalid envelope: {msg}"),
            Self::SendFailed(msg) => write!(f, "send failed: {msg}"),
        }
    }
}

impl std::error::Error for TransportError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(err) => Some(err),
            _ => None,
        }
    }
}

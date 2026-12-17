//! Classification of HTTP/transport failures shared by the remote service clients (`GitHubError`, `PatronusError`,
//! `YouTrackError`): retryability (`is_transient`, `is_asked_again`) and whether a write's answer may have been lost
//! (`answer_lost`).

/// The transport or HTTP failure kind of a remote service call, independent of service-specific error variants
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HttpFailureKind {
  /// HTTP status code returned by the server
  HttpStatus(u16),
  /// Request timed out
  Timeout,
  /// No connection (offline, DNS, TLS): the request never went out
  Network,
  /// The request went out and the connection broke off before the full answer came back
  Dropped,
  /// The response body could not be read or parsed as expected
  InvalidResponse,
  /// Refused by the service (401, 403/404, rate limit, SSO, ...)
  Rejected,
}

impl HttpFailureKind {
  /// Worth asking again: the server or the network failed, not the request
  #[must_use]
  pub const fn is_transient(self) -> bool {
    match self {
      Self::HttpStatus(status) => status >= 500,
      Self::Timeout | Self::Network | Self::Dropped => true,
      Self::Rejected | Self::InvalidResponse => false,
    }
  }

  /// A read is asked once more after it: the server failed, or the connection did (refused, reset); never after a
  /// timeout, which already waited all the time a read has
  #[must_use]
  pub const fn is_asked_again(self) -> bool {
    self.is_transient() && !matches!(self, Self::Timeout)
  }

  /// Of a write: it went out and its answer was lost, so whether the service applied it is not known. A timeout after
  /// the connect, a connection that broke off, an unreadable/unexpected body, or gateway timeout (504); never a refusal
  /// or a request that never went out
  #[must_use]
  pub const fn answer_lost(self) -> bool {
    match self {
      Self::Timeout | Self::Dropped | Self::InvalidResponse => true,
      Self::HttpStatus(status) => status == 504,
      Self::Rejected | Self::Network => false,
    }
  }
}

/// Implements `is_transient`, `is_asked_again`, and `answer_lost` as `pub const fn`s on an HTTP client error enum
/// whose variants include `Http { status, .. }`, `Timeout`, `Network(_)`, `Dropped(_)`, and `InvalidResponse(_)`.
#[macro_export]
macro_rules! impl_http_error_classification {
  ($ty:ty, rejected: $rejected:pat) => {
    impl $ty {
      const fn failure_kind(&self) -> $crate::http_error::HttpFailureKind {
        match self {
          Self::Http { status, .. } => $crate::http_error::HttpFailureKind::HttpStatus(*status),
          Self::Timeout => $crate::http_error::HttpFailureKind::Timeout,
          Self::Network(_) => $crate::http_error::HttpFailureKind::Network,
          Self::Dropped(_) => $crate::http_error::HttpFailureKind::Dropped,
          Self::InvalidResponse(_) => $crate::http_error::HttpFailureKind::InvalidResponse,
          $rejected => $crate::http_error::HttpFailureKind::Rejected,
        }
      }

      /// Worth asking again: the server or the network failed, not the request
      #[must_use]
      pub const fn is_transient(&self) -> bool {
        self.failure_kind().is_transient()
      }

      /// A read is asked once more after it: the server failed, or the connection did (refused, reset); never after a
      /// timeout, which already waited all the time a read has
      #[must_use]
      pub const fn is_asked_again(&self) -> bool {
        self.failure_kind().is_asked_again()
      }

      /// Of a write: it went out and its answer was lost, so whether the service applied it is not known
      #[must_use]
      pub const fn answer_lost(&self) -> bool {
        self.failure_kind().answer_lost()
      }
    }
  };
}

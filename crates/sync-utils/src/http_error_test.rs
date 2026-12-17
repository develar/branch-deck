use crate::http_error::HttpFailureKind;

#[test]
fn failure_kind_classifies_transient_asked_again_and_answer_lost() {
  let cases = [
    // (kind, is_transient, is_asked_again, answer_lost)
    (HttpFailureKind::HttpStatus(504), true, true, true),
    (HttpFailureKind::HttpStatus(500), true, true, false),
    (HttpFailureKind::HttpStatus(502), true, true, false),
    (HttpFailureKind::HttpStatus(503), true, true, false),
    (HttpFailureKind::HttpStatus(429), false, false, false),
    (HttpFailureKind::HttpStatus(400), false, false, false),
    (HttpFailureKind::HttpStatus(404), false, false, false),
    (HttpFailureKind::Timeout, true, false, true),
    (HttpFailureKind::Network, true, true, false),
    (HttpFailureKind::Dropped, true, true, true),
    (HttpFailureKind::InvalidResponse, false, false, true),
    (HttpFailureKind::Rejected, false, false, false),
  ];

  for (kind, transient, asked_again, lost) in cases {
    assert_eq!(kind.is_transient(), transient, "{kind:?} is_transient");
    assert_eq!(kind.is_asked_again(), asked_again, "{kind:?} is_asked_again");
    assert_eq!(kind.answer_lost(), lost, "{kind:?} answer_lost");
  }
}

enum SampleClientError {
  Http { status: u16 },
  Timeout,
  Network(()),
  Dropped(()),
  InvalidResponse(()),
  Unauthorized,
  RateLimited,
}

#[expect(unreachable_pub, reason = "macro expands pub methods on a test-only enum")]
const _: () = {
  crate::impl_http_error_classification!(SampleClientError, rejected: Self::Unauthorized | Self::RateLimited);
};

#[test]
fn macro_delegates_classification_for_client_error_variants() {
  assert!(SampleClientError::Http { status: 504 }.answer_lost());
  assert!(SampleClientError::Http { status: 504 }.is_asked_again());
  assert!(!SampleClientError::Http { status: 503 }.answer_lost());
  assert!(SampleClientError::Http { status: 503 }.is_transient());
  assert!(!SampleClientError::Http { status: 429 }.is_transient());
  assert!(SampleClientError::Timeout.is_transient());
  assert!(!SampleClientError::Timeout.is_asked_again());
  assert!(SampleClientError::Timeout.answer_lost());
  assert!(SampleClientError::Network(()).is_asked_again());
  assert!(!SampleClientError::Network(()).answer_lost());
  assert!(SampleClientError::Dropped(()).answer_lost());
  assert!(SampleClientError::InvalidResponse(()).answer_lost());
  assert!(!SampleClientError::InvalidResponse(()).is_transient());
  assert!(!SampleClientError::Unauthorized.is_transient());
  assert!(!SampleClientError::Unauthorized.answer_lost());
  assert!(!SampleClientError::RateLimited.is_transient());
  assert!(!SampleClientError::RateLimited.answer_lost());
}

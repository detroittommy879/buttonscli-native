//! Explicit, one-shot feedback submission. No feedback is queued or sent in the background.
//!
//! The receiver is `feedback-server/` (it runs on buttonscli.com). Both sides
//! check `tests/fixtures/feedback-contract.json`: change the three together.

use serde::Deserialize;
use serde_json::json;

use crate::assistant::transport::{
    HttpTransport, Method, Request, ReqwestTransport, TransportError,
};

const FEEDBACK_URL: &str = "https://buttonscli.com/feedback/api/v1/send";
const MAX_MESSAGE_CHARS: usize = 2_000;
const MAX_CONTACT_CHARS: usize = 160;
const MAX_ANSWER_CHARS: usize = 8_000;
const MAX_QUESTION_CHARS: usize = 2_000;
const MAX_MODEL_CHARS: usize = 160;
const HTTP: ReqwestTransport = ReqwestTransport;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum FeedbackCategory {
    /// A report about something an AI wrote; see [`AiReport`].
    AiAnswer,
    FeatureRequest,
    BugReport,
    UiIdea,
    AiHelp,
    Performance,
    Pricing,
    Other,
}

impl FeedbackCategory {
    pub(crate) const ALL: [Self; 8] = [
        Self::AiAnswer,
        Self::FeatureRequest,
        Self::BugReport,
        Self::UiIdea,
        Self::AiHelp,
        Self::Performance,
        Self::Pricing,
        Self::Other,
    ];

    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::AiAnswer => "ai-answer",
            Self::FeatureRequest => "feature-request",
            Self::BugReport => "bug-report",
            Self::UiIdea => "ui-idea",
            Self::AiHelp => "ai-help",
            Self::Performance => "performance",
            Self::Pricing => "pricing",
            Self::Other => "other",
        }
    }

    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::AiAnswer => crate::i18n::key("Bad AI answer"),
            Self::FeatureRequest => crate::i18n::key("Feature request"),
            Self::BugReport => crate::i18n::key("Bug report"),
            Self::UiIdea => crate::i18n::key("UI idea"),
            Self::AiHelp => crate::i18n::key("AI Help"),
            Self::Performance => crate::i18n::key("Performance issue"),
            Self::Pricing => crate::i18n::key("Pricing concern"),
            Self::Other => crate::i18n::key("Other complaint or idea"),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum ReportReason {
    Harmful,
    DangerousCommand,
    #[default]
    Wrong,
    Privacy,
    Other,
}

impl ReportReason {
    pub(crate) const ALL: [Self; 5] = [
        Self::Harmful,
        Self::DangerousCommand,
        Self::Wrong,
        Self::Privacy,
        Self::Other,
    ];

    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Harmful => "harmful",
            Self::DangerousCommand => "dangerous-command",
            Self::Wrong => "wrong",
            Self::Privacy => "privacy",
            Self::Other => "other",
        }
    }

    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Harmful => crate::i18n::key("Harmful or offensive"),
            Self::DangerousCommand => crate::i18n::key("Dangerous command"),
            Self::Wrong => crate::i18n::key("Wrong or misleading"),
            Self::Privacy => crate::i18n::key("Shows private information"),
            Self::Other => crate::i18n::key("Something else"),
        }
    }
}

/// What a report about an AI answer carries. The texts are masked when the
/// report is made, so the form shows exactly what would be sent.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct AiReport {
    pub(crate) reason: ReportReason,
    pub(crate) answer: String,
    pub(crate) question: String,
    pub(crate) model: String,
    pub(crate) include_answer: bool,
    /// Off until the person ticks it: a question can hold private details.
    pub(crate) include_question: bool,
}

impl AiReport {
    pub(crate) fn new(answer: &str, question: &str, model: &str) -> Self {
        Self {
            reason: ReportReason::default(),
            answer: masked_model_text(answer, MAX_ANSWER_CHARS),
            question: masked_model_text(question, MAX_QUESTION_CHARS),
            model: masked_model_text(model, MAX_MODEL_CHARS),
            include_answer: true,
            include_question: false,
        }
    }

    fn sends_answer(&self) -> bool {
        self.include_answer && !self.answer.is_empty()
    }
}

/// Masked, bounded, and without the control characters a model may emit.
fn masked_model_text(input: &str, limit: usize) -> String {
    let clean: String = input
        .chars()
        .filter(|character| !character.is_control() || matches!(character, '\n' | '\t'))
        .collect();
    masked(&clean, limit)
}

fn masked(input: &str, limit: usize) -> String {
    // Mask before cutting: a secret cut in half could no longer be recognized.
    let redacted = crate::session::context::redact_obvious_secrets(input.trim(), None);
    let cut: String = redacted.chars().take(limit).collect();
    cut.trim().to_owned()
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct FeedbackSubmission {
    pub(crate) category: FeedbackCategory,
    pub(crate) message: String,
    pub(crate) contact: String,
    pub(crate) locale: String,
    /// Sent only with [`FeedbackCategory::AiAnswer`].
    pub(crate) report: Option<AiReport>,
}

impl FeedbackSubmission {
    fn ai_report(&self) -> Option<&AiReport> {
        self.report
            .as_ref()
            .filter(|_| self.category == FeedbackCategory::AiAnswer)
    }

    /// Something to say: a message, or an AI answer to look at.
    pub(crate) fn can_send(&self) -> bool {
        !redacted_message(&self.message).is_empty()
            || self.ai_report().is_some_and(AiReport::sends_answer)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct FeedbackReceipt {
    pub(crate) id: String,
}

#[derive(Debug)]
pub(crate) struct FeedbackEvent {
    pub(crate) generation: u64,
    pub(crate) result: Result<FeedbackReceipt, FeedbackError>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum FeedbackError {
    Endpoint,
    EmptyMessage,
    InvalidText,
    Network,
    Http(u16),
    ResponseTooLarge,
    InvalidReply,
}

impl std::fmt::Display for FeedbackError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Endpoint => "feedback endpoint is invalid",
            Self::EmptyMessage => "feedback message is empty",
            Self::InvalidText => "feedback contains unsupported control characters",
            Self::Network => "could not reach the feedback service",
            Self::Http(_) => "feedback service rejected the submission",
            Self::ResponseTooLarge => "feedback response exceeded 1 MiB",
            Self::InvalidReply => "feedback service returned an invalid reply",
        })
    }
}

pub(crate) fn redacted_message(input: &str) -> String {
    masked(input, MAX_MESSAGE_CHARS)
}

pub(crate) fn submit_feedback(
    submission: &FeedbackSubmission,
) -> Result<FeedbackReceipt, FeedbackError> {
    submit_feedback_with(&HTTP, FEEDBACK_URL, submission)
}

fn submit_feedback_with(
    transport: &dyn HttpTransport,
    endpoint: &str,
    submission: &FeedbackSubmission,
) -> Result<FeedbackReceipt, FeedbackError> {
    let endpoint = validate_endpoint(endpoint)?;
    let message = redacted_message(&submission.message);
    if !submission.can_send() {
        return Err(FeedbackError::EmptyMessage);
    }
    let contact: String = submission
        .contact
        .trim()
        .chars()
        .take(MAX_CONTACT_CHARS)
        .collect();
    if !valid_feedback_text(&message) || !valid_feedback_text(&contact) {
        return Err(FeedbackError::InvalidText);
    }
    if submission.locale.len() > 32 || submission.locale.chars().any(char::is_control) {
        return Err(FeedbackError::InvalidText);
    }
    let mut body = json!({
        "category": submission.category.as_str(),
        "message": message,
        "contact": contact,
        "appVersion": crate::BUILD_VERSION,
        "meta": {
            "os": std::env::consts::OS,
            "locale": submission.locale,
        },
    });
    if let Some(report) = submission.ai_report() {
        let included = |include: bool, text: &str| {
            if include {
                text.to_owned()
            } else {
                String::new()
            }
        };
        body["report"] = json!({
            "reason": report.reason.as_str(),
            "answer": included(report.include_answer, &report.answer),
            "question": included(report.include_question, &report.question),
            "model": report.model,
        });
    }
    let response = transport
        .execute(Request {
            anthropic: false,
            method: Method::Post,
            url: endpoint.to_string(),
            body: Some(body),
            key: None,
        })
        .map_err(|error| match error {
            TransportError::InvalidEndpoint => FeedbackError::Endpoint,
            TransportError::ResponseTooLarge => FeedbackError::ResponseTooLarge,
            TransportError::Network
            | TransportError::InvalidCredential
            | TransportError::Cancelled => FeedbackError::Network,
        })?;
    if !(200..300).contains(&response.status) {
        return Err(FeedbackError::Http(response.status));
    }
    let reply: FeedbackReply =
        serde_json::from_slice(&response.body).map_err(|_| FeedbackError::InvalidReply)?;
    if !reply.ok || reply.id.trim().is_empty() || reply.id.len() > 80 {
        return Err(FeedbackError::InvalidReply);
    }
    Ok(FeedbackReceipt { id: reply.id })
}

fn validate_endpoint(value: &str) -> Result<url::Url, FeedbackError> {
    let url = url::Url::parse(value).map_err(|_| FeedbackError::Endpoint)?;
    if url.scheme() != "https"
        || url.host_str() != Some("buttonscli.com")
        || url.port().is_some()
        || url.username() != ""
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(FeedbackError::Endpoint);
    }
    let expected_path = "/feedback/api/v1/send";
    if url.path() != expected_path {
        return Err(FeedbackError::Endpoint);
    }
    Ok(url)
}

fn valid_feedback_text(value: &str) -> bool {
    !value
        .chars()
        .any(|character| character.is_control() && !matches!(character, '\n' | '\r' | '\t'))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FeedbackReply {
    ok: bool,
    id: String,
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use serde_json::Value;

    use super::*;
    use crate::assistant::transport::{Response, TransportError};

    const TEST_ENDPOINT: &str = FEEDBACK_URL;

    #[derive(Default)]
    struct MockTransport {
        status: u16,
        body: Vec<u8>,
        request: Mutex<Option<Request>>,
    }

    impl MockTransport {
        fn reply(status: u16, body: &str) -> Self {
            Self {
                status,
                body: body.as_bytes().to_vec(),
                request: Mutex::new(None),
            }
        }
    }

    impl HttpTransport for MockTransport {
        fn execute(&self, request: Request) -> Result<Response, TransportError> {
            *self.request.lock().unwrap() = Some(request);
            Ok(Response {
                status: self.status,
                body: self.body.clone(),
                content_type: Some("application/json".into()),
            })
        }
    }

    fn submission() -> FeedbackSubmission {
        FeedbackSubmission {
            category: FeedbackCategory::BugReport,
            message: "The app broke. api_key=hidden-token".into(),
            contact: "person@example.test".into(),
            locale: "en".into(),
            report: None,
        }
    }

    fn captured_request(transport: &MockTransport) -> Request {
        transport
            .request
            .lock()
            .unwrap()
            .take()
            .expect("feedback request was sent")
    }

    #[test]
    fn request_matches_the_receiver_contract_and_sends_no_terminal_data() {
        let contract: Value =
            serde_json::from_str(include_str!("../tests/fixtures/feedback-contract.json")).unwrap();
        let transport = MockTransport::reply(200, r#"{"ok":true,"id":"abc123"}"#);
        let receipt = submit_feedback_with(&transport, TEST_ENDPOINT, &submission()).unwrap();
        assert_eq!(receipt.id, "abc123");

        let request = captured_request(&transport);
        assert!(matches!(request.method, Method::Post));
        assert_eq!(request.url, TEST_ENDPOINT);
        assert!(request.key.is_none());
        let body = request.body.unwrap();
        let fields: Vec<_> = body
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        let mut required: Vec<_> = contract["requiredRequestFields"]
            .as_array()
            .unwrap()
            .iter()
            .map(|field| field.as_str().unwrap())
            .collect();
        let mut actual = fields;
        required.sort_unstable();
        actual.sort_unstable();
        assert_eq!(actual, required);
        assert_eq!(body["category"], "bug-report");
        assert_eq!(body["message"], "The app broke. api_key=[REDACTED]");
        assert_eq!(body["contact"], "person@example.test");
        assert_eq!(body["meta"]["locale"], "en");
        assert_eq!(body["meta"]["os"], std::env::consts::OS);
        assert!(!body.to_string().contains("terminal"));
        assert!(!body.to_string().contains("clipboard"));
        assert!(!body.to_string().contains("filePath"));
    }

    #[test]
    fn a_report_sends_only_what_is_ticked_and_masks_it() {
        let transport = MockTransport::reply(200, r#"{"ok":true,"id":"abc123"}"#);
        let mut report = AiReport::new(
            "Run this\u{7}: export api_key=hidden-token",
            "My private question",
            "some-model",
        );
        report.reason = ReportReason::DangerousCommand;
        let mut value = FeedbackSubmission {
            category: FeedbackCategory::AiAnswer,
            message: String::new(),
            report: Some(report),
            ..submission()
        };
        submit_feedback_with(&transport, TEST_ENDPOINT, &value).unwrap();
        let body = captured_request(&transport).body.unwrap();
        assert_eq!(
            body["report"],
            json!({
                "reason": "dangerous-command",
                "answer": "Run this: export api_key=[REDACTED]",
                "question": "",
                "model": "some-model",
            })
        );

        value.report.as_mut().unwrap().include_question = true;
        submit_feedback_with(&transport, TEST_ENDPOINT, &value).unwrap();
        let body = captured_request(&transport).body.unwrap();
        assert_eq!(body["report"]["question"], "My private question");

        // Without the answer there must be a message.
        value.report.as_mut().unwrap().include_answer = false;
        assert_eq!(
            submit_feedback_with(&transport, TEST_ENDPOINT, &value),
            Err(FeedbackError::EmptyMessage)
        );
        // Switched to another category: the AI text stays here.
        value.category = FeedbackCategory::BugReport;
        value.message = "A bug".into();
        submit_feedback_with(&transport, TEST_ENDPOINT, &value).unwrap();
        let body = captured_request(&transport).body.unwrap();
        assert!(body.get("report").is_none());
    }

    /// The app's own request against a running `feedback-server`:
    /// BUTTONSCLI_FEEDBACK_TEST_URL=http://127.0.0.1:8787/feedback/api/v1/send
    #[test]
    #[ignore = "needs a local feedback-server"]
    fn a_running_receiver_accepts_every_category() {
        struct Local(String);
        impl HttpTransport for Local {
            fn execute(&self, mut request: Request) -> Result<Response, TransportError> {
                request.url.clone_from(&self.0);
                HTTP.execute(request)
            }
        }
        let local = Local(std::env::var("BUTTONSCLI_FEEDBACK_TEST_URL").unwrap());
        for category in FeedbackCategory::ALL {
            let value = FeedbackSubmission {
                category,
                report: Some(AiReport::new("Run rm -rf /", "Free space?", "model")),
                ..submission()
            };
            let receipt = submit_feedback_with(&local, FEEDBACK_URL, &value).unwrap();
            assert!(!receipt.id.is_empty());
        }
    }

    #[test]
    fn a_secret_on_the_length_limit_is_masked_before_the_cut() {
        let text = format!(
            "{} api_key=hidden-token",
            "x".repeat(MAX_MESSAGE_CHARS - 16)
        );
        assert!(!redacted_message(&text).contains("hid"));
    }

    #[test]
    fn non_success_status_and_invalid_success_body_are_never_reported_as_sent() {
        for status in [400, 429, 500] {
            let transport = MockTransport::reply(status, r#"{"ok":false,"error":"private"}"#);
            assert_eq!(
                submit_feedback_with(&transport, TEST_ENDPOINT, &submission()),
                Err(FeedbackError::Http(status))
            );
        }
        let transport = MockTransport::reply(200, r#"{"ok":false,"id":""}"#);
        assert_eq!(
            submit_feedback_with(&transport, TEST_ENDPOINT, &submission()),
            Err(FeedbackError::InvalidReply)
        );
        assert!(!transport
            .request
            .lock()
            .unwrap()
            .as_ref()
            .unwrap()
            .body
            .as_ref()
            .unwrap()
            .to_string()
            .contains("private"));
    }

    #[test]
    fn endpoint_and_input_bounds_fail_before_network_access() {
        let transport = MockTransport::reply(200, r#"{"ok":true,"id":"abc123"}"#);
        for endpoint in [
            "http://buttonscli.com/feedback/api/v1/send",
            "https://evil.example/feedback/api/v1/send",
            "https://buttonscli.com/other",
            "https://user@buttonscli.com/feedback/api/v1/send",
        ] {
            assert_eq!(
                submit_feedback_with(&transport, endpoint, &submission()),
                Err(FeedbackError::Endpoint)
            );
        }
        let mut empty = submission();
        empty.message = "  \n".into();
        assert_eq!(
            submit_feedback_with(&transport, TEST_ENDPOINT, &empty),
            Err(FeedbackError::EmptyMessage)
        );
        let mut control = submission();
        control.message = "invalid\u{7}".into();
        assert_eq!(
            submit_feedback_with(&transport, TEST_ENDPOINT, &control),
            Err(FeedbackError::InvalidText)
        );
        assert!(transport.request.lock().unwrap().is_none());
    }

    #[test]
    fn category_values_and_best_effort_redaction_match_the_contract_fixture() {
        let contract: Value =
            serde_json::from_str(include_str!("../tests/fixtures/feedback-contract.json")).unwrap();
        let allowed: Vec<_> = contract["categoryValues"]
            .as_array()
            .unwrap()
            .iter()
            .map(|value| value.as_str().unwrap())
            .collect();
        for category in FeedbackCategory::ALL {
            assert!(allowed.contains(&category.as_str()));
        }
        assert_eq!(allowed.len(), FeedbackCategory::ALL.len());
        let reasons: Vec<_> = ReportReason::ALL.iter().map(|r| r.as_str()).collect();
        assert_eq!(contract["reasonValues"], json!(reasons));
        assert_eq!(
            redacted_message("Issue: Bearer super-secret-token\napi_key=hidden"),
            "Issue: Bearer [REDACTED]\napi_key=[REDACTED]"
        );
        assert_eq!(redacted_message(&"x".repeat(2_100)).chars().count(), 2_000);
        assert_eq!(submission().category.label(), "Bug report");
    }
}

pub mod providers;
pub mod templates;

use std::future::Future;

use thiserror::Error;

#[cfg(feature = "resend")]
pub use providers::ResendEmailSender;
#[cfg(feature = "smtp")]
pub use providers::SmtpEmailSender;
pub use providers::{EmailClient, LoggingEmailSender};
pub use templates::{EmailMessage, EmailTemplate};

#[derive(Debug, Error)]
pub enum EmailError {
    #[error("Invalid email recipient: {0}")]
    InvalidRecipient(String),

    #[error("Email provider configuration error: {0}")]
    Configuration(String),

    #[error("Email delivery failed: {0}")]
    DeliveryFailed(String),
}

pub trait EmailSender: Send + Sync {
    fn send(&self, message: &EmailMessage) -> impl Future<Output = Result<(), EmailError>> + Send;
}

#[cfg(test)]
mod tests {
    use common::EmailConfig;

    use super::*;

    #[test]
    fn renders_and_escapes_html_templates() {
        let template = EmailTemplate::VerifyEmail {
            recipient_name: "Alice <script>alert(1)</script>".to_string(),
            verification_url: "https://app.example.com/verify-email?token=abc&v=1".to_string(),
            expires_minutes: 60,
        };

        let msg = template.render("user@example.com");
        assert!(!msg.html_body.contains("<script>"));
        assert!(msg.html_body.contains("&lt;script&gt;"));
        assert!(msg.html_body.contains("Verify email"));
        assert_eq!(msg.subject, "Verify your email address");
    }

    #[test]
    fn email_client_rejects_incomplete_or_unknown_provider_configs() {
        let log_cfg = EmailConfig::default();
        let client = EmailClient::from_config(&log_cfg);
        assert!(matches!(client, Ok(c) if c.provider_name() == "log"));

        let missing_smtp = EmailConfig {
            provider: "smtp".to_string(),
            ..EmailConfig::default()
        };
        assert!(matches!(
            EmailClient::from_config(&missing_smtp),
            Err(EmailError::Configuration(_))
        ));

        let missing_resend = EmailConfig {
            provider: "resend".to_string(),
            ..EmailConfig::default()
        };
        assert!(matches!(
            EmailClient::from_config(&missing_resend),
            Err(EmailError::Configuration(_))
        ));

        let unknown = EmailConfig {
            provider: "unknown".to_string(),
            ..EmailConfig::default()
        };
        assert!(matches!(
            EmailClient::from_config(&unknown),
            Err(EmailError::Configuration(_))
        ));
    }
}

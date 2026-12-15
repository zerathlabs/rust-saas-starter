pub mod logging;
#[cfg(feature = "resend")]
pub mod resend;
#[cfg(feature = "smtp")]
pub mod smtp;

use common::EmailConfig;

pub use logging::LoggingEmailSender;
#[cfg(feature = "resend")]
pub use resend::ResendEmailSender;
#[cfg(feature = "smtp")]
pub use smtp::SmtpEmailSender;

use crate::{EmailError, EmailMessage, EmailSender};

/// Runtime-configurable email transport backing both `server` and `worker`.
#[derive(Clone)]
pub enum EmailClient {
    Logging(LoggingEmailSender),
    #[cfg(feature = "smtp")]
    Smtp(SmtpEmailSender),
    #[cfg(feature = "resend")]
    Resend(ResendEmailSender),
}

impl Default for EmailClient {
    fn default() -> Self {
        Self::Logging(LoggingEmailSender)
    }
}

impl EmailClient {
    pub fn from_config(cfg: &EmailConfig) -> Result<Self, EmailError> {
        match cfg.provider.trim().to_ascii_lowercase().as_str() {
            "" | "log" | "logging" => Ok(Self::Logging(LoggingEmailSender)),
            #[cfg(feature = "smtp")]
            "smtp" => Ok(Self::Smtp(SmtpEmailSender::from_config(cfg)?)),
            #[cfg(not(feature = "smtp"))]
            "smtp" => Err(EmailError::Configuration(
                "email built without 'smtp' feature enabled".into(),
            )),
            #[cfg(feature = "resend")]
            "resend" => Ok(Self::Resend(ResendEmailSender::from_config(cfg)?)),
            #[cfg(not(feature = "resend"))]
            "resend" => Err(EmailError::Configuration(
                "email built without 'resend' feature enabled".into(),
            )),
            other => Err(EmailError::Configuration(format!(
                "Unsupported EMAIL_PROVIDER '{other}' (expected 'log', 'smtp', or 'resend')"
            ))),
        }
    }

    pub const fn provider_name(&self) -> &'static str {
        match self {
            Self::Logging(_) => "log",
            #[cfg(feature = "smtp")]
            Self::Smtp(_) => "smtp",
            #[cfg(feature = "resend")]
            Self::Resend(_) => "resend",
        }
    }
}

impl EmailSender for EmailClient {
    async fn send(&self, message: &EmailMessage) -> Result<(), EmailError> {
        match self {
            Self::Logging(sender) => sender.send(message).await,
            #[cfg(feature = "smtp")]
            Self::Smtp(sender) => sender.send(message).await,
            #[cfg(feature = "resend")]
            Self::Resend(sender) => sender.send(message).await,
        }
    }
}

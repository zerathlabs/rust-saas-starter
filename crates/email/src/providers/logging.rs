use crate::{EmailError, EmailMessage, EmailSender};

/// Development fallback sender that logs masked recipient metadata instead of hitting an external SMTP API.
#[derive(Debug, Clone, Default)]
pub struct LoggingEmailSender;

impl EmailSender for LoggingEmailSender {
    async fn send(&self, message: &EmailMessage) -> Result<(), EmailError> {
        let Some((_, domain)) = message.to.split_once('@') else {
            return Err(EmailError::InvalidRecipient(
                "Recipient missing '@' symbol".to_string(),
            ));
        };

        tracing::info!(
            recipient_domain = domain,
            subject = %message.subject,
            "Dispatched email via LoggingEmailSender"
        );
        Ok(())
    }
}

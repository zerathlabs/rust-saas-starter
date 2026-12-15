use std::time::Duration;

use common::EmailConfig;
use lettre::{
    AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor,
    message::{Mailbox, MultiPart},
    transport::smtp::authentication::Credentials,
};

use crate::{EmailError, EmailMessage, EmailSender};

#[derive(Clone)]
pub struct SmtpEmailSender {
    transport: AsyncSmtpTransport<Tokio1Executor>,
    from: Mailbox,
}

impl SmtpEmailSender {
    pub fn from_config(cfg: &EmailConfig) -> Result<Self, EmailError> {
        let host = cfg
            .smtp_host
            .as_deref()
            .map(str::trim)
            .filter(|h| !h.is_empty())
            .ok_or_else(|| {
                EmailError::Configuration("SMTP_HOST is required when EMAIL_PROVIDER=smtp".into())
            })?;

        let from: Mailbox = cfg.from.parse().map_err(|err| {
            EmailError::Configuration(format!("Invalid EMAIL_FROM address: {err}"))
        })?;

        let mut builder = if cfg.smtp_port == 465 {
            AsyncSmtpTransport::<Tokio1Executor>::relay(host)
        } else {
            AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(host)
        }
        .map_err(|err| {
            EmailError::Configuration(format!("Invalid SMTP transport config: {err}"))
        })?;

        builder = builder
            .port(cfg.smtp_port)
            .timeout(Some(Duration::from_secs(15)));

        if let (Some(username), Some(password)) =
            (cfg.smtp_username.as_ref(), cfg.smtp_password.as_ref())
        {
            builder = builder.credentials(Credentials::new(username.clone(), password.clone()));
        }

        Ok(Self {
            transport: builder.build(),
            from,
        })
    }
}

impl EmailSender for SmtpEmailSender {
    async fn send(&self, message: &EmailMessage) -> Result<(), EmailError> {
        let to: Mailbox = message
            .to
            .parse()
            .map_err(|err| EmailError::InvalidRecipient(format!("{err}")))?;

        let email = Message::builder()
            .from(self.from.clone())
            .to(to)
            .subject(&message.subject)
            .multipart(MultiPart::alternative_plain_html(
                message.text_body.clone(),
                message.html_body.clone(),
            ))
            .map_err(|err| {
                EmailError::DeliveryFailed(format!("Failed to build MIME message: {err}"))
            })?;

        self.transport
            .send(email)
            .await
            .map_err(|err| EmailError::DeliveryFailed(format!("SMTP send failed: {err}")))?;

        Ok(())
    }
}

use std::time::Duration;

use common::EmailConfig;
use serde::Serialize;

use crate::{EmailError, EmailMessage, EmailSender};

const RESEND_ENDPOINT: &str = "https://api.resend.com/emails";

#[derive(Clone)]
pub struct ResendEmailSender {
    client: reqwest::Client,
    api_key: String,
    from: String,
    endpoint: String,
}

#[derive(Serialize)]
struct ResendRequest<'a> {
    from: &'a str,
    to: [&'a str; 1],
    subject: &'a str,
    html: &'a str,
    text: &'a str,
}

impl ResendEmailSender {
    pub fn from_config(cfg: &EmailConfig) -> Result<Self, EmailError> {
        let api_key = cfg
            .resend_api_key
            .as_deref()
            .map(str::trim)
            .filter(|k| !k.is_empty())
            .ok_or_else(|| {
                EmailError::Configuration(
                    "RESEND_API_KEY is required when EMAIL_PROVIDER=resend".into(),
                )
            })?
            .to_string();

        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(15))
            .build()
            .map_err(|err| {
                EmailError::Configuration(format!("Failed to build Resend HTTP client: {err}"))
            })?;

        Ok(Self {
            client,
            api_key,
            from: cfg.from.clone(),
            endpoint: RESEND_ENDPOINT.to_string(),
        })
    }
}

impl EmailSender for ResendEmailSender {
    async fn send(&self, message: &EmailMessage) -> Result<(), EmailError> {
        if !message.to.contains('@') {
            return Err(EmailError::InvalidRecipient(
                "Recipient missing '@' symbol".to_string(),
            ));
        }

        let payload = ResendRequest {
            from: &self.from,
            to: [&message.to],
            subject: &message.subject,
            html: &message.html_body,
            text: &message.text_body,
        };

        let response = self
            .client
            .post(&self.endpoint)
            .bearer_auth(&self.api_key)
            .json(&payload)
            .send()
            .await
            .map_err(|err| EmailError::DeliveryFailed(format!("Resend request failed: {err}")))?;

        let status = response.status();
        if !status.is_success() {
            let body = response.text().await.unwrap_or_default();
            return Err(EmailError::DeliveryFailed(format!(
                "Resend API returned HTTP {status}: {body}"
            )));
        }

        Ok(())
    }
}

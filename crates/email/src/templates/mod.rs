pub mod layout;

use layout::{escape_html, render_button, render_link_fallback, render_note, render_shell};

#[derive(Debug, Clone)]
pub struct EmailMessage {
    pub to: String,
    pub subject: String,
    pub html_body: String,
    pub text_body: String,
}

#[derive(Debug, Clone)]
pub enum EmailTemplate {
    VerifyEmail {
        recipient_name: String,
        verification_url: String,
        expires_minutes: u32,
    },
    ResetPassword {
        recipient_name: String,
        reset_url: String,
        expires_minutes: u32,
    },
}

impl EmailTemplate {
    pub fn render(&self, to: impl Into<String>) -> EmailMessage {
        let to = to.into();
        match self {
            Self::VerifyEmail {
                recipient_name,
                verification_url,
                expires_minutes,
            } => {
                let name = escape_html(recipient_name);
                let body = format!(
                    r#"<p style="margin:0 0 14px 0;font-size:14px;line-height:1.6;color:#cbd5e1;">Hi {name},</p>
<p style="margin:0;font-size:14px;line-height:1.6;color:#94a3b8;">Confirm your email address to finish setting up your account.</p>
{button}
{note}
{fallback}"#,
                    button = render_button(verification_url, "Verify email"),
                    note = render_note(&format!(
                        "This verification link expires in {expires_minutes} minutes."
                    )),
                    fallback = render_link_fallback(verification_url),
                );
                EmailMessage {
                    to,
                    subject: "Verify your email address".to_string(),
                    html_body: render_shell(
                        "Confirm your email address",
                        "Verification",
                        "Verify your email address",
                        &body,
                    ),
                    text_body: format!(
                        "Hi {recipient_name}, verify your email within {expires_minutes} minutes: {verification_url}"
                    ),
                }
            }
            Self::ResetPassword {
                recipient_name,
                reset_url,
                expires_minutes,
            } => {
                let name = escape_html(recipient_name);
                let body = format!(
                    r#"<p style="margin:0 0 14px 0;font-size:14px;line-height:1.6;color:#cbd5e1;">Hi {name},</p>
<p style="margin:0;font-size:14px;line-height:1.6;color:#94a3b8;">We received a request to reset your account password.</p>
{button}
{note}
{fallback}"#,
                    button = render_button(reset_url, "Reset password"),
                    note = render_note(&format!(
                        "This password reset link expires in {expires_minutes} minutes. If you did not request a reset, ignore this email."
                    )),
                    fallback = render_link_fallback(reset_url),
                );
                EmailMessage {
                    to,
                    subject: "Reset your password".to_string(),
                    html_body: render_shell(
                        "Reset your account password",
                        "Password Reset",
                        "Reset your password",
                        &body,
                    ),
                    text_body: format!(
                        "Hi {recipient_name}, reset your password within {expires_minutes} minutes: {reset_url}"
                    ),
                }
            }
        }
    }
}

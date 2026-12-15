pub fn escape_html(input: &str) -> String {
    let mut escaped = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#39;"),
            _ => escaped.push(ch),
        }
    }
    escaped
}

const BG_COLOR: &str = "#0f172a";
const CARD_COLOR: &str = "#1e293b";
const INSET_COLOR: &str = "#0b1324";
const BORDER_COLOR: &str = "#334155";
const FG_COLOR: &str = "#f8fafc";
const MUTED_COLOR: &str = "#94a3b8";
const ACCENT_COLOR: &str = "#0ea5e9";
const ON_ACCENT_COLOR: &str = "#082f49";

pub fn render_button(href: &str, label: &str) -> String {
    let safe_href = escape_html(href);
    let safe_label = escape_html(label);
    format!(
        r#"<table role="presentation" cellpadding="0" cellspacing="0" border="0" style="margin:24px auto 8px auto;">
  <tr>
    <td align="center" bgcolor="{ACCENT_COLOR}" style="border-radius:6px;">
      <a href="{safe_href}" target="_blank" style="display:inline-block;padding:12px 24px;font-family:-apple-system,BlinkMacSystemFont,'Segoe UI',Roboto,sans-serif;font-size:14px;font-weight:600;color:{ON_ACCENT_COLOR};text-decoration:none;border-radius:6px;">{safe_label}</a>
    </td>
  </tr>
</table>"#
    )
}

pub fn render_note(text: &str) -> String {
    let safe_text = escape_html(text);
    format!(
        r#"<table role="presentation" width="100%" cellpadding="0" cellspacing="0" border="0" style="margin-top:20px;">
  <tr>
    <td style="background-color:{INSET_COLOR};border:1px solid {BORDER_COLOR};border-radius:6px;padding:12px 16px;font-size:12px;line-height:1.5;color:{MUTED_COLOR};">{safe_text}</td>
  </tr>
</table>"#
    )
}

pub fn render_link_fallback(href: &str) -> String {
    let safe_href = escape_html(href);
    format!(
        r#"<p style="margin:18px 0 0 0;font-size:12px;line-height:1.5;color:{MUTED_COLOR};word-break:break-all;">
  If the button does not open, copy and paste this link:<br />
  <a href="{safe_href}" style="color:{ACCENT_COLOR};text-decoration:underline;">{safe_href}</a>
</p>"#
    )
}

pub fn render_shell(preview: &str, tagline: &str, title: &str, body_html: &str) -> String {
    let safe_preview = escape_html(preview);
    let safe_tagline = escape_html(tagline);
    let safe_title = escape_html(title);

    format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="UTF-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1.0" />
  <meta name="color-scheme" content="dark" />
  <meta name="supported-color-schemes" content="dark" />
  <title>{safe_title}</title>
</head>
<body style="margin:0;padding:0;background-color:{BG_COLOR};font-family:-apple-system,BlinkMacSystemFont,'Segoe UI',Roboto,Helvetica,Arial,sans-serif;color:{FG_COLOR};">
  <span style="display:none;max-height:0;overflow:hidden;opacity:0;color:transparent;">{safe_preview}</span>
  <table role="presentation" width="100%" cellpadding="0" cellspacing="0" border="0" style="background-color:{BG_COLOR};padding:32px 16px;">
    <tr>
      <td align="center">
        <table role="presentation" width="520" cellpadding="0" cellspacing="0" border="0" style="max-width:520px;width:100%;">
          <tr>
            <td style="padding:0 0 16px 4px;">
              <span style="font-size:15px;font-weight:700;letter-spacing:0.04em;color:{FG_COLOR};">APP</span>
              <span style="font-size:12px;color:{MUTED_COLOR};margin-left:8px;">{safe_tagline}</span>
            </td>
          </tr>
          <tr>
            <td style="background-color:{CARD_COLOR};border:1px solid {BORDER_COLOR};border-radius:8px;padding:28px 32px;">
              <h1 style="margin:0 0 14px 0;font-size:20px;font-weight:600;line-height:1.3;color:{FG_COLOR};">{safe_title}</h1>
              {body_html}
            </td>
          </tr>
          <tr>
            <td style="padding:16px 4px 0 4px;font-size:11px;line-height:1.5;color:{MUTED_COLOR};">
              Sent automatically. Please do not reply to this message.
            </td>
          </tr>
        </table>
      </td>
    </tr>
  </table>
</body>
</html>"#
    )
}

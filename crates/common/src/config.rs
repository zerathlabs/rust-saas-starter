use std::{env, fmt};

use serde_json::Value;

#[derive(Clone)]
pub struct EmailConfig {
    pub provider: String,
    pub from: String,
    pub smtp_host: Option<String>,
    pub smtp_port: u16,
    pub smtp_username: Option<String>,
    pub smtp_password: Option<String>,
    pub resend_api_key: Option<String>,
}

impl Default for EmailConfig {
    fn default() -> Self {
        Self {
            provider: "log".to_string(),
            from: "App Support <noreply@example.com>".to_string(),
            smtp_host: None,
            smtp_port: 587,
            smtp_username: None,
            smtp_password: None,
            resend_api_key: None,
        }
    }
}

impl fmt::Debug for EmailConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EmailConfig")
            .field("provider", &self.provider)
            .field("from", &self.from)
            .field("smtp_host", &self.smtp_host)
            .field("smtp_port", &self.smtp_port)
            .field("smtp_username", &self.smtp_username)
            .field(
                "smtp_password",
                &self.smtp_password.as_ref().map(|_| "<redacted>"),
            )
            .field(
                "resend_api_key",
                &self.resend_api_key.as_ref().map(|_| "<redacted>"),
            )
            .finish()
    }
}

#[derive(Clone)]
pub struct Config {
    pub port: u16,
    pub host: String,
    pub environment: String,
    pub run_migrations: bool,
    pub database_url: String,
    pub database_max_connections: u32,
    pub database_min_connections: u32,
    pub database_acquire_timeout_secs: u64,
    pub database_idle_timeout_secs: u64,
    pub database_max_lifetime_secs: u64,
    pub session_expiration_days: i64,
    pub cors_origin: String,
    pub app_base_url: String,
    pub metrics_token: Option<String>,
    pub worker_job_poll_secs: u64,
    pub worker_cleanup_secs: u64,
    pub worker_health_port: u16,
    pub email: EmailConfig,
}

impl fmt::Debug for Config {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Config")
            .field("port", &self.port)
            .field("host", &self.host)
            .field("environment", &self.environment)
            .field("run_migrations", &self.run_migrations)
            .field("database_url", &"<redacted>")
            .field("database_max_connections", &self.database_max_connections)
            .field("database_min_connections", &self.database_min_connections)
            .field(
                "database_acquire_timeout_secs",
                &self.database_acquire_timeout_secs,
            )
            .field(
                "database_idle_timeout_secs",
                &self.database_idle_timeout_secs,
            )
            .field(
                "database_max_lifetime_secs",
                &self.database_max_lifetime_secs,
            )
            .field("session_expiration_days", &self.session_expiration_days)
            .field("cors_origin", &self.cors_origin)
            .field("app_base_url", &self.app_base_url)
            .field(
                "metrics_token",
                &self.metrics_token.as_ref().map(|_| "<redacted>"),
            )
            .field("worker_job_poll_secs", &self.worker_job_poll_secs)
            .field("worker_cleanup_secs", &self.worker_cleanup_secs)
            .field("worker_health_port", &self.worker_health_port)
            .field("email", &self.email)
            .finish()
    }
}

struct EnvSource {
    varlock: Option<serde_json::Map<String, Value>>,
}

impl EnvSource {
    fn load() -> Result<Self, String> {
        if let Ok(raw) = env::var("__VARLOCK_ENV") {
            return Self::from_varlock_json(&raw)
                .map(Some)
                .map(|varlock| Self { varlock });
        }

        dotenvy::dotenv().ok();
        Ok(Self { varlock: None })
    }

    fn from_varlock_json(raw: &str) -> Result<serde_json::Map<String, Value>, String> {
        let parsed: Value =
            serde_json::from_str(raw).map_err(|e| format!("Failed to parse __VARLOCK_ENV: {e}"))?;
        let root = parsed
            .as_object()
            .ok_or_else(|| "__VARLOCK_ENV must be a JSON object".to_string())?;

        if let Some(config_map) = root.get("config").and_then(|v| v.as_object()) {
            return Ok(config_map.clone());
        }

        Ok(root.clone())
    }

    fn get_str(&self, key: &str) -> Option<String> {
        if let Some(map) = &self.varlock
            && let Some(entry) = map.get(key)
        {
            let val = entry
                .as_object()
                .and_then(|o| o.get("value"))
                .unwrap_or(entry);
            return match val {
                Value::String(s) => Some(s.clone()),
                Value::Number(n) => Some(n.to_string()),
                Value::Bool(b) => Some(b.to_string()),
                Value::Null => None,
                other => Some(other.to_string()),
            };
        }

        env::var(key).ok()
    }

    fn get_or(&self, key: &str, default: &str) -> String {
        self.get_str(key).unwrap_or_else(|| default.to_string())
    }

    fn parse_or<T: std::str::FromStr>(&self, key: &str, default: T) -> T {
        self.get_str(key)
            .and_then(|v| v.parse::<T>().ok())
            .unwrap_or(default)
    }

    fn parse_bool(&self, key: &str, default: bool) -> bool {
        match self
            .get_str(key)
            .map(|v| v.trim().to_ascii_lowercase())
            .as_deref()
        {
            Some("true" | "1" | "yes" | "on") => true,
            Some("false" | "0" | "no" | "off") => false,
            _ => default,
        }
    }
}

impl Config {
    pub fn from_env() -> Result<Self, String> {
        let src = EnvSource::load()?;

        let port = src
            .get_or("PORT", "8080")
            .parse::<u16>()
            .map_err(|_| "PORT must be a valid u16 number (e.g. 8080)".to_string())?;

        let host = src.get_or("HOST", "0.0.0.0");
        let environment = src.get_or("ENVIRONMENT", "development");
        let run_migrations = src.parse_bool("RUN_MIGRATIONS", true);

        let database_url = src
            .get_str("DATABASE_URL")
            .filter(|v| !v.is_empty())
            .ok_or_else(|| "DATABASE_URL must be set in .env or OS env".to_string())?;

        let database_max_connections = src.parse_or("DATABASE_MAX_CONNECTIONS", 10);
        let database_min_connections = src.parse_or("DATABASE_MIN_CONNECTIONS", 1);
        let database_acquire_timeout_secs = src.parse_or("DATABASE_ACQUIRE_TIMEOUT_SECS", 30);
        let database_idle_timeout_secs = src.parse_or("DATABASE_IDLE_TIMEOUT_SECS", 300);
        let database_max_lifetime_secs = src.parse_or("DATABASE_MAX_LIFETIME_SECS", 1800);

        let session_expiration_days = src.parse_or("SESSION_EXPIRATION_DAYS", 7).max(1);
        let cors_origin = src.get_or("CORS_ORIGIN", "*");
        let app_base_url = src
            .get_or("APP_BASE_URL", "http://localhost:3000")
            .trim_end_matches('/')
            .to_string();
        let metrics_token = src.get_str("METRICS_TOKEN").filter(|v| !v.is_empty());

        let worker_job_poll_secs = src.parse_or("WORKER_JOB_POLL_SECS", 5_u64).max(1);
        let worker_cleanup_secs = src.parse_or("WORKER_CLEANUP_SECS", 3600_u64).max(1);
        let worker_health_port = src.parse_or("WORKER_HEALTH_PORT", 8082_u16);

        let email = EmailConfig {
            provider: src.get_or("EMAIL_PROVIDER", "log").to_lowercase(),
            from: src.get_or("EMAIL_FROM", "App Support <noreply@example.com>"),
            smtp_host: src.get_str("SMTP_HOST").filter(|v| !v.is_empty()),
            smtp_port: src.parse_or("SMTP_PORT", 587),
            smtp_username: src.get_str("SMTP_USERNAME").filter(|v| !v.is_empty()),
            smtp_password: src.get_str("SMTP_PASSWORD").filter(|v| !v.is_empty()),
            resend_api_key: src.get_str("RESEND_API_KEY").filter(|v| !v.is_empty()),
        };

        Ok(Self {
            port,
            host,
            environment,
            run_migrations,
            database_url,
            database_max_connections,
            database_min_connections,
            database_acquire_timeout_secs,
            database_idle_timeout_secs,
            database_max_lifetime_secs,
            session_expiration_days,
            cors_origin,
            app_base_url,
            metrics_token,
            worker_job_poll_secs,
            worker_cleanup_secs,
            worker_health_port,
            email,
        })
    }

    pub fn load() -> Result<Self, anyhow::Error> {
        Self::from_env().map_err(|e| anyhow::anyhow!(e))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_redacts_secrets() {
        let cfg = Config {
            port: 8080,
            host: "0.0.0.0".to_string(),
            environment: "development".to_string(),
            run_migrations: true,
            database_url: "postgres://user:super_secret_pw@localhost:5432/db".to_string(),
            database_max_connections: 10,
            database_min_connections: 1,
            database_acquire_timeout_secs: 30,
            database_idle_timeout_secs: 300,
            database_max_lifetime_secs: 1800,
            session_expiration_days: 7,
            cors_origin: "*".to_string(),
            app_base_url: "http://localhost:3000".to_string(),
            metrics_token: Some("metrics_secret".to_string()),
            worker_job_poll_secs: 5,
            worker_cleanup_secs: 3600,
            worker_health_port: 8082,
            email: EmailConfig {
                smtp_password: Some("smtp_secret_pw".to_string()),
                resend_api_key: Some("re_secret_key".to_string()),
                ..EmailConfig::default()
            },
        };

        let rendered = format!("{cfg:?}");
        assert!(!rendered.contains("super_secret_pw"));
        assert!(!rendered.contains("metrics_secret"));
        assert!(!rendered.contains("smtp_secret_pw"));
        assert!(!rendered.contains("re_secret_key"));
        assert!(rendered.contains("<redacted>"));
    }

    #[test]
    fn parses_varlock_json_full_graph_payload() -> Result<(), String> {
        let payload = r#"{
            "basePath": "/app",
            "config": {
                "PORT": { "value": 8080, "coerced": true },
                "ENVIRONMENT": { "value": "production" },
                "DATABASE_URL": { "value": "postgres://db/app", "sensitive": true }
            }
        }"#;

        let map = EnvSource::from_varlock_json(payload)?;
        let src = EnvSource { varlock: Some(map) };

        assert_eq!(src.get_str("PORT").as_deref(), Some("8080"));
        assert_eq!(src.get_str("ENVIRONMENT").as_deref(), Some("production"));
        assert_eq!(
            src.get_str("DATABASE_URL").as_deref(),
            Some("postgres://db/app")
        );
        Ok(())
    }
}

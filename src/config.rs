//! Typed application configuration loaded from environment variables.
//!
//! [`Settings::from_env`] reads from the process environment (after `dotenvy`
//! loads `.env` in `main`). The pure [`Settings::build`] core takes a getter
//! closure so it can be unit-tested without mutating global process state.

use std::str::FromStr;
use std::time::Duration;

/// Top-level application settings.
#[derive(Debug, Clone)]
pub struct Settings {
    pub server: ServerSettings,
    pub database_url: String,
    pub redis_url: String,
    pub jwt: JwtSettings,
    pub rate_limit: RateLimitSettings,
    pub notification: NotificationSettings,
}

#[derive(Debug, Clone)]
pub struct ServerSettings {
    pub host: String,
    pub port: u16,
}

impl ServerSettings {
    /// `host:port` string suitable for `HttpServer::bind`.
    pub fn bind_address(&self) -> String {
        format!("{}:{}", self.host, self.port)
    }
}

#[derive(Debug, Clone)]
pub struct JwtSettings {
    pub secret: String,
    pub expiry_seconds: i64,
}

#[derive(Debug, Clone)]
pub struct RateLimitSettings {
    pub max_requests: u64,
    pub window_seconds: u64,
    pub key_prefix: String,
}

impl RateLimitSettings {
    pub fn window(&self) -> Duration {
        Duration::from_secs(self.window_seconds)
    }
}

#[derive(Debug, Clone)]
pub struct NotificationSettings {
    pub base_url: String,
}

/// Configuration loading errors.
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("missing required environment variable: {0}")]
    Missing(String),
    #[error("invalid value for {key}: {source}")]
    Invalid {
        key: String,
        #[source]
        source: Box<dyn std::error::Error + Send + Sync>,
    },
}

impl Settings {
    /// Load settings from the process environment.
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::build(|key| std::env::var(key).ok().filter(|v| !v.trim().is_empty()))
    }

    /// Pure builder over an arbitrary getter — the unit-testable core.
    pub fn build<F>(get: F) -> Result<Self, ConfigError>
    where
        F: Fn(&str) -> Option<String>,
    {
        Ok(Settings {
            server: ServerSettings {
                host: optional(&get, "SERVER_HOST", "127.0.0.1"),
                port: parse_or(&get, "SERVER_PORT", 8080)?,
            },
            database_url: required(&get, "DATABASE_URL")?,
            redis_url: required(&get, "REDIS_URL")?,
            jwt: JwtSettings {
                secret: required(&get, "JWT_SECRET")?,
                expiry_seconds: parse_or(&get, "JWT_EXPIRY_SECONDS", 3600)?,
            },
            rate_limit: RateLimitSettings {
                max_requests: parse_or(&get, "RATE_LIMIT_MAX_REQUESTS", 100)?,
                window_seconds: parse_or(&get, "RATE_LIMIT_WINDOW_SECONDS", 60)?,
                key_prefix: optional(&get, "RATE_LIMIT_KEY_PREFIX", "ratelimit"),
            },
            notification: NotificationSettings {
                base_url: optional(&get, "NOTIFICATION_BASE_URL", "http://localhost:9999"),
            },
        })
    }
}

fn required<F>(get: &F, key: &str) -> Result<String, ConfigError>
where
    F: Fn(&str) -> Option<String>,
{
    get(key).ok_or_else(|| ConfigError::Missing(key.to_string()))
}

fn optional<F>(get: &F, key: &str, default: &str) -> String
where
    F: Fn(&str) -> Option<String>,
{
    get(key).unwrap_or_else(|| default.to_string())
}

fn parse_or<T, F>(get: &F, key: &str, default: T) -> Result<T, ConfigError>
where
    T: FromStr,
    T::Err: std::error::Error + Send + Sync + 'static,
    F: Fn(&str) -> Option<String>,
{
    match get(key) {
        Some(v) => v.parse::<T>().map_err(|e| ConfigError::Invalid {
            key: key.to_string(),
            source: Box::new(e),
        }),
        None => Ok(default),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    /// Build a getter closure over a fixed map, so tests never touch real env.
    fn getter(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let map: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        move |key: &str| map.get(key).cloned()
    }

    fn complete_pairs() -> Vec<(&'static str, &'static str)> {
        vec![
            ("SERVER_HOST", "0.0.0.0"),
            ("SERVER_PORT", "9090"),
            ("DATABASE_URL", "postgres://app:app@localhost:5433/app"),
            ("REDIS_URL", "redis://localhost:6380"),
            ("JWT_SECRET", "super-secret"),
            ("JWT_EXPIRY_SECONDS", "7200"),
            ("RATE_LIMIT_MAX_REQUESTS", "50"),
            ("RATE_LIMIT_WINDOW_SECONDS", "30"),
            ("RATE_LIMIT_KEY_PREFIX", "rl"),
            ("NOTIFICATION_BASE_URL", "http://notify.test"),
        ]
    }

    mod from_env {
        use super::*;

        mod positives {
            use super::*;

            #[test]
            fn loads_all_fields_from_complete_env() {
                let s = Settings::build(getter(&complete_pairs())).expect("should load");
                assert_eq!(s.server.bind_address(), "0.0.0.0:9090");
                assert_eq!(s.database_url, "postgres://app:app@localhost:5433/app");
                assert_eq!(s.redis_url, "redis://localhost:6380");
                assert_eq!(s.jwt.secret, "super-secret");
                assert_eq!(s.jwt.expiry_seconds, 7200);
                assert_eq!(s.rate_limit.max_requests, 50);
                assert_eq!(s.rate_limit.window(), Duration::from_secs(30));
                assert_eq!(s.rate_limit.key_prefix, "rl");
                assert_eq!(s.notification.base_url, "http://notify.test");
            }
        }

        mod negatives {
            use super::*;

            #[test]
            fn missing_database_url_is_rejected() {
                let mut pairs = complete_pairs();
                pairs.retain(|(k, _)| *k != "DATABASE_URL");
                let err = Settings::build(getter(&pairs)).unwrap_err();
                assert!(matches!(err, ConfigError::Missing(k) if k == "DATABASE_URL"));
            }

            #[test]
            fn missing_jwt_secret_is_rejected() {
                let mut pairs = complete_pairs();
                pairs.retain(|(k, _)| *k != "JWT_SECRET");
                let err = Settings::build(getter(&pairs)).unwrap_err();
                assert!(matches!(err, ConfigError::Missing(k) if k == "JWT_SECRET"));
            }

            #[test]
            fn invalid_rate_limit_window_is_rejected() {
                let mut pairs = complete_pairs();
                pairs.retain(|(k, _)| *k != "RATE_LIMIT_WINDOW_SECONDS");
                pairs.push(("RATE_LIMIT_WINDOW_SECONDS", "not-a-number"));
                let err = Settings::build(getter(&pairs)).unwrap_err();
                assert!(
                    matches!(err, ConfigError::Invalid { key, .. } if key == "RATE_LIMIT_WINDOW_SECONDS")
                );
            }
        }

        mod edge_cases {
            use super::*;

            #[test]
            fn applies_defaults_when_optional_missing() {
                // Only the required vars are present.
                let pairs = vec![
                    ("DATABASE_URL", "postgres://app:app@localhost:5433/app"),
                    ("REDIS_URL", "redis://localhost:6380"),
                    ("JWT_SECRET", "secret"),
                ];
                let s = Settings::build(getter(&pairs)).expect("should load with defaults");
                assert_eq!(s.server.host, "127.0.0.1");
                assert_eq!(s.server.port, 8080);
                assert_eq!(s.jwt.expiry_seconds, 3600);
                assert_eq!(s.rate_limit.max_requests, 100);
                assert_eq!(s.rate_limit.window_seconds, 60);
                assert_eq!(s.rate_limit.key_prefix, "ratelimit");
                assert_eq!(s.notification.base_url, "http://localhost:9999");
            }

            #[test]
            fn blank_required_value_is_treated_as_missing_via_from_env_filter() {
                // build() itself does not filter blanks; from_env's getter does.
                // Here we simulate the filtered getter to document the contract.
                let get = |key: &str| -> Option<String> {
                    match key {
                        "DATABASE_URL" => Some("   ".to_string()).filter(|v| !v.trim().is_empty()),
                        "REDIS_URL" => Some("redis://localhost:6380".to_string()),
                        "JWT_SECRET" => Some("secret".to_string()),
                        _ => None,
                    }
                };
                let err = Settings::build(get).unwrap_err();
                assert!(matches!(err, ConfigError::Missing(k) if k == "DATABASE_URL"));
            }
        }
    }
}

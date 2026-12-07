//! Adobe Analytics 2.0 API client for Laravel for Rust: report suites, dimensions, metrics,
//! segments and reports. Authenticates with OAuth server-to-server credentials (client
//! credentials against Adobe IMS), caching the token until shortly before it expires, or with a
//! fixed access token.

use std::fmt;
use std::time::Duration;

use laravel::config::{Config, Env};
use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;
use laravel::http::client::{self, PendingRequest};
use laravel::time::ToSpan;
use serde_json::{Value, json};

const TOKEN_CACHE_KEY: &str = "adobe-analytics.access_token";

/// Package config, read from `ADOBE_*` env vars.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdobeAnalyticsConfig {
    /// `ADOBE_CLIENT_ID`, also sent as `x-api-key`.
    pub client_id: String,
    /// `ADOBE_CLIENT_SECRET`.
    pub client_secret: String,
    /// Global company id, `ADOBE_COMPANY_ID`.
    pub company_id: String,
    /// `ADOBE_ACCESS_TOKEN`: use this token instead of fetching one.
    pub access_token: Option<String>,
    /// `ADOBE_SCOPE`.
    pub scope: String,
    /// `ADOBE_TOKEN_SAFETY_MARGIN` (seconds), default 60: the cached token is dropped this long
    /// before it expires.
    pub token_safety_margin: u64,
    pub api_url: String,
    pub token_url: String,
}

impl Default for AdobeAnalyticsConfig {
    fn default() -> Self {
        Self {
            client_id: String::new(),
            client_secret: String::new(),
            company_id: String::new(),
            access_token: None,
            scope: "openid,AdobeID,additional_info.projectedProductContext,read_organizations,additional_info.roles".into(),
            token_safety_margin: 60,
            api_url: "https://analytics.adobe.io/api".into(),
            token_url: "https://ims-na1.adobelogin.com/ims/token/v3".into(),
        }
    }
}

/// A failed call.
#[derive(Debug)]
pub enum AdobeAnalyticsError {
    /// Adobe refused the call (or the token request): its `message`, `error_description` or
    /// `error`, the HTTP status and the whole JSON body.
    Api {
        status: u16,
        message: String,
        body: Value,
    },
    Http(client::Error),
    /// The token cache failed.
    Cache(laravel::Error),
}

impl fmt::Display for AdobeAnalyticsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Api { message, .. } => f.write_str(message),
            Self::Http(error) => write!(f, "Adobe Analytics request failed: {error}"),
            Self::Cache(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for AdobeAnalyticsError {}

pub type Result<T> = std::result::Result<T, AdobeAnalyticsError>;

/// Adobe Analytics 2.0 API client.
#[derive(Debug, Clone, Default)]
pub struct AdobeAnalytics {
    config: AdobeAnalyticsConfig,
}

async fn send(request: PendingRequest) -> Result<Value> {
    let response = request.send().await.map_err(AdobeAnalyticsError::Http)?;
    let body: Value = response.json().unwrap_or(Value::Null);
    if response.failed() {
        let status = response.status().as_u16();
        let message = ["message", "error_description", "error"]
            .iter()
            .find_map(|key| body[key].as_str())
            .map_or_else(
                || format!("Adobe Analytics API error (HTTP {status})."),
                str::to_owned,
            );
        return Err(AdobeAnalyticsError::Api {
            status,
            message,
            body,
        });
    }
    Ok(body)
}

#[allow(clippy::missing_errors_doc)]
impl AdobeAnalytics {
    #[must_use]
    pub fn new(config: AdobeAnalyticsConfig) -> Self {
        Self { config }
    }

    /// The configured token, the cached one, or a fresh one from Adobe IMS (then cached).
    pub async fn token(&self) -> Result<String> {
        if let Some(token) = self.config.access_token.as_ref().filter(|t| !t.is_empty()) {
            return Ok(token.clone());
        }
        if let Some(token) = laravel::cache::get::<String>(TOKEN_CACHE_KEY)
            .await
            .map_err(AdobeAnalyticsError::Cache)?
            .filter(|t| !t.is_empty())
        {
            return Ok(token);
        }
        let body = send(PendingRequest::new().post(&self.config.token_url).form([
            ("client_id", self.config.client_id.as_str()),
            ("client_secret", self.config.client_secret.as_str()),
            ("grant_type", "client_credentials"),
            ("scope", self.config.scope.as_str()),
        ]))
        .await?;
        let token = body["access_token"].as_str().unwrap_or_default().to_owned();
        // IMS v3 reports expires_in in seconds; older endpoints used milliseconds.
        let expires_in = body["expires_in"].as_u64().unwrap_or(0);
        let expires_in = if expires_in > 10 * 86_400 {
            expires_in / 1000
        } else {
            expires_in
        };
        let ttl = expires_in
            .saturating_sub(self.config.token_safety_margin)
            .max(60);
        laravel::cache::put(
            TOKEN_CACHE_KEY,
            &token,
            i64::try_from(ttl).unwrap_or(60).seconds(),
        )
        .await
        .map_err(AdobeAnalyticsError::Cache)?;
        Ok(token)
    }

    async fn http(&self) -> Result<PendingRequest> {
        let token = self.token().await?;
        Ok(PendingRequest::new()
            .base_url(format!(
                "{}/{}",
                self.config.api_url.trim_end_matches('/'),
                self.config.company_id
            ))
            .accept_json()
            .token(token)
            .header("x-api-key", &self.config.client_id)
            .header("x-proxy-global-company-id", &self.config.company_id)
            .timeout(Duration::from_secs(60)))
    }

    pub async fn get(&self, path: &str, query: &[(&str, String)]) -> Result<Value> {
        send(self.http().await?.get(path).query(query.to_vec())).await
    }

    pub async fn post(&self, path: &str, body: Value) -> Result<Value> {
        send(self.http().await?.post(path).json(body)).await
    }

    pub async fn report_suites(&self) -> Result<Value> {
        self.get("/reportsuites", &[]).await
    }

    pub async fn dimensions(&self, rsid: &str) -> Result<Value> {
        self.get("/dimensions", &[("rsid", rsid.to_owned())]).await
    }

    pub async fn metrics(&self, rsid: &str) -> Result<Value> {
        self.get("/metrics", &[("rsid", rsid.to_owned())]).await
    }

    pub async fn segments(&self, rsid: Option<&str>) -> Result<Value> {
        let query: Vec<_> = rsid.map(|r| ("rsid", r.to_owned())).into_iter().collect();
        self.get("/segments", &query).await
    }

    /// Run a ranked report over whole days (`2026-01-01` to `2026-01-31`), e.g. metrics
    /// `["metrics/pageviews"]` and dimension `Some("variables/page")`.
    pub async fn run_report(
        &self,
        rsid: &str,
        start_date: &str,
        end_date: &str,
        metrics: &[&str],
        dimension: Option<&str>,
    ) -> Result<Value> {
        let mut body = json!({
            "rsid": rsid,
            "globalFilters": [{
                "type": "dateRange",
                "dateRange": format!("{start_date}T00:00:00/{end_date}T23:59:59"),
            }],
            "metricContainer": {
                "metrics": metrics.iter().map(|id| json!({ "id": id })).collect::<Vec<_>>(),
            },
        });
        if let Some(dimension) = dimension {
            body["dimension"] = json!(dimension);
        }
        self.post("/reports", body).await
    }
}

/// Reads `ADOBE_*` and registers a shared [`AdobeAnalytics`] (`Inject<AdobeAnalytics>`).
pub struct AdobeAnalyticsServiceProvider;

impl ServiceProvider for AdobeAnalyticsServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        let defaults = AdobeAnalyticsConfig::default();
        let filled = |key: &str| env.get::<String>(key).filter(|v| !v.is_empty());
        config.set(AdobeAnalyticsConfig {
            client_id: filled("ADOBE_CLIENT_ID").unwrap_or_default(),
            client_secret: filled("ADOBE_CLIENT_SECRET").unwrap_or_default(),
            company_id: filled("ADOBE_COMPANY_ID").unwrap_or_default(),
            access_token: filled("ADOBE_ACCESS_TOKEN"),
            scope: filled("ADOBE_SCOPE").unwrap_or(defaults.scope.clone()),
            token_safety_margin: env
                .get("ADOBE_TOKEN_SAFETY_MARGIN")
                .unwrap_or(defaults.token_safety_margin),
            ..defaults
        });
    }

    fn register(&self, app: &mut Registrar) {
        let config = app.config().section::<AdobeAnalyticsConfig>().clone();
        app.instance(AdobeAnalytics::new(config));
    }
}

use laravel::config::Env;
use laravel::http::client;
use laravel::testing::prelude::*;
use laravel_rust_adobe_analytics::{AdobeAnalytics, AdobeAnalyticsConfig, AdobeAnalyticsError};
use serde_json::{Value, json};

fn adobe(token: Option<&str>) -> AdobeAnalytics {
    AdobeAnalytics::new(AdobeAnalyticsConfig {
        client_id: "cid".into(),
        client_secret: "secret".into(),
        company_id: "acme0".into(),
        access_token: token.map(str::to_owned),
        ..AdobeAnalyticsConfig::default()
    })
}

fn app() -> Application {
    Application::configure()
        .replace_env(Env::from_iter([("CACHE_STORE", "memory")]))
        .create()
}

#[tokio::test]
async fn fetches_and_caches_the_token() {
    app()
        .scope(async || {
            let http = client::fake()
                .with(
                    "ims-na1.adobelogin.com/*",
                    json!({ "access_token": "tok", "expires_in": 86399 }),
                )
                .with("analytics.adobe.io/*", json!({ "content": [] }));
            let adobe = adobe(None);
            adobe.report_suites().await?;
            adobe
                .run_report(
                    "rs1",
                    "2026-01-01",
                    "2026-01-31",
                    &["metrics/pageviews"],
                    Some("variables/page"),
                )
                .await?;

            let sent = http.sent();
            assert_eq!(sent.len(), 3, "one token request, then cached");
            assert!(
                sent[0]
                    .url()
                    .starts_with("https://ims-na1.adobelogin.com/ims/token/v3")
            );
            assert_eq!(
                sent[1].url(),
                "https://analytics.adobe.io/api/acme0/reportsuites"
            );
            assert_eq!(sent[1].header("authorization"), Some("Bearer tok"));
            assert_eq!(sent[1].header("x-api-key"), Some("cid"));
            assert_eq!(sent[1].header("x-proxy-global-company-id"), Some("acme0"));
            let body: Value = sent[2].json().unwrap();
            assert_eq!(
                body["globalFilters"][0]["dateRange"],
                "2026-01-01T00:00:00/2026-01-31T23:59:59"
            );
            assert_eq!(
                body["metricContainer"]["metrics"][0]["id"],
                "metrics/pageviews"
            );
            assert_eq!(body["dimension"], "variables/page");
            Ok::<(), laravel::Error>(())
        })
        .await
        .unwrap();
}

#[tokio::test]
async fn uses_a_fixed_token_and_reports_errors() {
    app()
        .scope(async || {
            let http = client::fake().with(
                "*",
                client::response()
                    .status(403)
                    .json(json!({ "error_description": "Insufficient permissions" })),
            );
            match adobe(Some("fixed")).segments(Some("rs1")).await {
                Err(AdobeAnalyticsError::Api {
                    status, message, ..
                }) => {
                    assert_eq!(
                        (status, message.as_str()),
                        (403, "Insufficient permissions")
                    );
                }
                other => panic!("{other:?}"),
            }
            assert_eq!(http.sent().len(), 1, "no token request");
            assert_eq!(http.sent()[0].header("authorization"), Some("Bearer fixed"));
            Ok::<(), laravel::Error>(())
        })
        .await
        .unwrap();
}

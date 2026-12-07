![Laravel Rust Adobe Analytics](banners/laravel-rust-adobe-analytics.png)

# Laravel Rust Adobe Analytics

[![Release](https://img.shields.io/github/v/release/jeffersongoncalves/laravel-rust-adobe-analytics?style=flat-square)](https://github.com/jeffersongoncalves/laravel-rust-adobe-analytics/releases)
[![Tests](https://img.shields.io/github/actions/workflow/status/jeffersongoncalves/laravel-rust-adobe-analytics/tests.yml?branch=main&label=tests&style=flat-square)](https://github.com/jeffersongoncalves/laravel-rust-adobe-analytics/actions/workflows/tests.yml)
[![License](https://img.shields.io/github/license/jeffersongoncalves/laravel-rust-adobe-analytics?style=flat-square)](LICENSE.md)

[Adobe Analytics 2.0 API](https://developer.adobe.com/analytics-apis/docs/2.0/) client for [Laravel for Rust](https://laravel.com/rust): report suites, dimensions, metrics, segments and ranked reports. Authenticates with OAuth server-to-server credentials (client credentials against Adobe IMS) and caches the token until shortly before it expires, or uses a fixed access token.

Rust port of [jeffersongoncalves/laravel-adobe-analytics](https://github.com/jeffersongoncalves/laravel-adobe-analytics).

> Laravel for Rust is in beta (0.x). This crate follows it and may break with it until 1.0.

## Installation

```toml
[dependencies]
laravel-rust-adobe-analytics = { git = "https://github.com/jeffersongoncalves/laravel-rust-adobe-analytics" }
```

```rust
providers.add(laravel_rust_adobe_analytics::AdobeAnalyticsServiceProvider);
```

| Env | Default | |
|---|---|---|
| `ADOBE_CLIENT_ID` | empty | OAuth server-to-server credential (Adobe Developer Console); also sent as `x-api-key` |
| `ADOBE_CLIENT_SECRET` | empty | |
| `ADOBE_COMPANY_ID` | empty | Global company id |
| `ADOBE_ACCESS_TOKEN` | unset | Use this token instead of fetching one |
| `ADOBE_SCOPE` | `openid,AdobeID,additional_info.projectedProductContext,read_organizations,additional_info.roles` | |
| `ADOBE_TOKEN_SAFETY_MARGIN` | `60` | Seconds before expiry the cached token is dropped |

The token is cached in the app's default cache store under `adobe-analytics.access_token`.

## Usage

```rust
use laravel::container::Inject;
use laravel_rust_adobe_analytics::AdobeAnalytics;

async fn top_pages(adobe: Inject<AdobeAnalytics>) -> laravel::Result<()> {
    let suites = adobe.report_suites().await?;
    let report = adobe
        .run_report("acmeprod", "2026-01-01", "2026-01-31", &["metrics/pageviews"], Some("variables/page"))
        .await?;
    let metrics = adobe.metrics("acmeprod").await?;
    Ok(())
}
```

Calls: `report_suites()`, `dimensions(rsid)`, `metrics(rsid)`, `segments(Some(rsid))`, `run_report(rsid, start, end, metrics, dimension)`, plus `get`/`post` for any other endpoint under `https://analytics.adobe.io/api/<company>`. Every call returns the API's JSON as `serde_json::Value`.

## Errors

`Result<Value, AdobeAnalyticsError>`: `Api { status, message, body }` (Adobe's `message`, `error_description` or `error`, for API and token calls alike), `Http(..)`, `Cache(..)`.

## Testing

```bash
cargo test
```

## License

The MIT License (MIT). See [LICENSE](LICENSE.md).

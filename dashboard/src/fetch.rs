//! Getting JSON from the dashboard server: the one part that differs between the desktop and the web.

use gpui::AsyncApp;
use serde::de::DeserializeOwned;

/// The server to ask. On the web it is the one that served the page. On the desktop it is `DASHBOARD_URL`, else the
/// public address given when the app was built (`DASHBOARD_PUBLIC_URL`), else a server on this machine.
pub fn base() -> String {
    #[cfg(target_family = "wasm")]
    return String::new();
    #[cfg(not(target_family = "wasm"))]
    std::env::var("DASHBOARD_URL").unwrap_or_else(|_| {
        option_env!("DASHBOARD_PUBLIC_URL")
            .unwrap_or("http://127.0.0.1:8000")
            .to_string()
    })
}

pub async fn json<T: DeserializeOwned>(url: String, cx: &AsyncApp) -> Result<T, String> {
    let text = text(url, cx).await?;
    serde_json::from_str(&text).map_err(|e| format!("unexpected answer: {e}"))
}

#[cfg(not(target_family = "wasm"))]
async fn text(url: String, cx: &AsyncApp) -> Result<String, String> {
    // The request blocks, so it runs off the thread that draws.
    cx.background_executor()
        .spawn(async move {
            let agent: ureq::Agent = ureq::Agent::config_builder()
                .timeout_global(Some(std::time::Duration::from_secs(10)))
                .build()
                .into();
            agent
                .get(&url)
                .call()
                .and_then(|mut response| response.body_mut().read_to_string())
                .map_err(|e| e.to_string())
        })
        .await
}

#[cfg(target_family = "wasm")]
async fn text(url: String, _: &AsyncApp) -> Result<String, String> {
    // Never the browser's copy: Cloudflare can tell the browser to keep an answer for hours (#396).
    let response = gloo_net::http::Request::get(&url)
        .cache(web_sys::RequestCache::NoStore)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !response.ok() {
        return Err(format!("the server answered {}", response.status()));
    }
    response.text().await.map_err(|e| e.to_string())
}

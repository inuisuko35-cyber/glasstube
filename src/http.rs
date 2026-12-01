//! サムネイル取得用の HTTP クライアント（Phoenix の CdnHttpClient と同じ作り）

use futures::{AsyncReadExt, FutureExt, future::BoxFuture};
use gpui::http_client::{self, AsyncBody, HttpClient, Request, Response, Url, http::HeaderValue};

const ALLOWED_SUFFIX: &[&str] = &[".ytimg.com", ".ggpht.com", ".googleusercontent.com"];

fn host_allowed(url: &str) -> bool {
    Url::parse(url).ok().is_some_and(|u| {
        u.scheme() == "https" && u.host_str().is_some_and(|h| ALLOWED_SUFFIX.iter().any(|s| h.ends_with(s)))
    })
}

pub struct ThumbClient {
    client: reqwest::Client,
    ua: HeaderValue,
}

impl ThumbClient {
    pub fn new() -> Self {
        let ua = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) glasstube";
        Self {
            client: reqwest::Client::builder()
                .user_agent(ua)
                .use_rustls_tls()
                .pool_max_idle_per_host(6)
                .build()
                .expect("reqwest client"),
            ua: HeaderValue::from_static("glasstube"),
        }
    }
}

impl HttpClient for ThumbClient {
    fn user_agent(&self) -> Option<&HeaderValue> {
        Some(&self.ua)
    }

    fn proxy(&self) -> Option<&Url> {
        None
    }

    fn send(&self, req: Request<AsyncBody>) -> BoxFuture<'static, anyhow::Result<Response<AsyncBody>>> {
        let url = req.uri().to_string();
        if !host_allowed(&url) {
            return async move { Err(anyhow::anyhow!("blocked host")) }.boxed();
        }
        let (parts, mut body) = req.into_parts();
        let client = self.client.clone();
        async move {
            let mut bytes = Vec::new();
            body.read_to_end(&mut bytes).await?;
            let method = reqwest::Method::from_bytes(parts.method.as_str().as_bytes())?;
            let task = crate::yt::runtime().spawn(async move {
                let resp = client.request(method, &url).send().await?;
                let status = resp.status().as_u16();
                let headers: Vec<(String, Vec<u8>)> =
                    resp.headers().iter().map(|(k, v)| (k.as_str().to_owned(), v.as_bytes().to_vec())).collect();
                let body = resp.bytes().await?;
                Ok::<_, reqwest::Error>((status, headers, body))
            });
            let (status, headers, body) = task.await??;
            let mut b = http_client::http::Response::builder().status(status);
            for (k, v) in headers {
                b = b.header(k, v);
            }
            Ok(b.body(AsyncBody::from(body.to_vec()))?)
        }
        .boxed()
    }
}

//! YouTube のデータ取得（rustypipe = Innertube を直接たたく。広告枠はそもそも取得しない）

use std::sync::{Arc, OnceLock};

use anyhow::{Context as _, Result};
use rustypipe::client::RustyPipe;
use rustypipe::model::{ChannelItem, Thumbnail, VideoItem, YouTubeItem};
use rustypipe::param::{Language, StreamFilter};
use rustypipe::model::VideoCodec;

static RT: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
static RP: OnceLock<Arc<RustyPipe>> = OnceLock::new();

pub fn runtime() -> &'static tokio::runtime::Runtime {
    RT.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .thread_name("glasstube-net")
            .build()
            .expect("tokio runtime")
    })
}

fn rp() -> Arc<RustyPipe> {
    RP.get_or_init(|| {
        let dir = crate::store::data_dir();
        let _ = std::fs::create_dir_all(&dir);
        Arc::new(
            RustyPipe::builder()
                .storage_dir(dir)
                .lang(Language::Ja)
                .build()
                .expect("rustypipe"),
        )
    })
    .clone()
}

/// 画面に出す動画1件分
#[derive(Clone, Debug)]
pub struct Video {
    pub id: String,
    pub title: String,
    pub channel: String,
    pub channel_id: Option<String>,
    pub thumb: Option<String>,
    pub duration: Option<u32>,
    pub when: Option<String>,
    pub views: Option<u64>,
    pub is_live: bool,
    pub is_short: bool,
    /// 並べ替え用（UNIX秒）
    pub ts: i64,
}

#[derive(Clone, Debug)]
pub struct Channel {
    pub id: String,
    pub name: String,
    pub avatar: Option<String>,
    pub subs: Option<u64>,
}

fn pick_thumb(t: &[Thumbnail], want_w: u32) -> Option<String> {
    t.iter()
        .filter(|t| t.width >= want_w)
        .min_by_key(|t| t.width)
        .or_else(|| t.iter().max_by_key(|t| t.width))
        .map(|t| fix_url(&t.url))
}

fn fix_url(u: &str) -> String {
    if let Some(rest) = u.strip_prefix("//") { format!("https://{rest}") } else { u.to_string() }
}

fn from_item(v: VideoItem) -> Video {
    Video {
        thumb: pick_thumb(&v.thumbnail, 320),
        channel: v.channel.as_ref().map(|c| c.name.clone()).unwrap_or_default(),
        channel_id: v.channel.as_ref().map(|c| c.id.clone()),
        duration: v.duration,
        when: v.publish_date_txt.clone(),
        views: v.view_count,
        is_live: v.is_live,
        is_short: v.is_short,
        ts: v.publish_date.map(|d| d.unix_timestamp()).unwrap_or(0),
        id: v.id,
        title: v.name,
    }
}

fn from_channel(c: ChannelItem) -> Channel {
    Channel { avatar: pick_thumb(&c.avatar, 64), subs: c.subscriber_count, id: c.id, name: c.name }
}

/// tokio 側で実行して、結果を GPUI 側から await できる形で返す
pub fn run<T: Send + 'static>(
    fut: impl std::future::Future<Output = Result<T>> + Send + 'static,
) -> impl std::future::Future<Output = Result<T>> {
    let h = runtime().spawn(fut);
    async move { h.await.context("task panicked")? }
}

pub struct SearchOut {
    pub videos: Vec<Video>,
    pub channels: Vec<Channel>,
}

pub async fn search(q: String) -> Result<SearchOut> {
    let rp = rp();
    let res = rp.query().search::<YouTubeItem, _>(&q).await?;
    let mut videos = Vec::new();
    let mut channels = Vec::new();
    for it in res.items.items {
        match it {
            YouTubeItem::Video(v) => videos.push(from_item(v)),
            YouTubeItem::Channel(c) => channels.push(from_channel(c)),
            YouTubeItem::Playlist(_) => {}
        }
    }
    Ok(SearchOut { videos, channels })
}

pub async fn channel_videos(id: String) -> Result<(String, Vec<Video>)> {
    let rp = rp();
    let ch = rp.query().channel_videos(&id).await?;
    let name = ch.name.clone();
    let vids = ch
        .content
        .items
        .into_iter()
        .map(|v| {
            let mut v = from_item(v);
            if v.channel.is_empty() {
                v.channel = name.clone();
                v.channel_id = Some(id.clone());
            }
            v
        })
        .collect();
    Ok((name, vids))
}

/// 登録チャンネルの新着（RSSを使うので軽い・1チャンネル1リクエスト）
pub async fn feed(ids: Vec<String>) -> Result<Vec<Video>> {
    let rp = rp();
    let mut set = tokio::task::JoinSet::new();
    for id in ids {
        let rp = rp.clone();
        set.spawn(async move { rp.query().channel_rss(&id).await });
    }
    let mut out = Vec::new();
    while let Some(r) = set.join_next().await {
        let Ok(Ok(feed)) = r else { continue };
        for v in feed.videos {
            out.push(Video {
                thumb: Some(fix_url(&v.thumbnail.url)),
                channel: feed.name.clone(),
                channel_id: Some(feed.id.clone()),
                duration: None,
                when: Some(ago(v.publish_date.unix_timestamp())),
                views: Some(v.view_count),
                is_live: false,
                is_short: false,
                ts: v.publish_date.unix_timestamp(),
                id: v.id,
                title: v.name,
            });
        }
    }
    out.sort_by(|a, b| b.ts.cmp(&a.ts));
    out.truncate(150);
    Ok(out)
}

fn ago(ts: i64) -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(ts);
    let s = (now - ts).max(0);
    match s {
        0..3600 => format!("{}分前", (s / 60).max(1)),
        3600..86400 => format!("{}時間前", s / 3600),
        86400..2_592_000 => format!("{}日前", s / 86400),
        2_592_000..31_536_000 => format!("{}か月前", s / 2_592_000),
        _ => format!("{}年前", s / 31_536_000),
    }
}

/// 再生用のストリームURL（映像, 音声）。軽いPC向けに H.264 / 720p 以下を優先
pub async fn streams(id: String, max_h: u32) -> Result<(String, Option<String>, String)> {
    let rp = rp();
    let p = rp.query().player(&id).await?;
    let title = p.details.name.clone().unwrap_or_default();
    if let Some(hls) = p.hls_manifest_url.clone() {
        return Ok((hls, None, title));
    }
    let f = StreamFilter::new().video_max_res(max_h).video_codecs(vec![VideoCodec::Avc1]);
    let (v, a) = p.select_video_audio_stream(&f);
    let (v, a) = match v {
        Some(v) => (Some(v), a),
        None => p.select_video_audio_stream(&StreamFilter::new().video_max_res(max_h)),
    };
    let v = v.context("再生できるストリームが見つかりません")?;
    Ok((v.url.clone(), a.map(|a| a.url.clone()), title))
}

pub fn fmt_dur(s: u32) -> String {
    let (h, m, s) = (s / 3600, (s % 3600) / 60, s % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}

pub fn fmt_views(n: u64) -> String {
    match n {
        0..10_000 => format!("{n}回"),
        10_000..100_000_000 => format!("{:.1}万回", n as f64 / 10_000.0).replace(".0万", "万"),
        _ => format!("{:.1}億回", n as f64 / 100_000_000.0).replace(".0億", "億"),
    }
}

/// ログイン中のアカウントのフィード（":ytrec"=おすすめ / ":ytsubs"=登録チャンネル）を yt-dlp で取る
pub async fn account_feed(feed: &'static str, cookies: std::path::PathBuf) -> Result<Vec<Video>> {
    let ytdlp = crate::player::ytdlp_path().context("yt-dlp が見つかりません（mpv フォルダに yt-dlp.exe を置いてください）")?;
    let mut c = tokio::process::Command::new(ytdlp);
    c.arg("--cookies")
        .arg(&cookies)
        .arg("--flat-playlist")
        .arg("-J")
        .arg("--playlist-end")
        .arg("60")
        .arg(feed)
        .env("PATH", crate::player::tools_env_path())
        .stdin(std::process::Stdio::null())
        .kill_on_drop(true);
    #[cfg(windows)]
    c.creation_flags(0x0800_0000);
    let out = c.output().await?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        let line = err.lines().rev().find(|l| l.contains("ERROR")).unwrap_or("取得に失敗しました");
        anyhow::bail!("{line}（ログインが切れているかもしれません。cookies.txt を入れ直してください）");
    }
    let v: serde_json::Value = serde_json::from_slice(&out.stdout)?;
    let mut vids = Vec::new();
    for e in v["entries"].as_array().into_iter().flatten() {
        let Some(id) = e["id"].as_str() else { continue };
        if id.len() != 11 {
            continue;
        }
        let url = e["url"].as_str().unwrap_or("");
        vids.push(Video {
            id: id.to_string(),
            title: e["title"].as_str().unwrap_or("").to_string(),
            channel: e["channel"].as_str().or(e["uploader"].as_str()).unwrap_or("").to_string(),
            channel_id: e["channel_id"].as_str().map(String::from),
            thumb: Some(format!("https://i.ytimg.com/vi/{id}/mqdefault.jpg")),
            duration: e["duration"].as_f64().map(|d| d as u32),
            when: None,
            views: e["view_count"].as_u64(),
            is_live: e["live_status"].as_str() == Some("is_live"),
            is_short: url.contains("/shorts/"),
            ts: 0,
        });
    }
    Ok(vids)
}

//! 再生は mpv に任せる（ブラウザを使わないので軽い。ハードウェアデコード有効）
//!
//! mpv.exe は glasstube.exe と同じフォルダか PATH に置く。
//! rustypipe で取ったURLが使えない時だけ、mpv 内蔵の yt-dlp 連携にフォールバックする。

use std::path::PathBuf;
use std::process::{Command, Stdio};

fn exe_dir() -> Option<PathBuf> {
    std::env::current_exe().ok()?.parent().map(PathBuf::from)
}

/// 同梱ツール（mpv / yt-dlp / deno）を exe の隣か mpv フォルダか PATH から探す
pub fn tool_path(base: &str) -> Option<PathBuf> {
    let name = if cfg!(windows) { format!("{base}.exe") } else { base.to_string() };
    let name = name.as_str();
    if let Some(d) = exe_dir() {
        for p in [d.join(name), d.join("mpv").join(name)] {
            if p.exists() {
                return Some(p);
            }
        }
    }
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path).map(|d| d.join(name)).find(|p| p.exists())
}

pub fn mpv_path() -> Option<PathBuf> {
    tool_path("mpv")
}

pub fn ytdlp_path() -> Option<PathBuf> {
    tool_path("yt-dlp")
}

/// yt-dlp が deno（YouTubeの暗号解き用）を見つけられるよう、同梱フォルダを PATH の先頭に足す
pub fn tools_env_path() -> std::ffi::OsString {
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Some(d) = exe_dir() {
        dirs.push(d.join("mpv"));
        dirs.push(d);
    }
    if let Some(p) = std::env::var_os("PATH") {
        dirs.extend(std::env::split_paths(&p));
    }
    std::env::join_paths(dirs).unwrap_or_default()
}

/// ログイン用 cookies.txt（あればログイン中）
pub fn cookies_path() -> Option<PathBuf> {
    let p = crate::store::data_dir().join("cookies.txt");
    p.exists().then_some(p)
}

fn base(mpv: &PathBuf, title: &str, audio_only: bool) -> Command {
    let mut c = Command::new(mpv);
    if audio_only {
        // 映像はデコードしない。操作用の小さい窓だけ出す（最小化しても再生は続く）
        c.arg("--vid=no").arg("--geometry=420x120");
    }
    c.arg("--force-window=immediate")
        .arg("--hwdec=auto-safe")
        .arg("--keep-open=no")
        .arg("--cache=yes")
        .arg("--demuxer-max-bytes=64MiB")
        .arg(format!("--title={title}"))
        .arg("--osc=yes")
        .env("PATH", tools_env_path())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        c.creation_flags(CREATE_NO_WINDOW);
    }
    c
}

pub fn play_streams(video: &str, audio: Option<&str>, title: &str, audio_only: bool) -> anyhow::Result<()> {
    let mpv = mpv_path().ok_or_else(|| anyhow::anyhow!("mpv が見つかりません（glasstube と同じフォルダに mpv.exe を置いてください）"))?;
    let mut c = base(&mpv, title, audio_only);
    c.arg("--ytdl=no");
    if let Some(a) = audio {
        c.arg(format!("--audio-file={a}"));
    }
    c.arg(video);
    c.spawn()?;
    Ok(())
}

/// mpv + yt-dlp で再生。ids を複数渡すと順番に自動再生する（プレイリスト）
pub fn play_watch_urls(ids: &[String], title: &str, max_h: u32, audio_only: bool) -> anyhow::Result<()> {
    let mpv = mpv_path().ok_or_else(|| anyhow::anyhow!("mpv が見つかりません"))?;
    let mut c = base(&mpv, title, audio_only);
    if audio_only {
        c.arg("--ytdl-format=bestaudio/best");
    } else {
        c.arg(format!(
            "--ytdl-format=bestvideo[height<={max_h}][vcodec^=avc1]+bestaudio/best[height<={max_h}]/best"
        ));
    }
    if ids.len() > 1 {
        // 2本目以降はタイトルを動画ごとに出す
        c.arg("--title=${media-title}");
    }
    if let Some(ck) = cookies_path() {
        // ログイン中：アカウントで再生し、視聴履歴にも残す（おすすめが育つ）
        c.arg(format!("--ytdl-raw-options-append=cookies={}", ck.display()));
        c.arg("--ytdl-raw-options-append=mark-watched=");
    }
    for id in ids {
        c.arg(format!("https://www.youtube.com/watch?v={id}"));
    }
    c.spawn()?;
    Ok(())
}

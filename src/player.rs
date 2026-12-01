//! 再生は mpv に任せる（ブラウザを使わないので軽い。ハードウェアデコード有効）
//!
//! mpv.exe は glasstube.exe と同じフォルダか PATH に置く。
//! rustypipe で取ったURLが使えない時だけ、mpv 内蔵の yt-dlp 連携にフォールバックする。

use std::path::PathBuf;
use std::process::{Command, Stdio};

fn exe_dir() -> Option<PathBuf> {
    std::env::current_exe().ok()?.parent().map(PathBuf::from)
}

pub fn mpv_path() -> Option<PathBuf> {
    let name = if cfg!(windows) { "mpv.exe" } else { "mpv" };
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

fn base(mpv: &PathBuf, title: &str) -> Command {
    let mut c = Command::new(mpv);
    c.arg("--force-window=immediate")
        .arg("--hwdec=auto-safe")
        .arg("--keep-open=no")
        .arg("--cache=yes")
        .arg("--demuxer-max-bytes=64MiB")
        .arg(format!("--title={title}"))
        .arg("--osc=yes")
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

pub fn play_streams(video: &str, audio: Option<&str>, title: &str) -> anyhow::Result<()> {
    let mpv = mpv_path().ok_or_else(|| anyhow::anyhow!("mpv が見つかりません（glasstube と同じフォルダに mpv.exe を置いてください）"))?;
    let mut c = base(&mpv, title);
    c.arg("--ytdl=no");
    if let Some(a) = audio {
        c.arg(format!("--audio-file={a}"));
    }
    c.arg(video);
    c.spawn()?;
    Ok(())
}

/// フォールバック：mpv + yt-dlp で再生
pub fn play_watch_url(id: &str, title: &str, max_h: u32) -> anyhow::Result<()> {
    let mpv = mpv_path().ok_or_else(|| anyhow::anyhow!("mpv が見つかりません"))?;
    let mut c = base(&mpv, title);
    c.arg(format!(
        "--ytdl-format=bestvideo[height<={max_h}][vcodec^=avc1]+bestaudio/best[height<={max_h}]/best"
    ));
    c.arg(format!("https://www.youtube.com/watch?v={id}"));
    c.spawn()?;
    Ok(())
}

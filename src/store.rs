//! 登録チャンネルと設定をローカルのJSONに保存する（Googleアカウント不要）

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

pub fn data_dir() -> PathBuf {
    dirs::data_dir().unwrap_or_else(std::env::temp_dir).join("glasstube")
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Sub {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub avatar: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Store {
    #[serde(default)]
    pub subs: Vec<Sub>,
    /// 最大の高さ（360 / 480 / 720 / 1080）
    #[serde(default = "default_quality")]
    pub max_height: u32,
    /// ショート動画を一覧から隠す
    #[serde(default = "yes")]
    pub hide_shorts: bool,
    /// 再生が終わったら一覧の次の動画へ進む
    #[serde(default = "yes")]
    pub autoplay: bool,
    /// 映像を出さず音だけ再生（バックグラウンド再生・さらに軽い）
    #[serde(default)]
    pub audio_only: bool,
}

fn default_quality() -> u32 {
    720
}
fn yes() -> bool {
    true
}

impl Default for Store {
    fn default() -> Self {
        Self { subs: Vec::new(), max_height: default_quality(), hide_shorts: true, autoplay: true, audio_only: false }
    }
}

impl Store {
    fn path() -> PathBuf {
        data_dir().join("store.json")
    }

    pub fn load() -> Self {
        std::fs::read_to_string(Self::path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let _ = std::fs::create_dir_all(data_dir());
        if let Ok(s) = serde_json::to_string_pretty(self) {
            let tmp = Self::path().with_extension("json.tmp");
            if std::fs::write(&tmp, s).is_ok() {
                let _ = std::fs::rename(tmp, Self::path());
            }
        }
    }

    pub fn is_sub(&self, id: &str) -> bool {
        self.subs.iter().any(|s| s.id == id)
    }

    pub fn toggle_sub(&mut self, sub: Sub) {
        if let Some(i) = self.subs.iter().position(|s| s.id == sub.id) {
            self.subs.remove(i);
        } else {
            self.subs.push(sub);
        }
        self.save();
    }
}

# glasstube

広告なしの軽量YouTubeクライアント。Rust + GPUI（Discord Phoenix と同じUI基盤）。

- ブラウザを使わない。一覧はネイティブ描画、再生は mpv（ハードウェアデコード）
- 広告枠を取得しないので広告は出ない
- Googleアカウント不要。登録チャンネルはPC内に保存（RSSで新着を取得するので軽い）
- 軽いPC向けに H.264・720p以下を優先（設定で360〜1080pに変更可）

## 使い方（Windows）
1. Actions の最新ビルドから `glasstube-windows.zip` をダウンロードして展開
2. `glasstube.exe` を起動（`mpv` フォルダは同じ場所に置いたまま）
3. 検索 → チャンネル名をクリック → 「登録」でホームに新着が並ぶ。動画カードをクリックで再生

## ログイン（任意・サブアカウント専用）
設定 → 「cookies.txt を読み込む」。シークレットウィンドウでサブアカウントにログインし、
拡張機能などで youtube.com の cookies.txt を書き出して読み込む。おすすめとアカウントの登録新着が使えるようになる。
**メインのアカウントでは使わないこと**（非公式クライアントのため、アカウントが制限される可能性がある）。

## 開発
```
cargo run
```
Linux では `libxkbcommon-dev libwayland-dev libvulkan-dev libfontconfig-dev` と `mpv` が必要。

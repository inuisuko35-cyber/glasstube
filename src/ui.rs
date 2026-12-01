//! 画面：左にメニュー、上に検索、真ん中に動画カードの一覧

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_component::input::{Input, InputEvent, InputState};

use crate::store::{Store, Sub};
use crate::yt::{self, Channel, Video};

// ── 色（ガラスっぽい濃紺） ─────────────────────────────
const BG: u32 = 0x0b1220;
const PANEL: u32 = 0x111a2e;
const CARD_HOVER: u32 = 0x1a2540;
const LINE: u32 = 0x22304d;
const TEXT: u32 = 0xe6edf7;
const SUB: u32 = 0x8fa1bf;
const ACCENT: u32 = 0x5ec8ff;

#[derive(Clone, PartialEq)]
enum Page {
    Home,
    Search(String),
    Channel { id: String, name: String },
    Subs,
    Settings,
    /// ログイン中：アカウントのおすすめ
    Recommended,
    /// ログイン中：アカウントの登録チャンネル新着
    AccountSubs,
}

pub struct App {
    store: Store,
    page: Page,
    input: Entity<InputState>,
    videos: Vec<Video>,
    channels: Vec<Channel>,
    loading: bool,
    status: Option<String>,
    scroll: ScrollHandle,
    seq: u64,
    _subs: Vec<Subscription>,
}

impl App {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("検索"));
        let sub = cx.subscribe_in(&input, window, |this: &mut Self, st, ev: &InputEvent, _w, cx| {
            if let InputEvent::PressEnter { .. } = ev {
                let q = st.read(cx).value().trim().to_string();
                if !q.is_empty() {
                    this.go(Page::Search(q), cx);
                }
            }
        });
        let mut me = Self {
            store: Store::load(),
            page: Page::Home,
            input,
            videos: Vec::new(),
            channels: Vec::new(),
            loading: false,
            status: None,
            scroll: ScrollHandle::new(),
            seq: 0,
            _subs: vec![sub],
        };
        me.load(cx);
        me
    }

    fn go(&mut self, page: Page, cx: &mut Context<Self>) {
        self.page = page;
        self.scroll.set_offset(point(px(0.), px(0.)));
        self.load(cx);
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        self.seq += 1;
        let seq = self.seq;
        self.videos.clear();
        self.channels.clear();
        self.status = None;
        self.loading = matches!(self.page, Page::Home | Page::Search(_) | Page::Channel { .. } | Page::Recommended | Page::AccountSubs);
        if matches!(self.page, Page::Home) && self.store.subs.is_empty() {
            self.loading = false;
            self.status = Some("まだ登録チャンネルがありません。検索してチャンネルを開き「登録」を押すと、ここに新着が並びます。".into());
        }
        cx.notify();
        if !self.loading {
            return;
        }
        match self.page.clone() {
            Page::Home => {
                let ids = self.store.subs.iter().map(|s| s.id.clone()).collect();
                let task = yt::run(yt::feed(ids));
                cx.spawn(async move |this, cx| {
                    let r = task.await;
                    let _ = this.update(cx, |this, cx| {
                        if this.seq != seq { return; }
                        this.loading = false;
                        match r {
                            Ok(v) => this.videos = v,
                            Err(e) => this.status = Some(format!("読み込みに失敗しました：{e}")),
                        }
                        cx.notify();
                    });
                })
                .detach();
            }
            Page::Search(q) => {
                let task = yt::run(yt::search(q));
                cx.spawn(async move |this, cx| {
                    let r = task.await;
                    let _ = this.update(cx, |this, cx| {
                        if this.seq != seq { return; }
                        this.loading = false;
                        match r {
                            Ok(o) => {
                                this.videos = o.videos;
                                this.channels = o.channels;
                            }
                            Err(e) => this.status = Some(format!("検索に失敗しました：{e}")),
                        }
                        cx.notify();
                    });
                })
                .detach();
            }
            Page::Channel { id, .. } => {
                let task = yt::run(yt::channel_videos(id));
                cx.spawn(async move |this, cx| {
                    let r = task.await;
                    let _ = this.update(cx, |this, cx| {
                        if this.seq != seq { return; }
                        this.loading = false;
                        match r {
                            Ok((name, v)) => {
                                if let Page::Channel { name: n, .. } = &mut this.page {
                                    if n.is_empty() { *n = name; }
                                }
                                this.videos = v;
                            }
                            Err(e) => this.status = Some(format!("読み込みに失敗しました：{e}")),
                        }
                        cx.notify();
                    });
                })
                .detach();
            }
            Page::Recommended | Page::AccountSubs => {
                let Some(ck) = crate::player::cookies_path() else {
                    self.loading = false;
                    self.status = Some("ログインしていません（設定から cookies.txt を読み込んでください）".into());
                    cx.notify();
                    return;
                };
                let feed = if matches!(self.page, Page::Recommended) { ":ytrec" } else { ":ytsubs" };
                let task = yt::run(yt::account_feed(feed, ck));
                cx.spawn(async move |this, cx| {
                    let r = task.await;
                    let _ = this.update(cx, |this, cx| {
                        if this.seq != seq { return; }
                        this.loading = false;
                        match r {
                            Ok(v) => this.videos = v,
                            Err(e) => this.status = Some(format!("{e}")),
                        }
                        cx.notify();
                    });
                })
                .detach();
            }
            _ => {}
        }
    }

    fn pick_cookies(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("cookies.txt を選ぶ".into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = rx.await else { return };
            let Some(src) = paths.into_iter().next() else { return };
            let msg = match std::fs::read_to_string(&src) {
                Ok(t) if t.contains("youtube.com") => {
                    let _ = std::fs::create_dir_all(crate::store::data_dir());
                    match std::fs::write(crate::store::data_dir().join("cookies.txt"), t) {
                        Ok(()) => "ログインしました。元の cookies.txt は消しておくと安全です。".to_string(),
                        Err(e) => format!("保存できませんでした：{e}"),
                    }
                }
                Ok(_) => "YouTube の cookie が入っていないファイルです。".to_string(),
                Err(e) => format!("読めませんでした：{e}"),
            };
            let _ = this.update(cx, |this, cx| {
                this.status = Some(msg);
                cx.notify();
            });
        })
        .detach();
    }

    fn logout(&mut self, cx: &mut Context<Self>) {
        if let Some(p) = crate::player::cookies_path() {
            let _ = std::fs::remove_file(p);
        }
        self.status = Some("ログアウトしました（このPCから cookie を消しました）".into());
        if matches!(self.page, Page::Recommended | Page::AccountSubs) {
            self.page = Page::Home;
        }
        cx.notify();
    }

    fn play(&mut self, v: &Video, cx: &mut Context<Self>) {
        let id = v.id.clone();
        let title = v.title.clone();
        let max_h = self.store.max_height;
        let audio_only = self.store.audio_only;
        let hide_shorts = self.store.hide_shorts;
        // 自動再生：一覧でこの動画の後ろに並んでいるもの（最大30本）を続けて流す
        let queue: Vec<String> = if self.store.autoplay {
            self.videos
                .iter()
                .skip_while(|x| x.id != id)
                .filter(|x| !(hide_shorts && x.is_short) && !x.is_live)
                .take(30)
                .map(|x| x.id.clone())
                .collect()
        } else {
            Vec::new()
        };
        self.status = Some(format!("再生準備中：{title}"));
        cx.notify();
        if crate::player::cookies_path().is_some() {
            // ログイン中はアカウントで再生（視聴履歴に残っておすすめが育つ）
            let q = if queue.is_empty() { vec![id.clone()] } else { queue };
            let res = crate::player::play_watch_urls(&q, &title, max_h, audio_only);
            self.status = res.err().map(|e| format!("{e}"));
            cx.notify();
            return;
        }
        if queue.len() > 1 {
            let res = crate::player::play_watch_urls(&queue, &title, max_h, audio_only);
            self.status = res.err().map(|e| format!("{e}"));
            cx.notify();
            return;
        }
        let task = yt::run(yt::streams(id.clone(), max_h));
        cx.spawn(async move |this, cx| {
            let r = task.await;
            let res = match r {
                Ok((video, audio, t)) => {
                    let t = if t.is_empty() { title.clone() } else { t };
                    if audio_only {
                        // 音声URLがあればそれだけ流す
                        crate::player::play_streams(audio.as_deref().unwrap_or(&video), None, &t, true)
                    } else {
                        crate::player::play_streams(&video, audio.as_deref(), &t, false)
                    }
                }
                Err(_) => crate::player::play_watch_urls(&[id.clone()], &title, max_h, audio_only),
            };
            let _ = this.update(cx, |this, cx| {
                this.status = match res {
                    Ok(()) => None,
                    Err(e) => Some(format!("{e}")),
                };
                cx.notify();
            });
        })
        .detach();
    }

    fn toggle_sub(&mut self, id: String, name: String, avatar: Option<String>, cx: &mut Context<Self>) {
        self.store.toggle_sub(Sub { id, name, avatar });
        cx.notify();
    }

    // ── 描画パーツ ─────────────────────────────

    fn nav_item(&self, id: &'static str, label: &'static str, active: bool, page: Page, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id(id)
            .px_3()
            .py_2()
            .rounded_md()
            .cursor_pointer()
            .text_color(rgb(if active { TEXT } else { SUB }))
            .when(active, |d| d.bg(rgb(CARD_HOVER)))
            .hover(|s| s.bg(rgb(CARD_HOVER)).text_color(rgb(TEXT)))
            .child(label)
            .on_click(cx.listener(move |this, _, _, cx| this.go(page.clone(), cx)))
    }

    fn sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let home = matches!(self.page, Page::Home);
        let subs = matches!(self.page, Page::Subs);
        let set = matches!(self.page, Page::Settings);
        let mut list = div().flex().flex_col().gap_1();
        for (i, s) in self.store.subs.iter().enumerate() {
            let (id, name) = (s.id.clone(), s.name.clone());
            let active = matches!(&self.page, Page::Channel { id: cid, .. } if *cid == s.id);
            list = list.child(
                div()
                    .id(("sub", i))
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_3()
                    .py_1()
                    .rounded_md()
                    .cursor_pointer()
                    .text_sm()
                    .text_color(rgb(if active { TEXT } else { SUB }))
                    .when(active, |d| d.bg(rgb(CARD_HOVER)))
                    .hover(|st| st.bg(rgb(CARD_HOVER)).text_color(rgb(TEXT)))
                    .child(avatar(s.avatar.clone(), 20.))
                    .child(div().flex_1().min_w_0().overflow_hidden().text_ellipsis().whitespace_nowrap().child(s.name.clone()))
                    .on_click(cx.listener(move |this, _, _, cx| this.go(Page::Channel { id: id.clone(), name: name.clone() }, cx))),
            );
        }
        div()
            .w(px(220.))
            .h_full()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap_1()
            .p_3()
            .bg(rgb(PANEL))
            .border_r_1()
            .border_color(rgb(LINE))
            .child(div().px_3().py_2().mb_2().text_lg().font_weight(FontWeight::BOLD).text_color(rgb(ACCENT)).child("glasstube"))
            .when(crate::player::cookies_path().is_some(), |d| {
                let rec = matches!(self.page, Page::Recommended);
                let asubs = matches!(self.page, Page::AccountSubs);
                d.child(self.nav_item("nav-rec", "おすすめ（アカウント）", rec, Page::Recommended, cx))
                    .child(self.nav_item("nav-asubs", "登録の新着（アカウント）", asubs, Page::AccountSubs, cx))
            })
            .child(self.nav_item("nav-home", "ホーム（新着）", home, Page::Home, cx))
            .child(self.nav_item("nav-subs", "登録チャンネル", subs, Page::Subs, cx))
            .child(self.nav_item("nav-set", "設定", set, Page::Settings, cx))
            .child(div().h(px(1.)).my_2().bg(rgb(LINE)))
            .child(div().id("sub-list").flex_1().overflow_y_scroll().child(list))
    }

    fn header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let title: SharedString = match &self.page {
            Page::Home => "ホーム".into(),
            Page::Search(q) => format!("「{q}」の検索結果").into(),
            Page::Channel { name, .. } => name.clone().into(),
            Page::Subs => "登録チャンネル".into(),
            Page::Settings => "設定".into(),
            Page::Recommended => "おすすめ".into(),
            Page::AccountSubs => "登録チャンネルの新着（アカウント）".into(),
        };
        let sub_btn = if let Page::Channel { id, name } = &self.page {
            let is = self.store.is_sub(id);
            let (id, name) = (id.clone(), name.clone());
            Some(
                div()
                    .id("sub-btn")
                    .px_4()
                    .py_1()
                    .rounded_full()
                    .cursor_pointer()
                    .text_sm()
                    .when(is, |d| d.bg(rgb(CARD_HOVER)).text_color(rgb(SUB)))
                    .when(!is, |d| d.bg(rgb(ACCENT)).text_color(rgb(BG)))
                    .child(if is { "登録済み" } else { "登録" })
                    .on_click(cx.listener(move |this, _, _, cx| this.toggle_sub(id.clone(), name.clone(), None, cx))),
            )
        } else {
            None
        };
        let reload = div()
            .id("reload")
            .px_3()
            .py_1()
            .rounded_md()
            .cursor_pointer()
            .text_sm()
            .text_color(rgb(SUB))
            .hover(|s| s.bg(rgb(CARD_HOVER)).text_color(rgb(TEXT)))
            .child("更新")
            .on_click(cx.listener(|this, _, _, cx| this.load(cx)));
        div()
            .flex()
            .flex_col()
            .gap_3()
            .px_6()
            .pt_4()
            .pb_3()
            .border_b_1()
            .border_color(rgb(LINE))
            .child(
                div()
                    .w_full()
                    .max_w(px(640.))
                    .px_3()
                    .py_1()
                    .rounded_full()
                    .bg(rgb(PANEL))
                    .border_1()
                    .border_color(rgb(LINE))
                    .child(Input::new(&self.input).appearance(false).bordered(false)),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(div().text_xl().font_weight(FontWeight::BOLD).text_color(rgb(TEXT)).child(title))
                    .children(sub_btn)
                    .child(div().flex_1())
                    .child(reload),
            )
    }

    fn card(&self, i: usize, v: &Video, cx: &mut Context<Self>) -> impl IntoElement {
        let meta = [
            v.views.map(yt::fmt_views),
            v.when.clone(),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" ・ ");
        let badge = if v.is_live {
            Some("ライブ".to_string())
        } else {
            v.duration.map(yt::fmt_dur)
        };
        let vv = v.clone();
        let ch = v.channel_id.clone().map(|id| (id, v.channel.clone()));
        div()
            .id(("card", i))
            .w(px(260.))
            .flex()
            .flex_col()
            .gap_2()
            .p_2()
            .rounded_lg()
            .cursor_pointer()
            .hover(|s| s.bg(rgb(CARD_HOVER)))
            .on_click(cx.listener(move |this, _, _, cx| this.play(&vv, cx)))
            .child(
                div()
                    .relative()
                    .w_full()
                    .h(px(146.))
                    .rounded_md()
                    .overflow_hidden()
                    .bg(rgb(PANEL))
                    .when_some(v.thumb.clone(), |d, u| d.child(img(u).size_full().object_fit(ObjectFit::Cover)))
                    .when_some(badge, |d, b| {
                        d.child(
                            div()
                                .absolute()
                                .bottom_1()
                                .right_1()
                                .px_1()
                                .rounded_sm()
                                .bg(rgba(0x000000cc))
                                .text_xs()
                                .text_color(rgb(TEXT))
                                .child(b),
                        )
                    }),
            )
            .child(div().text_sm().font_weight(FontWeight::MEDIUM).text_color(rgb(TEXT)).line_clamp(2).child(v.title.clone()))
            .child(
                div()
                    .id(("ch", i))
                    .text_xs()
                    .text_color(rgb(SUB))
                    .hover(|s| s.text_color(rgb(TEXT)))
                    .child(v.channel.clone())
                    .when_some(ch, |d, (id, name)| {
                        d.on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.go(Page::Channel { id: id.clone(), name: name.clone() }, cx)
                        }))
                    }),
            )
            .when(!meta.is_empty(), |d| d.child(div().text_xs().text_color(rgb(SUB)).child(meta)))
    }

    fn channel_row(&self, i: usize, c: &Channel, cx: &mut Context<Self>) -> impl IntoElement {
        let is = self.store.is_sub(&c.id);
        let (id, name, av) = (c.id.clone(), c.name.clone(), c.avatar.clone());
        let (id2, name2) = (id.clone(), name.clone());
        div()
            .id(("chrow", i))
            .flex()
            .items_center()
            .gap_3()
            .p_2()
            .rounded_lg()
            .cursor_pointer()
            .hover(|s| s.bg(rgb(CARD_HOVER)))
            .on_click(cx.listener(move |this, _, _, cx| this.go(Page::Channel { id: id2.clone(), name: name2.clone() }, cx)))
            .child(avatar(c.avatar.clone(), 40.))
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .child(div().text_color(rgb(TEXT)).child(c.name.clone()))
                    .when_some(c.subs, |d, n| d.child(div().text_xs().text_color(rgb(SUB)).child(format!("登録者 {}", yt::fmt_views(n).trim_end_matches('回'))))),
            )
            .child(
                div()
                    .id(("chsub", i))
                    .px_3()
                    .py_1()
                    .rounded_full()
                    .text_sm()
                    .when(is, |d| d.bg(rgb(CARD_HOVER)).text_color(rgb(SUB)))
                    .when(!is, |d| d.bg(rgb(ACCENT)).text_color(rgb(BG)))
                    .child(if is { "登録済み" } else { "登録" })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.toggle_sub(id.clone(), name.clone(), av.clone(), cx)
                    })),
            )
    }

    fn settings(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let q = self.store.max_height;
        let mut row = div().flex().gap_2();
        for (i, h) in [360u32, 480, 720, 1080].into_iter().enumerate() {
            row = row.child(
                div()
                    .id(("q", i))
                    .px_3()
                    .py_1()
                    .rounded_md()
                    .cursor_pointer()
                    .border_1()
                    .border_color(rgb(if h == q { ACCENT } else { LINE }))
                    .text_color(rgb(if h == q { ACCENT } else { SUB }))
                    .child(format!("{h}p"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.store.max_height = h;
                        this.store.save();
                        cx.notify();
                    })),
            );
        }
        let mpv = crate::player::mpv_path();
        div()
            .flex()
            .flex_col()
            .gap_6()
            .p_6()
            .text_color(rgb(TEXT))
            .child(
                div().flex().flex_col().gap_2()
                    .child("最大画質（低いほど軽い。学校PCなら480〜720p推奨）")
                    .child(row),
            )
            .child(check("shorts", "ショート動画を一覧に出さない", self.store.hide_shorts, cx, |s| s.hide_shorts = !s.hide_shorts))
            .child(check("autoplay", "自動再生（終わったら一覧の次の動画へ）", self.store.autoplay, cx, |s| s.autoplay = !s.autoplay))
            .child(check("audio", "音だけ再生（バックグラウンド向け・いちばん軽い）", self.store.audio_only, cx, |s| s.audio_only = !s.audio_only))
            .child(
                div().flex().flex_col().gap_1()
                    .child("再生プレイヤー（mpv）")
                    .child(div().text_sm().text_color(rgb(if mpv.is_some() { SUB } else { 0xff8080 })).child(match mpv {
                        Some(p) => format!("見つかりました：{}", p.display()),
                        None => "見つかりません。glasstube.exe と同じフォルダに mpv.exe を置いてください。".into(),
                    })),
            )
            .child(self.login_section(cx))
            .child(div().text_sm().text_color(rgb(SUB)).child(format!("データの保存場所：{}", crate::store::data_dir().display())))
    }
}

impl App {
    fn login_section(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let logged = crate::player::cookies_path().is_some();
        let btn = |id: &'static str, label: &'static str| {
            div()
                .id(id)
                .px_3()
                .py_1()
                .rounded_md()
                .cursor_pointer()
                .border_1()
                .border_color(rgb(LINE))
                .text_sm()
                .hover(|s| s.bg(rgb(CARD_HOVER)))
                .child(label)
        };
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child("ログイン（サブアカウント専用）")
            .child(div().text_sm().text_color(rgb(SUB)).child(if logged {
                "ログイン中。おすすめと、アカウントの登録チャンネルの新着が左に出ます。再生はアカウントの視聴履歴に残ります。"
            } else {
                "1) シークレットウィンドウでサブアカウントにログイン  2) 拡張機能「Get cookies.txt LOCALLY」で youtube.com の cookies.txt を書き出す  3) すぐシークレットウィンドウを閉じる  4) 下のボタンで読み込む"
            }))
            .child(div().text_xs().text_color(rgb(0xffb070)).child("メインのアカウントは使わないでください（止められる可能性があります）"))
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(btn("ck-pick", if logged { "cookies.txt を入れ直す" } else { "cookies.txt を読み込む" }).on_click(cx.listener(|this, _, _, cx| this.pick_cookies(cx))))
                    .when(logged, |d| d.child(btn("ck-out", "ログアウト").on_click(cx.listener(|this, _, _, cx| this.logout(cx))))),
            )
    }
}

fn check(
    id: &'static str,
    label: &'static str,
    on: bool,
    cx: &mut Context<App>,
    flip: fn(&mut Store),
) -> impl IntoElement {
    div()
        .id(id)
        .flex()
        .gap_2()
        .cursor_pointer()
        .child(div().text_color(rgb(if on { ACCENT } else { SUB })).child(if on { "☑" } else { "☐" }))
        .child(label)
        .on_click(cx.listener(move |this, _, _, cx| {
            flip(&mut this.store);
            this.store.save();
            cx.notify();
        }))
}

fn avatar(url: Option<String>, size: f32) -> impl IntoElement {
    div()
        .size(px(size))
        .flex_shrink_0()
        .rounded_full()
        .overflow_hidden()
        .bg(rgb(LINE))
        .when_some(url, |d, u| d.child(img(u).size_full().object_fit(ObjectFit::Cover)))
}

impl Render for App {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let hide_shorts = self.store.hide_shorts;
        let body: AnyElement = match &self.page {
            Page::Settings => self.settings(cx).into_any_element(),
            Page::Subs => {
                let subs = self.store.subs.clone();
                let chans: Vec<Channel> = subs.into_iter().map(|s| Channel { id: s.id, name: s.name, avatar: s.avatar, subs: None }).collect();
                let mut col = div().flex().flex_col().gap_1().p_4();
                if chans.is_empty() {
                    col = col.child(div().text_color(rgb(SUB)).child("登録チャンネルはまだありません。"));
                }
                for (i, c) in chans.iter().enumerate() {
                    col = col.child(self.channel_row(i, c, cx));
                }
                col.into_any_element()
            }
            _ => {
                let mut col = div().flex().flex_col().gap_4().p_4();
                if !self.channels.is_empty() {
                    let mut chs = div().flex().flex_col().gap_1();
                    for (i, c) in self.channels.iter().take(3).enumerate() {
                        chs = chs.child(self.channel_row(i, c, cx));
                    }
                    col = col.child(chs);
                }
                let mut grid = div().flex().flex_wrap().gap_3();
                for (i, v) in self.videos.iter().enumerate() {
                    if hide_shorts && v.is_short {
                        continue;
                    }
                    grid = grid.child(self.card(i, v, cx));
                }
                col.child(grid).into_any_element()
            }
        };
        let status = if self.loading { Some("読み込み中…".to_string()) } else { self.status.clone() };
        div()
            .size_full()
            .flex()
            .bg(rgb(BG))
            .text_color(rgb(TEXT))
            .font_family(if cfg!(windows) { "Yu Gothic UI" } else { "Noto Sans CJK JP" })
            .child(self.sidebar(cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .flex_col()
                    .child(self.header(cx))
                    .when_some(status, |d, s| d.child(div().px_6().py_2().text_sm().text_color(rgb(SUB)).child(s)))
                    .child(div().id("main-scroll").flex_1().overflow_y_scroll().track_scroll(&self.scroll).child(body)),
            )
    }
}

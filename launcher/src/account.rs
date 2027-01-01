//! Winger Dash account: login through the dashboard server, profile statistics
//! and comments, plus plain-text export for the "Скопировать" button.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::backend::{Shared, ToastKind};
use crate::consts::*;
use wdps_ui::{tr, trf};

/// One statistic shown in the dashboard profile (e.g. "Звёзды: 27").
#[derive(Clone, Debug)]
pub struct StatItem {
    pub label: String,
    pub value: String,
}

/// One profile comment (replies are intentionally not included).
#[derive(Clone, Debug)]
pub struct Comment {
    pub author: String,
    pub body: String,
    pub time: String,
    pub likes: Option<String>,
}

/// Profile data parsed from the dashboard profile page.
#[derive(Clone, Debug)]
pub struct ProfileData {
    pub username: String,
    pub stats: Vec<StatItem>,
    pub comments: Vec<Comment>,
}

/// State of the Winger Dash account shown in the account dialog.
#[derive(Clone, Debug)]
pub enum AccountState {
    LoggedOut,
    LoggingIn,
    Failed(String),
    LoggedIn(ProfileData),
    Refreshing(ProfileData),
}

impl AccountState {
    pub fn profile(&self) -> Option<&ProfileData> {
        match self {
            AccountState::LoggedIn(p) | AccountState::Refreshing(p) => Some(p),
            _ => None,
        }
    }

    pub fn is_logged_in(&self) -> bool {
        self.profile().is_some()
    }
}

const SESSION_EXPIRED: &str = "\u{1}session-expired";

fn build_client() -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        .user_agent(format!("WingerDashLauncher/{LAUNCHER_VERSION}"))
        .cookie_store(true)
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(30))
        .redirect(reqwest::redirect::Policy::limited(10))
        .build()
        .map_err(|e| trf!("HTTP клиент: {e}", "HTTP client: {e}"))
}

/// Entry point: login with the given credentials on a background thread.
pub fn start_login(
    shared: Arc<Mutex<Shared>>,
    ctx: egui::Context,
    username: String,
    password: String,
) {
    let username = username.trim().to_owned();
    if username.is_empty() || password.is_empty() {
        let mut s = shared.lock().unwrap();
        s.account = AccountState::Failed(tr!(
            "Введите логин и пароль",
            "Enter your username and password"
        ).to_owned());
        drop(s);
        ctx.request_repaint();
        return;
    }
    {
        let mut s = shared.lock().unwrap();
        if matches!(s.account, AccountState::LoggingIn) {
            return;
        }
        s.account = AccountState::LoggingIn;
    }
    ctx.request_repaint();

    std::thread::spawn(move || {
        let result = do_login(&username, &password);
        let mut s = shared.lock().unwrap();
        match result {
            Ok((client, profile)) => {
                s.account_http = Some(client);
                s.account = AccountState::LoggedIn(profile);
            }
            Err(msg) => {
                s.account = AccountState::Failed(msg);
            }
        }
        drop(s);
        ctx.request_repaint();
    });
}

/// Logs out and drops the session cookie jar.
pub fn logout(shared: Arc<Mutex<Shared>>, ctx: egui::Context) {
    let client = {
        let mut s = shared.lock().unwrap();
        s.account = AccountState::LoggedOut;
        s.account_http.take()
    };
    if let Some(c) = client {
        std::thread::spawn(move || {
            let _ = c
                .get("https://winger.ps.fhgdps.com/dashboard/login/logout.php")
                .send();
        });
    }
    ctx.request_repaint();
}

/// Re-fetches the profile page with the saved session.
pub fn start_refresh(shared: Arc<Mutex<Shared>>, ctx: egui::Context) {
    let prepared = {
        let s = shared.lock().unwrap();
        match (&s.account, &s.account_http) {
            (AccountState::LoggedIn(p), Some(c)) => Some((c.clone(), p.clone())),
            _ => None,
        }
    };
    let Some((client, old_profile)) = prepared else {
        return;
    };
    {
        let mut s = shared.lock().unwrap();
        if matches!(s.account, AccountState::LoggedIn(_)) {
            s.account = AccountState::Refreshing(old_profile.clone());
        } else {
            return;
        }
    }
    ctx.request_repaint();

    std::thread::spawn(move || {
        let res = fetch_profile(&client, &old_profile.username);
        let mut s = shared.lock().unwrap();
        match res {
            Ok(p) => s.account = AccountState::LoggedIn(p),
            Err(e) if e == SESSION_EXPIRED => {
                s.account_http = None;
                s.account = AccountState::Failed(tr!(
                    "Сессия истекла. Войдите снова.",
                    "Your session has expired. Please sign in again."
                ).to_owned());
            }
            Err(e) => {
                s.account = AccountState::LoggedIn(old_profile);
                s.show_toast(trf!("Не удалось обновить профиль: {e}", "Could not refresh the profile: {e}"), ToastKind::Error);
            }
        }
        drop(s);
        ctx.request_repaint();
    });
}

fn do_login(
    username: &str,
    password: &str,
) -> Result<(reqwest::blocking::Client, ProfileData), String> {
    let client = build_client()?;
    // Prime the PHPSESSID cookie from the login page.
    let _ = client.get(ACCOUNT_LOGIN_URL).send();

    let resp = client
        .post(ACCOUNT_LOGIN_URL)
        .header(
            reqwest::header::REFERER,
            "https://winger.ps.fhgdps.com/dashboard/",
        )
        .form(&[("userName", username), ("password", password)])
        .send()
        .map_err(|e| trf!("Нет связи с сервером: {e}", "Cannot reach the server: {e}"))?;
    let status = resp.status();
    let html = resp.text().unwrap_or_default();
    if !status.is_success() {
        return Err(trf!("Сервер ответил кодом {}", "The server responded with code {}", status.as_u16()));
    }
    if let Some(msg) = login_error(&html) {
        return Err(msg);
    }
    let profile = fetch_profile(&client, username)?;
    Ok((client, profile))
}

/// Detects the server-side login error message (the server answers 200 + error page).
fn login_error(html: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    if lower.contains("wrong username or password") {
        return Some(tr!("Неверный логин или пароль", "Wrong username or password").to_owned());
    }
    if lower.contains("invalid session token") {
        return Some(tr!(
            "Сессия устарела. Попробуйте войти ещё раз",
            "The session is no longer valid. Try signing in again"
        ).to_owned());
    }
    if lower.contains("invalid accountid") {
        return Some(tr!("Аккаунт не найден", "Account not found").to_owned());
    }
    if lower.contains("error appeared!") {
        // Try to pull the human readable message from the "<p>...</p>" line.
        if let Some(p) = extract_first_tag_text(html, "p") {
            let p = p.trim();
            if !p.is_empty() {
                return Some(p.to_owned());
            }
        }
        return Some(tr!("Ошибка входа", "Sign-in failed").to_owned());
    }
    None
}

fn fetch_profile(
    client: &reqwest::blocking::Client,
    fallback_name: &str,
) -> Result<ProfileData, String> {
    let resp = client
        .get(ACCOUNT_PROFILE_URL)
        .send()
        .map_err(|e| trf!("Нет связи с сервером: {e}", "Cannot reach the server: {e}"))?;
    if !resp.status().is_success() {
        return Err(trf!("Сервер ответил кодом {}", "The server responded with code {}", resp.status().as_u16()));
    }
    let html = resp.text().unwrap_or_default();
    let lower = html.to_ascii_lowercase();
    if lower.contains("name=\"username\"") && lower.contains("loginthing") {
        return Err(SESSION_EXPIRED.to_owned());
    }

    let name = extract_element_inner(&html, "profilename")
        .map(|frag| html_to_text(&frag))
        .map(|t| t.lines().next().unwrap_or("").trim().to_owned())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| fallback_name.to_owned());

    let stats = extract_element_inner(&html, "profile-stats")
        .map(|frag| parse_stats(&frag))
        .unwrap_or_default();
    let comments = extract_element_inner(&html, "profile-comments")
        .map(|frag| parse_comments(&frag))
        .unwrap_or_default();

    Ok(ProfileData {
        username: name,
        stats,
        comments,
    })
}

/// Plain-text export of the whole profile (used by "Скопировать").
pub fn profile_to_text(p: &ProfileData) -> String {
    let mut out = String::new();
    out.push_str(tr!("Winger Dash — профиль\n", "Winger Dash — profile\n"));
    out.push_str(&trf!("Аккаунт: {}\n", "Account: {}\n", p.username));
    out.push_str(tr!("\nСтатистика:\n", "\nStatistics:\n"));
    if p.stats.is_empty() {
        out.push_str("—\n");
    } else {
        for s in &p.stats {
            out.push_str(&format!("• {}: {}\n", s.label, s.value));
        }
    }
    out.push_str(tr!("\nКомментарии в профиле:\n", "\nProfile comments:\n"));
    if p.comments.is_empty() {
        out.push_str("—\n");
    } else {
        for c in &p.comments {
            let head = if c.author.is_empty() {
                c.time.clone()
            } else if c.time.is_empty() {
                c.author.clone()
            } else {
                format!("{} ({})", c.author, c.time)
            };
            out.push_str(&format!("• {}: {}\n", head, c.body));
        }
    }
    out.push_str(&format!(
        "\nWinger Dash Launcher v{}\n",
        LAUNCHER_VERSION
    ));
    out
}

// ------------------------------------------------------------------ profile parsing

/// Parses the `<p class="profilepic">27 <i class="fa-solid fa-star"></i></p>`
/// blocks of the dashboard profile into labelled statistics.
fn parse_stats(fragment: &str) -> Vec<StatItem> {
    let mut items = Vec::new();
    for inner in extract_all_by_class(fragment, "profilepic") {
        let value = html_to_text(&inner);
        let value = value.trim().to_owned();
        if value.is_empty() || value == "Empty..." {
            continue;
        }
        let label = stat_icon_label(&inner).unwrap_or_else(|| tr!("Показатель", "Stat").to_owned());
        items.push(StatItem { label, value });
    }
    if items.is_empty() {
        let text = html_to_text(fragment);
        let text = text.trim();
        if !text.is_empty() && text != "Empty..." {
            for line in text.lines() {
                let line = line.trim();
                if line.is_empty() || line == "Empty..." {
                    continue;
                }
                items.push(StatItem {
                    label: tr!("Статистика", "Statistics").to_owned(),
                    value: line.to_owned(),
                });
            }
        }
    }
    items
}

fn stat_icon_label(html: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    let mut idx = 0usize;
    while let Some(rel) = lower[idx..].find("fa-") {
        let abs = idx + rel;
        let end = lower[abs..]
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
            .map(|p| abs + p)
            .unwrap_or(lower.len());
        let token = &lower[abs..end];
        if let Some(label) = stat_label_for_icon(token) {
            return Some(label.to_owned());
        }
        idx = end.max(abs + 1);
    }
    None
}

fn stat_label_for_icon(token: &str) -> Option<&'static str> {
    match token {
        "fa-star" | "fa-star-half-stroke" => Some(tr!("Звёзды", "Stars")),
        "fa-coins" | "fa-coin" | "fa-money-bill" => Some(tr!("Монеты", "Coins")),
        "fa-skull" | "fa-skull-crossbones" | "fa-dragon" | "fa-ghost" | "fa-mask"
        | "fa-demon" => Some(tr!("Демоны", "Demons")),
        "fa-gem" | "fa-diamond" => Some(tr!("Алмазы", "Diamonds")),
        "fa-circle" | "fa-orb" | "fa-circle-dot" => Some(tr!("Сферы", "Orbs")),
        "fa-heart" => Some(tr!("Сердца", "Hearts")),
        "fa-key" => Some(tr!("Ключи", "Keys")),
        "fa-crown" => Some(tr!("Короны", "Crowns")),
        "fa-trophy" => Some(tr!("Трофеи", "Trophies")),
        "fa-medal" => Some(tr!("Медали", "Medals")),
        "fa-bolt" => Some(tr!("Энергия", "Energy")),
        "fa-shield" | "fa-shield-halved" => Some(tr!("Щиты", "Shields")),
        "fa-fire" => Some(tr!("Огонь", "Fire")),
        "fa-clock" => Some(tr!("Время", "Time")),
        _ => None,
    }
}

/// Parses top-level profile comments; reply threads and "Replies (N)" buttons
/// are not included.
fn parse_comments(container: &str) -> Vec<Comment> {
    let mut comments = Vec::new();
    for block in extract_all_by_class(container, "profile") {
        let author = extract_element_inner(&block, "profilenick")
            .map(|h| html_to_text(&h))
            .map(|t| t.lines().next().unwrap_or("").trim().to_owned())
            .unwrap_or_default();
        let body = extract_element_inner(&block, "profilemsg")
            .map(|h| html_to_text(&h))
            .unwrap_or_default()
            .trim()
            .to_owned();
        if author.is_empty() && body.is_empty() {
            continue;
        }
        let time = extract_element_by_id(&block, "comments")
            .map(|inner| {
                html_to_text(&inner)
                    .lines()
                    .filter(|l| !l.to_ascii_lowercase().starts_with("replies"))
                    .collect::<Vec<_>>()
                    .join(" ")
                    .trim()
                    .to_owned()
            })
            .unwrap_or_default();
        let likes = extract_comment_likes(&block);
        comments.push(Comment {
            author,
            body,
            time,
            likes,
        });
    }
    comments
}

fn extract_comment_likes(block: &str) -> Option<String> {
    let lower = block.to_ascii_lowercase();
    let pos = lower.find("thumbs-up")?;
    let p_start = lower[..pos].rfind("<p")?;
    let p_end = lower[p_start..]
        .find("</p>")
        .map(|p| p_start + p + 4)
        .unwrap_or(block.len());
    let text = html_to_text(&block[p_start..p_end]);
    let text = text.trim().to_owned();
    if text.is_empty() {
        None
    } else {
        Some(text)
    }
}

// ------------------------------------------------------------------ HTML helpers

/// Finds the position of a `class="..."` attribute whose value contains `token`,
/// starting the search at byte offset `from`.
fn find_class_attr_from(html: &str, from: usize, token: &str) -> Option<usize> {
    let mut idx = from;
    while idx < html.len() {
        let Some(rel) = html[idx..].find("class=") else {
            break;
        };
        let abs = idx + rel;
        let rest = &html[abs + 6..];
        let (quote, start) = if rest.starts_with('"') {
            ('"', 1)
        } else if rest.starts_with('\'') {
            ('\'', 1)
        } else {
            idx = abs + 6;
            continue;
        };
        let Some(endq) = rest[start..].find(quote) else {
            break;
        };
        let value = &rest[start..start + endq];
        if value.split_whitespace().any(|c| c.eq_ignore_ascii_case(token)) {
            return Some(abs);
        }
        idx = abs + 6 + start + endq + 1;
    }
    None
}

fn find_class_attr(html: &str, token: &str) -> Option<usize> {
    find_class_attr_from(html, 0, token)
}

/// Given the position of an attribute inside an opening tag, returns
/// `(inner_start, inner_end, after_element)` byte offsets.
fn element_inner_at(lower: &str, attr_pos: usize) -> Option<(usize, usize, usize)> {
    let tag_start = lower[..attr_pos].rfind('<')?;
    let open_end = attr_pos + lower[attr_pos..].find('>')?;
    let tag_name: String = lower[tag_start + 1..]
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric())
        .collect();
    if tag_name.is_empty() {
        return None;
    }
    if lower[tag_start..=open_end].trim_end().ends_with("/>") {
        return Some((open_end + 1, open_end + 1, open_end + 1));
    }
    let open_pat = format!("<{tag_name}");
    let close_pat = format!("</{tag_name}");
    let mut depth = 1usize;
    let mut i = open_end + 1;
    while i < lower.len() {
        if lower.as_bytes()[i] == b'<' {
            if lower[i..].starts_with(&close_pat) {
                depth -= 1;
                if depth == 0 {
                    let close_end = lower[i..]
                        .find('>')
                        .map(|p| i + p + 1)
                        .unwrap_or(lower.len());
                    return Some((open_end + 1, i, close_end));
                }
                i += close_pat.len();
                continue;
            } else if lower[i..].starts_with(&open_pat) {
                let next = lower
                    .as_bytes()
                    .get(i + open_pat.len())
                    .copied()
                    .unwrap_or(b'>');
                if next.is_ascii_whitespace() || next == b'>' || next == b'/' {
                    depth += 1;
                }
            }
        }
        i += 1;
    }
    None
}

/// Returns the inner HTML of the first element with the given class token.
fn extract_element_inner(html: &str, token: &str) -> Option<String> {
    let attr_pos = find_class_attr(html, token)?;
    let lower = html.to_ascii_lowercase();
    let (s, e, _) = element_inner_at(&lower, attr_pos)?;
    Some(html[s..e].to_owned())
}

/// Returns inner HTML of every top-level element carrying the given class token.
fn extract_all_by_class(html: &str, token: &str) -> Vec<String> {
    let lower = html.to_ascii_lowercase();
    let mut out = Vec::new();
    let mut from = 0usize;
    while let Some(attr) = find_class_attr_from(html, from, token) {
        let Some((s, e, after)) = element_inner_at(&lower, attr) else {
            break;
        };
        out.push(html[s..e].to_owned());
        from = after.max(attr + 1);
        if from >= html.len() {
            break;
        }
    }
    out
}

/// Returns the inner HTML of the first element with the given `id`.
fn extract_element_by_id(html: &str, id: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    let needle = format!("id=\"{}\"", id.to_ascii_lowercase());
    let pos = lower.find(&needle)?;
    let (s, e, _) = element_inner_at(&lower, pos)?;
    Some(html[s..e].to_owned())
}

fn extract_first_tag_text(html: &str, tag: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    let open = format!("<{tag}");
    let mut start = 0;
    while let Some(rel) = lower[start..].find(&open) {
        let abs = start + rel;
        let next = lower
            .as_bytes()
            .get(abs + open.len())
            .copied()
            .unwrap_or(b'>');
        if next.is_ascii_whitespace() || next == b'>' {
            let gt = lower[abs..].find('>')? + abs;
            let close = format!("</{tag}>");
            let end = lower[gt + 1..].find(&close).map(|p| gt + 1 + p)?;
            return Some(html[gt + 1..end].to_owned());
        }
        start = abs + open.len();
    }
    None
}

fn strip_tag_blocks(html: &str, tag: &str) -> String {
    let lower = html.to_ascii_lowercase();
    let open = format!("<{tag}");
    let close = format!("</{tag}>");
    let mut out = String::new();
    let mut i = 0;
    while let Some(rel) = lower[i..].find(&open) {
        let abs = i + rel;
        let next = lower
            .as_bytes()
            .get(abs + open.len())
            .copied()
            .unwrap_or(b'>');
        if next.is_ascii_whitespace() || next == b'>' {
            out.push_str(&html[i..abs]);
            let end = lower[abs..]
                .find(&close)
                .map(|p| abs + p + close.len())
                .unwrap_or(lower.len());
            i = end;
        } else {
            out.push_str(&html[i..abs + open.len()]);
            i = abs + open.len();
        }
    }
    out.push_str(&html[i..]);
    out
}

fn decode_entities(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(pos) = rest.find('&') {
        out.push_str(&rest[..pos]);
        let after = &rest[pos..];
        let Some(semi) = after.find(';') else {
            out.push('&');
            rest = &after[1..];
            continue;
        };
        if semi > 12 {
            out.push('&');
            rest = &after[1..];
            continue;
        }
        let ent = &after[1..semi];
        let decoded: Option<String> = match ent {
            "amp" => Some("&".into()),
            "lt" => Some("<".into()),
            "gt" => Some(">".into()),
            "quot" => Some("\"".into()),
            "apos" => Some("'".into()),
            "nbsp" => Some(" ".into()),
            "#039" | "#39" => Some("'".into()),
            _ if ent.starts_with("#x") || ent.starts_with("#X") => {
                u32::from_str_radix(&ent[2..], 16)
                    .ok()
                    .and_then(char::from_u32)
                    .map(|c| c.to_string())
            }
            _ if ent.starts_with('#') => ent[1..]
                .parse::<u32>()
                .ok()
                .and_then(char::from_u32)
                .map(|c| c.to_string()),
            _ => None,
        };
        if let Some(d) = decoded {
            out.push_str(&d);
            rest = &after[semi + 1..];
        } else {
            out.push('&');
            rest = &after[1..];
        }
    }
    out.push_str(rest);
    out
}

/// Converts a fragment of dashboard HTML into readable multi-line text.
fn html_to_text(html: &str) -> String {
    let mut s = html.to_owned();
    s = strip_tag_blocks(&s, "script");
    s = strip_tag_blocks(&s, "style");

    let mut raw = String::new();
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < s.len() {
        if bytes[i] == b'<' {
            if let Some(rel) = s[i..].find('>') {
                let tag = s[i + 1..i + rel].trim_start().to_ascii_lowercase();
                let is_break = tag.starts_with("br")
                    || tag.starts_with("/p")
                    || tag.starts_with("/div")
                    || tag.starts_with("/h1")
                    || tag.starts_with("/h2")
                    || tag.starts_with("/h3")
                    || tag.starts_with("/h4")
                    || tag.starts_with("/h5")
                    || tag.starts_with("/h6")
                    || tag.starts_with("/li")
                    || tag.starts_with("/tr")
                    || tag.starts_with("/td")
                    || tag.starts_with("hr");
                if is_break {
                    raw.push('\n');
                }
                i = i + rel + 1;
                continue;
            }
        }
        let ch = s[i..].chars().next().unwrap_or('\u{fffd}');
        raw.push(ch);
        i += ch.len_utf8();
    }

    let decoded = decode_entities(&raw);
    let mut lines: Vec<String> = Vec::new();
    for line in decoded.lines() {
        let cleaned = line.split_whitespace().collect::<Vec<_>>().join(" ");
        let cleaned = cleaned.trim();
        if cleaned.is_empty() || cleaned == "Empty..." {
            continue;
        }
        if lines.last().map(|l| l.as_str()) == Some(cleaned) {
            continue;
        }
        lines.push(cleaned.to_owned());
    }
    lines.join("\n")
}

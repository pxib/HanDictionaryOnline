use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use serde::Deserialize;
use std::{sync::mpsc, thread, time::Duration};

const ENDPOINT: &str = "https://api.tatoeba.org/v1/sentences";

#[derive(Deserialize)]
pub struct Sentence {
    pub id: u64,
    pub text: String,
    pub lang: Option<String>,
    pub owner: Option<String>,
    pub license: String,
    #[serde(default)]
    pub translations: Vec<Sentence>,
}

impl Sentence {
    pub fn credit(&self) -> String {
        format!(
            "{} · {} · Tatoeba #{}",
            self.owner.as_deref().unwrap_or("Tatoeba contributors"),
            self.license,
            self.id
        )
    }
}

#[derive(Deserialize)]
pub struct Page {
    pub data: Vec<Sentence>,
    pub paging: Paging,
}

#[derive(Deserialize)]
pub struct Paging {
    pub next: Option<String>,
}

pub type Pending = mpsc::Receiver<Result<Page, String>>;

pub fn search_url(term: &str) -> String {
    let query = format!("\"{}\"", term.replace('\\', "\\\\").replace('"', "\\\""));
    format!(
        "{ENDPOINT}?lang=jpn&q={}&trans:lang=eng&trans:is_direct=yes&is_unapproved=no&trans:is_unapproved=no&sort=relevance&limit=20",
        utf8_percent_encode(&query, NON_ALPHANUMERIC)
    )
}

pub fn fetch(url: String, ctx: egui::Context) -> Pending {
    let (send, receive) = mpsc::channel();
    thread::spawn(move || {
        let result = if url.starts_with(&format!("{ENDPOINT}?")) {
            ureq::get(&url)
                .config()
                .timeout_global(Some(Duration::from_secs(10)))
                .build()
                .header("User-Agent", "Kotoba/0.1 (desktop dictionary)")
                .call()
                .and_then(|mut response| response.body_mut().read_json::<Page>())
                .map_err(|err| err.to_string())
        } else {
            Err("Invalid Tatoeba pagination link".into())
        };
        if send.send(result).is_ok() {
            ctx.request_repaint();
        }
    });
    receive
}

use super::*;
use crate::data::{List, Word};
use std::sync::mpsc::{self, Receiver, TryRecvError};

pub(super) type Download = Receiver<Result<Vec<List>, String>>;

fn parse(level: &str, body: &str) -> Option<List> {
    let mut lines = body.lines();
    if lines.next()? != "expression,reading,meaning,tags" {
        return None;
    }
    let mut words = Vec::new();
    for line in lines {
        let (term, rest) = line.split_once(',')?;
        let (reading, rest) = rest.split_once(',')?;
        let (meaning, _) = rest.rsplit_once(',')?;
        let meaning = meaning.trim_matches('"').replace("\"\"", "\"");
        if term.is_empty() || meaning.is_empty() {
            return None;
        }
        let mut word = Word::new(
            term,
            if reading.is_empty() { term } else { reading },
            &meaning,
            "",
        );
        word.jlpt = level.into();
        words.push(word);
    }
    (!words.is_empty()).then(|| List {
        name: format!("JLPT {level} vocabulary"),
        words,
    })
}

fn fetch(level: &str) -> Option<List> {
    let url = format!(
        "https://raw.githubusercontent.com/lslab/jlpt-word-list/master/src/{}.csv",
        level.to_lowercase()
    );
    let body = crate::dictionary::http_agent()
        .get(&url)
        .config()
        .timeout_global(Some(Duration::from_secs(30)))
        .build()
        .call()
        .ok()?
        .body_mut()
        .read_to_string()
        .ok()?;
    parse(level, &body)
}

impl App {
    pub(super) fn jlpt_decks(&mut self, ui: &mut Ui) {
        let line = row(ui, 50.);
        text(
            ui,
            line.left_center(),
            "JLPT vocabulary (N5-N1)",
            bold(18.),
            INK,
        );
        let action = rect(line.right_top() - vec2(158., 0.), 158., 42.);
        let levels = ["N5", "N4", "N3", "N2", "N1"];
        let missing: Vec<_> = levels
            .into_iter()
            .filter(|level| {
                self.library
                    .available(&format!("JLPT {level} vocabulary"), None)
            })
            .collect();
        let mut requested = Vec::new();
        if self.jlpt.is_some() {
            text(ui, action.left_center(), "Downloading...", font(15.), MUTED);
        } else if missing.is_empty() {
            text(ui, action.left_center(), "In My lists", font(15.), MUTED);
        } else if button(ui, action, "Download all", Some(Icon::Plus), Primary) {
            requested.clone_from(&missing);
        }
        for level in levels {
            let line = row(ui, 50.);
            text(
                ui,
                line.left_center(),
                &format!("JLPT {level}"),
                bold(17.),
                INK,
            );
            let action = rect(line.right_top() - vec2(158., 0.), 158., 42.);
            if !missing.contains(&level) {
                text(ui, action.left_center(), "In My lists", font(15.), MUTED);
            } else if self.jlpt.is_none()
                && button(ui, action, "Download", Some(Icon::Plus), Primary)
            {
                requested.push(level);
            }
        }
        ui.hyperlink_to(
            "Source: lslab / JLPT word list",
            "https://github.com/lslab/jlpt-word-list",
        );
        if !requested.is_empty() {
            let (sender, receiver) = mpsc::channel();
            self.jlpt = Some(receiver);
            let ctx = ui.ctx().clone();
            std::thread::spawn(move || {
                let result = requested
                    .into_iter()
                    .map(|level| {
                        fetch(level)
                            .ok_or_else(|| format!("Could not download {level}. Try again."))
                    })
                    .collect();
                let _ = sender.send(result);
                ctx.request_repaint();
            });
        }
    }

    pub(super) fn poll_jlpt(&mut self) {
        let Some(receiver) = &self.jlpt else { return };
        let result = match receiver.try_recv() {
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err("JLPT download interrupted".into()),
            Ok(result) => result,
        };
        self.jlpt = None;
        match result {
            Ok(lists) => {
                for list in lists {
                    if self.library.available(&list.name, None) {
                        self.library.lists.push(list);
                    }
                }
                self.save();
                if self.error.is_none() && !self.read_error {
                    self.notify("JLPT decks saved");
                }
            }
            Err(message) => self.notify(message),
        }
    }
}

#[test]
fn imports_jlpt_glosses() {
    let data = "expression,reading,meaning,tags\r\nabc,abc,\"a, b\",JLPT N5\r\ndef,,c,N5";
    let list = parse("N5", data).unwrap();
    assert_eq!(list.words.len(), 2);
    assert_eq!(list.words[0].meanings[0], "a, b");
    assert_eq!(list.words[1].reading, "def");
    assert!(parse("N5", &format!("{data}\nbroken")).is_none());
}

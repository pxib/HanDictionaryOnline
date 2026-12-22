use super::*;
use crate::{
    learning::{Card, Learning},
    sentences::difficulty,
};
use chrono::{DateTime, Days, Local, NaiveDate};
use rand::seq::SliceRandom;

#[derive(Clone, Copy)]
enum Session {
    Due,
    New,
    Weak,
    Focus(Skill),
}

fn select<'a>(
    pool: &'a [Target<'a>],
    learning: &Learning,
    now: DateTime<Local>,
    session: Session,
) -> Vec<&'a Target<'a>> {
    let mut selected: Vec<_> = pool
        .iter()
        .filter(|t| {
            let card = t.progress(learning);
            match session {
                Session::Due => card.is_some_and(|c| c.ready(now)),
                Session::New => card.is_none(),
                Session::Weak => card.is_some_and(Card::weak),
                Session::Focus(skill) => t.skill == skill,
            }
        })
        .collect();
    selected.shuffle(&mut rand::rng());
    selected.sort_by_cached_key(|t| match t.progress(learning) {
        Some(c) if c.ready(now) => (0, c.due, 0),
        None => (1, now.date_naive(), difficulty(t, learning, now)),
        Some(c) if c.weak() => (2, c.due, 0),
        Some(c) => (3, c.due, 0),
    });
    if matches!(session, Session::New) {
        // Avoid showing the answer to a later exercise in the same introduction.
        let mut seen = std::collections::HashSet::new();
        selected.retain(|t| t.example.is_none_or(|e| seen.insert(&e.ja)));
        let (mut examples, mut words): (Vec<_>, Vec<_>) =
            selected.into_iter().partition(|t| t.example.is_some());
        let count = examples
            .len()
            .min(3.max(10usize.saturating_sub(words.len())));
        words.truncate(10 - count);
        examples.truncate(count);
        words.extend(examples);
        words.shuffle(&mut rand::rng());
        return words;
    }
    selected.truncate(if matches!(session, Session::Due) {
        20
    } else {
        10
    });
    selected
}

fn chart(ui: &mut Ui, r: Rect, start: NaiveDate, values: [usize; 7], color: Color32) {
    let maximum = values.into_iter().max().unwrap().max(1) as f32;
    let step = r.width() / 7.;
    for (i, n) in values.into_iter().enumerate() {
        let date = start + Days::new(i as u64);
        let x = r.left() + (i as f32 + 0.5) * step;
        let bottom = r.bottom() - 24.;
        let height = ((r.height() - 47.) * n as f32 / maximum).max(3.);
        let bar = rect(pos2(x - step * 0.28, bottom - height), step * 0.56, height);
        ui.painter()
            .rect_filled(bar, 4, if n == 0 { LINE } else { color });
        center(
            ui,
            pos2(x, bar.top() - 12.),
            &n.to_string(),
            bold(14.),
            if n > 0 { INK } else { MUTED },
        );
        center(
            ui,
            pos2(x, bottom + 13.),
            &date.format("%a").to_string(),
            font(13.),
            MUTED,
        );
    }
}

fn pair(ui: &mut Ui, h: f32) -> (Rect, Rect) {
    let r = row(ui, h);
    let split = (r.width() - 16.) * 0.55;
    (
        rect(r.min, split, h),
        rect(r.min + vec2(split + 16., 0.), r.width() - split - 16., h),
    )
}

impl App {
    pub(super) fn begin(&mut self, quiz: Quiz) {
        if quiz.questions.is_empty() {
            self.notify("No matching exercises. Check the saved words and their readings.");
            return;
        }
        self.quiz = Some(quiz);
        self.go(Page::Quiz);
    }

    pub(super) fn dashboard(&mut self, ui: &mut Ui) {
        let now = Local::now();
        let today = now.date_naive();
        ui.ctx().request_repaint_after(Duration::from_secs(30));
        let head = row(ui, 42.);
        text(ui, head.left_center(), "Dashboard", title(29.), INK);
        text(
            ui,
            head.left_center() + vec2(196., 2.),
            &today.format("%A, %B %-d").to_string(),
            font(16.),
            MUTED,
        );
        if let Some(quiz) = &self.quiz
            && quiz.index < quiz.questions.len()
            && button(
                ui,
                rect(head.right_top() - vec2(158., 0.), 158., 40.),
                "Resume quiz",
                Some(Icon::Quiz),
                Outline,
            )
        {
            self.go(Page::Quiz);
            return;
        }
        ui.add_space(18.);
        let pool = self.examples.pool(&self.library, None);
        let learning = &self.library.learning;
        let mut due = 0;
        let mut new = 0;
        let mut introductions = 0;
        let mut sentences = std::collections::HashSet::new();
        let mut upcoming = [0; 7];
        let mut weak = vec![];
        let mut later = None;
        for target in &pool {
            let Some(c) = target.progress(learning) else {
                new += 1;
                if introductions < 10 && target.example.is_none_or(|e| sentences.insert(&e.ja)) {
                    introductions += 1;
                }
                continue;
            };
            if c.ready(now) {
                due += 1;
            } else if c.due == today {
                if let Some(t) = c.retry_at {
                    later = Some(later.unwrap_or(t).min(t));
                }
            } else if let 1..=7 = (c.due - today).num_days() {
                upcoming[(c.due - today).num_days() as usize - 1] += 1;
            }
            if c.weak() {
                weak.push((target, c));
            }
        }
        let studied = learning.history.get(&today);
        let done = studied.map_or(0, |h| h.answered);
        let correct = studied.map_or(0, |h| h.correct);
        let mut action = None;
        let (daily, forecast) = pair(ui, 157.);
        panel(ui, daily);
        panel(ui, forecast);
        let p = daily.min + vec2(20., 0.);
        icon(ui, Icon::Sun, p + vec2(11., 26.), 22., RED);
        text(ui, p + vec2(42., 26.), "Today", bold(19.), INK);
        let headline = if due > 0 {
            format!("{due} due now")
        } else if pool.is_empty() {
            "Build your first list".into()
        } else if new == pool.len() {
            "Start learning".into()
        } else {
            "All caught up".into()
        };
        fit(
            ui,
            rect(p + vec2(0., 49.), daily.width() - 198., 42.),
            &headline,
            title(26.),
            INK,
        );
        let label = if due > 0 {
            format!("Review {}", due.min(20))
        } else if pool.is_empty() {
            "My lists".into()
        } else if new > 0 {
            format!("Learn {introductions} new")
        } else {
            "Practice".into()
        };
        if button(
            ui,
            rect(daily.right_top() + vec2(-164., 48.), 144., 44.),
            &label,
            None,
            Primary,
        ) {
            if due == 0 && new == 0 {
                self.quiz = None;
                let page = if pool.is_empty() {
                    Page::Lists
                } else {
                    Page::Quiz
                };
                self.go(page);
                return;
            }
            action = Some(if due > 0 { Session::Due } else { Session::New });
        }
        let summary = if done > 0 {
            format!("{correct} of {done} correct today")
        } else {
            "No answers yet today".into()
        };
        let detail = if let Some(time) = later {
            format!("Next retry in {} min", (time - now.timestamp() + 59) / 60)
        } else {
            format!("{new} new cards")
        };
        line(ui, p + vec2(0., 108.), daily.right_top() + vec2(-20., 108.));
        fit(
            ui,
            rect(p + vec2(0., 111.), daily.width() - 40., 41.),
            &format!("{summary}    ·    {detail}"),
            font(15.),
            MUTED,
        );
        text(
            ui,
            forecast.min + vec2(20., 26.),
            "Upcoming reviews",
            bold(19.),
            INK,
        );
        ui.painter().text(
            forecast.right_top() + vec2(-20., 26.),
            egui::Align2::RIGHT_CENTER,
            "Next 7 days",
            font(14.),
            MUTED,
        );
        chart(
            ui,
            rect(forecast.min + vec2(12., 48.), forecast.width() - 24., 96.),
            today + Days::new(1),
            upcoming,
            RED,
        );

        ui.add_space(16.);
        let (skills, right) = pair(ui, 423.);
        action = action.or(exercises(
            ui,
            skills,
            &pool,
            learning,
            now,
            &mut self.sentence_tab,
        ));
        study_history(ui, right, learning, today);
        action = action.or(weak_areas(ui, right, &mut weak));
        if let Some(session) = action {
            let selected = select(&pool, learning, now, session);
            let name = match session {
                Session::Due => "Daily review",
                Session::New => "New cards",
                Session::Weak => "Weak areas",
                Session::Focus(skill) => skill.label(),
            };
            let quiz = Quiz::build(name.into(), &selected, &pool);
            self.begin(quiz);
            return;
        }
        if self.sentence_tab {
            ui.add_space(16.);
            let info = row(ui, 42.);
            fit(
                ui,
                info,
                "Pin examples on word pages or in View more sentences to keep them offline.",
                font(15.),
                MUTED,
            );
            for (index, pinned) in self.library.sentences.iter().enumerate() {
                let layout = self.sentence_links.layout(
                    ui,
                    &pinned.example.ja,
                    jp(18.),
                    (ui.available_width() - 260.).max(1.),
                    Some(&pinned.word),
                );
                let r = row(ui, (layout.size.y + 20.).max(64.));
                panel(ui, r);
                let area = rect(
                    r.left_center() + vec2(18., -layout.size.y / 2.),
                    (r.width() - 260.).max(1.),
                    layout.size.y,
                );
                self.sentence_links.paint_prompt(ui, &layout, area);
                if button(
                    ui,
                    rect(r.right_center() - vec2(225., 18.), 108., 36.),
                    "Practice",
                    Some(Icon::Quiz),
                    Outline,
                ) {
                    let selected: Vec<_> = pool
                        .iter()
                        .filter(|t| t.example.is_some_and(|e| e.ja == pinned.example.ja))
                        .collect();
                    let quiz = Quiz::build("Pinned sentence".into(), &selected, &pool);
                    self.begin(quiz);
                    return;
                }
                if button(
                    ui,
                    rect(r.right_center() - vec2(106., 18.), 92., 36.),
                    "Unpin",
                    None,
                    Outline,
                ) {
                    self.library.sentences.remove(index);
                    self.save();
                    return;
                }
                ui.add_space(8.);
            }
        }
    }
}

fn exercises(
    ui: &mut Ui,
    skills: Rect,
    pool: &[Target<'_>],
    learning: &Learning,
    now: DateTime<Local>,
    sentence_tab: &mut bool,
) -> Option<Session> {
    panel(ui, skills);
    let mut action = None;
    let p = skills.min + vec2(20., 0.);
    for (sentences, label, x, w) in [
        (false, "Words & kanji", 0., 112.),
        (true, "Sentences", 119., 92.),
    ] {
        let tab = rect(p + vec2(x, 6.), w, 46.);
        let response = hit(ui, tab);
        if response.clicked() {
            *sentence_tab = sentences;
        }
        let active = *sentence_tab == sentences;
        text(
            ui,
            tab.left_center(),
            label,
            bold(16.),
            hover_color(&response, if active { RED } else { MUTED }, RED),
        );
        if active {
            ui.painter()
                .rect_filled(rect(tab.left_bottom(), w - 8., 3.), 2, RED);
        }
    }
    let mastered = pool
        .iter()
        .filter(|t| t.progress(learning).is_some_and(Card::mastered))
        .count();
    ui.painter().text(
        skills.right_top() + vec2(-20., 28.),
        egui::Align2::RIGHT_CENTER,
        format!("{mastered} mastered"),
        bold(15.),
        GREEN,
    );
    let group = if *sentence_tab {
        Skill::SENTENCES
    } else {
        Skill::BASIC
    };
    for (i, skill) in group.into_iter().enumerate() {
        let area = rect(
            p + vec2(-12., 57. + 60. * i as f32),
            skills.width() - 16.,
            59.,
        );
        line(
            ui,
            area.min + vec2(12., 0.),
            area.right_top() - vec2(12., 0.),
        );
        let mut total = 0;
        let mut seen = 0;
        let mut solid = 0;
        let mut ready = 0;
        let mut attempts = 0;
        let mut correct = 0;
        for t in pool.iter().filter(|t| t.skill == skill) {
            total += 1;
            if let Some(card) = t.progress(learning) {
                seen += 1;
                attempts += card.counts.answered;
                correct += card.counts.correct;
                solid += usize::from(card.mastered());
                ready += usize::from(card.ready(now));
            }
        }
        if total > 0 {
            let response = hit(ui, area);
            ui.painter()
                .rect_filled(area, 9, hover_color(&response, Color32::TRANSPARENT, BG));
            if response.clicked() {
                action = Some(Session::Focus(skill));
            }
            response.on_hover_text(format!("{solid} mastered · Two consecutive successes and at least 21 days of stability\nPractice up to 10 cards, due first"));
        }
        let tile = Rect::from_center_size(area.left_center() + vec2(30., 0.), vec2(38., 38.));
        let (bg, fg) = if skill.is_sentence() {
            (rgb(227, 237, 248), rgb(48, 87, 137))
        } else if skill.is_kanji() {
            (rgb(228, 242, 236), GREEN)
        } else {
            (PALE, RED)
        };
        ui.painter().rect_filled(tile, 9, bg);
        if matches!(skill, Skill::Listening | Skill::SentenceListening) {
            icon(ui, Icon::Speaker, tile.center(), 21., fg);
        } else {
            center(
                ui,
                tile.center(),
                if skill.is_sentence() {
                    ["文", "語", "", "書", "組", "読"][i]
                } else {
                    ["語", "あ", "", "意", "音", "字"][i]
                },
                jp(21.),
                fg,
            );
        }
        let left = area.left_center() + vec2(64., 0.);
        text(ui, left - vec2(0., 10.), skill.label(), bold(16.), INK);
        let status = if total == 0 {
            "No matching words".into()
        } else if solid > 0 {
            format!("{seen} / {total} studied  ·  {solid} mastered")
        } else {
            format!("{seen} / {total} studied")
        };
        text(ui, left + vec2(0., 11.), &status, font(13.5), MUTED);
        if total > 0 {
            let label = if ready > 0 {
                format!("{ready} due")
            } else if attempts > 0 {
                format!("{:.0}% correct", 100. * correct as f64 / attempts as f64)
            } else {
                "Start".into()
            };
            ui.painter().text(
                area.right_center() - vec2(38., 0.),
                egui::Align2::RIGHT_CENTER,
                label,
                bold(14.),
                if ready > 0 { RED } else { MUTED },
            );
            icon(
                ui,
                Icon::Next,
                area.right_center() - vec2(17., 0.),
                16.,
                MUTED,
            );
        }
    }

    action
}

fn study_history(ui: &mut Ui, right: Rect, learning: &Learning, today: NaiveDate) {
    let history = rect(right.min, right.width(), 191.);
    panel(ui, history);
    text(
        ui,
        history.min + vec2(20., 26.),
        "Study history",
        bold(19.),
        INK,
    );
    let first = today - Days::new(6);
    let values = std::array::from_fn(|i| {
        learning
            .history
            .get(&(first + Days::new(i as u64)))
            .map_or(0, |h| h.answered as usize)
    });
    let week = values.iter().sum::<usize>();
    ui.painter().text(
        history.right_top() + vec2(-20., 26.),
        egui::Align2::RIGHT_CENTER,
        format!("{week} in 7 days"),
        font(14.),
        MUTED,
    );
    chart(
        ui,
        rect(history.min + vec2(12., 48.), history.width() - 24., 95.),
        first,
        values,
        GREEN,
    );
    let total: u64 = learning.history.values().map(|h| h.answered).sum();
    let hits: u64 = learning.history.values().map(|h| h.correct).sum();
    let accuracy = if total == 0 {
        "Start a quiz to record your progress".into()
    } else {
        format!(
            "{} study {}    ·    {:.0}% correct overall",
            learning.history.len(),
            if learning.history.len() == 1 {
                "day"
            } else {
                "days"
            },
            100. * hits as f64 / total as f64
        )
    };
    fit(
        ui,
        rect(history.min + vec2(20., 148.), history.width() - 40., 32.),
        &accuracy,
        font(14.),
        MUTED,
    );
}

fn weak_areas(ui: &mut Ui, right: Rect, weak: &mut [(&Target<'_>, &Card)]) -> Option<Session> {
    let trouble = rect(
        right.min + vec2(0., 207.),
        right.width(),
        right.height() - 207.,
    );
    panel(ui, trouble);
    let mut action = None;
    let p = trouble.min + vec2(20., 0.);
    text(ui, p + vec2(0., 28.), "Weak areas", bold(19.), INK);
    if weak.is_empty() {
        icon(
            ui,
            Icon::Check,
            trouble.center() - vec2(0., 12.),
            32.,
            GREEN,
        );
        center(
            ui,
            trouble.center() + vec2(0., 28.),
            "Missed cards will appear here.",
            font(15.),
            MUTED,
        );
    } else {
        if button(
            ui,
            rect(trouble.right_top() + vec2(-136., 11.), 118., 34.),
            "Practice",
            Some(Icon::Quiz),
            Outline,
        ) {
            action = Some(Session::Weak);
        }
        weak.sort_by_key(|(_, c)| {
            (
                c.due,
                std::cmp::Reverse(c.counts.answered.saturating_sub(c.counts.correct)),
            )
        });
        for (i, (t, c)) in weak.iter().take(3).enumerate() {
            let pos = p + vec2(0., 57. + i as f32 * 44.);
            line(ui, pos, pos + vec2(trouble.width() - 40., 0.));
            let w = (trouble.width() - 40.) * 0.32;
            let name = if t.example.is_some() {
                &t.word.term
            } else {
                t.name()
            };
            fit(ui, rect(pos, w - 4., 44.), name, jp(19.), INK);
            fit(
                ui,
                rect(pos + vec2(w, 0.), trouble.width() - w - 94., 44.),
                t.skill.label(),
                font(15.),
                MUTED,
            );
            ui.painter().text(
                pos + vec2(trouble.width() - 40., 22.),
                egui::Align2::RIGHT_CENTER,
                format!("{}/{}", c.counts.correct, c.counts.answered),
                bold(14.),
                RED,
            );
        }
        fit(
            ui,
            rect(p + vec2(0., 184.), trouble.width() - 40., 24.),
            "Get a card right twice in a row to clear it.",
            font(13.),
            MUTED,
        );
    }

    action
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_schedules_follow_saved_identities_and_retire_when_absent() {
        let now = Local::now();
        let dog = Word::new("犬", "いぬ", "Dog", "");
        let mut copy = dog.clone();
        copy.meanings[0] = "Puppy".into();
        let compound = Word::new("子犬", "こいぬ", "Puppy", "");
        let other = Word::new("犬", "けん", "Dog", "");
        let pool = Target::collect([&dog, &copy, &compound, &other].into_iter());
        assert_eq!(pool.iter().filter(|t| t.skill == Skill::Meaning).count(), 3);
        assert_eq!(
            pool.iter()
                .filter(|t| t.skill == Skill::Recognition && t.id == "犬")
                .count(),
            1
        );
        let mut learning = Learning::default();
        let earlier = now - chrono::Duration::minutes(15);
        learning
            .answer(Skill::Meaning, &pool[0].id, false, earlier)
            .unwrap();
        learning
            .answer(Skill::KanjiReading, "犬", false, earlier)
            .unwrap();
        learning
            .answer(Skill::Listening, &pool[0].id, true, now)
            .unwrap();
        let due = select(&pool, &learning, now, Session::Due);
        assert_eq!(due.len(), 2);
        assert_eq!(select(&pool, &learning, now, Session::Weak).len(), 2);
        assert!(
            select(&pool, &learning, now, Session::New)
                .iter()
                .all(|t| t.progress(&learning).is_none())
        );
        let second_list = Target::collect([&copy, &compound].into_iter());
        assert_eq!(select(&second_list, &learning, now, Session::Due).len(), 2);
        let remaining = Target::collect([&compound, &other].into_iter());
        let due = select(&remaining, &learning, now, Session::Due);
        assert_eq!(due.len(), 1);
        assert_eq!(due[0].skill, Skill::KanjiReading);
        assert_eq!(due[0].word.term, "子犬");
        assert!(select(&[], &learning, now, Session::Due).is_empty());
        assert_eq!(learning.history[&now.date_naive()].correct, 1);
    }
}

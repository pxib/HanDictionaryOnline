use super::*;
use crate::kanji::{character, kanji, radical_matches};

// Classical number order. The first character is the traditional form;
// common Japanese and positional variants share its index.
const RADICALS: [(&str, &str); 214] = [
    // 1 stroke
    ("一", "one"),
    ("丨", "line"),
    ("丶", "dot"),
    ("丿", "slash"),
    ("乙乚", "second"),
    ("亅", "hook"),
    // 2 strokes
    ("二", "two"),
    ("亠", "lid"),
    ("人亻", "person"),
    ("儿", "legs"),
    ("入", "enter"),
    ("八丷", "eight"),
    ("冂", "down box"),
    ("冖", "cover"),
    ("冫", "ice"),
    ("几", "table"),
    ("凵", "open box"),
    ("刀刂", "knife"),
    ("力", "power"),
    ("勹", "wrap"),
    ("匕", "spoon"),
    ("匚", "right-open box"),
    ("匸", "hiding enclosure"),
    ("十", "ten"),
    ("卜", "divination"),
    ("卩", "seal"),
    ("厂", "cliff"),
    ("厶", "private"),
    ("又", "again"),
    // 3 strokes
    ("口", "mouth"),
    ("囗", "enclosure"),
    ("土", "earth"),
    ("士", "scholar"),
    ("夂", "go"),
    ("夊", "go slowly"),
    ("夕", "evening"),
    ("大", "big"),
    ("女", "woman"),
    ("子", "child"),
    ("宀", "roof"),
    ("寸", "inch"),
    ("小⺌", "small"),
    ("尢", "lame"),
    ("尸", "corpse"),
    ("屮", "sprout"),
    ("山", "mountain"),
    ("巛川", "river"),
    ("工", "work"),
    ("己", "oneself"),
    ("巾", "cloth"),
    ("干", "dry"),
    ("幺", "short thread"),
    ("广", "dotted cliff"),
    ("廴", "long stride"),
    ("廾", "two hands"),
    ("弋", "shoot"),
    ("弓", "bow"),
    ("彐", "snout"),
    ("彡", "bristles"),
    ("彳", "step"),
    // 4 strokes
    ("心忄⺗", "heart"),
    ("戈", "halberd"),
    ("戶戸", "door"),
    ("手扌", "hand"),
    ("支", "branch"),
    ("攴攵", "tap"),
    ("文", "writing"),
    ("斗", "dipper"),
    ("斤", "axe"),
    ("方", "direction"),
    ("无旡", "not"),
    ("日", "sun"),
    ("曰", "say"),
    ("月", "moon"),
    ("木", "tree / wood"),
    ("欠", "lack"),
    ("止", "stop"),
    ("歹", "death"),
    ("殳", "weapon"),
    ("毋母", "do not"),
    ("比", "compare"),
    ("毛", "fur"),
    ("氏", "clan"),
    ("气", "steam"),
    ("水氵氺", "water"),
    ("火灬", "fire"),
    ("爪爫", "claw"),
    ("父", "father"),
    ("爻", "double x"),
    ("爿", "split wood"),
    ("片", "slice"),
    ("牙", "fang"),
    ("牛牜", "cow"),
    ("犬犭", "dog"),
    // 5 strokes
    ("玄", "profound"),
    ("玉王", "jade"),
    ("瓜", "melon"),
    ("瓦", "tile"),
    ("甘", "sweet"),
    ("生", "life"),
    ("用", "use"),
    ("田", "field"),
    ("疋", "bolt of cloth"),
    ("疒", "sickness"),
    ("癶", "dotted tent"),
    ("白", "white"),
    ("皮", "skin"),
    ("皿", "dish"),
    ("目", "eye"),
    ("矛", "spear"),
    ("矢", "arrow"),
    ("石", "stone"),
    ("示礻", "spirit"),
    ("禸", "tracks"),
    ("禾", "grain"),
    ("穴", "cave"),
    ("立", "stand"),
    // 6 strokes
    ("竹⺮", "bamboo"),
    ("米", "rice"),
    ("糸", "silk / thread"),
    ("缶", "jar"),
    ("网罒", "net"),
    ("羊", "sheep"),
    ("羽", "feather"),
    ("老耂", "old"),
    ("而", "and"),
    ("耒", "plow"),
    ("耳", "ear"),
    ("聿", "brush"),
    ("肉月", "meat"),
    ("臣", "minister"),
    ("自", "self"),
    ("至", "arrive"),
    ("臼", "mortar"),
    ("舌", "tongue"),
    ("舛", "oppose"),
    ("舟", "boat"),
    ("艮", "stopping"),
    ("色", "color"),
    ("艸艹", "grass"),
    ("虍", "tiger"),
    ("虫", "insect"),
    ("血", "blood"),
    ("行", "go"),
    ("衣衤", "clothes"),
    ("襾西", "west"),
    // 7 strokes
    ("見", "see"),
    ("角", "horn"),
    ("言", "speech"),
    ("谷", "valley"),
    ("豆", "bean"),
    ("豕", "pig"),
    ("豸", "badger"),
    ("貝", "shell"),
    ("赤", "red"),
    ("走", "run"),
    ("足", "foot"),
    ("身", "body"),
    ("車", "cart"),
    ("辛", "bitter"),
    ("辰", "morning"),
    ("辵辶", "walk"),
    ("邑阝", "city (right)"),
    ("酉", "wine"),
    ("釆", "distinguish"),
    ("里", "village"),
    // 8 strokes
    ("金", "metal / gold"),
    ("長", "long"),
    ("門", "gate"),
    ("阜阝", "mound (left)"),
    ("隶", "slave"),
    ("隹", "short-tailed bird"),
    ("雨", "rain"),
    ("靑青", "blue"),
    ("非", "wrong"),
    // 9 strokes
    ("面", "face"),
    ("革", "leather"),
    ("韋", "tanned leather"),
    ("韭", "leek"),
    ("音", "sound"),
    ("頁", "leaf / page"),
    ("風", "wind"),
    ("飛", "fly"),
    ("食", "eat / food"),
    ("首", "head"),
    ("香", "fragrant"),
    // 10 strokes
    ("馬", "horse"),
    ("骨", "bone"),
    ("高", "tall"),
    ("髟", "hair"),
    ("鬥", "fight"),
    ("鬯", "ritual wine"),
    ("鬲", "cauldron"),
    ("鬼", "ghost"),
    // 11 strokes
    ("魚", "fish"),
    ("鳥", "bird"),
    ("鹵", "salt"),
    ("鹿", "deer"),
    ("麥麦", "wheat"),
    ("麻", "hemp"),
    // 12 strokes
    ("黃黄", "yellow"),
    ("黍", "millet"),
    ("黑黒", "black"),
    ("黹", "embroidery"),
    // 13 strokes
    ("黽", "frog"),
    ("鼎", "tripod"),
    ("鼓", "drum"),
    ("鼠", "rat"),
    // 14 strokes
    ("鼻", "nose"),
    ("齊斉", "even"),
    // 15 strokes
    ("齒歯", "tooth"),
    // 16 strokes
    ("龍竜", "dragon"),
    ("龜亀", "turtle"),
    // 17 strokes
    ("龠", "flute"),
];
const STROKE_ENDS: [usize; 17] = [
    6, 29, 60, 94, 117, 146, 166, 175, 186, 194, 200, 204, 208, 210, 211, 213, 214,
];

#[derive(Default)]
pub(super) struct Browser {
    selected: usize,
    filter: String,
}

impl Browser {
    pub(super) fn show(&mut self, ui: &mut Ui) -> Option<char> {
        let area = ui.max_rect();
        let half = (area.width() - 28.) * 0.5;
        let mut left = ui.new_child(UiBuilder::new().max_rect(rect(area.min, half, area.height())));
        let mut right = ui.new_child(UiBuilder::new().max_rect(rect(
            area.min + vec2(half + 28., 0.),
            half,
            area.height(),
        )));
        let field = row(&mut left, 38.);
        let previous = self.selected;
        let field_width = if self.filter.is_empty() {
            field.width()
        } else {
            field.width() - 40.
        };
        let filter = edit(
            &mut left,
            rect(field.min, field_width, field.height()),
            "radical filter",
            &mut self.filter,
            "Filter by radical, meaning or number",
        );
        // Enter in the filter should never submit the dictionary draft.
        if filter.lost_focus() {
            ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Enter));
        }
        let mut changed = filter.changed();
        if !self.filter.is_empty()
            && button(
                &mut left,
                rect(field.right_top() - vec2(36., 0.), 36., 38.),
                "",
                Some(Icon::Close),
                Plain,
            )
        {
            self.filter.clear();
            changed = true;
        }
        left.add_space(8.);
        let mut scroll = ScrollArea::vertical()
            .id_salt("radical list")
            .auto_shrink([false, false]);
        if changed {
            self.filter.make_ascii_lowercase();
            scroll = scroll.vertical_scroll_offset(0.);
        }
        let found = scroll.show(&mut left, |ui| self.list(ui, changed)).inner;
        let x = area.center().x;
        line(ui, pos2(x, area.top()), pos2(x, area.bottom()));
        if found {
            self.matches(&mut right, previous != self.selected)
        } else {
            None
        }
    }

    fn list(&mut self, ui: &mut Ui, changed: bool) -> bool {
        let query = self.filter.trim();
        let number = query.parse::<usize>().ok();
        let width = (ui.available_width() - 12.) / 7.;
        let mut start = 0;
        let mut found = false;
        for (group, end) in STROKE_ENDS.into_iter().enumerate() {
            let mut col = 0usize;
            let mut r = Rect::NOTHING;
            for (i, &(forms, name)) in RADICALS.iter().enumerate().take(end).skip(start) {
                if !query.is_empty()
                    && number != Some(i + 1)
                    && !forms.contains(query)
                    && !name.contains(query)
                {
                    continue;
                }
                if col == 0 {
                    if changed && !found && !query.is_empty() {
                        self.selected = i;
                    }
                    found = true;
                    let head = row(ui, 29.);
                    if ui.is_rect_visible(head) {
                        let title = if group == 0 {
                            "1 stroke".into()
                        } else {
                            format!("{} strokes", group + 1)
                        };
                        text(
                            ui,
                            head.left_center() + vec2(2., 0.),
                            &title,
                            bold(14.),
                            MUTED,
                        );
                    }
                }
                if col.is_multiple_of(7) {
                    r = row(ui, 45.);
                }
                let cell = rect(r.min + vec2((col % 7) as f32 * width, 0.), width, 45.).shrink(2.);
                col += 1;
                if !ui.is_rect_visible(cell) {
                    continue;
                }
                let active = self.selected == i;
                let response = tile(ui, cell, i, active);
                if response.clicked() {
                    self.selected = i;
                }
                center(
                    ui,
                    cell.center() + vec2(0., 2.),
                    forms,
                    jp(match forms.chars().count() {
                        1 => 23.,
                        2 => 18.,
                        _ => 13.,
                    }),
                    if active { RED } else { INK },
                );
                response.on_hover_ui(|ui| {
                    ui.label(format!("{} · {name}", i + 1));
                });
            }
            start = end;
        }
        if !found {
            let empty = row(ui, 56.);
            center(ui, empty.center(), "No matching radicals", font(16.), MUTED);
        }
        found
    }

    fn matches(&self, ui: &mut Ui, changed: bool) -> Option<char> {
        let group = radical_matches(self.selected);
        let (forms, name) = RADICALS[self.selected];
        let head = row(ui, 38.);
        let end = text(ui, head.left_center(), forms, jp(26.), RED).right();
        text(
            ui,
            pos2(end + 12., head.center().y),
            &format!("{} · {name}", self.selected + 1),
            bold(18.),
            INK,
        );
        let hint = row(ui, 30.);
        text(
            ui,
            hint.left_center(),
            &format!("{} kanji by stroke count", group.len()),
            font(15.),
            MUTED,
        );
        ui.add_space(7.);
        let mut scroll = ScrollArea::vertical()
            .id_salt("kanji matches")
            .auto_shrink([false, false]);
        if changed {
            scroll = scroll.vertical_scroll_offset(0.);
        }
        let mut chosen = None;
        let width = (ui.available_width() - 12.) / 7.;
        scroll.show_rows(ui, 54., group.len().div_ceil(7), |ui, rows| {
            for i in rows {
                let r = row(ui, 54.);
                for (j, &entry) in group[i * 7..].iter().take(7).enumerate() {
                    let ch = character(entry);
                    let cell = rect(r.min + vec2(j as f32 * width, 0.), width, 54.).shrink(2.);
                    let response = tile(ui, cell, ch, false);
                    if response.clicked() {
                        chosen = Some(ch);
                    }
                    center(
                        ui,
                        cell.center() - vec2(0., 5.),
                        ch.encode_utf8(&mut [0; 4]),
                        jp(25.),
                        INK,
                    );
                    center(
                        ui,
                        cell.center() + vec2(0., 13.),
                        &entry[0].to_string(),
                        font(13.),
                        MUTED,
                    );
                    response.on_hover_ui(|ui| {
                        if let Some(k) = kanji(ch) {
                            ui.label(k.gloss());
                            ui.label(
                                k.readings()
                                    .map(String::as_str)
                                    .collect::<Vec<_>>()
                                    .join("、"),
                            );
                        }
                    });
                }
            }
        });
        chosen
    }
}

#[test]
fn radical_forms_follow_kangxi_order() {
    use unicode_normalization::UnicodeNormalization;
    for (i, (forms, _)) in RADICALS.iter().enumerate() {
        let radical = char::from_u32(0x2f00 + i as u32).unwrap();
        assert_eq!(forms.chars().next(), radical.nfkc().next());
    }
}

use super::*;

type Kana = (&'static str, &'static str, &'static str);
const GAP: Kana = ("", "", "");

#[rustfmt::skip]
const BASIC: [[Kana; 5]; 11] = [
    [("あ", "ア", "a"), ("い", "イ", "i"), ("う", "ウ", "u"), ("え", "エ", "e"), ("お", "オ", "o")],
    [("か", "カ", "ka"), ("き", "キ", "ki"), ("く", "ク", "ku"), ("け", "ケ", "ke"), ("こ", "コ", "ko")],
    [("さ", "サ", "sa"), ("し", "シ", "shi"), ("す", "ス", "su"), ("せ", "セ", "se"), ("そ", "ソ", "so")],
    [("た", "タ", "ta"), ("ち", "チ", "chi"), ("つ", "ツ", "tsu"), ("て", "テ", "te"), ("と", "ト", "to")],
    [("な", "ナ", "na"), ("に", "ニ", "ni"), ("ぬ", "ヌ", "nu"), ("ね", "ネ", "ne"), ("の", "ノ", "no")],
    [("は", "ハ", "ha"), ("ひ", "ヒ", "hi"), ("ふ", "フ", "fu"), ("へ", "ヘ", "he"), ("ほ", "ホ", "ho")],
    [("ま", "マ", "ma"), ("み", "ミ", "mi"), ("む", "ム", "mu"), ("め", "メ", "me"), ("も", "モ", "mo")],
    [("や", "ヤ", "ya"), GAP, ("ゆ", "ユ", "yu"), GAP, ("よ", "ヨ", "yo")],
    [("ら", "ラ", "ra"), ("り", "リ", "ri"), ("る", "ル", "ru"), ("れ", "レ", "re"), ("ろ", "ロ", "ro")],
    [("わ", "ワ", "wa"), GAP, GAP, GAP, ("を", "ヲ", "wo")],
    [("ん", "ン", "n"), GAP, GAP, GAP, GAP],
];

#[rustfmt::skip]
const VOICED: [[Kana; 5]; 11] = [
    [("が", "ガ", "ga"), ("ぎ", "ギ", "gi"), ("ぐ", "グ", "gu"), ("げ", "ゲ", "ge"), ("ご", "ゴ", "go")],
    [("ざ", "ザ", "za"), ("じ", "ジ", "ji"), ("ず", "ズ", "zu"), ("ぜ", "ゼ", "ze"), ("ぞ", "ゾ", "zo")],
    [("だ", "ダ", "da"), ("ぢ", "ヂ", "ji"), ("づ", "ヅ", "zu"), ("で", "デ", "de"), ("ど", "ド", "do")],
    [("ば", "バ", "ba"), ("び", "ビ", "bi"), ("ぶ", "ブ", "bu"), ("べ", "ベ", "be"), ("ぼ", "ボ", "bo")],
    [("ぱ", "パ", "pa"), ("ぴ", "ピ", "pi"), ("ぷ", "プ", "pu"), ("ぺ", "ペ", "pe"), ("ぽ", "ポ", "po")],
    [GAP, GAP, GAP, GAP, GAP],
    [("ぁ", "ァ", "a"), ("ぃ", "ィ", "i"), ("ぅ", "ゥ", "u"), ("ぇ", "ェ", "e"), ("ぉ", "ォ", "o")],
    [("ゃ", "ャ", "ya"), GAP, ("ゅ", "ュ", "yu"), GAP, ("ょ", "ョ", "yo")],
    [("っ", "ッ", "tsu"), ("ゎ", "ヮ", "wa"), ("ゕ", "ヵ", "ka"), ("ゖ", "ヶ", "ke"), GAP],
    [GAP, GAP, GAP, GAP, GAP],
    [GAP, GAP, ("ゔ", "ヴ", "vu"), GAP, ("ー", "ー", "long")],
];

#[rustfmt::skip]
const COMBINATIONS: [[Kana; 3]; 11] = [
    [("きゃ", "キャ", "kya"), ("きゅ", "キュ", "kyu"), ("きょ", "キョ", "kyo")],
    [("しゃ", "シャ", "sha"), ("しゅ", "シュ", "shu"), ("しょ", "ショ", "sho")],
    [("ちゃ", "チャ", "cha"), ("ちゅ", "チュ", "chu"), ("ちょ", "チョ", "cho")],
    [("にゃ", "ニャ", "nya"), ("にゅ", "ニュ", "nyu"), ("にょ", "ニョ", "nyo")],
    [("ひゃ", "ヒャ", "hya"), ("ひゅ", "ヒュ", "hyu"), ("ひょ", "ヒョ", "hyo")],
    [("みゃ", "ミャ", "mya"), ("みゅ", "ミュ", "myu"), ("みょ", "ミョ", "myo")],
    [("りゃ", "リャ", "rya"), ("りゅ", "リュ", "ryu"), ("りょ", "リョ", "ryo")],
    [("ぎゃ", "ギャ", "gya"), ("ぎゅ", "ギュ", "gyu"), ("ぎょ", "ギョ", "gyo")],
    [("じゃ", "ジャ", "ja"), ("じゅ", "ジュ", "ju"), ("じょ", "ジョ", "jo")],
    [("びゃ", "ビャ", "bya"), ("びゅ", "ビュ", "byu"), ("びょ", "ビョ", "byo")],
    [("ぴゃ", "ピャ", "pya"), ("ぴゅ", "ピュ", "pyu"), ("ぴょ", "ピョ", "pyo")],
];

pub(super) fn chart(
    ui: &mut Ui,
    katakana: bool,
    romaji: bool,
    rare: &mut bool,
) -> Option<&'static str> {
    let controls = row(ui, 36.);
    for (index, (value, label)) in [(false, "Common kana"), (true, "Rare kana")]
        .into_iter()
        .enumerate()
    {
        let r = rect(controls.min + vec2(index as f32 * 132., 0.), 126., 32.);
        if button(
            ui,
            r,
            label,
            None,
            if *rare == value { Primary } else { Outline },
        ) {
            *rare = value;
        }
    }
    if *rare {
        return rare_chart(ui, katakana, romaji);
    }
    let width = (ui.available_width() - 40.) / 13.;
    let headings = row(ui, 30.);
    let groups = [
        (0., "Basic"),
        (width * 5. + 14., "Voiced"),
        (width * 10. + 28., "Combinations"),
    ];
    for (x, label) in groups {
        text(
            ui,
            headings.left_center() + vec2(x + 3., 0.),
            label,
            bold(15.),
            MUTED,
        );
    }
    let mut chosen = None;
    let height = if romaji { 50. } else { 44. };
    ScrollArea::vertical()
        .id_salt("kana")
        .auto_shrink([false, false])
        .show_rows(ui, height, BASIC.len(), |ui, rows| {
            for i in rows {
                let r = row(ui, height);
                let columns = [
                    BASIC[i].as_slice(),
                    VOICED[i].as_slice(),
                    COMBINATIONS[i].as_slice(),
                ];
                for (group, ((x, _), entries)) in groups.into_iter().zip(columns).enumerate() {
                    let start = r.min + vec2(x, 0.);
                    if group == 1 && matches!(i, 5 | 9) {
                        text(
                            ui,
                            start + vec2(3., height - 16.),
                            if i == 5 {
                                "Small kana"
                            } else {
                                "Other sounds & marks"
                            },
                            bold(15.),
                            MUTED,
                        );
                        continue;
                    }
                    for (j, &(hira, kata, latin)) in entries.iter().enumerate() {
                        let glyph = if katakana { kata } else { hira };
                        if glyph.is_empty() {
                            continue;
                        }
                        let cell =
                            rect(start + vec2(j as f32 * width, 0.), width, height).shrink(2.);
                        let response = tile(ui, cell, glyph, false);
                        if response.clicked() {
                            chosen = Some(glyph);
                        }
                        match glyph {
                            "っ" | "ッ" => {
                                response
                                    .on_hover_text("Small tsu doubles the following consonant.");
                            }
                            "ー" => {
                                response.on_hover_text("Lengthens the preceding vowel.");
                            }
                            _ => {}
                        }
                        let size = if group == 2 {
                            ((width - 7.) / 2.).min(22.)
                        } else {
                            23.
                        };
                        center(
                            ui,
                            cell.center() + vec2(0., if romaji { -6. } else { 2. }),
                            glyph,
                            jp(size),
                            INK,
                        );
                        if romaji {
                            center(ui, cell.center() + vec2(0., 12.), latin, font(13.), MUTED);
                        }
                    }
                }
            }
        });
    chosen
}

// Glyph, conventional romanization, and usage shown on hover.
type RareKana = (&'static str, &'static str, &'static str);

const HISTORICAL_HIRAGANA: &[RareKana] = &[
    ("ゐ", "wi", "Historical hiragana wi"),
    ("ゑ", "we", "Historical hiragana we"),
    ("𛀁", "ye", "Archaic hiragana ye"),
    ("𛄟", "wu", "Archaic hiragana wu"),
    ("ゟ", "yori", "Historical hiragana ligature for より"),
];

const HISTORICAL_KATAKANA: &[RareKana] = &[
    ("ヰ", "wi", "Historical katakana wi"),
    ("ヱ", "we", "Historical katakana we"),
    ("𛀀", "e", "Archaic katakana e"),
    ("𛄠", "yi", "Archaic katakana yi"),
    ("𛄡", "ye", "Archaic katakana ye"),
    ("𛄢", "wu", "Archaic katakana wu"),
    ("ヿ", "koto", "Historical katakana ligature for コト"),
];

const VOICED_KATAKANA: &[RareKana] = &[
    ("ヷ", "va", "Voiced katakana wa"),
    ("ヸ", "vi", "Voiced katakana wi"),
    ("ヹ", "ve", "Voiced katakana we"),
    ("ヺ", "vo", "Voiced katakana wo"),
];

const SMALL_HIRAGANA: &[RareKana] = &[
    ("𛄲", "ko", "Small hiragana ko"),
    ("𛅐", "wi", "Small hiragana wi"),
    ("𛅑", "we", "Small hiragana we"),
    ("𛅒", "wo", "Small hiragana wo"),
];

const SMALL_KATAKANA: &[RareKana] = &[
    ("𛅕", "ko", "Small katakana ko"),
    ("𛅤", "wi", "Small katakana wi"),
    ("𛅥", "we", "Small katakana we"),
    ("𛅦", "wo", "Small katakana wo"),
    ("𛅧", "n", "Small katakana n"),
];

const AINU: &[RareKana] = &[
    ("ㇰ", "k", "Small ku"),
    ("ㇱ", "s", "Small shi"),
    ("ㇲ", "s", "Small su"),
    ("ㇳ", "t", "Small to"),
    ("ㇴ", "n", "Small nu"),
    ("ㇵ", "h", "Small ha"),
    ("ㇶ", "h", "Small hi"),
    ("ㇷ", "h", "Small hu"),
    ("ㇸ", "h", "Small he"),
    ("ㇹ", "h", "Small ho"),
    ("ㇺ", "m", "Small mu"),
    ("ㇻ", "r", "Small ra"),
    ("ㇼ", "r", "Small ri"),
    ("ㇽ", "r", "Small ru"),
    ("ㇾ", "r", "Small re"),
    ("ㇿ", "r", "Small ro"),
    ("ㇷ゚", "p", "Small hu with handakuten"),
];

const HIRAGANA_MARKS: &[RareKana] = &[
    ("ゝ", "", "Repeats the previous hiragana"),
    ("ゞ", "", "Repeats the previous hiragana with voicing"),
];

const KATAKANA_MARKS: &[RareKana] = &[
    ("ヽ", "", "Repeats the previous katakana"),
    ("ヾ", "", "Repeats the previous katakana with voicing"),
];

const SOUND_MARKS: &[RareKana] = &[
    ("゛", "", "Dakuten (voiced sound mark)"),
    ("゜", "", "Handakuten (semi-voiced sound mark)"),
];

fn rare_chart(ui: &mut Ui, katakana: bool, romaji: bool) -> Option<&'static str> {
    let groups = if katakana {
        [
            ("Historical kana", HISTORICAL_KATAKANA),
            ("Voiced wa-row", VOICED_KATAKANA),
            ("Ainu phonetic extensions", AINU),
            ("Additional small kana", SMALL_KATAKANA),
            ("Iteration marks", KATAKANA_MARKS),
            ("Sound marks", SOUND_MARKS),
        ]
        .as_slice()
    } else {
        [
            ("Historical kana", HISTORICAL_HIRAGANA),
            ("Additional small kana", SMALL_HIRAGANA),
            ("Iteration marks", HIRAGANA_MARKS),
            ("Sound marks", SOUND_MARKS),
        ]
        .as_slice()
    };
    let mut chosen = None;
    ScrollArea::vertical()
        .id_salt("rare kana")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let columns = 8;
            let width = (ui.available_width() - 10.) / columns as f32;
            let height = if romaji { 58. } else { 48. };
            for &(title, entries) in groups {
                let entries = ui.fonts_mut(|fonts| {
                    entries
                        .iter()
                        .copied()
                        .filter(|(glyph, _, _)| fonts.has_glyphs(&jp(25.), glyph))
                        .collect::<Vec<_>>()
                });
                if entries.is_empty() {
                    continue;
                }
                let heading = row(ui, 30.);
                text(
                    ui,
                    heading.left_center() + vec2(3., 0.),
                    title,
                    bold(15.),
                    MUTED,
                );
                for entries in entries.chunks(columns) {
                    let r = row(ui, height);
                    for (i, &(glyph, latin, description)) in entries.iter().enumerate() {
                        let cell =
                            rect(r.min + vec2(i as f32 * width, 0.), width, height).shrink(2.);
                        let code = glyph
                            .chars()
                            .map(|c| format!("U+{:04X}", c as u32))
                            .collect::<Vec<_>>()
                            .join(" ");
                        let response = tile(ui, cell, glyph, false)
                            .on_hover_text(format!("{description}\n{code}"));
                        if response.clicked() {
                            chosen = Some(glyph);
                        }
                        let show_reading = romaji && !latin.is_empty();
                        center(
                            ui,
                            cell.center() + vec2(0., if show_reading { -8. } else { 0. }),
                            glyph,
                            jp(25.),
                            INK,
                        );
                        if show_reading {
                            center(ui, cell.center() + vec2(0., 14.), latin, font(13.), MUTED);
                        }
                    }
                }
            }
        });
    chosen
}

#[test]
fn kana_pairs_and_counts() {
    use wana_kana::ConvertJapanese;
    for (group, count) in [
        (BASIC.as_flattened(), 46),
        (VOICED.as_flattened(), 39),
        (COMBINATIONS.as_flattened(), 33),
    ] {
        let mut found = std::collections::HashSet::new();
        for &(hira, kata, latin) in group {
            if hira.is_empty() {
                continue;
            }
            assert!(found.insert(hira));
            assert!(!latin.is_empty());
            assert_eq!(hira.to_katakana(), kata);
        }
        assert_eq!(found.len(), count);
    }
}

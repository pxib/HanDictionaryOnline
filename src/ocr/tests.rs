use super::*;
#[test]
fn smart_wraps_and_paragraphs() {
    // Ink positions and the two mid-sentence wraps from the dark screenshot.
    let reading = Reading::new(
        "行っていた。突然、彼女は、祓い清めた。".chars().collect(),
        &[
            Line {
                band: 68..97,
                along: 47..1283,
                end: 7,
            },
            Line {
                band: 120..149,
                along: 47..1296,
                end: 11,
            },
            Line {
                band: 172..201,
                along: 47..933,
                end: 19,
            },
        ],
    );
    assert_eq!(
        reading.format(LineBreaks::Smart),
        "行っていた。突然、彼女は、祓い清めた。"
    );
    assert_eq!(
        reading.format(LineBreaks::Preserve),
        "行っていた。突\n然、彼女\nは、祓い清めた。"
    );

    let mut paragraphs = Reading::new(
        "空を見上げた。次の朝".chars().collect(),
        &[
            Line {
                band: 0..30,
                along: 0..200,
                end: 7,
            },
            Line {
                band: 45..75,
                along: 0..90,
                end: 10,
            },
        ],
    );
    assert_eq!(
        paragraphs.format(LineBreaks::Smart),
        "空を見上げた。\n次の朝"
    );
    paragraphs.edit("夜空を見上げた。\n次の朝");
    assert_eq!(
        paragraphs.format(LineBreaks::Remove),
        "夜空を見上げた。次の朝"
    );
    assert_eq!(
        paragraphs.format(LineBreaks::Preserve),
        "夜空を見上げた。\n次の朝"
    );
}

#[test]
fn paragraph_placement_in_either_direction() {
    for (first, second, along, keep) in [
        (0..30, 50..80, 0..300, false),
        (50..80, 0..30, 0..300, false),
        (0..30, 50..80, 30..300, true),
        (0..30, 85..115, 0..300, true),
        (85..115, 0..30, 0..300, true),
        (0..30, 50..80, 0..400, true),
    ] {
        let reading = Reading::new(
            vec!['突', '然'],
            &[
                Line {
                    band: first,
                    along: 0..300,
                    end: 1,
                },
                Line {
                    band: second,
                    along,
                    end: 2,
                },
            ],
        );
        assert_eq!(
            reading.format(LineBreaks::Smart),
            if keep { "突\n然" } else { "突然" }
        );
    }
}

#[test]
fn print_layouts() {
    for (png, expected) in [
        (
            &include_bytes!("../../assets/ocr-horizontal.png")[..],
            "猫が魚を食べました。\n明日は学校へ行く",
        ),
        (
            &include_bytes!("../../assets/ocr-vertical.png")[..],
            "東京駅\n新幹線",
        ),
        (
            &include_bytes!("../../assets/ocr-mincho.png")[..],
            "第3838回\n目と日、日と目\n2026年12月30日",
        ),
    ] {
        let gray = image::load_from_memory(png).unwrap().to_luma8();
        let reading = recognize(&gray, Direction::Auto, 500).unwrap();
        assert_eq!(reading.format(LineBreaks::Preserve), expected);
        assert_eq!(
            reading.format(LineBreaks::Remove),
            expected.replace('\n', "")
        );
        assert_eq!(recognize(&gray, Direction::Auto, 2), Err(LARGE));
    }
}

#[test]
fn small_print_on_light_and_dark_backgrounds() {
    for png in [
        &include_bytes!("../../assets/ocr-small-12.png")[..],
        &include_bytes!("../../assets/ocr-small-16.png")[..],
    ] {
        let mut gray = image::load_from_memory(png).unwrap().to_luma8();
        for _ in 0..2 {
            let reading = recognize(&gray, Direction::Auto, 500).unwrap();
            assert_eq!(
                reading.format(LineBreaks::Preserve),
                "日本語の辞書\n東京駅から電車に乗る。\n第123回\nニュースを読む\nNHKとABC"
            );
            imageops::invert(&mut gray);
        }
    }
}

#[test]
fn line_gaps_outweigh_page_shape() {
    let bands = [0..14, 24..38, 48..62, 72..86];
    let solid = 0..56;
    let single = std::slice::from_ref(&solid);
    assert!(!vertical_layout(&bands, single, 56, 86));
    assert!(vertical_layout(single, &bands, 86, 56));
    // The same gaps between individual characters of one line.
    assert!(vertical_layout(&bands, single, 14, 86));
    assert!(!vertical_layout(single, &bands, 86, 14));
}

#[test]
fn touching_projections_in_both_directions() {
    // No empty column, but the ink on either side of column 8 lies
    // on different rows. The narrower first part is off centre.
    let mask = GrayImage::from_fn(18, 15, |x, y| {
        image::Luma([if (x < 8) == (y < 7) { 255 } else { 0 }])
    });
    let profile: Vec<_> = (0..18).map(|i| if i < 8 { 7 } else { 8 }).collect();
    for (image, vertical) in [(&mask, false), (&imageops::rotate90(&mask), true)] {
        assert_eq!(
            split_runs(&profile, &(0..15), vertical, image).unwrap(),
            [0..8, 8..18]
        );
    }
}

#[test]
fn references_keep_their_own_baseline() {
    let mut gray = image::load_from_memory(include_bytes!("../../assets/ocr-references.png"))
        .unwrap()
        .to_luma8();
    let expected = "ついている[14]と書いてある。\n日本語[注釈2]の辞書\n電車は[3]時速90km/h\n【交通】AIとJR";
    let count = expected.replace('\n', "").chars().count();
    for _ in 0..2 {
        let result = recognize(&gray, Direction::Auto, count).unwrap();
        assert_eq!(result.format(LineBreaks::Preserve), expected);
        assert_eq!(recognize(&gray, Direction::Auto, count - 1), Err(LARGE));
        imageops::invert(&mut gray);
    }
}

#[test]
fn separate_lines_with_descenders_and_raised_text() {
    let mut profile = vec![1; 71];
    profile[32..41].fill(0);
    assert_eq!(bands(&profile), [0..32, 41..71]);
    profile[2..5].fill(0);
    assert_eq!(bands(&profile), [0..32, 41..71]);
}

#[test]
fn mixed_latin_letter_heights() {
    let mut cells: Vec<_> = "EXpreSS、Al"
        .chars()
        .zip([12, 9, 12, 9, 9, 9, 9, 4, 12, 12])
        .enumerate()
        .map(|(i, (ch, height))| Cell {
            ch,
            along: i * 10..i * 10 + 8,
            across: 12 - height..12,
        })
        .collect();
    latin_case(&mut cells);
    assert_eq!(
        cells.iter().map(|c| c.ch).collect::<String>(),
        "Express、AI"
    );
}

#[test]
fn tall_mixed_print() {
    let mut gray = image::load_from_memory(include_bytes!("../../assets/ocr-mixed.png"))
        .unwrap()
        .to_luma8();
    let expected = [
        "東京駅からJRに乗る。",
        "路線バスで市中心部へ",
        "「チケット」と「カード」",
        "外部の組織と協力する",
        "小さいジャムとスープ",
        "ワインとアイスを買う",
        "税率は9.9％です。",
        "ネットワークを調べる",
        "ニュースを読む",
        "「テスト」を始めます。",
        "チョコレートとケーキ",
    ]
    .join("\n");
    for direction in [Direction::Auto, Direction::Horizontal] {
        let result = recognize(&gray, direction, 500).unwrap();
        assert_eq!(result.format(LineBreaks::Preserve), expected);
        imageops::invert(&mut gray);
    }
}

#[test]
fn similar_characters_in_context() {
    let mut chars: Vec<_> =
        "卜マト、二ュース、ス一プ、ー人、7o代、第二ラウンド、出口ゲート、力一ド、メ一力一、亅R"
            .chars()
            .collect();
    resolve_script(&mut chars);
    assert_eq!(
        chars.into_iter().collect::<String>(),
        "トマト、ニュース、スープ、一人、70代、第二ラウンド、出口ゲート、カード、メーカー、JR"
    );
}

#[test]
fn blank_images() {
    for value in [0, 127, 255] {
        assert_eq!(
            recognize(
                &GrayImage::from_pixel(40, 40, image::Luma([value])),
                Direction::Auto,
                500
            ),
            Err(EMPTY)
        );
    }
}

#[test]
#[ignore = "generate with tools/train_ocr.py --fixtures"]
fn benchmark() {
    let folder = std::path::Path::new("target/ocr-validation");
    let mut hits = 0;
    let mut count = 0;
    let mut elapsed = std::time::Duration::ZERO;
    for line in std::fs::read_to_string(folder.join("lines.tsv"))
        .unwrap()
        .lines()
    {
        let (file, expected) = line.split_once('\t').unwrap();
        let gray = image::open(folder.join(file)).unwrap().to_luma8();
        let start = std::time::Instant::now();
        let result = recognize(&gray, Direction::Auto, 500)
            .unwrap_or_default()
            .format(LineBreaks::Preserve)
            .replace('\n', "|");
        elapsed += start.elapsed();
        count += 1;
        if result == expected {
            hits += 1
        } else {
            println!("{file} {expected} -> {result}")
        }
    }
    println!("{hits}/{count} exact, mean {:?}", elapsed / count);
}

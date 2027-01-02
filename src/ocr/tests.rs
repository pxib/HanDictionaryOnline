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
        .map(|(i, (ch, height))| Cell::synthetic(i * 10..i * 10 + 8, 12 - height..12, ch))
        .collect();
    latin_case(&mut cells, 16);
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

fn edit_distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut cur = vec![0usize; b.len() + 1];
    for (i, &ca) in a.iter().enumerate() {
        cur[0] = i + 1;
        for (j, &cb) in b.iter().enumerate() {
            let cost = usize::from(ca != cb);
            cur[j + 1] = (prev[j + 1] + 1).min(cur[j] + 1).min(prev[j] + cost);
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[b.len()]
}

#[test]
#[ignore = "evaluate OCR against local target/wiki-ocr and target/wiki-holdout"]
fn benchmark_wikipedia() {
    #[derive(serde::Deserialize)]
    struct Item {
        file: String,
        title: String,
        text: String,
        rows: usize,
    }
    let strip = |s: &str| s.chars().filter(|c| !c.is_whitespace()).collect::<String>();
    let mut grand_chars = 0usize;
    let mut grand_edits = 0usize;
    let mut grand_exact = 0usize;
    let mut grand_lines = 0usize;
    let mut grand_rows = 0usize;
    let mut worst = Vec::new();
    for dir in ["target/wiki-ocr", "target/wiki-holdout"] {
        let folder = std::path::Path::new(dir);
        let manifest: Vec<Item> =
            serde_json::from_str(&std::fs::read_to_string(folder.join("manifest.json")).unwrap())
                .unwrap();
        let (mut chars, mut edits, mut exact, mut line_hits) = (0usize, 0usize, 0usize, 0usize);
        for item in &manifest {
            let rgb = image::open(folder.join(&item.file)).unwrap().to_rgb8();
            let gray = grayscale_from_rgb(&rgb);
            let reading = recognize(&gray, Direction::Auto, 500).unwrap_or_default();
            let preserved = reading.format(LineBreaks::Preserve);
            let detected_lines = if preserved.is_empty() {
                0
            } else {
                preserved.lines().count()
            };
            let expected = strip(&item.text);
            let actual = strip(&preserved);
            let dist = edit_distance(&expected, &actual);
            chars += expected.chars().count();
            edits += dist;
            if dist == 0 {
                exact += 1;
            }
            if detected_lines == item.rows {
                line_hits += 1;
            }
            if dist > 0 {
                worst.push((
                    dist,
                    format!("{dir}/{}", item.file),
                    item.title.clone(),
                    expected.chars().count(),
                    item.rows,
                    detected_lines,
                    expected,
                    actual,
                ));
            }
        }
        println!(
            "{dir}: rows={} chars={chars} edits={edits} cer={:.3}% exact={exact}/{} lines={line_hits}/{}",
            manifest.len(),
            100.0 * edits as f64 / chars.max(1) as f64,
            manifest.len(),
            manifest.len(),
        );
        grand_chars += chars;
        grand_edits += edits;
        grand_exact += exact;
        grand_lines += line_hits;
        grand_rows += manifest.len();
    }
    println!(
        "TOTAL: rows={grand_rows} chars={grand_chars} edits={grand_edits} cer={:.3}% exact={grand_exact}/{grand_rows} lines={grand_lines}/{grand_rows}",
        100.0 * grand_edits as f64 / grand_chars.max(1) as f64,
    );
    let show_diff = std::env::var_os("OCR_DIFF").is_some();
    worst.sort_by_key(|row| std::cmp::Reverse(row.0));
    for (dist, path, title, len, rows, det, expected, actual) in
        worst.into_iter().take(if show_diff { 15 } else { 12 })
    {
        println!(
            "  {dist:3} edits ({:5.2}%)  {path} [{title}] lines {det}/{rows} len={len}",
            100.0 * dist as f64 / len.max(1) as f64
        );
        if show_diff {
            println!("    EXP: {expected}");
            println!("    ACT: {actual}");
        }
    }
}

#[test]
fn chromatic_grayscale_boosts_colored_links_and_preserves_monochrome() {
    let mut rgb = image::RgbImage::from_pixel(10, 4, image::Rgb([255, 255, 255]));
    rgb.put_pixel(1, 1, image::Rgb([0x33, 0x66, 0xcc])); // Wikipedia blue link (luma 101)
    rgb.put_pixel(2, 1, image::Rgb([0xba, 0x00, 0x00])); // Wikipedia red link (luma 56)
    rgb.put_pixel(3, 1, image::Rgb([120, 120, 120])); // Monochrome gray
    rgb.put_pixel(4, 1, image::Rgb([255, 190, 140])); // Pale ClearType fringe (luma > 165)
    let gray = grayscale_from_rgb(&rgb);
    let fringe_luma = ((77 * 255u32 + 150 * 190 + 29 * 140) / 256) as u8;
    assert_eq!(gray.get_pixel(0, 0)[0], 255);
    assert!(gray.get_pixel(1, 1)[0] < 101); // Boosted darker than standard luma
    assert!(gray.get_pixel(2, 1)[0] < 56); // Boosted darker than standard luma
    assert_eq!(gray.get_pixel(3, 1)[0], 120); // Unchanged monochrome
    assert_eq!(gray.get_pixel(4, 1)[0], fringe_luma); // Fringe untouched
}

#[test]
fn adaptive_foreground_handles_gradient_background() {
    let img = GrayImage::from_fn(200, 80, |x, y| {
        let bg = 170 + (x * 85 / 199) as u8;
        let is_ink = (25..55).contains(&y) && (10..20).contains(&(x % 40));
        image::Luma([if is_ink { bg.saturating_sub(80) } else { bg }])
    });
    let mask = foreground(&img).unwrap();
    // Both left (shaded bg=170) and right (bright bg=255) ink should be strong,
    // and background pixels should stay close to zero.
    assert!(mask.get_pixel(15, 40)[0] >= EDGE);
    assert!(mask.get_pixel(175, 40)[0] >= EDGE);
    assert!(mask.get_pixel(15, 10)[0] < EDGE / 3);
    assert!(mask.get_pixel(185, 10)[0] < EDGE / 3);
    assert!(mask.get_pixel(5, 10)[0] < EDGE / 2);
}

#[test]
fn sidebar_box_does_not_fuse_adjacent_lines() {
    let mut mask = GrayImage::from_pixel(200, 100, image::Luma([0]));
    // Three horizontal text lines: y in [10..26], [36..52], [62..78].
    for y in (10..26).chain(36..52).chain(62..78) {
        for x in 10..150 {
            if (x / 6) % 2 == 0 {
                mask.put_pixel(x, y, image::Luma([225]));
            }
        }
    }
    // Right-edge thumbnail border bridging lines 2 and 3.
    for y in 36..80 {
        for x in 190..200 {
            mask.put_pixel(x, y, image::Luma([225]));
        }
    }
    let rows: Vec<usize> = (0..100)
        .map(|y| (0..200).filter(|&x| mask.get_pixel(x, y)[0] >= EDGE).count())
        .collect();
    let fused = bands(&rows);
    assert_eq!(fused.len(), 2);
    let split = split_merged_bands(&mut mask, fused, false);
    assert_eq!(split.len(), 3);
    assert!(split[1].end <= 53 && split[2].start >= 61);
    assert!(mask.get_pixel(195, 57)[0] < EDGE);
}

#[test]
fn vocab_rescoring_resolves_low_margin_kanji() {
    let mut cells = vec![
        Cell::synthetic(0..10, 0..10, '現'),
        Cell {
            along: 10..20,
            across: 0..10,
            ch: '弋',
            margin: 0.8,
            top: [('弋', 5.0), ('代', 4.2), ('式', 2.0)],
        },
    ];
    rescore_with_vocab(&mut cells);
    assert_eq!(cells.iter().map(|c| c.ch).collect::<String>(), "現代");
    // High-margin cells must never be overridden.
    let mut confident = vec![
        Cell::synthetic(0..10, 0..10, '現'),
        Cell {
            along: 10..20,
            across: 0..10,
            ch: '弋',
            margin: 4.5,
            top: [('弋', 9.0), ('代', 4.5), ('式', 2.0)],
        },
    ];
    rescore_with_vocab(&mut confident);
    assert_eq!(confident[1].ch, '弋');
}

#[test]
fn deskew_separates_slanted_strokes() {
    // Two parallel forward-leaning italic bars whose horizontal projections
    // overlap when upright (slope 0.22 over height 30 shifts top right by ~6.6px).
    let mask = GrayImage::from_fn(40, 30, |x, y| {
        let shift = (14.5 - y as f32) * 0.22;
        let left = (x as f32 - (12.0 + shift)).abs() <= 1.2;
        let right = (x as f32 - (19.0 + shift)).abs() <= 1.2;
        image::Luma([if left || right { 225 } else { 0 }])
    });
    let upright_prof: Vec<usize> = (0..40)
        .map(|x| (0..30).filter(|&y| mask.get_pixel(x, y)[0] >= EDGE).count())
        .collect();
    assert_eq!(runs(&upright_prof).len(), 1);
    let deskewed = deskew_crop(&mask, 0..40, 0..30, 0.22);
    let dw = deskewed.width() as usize;
    let deskew_prof: Vec<usize> = (0..dw)
        .map(|x| {
            (0..30)
                .filter(|&y| deskewed.get_pixel(x as u32, y)[0] >= EDGE)
                .count()
        })
        .collect();
    assert_eq!(runs(&deskew_prof).len(), 2);
}

#[test]
fn latin_classifier_recognizes_latin_and_rejects_kanji() {
    assert_eq!(LATIN.labels[0], '\0');
    // Real cropped 'I' / 'A' proportions (2px stroke, narrow capital width)
    // and verify LATIN rejects a dense kanji ('田').
    let h_img = GrayImage::from_fn(24, 24, |x, y| {
        let left = (6..=7).contains(&x) && (3..=20).contains(&y);
        let right = (16..=17).contains(&x) && (3..=20).contains(&y);
        let mid = (6..=17).contains(&x) && (11..=12).contains(&y);
        image::Luma([if left || right || mid { 225 } else { 0 }])
    });
    let pred_h = classify_latin(&h_img, 6..18, 3..21);
    assert_eq!(pred_h.ch, 'H');
    assert!(pred_h.score > pred_h.reject_score + 1.0);

    // Draw a dense grid-like kanji approximation ('田') and verify it is rejected.
    let grid = GrayImage::from_fn(24, 24, |x, y| {
        let outer = ((4..=20).contains(&x) && ((4..=5).contains(&y) || (19..=20).contains(&y)))
            || ((4..=20).contains(&y) && ((4..=5).contains(&x) || (19..=20).contains(&x)));
        let inner = ((4..=20).contains(&x) && (11..=12).contains(&y))
            || ((4..=20).contains(&y) && (11..=12).contains(&x));
        image::Luma([if outer || inner { 235 } else { 0 }])
    });
    let pred_jp = classify_latin(&grid, 4..21, 4..21);
    assert_eq!(pred_jp.ch, '\0');
}

#[test]
fn uniform_page_with_dark_corner_stays_global_otsu() {
    // Uniform white page with black text and a small dark corner thumbnail.
    // The thumbnail occupies <10% of tiles (p90 - p10 == 0), so global Otsu
    // must be used and a pale gray border (203) next to the thumbnail must
    // stay well below EDGE.
    let img = GrayImage::from_fn(320, 96, |x, y| {
        if x >= 300 && y >= 50 {
            image::Luma([40])
        } else if x == 296 && y >= 48 {
            image::Luma([203])
        } else if (20..240).contains(&x) && (20..36).contains(&y) && (x / 10) % 2 == 0 {
            image::Luma([50])
        } else {
            image::Luma([255])
        }
    });
    let mask = foreground(&img).unwrap();
    assert!(mask.get_pixel(25, 25)[0] >= EDGE);
    assert!(mask.get_pixel(296, 70)[0] < EDGE / 2);
}

#[test]
fn shape_cost_accepts_ascii_latin_punctuation() {
    for (ch, w, h) in [
        ('"', 0.35, 0.32),
        ('\'', 0.18, 0.32),
        ('(', 0.30, 0.95),
        (')', 0.30, 0.95),
        ('.', 0.18, 0.22),
        (',', 0.18, 0.22),
    ] {
        assert!(shape_cost(ch, w, h) < 0.15, "high shape_cost for {ch:?}");
    }
}

#[test]
fn latin_case_lowercases_all_x_height_words() {
    let make = |text: &str, heights: &[usize]| -> Vec<Cell> {
        text.chars()
            .zip(heights.iter().copied())
            .enumerate()
            .map(|(i, (ch, h))| Cell::synthetic(i * 10..i * 10 + 8, 16 - h..16, ch))
            .collect()
    };
    let mut ocean = make("OCean", &[9, 9, 9, 9, 9]);
    latin_case(&mut ocean, 16);
    assert_eq!(ocean.iter().map(|c| c.ch).collect::<String>(), "ocean");

    let mut sea = make("Sea", &[9, 9, 9]);
    latin_case(&mut sea, 16);
    assert_eq!(sea.iter().map(|c| c.ch).collect::<String>(), "sea");

    let mut title = make("Ocean", &[13, 9, 9, 9, 9]);
    latin_case(&mut title, 16);
    assert_eq!(title.iter().map(|c| c.ch).collect::<String>(), "Ocean");

    let mut acronym = make("OK", &[12, 12]);
    latin_case(&mut acronym, 16);
    assert_eq!(acronym.iter().map(|c| c.ch).collect::<String>(), "OK");
}

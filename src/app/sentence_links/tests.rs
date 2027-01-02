use super::*;

#[test]
#[ignore = "report paired surface-kana accuracy with reference.bin"]
fn benchmark_surface_readings() {
    assert!(crate::reference::available());
    let (mut n, mut old, mut new, mut linked) = (0, 0, 0, 0);
    for line in include_str!("../../../tools/reading-challenge.tsv")
        .lines()
        .filter(|l| !l.starts_with('#'))
    {
        let fields: Vec<_> = line.split('\t').collect();
        let [surface, expected, sentence] = fields[..] else {
            panic!("{line}")
        };
        let (before, after) = sentence.split_once(surface).unwrap();
        let start = before.chars().count();
        let range = start..start + surface.chars().count();
        n += 1;
        let tokens = crate::morphology::analyze(sentence);
        let words = crate::reference::sentence_words(sentence, &tokens);
        let Some((_, mut word)) = words.into_iter().find(|(span, _)| *span == range) else {
            println!("unlinked {sentence}");
            continue;
        };
        linked += 1;
        let read = |w: &Word| surface_reading(surface, &sentence_ruby(surface, w));
        let previous = read(&word);
        let advice = crate::reference::readings::rank(&mut word, surface, before, after);
        let actual = read(&word);
        old += usize::from(previous == expected);
        new += usize::from(actual == expected);
        println!(
            "{sentence} {expected} {previous} -> {actual} {:?}",
            advice.and_then(|a| a.support)
        );
    }
    println!("surface kana {linked}/{n} linked, {old} -> {new}");
}

#[test]
fn changing_a_reading_updates_the_link_and_lemma_for_this_occurrence() {
    if !crate::reference::available() {
        return;
    }
    let s = "研究も行った。学校に行った。";
    let mut links = SentenceLinks::default();
    links.cache.insert(s.into(), analyze(s));
    let i = links
        .words(s)
        .unwrap()
        .iter()
        .position(|w| w.word.term == "行う")
        .unwrap();
    let original = links.romaji(s);
    assert!(original.contains("okonatta"));
    links.choose_reading(s, i, 0);
    let entry = &links.words(s).unwrap()[i];
    assert_eq!(entry.reading, "いった");
    assert_eq!(entry.word.term, "行く");
    assert_eq!(entry.ruby[0].1, "い");
    assert_eq!(
        links
            .tokens(s)
            .iter()
            .find(|t| t.range.start == entry.range.start)
            .unwrap()
            .lemma,
        "行く"
    );
    assert_eq!(links.romaji(s).matches("itta").count(), 2);
    links.choose_reading(s, i, 0);
    assert_eq!(links.romaji(s), original);
}

#[test]
fn calendar_dates_and_durations() {
    if !crate::reference::available() {
        return;
    }
    let sentence = "明日は一日休みだが、来月の一日は仕事がある。";
    let words = lookup(sentence);
    let mut failures = vec![];
    let roman = sentence_romaji(sentence, &words);
    if roman != "ashita wa ichinichi yasumi daga, raigetsu no tsuitachi wa shigoto ga aru." {
        failures.push(roman);
    }
    for (s, expected) in [
        (sentence, vec!["いちにち", "ついたち"]),
        ("今月の一日に会おう。", vec!["ついたち"]),
        ("五月の一日は祝日だ。", vec!["ついたち"]),
        ("来月の1日は仕事だ。", vec!["ついたち"]),
        ("４月１日に始まる。", vec!["ついたち"]),
        ("一日休んだ。", vec!["いちにち"]),
        ("来月一日だけ休む。", vec!["いちにち"]),
        ("来月の一日だけ休む。", vec!["ついたち"]),
        ("今月の一日分の給料。", vec!["いちにち"]),
        ("来月の十一日は休みだ。", vec![]),
    ] {
        let words = lookup(s);
        let chars: Vec<_> = s.chars().collect();
        let actual: Vec<_> = words
            .iter()
            .filter_map(|w| {
                let surface: String = chars[w.range.clone()].iter().collect();
                matches!(surface.as_str(), "一日" | "1日" | "１日")
                    .then_some(w.reading.as_str())
            })
            .collect();
        if actual != expected {
            failures.push(format!(
                "{s} {actual:?} != {expected:?} ({})",
                sentence_romaji(s, &words)
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn action_and_motion_agree_across_views() {
    let mut failures = vec![];
    for (s, lemma, reading) in [
        ("研究も行った。", "行う", "おこなった"),
        ("実験も行った。", "行う", "おこなった"),
        ("調査は行った。", "行う", "おこなった"),
        ("検査も行っている。", "行う", "おこなって"),
        ("調査を実際に行った。", "行う", "おこなった"),
        ("調査を現地で行った。", "行う", "おこなった"),
        ("学校へ電車で行った。", "行く", "いった"),
        ("試験を定期的に行った。", "行う", "おこなった"),
        ("研究も毎年行った。", "行う", "おこなった"),
        ("研究所にも行った。", "行く", "いった"),
        ("研究に行った。", "行く", "いった"),
        ("彼も行った。", "行く", "いった"),
        ("昨日も行った。", "行く", "いった"),
        ("初めて行った。", "行く", "いった"),
        ("旅行も行った。", "行く", "いった"),
        ("この道を行った。", "行く", "いった"),
        ("学校へも行った。", "行く", "いった"),
        ("研究を終えて、学校に行った。", "行く", "いった"),
    ] {
        let result = analyze(s);
        let start = s.split_once("行っ").unwrap().0.chars().count();
        let token = result.tokens.iter().find(|t| t.range.start == start);
        let word = result.words.iter().find(|w| w.range.start == start);
        if !token.is_some_and(|t| t.lemma == lemma)
            || (crate::reference::available()
                && !word.is_some_and(|w| w.word.term == lemma && w.reading == reading))
        {
            failures.push(format!(
                "{s} {token:?} {:?} expected {lemma} {reading}",
                word.map(|w| (&w.word.term, &w.reading))
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn movement_and_a_dictionary_activity_in_one_sentence() {
    if !crate::reference::available() {
        return;
    }
    let result = analyze("学校へ行って、点検も行った。");
    let readings: Vec<_> = result
        .words
        .iter()
        .filter(|w| matches!(w.word.term.as_str(), "行う" | "行く"))
        .map(|w| w.reading.as_str())
        .collect();
    assert_eq!(readings, ["いって", "おこなった"]);
}

#[test]
fn trained_reading_can_override_the_dictionary_default() {
    if !crate::reference::available() {
        return;
    }
    let words = lookup("国内の市場が急速に拡大した。");
    let market = words.iter().find(|w| w.word.term == "市場").unwrap();
    assert_eq!(market.reading, "しじょう");
    let options = market.options.as_ref().unwrap();
    assert!(options.support.is_some_and(|support| support >= 75));
    assert!(
        options
            .alternatives
            .iter()
            .any(|(sound, _)| sound == "いちば")
    );
}

#[test]
fn movement_toward_the_speaker() {
    let sentence = "窓を開けると涼しい風が入ってきたので、読みかけの本を手に取った。";
    let words = lookup(sentence);
    assert_eq!(
        sentence_romaji(sentence, &words),
        "mado o akeru to suzushii kaze ga haitte kita no de, yomikake no hon o te ni totta."
    );
    assert!(
        words
            .iter()
            .any(|w| w.word.term == "来る" && w.reading == "きた")
    );
}

#[test]
fn unpunctuated_verse() {
    let lines = [
        ("君と歩いた帰り道", "kimi to aruita kaerimichi"),
        ("空いた心を埋めるように", "aita kokoro o umeru you ni"),
        ("明日へ続く扉を開いて", "asu e tsuzuku tobira o hiraite"),
        ("辛い記憶さえ光に変えて", "tsurai kioku sae hikari ni kaete"),
    ];
    for (line, expected) in lines {
        assert_eq!(sentence_romaji(line, &lookup(line)), expected, "{line}");
    }
    // Each line should keep its readings when pasted or joined with spaces.
    for separator in ["\n", " "] {
        let sentence = lines.map(|(s, _)| s).join(separator);
        let expected = lines.map(|(_, r)| r).join(separator);
        let words = lookup(&sentence);
        assert_eq!(sentence_romaji(&sentence, &words), expected);
        assert_eq!(romaji_job(&sentence, &words, &[], 600., 14.).text, expected);
        for (term, cue) in [
            ("と", "together with"),
            ("空く", "to be empty"),
            ("埋める", "a gap"),
            ("明日", "near future"),
        ] {
            let w = words.iter().find(|w| w.word.term == term).unwrap();
            assert!(
                w.word.meanings[0].contains(cue),
                "{term}: {:?}",
                w.word.meanings
            );
        }
        for (term, base, surface, ruby) in [
            ("空く", "あく", "あいた", "あ"),
            ("埋める", "うめる", "うめる", "う"),
            ("明日", "あす", "あす", "あす"),
            ("開く", "ひらく", "ひらいて", "ひら"),
            ("辛い", "つらい", "つらい", "つら"),
        ] {
            let w = words.iter().find(|w| w.word.term == term).unwrap();
            assert_eq!(w.word.reading, base, "{term}");
            assert_eq!(w.reading, surface, "{term}");
            assert_eq!(w.ruby[0].1, ruby, "{term}");
        }
    }
}

#[test]
fn narrative_passages() {
    let expected = [
        concat!(
            "kyou, konnichi no nihon o sasaeru gijutsu ni tsuite mananda. ",
            "koujou de wa kikai o ugokasu tame ni abura o sosogi, kyuukei chuu ni wa cha o tsuida. ",
            "kare wa aita seki ni suwari, suita hara o mitashita ato, sora o miageta."
        ),
        concat!(
            "shigatsu tsuitachi, shichiji yonpun ni okita kare wa, ichinichijuu hataraita. ",
            "yokujitsu no futsuka ni wa futari de nihon no sake o kai, ",
            "happon no hashi to roppiki no sakana o youi shita. ",
            "hatachi no otouto wa hatsuka made taizai suru yotei da."
        ),
        concat!(
            "kizu ga naotta ato, kare wa kuni o osameru houhou o mananda. ",
            "umarete hajimete nama no sakana o tabe, ikita sakana o kansatsu shita. ",
            "hitoke no nai jinja de kannushi ni ai, kamigami ni sonaeru kumotsu o sonaeta."
        ),
    ];
    for (sentence, expected) in crate::app::tests::PASSAGES.into_iter().zip(expected) {
        let words = lookup(sentence);
        assert_eq!(sentence_romaji(sentence, &words), expected);
        assert_eq!(romaji_job(sentence, &words, &[], 600., 14.).text, expected);
    }
}

#[test]
fn previews_follow_the_selected_reading() {
    let words = lookup("今日の世界を休憩中に学んだ。");
    let preview = |term: &str| &words.iter().find(|w| w.word.term == term).unwrap().word;
    assert!(preview("今日").meanings[0].contains("nowadays"));
    assert!(preview("中").meanings[0].contains("during"));
}

#[test]
fn morphology_updated_complex_sentence_and_derived_forms() {
    if !crate::reference::available() {
        return;
    }
    let sentence = "庭には二羽鶏が居るばかりか、裏庭にすら見受けられざるを得なかったほど稀有な渡り鳥の群れが飛来しつつあるのを目の当たりにさせられようとしている。";
    let words = lookup(sentence);
    let roman = sentence_romaji(sentence, &words);
    assert_eq!(
        roman,
        "niwa ni wa niwa niwatori ga iru bakari ka, uraniwa ni sura miukerarezaru o enakatta hodo keu na wataridori no mure ga hirai shi tsutsu aru no o manoatari ni saserareyou to shite iru."
    );
    let chars: Vec<_> = sentence.chars().collect();
    let find_word = |surface: &str| {
        words
            .iter()
            .find(|w| chars[w.range.clone()].iter().collect::<String>() == surface)
            .unwrap_or_else(|| {
                panic!(
                    "missing {surface} in {:?}",
                    words
                        .iter()
                        .map(|w| (
                            chars[w.range.clone()].iter().collect::<String>(),
                            &w.word.term,
                            &w.reading
                        ))
                        .collect::<Vec<_>>()
                )
            })
    };
    let two_birds = find_word("二羽");
    assert_eq!(two_birds.word.term, "羽");
    assert_eq!(two_birds.reading, "にわ");
    assert!(two_birds.word.pos.iter().any(|p| p == "ctr"));
    assert_eq!(
        two_birds
            .ruby
            .iter()
            .map(|(_, r)| r.as_str())
            .collect::<Vec<_>>(),
        vec!["にわ"]
    );

    let seen = find_word("見受けられざる");
    assert_eq!(seen.word.term, "見受ける");
    assert_eq!(seen.reading, "みうけられざる");
    assert!(
        seen.word.meanings[0].contains("catch sight of")
            || seen.word.meanings[0].contains("see"),
        "{:?}",
        seen.word.meanings
    );

    let causative = find_word("させられよう");
    assert_eq!(causative.word.term, "為る");
    assert_eq!(causative.reading, "させられよう");

    let trying = find_word("としている");
    assert_eq!(trying.word.term, "とする");
    assert_eq!(trying.reading, "としている");

    for (s, surface, term, reading) in [
        ("許されざる罪。", "許されざる", "許す", "ゆるされざる"),
        ("食べられずに帰った。", "食べられず", "食べる", "たべられず"),
        ("食べられようか。", "食べられよう", "食べる", "たべられよう"),
        ("来られよう。", "来られよう", "来る", "こられよう"),
        ("来られざる客。", "来られざる", "来る", "こられざる"),
        ("書かれぬ手紙。", "書かれぬ", "書く", "かかれぬ"),
        ("駅前に佇んでいた。", "佇んで", "佇む", "たたずんで"),
        ("静かに囁いた。", "囁いた", "囁く", "ささやいた"),
    ] {
        let ws = lookup(s);
        let cs: Vec<_> = s.chars().collect();
        let w = ws
            .iter()
            .find(|w| cs[w.range.clone()].iter().collect::<String>() == surface)
            .unwrap_or_else(|| panic!("{s}: missing {surface}"));
        assert_eq!(w.word.term, term, "{s}");
        assert_eq!(w.reading, reading, "{s}");
    }
}

#[test]
fn primary_meanings_and_verb_stems_preserved() {
    if !crate::reference::available() {
        return;
    }
    for (s, term, expected_substring) in [
        ("これは大切な物です。", "物", "thing"),
        ("静かな夜になった。", "夜", "night"),
        ("頭をぶつけた。", "頭", "head"),
        ("机と椅子の間に置く。", "間", "space"),
        ("生を全うした。", "生", "life"),
        ("剣を持つ。", "剣", "sword"),
        ("十五日の予定だ。", "十五日", "15th"),
    ] {
        let words = lookup(s);
        let w = words
            .iter()
            .find(|w| w.word.term == term)
            .unwrap_or_else(|| panic!("{s}: missing {term}"));
        assert!(
            w.word.meanings[0]
                .to_ascii_lowercase()
                .contains(expected_substring),
            "{s} ({term}/{}): {:?}",
            w.reading,
            w.word.meanings
        );
        if term == "日" {
            assert!(!w.word.meanings[0].contains("Sunday"), "{:?}", w.word.meanings);
        }
    }
    // Verify prioritize_senses preserves primary meanings (and picks suf/ctr
    // for 中/ちゅう and 日/にち after a numeral) when readings::rank builds alternatives.
    for (term, from, to, before, after, expected) in [
        ("物", "ぶつ", "もの", "大切な", "です", "thing"),
        ("夜", "や", "よる", "静かな", "だ", "night"),
        ("頭", "とう", "あたま", "彼の", "が良い", "head"),
        ("間", "かん", "あいだ", "机の", "に置く", "space"),
        ("生", "なま", "せい", "人の", "と死", "life"),
        ("剣", "けん", "けん", "鋭い", "を持つ", "sword"),
        ("日", "ひ", "にち", "十二", "に会う", "day"),
        ("中", "なか", "ちゅう", "会議", "に話す", "during"),
    ] {
        let mut word = crate::reference::local_matches(term)
            .into_iter()
            .find(|w| w.reading == from)
            .unwrap_or_else(|| panic!("missing {term}/{from}"));
        let advice = crate::reference::readings::rank(&mut word, term, before, after)
            .unwrap_or_else(|| panic!("no advice for {term}"));
        let picked = std::iter::once(&word)
            .chain(advice.alternatives.iter())
            .find(|w| w.reading == to)
            .unwrap_or_else(|| panic!("missing {term}/{to}"));
        assert!(
            picked.meanings[0].to_ascii_lowercase().contains(expected),
            "{term}/{to}: {:?}",
            picked.meanings
        );
        if term == "日" {
            assert!(!picked.meanings[0].contains("Sunday"), "{:?}", picked.meanings);
        }
        if term == "中" {
            assert!(!picked.meanings[0].contains("medium (size)"), "{:?}", picked.meanings);
        }
    }

    let words = lookup("影響を受けつつある。");
    let recv = words.iter().find(|w| w.word.term == "受ける");
    assert!(recv.is_some(), "expected 受ける in {:?}", words.iter().map(|w| (&w.word.term, &w.reading)).collect::<Vec<_>>());
    let words = lookup("努力の現れだ。");
    assert!(words.iter().any(|w| w.word.term == "現れ" && w.reading == "あらわれ"));
}

#[test]
fn expanded_productive_counters() {
    if !crate::reference::available() {
        return;
    }
    for (surface, term, reading) in [
        ("二羽", "羽", "にわ"),
        ("三羽", "羽", "さんわ"),
        ("五枚", "枚", "ごまい"),
        ("三個", "個", "さんこ"),
        ("六回", "回", "ろっかい"),
        ("三階", "階", "さんがい"),
        ("八冊", "冊", "はっさつ"),
        ("二台", "台", "にだい"),
        ("二十歳", "２０歳", "はたち"),
    ] {
        let words = lookup(surface);
        assert_eq!(words.len(), 1, "{surface}: {:?}", words.iter().map(|w| (&w.word.term, &w.reading)).collect::<Vec<_>>());
        assert_eq!(words[0].reading, reading, "{surface}");
        if surface != "二十歳" && surface != "三階" {
            assert_eq!(words[0].word.term, term, "{surface}");
        }
    }
}

#[test]
fn counter_readings_and_links() {
    for (surface, expected) in [
        ("一匹", "いっぴき"),
        ("二匹", "にひき"),
        ("三匹", "さんびき"),
        ("四匹", "よんひき"),
        ("六匹", "ろっぴき"),
        ("八匹", "はっぴき"),
        ("十匹", "じゅっぴき"),
        ("6匹", "ろっぴき"),
        ("８本", "はっぽん"),
        ("三杯", "さんばい"),
        ("十六匹", "じゅうろっぴき"),
        ("２０本", "にじゅっぽん"),
    ] {
        let words = lookup(surface);
        assert_eq!(words.len(), 1, "{surface}");
        assert_eq!(words[0].reading, expected, "{surface}");
        assert_eq!(
            words[0].ruby,
            vec![(0..surface.chars().count(), expected.to_owned())],
            "{surface}"
        );
    }
    let words = lookup("六匹");
    assert_eq!(words[0].word.term, "匹");
    assert_eq!(words[0].word.reading, "ひき");
    assert!(words[0].word.pos.iter().any(|pos| pos == "ctr"));
}

#[test]
fn clock_minutes_and_context_controls() {
    let clock = "七時一分、七時二分、七時三分、七時四分、七時五分、七時六分、七時七分、七時八分、七時九分、七時十分。";
    assert_eq!(
        sentence_romaji(clock, &lookup(clock)),
        concat!(
            "shichiji ippun, shichiji nifun, shichiji sanpun, shichiji yonpun, shichiji gofun, ",
            "shichiji roppun, shichiji nanafun, shichiji happun, shichiji kyuufun, shichiji juppun."
        )
    );
    let sentence = "授業中には話さない。箱の中には本がある。今日の授業は休みだ。世界の平和に力を注いだ。お茶を注ぐ。";
    assert_eq!(
        sentence_romaji(sentence, &lookup(sentence)),
        concat!(
            "jugyouchuu ni wa hanasanai. hako no naka ni wa hon ga aru. kyou no jugyou wa yasumi da. ",
            "sekai no heiwa ni chikara o sosoida. ocha o tsugu."
        )
    );
}

#[test]
fn repeated_homographs() {
    let sentence = "明日、市場の調査を行うため、人気のない市場へ行った。そこで生物学者は生物を研究していたが、隣の店では生物を扱っていた。店主は「一昨日から人気が出て、今日だけで一日分の売上を超えた」と話した。その後、舞台の上手から現れた役者は、演技が上手な弟子を下手へ誘導した。弟子は下手な演技を恥じながら、古文書に記された三日三晩の儀式について尋ねた。";
    let words = lookup(sentence);
    let expected = concat!(
        "ashita, shijou no chousa o okonau tame, hitoke no nai ichiba e itta. ",
        "sokode seibutsu gakusha wa seibutsu o kenkyuu shite ita ga, ",
        "tonari no mise de wa namamono o atsukatte ita. ",
        "tenshu wa ‘ototoi kara ninki ga dete, kyou dake de ichinichi bun no uriage o koeta’ ",
        "to hanashita. sonogo, butai no kamite kara arawareta yakusha wa, ",
        "engi ga jouzu na deshi o shimote e yuudou shita. ",
        "deshi wa heta na engi o haji nagara, komonjo ni shirusareta mikka miban no gishiki ni tsuite tazuneta."
    );
    assert_eq!(sentence_romaji(sentence, &words), expected);
    assert_eq!(romaji_job(sentence, &words, &[], 600., 14.).text, expected);
    for (term, expected) in [
        ("市場", ["しじょう", "いちば"]),
        ("人気", ["ひとけ", "にんき"]),
        ("生物", ["せいぶつ", "なまもの"]),
        ("上手", ["かみて", "じょうず"]),
        ("下手", ["しもて", "へた"]),
    ] {
        let tokens: Vec<_> = words.iter().filter(|w| w.word.term == term).collect();
        assert_eq!(tokens.len(), 2, "{term}");
        for (token, reading) in tokens.iter().zip(expected) {
            assert_eq!(token.word.reading, reading, "{term}");
            assert_eq!(token.ruby[0].1, reading, "{term}");
        }
    }
    assert!(
        words
            .iter()
            .any(|w| w.word.term == "分" && w.reading == "ぶん")
    );
}

#[test]
fn context_changes_the_dictionary_reading() {
    let mut failures = Vec::new();
    for (term, sentence, expected) in [
        ("開く", "ドアが開いた。店を開いた。", ["あく", "ひらく"]),
        ("開ける", "窓を開けた。扉を開けて。", ["あける", "あける"]),
        ("開く", "花が開いた。窓が開いている。", ["ひらく", "あく"]),
        ("空く", "心に空いた穴。空いた腹。", ["あく", "すく"]),
        (
            "埋める",
            "穴を埋めた。枕に顔を埋めた。",
            ["うめる", "うずめる"],
        ),
        ("明日", "明日の朝に会う。明日への希望。", ["あした", "あす"]),
        ("辛い", "過去が辛かった。辛い料理だ。", ["つらい", "からい"]),
        (
            "今日",
            "今日の日本語の授業。今日の社会。",
            ["きょう", "こんにち"],
        ),
        ("注ぐ", "酒を注いだ。力を注いだ。", ["つぐ", "そそぐ"]),
        (
            "市場",
            "市場の動向を調べた。市場で魚を買った。",
            ["しじょう", "いちば"],
        ),
        (
            "生物",
            "生物を冷蔵庫に入れた。生物を観察する。",
            ["なまもの", "せいぶつ"],
        ),
        (
            "分別",
            "ごみを分別する。分別のある大人だ。",
            ["ぶんべつ", "ふんべつ"],
        ),
        ("空", "空の箱と青い空。", ["から", "そら"]),
        ("空く", "穴が空いた。お腹が空いた。", ["あく", "すく"]),
        (
            "辛い",
            "別れは辛かった。カレーは辛かった。",
            ["つらい", "からい"],
        ),
        (
            "最中",
            "食事の最中に最中を食べた。",
            ["さいちゅう", "もなか"],
        ),
        (
            "一行",
            "一行は駅に着いた。一行ずつ読む。",
            ["いっこう", "いちぎょう"],
        ),
        (
            "大分",
            "大分に行く。大分よくなった。",
            ["おおいた", "だいぶ"],
        ),
        ("寒気", "寒気がする。寒気が流れ込む。", ["さむけ", "かんき"]),
        (
            "十分",
            "あと十分で着く。十分な時間がある。",
            ["じゅっぷん", "じゅうぶん"],
        ),
        (
            "人前",
            "人前で話す。弁当を五人前注文する。",
            ["ひとまえ", "にんまえ"],
        ),
    ] {
        let words = lookup(sentence);
        let actual: Vec<_> = words
            .iter()
            .filter(|w| w.word.term == term)
            .map(|w| w.word.reading.as_str())
            .collect();
        if actual != expected {
            failures.push(format!("{sentence} {actual:?} != {expected:?}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn kana_aliases_and_counter_boundaries() {
    let mut failures = Vec::new();
    for (sentence, expected) in [
        ("リンゴとブドウ。", "ringo to budou."),
        ("今日、ケン・アキラ。", "kyou, ken akira."),
        (
            "学生のケンは学校へ行った。",
            "gakusei no ken wa gakkou e itta.",
        ),
        ("一週間分の食料。", "isshuukan bun no shokuryou."),
        ("三分の一を食べた。", "sanbun no ichi o tabeta."),
        ("３分の１を食べた。", "san bun no ichi o tabeta."),
        ("駅まで何分ですか。", "eki made nanpun desu ka."),
        ("何時から何時まで？", "nanji kara nanji made?"),
        ("何時頃に着く？", "nanji goro ni tsuku?"),
        ("あと五分待つ。", "ato gofun matsu."),
        ("一分間だけ待つ。", "ippun kan dake matsu."),
    ] {
        let actual = sentence_romaji(sentence, &lookup(sentence));
        if actual != expected {
            failures.push(format!("{sentence} {actual} != {expected}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn readings_in_dictionary_examples() {
    // Check only the reviewed token in each example. Surrounding names
    // and alternative pronunciations are not part of the assertion.
    let examples = crate::reference::example_pairs();
    for (cue, term, reading) in [
        ("人前で", "人前", "ひとまえ"),
        ("リンゴ", "林檎", "りんご"),
        ("が空を飛", "空", "そら"),
        ("穴が空い", "空く", "あく"),
        ("時差ボケで辛い", "辛い", "つらい"),
        ("市場は全面安", "市場", "しじょう"),
        ("一行は", "一行", "いっこう"),
        ("何時から", "何時", "なんじ"),
        ("分別のある", "分別", "ふんべつ"),
    ] {
        let mut found = false;
        for [sentence, _, _] in examples.iter().filter(|[s, _, _]| s.contains(cue)) {
            found = true;
            let words = crate::reference::sentence_words(
                sentence,
                &crate::morphology::analyze(sentence),
            );
            assert!(
                words
                    .iter()
                    .any(|(_, w)| w.term == term && w.reading == reading),
                "{sentence} missing {term} ({reading})"
            );
        }
        assert!(found, "No examples for {cue}");
    }
}

#[test]
fn marketplace_passage() {
    let sentence = "生物学者が生物の研究を行っている間、弟子は人気のない市場の跡地へ赴き、地下に埋まっていた古文書を取り出した。そこには「明日、上手の者が下手より現れ、三日三晩、火を絶やさずに神に仕えよ」と書かれていたが、彼はその意味を理解できず、首を傾げながら研究所へ戻っていった。";
    let words = lookup(sentence);
    let expected = concat!(
        "seibutsu gakusha ga seibutsu no kenkyuu o okonatte iru aida, ",
        "deshi wa hitoke no nai ichiba no atochi e omomuki, ",
        "chika ni umatte ita komonjo o toridashita. ",
        "soko ni wa ‘ashita, kamite no mono ga shimote yori araware, ",
        "mikka miban, hi o tayasazu ni kami ni tsukaeyo’ to kakarete ita ga, ",
        "kare wa sono imi o rikai dekizu, kubi o kashige nagara kenkyuujo e modotte itta."
    );
    assert_eq!(sentence_romaji(sentence, &words), expected);
    assert_eq!(romaji_job(sentence, &words, &[], 600., 14.).text, expected);
    for (surface, term, reading) in [
        ("行って", "行う", "おこなって"),
        ("人気", "人気", "ひとけ"),
        ("赴き", "赴く", "おもむき"),
        ("上手", "上手", "かみて"),
        ("下手", "下手", "しもて"),
        ("現れ", "現れる", "あらわれ"),
        ("絶やさず", "絶やす", "たやさず"),
        ("神", "神", "かみ"),
        ("仕えよ", "仕える", "つかえよ"),
        ("傾げ", "傾げる", "かしげ"),
        ("いった", "行く", "いった"),
    ] {
        let start = sentence.split_once(surface).unwrap().0.chars().count();
        let range = start..start + surface.chars().count();
        let token = words.iter().find(|w| w.range == range).expect(surface);
        assert_eq!(token.word.term, term, "{surface}");
        assert_eq!(token.reading, reading, "{surface}");
    }
}

#[test]
fn directional_and_figurative_readings() {
    for (sentence, expected) in [
        ("上手から登場した。", "かみて"),
        ("下手から現れた。", "しもて"),
        ("上手な人。", "じょうず"),
        ("下手な人。", "へた"),
        ("下手に出る。", "したてにでる"),
    ] {
        let words = lookup(sentence);
        assert_eq!(words[0].word.reading, expected, "{sentence}");
    }
    let words = lookup("努力の現れだ。");
    assert!(
        words
            .iter()
            .any(|w| w.word.term == "現れ" && w.reading == "あらわれ")
    );
}

#[test]
fn long_sentence_breakdown() {
    let sentence = "一昨日、人気のない山道を歩いていた生物学者は、木の根元に生えていた珍しい植物を見つけたが、生のまま食べられるかどうか分からなかったため、研究所に持ち帰って実験を行うことにした。";
    let words = lookup(sentence);
    let expected = concat!(
        "ototoi, hitoke no nai yamamichi o aruite ita seibutsu gakusha wa, ",
        "ki no nemoto ni haete ita mezurashii shokubutsu o mitsuketa ga, ",
        "nama no mama taberareru ka dou ka wakaranakatta tame, ",
        "kenkyuujo ni mochikaette jikken o okonau koto ni shita."
    );
    assert_eq!(sentence_romaji(sentence, &words), expected);
    assert_eq!(romaji_job(sentence, &words, &[], 600., 14.).text, expected);
    let start = sentence.split_once("生のまま").unwrap().0.chars().count();
    let token = |range| words.iter().find(|w| w.range == range).unwrap();
    let particle = token(start + 1..start + 2);
    assert_eq!(particle.word.term, "の");
    assert!(particle.word.pos.iter().any(|p| p == "prt"));
    assert_eq!(token(start + 2..start + 4).word.term, "儘");
    let eat = token(start + 4..start + 9);
    assert_eq!(eat.word.term, "食べる");
    assert!(eat.word.inflection.is_some());
    assert_eq!(eat.reading, "たべられる");
    assert_eq!(eat.ruby, vec![(start + 4..start + 5, "た".into())]);
}

#[test]
fn competing_kana_boundaries_and_readings() {
    for (sentence, expected) in [
        ("昔のままです。", "mukashi no mama desu."),
        ("窓を開けたまま寝た。", "mado o aketa mama neta."),
        ("箱のりんごを食べた。", "hako no ringo o tabeta."),
        ("川のみずを飲む。", "kawa no mizu o nomu."),
        ("人々は時々笑う。", "hitobito wa tokidoki warau."),
        (
            "人気のない公園。人気のない映画。",
            "hitoke no nai kouen. ninki no nai eiga.",
        ),
        (
            "木の根元と問題の根源。",
            "ki no nemoto to mondai no kongen.",
        ),
    ] {
        let words = lookup(sentence);
        assert_eq!(sentence_romaji(sentence, &words), expected, "{sentence}");
        assert!(words.iter().all(|w| w.word.term != "々"));
    }
}

#[test]
fn standalone_numbers() {
    if !crate::reference::available() {
        return;
    }
    for (sentence, expected) in [
        ("0", "zero"),
        ("７", "nana"),
        ("答えは42です。", "kotae wa yonjuu ni desu."),
        ("３６８０", "sanzen roppyaku hachijuu"),
        ("8300", "hassen sanbyaku"),
        ("10001", "ichiman ichi"),
        ("3時です。", "sanji desu."),
        ("007", "007"),
        ("A42", "A42"),
        ("3.14", "3.14"),
    ] {
        assert_eq!(
            sentence_romaji(sentence, &lookup(sentence)),
            expected,
            "{sentence}"
        );
    }
}

#[test]
fn quoted_katakana_name() {
    if !crate::reference::available() {
        return;
    }
    let sentence = "「みんなひと休みしようぜ」とジョンは言った。";
    let words = lookup(sentence);
    assert_eq!(
        sentence_romaji(sentence, &words),
        "‘minna hitoyasumi shiyou ze’ to jon wa itta."
    );
}

#[test]
fn romaji_suru_constructions() {
    if !crate::reference::available() {
        return;
    }
    let sentence = "異論がなければここで会を閉じることにしよう。";
    assert_eq!(
        sentence_romaji(sentence, &lookup(sentence)),
        "iron ga nakereba koko de kai o tojiru koto ni shiyou."
    );
    for (prefix, roman) in [("ことに", "koto ni"), ("ように", "you ni")] {
        for (ending, expected) in [
            ("する", "suru"),
            ("した", "shita"),
            ("しない", "shinai"),
            ("しなかった", "shinakatta"),
            ("します", "shimasu"),
            ("しました", "shimashita"),
            ("しません", "shimasen"),
            ("しませんでした", "shimasen deshita"),
            ("しよう", "shiyou"),
            ("しましょう", "shimashou"),
        ] {
            let sentence = format!("閉じる{prefix}{ending}。");
            assert_eq!(
                sentence_romaji(&sentence, &lookup(&sentence)),
                format!("tojiru {roman} {expected}."),
                "{sentence}"
            );
        }
    }
}

#[test]
fn compound_and_request_spacing() {
    if !crate::reference::available() {
        return;
    }
    let sentence = "実家を守ってくれて有難う御座います。新型コロナウイルスに感染しないよう気をつけて下さい。";
    let words = lookup(sentence);
    assert_eq!(
        sentence_romaji(sentence, &words),
        "jikka o mamotte kurete arigatou gozaimasu. shingata korona uirusu ni kansen shinai you ki o tsukete kudasai."
    );
}

#[test]
fn polite_thanks_links() {
    if !crate::reference::available() {
        return;
    }
    let words = lookup("チョコレートを有難う御座いました。");
    let thanks = words.iter().find(|word| word.range == (7..16)).unwrap();
    assert_eq!(thanks.reading, "ありがとうございました");
    assert_eq!(
        thanks.ruby,
        vec![(7..9, "ありがと".into()), (10..12, "ござ".into())]
    );
}

#[test]
fn contextual_readings_and_particle_boundaries() {
    let mut failures = Vec::new();
    for (sentence, expected) in [
        ("日本語がお上手ですね。", "nihongo ga ojouzu desu ne."),
        (
            "日本語には敬語があります。",
            "nihongo ni wa keigo ga arimasu.",
        ),
        ("歌がお上手です。", "uta ga ojouzu desu."),
        ("私がお金を払う。", "watashi ga okane o harau."),
        ("母にお茶を出す。", "haha ni ocha o dasu."),
        ("今日はいい天気ですね。", "kyou wa ii tenki desu ne."),
        (
            "こんにちは、私は学生です。",
            "konnichiwa, watashi wa gakusei desu.",
        ),
        ("今晩は寒いです。", "konban wa samui desu."),
        ("こんばんは。", "konbanwa."),
        ("これは私の本です。", "kore wa watashi no hon desu."),
        (
            "彼は今何をしていますか？",
            "kare wa ima nani o shite imasu ka?",
        ),
        ("何ですか？", "nan desu ka?"),
        ("何時に帰りますか。", "nanji ni kaerimasu ka."),
        ("今は午後3時です。", "ima wa gogo sanji desu."),
        ("４時に起きる。", "yoji ni okiru."),
        ("今日は一月一日です。", "kyou wa ichigatsu tsuitachi desu."),
        ("一日中雨だった。", "ichinichijuu ame datta."),
        (
            "東京に行ったことがあります。",
            "toukyou ni itta koto ga arimasu.",
        ),
        ("実験を行った。", "jikken o okonatta."),
        ("お腹が空いた。", "onaka ga suita."),
        ("席が空いた。", "seki ga aita."),
        (
            "この本は面白かったです。",
            "kono hon wa omoshirokatta desu.",
        ),
        (
            "彼は明日来ると思います。",
            "kare wa ashita kuru to omoimasu.",
        ),
        (
            "子供たちは公園で遊んでいます。",
            "kodomotachi wa kouen de asonde imasu.",
        ),
        ("お元気ですか。", "ogenki desu ka."),
    ] {
        let words = lookup(sentence);
        let actual = romaji_job(sentence, &words, &[], 600., 14.).text;
        let copied = sentence_romaji(sentence, &words);
        if actual != expected {
            failures.push(format!("rendered {sentence} {actual} != {expected}"));
        }
        if copied != expected {
            failures.push(format!("copied {sentence} {copied} != {expected}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn subject_particle_and_honorific_have_separate_word_links() {
    let sentence = "日本語がお上手ですね。";
    let words = lookup(sentence);
    let particle = &words[1];
    assert_eq!(particle.range, 3..4);
    assert_eq!(particle.word.term, "が");
    assert!(particle.word.pos.iter().any(|pos| pos == "prt"));
    let adjective = &words[2];
    assert_eq!(adjective.range, 4..7);
    assert_eq!(adjective.word.term, "お上手");
    assert_eq!(adjective.reading, "おじょうず");
    assert_eq!(adjective.ruby, vec![(5..7, "じょうず".into())]);
    assert!(!words.iter().any(|entry| entry.word.term == "顔"));
    let smile = lookup("彼の笑顔。");
    assert!(smile.iter().any(|entry| entry.word.term == "笑顔"));
}

#[test]
fn surface_readings_preserve_the_dictionary_links() {
    for (sentence, term, reading) in [
        ("学校へ行った。", "行く", "いった"),
        ("実験を行った。", "行う", "おこなった"),
        ("来ませんでした。", "来る", "きませんでした"),
        ("何をしていますか。", "為る", "して"),
        ("本を読んでいます。", "居る", "います"),
        ("わたしはがくせいです。", "私", "わたし"),
        ("今は午後3時です。", "３時", "さんじ"),
    ] {
        let words = lookup(sentence);
        assert!(
            words
                .iter()
                .any(|w| w.word.term == term && w.reading == reading),
            "{sentence}: {:?}",
            words
                .iter()
                .map(|w| (&w.word.term, &w.reading))
                .collect::<Vec<_>>()
        );
    }
}

#[test]
fn focus_highlights_repeated_words_and_inflections() {
    let cat = Word::new("猫", "ねこ", "cat", "Noun");
    assert_eq!(
        focus_ranges("猫と猫が子猫を見た。", None, &cat),
        vec![0..1, 2..3]
    );
    let eat = Word::new("食べる", "たべる", "eat", "Verb");
    let sentence = "魚を食べました。";
    let words = vec![SentenceWord {
        range: 2..7,
        word: eat.clone(),
        reading: "たべました".into(),
        ruby: vec![(2..3, "た".into())],
        roman: "tabemashita".into(),
        options: None,
    }];
    let mut links = SentenceLinks::default();
    links.cache.insert(
        sentence.into(),
        Analysis {
            words,
            tokens: vec![],
        },
    );
    let ctx = Context::default();
    ctx.run_ui(egui::RawInput::default(), |ui| {
        let layout = links.layout(ui, sentence, font(18.), 600., Some(&eat));
        let job = &layout.rows[0].galley.job;
        let highlighted: String = job
            .sections
            .iter()
            .filter(|section| section.format.background == PALE)
            .map(|section| &job.text[section.byte_range.start.0..section.byte_range.end.0])
            .collect();
        assert_eq!(highlighted, "食べました");
        let prompt = links.layout(ui, sentence, font(18.), 600., None);
        assert!(
            prompt.rows[0]
                .galley
                .job
                .sections
                .iter()
                .all(|section| section.format.background != PALE)
        );
    })
    .textures_delta
    .clear();
}


#[test]
fn kana_example_highlights_kanji_headword_and_romaji() {
    let focus = crate::reference::local_matches("貴女")
        .into_iter()
        .find(|word| word.reading == "あなた")
        .unwrap();
    let sentence = "毎晩十分な睡眠をとれば、あなたはずっと気分がよくなるだろう。";
    let words = lookup(sentence);
    let mut links = SentenceLinks::default();
    links.cache.insert(
        sentence.into(),
        Analysis {
            words,
            tokens: vec![],
        },
    );
    let ctx = Context::default();
    ctx.run_ui(egui::RawInput::default(), |ui| {
        let layout = links.layout(ui, sentence, font(18.), 600., Some(&focus));
        let highlighted: String = layout
            .rows
            .iter()
            .flat_map(|row| {
                let job = &row.galley.job;
                job.sections
                    .iter()
                    .filter(|section| section.format.background == PALE)
                    .map(|section| {
                        &job.text[section.byte_range.start.0..section.byte_range.end.0]
                    })
            })
            .collect();
        assert_eq!(highlighted, "あなた");
        let (_, roman) = layout.roman.unwrap();
        let highlighted: String = roman
            .job
            .sections
            .iter()
            .filter(|section| section.format.background == PALE)
            .map(|section| {
                &roman.job.text[section.byte_range.start.0..section.byte_range.end.0]
            })
            .collect();
        assert_eq!(highlighted, "anata");
    })
    .textures_delta
    .clear();
}


#[test]
fn dictation_accepts_mixed_ruby_and_original_text() {
    let text = "猫が魚を食べました。";
    let mut links = SentenceLinks::default();
    links.cache.insert(text.into(), analyze(text));
    assert!(links.matches_transcript(text, "ねこが魚をたべました"));
    assert!(links.matches_transcript(text, "ネコ が さかなをたべました。"));
    assert!(!links.matches_transcript(text, "ねこがにくをたべました"));
}

#[test]
fn ruby_matches_inflected_spelling() {
    if !crate::reference::available() {
        return;
    }
    let words = lookup("猫が魚を食べました。");
    assert!(
        words
            .iter()
            .any(|entry| entry.ruby.contains(&(0..1, "ねこ".into())))
    );
    assert!(
        words
            .iter()
            .any(|entry| entry.ruby.contains(&(4..5, "た".into())))
    );
    let word = crate::reference::local_matches("来る")
        .into_iter()
        .find(|word| word.reading == "くる")
        .unwrap();
    assert_eq!(sentence_ruby("来ました", &word), vec![(0..1, "き".into())]);
    assert_eq!(sentence_ruby("来ない", &word), vec![(0..1, "こ".into())]);
}

#[test]
fn sentence_romaji_extended_boundaries() {
    assert!(crate::reference::available());
    let mut failures = Vec::new();
    for (sentence, expected) in [
        ("質問に対する答え。", "shitsumon ni taisuru kotae."),
        ("質問に対して答える。", "shitsumon ni taishite kotaeru."),
        ("車がよく通る。", "kuruma ga yoku tooru."),
        (
            "荷物を預かってもらえますか。",
            "nimotsu o azukatte moraemasu ka.",
        ),
        (
            "荷物を預かってももらえますか。",
            "nimotsu o azukatte mo moraemasu ka.",
        ),
        ("手伝ってくれますか。", "tetsudatte kuremasu ka."),
        ("教えていただけますか。", "oshiete itadakemasu ka."),
        ("見てもいいですか。", "mite mo ii desu ka."),
        ("食べてみたい。", "tabete mitai."),
        ("読んでおいてください。", "yonde oite kudasai."),
        ("忘れてしまった。", "wasurete shimatta."),
        ("使ってみてください。", "tsukatte mite kudasai."),
        ("駅まで歩いていく。", "eki made aruite iku."),
        ("明日はもう来ない。", "ashita wa mou konai."),
        ("猫がすぐ逃げた。", "neko ga sugu nigeta."),
        ("私はいつも忙しい。", "watashi wa itsumo isogashii."),
        ("友達とよく話す。", "tomodachi to yoku hanasu."),
        ("雨が降っていた。", "ame ga futte ita."),
        ("彼女は笑っている。", "kanojo wa waratte iru."),
        ("日本について調べる。", "nihon ni tsuite shiraberu."),
        ("仕事によって違う。", "shigoto ni yotte chigau."),
        ("母のために作る。", "haha no tame ni tsukuru."),
        ("仕事をすることができる。", "shigoto o suru koto ga dekiru."),
        ("行かなければならない。", "ikanakereba naranai."),
        ("ここから始める。", "koko kara hajimeru."),
        ("車で帰る。", "kuruma de kaeru."),
        ("車があまり通らない。", "kuruma ga amari tooranai."),
        ("少し待ってください。", "sukoshi matte kudasai."),
        ("忘れないでください。", "wasurenaide kudasai."),
        ("雑誌を貸してあげる。", "zasshi o kashite ageru."),
        ("窓を開けておく。", "mado o akete oku."),
        ("もう食べてしまいました。", "mou tabete shimaimashita."),
        ("電話してくれてありがとう。", "denwa shite kurete arigatou."),
        ("説明してもらいました。", "setsumei shite moraimashita."),
        ("明日に向けて準備する。", "ashita ni mukete junbi suru."),
        ("健康のために歩く。", "kenkou no tame ni aruku."),
        ("学校ではよく走る。", "gakkou de wa yoku hashiru."),
        ("犬がいつも吠える。", "inu ga itsumo hoeru."),
        ("桃を食べる。", "momo o taberu."),
        ("我欲を捨てる。", "gayoku o suteru."),
        ("もうすぐ着く。", "mou sugu tsuku."),
        ("一緒に行きましょうか。", "issho ni ikimashou ka."),
    ] {
        let words = lookup(sentence);
        let job = romaji_job(sentence, &words, &[], 600., 14.);
        if job.text != expected {
            failures.push(format!(
                "{sentence}: {} != {expected}; {:?}",
                job.text,
                words
                    .iter()
                    .map(|w| (&w.word.term, &w.roman, w.word.inflection.is_some()))
                    .collect::<Vec<_>>()
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn sentence_romaji_particle_boundaries() {
    assert!(crate::reference::available());
    for (sentence, expected) in [
        (
            "学校生活は楽しい思い出のひとつになるだろう。",
            "gakkou seikatsu wa tanoshii omoide no hitotsu ni naru darou.",
        ),
        ("先生になる。", "sensei ni naru."),
        ("元気になった。", "genki ni natta."),
        ("学校に行く。", "gakkou ni iku."),
        ("学校へ行く。", "gakkou e iku."),
        ("新聞を読む。", "shinbun o yomu."),
        ("猫がいる。", "neko ga iru."),
        ("時間がある。", "jikan ga aru."),
        ("家にいる。", "ie ni iru."),
        ("ここにある。", "koko ni aru."),
        ("魚を食べる。", "sakana o taberu."),
        ("友達と話す。", "tomodachi to hanasu."),
        ("一緒に寝る。", "issho ni neru."),
        ("静かにする。", "shizuka ni suru."),
        ("先生になりたい。", "sensei ni naritai."),
        ("猫がいない。", "neko ga inai."),
        ("家にいた。", "ie ni ita."),
        ("友達といる。", "tomodachi to iru."),
        ("学校にいく。", "gakkou ni iku."),
        ("猫はいる。", "neko wa iru."),
        ("猫もいる。", "neko mo iru."),
        ("学校の近くにある。", "gakkou no chikaku ni aru."),
        ("猫に似ている。", "neko ni nite iru."),
        ("はいる。", "hairu."),
        ("にる。", "niru."),
        ("本当にありがとう。", "hontou ni arigatou."),
        (
            "ありがとう。また、次の日にくるようにします。",
            "arigatou. mata, tsugi no hi ni kuru you ni shimasu.",
        ),
    ] {
        let words = lookup(sentence);
        let job = romaji_job(sentence, &words, &[], 600., 14.);
        assert_eq!(job.text, expected, "{sentence}");
    }
}

#[test]
fn example_romaji_uses_inflected_readings_and_respects_setting() {
    if !crate::reference::available() {
        return;
    }
    let sentence = "猫が魚を食べました。";
    let eat = Word::new("食べる", "たべる", "eat", "Verb");
    let mut links = SentenceLinks::default();
    links.cache.insert(sentence.into(), analyze(sentence));
    let ctx = Context::default();
    ctx.run_ui(egui::RawInput::default(), |ui| {
        let layout = links.layout(ui, sentence, font(18.), 600., Some(&eat));
        let (_, roman) = layout.roman.unwrap();
        assert_eq!(roman.text(), "neko ga sakana o tabemashita.");
        assert!(roman.job.sections.iter().any(|section| {
            section.format.background == PALE
                && &roman.job.text[section.byte_range.start.0..section.byte_range.end.0]
                    == "tabemashita"
        }));
        assert!(
            links
                .layout(ui, sentence, font(18.), 600., None)
                .roman
                .is_none()
        );
        set_show_romaji(ui.ctx(), false);
        assert!(
            links
                .layout(ui, sentence, font(18.), 600., Some(&eat))
                .roman
                .is_none()
        );
    })
    .textures_delta
    .clear();
}




#[test]
fn topic_particle_is_highlighted_and_pronounced_wa() {
    if !crate::reference::available() {
        return;
    }
    let focus = crate::reference::local_matches("は")
        .into_iter()
        .find(|word| word.pos.iter().any(|pos| pos == "prt"))
        .unwrap();
    for (sentence, expected, occurrences) in [
        ("あの犬はしっぽが短い。", "ano inu wa shippo ga mijikai.", 1),
        ("私ははしを使う。", "watashi wa hashi o tsukau.", 1),
        (
            "かぜには大食、熱には小食。",
            "kaze ni wa taishoku, netsu ni wa shoushoku.",
            2,
        ),
    ] {
        let words = lookup(sentence);
        let highlights = focus_ranges(sentence, Some(&words), &focus);
        let job = romaji_job(sentence, &words, &highlights, 600., 14.);
        assert_eq!(job.text, expected);
        let highlighted: Vec<_> = job
            .sections
            .iter()
            .filter(|section| section.format.background == PALE)
            .map(|section| &job.text[section.byte_range.start.0..section.byte_range.end.0])
            .collect();
        assert_eq!(highlighted, vec!["wa"; occurrences]);
    }
}

#[test]
fn ruby_layout_reserves_collision_free_space_and_compact_height() {
    let ctx = Context::default();
    let mut links = SentenceLinks::default();
    let sentence = "月の光が湖を照らしていた。";
    if !crate::reference::available() {
        return;
    }
    links.cache.insert(sentence.into(), analyze(sentence));
    ctx.run_ui(egui::RawInput::default(), |ui| {
        setup(ui.ctx());
    })
    .textures_delta
    .clear();
    ctx.run_ui(egui::RawInput::default(), |ui| {
        let layout = links.layout(ui, sentence, font(18.), 600., None);
        assert_eq!(layout.rows.len(), 1);
        let row = &layout.rows[0];
        assert!(row.ruby.len() >= 4);
        assert_eq!(layout.size.y, row.base_y + row.galley.size().y);
        for pair in row.ruby.windows(2) {
            assert!(pair[0].0 + pair[0].1.size().x + 3. <= pair[1].0);
        }
        let glyphs = &row.galley.rows[0].glyphs;
        for ((range, _), (x, ruby)) in links.cache[sentence]
            .words
            .iter()
            .flat_map(|word| &word.ruby)
            .zip(&row.ruby)
        {
            let left = glyphs[range.start].pos.x;
            let right = glyphs[range.end - 1].max_x();
            assert!(
                (x + ruby.size().x / 2. - (left + right) / 2.).abs() < 2.,
                "Misaligned ruby: {}",
                ruby.text()
            );
        }
        assert!(
            row.ruby
                .iter()
                .all(|(_, ruby)| ruby.job.sections[0].format.font_id.size == RUBY_SIZE)
        );
        let wrapped = links.layout(ui, sentence, font(18.), 95., None);
        assert!(wrapped.rows.len() > 1);
        assert_eq!(
            wrapped
                .rows
                .iter()
                .map(|row| row.galley.text())
                .collect::<String>(),
            sentence
        );
        assert_eq!(
            wrapped.rows.iter().map(|row| row.ruby.len()).sum::<usize>(),
            row.ruby.len()
        );
        for row in &wrapped.rows {
            assert!(
                row.ruby
                    .iter()
                    .all(|(x, ruby)| *x >= 0. && x + ruby.size().x <= 95.)
            );
        }
    })
    .textures_delta
    .clear();
}

#[test]
fn interrogative_hundreds_and_new_counters() {
    if !crate::reference::available() {
        return;
    }
    for (surface, expected) in [
        ("何匹", "なんびき"),
        ("何本", "なんぼん"),
        ("何階", "なんがい"),
        ("何軒", "なんげん"),
        ("何時間", "なんじかん"),
        ("何か月", "なんかげつ"),
        ("100円", "ひゃくえん"),
        ("300本", "さんびゃっぽん"),
        ("600円", "ろっぴゃくえん"),
        ("800円", "はっぴゃくえん"),
        ("百匹", "ひゃっぴき"),
        ("12人", "じゅうににん"),
        ("14人", "じゅうよにん"),
        ("30秒", "さんじゅうびょう"),
        ("3時間", "さんじかん"),
        ("4時間", "よじかん"),
        ("6か月", "ろっかげつ"),
        ("3ヶ月", "さんかげつ"),
        ("25度", "にじゅうごど"),
        ("12番", "じゅうにばん"),
    ] {
        let words = lookup(surface);
        assert_eq!(
            words.len(),
            1,
            "{surface}: {:?}",
            words
                .iter()
                .map(|w| (&w.word.term, &w.reading))
                .collect::<Vec<_>>()
        );
        assert_eq!(words[0].reading, expected, "{surface}");
    }
}

#[test]
fn persisted_overrides_restore_readings_and_romaji() {
    if !crate::reference::available() {
        return;
    }
    let s = "研究も行った。学校に行った。";
    let mut first = SentenceLinks::default();
    first.insert_cache(s.into(), analyze(s));
    let i = first
        .words(s)
        .unwrap()
        .iter()
        .position(|w| w.word.term == "行う")
        .unwrap();
    let saved_overrides = first.choose_reading(s, i, 0);
    assert_eq!(saved_overrides.len(), 1);

    let mut pinned = crate::sentences::Pinned::new(
        &Word::new("研究", "けんきゅう", "research", "Noun"),
        crate::sentences::Example::local(s, "Conducted research and went to school.", ""),
    );
    pinned.readings = saved_overrides;

    let mut restored = SentenceLinks::default();
    restored.sync_overrides(&[pinned]);
    assert_eq!(restored.reading_for(s, "行く"), Some("いった"));
    let romaji = restored.romaji(s);
    assert_eq!(romaji.matches("itta").count(), 2, "{romaji}");
    assert!(restored.matches_transcript(s, "けんきゅうもいった。がっこうにいった。"));
}

#[test]
fn sentence_romaji_regression_cases() {
    if !crate::reference::available() {
        return;
    }
    for (sentence, expected) in [
        ("ハリー・ポッター", "harii pottaa"),
        ("ピーター・パン", "piitaa pan"),
        ("東京・大阪", "toukyou oosaka"),
        ("【重要】お知らせ。", "【juuyou】 oshirase."),
        ("120000", "juu ni man"),
        ("10000000", "issenman"),
        ("1000000000000", "itchou"),
        ("8000000000000", "hatchou"),
        ("10000000000000", "jutchou"),
        ("-5", "-5"),
        ("$100", "$100"),
        ("42%", "42%"),
        ("No.5", "No.5"),
        ("３／４", "３／４"),
        ("食べませんでした。", "tabemasen deshita."),
        ("勉強しませんでした。", "benkyou shimasen deshita."),
        ("来ませんでした。", "kimasen deshita."),
        ("静かだった。", "shizuka datta."),
        ("死にそうだ。", "shinisou da."),
    ] {
        let actual = sentence_romaji(sentence, &lookup(sentence));
        assert_eq!(actual, expected, "{sentence}");
    }
    for kana_expr in ["をつうじて", "をめぐって"] {
        let actual = sentence_romaji(kana_expr, &lookup(kana_expr));
        assert!(
            actual.starts_with("o "),
            "{kana_expr}: expected leading 'o ', got {actual:?}"
        );
    }
    let die_want = sentence_romaji("死にたい。", &lookup("死にたい。"));
    assert!(!die_want.starts_with("shi ni"), "unexpected split: {die_want}");
}

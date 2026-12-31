//! Local reading preferences for ambiguous dictionary entries.
//! Each hint still has to match an attested spelling, sense and verb class.

use super::Word;
use wana_kana::IsJapaneseChar;

pub(super) fn numeral(c: char) -> bool {
    c.is_numeric() || "〇零一二三四五六七八九十百千万億兆".contains(c)
}

fn starts(text: &str, prefixes: &str) -> bool {
    prefixes
        .split_ascii_whitespace()
        .any(|p| text.starts_with(p))
}

fn ends(text: &str, suffixes: &str) -> bool {
    suffixes.split_ascii_whitespace().any(|s| text.ends_with(s))
}

const GAP_OBJECTS: &str = "心を 穴を 隙間を すき間を 溝を 差を 空白を 空欄を 空所を 距離を";

// A shorter noun inside a compound can suggest the wrong reading,
// e.g. 今日の日本語の授業 and 人気のない道具.
fn starts_with_noun(text: &str, nouns: &str) -> bool {
    nouns.split_ascii_whitespace().any(|noun| {
        text.strip_prefix(noun)
            .is_some_and(|tail| !tail.starts_with(|ch: char| ch.is_kanji()))
    })
}

// Look only at the nearest few words in this clause. Punctuation and
// another occurrence of the same spelling stop evidence from carrying over.
fn nearby(before: &str, after: &str, term: &str, cues: &str) -> bool {
    let boundary = |ch: char| !ch.is_alphanumeric() && ch != '々';
    let start = before.char_indices().rev().nth(7).map_or(0, |(i, _)| i);
    let end = after.char_indices().nth(8).map_or(after.len(), |(i, _)| i);
    let left = before[start..].rsplit(boundary).next().unwrap_or_default();
    let right = after[..end].split(boundary).next().unwrap_or_default();
    let left = left.rsplit_once(term).map_or(left, |(_, rest)| rest);
    let right = right.split_once(term).map_or(right, |(rest, _)| rest);
    cues.split_ascii_whitespace()
        .any(|cue| left.contains(cue) || right.contains(cue))
}

pub(super) fn reading(text: &str, before: &str, after: &str) -> &'static str {
    let near = |cues| nearby(before, after, text, cues);
    match text {
        "何" if after.starts_with(['だ', 'で', 'の']) => "なん",
        "何時" if clock_question(after) => "なんじ",
        "頃" if before.ends_with('時') => "ごろ",
        "何分" if !starts(after, "にも にせよ の 、") => "なんぷん",
        "彼" => "かれ",
        // JMdict restricts the figurative "near future" sense to あす.
        "明日" if starts(after, "へ続 へと続 につなが へつなが への希望 への扉") => {
            "あす"
        }
        "今日"
            if starts_with_noun(
                after,
                "の日本 の社会 の世界 の経済 の技術 の発展 の姿 のような社会",
            ) =>
        {
            "こんにち"
        }
        "中" if [
            "休憩", "授業", "会議", "仕事", "食事", "勉強", "調査", "作業", "営業", "運転", "旅行",
            "勤務", "工事", "試合",
        ]
        .iter()
        .any(|activity| before.ends_with(activity)) =>
        {
            "ちゅう"
        }
        "人気" if deserted_place(after) => "ひとけ",
        "市場" if after.starts_with('へ') || starts(after, "に行 で買 で魚 の跡地") => "いちば",
        "市場" if near("株式 為替 経済 投資 金融 全面安 下落 盛り返 参入 シェア 需要 取引") => {
            "しじょう"
        }
        "生物" if perishable(before, after) => "なまもの",
        "上手" if spatial_side(before, after, "下手") => "かみて",
        "下手" if spatial_side(before, after, "上手") => "しもて",
        "下手" if !starts(after, "に出 投げ 回し") => "へた",
        "根元" => "ねもと",
        "一日" | "１日" if first_of_month(before, after) => "ついたち",
        "一日" | "１日" => "いちにち",
        "一月" => "いちがつ",
        "時" if before.ends_with(numeral) => "じ",
        "人前" if before.ends_with(numeral) => "にんまえ",
        "人前" => "ひとまえ",
        "分" if portion(before) || (before.ends_with(numeral) && after.starts_with('の')) => {
            "ぶん"
        }
        "間" if before.ends_with(['分', '秒', '日', '年', '週', '月']) => "かん",
        "空" if before.ends_with("青い")
            || before.ends_with("夜の")
            || starts(
                after,
                "を見 を飛 を仰 を舞 から降 が晴 が暗 が青 は青 に雲 に星 に浮 に向 高く の色",
            ) =>
        {
            "そら"
        }
        "一行" if starts(after, "は が の中") && !near("文章 原稿 書く 書い 読む 読ん 詩 行目") => {
            "いっこう"
        }
        "大分" if starts(after, "へ に行 に住 に着 から 駅 県 市 空港") => {
            "おおいた"
        }
        "最中" if !before.ends_with('の') && near("甘い 和菓子 土産 食べ 買う 買っ あんこ") => {
            "もなか"
        }
        "寒気" if near("流れ込 寒波 上空 南下 大陸 冬型") => "かんき",
        "その後" if after.starts_with('、') && (before.is_empty() || before.ends_with('。')) => {
            "そのご"
        }
        _ => predicate(text, before, after),
    }
}

// A calendar month can attach directly or through の. A duration such as
// 一か月 isn't a calendar month, and 一日分 still measures a quantity.
fn first_of_month(before: &str, after: &str) -> bool {
    let month = before.strip_suffix('の').unwrap_or(before);
    let Some(prefix) = month.strip_suffix('月') else {
        return false;
    };
    if starts(after, "中 間 分 かけて ずつ あたり 当たり おき") {
        return false;
    }
    if prefix.ends_with(numeral) {
        return true;
    }
    ends(prefix, "今 来 先 毎 翌 同 前 当 次 正")
        && (before.ends_with('の') || !starts(after, "だけ ほど ぐらい くらい"))
}

// Use the same cues for a dictionary form and its conjugations.
pub(super) fn predicate(term: &str, before: &str, after: &str) -> &'static str {
    match term {
        "入る" if before.ends_with("気に") => "いる",
        "入る" if before.ends_with(['が', 'に', 'へ']) || starts(after, "きた くる 来") => {
            "はいる"
        }
        "注ぐ"
            if ["茶を", "酒を", "ビールを", "ワインを", "飲み物を"]
                .iter()
                .any(|drink| before.ends_with(drink)) =>
        {
            "つぐ"
        }
        "注ぐ" => "そそぐ",
        // Distinguish opening something from a door opening by itself.
        "開ける" if before.ends_with('を') => "あける",
        "開く" if before.ends_with('を') => "ひらく",
        "開く" if let Some(subject) = before.strip_suffix(['が', 'は', 'も']) => {
            if ends(subject, "花 蕾 つぼみ 花びら 翼 傘 花弁") {
                "ひらく"
            } else {
                "あく"
            }
        }
        "埋める" if ends(before, "顔を 身を") => "うずめる",
        "埋める"
            if ends(before, GAP_OBJECTS)
                || ends(before, "不足を 損を 空きを 寂しさを 骨を 宝を") =>
        {
            "うめる"
        }
        "空く" if starts(after, "腹 お腹 おなか") => "すく",
        "空く" if starts(after, "カップ 席 部屋 時間 心 穴 隙間 すき間") => "あく",
        "空く" if nearby(before, "", "空", "腹 おなか 電車 道路 店内 時間帯") => {
            "すく"
        }
        "空く" if nearby(before, "", "空", "席 椅子 時間 予定 放課後 穴 隙間 部屋") => {
            "あく"
        }
        "辛い"
            if starts(
                after,
                "仕事 経験 試験 思い 一生 記憶 過去 体験 現実 別れ 日々",
            ) =>
        {
            "つらい"
        }
        "辛い"
            if nearby(
                before,
                after,
                "辛",
                "料理 味 カレー からし 唐辛子 わさび 食物 食べ物 ラーメン キムチ 舌 採点 点が",
            ) =>
        {
            "からい"
        }
        "辛い"
            if nearby(
                before,
                after,
                "辛",
                "仕事 別れ 経験 試験 練習 生活 人生 時差 一生 思い 気持ち 悲し 痛 病 ハード 記憶 過去 体験 現実 日々",
            ) =>
        {
            "つらい"
        }
        "分別"
            if starts(after, "する し され ごみ 収集")
                || nearby(before, after, term, "ごみ ゴミ 廃棄 資源 空き缶 リサイクル") =>
        {
            "ぶんべつ"
        }
        _ => "",
    }
}

// The breakdown displays only the first gloss. Promote an existing JMdict
// sense when the surrounding phrase distinguishes it, keeping all alternatives.
pub(super) fn prioritize_gloss(word: &mut Word, before: &str, after: &str) {
    let cue = match (word.term.as_str(), word.reading.as_str()) {
        ("と", "と")
            if starts(after, "歩 一緒 行っ 出かけ 遊 会っ 旅し")
                && ends(before, "君 彼 彼女 友達 友人 家族 仲間 母 父") =>
        {
            "together with"
        }
        ("空く", "あく") if starts(after, "カップ 心") => "to be empty",
        ("空く", "あく") if starts(after, "席 部屋 時間") => "to be vacant",
        ("空く", "すく")
            if starts(after, "腹 お腹 おなか") || nearby(before, "", "空", "腹 おなか") =>
        {
            "hungry"
        }
        ("埋める", "うめる") if ends(before, GAP_OBJECTS) => "a gap",
        _ => return,
    };
    if let Some(index) = word
        .meanings
        .iter()
        .position(|meaning| meaning.contains(cue))
    {
        word.meanings[..=index].rotate_right(1);
    }
}

pub(super) fn clock_question(after: &str) -> bool {
    !after.starts_with("までも") && starts(after, "から まで くらい ごろ に で だ 頃 半 ？ ?")
}

pub(super) fn portion(before: &str) -> bool {
    before.ends_with([
        '日', '週', '月', '年', '間', '人', '回', '食', '杯', '枚', '個', '円',
    ])
}

pub(super) fn minutes(before: &str, after: &str) -> bool {
    if before.ends_with('時') {
        return true;
    }
    if starts(after, "な だ に では です でし の一") {
        return false;
    }
    starts(
        after,
        "間 後 前 ぐらい ほど 以内 遅 待 経 かか 歩 早 で着 で到着",
    ) || before.ends_with('約')
        || before.ends_with("あと")
}

fn perishable(before: &str, after: &str) -> bool {
    if starts(after, "を研究 を観察 を調 の研究 の進化 の学習") {
        return false;
    }
    starts(after, "を食べ を冷 を売 を買 の賞味 の消費期限")
        || nearby(
            before,
            after,
            "生物",
            "冷蔵 冷凍 生鮮 刺身 食品 消費期限 賞味期限 要冷 食中毒",
        )
        || (after.starts_with("を扱") && nearby(before, "", "生物", "店 市場 スーパー 売り場"))
}

fn deserted_place(after: &str) -> bool {
    let Some(noun) = ["のない", "の無い", "がない", "が無い"]
        .iter()
        .find_map(|prefix| after.strip_prefix(prefix))
    else {
        return false;
    };
    let rest = noun.trim_start_matches(|c: char| c.is_kanji() || c.is_katakana());
    if rest.len() < noun.len() && rest.starts_with("の跡地") {
        return true;
    }
    starts_with_noun(
        noun,
        "道 山道 通り 路地 街 場所 所 公園 森 部屋 家 駅 建物 廊下 広場 境内 海岸 市場 神社 寺 寺院 校舎",
    )
}

// Motion from or towards one side can also disambiguate the other side
// mentioned earlier in the same clause. Comparative より alone is insufficient.
fn spatial_side(before: &str, after: &str, opposite: &str) -> bool {
    let motion = |tail: &str| {
        !tail.starts_with("に出")
            && ["より", "から", "に", "へ"].iter().any(|particle| {
                tail.strip_prefix(particle).is_some_and(|verb| {
                    verb.starts_with(['現', '出', '入', '来', '去', '向', '移', '登', '退'])
                })
            })
    };
    after.starts_with('へ')
        || before.ends_with("舞台の")
        || (before.ends_with(&format!("舞台の{opposite}と")))
        || motion(after)
        || ((after.starts_with(['の', 'と']) || after.starts_with("から"))
            && after
                .split(|c: char| !c.is_kana() && !c.is_kanji())
                .next()
                .and_then(|clause| clause.split_once(opposite))
                .is_some_and(|(_, tail)| motion(tail)))
}

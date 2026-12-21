#[derive(Clone, Copy)]
pub enum Group {
    Polite,
    Negative,
    Past,
    Conditional,
    Potential,
    Voice,
    TeForm,
    Commands,
    Volitional,
    Honorific,
    Contraction,
    Irrealis,
    Continuative,
    Terminal,
    Attributive,
    Realis,
}

impl Group {
    pub const OPTIONS: &[(Self, &str)] = &[
        (Self::Irrealis, "未然形 · Irrealis"),
        (Self::Continuative, "連用形 · Continuative"),
        (Self::Terminal, "終止形 · Terminal"),
        (Self::Attributive, "連体形 · Attributive"),
        (Self::Realis, "已然形 · Realis"),
        (Self::Polite, "Polite"),
        (Self::Negative, "Negative"),
        (Self::Past, "Past"),
        (Self::Conditional, "Conditionals"),
        (Self::Potential, "Potential"),
        (Self::Voice, "Passive and causative"),
        (Self::TeForm, "て-form constructions"),
        (Self::Commands, "Commands and requests"),
        (Self::Volitional, "Volitional"),
        (Self::Honorific, "Honorific and humble"),
        (Self::Contraction, "Contractions"),
    ];

    pub const fn bit(self) -> i32 {
        1 << self as u32
    }
}

pub fn common(label: &str) -> i32 {
    use Group::*;
    label.split_ascii_whitespace().fold(0, |groups, word| {
        groups
            | match word {
                "polite" => Polite.bit(),
                "negative" => Negative.bit(),
                "past" => Past.bit(),
                "conditional" => Conditional.bit(),
                "potential" => Potential.bit(),
                "passive" | "causative" | "causative-passive" => Voice.bit(),
                "te-form" => TeForm.bit(),
                "imperative" => Commands.bit(),
                "volitional" => Volitional.bit(),
                _ => 0,
            }
    })
}

// Use the inventory row number so the grouping follows the pattern when its
// spelling, reading, or English gloss changes.
pub(super) fn inventory(number: usize) -> i32 {
    use Group::*;
    let mut groups = 0;
    let mut add = |group: Group, applies: bool| {
        if applies {
            groups |= group.bit();
        }
    };
    add(
        Polite,
        matches!(number, 31..=38 | 92 | 158 | 261..=262 | 312 | 392..=393 | 397..=399 | 405),
    );
    add(
        Negative,
        matches!(number,
            1 | 12 | 19..=20 | 32 | 34 | 40..=52 | 55..=58 | 103..=105 | 115 | 118
            | 124 | 126 | 133 | 135 | 137 | 139..=155 | 170..=171 | 178 | 180 | 183
            | 189..=194 | 201..=204 | 208 | 212 | 240..=243 | 259 | 266..=270 | 281 | 283
            | 287..=288 | 294 | 298..=301 | 303 | 326..=332 | 335..=336 | 347..=349
            | 353..=356 | 364..=365 | 368 | 376..=380 | 387..=388 | 391..=393 | 396..=398 | 403..=404 | 408
        ),
    );
    add(
        Past,
        matches!(number,
            33..=34 | 43 | 79 | 93..=98 | 107 | 136..=137 | 155 | 162..=163 | 166 | 168..=169
            | 171 | 174 | 182 | 190 | 194..=195 | 213..=218 | 225 | 234 | 258 | 265..=267
            | 275..=276 | 279..=280 | 282..=283
            | 291 | 337..=345 | 357..=362 | 384 | 391 | 393 | 400..=404
        ),
    );
    add(
        Conditional,
        matches!(number,
            37 | 44..=45 | 50..=52 | 65..=66 | 89..=91 | 96 | 111..=113 | 138 | 141 | 144
            | 151..=152 | 155 | 172 | 176 | 178 | 186..=188 | 193..=194 | 211 | 224 | 253..=255 | 270 | 278
            | 286 | 292 | 295..=296 | 298 | 302 | 321 | 337..=338 | 347 | 350
            | 351..=363 | 373 | 394..=396
        ),
    );
    add(
        Potential,
        matches!(number, 4 | 67 | 125..=126 | 180 | 191 | 199 | 304..=305 | 349..=350 | 366..=368 | 402..=403),
    );
    add(
        Voice,
        matches!(number, 59..=63 | 199..=200 | 264..=265 | 306 | 317 | 366..=370 | 374 | 399 | 404),
    );
    add(
        TeForm,
        matches!(number, 36 | 42 | 47..=49 | 69..=92 | 151..=152 | 156..=180 | 195..=196
            | 286..=297 | 317..=318 | 346 | 382..=384 | 399),
    );
    add(
        Commands,
        matches!(number, 1 | 38..=39 | 64 | 81 | 85..=87 | 105 | 150 | 158..=159 | 194 | 198 | 240
            | 293..=294 | 303 | 311..=312 | 389 | 397..=399),
    );
    add(
        Volitional,
        matches!(number, 12 | 35 | 68 | 161 | 181..=188 | 375 | 385),
    );
    add(
        Honorific,
        matches!(number, 53..=54 | 156..=157 | 197 | 199..=200 | 256..=265 | 307..=320 | 384),
    );
    add(
        Contraction,
        matches!(number, 20 | 49 | 52 | 63 | 77..=78 | 167..=168 | 173..=174 | 195..=196
            | 286..=306 | 382..=384 | 390 | 405..=408),
    );
    groups
}

pub fn joins_mora(c: char) -> bool {
    matches!(
        c,
        'ゃ' | 'ゅ' | 'ょ' | 'ぁ' | 'ぃ' | 'ぅ' | 'ぇ' | 'ぉ' | 'ゎ'
    )
}

pub fn mora_count(reading: &str) -> usize {
    reading
        .chars()
        .enumerate()
        .filter(|(i, c)| *i == 0 || !joins_mora(*c))
        .count()
}

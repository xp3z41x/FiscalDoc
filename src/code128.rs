const START_A: usize = 103;
const START_C: usize = 105;
const TO_C: usize = 99;
const TO_A: usize = 101;

const PATTERNS: [&str; 106] = [
    "212222", "222122", "222221", "121223", "121322", "131222", "122213", "122312", "132212", "221213", "221312",
    "231212", "112232", "122132", "122231", "113222", "123122", "123221", "223211", "221132", "221231", "213212",
    "223112", "312131", "311222", "321122", "321221", "312212", "322112", "322211", "212123", "212321", "232121",
    "111323", "131123", "131321", "112313", "132113", "132311", "211313", "231113", "231311", "112133", "112331",
    "132131", "113123", "113321", "133121", "313121", "211331", "231131", "213113", "213311", "213131", "311123",
    "311321", "331121", "312113", "312311", "332111", "314111", "221411", "431111", "111224", "111422", "121124",
    "121421", "141122", "141221", "112214", "112412", "122114", "122411", "142112", "142211", "241211", "221114",
    "413111", "241112", "134111", "111242", "121142", "121241", "114212", "124112", "124211", "411212", "421112",
    "421211", "212141", "214121", "412121", "111143", "111341", "131141", "114113", "114311", "411113", "411311",
    "113141", "114131", "311141", "411131", "211412", "211214", "211232",
];
const STOP: &str = "2331112";

pub fn encode(content: &str) -> Vec<u8> {
    symbols(content.as_bytes())
        .into_iter()
        .map(|symbol| PATTERNS[symbol])
        .chain([STOP])
        .flat_map(|pattern| pattern.bytes().map(|b| b - b'0'))
        .collect()
}

fn symbols(text: &[u8]) -> Vec<usize> {
    let digits_from = |start: usize| text[start..].iter().take_while(|b| b.is_ascii_digit()).count();
    let mut in_c = digits_from(0) >= 2;
    let mut out = vec![if in_c { START_C } else { START_A }];
    let mut i = 0;
    while i < text.len() {
        let run = digits_from(i);
        if in_c {
            if run >= 2 {
                out.push(usize::from(text[i] - b'0') * 10 + usize::from(text[i + 1] - b'0'));
                i += 2;
                continue;
            }
            out.push(TO_A);
            in_c = false;
        } else if run >= 4 && run % 2 == 0 {
            out.push(TO_C);
            in_c = true;
            continue;
        }
        out.push(usize::from(text[i] - b' '));
        i += 1;
    }
    out.push(checksum(&out));
    out
}

fn checksum(symbols: &[usize]) -> usize {
    symbols.iter().enumerate().map(|(i, symbol)| symbol * i.max(1)).sum::<usize>() % 103
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decode(symbols: &[usize]) -> String {
        let mut in_c = symbols[0] == START_C;
        let mut out = String::new();
        for symbol in &symbols[1..symbols.len() - 1] {
            match (in_c, *symbol) {
                (true, TO_A) => in_c = false,
                (false, TO_C) => in_c = true,
                (true, pair) => out.push_str(&format!("{pair:02}")),
                (false, value) => out.push(char::from(value as u8 + b' ')),
            }
        }
        out
    }

    #[test]
    fn numeric_key_is_pure_subset_c() {
        let key = "35260712345678000195550010000012341000012345";
        let bars = encode(key);
        assert_eq!(bars.iter().map(|b| u32::from(*b)).sum::<u32>(), 11 * 24 + 13);
        assert_eq!(decode(&symbols(key.as_bytes())), key);
    }

    #[test]
    fn letters_switch_to_subset_a_and_stay_within_the_danfe_box() {
        for pattern in 0u32..4096 {
            let issuer: String = (0..12).map(|i| if pattern >> i & 1 == 1 { 'Z' } else { '7' }).collect();
            let text = format!("352607{issuer}35550010000012341000012345");
            let symbols = symbols(text.as_bytes());
            assert_eq!(decode(&symbols), text);
            assert!(symbols.len() * 11 + 13 <= 385, "{text}: {}", symbols.len() * 11 + 13);
        }
    }

    #[test]
    fn switches_between_c_and_a_with_codes_101_and_99() {
        assert_eq!(&symbols(b"5225AB8301")[..8], [105, 52, 25, 101, 33, 34, 99, 83]);
    }

    #[test]
    fn odd_digit_runs_leave_their_single_digit_in_subset_a() {
        assert_eq!(&symbols(b"521A12345678")[..10], [105, 52, 101, 17, 33, 99, 12, 34, 56, 78]);
        assert_eq!(&symbols(b"52A1234567")[..8], [105, 52, 101, 33, 17, 99, 23, 45]);
    }

    #[test]
    fn checksum_follows_the_published_example() {
        assert_eq!(checksum(&[105, 52, 25, 101, 33, 34, 99, 83]), 30);
    }

    #[test]
    fn every_pattern_has_eleven_modules_and_even_bars() {
        for (value, pattern) in PATTERNS.iter().enumerate() {
            let widths: Vec<u32> = pattern.chars().filter_map(|c| c.to_digit(10)).collect();
            assert_eq!(widths.len(), 6, "{value}");
            assert_eq!(widths.iter().sum::<u32>(), 11, "{value}");
            assert_eq!(widths.iter().step_by(2).sum::<u32>() % 2, 0, "{value}");
            assert_eq!(PATTERNS.iter().filter(|other| *other == pattern).count(), 1, "{value}");
        }
        assert_eq!(PATTERNS[99], "113141");
        assert_eq!(PATTERNS[101], "311141");
        assert_eq!(PATTERNS[START_C], "211232");
    }
}

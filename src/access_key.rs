use crate::format;

const LENGTH: usize = 44;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccessKey(String);

impl AccessKey {
    pub fn parse(value: &str) -> Option<Self> {
        let key = ["NFe", "CTe", "MDFe"].iter().find_map(|prefix| value.strip_prefix(prefix)).unwrap_or(value);
        let valid = key.len() == LENGTH
            && key
                .bytes()
                .enumerate()
                .all(|(i, b)| b.is_ascii_digit() || ((6..18).contains(&i) && b.is_ascii_uppercase()));
        valid.then(|| Self(key.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn grouped(&self) -> String {
        let mut out = String::with_capacity(LENGTH + 10);
        for (index, c) in self.0.chars().enumerate() {
            if index > 0 && index % 4 == 0 {
                out.push(' ');
            }
            out.push(c);
        }
        out
    }

    pub fn model(&self) -> &str {
        &self.0[20..22]
    }

    pub fn series(&self) -> String {
        format::series(&self.0[22..25])
    }

    pub fn number(&self) -> String {
        format::document_number(&self.0[25..34])
    }

    pub fn issuer(&self) -> &str {
        let field = &self.0[6..20];
        let series = &self.0[22..25];
        if self.model() == "55" && series.starts_with("89") {
            return "";
        }
        let personal = ("910".."970").contains(&series) || &self.0[34..35] == "3";
        match field.strip_prefix("000") {
            Some(cpf) if is_cpf(cpf) && (personal || !is_cnpj(field)) => cpf,
            _ => field,
        }
    }
}

pub fn check_digit(body: &str) -> usize {
    modulo_11(body.bytes().rev().enumerate().map(|(i, b)| usize::from(b - b'0') * (2 + i % 8)).sum())
}

fn modulo_11(sum: usize) -> usize {
    match sum % 11 {
        0 | 1 => 0,
        rest => 11 - rest,
    }
}

fn is_cnpj(value: &str) -> bool {
    has_check_digits(value, 9)
}

fn is_cpf(value: &str) -> bool {
    has_check_digits(value, usize::MAX)
}

fn has_check_digits(value: &str, max_weight: usize) -> bool {
    let digits: Vec<usize> = value.bytes().map(|b| usize::from(b - b'0')).collect();
    let body = digits.len() - 2;
    (body..digits.len()).all(|end| {
        let sum: usize = digits[..end]
            .iter()
            .rev()
            .enumerate()
            .map(|(i, digit)| digit * (2 + if max_weight == usize::MAX { i } else { i % (max_weight - 1) }))
            .sum();
        digits[end] == modulo_11(sum)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const NUMERIC: &str = "35260712345678000195550010000012341000012345";

    #[test]
    fn accepts_prefixed_numeric_and_alphanumeric_keys() {
        assert_eq!(AccessKey::parse(&format!("NFe{NUMERIC}")).unwrap().as_str(), NUMERIC);
        assert!(AccessKey::parse("35260712ABC34501DE35550010000012341000012345").is_some());
    }

    #[test]
    fn rejects_malformed_keys() {
        assert!(AccessKey::parse("").is_none());
        assert!(AccessKey::parse(&NUMERIC[1..]).is_none());
        assert!(AccessKey::parse(&format!("ID{NUMERIC}")).is_none());
        assert!(AccessKey::parse("35260712abc34501DE35550010000012341000012345").is_none());
        assert!(AccessKey::parse("3526071234567800019555001000001234100001234X").is_none());
    }

    #[test]
    fn exposes_its_parts() {
        let key = AccessKey::parse(NUMERIC).unwrap();
        assert_eq!(key.model(), "55");
        assert_eq!(key.series(), "1");
        assert_eq!(key.number(), "000.001.234");
        assert_eq!(key.issuer(), "12345678000195");
        assert!(key.grouped().starts_with("3526 0712 "));
    }

    #[test]
    fn issuer_follows_the_reserved_series_and_emission_types() {
        let issuer = |issuer, series, emission| {
            let key = format!("352607{issuer}55{series}000001234{emission}000012345");
            AccessKey::parse(&key).unwrap().issuer().to_owned()
        };
        assert_eq!(issuer("76416890000189", "890", 1), "");
        assert_eq!(issuer("00000123456797", "001", 3), "00123456797");
        assert_eq!(issuer("00000123456797", "920", 1), "00123456797");
        assert_eq!(issuer("00000123456797", "001", 1), "00000123456797");
    }

    #[test]
    fn check_digits_follow_the_published_examples() {
        assert_eq!(check_digit("5206043300991100250655012000000780026730161"), 5);
        assert!(is_cnpj("12ABC34501DE35"));
    }

    #[test]
    fn issuer_may_be_a_person() {
        let key = AccessKey::parse("35260700012345678909550010000012341000012345").unwrap();
        assert_eq!(key.issuer(), "12345678909");
        let bank = AccessKey::parse("35260700000000000191550010000012341000012345").unwrap();
        assert_eq!(bank.issuer(), "00000000000191");
        assert!(is_cnpj("00000000000191") && is_cpf("00000000191"));
        let farmer = AccessKey::parse("35260700000000000191559200000012341000012345").unwrap();
        assert_eq!(farmer.issuer(), "00000000191");
    }
}

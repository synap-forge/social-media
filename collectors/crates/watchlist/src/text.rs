//! Turning text into comparable words: lower case, accents removed, split on everything that is not a letter or digit.

/// Lower-cases a character and removes the accent from common Latin letters (`é` becomes `e`).
fn fold(c: char) -> char {
    match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' => 'a',
        'ç' | 'ć' | 'č' => 'c',
        'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ė' | 'ę' => 'e',
        'ì' | 'í' | 'î' | 'ï' | 'ī' => 'i',
        'ñ' | 'ń' => 'n',
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' => 'o',
        'ù' | 'ú' | 'û' | 'ü' | 'ū' => 'u',
        'ý' | 'ÿ' => 'y',
        'š' | 'ś' => 's',
        'ž' | 'ź' | 'ż' => 'z',
        'ł' => 'l',
        other => other,
    }
}

/// The words of `text`, normalized. `"Montréal, QC!"` gives `["montreal", "qc"]`.
pub(crate) fn words(text: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut current = String::new();
    for c in text.chars() {
        if c.is_alphanumeric() {
            for lower in c.to_lowercase() {
                current.push(fold(lower));
            }
        } else if !current.is_empty() {
            words.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        words.push(current);
    }
    words
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lowercases_folds_accents_and_splits() {
        assert_eq!(words("Montréal, QC!"), ["montreal", "qc"]);
        assert_eq!(words("  New   York-City "), ["new", "york", "city"]);
        assert_eq!(words("MÉXICO"), ["mexico"]);
        assert_eq!(words("Zürich"), ["zurich"]);
    }

    #[test]
    fn empty_and_punctuation_only_give_no_words() {
        assert!(words("").is_empty());
        assert!(words(" !?… ").is_empty());
    }

    #[test]
    fn keeps_digits_and_other_scripts() {
        assert_eq!(words("route 66"), ["route", "66"]);
        assert_eq!(words("東京 は 雨"), ["東京", "は", "雨"]);
    }
}

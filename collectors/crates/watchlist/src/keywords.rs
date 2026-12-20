use crate::error::{LoadError, line_of};
use crate::text::words;
use event_model::codes::{LanguageCode, TopicCode};
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawKeywords {
    language: String,
    topics: BTreeMap<String, Vec<String>>,
}

#[derive(Debug)]
struct LanguageKeywords {
    /// Normalized phrase to topic.
    phrases: HashMap<String, TopicCode>,
    max_words: usize,
}

/// The weather keywords of every language, grouped by topic.
#[derive(Debug, Default)]
pub struct Keywords {
    languages: BTreeMap<LanguageCode, LanguageKeywords>,
}

impl Keywords {
    /// Loads every `*.json` file in `dir`, one per language.
    pub fn load_dir(dir: &Path) -> Result<Self, LoadError> {
        let entries = std::fs::read_dir(dir)
            .map_err(|e| LoadError::new(dir, None, format!("cannot read the folder: {e}")))?;
        let mut files: Vec<_> = entries
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "json"))
            .collect();
        files.sort();
        if files.is_empty() {
            return Err(LoadError::new(dir, None, "no keyword files (*.json) found"));
        }
        let mut keywords = Keywords::default();
        for file in files {
            let text = std::fs::read_to_string(&file)
                .map_err(|e| LoadError::new(&file, None, format!("cannot read: {e}")))?;
            keywords.add_file(&text, &file)?;
        }
        Ok(keywords)
    }

    /// Parses one language file. The file name (without `.json`) must equal its `language` field.
    pub fn add_file(&mut self, text: &str, file: &Path) -> Result<(), LoadError> {
        let raw: RawKeywords =
            serde_json::from_str(text).map_err(|e| LoadError::from_json(file, &e))?;
        let at = |needle: &str| line_of(text, needle, 0);
        let language = LanguageCode::new(raw.language.as_str()).map_err(|e| {
            LoadError::new(
                file,
                at("\"language\""),
                format!("language {:?}: {e}", raw.language),
            )
        })?;
        if file.file_stem().and_then(|s| s.to_str()) != Some(language.as_str()) {
            return Err(LoadError::new(
                file,
                at("\"language\""),
                format!("the file is for language {language}, so it must be named {language}.json"),
            ));
        }
        if self.languages.contains_key(&language) {
            return Err(LoadError::new(
                file,
                at("\"language\""),
                format!("language {language} appears in two files"),
            ));
        }
        if raw.topics.is_empty() {
            return Err(LoadError::new(file, at("\"topics\""), "no topics"));
        }
        let mut phrases: HashMap<String, TopicCode> = HashMap::new();
        let mut max_words = 1;
        for (topic_name, terms) in &raw.topics {
            let topic = TopicCode::new(topic_name.as_str()).map_err(|e| {
                LoadError::new(
                    file,
                    at(&format!("\"{topic_name}\"")),
                    format!("topic {topic_name:?}: {e}"),
                )
            })?;
            if terms.is_empty() {
                return Err(LoadError::new(
                    file,
                    at(&format!("\"{topic_name}\"")),
                    format!("topic {topic_name} has no keywords"),
                ));
            }
            for term in terms {
                let normalized = words(term);
                if normalized.is_empty() {
                    return Err(LoadError::new(
                        file,
                        at(&format!("\"{term}\"")),
                        format!("empty keyword {term:?} in topic {topic_name}"),
                    ));
                }
                max_words = max_words.max(normalized.len());
                let phrase = normalized.join(" ");
                match phrases.insert(phrase.clone(), topic.clone()) {
                    Some(other) if other != topic => {
                        return Err(LoadError::new(
                            file,
                            line_of(text, &format!("\"{term}\""), 0),
                            format!(
                                "keyword {phrase:?} is in both topic {other} and topic {topic}"
                            ),
                        ));
                    }
                    _ => {}
                }
            }
        }
        self.languages
            .insert(language, LanguageKeywords { phrases, max_words });
        Ok(())
    }

    pub fn has_language(&self, language: &LanguageCode) -> bool {
        self.languages.contains_key(language)
    }

    pub fn languages(&self) -> impl Iterator<Item = &LanguageCode> {
        self.languages.keys()
    }

    /// The topics whose keywords appear in `text`, in order of first appearance, each once. Empty for an unknown language.
    /// The text is only read; nothing is kept.
    pub fn topics_in(&self, language: &LanguageCode, text: &str) -> Vec<TopicCode> {
        let Some(lang) = self.languages.get(language) else {
            return Vec::new();
        };
        let tokens = words(text);
        let mut found: Vec<TopicCode> = Vec::new();
        let mut key = String::new();
        let mut i = 0;
        while i < tokens.len() {
            let mut advanced = 1;
            for len in (1..=lang.max_words.min(tokens.len() - i)).rev() {
                key.clear();
                key.push_str(&tokens[i]);
                for token in &tokens[i + 1..i + len] {
                    key.push(' ');
                    key.push_str(token);
                }
                if let Some(topic) = lang.phrases.get(&key) {
                    if !found.contains(topic) {
                        found.push(topic.clone());
                    }
                    advanced = len;
                    break;
                }
            }
            i += advanced;
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EN: &str = r#"{
  "language": "en",
  "topics": {
    "storm": ["storm", "thunderstorm", "lightning"],
    "wind": ["wind", "windy", "gust"],
    "heat": ["heat", "heat wave", "heatwave"]
  }
}"#;

    fn en() -> Keywords {
        let mut k = Keywords::default();
        k.add_file(EN, Path::new("en.json")).unwrap();
        k
    }

    fn lang(c: &str) -> LanguageCode {
        LanguageCode::new(c).unwrap()
    }

    fn names(topics: Vec<TopicCode>) -> Vec<String> {
        topics.into_iter().map(|t| t.to_string()).collect()
    }

    #[test]
    fn finds_topics_once_in_order() {
        let k = en();
        let t = names(k.topics_in(
            &lang("en"),
            "Windy today, and a Storm is coming. More wind tomorrow!",
        ));
        assert_eq!(t, ["wind", "storm"]);
    }

    #[test]
    fn prefers_the_longer_phrase() {
        let k = en();
        assert_eq!(names(k.topics_in(&lang("en"), "a heat wave")), ["heat"]);
    }

    #[test]
    fn nothing_for_unrelated_text_or_an_unknown_language() {
        let k = en();
        assert!(k.topics_in(&lang("en"), "nice sandwich").is_empty());
        assert!(k.topics_in(&lang("fr"), "storm").is_empty());
        assert!(!k.has_language(&lang("fr")));
    }

    fn add(text: &str, name: &str) -> Result<(), LoadError> {
        Keywords::default().add_file(text, Path::new(name))
    }

    #[test]
    fn the_file_name_must_match_the_language() {
        let e = add(EN, "fr.json").unwrap_err();
        assert!(e.message.contains("must be named en.json"), "{e}");
        assert_eq!(e.line, Some(2));
    }

    #[test]
    fn rejects_a_bad_language_code_topic_and_empty_keyword() {
        assert!(add(&EN.replace("\"en\"", "\"English\""), "English.json").is_err());
        assert!(add(&EN.replace("\"storm\":", "\"Big Storm\":"), "en.json").is_err());
        assert!(add(&EN.replace("\"lightning\"", "\"  \""), "en.json").is_err());
        assert!(
            add(
                &EN.replace("[\"storm\", \"thunderstorm\", \"lightning\"]", "[]"),
                "en.json"
            )
            .is_err()
        );
        assert!(add(r#"{"language":"en","topics":{}}"#, "en.json").is_err());
    }

    #[test]
    fn a_keyword_cannot_be_in_two_topics() {
        let e = add(&EN.replace("\"gust\"", "\"storm\""), "en.json").unwrap_err();
        assert!(e.message.contains("both topic"), "{e}");
        assert!(e.line.is_some());
    }

    #[test]
    fn two_files_for_one_language_are_rejected() {
        let mut k = en();
        let e = k.add_file(EN, Path::new("en.json")).unwrap_err();
        assert!(e.message.contains("two files"));
    }

    #[test]
    fn unknown_fields_are_rejected() {
        assert!(
            add(
                &EN.replace("\"topics\"", "\"extra\": 1, \"topics\""),
                "en.json"
            )
            .is_err()
        );
    }
}

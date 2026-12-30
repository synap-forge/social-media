//! What may be shown of a post. The page is public and the text is a real person's, so anything that could point to
//! someone is masked, and posts with blocked terms or piles of hashtags are left out altogether.

use std::collections::HashSet;
use std::sync::LazyLock;

/// Posts older than this are not shown.
pub const KEEP_MS: i64 = 24 * 3_600_000;
/// The newest posts listed for a city.
pub const PER_CITY: usize = 50;
/// Posts on one page of a category.
pub const PER_PAGE: usize = 100;
/// The closest posts a search answers with.
pub const PER_SEARCH: usize = 20;
/// More hashtags than this is advertising, often naming many cities.
const MAX_HASHTAGS: usize = 8;

static BLOCKED: LazyLock<HashSet<String>> = LazyLock::new(|| {
    include_str!("blocked.txt")
        .lines()
        .filter(|l| !l.starts_with('#'))
        .flat_map(str::split_whitespace)
        .map(str::to_lowercase)
        .collect()
});

/// The same rule as the summary job: whole words, and long or Asian terms anywhere.
fn blocked(text: &str) -> bool {
    let lower = text.to_lowercase();
    let word = lower
        .split(|c: char| !c.is_alphanumeric())
        .any(|w| BLOCKED.contains(w));
    // Spaces are dropped first, so a term split by one does not get through.
    let joined: String = lower.split_whitespace().collect();
    word || BLOCKED
        .iter()
        .filter(|b| b.chars().next().is_some_and(|c| c > '\u{2E7F}'))
        .any(|b| joined.contains(&b.to_lowercase()))
}

/// Handles, links and email addresses are replaced.
fn mask_token(token: &str) -> String {
    let lower = token.to_lowercase();
    if let Some(at) = lower
        .find("http://")
        .or_else(|| lower.find("https://"))
        .or_else(|| lower.find("www."))
    {
        // Lower-casing keeps byte positions for the ASCII prefixes searched for, unless earlier letters changed length.
        let before = token.get(..at).unwrap_or("");
        return format!("{before}[link]");
    }
    if token.contains(['@', '＠']) {
        return "@…".into();
    }
    let host = lower.split('/').next().unwrap_or("");
    let is_domain = host.rsplit_once('.').is_some_and(|(name, end)| {
        name.chars().any(|c| c.is_ascii_alphabetic())
            && end.len() >= 2
            && end.chars().all(|c| c.is_ascii_alphabetic())
    });
    if is_domain && (lower.contains('/') || host.ends_with(".social") || host.ends_with(".com")) {
        return "[link]".into();
    }
    token.to_string()
}

/// The text as it may be shown, or `None` when the post is not to be shown.
pub fn shown(text: &str) -> Option<String> {
    if text.matches(['#', '＃']).count() > MAX_HASHTAGS || blocked(text) {
        return None;
    }
    let masked: String = text
        .split_inclusive(char::is_whitespace)
        .map(|piece| {
            let token = piece.trim_end_matches(char::is_whitespace);
            format!("{}{}", mask_token(token), &piece[token.len()..])
        })
        .collect();
    Some(masked.trim().to_string()).filter(|t| !t.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masks_what_could_point_to_someone() {
        assert_eq!(
            shown("Snow in Oslo, says @ann.bsky.social and bo@example.org").unwrap(),
            "Snow in Oslo, says @… and @…"
        );
        assert_eq!(
            shown("see https://x.example/a?b=1 or news.example.com/story, ann.bsky.social\nok.")
                .unwrap(),
            "see [link] or [link] [link]\nok."
        );
        assert_eq!(
            shown("東京は雪https://x.example/a").unwrap(),
            "東京は雪[link]"
        );
    }

    #[test]
    fn leaves_out_blocked_and_spam_posts() {
        assert!(shown("free PORN here").is_none());
        assert!(shown("NOW IN TOWN #tgirllover #Shemale").is_none());
        assert!(shown("a talk on #transgender rights").is_some());
        assert!(shown("東京でセ ックス").is_none());
        assert!(shown("#a #b #c #d #e #f #g #h #i").is_none());
        // A blocked word inside another word does not count.
        assert!(shown("Sussex and Essex").is_some());
    }

    #[test]
    fn blocks_everything_the_summary_job_blocks() {
        let job = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../flink-jobs/city-summary/src/main/resources/blocked.txt");
        for term in std::fs::read_to_string(job)
            .unwrap()
            .lines()
            .filter(|l| !l.starts_with('#'))
            .flat_map(str::split_whitespace)
        {
            assert!(BLOCKED.contains(&term.to_lowercase()), "{term}");
        }
    }
}

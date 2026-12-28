package dev.synapforge.social.city;

import java.io.BufferedReader;
import java.io.IOException;
import java.io.InputStreamReader;
import java.io.Serializable;
import java.io.UncheckedIOException;
import java.nio.charset.StandardCharsets;
import java.text.Normalizer;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Set;
import java.util.stream.Collectors;
import java.util.regex.Pattern;

/**
 * Which tracked cities a post is about, from its text and hashtags only. Precision comes first: a name in lower case is
 * not matched, and names that are also people or ordinary words need more than the name (see cities.tsv).
 */
public final class CityMatcher implements Serializable {
    private static final long serialVersionUID = 1L;

    /** {@code matchedBy} is text, hashtag or both. */
    public record Match(String placeId, String matchedBy) {}

    private enum Policy { PLAIN, CONTEXT, STRICT }

    private record City(String id, Policy policy, Set<String> regions, Set<String> notBefore, Set<String> notAfter)
            implements Serializable {}

    private static final Pattern WORD = Pattern.compile("[\\p{L}\\p{M}]+(?:['’-][\\p{L}\\p{M}]+)*");
    private static final Pattern MARKS = Pattern.compile("\\p{Mn}+");
    private static final Set<String> PLACE_WORDS =
            Set.of("in", "near", "from", "visiting", "downtown", "across", "around", "en", "à", "a");
    private static final int LONGEST_NAME = 4;

    private final Map<String, List<City>> byName = new HashMap<>();
    private final Map<String, List<City>> byTag = new HashMap<>();
    /** Names in scripts without spaces between words are searched anywhere in the text. */
    private final Map<String, City> anywhere = new LinkedHashMap<>();
    private Pattern excluded;

    public static CityMatcher load() {
        var matcher = new CityMatcher();
        lines("/cities.tsv").forEach(matcher::add);
        matcher.excluded = Pattern.compile(
                lines("/excluded.txt").stream().map(Pattern::quote).collect(Collectors.joining("|")),
                Pattern.CASE_INSENSITIVE | Pattern.UNICODE_CASE);
        return matcher;
    }

    private static List<String> lines(String resource) {
        try (var in = new BufferedReader(
                new InputStreamReader(CityMatcher.class.getResourceAsStream(resource), StandardCharsets.UTF_8))) {
            return in.lines().filter(line -> !line.isBlank() && !line.startsWith("#")).toList();
        } catch (IOException e) {
            throw new UncheckedIOException(e);
        }
    }

    private void add(String line) {
        String[] f = line.split("\t", -1);
        var city = new City(f[0], Policy.valueOf(f[1].toUpperCase(Locale.ROOT)), folded(f[3]), folded(f[5]), folded(f[6]));
        for (String name : list(f[2])) {
            if (name.codePoints().anyMatch(CityMatcher::unspaced)) {
                anywhere.put(name, city);
            } else {
                byName.computeIfAbsent(fold(words(name)), k -> new ArrayList<>()).add(city);
            }
        }
        for (String tag : list(f[4])) {
            byTag.computeIfAbsent(fold(tag), k -> new ArrayList<>()).add(city);
        }
    }

    public List<Match> match(String text, List<String> hashtags) {
        var inText = new LinkedHashMap<String, Boolean>();
        var inTags = new LinkedHashMap<String, Boolean>();
        if (text != null) {
            // Replaced by a full stop, so the words on either side do not become neighbours.
            matchText(excluded.matcher(Normalizer.normalize(text, Normalizer.Form.NFC)).replaceAll("."), inText);
        }
        if (hashtags != null) {
            for (String tag : hashtags) {
                byTag.getOrDefault(fold(tag), List.of()).forEach(city -> inTags.put(city.id(), true));
            }
        }
        var result = new ArrayList<Match>();
        inText.keySet().forEach(id -> result.add(new Match(id, inTags.containsKey(id) ? "both" : "text")));
        inTags.keySet().stream().filter(id -> !inText.containsKey(id))
                .forEach(id -> result.add(new Match(id, "hashtag")));
        return result;
    }

    private record Word(String text, int start, int end) {}

    private void matchText(String text, Map<String, Boolean> found) {
        var words = new ArrayList<Word>();
        var m = WORD.matcher(text);
        while (m.find()) {
            // A hashtag is judged as a hashtag, not as a word of the text.
            if (m.start() == 0 || text.charAt(m.start() - 1) != '#') {
                words.add(new Word(m.group(), m.start(), m.end()));
            }
        }
        for (int i = 0; i < words.size(); i++) {
            for (int n = Math.min(LONGEST_NAME, words.size() - i); n > 0; n--) {
                if (!adjacent(text, words, i, n)) {
                    continue;
                }
                var cities = byName.get(fold(join(words, i, n)));
                if (cities == null || lowerCase(words.get(i).text())) {
                    continue;
                }
                String before = i > 0 && adjacent(text, words, i - 1, 2) ? fold(words.get(i - 1).text()) : "";
                String after = i + n < words.size() && adjacent(text, words, i + n - 1, 2)
                        ? fold(words.get(i + n).text()) : "";
                String region = region(text, words, i + n - 1);
                pick(cities, before, after, region).forEach(city -> found.put(city.id(), true));
                i += n - 1; // the longest name wins: "Richmond Hill" is not also "Richmond"
                break;
            }
        }
        anywhere.forEach((name, city) -> {
            if (text.contains(name)) {
                found.put(city.id(), true);
            }
        });
    }

    /** A region right after the name decides between places that share it; without one only an unambiguous city counts. */
    private static List<City> pick(List<City> cities, String before, String after, String region) {
        var named = cities.stream().filter(c -> c.regions().contains(region)).toList();
        if (!named.isEmpty()) {
            return named;
        }
        return cities.stream()
                .filter(c -> !c.notBefore().contains(before) && !c.notAfter().contains(after))
                .filter(c -> c.policy() == Policy.PLAIN || c.policy() == Policy.CONTEXT && PLACE_WORDS.contains(before))
                .toList();
    }

    /** The word after a comma or a space that follows the name, such as "BC" in "Victoria, BC". */
    private static String region(String text, List<Word> words, int last) {
        if (last + 1 >= words.size()) {
            return "";
        }
        String between = text.substring(words.get(last).end(), words.get(last + 1).start());
        return between.strip().equals(",") || between.equals(" ") ? fold(words.get(last + 1).text()) : "";
    }

    /** Only spaces between the {@code n} words from {@code i}: a name does not run over a comma or a full stop. */
    private static boolean adjacent(String text, List<Word> words, int i, int n) {
        for (int j = i; j < i + n - 1; j++) {
            if (!text.substring(words.get(j).end(), words.get(j + 1).start()).isBlank()) {
                return false;
            }
        }
        return true;
    }

    private static String join(List<Word> words, int i, int n) {
        var joined = new StringBuilder(words.get(i).text());
        for (int j = i + 1; j < i + n; j++) {
            joined.append(' ').append(words.get(j).text());
        }
        return joined.toString();
    }

    private static boolean lowerCase(String word) {
        return Character.isLowerCase(word.codePointAt(0));
    }

    private static boolean unspaced(int c) {
        var script = Character.UnicodeScript.of(c);
        return script == Character.UnicodeScript.HAN || script == Character.UnicodeScript.HANGUL
                || script == Character.UnicodeScript.THAI;
    }

    private static String words(String name) {
        var m = WORD.matcher(name);
        var joined = new StringBuilder();
        while (m.find()) {
            joined.append(joined.isEmpty() ? "" : " ").append(m.group());
        }
        return joined.toString();
    }

    /** Lower case without accents, so "Montréal", "Montreal" and "montreal" are one key. */
    private static String fold(String value) {
        return MARKS.matcher(Normalizer.normalize(value, Normalizer.Form.NFD)).replaceAll("").toLowerCase(Locale.ROOT);
    }

    private static List<String> list(String field) {
        return field.isEmpty() ? List.of() : List.of(field.split("\\|"));
    }

    private static Set<String> folded(String field) {
        return Set.copyOf(list(field).stream().map(CityMatcher::fold).toList());
    }
}

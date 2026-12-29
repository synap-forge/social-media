package dev.synapforge.social.summary;

import java.io.BufferedReader;
import java.io.IOException;
import java.io.InputStreamReader;
import java.io.UncheckedIOException;
import java.nio.charset.StandardCharsets;
import java.util.LinkedHashSet;
import java.util.Locale;
import java.util.Objects;
import java.util.Set;
import java.util.regex.Pattern;
import java.util.stream.Collectors;
import org.apache.flink.table.functions.ScalarFunction;

/**
 * The words of a post worth counting, each once: lower case, three letters or more, without common words (stopwords.txt)
 * and blocked words (blocked.txt). Scripts written without spaces are skipped. With an array it cleans hashtags.
 */
public class PostWords extends ScalarFunction {
    private static final long serialVersionUID = 1L;

    private static final Pattern WORD = Pattern.compile("[\\p{L}\\p{M}]+(?:['’][\\p{L}\\p{M}]+)*");
    private static final Set<String> STOP = read("/stopwords.txt");
    private static final Set<String> BLOCKED = read("/blocked.txt");

    public String[] eval(String text) {
        var words = new LinkedHashSet<String>();
        if (text != null) {
            var m = WORD.matcher(text);
            while (m.find()) {
                String word = m.group().toLowerCase(Locale.ROOT).replace('’', '\'');
                if (word.length() >= 3 && !STOP.contains(word) && !blocked(word) && spaced(word)) {
                    words.add(word);
                }
            }
        }
        return words.toArray(String[]::new);
    }

    public String[] eval(String[] hashtags) {
        if (hashtags == null) {
            return new String[0];
        }
        return java.util.Arrays.stream(hashtags).filter(Objects::nonNull).map(t -> t.toLowerCase(Locale.ROOT))
                .filter(t -> !blocked(t)).distinct().toArray(String[]::new);
    }

    /** A blocked word anywhere in a hashtag counts, so joining words does not get round the list. */
    private static boolean blocked(String word) {
        return BLOCKED.contains(word)
                || BLOCKED.stream().anyMatch(b -> (b.length() > 3 || b.codePointAt(0) > 0x2E7F) && word.contains(b));
    }

    private static boolean spaced(String word) {
        return word.codePoints().noneMatch(c -> {
            var script = Character.UnicodeScript.of(c);
            return script == Character.UnicodeScript.HAN || script == Character.UnicodeScript.HIRAGANA
                    || script == Character.UnicodeScript.KATAKANA || script == Character.UnicodeScript.THAI;
        });
    }

    private static Set<String> read(String name) {
        try (var in = new BufferedReader(
                new InputStreamReader(PostWords.class.getResourceAsStream(name), StandardCharsets.UTF_8))) {
            return in.lines().filter(l -> !l.startsWith("#")).flatMap(l -> java.util.Arrays.stream(l.split("\\s+")))
                    .filter(w -> !w.isEmpty()).collect(Collectors.toUnmodifiableSet());
        } catch (IOException e) {
            throw new UncheckedIOException(e);
        }
    }
}

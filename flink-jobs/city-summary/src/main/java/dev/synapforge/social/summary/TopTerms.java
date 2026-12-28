package dev.synapforge.social.summary;

import java.util.ArrayList;
import java.util.Comparator;
import java.util.HashMap;
import java.util.Map;
import org.apache.flink.table.annotation.DataTypeHint;
import org.apache.flink.table.api.dataview.MapView;
import org.apache.flink.table.functions.AggregateFunction;

/**
 * JSON of term to number of different authors, the {@code top} largest, only terms used by at least {@code minAuthors}.
 * Deletions are retracted. One account repeating a word counts once.
 */
public class TopTerms extends AggregateFunction<String, TopTerms.Acc> {
    private static final long serialVersionUID = 1L;

    public static class Acc {
        /** Posts per term and author. */
        @DataTypeHint("MAP<STRING, INT>")
        public MapView<String, Integer> seen = new MapView<>();

        public int top;
        public int minAuthors;
    }

    @Override
    public Acc createAccumulator() {
        return new Acc();
    }

    public void accumulate(Acc acc, String[] terms, String author, Integer top, Integer minAuthors) throws Exception {
        add(acc, terms, author, top, minAuthors, 1);
    }

    public void retract(Acc acc, String[] terms, String author, Integer top, Integer minAuthors) throws Exception {
        add(acc, terms, author, top, minAuthors, -1);
    }

    private static void add(Acc acc, String[] terms, String author, int top, int minAuthors, int by) throws Exception {
        acc.top = top;
        acc.minAuthors = minAuthors;
        if (terms == null) {
            return;
        }
        for (String term : terms) {
            String key = term + '\u0001' + author;
            Integer old = acc.seen.get(key);
            int now = (old == null ? 0 : old) + by;
            if (now > 0) {
                acc.seen.put(key, now);
            } else {
                acc.seen.remove(key);
            }
        }
    }

    @Override
    public String getValue(Acc acc) {
        try {
            var authors = new HashMap<String, Integer>();
            for (String key : acc.seen.keys()) {
                authors.merge(key.substring(0, key.indexOf('\u0001')), 1, Integer::sum);
            }
            var ranked = new ArrayList<>(authors.entrySet());
            ranked.removeIf(e -> e.getValue() < acc.minAuthors);
            ranked.sort(Map.Entry.<String, Integer>comparingByValue(Comparator.reverseOrder())
                    .thenComparing(Map.Entry.comparingByKey()));
            var json = new StringBuilder("{");
            ranked.stream().limit(acc.top).forEach(e -> json.append(json.length() > 1 ? "," : "")
                    .append('"').append(escape(e.getKey())).append("\":").append(e.getValue()));
            return json.append('}').toString();
        } catch (Exception e) {
            throw new IllegalStateException(e);
        }
    }

    private static String escape(String term) {
        return term.replace("\\", "\\\\").replace("\"", "\\\"").replaceAll("\\p{Cntrl}", " ");
    }
}

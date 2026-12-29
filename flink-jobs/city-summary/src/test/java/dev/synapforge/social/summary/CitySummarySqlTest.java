package dev.synapforge.social.summary;

import static org.junit.jupiter.api.Assertions.assertArrayEquals;
import static org.junit.jupiter.api.Assertions.assertEquals;

import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.time.Instant;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.HashMap;
import java.util.List;
import org.apache.flink.api.common.typeinfo.Types;
import org.apache.flink.streaming.api.environment.StreamExecutionEnvironment;
import org.apache.flink.table.api.DataTypes;
import org.apache.flink.table.api.Schema;
import org.apache.flink.table.api.bridge.java.StreamTableEnvironment;
import org.apache.flink.table.connector.ChangelogMode;
import org.apache.flink.types.Row;
import org.apache.flink.types.RowKind;
import org.junit.jupiter.api.Test;

/** Runs the SQL of city-summary.sql on invented data. */
class CitySummarySqlTest {
    private static List<String> statements() throws IOException {
        String script = String.join("\n", Files.readAllLines(Path.of("city-summary.sql")).stream()
                .filter(l -> !l.startsWith("--")).toList());
        return Arrays.stream(script.split(";\\s*(\n|$)")).map(String::strip).filter(s -> !s.isEmpty()).toList();
    }

    private static StreamTableEnvironment environment(StreamExecutionEnvironment env) throws IOException {
        env.setParallelism(1);
        var tables = StreamTableEnvironment.create(env);
        tables.createTemporarySystemFunction("post_words", PostWords.class);
        tables.createTemporarySystemFunction("top_terms", TopTerms.class);
        statements().stream().filter(s -> s.startsWith("SET ")).forEach(s -> {
            String[] p = s.split("'");
            tables.getConfig().set(p[1], p[3]);
        });
        return tables;
    }

    private static Row post(RowKind kind, String author, String matchedBy, String text) {
        return Row.ofKind(kind, "tokyo", Instant.parse("2026-12-28T10:15:30Z"), author, matchedBy,
                new String[] {"en"}, new String[] {"snow"}, text);
    }

    @Test
    void theHourCountsAuthorsAndForgetsADeletedPost() throws Exception {
        var env = StreamExecutionEnvironment.getExecutionEnvironment();
        var tables = environment(env);
        var changes = env.fromData(
                Types.ROW_NAMED(
                        new String[] {"place_id", "event_time", "author_key", "matched_by", "langs", "hashtags", "text"},
                        Types.STRING, Types.INSTANT, Types.STRING, Types.STRING, Types.OBJECT_ARRAY(Types.STRING),
                        Types.OBJECT_ARRAY(Types.STRING), Types.STRING),
                post(RowKind.INSERT, "a", "text", "heavy snow tonight"),
                post(RowKind.INSERT, "a", "both", "heavy snow again"),
                post(RowKind.INSERT, "b", "text", "the snow is heavy"),
                post(RowKind.INSERT, "c", "text", "snow and trains"),
                post(RowKind.INSERT, "d", "text", "trains delayed, snow"),
                post(RowKind.DELETE, "d", "text", "trains delayed, snow"));
        tables.createTemporaryView("city_posts", tables.fromChangelogStream(changes, Schema.newBuilder()
                .column("place_id", DataTypes.STRING()).column("event_time", DataTypes.TIMESTAMP_LTZ(3))
                .column("author_key", DataTypes.STRING()).column("matched_by", DataTypes.STRING())
                .column("langs", DataTypes.ARRAY(DataTypes.STRING()))
                .column("hashtags", DataTypes.ARRAY(DataTypes.STRING())).column("text", DataTypes.STRING()).build(),
                ChangelogMode.all()));

        String hour = statements().stream().filter(s -> s.contains("SELECT place_id, window_start, 60")).findFirst()
                .orElseThrow();
        String select = hour.substring(hour.indexOf("SELECT place_id")).replace("fluss.SOURCE_DB.", "");
        var last = new HashMap<String, Row>();
        try (var rows = tables.executeSql(select).collect()) {
            rows.forEachRemaining(r -> {
                if (r.getKind() == RowKind.INSERT || r.getKind() == RowKind.UPDATE_AFTER) {
                    last.put((String) r.getField(0), r);
                }
            });
        }
        Row tokyo = last.get("tokyo");
        assertEquals(Instant.parse("2026-12-28T10:00:00Z"), tokyo.getField(1));
        assertEquals(4L, tokyo.getField(3)); // posts
        assertEquals(1L, tokyo.getField(4)); // hashtag matches
        assertEquals(3L, tokyo.getField(5)); // authors
        assertEquals("{\"en\":3}", tokyo.getField(6));
        assertEquals("{\"snow\":3}", tokyo.getField(7));
        // "heavy" has two authors (a twice, b) and "trains" one after the deletion: both under three.
        assertEquals("{\"snow\":3}", tokyo.getField(8));
    }

    @Test
    void everyInsertPlans() throws IOException {
        var tables = environment(StreamExecutionEnvironment.getExecutionEnvironment());
        String arrays = "ARRAY<STRING>";
        for (String[] t : new String[][] {
            {"city_posts", "place_id STRING, event_time TIMESTAMP_LTZ(3), author_key STRING, matched_by STRING, langs "
                    + arrays + ", hashtags " + arrays + ", text STRING"},
            {"observations", "place_id STRING, observed_at TIMESTAMP_LTZ(3), temperature_c DOUBLE,"
                    + " precipitation_mm DOUBLE, wind_speed_kmh DOUBLE, weather_code INT"},
            {"alerts", "place_id STRING, sent_time TIMESTAMP_LTZ(3), alert_id STRING, msg_type STRING"},
            {"quakes", "place_id STRING, event_time TIMESTAMP_LTZ(3), quake_id STRING"}}) {
            tables.executeSql("CREATE TEMPORARY TABLE " + t[0] + " (" + t[1] + ") WITH ('connector'='datagen')");
        }
        tables.executeSql("CREATE TEMPORARY TABLE city_activity (place_id STRING NOT NULL,"
                + " window_start TIMESTAMP_LTZ(3) NOT NULL, window_minutes INT NOT NULL, post_count BIGINT,"
                + " hashtag_matches BIGINT, author_count BIGINT, lang_counts STRING, top_hashtags STRING,"
                + " top_words STRING, temperature_c DOUBLE, precipitation_mm DOUBLE, wind_speed_kmh DOUBLE,"
                + " weather_code INT, alert_count INT, quake_count INT,"
                + " PRIMARY KEY (place_id, window_start, window_minutes) NOT ENFORCED) WITH ('connector'='blackhole')");
        var inserts = tables.createStatementSet();
        var added = new ArrayList<String>();
        for (String s : statements()) {
            if (s.contains("INSERT INTO")) {
                String insert = s.substring(s.indexOf("INSERT INTO")).replaceAll("fluss\\.(SOURCE|TARGET)_DB\\.", "")
                        .replaceAll("/\\*\\+[^*]*\\*/", "");
                inserts.addInsertSql(insert);
                added.add(insert);
            }
        }
        assertEquals(5, added.size());
        inserts.explain();
    }

    @Test
    void wordsLeaveOutCommonBlockedAndUnspacedOnes() {
        var words = new PostWords();
        assertArrayEquals(new String[] {"snow", "trains"}, words.eval("The snow and the TRAINS, snow! 東京 porn"));
        assertArrayEquals(new String[] {"snow"}, words.eval(new String[] {"Snow", "snow", "PornHub"}));
        assertArrayEquals(new String[] {"서울"}, words.eval(new String[] {"서울", "섹블", "東京メンズエステ", "メンエス"}));
        assertArrayEquals(new String[0], words.eval("same"));
    }
}

package dev.synapforge.social.city;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertTrue;

import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Arrays;
import org.apache.flink.streaming.api.environment.StreamExecutionEnvironment;
import org.apache.flink.table.api.ExplainDetail;
import org.apache.flink.table.api.bridge.java.StreamTableEnvironment;
import org.junit.jupiter.api.Test;

/**
 * Plans city-filter.sql against stand-ins shaped like the Fluss tables. The account lookup itself needs Fluss, so the
 * view {@code departed} is replaced by a table with its columns.
 */
class CityFilterSqlTest {
    private static final String POST_COLUMNS = "author_key STRING NOT NULL, post_key STRING NOT NULL,"
            + " event_time TIMESTAMP_LTZ(3) NOT NULL, ingest_time TIMESTAMP_LTZ(3) NOT NULL, text STRING NOT NULL,"
            + " langs ARRAY<STRING>, hashtags ARRAY<STRING>";

    @Test
    void bothInsertsPlanWithoutKeepingPostsInState() throws IOException {
        var tables = StreamTableEnvironment.create(StreamExecutionEnvironment.getExecutionEnvironment());
        tables.createTemporarySystemFunction("match_cities", MatchCities.class);
        tables.executeSql("CREATE TEMPORARY TABLE bsky_posts (" + POST_COLUMNS
                + ", PRIMARY KEY (author_key, post_key) NOT ENFORCED) WITH ('connector'='blackhole')");
        tables.executeSql("CREATE TEMPORARY TABLE source_posts (" + POST_COLUMNS
                + ", PRIMARY KEY (author_key, post_key) NOT ENFORCED) WITH ('connector'='datagen')");
        tables.executeSql("CREATE TEMPORARY TABLE departed (op STRING NOT NULL, " + POST_COLUMNS
                + ") WITH ('connector'='datagen')");
        tables.executeSql("CREATE TEMPORARY TABLE city_posts (author_key STRING NOT NULL, post_key STRING NOT NULL,"
                + " place_id STRING NOT NULL, event_time TIMESTAMP_LTZ(3) NOT NULL, matched_by STRING NOT NULL,"
                + " text STRING NOT NULL, langs ARRAY<STRING>, hashtags ARRAY<STRING>,"
                + " PRIMARY KEY (author_key, post_key, place_id) NOT ENFORCED) WITH ('connector'='blackhole')");

        String script = String.join("\n", Files.readAllLines(Path.of("city-filter.sql")).stream()
                        .filter(line -> !line.startsWith("--")).toList())
                .replace("fluss.TARGET_DB.", "").replace("FROM fluss.SOURCE_DB.bsky_posts AS p", "FROM source_posts AS p")
                .replace("fluss.SOURCE_DB.", "");
        var inserts = tables.createStatementSet();
        var statements = Arrays.stream(script.split(";\\s*(\n|$)")).map(String::strip).filter(s -> !s.isEmpty()).toList();
        int added = 0;
        for (String statement : statements) {
            if (statement.startsWith("SET ")) {
                String[] parts = statement.split("'");
                tables.getConfig().set(parts[1], parts[3]);
            } else if (statement.contains("INSERT INTO")) {
                inserts.addInsertSql(statement.substring(statement.indexOf("INSERT INTO")));
                added++;
            }
        }
        assertEquals(2, added);
        String plan = inserts.explain(ExplainDetail.CHANGELOG_MODE);
        assertTrue(plan.contains("city_posts") && plan.toLowerCase().contains("changelog"), plan);
        assertFalse(plan.contains("upsertMaterialize") || plan.contains("SinkMaterializer"), plan);
    }
}

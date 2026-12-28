package dev.synapforge.social.city;

import static org.junit.jupiter.api.Assertions.assertEquals;

import java.util.ArrayList;
import org.apache.flink.api.common.typeinfo.Types;
import org.apache.flink.streaming.api.environment.StreamExecutionEnvironment;
import org.apache.flink.table.api.DataTypes;
import org.apache.flink.table.api.Schema;
import org.apache.flink.table.api.bridge.java.StreamTableEnvironment;
import org.apache.flink.table.connector.ChangelogMode;
import org.apache.flink.types.Row;
import org.apache.flink.types.RowKind;
import org.junit.jupiter.api.Test;

/** Runs the matching function on a small changelog in a local Flink. The posts are invented. */
class CityFilterDeleteTest {
    @Test
    void aDeletedPostLeavesTheResultToo() throws Exception {
        var env = StreamExecutionEnvironment.getExecutionEnvironment();
        env.setParallelism(1);
        var tables = StreamTableEnvironment.create(env);
        var changes = env.fromData(
                        Types.ROW_NAMED(new String[] {"post_key", "text", "hashtags"},
                                Types.STRING, Types.STRING, Types.OBJECT_ARRAY(Types.STRING)),
                        post(RowKind.INSERT, "1", "Snow in Tokyo and Vancouver"),
                        post(RowKind.INSERT, "2", "nothing about a place"),
                        post(RowKind.DELETE, "1", "Snow in Tokyo and Vancouver"));
        tables.createTemporaryView("posts", tables.fromChangelogStream(changes,
                Schema.newBuilder()
                        .column("post_key", DataTypes.STRING().notNull())
                        .column("text", DataTypes.STRING())
                        .column("hashtags", DataTypes.ARRAY(DataTypes.STRING()))
                        .primaryKey("post_key")
                        .build(),
                ChangelogMode.upsert()));
        tables.createTemporarySystemFunction("match_cities", MatchCities.class);

        var seen = new ArrayList<String>();
        try (var rows = tables.executeSql("SELECT p.post_key, m.place_id FROM posts AS p,"
                + " LATERAL TABLE(match_cities(p.text, p.hashtags)) AS m").collect()) {
            rows.forEachRemaining(r -> seen.add(r.getKind().shortString() + " " + r.getField(0) + " " + r.getField(1)));
        }
        assertEquals(java.util.List.of("+I 1 1850147", "+I 1 6173331", "-D 1 1850147", "-D 1 6173331"),
                seen.stream().sorted(java.util.Comparator.comparing((String s) -> s.startsWith("-"))
                        .thenComparing(s -> s)).toList());
    }

    private static Row post(RowKind kind, String key, String text) {
        return Row.ofKind(kind, key, text, new String[0]);
    }
}

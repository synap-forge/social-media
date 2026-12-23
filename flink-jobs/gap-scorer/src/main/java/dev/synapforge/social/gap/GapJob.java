package dev.synapforge.social.gap;

import java.time.Duration;
import java.time.Instant;
import java.util.ArrayList;
import java.util.List;
import org.apache.flink.api.common.RuntimeExecutionMode;
import org.apache.flink.api.common.functions.OpenContext;
import org.apache.flink.api.common.state.ListState;
import org.apache.flink.api.common.state.ListStateDescriptor;
import org.apache.flink.api.common.typeinfo.TypeInformation;
import org.apache.flink.api.common.typeinfo.Types;
import org.apache.flink.api.java.functions.KeySelector;
import org.apache.flink.streaming.api.datastream.DataStream;
import org.apache.flink.streaming.api.environment.StreamExecutionEnvironment;
import org.apache.flink.streaming.api.functions.KeyedProcessFunction;
import org.apache.flink.table.api.bridge.java.StreamTableEnvironment;
import org.apache.flink.types.Row;
import org.apache.flink.util.Collector;

/**
 * Batch job: reads the last hours of chatter_scores, alerts and measurements, applies {@link Gap} per place and topic
 * and upserts gap_scores. Arguments: source database, target database, hours to write (default 48).
 */
public final class GapJob {
    private GapJob() {}

    public static void main(String[] args) throws Exception {
        if (args.length < 2 || !args[0].matches("[a-z][a-z0-9_]*") || !args[1].matches("[a-z][a-z0-9_]*")) {
            throw new IllegalArgumentException("usage: GapJob <source_db> <target_db> [hours]");
        }
        String src = "fluss." + args[0];
        int hours = args.length > 2 ? Integer.parseInt(args[2]) : 48;
        Instant outputFrom = Instant.now().minus(Duration.ofHours(hours));
        // The lead/lag window reaches back further than the rows that are written.
        long inputHours = hours + Gap.LAG_WINDOW_HOURS;

        StreamExecutionEnvironment env = StreamExecutionEnvironment.getExecutionEnvironment();
        env.setRuntimeMode(RuntimeExecutionMode.BATCH);
        env.setParallelism(1);
        StreamTableEnvironment tables = StreamTableEnvironment.create(env);
        tables.getConfig().set("table.local-time-zone", "UTC");
        tables.executeSql("CREATE CATALOG fluss WITH ('type'='fluss',"
                + "'bootstrap.servers'='coordinator-server-hs.fluss.svc.cluster.local:9124')");

        String recent = " > CURRENT_TIMESTAMP - INTERVAL '" + inputHours / 24 + 1 + "' DAY(3)";
        // One shape for the three inputs: kind, place, topic, time, expiry, id, posts, z-score, severity.
        String sql = "SELECT 'chatter' AS kind, place_id, topic, hour_start AS t, CAST(NULL AS TIMESTAMP_LTZ(3)) AS t2,"
                + " CAST(NULL AS STRING) AS ref_id, posts, zscore, CAST(NULL AS INT) AS severity"
                + " FROM " + src + ".chatter_scores WHERE hour_start" + recent
                + " UNION ALL "
                // Topic and severity come from the enrich job; the expiry only exists in the alerts log.
                + "SELECT 'alert', e.place_id, e.topic, e.event_time, a.expires, e.ref_id, CAST(NULL AS BIGINT),"
                + " CAST(NULL AS DOUBLE), e.severity"
                + " FROM " + src + ".classified_events AS e LEFT JOIN"
                + " (SELECT alert_id, place_id, sent_time, MAX(expires) AS expires FROM " + src + ".alerts"
                + " GROUP BY alert_id, place_id, sent_time) AS a"
                + " ON a.alert_id = e.ref_id AND a.place_id = e.place_id AND a.sent_time = e.event_time"
                + " WHERE e.origin = 'alert' AND e.topic <> 'other'"
                + " UNION ALL "
                + "SELECT origin, place_id, topic, event_time, CAST(NULL AS TIMESTAMP_LTZ(3)), ref_id,"
                + " CAST(NULL AS BIGINT), CAST(NULL AS DOUBLE), severity"
                + " FROM " + src + ".classified_events WHERE origin IN ('measured', 'quake') AND event_time" + recent;

        TypeInformation<Row> out = Types.ROW_NAMED(
                new String[] {"place_id", "topic", "hour_start", "posts", "zscore", "chatter_level", "alert_severity",
                        "measured_severity", "gap", "verdict", "lead_hours", "correlation"},
                Types.STRING, Types.STRING, Types.INSTANT, Types.LONG, Types.DOUBLE, Types.INT, Types.INT,
                Types.INT, Types.INT, Types.STRING, Types.INT, Types.DOUBLE);

        DataStream<Row> scores = tables.toDataStream(tables.sqlQuery(sql))
                .keyBy(new PlaceTopic(), Types.STRING)
                .process(new ScoreKey(outputFrom))
                .returns(out);

        tables.fromDataStream(scores).executeInsert(src.equals("fluss." + args[1])
                ? src + ".gap_scores" : "fluss." + args[1] + ".gap_scores").await();
    }

    static final class PlaceTopic implements KeySelector<Row, String> {
        @Override
        public String getKey(Row row) {
            return row.getFieldAs("place_id") + "|" + row.getFieldAs("topic");
        }
    }

    /** Collects all rows of one place and topic, and scores them when the input ends. */
    static final class ScoreKey extends KeyedProcessFunction<String, Row, Row> {
        private final Instant outputFrom;
        private transient ListState<Row> rows;

        ScoreKey(Instant outputFrom) {
            this.outputFrom = outputFrom;
        }

        @Override
        public void open(OpenContext context) {
            rows = getRuntimeContext().getListState(new ListStateDescriptor<>("rows", Types.GENERIC(Row.class)));
        }

        @Override
        public void processElement(Row row, Context ctx, Collector<Row> out) throws Exception {
            rows.add(row);
            ctx.timerService().registerEventTimeTimer(Long.MAX_VALUE - 1);
        }

        @Override
        public void onTimer(long timestamp, OnTimerContext ctx, Collector<Row> out) throws Exception {
            List<Gap.Chatter> chatter = new ArrayList<>();
            List<Gap.Alert> alerts = new ArrayList<>();
            List<Gap.Measured> measured = new ArrayList<>();
            for (Row r : rows.get()) {
                String kind = r.getFieldAs("kind");
                Instant t = r.getFieldAs("t");
                switch (kind) {
                    case "chatter" -> chatter.add(new Gap.Chatter(t, r.getFieldAs("posts"), r.getFieldAs("zscore")));
                    case "alert" -> alerts.add(new Gap.Alert(r.getFieldAs("ref_id"), t, r.getFieldAs("t2"), r.getFieldAs("severity")));
                    default -> measured.add(new Gap.Measured(t, kind.equals("quake"), r.getFieldAs("severity")));
                }
            }
            String[] key = ctx.getCurrentKey().split("\\|", 2);
            for (Gap.Score s : Gap.score(chatter, alerts, measured)) {
                boolean something = s.posts() > 0 || s.alertSeverity() > 0 || s.measuredSeverity() > 0;
                if (something && s.hour().isAfter(outputFrom)) {
                    out.collect(Row.of(key[0], key[1], s.hour(), s.posts(), s.zscore(), s.chatterLevel(),
                            s.alertSeverity(), s.measuredSeverity(), s.gap(), s.verdict(), s.leadHours(), s.correlation()));
                }
            }
        }
    }
}

package dev.synapforge.social.category;

import dev.synapforge.social.category.model.CategoryModel;
import org.apache.flink.agents.api.AgentsExecutionEnvironment;
import org.apache.flink.api.common.eventtime.WatermarkStrategy;
import org.apache.flink.api.common.functions.OpenContext;
import org.apache.flink.api.common.functions.RichMapFunction;
import org.apache.flink.api.common.typeinfo.Types;
import org.apache.flink.api.java.functions.KeySelector;
import org.apache.flink.streaming.api.datastream.DataStream;
import org.apache.flink.streaming.api.environment.StreamExecutionEnvironment;
import org.apache.fluss.client.initializer.OffsetsInitializer;
import org.apache.fluss.flink.sink.FlussSink;
import org.apache.fluss.flink.source.FlussSource;

/**
 * city_posts -> category agent -> post_labels, streaming. Reads every stored city post first, then each change.
 * Usage: PostCategoryJob <source_db> <target_db>
 */
public final class PostCategoryJob {

    private static final String BOOTSTRAP = "coordinator-server-hs.fluss.svc.cluster.local:9124";

    /** Registers the model's release with Flink, so a restarted or cancelled job does not leave it in memory. */
    static final class ReleaseModel extends RichMapFunction<Object, String> {
        @Override
        public void open(OpenContext context) {
            getRuntimeContext().registerUserCodeClassLoaderReleaseHookIfAbsent(
                    "category-model", CategoryModel::release);
        }

        @Override
        public String map(Object value) {
            return (String) value;
        }
    }

    public static void main(String[] args) throws Exception {
        if (args.length != 2) {
            throw new IllegalArgumentException("usage: PostCategoryJob <source_db> <target_db>");
        }
        StreamExecutionEnvironment env = StreamExecutionEnvironment.getExecutionEnvironment();
        env.enableCheckpointing(60_000);

        FlussSource<String> source = FlussSource.<String>builder()
                .setBootstrapServers(BOOTSTRAP)
                .setDatabase(args[0])
                .setTable("city_posts")
                .setStartingOffsets(OffsetsInitializer.full())
                .setDeserializationSchema(new FlussRows.CityPosts())
                .build();
        DataStream<String> posts = env.fromSource(source, WatermarkStrategy.noWatermarks(), "city_posts")
                .filter(json -> !json.isEmpty());

        // Keyed by the post, so its delete cannot overtake it.
        KeySelector<String, String> key = json -> Post.fromJson(json).key();
        DataStream<String> labels = AgentsExecutionEnvironment.getExecutionEnvironment(env)
                .fromDataStream(posts, key)
                .apply(new CategoryAgent())
                .toDataStream()
                .map(new ReleaseModel())
                .returns(Types.STRING);

        labels.sinkTo(FlussSink.<String>builder()
                        .setBootstrapServers(BOOTSTRAP)
                        .setDatabase(args[1])
                        .setTable("post_labels")
                        .setSerializationSchema(new FlussRows.PostLabels())
                        .build())
                .name("post_labels");

        env.execute("post-category-" + args[0] + "-to-" + args[1]);
    }
}

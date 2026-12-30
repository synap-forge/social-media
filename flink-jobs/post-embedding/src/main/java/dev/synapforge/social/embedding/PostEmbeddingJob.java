package dev.synapforge.social.embedding;

import org.apache.flink.api.common.eventtime.WatermarkStrategy;
import org.apache.flink.streaming.api.datastream.DataStream;
import org.apache.flink.streaming.api.environment.StreamExecutionEnvironment;
import org.apache.fluss.client.initializer.OffsetsInitializer;
import org.apache.fluss.flink.sink.FlussSink;
import org.apache.fluss.flink.source.FlussSource;

/**
 * city_posts -> embedding model -> post_vectors, streaming. Reads every stored city post first, then each change.
 * Usage: PostEmbeddingJob <source_db> <target_db>
 */
public final class PostEmbeddingJob {

    private static final String BOOTSTRAP = "coordinator-server-hs.fluss.svc.cluster.local:9124";

    static DataStream<PostVector> vectors(DataStream<Post> posts) {
        // Same parallelism as its input, so it is chained to it and each post's changes stay in order.
        return posts.map(new Embed()).setParallelism(posts.getParallelism()).name("embed");
    }

    public static void main(String[] args) throws Exception {
        if (args.length != 2) {
            throw new IllegalArgumentException("usage: PostEmbeddingJob <source_db> <target_db>");
        }
        StreamExecutionEnvironment env = StreamExecutionEnvironment.getExecutionEnvironment();
        env.enableCheckpointing(60_000);
        env.setParallelism(1); // about one post every three seconds

        FlussSource<Post> source = FlussSource.<Post>builder()
                .setBootstrapServers(BOOTSTRAP)
                .setDatabase(args[0])
                .setTable("city_posts")
                .setStartingOffsets(OffsetsInitializer.full())
                .setDeserializationSchema(new FlussRows.CityPosts())
                .build();

        vectors(env.fromSource(source, WatermarkStrategy.noWatermarks(), "city_posts"))
                .sinkTo(FlussSink.<PostVector>builder()
                        .setBootstrapServers(BOOTSTRAP)
                        .setDatabase(args[1])
                        .setTable("post_vectors")
                        .setSerializationSchema(new FlussRows.PostVectors())
                        .build())
                .name("post_vectors");

        env.execute("post-embedding-" + args[0] + "-to-" + args[1]);
    }
}

package dev.synapforge.social.category;

import org.apache.flink.agents.api.AgentsExecutionEnvironment;
import org.apache.flink.api.java.functions.KeySelector;
import org.apache.flink.streaming.api.environment.StreamExecutionEnvironment;
import org.apache.flink.util.CloseableIterator;
import org.junit.jupiter.api.Test;

import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assumptions.assumeTrue;

class CategoryAgentTest {

    @Test
    void theAgentLabelsAPostThenPassesItsDeleteInOrder() throws Exception {
        assumeTrue(Files.exists(Path.of("../../training/out/model.int8.onnx")), "no trained model");
        Post post = new Post(false, "a", "p", "1", 5L, "Heavy snow expected tonight, roads will be icy.", "", 0);
        Post delete = new Post(true, "a", "p", "1", 5L, "", "", 0);

        StreamExecutionEnvironment env = StreamExecutionEnvironment.getExecutionEnvironment();
        env.setParallelism(2);
        KeySelector<String, String> key = json -> Post.fromJson(json).key();
        var output = AgentsExecutionEnvironment.getExecutionEnvironment(env)
                .fromDataStream(env.fromData(post.toJson(), delete.toJson()), key)
                .apply(new CategoryAgent())
                .toDataStream();

        List<Post> results = new ArrayList<>();
        try (CloseableIterator<Object> rows = output.executeAndCollect()) {
            rows.forEachRemaining(row -> results.add(Post.fromJson(row)));
        }

        assertEquals(List.of(false, true), results.stream().map(Post::deleted).toList());
        assertEquals("weather", results.getFirst().category());
        assertEquals("", results.getFirst().text(), "the text does not travel on");
    }
}

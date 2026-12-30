package dev.synapforge.social.embedding;

import dev.synapforge.social.embedding.model.EmbeddingModel;
import org.apache.flink.streaming.api.environment.StreamExecutionEnvironment;
import org.apache.flink.util.CloseableIterator;
import org.apache.fluss.flink.row.OperationType;
import org.apache.fluss.flink.row.RowWithOp;
import org.apache.fluss.record.ChangeType;
import org.apache.fluss.record.GenericRecord;
import org.junit.jupiter.api.Test;

import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Base64;
import java.util.List;

import static org.junit.jupiter.api.Assertions.assertArrayEquals;
import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assumptions.assumeTrue;

class PostEmbeddingJobTest {

    private static final Path MODEL = Path.of("../../training/embed");

    private static Post post(boolean deleted, String key, String text) {
        return new Post(deleted, "author", key, "1", 5L, text);
    }

    /** parity.tsv holds what Python makes of made-up sentences; Java must store the same, give or take one step. */
    @Test
    void javaAgreesWithPython() throws Exception {
        // The model is not in Git, so this is skipped where it has not been exported.
        assumeTrue(Files.exists(MODEL.resolve("model.int8.onnx")), "no exported model");
        try (EmbeddingModel model = EmbeddingModel.load(MODEL)) {
            for (String line : Files.readAllLines(Path.of("src/test/resources/parity.tsv"), StandardCharsets.UTF_8)) {
                String[] parts = line.split("\t", 2);
                byte[] expected = Base64.getDecoder().decode(parts[0]);
                byte[] actual = model.embed(parts[1]);
                assertEquals(EmbeddingModel.SIZE, actual.length);
                for (int i = 0; i < actual.length; i++) {
                    assertEquals(expected[i], actual[i], 1, parts[1]);
                }
            }
        }
    }

    /** The whole path on a local Flink: posts in, vectors out, in order, and a delete needs no model call. */
    @Test
    void postsBecomeVectorsAndDeletesStayDeletes() throws Exception {
        assumeTrue(Files.exists(MODEL.resolve("model.int8.onnx")), "no exported model");
        StreamExecutionEnvironment env = StreamExecutionEnvironment.getExecutionEnvironment();
        env.setParallelism(1);
        List<PostVector> out = new ArrayList<>();
        try (CloseableIterator<PostVector> results = PostEmbeddingJob.vectors(env.fromData(
                post(false, "a", "Snow on the bridge"), post(false, "b", "A free concert"), post(true, "a", "")))
                .executeAndCollect()) {
            results.forEachRemaining(out::add);
        }
        assertEquals(List.of("a", "b", "a"), out.stream().map(PostVector::postKey).toList());
        assertEquals(EmbeddingModel.SIZE, out.get(0).embedding().length);
        assertEquals(0, out.get(2).embedding().length);
        RowWithOp delete = new FlussRows.PostVectors().serialize(out.get(2));
        assertEquals(OperationType.DELETE, delete.getOperationType());
    }

    @Test
    void theRowHasTheTablesColumnsInOrder() {
        byte[] embedding = {1, -2, 3};
        RowWithOp written = new FlussRows.PostVectors()
                .serialize(new PostVector(false, "a", "p", "1", 5L, embedding));
        assertEquals(OperationType.UPSERT, written.getOperationType());
        assertEquals(6, written.getRow().getFieldCount());
        assertEquals("a", written.getRow().getString(0).toString());
        assertEquals(EmbeddingModel.NAME, written.getRow().getString(4).toString());
        assertArrayEquals(embedding, written.getRow().getBytes(5));
    }
}

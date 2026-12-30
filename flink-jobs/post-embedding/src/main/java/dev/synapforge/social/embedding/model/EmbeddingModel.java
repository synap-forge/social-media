package dev.synapforge.social.embedding.model;

import ai.djl.huggingface.tokenizers.Encoding;
import ai.djl.huggingface.tokenizers.HuggingFaceTokenizer;
import ai.onnxruntime.OnnxTensor;
import ai.onnxruntime.OrtEnvironment;
import ai.onnxruntime.OrtException;
import ai.onnxruntime.OrtSession;

import java.io.IOException;
import java.io.InputStream;
import java.io.UncheckedIOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.List;
import java.util.Map;

/**
 * The search model, packed in the job jar. Loaded at the first post, shared by the slots of one job, and closed when Flink
 * drops the job's class loader.
 */
public final class EmbeddingModel implements AutoCloseable {

    /** Stored next to each vector. Change it whenever the model or the rounding changes. */
    public static final String NAME = "minilm-l12-v2-int8";

    public static final int SIZE = 384;

    /** Components of a unit vector this long stay inside +-CLIP, so that range gets the 255 steps of a byte. */
    private static final float CLIP = 0.25f;

    private static final int MAX_TOKENS = 128; // as in export_embedder.py

    public record Result(String category, double score) {}

    private static volatile EmbeddingModel shared;

    private final OrtEnvironment environment = OrtEnvironment.getEnvironment();
    private final OrtSession session;
    private final HuggingFaceTokenizer tokenizer;

    private EmbeddingModel(Path directory) {
        try (OrtSession.SessionOptions options = new OrtSession.SessionOptions()) {
            options.setIntraOpNumThreads(1); // a TaskManager has one CPU
            session = environment.createSession(directory.resolve("model.int8.onnx").toString(), options);
            tokenizer = HuggingFaceTokenizer.builder()
                    .optTokenizerPath(directory.resolve("tokenizer.json"))
                    .optTruncation(true)
                    .optMaxLength(MAX_TOKENS)
                    .build();
        } catch (OrtException e) {
            throw new IllegalStateException("cannot load the embedding model from " + directory, e);
        } catch (IOException e) {
            throw new UncheckedIOException("cannot load the tokenizer from " + directory, e);
        }
    }

    public static synchronized EmbeddingModel shared() {
        if (shared == null) {
            // The tokenizer looks for its native library through the thread's class loader: that has to be this jar's.
            Thread thread = Thread.currentThread();
            ClassLoader before = thread.getContextClassLoader();
            thread.setContextClassLoader(EmbeddingModel.class.getClassLoader());
            try {
                shared = fromJar();
            } finally {
                thread.setContextClassLoader(before);
            }
        }
        return shared;
    }

    /** Frees the native memory. Flink calls this when it releases the job's class loader. */
    public static synchronized void release() {
        if (shared != null) {
            shared.close();
            shared = null;
        }
    }

    /** ONNX Runtime and the tokenizer read files, so the two model files are copied out of the jar first. */
    private static EmbeddingModel fromJar() {
        try {
            Path directory = Files.createTempDirectory("embedding-model-");
            // A folder of its own for the tokenizer's native library: a second job cannot load the same file again.
            System.setProperty("DJL_CACHE_DIR", directory.resolve("djl").toString());
            for (String name : List.of("model.int8.onnx", "tokenizer.json")) {
                try (InputStream in = EmbeddingModel.class.getResourceAsStream("/embedder/" + name)) {
                    if (in == null) {
                        throw new IllegalStateException("the jar has no embedder/" + name + "; run training/export_embedder.py and rebuild");
                    }
                    Files.copy(in, directory.resolve(name));
                }
            }
            EmbeddingModel model = new EmbeddingModel(directory);
            Files.delete(directory.resolve("model.int8.onnx")); // both are in memory now
            Files.delete(directory.resolve("tokenizer.json"));
            return model;
        } catch (IOException e) {
            throw new UncheckedIOException("cannot unpack the embedding model", e);
        }
    }

    @Override
    public void close() {
        try {
            session.close();
        } catch (OrtException e) {
            throw new IllegalStateException(e);
        } finally {
            tokenizer.close();
        }
    }

    /** A model from a folder, for tests. */
    public static EmbeddingModel load(Path directory) {
        return new EmbeddingModel(directory);
    }

    /** The meaning of a text, as the bytes stored in post_vectors. */
    public byte[] embed(String text) throws OrtException {
        Encoding encoding = tokenizer.encode(text);
        try (OnnxTensor ids = OnnxTensor.createTensor(environment, new long[][] {encoding.getIds()});
                OnnxTensor mask = OnnxTensor.createTensor(environment, new long[][] {encoding.getAttentionMask()});
                OrtSession.Result output = session.run(Map.of("input_ids", ids, "attention_mask", mask))) {
            return quantise(((float[][]) output.get(0).getValue())[0]);
        }
    }

    static byte[] quantise(float[] vector) {
        byte[] bytes = new byte[vector.length];
        for (int i = 0; i < vector.length; i++) {
            bytes[i] = (byte) Math.max(-127, Math.min(127, Math.round(vector[i] * (127 / CLIP))));
        }
        return bytes;
    }
}

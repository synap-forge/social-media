package dev.synapforge.social.category.model;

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
 * The trained category model, packed in the job jar. Loaded at the first post, shared by the slots of one job, and closed
 * when Flink drops the job's class loader.
 */
public final class CategoryModel implements AutoCloseable {

    /** The order the model was trained with: training/categories.py. */
    public static final List<String> NAMES = List.of(
            "city", "politics", "transport", "safety", "weather", "events", "sport", "culture", "housing", "adverts",
            "technology", "finance", "economy", "business", "travel", "personal", "community", "health", "education",
            "other");

    private static final int MAX_TOKENS = 128; // as in train.py

    public record Result(String category, double score) {}

    private static volatile CategoryModel shared;

    private final OrtEnvironment environment = OrtEnvironment.getEnvironment();
    private final OrtSession session;
    private final HuggingFaceTokenizer tokenizer;

    private CategoryModel(Path directory) {
        try (OrtSession.SessionOptions options = new OrtSession.SessionOptions()) {
            options.setIntraOpNumThreads(1); // a TaskManager has one CPU
            session = environment.createSession(directory.resolve("model.int8.onnx").toString(), options);
            tokenizer = HuggingFaceTokenizer.builder()
                    .optTokenizerPath(directory.resolve("tokenizer.json"))
                    .optTruncation(true)
                    .optMaxLength(MAX_TOKENS)
                    .build();
        } catch (OrtException e) {
            throw new IllegalStateException("cannot load the category model from " + directory, e);
        } catch (IOException e) {
            throw new UncheckedIOException("cannot load the tokenizer from " + directory, e);
        }
    }

    public static synchronized CategoryModel shared() {
        if (shared == null) {
            // The tokenizer looks for its native library through the thread's class loader: that has to be this jar's.
            Thread thread = Thread.currentThread();
            ClassLoader before = thread.getContextClassLoader();
            thread.setContextClassLoader(CategoryModel.class.getClassLoader());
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
    private static CategoryModel fromJar() {
        try {
            Path directory = Files.createTempDirectory("category-model-");
            // A folder of its own for the tokenizer's native library: a second job cannot load the same file again.
            System.setProperty("DJL_CACHE_DIR", directory.resolve("djl").toString());
            for (String name : List.of("model.int8.onnx", "tokenizer.json")) {
                try (InputStream in = CategoryModel.class.getResourceAsStream("/model/" + name)) {
                    if (in == null) {
                        throw new IllegalStateException("the jar has no model/" + name + "; train the model and rebuild");
                    }
                    Files.copy(in, directory.resolve(name));
                }
            }
            CategoryModel model = new CategoryModel(directory);
            Files.delete(directory.resolve("model.int8.onnx")); // both are in memory now
            Files.delete(directory.resolve("tokenizer.json"));
            return model;
        } catch (IOException e) {
            throw new UncheckedIOException("cannot unpack the category model", e);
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
    public static CategoryModel load(Path directory) {
        return new CategoryModel(directory);
    }

    public Result classify(String text) throws OrtException {
        Encoding encoding = tokenizer.encode(text);
        try (OnnxTensor ids = OnnxTensor.createTensor(environment, new long[][] {encoding.getIds()});
                OnnxTensor mask = OnnxTensor.createTensor(environment, new long[][] {encoding.getAttentionMask()});
                OrtSession.Result output = session.run(Map.of("input_ids", ids, "attention_mask", mask))) {
            return best(((float[][]) output.get(0).getValue())[0]);
        }
    }

    /** The highest logit and its softmax probability. */
    static Result best(float[] logits) {
        int best = 0;
        for (int i = 1; i < logits.length; i++) {
            if (logits[i] > logits[best]) {
                best = i;
            }
        }
        double sum = 0;
        for (float logit : logits) {
            sum += Math.exp(logit - logits[best]);
        }
        return new Result(NAMES.get(best), 1 / sum);
    }
}

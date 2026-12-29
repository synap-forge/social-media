package dev.synapforge.social.category;

import dev.synapforge.social.category.model.CategoryModel;
import org.junit.jupiter.api.Test;

import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.List;
import java.util.regex.Pattern;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assumptions.assumeTrue;

class CategoryModelTest {

    @Test
    void categoriesAreThoseTheModelWasTrainedWith() throws Exception {
        String python = Files.readString(Path.of("../../training/categories.py"));
        List<String> names = Pattern.compile("\\(\"([a-z]+)\", ").matcher(python).results().map(m -> m.group(1)).toList();
        assertEquals(names, CategoryModel.NAMES);
    }

    /** parity.tsv holds what the Python model says about made-up sentences; Java must say the same. */
    @Test
    void javaAgreesWithPython() throws Exception {
        Path directory = Path.of("../../training/out");
        // The model is trained on real posts and is not in Git, so this is skipped where it has not been trained.
        assumeTrue(Files.exists(directory.resolve("model.int8.onnx")), "no trained model");
        CategoryModel model = CategoryModel.load(directory);
        for (String line : Files.readAllLines(Path.of("src/test/resources/parity.tsv"), StandardCharsets.UTF_8)) {
            String[] expected = line.split("\t", 3);
            CategoryModel.Result actual = model.classify(expected[2]);
            assertEquals(expected[0], actual.category(), expected[2]);
            assertEquals(Double.parseDouble(expected[1]), actual.score(), 0.01, expected[2]);
        }
    }

    @Test
    void aPostSurvivesTheAgentEvents() {
        Post post = new Post(false, "a", "p", "1", 5L, "naïve ☕ \"quoted\"", "", 0);
        assertEquals(post, Post.fromJson(post.toJson()));
    }
}

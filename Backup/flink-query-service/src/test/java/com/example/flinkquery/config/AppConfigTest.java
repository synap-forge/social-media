package com.example.flinkquery.config;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertThrows;
import static org.junit.jupiter.api.Assertions.assertTrue;

import java.util.HashMap;
import java.util.Map;
import java.util.Properties;
import org.junit.jupiter.api.Test;

class AppConfigTest {
    private static Map<String, String> env(String... pairs) {
        Map<String, String> m = new HashMap<>(Map.of("AUTH_TOKEN", "0123456789abcdef", "DEMO_MODE", "true"));
        for (int i = 0; i < pairs.length; i += 2) m.put(pairs[i], pairs[i + 1]);
        return m;
    }

    @Test
    void defaultsAreSafe() {
        AppConfig c = AppConfig.from(env(), new Properties());
        assertEquals("127.0.0.1", c.httpBind());
        assertEquals("social", c.flussDatabase());
        assertEquals("local", c.flinkMode());
        assertEquals(10, c.maxConcurrentQueries());
        assertEquals(30, c.queryTimeoutSeconds());
        assertTrue(c.allowedOrigins().isEmpty());
    }

    @Test
    void theTokenIsRequiredAndNeverPrinted() {
        assertThrows(IllegalArgumentException.class, () -> AppConfig.from(env("AUTH_TOKEN", "short"), new Properties()));
        assertFalse(AppConfig.from(env(), new Properties()).toString().contains("0123456789abcdef"));
    }

    @Test
    void theFlussDatabaseMustBeAPlainIdentifier() {
        assertEquals("soak", AppConfig.from(env("FLUSS_DATABASE", "soak"), new Properties()).flussDatabase());
        assertThrows(IllegalArgumentException.class,
                () -> AppConfig.from(env("FLUSS_DATABASE", "x; DROP"), new Properties()));
        assertThrows(IllegalArgumentException.class,
                () -> AppConfig.from(env("FLUSS_DATABASE", "1abc"), new Properties()));
    }

    @Test
    void remoteModeNeedsTheClusterAddressAndAReadableConnectorJar() {
        assertThrows(IllegalArgumentException.class, () -> AppConfig.from(env("FLINK_MODE", "remote"), new Properties()));
        assertThrows(IllegalArgumentException.class, () -> AppConfig.from(
                env("FLINK_MODE", "remote", "FLINK_REST_ADDRESS", "flink", "FLINK_PIPELINE_JARS", "file:///nope.jar"),
                new Properties()));
    }

    @Test
    void badValuesAreErrorsNotDefaults() {
        assertThrows(IllegalArgumentException.class, () -> AppConfig.from(env("HTTP_PORT", "0"), new Properties()));
        assertThrows(IllegalArgumentException.class, () -> AppConfig.from(env("HTTP_PORT", "abc"), new Properties()));
        assertThrows(IllegalArgumentException.class,
                () -> AppConfig.from(env("QUERY_TIMEOUT_SECONDS", "0"), new Properties()));
        assertThrows(IllegalArgumentException.class, () -> AppConfig.from(env("FLINK_MODE", "cloud"), new Properties()));
        assertThrows(IllegalArgumentException.class, () -> AppConfig.from(env("DEMO_MODE", "yes"), new Properties()));
        assertThrows(IllegalArgumentException.class,
                () -> AppConfig.from(env("ALLOWED_ORIGINS", "https://a.example/path"), new Properties()));
    }
}

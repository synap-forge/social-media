package com.example.flinkquery.config;

import java.io.IOException;
import java.io.InputStream;
import java.net.URI;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Arrays;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Properties;
import java.util.Set;
import java.util.stream.Collectors;

/** Immutable, validated environment configuration; environment values override classpath defaults. */
public record AppConfig(
        String httpBind, int httpPort, String flussBootstrapServers, String flussDatabase, String flinkMode,
        String flinkRestAddress, int flinkRestPort, List<String> flinkPipelineJars,
        int defaultParallelism, int maxConcurrentQueries, long queryTimeoutSeconds,
        int maxResultRows, Set<String> allowedOrigins, String authToken, boolean demoMode) {

    public AppConfig {
        if (httpBind == null || httpBind.isBlank()) {
            throw new IllegalArgumentException("HTTP_BIND must not be blank");
        }
        port("HTTP_PORT", httpPort);
        port("FLINK_REST_PORT", flinkRestPort);
        if (!Set.of("local", "remote").contains(flinkMode)) {
            throw new IllegalArgumentException("FLINK_MODE must be local or remote");
        }
        if (defaultParallelism < 1 || maxConcurrentQueries < 1 || maxResultRows < 1) {
            throw new IllegalArgumentException(
                    "Parallelism, MAX_CONCURRENT_QUERIES and MAX_RESULT_ROWS must be positive");
        }
        // A REST request must never wait forever, so a timeout is mandatory here.
        if (queryTimeoutSeconds < 1) {
            throw new IllegalArgumentException("QUERY_TIMEOUT_SECONDS must be at least 1");
        }
        if (authToken == null || authToken.length() < 16) {
            throw new IllegalArgumentException("AUTH_TOKEN is required and must be at least 16 characters");
        }
        allowedOrigins = Set.copyOf(allowedOrigins);
        for (String origin : allowedOrigins) {
            URI uri = URI.create(origin);
            if (!Set.of("http", "https").contains(uri.getScheme() == null ? "" : uri.getScheme())
                    || uri.getHost() == null || uri.getRawUserInfo() != null
                    || uri.getRawQuery() != null || uri.getRawFragment() != null
                    || !uri.getRawPath().isEmpty()) {
                throw new IllegalArgumentException("Invalid origin (no paths, wildcards or null): " + origin);
            }
        }
        flinkPipelineJars = List.copyOf(flinkPipelineJars);
        if (!demoMode && (flussBootstrapServers == null || flussBootstrapServers.isBlank())) {
            throw new IllegalArgumentException("FLUSS_BOOTSTRAP_SERVERS is required");
        }
        // The database holds the result tables; the registered SQL names tables without it. Checked because it is
        // used as an identifier in a USE statement.
        if (flussDatabase == null || !flussDatabase.matches("[A-Za-z][A-Za-z0-9_]{0,63}")) {
            throw new IllegalArgumentException("FLUSS_DATABASE must be a plain identifier (letters, digits, _)");
        }
        if ("remote".equals(flinkMode)) {
            if (flinkRestAddress == null || flinkRestAddress.isBlank() || flinkPipelineJars.isEmpty()) {
                throw new IllegalArgumentException("Remote mode requires FLINK_REST_ADDRESS and FLINK_PIPELINE_JARS");
            }
            for (String jar : flinkPipelineJars) {
                URI uri = URI.create(jar);
                if (!"file".equals(uri.getScheme()) || !Files.isReadable(Path.of(uri))
                        || !jar.endsWith(".jar") || !Files.isRegularFile(Path.of(uri))) {
                    throw new IllegalArgumentException("Pipeline JAR must be a readable local file: URI: " + jar);
                }
            }
        }
    }

    public static AppConfig load() throws IOException {
        Properties defaults = new Properties();
        try (InputStream in = AppConfig.class.getResourceAsStream("/application.properties")) {
            if (in != null) {
                defaults.load(in);
            }
        }
        return from(System.getenv(), defaults);
    }

    public static AppConfig from(Map<String, String> env, Properties defaults) {
        return new AppConfig(
                value(env, defaults, "HTTP_BIND", "127.0.0.1"),
                integer(env, defaults, "HTTP_PORT", "8080"),
                value(env, defaults, "FLUSS_BOOTSTRAP_SERVERS", "localhost:9123"),
                value(env, defaults, "FLUSS_DATABASE", "social"),
                value(env, defaults, "FLINK_MODE", "local").toLowerCase(Locale.ROOT),
                value(env, defaults, "FLINK_REST_ADDRESS", ""),
                integer(env, defaults, "FLINK_REST_PORT", "8081"),
                split(value(env, defaults, "FLINK_PIPELINE_JARS", "")),
                integer(env, defaults, "DEFAULT_PARALLELISM", "1"),
                integer(env, defaults, "MAX_CONCURRENT_QUERIES", "10"),
                number(env, defaults, "QUERY_TIMEOUT_SECONDS", "30"),
                integer(env, defaults, "MAX_RESULT_ROWS", "1000"),
                Set.copyOf(split(value(env, defaults, "ALLOWED_ORIGINS", ""))),
                value(env, defaults, "AUTH_TOKEN", ""),
                bool(value(env, defaults, "DEMO_MODE", "false")));
    }

    /** Never prints the token. */
    @Override
    public String toString() {
        return "AppConfig[mode=" + flinkMode + ", bind=" + httpBind + ":" + httpPort + ", demo=" + demoMode + "]";
    }

    private static List<String> split(String value) {
        return Arrays.stream(value.split(",")).map(String::trim).filter(s -> !s.isEmpty())
                .collect(Collectors.toList());
    }

    private static String value(Map<String, String> env, Properties defaults, String key, String fallback) {
        return env.getOrDefault(key, defaults.getProperty(key, fallback)).trim();
    }

    private static long number(Map<String, String> env, Properties defaults, String key, String fallback) {
        try {
            return Long.parseLong(value(env, defaults, key, fallback));
        } catch (NumberFormatException e) {
            throw new IllegalArgumentException(key + " must be an integer", e);
        }
    }

    private static int integer(Map<String, String> env, Properties defaults, String key, String fallback) {
        long number = number(env, defaults, key, fallback);
        if (number < Integer.MIN_VALUE || number > Integer.MAX_VALUE) {
            throw new IllegalArgumentException(key + " is out of range");
        }
        return (int) number;
    }

    private static boolean bool(String value) {
        return switch (value.toLowerCase(Locale.ROOT)) {
            case "true" -> true;
            case "false" -> false;
            default -> throw new IllegalArgumentException("DEMO_MODE must be true or false");
        };
    }

    private static void port(String name, int value) {
        if (value < 1 || value > 65535) {
            throw new IllegalArgumentException(name + " must be between 1 and 65535");
        }
    }
}

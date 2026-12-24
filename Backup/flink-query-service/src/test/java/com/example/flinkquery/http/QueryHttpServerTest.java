package com.example.flinkquery.http;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertTrue;

import com.example.flinkquery.config.AppConfig;
import com.example.flinkquery.flink.FlinkQueryService;
import java.net.ServerSocket;
import java.net.URI;
import java.net.http.HttpClient;
import java.net.http.HttpRequest;
import java.net.http.HttpResponse;
import java.util.Map;
import java.util.Properties;
import org.junit.jupiter.api.AfterAll;
import org.junit.jupiter.api.BeforeAll;
import org.junit.jupiter.api.Test;

/** The real HTTP server in front of the real service on the mini cluster (demo table). */
class QueryHttpServerTest {
    private static final String TOKEN = "0123456789abcdef";
    private static FlinkQueryService service;
    private static QueryHttpServer server;
    private static String base;
    private static final HttpClient client = HttpClient.newHttpClient();

    @BeforeAll
    static void start() throws Exception {
        int port;
        try (ServerSocket s = new ServerSocket(0)) {
            port = s.getLocalPort();
        }
        AppConfig config = AppConfig.from(Map.of("AUTH_TOKEN", TOKEN, "DEMO_MODE", "true", "HTTP_PORT", String.valueOf(port),
                "QUERY_TIMEOUT_SECONDS", "20"), new Properties());
        service = new FlinkQueryService(config);
        server = new QueryHttpServer(config, service);
        server.start();
        base = "http://127.0.0.1:" + port;
    }

    @AfterAll
    static void stop() {
        service.close();
        server.stop();
    }

    private static HttpResponse<String> post(String path, String token, String type, String body) throws Exception {
        HttpRequest.Builder b = HttpRequest.newBuilder(URI.create(base + path))
                .POST(HttpRequest.BodyPublishers.ofString(body));
        if (token != null) b.header("Authorization", "Bearer " + token);
        if (type != null) b.header("Content-Type", type);
        return client.send(b.build(), HttpResponse.BodyHandlers.ofString());
    }

    @Test
    void healthNeedsNoToken() throws Exception {
        HttpResponse<String> r = client.send(HttpRequest.newBuilder(URI.create(base + "/healthz")).build(),
                HttpResponse.BodyHandlers.ofString());
        assertEquals(200, r.statusCode());
    }

    @Test
    void aMissingOrWrongTokenIsRefused() throws Exception {
        assertEquals(401, post("/v1/queries", null, "application/json", "{\"sql\":\"SELECT 1\"}").statusCode());
        assertEquals(401, post("/v1/queries", "wrong-token-000000", "application/json", "{\"sql\":\"SELECT 1\"}").statusCode());
    }

    @Test
    void theTokenInTheUrlIsNotAccepted() throws Exception {
        HttpResponse<String> r = client.send(HttpRequest.newBuilder(URI.create(base + "/v1/queries?token=" + TOKEN))
                .header("Content-Type", "application/json").POST(HttpRequest.BodyPublishers.ofString("{\"sql\":\"SELECT 1\"}"))
                .build(), HttpResponse.BodyHandlers.ofString());
        assertEquals(401, r.statusCode());
    }

    @Test
    void aQueryAnswersWithJsonRows() throws Exception {
        HttpResponse<String> r = post("/v1/queries", TOKEN, "application/json",
                "{\"sql\":\"SELECT 1 AS n1, 'a' AS letter\",\"maxRows\":10}");
        assertEquals(200, r.statusCode(), r.body());
        assertTrue(r.body().contains("\"rowCount\":1"), r.body());
        assertTrue(r.body().contains("\"n1\""), r.body());
    }

    @Test
    void badInputIsA4xxWithAnErrorCode() throws Exception {
        assertEquals(400, post("/v1/queries", TOKEN, "application/json", "{\"sql\":\"SELECT 1; SELECT 2\"}").statusCode());
        assertEquals(400, post("/v1/queries", TOKEN, "application/json", "{\"sql\":\"SELECT 1\",\"extra\":1}").statusCode());
        assertEquals(400, post("/v1/queries", TOKEN, "application/json", "not json").statusCode());
        assertEquals(415, post("/v1/queries", TOKEN, "text/plain", "{\"sql\":\"SELECT 1\"}").statusCode());
        assertEquals(413, post("/v1/queries", TOKEN, "application/json", "x".repeat(70_000)).statusCode());
        HttpResponse<String> unknown = post("/v1/queries", TOKEN, "application/json", "{\"sql\":\"SELECT * FROM missing_table\"}");
        assertEquals(422, unknown.statusCode());
        assertTrue(unknown.body().contains("query_rejected"), unknown.body());
    }
}

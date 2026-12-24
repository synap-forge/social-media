package com.example.flinkquery.http;

import com.example.flinkquery.config.AppConfig;
import com.example.flinkquery.flink.FlinkQueryService;
import com.example.flinkquery.flink.FlinkQueryService.RunningQuery;
import com.example.flinkquery.flink.QueryException;
import com.example.flinkquery.flink.QueryException.Code;
import com.example.flinkquery.flink.QueryResult;
import com.sun.net.httpserver.Headers;
import com.sun.net.httpserver.HttpExchange;
import com.sun.net.httpserver.HttpServer;
import org.slf4j.Logger;
import org.slf4j.LoggerFactory;

import java.io.IOException;
import java.io.OutputStream;
import java.net.InetAddress;
import java.net.InetSocketAddress;
import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.UUID;
import java.util.concurrent.ExecutionException;
import java.util.concurrent.Executors;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.TimeoutException;

/**
 * REST endpoint for the dashboard backend.
 *
 * <pre>
 * GET    /healthz            no auth
 * POST   /v1/queries         run one bounded query, wait for the rows
 * DELETE /v1/queries/{id}    cancel a running query (its POST then fails with 409 cancelled)
 * </pre>
 * Authentication is a bearer token in the Authorization header. The token is never accepted in a URL.
 */
public final class QueryHttpServer {
    private static final Logger LOG = LoggerFactory.getLogger(QueryHttpServer.class);
    private static final int MAX_BODY_BYTES = 65_536;
    private static final String QUERIES = "/v1/queries";

    private final AppConfig config;
    private final FlinkQueryService service;
    private final HttpServer server;
    private final byte[] tokenBytes;

    /** Status, body (null for none) and extra headers of one reply. */
    private record Response(int status, Object body, Map<String, String> headers) {}

    public QueryHttpServer(AppConfig config, FlinkQueryService service) throws IOException {
        this.config = config;
        this.service = service;
        this.tokenBytes = config.authToken().getBytes(StandardCharsets.UTF_8);
        this.server = HttpServer.create(
                new InetSocketAddress(InetAddress.getByName(config.httpBind()), config.httpPort()), 0);
        // Handlers block while a query runs, so each request gets its own virtual thread.
        this.server.setExecutor(Executors.newVirtualThreadPerTaskExecutor());
        this.server.createContext("/", this::handle);
    }

    public void start() {
        server.start();
        LOG.info("REST server listening on {}:{}", config.httpBind(), config.httpPort());
    }

    public void stop() {
        server.stop(5);
    }

    private void handle(HttpExchange exchange) {
        long startNanos = System.nanoTime();
        String method = exchange.getRequestMethod();
        String path = exchange.getRequestURI().getPath();
        Map<String, String> cors = Map.of();
        Response response;
        try (exchange) {
            try {
                cors = corsHeaders(exchange);
                response = dispatch(exchange, method, path, cors);
            } catch (QueryException e) {
                response = error(e.code(), e.getMessage(), cors);
            } catch (IllegalArgumentException e) {
                response = error(Code.INVALID, e.getMessage(), cors);
            } catch (Exception e) {
                LOG.error("Unhandled error {} {}", method, path, e);
                response = error(Code.FAILED, "Internal error", cors);
            }
            respond(exchange, response);
            LOG.info("HTTP {} {} -> {} in {} ms", method, path, response.status(),
                    TimeUnit.NANOSECONDS.toMillis(System.nanoTime() - startNanos));
        } catch (IOException e) {
            LOG.debug("Could not deliver response for {} {}", method, path, e);
        }
    }

    private Response dispatch(HttpExchange exchange, String method, String path, Map<String, String> cors) {
        if ("OPTIONS".equals(method)) {
            Map<String, String> headers = new LinkedHashMap<>(cors);
            if (!cors.isEmpty()) {
                headers.put("Access-Control-Allow-Methods", "POST, DELETE, OPTIONS");
                headers.put("Access-Control-Allow-Headers", "Authorization, Content-Type");
                headers.put("Access-Control-Max-Age", "600");
            }
            return new Response(204, null, headers);
        }
        if ("/healthz".equals(path)) {
            if (!"GET".equals(method)) return methodNotAllowed("GET", cors);
            return new Response(200, Map.of("status", "ok"), cors);
        }
        authenticate(exchange);
        if (QUERIES.equals(path)) {
            if (!"POST".equals(method)) return methodNotAllowed("POST", cors);
            return runQuery(exchange, cors);
        }
        if (path.startsWith(QUERIES + "/")) {
            if (!"DELETE".equals(method)) return methodNotAllowed("DELETE", cors);
            String id = Json.validateId(path.substring(QUERIES.length() + 1));
            service.cancel(id);
            return new Response(202, Map.of("id", id, "status", "cancelling"), cors);
        }
        throw new QueryException(Code.NOT_FOUND, "Unknown path");
    }

    private Response runQuery(HttpExchange exchange, Map<String, String> cors) {
        String contentType = exchange.getRequestHeaders().getFirst("Content-Type");
        if (contentType == null || !contentType.toLowerCase(Locale.ROOT).startsWith("application/json")) {
            throw new QueryException(Code.UNSUPPORTED_MEDIA_TYPE, "Content-Type must be application/json");
        }
        byte[] body;
        try {
            body = exchange.getRequestBody().readNBytes(MAX_BODY_BYTES + 1);
        } catch (IOException e) {
            throw new IllegalArgumentException("Could not read request body");
        }
        if (body.length > MAX_BODY_BYTES) {
            throw new QueryException(Code.PAYLOAD_TOO_LARGE, "Body exceeds " + MAX_BODY_BYTES + " bytes");
        }
        Json.QueryRequest request = Json.parseRequest(new String(body, StandardCharsets.UTF_8), service.maxResultRows());
        String id = request.id() != null ? request.id() : UUID.randomUUID().toString();
        int maxRows = request.maxRows() != null ? request.maxRows() : service.maxResultRows();

        RunningQuery query = service.submit(id, request.sql(), maxRows);
        QueryResult result = await(query);

        Map<String, String> headers = new LinkedHashMap<>(cors);
        headers.put("X-Query-Id", id);
        return new Response(200, resultBody(result), headers);
    }

    private QueryResult await(RunningQuery query) {
        try {
            // finish() always completes the future; the margin only guards against a stuck cleanup.
            return query.result().get(service.timeoutSeconds() + 60, TimeUnit.SECONDS);
        } catch (ExecutionException e) {
            if (e.getCause() instanceof QueryException qe) throw qe;
            throw new QueryException(Code.FAILED, "Query failed");
        } catch (TimeoutException e) {
            cancelQuietly(query.id());
            throw new QueryException(Code.TIMEOUT, "Query did not finish in time and is being cancelled");
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
            cancelQuietly(query.id());
            throw new QueryException(Code.SHUTTING_DOWN, "Request interrupted");
        }
    }

    private void cancelQuietly(String id) {
        try {
            service.cancel(id);
        } catch (QueryException ignored) {
            // already finished
        }
    }

    private static Map<String, Object> resultBody(QueryResult result) {
        List<Map<String, String>> columns = new ArrayList<>();
        for (QueryResult.Column column : result.columns()) {
            Map<String, String> entry = new LinkedHashMap<>();
            entry.put("name", column.name());
            entry.put("type", column.type());
            columns.add(entry);
        }
        Map<String, Object> body = new LinkedHashMap<>();
        body.put("id", result.id());
        body.put("columns", columns);
        body.put("rows", result.rows());
        body.put("rowCount", result.rows().size());
        body.put("truncated", result.truncated());
        body.put("durationMs", result.durationMs());
        return body;
    }

    private void authenticate(HttpExchange exchange) {
        String header = exchange.getRequestHeaders().getFirst("Authorization");
        if (header == null || !header.regionMatches(true, 0, "Bearer ", 0, 7)) {
            throw new QueryException(Code.UNAUTHORIZED, "Missing bearer token");
        }
        byte[] presented = header.substring(7).trim().getBytes(StandardCharsets.UTF_8);
        if (!MessageDigest.isEqual(tokenBytes, presented)) {
            throw new QueryException(Code.UNAUTHORIZED, "Invalid bearer token");
        }
    }

    /** No Origin header means a server-to-server call; a present Origin must be on the allow list. */
    private Map<String, String> corsHeaders(HttpExchange exchange) {
        String origin = exchange.getRequestHeaders().getFirst("Origin");
        if (origin == null) return Map.of();
        if (!config.allowedOrigins().contains(origin)) {
            throw new QueryException(Code.FORBIDDEN, "Origin not allowed");
        }
        return Map.of("Access-Control-Allow-Origin", origin, "Vary", "Origin");
    }

    private static Response methodNotAllowed(String allow, Map<String, String> cors) {
        Map<String, String> headers = new LinkedHashMap<>(cors);
        headers.put("Allow", allow);
        return error(Code.METHOD_NOT_ALLOWED, "Use " + allow + " for this path", headers);
    }

    private static Response error(Code code, String message, Map<String, String> headers) {
        Map<String, String> detail = new LinkedHashMap<>();
        detail.put("code", code.slug());
        detail.put("message", message);
        return new Response(code.status(), Map.of("error", detail), headers);
    }

    private static void respond(HttpExchange exchange, Response response) throws IOException {
        Headers headers = exchange.getResponseHeaders();
        response.headers().forEach(headers::set);
        headers.set("Cache-Control", "no-store");
        headers.set("X-Content-Type-Options", "nosniff");
        if (response.status() == 401) headers.set("WWW-Authenticate", "Bearer");
        if (response.status() == 429) headers.set("Retry-After", "1");
        if (response.body() == null) {
            exchange.sendResponseHeaders(response.status(), -1);
            return;
        }
        byte[] bytes = Json.write(response.body());
        headers.set("Content-Type", "application/json; charset=utf-8");
        exchange.sendResponseHeaders(response.status(), bytes.length);
        try (OutputStream out = exchange.getResponseBody()) {
            out.write(bytes);
        }
    }
}

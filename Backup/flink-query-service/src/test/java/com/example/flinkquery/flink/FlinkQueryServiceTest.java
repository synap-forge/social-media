package com.example.flinkquery.flink;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertThrows;
import static org.junit.jupiter.api.Assertions.assertTrue;

import com.example.flinkquery.config.AppConfig;
import com.example.flinkquery.flink.QueryException.Code;
import java.util.Map;
import java.util.Properties;
import java.util.concurrent.ExecutionException;
import java.util.concurrent.TimeUnit;
import org.junit.jupiter.api.AfterAll;
import org.junit.jupiter.api.BeforeAll;
import org.junit.jupiter.api.Test;

/** Runs real Flink batch jobs on the in-process mini cluster, against the generated demo table (no Fluss needed). */
class FlinkQueryServiceTest {
    private static FlinkQueryService service;

    @BeforeAll
    static void start() {
        service = new FlinkQueryService(AppConfig.from(Map.of(
                "AUTH_TOKEN", "0123456789abcdef", "DEMO_MODE", "true",
                "MAX_CONCURRENT_QUERIES", "2", "QUERY_TIMEOUT_SECONDS", "20", "MAX_RESULT_ROWS", "50"), new Properties()));
    }

    @AfterAll
    static void stop() {
        service.close();
    }

    private static QueryException failure(FlinkQueryService.RunningQuery q) throws Exception {
        try {
            q.result().get(60, TimeUnit.SECONDS);
        } catch (ExecutionException e) {
            return (QueryException) e.getCause();
        }
        throw new AssertionError("expected a failure");
    }

    @Test
    void aQueryReturnsItsRowsAndColumns() throws Exception {
        QueryResult r = service.submit("q-rows", "SELECT store_id, COUNT(*) AS n FROM orders GROUP BY store_id", 50)
                .result().get(60, TimeUnit.SECONDS);
        assertEquals(List_of("store_id", "n"), r.columns().stream().map(QueryResult.Column::name).toList());
        assertEquals(5, r.rows().size());
        assertFalse(r.truncated());
    }

    @Test
    void moreRowsThanMaxRowsAreCutAndFlagged() throws Exception {
        QueryResult r = service.submit("q-cut", "SELECT order_id FROM orders", 10).result().get(60, TimeUnit.SECONDS);
        assertEquals(10, r.rows().size());
        assertTrue(r.truncated());
    }

    @Test
    void anInvalidStatementIsRefusedBeforeItTakesAPermit() {
        assertThrows(IllegalArgumentException.class, () -> service.submit("q-bad", "SELECT 1; SELECT 2", 5));
        assertThrows(IllegalArgumentException.class, () -> service.submit("q-big", "SELECT 1", 51));
    }

    @Test
    void anUnknownTableIsRejectedWhilePlanning() throws Exception {
        assertEquals(Code.REJECTED, failure(service.submit("q-unknown", "SELECT * FROM no_such_table", 5)).code());
    }

    @Test
    void whenAllPermitsAreTakenTheNextRequestGetsBusyAtOnce() throws Exception {
        String slow = "SELECT COUNT(*) FROM orders a, orders b, orders c, orders d";
        var first = service.submit("q-slow-1", slow, 5);
        var second = service.submit("q-slow-2", slow, 5);
        QueryException busy = assertThrows(QueryException.class, () -> service.submit("q-slow-3", slow, 5));
        assertEquals(Code.BUSY, busy.code());
        assertEquals(429, busy.code().status());
        service.cancel("q-slow-1");
        service.cancel("q-slow-2");
        assertEquals(Code.CANCELLED, failure(first).code());
        assertEquals(Code.CANCELLED, failure(second).code());
        // The permits come back after the cleanup.
        QueryResult again = service.submit("q-after", "SELECT 1 AS n1", 5).result().get(60, TimeUnit.SECONDS);
        assertEquals(1, again.rows().size());
    }

    @Test
    void theSameIdCannotRunTwice() throws Exception {
        var running = service.submit("q-dup", "SELECT COUNT(*) FROM orders a, orders b, orders c, orders d", 5);
        QueryException e = assertThrows(QueryException.class, () -> service.submit("q-dup", "SELECT 1", 5));
        assertEquals(Code.CONFLICT, e.code());
        service.cancel("q-dup");
        assertEquals(Code.CANCELLED, failure(running).code());
    }

    @Test
    void cancellingAnUnknownIdIsNotFound() {
        assertEquals(Code.NOT_FOUND, assertThrows(QueryException.class, () -> service.cancel("nope")).code());
    }

    private static java.util.List<String> List_of(String... s) {
        return java.util.List.of(s);
    }
}

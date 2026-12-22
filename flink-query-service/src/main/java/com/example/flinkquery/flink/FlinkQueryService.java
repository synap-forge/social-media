package com.example.flinkquery.flink;

import com.example.flinkquery.config.AppConfig;
import com.example.flinkquery.flink.QueryException.Code;
import org.apache.flink.configuration.Configuration;
import org.apache.flink.configuration.CoreOptions;
import org.apache.flink.configuration.DeploymentOptions;
import org.apache.flink.configuration.PipelineOptions;
import org.apache.flink.configuration.RestOptions;
import org.apache.flink.core.execution.JobClient;
import org.apache.flink.table.api.EnvironmentSettings;
import org.apache.flink.table.api.TableEnvironment;
import org.apache.flink.table.api.TableResult;
import org.apache.flink.types.Row;
import org.apache.flink.util.CloseableIterator;
import org.slf4j.Logger;
import org.slf4j.LoggerFactory;

import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.CompletionException;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.ExecutionException;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.ScheduledExecutorService;
import java.util.concurrent.ScheduledFuture;
import java.util.concurrent.Semaphore;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicBoolean;
import java.util.concurrent.locks.ReentrantLock;

/**
 * Owns the shared Table API environment and runs one bounded batch query per request.
 * Admission never queues: when all permits are taken the caller is told to retry.
 */
public final class FlinkQueryService implements AutoCloseable {
    private static final Logger LOG = LoggerFactory.getLogger(FlinkQueryService.class);
    private final TableEnvironment tableEnv;
    private final ReentrantLock tableLock = new ReentrantLock();
    private final ReentrantLock lifecycleLock = new ReentrantLock();
    private final ExecutorService workers = Executors.newVirtualThreadPerTaskExecutor();
    private final ExecutorService cleanupWorkers = Executors.newVirtualThreadPerTaskExecutor();
    // Calcite metadata providers are thread-local, so locking alone does not make a
    // Flink planner portable between threads. All planning runs on this one thread.
    private final ExecutorService planner = Executors.newSingleThreadExecutor(
            Thread.ofVirtual().name("flink-planner").factory());
    private final ScheduledExecutorService timer = Executors.newSingleThreadScheduledExecutor(
            Thread.ofPlatform().daemon().name("query-timeouts").factory());
    private final Map<String, RunningQuery> active = new ConcurrentHashMap<>();
    private final Semaphore permits;
    private final long timeoutSeconds;
    private final int maxResultRows;
    private boolean closed;

    public FlinkQueryService(AppConfig config) {
        permits = new Semaphore(config.maxConcurrentQueries());
        timeoutSeconds = config.queryTimeoutSeconds();
        maxResultRows = config.maxResultRows();
        try {
            tableEnv = CompletableFuture.supplyAsync(() -> createEnvironment(config), planner).join();
        } catch (CompletionException e) {
            planner.shutdown();
            workers.shutdown();
            cleanupWorkers.shutdown();
            timer.shutdown();
            throw new IllegalStateException("Could not initialize Flink TableEnvironment", e.getCause());
        }
    }

    private static TableEnvironment createEnvironment(AppConfig config) {
        Configuration conf = new Configuration();
        conf.set(DeploymentOptions.TARGET, config.flinkMode());
        conf.set(CoreOptions.DEFAULT_PARALLELISM, config.defaultParallelism());
        if ("remote".equals(config.flinkMode())) {
            conf.set(RestOptions.ADDRESS, config.flinkRestAddress());
            conf.set(RestOptions.PORT, config.flinkRestPort());
            conf.set(PipelineOptions.JARS, config.flinkPipelineJars());
        }
        // Batch mode: every request needs a bounded result. A streaming scan would never finish.
        TableEnvironment tableEnv = TableEnvironment.create(EnvironmentSettings.newInstance()
                .inBatchMode().withConfiguration(conf).build());
        if (config.demoMode()) {
            // 'number-of-rows' is what makes the datagen source bounded; without it Flink 2.3 refuses every batch query
            // on this table ("table source is unbounded"), even when one field is a sequence.
            tableEnv.executeSql("""
                    CREATE TEMPORARY TABLE orders (
                      order_id BIGINT, store_id INT, amount DOUBLE, ts TIMESTAMP(3)
                    ) WITH (
                      'connector' = 'datagen',
                      'number-of-rows' = '1000',
                      'fields.order_id.kind' = 'sequence',
                      'fields.order_id.start' = '1', 'fields.order_id.end' = '1000',
                      'fields.store_id.min' = '1', 'fields.store_id.max' = '5',
                      'fields.amount.min' = '1', 'fields.amount.max' = '100'
                    )
                    """);
        } else {
            tableEnv.executeSql("CREATE CATALOG fluss_catalog WITH ('type'='fluss',"
                    + "'bootstrap.servers'='" + config.flussBootstrapServers().replace("'", "''") + "')");
            tableEnv.useCatalog("fluss_catalog");
            tableEnv.useDatabase(config.flussDatabase());
        }
        return tableEnv;
    }

    public int maxResultRows() { return maxResultRows; }

    public long timeoutSeconds() { return timeoutSeconds; }

    /**
     * Validates, reserves capacity and starts the query. Throws QueryException(BUSY) at once when
     * no permit is free, and IllegalArgumentException for an invalid statement or maxRows.
     */
    public RunningQuery submit(String id, String sql, int maxRows) {
        String validated = SqlValidator.validate(sql);
        if (maxRows < 1 || maxRows > maxResultRows) {
            throw new IllegalArgumentException("maxRows must be between 1 and " + maxResultRows);
        }
        RunningQuery query;
        lifecycleLock.lock();
        try {
            if (closed) throw new QueryException(Code.SHUTTING_DOWN, "Server is shutting down");
            if (active.containsKey(id)) {
                throw new QueryException(Code.CONFLICT, "Query id is still in use; use a new id");
            }
            if (!permits.tryAcquire()) {
                throw new QueryException(Code.BUSY, "Global query limit reached; retry shortly");
            }
            query = new RunningQuery(id, validated, maxRows);
            active.put(id, query);
        } finally {
            lifecycleLock.unlock();
        }
        query.start();
        return query;
    }

    /** Cancels an active query; the waiting request then fails with CANCELLED. */
    public void cancel(String id) {
        RunningQuery query = active.get(id);
        if (query == null) throw new QueryException(Code.NOT_FOUND, "No active query with this id");
        query.cancel(new QueryException(Code.CANCELLED, "Query cancelled by client"));
    }

    /** A single query's lifecycle; cancellation also covers jobs returned after a slow submission. */
    public final class RunningQuery {
        private final String id;
        private final String sql;
        private final int maxRows;
        private final CompletableFuture<QueryResult> result = new CompletableFuture<>();
        private final ReentrantLock state = new ReentrantLock();
        private final AtomicBoolean started = new AtomicBoolean();
        private final long startNanos = System.nanoTime();
        private volatile QueryException cancellation;
        private volatile ScheduledFuture<?> timeout;
        private boolean terminal;
        private JobClient job;
        private CloseableIterator<Row> iterator;
        private CompletableFuture<Void> cleanup;
        // Touched only by the worker thread.
        private boolean submitted;
        private boolean truncated;
        private List<QueryResult.Column> columns = List.of();
        private final List<List<Object>> rows = new ArrayList<>();

        private RunningQuery(String id, String sql, int maxRows) {
            this.id = id;
            this.sql = sql;
            this.maxRows = maxRows;
        }

        public String id() { return id; }

        /** Completes with the rows, or exceptionally with a QueryException. */
        public CompletableFuture<QueryResult> result() { return result; }

        private void start() {
            if (!started.compareAndSet(false, true)) throw new IllegalStateException("Query already started");
            lifecycleLock.lock();
            try {
                if (closed) {
                    cancel(new QueryException(Code.SHUTTING_DOWN, "Server is shutting down"));
                    finish(null, false);
                    return;
                }
                timeout = timer.schedule(() -> cancel(new QueryException(Code.TIMEOUT,
                        "Query exceeded " + timeoutSeconds + " seconds")), timeoutSeconds, TimeUnit.SECONDS);
                workers.execute(this::run);
            } finally {
                lifecycleLock.unlock();
            }
        }

        void cancel(QueryException reason) {
            state.lock();
            try {
                if (terminal || cancellation != null) return;
                cancellation = reason;
                if (job != null || iterator != null) beginCleanup(true);
            } finally {
                state.unlock();
            }
        }

        private void run() {
            LOG.info("Query start id={}", id);
            Exception failure = null;
            boolean resultsExhausted = false;
            try {
                if (cancellation != null) return;
                TableResult tableResult;
                tableLock.lockInterruptibly();
                try {
                    if (cancellation != null) return;
                    tableResult = planner.submit(() -> tableEnv.sqlQuery(sql).execute()).get();
                } finally {
                    tableLock.unlock();
                }
                submitted = true;
                // Publish job and iterator together. Cancellation during submission is remembered,
                // not implemented by interrupting execute(), which could orphan a submitted job.
                state.lock();
                try {
                    job = tableResult.getJobClient().orElse(null);
                    if (cancellation == null) iterator = tableResult.collect();
                    if (cancellation != null) return;
                } finally {
                    state.unlock();
                }
                columns = ResultMapper.columns(tableResult.getResolvedSchema());
                int arity = columns.size();
                while (cancellation == null && iterator.hasNext()) {
                    if (rows.size() >= maxRows) {
                        truncated = true;
                        break;
                    }
                    rows.add(ResultMapper.row(iterator.next(), arity));
                    if (rows.size() == 1) LOG.info("Query first-row id={} latencyMs={}", id, elapsedMillis());
                }
                // A truncated query still has a running job, so cleanup must cancel it.
                resultsExhausted = cancellation == null && !truncated;
            } catch (Exception e) {
                if (e instanceof InterruptedException) Thread.currentThread().interrupt();
                if (cancellation == null) {
                    failure = unwrap(e);
                    LOG.warn("Query failed id={}", id, e);
                }
            } finally {
                finish(failure, resultsExhausted);
            }
        }

        // Called only under state lock, after resources have been published.
        private CompletableFuture<Void> beginCleanup(boolean cancelJob) {
            if (cleanup == null) {
                JobClient ownedJob = job;
                CloseableIterator<Row> ownedIterator = iterator;
                cleanup = CompletableFuture.runAsync(() -> {
                    Exception failure = null;
                    CompletableFuture<Void> cancellation = null;
                    // Exhausting collect() already confirms completion; cancelling a finished
                    // job would fail, so it is only cancelled when results were not exhausted.
                    if (cancelJob && ownedJob != null) {
                        try {
                            cancellation = ownedJob.cancel();
                        } catch (RuntimeException e) {
                            if (!jobAlreadyEnded(ownedJob, e)) failure = e;
                        }
                    }
                    try {
                        if (ownedIterator != null) ownedIterator.close();
                    } catch (Exception e) {
                        if (failure == null) failure = e;
                        else failure.addSuppressed(e);
                    }
                    try {
                        if (cancellation != null) cancellation.get(20, TimeUnit.SECONDS);
                    } catch (Exception e) {
                        if (e instanceof InterruptedException) Thread.currentThread().interrupt();
                        if (!jobAlreadyEnded(ownedJob, e)) {
                            if (failure == null) failure = e;
                            else failure.addSuppressed(e);
                        }
                    }
                    if (failure != null) throw new CompletionException(failure);
                }, cleanupWorkers);
            }
            return cleanup;
        }

        private void finish(Exception failure, boolean resultsExhausted) {
            CompletableFuture<Void> closing;
            state.lock();
            try {
                closing = beginCleanup(!resultsExhausted);
            } finally {
                state.unlock();
            }
            try {
                closing.join();
            } catch (CompletionException e) {
                LOG.error("Query cleanup failed id={}; verify job termination on the Flink cluster", id, e);
                failure = new QueryException(Code.FAILED,
                        "Query cleanup failed; check the Flink cluster for an orphaned job");
            }
            ScheduledFuture<?> scheduled = timeout;
            if (scheduled != null) scheduled.cancel(false);
            state.lock();
            try {
                terminal = true;
            } finally {
                state.unlock();
            }
            active.remove(id, this);
            permits.release();
            QueryException cancelled = cancellation;
            String reason = failure != null ? "error" : cancelled != null ? cancelled.code().slug() : "done";
            LOG.info("Query end id={} rows={} truncated={} durationMs={} reason={}",
                    id, rows.size(), truncated, elapsedMillis(), reason);
            if (failure != null) {
                result.completeExceptionally(toException(failure));
            } else if (cancelled != null) {
                result.completeExceptionally(cancelled);
            } else {
                result.complete(new QueryResult(id, columns, rows, truncated, elapsedMillis()));
            }
        }

        private QueryException toException(Exception failure) {
            if (failure instanceof QueryException qe) return qe;
            return new QueryException(submitted ? Code.FAILED : Code.REJECTED, errorMessage(failure));
        }

        private long elapsedMillis() { return TimeUnit.NANOSECONDS.toMillis(System.nanoTime() - startNanos); }
    }

    /**
     * A query that stops at maxRows cancels its job, but a small job has often finished by then, and Flink refuses to
     * cancel a finished job. That is not an orphan: the job is gone. Only a failure that leaves the job's state unknown
     * (cluster unreachable) is reported.
     */
    private static boolean jobAlreadyEnded(JobClient job, Throwable failure) {
        for (Throwable c = failure; c != null; c = c.getCause()) {
            // The in-process cluster of local mode shuts down by itself when its only job ends.
            if (c instanceof IllegalStateException && c.getMessage() != null && c.getMessage().contains("MiniCluster")) {
                return true;
            }
        }
        try {
            return job.getJobStatus().get(5, TimeUnit.SECONDS).isGloballyTerminalState();
        } catch (Exception e) {
            if (e instanceof InterruptedException) Thread.currentThread().interrupt();
            return false;
        }
    }

    private static Exception unwrap(Exception e) {
        if (e instanceof ExecutionException && e.getCause() instanceof Exception cause) return cause;
        return e;
    }

    private static String errorMessage(Exception failure) {
        String message = failure.getMessage();
        if (message == null || message.isBlank()) return failure.getClass().getSimpleName();
        return message.substring(0, Math.min(message.length(), 1000));
    }

    @Override
    public void close() {
        lifecycleLock.lock();
        try {
            if (closed) return;
            closed = true;
            active.values().forEach(query ->
                    query.cancel(new QueryException(Code.SHUTTING_DOWN, "Server is shutting down")));
            timer.shutdownNow();
            workers.shutdown();
        } finally {
            lifecycleLock.unlock();
        }
        try {
            if (!workers.awaitTermination(45, TimeUnit.SECONDS)) {
                LOG.error("Shutdown deadline exceeded; {} queries may still be submitting or cleaning up", active.size());
            }
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
            LOG.error("Shutdown interrupted; inspect Flink cluster for remaining jobs", e);
        } finally {
            // Keep cleanup available for a late submission even if the shutdown deadline expired.
            if (workers.isTerminated()) {
                cleanupWorkers.shutdown();
                try {
                    planner.submit(() -> {
                        for (String catalog : tableEnv.listCatalogs()) {
                            tableEnv.getCatalog(catalog).ifPresent(org.apache.flink.table.catalog.Catalog::close);
                        }
                    }).get(10, TimeUnit.SECONDS);
                } catch (Exception e) {
                    if (e instanceof InterruptedException) Thread.currentThread().interrupt();
                    LOG.error("Failed to close Flink catalogs during shutdown", e);
                } finally {
                    planner.shutdown();
                }
            }
        }
    }
}

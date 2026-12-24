package com.example.flinkquery;

import com.example.flinkquery.config.AppConfig;
import com.example.flinkquery.flink.FlinkQueryService;
import com.example.flinkquery.http.QueryHttpServer;

import java.util.concurrent.CountDownLatch;
import java.util.concurrent.atomic.AtomicBoolean;

/** Standalone application entry point with ordered, idempotent shutdown. */
public final class Application {
    private Application() {}

    public static void main(String[] args) throws Exception {
        AppConfig config = AppConfig.load();
        FlinkQueryService queries = new FlinkQueryService(config);
        QueryHttpServer server = new QueryHttpServer(config, queries);
        AtomicBoolean closing = new AtomicBoolean();
        CountDownLatch stopped = new CountDownLatch(1);
        Runnable shutdown = () -> {
            if (!closing.compareAndSet(false, true)) return;
            try {
                // Cancels running queries first, so waiting requests answer quickly,
                // then the HTTP server drains the last responses.
                queries.close();
            } finally {
                server.stop();
                stopped.countDown();
            }
        };
        Runtime.getRuntime().addShutdownHook(Thread.ofPlatform().name("app-shutdown").unstarted(shutdown));
        try {
            server.start();
            stopped.await();
        } finally {
            shutdown.run();
        }
    }
}

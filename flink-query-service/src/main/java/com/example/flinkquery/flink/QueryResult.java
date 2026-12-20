package com.example.flinkquery.flink;

import java.util.List;

/** A finished, bounded result. {@code truncated} is true when more rows existed than maxRows allowed. */
public record QueryResult(String id, List<Column> columns, List<List<Object>> rows,
                          boolean truncated, long durationMs) {
    public record Column(String name, String type) {}
}

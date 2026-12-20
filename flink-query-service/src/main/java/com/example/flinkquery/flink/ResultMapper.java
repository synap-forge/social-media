package com.example.flinkquery.flink;

import org.apache.flink.table.catalog.Column;
import org.apache.flink.table.catalog.ResolvedSchema;
import org.apache.flink.types.Row;

import java.lang.reflect.Array;
import java.math.BigDecimal;
import java.sql.Timestamp;
import java.time.temporal.TemporalAccessor;
import java.util.ArrayList;
import java.util.HashSet;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Set;

/** Stable, lossless conversion of external Flink row values into JSON-friendly Java values. */
final class ResultMapper {
    private ResultMapper() {}

    static List<QueryResult.Column> columns(ResolvedSchema schema) {
        List<QueryResult.Column> columns = new ArrayList<>();
        Set<String> seen = new HashSet<>();
        for (Column c : schema.getColumns()) {
            if (c.getName() == null || !seen.add(c.getName())) {
                throw new IllegalArgumentException("Result column names must be non-null and unique; use SQL aliases");
            }
            columns.add(new QueryResult.Column(c.getName(), c.getDataType().toString()));
        }
        return columns;
    }

    static List<Object> row(Row row, int expectedArity) {
        if (expectedArity != row.getArity()) {
            throw new IllegalArgumentException("Result column count does not match row field count");
        }
        return rowValues(row);
    }

    private static List<Object> rowValues(Row row) {
        List<Object> values = new ArrayList<>(row.getArity());
        for (int i = 0; i < row.getArity(); i++) values.add(value(row.getField(i)));
        return values;
    }

    private static Object value(Object value) {
        return switch (value) {
            case null -> null;
            case BigDecimal decimal -> decimal.toPlainString();
            case Timestamp timestamp -> timestamp.toLocalDateTime().toString();
            case java.sql.Date date -> date.toLocalDate().toString();
            case java.sql.Time time -> time.toLocalTime().toString();
            case TemporalAccessor temporal -> temporal.toString();
            case java.time.Duration duration -> duration.toString();
            case java.time.Period period -> period.toString();
            case Boolean bool -> bool;
            case Double number when !Double.isFinite(number) ->
                    throw new IllegalArgumentException("Non-finite DOUBLE cannot be represented as a JSON number");
            case Float number when !Float.isFinite(number) ->
                    throw new IllegalArgumentException("Non-finite FLOAT cannot be represented as a JSON number");
            case Number number -> number;
            case String string -> string;
            case byte[] bytes -> java.util.Base64.getEncoder().encodeToString(bytes);
            case Row nested -> rowValues(nested);
            case List<?> list -> list.stream().map(ResultMapper::value).toList();
            case Map<?, ?> map -> {
                Map<String, Object> converted = new LinkedHashMap<>();
                for (var entry : map.entrySet()) {
                    if (!(entry.getKey() instanceof String key)) {
                        throw new IllegalArgumentException("Only string-keyed MAP values are supported");
                    }
                    converted.put(key, value(entry.getValue()));
                }
                yield converted;
            }
            default -> {
                if (!value.getClass().isArray()) {
                    throw new IllegalArgumentException("Unsupported result type: " + value.getClass().getName());
                }
                List<Object> array = new ArrayList<>();
                for (int i = 0; i < Array.getLength(value); i++) array.add(value(Array.get(value, i)));
                yield array;
            }
        };
    }
}

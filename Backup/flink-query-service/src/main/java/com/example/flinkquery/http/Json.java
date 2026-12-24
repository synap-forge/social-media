package com.example.flinkquery.http;

import com.fasterxml.jackson.core.JsonProcessingException;
import com.fasterxml.jackson.core.StreamReadFeature;
import com.fasterxml.jackson.databind.DeserializationFeature;
import com.fasterxml.jackson.databind.JsonNode;
import com.fasterxml.jackson.databind.ObjectMapper;
import com.fasterxml.jackson.databind.json.JsonMapper;

import java.util.Iterator;
import java.util.Set;

/** Strict request parsing and response encoding. */
final class Json {
    private static final ObjectMapper MAPPER = JsonMapper.builder()
            .enable(StreamReadFeature.STRICT_DUPLICATE_DETECTION)
            .enable(DeserializationFeature.FAIL_ON_TRAILING_TOKENS)
            .build();
    private static final Set<String> REQUEST_FIELDS = Set.of("id", "sql", "maxRows");

    private Json() {}

    /** id and maxRows are optional; the caller applies defaults. */
    record QueryRequest(String id, String sql, Integer maxRows) {}

    static QueryRequest parseRequest(String text, int maxRowsLimit) {
        JsonNode node;
        try {
            node = MAPPER.readTree(text);
        } catch (JsonProcessingException e) {
            throw new IllegalArgumentException("Invalid JSON body");
        }
        if (node == null || !node.isObject()) {
            throw new IllegalArgumentException("Body must be a JSON object");
        }
        for (Iterator<String> names = node.fieldNames(); names.hasNext(); ) {
            String name = names.next();
            if (!REQUEST_FIELDS.contains(name)) {
                throw new IllegalArgumentException("Unexpected field: " + name);
            }
        }
        JsonNode sql = node.get("sql");
        if (sql == null || !sql.isTextual() || sql.textValue().isBlank()) {
            throw new IllegalArgumentException("sql must be a non-empty string");
        }
        String id = null;
        JsonNode idNode = node.get("id");
        if (idNode != null) {
            if (!idNode.isTextual()) throw new IllegalArgumentException("id must be a string");
            id = validateId(idNode.textValue());
        }
        Integer maxRows = null;
        JsonNode rowsNode = node.get("maxRows");
        if (rowsNode != null) {
            if (!rowsNode.isIntegralNumber() || !rowsNode.canConvertToInt()
                    || rowsNode.intValue() < 1 || rowsNode.intValue() > maxRowsLimit) {
                throw new IllegalArgumentException("maxRows must be an integer between 1 and " + maxRowsLimit);
            }
            maxRows = rowsNode.intValue();
        }
        return new QueryRequest(id, sql.textValue(), maxRows);
    }

    static String validateId(String id) {
        if (id == null || id.isBlank() || id.length() > 128 || id.chars().anyMatch(Character::isISOControl)) {
            throw new IllegalArgumentException("id must contain 1-128 characters without control characters");
        }
        return id;
    }

    static byte[] write(Object value) {
        try {
            return MAPPER.writeValueAsBytes(value);
        } catch (JsonProcessingException e) {
            throw new IllegalStateException("Cannot encode response", e);
        }
    }
}

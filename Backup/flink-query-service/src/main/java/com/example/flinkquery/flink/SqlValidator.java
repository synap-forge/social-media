package com.example.flinkquery.flink;

import java.util.Locale;
import java.util.Set;

/** Lexical statement boundary validation, leaving SQL grammar and query-only validation to Flink. */
public final class SqlValidator {
    private SqlValidator() {}

    public static String validate(String sql) {
        if (sql == null || sql.isBlank()) {
            throw new IllegalArgumentException("Query must not be empty");
        }
        StringBuilder clean = new StringBuilder();
        char quote = 0;
        int blockDepth = 0;
        boolean lineComment = false;
        boolean ended = false;
        int terminator = -1;
        for (int i = 0; i < sql.length(); i++) {
            char c = sql.charAt(i);
            char next = i + 1 < sql.length() ? sql.charAt(i + 1) : '\0';
            if (lineComment) {
                if (c == '\n' || c == '\r') {
                    lineComment = false;
                    clean.append(' ');
                }
            } else if (blockDepth > 0) {
                if (c == '/' && next == '*') {
                    blockDepth++;
                    i++;
                } else if (c == '*' && next == '/') {
                    blockDepth--;
                    i++;
                }
            } else if (quote != 0) {
                clean.append(c);
                if (c == quote) {
                    if (next == quote) {
                        clean.append(next);
                        i++;
                    } else {
                        quote = 0;
                    }
                }
            } else if (c == '-' && next == '-') {
                lineComment = true;
                clean.append(' ');
                i++;
            } else if (c == '/' && next == '*') {
                blockDepth = 1;
                clean.append(' ');
                i++;
            } else if (Character.isWhitespace(c)) {
                clean.append(c);
            } else if (ended) {
                throw new IllegalArgumentException("Only one SQL statement is allowed");
            } else if (c == ';') {
                ended = true;
                terminator = i;
            } else {
                clean.append(c);
                if (c == '\'' || c == '"' || c == '`') {
                    quote = c;
                }
            }
        }
        if (quote != 0 || blockDepth > 0) {
            throw new IllegalArgumentException("Unterminated SQL quote or comment");
        }
        String normalized = clean.toString().trim();
        if (normalized.isEmpty()) {
            throw new IllegalArgumentException("Query must not be empty");
        }
        String keyword = normalized.split("[^A-Za-z_]", 2)[0].toUpperCase(Locale.ROOT);
        if (Set.of("INSERT", "CREATE", "ALTER", "DROP", "DELETE", "UPDATE", "MERGE",
                "USE", "SET", "RESET", "EXECUTE", "TRUNCATE", "EXPLAIN", "SHOW", "DESCRIBE")
                .contains(keyword)) {
            throw new IllegalArgumentException("Only queries are supported; DDL, DML and commands are not allowed");
        }
        // Preserve optimizer hints and comments; only remove the terminal statement delimiter.
        return ended ? sql.substring(0, terminator).trim() : sql.trim();
    }
}

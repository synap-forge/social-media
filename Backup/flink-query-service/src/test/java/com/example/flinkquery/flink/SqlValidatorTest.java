package com.example.flinkquery.flink;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertThrows;

import org.junit.jupiter.api.Test;

class SqlValidatorTest {
    @Test
    void aSingleQueryPassesAndATrailingSemicolonIsRemoved() {
        assertEquals("SELECT 1", SqlValidator.validate("SELECT 1"));
        assertEquals("SELECT 1", SqlValidator.validate("  SELECT 1 ;  "));
    }

    @Test
    void aSemicolonInsideAStringOrAComment_isNotAStatementBoundary() {
        assertEquals("SELECT ';' AS x", SqlValidator.validate("SELECT ';' AS x"));
        assertEquals("SELECT 1 -- a; b", SqlValidator.validate("SELECT 1 -- a; b"));
        assertEquals("SELECT /* a; b */ 1", SqlValidator.validate("SELECT /* a; b */ 1"));
    }

    @Test
    void twoStatementsAreRejected() {
        assertThrows(IllegalArgumentException.class, () -> SqlValidator.validate("SELECT 1; SELECT 2"));
        assertThrows(IllegalArgumentException.class, () -> SqlValidator.validate("SELECT 1; DROP TABLE x"));
    }

    @Test
    void commandsAndDataChangesAreRejected() {
        for (String sql : new String[] {"INSERT INTO t VALUES (1)", "drop table t", "CREATE TABLE t (a INT)", "SET 'a'='b'",
                "USE CATALOG c", "  /* hide */ DELETE FROM t", "-- note\nUPDATE t SET a = 1", "SHOW TABLES", "EXPLAIN SELECT 1"}) {
            assertThrows(IllegalArgumentException.class, () -> SqlValidator.validate(sql), sql);
        }
    }

    @Test
    void emptyAndUnterminatedInputIsRejected() {
        assertThrows(IllegalArgumentException.class, () -> SqlValidator.validate(null));
        assertThrows(IllegalArgumentException.class, () -> SqlValidator.validate("   "));
        assertThrows(IllegalArgumentException.class, () -> SqlValidator.validate(";"));
        assertThrows(IllegalArgumentException.class, () -> SqlValidator.validate("SELECT 'abc"));
        assertThrows(IllegalArgumentException.class, () -> SqlValidator.validate("SELECT 1 /* open"));
    }
}

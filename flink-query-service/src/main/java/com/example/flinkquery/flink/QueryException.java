package com.example.flinkquery.flink;

/** A failure with a stable machine-readable code and the HTTP status it maps to. No stack trace is captured. */
public final class QueryException extends RuntimeException {
    public enum Code {
        INVALID(400, "invalid_request"),
        UNAUTHORIZED(401, "unauthorized"),
        FORBIDDEN(403, "forbidden"),
        NOT_FOUND(404, "not_found"),
        METHOD_NOT_ALLOWED(405, "method_not_allowed"),
        CONFLICT(409, "id_in_use"),
        CANCELLED(409, "cancelled"),
        PAYLOAD_TOO_LARGE(413, "payload_too_large"),
        UNSUPPORTED_MEDIA_TYPE(415, "unsupported_media_type"),
        /** Flink refused the statement while planning it (unknown table, bad SQL, not a query). */
        REJECTED(422, "query_rejected"),
        /** All query permits are in use; the caller should retry shortly. */
        BUSY(429, "busy"),
        /** The job was submitted but failed, or the cluster could not be reached. */
        FAILED(500, "query_failed"),
        SHUTTING_DOWN(503, "shutting_down"),
        TIMEOUT(504, "timeout");

        private final int status;
        private final String slug;

        Code(int status, String slug) {
            this.status = status;
            this.slug = slug;
        }

        public int status() { return status; }
        public String slug() { return slug; }
    }

    private final Code code;

    public QueryException(Code code, String message) {
        super(message, null, false, false);
        this.code = code;
    }

    public Code code() { return code; }
}

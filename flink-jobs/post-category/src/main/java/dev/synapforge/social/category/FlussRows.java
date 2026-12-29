package dev.synapforge.social.category;

import org.apache.flink.api.common.typeinfo.TypeInformation;
import org.apache.flink.api.common.typeinfo.Types;
import org.apache.fluss.flink.row.OperationType;
import org.apache.fluss.flink.row.RowWithOp;
import org.apache.fluss.flink.sink.serializer.FlussSerializationSchema;
import org.apache.fluss.flink.source.deserializer.FlussDeserializationSchema;
import org.apache.fluss.record.ChangeType;
import org.apache.fluss.record.LogRecord;
import org.apache.fluss.row.BinaryString;
import org.apache.fluss.row.GenericRow;
import org.apache.fluss.row.InternalRow;
import org.apache.fluss.row.TimestampLtz;
import org.apache.fluss.types.RowType;

/** city_posts changes in, post_labels changes out. */
final class FlussRows {

    /** Emits a post as JSON, or "" for the old half of an update, which the job filters out. */
    static final class CityPosts implements FlussDeserializationSchema<String> {
        private int author;
        private int post;
        private int place;
        private int time;
        private int text;

        @Override
        public void open(InitializationContext context) {
            RowType type = context.getRowSchema();
            author = column(type, "author_key");
            post = column(type, "post_key");
            place = column(type, "place_id");
            time = column(type, "event_time");
            text = column(type, "text");
        }

        private static int column(RowType type, String name) {
            int index = type.getFieldIndex(name);
            if (index < 0) {
                throw new IllegalStateException("city_posts has no column " + name);
            }
            return index;
        }

        @Override
        public String deserialize(LogRecord record) {
            if (record.getChangeType() == ChangeType.UPDATE_BEFORE) {
                return "";
            }
            boolean deleted = record.getChangeType() == ChangeType.DELETE;
            InternalRow row = record.getRow();
            return new Post(deleted, row.getString(author).toString(), row.getString(post).toString(),
                    row.getString(place).toString(), row.getTimestampLtz(time, 3).getEpochMillisecond(),
                    deleted ? "" : row.getString(text).toString(), "", 0).toJson();
        }

        @Override
        public TypeInformation<String> getProducedType(org.apache.fluss.types.RowType scanRowType) {
            return Types.STRING;
        }
    }

    /** Columns in the order of schemas/fluss/pk/post_labels.sql. */
    static final class PostLabels implements FlussSerializationSchema<String> {
        @Override
        public void open(InitializationContext context) {}

        @Override
        public RowWithOp serialize(String json) {
            Post post = Post.fromJson(json);
            GenericRow row = GenericRow.of(
                    BinaryString.fromString(post.authorKey()),
                    BinaryString.fromString(post.postKey()),
                    BinaryString.fromString(post.placeId()),
                    TimestampLtz.fromEpochMillis(post.eventTime()),
                    BinaryString.fromString(post.category()),
                    post.score());
            return new RowWithOp(row, post.deleted() ? OperationType.DELETE : OperationType.UPSERT);
        }
    }
}

package dev.synapforge.social.embedding;

import dev.synapforge.social.embedding.model.EmbeddingModel;
import org.apache.flink.api.common.typeinfo.TypeInformation;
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

/** city_posts changes in, post_vectors changes out. */
final class FlussRows {

    /** Emits nothing (null) for the old half of an update. */
    static final class CityPosts implements FlussDeserializationSchema<Post> {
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
        public Post deserialize(LogRecord record) {
            if (record.getChangeType() == ChangeType.UPDATE_BEFORE) {
                return null;
            }
            boolean deleted = record.getChangeType() == ChangeType.DELETE;
            InternalRow row = record.getRow();
            return new Post(deleted, row.getString(author).toString(), row.getString(post).toString(),
                    row.getString(place).toString(), row.getTimestampLtz(time, 3).getEpochMillisecond(),
                    deleted ? "" : row.getString(text).toString());
        }

        @Override
        public TypeInformation<Post> getProducedType(RowType scanRowType) {
            return TypeInformation.of(Post.class);
        }
    }

    /** Columns in the order of schemas/fluss/pk/post_vectors.sql. */
    static final class PostVectors implements FlussSerializationSchema<PostVector> {
        @Override
        public void open(InitializationContext context) {}

        @Override
        public RowWithOp serialize(PostVector vector) {
            GenericRow row = GenericRow.of(
                    BinaryString.fromString(vector.authorKey()),
                    BinaryString.fromString(vector.postKey()),
                    BinaryString.fromString(vector.placeId()),
                    TimestampLtz.fromEpochMillis(vector.eventTime()),
                    BinaryString.fromString(EmbeddingModel.NAME),
                    vector.embedding());
            return new RowWithOp(row, vector.deleted() ? OperationType.DELETE : OperationType.UPSERT);
        }
    }
}

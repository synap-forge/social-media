package dev.synapforge.social.city;

import java.util.Arrays;
import java.util.Objects;
import org.apache.flink.table.annotation.DataTypeHint;
import org.apache.flink.table.annotation.FunctionHint;
import org.apache.flink.table.functions.FunctionContext;
import org.apache.flink.table.functions.TableFunction;
import org.apache.flink.types.Row;

/** {@link CityMatcher} as a SQL table function: one row per tracked city a post is about. */
@FunctionHint(output = @DataTypeHint("ROW<place_id STRING, matched_by STRING>"))
public class MatchCities extends TableFunction<Row> {
    private static final long serialVersionUID = 1L;

    private transient CityMatcher matcher;

    @Override
    public void open(FunctionContext context) {
        matcher = CityMatcher.load();
    }

    public void eval(String text, String[] hashtags) {
        var tags = hashtags == null ? null : Arrays.stream(hashtags).filter(Objects::nonNull).toList();
        for (var match : matcher.match(text, tags)) {
            collect(Row.of(match.placeId(), match.matchedBy()));
        }
    }
}

package dev.synapforge.social.gap;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertNull;

import java.time.Instant;
import java.time.temporal.ChronoUnit;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import org.junit.jupiter.api.Test;

class GapTest {
    private static final Instant T = Instant.parse("2026-01-10T00:00:00Z");

    private static Instant h(int hours) {
        return T.plus(hours, ChronoUnit.HOURS);
    }

    private static Gap.Score only(long posts, Double z, List<Gap.Alert> alerts, List<Gap.Measured> measured) {
        return Gap.score(List.of(new Gap.Chatter(T, posts, z)), alerts, measured).getFirst();
    }

    @Test
    void anAlertNobodyTalksAboutAndChatterWithoutAnAlertScoreDifferently() {
        Gap.Score warned = only(0, 0.0, List.of(new Gap.Alert("a", T, h(2), 3)), List.of());
        Gap.Score noisy = only(12, 6.0, List.of(), List.of());
        assertEquals("quiet_warning", warned.verdict());
        assertEquals(-3, warned.gap());
        assertEquals("unexplained_chatter", noisy.verdict());
        assertEquals(3, noisy.gap());
    }

    @Test
    void chatterAndDataTogetherAgree() {
        Gap.Score s = only(12, 9.0, List.of(), List.of(new Gap.Measured(T, false, 2)));
        assertEquals("agreement", s.verdict());
        assertEquals(2, s.gap());
    }

    @Test
    void withoutHistoryOnlyAHandfulOfPostsCanBeJudged() {
        assertEquals("quiet_warning", only(2, null, List.of(), List.of(new Gap.Measured(T, false, 2))).verdict());
        Gap.Score many = only(9, null, List.of(), List.of());
        assertEquals("no_baseline", many.verdict());
        assertNull(many.gap());
    }

    @Test
    void anAlertHoldsUntilItsNextVersionOrExpiry() {
        Map<Instant, Integer> hours = Gap.alertHours(List.of(
                new Gap.Alert("a", h(0), h(10), 3),
                new Gap.Alert("a", h(2), h(10), 2),
                new Gap.Alert("a", h(4), h(10), 0),   // cancelled
                new Gap.Alert("b", h(6), null, 1)));
        assertEquals(3, hours.get(h(1)));
        assertEquals(2, hours.get(h(3)));
        assertNull(hours.get(h(4)));
        assertEquals(1, hours.get(h(29)));
        assertNull(hours.get(h(30)));
    }

    @Test
    void aQuakeCountsForThreeHours() {
        Map<Instant, Integer> hours = Gap.measuredHours(List.of(new Gap.Measured(T.plusSeconds(600), true, 2)));
        assertEquals(2, hours.get(h(2)));
        assertNull(hours.get(h(3)));
    }

    @Test
    void leadIsPositiveWhenPostsComeFirstAndNegativeWhenTheyFollow() {
        assertEquals(2, peaks(10, 12).leadHours());
        assertEquals(-3, peaks(15, 12).leadHours());
    }

    @Test
    void flatSeriesHaveNoLead() {
        assertNull(only(5, 3.0, List.of(), List.of()).leadHours());
    }

    @Test
    void aStrayPostOrAMinorReadingGivesNoLead() {
        assertNull(peaks(10, 12, 2, 3).leadHours());
        assertNull(peaks(10, 12, 20, 1).leadHours());
    }

    /** 24 hours with a burst of posts at one hour and a severe measurement at another; returns the last hour. */
    private static Gap.Score peaks(int postHour, int severeHour) {
        return peaks(postHour, severeHour, 20, 3);
    }

    private static Gap.Score peaks(int postHour, int severeHour, long burst, int severity) {
        List<Gap.Chatter> chatter = new ArrayList<>();
        for (int i = 0; i < 24; i++) {
            chatter.add(new Gap.Chatter(h(i), i == postHour ? burst : i == 23 ? 1 : 0, 0.0));
        }
        return Gap.score(chatter, List.of(), List.of(new Gap.Measured(h(severeHour), false, severity))).getLast();
    }
}

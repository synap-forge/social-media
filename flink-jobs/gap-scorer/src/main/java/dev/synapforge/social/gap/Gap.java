package dev.synapforge.social.gap;

import java.time.Duration;
import java.time.Instant;
import java.time.temporal.ChronoUnit;
import java.util.ArrayList;
import java.util.Comparator;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/** The gap rules for one place and topic (docs/gap.md). No Flink types, so they can be tested on their own. */
final class Gap {
    static final int MIN_POSTS = 3;
    static final Duration ALERT_WITHOUT_EXPIRY = Duration.ofHours(24);
    static final int QUAKE_HOURS = 3;
    static final int LAG_HOURS = 6;
    static final int LAG_WINDOW_HOURS = 24;
    static final int LAG_MIN_PAIRS = 12;
    static final double LAG_MIN_CORRELATION = 0.5;
    static final int LAG_MIN_SEVERITY = 2;

    /** One scored hour from chatter_scores; zscore is null while there is not enough history. */
    record Chatter(Instant hour, long posts, Double zscore) {}

    /** One version of one alert; expires may be null. */
    record Alert(String id, Instant sent, Instant expires, int severity) {}

    /** A measurement or quake above a threshold. */
    record Measured(Instant time, boolean quake, int severity) {}

    record Score(Instant hour, long posts, Double zscore, Integer chatterLevel, int alertSeverity,
                 int measuredSeverity, Integer gap, String verdict, Integer leadHours, Double correlation) {}

    record Lead(int hours, double correlation) {}

    private Gap() {}

    /** Scores every hour in {@code chatter}, which holds one entry per hour (zero posts included). */
    static List<Score> score(List<Chatter> chatter, List<Alert> alerts, List<Measured> measured) {
        List<Chatter> hours = chatter.stream().sorted(Comparator.comparing(Chatter::hour)).toList();
        Map<Instant, Integer> alertAt = alertHours(alerts);
        Map<Instant, Integer> measuredAt = measuredHours(measured);
        Map<Instant, Long> posts = new HashMap<>();
        Map<Instant, Integer> data = new HashMap<>();
        for (Chatter c : hours) {
            posts.put(c.hour(), c.posts());
            data.put(c.hour(), Math.max(alertAt.getOrDefault(c.hour(), 0), measuredAt.getOrDefault(c.hour(), 0)));
        }
        List<Score> out = new ArrayList<>();
        for (Chatter c : hours) {
            int alert = alertAt.getOrDefault(c.hour(), 0);
            int sensed = measuredAt.getOrDefault(c.hour(), 0);
            int severity = data.get(c.hour());
            Integer level = chatterLevel(c.posts(), c.zscore());
            Lead lead = c.posts() == 0 && severity == 0 ? null : lead(posts, data, c.hour());
            out.add(new Score(c.hour(), c.posts(), c.zscore(), level, alert, sensed,
                    level == null ? null : level - severity, verdict(level, severity),
                    lead == null ? null : lead.hours(), lead == null ? null : lead.correlation()));
        }
        return out;
    }

    /** 0 to 4. A handful of posts is never unusual, whatever the history; otherwise the z-score decides. */
    static Integer chatterLevel(long posts, Double zscore) {
        if (posts < MIN_POSTS) {
            return 0;
        }
        if (zscore == null) {
            return null;
        }
        return zscore >= 8 ? 4 : zscore >= 5 ? 3 : zscore >= 3 ? 2 : zscore >= 2 ? 1 : 0;
    }

    static String verdict(Integer chatterLevel, int severity) {
        if (chatterLevel == null) {
            return "no_baseline";
        }
        if (chatterLevel >= 1) {
            return severity == 0 ? "unexplained_chatter" : "agreement";
        }
        return severity >= 2 ? "quiet_warning" : "quiet";
    }

    /** An alert version holds from when it was sent until the next version, or until it expires. */
    static Map<Instant, Integer> alertHours(List<Alert> alerts) {
        Map<String, List<Alert>> byId = new HashMap<>();
        alerts.forEach(a -> byId.computeIfAbsent(a.id(), k -> new ArrayList<>()).add(a));
        Map<Instant, Integer> hours = new HashMap<>();
        for (List<Alert> versions : byId.values()) {
            versions.sort(Comparator.comparing(Alert::sent));
            for (int i = 0; i < versions.size(); i++) {
                Alert a = versions.get(i);
                Instant end = a.expires() != null ? a.expires() : a.sent().plus(ALERT_WITHOUT_EXPIRY);
                if (i + 1 < versions.size() && versions.get(i + 1).sent().isBefore(end)) {
                    end = versions.get(i + 1).sent();
                }
                if (a.severity() == 0) {
                    continue;
                }
                for (Instant h = a.sent().truncatedTo(ChronoUnit.HOURS); h.isBefore(end); h = h.plus(1, ChronoUnit.HOURS)) {
                    hours.merge(h, a.severity(), Math::max);
                }
            }
        }
        return hours;
    }

    static Map<Instant, Integer> measuredHours(List<Measured> measured) {
        Map<Instant, Integer> hours = new HashMap<>();
        for (Measured m : measured) {
            Instant start = m.time().truncatedTo(ChronoUnit.HOURS);
            for (int i = 0; i < (m.quake() ? QUAKE_HOURS : 1); i++) {
                hours.merge(start.plus(i, ChronoUnit.HOURS), m.severity(), Math::max);
            }
        }
        return hours;
    }

    /**
     * Cross-correlation of posts and severity over the 24 hours ending at {@code end}: the shift, up to 6 hours either
     * way, at which they match best. Positive means posts came first.
     */
    static Lead lead(Map<Instant, Long> posts, Map<Instant, Integer> severity, Instant end) {
        Instant from = end.minus(LAG_WINDOW_HOURS - 1, ChronoUnit.HOURS);
        // A stray post next to a light shower correlates perfectly by chance, so both sides need something real.
        boolean burst = false, event = false;
        for (Instant h = from; !h.isAfter(end); h = h.plus(1, ChronoUnit.HOURS)) {
            burst |= posts.getOrDefault(h, 0L) >= MIN_POSTS;
            event |= severity.getOrDefault(h, 0) >= LAG_MIN_SEVERITY;
        }
        if (!burst || !event) {
            return null;
        }
        Lead best = null;
        for (int distance = 0; distance <= LAG_HOURS; distance++) {
            for (int lag : distance == 0 ? new int[] {0} : new int[] {distance, -distance}) {
                List<double[]> pairs = new ArrayList<>();
                for (Instant h = from; !h.isAfter(end); h = h.plus(1, ChronoUnit.HOURS)) {
                    Instant later = h.plus(lag, ChronoUnit.HOURS);
                    if (posts.containsKey(h) && !later.isBefore(from) && !later.isAfter(end) && severity.containsKey(later)) {
                        pairs.add(new double[] {posts.get(h), severity.get(later)});
                    }
                }
                Double r = pairs.size() < LAG_MIN_PAIRS ? null : correlation(pairs);
                if (r != null && r >= LAG_MIN_CORRELATION && (best == null || r > best.correlation() + 1e-9)) {
                    best = new Lead(lag, r);
                }
            }
        }
        return best;
    }

    /** Pearson correlation, or null when either side never changes. */
    static Double correlation(List<double[]> pairs) {
        double n = pairs.size(), x = 0, y = 0;
        for (double[] p : pairs) {
            x += p[0] / n;
            y += p[1] / n;
        }
        double xy = 0, xx = 0, yy = 0;
        for (double[] p : pairs) {
            xy += (p[0] - x) * (p[1] - y);
            xx += (p[0] - x) * (p[0] - x);
            yy += (p[1] - y) * (p[1] - y);
        }
        return xx == 0 || yy == 0 ? null : xy / Math.sqrt(xx * yy);
    }
}

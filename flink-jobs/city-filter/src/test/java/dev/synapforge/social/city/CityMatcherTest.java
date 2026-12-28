package dev.synapforge.social.city;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertTrue;

import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.List;
import java.util.regex.Pattern;
import org.junit.jupiter.api.Test;

/** All example posts are invented. */
class CityMatcherTest {
    private static final String TOKYO = "1850147";
    private static final String LONDON = "2643743";
    private static final String LONDON_ON = "6058560";
    private static final String VICTORIA = "6174041";
    private static final String VANCOUVER = "6173331";
    private static final String MONTREAL = "6077243";

    private final CityMatcher matcher = CityMatcher.load();

    private List<String> ids(String text, String... tags) {
        return matcher.match(text, List.of(tags)).stream().map(CityMatcher.Match::placeId).toList();
    }

    @Test
    void aCapitalisedNameIsAMatchWithOrWithoutAccents() {
        assertEquals(List.of(TOKYO), ids("Snow in Tokyo tonight"));
        assertEquals(List.of(MONTREAL), ids("Montreal traffic again"));
        assertEquals(List.of(TOKYO), ids("今日の東京は雪です"));
        assertEquals(List.of(), ids("i love tokyo ramen"));
        assertEquals(List.of(), ids("Tokyotown is a game"));
    }

    @Test
    void theSignalIsReported() {
        assertEquals("text", matcher.match("Tokyo at night", List.of()).getFirst().matchedBy());
        assertEquals("hashtag", matcher.match("what a night", List.of("tokyo")).getFirst().matchedBy());
        assertEquals("both", matcher.match("Tokyo at night", List.of("tokyo")).getFirst().matchedBy());
        assertEquals("hashtag", matcher.match("so pretty #Tokyo", List.of("tokyo")).getFirst().matchedBy());
    }

    @Test
    void aRegionDecidesBetweenPlacesWithOneName() {
        assertEquals(List.of(LONDON), ids("Rain in London again"));
        assertEquals(List.of(LONDON_ON), ids("Rain in London, Ontario again"));
        assertEquals(List.of(LONDON_ON), ids("so much rain", "ldnont"));
    }

    @Test
    void namesThatArePeopleOrWordsNeedMore() {
        assertEquals(List.of(), ids("Nice one, Victoria"));
        assertEquals(List.of(VICTORIA), ids("Ferry to Victoria, BC is late"));
        assertEquals(List.of(), ids("Sydney said she would call"));
        assertEquals(List.of("2147714"), ids("The fireworks in Sydney were great"));
    }

    @Test
    void teamsAndOtherNamesAreNotTheCity() {
        assertEquals(List.of(), ids("Real Madrid won again"));
        assertEquals(List.of(), ids("Manchester United lost"));
        assertEquals(List.of(), ids("I read it in the New York Times"));
        assertEquals(List.of("6122091"), ids("House fire in Richmond Hill"));
    }

    @Test
    void titlesAndNamesThatHoldACityAreLeftOut() {
        for (String text : new String[] {"Murray Head - One Night In Bangkok", "It's Always Sunny in Philadelphia",
            "NEW PHILADELPHIA OH climate report", "Label: London Records", "The New York Jets lost",
            "Melbourne Stars win", "A def jam Fight for New York rematch", "東京インテリアのソファ"}) {
            assertEquals(List.of(), ids(text), text);
        }
        assertEquals(List.of(TOKYO), ids("東京インテリアに行った後、東京で食事"));
        assertEquals(List.of(LONDON), ids("London Records shop is busy, London is wet"));
    }

    @Test
    void onePostCanBeAboutSeveralCities() {
        assertEquals(List.of(VANCOUVER, TOKYO), ids("Flying from Vancouver to Tokyo"));
        assertEquals(List.of(), ids("", new String[0]));
        assertEquals(List.of(), matcher.match(null, null));
    }

    @Test
    void everyTrackedPlaceHasARule() throws IOException {
        var ids = Pattern.compile("\"id\": \"(\\d+)\"")
                .matcher(Files.readString(Path.of("../../data/watchlist/places.json")))
                .results().map(r -> r.group(1)).toList();
        var rules = Files.readAllLines(Path.of("src/main/resources/cities.tsv"), StandardCharsets.UTF_8).stream()
                .filter(l -> !l.startsWith("#")).map(l -> l.split("\t")[0]).toList();
        assertEquals(115, ids.size());
        assertTrue(rules.containsAll(ids) && ids.containsAll(rules), "cities.tsv and places.json differ");
    }
}

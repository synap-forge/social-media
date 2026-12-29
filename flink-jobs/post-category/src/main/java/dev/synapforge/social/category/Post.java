package dev.synapforge.social.category;

/** A change to city_posts on its way through the agent. A deleted post carries no text. */
public record Post(boolean deleted, String authorKey, String postKey, String placeId, long eventTime, String text,
        String category, double score) {

    String key() {
        return authorKey + "|" + postKey + "|" + placeId;
    }

    Post labelled(String newCategory, double newScore) {
        return new Post(deleted, authorKey, postKey, placeId, eventTime, "", newCategory, newScore);
    }

    /** Agent events carry JSON text, which keeps its type wherever Flink Agents stores it. */
    String toJson() {
        return Json.write(this);
    }

    static Post fromJson(Object json) {
        return Json.read((String) json);
    }
}

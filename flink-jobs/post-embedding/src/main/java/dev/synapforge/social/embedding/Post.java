package dev.synapforge.social.embedding;

/** A change to city_posts. A deleted post carries no text. */
public record Post(boolean deleted, String authorKey, String postKey, String placeId, long eventTime, String text) {}

package dev.synapforge.social.embedding;

/** A change to post_vectors. A deleted post has an empty embedding. */
public record PostVector(boolean deleted, String authorKey, String postKey, String placeId, long eventTime,
        byte[] embedding) {}

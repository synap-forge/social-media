package dev.synapforge.social.category;

import com.fasterxml.jackson.core.JsonProcessingException;
import com.fasterxml.jackson.databind.ObjectMapper;

final class Json {
    private static final ObjectMapper MAPPER = new ObjectMapper();

    static String write(Post post) {
        try {
            return MAPPER.writeValueAsString(post);
        } catch (JsonProcessingException e) {
            throw new IllegalStateException(e);
        }
    }

    static Post read(String json) {
        try {
            return MAPPER.readValue(json, Post.class);
        } catch (JsonProcessingException e) {
            throw new IllegalStateException("not a post", e); // the text is left out of the message on purpose
        }
    }
}

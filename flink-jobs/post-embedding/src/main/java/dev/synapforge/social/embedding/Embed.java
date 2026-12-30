package dev.synapforge.social.embedding;

import dev.synapforge.social.embedding.model.EmbeddingModel;
import org.apache.flink.api.common.functions.OpenContext;
import org.apache.flink.api.common.functions.RichMapFunction;

/** One model call per new or changed post; a delete passes straight through, so it cannot overtake its post. */
final class Embed extends RichMapFunction<Post, PostVector> {

    @Override
    public void open(OpenContext context) {
        // Registered with Flink, so a restarted or cancelled job does not leave the model in memory.
        getRuntimeContext().registerUserCodeClassLoaderReleaseHookIfAbsent("embedding-model", EmbeddingModel::release);
    }

    @Override
    public PostVector map(Post post) throws Exception {
        byte[] embedding = post.deleted() ? new byte[0] : EmbeddingModel.shared().embed(post.text());
        return new PostVector(post.deleted(), post.authorKey(), post.postKey(), post.placeId(), post.eventTime(),
                embedding);
    }
}

package dev.synapforge.social.category;

import dev.synapforge.social.category.model.CategoryModel;
import org.apache.flink.agents.api.Event;
import org.apache.flink.agents.api.InputEvent;
import org.apache.flink.agents.api.OutputEvent;
import org.apache.flink.agents.api.agents.Agent;
import org.apache.flink.agents.api.annotation.Action;
import org.apache.flink.agents.api.context.RunnerContext;

/** One action: give the post a category with the model in this TaskManager. A delete passes through. */
public class CategoryAgent extends Agent {

    @Action(listenEventTypes = {InputEvent.EVENT_TYPE})
    public static void categorize(Event event, RunnerContext ctx) throws Exception {
        Post post = Post.fromJson(InputEvent.fromEvent(event).getInput());
        if (!post.deleted()) {
            CategoryModel.Result result = CategoryModel.shared().classify(post.text());
            post = post.labelled(result.category(), result.score());
        }
        ctx.sendEvent(new OutputEvent(post.toJson()));
    }
}

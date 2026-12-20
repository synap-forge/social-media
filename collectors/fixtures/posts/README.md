# Post fixtures

About 55 invented posts (no real handles, DIDs or links) with the events the extractor must give for the starter
watchlist in `data/`. They are written by us; none is a real person's post. The extractor tests read `posts.json`.

Each entry has `text`, `langs` (the language tags the author's app set) and `expect`:

- `events`: `[place id, topic]` pairs, in order (places by first appearance, then topics by first appearance)
- `lang`: the language the extractor must use, or `null` when it gives up
- `dropped`: `null` for a post that gives events, otherwise `Empty`, `UnknownLanguage`, `NotWeather` or `NoPlace`

Cases worth knowing: a wrong default tag (`fr` on English text), places with one name (London, Paris) told apart by
language or context words, a post with two places and two topics (all four pairs: the extractor does not tie a topic
to a place), and languages without keywords (German, Japanese).

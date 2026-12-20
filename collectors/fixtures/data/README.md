# Test data

A copy of the 11-place starter set (`watchlist/places.json`) with the keyword and threshold files, used only by the
tests of the collectors, so they do not change when the real watchlist in `data/` is rebuilt. It keeps cases the real
list should not have: Paris in Texas next to Paris in France, London in Ontario next to London in England.

The real data lives in `data/`; one test in `crates/watchlist/tests/data.rs` checks that it loads.

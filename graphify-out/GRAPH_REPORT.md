# Graph Report - social-media  (2026-12-29)

## Corpus Check
- 243 files · ~100,493 words
- Verdict: corpus is large enough that graph structure adds value.
- Unclassified: 40 file(s) not represented in the graph (top: .cap 16, (none) 12, .toml 3)

## Summary
- 2874 nodes · 5902 edges · 213 communities (120 shown, 93 thin omitted)
- Extraction: 97% EXTRACTED · 3% INFERRED · 0% AMBIGUOUS · INFERRED: 195 edges (avg confidence: 0.85)
- Token cost: 0 input · 0 output

## Graph Freshness
- Built from commit: `bffc1e56`
- Run `git rev-parse HEAD` and compare to check if the graph is stale.
- Run `graphify update .` after code changes (no API cost).

## Community Hubs (Navigation)
- alerts-reader/src/source.rs
- Path
- app.rs
- cap.rs
- quake-poller/src/poller.rs
- ConfigReader
- containers
- jetstream-reader/src/source.rs
- weather-poller/src/poller.rs
- message.rs
- CityMatcher.java
- Middleware dashboard-strip-prefix
- org.junit.jupiter.api.Test
- containers
- containers
- e2e-replay/src/main.rs
- collectors-ci.yml
- pipeline.rs
- map.rs
- View
- places.rs
- sink.rs
- open_meteo.rs
- api.rs
- fluss.rs
- follow.rs
- MsgType
- dashboard-deploy.yml
- super
- Fluss table definitions
- tests.rs
- CitySummarySqlTest.java
- sync
- keywords.rs
- hashmap
- charts.rs
- fluss-connector.sh
- CityDashboard.tsx
- Timestamp
- FlinkQueryService
- alerts-reader/src/main.rs
- jetstream-reader/src/main.rs
- codes.rs
- ShutdownToken
- CityMatcher
- guard.rs
- package.json
- Post
- QueryHttpServer
- WorldMap.tsx
- record.rs
- ResultMapper.java
- AppConfig
- Code
- PostWords
- FlussRows.java
- schema.rs
- Place
- with
- next
- compilerOptions
- cursor-store/src/lib.rs
- Record
- template
- Cursor
- FlinkQueryService.java
- scripts
- alerts-reader/tests/lifecycle.rs
- dashboard/cloudflare/worker.test.mjs
- labels
- spec
- labels
- ShutdownToken
- Project: "Pulse of the Internet", a public real-time demo (v2: no Pinot)
- App.tsx
- run
- fluss_store.rs
- fluss-read-spike/src/main.rs
- weather
- fluss_target.rs
- containers
- event-model
- dashboard/src/main.rs
- Collectors on K3s (production, Tasklane #370)
- Table
- publish
- steps
- image-version
- containers
- containers
- spec
- training/README.md
- Camera
- .main
- ddl.rs
- publish
- include
- data
- securityContext
- spec
- data
- securityContext
- collectors-images.yml
- build
- metadata
- Service dashboard-server
- Dashboard
- http/Json.java
- posts.rs
- Deployment dashboard-server
- spec
- soak.yaml
- Job
- CursorStore
- handler.rs
- watchlist-loader/src/main.rs
- tests/data.rs
- securityContext
- .main
- SyncError
- city-filter/smoke.sh
- fetch.rs
- departed
- collectors.yaml
- deploy.sh
- apply.sh script
- run.sh
- city-filter/stop.sh
- city-summary/smoke.sh
- city-summary/stop.sh
- PostCategoryJob.java
- tasklane
- Flink Query Service (REST)
- city-filter/submit.sh
- city-summary/submit.sh
- ports
- dashboard.sh script
- alerts.sql
- bsky_account_deletes.sql
- bsky_post_deletes.sql
- classified_events.sql
- observations.sql
- posts.sql
- quakes.sql
- alerts_latest.sql
- bsky_posts.sql
- chatter_scores.sql
- city_activity.sql
- city_posts.sql
- cursors.sql
- gap_scores.sql
- observations_latest.sql
- quakes_latest.sql
- watchlist.sql
- Certainty
- com.example:flink-query-service
- dashboard
- dev.synapforge.social:city-filter
- dev.synapforge.social:city-summary
- e2e-replay
- ec-alerts-amqp-spike
- fluss-read-spike
- fluss-spike
- dashboard-server
- .run
- Collectors
- K3s soak run (Tasklane #352)
- CLAUDE.md
- web/AGENTS.md
- AGENTS.md
- live-api/README.md
- words
- cap-halifax/README.md
- cap/README.md
- fixtures/data/README.md
- open-meteo/README.md
- posts/README.md
- map/README.md
- GEMINI.md
- copilot-instructions.md
- web/README.md
- env
- post-category/stop.sh
- post-category/submit.sh
- post_labels.sql
- dev.synapforge.social:post-category
- super
- LoadError

## God Nodes (most connected - your core abstractions)
1. `Timestamp` - 70 edges
2. `Record` - 47 edges
3. `Writer` - 34 edges
4. `Stats` - 33 edges
5. `ShutdownToken` - 32 edges
6. `Place` - 30 edges
7. `ConfigReader` - 27 edges
8. `Cursor` - 27 edges
9. `Row` - 26 edges
10. `WorldMap` - 26 edges

## Surprising Connections (you probably didn't know these)
- ``watchlist/places.json`` --references--> `admin_area()`  [INFERRED]
  data/README.md → data/tools/import_geonames.py
- `Settings` --references--> `Amqp`  [INFERRED]
  collectors/bins/alerts-reader/src/main.rs → collectors/bins/alerts-reader/src/source.rs
- `Settings` --references--> `Parser`  [INFERRED]
  collectors/bins/jetstream-reader/src/main.rs → collectors/bins/jetstream-reader/src/message.rs
- `ids()` --references--> `Place`  [INFERRED]
  collectors/crates/watchlist/tests/data.rs → collectors/crates/watchlist/src/places.rs
- `NOW` --references--> `Timestamp`  [EXTRACTED]
  collectors/bins/quake-poller/src/usgs.rs → collectors/crates/event-model/src/time.rs

## Import Cycles
- 1-file cycle: `dashboard/src/map.rs -> dashboard/src/map.rs`
- 2-file cycle: `collectors/crates/cursor-store/src/fluss_store.rs -> collectors/crates/cursor-store/src/lib.rs -> collectors/crates/cursor-store/src/fluss_store.rs`

## Communities (213 total, 93 thin omitted)

### Community 0 - "alerts-reader/src/source.rs"
Cohesion: 0.12
Nodes (13): a_file_minute_converts_to_a_time_and_back(), a_notification_becomes_the_file_address(), listing_links(), listing_links_skip_parents_and_sort_links(), NOTE, parse_notification(), the_fallback_host_replaces_only_the_host(), timestamp_of_minute() (+5 more)

### Community 1 - "Path"
Cohesion: 0.05
Nodes (35): balanced(), Finding, FORBIDDEN, forbidden_word(), is_ident(), MACROS, no_logging_call_in_the_workspace_names_text_handles_dids_or_ips(), placeholders() (+27 more)

### Community 2 - "app.rs"
Cohesion: 0.08
Nodes (31): AGREE, ALERT, BORDER, CARD, CHATTER, Detail, MEASURED, PAGE (+23 more)

### Community 3 - "cap.rs"
Cohesion: 0.07
Nodes (54): a_cancel_message_parses_as_cancel(), a_new_alert_without_references_uses_its_own_identifier(), all_fixtures(), an_unknown_entity_is_an_error_not_a_guess(), an_update_keeps_the_identity_of_the_chain_in_its_first_reference(), blocks_in_the_same_language_are_combined(), CapError, Invalid (+46 more)

### Community 4 - "quake-poller/src/poller.rs"
Cohesion: 0.07
Nodes (56): a_new_quake_is_written_once_and_the_unchanged_feed_costs_nothing(), a_revision_is_written_again_and_a_repeat_is_not(), a_server_error_is_retried_and_a_bad_answer_is_a_failed_poll_not_a_crash(), a_shutdown_ends_a_request_that_is_waiting_for_a_silent_server(), after_a_restart_versions_written_before_are_not_written_again(), an_old_quake_that_stays_in_the_feed_is_written_only_once(), client(), Counts (+48 more)

### Community 5 - "ConfigReader"
Cohesion: 0.07
Nodes (18): a_bad_value_is_an_error_not_a_silent_default(), CommonConfig, ConfigError, ConfigReader, defaults_apply_when_only_the_required_variable_is_set(), empty_values_count_as_missing(), every_problem_is_reported_at_once(), LogFormat (+10 more)

### Community 6 - "containers"
Cohesion: 0.04
Nodes (48): apiVersion, env, envFrom, image, imagePullPolicy, livenessProbe, name, ports (+40 more)

### Community 7 - "jetstream-reader/src/source.rs"
Cohesion: 0.20
Nodes (20): a_dead_instance_is_skipped_for_the_next_one(), a_silent_connection_is_dropped_and_retried(), after_a_break_it_reconnects_with_the_cursor_minus_the_overlap(), DEFAULT_INSTANCES, drive(), Ending, Close, Hold (+12 more)

### Community 8 - "weather-poller/src/poller.rs"
Cohesion: 0.07
Nodes (49): main(), a_batch_that_keeps_failing_is_counted_and_the_cycle_ends(), a_client_error_is_not_retried(), a_cycle_writes_one_observation_per_place(), an_error_body_with_status_200_is_a_failed_batch_not_a_crash(), batches_are_split_by_batch_size(), calls_per_day(), check_budget() (+41 more)

### Community 9 - "message.rs"
Cohesion: 0.09
Nodes (30): a_deletion_names_the_same_keys_as_the_post(), a_post_keeps_text_languages_and_hashtags_but_no_identity(), Account, Commit, Envelope, Facet, Feature, hashtags() (+22 more)

### Community 10 - "CityMatcher.java"
Cohesion: 0.13
Nodes (3): CategoryModel, Result, CategoryModelTest

### Community 11 - "Middleware dashboard-strip-prefix"
Cohesion: 0.06
Nodes (36): cert-manager.io/cluster-issuer, traefik.ingress.kubernetes.io/router.entrypoints, traefik.ingress.kubernetes.io/router.middlewares, Middleware dashboard-strip-prefix, Middleware dashboard-rate-limit, Ingress dashboard-api, paths, apiVersion (+28 more)

### Community 12 - "org.junit.jupiter.api.Test"
Cohesion: 0.12
Nodes (5): SqlValidator, SqlValidatorTest, QueryHttpServerTest, CityFilterSqlTest, CityMatcherTest

### Community 13 - "containers"
Cohesion: 0.06
Nodes (35): apiVersion, envFrom, image, imagePullPolicy, name, resources, securityContext, kind (+27 more)

### Community 14 - "containers"
Cohesion: 0.06
Nodes (35): apiVersion, envFrom, image, imagePullPolicy, name, resources, securityContext, kind (+27 more)

### Community 15 - "e2e-replay/src/main.rs"
Cohesion: 0.05
Nodes (38): a_client_that_sends_nothing_does_not_block_others(), a_request_sent_in_pieces_is_answered_without_a_reset(), get(), handle(), respond(), serve(), serves_health_and_metrics_and_rejects_the_rest(), HealthStatus (+30 more)

### Community 16 - "collectors-ci.yml"
Cohesion: 0.06
Nodes (33): runs-on, steps, timeout-minutes, concurrency, cancel-in-progress, group, defaults, run (+25 more)

### Community 17 - "pipeline.rs"
Cohesion: 0.16
Nodes (15): a_message_covering_a_watched_place_is_written_to_the_alert_tables(), an_unreachable_listing_is_an_error_and_an_empty_day_is_not(), catch_up_reads_the_listing_and_finds_the_file(), EARLY, FileReport, fixture(), garbage_and_repeats_write_nothing_and_do_not_stop_the_worker(), mock() (+7 more)

### Community 18 - "map.rs"
Cohesion: 0.08
Nodes (15): MUTED, City, CLICK_SLOP, Drag, equal_earth(), FRAME, MAP_SIZE, MAX_ZOOM (+7 more)

### Community 19 - "View"
Cohesion: 0.08
Nodes (21): City, city_of(), with_categories(), without_name(), Activity, Alert, HOUR_MS, KEEP_HOURS (+13 more)

### Community 20 - "places.rs"
Cohesion: 0.12
Nodes (26): an_unknown_alias_language_is_rejected(), Candidate, context_beats_language(), context_words_pick_between_two_places_with_one_name(), coordinates_out_of_range_are_rejected(), duplicate_ids_are_rejected_at_the_second_entry(), each_place_is_returned_once(), finds_places_by_name_alias_and_ignores_case_and_accents() (+18 more)

### Community 21 - "sink.rs"
Cohesion: 0.13
Nodes (9): Connected, FakeSink, FakeState, FlussSink, Sink, SinkError, TableWriter, Append (+1 more)

### Community 22 - "open_meteo.rs"
Cohesion: 0.13
Nodes (33): a_single_location_comes_back_as_an_object(), a_wrong_number_of_locations_is_rejected(), an_api_error_is_reported_with_its_reason(), ApiError, Body, Many, One, build_url() (+25 more)

### Community 23 - "api.rs"
Cohesion: 0.15
Nodes (22): answer(), ApiDoc, App, Body, CACHE, categories(), category_posts(), CategoryCount (+14 more)

### Community 24 - "fluss.rs"
Cohesion: 0.07
Nodes (26): CALL_TIMEOUT, column_positions_match_the_table_definitions(), columns(), decode(), FlussChanges, FlussFeed, HEARTBEAT, HEARTBEAT_TIMEOUT (+18 more)

### Community 26 - "follow.rs"
Cohesion: 0.11
Nodes (11): FIRST_RETRY, follow(), LAST_RETRY, LOAD_LIMIT, now_ms(), SILENCE_LIMIT, within(), main() (+3 more)

### Community 27 - "MsgType"
Cohesion: 0.12
Nodes (17): Cap, MsgType, Alert, Cancel, Update, Severity, Extreme, Minor (+9 more)

### Community 28 - "dashboard-deploy.yml"
Cohesion: 0.07
Nodes (29): concurrency, cancel-in-progress, group, defaults, run, environment, runs-on, steps (+21 more)

### Community 29 - "super"
Cohesion: 0.14
Nodes (12): CURSOR_SOURCE, floor_from(), main(), read_settings(), saved(), Settings, start_keeper(), StoreKind (+4 more)

### Community 30 - "Fluss table definitions"
Cohesion: 0.15
Nodes (9): Cloudflare, dashboard, Documents, Chatter vs. Reality, Applying, Conventions, Fluss table definitions, Privacy (+1 more)

### Community 31 - "tests.rs"
Cohesion: 0.19
Nodes (17): router(), Shared, a_city_shows_its_hours_minutes_and_weather_without_its_own_name(), app(), counts_categories_by_hour_and_tags_only_sure_posts(), data(), fetch(), get() (+9 more)

### Community 33 - "sync"
Cohesion: 0.22
Nodes (12): a_changed_place_is_updated_and_the_others_are_left_alone(), a_dry_run_counts_and_writes_nothing(), a_failing_write_is_an_error_not_a_silent_skip(), a_removed_place_stays_until_prune_is_asked_for(), a_second_run_writes_nothing(), an_empty_list_with_prune_is_refused(), an_empty_table_gets_every_place(), FakeTarget (+4 more)

### Community 34 - "keywords.rs"
Cohesion: 0.17
Nodes (16): a_keyword_cannot_be_in_two_topics(), add(), en(), EN, finds_topics_once_in_order(), Keywords, lang(), LanguageKeywords (+8 more)

### Community 36 - "charts.rs"
Cohesion: 0.20
Nodes (10): arc(), area(), colour(), donut(), gauge(), gauge_dial(), GRID, grid() (+2 more)

### Community 38 - "CityDashboard.tsx"
Cohesion: 0.21
Nodes (19): Chart(), axis(), bars(), base(), CategoryCard(), CityDashboard(), gauge(), hourLabel() (+11 more)

### Community 39 - "Timestamp"
Cohesion: 0.19
Nodes (12): BskyAccountDelete, BskyPost, BskyPostDelete, a_cancel_is_never_active(), alert(), AlertEvent, AlertLatest, an_alert_is_active_until_it_expires() (+4 more)

### Community 40 - "FlinkQueryService"
Cohesion: 0.17
Nodes (5): RunningQuery, QueryException, QueryResult, Column, FlinkQueryServiceTest

### Community 41 - "alerts-reader/src/main.rs"
Cohesion: 0.12
Nodes (16): a_recent_saved_time_starts_the_catch_up_before_the_overlap(), a_saved_time_from_the_future_is_ignored(), an_old_saved_time_is_cut_to_the_window(), catch_up_start(), CURSOR_SOURCE, HOUR, NOW, read_settings() (+8 more)

### Community 42 - "jetstream-reader/src/main.rs"
Cohesion: 0.14
Nodes (17): a_cursor_from_the_future_is_ignored(), a_recent_cursor_resumes_before_the_overlap(), an_old_cursor_or_none_means_start_from_now(), CURSOR_SOURCE, HOUR, main(), NOW, read_settings() (+9 more)

### Community 43 - "codes.rs"
Cohesion: 0.10
Nodes (6): A_POST, InvalidValue, code_type!, all_events(), FORBIDDEN, no_field_name_looks_like_text_a_handle_a_did_an_ip_or_a_post_id()

### Community 44 - "ShutdownToken"
Cohesion: 0.33
Nodes (4): a_late_waiter_returns_at_once_and_triggering_twice_is_fine(), dropping_the_trigger_also_releases_waiters(), Shutdown, waiters_wake_up_when_triggered()

### Community 45 - "CityMatcher"
Cohesion: 0.18
Nodes (8): CityMatcher, City, Match, Policy, CONTEXT, PLAIN, STRICT, Word

### Community 46 - "guard.rs"
Cohesion: 0.16
Nodes (4): BUCKETS, Guard, guard(), refuse()

### Community 47 - "package.json"
Cohesion: 0.09
Nodes (27): echarts, react-dom, topojson-client, @types/node, @types/react, @types/react-dom, @types/topojson-client, @types/topojson-specification (+19 more)

### Community 49 - "QueryHttpServer"
Cohesion: 0.26
Nodes (4): Json, QueryRequest, QueryHttpServer, Response

### Community 50 - "WorldMap.tsx"
Cohesion: 0.15
Nodes (14): App, Page(), App(), CategoryPosts(), Metric, METRICS, topology, world (+6 more)

### Community 51 - "record.rs"
Cohesion: 0.33
Nodes (14): alert_latest_row(), alert_row(), alert_tail(), name(), observation_row(), opt_f64(), opt_i32(), opt_text_owned() (+6 more)

### Community 54 - "Code"
Cohesion: 0.11
Nodes (15): Code, BUSY, CANCELLED, CONFLICT, FAILED, FORBIDDEN, INVALID, METHOD_NOT_ALLOWED (+7 more)

### Community 56 - "FlussRows.java"
Cohesion: 0.15
Nodes (3): FlussRows, CityPosts, PostLabels

### Community 57 - "schema.rs"
Cohesion: 0.26
Nodes (14): alert(), alerts_latest_matches_the_table(), alerts_match_the_table(), assert_matches(), city_voices_events_match_their_tables(), Column, ddl_columns(), object() (+6 more)

### Community 58 - "Place"
Cohesion: 0.25
Nodes (4): distance_is_right_for_known_cities(), distance_km(), Place, Places

### Community 59 - "with"
Cohesion: 0.11
Nodes (19): with, build-args, cache-from, cache-to, context, file, load, merge-multiple (+11 more)

### Community 60 - "next"
Cohesion: 0.15
Nodes (5): next, metadata, metadata, CONTACT_EMAIL, next@^16.5.3

### Community 61 - "compilerOptions"
Cohesion: 0.11
Nodes (18): compilerOptions, allowImportingTsExtensions, allowJs, esModuleInterop, incremental, isolatedModules, jsx, lib (+10 more)

### Community 62 - "cursor-store/src/lib.rs"
Cohesion: 0.20
Nodes (15): a_crash_between_writing_and_renaming_leaves_the_old_cursor(), a_damaged_file_is_reported_on_load_and_replaced_on_save(), a_failing_store_is_retried_and_does_not_stop_the_keeper(), a_restart_resumes_at_the_saved_cursor_with_a_bounded_overlap(), a_saved_cursor_comes_back_and_sources_are_separate(), bad_source_names_are_refused(), cur(), CursorKeeper (+7 more)

### Community 63 - "Record"
Cohesion: 0.16
Nodes (12): alert(), main(), observation(), post(), quake(), Record, Alert, BskyAccountDelete (+4 more)

### Community 64 - "template"
Cohesion: 0.17
Nodes (18): apiVersion, kind, spec, spec, spec, apiVersion, kind, spec (+10 more)

### Community 65 - "Cursor"
Cohesion: 0.31
Nodes (7): check_source(), Cursor, FileStore, StoreError, BadSource, Corrupt, Io

### Community 67 - "scripts"
Cohesion: 0.40
Nodes (5): scripts, build, dev, test, typecheck

### Community 68 - "alerts-reader/tests/lifecycle.rs"
Cohesion: 0.07
Nodes (31): a_missing_data_folder_exits_with_code_2(), bad_configuration_exits_with_code_2(), data_dir(), get(), good_env(), start(), starts_is_not_ready_without_a_broker_and_stops_cleanly_on_sigterm(), wait_exit() (+23 more)

### Community 69 - "dashboard/cloudflare/worker.test.mjs"
Cohesion: 0.17
Nodes (8): failure(), fetch(), ask(), env, failure(), fetch(), ask(), env

### Community 70 - "labels"
Cohesion: 0.33
Nodes (11): metadata, metadata, metadata, metadata, metadata, app.kubernetes.io/name, app.kubernetes.io/part-of, labels (+3 more)

### Community 71 - "spec"
Cohesion: 0.22
Nodes (9): to, namespaceSelector, podSelector, from, spec, egress, ingress, policyTypes (+1 more)

### Community 72 - "labels"
Cohesion: 0.18
Nodes (15): metadata, apiVersion, kind, metadata, apiVersion, kind, metadata, Deployment jetstream-reader (+7 more)

### Community 73 - "ShutdownToken"
Cohesion: 0.23
Nodes (9): catch_up_files(), dates_between(), file_minute(), get_cap(), get_text(), the_minute_comes_from_the_file_name(), utc_parts(), utc_parts_and_dates_between() (+1 more)

### Community 74 - "Project: "Pulse of the Internet", a public real-time demo (v2: no Pinot)"
Cohesion: 0.14
Nodes (13): Architecture (target), Constraints and preferences, Dashboard (what to build), Data to keep, Decision gate and fallback, First task, Goal, How to work (+5 more)

### Community 75 - "App.tsx"
Cohesion: 0.25
Nodes (10): react, Posts(), Live, useLive(), CategoryCount, CategoryPage, CategoryPost, City (+2 more)

### Community 76 - "run"
Cohesion: 0.15
Nodes (14): backoff(), backoff_doubles_to_a_cap_with_bounded_jitter(), End, Broken, CouldNotConnect, Shutdown, host_of(), nanos() (+6 more)

### Community 77 - "fluss_store.rs"
Cohesion: 0.26
Nodes (4): an_unreachable_fluss_is_an_error_not_a_hang_or_a_panic(), bad_source_names_are_refused_before_any_connection(), Connected, FlussStore

### Community 78 - "fluss-read-spike/src/main.rs"
Cohesion: 0.15
Nodes (11): describe(), Key, limit_scan(), main(), rss_mb(), values(), View, count_log() (+3 more)

### Community 79 - "weather"
Cohesion: 0.15
Nodes (12): as_of_hour_ms, data, alerts, weather, stale, apparent_temperature_c, observed_at_ms, precipitation_mm (+4 more)

### Community 80 - "fluss_target.rs"
Cohesion: 0.14
Nodes (12): COLUMNS, err(), FlussTarget, from_row(), long(), opt_long(), opt_string(), TABLE (+4 more)

### Community 82 - "containers"
Cohesion: 0.17
Nodes (12): envFrom, image, imagePullPolicy, lifecycle, livenessProbe, name, ports, readinessProbe (+4 more)

### Community 83 - "event-model"
Cohesion: 0.47
Nodes (12): alerts-reader, collector-runtime, cursor-store, dashboard-server, event-model, extractor, fluss-writer, jetstream-reader (+4 more)

### Community 85 - "Collectors on K3s (production, Tasklane #370)"
Cohesion: 0.22
Nodes (8): Check, Collectors on K3s (production, Tasklane #370), Dashboard server and public API, First deployment, Other services on api.cognitivebridge.ai, Remove the soak, The fingerprint secret, Update to a new image version

### Community 86 - "Table"
Cohesion: 0.15
Nodes (11): Table, Alerts, AlertsLatest, .ALL, BskyAccountDeletes, BskyPostDeletes, BskyPosts, Observations (+3 more)

### Community 87 - "publish"
Cohesion: 0.18
Nodes (11): BINS, jobs, publish, validate, bins, env, if, needs (+3 more)

### Community 88 - "steps"
Cohesion: 0.39
Nodes (8): steps, steps, id, if, name, run, uses, steps

### Community 89 - "image-version"
Cohesion: 0.13
Nodes (15): default, description, type, description, required, type, bins, image-version (+7 more)

### Community 90 - "containers"
Cohesion: 0.18
Nodes (11): env, envFrom, image, imagePullPolicy, livenessProbe, name, ports, readinessProbe (+3 more)

### Community 91 - "containers"
Cohesion: 0.18
Nodes (11): env, envFrom, image, imagePullPolicy, livenessProbe, name, ports, readinessProbe (+3 more)

### Community 92 - "spec"
Cohesion: 0.29
Nodes (11): spec, spec, spec, app.kubernetes.io/name, matchLabels, replicas, selector, strategy (+3 more)

### Community 94 - "Camera"
Cohesion: 0.47
Nodes (4): Camera, near(), zoom_is_limited_and_the_picture_stays_in_the_frame(), zooming_keeps_the_point_under_the_pointer()

### Community 97 - "ddl.rs"
Cohesion: 0.33
Nodes (8): Column, ddl_columns(), kind(), place(), rows_match_the_ddl_column_for_column(), samples(), t(), values_land_in_the_right_columns()

### Community 98 - "publish"
Cohesion: 0.50
Nodes (5): permissions, permissions, contents, packages, permissions

### Community 99 - "include"
Cohesion: 0.29
Nodes (7): arch, platform, runner, bin, include, platform, matrix

### Community 100 - "data"
Cohesion: 0.25
Nodes (8): apiVersion, data, kind, FLUSS_BOOTSTRAP, FLUSS_DATABASE, LOG_FORMAT, RUST_LOG, ConfigMap collectors-common

### Community 101 - "securityContext"
Cohesion: 0.22
Nodes (9): type, runAsGroup, runAsNonRoot, runAsUser, seccompProfile, automountServiceAccountToken, securityContext, terminationGracePeriodSeconds (+1 more)

### Community 102 - "spec"
Cohesion: 0.33
Nodes (6): spec, maxSurge, maxUnavailable, replicas, strategy, rollingUpdate

### Community 103 - "data"
Cohesion: 0.22
Nodes (9): apiVersion, data, kind, metadata, FLUSS_BOOTSTRAP, FLUSS_DATABASE, LOG_FORMAT, RUST_LOG (+1 more)

### Community 104 - "securityContext"
Cohesion: 0.22
Nodes (9): type, runAsGroup, runAsNonRoot, runAsUser, seccompProfile, automountServiceAccountToken, securityContext, terminationGracePeriodSeconds (+1 more)

### Community 105 - "collectors-images.yml"
Cohesion: 0.25
Nodes (7): concurrency, cancel-in-progress, group, env, REGISTRY, VERSION, name

### Community 106 - "build"
Cohesion: 0.29
Nodes (7): name, needs, runs-on, strategy, timeout-minutes, build, fail-fast

### Community 107 - "metadata"
Cohesion: 0.32
Nodes (8): metadata, app.kubernetes.io/name, app.kubernetes.io/part-of, labels, name, namespace, metadata, metadata

### Community 108 - "Service dashboard-server"
Cohesion: 0.20
Nodes (10): Service dashboard-server, app.kubernetes.io/name, matchLabels, app.kubernetes.io/name, matchLabels, apiVersion, kind, spec (+2 more)

### Community 109 - "Dashboard"
Cohesion: 0.20
Nodes (11): big_number(), button(), card(), column(), Dashboard, gauge_temperature(), grow(), legend() (+3 more)

### Community 111 - "posts.rs"
Cohesion: 0.22
Nodes (10): blocked(), BLOCKED, KEEP_MS, leaves_out_blocked_and_spam_posts(), mask_token(), masks_what_could_point_to_someone(), MAX_HASHTAGS, PER_CITY (+2 more)

### Community 112 - "Deployment dashboard-server"
Cohesion: 0.29
Nodes (6): apiVersion, kind, Deployment dashboard-server, NetworkPolicy dashboard-server, apiVersion, kind

### Community 113 - "spec"
Cohesion: 0.29
Nodes (7): automountServiceAccountToken, template, volumes, metadata, spec, emptyDir, name

### Community 114 - "soak.yaml"
Cohesion: 0.29
Nodes (6): apiVersion, kind, Namespace collectors, Deployment alerts-reader, apiVersion, kind

### Community 115 - "Job"
Cohesion: 0.31
Nodes (8): main(), Amqp, catch_up_ticker(), Job, CatchUp, File, listen(), session()

### Community 117 - "handler.rs"
Cohesion: 0.24
Nodes (5): Counters, Handler, the_cursor_does_not_pass_a_post_the_writer_cannot_take(), Outcome, summary()

### Community 118 - "watchlist-loader/src/main.rs"
Cohesion: 0.39
Nodes (4): arguments_are_checked(), main(), parse_args(), Options

### Community 119 - "tests/data.rs"
Cohesion: 0.18
Nodes (18): accents_and_other_languages_work(), ambiguous_names_are_told_apart(), data(), every_place_can_be_found_by_its_own_name(), ids(), lang(), quakes_are_linked_to_the_nearest_place(), the_shipped_data_loads() (+10 more)

### Community 120 - "securityContext"
Cohesion: 0.33
Nodes (6): type, runAsGroup, runAsNonRoot, runAsUser, seccompProfile, securityContext

### Community 122 - "SyncError"
Cohesion: 0.33
Nodes (3): SyncError, RefusingToPruneEverything, Target

### Community 123 - "city-filter/smoke.sh"
Cohesion: 0.80
Nodes (4): expect(), matches(), smoke.sh script, sql()

### Community 124 - "fetch.rs"
Cohesion: 0.43
Nodes (3): base(), json(), text()

### Community 126 - "collectors.yaml"
Cohesion: 0.20
Nodes (9): apiVersion, kind, apiVersion, kind, Namespace social-media, Deployment jetstream-reader, Deployment quake-poller, apiVersion (+1 more)

### Community 127 - "deploy.sh"
Cohesion: 0.83
Nodes (3): check_fingerprint_secret(), check_soak_stopped(), deploy.sh script

### Community 135 - "Flink Query Service (REST)"
Cohesion: 0.29
Nodes (6): API, Build and run, Configuration (environment variables), Flink Query Service (REST), Safety notes, Using it from Next.js

### Community 138 - "ports"
Cohesion: 0.33
Nodes (7): ports, ports, name, port, protocol, targetPort, ports

### Community 157 - "Certainty"
Cohesion: 0.33
Nodes (6): Certainty, Likely, Observed, Possible, Unknown, Unlikely

### Community 169 - "dashboard-server"
Cohesion: 0.29
Nodes (6): API description, dashboard-server, In production, Routes, Running it, Settings

### Community 171 - "Collectors"
Cohesion: 0.29
Nodes (6): Checks, Collectors, Configuration (environment), End-to-end test (needs the K3s cluster and Podman), Images, The Jetstream reader

### Community 172 - "K3s soak run (Tasklane #352)"
Cohesion: 0.29
Nodes (6): Before you start, Check (log tables only: Flink cannot read the `_latest` tables once Fluss has snapshotted them, #349), Image 0.1.1: quake-poller and the watchlist loader (#369), K3s soak run (Tasklane #352), Start, Tear down

### Community 178 - "words"
Cohesion: 0.60
Nodes (5): empty_and_punctuation_only_give_no_words(), fold(), keeps_digits_and_other_scripts(), lowercases_folds_accents_and_splits(), words()

### Community 202 - "env"
Cohesion: 0.50
Nodes (4): DEFAULT_BRANCH, PUBLISH, WANTED, env

### Community 213 - "super"
Cohesion: 0.31
Nodes (3): Extractor<'a>, quakes_link_to_the_nearest_place_within_the_distance(), Data

### Community 216 - "LoadError"
Cohesion: 0.18
Nodes (8): line_of(), LoadError, a_syntax_error_names_the_line(), GOOD, loads_good_thresholds(), parse(), rejects_zero_and_negative_values_with_the_line(), Thresholds

## Knowledge Gaps
- **116 isolated node(s):** `CatchUp`, `File`, `Many`, `One`, `CountMismatch` (+111 more)
  These have ≤1 connection - possible missing edges or undocumented components. (Counts symbols only; 966 node(s) total have ≤1 connection when file, concept and rationale nodes are included.)
- **93 thin communities (<3 nodes) omitted from report** — run `graphify query` to explore isolated nodes.

## Suggested Questions
_Questions this graph is uniquely positioned to answer:_

- **Why does `Timestamp` connect `Timestamp` to `alerts-reader/src/source.rs`, `cap.rs`, `quake-poller/src/poller.rs`, `jetstream-reader/src/source.rs`, `weather-poller/src/poller.rs`, `message.rs`, `e2e-replay/src/main.rs`, `pipeline.rs`, `sink.rs`, `open_meteo.rs`, `MsgType`, `super`, `alerts-reader/src/main.rs`, `jetstream-reader/src/main.rs`, `record.rs`, `schema.rs`, `cursor-store/src/lib.rs`, `Record`, `Cursor`, `ShutdownToken`, `fluss_store.rs`, `ddl.rs`, `Job`, `CursorStore`, `handler.rs`?**
  _High betweenness centrality (0.039) - this node is a cross-community bridge._
- **What connects `CatchUp`, `File`, `Many` to the rest of the system?**
  _116 weakly-connected nodes found - possible documentation gaps or missing edges._
- **Should `alerts-reader/src/source.rs` be split into smaller, more focused modules?**
  _Cohesion score 0.12333333333333334 - nodes in this community are weakly interconnected._
- **Why does `ConfigReader` connect `ConfigReader` to `quake-poller/src/poller.rs`, `weather-poller/src/poller.rs`, `alerts-reader/src/main.rs`, `jetstream-reader/src/main.rs`, `super`?**
  _High betweenness centrality (0.022) - this node is a cross-community bridge._
- **Should `Path` be split into smaller, more focused modules?**
  _Cohesion score 0.051360842844600525 - nodes in this community are weakly interconnected._
- **Why does `Record` connect `Record` to `ddl.rs`, `quake-poller/src/poller.rs`, `jetstream-reader/src/source.rs`, `weather-poller/src/poller.rs`, `message.rs`, `Timestamp`, `pipeline.rs`, `record.rs`, `handler.rs`, `sink.rs`?**
  _High betweenness centrality (0.017) - this node is a cross-community bridge._
- **Should `app.rs` be split into smaller, more focused modules?**
  _Cohesion score 0.07560975609756097 - nodes in this community are weakly interconnected._
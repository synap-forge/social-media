# Graph Report - social-media  (2026-12-30)

## Corpus Check
- 258 files · ~107,373 words
- Verdict: corpus is large enough that graph structure adds value.
- Unclassified: 42 file(s) not represented in the graph (top: .cap 16, (none) 12, .tsv 4)

## Summary
- 3012 nodes · 6287 edges · 230 communities (127 shown, 103 thin omitted)
- Extraction: 97% EXTRACTED · 3% INFERRED · 0% AMBIGUOUS · INFERRED: 208 edges (avg confidence: 0.85)
- Token cost: 0 input · 0 output

## Graph Freshness
- Built from commit: `d423555d`
- Run `git rev-parse HEAD` and compare to check if the graph is stale.
- Run `graphify update .` after code changes (no API cost).

## Community Hubs (Navigation)
- pipeline.rs
- Path
- app.rs
- cap.rs
- quake-poller/src/poller.rs
- ConfigReader
- containers
- writer.rs
- weather-poller/src/poller.rs
- message.rs
- CategoryModel
- Middleware dashboard-strip-prefix
- org.junit.jupiter.api.Test
- containers
- containers
- Timestamp
- collectors-ci.yml
- ResultMapper.java
- map.rs
- View
- places.rs
- sink.rs
- open_meteo.rs
- api.rs
- fluss.rs
- CityMatcher.java
- fluss-read-spike/src/main.rs
- Post
- dashboard-deploy.yml
- super
- Fluss table definitions
- tests.rs
- CitySummarySqlTest.java
- PostVectors
- keywords.rs
- Path
- charts.rs
- fluss-connector.sh
- CityDashboard.tsx
- AlertEvent
- RunningQuery
- alerts-reader/src/main.rs
- jetstream-reader/src/main.rs
- http/Json.java
- jetstream-reader/tests/lifecycle.rs
- CityMatcher
- guard.rs
- package.json
- Stats
- WorldMap.tsx
- record.rs
- usgs.rs
- AppConfig
- QueryHttpServer.java
- fluss_target.rs
- CityPosts
- schema.rs
- Place
- with
- next
- compilerOptions
- .new
- Record
- template
- Cursor
- search.rs
- e2e-replay/src/main.rs
- dashboard/cloudflare/worker.test.mjs
- labels
- spec
- labels
- health.rs
- Project: "Pulse of the Internet", a public real-time demo (v2: no Pinot)
- WorldMap
- run
- fluss_store.rs
- types.ts
- weather
- EmbeddingModel
- containers
- event-model
- Collectors on K3s (production, Tasklane #370)
- QueryHttpServer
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
- Table
- posts.rs
- Deployment dashboard-server
- spec
- soak.yaml
- src/data.rs
- Context
- CursorNotes
- post-embedding/stop.sh
- pathbuf
- securityContext
- post-embedding/submit.sh
- post_vectors.sql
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
- dev.synapforge.social:post-embedding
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
- codes.rs
- com.example:flink-query-service
- dashboard
- dev.synapforge.social:city-filter
- dev.synapforge.social:city-summary
- e2e-replay
- ec-alerts-amqp-spike
- fluss-read-spike
- fluss-spike
- dashboard-server
- hashmap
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
- FlinkQueryServiceTest
- arc
- alerts-reader/tests/lifecycle.rs
- post-category/stop.sh
- post-category/submit.sh
- post_labels.sql
- dev.synapforge.social:post-category
- super
- weather-poller/tests/lifecycle.rs
- .cards
- LoadError
- Application.java
- Writer
- FlinkQueryService
- fetch
- AppConfigTest
- CityPosts
- privacy.rs
- fetch
- time.rs
- Severity

## God Nodes (most connected - your core abstractions)
1. `Timestamp` - 70 edges
2. `Record` - 47 edges
3. `Writer` - 34 edges
4. `Stats` - 33 edges
5. `ShutdownToken` - 32 edges
6. `Place` - 30 edges
7. `Row` - 29 edges
8. `ConfigReader` - 27 edges
9. `Cursor` - 27 edges
10. `WorldMap` - 26 edges

## Surprising Connections (you probably didn't know these)
- ``watchlist/places.json`` --references--> `admin_area()`  [INFERRED]
  data/README.md → data/tools/import_geonames.py
- `answer()` --calls--> `make()`  [INFERRED]
  collectors/bins/dashboard-server/src/api.rs → collectors/bins/jetstream-reader/src/message.rs
- `decode()` --calls--> `strings()`  [INFERRED]
  collectors/bins/dashboard-server/src/fluss.rs → collectors/crates/fluss-writer/src/record.rs
- `serves_the_last_data_during_a_fluss_outage_and_reloads_after_it()` --calls--> `follow()`  [INFERRED]
  collectors/bins/dashboard-server/src/tests.rs → collectors/bins/dashboard-server/src/follow.rs
- `a_feed_that_stops_answering_is_reported_as_stale()` --calls--> `follow()`  [INFERRED]
  collectors/bins/dashboard-server/src/tests.rs → collectors/bins/dashboard-server/src/follow.rs

## Import Cycles
- 1-file cycle: `dashboard/src/map.rs -> dashboard/src/map.rs`
- 2-file cycle: `collectors/crates/cursor-store/src/fluss_store.rs -> collectors/crates/cursor-store/src/lib.rs -> collectors/crates/cursor-store/src/fluss_store.rs`

## Communities (230 total, 103 thin omitted)

### Community 0 - "pipeline.rs"
Cohesion: 0.05
Nodes (49): a_message_covering_a_watched_place_is_written_to_the_alert_tables(), an_unreachable_listing_is_an_error_and_an_empty_day_is_not(), catch_up_reads_the_listing_and_finds_the_file(), EARLY, FileReport, fixture(), garbage_and_repeats_write_nothing_and_do_not_stop_the_worker(), mock() (+41 more)

### Community 1 - "Path"
Cohesion: 0.05
Nodes (35): Aliases, Credit and licence (GeoNames), `keywords/<lang>.json`, Privacy, Rebuilding the list, Shared data files, `thresholds/thresholds.json`, `watchlist/places.json` (+27 more)

### Community 2 - "app.rs"
Cohesion: 0.11
Nodes (14): AGREE, ALERT, BORDER, CARD, CHATTER, MEASURED, PAGE, QUIET (+6 more)

### Community 3 - "cap.rs"
Cohesion: 0.07
Nodes (54): a_cancel_message_parses_as_cancel(), a_new_alert_without_references_uses_its_own_identifier(), all_fixtures(), an_unknown_entity_is_an_error_not_a_guess(), an_update_keeps_the_identity_of_the_chain_in_its_first_reference(), blocks_in_the_same_language_are_combined(), Cap, CapError (+46 more)

### Community 4 - "quake-poller/src/poller.rs"
Cohesion: 0.21
Nodes (21): a_new_quake_is_written_once_and_the_unchanged_feed_costs_nothing(), a_revision_is_written_again_and_a_repeat_is_not(), a_server_error_is_retried_and_a_bad_answer_is_a_failed_poll_not_a_crash(), a_shutdown_ends_a_request_that_is_waiting_for_a_silent_server(), after_a_restart_versions_written_before_are_not_written_again(), an_old_quake_that_stays_in_the_feed_is_written_only_once(), client(), Counts (+13 more)

### Community 5 - "ConfigReader"
Cohesion: 0.07
Nodes (19): a_bad_value_is_an_error_not_a_silent_default(), CommonConfig, ConfigError, ConfigReader, defaults_apply_when_only_the_required_variable_is_set(), empty_values_count_as_missing(), every_problem_is_reported_at_once(), LogFormat (+11 more)

### Community 6 - "containers"
Cohesion: 0.04
Nodes (48): apiVersion, env, envFrom, image, imagePullPolicy, livenessProbe, name, ports (+40 more)

### Community 7 - "writer.rs"
Cohesion: 0.20
Nodes (15): a_failed_write_is_retried_and_nothing_is_lost(), a_full_buffer_drops_the_newest_and_never_grows(), a_single_record_is_written_after_the_flush_interval(), backoff_grows_and_stops_at_the_maximum(), Config, config(), deliver(), drain() (+7 more)

### Community 8 - "weather-poller/src/poller.rs"
Cohesion: 0.20
Nodes (23): a_batch_that_keeps_failing_is_counted_and_the_cycle_ends(), a_client_error_is_not_retried(), a_cycle_writes_one_observation_per_place(), an_error_body_with_status_200_is_a_failed_batch_not_a_crash(), batches_are_split_by_batch_size(), client(), cycle(), CycleReport (+15 more)

### Community 9 - "message.rs"
Cohesion: 0.09
Nodes (30): a_deletion_names_the_same_keys_as_the_post(), a_post_keeps_text_languages_and_hashtags_but_no_identity(), Account, Commit, Envelope, Facet, Feature, hashtags() (+22 more)

### Community 10 - "CategoryModel"
Cohesion: 0.23
Nodes (3): CategoryModel, Result, CategoryModelTest

### Community 11 - "Middleware dashboard-strip-prefix"
Cohesion: 0.06
Nodes (36): cert-manager.io/cluster-issuer, traefik.ingress.kubernetes.io/router.entrypoints, traefik.ingress.kubernetes.io/router.middlewares, Middleware dashboard-strip-prefix, Middleware dashboard-rate-limit, Ingress dashboard-api, paths, apiVersion (+28 more)

### Community 12 - "org.junit.jupiter.api.Test"
Cohesion: 0.15
Nodes (3): SqlValidatorTest, QueryHttpServerTest, CityMatcherTest

### Community 13 - "containers"
Cohesion: 0.06
Nodes (35): apiVersion, envFrom, image, imagePullPolicy, name, resources, securityContext, kind (+27 more)

### Community 14 - "containers"
Cohesion: 0.06
Nodes (35): apiVersion, envFrom, image, imagePullPolicy, name, resources, securityContext, kind (+27 more)

### Community 15 - "Timestamp"
Cohesion: 0.44
Nodes (5): BskyAccountDelete, BskyPost, BskyPostDelete, ObservationEvent, Timestamp

### Community 16 - "collectors-ci.yml"
Cohesion: 0.06
Nodes (33): runs-on, steps, timeout-minutes, concurrency, cancel-in-progress, group, defaults, run (+25 more)

### Community 18 - "map.rs"
Cohesion: 0.12
Nodes (10): CLICK_SLOP, equal_earth(), FRAME, MAP_SIZE, MAX_ZOOM, NAMES_FROM, places_positions_on_the_map_picture(), PULSE_STEP (+2 more)

### Community 19 - "View"
Cohesion: 0.07
Nodes (25): City, city_of(), with_categories(), without_name(), Activity, Alert, HOUR_MS, KEEP_HOURS (+17 more)

### Community 20 - "places.rs"
Cohesion: 0.12
Nodes (26): an_unknown_alias_language_is_rejected(), Candidate, context_beats_language(), context_words_pick_between_two_places_with_one_name(), coordinates_out_of_range_are_rejected(), duplicate_ids_are_rejected_at_the_second_entry(), each_place_is_returned_once(), finds_places_by_name_alias_and_ignores_case_and_accents() (+18 more)

### Community 21 - "sink.rs"
Cohesion: 0.12
Nodes (9): Connected, FakeSink, FakeState, FlussSink, Sink, SinkError, TableWriter, Append (+1 more)

### Community 22 - "open_meteo.rs"
Cohesion: 0.13
Nodes (33): a_single_location_comes_back_as_an_object(), a_wrong_number_of_locations_is_rejected(), an_api_error_is_reported_with_its_reason(), ApiError, Body, Many, One, build_url() (+25 more)

### Community 23 - "api.rs"
Cohesion: 0.11
Nodes (33): answer(), ApiDoc, App, Body, CACHE, categories(), category_posts(), CategoryCount (+25 more)

### Community 24 - "fluss.rs"
Cohesion: 0.06
Nodes (33): CALL_TIMEOUT, column_positions_match_the_table_definitions(), columns(), decode(), FlussChanges, FlussFeed, HEARTBEAT, HEARTBEAT_TIMEOUT (+25 more)

### Community 26 - "fluss-read-spike/src/main.rs"
Cohesion: 0.14
Nodes (11): describe(), Key, limit_scan(), main(), rss_mb(), values(), View, count_log() (+3 more)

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
Cohesion: 0.12
Nodes (29): router(), follow(), now_ms(), Shared, a_city_shows_its_hours_minutes_and_weather_without_its_own_name(), a_feed_that_stops_answering_is_reported_as_stale(), a_window_narrows_the_answer(), app() (+21 more)

### Community 32 - "CitySummarySqlTest.java"
Cohesion: 0.14
Nodes (3): CityFilterDeleteTest, CityFilterSqlTest, CitySummarySqlTest

### Community 33 - "PostVectors"
Cohesion: 0.30
Nodes (4): PostVectors, PostEmbeddingJob, PostVector, PostEmbeddingJobTest

### Community 34 - "keywords.rs"
Cohesion: 0.17
Nodes (17): line_of(), a_keyword_cannot_be_in_two_topics(), add(), en(), EN, finds_topics_once_in_order(), Keywords, lang() (+9 more)

### Community 36 - "charts.rs"
Cohesion: 0.14
Nodes (13): ACCENT, arc(), area(), colour(), donut(), gauge(), gauge_dial(), GRID (+5 more)

### Community 38 - "CityDashboard.tsx"
Cohesion: 0.21
Nodes (20): Chart(), axis(), bars(), base(), CategoryCard(), CityDashboard(), gauge(), hourLabel() (+12 more)

### Community 39 - "AlertEvent"
Cohesion: 0.11
Nodes (22): a_cancel_is_never_active(), alert(), AlertEvent, AlertLatest, an_alert_is_active_until_it_expires(), Certainty, Likely, Observed (+14 more)

### Community 40 - "RunningQuery"
Cohesion: 0.18
Nodes (4): RunningQuery, QueryException, QueryResult, Column

### Community 41 - "alerts-reader/src/main.rs"
Cohesion: 0.12
Nodes (18): a_recent_saved_time_starts_the_catch_up_before_the_overlap(), a_saved_time_from_the_future_is_ignored(), an_old_saved_time_is_cut_to_the_window(), catch_up_start(), CURSOR_SOURCE, HOUR, main(), NOW (+10 more)

### Community 42 - "jetstream-reader/src/main.rs"
Cohesion: 0.14
Nodes (17): a_cursor_from_the_future_is_ignored(), a_recent_cursor_resumes_before_the_overlap(), an_old_cursor_or_none_means_start_from_now(), CURSOR_SOURCE, HOUR, main(), NOW, read_settings() (+9 more)

### Community 44 - "jetstream-reader/tests/lifecycle.rs"
Cohesion: 0.17
Nodes (8): a_missing_or_short_fingerprint_key_exits_with_code_2(), bad_configuration_exits_with_code_2(), get(), good_env(), start(), starts_is_not_ready_without_a_server_and_stops_cleanly_on_sigterm(), wait_exit(), wait_for_line()

### Community 45 - "CityMatcher"
Cohesion: 0.18
Nodes (8): CityMatcher, City, Match, Policy, CONTEXT, PLAIN, STRICT, Word

### Community 46 - "guard.rs"
Cohesion: 0.16
Nodes (4): BUCKETS, Guard, guard(), refuse()

### Community 47 - "package.json"
Cohesion: 0.08
Nodes (30): react-dom, topojson-client, @types/node, @types/react, @types/react-dom, @types/topojson-client, @types/topojson-specification, typescript (+22 more)

### Community 48 - "Stats"
Cohesion: 0.22
Nodes (8): HealthStatus, metrics_have_the_service_label_and_counters(), not_healthy_until_ready(), now_ms(), Stats, with_a_silence_limit_old_success_is_unhealthy_and_a_new_one_recovers(), without_a_silence_limit_a_quiet_source_stays_healthy(), MetricsReader

### Community 50 - "WorldMap.tsx"
Cohesion: 0.16
Nodes (13): echarts, react, RANGES, Props, Metric, METRICS, topology, world (+5 more)

### Community 51 - "record.rs"
Cohesion: 0.33
Nodes (14): alert_latest_row(), alert_row(), alert_tail(), name(), observation_row(), opt_f64(), opt_i32(), opt_text_owned() (+6 more)

### Community 52 - "usgs.rs"
Cohesion: 0.21
Nodes (17): a_missing_magnitude_is_kept_and_an_odd_magnitude_type_is_dropped(), a_quake_near_a_tracked_place_is_linked_to_it(), blasts_and_invalid_features_are_counted_and_skipped(), data(), Feature, feature(), Feed, feed() (+9 more)

### Community 54 - "QueryHttpServer.java"
Cohesion: 0.12
Nodes (15): Code, BUSY, CANCELLED, CONFLICT, FAILED, FORBIDDEN, INVALID, METHOD_NOT_ALLOWED (+7 more)

### Community 55 - "fluss_target.rs"
Cohesion: 0.07
Nodes (31): COLUMNS, err(), FlussTarget, from_row(), long(), opt_long(), opt_string(), TABLE (+23 more)

### Community 56 - "CityPosts"
Cohesion: 0.24
Nodes (3): FlussRows, CityPosts, PostLabels

### Community 57 - "schema.rs"
Cohesion: 0.26
Nodes (14): alert(), alerts_latest_matches_the_table(), alerts_match_the_table(), assert_matches(), city_voices_events_match_their_tables(), Column, ddl_columns(), object() (+6 more)

### Community 58 - "Place"
Cohesion: 0.23
Nodes (5): Data, distance_is_right_for_known_cities(), distance_km(), Place, Places

### Community 59 - "with"
Cohesion: 0.11
Nodes (19): with, build-args, cache-from, cache-to, context, file, load, merge-multiple (+11 more)

### Community 60 - "next"
Cohesion: 0.13
Nodes (7): next, metadata, App, Page(), metadata, CONTACT_EMAIL, next@^16.5.3

### Community 61 - "compilerOptions"
Cohesion: 0.11
Nodes (18): compilerOptions, allowImportingTsExtensions, allowJs, esModuleInterop, incremental, isolatedModules, jsx, lib (+10 more)

### Community 62 - ".new"
Cohesion: 0.15
Nodes (17): a_crash_between_writing_and_renaming_leaves_the_old_cursor(), a_damaged_file_is_reported_on_load_and_replaced_on_save(), a_failing_store_is_retried_and_does_not_stop_the_keeper(), a_restart_resumes_at_the_saved_cursor_with_a_bounded_overlap(), a_saved_cursor_comes_back_and_sources_are_separate(), bad_source_names_are_refused(), cur(), CursorKeeper (+9 more)

### Community 63 - "Record"
Cohesion: 0.17
Nodes (13): QuakeEvent, alert(), main(), observation(), post(), quake(), Record, Alert (+5 more)

### Community 64 - "template"
Cohesion: 0.17
Nodes (18): apiVersion, kind, spec, spec, spec, apiVersion, kind, spec (+10 more)

### Community 65 - "Cursor"
Cohesion: 0.27
Nodes (6): check_source(), FileStore, StoreError, BadSource, Corrupt, Io

### Community 67 - "search.rs"
Cohesion: 0.15
Nodes (8): agrees_with_python(), Embedder, Model, MODEL, quantise(), similarity(), SIZE, TOKENS

### Community 68 - "e2e-replay/src/main.rs"
Cohesion: 0.11
Nodes (22): CapFile, CID, Config, DID, env(), HANDLE, handle_http(), jetstream_frames() (+14 more)

### Community 69 - "dashboard/cloudflare/worker.test.mjs"
Cohesion: 0.17
Nodes (9): failure(), fetch(), ask(), env, failure(), fetch(), search(), ask() (+1 more)

### Community 70 - "labels"
Cohesion: 0.33
Nodes (11): metadata, metadata, metadata, metadata, metadata, app.kubernetes.io/name, app.kubernetes.io/part-of, labels (+3 more)

### Community 71 - "spec"
Cohesion: 0.22
Nodes (9): to, namespaceSelector, podSelector, from, spec, egress, ingress, policyTypes (+1 more)

### Community 72 - "labels"
Cohesion: 0.18
Nodes (15): metadata, apiVersion, kind, metadata, apiVersion, kind, metadata, Deployment jetstream-reader (+7 more)

### Community 73 - "health.rs"
Cohesion: 0.26
Nodes (7): a_client_that_sends_nothing_does_not_block_others(), a_request_sent_in_pieces_is_answered_without_a_reset(), get(), handle(), respond(), serve(), serves_health_and_metrics_and_rejects_the_rest()

### Community 74 - "Project: "Pulse of the Internet", a public real-time demo (v2: no Pinot)"
Cohesion: 0.14
Nodes (13): Architecture (target), Constraints and preferences, Dashboard (what to build), Data to keep, Decision gate and fallback, First task, Goal, How to work (+5 more)

### Community 75 - "WorldMap"
Cohesion: 0.18
Nodes (4): City, Drag, Picked, WorldMap

### Community 76 - "run"
Cohesion: 0.09
Nodes (39): Counters, Handler, the_cursor_does_not_pass_a_post_the_writer_cannot_take(), a_dead_instance_is_skipped_for_the_next_one(), a_silent_connection_is_dropped_and_retried(), after_a_break_it_reconnects_with_the_cursor_minus_the_overlap(), backoff(), backoff_doubles_to_a_cap_with_bounded_jitter() (+31 more)

### Community 77 - "fluss_store.rs"
Cohesion: 0.17
Nodes (5): an_unreachable_fluss_is_an_error_not_a_hang_or_a_panic(), bad_source_names_are_refused_before_any_connection(), Connected, FlussStore, CursorStore

### Community 78 - "types.ts"
Cohesion: 0.16
Nodes (16): App(), CategoryPosts(), Posts(), SearchResults(), WorldMap(), Live, useLive(), rangeStart() (+8 more)

### Community 79 - "weather"
Cohesion: 0.15
Nodes (12): as_of_hour_ms, data, alerts, weather, stale, apparent_temperature_c, observed_at_ms, precipitation_mm (+4 more)

### Community 82 - "containers"
Cohesion: 0.17
Nodes (12): envFrom, image, imagePullPolicy, lifecycle, livenessProbe, name, ports, readinessProbe (+4 more)

### Community 83 - "event-model"
Cohesion: 0.47
Nodes (12): alerts-reader, collector-runtime, cursor-store, dashboard-server, event-model, extractor, fluss-writer, jetstream-reader (+4 more)

### Community 85 - "Collectors on K3s (production, Tasklane #370)"
Cohesion: 0.22
Nodes (8): Check, Collectors on K3s (production, Tasklane #370), Dashboard server and public API, First deployment, Other services on api.cognitivebridge.ai, Remove the soak, The fingerprint secret, Update to a new image version

### Community 86 - "QueryHttpServer"
Cohesion: 0.26
Nodes (4): Json, QueryRequest, QueryHttpServer, Response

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

### Community 96 - ".main"
Cohesion: 0.23
Nodes (3): PostCategoryJob, ReleaseModel, Embed

### Community 97 - "ddl.rs"
Cohesion: 0.38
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
Cohesion: 0.30
Nodes (3): button(), Dashboard, verdict()

### Community 110 - "Table"
Cohesion: 0.15
Nodes (11): Table, Alerts, AlertsLatest, .ALL, BskyAccountDeletes, BskyPostDeletes, BskyPosts, Observations (+3 more)

### Community 111 - "posts.rs"
Cohesion: 0.20
Nodes (11): blocked(), BLOCKED, KEEP_MS, leaves_out_blocked_and_spam_posts(), mask_token(), masks_what_could_point_to_someone(), MAX_HASHTAGS, PER_CITY (+3 more)

### Community 112 - "Deployment dashboard-server"
Cohesion: 0.29
Nodes (6): apiVersion, kind, Deployment dashboard-server, NetworkPolicy dashboard-server, apiVersion, kind

### Community 113 - "spec"
Cohesion: 0.29
Nodes (7): automountServiceAccountToken, template, volumes, metadata, spec, emptyDir, name

### Community 114 - "soak.yaml"
Cohesion: 0.29
Nodes (6): apiVersion, kind, Namespace collectors, Deployment alerts-reader, apiVersion, kind

### Community 115 - "src/data.rs"
Cohesion: 0.20
Nodes (15): Detail, Alert, Envelope, Hour, hour_label(), labels_times(), Now, Place (+7 more)

### Community 117 - "CursorNotes"
Cohesion: 0.26
Nodes (10): poll_once(), PollOutcome, Failed, NotModified, Read, run(), Settings, State (+2 more)

### Community 119 - "pathbuf"
Cohesion: 0.08
Nodes (36): balanced(), Finding, FORBIDDEN, forbidden_word(), is_ident(), MACROS, no_logging_call_in_the_workspace_names_text_handles_dids_or_ips(), placeholders() (+28 more)

### Community 120 - "securityContext"
Cohesion: 0.33
Nodes (6): type, runAsGroup, runAsNonRoot, runAsUser, seccompProfile, securityContext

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

### Community 157 - "codes.rs"
Cohesion: 0.13
Nodes (3): A_POST, InvalidValue, code_type!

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

### Community 208 - "alerts-reader/tests/lifecycle.rs"
Cohesion: 0.33
Nodes (9): a_missing_data_folder_exits_with_code_2(), bad_configuration_exits_with_code_2(), data_dir(), get(), good_env(), start(), starts_is_not_ready_without_a_broker_and_stops_cleanly_on_sigterm(), wait_exit() (+1 more)

### Community 214 - "weather-poller/tests/lifecycle.rs"
Cohesion: 0.33
Nodes (9): a_missing_data_folder_exits_with_code_2(), bad_configuration_exits_with_code_2_and_lists_every_problem(), data_dir(), get(), good_env(), start(), starts_reports_healthy_and_stops_cleanly_on_sigterm(), wait_exit() (+1 more)

### Community 215 - ".cards"
Cohesion: 0.39
Nodes (8): big_number(), card(), column(), gauge_temperature(), grow(), legend(), row(), table_row()

### Community 216 - "LoadError"
Cohesion: 0.19
Nodes (7): LoadError, a_syntax_error_names_the_line(), GOOD, loads_good_thresholds(), parse(), rejects_zero_and_negative_values_with_the_line(), Thresholds

### Community 220 - "Writer"
Cohesion: 0.21
Nodes (6): main(), calls_per_day(), check_budget(), run(), the_budget_counts_places_times_polls(), Writer

### Community 222 - "fetch"
Cohesion: 0.24
Nodes (8): fetch(), Fetched, Body, NotModified, FetchError, Fatal, Retryable, Shutdown

### Community 224 - "CityPosts"
Cohesion: 0.36
Nodes (3): FlussRows, CityPosts, Post

### Community 225 - "privacy.rs"
Cohesion: 0.29
Nodes (3): all_events(), FORBIDDEN, no_field_name_looks_like_text_a_handle_a_did_an_ip_or_a_post_id()

### Community 227 - "fetch"
Cohesion: 0.38
Nodes (5): fetch(), FetchError, Fatal, Retryable, Shutdown

### Community 229 - "Severity"
Cohesion: 0.33
Nodes (6): Severity, Extreme, Minor, Moderate, Severe, Unknown

## Knowledge Gaps
- **124 isolated node(s):** `Loading`, `UnknownCity`, `NoSuchRoute`, `BadWindow`, `BadQuery` (+119 more)
  These have ≤1 connection - possible missing edges or undocumented components. (Counts symbols only; 989 node(s) total have ≤1 connection when file, concept and rationale nodes are included.)
- **103 thin communities (<3 nodes) omitted from report** — run `graphify query` to explore isolated nodes.

## Suggested Questions
_Questions this graph is uniquely positioned to answer:_

- **Why does `Timestamp` connect `Timestamp` to `pipeline.rs`, `cap.rs`, `quake-poller/src/poller.rs`, `writer.rs`, `weather-poller/src/poller.rs`, `message.rs`, `sink.rs`, `open_meteo.rs`, `super`, `AlertEvent`, `alerts-reader/src/main.rs`, `jetstream-reader/src/main.rs`, `record.rs`, `usgs.rs`, `schema.rs`, `.new`, `Record`, `run`, `fluss_store.rs`, `ddl.rs`, `time.rs`?**
  _High betweenness centrality (0.030) - this node is a cross-community bridge._
- **What connects `Loading`, `UnknownCity`, `NoSuchRoute` to the rest of the system?**
  _124 weakly-connected nodes found - possible documentation gaps or missing edges._
- **Should `pipeline.rs` be split into smaller, more focused modules?**
  _Cohesion score 0.05238095238095238 - nodes in this community are weakly interconnected._
- **Why does `Record` connect `Record` to `pipeline.rs`, `ddl.rs`, `quake-poller/src/poller.rs`, `AlertEvent`, `weather-poller/src/poller.rs`, `message.rs`, `writer.rs`, `run`, `Timestamp`, `record.rs`, `sink.rs`, `Writer`?**
  _High betweenness centrality (0.016) - this node is a cross-community bridge._
- **Should `Path` be split into smaller, more focused modules?**
  _Cohesion score 0.05081081081081081 - nodes in this community are weakly interconnected._
- **Why does `ConfigReader` connect `ConfigReader` to `quake-poller/src/poller.rs`, `weather-poller/src/poller.rs`, `alerts-reader/src/main.rs`, `jetstream-reader/src/main.rs`, `CursorNotes`, `super`?**
  _High betweenness centrality (0.013) - this node is a cross-community bridge._
- **Should `app.rs` be split into smaller, more focused modules?**
  _Cohesion score 0.11052631578947368 - nodes in this community are weakly interconnected._
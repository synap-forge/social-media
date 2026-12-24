workspace "Chatter vs. Reality" "Public real-time demo comparing Bluesky chatter with official alerts and measured weather. Apache Fluss and Flink underneath, a Rust GPUI (WebAssembly) dashboard on top." {

    // Assumptions to verify before building (marked VERIFY in the model):
    //  1. Fluss uses ZooKeeper for cluster metadata.
    //  2. The dashboard server can read the Fluss result tables with fluss-rs (change logs of primary-key
    //     tables, lookups) without Flink. To be proven in a spike (#361).
    //  3. The server answers from an in-memory view, so responses take milliseconds and Fluss load does
    //     not grow with the number of visitors. Short Cache-Control and a few seconds of Cloudflare
    //     caching. Measure under load (#360).
    //  4. Public safety: only the dashboard server is public; Fluss stays on the internal network. The
    //     server offers fixed routes and checks place IDs against the watchlist, so visitors never send a
    //     query. The WebAssembly app is public code: no secrets in it.
    //  5. Environment Canada alerts can be consumed through AMQP (proven, docs/spikes/ec-alerts.md).
    //  6. Open-Meteo free API terms allow this use (non-commercial, attribution required; settled,
    //     docs/spikes/open-meteo.md).
    //  7. fluss-rs (1.0.0) covers what the collectors need and matches the pinned Fluss server
    //     version (proven, docs/spikes/fluss-rs.md). Fallback: the Java client; only technology
    //     labels would change.
    //  8. Watchlist, keyword lists and table schemas are shared as data files and Fluss DDL.
    //  9. After a restart the server rebuilds its view from Fluss in acceptable time and memory, and is not
    //     ready until then (#361).
    // 10. History is tiered to Apache Paimon (Fluss datalake format "paimon"). Check the Paimon
    //     version supported by the pinned Fluss release.
    // 11. GPUI runs in the browser through gpui_platform_web (gpui 0.3.0, pre-1.0): WebGPU with a
    //     WebGL2 fallback, single-threaded build on stable Rust (the multithreaded default needs
    //     nightly and COOP/COEP headers). Spike before building: custom charts, both renderers,
    //     mobile browsers, text input, bundle size, and screen reader support (not documented for web).

    model {

        // ---------- People ----------
        visitor = person "Public visitor" "Views the live comparison for a place."
        maintainer = person "Maintainer" "Operates the pipeline and tunes limits."

        // ---------- External systems ----------
        bluesky = softwareSystem "Bluesky Jetstream" "Public firehose of posts." "External"
        eccc = softwareSystem "Environment Canada" "Official weather alerts (CAP)." "External"
        openMeteo = softwareSystem "Open-Meteo" "Measured and forecast weather." "External"
        usgs = softwareSystem "USGS Earthquakes" "GeoJSON feeds of recent quakes." "External"
        geonames = softwareSystem "GeoNames" "Open city list for the watchlist." "External"

        // ---------- The system ----------
        weatherPulse = softwareSystem "Chatter vs. Reality" "Compares what people say, what officials issue and what instruments measure, per place." {

            dashboard = container "Dashboard app" "Charts for the visitor, drawn on a canvas in the browser." "Rust, GPUI, WebAssembly (VERIFY)" "Web Browser" {
                properties {
                    "Details" "Single-window GPUI app with custom charts (place picker, status banner, three lanes, world strip). Uses gpui_platform_web: WebGPU, WebGL2 fallback, single-threaded on stable Rust. Polls the dashboard server every 15 to 30 seconds. Holds no token and no SQL."
                }
            }

            dashboardServer = container "Dashboard server" "Serves the WASM bundle and place data from an in-memory view of the result tables. The only public service." "Rust, axum, fluss-rs (VERIFY)" {
                properties {
                    "Details" "Serves the static page and WebAssembly bundle. Keeps a current copy of the result tables in memory, checks place IDs against the watchlist, and returns short-cached JSON. Visitors never send a query."
                }
                apiRoutes = component "API routes" "One JSON route per page element; place check." "axum"
                staticFiles = component "Static files" "Page and WASM bundle." "axum"
                resultView = component "Result view" "Current results per place, in memory." "Rust"
                flussReader = component "Fluss reader" "Loads the result tables and follows their changes." "fluss-rs (VERIFY)"
            }

            collectors = container "Collectors" "Read the sources, extract fields, write events." "Rust, Tokio, fluss-rs" {
                properties {
                    "Details" "Cargo workspace producing small static binaries. Keeps topic, city and language, drops post text and handles."
                }
                jetstreamReader = component "Jetstream reader" "Bluesky WebSocket with resume cursor." "tokio-tungstenite"
                alertsReader = component "Alerts reader" "Environment Canada CAP alerts." "lapin (AMQP), HTTP catch-up"
                weatherPoller = component "Open-Meteo poller" "Measured weather, every few minutes." "reqwest"
                quakePoller = component "USGS poller" "Earthquakes, about once a minute." "reqwest"
                extractor = component "Event extractor" "Keeps derived fields only." "Rust (typed events)"
                watchlist = component "Watchlist" "Places, aliases, keywords." "JSON or YAML files"
                cursorStore = component "Cursor store" "Resume point after restart." "File or Fluss PK table"
                flussWriter = component "Fluss writer" "Batched appends and upserts." "fluss-rs (Tokio)"
            }

            fluss = container "Apache Fluss" "Event log tables and result tables." "Apache Fluss" "Database"

            zookeeper = container "ZooKeeper" "Fluss cluster metadata." "Apache ZooKeeper" "Database"

            flinkJobs = container "Flink streaming jobs" "Classify, score, write result tables." "Apache Flink, SQL and Java" {
                enricher = component "Enrich and classify" "Join watchlist, set topic and severity." "Flink SQL"
                baselineScorer = component "Baseline scorer" "Hour-of-week z-score per place." "Flink SQL"
                gapScorer = component "Gap scorer" "Chatter minus measured severity, lead/lag." "Flink Java"
                resultWriter = component "Result writer" "Upserts dashboard-ready tables." "Flink SQL"
            }

            lakehouse = container "Lakehouse" "Tiered history for backtests." "Apache Paimon on object storage" "Database"
        }

        // ---------- Relationships: system level ----------
        visitor -> weatherPulse "Views live comparison" "HTTPS"
        maintainer -> weatherPulse "Operates and tunes"
        weatherPulse -> bluesky "Reads posts" "WebSocket"
        weatherPulse -> eccc "Receives alerts" "AMQP or HTTPS"
        weatherPulse -> openMeteo "Polls weather" "HTTPS"
        weatherPulse -> usgs "Polls quakes" "HTTPS"
        weatherPulse -> geonames "Imports city list" "HTTPS"

        // ---------- Relationships: container level ----------
        visitor -> dashboard "Opens page, picks a place" "HTTPS"
        maintainer -> collectors "Edits watchlist" "Config files"
        maintainer -> flinkJobs "Deploys jobs" "Flink REST"

        dashboardServer -> dashboard "Serves page and WASM bundle" "HTTPS"
        dashboard -> dashboardServer "Polls place data" "HTTPS, JSON"
        dashboardServer -> fluss "Reads result tables and their changes (VERIFY)" "fluss-rs"

        collectors -> bluesky "Reads posts" "WebSocket"
        collectors -> eccc "Receives alerts" "AMQP or HTTPS"
        collectors -> openMeteo "Polls weather" "HTTPS"
        collectors -> usgs "Polls quakes" "HTTPS"
        collectors -> geonames "Imports city list" "HTTPS"
        collectors -> fluss "Writes events" "fluss-rs"

        flinkJobs -> fluss "Reads events, writes results" "Fluss Flink connector"

        fluss -> zookeeper "Stores metadata" "ZooKeeper protocol"
        fluss -> lakehouse "Tiers history to Paimon" "Tiering service"

        // ---------- Relationships: Dashboard server components ----------
        dashboard -> apiRoutes "Polls place data" "HTTPS, JSON"
        staticFiles -> dashboard "Serves page and WASM bundle" "HTTPS"
        apiRoutes -> resultView "Reads current results"
        flussReader -> resultView "Updates"
        flussReader -> fluss "Reads result tables and changes (VERIFY)" "fluss-rs"

        // ---------- Relationships: Collectors components ----------
        jetstreamReader -> bluesky "Reads posts" "WebSocket"
        alertsReader -> eccc "Receives alerts" "AMQP or HTTPS"
        weatherPoller -> openMeteo "Polls weather" "HTTPS"
        quakePoller -> usgs "Polls quakes" "HTTPS"
        jetstreamReader -> extractor "Raw posts"
        alertsReader -> extractor "Raw alerts"
        weatherPoller -> extractor "Raw observations"
        quakePoller -> extractor "Raw quakes"
        jetstreamReader -> cursorStore "Saves cursor"
        extractor -> watchlist "Matches places"
        extractor -> flussWriter "Normalized events"
        flussWriter -> fluss "Appends and upserts" "fluss-rs"

        // ---------- Relationships: Flink streaming job components ----------
        enricher -> baselineScorer "Classified events"
        baselineScorer -> gapScorer "Z-scores"
        gapScorer -> resultWriter "Gap scores"
        enricher -> fluss "Reads event logs" "Fluss Flink connector"
        resultWriter -> fluss "Upserts results" "Fluss Flink connector"

        // ---------- Deployment: production (K3s cluster on Oracle Cloud) ----------
        // The collectors, Fluss and Flink run on the same K3s cluster as the rest of the Streamhouse platform
        // (arm64 nodes, images pinned by digest). Only the dashboard server is reachable from the internet.
        deploymentEnvironment "Production" {

            deploymentNode "Visitor device" "" "Browser" {
                deploymentNode "Web browser" "Runs the GPUI app." "WebAssembly, WebGPU or WebGL2" {
                    dashboardInstance = containerInstance dashboard
                }
            }

            deploymentNode "Cloudflare" "" "CDN and WAF" {
                edge = infrastructureNode "Edge cache" "Caches API responses about 15 s and the WASM bundle." "Cloudflare proxy"
            }

            deploymentNode "K3s cluster" "Oracle Cloud Infrastructure, arm64 nodes, Helm-managed platform." "Kubernetes (K3s)" {
                ingress = infrastructureNode "Ingress" "TLS and routing; dashboard server only." "K3s ingress controller (VERIFY)"

                deploymentNode "Namespace social-media" "Demo workloads, images by digest from GHCR." "Kubernetes namespace" {
                    deploymentNode "Web" "" "Deployment" {
                        dashboardServerInstance = containerInstance dashboardServer
                    }
                    deploymentNode "Ingest" "One Deployment per reader; the watchlist loader runs as a Job." "Deployments (static Rust binaries)" {
                        collectorsInstance = containerInstance collectors
                    }
                }
                deploymentNode "Namespace fluss" "Platform component, internal only." "Kubernetes namespace" {
                    deploymentNode "Streaming storage" "" "StatefulSets" {
                        zookeeperInstance = containerInstance zookeeper
                        flussInstance = containerInstance fluss
                    }
                }
                deploymentNode "Namespace flink" "Platform component (Flink operator, session cluster, SQL gateway)." "Kubernetes namespace" {
                    deploymentNode "Streaming jobs" "" "Flink session cluster" {
                        flinkInstance = containerInstance flinkJobs
                    }
                }
            }

            deploymentNode "Remote data" "Fluss remote data and Paimon tables. A local-path volume today; object storage or a shared volume is decided in platform task #349." "Storage (VERIFY)" {
                lakehouseInstance = containerInstance lakehouse
            }

            dashboardInstance -> edge "Loads bundle, polls API" "HTTPS"
            edge -> ingress "Forwards requests" "HTTPS"
            ingress -> dashboardServerInstance "Routes traffic" "HTTP"
        }
    }

    views {

        systemContext weatherPulse "Context" "Who and what the system talks to." {
            include *
            autoLayout lr 400 300
        }

        container weatherPulse "Containers" "Overview without the external sources. See IngestPath and QueryPath for detail." {
            include visitor dashboard dashboardServer collectors fluss zookeeper flinkJobs lakehouse
            autoLayout lr 400 300
        }

        container weatherPulse "IngestPath" "Sources to collectors to Fluss, scored by Flink, tiered to Paimon." {
            include bluesky eccc openMeteo usgs geonames collectors fluss zookeeper flinkJobs lakehouse
            autoLayout lr 400 250
        }

        container weatherPulse "QueryPath" "Visitor to GPUI app to dashboard server to Fluss." {
            include visitor dashboard dashboardServer fluss
            autoLayout lr 450 300
        }

        component dashboardServer "DashboardServerComponents" "Inside the dashboard server." {
            include *
            autoLayout lr 400 250
        }

        component collectors "CollectorsComponents" "Inside the collectors: readers, extractor, watchlist, writer." {
            include *
            autoLayout lr 400 250
        }

        component flinkJobs "FlinkComponents" "Inside the Flink streaming jobs." {
            include *
            autoLayout lr 400 250
        }

        dynamic weatherPulse "WindWarningFlow" "From a wind warning and Bluesky chatter to a refreshed live page." {
            collectors -> eccc "1. Receives a wind warning"
            collectors -> bluesky "2. Receives posts about wind"
            collectors -> fluss "3. Writes extracted events"
            flinkJobs -> fluss "4. Reads events, writes status rows"
            visitor -> dashboard "5. Watches Vancouver"
            dashboard -> dashboardServer "6. App polls for Vancouver"
            dashboardServer -> fluss "7. Reads the changed status rows"
            dashboardServer -> dashboard "8. Returns JSON, app redraws"
            autoLayout lr 300 250
        }

        dynamic weatherPulse "PlacePageQuery" "A visitor picks a place: edge cache, or the dashboard server's in-memory view." {
            dashboardServer -> fluss "1. Keeps its view current"
            visitor -> dashboard "2. Picks Calgary"
            dashboard -> dashboardServer "3. Requests Calgary status"
            dashboardServer -> dashboard "4. Returns JSON from memory, cached briefly"
            autoLayout lr 300 250
        }

        deployment weatherPulse "Production" "ProductionDeployment" "The demo on the K3s cluster, behind Cloudflare." {
            include *
            autoLayout lr 300 200
        }

        styles {
            element "Person" {
                shape Person
                background #08427b
                color #ffffff
                width 400
                height 400
            }
            element "Software System" {
                background #1168bd
                color #ffffff
                width 500
                height 350
            }
            element "External" {
                background #8a8a8a
                color #ffffff
            }
            element "Container" {
                background #438dd5
                color #ffffff
                width 500
                height 350
            }
            element "Component" {
                background #85bbf0
                color #000000
                width 450
                height 300
            }
            element "Database" {
                shape Cylinder
            }
            element "Web Browser" {
                shape WebBrowser
            }
            element "Infrastructure Node" {
                background #ffffff
                color #333333
            }
            relationship "Relationship" {
                fontSize 22
                width 320
            }
        }
    }
}

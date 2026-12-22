workspace "Chatter vs. Reality" "Public real-time demo comparing Bluesky chatter with official alerts and measured weather. Apache Fluss and Flink underneath, a Next.js dashboard on top." {

    // Assumptions to verify before building (marked VERIFY in the model):
    //  1. Fluss uses ZooKeeper for cluster metadata.
    //  2. The Flink Query Service (Java 25, Flink Table API, remote mode) can submit bounded batch
    //     jobs to a Flink session cluster over its REST port, and those jobs can read Fluss result
    //     tables through the Fluss Flink connector. Check which batch read patterns work on the
    //     pinned versions (point lookup, scan with limit, full scan) and that the connector jar
    //     can be shipped with each job (FLINK_PIPELINE_JARS).
    //  3. Every query is a Flink batch job: expect seconds, not milliseconds. Mitigation: a permit
    //     cap (HTTP 429 when full), short Cache-Control from the Next.js route handlers, and a few
    //     seconds of Cloudflare caching. Measure in the spike.
    //  4. Public safety: only the Next.js app is public. The Query Service listens on the internal
    //     network and trusts one bearer token held in the Next.js server environment. The route
    //     handlers own the SQL templates and check place IDs against the watchlist, so visitors
    //     never send SQL. The service still checks that each statement is a single query.
    //  5. Environment Canada alerts can be consumed through AMQP (proven, docs/spikes/ec-alerts.md).
    //  6. Open-Meteo free API terms allow this use (non-commercial, attribution required; settled,
    //     docs/spikes/open-meteo.md).
    //  7. fluss-rs (1.0.0) covers what the collectors need and matches the pinned Fluss server
    //     version (proven, docs/spikes/fluss-rs.md). Fallback: the Java client; only technology
    //     labels would change.
    //  8. Watchlist, keyword lists and table schemas are shared as data files and Fluss DDL.
    //  9. Gate for the query path: if batch queries are too slow under concurrent visitors, the
    //     streaming jobs also sink hot result tables into a small serving store that the dashboard
    //     reads directly. Not added without approval.
    // 10. History is tiered to Apache Paimon (Fluss datalake format "paimon"). Check the Paimon
    //     version supported by the pinned Fluss release.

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

            dashboard = container "Dashboard" "Charts for the visitor; route handlers run the registered queries." "Next.js (React, TypeScript)" "Web Browser" {
                properties {
                    "Details" "Pages and custom charts (place picker, status banner, three lanes, world strip). Server-side route handlers hold the registered SQL templates, check place IDs against the watchlist, call the Query Service with a server-only token, and return short-cached JSON. The page polls every 15 to 30 seconds."
                }
            }

            queryService = container "Flink Query Service" "REST in, bounded Flink batch job, JSON rows out. Internal only." "Java 25, Flink Table API (VERIFY)" {
                properties {
                    "Details" "POST /v1/queries runs one SQL query as a batch job on the query cluster through the Table API in remote mode and returns the rows. Admission never queues: 429 when all permits are used. DELETE /v1/queries/{id} cancels."
                }
                restEndpoint = component "REST endpoint" "Strict JSON, body size limit." "JDK HttpServer"
                authGuard = component "Auth and origin guard" "Bearer token and Origin check." "Java"
                sqlValidator = component "SQL validator" "Single query only." "Java"
                admission = component "Admission control" "Permits, timeout, row cap." "Semaphore, timer"
                queryLifecycle = component "Query lifecycle" "Submit, collect, cancel, clean up." "Java (virtual threads)"
                tableSession = component "Table API session" "Batch environment, Fluss catalog." "Flink Table API"
                resultMapper = component "Result mapper" "Rows to JSON-safe values." "Java"
            }

            queryCluster = container "Flink query cluster" "Runs the batch jobs for visitor queries." "Flink session cluster (batch)" {
                properties {
                    "Details" "Dedicated session cluster, separate from the streaming jobs so visitor queries cannot disturb ingestion. Reads the small Fluss result tables."
                }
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
        maintainer -> queryService "Sets limits and token" "Env variables"

        dashboard -> queryService "Runs registered queries (VERIFY)" "REST, bearer token"
        queryService -> dashboard "Returns rows" "JSON"
        queryService -> queryCluster "Submits batch job per query (VERIFY)" "Table API, remote mode"
        queryCluster -> fluss "Reads result tables (VERIFY)" "Fluss Flink connector"

        collectors -> bluesky "Reads posts" "WebSocket"
        collectors -> eccc "Receives alerts" "AMQP or HTTPS"
        collectors -> openMeteo "Polls weather" "HTTPS"
        collectors -> usgs "Polls quakes" "HTTPS"
        collectors -> geonames "Imports city list" "HTTPS"
        collectors -> fluss "Writes events" "fluss-rs"

        flinkJobs -> fluss "Reads events, writes results" "Fluss Flink connector"

        fluss -> zookeeper "Stores metadata" "ZooKeeper protocol"
        fluss -> lakehouse "Tiers history to Paimon" "Tiering service"

        // ---------- Relationships: Query Service components ----------
        dashboard -> restEndpoint "Sends SQL, gets rows" "REST, bearer token"
        restEndpoint -> authGuard "Checks token"
        restEndpoint -> sqlValidator "Validates SQL"
        restEndpoint -> admission "Asks for a permit"
        admission -> queryLifecycle "Starts query"
        queryLifecycle -> tableSession "Plans and submits"
        queryLifecycle -> resultMapper "Maps rows"
        tableSession -> queryCluster "Submits batch job" "Table API, remote mode"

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
        // (arm64 nodes, images pinned by digest). Only the dashboard is reachable from the internet.
        deploymentEnvironment "Production" {

            deploymentNode "Visitor device" "" "Browser" {
                browserNode = infrastructureNode "Web browser" "Charts, polls API routes." "Any modern browser"
            }

            deploymentNode "Cloudflare" "" "CDN and WAF" {
                edge = infrastructureNode "Edge cache" "Caches API responses about 15 s." "Cloudflare proxy"
            }

            deploymentNode "K3s cluster" "Oracle Cloud Infrastructure, arm64 nodes, Helm-managed platform." "Kubernetes (K3s)" {
                ingress = infrastructureNode "Ingress" "TLS and routing; dashboard only." "K3s ingress controller (VERIFY)"

                deploymentNode "Namespace social-media" "Demo workloads, images by digest from GHCR." "Kubernetes namespace" {
                    deploymentNode "Web" "" "Deployment" {
                        dashboardInstance = containerInstance dashboard
                    }
                    deploymentNode "Ingest" "One Deployment per reader; the watchlist loader runs as a Job." "Deployments (static Rust binaries)" {
                        collectorsInstance = containerInstance collectors
                    }
                    deploymentNode "Query" "Internal only." "Deployment" {
                        queryServiceInstance = containerInstance queryService
                    }
                }
                deploymentNode "Namespace fluss" "Platform component, internal only." "Kubernetes namespace" {
                    deploymentNode "Streaming storage" "" "StatefulSets" {
                        zookeeperInstance = containerInstance zookeeper
                        flussInstance = containerInstance fluss
                    }
                }
                deploymentNode "Namespace flink" "Platform component (Flink operator, session cluster, SQL gateway)." "Kubernetes namespace" {
                    deploymentNode "Streaming and query jobs" "" "Flink session clusters" {
                        flinkInstance = containerInstance flinkJobs
                        queryClusterInstance = containerInstance queryCluster
                    }
                }
            }

            deploymentNode "Remote data" "Fluss remote data and Paimon tables. A local-path volume today; object storage or a shared volume is decided in platform task #349." "Storage (VERIFY)" {
                lakehouseInstance = containerInstance lakehouse
            }

            browserNode -> edge "Loads page, polls API" "HTTPS"
            edge -> ingress "Forwards requests" "HTTPS"
            ingress -> dashboardInstance "Routes traffic" "HTTP"
        }
    }

    views {

        systemContext weatherPulse "Context" "Who and what the system talks to." {
            include *
            autoLayout lr 400 300
        }

        container weatherPulse "Containers" "Overview without the external sources. See IngestPath and QueryPath for detail." {
            include visitor dashboard queryService queryCluster collectors fluss zookeeper flinkJobs lakehouse
            autoLayout lr 400 300
        }

        container weatherPulse "IngestPath" "Sources to collectors to Fluss, scored by Flink, tiered to Paimon." {
            include bluesky eccc openMeteo usgs geonames collectors fluss zookeeper flinkJobs lakehouse
            autoLayout lr 400 250
        }

        container weatherPulse "QueryPath" "Visitor to Next.js to Query Service to the Flink query cluster to Fluss." {
            include visitor dashboard queryService queryCluster fluss
            autoLayout lr 450 300
        }

        component queryService "QueryServiceComponents" "Inside the Flink Query Service." {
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
            visitor -> dashboard "5. Page polls for Vancouver"
            dashboard -> queryService "6. Runs the place-status query"
            queryService -> queryCluster "7. Submits a batch job"
            queryCluster -> fluss "8. Reads the result rows"
            queryService -> dashboard "9. Returns JSON rows"
            autoLayout lr 300 250
        }

        dynamic weatherPulse "PlacePageQuery" "A visitor picks a place: edge cache, or one Flink batch query on a miss." {
            visitor -> dashboard "1. Picks Calgary"
            dashboard -> queryService "2. Sends place-status SQL"
            queryService -> queryCluster "3. Takes a permit, submits job"
            queryCluster -> fluss "4. Reads Calgary rows"
            queryService -> dashboard "5. Returns rows, cached briefly"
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

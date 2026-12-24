# Live API

Implements the **Live API** container: serves place data over HTTPS/JSON and pushes status and chart updates to browsers over SSE. Reads result tables and their changes from Fluss.

Open question: whether a plain service can subscribe to Fluss table changes (assumption 2 in [`../docs/assumptions.md`](../../docs/assumptions.md)). The Maven build is added once versions are pinned.

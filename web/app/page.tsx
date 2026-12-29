"use client";
import dynamic from "next/dynamic";

// The page is all live data drawn on a canvas, so there is nothing to render ahead of time.
const App = dynamic(() => import("../components/App"), { ssr: false, loading: () => <p style={{ padding: 16 }}>Loading City voices…</p> });

export default function Page() {
  return <App />;
}

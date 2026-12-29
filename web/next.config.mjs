import { networkInterfaces } from "node:os";
import { PHASE_DEVELOPMENT_SERVER } from "next/constants.js";

/** Production is a static export served by Cloudflare; only the dev server proxies the API itself. */
export default function config(phase) {
  if (phase !== PHASE_DEVELOPMENT_SERVER) return { output: "export" };
  const origin = process.env.API_ORIGIN ?? "https://api.cognitivebridge.ai/dashboard";
  // Opened by the machine's network address (from a phone, say), the dev server otherwise blocks its scripts.
  const own = Object.values(networkInterfaces()).flat().filter((i) => i && i.family === "IPv4" && !i.internal).map((i) => i.address);
  return { allowedDevOrigins: own, rewrites: async () => [{ source: "/api/:path*", destination: `${origin}/api/:path*` }] };
}

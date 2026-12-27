import type { NextConfig } from "next";

const apiUrl = process.env.API_URL ?? "http://localhost:8080";

const nextConfig: NextConfig = {
  output: "standalone",
  // `e2e/notices.spec.ts` reads in them whose code went to the browser.
  productionBrowserSourceMaps: Boolean(process.env.E2E_FIXTURES),
  pageExtensions: process.env.E2E_FIXTURES ? ["e2e.tsx", "tsx", "ts"] : ["tsx", "ts"],
  cacheComponents: true,
  partialPrefetching: true,
  experimental: { globalNotFound: true },
  turbopack: {
    rules: {
      "*.css": {
        loaders: ["@tailwindcss/turbopack"],
        as: "*.css",
      },
    },
  },
  async rewrites() {
    return {
      // `outsiderHeader` of `lib/team-area.ts`. Not a rewrite in the proxy: Next tells the visitor about those.
      beforeFiles: [
        { source: "/:path*", has: [{ type: "header", key: "x-outsider" }], destination: "/_unknown/:path*" },
      ],
      afterFiles:
        process.env.NODE_ENV === "development" ? [{ source: "/api/:path*", destination: `${apiUrl}/api/:path*` }] : [],
    };
  },
};

export default nextConfig;

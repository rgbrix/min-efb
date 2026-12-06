import { defineConfig } from "vite";
import { VitePWA } from "vite-plugin-pwa";

export default defineConfig({
  base: "/min-efb/",
  plugins: [
    VitePWA({
      registerType: "autoUpdate",
      includeAssets: ["icons/*.png", "robots.txt"],
      manifest: {
        name: "Min EFB",
        short_name: "Min EFB",
        description: "Privat VFR-EFB for Belgien og Danmark. Supplement, ikke primær navigation.",
        lang: "da",
        start_url: "/min-efb/",
        scope: "/min-efb/",
        display: "standalone",
        orientation: "any",
        background_color: "#0f1512",
        theme_color: "#0f1512",
        icons: [
          { src: "icons/icon-192.png", sizes: "192x192", type: "image/png" },
          { src: "icons/icon-512.png", sizes: "512x512", type: "image/png" },
          { src: "icons/icon-512.png", sizes: "512x512", type: "image/png", purpose: "maskable" },
        ],
      },
      workbox: {
        // App og luftfartsdata ligger offline fra første besøg. Grundkortet hentes med knappen "Offline-kort".
        globPatterns: ["**/*.{js,css,html,png,svg,json,geojson,webmanifest,wasm,pbf}"],
        globIgnores: ["**/basemap.pmtiles"],
        maximumFileSizeToCacheInBytes: 20 * 1024 * 1024,
        navigateFallback: "index.html",
        runtimeCaching: [
          {
            urlPattern: ({ url }) => url.pathname.endsWith("/basemap.pmtiles"),
            handler: "CacheFirst",
            options: {
              cacheName: "basemap",
              rangeRequests: true,
              cacheableResponse: { statuses: [200] },
            },
          },
          {
            urlPattern: ({ url }) => url.hostname === "protomaps.github.io",
            handler: "CacheFirst",
            options: {
              cacheName: "map-assets",
              expiration: { maxEntries: 2000, maxAgeSeconds: 60 * 60 * 24 * 365 },
              cacheableResponse: { statuses: [0, 200] },
            },
          },
          {
            urlPattern: ({ url }) => url.hostname.endsWith("tile.openstreetmap.org"),
            handler: "CacheFirst",
            options: {
              cacheName: "osm-fallback",
              expiration: { maxEntries: 3000, maxAgeSeconds: 60 * 60 * 24 * 30 },
              cacheableResponse: { statuses: [0, 200] },
            },
          },
        ],
      },
    }),
  ],
});

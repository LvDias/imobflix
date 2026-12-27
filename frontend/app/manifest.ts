import type { MetadataRoute } from "next";
import { connection } from "next/server";
import { brandName } from "@/lib/brand";

export default async function manifest(): Promise<MetadataRoute.Manifest> {
  await connection();
  return {
    name: brandName,
    short_name: brandName,
    lang: "pt-BR",
    start_url: "/",
    // An iPhone only accepts notices with the site closed from an app of its own.
    display: process.env.PUSH_NOTICES_ENABLED === "true" ? "standalone" : "browser",
    icons: [
      { src: "/icon1.png", sizes: "192x192", type: "image/png" },
      { src: "/icon2.png", sizes: "512x512", type: "image/png" },
    ],
  };
}

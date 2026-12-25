import type { MetadataRoute } from "next";
import { brandName } from "@/lib/brand";

export default function manifest(): MetadataRoute.Manifest {
  return {
    name: brandName,
    short_name: brandName,
    lang: "pt-BR",
    start_url: "/",
    display: "browser",
    icons: [
      { src: "/icon1.png", sizes: "192x192", type: "image/png" },
      { src: "/icon2.png", sizes: "512x512", type: "image/png" },
    ],
  };
}

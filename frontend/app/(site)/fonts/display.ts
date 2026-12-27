import localFont from "next/font/local";

// Only the pages of a site load it. Its name is reserved by the licence beside it: the file stays as it was published.
export const siteDisplayFont = localFont({
  src: "./federo-latin-400-normal.woff2",
  weight: "400",
  display: "swap",
  // The page of an address that does not exist is one for the app and the sites, and would make every page of the app load it.
  preload: false,
  variable: "--font-federo",
});

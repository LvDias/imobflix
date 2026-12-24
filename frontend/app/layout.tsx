import type { Metadata } from "next";
import { Geist } from "next/font/google";
import { headers } from "next/headers";
import { Providers } from "@/components/shared/providers";
import { brandName } from "@/lib/brand";
import "./globals.css";

const geist = Geist({ variable: "--font-geist", subsets: ["latin"], display: "swap" });

export const metadata: Metadata = {
  // The chat may repeat a phone or an address that came from a file: only what we made a link is one.
  formatDetection: { telephone: false, email: false, address: false, date: false },
  title: { template: `%s · ${brandName}`, default: brandName },
};

export const instant = false;

export default async function RootLayout({ children }: { children: React.ReactNode }) {
  const nonce = (await headers()).get("x-nonce") ?? undefined;
  return (
    <html lang="pt-BR" className={`${geist.variable} antialiased`} suppressHydrationWarning>
      <body>
        <Providers nonce={nonce}>{children}</Providers>
      </body>
    </html>
  );
}

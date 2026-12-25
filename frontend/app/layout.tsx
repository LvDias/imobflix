import type { Metadata } from "next";
import { Geist } from "next/font/google";
import { headers } from "next/headers";
import { Providers } from "@/components/shared/providers";
import { brandName } from "@/lib/brand";
import "./globals.css";

const geist = Geist({ variable: "--font-geist", subsets: ["latin"], display: "swap" });

const description = "Clientes, negócios e finanças do corretor de imóveis em um só lugar.";

export const metadata: Metadata = {
  // The chat may repeat a phone or an address that came from a file: only what we made a link is one.
  formatDetection: { telephone: false, email: false, address: false, date: false },
  title: { template: `%s · ${brandName}`, default: brandName },
  description,
  // The same in every page: a link pasted in a chat does not tell which page the person was in.
  openGraph: { title: brandName, description, siteName: brandName, locale: "pt_BR", type: "website" },
  metadataBase: process.env.WEB_URL ? new URL(process.env.WEB_URL) : undefined,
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

import type { Metadata } from "next";
import { Geist } from "next/font/google";
import { AppShell } from "@/components/shared/app-shell";
import { Providers } from "@/components/shared/providers";
import { brandName } from "@/lib/brand";
import "./globals.css";

const geist = Geist({ variable: "--font-geist", subsets: ["latin"], display: "swap" });

export const metadata: Metadata = {
  title: { template: `%s · ${brandName}`, default: brandName },
};

export default function RootLayout({ children }: { children: React.ReactNode }) {
  return (
    <html lang="pt-BR" className={`${geist.variable} antialiased`} suppressHydrationWarning>
      <body>
        <Providers>
          <AppShell>{children}</AppShell>
        </Providers>
      </body>
    </html>
  );
}

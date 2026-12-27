import { headers } from "next/headers";
import { Providers } from "./providers";

export async function PageProviders({ children }: { children: React.ReactNode }) {
  const nonce = (await headers()).get("x-nonce") ?? undefined;
  return <Providers nonce={nonce}>{children}</Providers>;
}

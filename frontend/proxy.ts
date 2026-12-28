import { NextResponse, type NextRequest } from "next/server";
import { findSite, missingPage } from "@/lib/broker-site/base";
import { pausePage } from "@/lib/broker-site/pause-page";
import { resolveSite, type SiteAnswer } from "@/lib/broker-site/resolve";
import { accessCookie, isOfTheTeam, isTeamAddress, outsiderHeader } from "@/lib/team-area";

export async function proxy(request: NextRequest) {
  const nonce = btoa(crypto.randomUUID());
  const development = process.env.NODE_ENV === "development";
  const policy = [
    "default-src 'self'",
    `script-src 'self' 'nonce-${nonce}' 'strict-dynamic'${development ? " 'unsafe-eval'" : ""}`,
    "style-src 'self' 'unsafe-inline'",
    `img-src 'self' data: blob: ${process.env.S3_PUBLIC_ENDPOINT ?? ""}`.trim(),
    "font-src 'self'",
    "connect-src 'self'",
    "object-src 'none'",
    "base-uri 'self'",
    "form-action 'self'",
    "frame-ancestors 'none'",
    "manifest-src 'self'",
    // The service worker, and the ones that read a PDF, which the bundler may start from a blob.
    "worker-src 'self' blob:",
    ...(process.env.WEB_URL?.startsWith("https://") ? ["upgrade-insecure-requests"] : []),
  ].join("; ");
  const headers = new Headers(request.headers);
  headers.set("x-nonce", nonce);
  headers.set("Content-Security-Policy", policy);
  const site = findSite(request.nextUrl);
  const answer = site && (await resolveSite(site, request.headers));
  headers.delete("x-site-page");
  if (request.nextUrl.pathname.startsWith(`${missingPage}/`)) {
    headers.set("x-site-page", request.nextUrl.pathname.slice(missingPage.length));
  }
  headers.delete(outsiderHeader);
  if (
    isTeamAddress(request.nextUrl.pathname) &&
    !(await isOfTheTeam(request.cookies.get(accessCookie)?.value, request.headers.get("x-forwarded-for")))
  ) {
    headers.set(outsiderHeader, "1");
  }
  const response = (answer && siteResponse(answer, request, headers)) ?? NextResponse.next({ request: { headers } });
  response.headers.set("Content-Security-Policy", policy);
  // Out of the search engines until the sign-up opens. Not by robots.txt: they would not read the page, nor this.
  response.headers.set("X-Robots-Tag", "noindex");
  return response;
}

function siteResponse(answer: SiteAnswer, request: NextRequest, headers: Headers) {
  switch (answer.status) {
    case 200:
      return undefined;
    case 301:
      return NextResponse.redirect(new URL(answer.path + request.nextUrl.search, request.url), {
        status: 301,
        headers: { "Cache-Control": "no-store" },
      });
    case 404:
      // The path says it again when Next brings the rewrite back through here, which depends on HOSTNAME.
      headers.set("x-site-page", request.nextUrl.pathname);
      return NextResponse.rewrite(new URL(missingPage + request.nextUrl.pathname, request.url), { request: { headers } });
    default:
      return new NextResponse(pausePage(answer.status), {
        status: answer.status,
        headers: {
          "Content-Type": "text/html; charset=utf-8",
          "Cache-Control": "no-store",
          "Retry-After": answer.retryAfter,
        },
      });
  }
}

export const config = { matcher: "/((?!api/|_next/static/).*)" };

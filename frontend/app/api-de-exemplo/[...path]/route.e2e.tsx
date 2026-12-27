import { answerOf } from "@/e2e/broker-site-api";

// The API of the pages of a site, which ask it from the server, where Playwright does not reach.
export async function GET(request: Request) {
  const { status, body } = answerOf(new URL(request.url));
  return Response.json(body, { status });
}

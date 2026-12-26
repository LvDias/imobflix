import openapi from "../openapi.json" with { type: "json" };

type Operation = { responses: Record<string, unknown> };

const routes = Object.entries(openapi.paths as Record<string, Partial<Record<string, Operation>>>).map(([path, operations]) => ({
  segments: path.split("/"),
  operations,
}));

// The successes that the contract gives to a request, or undefined when it has no such route.
function successesOf(method: string, url: string) {
  const asked = new URL(url).pathname.split("/");
  const [route] = routes
    .filter(
      ({ segments, operations }) =>
        operations[method.toLowerCase()] &&
        segments.length === asked.length &&
        segments.every((segment, index) => segment === asked[index] || segment.startsWith("{")),
    )
    // "contacts/removed" before "contacts/{id}".
    .sort((one, other) => other.segments.join("/").replace(/\{[^/]*/g, "").length - one.segments.join("/").replace(/\{[^/]*/g, "").length);
  return route && Object.keys(route.operations[method.toLowerCase()]!.responses).filter((status) => status.startsWith("2")).map(Number);
}

/** For a simulation that answers for more than one route. */
export const successOf = ({ method, url }: { method: string; url: string }) => successesOf(method, url)?.[0];

/**
 * What a simulated answer has that the API would never send, or undefined. A screen that reads no body as a failure, for example, works
 * with a simulation that sends one. The failures are not checked: the contract does not list all of them.
 */
export function outsideContract({ method, url }: { method: string; url: string }, status: number) {
  const { pathname } = new URL(url);
  if (!pathname.startsWith("/api/")) return;
  const successes = successesOf(method, url);
  if (!successes) return `${method} ${pathname} is not in the contract`;
  if (status >= 200 && status < 300 && !successes.includes(status)) {
    return `${method} ${pathname} answered ${status}, and the contract has ${successes.join(" or ")}`;
  }
}

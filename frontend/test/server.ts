import { http, HttpResponse } from "msw";
import { setupServer } from "msw/node";

export const server = setupServer(
  http.post("*/api/sessions/refresh", () =>
    HttpResponse.json({ error: { code: "unauthorized", message: "Entre" } }, { status: 401 }),
  ),
  http.get("*/api/finance/charge-notices", () =>
    HttpResponse.json({ data: [], meta: { page: 1, per_page: 5, total: 0 }, books: [] }),
  ),
);

import { http, HttpResponse } from "msw";
import { setupServer } from "msw/node";

export const server = setupServer(
  http.post("*/api/sessions/refresh", () =>
    HttpResponse.json({ error: { code: "unauthorized", message: "Entre" } }, { status: 401 }),
  ),
);

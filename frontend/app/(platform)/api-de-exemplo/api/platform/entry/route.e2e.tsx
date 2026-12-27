// The API that the server of the pages asks who is of the team, where Playwright does not reach. See `e2e/platform.spec.ts`.
export function GET(request: Request) {
  if (!request.headers.get("cookie")?.includes("__Host-access=da-equipe")) {
    return Response.json({ error: { code: "not_found", message: "Não encontrado", field: null } }, { status: 404 });
  }
  return Response.json({ data: { has_two_factor: true, entered_until: null } });
}

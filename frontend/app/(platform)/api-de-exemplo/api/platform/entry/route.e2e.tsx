// The API that the server of the pages asks who is of the team, where Playwright does not reach. See `e2e/platform.spec.ts`.
export async function GET(request: Request) {
  const cookie = request.headers.get("cookie");
  if (cookie?.includes("com-erro")) return new Response(null, { status: 500 });
  // Longer than the proxy waits.
  if (cookie?.includes("lenta")) await new Promise((resolve) => setTimeout(resolve, 4_000));
  else if (!cookie?.includes("__Host-access=da-equipe")) {
    return Response.json({ error: { code: "not_found", message: "Não encontrado", field: null } }, { status: 404 });
  }
  return Response.json({ data: { has_two_factor: true, entered_until: null } });
}

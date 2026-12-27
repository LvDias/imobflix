import { http, HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { server } from "@/test/server";
import type { components } from "./schema";
import { sendWithProgress } from "./send";

const upload = () =>
  new Request("http://localhost:3000/api/profile/photo", {
    method: "PUT",
    headers: { "Content-Type": "application/octet-stream" },
    body: new Uint8Array([1, 2, 3]),
  });

describe("sendWithProgress", () => {
  it("refreshes the session after a 401 and sends the same bytes again", async () => {
    const sent: { type: string | null; bytes: number[] }[] = [];
    const refresh = vi.fn(() => new HttpResponse(null, { status: 204 }));
    server.use(
      http.post("*/api/sessions/refresh", refresh),
      http.put("*/api/profile/photo", async ({ request }) => {
        sent.push({
          type: request.headers.get("Content-Type"),
          bytes: [...new Uint8Array(await request.arrayBuffer())],
        });
        return sent.length === 1 ? new HttpResponse(null, { status: 401 }) : HttpResponse.json({ data: "ok" });
      }),
    );
    const onProgress = vi.fn();
    const response = await sendWithProgress(onProgress)(upload());
    expect(await response.json()).toEqual({ data: "ok" });
    expect(refresh).toHaveBeenCalledOnce();
    const same = { type: "application/octet-stream", bytes: [1, 2, 3] };
    expect(sent).toEqual([same, same]);
    expect(onProgress).toHaveBeenLastCalledWith(1);
  });

  it("passes on how long to wait", async () => {
    server.use(
      http.put("*/api/profile/photo", () => HttpResponse.json({}, { status: 429, headers: { "Retry-After": "60" } })),
    );
    const response = await sendWithProgress(() => {})(upload());
    expect(response.status).toBe(429);
    expect(response.headers.get("Retry-After")).toBe("60");
  });

  it("fails when the network does", async () => {
    server.use(http.put("*/api/profile/photo", () => HttpResponse.error()));
    await expect(sendWithProgress(() => {})(upload())).rejects.toThrow("Upload failed");
  });

  it("stops the request when it is cancelled, before or during the upload", async () => {
    const arrived = vi.fn();
    server.use(
      http.put("*/api/profile/photo", () => {
        arrived();
        return new Promise<Response>(() => {});
      }),
    );
    const cancelled = AbortSignal.abort();
    await expect(sendWithProgress(() => {})(new Request(upload(), { signal: cancelled }))).rejects.toThrow();
    expect(arrived).not.toHaveBeenCalled();

    const abort = vi.spyOn(XMLHttpRequest.prototype, "abort");
    const controller = new AbortController();
    const sending = sendWithProgress(() => {})(new Request(upload(), { signal: controller.signal }));
    const failed = expect(sending).rejects.toMatchObject({ name: "AbortError" });
    await vi.waitFor(() => expect(arrived).toHaveBeenCalledOnce());
    controller.abort();
    await failed;
    expect(abort).toHaveBeenCalledOnce();
  });
});

describe("the account of the page, with new terms to accept", () => {
  type CurrentUser = components["schemas"]["CurrentUserDto"];
  const agency = { id: "imobiliaria", name: "Imobiliária Exemplo" };
  const other = { id: "outra", name: "Outra Imobiliária" };
  const closedWith = (agencies_to_leave: { id: string; name: string }[], active_workspace_id: string | null) =>
    ({
      id: "ana",
      workspace: null,
      pending_terms: { version: "1.1", effective_on: "2027-01-15", outdated: true, active_workspace_id, agencies_to_leave },
    }) as unknown as CurrentUser;
  const leave = vi.fn();
  let confirmPerson: (user: CurrentUser) => void;

  // The module keeps the account that the page was opened with.
  beforeEach(async () => {
    vi.resetModules();
    leave.mockReset();
    const page = await import("./send");
    page.watchPage({ leave, stop: vi.fn(), recheck: vi.fn() });
    confirmPerson = page.confirmPerson;
  });

  it.each([
    ["none", [], null],
    ["another one", [other], other.id],
  ])("is lost when it is no longer one to leave, with %s active", (_, left, active) => {
    confirmPerson(closedWith([agency, other], agency.id));
    expect(leave).not.toHaveBeenCalled();
    expect(() => confirmPerson(closedWith(left, active))).toThrow();
    expect(leave).toHaveBeenCalledExactlyOnceWith({
      lostAccount: { personId: "ana", name: agency.name, choosing: false },
    });
  });

  it.each([
    ["an agency", agency.id],
    ["an account that is never in the list", "propria"],
  ])("only changed when another tab opened another one, from %s", (_, active) => {
    confirmPerson(closedWith([agency, other], active));
    expect(() => confirmPerson(closedWith([agency, other], other.id))).toThrow();
    expect(leave).toHaveBeenCalledExactlyOnceWith({ saysLoss: true, path: "/" });
  });
});

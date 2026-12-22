import { http, HttpResponse } from "msw";
import { describe, expect, it, vi } from "vitest";
import { server } from "@/test/server";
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

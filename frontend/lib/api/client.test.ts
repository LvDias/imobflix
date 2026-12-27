import { delay, http, HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { server } from "@/test/server";
import { api, ApiError } from "./client";

const unauthorized = () => HttpResponse.json({ error: { code: "unauthorized", message: "Entre" } }, { status: 401 });

function expiredAccess({ refresh }: { refresh: () => Response }) {
  const calls: string[] = [];
  let access = false;
  server.use(
    http.get("*/api/me", () => {
      calls.push("me");
      return access ? HttpResponse.json({ data: { id: "1" } }) : unauthorized();
    }),
    http.delete("*/api/sessions", () => {
      calls.push("write");
      return access ? new HttpResponse(null, { status: 204 }) : unauthorized();
    }),
    http.post("*/api/sessions/refresh", () => {
      calls.push("refresh");
      const response = refresh();
      access = response.ok;
      return response;
    }),
  );
  return { calls, expire: () => (access = false) };
}

const noContent = () => new HttpResponse(null, { status: 204 });

describe("session refresh", () => {
  it("refreshes on 401 and repeats the request once", async () => {
    const { calls } = expiredAccess({ refresh: noContent });
    const { response } = await api.GET("/api/me");
    expect(response.status).toBe(200);
    expect(calls).toEqual(["me", "refresh", "me"]);
  });

  it("repeats a write after the refresh", async () => {
    const { calls } = expiredAccess({ refresh: noContent });
    const { response } = await api.DELETE("/api/sessions");
    expect(response.status).toBe(204);
    expect(calls).toEqual(["write", "refresh", "write"]);
  });

  it("refreshes once for simultaneous requests, and again after the next expiry", async () => {
    const { calls, expire } = expiredAccess({ refresh: noContent });
    const results = await Promise.all([api.GET("/api/me"), api.GET("/api/me"), api.DELETE("/api/sessions")]);
    expect(results.map(({ response }) => response.ok)).toEqual([true, true, true]);
    expect(calls.filter((call) => call === "refresh")).toHaveLength(1);

    expire();
    expect((await api.GET("/api/me")).response.status).toBe(200);
    expect(calls.filter((call) => call === "refresh")).toHaveLength(2);
  });

  it("does not refresh when another tab has just done it", async () => {
    let refreshes = 0;
    let calls = 0;
    server.use(
      http.get("*/api/me", () => {
        if (++calls > 1) return HttpResponse.json({ data: { id: "1" } });
        localStorage.setItem("session-refreshed-at", "1");
        return unauthorized();
      }),
      http.post("*/api/sessions/refresh", () => {
        refreshes++;
        return noContent();
      }),
    );
    expect((await api.GET("/api/me")).response.status).toBe(200);
    expect(refreshes).toBe(0);
  });

  describe("where the browser blocks localStorage", () => {
    beforeEach(() => {
      const blocked = () => {
        throw new DOMException("Denied", "SecurityError");
      };
      const spies = [
        vi.spyOn(Storage.prototype, "getItem").mockImplementation(blocked),
        vi.spyOn(Storage.prototype, "setItem").mockImplementation(blocked),
      ];
      return () => spies.forEach((spy) => spy.mockRestore());
    });

    it("refreshes, and repeats once the write that was refused", async () => {
      const { calls } = expiredAccess({ refresh: noContent });
      expect((await api.DELETE("/api/sessions")).response.status).toBe(204);
      expect(calls).toEqual(["write", "refresh", "write"]);
    });

    it("still refreshes once for simultaneous requests of the tab, and again after the next expiry", async () => {
      const { calls, expire } = expiredAccess({ refresh: noContent });
      const results = await Promise.all([api.GET("/api/me"), api.GET("/api/me"), api.DELETE("/api/sessions")]);
      expect(results.map(({ response }) => response.ok)).toEqual([true, true, true]);
      expect(calls.filter((call) => call === "refresh")).toHaveLength(1);

      expire();
      expect((await api.GET("/api/me")).response.status).toBe(200);
      expect(calls.filter((call) => call === "refresh")).toHaveLength(2);
    });

    it("sends a write only once when the session is over", async () => {
      const { calls } = expiredAccess({ refresh: unauthorized });
      expect((await api.DELETE("/api/sessions")).response.status).toBe(401);
      expect(calls).toEqual(["write", "refresh"]);
    });
  });

  it("returns the 401 without repeating when the session is over", async () => {
    const { calls } = expiredAccess({ refresh: unauthorized });
    expect((await api.GET("/api/me")).response.status).toBe(401);
    expect(calls).toEqual(["me", "refresh"]);
  });

  it.each([
    ["500", () => new HttpResponse(null, { status: 500 })],
    ["403", () => new HttpResponse(null, { status: 403 })],
    ["network failure", () => HttpResponse.error()],
  ])("fails without an API answer when the refresh gets a %s", async (_name, refresh) => {
    expiredAccess({ refresh });
    await expect(api.GET("/api/me")).rejects.toThrow();
  });

  it("a refresh that never answers does not hold the sign-out", async () => {
    const limits: (number | undefined)[] = [];
    const timeout = vi.spyOn(AbortSignal, "timeout").mockImplementation((limit) => {
      limits.push(limit);
      const controller = new AbortController();
      if (limits.length === 1) setTimeout(() => controller.abort(new DOMException("", "TimeoutError")), 50);
      return controller.signal;
    });
    server.use(
      http.get("*/api/me", unauthorized),
      http.post("*/api/sessions/refresh", async () => {
        await delay("infinite");
        return noContent();
      }),
      http.post("*/api/sign-out", noContent),
    );
    const stuck = expect(api.GET("/api/me")).rejects.toThrow();
    await vi.waitFor(() => expect(limits).toEqual([10_000]));
    expect((await api.POST("/api/sign-out")).response.status).toBe(204);
    await stuck;
    expect(limits).toEqual([10_000, 15_000]);
    timeout.mockRestore();
  });

  it("a slow resend of a sign-up code does not hold a confirmation", async () => {
    let release = () => {};
    const slow = new Promise<void>((resolve) => (release = resolve));
    server.use(
      http.post("*/api/sign-ups/current/phone/codes", async () => {
        await slow;
        return HttpResponse.json({ data: { completed: false } });
      }),
      http.post("*/api/sign-ups/current/email/confirm", () => HttpResponse.json({ data: { completed: false } })),
    );
    const locked = vi.spyOn(navigator.locks, "request");
    const resend = api.POST("/api/sign-ups/current/{channel}/codes", { params: { path: { channel: "phone" } } });
    const confirm = await api.POST("/api/sign-ups/current/{channel}/confirm", {
      params: { path: { channel: "email" } },
      body: { code: "123456" },
    });
    expect(confirm.response.status).toBe(200);
    expect(locked).toHaveBeenCalledTimes(1);
    release();
    expect((await resend).response.status).toBe(200);
    locked.mockRestore();
  });

  it("never refreshes on a wrong password", async () => {
    const { calls } = expiredAccess({ refresh: noContent });
    server.use(http.post("*/api/sign-in", unauthorized));
    const { response } = await api.POST("/api/sign-in", { body: { email: "a@exemplo.com", password: "x" } });
    expect(response.status).toBe(401);
    expect(calls).toEqual([]);
  });

  it("stores only the time of the last refresh in the browser", async () => {
    expiredAccess({ refresh: noContent });
    await api.GET("/api/me");
    expect(Object.keys(localStorage)).toEqual(["session-refreshed-at"]);
    expect(localStorage.getItem("session-refreshed-at")).toMatch(/^\d{13}$/);
    expect(sessionStorage).toHaveLength(0);
  });
});

it("ApiError carries Retry-After and the error detail", () => {
  const error = { code: "rate_limited", message: "Aguarde", field: null };
  const limited = new ApiError(new Response(null, { status: 429, headers: { "Retry-After": "61" } }), { error });
  expect(limited).toMatchObject({ status: 429, retryAfter: 61, detail: error });
  expect(new ApiError(new Response(null, { status: 500 }))).toMatchObject({ status: 500, retryAfter: undefined });
});

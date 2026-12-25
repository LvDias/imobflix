import { act, renderHook } from "@testing-library/react";
import { expect, it } from "vitest";
import { useRequestedSheet } from "./use-requested-sheet";

it("does not let the end of an earlier sheet close the one opened after it", () => {
  const { result } = renderHook(() => useRequestedSheet<string>());
  act(() => result.current.show("primeira"));
  const first = result.current;
  act(() => first.onOpenChange(false));
  act(() => result.current.show("segunda"));
  act(() => {
    first.onOpenChange(false);
    first.clear();
  });
  expect(result.current).toMatchObject({ turn: 2, open: true, request: "segunda" });
  act(() => result.current.clear());
  expect(result.current).toMatchObject({ open: false, request: undefined });
});

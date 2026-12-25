import type { Query } from "@tanstack/react-query";

// Takes the last good answer out of a reading that the API forbids, also with a page showing it: hidden behind the refusal,
// it would come back when the next try fails for another reason.
export function forgetRefusedData(query: Query, error: Error) {
  if (query.state.data === undefined) return;
  query.setState({
    data: undefined,
    dataUpdatedAt: 0,
    error,
    errorUpdatedAt: Date.now(),
    status: "error",
    fetchStatus: "idle",
  });
}

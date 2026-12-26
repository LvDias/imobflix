import { api, ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

export type AnswerEvent = components["schemas"]["AnswerEventDto"];

// One JSON object in each line, and a chunk may bring half of one.
async function* readLines(body: ReadableStream<Uint8Array>) {
  const reader = body.getReader();
  const decoder = new TextDecoder();
  let rest = "";
  try {
    for (;;) {
      const { done, value } = await reader.read();
      const lines = (rest + decoder.decode(value, { stream: !done })).split("\n");
      rest = done ? "" : (lines.pop() ?? "");
      for (const line of lines) if (line.trim()) yield JSON.parse(line) as AnswerEvent;
      if (done) return;
    }
  } finally {
    reader.cancel().catch(() => {});
  }
}

// Aborting the signal closes the response, and that is what stops the answer on the server.
// The same `actionId` again gets the answer of the first time, and never a second one.
export async function* ask(actionId: string, question: string, conversationId: string | null, signal: AbortSignal) {
  const { data, error, response } = await api.POST("/api/assistant/messages", {
    body: { action_id: actionId, question, conversation_id: conversationId ?? undefined },
    parseAs: "stream",
    signal,
  });
  if (!data) throw new ApiError(response, error);
  yield* readLines(data);
}

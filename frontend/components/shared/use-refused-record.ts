import { useQueryClient, type QueryKey, type UseQueryResult } from "@tanstack/react-query";
import { useEffect, useEffectEvent, useLayoutEffect, useRef, useState } from "react";
import { toast } from "sonner";
import { lastingNotice } from "@/components/shared/lasting-notice";
import { shownTitle } from "@/components/shared/shown-element";
import { useUnsavedText } from "@/components/shared/use-unsaved-text";
import { ApiError } from "@/lib/api/client";
import { dropLeftBehind } from "./drop-left-behind";
import { lossOf, onSheetRefused, onTextLossSaid, textLossWasSaid } from "./text-loss";

// The API does not give this record to this person any more, so the page may not keep showing what it read before.
// New terms are only a question: after the answer the same page goes on. Without the code of the API, somebody else on the
// way answered, and that says nothing about the record.
export function refusalOf(error: unknown) {
  if (!(error instanceof ApiError)) return;
  if (error.status === 404 && error.detail?.code === "not_found") return "gone";
  if (error.status === 403 && error.detail?.code === "forbidden") return "forbidden";
}

// Reading again after a refusal starts from nothing. The page keeps the refusal, and nothing else, until the next answer.
export function useRefusal(id: string, { error, isPending }: Pick<UseQueryResult, "error" | "isPending">) {
  const [last, setLast] = useState<{ id: string; refusal: ReturnType<typeof refusalOf> }>({ id, refusal: undefined });
  const isReading = isPending && last.id === id;
  const refusal = refusalOf(error) ?? (isReading ? last.refusal : undefined);
  if (last.id !== id || last.refusal !== refusal) setLast({ id, refusal });
  return refusal;
}

// For the page of a record, which stops showing it when it is `erased`. The readings of the pages left behind go too, once,
// and each of those pages says on the way back that it lost what was typed. Its sheets say of which page they are
// (SheetPage), by the id of the record.
export function useErasedRecord(
  queryKey: string[],
  isShown: boolean,
  erased: ReturnType<typeof refusalOf> | "anonymized",
  // Why it left, when the person may know.
  reason?: string,
  // Still finding out why: what is said waits for it.
  isAskingWhy = false,
) {
  const queryClient = useQueryClient();
  const hasUnsavedText = useUnsavedText();
  const wasEverShown = useRef(false);
  const wasShown = useRef(false);
  const isCleaned = useRef(false);
  const loss = useRef<string>(undefined);
  const toSay = useRef<{ lostNow?: string }>(undefined);
  const feature = queryKey[0];
  const id = queryKey.at(-1);
  const isOfRecord = (key: QueryKey) => queryKey.every((part, index) => key[index] === part);

  const lookForText = useEffectEvent(() => {
    // The other readings of the record go on answering after its sheets went away with it.
    if (!isShown) return;
    // Only of the sheets of this page: not the draft of the assistant, nor a sheet of the page that comes after it.
    // One that is sending has its own notice of what came of it.
    const sheet = `[data-slot=form-sheet-footer][data-page="${id}"][data-dirty]:not([data-pending])`;
    const typed = new Set(document.querySelectorAll(sheet));
    // Something else may hold the browser, such as photos on their way: it only counts with nothing typed.
    const isHeld = hasUnsavedText({ ignoresSending: true, into: typed });
    loss.current = lossOf([...typed], isHeld && typed.size === 0);
  });

  const hear = useEffectEvent((key: QueryKey) => {
    if (isOfRecord(key)) lookForText();
  });

  // A page left behind may come back without its record: what it held is asked before it is hidden.
  useLayoutEffect(() => () => lookForText(), []);

  // Before the effects of the sheets, which say it, and only with the page on the screen.
  useLayoutEffect(
    () =>
      onTextLossSaid(() => {
        loss.current = undefined;
      }),
    [],
  );

  // The answer is heard before the page draws it, while the sheets are still there.
  useEffect(
    () =>
      queryClient.getQueryCache().subscribe(({ query, type }) => {
        if (type === "updated") hear(query.queryKey);
      }),
    [queryClient],
  );

  // The answer that takes the record away may have come first, with the page still to draw it.
  useEffect(() => onSheetRefused(() => lookForText()), []);

  const sayWhatHappened = useEffectEvent(() => {
    if (!toSay.current || isAskingWhy) return;
    const { lostNow } = toSay.current;
    toSay.current = undefined;
    const said = [reason, lostNow].filter(Boolean).join(" ");
    if (said) toast.warning(said, lastingNotice);
  });

  const forgetReadings = useEffectEvent((why: NonNullable<typeof erased>) => {
    if (why !== "anonymized") {
      // A failure after the refusal would show the last good reading again.
      const query = queryClient.getQueryCache().find({ queryKey });
      if (query?.state.data !== undefined) query.setState({ data: undefined, dataUpdatedAt: 0 });
    }
    if (isCleaned.current) return;
    isCleaned.current = true;
    // A property that is gone says nothing about the others. An old link: nothing of the record was on this page. The
    // lists may still name it.
    if (why === "gone" && (feature === "properties" || !wasEverShown.current)) {
      void queryClient.invalidateQueries({
        queryKey: [feature],
        predicate: ({ queryKey: key }) => !isOfRecord(key),
      });
    } else dropLeftBehind(queryClient, [feature]);
  });

  useEffect(() => {
    if (isShown) {
      wasEverShown.current = true;
      wasShown.current = true;
      isCleaned.current = false;
      return;
    }
    const lostNow = wasShown.current ? loss.current : undefined;
    if (erased) forgetReadings(erased);
    if (!wasShown.current) return;
    wasShown.current = false;
    toSay.current = { lostNow };
    if (lostNow) textLossWasSaid();
    sayWhatHappened();
    if (!erased) return;
    // After the sheets that closed say where they leave the focus.
    const timer = setTimeout(() => shownTitle()?.focus());
    return () => clearTimeout(timer);
  }, [erased, isShown]);

  useEffect(() => {
    if (!isAskingWhy) sayWhatHappened();
  }, [isAskingWhy]);
}

import { toast } from "sonner";
import { maybeDone } from "@/components/shared/failure-text";
import { isUnconfirmed } from "@/components/shared/form-sheet";
import { dropDoubt, isStillInDoubt, sayDoubt } from "@/components/shared/lasting-notice";
import { ApiError } from "@/lib/api/client";

// For an action without a form. After a lost answer nobody knows whether it failed: saying so, of money, makes the person do it
// again elsewhere. The same when the next try is refused because the data changed. `key` is of the action on
// one record, and whoever calls drops the doubt when it works.
export function sayActionFailure(key: string, error: Error, text: string, what: string, next: string) {
  if (isUnconfirmed(error) || isStillInDoubt(error, key)) return sayDoubt(key, maybeDone(error, what, next));
  if (error instanceof ApiError && [404, 409].includes(error.status)) dropDoubt(key);
  return toast.error(text);
}

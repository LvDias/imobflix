import { ApiError } from "./client";

// A record that is not there takes the same readings away as one that was removed. It is still a refusal: nobody may say that
// it was removed, because it may only have left what this person sees.
export async function removing(request: Promise<unknown>, takeAway: () => void) {
  try {
    await request;
  } catch (error) {
    if (error instanceof ApiError && error.status === 404) takeAway();
    throw error;
  }
  takeAway();
}

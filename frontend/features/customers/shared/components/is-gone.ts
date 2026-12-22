import { ApiError } from "@/lib/api/client";

export const isGone = (error: unknown) => error instanceof ApiError && [404, 409].includes(error.status);

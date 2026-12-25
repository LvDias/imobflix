import { useCurrentUser } from "@/lib/session";

// Apart from the fields of the CPF and the RG: the menu asks this in every page, and would bring the forms with it.
const useCan = (permission: string) => useCurrentUser().data?.workspace?.permissions.includes(permission) ?? false;

export const useCanSeeDocuments = () => useCan("customer:document");
export const useCanManagePrivacy = () => useCan("customer:manage");

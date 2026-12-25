"use client";

import { useQueryClient } from "@tanstack/react-query";
import { useEffect } from "react";
import { useAccessWatch } from "@/components/shared/use-access-watch";
import { dropPeopleLeftBehind, forgetRefusedPeople, isOfPeople } from "../api/use-people";

const people = { isOfArea: isOfPeople, drop: dropPeopleLeftBehind };

export function PeopleWatch() {
  const queryClient = useQueryClient();
  useAccessWatch(people);
  useEffect(() => forgetRefusedPeople(queryClient), [queryClient]);
  return null;
}

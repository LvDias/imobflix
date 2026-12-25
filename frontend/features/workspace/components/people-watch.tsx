"use client";

import { useAccessWatch } from "@/components/shared/use-access-watch";
import { dropPeopleLeftBehind, isOfPeople } from "../api/use-people";

const people = { isOfArea: isOfPeople, drop: dropPeopleLeftBehind };

export function PeopleWatch() {
  useAccessWatch(people);
  return null;
}

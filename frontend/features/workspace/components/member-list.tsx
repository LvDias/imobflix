import type { AccountKind } from "@/components/shared/account-kind";
import { Badge } from "@/components/ui/badge";
import { Card } from "@/components/ui/card";
import { Table, TableBody, TableCaption, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import type { Member } from "../api/use-people";
import { ManageMemberSheet } from "./manage-member-sheet";
import { roles } from "./roles";

export function MemberList({
  members,
  caption,
  canManage,
  kind,
  isOwner,
  canRemoveFromAgency,
  headingRef,
}: {
  members: Member[];
  caption: string;
  canManage: boolean;
  kind: AccountKind;
  isOwner: boolean;
  canRemoveFromAgency: boolean;
  headingRef: React.RefObject<HTMLHeadingElement | null>;
}) {
  const manage = (member: Member) =>
    canManage &&
    !member.is_current_user &&
    member.role !== "owner" && (
      <ManageMemberSheet
        member={member}
        kind={kind}
        isOwner={isOwner}
        canRemoveFromAgency={canRemoveFromAgency}
        listHeadingRef={headingRef}
      />
    );

  return (
    <>
      <Card className="hidden py-0 md:block">
        <Table>
          <TableCaption className="sr-only">{caption}</TableCaption>
          <TableHeader>
            <TableRow>
              <TableHead>Nome</TableHead>
              {canManage && <TableHead>E-mail</TableHead>}
              <TableHead>Papel</TableHead>
              {canManage && (
                <TableHead>
                  <span className="sr-only">Ações</span>
                </TableHead>
              )}
            </TableRow>
          </TableHeader>
          <TableBody>
            {members.map((member) => (
              <TableRow key={member.id} className="h-13">
                <TableCell className="whitespace-normal wrap-anywhere">
                  <Name member={member} />
                </TableCell>
                {canManage && <TableCell className="break-all whitespace-normal">{member.email}</TableCell>}
                <TableCell>
                  <Badge variant="secondary">{roles[member.role].label}</Badge>
                </TableCell>
                {canManage && <TableCell className="text-right">{manage(member)}</TableCell>}
              </TableRow>
            ))}
          </TableBody>
        </Table>
      </Card>

      <ul className="flex flex-col gap-3 md:hidden">
        {members.map((member) => (
          <li key={member.id}>
            <Card className="gap-2 p-4">
              <div className="flex items-start justify-between gap-2 large-text:flex-wrap">
                <p className="wrap-anywhere">
                  <Name member={member} />
                </p>
                <Badge variant="secondary">{roles[member.role].label}</Badge>
              </div>
              {canManage && (
                <div className="flex items-center justify-between gap-2 large-text:flex-wrap">
                  <p className="min-w-0 text-sm break-all text-muted-foreground">{member.email}</p>
                  {manage(member)}
                </div>
              )}
            </Card>
          </li>
        ))}
      </ul>
    </>
  );
}

function Name({ member }: { member: Member }) {
  return (
    <>
      <span className="font-semibold">{member.name}</span>
      {member.is_current_user && <span className="text-sm text-muted-foreground"> · Você</span>}
    </>
  );
}

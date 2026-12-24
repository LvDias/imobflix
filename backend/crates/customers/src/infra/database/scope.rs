use sqlx::{Postgres, QueryBuilder};
use uuid::Uuid;

use crate::application::scope::Scope;

pub fn sees_contact(contact: &str, member: u8) -> String {
    format!(
        "({contact}.transferred_at IS NULL AND (${member}::uuid IS NULL \
         OR {contact}.owner_member_id = ${member} OR {contact}.assignee_member_id = ${member}))"
    )
}

pub fn sees_deal(deal: &str, user: u8) -> String {
    format!(
        "({deal}.transferred_at IS NULL AND (${user}::uuid IS NULL \
         OR EXISTS (SELECT 1 FROM customers.deal_assignees mine \
         WHERE mine.workspace_id = {deal}.workspace_id AND mine.deal_id = {deal}.id \
         AND mine.user_id = ${user})))"
    )
}

pub fn sees_deal_of(record: &str, user: u8) -> String {
    let sees = sees_deal("seen", user);
    format!(
        "({record}.deal_id IS NULL OR EXISTS (SELECT 1 FROM customers.deals seen \
         WHERE seen.workspace_id = {record}.workspace_id AND seen.id = {record}.deal_id AND {sees}))"
    )
}

/// A customer who left with a broker is still named in a closed deal, to who sees every customer.
/// `closed` is an expression that says whether the deal is.
pub fn names_who_left(closed: &str, scope: Scope) -> String {
    if scope.only_member().is_none() {
        format!("({closed})")
    } else {
        "false".into()
    }
}

pub fn shown_name(contact: &str, closed: &str, scope: Scope) -> String {
    let is_named = names_who_left(closed, scope);
    format!(
        "CASE WHEN {contact}.transferred_at IS NULL OR {is_named} THEN {contact}.name \
         ELSE 'Cliente que saiu da imobiliária' END"
    )
}

pub fn push_assigned_to(query: &mut QueryBuilder<Postgres>, user_id: Uuid) {
    query
        .push(
            " AND EXISTS (SELECT 1 FROM customers.deal_assignees a \
             WHERE a.workspace_id = d.workspace_id AND a.deal_id = d.id AND a.user_id = ",
        )
        .push_bind(user_id)
        .push(")");
}

pub fn push_sees_deal(query: &mut QueryBuilder<Postgres>, scope: Scope) {
    query.push(" AND d.transferred_at IS NULL");
    if let Some(user_id) = scope.only_user() {
        push_assigned_to(query, user_id);
    }
}

pub fn push_sees_target(query: &mut QueryBuilder<Postgres>, scope: Scope) {
    query.push(
        " AND (CASE WHEN t.deal_id IS NULL \
         THEN EXISTS (SELECT 1 FROM customers.contacts c WHERE c.workspace_id = t.workspace_id \
              AND c.id = t.contact_id AND c.deleted_at IS NULL AND c.transferred_at IS NULL",
    );
    if let Some(member_id) = scope.only_member() {
        query
            .push(" AND (c.owner_member_id = ")
            .push_bind(member_id)
            .push(" OR c.assignee_member_id = ")
            .push_bind(member_id)
            .push(")");
    }
    query.push(
        ") ELSE EXISTS (SELECT 1 FROM customers.deals d WHERE d.workspace_id = t.workspace_id \
         AND d.id = t.deal_id AND d.deleted_at IS NULL",
    );
    push_sees_deal(query, scope);
    query.push(") END)");
}

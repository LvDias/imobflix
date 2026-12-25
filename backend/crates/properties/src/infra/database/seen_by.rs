/// The condition on `table` of a `SeenBy`, whose reach and member are `${first}` and the next one.
/// `scope` has the same rule for one property, and a test compares the two. One that left with its broker is
/// never read, and one that waits to leave is read only by who manages the agency.
pub fn seen(table: &str, first: usize) -> String {
    let member = first + 1;
    format!(
        "{table}.transferred_at IS NULL AND CASE ${first}::text \
         WHEN 'account' THEN {table}.belongs_to IS NULL \
         WHEN 'registered' THEN {table}.belongs_to IS NULL \
         AND {table}.registered_by_member_id = ${member}::uuid \
         WHEN 'agency' THEN {table}.belongs_to IS NOT NULL \
         WHEN 'team' THEN {table}.belongs_to = 'agency' AND {table}.anonymized_at IS NULL \
         OR {table}.captor_member_id = ${member}::uuid AND {table}.leaving_since IS NULL \
         WHEN 'captor' THEN {table}.captor_member_id = ${member}::uuid AND {table}.leaving_since IS NULL \
         ELSE FALSE END"
    )
}

macro_rules! bind_seen {
    ($query:expr, $seen:expr) => {
        $query.bind($seen.reach.as_str()).bind($seen.member_id)
    };
}
pub(super) use bind_seen;

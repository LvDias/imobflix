REVOKE ALL ON ALL TABLES IN SCHEMA kernel, audit, auth, billing, customers, finance, assistant, dashboards, properties, sites, catalogue FROM imobflix_app;
REVOKE ALL ON SCHEMA kernel, audit, auth, billing, customers, finance, assistant, dashboards, properties, sites, catalogue FROM imobflix_app;

GRANT USAGE ON SCHEMA kernel, audit, auth, billing, customers, finance, assistant, dashboards, properties, sites, catalogue TO imobflix_app;

GRANT SELECT, INSERT, UPDATE (processed_at, attempts, next_attempt_at, last_error, failed_at)
    ON kernel.outbox TO imobflix_app;

GRANT SELECT, INSERT ON audit.records TO imobflix_app;

GRANT SELECT, INSERT, UPDATE (name, cards, version, updated_at), DELETE ON dashboards.dashboards TO imobflix_app;

GRANT SELECT, INSERT, UPDATE (hold_days, access_epoch) ON auth.workspaces TO imobflix_app;
GRANT SELECT, INSERT ON auth.rule_acceptances TO imobflix_app;
GRANT SELECT, INSERT ON auth.terms_acceptances, auth.terms_notices TO imobflix_app;
GRANT SELECT, INSERT, UPDATE (next_attempt_at, sent_at) ON auth.terms_emails TO imobflix_app;
GRANT SELECT, INSERT, UPDATE (is_on, day, email_id, attempts, next_attempt_at, done_at) ON auth.morning_emails TO imobflix_app;
GRANT SELECT, INSERT, UPDATE (status, attempts, started_at, expires_at, left_out) ON auth.account_exports TO imobflix_app;
GRANT SELECT, INSERT, UPDATE ON
    auth.users,
    auth.members,
    auth.verification_codes,
    auth.invitations,
    auth.recovery_codes,
    auth.broker_profiles
    TO imobflix_app;
GRANT SELECT, INSERT, UPDATE, DELETE ON
    auth.rate_limits,
    auth.sessions,
    auth.refresh_tokens,
    auth.two_factors,
    auth.password_recoveries,
    auth.recovery_links,
    auth.contact_changes,
    auth.previous_emails,
    auth.notices
    TO imobflix_app;

GRANT SELECT, INSERT, UPDATE (told), DELETE ON auth.push_devices TO imobflix_app;
GRANT SELECT, INSERT, DELETE ON auth.person_events TO imobflix_app;

GRANT SELECT ON auth.platform_members TO imobflix_app;
GRANT SELECT, INSERT ON auth.platform_entries, auth.creci_check_events, auth.creci_case_views TO imobflix_app;
GRANT SELECT, INSERT, UPDATE ON auth.creci_checks TO imobflix_app;

GRANT SELECT ON billing.plans TO imobflix_app;
GRANT SELECT, INSERT ON billing.subscriptions, billing.usage_records TO imobflix_app;

GRANT SELECT, INSERT, UPDATE ON
    customers.contacts,
    customers.stages,
    customers.deals,
    customers.leads,
    customers.activities,
    customers.follow_ups,
    customers.labels,
    customers.contract_templates,
    customers.deal_checklist_items,
    customers.contact_documents,
    customers.lead_forms,
    customers.lead_submissions,
    customers.site_lead_notices
    TO imobflix_app;
GRANT SELECT, INSERT ON customers.lead_form_consents TO imobflix_app;
GRANT SELECT, INSERT, UPDATE (ended_at, ended_by_member_id) ON customers.hold_facts TO imobflix_app;
GRANT SELECT, INSERT, UPDATE (contact_id, reason, status, answered_at, answered_by_member_id)
    ON customers.ownership_requests TO imobflix_app;
GRANT SELECT, INSERT, DELETE, UPDATE (contact_id, previous_value, fields, occurred_at, seen_at, emailed_on)
    ON customers.owner_notices TO imobflix_app;
GRANT SELECT, INSERT, UPDATE (contact_id, reason, status, contest_until, contested_at, contested_by_member_id, contest_reason,
    attach_until, term_told_at, attachment_key, attachment_sha256, attached_at, attached_by_member_id,
    retained_until, closed_at, cancelled_by_member_id, question_since, question_told_on, items_since, items_told_on,
    closing_refused_at, closing_refused_by_member_id, departed_at, agreed_at)
    ON customers.erasure_requests TO imobflix_app;
GRANT SELECT, INSERT, DELETE, UPDATE (contact_id, referrer_id, note, invalidated_at, invalid_reason, has_other_author, version)
    ON customers.referrals TO imobflix_app;
GRANT SELECT, INSERT, DELETE, UPDATE (contact_id, purpose, state, city, districts, categories, bedrooms_from, price_from_cents,
    price_to_cents, has_other_author, updated_at, version) ON customers.property_searches TO imobflix_app;
GRANT SELECT ON customers.erased_accounts TO imobflix_app;
GRANT SELECT, INSERT, DELETE ON customers.confirmed_erasures TO imobflix_app;
GRANT SELECT, INSERT, UPDATE (confirmed_at, confirmed_by_member_id) ON customers.erasure_closings TO imobflix_app;
GRANT SELECT, INSERT, UPDATE (attempts, next_attempt_at, sent_at) ON customers.erasure_request_emails TO imobflix_app;
GRANT SELECT, INSERT, UPDATE, DELETE ON customers.owner_notice_emails TO imobflix_app;
GRANT SELECT, INSERT, DELETE ON
    customers.closing_owners,
    customers.deal_parties,
    customers.deal_assignees,
    customers.contact_labels,
    customers.deal_labels
    TO imobflix_app;
GRANT SELECT, INSERT, UPDATE, DELETE ON customers.contact_data_facts TO imobflix_app;
GRANT SELECT, INSERT ON customers.departures, customers.departure_contacts, customers.departure_fields,
    customers.departure_files, customers.departure_deals TO imobflix_app;
GRANT UPDATE (told_at, tell_attempts, next_tell_at) ON customers.departures TO imobflix_app;
GRANT UPDATE (left_at, original_erased_at, document_hash, items_told_on) ON customers.departure_contacts TO imobflix_app;
GRANT UPDATE (status, ended_as, ended_at) ON customers.departure_deals TO imobflix_app;
GRANT SELECT, INSERT ON customers.departure_settlements, customers.departure_commissions,
    customers.departure_contests TO imobflix_app;
GRANT UPDATE (answer, answered_at) ON customers.departure_commissions TO imobflix_app;
GRANT UPDATE (reason, answer, answered_at, answered_by_member_id) ON customers.departure_contests TO imobflix_app;
GRANT SELECT, INSERT, UPDATE (customer_name, note, answer, answered_at, contest_reason, copy_erased_at, told_at,
    tell_attempts, next_tell_at, waits_for_hold, answer_until, answer_at_most) ON customers.departure_requests TO imobflix_app;
GRANT SELECT, INSERT, UPDATE (customer_name, note, told_on, answer, answered_at, answered_by_member_id, answered_by_user_id,
    refuse_reason, waits_for_copy) ON customers.broker_requests TO imobflix_app;
GRANT DELETE ON customers.departure_fields, customers.departure_files TO imobflix_app;
GRANT SELECT, INSERT ON customers.departure_follow_ups TO imobflix_app;
GRANT SELECT, INSERT, DELETE ON customers.departure_referrals TO imobflix_app;
GRANT SELECT, INSERT, UPDATE (content, arrived_at, erased_at, told_days, refused_since, warned_on,
    documents_erased_on, erased_blocks) ON customers.departure_packages TO imobflix_app;
GRANT SELECT, INSERT, UPDATE (attempts, next_attempt_at, sent_at, provider_worked)
    ON customers.departure_wait_emails TO imobflix_app;
GRANT SELECT, INSERT, DELETE ON customers.departure_package_files, customers.departure_package_fields,
    customers.departure_package_deals TO imobflix_app;
GRANT UPDATE (content, arrived_as) ON customers.departure_package_deals TO imobflix_app;
GRANT UPDATE (package_id) ON customers.departure_package_files TO imobflix_app;
GRANT SELECT, INSERT, UPDATE (ended_at) ON customers.departure_losses TO imobflix_app;
GRANT SELECT, INSERT, UPDATE (contact_id, repeated_document_of, missing_files, told_at, reviewed_at) ON customers.arrivals TO imobflix_app;

GRANT SELECT, INSERT, UPDATE ON
    finance.books,
    finance.categories,
    finance.subcategories,
    finance.accounts,
    finance.account_balances,
    finance.account_moves,
    finance.cards,
    finance.commissions,
    finance.entries,
    finance.invoice_payments,
    finance.invoice_moves,
    finance.opening_balances,
    finance.recurring_charges,
    finance.rental_fees,
    finance.charge_payments,
    finance.charge_emails,
    finance.card_debts,
    finance.loans,
    finance.loan_payments,
    finance.assets,
    finance.budgets,
    finance.reserve_goals,
    finance.transfers
    TO imobflix_app;
GRANT SELECT, INSERT, DELETE ON
    finance.book_access,
    finance.budget_amounts,
    finance.statement_imports,
    finance.imported_lines
    TO imobflix_app;
GRANT SELECT, INSERT, UPDATE (undone_at) ON finance.confirmed_imports TO imobflix_app;
GRANT DELETE ON finance.charge_emails TO imobflix_app;
GRANT SELECT, INSERT ON
    finance.card_previous_days,
    finance.confirmed_import_entries,
    finance.actions
    TO imobflix_app;

GRANT SELECT, INSERT ON assistant.account_choices, assistant.person_acceptances,
    assistant.personal_book_choices, assistant.messages, assistant.conversation_records,
    assistant.spend_warnings TO imobflix_app;
GRANT UPDATE (read_at) ON assistant.conversation_records TO imobflix_app;
GRANT SELECT, INSERT, UPDATE (last_message_at), DELETE ON assistant.conversations TO imobflix_app;
GRANT SELECT, INSERT, UPDATE (charged_micros, input_tokens, cache_write_tokens, cache_read_tokens,
    output_tokens, settled_at, user_id) ON assistant.model_calls TO imobflix_app;
GRANT SELECT, INSERT, UPDATE ON
    properties.code_counters,
    properties.photo_logos,
    properties.properties,
    properties.side_requests
    TO imobflix_app;
GRANT SELECT, INSERT ON
    properties.price_changes,
    properties.history
    TO imobflix_app;
GRANT SELECT, INSERT, UPDATE, DELETE ON properties.photos, properties.authorizations, properties.referrals TO imobflix_app;
-- Why a referral changed goes with who it was about, and a merge changes the id.
GRANT UPDATE (referral_reason, referrer_ids) ON properties.history TO imobflix_app;
GRANT SELECT, INSERT, DELETE ON
    properties.owners,
    properties.documents,
    properties.development_files,
    properties.authorization_signers,
    properties.authorization_events
    TO imobflix_app;
GRANT SELECT, INSERT, UPDATE, DELETE ON properties.rentals TO imobflix_app;
GRANT SELECT, INSERT, DELETE ON properties.rental_parties, properties.rental_files TO imobflix_app;
-- Two records of one landlord that become one add their percentages.
GRANT UPDATE (share) ON properties.rental_parties TO imobflix_app;
GRANT SELECT, INSERT, UPDATE (undone_at) ON properties.rental_adjustments TO imobflix_app;
GRANT SELECT, INSERT ON properties.rental_events TO imobflix_app;
GRANT SELECT, INSERT, UPDATE, DELETE ON
    properties.developers,
    properties.price_lists,
    properties.price_list_prices
    TO imobflix_app;
GRANT SELECT, INSERT, UPDATE (left_at, original_erased_at) ON properties.departure_properties TO imobflix_app;
GRANT SELECT, INSERT, UPDATE (content, arrived_at, arrived_as, erased_at) ON properties.departure_packages TO imobflix_app;
GRANT SELECT, INSERT, DELETE ON
    properties.departure_package_people,
    properties.departure_package_rentals
    TO imobflix_app;
GRANT SELECT, INSERT, UPDATE (arrived_at, details, storage_key, sha256, size_bytes), DELETE
    ON properties.departure_package_files TO imobflix_app;
GRANT SELECT, INSERT, UPDATE (reviewed_at, missing_files) ON properties.arrivals TO imobflix_app;
GRANT SELECT, INSERT, UPDATE (ended_at) ON properties.departure_losses TO imobflix_app;
GRANT SELECT, INSERT, UPDATE ON properties.developments, properties.floor_plans TO imobflix_app;
GRANT SELECT, INSERT ON properties.price_list_changes, properties.development_history TO imobflix_app;
GRANT SELECT, INSERT, UPDATE ON properties.units, properties.unit_reservations TO imobflix_app;
GRANT SELECT, INSERT ON properties.unit_history TO imobflix_app;
GRANT SELECT, INSERT, UPDATE ON properties.rental_controls TO imobflix_app;
GRANT SELECT, INSERT ON properties.rental_earlier_amounts TO imobflix_app;
-- A DELETE only for a rental registered by mistake: they do not go with it by themselves.
GRANT SELECT, INSERT, UPDATE, DELETE ON properties.rental_months TO imobflix_app;
GRANT SELECT, INSERT, DELETE, UPDATE (removed_at, removed_by_member_id, contact_id) ON properties.rental_month_records TO imobflix_app;
GRANT SELECT, INSERT, DELETE ON properties.rental_month_events TO imobflix_app;
-- A DELETE when the data of the property is erased, also with them off.
GRANT SELECT, INSERT, UPDATE, DELETE ON properties.ad_texts TO imobflix_app;
-- Also with the site off: each change of a property refreshes its copy.
GRANT SELECT, INSERT, UPDATE, DELETE ON properties.site_listings, properties.site_listing_photos TO imobflix_app;
-- `held_at` is written only by a script of docs/ops, and `restored_from` too: the API only empties it.
GRANT SELECT, DELETE,
    INSERT (id, workspace_id, property_id, audience, partners_authorization_id, partners_file_key, partners_confirmed_at,
        partners_confirmed_by_member_id, offered_at, offered_by_member_id, version),
    UPDATE (audience, partners_authorization_id, partners_file_key, partners_confirmed_at,
        partners_confirmed_by_member_id, restored_from, version)
    ON properties.catalogue_offers TO imobflix_app;
GRANT SELECT, INSERT, DELETE ON properties.catalogue_audiences, properties.catalogue_offer_photos TO imobflix_app;
GRANT SELECT, INSERT, UPDATE (epoch, epoch_cause) ON properties.catalogue_accesses TO imobflix_app;
GRANT SELECT, INSERT, UPDATE ON sites.sites TO imobflix_app;
GRANT SELECT, INSERT, UPDATE (is_current) ON sites.addresses TO imobflix_app;
GRANT SELECT, INSERT, UPDATE, DELETE ON sites.templates TO imobflix_app;
-- Written only by who erases an account.
GRANT SELECT ON sites.retired_addresses TO imobflix_app;
GRANT SELECT, INSERT, UPDATE (partner_whatsapp, rules_version, rules_accepted_at, rules_accepted_by_member_id, version)
    ON catalogue.participants TO imobflix_app;
-- What was asked, by whom and to whom never changes: an answer to one account would become one to another.
GRANT SELECT, INSERT, UPDATE (status, asker_whatsapp, answered_at, answered_by_member_id, owner_agreed_version,
    released_until, ended_at, end_cause, captor_seen_at, asker_seen_at, version) ON catalogue.address_requests TO imobflix_app;
GRANT SELECT, INSERT ON catalogue.address_openings TO imobflix_app;
GRANT SELECT, INSERT, DELETE ON catalogue.readings, catalogue.showings TO imobflix_app;
GRANT SELECT, INSERT, UPDATE (pages, shown, opened), DELETE ON catalogue.daily_totals TO imobflix_app;
-- Written only by a script of docs/ops, as the suspension of an account.
GRANT SELECT ON catalogue.blocks TO imobflix_app;

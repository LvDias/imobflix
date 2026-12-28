use time::Duration;

use crate::enterprise::value_objects::{AccountLimits, RateLimit};

#[derive(Debug, Clone)]
pub struct AuthLimits {
    pub code_interval_per_address: RateLimit,
    pub codes_per_address: RateLimit,
    pub codes_per_ip: RateLimit,
    pub sign_ups_per_ip: RateLimit,
    pub failed_sign_ins_per_email_and_ip: RateLimit,
    pub failed_sign_ins_per_email: RateLimit,
    pub failed_sign_ins_per_ip: RateLimit,
    pub wrong_second_factors_per_user: RateLimit,
    pub wrong_second_factors_per_user_per_day: RateLimit,
    pub second_step_notices_per_user: RateLimit,
    pub reveals_per_user: RateLimit,
    pub data_copies_per_user: RateLimit,
    pub data_copy_images_within: Duration,
    pub account_exports_per_account: RateLimit,
    pub recovery_emails_per_email: RateLimit,
    pub recovery_requests_per_ip: RateLimit,
    pub refused_documents_per_user: RateLimit,
    pub accounts: AccountLimits,
    pub invitation_emails_per_workspace: RateLimit,
    pub invitation_emails_per_user: RateLimit,
    pub departures_per_user: RateLimit,
    pub removals_per_admin: RateLimit,
    pub creci_check_requests_per_user: RateLimit,
    pub cards_opened_per_team_user: RateLimit,
    pub creci_photos_per_team_user: RateLimit,
    pub creci_searches_per_team_user: RateLimit,
    pub creci_cases_per_team_user: RateLimit,
    pub creci_decisions_per_team_user: RateLimit,
    pub wrong_attempts_per_code: u16,
}

impl Default for AuthLimits {
    fn default() -> Self {
        let quarter_hour = Duration::minutes(15);
        Self {
            code_interval_per_address: RateLimit::rolling(
                "code_interval_per_address",
                1,
                Duration::MINUTE,
            ),
            codes_per_address: RateLimit::daily("codes_per_address", 5),
            codes_per_ip: RateLimit::daily("codes_per_ip", 30),
            sign_ups_per_ip: RateLimit::daily("sign_ups_per_ip", 10),
            failed_sign_ins_per_email_and_ip: RateLimit::rolling(
                "failed_sign_ins_per_email_and_ip",
                5,
                quarter_hour,
            ),
            failed_sign_ins_per_email: RateLimit::rolling(
                "failed_sign_ins_per_email",
                20,
                Duration::HOUR,
            ),
            failed_sign_ins_per_ip: RateLimit::rolling("failed_sign_ins_per_ip", 30, quarter_hour),
            wrong_second_factors_per_user: RateLimit::rolling(
                "wrong_second_factors_per_user",
                5,
                quarter_hour,
            ),
            wrong_second_factors_per_user_per_day: RateLimit::daily(
                "wrong_second_factors_per_user_per_day",
                20,
            ),
            second_step_notices_per_user: RateLimit::rolling(
                "second_step_notices_per_user",
                1,
                Duration::HOUR,
            ),
            reveals_per_user: RateLimit::rolling("reveals_per_user", 30, Duration::HOUR),
            data_copies_per_user: RateLimit::daily("data_copies_per_user", 3),
            data_copy_images_within: Duration::seconds(45),
            account_exports_per_account: RateLimit::daily("account_exports_per_account", 2),
            recovery_emails_per_email: RateLimit::rolling(
                "recovery_emails_per_email",
                3,
                Duration::HOUR,
            ),
            recovery_requests_per_ip: RateLimit::rolling(
                "recovery_requests_per_ip",
                10,
                Duration::HOUR,
            ),
            refused_documents_per_user: RateLimit::daily("refused_documents_per_user", 5),
            accounts: AccountLimits {
                agencies_per_day: RateLimit::daily("agencies_per_day", 3),
                agencies_in_total: 10,
            },
            invitation_emails_per_workspace: RateLimit::daily(
                "invitation_emails_per_workspace",
                20,
            ),
            invitation_emails_per_user: RateLimit::daily("invitation_emails_per_user", 40),
            departures_per_user: RateLimit::rolling("departures_per_user", 10, Duration::HOUR),
            removals_per_admin: RateLimit::daily("removals_per_admin", 10),
            creci_check_requests_per_user: RateLimit::daily("creci_check_requests_per_user", 5),
            cards_opened_per_team_user: RateLimit::rolling(
                "cards_opened_per_team_user",
                30,
                Duration::HOUR,
            ),
            creci_photos_per_team_user: RateLimit::rolling(
                "creci_photos_per_team_user",
                60,
                Duration::HOUR,
            ),
            creci_searches_per_team_user: RateLimit::rolling(
                "creci_searches_per_team_user",
                30,
                Duration::HOUR,
            ),
            creci_cases_per_team_user: RateLimit::rolling(
                "creci_cases_per_team_user",
                60,
                Duration::HOUR,
            ),
            creci_decisions_per_team_user: RateLimit::rolling(
                "creci_decisions_per_team_user",
                30,
                Duration::HOUR,
            ),
            wrong_attempts_per_code: 5,
        }
    }
}

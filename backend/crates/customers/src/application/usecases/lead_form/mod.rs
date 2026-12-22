pub mod dismiss_duplicate;
pub mod list;
pub mod list_consents;
pub mod open;
pub mod receive;
pub mod register;
pub mod replace_key;
pub mod update;

use crate::enterprise::value_objects::SiteAddress;
use shared_kernel::UseCaseError;

fn site_addresses(sites: &[String]) -> Result<Vec<SiteAddress>, UseCaseError> {
    sites.iter().map(|site| SiteAddress::parse(site)).collect()
}

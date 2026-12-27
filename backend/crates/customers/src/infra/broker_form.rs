use std::sync::Arc;

use crate::application::usecases::broker_form::get::GetBrokerFormUseCase;
use crate::application::usecases::broker_form::receive::ReceiveBrokerLeadUseCase;
use crate::application::usecases::broker_form::save::SaveBrokerFormUseCase;
use crate::application::usecases::broker_form::show::ShowBrokerFormUseCase;
use crate::context::CustomersContext;
use crate::enterprise::value_objects::SiteAddress;
use crate::infra::database::PostgresLeadFormRepository;
use crate::infra::http::receive_site_lead_use_case;

/// The form of the site that we host. It has no route here: `sites` has them all.
pub struct BrokerForm {
    pub show: ShowBrokerFormUseCase,
    pub receive: ReceiveBrokerLeadUseCase,
    pub get: GetBrokerFormUseCase,
    pub save: SaveBrokerFormUseCase,
}

/// `web_url` is where our pages are: a lead only comes from one of them.
pub fn broker_form(context: &CustomersContext, web_url: &str) -> BrokerForm {
    let forms = Arc::new(PostgresLeadFormRepository::new(context.pool.clone()));
    let members = context.members.clone();
    let site = SiteAddress::of_product(web_url);
    BrokerForm {
        show: ShowBrokerFormUseCase::new(forms.clone()),
        receive: ReceiveBrokerLeadUseCase::new(
            forms.clone(),
            members.clone(),
            receive_site_lead_use_case(context),
            site.clone(),
        ),
        get: GetBrokerFormUseCase::new(forms.clone()),
        save: SaveBrokerFormUseCase::new(forms, members, site),
    }
}

#[cfg(test)]
mod tests;

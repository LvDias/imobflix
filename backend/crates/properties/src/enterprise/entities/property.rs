use rust_decimal::Decimal;
use shared_kernel::UseCaseError;
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use crate::enterprise::value_objects::{
    AreaUnit, BelongsTo, Category, Field, Guarantee, OwnAddress, PriceKind, Purpose, Section,
    Status, TaxPeriod, text,
};

pub(super) const MAX_CENTS: i64 = 99_999_999_999;
const MAX_COUNT: i16 = 999;
const MAX_AREA: Decimal = Decimal::from_parts(1_000_000_000, 0, 0, false, 0);
const REFERENCE_POINTS: usize = 3;
/// Of a change that a rental does not allow.
pub const RENTAL_IN_FORCE: &str = "Este imóvel tem uma locação em vigor. Encerre a locação antes.";
/// For who may not know that there is money in a rental.
pub const NOT_REMOVED_NOW: &str = "Este imóvel não pode ser removido agora.";
const ANONYMIZED: &str =
    "Os dados deste imóvel foram apagados com os do proprietário. Ele não muda mais.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PropertyData {
    pub purpose: Purpose,
    pub category: Category,
    pub manual_title: Option<String>,
    pub sale_price_cents: Option<i64>,
    pub accepts_financing: Option<bool>,
    pub accepts_exchange: Option<bool>,
    pub rent_cents: Option<i64>,
    pub guarantees: Vec<Guarantee>,
    pub available_from: Option<Date>,
    pub condominium_fee_cents: Option<i64>,
    pub property_tax_cents: Option<i64>,
    pub property_tax_period: Option<TaxPeriod>,
    pub private_area: Option<Decimal>,
    pub total_area: Option<Decimal>,
    pub bedrooms: Option<i16>,
    pub suites: Option<i16>,
    pub bathrooms: Option<i16>,
    pub parking_spaces: Option<i16>,
    pub rooms: Option<i16>,
    pub floors: Option<i16>,
    pub floor: Option<i16>,
    pub built_in: Option<i16>,
    pub furnished: Option<bool>,
    pub private_bathroom: Option<bool>,
    pub condominium_name: Option<String>,
    pub state: String,
    pub city: String,
    pub district: String,
    pub zip_code: Option<String>,
    pub street: Option<String>,
    pub number: Option<String>,
    pub complement: Option<String>,
    pub block: Option<String>,
    pub unit: Option<String>,
    pub reference_points: Vec<String>,
    pub description: Option<String>,
    pub private_notes: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PriceChange {
    pub kind: PriceKind,
    pub from_cents: Option<i64>,
    pub to_cents: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Missing {
    Price,
    Area,
    Bedrooms,
    Address,
    Description,
}

fn invalid(field: &str, message: &str) -> UseCaseError {
    UseCaseError::validation(field, message)
}

fn within<T: PartialOrd>(
    field: &str,
    value: Option<T>,
    (min, max): (T, T),
    message: &str,
) -> Result<(), UseCaseError> {
    match value {
        Some(value) if value < min || value > max => Err(invalid(field, message)),
        _ => Ok(()),
    }
}

fn area(field: &str, value: Option<Decimal>, unit: AreaUnit) -> Result<(), UseCaseError> {
    let places = match unit {
        AreaUnit::SquareMeter => 2,
        AreaUnit::Hectare => 4,
    };
    match value {
        Some(value)
            if value <= Decimal::ZERO || value > MAX_AREA || value.normalize().scale() > places =>
        {
            Err(invalid(field, "Informe a área, como 82,5."))
        }
        _ => Ok(()),
    }
}

impl PropertyData {
    pub fn new(purpose: Purpose, category: Category, place: [String; 3]) -> Self {
        let [state, city, district] = place;
        Self {
            purpose,
            category,
            manual_title: None,
            sale_price_cents: None,
            accepts_financing: None,
            accepts_exchange: None,
            rent_cents: None,
            guarantees: Vec::new(),
            available_from: None,
            condominium_fee_cents: None,
            property_tax_cents: None,
            property_tax_period: None,
            private_area: None,
            total_area: None,
            bedrooms: None,
            suites: None,
            bathrooms: None,
            parking_spaces: None,
            rooms: None,
            floors: None,
            floor: None,
            built_in: None,
            furnished: None,
            private_bathroom: None,
            condominium_name: None,
            state,
            city,
            district,
            zip_code: None,
            street: None,
            number: None,
            complement: None,
            block: None,
            unit: None,
            reference_points: Vec::new(),
            description: None,
            private_notes: None,
        }
    }

    fn checked(mut self, today: Date) -> Result<Self, UseCaseError> {
        self.check_measures()?;
        let price = "Informe um valor maior que zero, até R$ 999.999.999,99.";
        within(
            "sale_price_cents",
            self.sale_price_cents,
            (1, MAX_CENTS),
            price,
        )?;
        within("rent_cents", self.rent_cents, (1, MAX_CENTS), price)?;
        let charge = "Informe um valor de zero até R$ 999.999.999,99.";
        let charges = (0, MAX_CENTS);
        within(
            "condominium_fee_cents",
            self.condominium_fee_cents,
            charges,
            charge,
        )?;
        within(
            "property_tax_cents",
            self.property_tax_cents,
            charges,
            charge,
        )?;
        if self.property_tax_cents.is_some() != self.property_tax_period.is_some() {
            return Err(invalid(
                "property_tax_period",
                "Informe o valor do IPTU e se ele é por mês ou por ano.",
            ));
        }
        within(
            "floor",
            self.floor,
            (-9, 200),
            "Informe um andar de -9 a 200.",
        )?;
        let latest = i16::try_from(today.year() + 10).unwrap_or(i16::MAX);
        within(
            "built_in",
            self.built_in,
            (1500, latest),
            "Informe o ano com 4 números.",
        )?;
        let year = self.available_from.map(Date::year);
        within(
            "available_from",
            year,
            (2000, 2100),
            "Informe uma data válida.",
        )?;
        for (index, guarantee) in self.guarantees.iter().enumerate() {
            if self.guarantees[..index].contains(guarantee) {
                return Err(invalid("guarantees", "Escolha cada garantia uma vez."));
            }
        }
        if self.reference_points.len() > REFERENCE_POINTS {
            return Err(invalid(
                "reference_points",
                "Informe até 3 pontos de referência.",
            ));
        }
        self.condominium_name = text::line("condominium_name", self.condominium_name, text::SHORT)?;
        self.state =
            text::state(Some(self.state))?.ok_or_else(|| invalid("state", "Escolha o estado."))?;
        self.city = text::required("city", self.city, text::SHORT, "Informe a cidade.")?;
        self.district =
            text::required("district", self.district, text::SHORT, "Informe o bairro.")?;
        self.zip_code = text::zip_code(self.zip_code)?;
        self.street = text::line("street", self.street, 200)?;
        self.number = text::line("number", self.number, text::NUMBER)?;
        self.complement = text::line("complement", self.complement, text::COMPLEMENT)?;
        self.block = text::line("block", self.block, text::BLOCK)?;
        self.unit = text::line("unit", self.unit, text::UNIT)?;
        self.reference_points = self
            .reference_points
            .into_iter()
            .map(|point| text::line("reference_points", Some(point), text::SHORT))
            .filter_map(Result::transpose)
            .collect::<Result<_, _>>()?;
        self.description = text::paragraph("description", self.description, 5_000)?;
        self.private_notes = text::paragraph("private_notes", self.private_notes, 2_000)?;
        let automatic_title = self.automatic_title();
        self.manual_title = text::line("title", self.manual_title, text::TITLE)?
            .filter(|title| *title != automatic_title);
        Ok(self)
    }

    /// The fields of the category, the areas and what is counted.
    pub(super) fn check_measures(&self) -> Result<(), UseCaseError> {
        if let Some(field) = self.unfit_fields().first() {
            return Err(invalid(
                field.as_str(),
                "Este campo não existe para esta finalidade ou categoria.",
            ));
        }
        area("private_area", self.private_area, AreaUnit::SquareMeter)?;
        area(
            "total_area",
            self.total_area,
            self.category.total_area_unit(),
        )?;
        for (field, count) in [
            ("bedrooms", self.bedrooms),
            ("suites", self.suites),
            ("bathrooms", self.bathrooms),
            ("parking_spaces", self.parking_spaces),
            ("rooms", self.rooms),
            ("floors", self.floors),
        ] {
            within(
                field,
                count,
                (0, MAX_COUNT),
                "Informe um número de 0 a 999.",
            )?;
        }
        if self
            .suites
            .is_some_and(|suites| suites > self.bedrooms.unwrap_or(suites))
        {
            return Err(invalid(
                "suites",
                "As suítes não podem passar do número de quartos.",
            ));
        }
        Ok(())
    }

    pub fn unfit_fields(&self) -> Vec<Field> {
        Field::ALL
            .iter()
            .copied()
            .filter(|field| !field.fits(self.purpose, self.category) && self.is_filled(*field))
            .collect()
    }

    fn is_filled(&self, field: Field) -> bool {
        match field {
            Field::SalePrice => self.sale_price_cents.is_some(),
            Field::AcceptsFinancing => self.accepts_financing.is_some(),
            Field::AcceptsExchange => self.accepts_exchange.is_some(),
            Field::Rent => self.rent_cents.is_some(),
            Field::Guarantees => !self.guarantees.is_empty(),
            Field::AvailableFrom => self.available_from.is_some(),
            Field::PrivateArea => self.private_area.is_some(),
            Field::Bedrooms => self.bedrooms.is_some(),
            Field::Suites => self.suites.is_some(),
            Field::Bathrooms => self.bathrooms.is_some(),
            Field::PrivateBathroom => self.private_bathroom.is_some(),
            Field::Rooms => self.rooms.is_some(),
            Field::Floors => self.floors.is_some(),
            Field::ParkingSpaces => self.parking_spaces.is_some(),
            Field::Floor => self.floor.is_some(),
            Field::BuiltIn => self.built_in.is_some(),
            Field::Furnished => self.furnished.is_some(),
            Field::CondominiumName => self.condominium_name.is_some(),
        }
    }

    fn holds_the_same(&self, field: Field, other: &Self) -> bool {
        let mut copy = self.clone();
        copy.take(field, other);
        copy == *self
    }

    fn clear(&mut self, field: Field) {
        match field {
            Field::SalePrice => self.sale_price_cents = None,
            Field::AcceptsFinancing => self.accepts_financing = None,
            Field::AcceptsExchange => self.accepts_exchange = None,
            Field::Rent => self.rent_cents = None,
            Field::Guarantees => self.guarantees.clear(),
            Field::AvailableFrom => self.available_from = None,
            Field::PrivateArea => self.private_area = None,
            Field::Bedrooms => self.bedrooms = None,
            Field::Suites => self.suites = None,
            Field::Bathrooms => self.bathrooms = None,
            Field::PrivateBathroom => self.private_bathroom = None,
            Field::Rooms => self.rooms = None,
            Field::Floors => self.floors = None,
            Field::ParkingSpaces => self.parking_spaces = None,
            Field::Floor => self.floor = None,
            Field::BuiltIn => self.built_in = None,
            Field::Furnished => self.furnished = None,
            Field::CondominiumName => self.condominium_name = None,
        }
    }

    fn take(&mut self, field: Field, other: &Self) {
        match field {
            Field::SalePrice => self.sale_price_cents = other.sale_price_cents,
            Field::AcceptsFinancing => self.accepts_financing = other.accepts_financing,
            Field::AcceptsExchange => self.accepts_exchange = other.accepts_exchange,
            Field::Rent => self.rent_cents = other.rent_cents,
            Field::Guarantees => self.guarantees = other.guarantees.clone(),
            Field::AvailableFrom => self.available_from = other.available_from,
            Field::PrivateArea => self.private_area = other.private_area,
            Field::Bedrooms => self.bedrooms = other.bedrooms,
            Field::Suites => self.suites = other.suites,
            Field::Bathrooms => self.bathrooms = other.bathrooms,
            Field::PrivateBathroom => self.private_bathroom = other.private_bathroom,
            Field::Rooms => self.rooms = other.rooms,
            Field::Floors => self.floors = other.floors,
            Field::ParkingSpaces => self.parking_spaces = other.parking_spaces,
            Field::Floor => self.floor = other.floor,
            Field::BuiltIn => self.built_in = other.built_in,
            Field::Furnished => self.furnished = other.furnished,
            Field::CondominiumName => self.condominium_name = other.condominium_name.clone(),
        }
    }

    pub fn automatic_title(&self) -> String {
        automatic_title(self.category, self.bedrooms, &self.district, &self.city)
    }

    pub fn title(&self) -> String {
        self.manual_title
            .clone()
            .unwrap_or_else(|| self.automatic_title())
    }

    pub fn monthly_total_cents(&self) -> Option<i64> {
        let rent = self.rent_cents?;
        if self.condominium_fee_cents.is_none() && self.property_tax_cents.is_none() {
            return None;
        }
        let tax = self.property_tax_cents.unwrap_or(0);
        let tax = match self.property_tax_period {
            Some(TaxPeriod::Yearly) => (tax + 6) / 12,
            _ => tax,
        };
        Some(rent + self.condominium_fee_cents.unwrap_or(0) + tax)
    }

    /// Every amount that a text about it may say.
    pub fn amounts_cents(&self) -> Vec<i64> {
        let amounts = [
            self.sale_price_cents,
            self.rent_cents,
            self.condominium_fee_cents,
            self.property_tax_cents,
            self.monthly_total_cents(),
        ];
        amounts.into_iter().flatten().collect()
    }

    pub fn own_address(&self) -> OwnAddress<'_> {
        OwnAddress {
            street: self.street.as_deref(),
            street_number: self.number.as_deref(),
            zip_code: self.zip_code.as_deref(),
            condominium: self.condominium_name.as_deref(),
            block: self.block.as_deref(),
            unit: self.unit.as_deref(),
        }
    }

    pub fn missing(&self) -> Vec<Missing> {
        let has = |field: Field| field.fits(self.purpose, self.category);
        let no_price = (has(Field::SalePrice) && self.sale_price_cents.is_none())
            || (has(Field::Rent) && self.rent_cents.is_none());
        [
            (Missing::Price, no_price),
            (
                Missing::Area,
                self.private_area.is_none() && self.total_area.is_none(),
            ),
            (
                Missing::Bedrooms,
                has(Field::Bedrooms) && self.bedrooms.is_none(),
            ),
            (
                Missing::Address,
                self.zip_code.is_none() || self.number.is_none(),
            ),
            (Missing::Description, self.description.is_none()),
        ]
        .into_iter()
        .filter_map(|(missing, is_missing)| is_missing.then_some(missing))
        .collect()
    }

    pub fn informed_prices(&self) -> Vec<PriceChange> {
        let without_prices = Self {
            sale_price_cents: None,
            rent_cents: None,
            ..self.clone()
        };
        without_prices.price_changes(self)
    }

    pub fn price_changes(&self, after: &Self) -> Vec<PriceChange> {
        [
            (
                PriceKind::Sale,
                self.sale_price_cents,
                after.sale_price_cents,
            ),
            (PriceKind::Rent, self.rent_cents, after.rent_cents),
        ]
        .into_iter()
        .filter(|(_, from_cents, to_cents)| from_cents != to_cents)
        .map(|(kind, from_cents, to_cents)| PriceChange {
            kind,
            from_cents,
            to_cents,
        })
        .collect()
    }

    pub fn changed_sections(&self, after: &Self) -> Vec<Section> {
        let title = |data: &Self| (data.purpose, data.category, data.manual_title.clone());
        let prices = |data: &Self| {
            (
                (data.accepts_financing, data.accepts_exchange),
                (data.guarantees.clone(), data.available_from),
                data.condominium_fee_cents,
                (data.property_tax_cents, data.property_tax_period),
            )
        };
        let features = |data: &Self| {
            (
                (data.private_area, data.total_area),
                [
                    data.bedrooms,
                    data.suites,
                    data.bathrooms,
                    data.parking_spaces,
                    data.rooms,
                    data.floors,
                    data.floor,
                    data.built_in,
                ],
                (data.furnished, data.private_bathroom),
            )
        };
        let location = |data: &Self| {
            (
                [&data.state, &data.city, &data.district].map(Clone::clone),
                [
                    &data.condominium_name,
                    &data.zip_code,
                    &data.street,
                    &data.number,
                    &data.complement,
                    &data.block,
                    &data.unit,
                ]
                .map(Clone::clone),
                data.reference_points.clone(),
            )
        };
        [
            (Section::PurposeAndTitle, title(self) != title(after)),
            (Section::Prices, prices(self) != prices(after)),
            (Section::Features, features(self) != features(after)),
            (Section::Location, location(self) != location(after)),
            (Section::Description, self.description != after.description),
            (
                Section::PrivateNotes,
                self.private_notes != after.private_notes,
            ),
        ]
        .into_iter()
        .filter_map(|(section, is_changed)| is_changed.then_some(section))
        .collect()
    }
}

/// Only of what the site of the broker also shows.
pub fn automatic_title(
    category: Category,
    bedrooms: Option<i16>,
    district: &str,
    city: &str,
) -> String {
    let category = category.label();
    let district = if district.is_empty() { city } else { district };
    match bedrooms {
        Some(1) => format!("{category} de 1 quarto, {district}"),
        Some(count) if count > 1 => format!("{category} de {count} quartos, {district}"),
        _ => format!("{category}, {district}"),
    }
}

pub fn property_code(number: i32) -> String {
    format!("IM-{number:04}")
}

/// Only in an agency: whose the property is and who looks after it today.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listing {
    pub belongs_to: BelongsTo,
    /// Nobody, after the captor left.
    pub captor_member_id: Option<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PropertyRecord {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub code_number: i32,
    pub registered_by_member_id: Uuid,
    pub listing: Option<Listing>,
    pub status: Status,
    pub version: i64,
    pub anonymized_at: Option<OffsetDateTime>,
    /// Its broker left the agency, and it waits for a customer to go too: only read.
    pub is_leaving: bool,
    pub data: PropertyData,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Property(PropertyRecord);

impl Property {
    pub fn new(
        workspace_id: Uuid,
        registered_by_member_id: Uuid,
        listing: Option<Listing>,
        data: PropertyData,
        today: Date,
    ) -> Result<Self, UseCaseError> {
        Ok(Self(PropertyRecord {
            id: Uuid::now_v7(),
            workspace_id,
            code_number: 0,
            registered_by_member_id,
            listing,
            status: Status::Available,
            version: 1,
            anonymized_at: None,
            is_leaving: false,
            data: data.checked(today)?,
        }))
    }

    pub fn restore(record: PropertyRecord) -> Self {
        Self(record)
    }

    pub fn changed(
        &self,
        expected_version: i64,
        mut data: PropertyData,
        accepts_loss: bool,
        today: Date,
    ) -> Result<Self, UseCaseError> {
        let next = self.touched(expected_version)?;
        if data.manual_title == Some(self.data().automatic_title()) {
            data.manual_title = None;
        }
        let lost: Vec<Field> = data
            .unfit_fields()
            .into_iter()
            .filter(|field| data.holds_the_same(*field, &self.0.data))
            .collect();
        let before = &self.0.data;
        let loses_total_area = data.total_area.is_some()
            && data.total_area == before.total_area
            && data.category.total_area_unit() != before.category.total_area_unit();
        let mut labels: Vec<_> = lost.iter().map(|field| field.label()).collect();
        if loses_total_area {
            labels.push("área total ou do terreno");
        }
        if !labels.is_empty() && !accepts_loss {
            return Err(invalid(
                "accepts_loss",
                &format!("Ao salvar, estes dados saem: {}.", labels.join(", ")),
            ));
        }
        for field in lost {
            data.clear(field);
        }
        if loses_total_area {
            data.total_area = None;
        }
        let data = data.checked(today)?;
        if !self.0.status.fits(data.purpose) {
            return Err(invalid(
                "purpose",
                "Mude a situação do imóvel antes de trocar a finalidade.",
            ));
        }
        Ok(Self(PropertyRecord { data, ..next.0 }))
    }

    pub fn with_status(&self, expected_version: i64, status: Status) -> Result<Self, UseCaseError> {
        let next = self.touched(expected_version)?;
        if !status.fits(self.0.data.purpose) {
            return Err(invalid(
                "status",
                "Esta situação não combina com a finalidade do imóvel.",
            ));
        }
        Ok(Self(PropertyRecord { status, ..next.0 }))
    }

    /// Only of one that has a side, in an agency.
    pub fn with_captor(
        &self,
        expected_version: i64,
        member_id: Uuid,
    ) -> Result<Self, UseCaseError> {
        let next = self.touched(expected_version)?;
        let listing = self.0.listing.as_ref().map(|listing| Listing {
            belongs_to: listing.belongs_to,
            captor_member_id: Some(member_id),
        });
        Ok(Self(PropertyRecord { listing, ..next.0 }))
    }

    /// As `with_captor`. No version is asked: who accepts agrees to the side, and not to the data.
    pub fn with_side(&self, belongs_to: BelongsTo) -> Result<Self, UseCaseError> {
        let next = self.touched(self.0.version)?;
        let listing = self.0.listing.as_ref().map(|listing| Listing {
            belongs_to,
            captor_member_id: listing.captor_member_id,
        });
        Ok(Self(PropertyRecord { listing, ..next.0 }))
    }

    /// A sold property stays sold, whatever happens to its rental.
    pub fn with_rental(&self, expected_version: i64, status: Status) -> Result<Self, UseCaseError> {
        let next = self.touched(expected_version)?;
        let status = match self.0.status {
            Status::Sold => Status::Sold,
            _ => status,
        };
        Ok(Self(PropertyRecord { status, ..next.0 }))
    }

    pub fn touched(&self, expected_version: i64) -> Result<Self, UseCaseError> {
        if self.0.anonymized_at.is_some() {
            return Err(UseCaseError::Refused(ANONYMIZED.into()));
        }
        self.removed(expected_version)
    }

    /// The only change that an anonymized property still takes.
    pub fn removed(&self, expected_version: i64) -> Result<Self, UseCaseError> {
        if self.0.version != expected_version {
            return Err(UseCaseError::Conflict("property".into()));
        }
        Ok(Self(PropertyRecord {
            version: expected_version + 1,
            ..self.0.clone()
        }))
    }

    /// Nobody else owns it. A field that is not listed here is erased, a new one too.
    pub fn anonymized(&self, now: OffsetDateTime) -> Self {
        let data = &self.0.data;
        let place = [data.state.clone(), data.city.clone(), String::new()];
        Self(PropertyRecord {
            status: Status::OffMarket,
            version: self.0.version + 1,
            anonymized_at: Some(now),
            data: PropertyData {
                sale_price_cents: data.sale_price_cents,
                rent_cents: data.rent_cents,
                ..PropertyData::new(data.purpose, data.category, place)
            },
            ..self.0.clone()
        })
    }

    pub fn code(&self) -> String {
        property_code(self.0.code_number)
    }

    pub fn record(&self) -> &PropertyRecord {
        &self.0
    }

    pub fn data(&self) -> &PropertyData {
        &self.0.data
    }
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;
    use crate::test_support::flat;

    const TODAY: Date = date!(2026 - 12 - 23);

    fn property(data: PropertyData) -> Result<Property, UseCaseError> {
        Property::new(Uuid::now_v7(), Uuid::now_v7(), None, data, TODAY)
    }

    fn field(result: Result<Property, UseCaseError>) -> Option<String> {
        result.err().and_then(|error| error.body().error.field)
    }

    #[test]
    fn only_five_fields_are_required_and_the_rest_is_listed_as_missing() {
        let created = property(flat()).unwrap();
        assert_eq!(
            created.data().missing(),
            [
                Missing::Price,
                Missing::Area,
                Missing::Bedrooms,
                Missing::Address,
                Missing::Description
            ]
        );
        for (name, data) in [
            (
                "state",
                PropertyData {
                    state: " ".into(),
                    ..flat()
                },
            ),
            (
                "city",
                PropertyData {
                    city: " ".into(),
                    ..flat()
                },
            ),
            (
                "district",
                PropertyData {
                    district: " ".into(),
                    ..flat()
                },
            ),
        ] {
            assert_eq!(field(property(data)).as_deref(), Some(name));
        }
    }

    #[test]
    fn the_title_follows_the_fields_until_someone_writes_it() {
        for (bedrooms, expected) in [
            (None, "Apartamento, Setor Bueno"),
            (Some(0), "Apartamento, Setor Bueno"),
            (Some(1), "Apartamento de 1 quarto, Setor Bueno"),
            (Some(3), "Apartamento de 3 quartos, Setor Bueno"),
        ] {
            assert_eq!(PropertyData { bedrooms, ..flat() }.title(), expected);
        }
        let written = PropertyData {
            manual_title: Some("Vista para o parque".into()),
            bedrooms: Some(3),
            ..flat()
        };
        assert_eq!(written.title(), "Vista para o parque");
        for title in [" ", " Apartamento de 3 quartos, Setor Bueno "] {
            let same = PropertyData {
                manual_title: Some(title.into()),
                ..written.clone()
            };
            let saved = property(same).unwrap();
            assert_eq!(saved.data().manual_title, None);
            let moved = PropertyData {
                manual_title: Some(saved.data().automatic_title()),
                district: "Centro".into(),
                ..saved.data().clone()
            };
            let moved = saved.changed(1, moved, false, TODAY).unwrap();
            assert_eq!(moved.data().title(), "Apartamento de 3 quartos, Centro");
        }
    }

    #[test]
    fn the_monthly_total_adds_the_fee_and_a_twelfth_of_a_yearly_tax() {
        let rent = PropertyData {
            purpose: Purpose::Rent,
            rent_cents: Some(250_000),
            ..flat()
        };
        assert_eq!(rent.monthly_total_cents(), None);
        let full = PropertyData {
            condominium_fee_cents: Some(48_000),
            property_tax_cents: Some(120_000),
            property_tax_period: Some(TaxPeriod::Yearly),
            ..rent
        };
        assert_eq!(full.monthly_total_cents(), Some(308_000));
    }

    #[test]
    fn areas_counts_and_suites_have_limits() {
        let decimal = |text: &str| Some(text.parse::<Decimal>().unwrap());
        let farm = PropertyData {
            category: Category::Farm,
            total_area: decimal("12.5"),
            ..flat()
        };
        assert_eq!(farm.category.total_area_unit(), AreaUnit::Hectare);
        assert!(property(farm.clone()).is_ok());
        for (name, data) in [
            (
                "total_area",
                PropertyData {
                    total_area: decimal("1.00001"),
                    ..farm
                },
            ),
            (
                "total_area",
                PropertyData {
                    total_area: decimal("1.001"),
                    ..flat()
                },
            ),
            (
                "private_area",
                PropertyData {
                    private_area: decimal("0"),
                    ..flat()
                },
            ),
            (
                "private_area",
                PropertyData {
                    private_area: decimal("-1"),
                    ..flat()
                },
            ),
            (
                "suites",
                PropertyData {
                    bedrooms: Some(2),
                    suites: Some(3),
                    ..flat()
                },
            ),
            (
                "bathrooms",
                PropertyData {
                    bathrooms: Some(-1),
                    ..flat()
                },
            ),
            (
                "rooms",
                PropertyData {
                    rooms: Some(1),
                    ..flat()
                },
            ),
            (
                "rent_cents",
                PropertyData {
                    rent_cents: Some(1),
                    ..flat()
                },
            ),
            (
                "property_tax_period",
                PropertyData {
                    property_tax_cents: Some(1),
                    ..flat()
                },
            ),
        ] {
            assert_eq!(field(property(data)).as_deref(), Some(name));
        }
    }

    #[test]
    fn another_category_drops_what_no_longer_fits_only_when_accepted() {
        let before = property(PropertyData {
            bedrooms: Some(3),
            parking_spaces: Some(2),
            ..flat()
        })
        .unwrap();
        let lot = PropertyData {
            category: Category::Lot,
            ..before.data().clone()
        };
        let refused = before.changed(1, lot.clone(), false, TODAY);
        assert_eq!(field(refused).as_deref(), Some("accepts_loss"));
        let changed = before.changed(1, lot.clone(), true, TODAY).unwrap();
        assert_eq!(
            (changed.data().bedrooms, changed.data().parking_spaces),
            (None, None)
        );
        let typed = PropertyData {
            bedrooms: Some(9),
            ..lot
        };
        let refused = before.changed(1, typed, true, TODAY);
        assert_eq!(field(refused).as_deref(), Some("bedrooms"));
    }

    #[test]
    fn an_area_never_turns_from_square_metres_into_hectares() {
        let area = |value: i64| Some(Decimal::from(value));
        let lot = PropertyData {
            category: Category::Lot,
            total_area: area(450),
            ..flat()
        };
        let before = property(lot.clone()).unwrap();
        let farm = |total_area| PropertyData {
            category: Category::Farm,
            total_area,
            ..lot.clone()
        };
        let refused = before.changed(1, farm(area(450)), false, TODAY);
        assert_eq!(field(refused).as_deref(), Some("accepts_loss"));
        let changed = before.changed(1, farm(area(450)), true, TODAY).unwrap();
        assert_eq!(changed.data().total_area, None);
        let typed = before.changed(1, farm(area(12)), false, TODAY).unwrap();
        assert_eq!(typed.data().total_area, area(12));
    }

    #[test]
    fn a_change_says_the_prices_apart_from_the_sections() {
        let before = PropertyData {
            sale_price_cents: Some(100),
            ..flat()
        };
        let after = PropertyData {
            sale_price_cents: Some(200),
            ..before.clone()
        };
        let change = PriceChange {
            kind: PriceKind::Sale,
            from_cents: Some(100),
            to_cents: Some(200),
        };
        assert_eq!(before.price_changes(&after), [change]);
        assert_eq!(before.changed_sections(&after), []);
        let after = PropertyData {
            accepts_exchange: Some(true),
            unit: Some("101".into()),
            private_notes: Some("Chave na portaria".into()),
            ..before.clone()
        };
        assert_eq!(before.price_changes(&after), []);
        assert_eq!(
            before.changed_sections(&after),
            [Section::Prices, Section::Location, Section::PrivateNotes]
        );
    }

    #[test]
    fn the_status_needs_its_purpose_and_an_old_version_is_a_conflict() {
        let sale = property(flat()).unwrap();
        assert_eq!(
            field(sale.with_status(1, Status::Rented)).as_deref(),
            Some("status")
        );
        let sold = sale.with_status(1, Status::Sold).unwrap();
        let rent = PropertyData {
            purpose: Purpose::Rent,
            ..flat()
        };
        let refused = sold.changed(2, rent, false, TODAY);
        assert_eq!(field(refused).as_deref(), Some("purpose"));
        for refused in [
            sale.with_status(2, Status::Sold),
            sale.changed(2, flat(), false, TODAY),
        ] {
            assert!(matches!(refused, Err(UseCaseError::Conflict(_))));
        }
    }
}

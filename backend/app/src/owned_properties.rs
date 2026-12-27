use async_trait::async_trait;
use customers::{
    ArrivedAs, ArrivedPropertyFiles, ArrivingProperty, ArrivingPropertyPhoto, CopyOutside,
    DealReservation, DealUnit, Departed, DepartedProperty, DepartureProperty, ErasedProperties,
    Exported, ExportedAuthorization, ExportedLandlordMonth, ExportedLandlordTerms,
    ExportedMadeReferral, ExportedProperty, ExportedPropertyDocument, ExportedPropertyPhoto,
    ExportedPropertyReferral, ExportedRentAdjustment, ExportedRental, ExportedRentalFile,
    ExportedRentalMonth, ExportedRentalTransfer, ExportedTenantMonth, ExportedTenantReceipt,
    FileOutside, KeptOriginals, KeptPropertyFile, KeptPropertyPhotos, LeftUnits, OwnedProperties,
    OwnedProperty, PendingRental, PersonRental, PersonRentalFile, PropertiesLeaving,
    PropertiesOnTheWay, PropertiesPreview, PropertyArrival, PropertyAuthorizations, PropertyFile,
    PropertyFileArriving, PropertyPackage, PropertyReferral, PropertyReferrals, PropertyToCopy,
    ReferralState, RentalLink, RentalsOnTheWay, StoredFile,
};
use properties::PhotoSpace;
use shared_kernel::{Actor, Encryption, UseCaseError};
use sqlx::PgConnection;
use time::{Date, OffsetDateTime};
use uuid::Uuid;

/// Also with `PROPERTIES_ENABLED` off: what was already stored is still exported and erased.
pub struct PropertiesOfCustomers {
    pub encryption: Encryption,
    /// None in a departure, which copies nothing.
    pub photo_space: Option<PhotoSpace>,
}

impl PropertiesOfCustomers {
    fn photo_space(&self) -> Result<&PhotoSpace, UseCaseError> {
        self.photo_space
            .as_ref()
            .ok_or_else(|| UseCaseError::Internal("the copies need the space of the disk".into()))
    }
}

fn on_the_way(departed: Departed) -> properties::PersonOnTheWay {
    properties::PersonOnTheWay {
        workspace_id: departed.workspace_id,
        departure_id: departed.departure_id,
        contact_id: departed.contact_id,
    }
}

fn arriving_file(file: properties::ArrivingFile) -> PropertyFileArriving {
    PropertyFileArriving {
        id: file.id,
        storage_key: file.storage_key,
        new_key: file.new_key,
        sha256: file.sha256,
        content_type: file.content_type,
    }
}

fn copied_file(file: &PropertyFileArriving) -> properties::ArrivingFile {
    let file = file.clone();
    properties::ArrivingFile {
        id: file.id,
        storage_key: file.storage_key,
        new_key: file.new_key,
        sha256: file.sha256,
        content_type: file.content_type,
    }
}

fn arrived_files(files: properties::ArrivedFiles) -> ArrivedPropertyFiles {
    ArrivedPropertyFiles {
        unused: files.unused,
        delivered: files.delivered,
    }
}

fn arriving_photo(photo: ArrivingPropertyPhoto) -> properties::ArrivingPhoto {
    properties::ArrivingPhoto {
        package_id: photo.package_id,
        workspace_id: photo.workspace_id,
        of_id: photo.of_id,
        file_id: photo.file_id,
    }
}

fn waits_to_be_copied(property: properties::PropertyToCopy) -> PropertyToCopy {
    PropertyToCopy {
        workspace_id: property.workspace_id,
        departure_id: property.departure_id,
        property_id: property.property_id,
        has_rental_in_force: property.has_rental_in_force,
    }
}

fn to_copy(property: &PropertyToCopy) -> properties::PropertyToCopy {
    properties::PropertyToCopy {
        workspace_id: property.workspace_id,
        departure_id: property.departure_id,
        property_id: property.property_id,
        has_rental_in_force: property.has_rental_in_force,
    }
}

fn exported_month(month: properties::PartyMonth) -> ExportedRentalMonth {
    let receipt = |one: properties::TenantReceipt| ExportedTenantReceipt {
        received_on: one.received_on,
        amount_cents: one.amount_cents,
        late_charges_cents: one.late_charges_cents,
    };
    ExportedRentalMonth {
        month: month.month,
        due_on: month.due_on,
        rent_cents: month.rent_cents,
        condominium_fee_cents: month.condominium_fee_cents,
        property_tax_cents: month.property_tax_cents,
        is_dismissed: month.is_dismissed,
        tenant: month.tenant.map(|tenant| ExportedTenantMonth {
            receipts: tenant.receipts.into_iter().map(receipt).collect(),
            returned_cents: tenant.returned_cents,
        }),
        landlord: month.landlord.map(|landlord| ExportedLandlordMonth {
            received_cents: landlord.received_cents,
            late_charges_cents: landlord.late_charges_cents,
            earned_fee_cents: landlord.earned_fee_cents,
            deducted_cents: landlord.deducted_cents,
        }),
    }
}

#[async_trait]
impl OwnedProperties for PropertiesOfCustomers {
    async fn lock(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        contact_id: Uuid,
    ) -> Result<(), UseCaseError> {
        properties::lock_owned(conn, workspace_id, contact_id).await
    }

    async fn lock_for_departure(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        leaver: Uuid,
        contact_ids: &[Uuid],
    ) -> Result<(), UseCaseError> {
        properties::lock_for_departure(conn, workspace_id, leaver, contact_ids).await
    }

    async fn list_captured(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        leaver: Uuid,
    ) -> Result<Vec<DepartureProperty>, UseCaseError> {
        let captured = properties::list_captured(conn, workspace_id, leaver).await?;
        let captured = captured.into_iter().map(|property| DepartureProperty {
            id: property.id,
            code: property.code,
            title: property.title,
            city: property.city,
            is_of_the_agency: property.is_of_the_agency,
            is_removed: property.is_removed,
            has_rental_in_force: property.has_rental_in_force,
            has_private_notes: property.has_private_notes,
            contact_ids: property.contact_ids,
            mark: property.mark,
        });
        Ok(captured.collect())
    }

    async fn leave(
        &self,
        conn: &mut PgConnection,
        actor: &Actor,
        leaving: PropertiesLeaving<'_>,
    ) -> Result<(), UseCaseError> {
        let leaving = properties::CaptorLeaving {
            departure_id: leaving.departure_id,
            captor: leaving.leaver,
            going: leaving.going,
            waiting: leaving.waiting,
            now: leaving.now,
        };
        properties::captor_leaves(conn, actor, leaving).await
    }

    async fn lock_waiting(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        departure_ids: &[Uuid],
        sold: Option<Uuid>,
    ) -> Result<(), UseCaseError> {
        properties::lock_waiting(conn, workspace_id, departure_ids, sold).await
    }

    async fn would_waiting_leave(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        departure_id: Uuid,
        held: &[Uuid],
    ) -> Result<bool, UseCaseError> {
        properties::would_waiting_leave(conn, workspace_id, departure_id, held).await
    }

    async fn waiting_leave(
        &self,
        conn: &mut PgConnection,
        actor: &Actor,
        departure_id: Uuid,
        held: &[Uuid],
        now: OffsetDateTime,
    ) -> Result<bool, UseCaseError> {
        properties::waiting_leave(conn, actor, departure_id, held, now).await
    }

    async fn list_departed(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        departure_id: Uuid,
    ) -> Result<Vec<DepartedProperty>, UseCaseError> {
        let departed = properties::list_departed(conn, workspace_id, departure_id).await?;
        let departed = departed.into_iter();
        Ok(departed
            .map(|property| DepartedProperty {
                code: property.code,
                has_left: property.has_left,
                arrived_as: property
                    .arrived_as
                    .map(|(property_id, code)| ArrivedAs { property_id, code }),
            })
            .collect())
    }

    async fn on_the_way(
        &self,
        conn: &mut PgConnection,
        departure_ids: &[Uuid],
        kept: &[Uuid],
    ) -> Result<Vec<(Uuid, PropertiesOnTheWay)>, UseCaseError> {
        let counted = properties::on_the_way(conn, departure_ids, kept).await?;
        let counted = counted.into_iter();
        Ok(counted
            .map(|(departure_id, total, arrived, waiting_since)| {
                let on_the_way = PropertiesOnTheWay {
                    total,
                    arrived,
                    waiting_since,
                };
                (departure_id, on_the_way)
            })
            .collect())
    }

    async fn wait_for_who_left(
        &self,
        conn: &mut PgConnection,
        departure_ids: &[Uuid],
    ) -> Result<bool, UseCaseError> {
        properties::wait_for_who_left(conn, departure_ids).await
    }

    async fn list_only_copies(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        contact_id: Uuid,
    ) -> Result<Vec<PropertyToCopy>, UseCaseError> {
        let copies = properties::list_only_copies(conn, workspace_id, contact_id).await?;
        Ok(copies.into_iter().map(waits_to_be_copied).collect())
    }

    async fn list_to_copy(
        &self,
        conn: &mut PgConnection,
    ) -> Result<Vec<PropertyToCopy>, UseCaseError> {
        let waiting = properties::list_to_copy(conn).await?;
        Ok(waiting.into_iter().map(waits_to_be_copied).collect())
    }

    async fn people_to_copy(
        &self,
        conn: &mut PgConnection,
        property: &PropertyToCopy,
    ) -> Result<Vec<(Uuid, bool)>, UseCaseError> {
        properties::people_to_copy(conn, property.workspace_id, property.property_id).await
    }

    async fn files_to_copy(
        &self,
        conn: &mut PgConnection,
        property: &PropertyToCopy,
        going: &[Uuid],
        decided_until: OffsetDateTime,
    ) -> Result<Vec<PropertyFile>, UseCaseError> {
        let property = to_copy(property);
        let files = properties::files_to_copy(conn, &property, going, decided_until).await?;
        let files = files.into_iter().map(|file| PropertyFile {
            kind: file.kind,
            of_id: file.of_id,
            width: file.width,
            storage_key: file.storage_key,
            content_type: file.content_type,
            size_bytes: file.size_bytes,
            sha256: file.sha256,
            is_given_up: file.is_given_up,
        });
        Ok(files.collect())
    }

    fn has_room_for(&self, bytes: i64) -> Result<bool, UseCaseError> {
        Ok(self
            .photo_space()?
            .disk
            .space()?
            .has_room_for(bytes.unsigned_abs()))
    }

    async fn store_package(
        &self,
        conn: &mut PgConnection,
        package: PropertyPackage<'_>,
    ) -> Result<bool, UseCaseError> {
        let copied = package.files.iter().map(|copy| {
            let file = copy.file.clone();
            properties::CopiedPropertyFile {
                id: copy.id,
                file: properties::PropertyFile {
                    kind: file.kind,
                    of_id: file.of_id,
                    width: file.width,
                    storage_key: file.storage_key,
                    content_type: file.content_type,
                    size_bytes: file.size_bytes,
                    sha256: file.sha256,
                    is_given_up: file.is_given_up,
                },
                storage_key: copy.storage_key.clone(),
                sha256: copy.sha256.clone(),
                size_bytes: copy.size_bytes,
            }
        });
        let package = properties::PropertyPackage {
            property: &to_copy(package.property),
            held: package.held,
            going: package.going,
            files: &copied.collect::<Vec<_>>(),
            decided_until: package.decided_until,
            now: package.now,
        };
        properties::store_package(conn, &self.encryption, package).await
    }

    async fn originals_due(
        &self,
        conn: &mut PgConnection,
        left_before: Date,
        checked_until: OffsetDateTime,
    ) -> Result<Vec<PropertyToCopy>, UseCaseError> {
        let due = properties::list_originals_due(conn, left_before, checked_until).await?;
        Ok(due.into_iter().map(waits_to_be_copied).collect())
    }

    async fn hold_original(
        &self,
        conn: &mut PgConnection,
        property: &PropertyToCopy,
        left_before: Date,
        checked_until: OffsetDateTime,
    ) -> Result<bool, UseCaseError> {
        properties::hold_original(conn, &to_copy(property), left_before, checked_until).await
    }

    async fn property_outside(
        &self,
        conn: &mut PgConnection,
        property: &PropertyToCopy,
        decided_until: OffsetDateTime,
    ) -> Result<CopyOutside, UseCaseError> {
        let property = to_copy(property);
        let outside = properties::property_outside(conn, &property, decided_until).await?;
        let files = outside.files.into_iter().map(|file| FileOutside {
            stored: Some(StoredFile {
                storage_key: file.storage_key,
                sha256: file.sha256,
            }),
            is_given_up: file.is_given_up,
            lost_original: file.lost_original,
        });
        Ok(CopyOutside {
            files: files.collect(),
            // An arrival never leaves a file behind before somebody decides it.
            arrived_without_a_file: false,
            lost_originals: outside.lost_originals,
        })
    }

    async fn erase_original(
        &self,
        conn: &mut PgConnection,
        property: &PropertyToCopy,
        now: OffsetDateTime,
    ) -> Result<Vec<String>, UseCaseError> {
        properties::erase_original(conn, &to_copy(property), now).await
    }

    async fn count_kept_originals(
        &self,
        conn: &mut PgConnection,
        left_before: Date,
    ) -> Result<KeptOriginals, UseCaseError> {
        let kept = properties::count_kept_originals(conn, left_before).await?;
        Ok(KeptOriginals {
            removed: kept.removed,
            emptied: kept.emptied,
            whole: kept.whole,
        })
    }

    async fn package_keys_in_use(
        &self,
        conn: &mut PgConnection,
        departure_id: Uuid,
        keys: &[String],
    ) -> Result<Vec<String>, UseCaseError> {
        properties::package_keys_in_use(conn, departure_id, keys).await
    }

    async fn list_arriving(
        &self,
        conn: &mut PgConnection,
    ) -> Result<Vec<ArrivingProperty>, UseCaseError> {
        let arriving = properties::list_arriving(conn).await?;
        let arriving = arriving.into_iter().map(|property| ArrivingProperty {
            package_id: property.package_id,
            workspace_id: property.workspace_id,
            departure_id: property.departure_id,
            property_id: property.property_id,
            arrived_as: property.arrived_as,
            user_id: Uuid::nil(),
        });
        Ok(arriving.collect())
    }

    async fn package_people(
        &self,
        conn: &mut PgConnection,
        package_id: Uuid,
    ) -> Result<Vec<(Uuid, bool)>, UseCaseError> {
        properties::package_people(conn, package_id).await
    }

    async fn hold_package(
        &self,
        conn: &mut PgConnection,
        package_id: Uuid,
    ) -> Result<bool, UseCaseError> {
        properties::hold_package(conn, package_id).await
    }

    async fn open_account(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
    ) -> Result<(), UseCaseError> {
        properties::open_account(conn, workspace_id).await
    }

    async fn papers_to_arrive(
        &self,
        conn: &mut PgConnection,
        package_id: Uuid,
    ) -> Result<Vec<PropertyFileArriving>, UseCaseError> {
        let papers = properties::papers_to_arrive(conn, &self.encryption, package_id).await?;
        Ok(papers.into_iter().map(arriving_file).collect())
    }

    async fn arrive(
        &self,
        conn: &mut PgConnection,
        arrival: PropertyArrival<'_>,
    ) -> Result<ArrivedPropertyFiles, UseCaseError> {
        let property = arrival.property;
        let papers: Vec<_> = arrival.papers.iter().map(copied_file).collect();
        let arrival = properties::PropertyArrival {
            arriving: &properties::ArrivingProperty {
                package_id: property.package_id,
                workspace_id: property.workspace_id,
                departure_id: property.departure_id,
                property_id: property.property_id,
                arrived_as: property.arrived_as,
            },
            workspace_id: arrival.workspace_id,
            member_id: arrival.broker.id,
            broker_name: &arrival.broker.name,
            linked: arrival.linked,
            papers: &papers,
            now: arrival.now,
        };
        let arrived = properties::arrive_property(conn, &self.encryption, arrival).await?;
        Ok(arrived_files(arrived))
    }

    async fn erase_package(
        &self,
        conn: &mut PgConnection,
        package_id: Uuid,
        now: OffsetDateTime,
    ) -> Result<Vec<String>, UseCaseError> {
        properties::erase_package(conn, package_id, now).await
    }

    async fn rentals_on_the_way(
        &self,
        conn: &mut PgConnection,
        departed: Departed,
    ) -> Result<RentalsOnTheWay, UseCaseError> {
        let rentals = properties::rentals_on_the_way(conn, on_the_way(departed)).await?;
        Ok(RentalsOnTheWay {
            has_one_in_force: rentals.has_one_in_force,
            ended_on: rentals.ended_on,
        })
    }

    async fn erase_from_packages(
        &self,
        conn: &mut PgConnection,
        departed: Departed,
        keeps_theirs: bool,
        now: OffsetDateTime,
    ) -> Result<Vec<String>, UseCaseError> {
        let person = on_the_way(departed);
        properties::erase_from_packages(conn, &self.encryption, person, keeps_theirs, now).await
    }

    async fn photos_to_arrive(
        &self,
        conn: &mut PgConnection,
        package_id: Uuid,
    ) -> Result<Vec<Uuid>, UseCaseError> {
        properties::list_photos_to_arrive(conn, &self.encryption, package_id).await
    }

    async fn photo_to_arrive(
        &self,
        conn: &mut PgConnection,
        photo: ArrivingPropertyPhoto,
    ) -> Result<Vec<PropertyFileArriving>, UseCaseError> {
        let (space, photo) = (self.photo_space()?, arriving_photo(photo));
        let files = properties::photo_to_arrive(conn, &self.encryption, space, photo).await?;
        Ok(files.into_iter().map(arriving_file).collect())
    }

    async fn arrive_photo(
        &self,
        conn: &mut PgConnection,
        photo: ArrivingPropertyPhoto,
        copied: &[PropertyFileArriving],
        now: OffsetDateTime,
    ) -> Result<ArrivedPropertyFiles, UseCaseError> {
        let (space, photo) = (self.photo_space()?, arriving_photo(photo));
        let copied: Vec<_> = copied.iter().map(copied_file).collect();
        let arrived =
            properties::arrive_photo(conn, &self.encryption, space, photo, &copied, now).await?;
        Ok(arrived_files(arrived))
    }

    async fn give_up_file(
        &self,
        conn: &mut PgConnection,
        file_id: Uuid,
        decided_until: OffsetDateTime,
        now: OffsetDateTime,
    ) -> Result<bool, UseCaseError> {
        properties::give_up_file(conn, file_id, decided_until, now).await
    }

    async fn last_copies(
        &self,
        conn: &mut PgConnection,
        workspace_id: Option<Uuid>,
    ) -> Result<Vec<(Uuid, Option<OffsetDateTime>)>, UseCaseError> {
        properties::last_copies(conn, workspace_id).await
    }

    async fn developer_names(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        development_ids: &[Uuid],
    ) -> Result<Vec<(Uuid, String)>, UseCaseError> {
        properties::developer_names(conn, workspace_id, development_ids).await
    }

    async fn units_of(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        deal_ids: &[Uuid],
        unit_ids: &[Uuid],
    ) -> Result<Vec<DealUnit>, UseCaseError> {
        let units = properties::units_of_deals(conn, workspace_id, deal_ids, unit_ids).await?;
        let units = units.into_iter().map(|unit| DealUnit {
            id: unit.id,
            block: unit.block,
            number: unit.number,
            development_name: unit.development_name,
            reservations: unit
                .reservations
                .into_iter()
                .map(|one| DealReservation {
                    id: one.id,
                    deal_id: one.deal_id,
                    created_at: one.created_at,
                    ends_at: one.ends_at,
                    closed_at: one.closed_at,
                    closed_as: one.closed_as,
                })
                .collect(),
        });
        Ok(units.collect())
    }

    async fn leave_units(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        deal_ids: &[Uuid],
        unit_ids: &[Uuid],
    ) -> Result<LeftUnits, UseCaseError> {
        let left = properties::leave_units(conn, workspace_id, deal_ids, unit_ids).await?;
        Ok(LeftUnits {
            unit_ids: left.unit_ids,
            reservation_ids: left.reservation_ids,
        })
    }

    async fn list_rentals(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        contact_id: Uuid,
    ) -> Result<Vec<PersonRental>, UseCaseError> {
        let rentals = properties::list_party_rentals(conn, workspace_id, contact_id).await?;
        let rentals = rentals.into_iter().map(|rental| PersonRental {
            link: match rental.link {
                properties::RentalLink::Party => RentalLink::Party,
                properties::RentalLink::PaidLandlord => RentalLink::PaidLandlord,
                properties::RentalLink::LastOwner => RentalLink::LastOwner,
            },
            property_id: rental.property_id,
            code: rental.code,
            is_property_removed: rental.is_property_removed,
            has_left: rental.has_left,
            ends_on: rental.ends_on,
            ended_on: rental.ended_on,
        });
        Ok(rentals.collect())
    }

    async fn export_rentals(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        contact_id: Uuid,
    ) -> Result<Vec<Exported<ExportedRental>>, UseCaseError> {
        let rentals = properties::export_party_rentals(conn, workspace_id, contact_id).await?;
        let exported = rentals.into_iter().map(|rental| Exported {
            is_removed: rental.is_property_removed,
            item: ExportedRental {
                property_code: rental.property_code,
                roles: rental.roles,
                kind: rental.kind,
                starts_on: rental.starts_on,
                ends_on: rental.ends_on,
                ended_on: rental.ended_on,
                rent_cents: rental.rent_cents,
                adjustments: rental
                    .adjustments
                    .into_iter()
                    .map(|one| ExportedRentAdjustment {
                        starts_on: one.starts_on,
                        old_rent_cents: one.old_rent_cents,
                        new_rent_cents: one.new_rent_cents,
                        percentage: one.percentage,
                    })
                    .collect(),
                has_adjustment_index: rental.has_adjustment_index,
                next_adjustment_on: rental.next_adjustment_on,
                condominium_fee_cents: rental.condominium_fee_cents,
                property_tax_cents: rental.property_tax_cents,
                due_day: rental.due_day,
                guarantee: rental.guarantee,
                guarantee_ends_on: rental.guarantee_ends_on,
                agreed_penalty_cents: rental.agreed_penalty_cents,
                penalty_cents: rental.penalty_cents,
                has_ending_reason: rental.has_ending_reason,
                landlord: rental.landlord.map(|terms| ExportedLandlordTerms {
                    rent_receiver: terms.rent_receiver,
                    fee_cents: terms.fee_cents,
                    fee_percentage: terms.fee_percentage,
                    fee_base: terms.fee_base,
                    transfer_day: terms.transfer_day,
                    brokerage_cents: terms.brokerage_cents,
                    transfer_percentage: terms.transfer_percentage,
                }),
                months: rental.months.into_iter().map(exported_month).collect(),
                files: rental
                    .files
                    .into_iter()
                    .map(|file| ExportedRentalFile {
                        kind: file.kind,
                        sent_at: file.created_at,
                    })
                    .collect(),
            },
        });
        Ok(exported.collect())
    }

    async fn export_rental_transfers(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        contact_id: Uuid,
    ) -> Result<Vec<Exported<ExportedRentalTransfer>>, UseCaseError> {
        let made = properties::export_rental_transfers(conn, workspace_id, contact_id).await?;
        let exported = made.into_iter().map(|transfer| Exported {
            is_removed: transfer.is_property_removed,
            item: ExportedRentalTransfer {
                property_code: transfer.property_code,
                month: transfer.month,
                transferred_on: transfer.transferred_on,
                amount_cents: transfer.amount_cents,
            },
        });
        Ok(exported.collect())
    }

    async fn export_referrals(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        contact_id: Uuid,
        only_captor: Option<Uuid>,
    ) -> Result<PropertyReferrals, UseCaseError> {
        let received = properties::export_received(conn, workspace_id, contact_id, only_captor);
        let received = received.await?.into_iter().map(|referral| {
            let changes = referral.changes.into_iter();
            let (changes, changed_referrers) = changes
                .map(|change| (change.text, change.referrer_ids))
                .unzip();
            PropertyReferral {
                referrer_id: referral.referrer_id,
                changed_referrers,
                export: ExportedPropertyReferral {
                    property_code: referral.property_code,
                    recorded_at: referral.recorded_at,
                    note: referral.note,
                    invalid_reason: referral.invalid_reason,
                    changes,
                },
            }
        });
        let made = properties::export_sent(conn, workspace_id, contact_id, only_captor).await?;
        let made = made.into_iter().map(|referral| ExportedMadeReferral {
            recorded_at: referral.recorded_at,
            state: match referral.state {
                properties::ReferralState::InProgress => ReferralState::InProgress,
                properties::ReferralState::Succeeded => ReferralState::Succeeded,
                properties::ReferralState::NotAdvanced => ReferralState::NotAdvanced,
                properties::ReferralState::Invalid => ReferralState::Invalid,
            },
        });
        Ok(PropertyReferrals {
            received: received.collect(),
            made: made.collect(),
        })
    }

    async fn erase_referrer(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        contact_id: Uuid,
    ) -> Result<(), UseCaseError> {
        properties::erase_referrer(conn, workspace_id, contact_id).await
    }

    async fn owns_any(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        contact_id: Uuid,
    ) -> Result<bool, UseCaseError> {
        properties::owns_any(conn, workspace_id, contact_id).await
    }

    async fn is_named(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        contact_id: Uuid,
    ) -> Result<bool, UseCaseError> {
        properties::is_named(conn, workspace_id, contact_id).await
    }

    async fn captors(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        contact_ids: &[Uuid],
    ) -> Result<Vec<Uuid>, UseCaseError> {
        properties::captors_naming(conn, workspace_id, contact_ids).await
    }

    async fn list(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        contact_id: Uuid,
    ) -> Result<Vec<OwnedProperty>, UseCaseError> {
        let owned = properties::list_owned(conn, workspace_id, contact_id).await?;
        let owned = owned.into_iter().map(|property| OwnedProperty {
            id: property.id,
            code: property.code,
            title: property.title,
            is_removed: property.is_removed,
            has_left: property.has_left,
            has_other_owners: property.has_other_owners,
        });
        Ok(owned.collect())
    }

    async fn preview(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        contact_id: Uuid,
        left_as: &[Uuid],
    ) -> Result<PropertiesPreview, UseCaseError> {
        let erases_waiting_files =
            properties::has_files_on_the_way(conn, workspace_id, contact_id, left_as).await?;
        let files = properties::list_kept_files(conn, workspace_id, contact_id).await?;
        let photos = properties::count_kept_photos(conn, workspace_id, contact_id).await?;
        let given = properties::count_given(conn, workspace_id, contact_id).await?;
        let rental_files =
            properties::list_party_rental_files(conn, workspace_id, contact_id).await?;
        let rental_files = rental_files.into_iter().map(|file| PersonRentalFile {
            id: file.id,
            property_id: file.property_id,
            code: file.code,
            is_property_removed: file.is_property_removed,
            has_left: file.has_left,
            kind: file.kind,
            sent_at: file.sent_at,
            ended_on: file.ended_on,
        });
        let pending = properties::list_pending_rentals(conn, workspace_id, contact_id).await?;
        let pending = pending.into_iter().map(|rental| PendingRental {
            is_party: rental.is_party,
            property_id: rental.property_id,
            code: rental.code,
            is_property_removed: rental.is_property_removed,
            has_left: rental.has_left,
            has_money_to_transfer: rental.has_money_to_transfer,
            has_excess_to_return: rental.has_excess_to_return,
        });
        let files = files.into_iter().map(|file| KeptPropertyFile {
            property_id: file.property_id,
            code: file.code,
            is_removed: file.is_removed,
            has_left: file.has_left,
            kind: file.kind,
            id: file.id,
            file_name: file.file_name,
        });
        let photos = photos.into_iter().map(|photos| KeptPropertyPhotos {
            property_id: photos.property_id,
            code: photos.code,
            is_removed: photos.is_removed,
            has_left: photos.has_left,
            count: photos.count,
        });
        Ok(PropertiesPreview {
            kept_files: files.collect(),
            kept_photos: photos.collect(),
            kept_authorizations: given.kept.into_iter().map(authorizations).collect(),
            erased_authorizations: given.erased.into_iter().map(authorizations).collect(),
            rental_files: rental_files.collect(),
            pending_rentals: pending.collect(),
            erases_waiting_files,
            kept_on_the_way: None,
            // Asked by the deals, with `units_of`.
            leaving_units: Vec::new(),
        })
    }

    async fn export_authorizations(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        contact_id: Uuid,
    ) -> Result<Vec<Exported<ExportedAuthorization>>, UseCaseError> {
        let given = properties::export_given(conn, workspace_id, contact_id).await?;
        let exported = given.into_iter().map(|given| Exported {
            is_removed: given.is_removed,
            item: ExportedAuthorization {
                property_code: given.property_code,
                purpose: given.purpose,
                given_to: given.given_to,
                is_exclusive: given.is_exclusive,
                exclusive_until: given.exclusive_until,
                starts_on: given.starts_on,
                ends_on: given.ends_on,
                ended_on: given.ended_on,
                fee_cents: given.fee_cents,
                fee_percentage: given.fee_percentage.map(|fee| fee.to_string()),
                file_sent_at: given.sent_at,
            },
        });
        Ok(exported.collect())
    }

    async fn export(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        contact_id: Uuid,
    ) -> Result<Vec<Exported<ExportedProperty>>, UseCaseError> {
        let encryption = &self.encryption;
        let owned = properties::export_owned(conn, encryption, workspace_id, contact_id).await?;
        let exported = owned.into_iter().map(|property| Exported {
            is_removed: property.is_removed,
            item: ExportedProperty {
                code: property.code,
                linked_at: property.linked_at,
                title: property.title,
                status: property.status,
                purpose: property.purpose,
                category: property.category,
                state: property.state,
                city: property.city,
                district: property.district,
                zip_code: property.zip_code,
                street: property.street,
                number: property.street_number,
                complement: property.complement,
                block: property.block,
                unit: property.unit,
                condominium_name: property.condominium_name,
                reference_points: property.reference_points,
                registry_number: property.registry_number,
                sale_price_cents: property.sale_price_cents,
                rent_cents: property.rent_cents,
                condominium_fee_cents: property.condominium_fee_cents,
                property_tax_cents: property.property_tax_cents,
                property_tax_period: property.property_tax_period,
                description: property.description,
                private_notes: property.private_notes,
                photos: property
                    .photos
                    .into_iter()
                    .map(|photo| ExportedPropertyPhoto {
                        caption: photo.caption,
                        sent_at: photo.sent_at,
                    })
                    .collect(),
                documents: property
                    .documents
                    .into_iter()
                    .map(|document| ExportedPropertyDocument {
                        kind: document.kind,
                        sent_at: document.sent_at,
                    })
                    .collect(),
            },
        });
        Ok(exported.collect())
    }

    async fn move_owner(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        kept_and_removed: [Uuid; 2],
        now: OffsetDateTime,
    ) -> Result<(), UseCaseError> {
        properties::move_owner(conn, workspace_id, kept_and_removed, now).await
    }

    async fn erase_owner(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        contact_id: Uuid,
        now: OffsetDateTime,
    ) -> Result<ErasedProperties, UseCaseError> {
        let erased = properties::erase_owner(conn, workspace_id, contact_id, now).await?;
        Ok(ErasedProperties {
            ids: erased.ids,
            authorization_ids: erased.authorization_ids,
            rental_file_ids: erased.rental_file_ids,
            storage_keys: erased.storage_keys,
        })
    }
}

fn authorizations(given: properties::AuthorizationsGiven) -> PropertyAuthorizations {
    PropertyAuthorizations {
        property_id: given.property_id,
        code: given.code,
        is_removed: given.is_removed,
        has_left: given.has_left,
        ids: given.ids,
        signed_files: given.signed_files,
    }
}

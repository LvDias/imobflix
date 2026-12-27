FROM rust:1.97.1-slim-trixie@sha256:8e8cf8f7fd54a2d23d5a743b3a03f56e26b6c774276c33fa0595111704ebb15c AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY app/Cargo.toml app/
COPY crates/shared_kernel/Cargo.toml crates/shared_kernel/
COPY crates/assistant/Cargo.toml crates/assistant/
COPY crates/assistant_tools/Cargo.toml crates/assistant_tools/
COPY crates/audit/Cargo.toml crates/audit/
COPY crates/auth/Cargo.toml crates/auth/
COPY crates/billing/Cargo.toml crates/billing/
COPY crates/catalogue/Cargo.toml crates/catalogue/
COPY crates/customers/Cargo.toml crates/customers/
COPY crates/dashboards/Cargo.toml crates/dashboards/
COPY crates/finance/Cargo.toml crates/finance/
COPY crates/properties/Cargo.toml crates/properties/
COPY crates/sites/Cargo.toml crates/sites/
RUN mkdir app/src crates/shared_kernel/src crates/assistant/src crates/assistant_tools/src crates/audit/src crates/auth/src crates/billing/src crates/catalogue/src crates/customers/src crates/dashboards/src crates/finance/src crates/properties/src crates/sites/src \
    && echo 'fn main() {}' > app/src/main.rs \
    && touch crates/shared_kernel/src/lib.rs crates/assistant/src/lib.rs crates/assistant_tools/src/lib.rs crates/audit/src/lib.rs crates/auth/src/lib.rs crates/billing/src/lib.rs crates/catalogue/src/lib.rs crates/customers/src/lib.rs crates/dashboards/src/lib.rs crates/finance/src/lib.rs crates/properties/src/lib.rs crates/sites/src/lib.rs \
    && cargo build --release --locked -p app
COPY app app
COPY crates crates
RUN find app crates -name '*.rs' -exec touch {} + \
    && cargo build --release --locked -p app

FROM gcr.io/distroless/cc-debian13:nonroot@sha256:147226966a55b5d45e282d5c504872f2b0abcc2ef2a3a7eba44f8e175f872bdd
COPY --from=build /src/target/release/app /usr/local/bin/app
USER nonroot
EXPOSE 8080
ENTRYPOINT ["/usr/local/bin/app"]

#![allow(missing_docs, clippy::missing_docs_in_private_items)]

//! Integration tests for the `patr` CLI.
//!
//! The CLI's API base URL is baked in at compile time, so the suite points it
//! at a stub server by building with `PATR_TEST_API_BASE_URL` set — see
//! `cli/tests/Justfile`, or run via `just cli::test`. That also means every
//! test shares one listener, so the suite runs single-threaded.

pub mod setup;
pub mod stream;
pub mod terminal;

/// Tests for `patr apply`.
pub mod apply;
/// Tests for `patr deployment`.
pub mod deployment;
/// Tests for `patr domain`.
pub mod domain;
/// Tests for `patr info`.
pub mod info;
/// Tests for `patr login`.
pub mod login;
/// Tests for `patr logout`.
pub mod logout;
/// Tests for `patr managed-url`.
pub mod managed_url;
/// Tests for `patr member`.
pub mod member;
/// Tests for the OAuth session `patr login` leaves behind.
pub mod oauth;
/// Tests for `patr permission`.
pub mod permission;
/// Tests for `patr registry`.
pub mod registry;
/// Tests for `patr role`.
pub mod role;
/// Tests for `patr runner`.
pub mod runner;
/// Tests for `patr secret`.
pub mod secret;
/// Tests for `patr service-account`.
pub mod service_account;
/// Tests for the skill in `skills/patr`.
pub mod skill;
/// Tests for `patr uninstall`.
pub mod uninstall;
/// Tests for `patr workspace`.
pub mod workspace;

//! `patr uninstall`.

use clap::Parser;
use cli::prelude::*;

/// `delete` was an alias of it, a slip away from deleting something else.
#[test]
fn has_no_delete_alias() {
	assert!(AppArgs::try_parse_from(["patr", "delete", "-y"]).is_err());
	assert!(AppArgs::try_parse_from(["patr", "uninstall", "-y"]).is_ok());
}

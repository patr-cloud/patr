//! The main API server for Patr.
#![recursion_limit = "1024"]

use clap::Parser;

#[derive(Parser)]
struct Cli {
	/// Run `db::initialize` (creates schema on a fresh DB; otherwise
	/// applies pending migrations) and exit. Used by `just test` to
	/// seed the shared postgres before the parallel test processes start.
	#[arg(long)]
	migrate: bool,
	/// The command to run instead of the server
	#[cfg(not(feature = "cloud"))]
	#[command(subcommand)]
	command: Option<Command>,
}

/// The commands for an instance that has nobody to log in to it yet, or whose
/// admin is locked out. Both read the password from stdin.
#[cfg(not(feature = "cloud"))]
#[derive(clap::Subcommand)]
enum Command {
	/// Create the instance's admin and workspace. Exits with 3 if there is a
	/// workspace already.
	CreateAdmin {
		/// The email address that the admin logs in with
		#[arg(long)]
		email: String,
		/// The first name of the admin
		#[arg(long)]
		first_name: String,
		/// The last name of the admin
		#[arg(long)]
		last_name: String,
		/// The name of the workspace
		#[arg(long)]
		workspace_name: String,
	},
	/// Set a new password for a user, and log them out everywhere
	ResetPassword {
		/// The email address of the user
		#[arg(long)]
		email: String,
	},
}

#[tokio::main]
async fn main() {
	use api::{app, utils::config};

	let cli = Cli::parse();
	let config = config::parse_config();

	#[cfg(not(feature = "cloud"))]
	if let Some(command) = cli.command {
		std::process::exit(match command {
			Command::CreateAdmin {
				email,
				first_name,
				last_name,
				workspace_name,
			} => app::create_admin::run(config, email, first_name, last_name, workspace_name).await,
			Command::ResetPassword { email } => app::reset_password::run(config, email).await,
		});
	}

	app::server::run(config, cli.migrate).await;
}

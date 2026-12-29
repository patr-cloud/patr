use std::io::IsTerminal;

use inquire::Confirm;
use models::api::{DeploymentType, GetApiEnvironmentRequest, GetApiEnvironmentRequestHeaders};
use url::Host;

use crate::prelude::*;

/// The flags of a context that adds none
#[derive(Debug, Clone, clap::Args)]
pub struct NoFlags {}

/// A command's own confirmation flag, such as `--yes` or `--force`.
/// `#[derive(Command)]` fills it in for a `flag` field of this type.
#[derive(Debug, Clone)]
pub struct Confirmation {
	/// Whether the flag was given
	pub given: bool,
	/// How the flag is written
	pub flag: &'static str,
}

/// The context of a command that needs nothing but this machine
#[derive(Debug, Clone)]
pub struct LocalContext {
	/// The state saved on this machine
	pub state: AppState,
	/// The output type that was asked for
	pub output: OutputType,
	/// Whether the command is run in a terminal
	pub tty: bool,
	/// The instance the command talks to: the one `--server` named, or else
	/// the saved one
	pub instance: Instance,
}

impl LocalContext {
	/// Creates the context, which fails on a `--server` that isn't the
	/// address of an instance, and warns of one that is over `http://` and
	/// isn't on this machine
	pub fn new(state: AppState, args: &GlobalArgs) -> Result<Self, AppError> {
		let GlobalArgs { output, server } = args;
		let instance = match server {
			Some(server) => server
				.parse::<Instance>()
				.map_err(|error| AppError::InvalidInput(error.to_string()).for_flag("--server"))?,
			None => state.instance.clone(),
		};

		if let Instance::SelfHosted(url) = &instance &&
			url.scheme() == "http" &&
			!match url.host() {
				Some(Host::Domain(domain)) => domain == "localhost",
				Some(Host::Ipv4(address)) => address.is_loopback(),
				Some(Host::Ipv6(address)) => address.is_loopback(),
				None => false,
			} {
			eprintln!(
				"Warning: {instance} isn't over HTTPS, so what is sent to it, tokens included, \
				 can be read on the way there."
			);
		}

		Ok(Self {
			state,
			output: *output,
			tty: std::io::stdin().is_terminal() && std::io::stderr().is_terminal(),
			instance,
		})
	}

	/// Whether there is a saved login the command can use. A login is only
	/// used with the instance it was saved for, so that its token is never
	/// sent to another one.
	pub fn is_logged_in(&self) -> bool {
		self.state.is_logged_in() && self.instance == self.state.instance
	}

	/// Why the command has no saved login to use: there is none, or it is
	/// for another instance than the one the command talks to
	pub fn not_logged_in(&self) -> AppError {
		if self.state.is_logged_in() && self.instance != self.state.instance {
			AppError::LoggedInElsewhere {
				instance: self.instance.to_string(),
				saved: self.state.instance.to_string(),
			}
		} else {
			AppError::NotLoggedIn
		}
	}

	/// Asks a self-hosted instance whether it is one, before a command saves
	/// it or sends a token to it. Nothing is sent with this but the question,
	/// and Patr Cloud isn't asked.
	pub async fn check_server(&self) -> Result<(), AppError> {
		let Self { instance, .. } = self;

		if instance.is_cloud() {
			return Ok(());
		}

		let deployment_type = make_request(
			instance,
			ApiRequest::<GetApiEnvironmentRequest>::builder()
				.headers(GetApiEnvironmentRequestHeaders {
					user_agent: constants::USER_AGENT,
				})
				.build(),
		)
		.await
		.map_err(|error| {
			AppError::InvalidInput(format!(
				"{instance} didn't answer as a Patr server ({}). Give the address its dashboard \
				 is opened at",
				sanitise(&error.body.message)
			))
			.for_flag("--server")
		})?
		.body
		.deployment_type;

		match deployment_type {
			DeploymentType::SelfHosted { .. } => Ok(()),
			DeploymentType::Cloud => Err(AppError::InvalidInput(format!(
				"{instance} answered as Patr Cloud, not as a self-hosted server. Leave --server \
				 out to use Patr Cloud"
			))
			.for_flag("--server")),
		}
	}

	/// Whether the command may prompt: it's run in a terminal, it prints
	/// text, and it isn't in CI
	pub fn interactable(&self) -> bool {
		self.tty &&
			matches!(self.output, OutputType::Text) &&
			!std::env::var("CI").is_ok_and(|ci| !ci.is_empty() && ci != "false" && ci != "0")
	}

	/// Confirms an action, unless the command's confirmation flag was given
	pub fn confirm(&self, question: &str, confirmation: &Confirmation) -> Result<(), AppError> {
		let Confirmation { given, flag } = confirmation;

		if *given {
			return Ok(());
		}

		if !self.interactable() {
			return Err(AppError::ConfirmationRequired {
				flag: flag.to_string(),
			});
		}

		if Confirm::new(question).with_default(false).prompt()? {
			Ok(())
		} else {
			Err(AppError::Aborted)
		}
	}

	/// Asks a yes or no question, taking `default` when the command can't
	/// prompt
	pub fn ask(&self, question: &str, default: bool) -> Result<bool, AppError> {
		if !self.interactable() {
			return Ok(default);
		}

		Ok(Confirm::new(question).with_default(default).prompt()?)
	}
}

impl Context for LocalContext {
	type Flags = NoFlags;

	async fn build(flags: Self::Flags, local: LocalContext) -> Result<Self, AppError> {
		let NoFlags {} = flags;

		Ok(local)
	}
}
